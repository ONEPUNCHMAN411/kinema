//! Image and video layers on the CPU tier.
//!
//! The layer's box is the comp frame scaled by the layer transform (the same box a solid
//! covers); [`kinema_doc::Fit`] says how the picture sits inside it. Pictures are resampled
//! with a separable triangle filter that widens when shrinking, in premultiplied colour so a
//! soft edge does not pick up a dark or light fringe.
//!
//! Assets are found under a root the caller sets once ([`set_root`]): the project folder.
//! If the asset records a digest, the file must still match it, so a swapped file cannot hide
//! behind an unchanged path.

use crate::{Canvas, RenderError};
use kinema_doc::{Blend, Doc, EvaluatedLayer, Fit, Layer, LayerKind};
use kinema_media::Image;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

thread_local! {
    // The project folder for renders on this thread. Thread-local, like the caches below: a
    // render runs on one thread, and two projects open on two threads (the test harness does
    // this) must not point each other's relative asset paths at the wrong folder.
    static ROOT: RefCell<PathBuf> = const { RefCell::new(PathBuf::new()) };
}

fn current_root() -> PathBuf {
    ROOT.with(|r| r.borrow().clone())
}

/// Where relative asset paths are looked for first (the project folder). A path that does not
/// exist under the root is tried as written.
pub fn set_root(dir: impl Into<PathBuf>) {
    let dir = dir.into();
    ROOT.with(|r| *r.borrow_mut() = dir);
}

fn resolve(path: &str) -> PathBuf {
    let inside = current_root().join(path);
    if inside.exists() {
        inside
    } else {
        PathBuf::from(path)
    }
}

fn media_err(
    layer: &Layer,
    code: &'static str,
    why: String,
    hint: impl Into<std::borrow::Cow<'static, str>>,
) -> RenderError {
    RenderError::Media {
        layer: layer.id.clone(),
        code,
        why,
        hint: hint.into(),
    }
}

fn from_media(layer: &Layer, e: kinema_media::MediaError) -> RenderError {
    media_err(layer, e.code, e.message, e.hint)
}

/// A video reader that is deliberately never dropped.
///
/// Releasing Media Foundation COM objects while a thread or the process is being torn down
/// (which is when a `thread_local` runs its destructors, under the loader lock) deadlocks the
/// process on Windows: the render finished, the PNG was written, and `kin` then hung at exit.
/// The few readers in the cache are small, and the operating system reclaims them with the
/// process, so leaking is the safe choice.
struct Leaked(std::mem::ManuallyDrop<kinema_media::video::VideoReader>);

impl std::ops::Deref for Leaked {
    type Target = kinema_media::video::VideoReader;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for Leaked {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

type Resized = (PathBuf, u32, u32, bool);

thread_local! {
    static IMAGES: RefCell<HashMap<PathBuf, Arc<Image>>> = RefCell::new(HashMap::new());
    static RESIZED: RefCell<HashMap<Resized, Arc<Canvas>>> = RefCell::new(HashMap::new());
    // Never dropped: see `Leaked`.
    static VIDEOS: RefCell<HashMap<PathBuf, Leaked>> =
        RefCell::new(HashMap::new());
}

/// Check a file against the digest its asset recorded, if it recorded one.
fn check_digest(layer: &Layer, path: &Path, recorded: &str) -> Result<(), RenderError> {
    if recorded.is_empty() {
        return Ok(());
    }
    let bytes = std::fs::read(path).map_err(|e| {
        media_err(
            layer,
            "media-io",
            format!("{}: {e}", path.display()),
            "check the asset path exists",
        )
    })?;
    let actual = blake3::hash(&bytes).to_hex().to_string();
    if actual != recorded {
        return Err(media_err(
            layer,
            "asset-changed",
            format!(
                "{} no longer matches the digest recorded for it",
                path.display()
            ),
            "re-run `kin asset add` for the new file, or restore the old one",
        ));
    }
    Ok(())
}

fn load_image(layer: &Layer, path: &Path, digest: &str) -> Result<Arc<Image>, RenderError> {
    if let Some(hit) = IMAGES.with(|c| c.borrow().get(path).cloned()) {
        return Ok(hit);
    }
    check_digest(layer, path, digest)?;
    let bytes = std::fs::read(path).map_err(|e| {
        media_err(
            layer,
            "media-io",
            format!("{}: {e}", path.display()),
            "check the asset path exists",
        )
    })?;
    let img =
        Arc::new(kinema_media::image::decode_image(&bytes).map_err(|e| from_media(layer, e))?);
    IMAGES.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= 16 {
            c.clear();
        }
        c.insert(path.to_path_buf(), img.clone());
    });
    Ok(img)
}

