//! `kin human`: people made from numbers.
//!
//! - `make <spec.json> -o hero.glb`: a body with face, skin, eyes, hair, clothes, skeleton and face shapes. Every
//!   number has a default, so `{}` is a person. Scenes load it with `useHuman` or `useFigure`.
//! - `list [features | clothes | hair | beards | eyes | brows]`: what a spec may name.

use super::{get, io_err, positionals, usage, R};
use kinema_human::{body, data::Data, hair, skin};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const USAGE: &str = "kin human make <spec.json> -o <hero.glb> | kin human list [features|clothes|hair|beards|eyes|brows]";
fn err(code: &str, message: String, hint: &str) -> Value { json!({"ok": false, "error": {"code": code, "message": message, "hint": hint, "fix_op": null, "doc": "kin skills show people"}}) }
pub fn home() -> PathBuf { std::env::var_os("KINEMA_HUMAN").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default()).join(".kinema").join("human")) }
fn open() -> Result<Data, Value> { let at = home(); Data::open(&at).map_err(|e| err("HUMAN-DATA", format!("the public-domain body data is not in {}: {e}", at.display()), "it needs four folders: base (src/mpfb/data of github.com/makehumancommunity/mpfb2), assets (makehuman_system_assets_cc0.zip), face (faceunits01 pack) and visemes (visemes02 pack), the packs from files2.makehumancommunity.org/asset_packs")) }
pub fn cmd(argv: &[String]) -> R {
    let p = positionals(argv); let p: Vec<String> = p.into_iter().skip(1).collect();
    match p.first().map(|s| s.as_str()) {
        Some("make") => {
            let f = p.get(1).ok_or_else(|| usage(USAGE))?; let out = get(argv, "-o").or_else(|| get(argv, "--out")).ok_or_else(|| usage("-o names the .glb"))?;
            let t = if f.trim_start().starts_with('{') { f.to_string() } else { fs::read_to_string(f).map_err(|e| io_err(Path::new(f), &e))? };
            let s: body::Spec = serde_json::from_str(&t).map_err(|e| err("HUMAN-SPEC", format!("{f}: {e}"), "kin skills show people lists the fields"))?;
            let d = open()?; let m = kinema_human::make(&d, &s).map_err(|e| err("HUMAN-SPEC", e, "kin human list names what there is"))?;
            if let Some(dir) = Path::new(out).parent() { fs::create_dir_all(dir).ok(); } fs::write(out, &m.glb).map_err(|e| io_err(Path::new(out), &e))?;
            Ok(json!({"ok": true, "file": out, "bytes": m.glb.len(), "about": m.about}))
        }
        Some("list") => {
            let what = p.get(1).map_or("all", |s| s.as_str()); let d = open()?;
            let feats = || body::features(&d).map(|m| m.into_iter().fold(serde_json::Map::new(), |mut a, (k, v)| { a.entry(v.0).or_insert_with(|| json!([])).as_array_mut().expect("a list").push(json!(k)); a })).map_err(|e| err("HUMAN-DATA", e, ""));
            let mut o = json!({"ok": true}); let all = what == "all";
            if all || what == "clothes" { o["clothes"] = json!(d.list("clothes")); } if all || what == "hair" { o["hair"] = json!({"cuts": hair::CUTS, "colours": hair::COLOURS.map(|c| c.0)}); } if all || what == "beards" { o["beards"] = json!(["stubble", "short", "full", "goatee", "moustache"]); } if all || what == "eyes" { o["eyes"] = json!(skin::EYE_COLOURS.map(|c| c.0)); } if all || what == "brows" { o["brows"] = json!(d.list("eyebrows")); } if all || what == "features" { o["features"] = Value::Object(feats()?); }
            if o.as_object().is_some_and(|m| m.len() < 2) { return Err(usage(USAGE)); } Ok(o)
        }
        _ => Err(usage(USAGE)),
    }
}
