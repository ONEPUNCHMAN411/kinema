//! LIGHT-SUN, LIGHT-KEY, LIGHT-EXPOSURE and LIGHT-ENV: whether a 3D scene is lit like a place.
//!
//! A three.js beat is authored as code that bakes to pixels, so nothing in the document describes
//! its lighting and nothing measured it. v3's skyline was an off-the-shelf Shanghai riverside HDR
//! mapped over a New York model, with no sun, no shadow and no bounce, and it read as a render
//! rather than a street. That is a measurable mistake, not a taste one.
//!
//! The scene spec is a small JSON file, one per 3D beat, under `assets/scenes/<name>.json`:
//!
//! ```json
//! {
//!   "scene": "avenue",
//!   "sky": { "model": "physical", "hdr": "assets/city/shanghai_riverside_2k.hdr", "turbidity": 3.0 },
//!   "sun": { "elevation_deg": 24.0, "azimuth_deg": 130.0, "intensity": 3.2, "colour": "#ffe9c4",
//!            "cast_shadow": true },
//!   "fill": { "kind": "bounce", "intensity": 0.35, "colour": "#c9d3e0" },
//!   "exposure": 0.0,
//!   "tone_mapping": "ACES"
//! }
//! ```
//!
//! The same file is what `kin blender` reads to build a Cycles scene, so the raster preview and the
//! path-traced final cannot drift apart: one spec, two renderers.
//!
//! The rules are physical. The sun cannot be below the horizon (elevation above 3 degrees), it must
//! cast a shadow (a key light with no shadow flattens a model), exposure must be inside the range a
//! camera has, and a scene must declare either a sky model or an HDR — a scene with neither is lit
//! by nothing, which is exactly how a model ends up looking like a sticker.

use crate::Defect;
use serde_json::{json, Value};
use std::path::Path;

/// Below this the sun is set: no key light, no direction, no shadow.
pub const MIN_SUN_ELEVATION_DEG: f64 = 3.0;
/// A camera exposure outside this range is not a look, it is a mistake.
pub const EXPOSURE_RANGE: [f64; 2] = [-4.0, 4.0];
/// A key light's intensity has to be a number and positive.
pub const MIN_KEY_INTENSITY: f64 = 0.05;

/// Every lighting defect in the project's scene specs.
pub fn light(project: &Path) -> Vec<Defect> {
    let mut out = Vec::new();
    let dir = project.join("assets").join("scenes");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return out;
    };
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "json").unwrap_or(false))
        .collect();
    paths.sort();
    for path in paths {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Ok(spec) = serde_json::from_slice::<Value>(&bytes) else {
            out.push(Defect {
                code: "LIGHT-SPEC",
                severity: "warn",
                comp: String::new(),
                layer: None,
                frame: None,
                evidence: json!({ "file": path.display().to_string() }),
                hint: format!(
                    "{} is not readable JSON; a scene spec is the file `kin blender` reads, so a broken one renders nothing",
                    path.display()
                ),
                fix_op: None,
            });
            continue;
        };
        let name = spec
            .get("scene")
            .and_then(Value::as_str)
            .unwrap_or_else(|| path.file_stem().and_then(|s| s.to_str()).unwrap_or("scene"))
            .to_string();
        out.extend(defects_for_spec(&name, &spec));
    }
    out
}