fn load_frame(
    layer: &Layer,
    path: &Path,
    digest: &str,
    seconds: f64,
    looping: bool,
) -> Result<Image, RenderError> {
    let known = VIDEOS.with(|c| c.borrow().contains_key(path));
    if !known {
        check_digest(layer, path, digest)?;
        let reader =
            kinema_media::video::VideoReader::open(path).map_err(|e| from_media(layer, e))?;
        VIDEOS.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() >= 4 {
                c.clear();
            }
            c.insert(
                path.to_path_buf(),
                Leaked(std::mem::ManuallyDrop::new(reader)),
            );
        });
    }
    VIDEOS.with(|c| {
        let mut c = c.borrow_mut();
        let Some(reader) = c.get_mut(path) else {
            return Err(media_err(
                layer,
                "media-unavailable",
                "the video reader went away".into(),
                "retry the render",
            ));
        };
        let dur = reader.info().duration_s;
        let mut t = seconds;
        if looping && dur > 0.0 {
            t = t.rem_euclid(dur);
        }
        reader
            .frame_at(t.max(0.0))
            .map_err(|e| from_media(layer, e))
    })
}

/// How many decoded composition frames stay in memory. The least recently used one goes first,
/// so a render's memory is bounded by this, not by the length of the bake.
const COMPOSE_LRU: usize = 48;

thread_local! {
    static COMPOSE_FRAMES: RefCell<Vec<(PathBuf, Arc<Image>)>> = const { RefCell::new(Vec::new()) };
    // Bake manifests already checked this run, with the digest they matched.
    static COMPOSE_CHECKED: RefCell<HashMap<PathBuf, String>> = RefCell::new(HashMap::new());
}

/// The frame of a baked composition shown at `source_seconds`: round(seconds * fps), clamped to
/// the sequence. With `loop`, time wraps over the sequence length first. This is the same
/// source-time mapping a video layer uses, so retime and speed apply to a composition for free.
pub(crate) fn compose_frame_index(
    source_seconds: f64,
    fps: f64,
    frames: u32,
    looping: bool,
) -> u32 {
    if frames == 0 || fps.is_nan() || fps <= 0.0 {
        return 0;
    }
    let mut t = source_seconds;
    if looping {
        t = t.rem_euclid(frames as f64 / fps);
    }
    let index = (t * fps).round();
    if !index.is_finite() {
        return 0;
    }
    index.clamp(0.0, (frames - 1) as f64) as u32
}

/// The exact command that makes the bake a layer needs. The project folder is the one the
/// renderer was pointed at.
fn bake_hint(asset_id: &str) -> std::borrow::Cow<'static, str> {
    let project = current_root().display().to_string();
    let project = if project.is_empty() {
        ".".to_string()
    } else {
        project
    };
    format!("kin compose bake --project {project} {asset_id}").into()
}

/// Before any frame is drawn from a bake: its manifest must exist, and must still hash to the
/// digest the asset recorded. Missing is `compose-not-baked`; changed is `compose-stale`.
fn verify_bake(
    layer: &Layer,
    src: &str,
    dir: &Path,
    c: &kinema_doc::ComposeAsset,
) -> Result<(), RenderError> {
    let manifest = dir.join("manifest.json");
    let known = COMPOSE_CHECKED.with(|m| m.borrow().get(&manifest).cloned());
    if known.as_deref() == Some(c.manifest_digest.as_str()) {
        return Ok(());
    }
    let bytes = std::fs::read(&manifest).map_err(|_| {
        media_err(
            layer,
            "compose-not-baked",
            format!("`{src}` has no baked frames at {}", dir.display()),
            bake_hint(src),
        )
    })?;
    let actual = blake3::hash(&bytes).to_hex().to_string();
    if actual != c.manifest_digest {
        return Err(media_err(
            layer,
            "compose-stale",
            format!(
                "the bake of `{src}` at {} no longer matches the digest recorded for it",
                dir.display()
            ),
            bake_hint(src),
        ));
    }
    COMPOSE_CHECKED.with(|m| m.borrow_mut().insert(manifest, c.manifest_digest.clone()));
    Ok(())
}

