//! Whole-frame GPU render, the `gpu` tier of `kin render`.
//!
//! This walks a comp the way `kinema_raster::render_frame` does, and makes the same decisions
//! in the same order, so the layer list, the skipped list, the matte sources and every error
//! match the CPU tier. What is drawn where:
//!
//! - **CPU**: each layer's own pixels (text, shapes, solids, gradients, images, video) through
//!   `kinema_raster::draw_layer_content`, the layer masks through `apply_layer_masks`, and the
//!   matte source's pixels, which are the same leaf draws.
//! - **GPU**: every composite (blend modes, layer opacity, nested comps), alpha and luma
//!   mattes, glow and drop-shadow, blur, the three grades (exposure, contrast, saturation),
//!   adjustment layers, and motion-blur accumulation and averaging.
//!
//! A comp layer's pixels come from a nested GPU render, which is read back once and then
//! composited on the GPU. A matte source that is itself a comp layer is drawn on the CPU.

use crate::{Frame, Gpu, GpuError, Grade};
use kinema_doc::{Doc, LayerKind};
use kinema_raster::{Blend, Canvas, ModifierOp, RenderError, RenderOutput, RenderedLayer, Rgba};
use std::collections::BTreeSet;

fn gpu_err(e: GpuError) -> RenderError {
    RenderError::Gpu {
        code: e.code,
        message: e.message,
        hint: e.hint,
    }
}

/// Render one frame of one comp on the GPU, with its PNG.
pub fn render_frame(
    gpu: &Gpu,
    doc: &Doc,
    comp: &str,
    frame: u32,
    scale: f64,
) -> Result<RenderOutput, RenderError> {
    render_inner(gpu, doc, comp, frame, scale, true)
}

/// Like [`render_frame`] but the PNG comes back empty: the pixels are the output.
pub fn render_pixels(
    gpu: &Gpu,
    doc: &Doc,
    comp: &str,
    frame: u32,
    scale: f64,
) -> Result<RenderOutput, RenderError> {
    render_inner(gpu, doc, comp, frame, scale, false)
}

fn render_inner(
    gpu: &Gpu,
    doc: &Doc,
    comp: &str,
    frame: u32,
    scale: f64,
    with_png: bool,
) -> Result<RenderOutput, RenderError> {
    let c = doc
        .comp(comp)
        .map_err(|e| RenderError::Doc(e.to_string()))?;
    let (width, height) = kinema_raster::canvas_size(doc, comp, scale)?;
    let t = doc.frame_time(frame);
    let mut out = gpu.frame(width, height).map_err(gpu_err)?;

    // Motion blur: the same subframe times as the CPU, averaged on the GPU.
    let (drawn, skipped, samples) = if c.shutter > 0.0 {
        let exposure = (c.shutter.clamp(0.0, 360.0) / 360.0) / doc.fps.as_f64();
        let samples = c.samples.clamp(2, 64);
        let mut seen: Option<(Vec<RenderedLayer>, Vec<String>)> = None;
        for i in 0..samples {
            let u = i as f64 / (samples - 1) as f64;
            let sub = t - exposure / 2.0 + exposure * u;
            out.fill(Rgba::new(0, 0, 0, 0)).map_err(gpu_err)?;
            let layers = draw_into(gpu, doc, comp, sub, scale, &[], 0, &mut out)?;
            if seen.is_none() {
                seen = Some(layers);
            }
            out.accumulate_subframe().map_err(gpu_err)?;
        }
        out.average(samples).map_err(gpu_err)?;
        let (layers, skipped) = seen.unwrap_or_default();
        (layers, skipped, samples)
    } else {
        let layers = draw_into(gpu, doc, comp, t, scale, &[], 0, &mut out)?;
        (layers.0, layers.1, 1)
    };

    let canvas = out.read().map_err(gpu_err)?;
    let png = if with_png {
        canvas.to_png()?
    } else {
        Vec::new()
    };
    Ok(RenderOutput {
        width,
        height,
        pixels: canvas.data,
        png,
        layers: drawn,
        skipped,
        matte_sources: kinema_raster::matte_sources(c).into_iter().collect(),
        samples,
    })
}

