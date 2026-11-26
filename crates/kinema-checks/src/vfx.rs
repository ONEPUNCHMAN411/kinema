//! VFX-LAYERS and VFX-NOLIGHT (UPGRADE-PLAN E6): an explosion made of too few layers, and fire with
//! no light of its own.
//!
//! The compose builders tag what they make (`tagVfx`, `packages/compose/src/three/vfxLayers.ts`), and
//! the canvases record each effect group's visible layers on bake sample frames (motion manifest
//! `coverage[].vfx`). Over the whole bake, per group:
//!
//! - **VFX-LAYERS** (warning): a group that contains a fireball or core is an explosion and needs
//!   at least `MIN_LAYERS` of the five kinds: core (core or fireball), smoke, embers (embers,
//!   sparks or particles), debris, and shock (shockwave or flash). A lone fireball reads as CG.
//! - **VFX-NOLIGHT** (warning): a group with fire (core, fireball, embers, sparks or beam) and no
//!   `light` layer on any sample. Fire that lights nothing around it looks pasted on.

use crate::Defect;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const MIN_LAYERS: usize = 5;

fn kind(layer: &str) -> Option<&'static str> {
    Some(match layer {
        "core" | "fireball" => "core",
        "smoke" | "volume" => "smoke",
        "embers" | "sparks" | "particles" => "embers",
        "debris" => "debris",
        "shockwave" | "flash" => "shock",
        _ => return None,
    })
}

pub fn vfx_defects(manifest: &Value, out: &mut Vec<Defect>) {
    let Some(entries) = manifest.get("coverage").and_then(Value::as_array) else {
        return;
    };
    let mut groups: BTreeMap<String, (BTreeSet<String>, u32)> = BTreeMap::new();
    for e in entries {
        let frame = e.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
        for g in e.get("vfx").and_then(Value::as_array).into_iter().flatten() {
            let name = g.get("group").and_then(Value::as_str).unwrap_or("vfx").to_string();
            let entry = groups.entry(name).or_insert_with(|| (BTreeSet::new(), frame));
            for l in g.get("layers").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                entry.0.insert(l.to_string());
            }
        }
    }
    for (group, (layers, first)) in groups {
        let kinds: BTreeSet<&str> = layers.iter().filter_map(|l| kind(l)).collect();
        let explosion = layers.contains("fireball") || layers.contains("core");
        if explosion && kinds.len() < MIN_LAYERS {
            let missing: Vec<&str> = ["core", "smoke", "embers", "debris", "shock"].into_iter().filter(|k| !kinds.contains(k)).collect();
            out.push(Defect {
                code: "VFX-LAYERS",
                severity: "warning",
                comp: String::new(),
                layer: None,
                frame: Some(first),
                evidence: json!({ "group": group, "layers": layers, "kinds": kinds, "missing": missing, "need": MIN_LAYERS }),
                hint: format!("explosion `{group}` has {} of {MIN_LAYERS} layer kinds; add {}", kinds.len(), missing.join(", ")),
                fix_op: None,
            });
        }
        let fire = ["core", "fireball", "embers", "sparks", "beam"].iter().any(|l| layers.contains(*l));
        if fire && !layers.contains("light") {
            out.push(Defect {
                code: "VFX-NOLIGHT",
                severity: "warning",
                comp: String::new(),
                layer: None,
                frame: Some(first),
                evidence: json!({ "group": group, "layers": layers }),
                hint: format!("`{group}` burns but lights nothing: add a light that moves and flickers with it (blastLight, the beam's light), tagged 'light'"),
                fix_op: None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(frames: &[(u32, &str, &[&str])]) -> Value {
        json!({ "coverage": frames.iter().map(|(f, g, l)| json!({ "frame": f, "objects": [], "vfx": [{ "group": g, "layers": l }] })).collect::<Vec<_>>() })
    }

    #[test]
    fn a_lone_fireball_warns_twice_and_a_full_blast_passes() {
        let mut out = Vec::new();
        vfx_defects(&manifest(&[(0, "blast", &["fireball"])]), &mut out);
        let codes: Vec<&str> = out.iter().map(|d| d.code).collect();
        assert_eq!(codes, vec!["VFX-LAYERS", "VFX-NOLIGHT"]);
        let mut out = Vec::new();
        vfx_defects(&manifest(&[(0, "blast", &["fireball", "light", "shockwave"]), (3, "blast", &["smoke", "embers", "debris"])]), &mut out);
        assert!(out.is_empty(), "{:?}", out.iter().map(|d| d.to_json()).collect::<Vec<_>>());
    }

    #[test]
    fn a_beam_needs_light_but_not_five_layers() {
        let mut out = Vec::new();
        vfx_defects(&manifest(&[(0, "laser", &["beam", "glow", "flare"])]), &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].code, "VFX-NOLIGHT");
    }
}