/// One frame of a baked composition, decoded. Frames are read lazily, kept in a small LRU, and
/// named `frame-NNNNNN.png` as the renderer writes them.
fn load_compose_frame(
    layer: &Layer,
    src: &str,
    dir: &Path,
    c: &kinema_doc::ComposeAsset,
    index: u32,
) -> Result<Arc<Image>, RenderError> {
    verify_bake(layer, src, dir, c)?;
    let file = dir.join(format!("frame-{index:06}.png"));
    let hit = COMPOSE_FRAMES.with(|cache| {
        let mut cache = cache.borrow_mut();
        let at = cache.iter().position(|(p, _)| *p == file)?;
        let entry = cache.remove(at);
        let img = entry.1.clone();
        cache.push(entry);
        Some(img)
    });
    if let Some(img) = hit {
        return Ok(img);
    }
    let bytes = std::fs::read(&file).map_err(|_| {
        media_err(
            layer,
            "compose-not-baked",
            format!("frame {index} of `{src}` is missing at {}", file.display()),
            bake_hint(src),
        )
    })?;
    let img =
        Arc::new(kinema_media::image::decode_image(&bytes).map_err(|e| from_media(layer, e))?);
    COMPOSE_FRAMES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() >= COMPOSE_LRU {
            cache.remove(0);
        }
        cache.push((file, img.clone()));
    });
    Ok(img)
}