/// A comp drawn into a frame that already matches its size: `draw_at`, on the GPU.
///
/// Returns the layers drawn and the skipped ids (sorted), as `draw_at` does.
#[allow(clippy::too_many_arguments)]
fn draw_into(
    gpu: &Gpu,
    doc: &Doc,
    comp: &str,
    t: f64,
    scale: f64,
    stack: &[String],
    depth: usize,
    target: &mut Frame<'_>,
) -> Result<(Vec<RenderedLayer>, Vec<String>), RenderError> {
    kinema_raster::check_nesting(comp, depth)?;
    let c = doc
        .comp(comp)
        .map_err(|e| RenderError::Doc(e.to_string()))?;
    let (w, h) = (target.width(), target.height());
    let sources = kinema_raster::matte_sources(c);
    let mut drawn = Vec::new();
    let mut skipped = BTreeSet::new();

    // The same paint order as the CPU tier: far to near when the comp has a camera.
    for layer in doc
        .paint_order(comp, t)
        .map_err(|e| RenderError::Doc(e.to_string()))?
    {
        if !(t >= layer.start && t < layer.start + layer.duration) {
            continue;
        }
        // Sounds draw nothing and are not skipped; matte sources draw themselves through
        // their matte instead.
        if layer.kind == LayerKind::Audio {
            continue;
        }
        if sources.contains(&layer.id) {
            continue;
        }
        let ev = doc
            .eval_layer(comp, layer, t)
            .map_err(|e| RenderError::Doc(e.to_string()))?;
        let alpha = ev.opacity;
        // Behind the camera lens: not drawn, and reported as skipped, as the CPU tier does.
        if ev
            .camera_depth
            .is_some_and(|d| d <= kinema_doc::model::CAMERA_NEAR)
        {
            skipped.insert(layer.id.clone());
            continue;
        }
        let [bx, by, bw, bh] = ev.bbox;
        let bbox = [bx * scale, by * scale, bw * scale, bh * scale];

        // An adjustment layer grades what is already drawn beneath it, inside its box.
        if layer.kind == LayerKind::Adjustment {
            for m in &layer.modifiers {
                let op = kinema_raster::adjustment_modifier(layer, m, scale)?;
                adjust_beneath(target, op, bbox, w, h)?;
            }
            drawn.push(RenderedLayer {
                id: layer.id.clone(),
                kind: layer.kind.as_str(),
                opacity: alpha,
                matte: None,
            });
            continue;
        }

        // Depth of field softens the layer's own frame, so it needs one, as on the CPU tier.
        let dof = doc
            .depth_of_field_radius(comp, &ev, t)
            .map_err(|e| RenderError::Doc(e.to_string()))?
            * scale;
        let offscreen = layer.mattes.is_some()
            || !layer.modifiers.is_empty()
            || !layer.masks.is_empty()
            || dof > 0.0;

        if !offscreen {
            // Drawn straight onto the frame with the layer's blend mode.
            if layer.kind == LayerKind::Comp {
                let src = kinema_raster::comp_source(doc, comp, layer, stack)?;
                let nested =
                    render_nested(gpu, doc, &src, t - layer.start, scale, comp, stack, depth)?;
                target
                    .composite(&nested, bbox[0], bbox[1], alpha, layer.blend)
                    .map_err(gpu_err)?;
            } else {
                match kinema_raster::draw_layer_content(
                    doc, comp, layer, &ev, t, scale, stack, depth,
                )? {
                    None => {
                        skipped.insert(layer.id.clone());
                        continue;
                    }
                    Some(mut leaf) => {
                        kinema_raster::straight_from_transparent(&mut leaf);
                        target
                            .composite(&leaf, 0.0, 0.0, 1.0, layer.blend)
                            .map_err(gpu_err)?;
                    }
                }
            }
            drawn.push(RenderedLayer {
                id: layer.id.clone(),
                kind: layer.kind.as_str(),
                opacity: alpha,
                matte: None,
            });
            continue;
        }

        // An offscreen layer: its own frame, cut by its masks, modified, matted, then
        // composited with its blend mode. The pixels are the CPU's Normal-mode draw, which
        // `draw_at` composes in the same way.
        let mut own = if layer.kind == LayerKind::Comp {
            let src = kinema_raster::comp_source(doc, comp, layer, stack)?;
            let nested = render_nested(gpu, doc, &src, t - layer.start, scale, comp, stack, depth)?;
            let mut f = gpu.frame(w, h).map_err(gpu_err)?;
            f.composite(&nested, bbox[0], bbox[1], alpha, Blend::Normal)
                .map_err(gpu_err)?;
            f
        } else {
            match kinema_raster::draw_layer_content(doc, comp, layer, &ev, t, scale, stack, depth)?
            {
                None => {
                    skipped.insert(layer.id.clone());
                    continue;
                }
                Some(mut canvas) => {
                    kinema_raster::apply_layer_masks(&mut canvas, layer, &ev, scale, t, doc)?;
                    gpu.frame_from(&canvas).map_err(gpu_err)?
                }
            }
        };
        if layer.kind == LayerKind::Comp && !layer.masks.is_empty() {
            let mut canvas = own.read().map_err(gpu_err)?;
            kinema_raster::apply_layer_masks(&mut canvas, layer, &ev, scale, t, doc)?;
            own = gpu.frame_from(&canvas).map_err(gpu_err)?;
        }

        // Depth of field is a blur of the layer itself, done before its modifiers, as the CPU
        // tier does. The rect is the layer's box grown by the radius.
        if dof > 0.0 {
            own.blur_rect(grow_rect(bbox, dof, w, h), dof)
                .map_err(gpu_err)?;
        }

        // Modifiers run in document order. Glow and drop-shadow write under the layer onto
        // the frame; the others change the layer itself.
        for m in &layer.modifiers {
            let op = kinema_raster::own_modifier(layer, m, scale)?;
            apply_own(target, &mut own, op, bbox, w, h)?;
        }

        let mut matte_desc = None;
        if let Some(m) = &layer.mattes {
            let (src_layer, luma) = kinema_raster::resolve_matte(c, comp, layer, m)?;
            let mut matte = Canvas::new(w, h);
            if t >= src_layer.start && t < src_layer.start + src_layer.duration {
                let sev = doc
                    .eval_layer(comp, src_layer, t)
                    .map_err(|e| RenderError::Doc(e.to_string()))?;
                if let Some(mc) = kinema_raster::draw_layer_content(
                    doc, comp, src_layer, &sev, t, scale, stack, depth,
                )? {
                    matte = mc;
                }
            }
            own.mask_by(&matte, luma).map_err(gpu_err)?;
            matte_desc = Some(format!(
                "{} through `{}`",
                if luma { "luma" } else { "alpha" },
                src_layer.id
            ));
        }

        target
            .composite_frame(&own, 0.0, 0.0, 1.0, layer.blend)
            .map_err(gpu_err)?;
        drawn.push(RenderedLayer {
            id: layer.id.clone(),
            kind: layer.kind.as_str(),
            opacity: alpha,
            matte: matte_desc,
        });
    }

    Ok((drawn, skipped.into_iter().collect()))
}

