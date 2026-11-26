//! Content addressing.
//!
//! A frame is a pure function of the document, so it can be named by a hash of
//! everything it depends on. That is what makes "re-render only what changed" correct
//! rather than a guess: the cache key is derived, never declared.

use kinema_doc::Doc;
use serde_json::Value;

/// Deterministic JSON: object keys sorted, no whitespace.
pub fn canonical(v: &Value) -> String {
    let mut out = String::new();
    write_canonical(v, &mut out);
    out
}

fn write_canonical(v: &Value, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => {
            out.push('"');
            for ch in s.chars() {
                match ch {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push('"');
                out.push_str(k);
                out.push_str("\":");
                write_canonical(&map[k], out);
            }
            out.push('}');
        }
    }
}

pub fn hash_bytes(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// The identity of a whole document.
pub fn hash_doc(doc: &Doc) -> String {
    match serde_json::to_value(doc) {
        Ok(v) => {
            // The op counter is bookkeeping, not content.
            let mut v = v;
            if let Some(obj) = v.as_object_mut() {
                obj.remove("version");
            }
            hash_bytes(canonical(&v).as_bytes())
        }
        Err(_) => hash_bytes(b"<unserialisable>"),
    }
}

/// The identity of one layer inside one comp.
pub fn hash_layer(doc: &Doc, comp: &str, layer: &str) -> String {
    let mut v = serde_json::to_value(doc).unwrap_or(Value::Null);
    if let Some(obj) = v.as_object_mut() {
        obj.remove("version");
    }
    if let Some(c) = v.get_mut("comps").and_then(|c| c.get_mut(comp)) {
        if let Some(layers) = c.get_mut("layers").and_then(|l| l.as_array_mut()) {
            layers.retain(|l| l.get("id").and_then(|i| i.as_str()) == Some(layer));
        }
    }
    hash_bytes(canonical(&v).as_bytes())
}

/// What a set of layers pulls in beyond their own JSON: the comps nested inside them (all of
/// each, conservatively, however deep) and the media assets they read. A comp layer's JSON
/// only *names* its comp, and an image layer's JSON only names its asset, so without these a
/// frame's identity would not change when the nested comp was edited or the file was swapped.
fn dependencies(
    doc: &Doc,
    layers: &[&kinema_doc::Layer],
    comps: &mut std::collections::BTreeSet<String>,
    assets: &mut std::collections::BTreeSet<String>,
) {
    use kinema_doc::LayerKind;
    for l in layers {
        let Some(src) = &l.source else { continue };
        match l.kind {
            LayerKind::Comp => {
                if comps.insert(src.clone()) {
                    if let Some(inner) = doc.comps.get(src) {
                        let inner: Vec<&kinema_doc::Layer> = inner.layers.iter().collect();
                        dependencies(doc, &inner, comps, assets);
                    }
                }
            }
            LayerKind::Image | LayerKind::Video => {
                assets.insert(src.clone());
            }
            _ => {}
        }
    }
}

/// The identity of a rendered frame: everything that can change its pixels.
///
/// Only the layers whose window covers this frame are included. A layer that is not
/// visible cannot affect the frame — the renderer has no motion blur, mattes or shadows
/// that reach across layers — so editing it must not invalidate the frame. That is what
/// makes a library fix re-render only the frames it touches.
///
/// Audio layers draw nothing, so they are not part of a frame's identity. Comps nested
/// inside the visible layers, and the image and video assets they read (by path and digest,
/// not licence), are.
pub fn hash_frame(doc: &Doc, comp: &str, frame: u32, variant: &str) -> String {
    let t = doc.frame_time(frame);
    let mut comps = serde_json::Map::new();
    let mut nested = serde_json::Map::new();
    let mut assets = serde_json::Map::new();
    if let Some(c) = doc.comps.get(comp) {
        let visible: Vec<&kinema_doc::Layer> = c
            .layers
            .iter()
            .filter(|l| l.kind != kinema_doc::LayerKind::Audio)
            .filter(|l| t >= l.start && t < l.start + l.duration)
            .collect();
        let layers: Vec<Value> = visible
            .iter()
            .map(|l| serde_json::to_value(l).unwrap_or(Value::Null))
            .collect();
        let (mut needed_comps, mut needed_assets) = (Default::default(), Default::default());
        dependencies(doc, &visible, &mut needed_comps, &mut needed_assets);
        for id in needed_comps {
            if let Some(inner) = doc.comps.get(&id) {
                nested.insert(
                    id.clone(),
                    serde_json::to_value(inner).unwrap_or(Value::Null),
                );
                // The assets read inside a nested comp count too, wherever its layers are
                // in time: it is conservative, and never wrong.
                let layers: Vec<&kinema_doc::Layer> = inner.layers.iter().collect();
                let (mut c2, mut a2) = (Default::default(), Default::default());
                dependencies(doc, &layers, &mut c2, &mut a2);
                needed_assets.extend(a2);
            }
        }
        for id in needed_assets {
            if let Some(a) = doc.assets.get(&id) {
                let mut identity =
                    serde_json::json!({ "kind": a.kind, "path": a.path, "digest": a.digest });
                // A baked composition is identified by its bake's manifest too, so a re-bake
                // invalidates every frame that sampled it. Other assets keep their old hashes.
                if let (Some(c), Some(map)) = (&a.compose, identity.as_object_mut()) {
                    map.insert(
                        "manifest_digest".into(),
                        Value::String(c.manifest_digest.clone()),
                    );
                }
                assets.insert(id, identity);
            }
        }
        comps.insert(
            comp.to_string(),
            serde_json::json!({
                "size": c.size,
                // Blur is a render setting, so it changes the pixels of every frame.
                "shutter": c.shutter,
                "samples": c.samples,
                "layers": layers,
            }),
        );
    }
    let payload = serde_json::json!({
        "schema": doc.schema,
        "fps": [doc.fps.0.num, doc.fps.0.den],
        "comps": comps,
        "nested": nested,
        "assets": assets,
        "frame": frame,
        "variant": variant,
        "engine": env!("CARGO_PKG_VERSION"),
    });
    hash_bytes(canonical(&payload).as_bytes())
}

/// A short prefix, for logs and manifests.
pub fn short(hash: &str) -> &str {
    &hash[..hash.len().min(12)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn canonical_json_sorts_keys() {
        let a = canonical(&json!({"b": 1, "a": 2}));
        let b = canonical(&json!({"a": 2, "b": 1}));
        assert_eq!(a, b);
        assert_eq!(a, r#"{"a":2,"b":1}"#);
    }

    #[test]
    fn hashes_are_stable_and_distinct() {
        let doc = Doc::starter();
        let h1 = hash_doc(&doc);
        let h2 = hash_doc(&doc);
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 64);

        let mut other = Doc::starter();
        other.comps.get_mut("main").unwrap().layers[2].opacity = kinema_doc::Prop::number(0.5);
        assert_ne!(hash_doc(&doc), hash_doc(&other));
    }

    #[test]
    fn version_does_not_change_the_hash() {
        let mut doc = Doc::starter();
        let before = hash_doc(&doc);
        doc.version = 99;
        assert_eq!(before, hash_doc(&doc));
    }

    #[test]
    fn a_frame_ignores_layers_that_are_not_on_screen() {
        let doc = Doc::starter();
        let mut edited = Doc::starter();
        edited.comps.get_mut("main").unwrap().layers[2]
            .text
            .as_mut()
            .unwrap()
            .color = kinema_doc::Rgba::opaque(0xff, 0xd1, 0x66);

        // The title starts at 0.2 s, so frame 0 is unaffected and frame 30 is not.
        assert_eq!(
            hash_frame(&doc, "main", 0, "strict@1"),
            hash_frame(&edited, "main", 0, "strict@1")
        );
        assert_ne!(
            hash_frame(&doc, "main", 30, "strict@1"),
            hash_frame(&edited, "main", 30, "strict@1")
        );
    }

    #[test]
    fn a_frame_covers_its_own_visibility_window() {
        let doc = Doc::starter();
        // Frame 0 is the background only; by 1 s all three layers are up.
        let mut only_bg = Doc::starter();
        only_bg.comps.get_mut("main").unwrap().layers.truncate(1);
        assert_eq!(
            hash_frame(&doc, "main", 0, "v"),
            hash_frame(&only_bg, "main", 0, "v")
        );
        assert_ne!(
            hash_frame(&doc, "main", 30, "v"),
            hash_frame(&only_bg, "main", 30, "v")
        );
    }

    #[test]
    fn the_variant_changes_the_identity() {
        let doc = Doc::starter();
        assert_ne!(
            hash_frame(&doc, "main", 0, "strict@1"),
            hash_frame(&doc, "main", 0, "strict@0.5")
        );
    }

    fn comp_layer(id: &str, source: &str) -> kinema_doc::Layer {
        let mut l = Doc::starter().comps["main"].layers[0].clone();
        l.id = id.into();
        l.kind = kinema_doc::LayerKind::Comp;
        l.solid = None;
        l.source = Some(source.into());
        l.start = 0.0;
        l.duration = 5.0;
        l
    }

    fn with_nested(inner_colour: [u8; 3]) -> Doc {
        let mut doc = Doc::starter();
        let mut inner = kinema_doc::Doc::starter().comps["main"].clone();
        inner.layers.truncate(1);
        if let Some(s) = inner.layers[0].solid.as_mut() {
            s.color = kinema_doc::Rgba::opaque(inner_colour[0], inner_colour[1], inner_colour[2]);
        }
        doc.comps.insert("inner".into(), inner);
        doc.comps
            .get_mut("main")
            .unwrap()
            .layers
            .push(comp_layer("nest", "inner"));
        doc
    }

    #[test]
    fn editing_a_nested_comp_changes_the_frames_that_show_it() {
        let a = with_nested([10, 20, 30]);
        let b = with_nested([200, 20, 30]);
        // The comp layer's own JSON is identical in both; only the comp it names differs.
        assert_ne!(
            hash_frame(&a, "main", 10, "v"),
            hash_frame(&b, "main", 10, "v"),
            "a stale hash here would serve old pixels from a cache"
        );
    }

    #[test]
    fn a_nested_comp_changes_nothing_while_its_layer_is_not_on_screen() {
        let mut a = with_nested([10, 20, 30]);
        let mut b = with_nested([200, 20, 30]);
        for d in [&mut a, &mut b] {
            let l = d.comps.get_mut("main").unwrap().layers.last_mut().unwrap();
            l.start = 3.0;
        }
        assert_eq!(
            hash_frame(&a, "main", 10, "v"),
            hash_frame(&b, "main", 10, "v")
        );
        assert_ne!(
            hash_frame(&a, "main", 100, "v"),
            hash_frame(&b, "main", 100, "v")
        );
    }

    #[test]
    fn swapping_the_file_behind_an_image_changes_the_frame() {
        let make = |digest: &str| {
            let mut doc = Doc::starter();
            doc.assets.insert(
                "pic".into(),
                kinema_doc::Asset {
                    tier: None,
                    id: "pic".into(),
                    kind: "image".into(),
                    path: "assets/pic.png".into(),
                    digest: digest.into(),
                    licence: None,
                    compose: None,
                    media: None,
                },
            );
            let mut l = Doc::starter().comps["main"].layers[0].clone();
            l.id = "pic".into();
            l.kind = kinema_doc::LayerKind::Image;
            l.solid = None;
            l.source = Some("pic".into());
            l.duration = 5.0;
            doc.comps.get_mut("main").unwrap().layers.push(l);
            doc
        };
        assert_ne!(
            hash_frame(&make("aaaa"), "main", 10, "v"),
            hash_frame(&make("bbbb"), "main", 10, "v")
        );
        assert_eq!(
            hash_frame(&make("aaaa"), "main", 10, "v"),
            hash_frame(&make("aaaa"), "main", 10, "v")
        );
    }

    #[test]
    fn audio_layers_and_licences_do_not_change_a_frame() {
        let base = Doc::starter();
        let mut with_audio = Doc::starter();
        let mut l = Doc::starter().comps["main"].layers[0].clone();
        l.id = "vo".into();
        l.kind = kinema_doc::LayerKind::Audio;
        l.solid = None;
        l.duration = 5.0;
        with_audio.comps.get_mut("main").unwrap().layers.push(l);
        assert_eq!(
            hash_frame(&base, "main", 10, "v"),
            hash_frame(&with_audio, "main", 10, "v")
        );
    }
    #[test]
    fn layer_and_frame_hashes_differ() {
        let doc = Doc::starter();
        let l1 = hash_layer(&doc, "main", "title");
        let l2 = hash_layer(&doc, "main", "bg");
        assert_ne!(l1, l2);
        let f0 = hash_frame(&doc, "main", 0, "gpu");
        let f1 = hash_frame(&doc, "main", 1, "gpu");
        assert_ne!(f0, f1);
        assert_ne!(f0, hash_frame(&doc, "main", 0, "strict"));
    }

    fn video_with_ramp(end_src: f64) -> Doc {
        use kinema_doc::{Keyframe, LayerKind, MediaOpts, Prop};
        let mut doc = Doc::starter();
        doc.assets.insert(
            "clip".into(),
            kinema_doc::Asset {
                tier: None,
                id: "clip".into(),
                kind: "video".into(),
                path: "assets/clip.mp4".into(),
                digest: "aaaa".into(),
                licence: None,
                compose: None,
                media: None,
            },
        );
        let mut l = Doc::starter().comps["main"].layers[0].clone();
        l.id = "clip".into();
        l.kind = LayerKind::Video;
        l.solid = None;
        l.source = Some("clip".into());
        l.start = 0.0;
        l.duration = 5.0;
        l.media = Some(MediaOpts {
            time: Some(Prop::keyframed(
                vec![
                    Keyframe {
                        t: 0.0,
                        v: json!(0.0),
                    },
                    Keyframe {
                        t: 5.0,
                        v: json!(end_src),
                    },
                ],
                None,
            )),
            ..MediaOpts::default()
        });
        doc.comps.get_mut("main").unwrap().layers.push(l);
        doc
    }

    #[test]
    fn a_media_time_ramp_change_changes_only_the_frames_that_show_it() {
        let a = video_with_ramp(2.0);
        let b = video_with_ramp(3.0);
        let fps = a.fps.as_f64();
        let visible = (1.0 * fps) as u32;
        let hidden = (10.0 * fps) as u32;
        assert_ne!(
            hash_frame(&a, "main", visible, "v"),
            hash_frame(&b, "main", visible, "v")
        );
        assert_eq!(
            hash_frame(&a, "main", hidden, "v"),
            hash_frame(&b, "main", hidden, "v")
        );
        assert_eq!(
            hash_frame(&a, "main", visible, "v"),
            hash_frame(&video_with_ramp(2.0), "main", visible, "v")
        );
    }
}

#[cfg(test)]
mod compose_identity_tests {
    use super::*;
    use kinema_doc::{Asset, ComposeAsset, Layer, LayerKind, Op};

    /// A starter doc whose main comp shows one video-kind layer sampling a compose asset.
    fn doc_with_manifest(manifest_digest: &str) -> Doc {
        let mut doc = Doc::starter();
        doc.assets.insert(
            "shot".into(),
            Asset {
                tier: None,
                id: "shot".into(),
                kind: "compose".into(),
                path: "bake".into(),
                digest: String::new(),
                licence: None,
                compose: Some(ComposeAsset {
                    handles: 0,
                    entry: "apple.tsx".into(),
                    comp: "apple".into(),
                    props: Default::default(),
                    fps: 30.0,
                    frames: 6,
                    width: 320,
                    height: 180,
                    bake_dir: "bake".into(),
                    source_digest: "s".into(),
                    props_digest: "p".into(),
                    manifest_digest: manifest_digest.into(),
                    text_manifest_digest: String::new(),
                }),
                media: None,
            },
        );
        let mut layer: Layer = doc.comps["main"].layers[0].clone();
        layer.id = "shot".into();
        layer.kind = LayerKind::Video;
        layer.solid = None;
        layer.start = 0.0;
        layer.duration = 1.0;
        layer.source = Some("shot".into());
        doc.apply(&Op::InsertLayer {
            comp: "main".into(),
            index: None,
            layer: Box::new(layer),
            reason: "t".into(),
        })
        .unwrap();
        doc
    }

    #[test]
    fn a_re_bake_with_a_new_manifest_changes_every_frame_that_samples_it() {
        let a = doc_with_manifest("aaaa");
        let b = doc_with_manifest("bbbb");
        assert_ne!(
            hash_frame(&a, "main", 0, "v"),
            hash_frame(&b, "main", 0, "v")
        );
        assert_eq!(
            hash_frame(&a, "main", 0, "v"),
            hash_frame(&doc_with_manifest("aaaa"), "main", 0, "v")
        );
    }
}