/// Resample `src` to `dw` by `dh` with a separable triangle filter, in premultiplied colour.
pub(crate) fn resize(src: &Image, dw: u32, dh: u32) -> Canvas {
    let (sw, sh) = (src.width as usize, src.height as usize);
    let (dw, dh) = (dw.max(1) as usize, dh.max(1) as usize);
    if sw == dw && sh == dh {
        return Canvas {
            width: dw as u32,
            height: dh as u32,
            data: src.rgba.clone(),
        };
    }

    // Per output index: the first source tap and its normalised weights.
    let taps = |src_len: usize, dst_len: usize| -> Vec<(usize, Vec<f32>)> {
        let ratio = src_len as f64 / dst_len as f64;
        let support = ratio.max(1.0);
        (0..dst_len)
            .map(|o| {
                let centre = (o as f64 + 0.5) * ratio;
                let lo = ((centre - support).floor().max(0.0)) as usize;
                let hi = ((centre + support).ceil() as usize).min(src_len);
                let mut w: Vec<f32> = (lo..hi)
                    .map(|i| (1.0 - ((i as f64 + 0.5 - centre) / support).abs()).max(0.0) as f32)
                    .collect();
                let sum: f32 = w.iter().sum();
                if sum > 0.0 {
                    w.iter_mut().for_each(|v| *v /= sum);
                } else if let Some(first) = w.first_mut() {
                    *first = 1.0;
                }
                (lo, w)
            })
            .collect()
    };
    let (xt, yt) = (taps(sw, dw), taps(sh, dh));

    // Horizontal pass into premultiplied floats.
    let mut mid = vec![0f32; dw * sh * 4];
    for y in 0..sh {
        for (x, (lo, w)) in xt.iter().enumerate() {
            let (mut r, mut g, mut b, mut a) = (0f32, 0f32, 0f32, 0f32);
            for (k, wk) in w.iter().enumerate() {
                let p = &src.rgba[(y * sw + lo + k) * 4..][..4];
                let pa = p[3] as f32 / 255.0;
                r += p[0] as f32 * pa * wk;
                g += p[1] as f32 * pa * wk;
                b += p[2] as f32 * pa * wk;
                a += pa * wk;
            }
            let o = (y * dw + x) * 4;
            mid[o..o + 4].copy_from_slice(&[r, g, b, a]);
        }
    }
    // Vertical pass, back to straight RGBA8.
    let mut out = Canvas::new(dw as u32, dh as u32);
    for (y, (lo, w)) in yt.iter().enumerate() {
        for x in 0..dw {
            let (mut r, mut g, mut b, mut a) = (0f32, 0f32, 0f32, 0f32);
            for (k, wk) in w.iter().enumerate() {
                let p = &mid[((lo + k) * dw + x) * 4..][..4];
                r += p[0] * wk;
                g += p[1] * wk;
                b += p[2] * wk;
                a += p[3] * wk;
            }
            let o = (y * dw + x) * 4;
            if a > 1e-6 {
                out.data[o] = (r / a).round().clamp(0.0, 255.0) as u8;
                out.data[o + 1] = (g / a).round().clamp(0.0, 255.0) as u8;
                out.data[o + 2] = (b / a).round().clamp(0.0, 255.0) as u8;
                out.data[o + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Where a `w` by `h` picture lands in a box, as `(x, y, width, height)` in canvas pixels.
/// `native` is the scale `Fit::None` uses (the render scale times the layer's own scale).
fn placement(fit: Fit, picture: [f64; 2], boxed: [f64; 4], native: [f64; 2]) -> [f64; 4] {
    let [w, h] = picture;
    let [bx, by, bw, bh] = boxed;
    let (dw, dh) = match fit {
        Fit::Fill => (bw, bh),
        Fit::Contain => {
            let s = (bw / w).min(bh / h);
            (w * s, h * s)
        }
        Fit::Cover => {
            let s = (bw / w).max(bh / h);
            (w * s, h * s)
        }
        Fit::None => (w * native[0].abs(), h * native[1].abs()),
    };
    [bx + (bw - dw) / 2.0, by + (bh - dh) / 2.0, dw, dh]
}

/// Draw an image or video layer onto `canvas`.
pub(crate) fn draw(
    canvas: &mut Canvas,
    doc: &Doc,
    layer: &Layer,
    ev: &EvaluatedLayer,
    scale: f64,
    t: f64,
    mode: Blend,
) -> Result<(), RenderError> {
    let want = if layer.kind == LayerKind::Video {
        "video"
    } else {
        "image"
    };
    let Some(src) = &layer.source else {
        return Err(media_err(
            layer,
            "media-no-source",
            format!("{want} layer `{}` has no source asset", layer.id),
            "use set-media to name an asset",
        ));
    };
    let Some(asset) = doc.assets.get(src) else {
        return Err(media_err(
            layer,
            "media-no-asset",
            format!(
                "{want} layer `{}` points at `{src}`, which is not an asset",
                layer.id
            ),
            "record it with `kin asset add`",
        ));
    };
    let path = resolve(&asset.path);
    let opts = layer.media.clone().unwrap_or_default();

    let owned;
    let shared;
    let picture: &Image = if asset.kind == "compose" {
        let Some(c) = &asset.compose else {
            return Err(media_err(
                layer,
                "compose-not-baked",
                format!("`{src}` is a compose asset with no compose block"),
                bake_hint(src),
            ));
        };
        let mt = opts
            .source_seconds(t - layer.start, doc)
            .map_err(|e| RenderError::Doc(e.to_string()))?;
        let index = compose_frame_index(mt, c.fps, c.frames + 2 * c.handles, opts.looping);
        shared = load_compose_frame(layer, src, &path, c, index)?;
        &shared
    } else if layer.kind == LayerKind::Video {
        let mt = opts
            .source_seconds(t - layer.start, doc)
            .map_err(|e| RenderError::Doc(e.to_string()))?;
        owned = load_frame(layer, &path, &asset.digest, mt, opts.looping)?;
        &owned
    } else {
        shared = load_image(layer, &path, &asset.digest)?;
        &shared
    };

    let [bx, by, bw, bh] = ev.bbox;
    let (bx, by, bw, bh) = (bx * scale, by * scale, bw * scale, bh * scale);
    let [px, py, pw, ph] = placement(
        opts.fit,
        [picture.width as f64, picture.height as f64],
        [bx, by, bw, bh],
        [ev.scale[0] * scale, ev.scale[1] * scale],
    );
    if pw < 0.5 || ph < 0.5 || bw < 0.5 || bh < 0.5 {
        return Ok(());
    }
    let (dw, dh) = (pw.round().max(1.0) as u32, ph.round().max(1.0) as u32);

    // Resampled stills are kept between frames: an image layer is the same picture at every
    // frame, and resizing a large photo each time would be most of the render.
    let resized: Arc<Canvas> = if layer.kind == LayerKind::Image {
        let key = (path.clone(), dw, dh, false);
        match RESIZED.with(|c| c.borrow().get(&key).cloned()) {
            Some(hit) => hit,
            None => {
                let made = Arc::new(resize(picture, dw, dh));
                RESIZED.with(|c| {
                    let mut c = c.borrow_mut();
                    if c.len() >= 8 {
                        c.clear();
                    }
                    c.insert(key, made.clone());
                });
                made
            }
        }
    } else {
        Arc::new(resize(picture, dw, dh))
    };

    // Crop to the layer's box (cover and native size can overflow it) and honour a mirrored
    // transform.
    let (ox, oy) = (px.round(), py.round());
    let x0 = (bx.round()).max(ox);
    let y0 = (by.round()).max(oy);
    let x1 = ((bx + bw).round()).min(ox + dw as f64);
    let y1 = ((by + bh).round()).min(oy + dh as f64);
    if x1 <= x0 || y1 <= y0 {
        return Ok(());
    }
    let (cw, ch) = ((x1 - x0) as u32, (y1 - y0) as u32);
    let (sx0, sy0) = ((x0 - ox) as usize, (y0 - oy) as usize);
    let mut piece = Canvas::new(cw, ch);
    for row in 0..ch as usize {
        let from = ((sy0 + row) * dw as usize + sx0) * 4;
        let to = row * cw as usize * 4;
        piece.data[to..to + cw as usize * 4]
            .copy_from_slice(&resized.data[from..from + cw as usize * 4]);
    }
    if ev.scale[0] < 0.0 {
        for row in 0..ch as usize {
            let line = &mut piece.data[row * cw as usize * 4..(row + 1) * cw as usize * 4];
            for x in 0..(cw as usize / 2) {
                let (a, b) = (x * 4, (cw as usize - 1 - x) * 4);
                for k in 0..4 {
                    line.swap(a + k, b + k);
                }
            }
        }
    }
    if ev.scale[1] < 0.0 {
        let stride = cw as usize * 4;
        for row in 0..(ch as usize / 2) {
            let (top, bottom) = piece.data.split_at_mut((ch as usize - 1 - row) * stride);
            top[row * stride..(row + 1) * stride].swap_with_slice(&mut bottom[..stride]);
        }
    }
    canvas.composite_at(&piece, x0, y0, ev.opacity, mode);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: u32, h: u32, rgba: [u8; 4]) -> Image {
        Image {
            width: w,
            height: h,
            rgba: rgba
                .iter()
                .copied()
                .cycle()
                .take((w * h * 4) as usize)
                .collect(),
        }
    }

    #[test]
    fn resizing_a_flat_colour_keeps_it_exactly_at_any_size() {
        for (dw, dh) in [(7, 5), (100, 60), (3, 3), (31, 200)] {
            let out = resize(&flat(40, 30, [200, 60, 40, 255]), dw, dh);
            assert!(
                out.data.chunks(4).all(|p| p == [200, 60, 40, 255]),
                "{dw}x{dh} changed a flat colour"
            );
        }
    }

    #[test]
    fn same_size_is_a_copy() {
        let src = flat(8, 8, [1, 2, 3, 4]);
        assert_eq!(resize(&src, 8, 8).data, src.rgba);
    }

    #[test]
    fn downscaling_averages_rather_than_picks() {
        // A 2x2 checkerboard of black and white halves to mid grey, not to one corner.
        let mut img = flat(2, 2, [0, 0, 0, 255]);
        img.rgba[0..4].copy_from_slice(&[255, 255, 255, 255]);
        img.rgba[12..16].copy_from_slice(&[255, 255, 255, 255]);
        let out = resize(&img, 1, 1);
        assert!((out.data[0] as i32 - 128).abs() <= 1, "{}", out.data[0]);
    }

    #[test]
    fn a_soft_edge_does_not_pick_up_a_fringe() {
        // Opaque red next to fully transparent black: premultiplied resampling must give
        // red with partial alpha at the edge, not dark red.
        let mut img = flat(4, 1, [255, 0, 0, 255]);
        img.rgba[8..16].copy_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0]);
        let out = resize(&img, 8, 1);
        for px in out.data.chunks(4).filter(|p| p[3] > 0) {
            assert!(px[0] >= 250, "edge pixel {px:?} lost its red");
        }
    }

    #[test]
    fn upscaling_is_smooth_not_blocky() {
        let mut img = flat(2, 1, [0, 0, 0, 255]);
        img.rgba[4..8].copy_from_slice(&[255, 255, 255, 255]);
        let out = resize(&img, 8, 1);
        let ramp: Vec<u8> = out.data.chunks(4).map(|p| p[0]).collect();
        assert!(ramp.windows(2).all(|w| w[0] <= w[1]), "{ramp:?}");
        assert!(
            ramp.iter().filter(|&&v| v != 0 && v != 255).count() >= 2,
            "{ramp:?}"
        );
    }

    #[test]
    fn fits_place_the_picture_in_the_box() {
        let p = |fit| placement(fit, [200.0, 100.0], [0.0, 0.0, 100.0, 100.0], [1.0, 1.0]);
        assert_eq!(p(Fit::Fill), [0.0, 0.0, 100.0, 100.0]);
        assert_eq!(p(Fit::Contain), [0.0, 25.0, 100.0, 50.0], "letterboxed");
        assert_eq!(
            p(Fit::Cover),
            [-50.0, 0.0, 200.0, 100.0],
            "overflows sideways, centred"
        );
        assert_eq!(
            p(Fit::None),
            [-50.0, 0.0, 200.0, 100.0],
            "native size, centred"
        );
    }
}

#[cfg(test)]
mod layer_tests {
    use crate::render_frame;
    use kinema_doc::{Asset, Doc, Fit, Layer, LayerKind, MediaOpts, Op};
    use std::path::PathBuf;

    /// A PNG of `w` by `h` with the left half red and the right half blue, written to a
    /// per-test temp path, plus the blake3 digest of its bytes.
    fn two_tone(name: &str, w: u32, h: u32) -> (PathBuf, String) {
        let mut data = Vec::new();
        for _y in 0..h {
            for x in 0..w {
                data.extend_from_slice(if x < w / 2 {
                    &[255, 0, 0, 255]
                } else {
                    &[0, 0, 255, 255]
                });
            }
        }
        let path =
            std::env::temp_dir().join(format!("kin-media-{}-{name}.png", std::process::id()));
        let mut bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut bytes, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&data).unwrap();
        }
        std::fs::write(&path, &bytes).unwrap();
        (path, blake3::hash(&bytes).to_hex().to_string())
    }

    fn doc_with_image(path: &std::path::Path, digest: &str, fit: Fit) -> Doc {
        let mut doc = Doc::starter();
        // Replace the starter's contents with a plain dark frame and one image layer.
        let main = doc.comps.get_mut("main").unwrap();
        main.size = [200, 100];
        main.shutter = 0.0;
        main.layers.clear();
        doc.apply(&Op::SetAsset {
            asset: Asset {
                tier: None,
                id: "pic".into(),
                kind: "image".into(),
                path: path.display().to_string(),
                digest: digest.into(),
                licence: None,
                compose: None,
                media: None,
            },
            reason: "t".into(),
        })
        .unwrap();
        let mut layer: Layer = Doc::starter().comps["main"].layers[0].clone();
        layer.id = "pic".into();
        layer.kind = LayerKind::Image;
        layer.solid = None;
        layer.start = 0.0;
        layer.duration = 5.0;
        layer.source = Some("pic".into());
        layer.media = Some(MediaOpts {
            fit,
            ..MediaOpts::default()
        });
        doc.apply(&Op::InsertLayer {
            comp: "main".into(),
            index: None,
            layer: Box::new(layer),
            reason: "t".into(),
        })
        .unwrap();
        doc
    }

    fn px(out: &crate::RenderOutput, x: u32, y: u32) -> [u8; 4] {
        let o = ((y * out.width + x) * 4) as usize;
        [
            out.pixels[o],
            out.pixels[o + 1],
            out.pixels[o + 2],
            out.pixels[o + 3],
        ]
    }

    #[test]
    fn contain_letterboxes_and_cover_fills() {
        // A square picture in a 200x100 frame.
        let (path, digest) = two_tone("fit", 40, 40);
        let contain = render_frame(
            &doc_with_image(&path, &digest, Fit::Contain),
            "main",
            0,
            1.0,
        )
        .unwrap();
        assert_eq!(
            px(&contain, 75, 50),
            [255, 0, 0, 255],
            "left half of the picture is red"
        );
        assert_eq!(
            px(&contain, 125, 50),
            [0, 0, 255, 255],
            "right half is blue"
        );
        assert_eq!(
            px(&contain, 10, 50)[3],
            0,
            "the side bars are empty, not stretched"
        );
        assert_eq!(px(&contain, 190, 50)[3], 0);

        let cover =
            render_frame(&doc_with_image(&path, &digest, Fit::Cover), "main", 0, 1.0).unwrap();
        assert_eq!(
            px(&cover, 10, 50),
            [255, 0, 0, 255],
            "the box is filled edge to edge"
        );
        assert_eq!(px(&cover, 190, 50), [0, 0, 255, 255]);
        assert_eq!(
            px(&cover, 100, 2)[3],
            255,
            "and the overflow is cropped, not extended"
        );

        let fill =
            render_frame(&doc_with_image(&path, &digest, Fit::Fill), "main", 0, 1.0).unwrap();
        assert_eq!(px(&fill, 90, 50)[0], 255);
        let edge = px(&fill, 99, 50)[0];
        assert!(
            edge > 100 && edge < 200,
            "the boundary is blended by the filter, not a hard step: {edge}"
        );
        assert_eq!(px(&fill, 110, 50)[2], 255);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_swapped_file_is_caught_by_its_digest() {
        let (path, _) = two_tone("swap", 8, 8);
        let doc = doc_with_image(&path, &"0".repeat(64), Fit::Contain);
        let err = render_frame(&doc, "main", 0, 1.0).unwrap_err().to_json();
        assert_eq!(err["code"], "asset-changed", "{err}");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_missing_file_and_an_unknown_asset_fail_with_their_own_codes() {
        let gone = std::env::temp_dir().join("kin-media-definitely-not-here.png");
        let doc = doc_with_image(&gone, "", Fit::Contain);
        let err = render_frame(&doc, "main", 0, 1.0).unwrap_err().to_json();
        assert_eq!(err["code"], "media-io", "{err}");

        let mut doc = doc_with_image(&gone, "", Fit::Contain);
        doc.assets.clear();
        let err = render_frame(&doc, "main", 0, 1.0).unwrap_err().to_json();
        assert_eq!(err["code"], "media-no-asset", "{err}");
    }

    #[test]
    fn a_mirrored_layer_flips_the_picture() {
        let (path, digest) = two_tone("flip", 40, 40);
        let mut doc = doc_with_image(&path, &digest, Fit::Fill);
        doc.comps.get_mut("main").unwrap().layers[0].transform.scale =
            Some(kinema_doc::Prop::constant(serde_json::json!([-1.0, 1.0])));
        let out = render_frame(&doc, "main", 0, 1.0).unwrap();
        assert_eq!(
            px(&out, 20, 50),
            [0, 0, 255, 255],
            "red moved to the right under a mirror"
        );
        assert_eq!(px(&out, 180, 50), [255, 0, 0, 255]);
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod compose_tests {
    use super::*;
    use crate::{render_frame, RenderOutput};
    use kinema_doc::{Asset, ComposeAsset, Doc, Layer, LayerKind, MediaOpts, Op};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kin-compose-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn solid_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        let data: Vec<u8> = (0..w * h).flat_map(|_| rgba).collect();
        let mut bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut bytes, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&data).unwrap();
        }
        bytes
    }

    /// Writes a manifest and one solid frame per colour, returning the digest the asset records.
    fn bake(dir: &Path, colours: &[[u8; 4]]) -> String {
        let manifest = b"{\"schema\":\"kinema.compose.manifest/1\"}\n";
        std::fs::write(dir.join("manifest.json"), manifest).unwrap();
        for (i, c) in colours.iter().enumerate() {
            std::fs::write(
                dir.join(format!("frame-{i:06}.png")),
                solid_png(200, 100, *c),
            )
            .unwrap();
        }
        blake3::hash(manifest).to_hex().to_string()
    }

    /// A 200 by 100 comp whose only layer is a video-kind layer sampling the compose asset `shot`.
    fn doc_with_bake(dir: &Path, manifest_digest: &str, frames: u32) -> Doc {
        let mut doc = Doc::starter();
        let main = doc.comps.get_mut("main").unwrap();
        main.size = [200, 100];
        main.shutter = 0.0;
        main.layers.clear();
        doc.apply(&Op::SetAsset {
            asset: Asset {
                tier: None,
                id: "shot".into(),
                kind: "compose".into(),
                path: dir.display().to_string(),
                digest: String::new(),
                licence: None,
                compose: Some(ComposeAsset {
                    handles: 0,
                    entry: "apple.tsx".into(),
                    comp: "apple".into(),
                    props: Default::default(),
                    fps: 10.0,
                    frames,
                    width: 200,
                    height: 100,
                    bake_dir: dir.display().to_string(),
                    source_digest: "s".into(),
                    props_digest: "p".into(),
                    manifest_digest: manifest_digest.into(),
                    text_manifest_digest: String::new(),
                }),
                media: None,
            },
            reason: "t".into(),
        })
        .unwrap();
        let mut layer: Layer = Doc::starter().comps["main"].layers[0].clone();
        layer.id = "shot".into();
        layer.kind = LayerKind::Video;
        layer.solid = None;
        layer.start = 0.0;
        layer.duration = 5.0;
        layer.source = Some("shot".into());
        layer.media = Some(MediaOpts::default());
        doc.apply(&Op::InsertLayer {
            comp: "main".into(),
            index: None,
            layer: Box::new(layer),
            reason: "t".into(),
        })
        .unwrap();
        doc
    }

    fn px(out: &RenderOutput, x: u32, y: u32) -> [u8; 4] {
        let o = ((y * out.width + x) * 4) as usize;
        [
            out.pixels[o],
            out.pixels[o + 1],
            out.pixels[o + 2],
            out.pixels[o + 3],
        ]
    }

    #[test]
    fn the_frame_index_is_the_rounded_clamped_source_time() {
        assert_eq!(compose_frame_index(0.0, 10.0, 40, false), 0);
        assert_eq!(compose_frame_index(0.26, 10.0, 40, false), 3);
        assert_eq!(compose_frame_index(99.0, 10.0, 40, false), 39);
        assert_eq!(compose_frame_index(-1.0, 10.0, 40, false), 0);
        // With loop, time wraps over the 4 second sequence.
        assert_eq!(compose_frame_index(4.1, 10.0, 40, true), 1);
    }

    #[test]
    fn retime_picks_the_baked_frame_through_the_video_source_time() {
        // Half speed, starting 1 s into the bake: at local 2 s the source is 2 s, so frame 20.
        let opts = MediaOpts {
            offset: 1.0,
            speed: 0.5,
            ..MediaOpts::default()
        };
        let source = opts.source_seconds(2.0, &Doc::starter()).unwrap();
        assert_eq!(compose_frame_index(source, 10.0, 40, false), 20);
    }

    #[test]
    fn a_missing_bake_fails_compose_not_baked_with_the_bake_command() {
        let dir = scratch("missing");
        let err = render_frame(&doc_with_bake(&dir, "x", 2), "main", 0, 1.0)
            .unwrap_err()
            .to_json();
        assert_eq!(err["code"], "compose-not-baked");
        let hint = err["hint"].as_str().unwrap();
        assert!(hint.starts_with("kin compose bake --project "), "{hint}");
        assert!(hint.ends_with(" shot"), "{hint}");
        assert!(err["fix_op"].is_null());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bake_whose_manifest_changed_fails_compose_stale() {
        let dir = scratch("stale");
        let _ = bake(&dir, &[[255, 0, 0, 255]]);
        let err = render_frame(&doc_with_bake(&dir, "not-the-digest", 1), "main", 0, 1.0)
            .unwrap_err()
            .to_json();
        assert_eq!(err["code"], "compose-stale");
        assert!(err["hint"]
            .as_str()
            .unwrap()
            .starts_with("kin compose bake"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_frame_missing_from_a_good_bake_is_compose_not_baked() {
        let dir = scratch("gap");
        let digest = bake(&dir, &[[1, 2, 3, 255]]);
        let err = render_frame(&doc_with_bake(&dir, &digest, 2), "main", 3, 1.0)
            .unwrap_err()
            .to_json();
        assert_eq!(err["code"], "compose-not-baked");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_matching_bake_draws_the_frame_its_time_selects() {
        let dir = scratch("draw");
        let digest = bake(&dir, &[[255, 0, 0, 255], [0, 255, 0, 255]]);
        let doc = doc_with_bake(&dir, &digest, 2);
        // Comp frame 0 is time 0, index 0. Comp frame 3 is 0.1 s, index 1 at the bake's 10 fps.
        assert_eq!(
            px(&render_frame(&doc, "main", 0, 1.0).unwrap(), 100, 50),
            [255, 0, 0, 255]
        );
        assert_eq!(
            px(&render_frame(&doc, "main", 3, 1.0).unwrap(), 100, 50),
            [0, 255, 0, 255]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