/// A comp layer's nested render, read back to the host so it can be composited like the CPU's.
#[allow(clippy::too_many_arguments)]
fn render_nested(
    gpu: &Gpu,
    doc: &Doc,
    src: &str,
    t: f64,
    scale: f64,
    parent: &str,
    stack: &[String],
    depth: usize,
) -> Result<Canvas, RenderError> {
    kinema_raster::check_nesting(src, depth + 1)?;
    let mut inner = stack.to_vec();
    inner.push(parent.to_string());
    let (w, h) = kinema_raster::canvas_size(doc, src, scale)?;
    let mut f = gpu.frame(w, h).map_err(gpu_err)?;
    draw_into(gpu, doc, src, t, scale, &inner, depth + 1, &mut f)?;
    f.read().map_err(gpu_err)
}

/// The box `[x0, y0, x1, y1)` of a layer grown by `pad` and clipped to the canvas, as the
/// CPU's `grow` and `rect` closures compute it.
fn grow_rect(bbox: [f64; 4], pad: f64, w: u32, h: u32) -> [u32; 4] {
    let [bx, by, bw, bh] = bbox;
    [
        (bx - pad).floor().max(0.0) as u32,
        (by - pad).floor().max(0.0) as u32,
        ((bx + bw + pad).ceil() as i64).clamp(0, w as i64) as u32,
        ((by + bh + pad).ceil() as i64).clamp(0, h as i64) as u32,
    ]
}

fn grade_of(op: ModifierOp) -> Option<Grade> {
    match op {
        ModifierOp::Exposure { gain } => Some(Grade::Gain(gain)),
        ModifierOp::Contrast { amount } => Some(Grade::Contrast(amount)),
        ModifierOp::Saturate { amount } => Some(Grade::Saturate(amount)),
        _ => None,
    }
}

/// One modifier of an adjustment layer: it acts on the frame, inside the layer box.
fn adjust_beneath(
    target: &mut Frame<'_>,
    op: ModifierOp,
    bbox: [f64; 4],
    w: u32,
    h: u32,
) -> Result<(), RenderError> {
    let rect = grow_rect(bbox, op.grow(), w, h);
    match op {
        ModifierOp::Blur { radius } => target.blur_rect(rect, radius).map_err(gpu_err),
        other => match grade_of(other) {
            Some(g) => target.grade_rect(rect, g).map_err(gpu_err),
            None => Ok(()),
        },
    }
}

