//! COMPOSE-STALE: a video layer samples a baked composition whose bake is missing, incomplete,
//! or no longer the one its asset recorded.
//!
//! This detector sees the document and the project folder. It does not read pixels and it runs
//! no process. It checks that the asset recorded a bake at all, that the bake's manifest.json is
//! there and still hashes to the manifest digest the asset recorded (a small JSON file, read
//! once per bake), and that every frame the asset names exists (file existence). When the bake
//! recorded a text manifest it checks that file the same way. A bake with no text digest is
//! "text unknown" and passes. It cannot see whether the composition's source has changed since
//! the bake: that needs `kc info` under Bun, so `kin compose bake` is the check for source edits.

use crate::Defect;
use kinema_doc::{ComposeAsset, Doc, LayerKind};
use serde_json::json;
use std::path::Path;

/// One COMPOSE-STALE defect per layer in `comp` that samples a compose asset whose bake is not
/// intact. Advisory: the remedy is the bake, which needs Bun and a browser, so nothing runs here.
pub fn compose_stale(doc: &Doc, comp: &str, project: &Path) -> Vec<Defect> {
    let mut out = Vec::new();
    let Ok(c) = doc.comp(comp) else {
        return out;
    };
    for l in &c.layers {
        if l.kind != LayerKind::Video {
            continue;
        }
        let Some(src) = l.source.as_deref() else {
            continue;
        };
        let Some(asset) = doc.assets.get(src) else {
            continue;
        };
        if asset.kind != "compose" {
            continue;
        }
        let Some(compose) = asset.compose.as_ref() else {
            continue;
        };
        let Some((reason, missing)) = stale_reason(project, compose) else {
            continue;
        };
        out.push(Defect {
            code: "COMPOSE-STALE",
            severity: "warn",
            comp: comp.into(),
            layer: Some(l.id.clone()),
            frame: None,
            evidence: json!({
                "asset": src,
                "bake_dir": compose.bake_dir,
                "reason": reason,
                "missing_frames": missing,
            }),
            hint: format!(
                "run `kin compose bake --project {} {src}` to bake the frames this layer samples",
                project.display()
            ),
            fix_op: None,
        });
    }
    out
}

/// Why the bake behind `compose` cannot be sampled as recorded, with the count of missing
/// frames where that is the reason. None when the bake is intact.
fn stale_reason(project: &Path, compose: &ComposeAsset) -> Option<(&'static str, u32)> {
    if compose.manifest_digest.is_empty() {
        return Some(("never-baked", 0));
    }
    let dir = project.join(&compose.bake_dir);
    let Ok(manifest) = std::fs::read(dir.join("manifest.json")) else {
        return Some(("manifest-missing", 0));
    };
    if blake3::hash(&manifest).to_hex().as_str() != compose.manifest_digest {
        return Some(("manifest-digest-changed", 0));
    }
    if !compose.text_manifest_digest.is_empty() {
        let Ok(text) = std::fs::read(dir.join(crate::text::TEXT_MANIFEST_FILE)) else {
            return Some(("text-manifest-missing", 0));
        };
        if blake3::hash(&text).to_hex().as_str() != compose.text_manifest_digest {
            return Some(("text-manifest-digest-changed", 0));
        }
    }
    let missing = (0..compose.frames)
        .filter(|i| !dir.join(format!("frame-{i:06}.png")).is_file())
        .count() as u32;
    (missing > 0).then_some(("frames-missing", missing))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_doc::{Asset, Layer, Op};

    fn compose_doc(bake_dir: &str, manifest_digest: &str, frames: u32) -> Doc {
        let mut doc = Doc::starter();
        doc.assets.insert(
            "shot".into(),
            Asset {
                tier: None,
                id: "shot".into(),
                kind: "compose".into(),
                path: bake_dir.into(),
                digest: String::new(),
                licence: None,
                compose: Some(ComposeAsset {
                    handles: 0,
                    entry: "apple.tsx".into(),
                    comp: "apple".into(),
                    props: Default::default(),
                    fps: 30.0,
                    frames,
                    width: 320,
                    height: 180,
                    bake_dir: bake_dir.into(),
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

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("kin-stale-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn an_intact_bake_is_quiet_and_a_missing_or_changed_one_is_named() {
        let project = scratch("project");
        let bake = "bake/shot";
        let dir = project.join(bake);
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = b"{\"frames\":[]}\n";
        std::fs::write(dir.join("manifest.json"), manifest).unwrap();
        std::fs::write(dir.join("frame-000000.png"), b"x").unwrap();
        let good = blake3::hash(manifest).to_hex().to_string();

        assert!(compose_stale(&compose_doc(bake, &good, 1), "main", &project).is_empty());

        let found = compose_stale(&compose_doc(bake, &good, 2), "main", &project);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, "COMPOSE-STALE");
        assert_eq!(found[0].evidence["reason"], "frames-missing");
        assert_eq!(found[0].evidence["missing_frames"], 1);
        assert!(
            found[0].hint.contains("kin compose bake"),
            "{}",
            found[0].hint
        );
        assert!(found[0].fix_op.is_none());

        let changed = compose_stale(&compose_doc(bake, "not-the-digest", 1), "main", &project);
        assert_eq!(changed[0].evidence["reason"], "manifest-digest-changed");

        let unbaked = compose_stale(&compose_doc(bake, "", 1), "main", &project);
        assert_eq!(unbaked[0].evidence["reason"], "never-baked");

        let gone = compose_stale(&compose_doc("bake/none", &good, 1), "main", &project);
        assert_eq!(gone[0].evidence["reason"], "manifest-missing");
        let _ = std::fs::remove_dir_all(&project);
    }
}