/// The rules themselves, over one parsed spec. Pure, so the tests call it directly.
pub fn defects_for_spec(name: &str, spec: &Value) -> Vec<Defect> {
    let mut out = Vec::new();
    let at = |code: &'static str, severity: &'static str, evidence: Value, hint: String| Defect {
        code,
        severity,
        comp: String::new(),
        layer: Some(name.to_string()),
        frame: None,
        evidence,
        hint,
        fix_op: None,
    };

    let sun = spec.get("sun");
    let elevation = sun
        .and_then(|s| s.get("elevation_deg"))
        .and_then(Value::as_f64);
    match elevation {
        None => out.push(at(
            "LIGHT-SUN",
            "error",
            json!({ "scene": name, "sun": Value::Null }),
            format!("`{name}` declares no sun; a key light with no direction is a headlamp"),
        )),
        Some(deg) if deg < MIN_SUN_ELEVATION_DEG => out.push(at(
            "LIGHT-SUN",
            "error",
            json!({ "scene": name, "elevation_deg": deg, "limit_deg": MIN_SUN_ELEVATION_DEG }),
            format!(
                "`{name}` puts the sun at {deg:.1} degrees, at or below the horizon; nothing casts a shadow, so every surface is lit by ambient"
            ),
        )),
        Some(_) => {}
    }

    let cast = sun
        .and_then(|s| s.get("cast_shadow"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let intensity = sun
        .and_then(|s| s.get("intensity"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    if !cast || intensity < MIN_KEY_INTENSITY {
        out.push(at(
            "LIGHT-KEY",
            "error",
            json!({ "scene": name, "cast_shadow": cast, "intensity": intensity, "limit": MIN_KEY_INTENSITY }),
            format!(
                "`{name}` has no shadow-casting key (cast_shadow {cast}, intensity {intensity}); a scene with no shadow reads as a sticker on a background"
            ),
        ));
    }

    let sky = spec.get("sky");
    let model = sky.and_then(|s| s.get("model")).and_then(Value::as_str);
    let hdr = sky.and_then(|s| s.get("hdr")).and_then(Value::as_str);
    if model.is_none() && hdr.is_none() {
        out.push(at(
            "LIGHT-ENV",
            "error",
            json!({ "scene": name, "sky": Value::Null }),
            format!("`{name}` has no sky model and no HDR; a scene lit by nothing has no bounce light either"),
        ));
    }

    let exposure = spec.get("exposure").and_then(Value::as_f64).unwrap_or(0.0);
    if !(EXPOSURE_RANGE[0]..=EXPOSURE_RANGE[1]).contains(&exposure) {
        out.push(at(
            "LIGHT-EXPOSURE",
            "warn",
            json!({ "scene": name, "exposure": exposure, "range": EXPOSURE_RANGE }),
            format!(
                "`{name}` sets exposure {exposure:+.1}, outside the {:.0} to {:.0} a camera has; the grade will not save it",
                EXPOSURE_RANGE[0], EXPOSURE_RANGE[1]
            ),
        ));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(sun: Value, sky: Value, exposure: f64) -> Value {
        json!({
            "scene": "avenue",
            "sun": sun,
            "sky": sky,
            "exposure": exposure,
            "tone_mapping": "ACES",
        })
    }

    #[test]
    fn a_lit_scene_is_quiet() {
        let s = spec(
            json!({ "elevation_deg": 24.0, "azimuth_deg": 130.0, "intensity": 3.2, "cast_shadow": true }),
            json!({ "model": "physical", "turbidity": 3.0 }),
            0.0,
        );
        assert!(defects_for_spec("avenue", &s).is_empty());
    }

    #[test]
    fn a_sun_below_the_horizon_is_an_error() {
        let s = spec(
            json!({ "elevation_deg": -4.0, "intensity": 2.0, "cast_shadow": true }),
            json!({ "model": "physical" }),
            0.0,
        );
        let found = defects_for_spec("avenue", &s);
        let d = found.iter().find(|d| d.code == "LIGHT-SUN").expect("sun");
        assert_eq!(d.severity, "error");
        assert!(d.hint.contains("below the horizon"));
    }

    #[test]
    fn a_key_without_a_shadow_is_an_error() {
        let s = spec(
            json!({ "elevation_deg": 40.0, "intensity": 3.0, "cast_shadow": false }),
            json!({ "model": "physical" }),
            0.0,
        );
        assert!(defects_for_spec("avenue", &s)
            .iter()
            .any(|d| d.code == "LIGHT-KEY"));
    }

    #[test]
    fn a_scene_with_no_sky_is_an_error_and_a_wild_exposure_is_a_warning() {
        let s = spec(
            json!({ "elevation_deg": 30.0, "intensity": 2.0, "cast_shadow": true }),
            Value::Null,
            7.5,
        );
        let found = defects_for_spec("avenue", &s);
        assert!(found.iter().any(|d| d.code == "LIGHT-ENV"));
        let exposure = found.iter().find(|d| d.code == "LIGHT-EXPOSURE").expect("exposure");
        assert_eq!(exposure.severity, "warn");
    }

    #[test]
    fn a_readable_spec_on_disk_is_found_and_checked() {
        let dir = std::env::temp_dir().join(format!("kin-light-{}", std::process::id()));
        let scenes = dir.join("assets").join("scenes");
        std::fs::create_dir_all(&scenes).unwrap();
        std::fs::write(
            scenes.join("avenue.json"),
            serde_json::to_string(&spec(
                json!({ "elevation_deg": 1.0, "intensity": 0.0, "cast_shadow": false }),
                Value::Null,
                0.0,
            ))
            .unwrap(),
        )
        .unwrap();
        let found = light(&dir);
        assert!(found.iter().any(|d| d.code == "LIGHT-SUN"), "{found:#?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_shared_fixture_is_a_lit_scene() {
        // The same file the three.js preset test applies to a THREE.Scene: one spec, two renderers.
        let bytes = include_bytes!("../assets/scenes/avenue.json");
        let spec: Value = serde_json::from_slice(bytes).expect("the shared fixture is JSON");
        let found = defects_for_spec("avenue", &spec);
        assert!(found.is_empty(), "the fixture should be a lit scene: {found:#?}");
    }
}