/// One modifier of a layer's own content: glow and drop-shadow land on the frame under the
/// layer, the others change the layer.
fn apply_own(
    target: &mut Frame<'_>,
    own: &mut Frame<'_>,
    op: ModifierOp,
    bbox: [f64; 4],
    w: u32,
    h: u32,
) -> Result<(), RenderError> {
    let rect = grow_rect(bbox, op.grow(), w, h);
    match op {
        ModifierOp::Silhouette {
            radius,
            strength,
            color,
            offset,
            mode,
            ..
        } => target
            .silhouette_from(own, rect, radius, strength, color, offset, mode)
            .map_err(gpu_err),
        ModifierOp::Blur { radius } => own.blur_rect(rect, radius).map_err(gpu_err),
        other => match grade_of(other) {
            Some(g) => own.grade_rect(rect, g).map_err(gpu_err),
            None => Ok(()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_doc::Doc;
    use serde_json::json;

    /// A comp with one of each thing this tier decides: blend modes, a glow, a blur, an
    /// alpha and a luma matte, an adjustment layer and motion blur.
    fn sample() -> Doc {
        let mut doc = Doc::starter();
        {
            let main = doc.comps.get_mut("main").unwrap();
            main.size = [160, 120];
            main.layers.clear();
            main.shutter = 180.0;
            main.samples = 4;
        }
        let ops = vec![
            json!({"op": "insert-layer", "comp": "main", "reason": "t", "layer": {
                "id": "ground", "kind": "solid", "duration": 4.0,
                "solid": {"color": "#0a1222"}}}),
            json!({"op": "insert-layer", "comp": "main", "reason": "t", "layer": {
                "id": "card", "kind": "shape", "duration": 4.0, "blend": "screen",
                "opacity": 0.8,
                "shape": {"kind": "ellipse", "size": [70.0, 50.0], "color": "#dc4628"},
                "modifiers": [{"type": "glow", "radius": 18.0, "strength": 0.7}]}}),
            json!({"op": "insert-layer", "comp": "main", "reason": "t", "layer": {
                "id": "soft", "kind": "shape", "duration": 4.0, "blend": "multiply",
                "shape": {"kind": "rect", "size": [90.0, 60.0], "color": "#3cc8b4"},
                "modifiers": [{"type": "blur", "radius": 9.0}]}}),
            json!({"op": "insert-layer", "comp": "main", "reason": "t", "layer": {
                "id": "mask", "kind": "shape", "duration": 4.0,
                "shape": {"kind": "rect", "size": [80.0, 70.0], "color": "#ffffff"}}}),
            json!({"op": "insert-layer", "comp": "main", "reason": "t", "layer": {
                "id": "matted", "kind": "solid", "duration": 4.0,
                "solid": {"color": "#fad25a"}}}),
            json!({"op": "set-mattes", "comp": "main", "layer": "matted", "reason": "t",
                   "mattes": {"luma": "mask"}}),
            json!({"op": "insert-layer", "comp": "main", "reason": "t", "layer": {
                "id": "grade", "kind": "adjustment", "duration": 4.0,
                "modifiers": [{"type": "exposure", "stops": 0.4},
                              {"type": "saturate", "amount": 0.7}]}}),
        ];
        for op in ops {
            let op: kinema_doc::Op = serde_json::from_value(op).unwrap();
            doc.apply(&op).unwrap();
        }
        doc
    }

    /// The whole frame, not one op: the same document rendered by the CPU reference and by
    /// the GPU tier must agree within a few 8-bit levels, and must agree exactly on what
    /// was drawn, what was skipped, which layers are matte sources, and how many subframes
    /// were averaged.
    #[test]
    fn whole_frame_matches_the_cpu_tier() {
        let gpu = match Gpu::new() {
            Ok(g) => g,
            Err(e) => {
                eprintln!("skipped: this machine has no usable GPU adapter ({e})");
                return;
            }
        };
        let doc = sample();
        let cpu = kinema_raster::render_pixels(&doc, "main", 12, 0.5).unwrap();
        let gpu_out = crate::render_pixels(&gpu, &doc, "main", 12, 0.5).unwrap();

        assert_eq!((cpu.width, cpu.height), (gpu_out.width, gpu_out.height));
        assert_eq!(cpu.pixels.len(), gpu_out.pixels.len());
        assert_eq!(cpu.samples, gpu_out.samples);
        assert_eq!(cpu.samples, 4, "motion blur should average four subframes");

        let ids = |o: &kinema_raster::RenderOutput| {
            o.layers
                .iter()
                .map(|l| (l.id.clone(), l.kind, l.matte.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&cpu), ids(&gpu_out), "the layer lists must agree");
        assert_eq!(cpu.skipped, gpu_out.skipped);
        assert_eq!(cpu.matte_sources, gpu_out.matte_sources);
        assert!(cpu.pixels.iter().any(|&p| p != 0), "the frame is not blank");

        let mut worst = 0i32;
        let mut off_by_more_than_two = 0usize;
        let (a_px, _) = cpu.pixels.as_chunks::<4>();
        let (b_px, _) = gpu_out.pixels.as_chunks::<4>();
        for (a, b) in a_px.iter().zip(b_px) {
            for c in 0..4 {
                let d = (a[c] as i32 - b[c] as i32).abs();
                worst = worst.max(d);
                if d > 2 {
                    off_by_more_than_two += 1;
                }
            }
        }
        let channels = cpu.pixels.len();
        eprintln!(
            "worst channel difference {worst}/255; {off_by_more_than_two} of {channels} channels differ by more than 2"
        );
        assert!(
            worst <= 8,
            "the GPU tier is {worst}/255 away from the CPU tier, beyond the 8 it is allowed"
        );
        assert!(
            (off_by_more_than_two as f64) < (channels as f64) * 0.01,
            "{off_by_more_than_two} of {channels} channels differ by more than 2"
        );
    }

    /// A 2.5D camera comp: the projected layers, the far-to-near order and the behind-lens skip
    /// come from the same code on both tiers, so the CPU and GPU frames must agree.
    #[test]
    fn a_camera_comp_matches_the_cpu_tier() {
        let gpu = match Gpu::new() {
            Ok(g) => g,
            Err(e) => {
                eprintln!("skipped: this machine has no usable GPU adapter ({e})");
                return;
            }
        };
        let doc: Doc = serde_json::from_value(serde_json::json!({"comps": {"main": {
            "size": [400, 400], "duration": 2.0, "shutter": 0.0, "camera": {"aperture": 40.0, "focus_z": 0.0},
            "layers": [
                {"id": "far", "kind": "shape", "start": 0.0, "duration": 2.0,
                 "transform": {"position": [200.0, 200.0], "z": 480.0},
                 "shape": {"kind": "rect", "size": [100.0, 100.0], "color": "#0000ff"}},
                {"id": "near", "kind": "shape", "start": 0.0, "duration": 2.0,
                 "transform": {"position": [160.0, 200.0], "z": 0.0},
                 "shape": {"kind": "rect", "size": [100.0, 100.0], "color": "#ff0000"}},
                {"id": "ghost", "kind": "shape", "start": 0.0, "duration": 2.0,
                 "transform": {"position": [200.0, 200.0], "z": -1000.0},
                 "shape": {"kind": "rect", "size": [100.0, 100.0], "color": "#00ff00"}}
            ]}}}))
        .unwrap();
        let cpu = kinema_raster::render_pixels(&doc, "main", 0, 1.0).unwrap();
        let gpu_out = crate::render_pixels(&gpu, &doc, "main", 0, 1.0).unwrap();

        assert_eq!(cpu.skipped, gpu_out.skipped);
        assert_eq!(cpu.skipped, vec!["ghost".to_string()]);
        let ids = |o: &kinema_raster::RenderOutput| {
            o.layers.iter().map(|l| l.id.clone()).collect::<Vec<_>>()
        };
        assert_eq!(ids(&cpu), ids(&gpu_out));
        assert_eq!(ids(&cpu), vec!["far".to_string(), "near".to_string()]);
        let worst = cpu
            .pixels
            .iter()
            .zip(&gpu_out.pixels)
            .map(|(a, b)| (*a as i32 - *b as i32).abs())
            .max()
            .unwrap_or(0);
        assert!(worst <= 4, "CPU and GPU frames differ by {worst} levels");
    }

    #[test]
    fn a_comp_the_cpu_tier_refuses_fails_the_same_way_on_the_gpu() {
        let gpu = match Gpu::new() {
            Ok(g) => g,
            Err(_) => return,
        };
        let mut doc = sample();
        doc.apply(
            &serde_json::from_value::<kinema_doc::Op>(json!({
            "op": "set-mattes", "comp": "main", "layer": "matted", "reason": "t",
            "mattes": {"luma": "missing"}}))
            .unwrap(),
        )
        .unwrap();
        let cpu = kinema_raster::render_pixels(&doc, "main", 12, 0.5).unwrap_err();
        let g = crate::render_pixels(&gpu, &doc, "main", 12, 0.5).unwrap_err();
        assert_eq!(cpu.to_json()["code"], g.to_json()["code"]);
    }
}
