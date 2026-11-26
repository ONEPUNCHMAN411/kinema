//! `kin asset damage`: the damage ledger (S18), so damage carries from shot to shot.
//!
//! - `kin asset damage <asset> <intact|damaged|destroyed> --at <seconds> [--impact x,y,z,r]...
//!   [--repair] [--note text] [--project p]` appends an entry to `<project>/damage.json`.
//! - `kin asset damage show [<asset>] [--at <seconds>]` lists the ledger, or the state of each asset
//!   at a time (impacts accumulate; the worst state holds until a `--repair` entry).
//!
//! The compose side reads the same file (`damageAt` in `packages/compose/src/three/damage.ts`) and
//! builds the wreck from it, so every shot of a film shows the same damage. `kin check`'s
//! DAMAGE-CONTINUITY reads it to accept intentional repairs.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

use super::{get, io_err, usage, R};

pub const LEDGER_FILE: &str = "damage.json";
pub const SCHEMA: &str = "kinema.damage/1";

fn project_dir(argv: &[String]) -> PathBuf {
    get(argv, "--project").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

pub fn load(project: &Path) -> Value {
    fs::read_to_string(project.join(LEDGER_FILE))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .filter(|v: &Value| v["schema"] == SCHEMA)
        .unwrap_or_else(|| json!({ "schema": SCHEMA, "entries": [] }))
}

fn rank(state: &str) -> Option<u8> {
    match state {
        "intact" => Some(0),
        "damaged" => Some(1),
        "destroyed" => Some(2),
        _ => None,
    }
}

/// The state of `asset` at `t` and the impacts so far: the same rule as compose's `damageAt`.
pub fn state_at(ledger: &Value, asset: &str, t: f64) -> (String, Vec<Value>) {
    let mut entries: Vec<&Value> = ledger["entries"]
        .as_array()
        .map(|a| a.iter().filter(|e| e["asset"] == asset && e["at"].as_f64().unwrap_or(f64::INFINITY) <= t).collect())
        .unwrap_or_default();
    entries.sort_by(|a, b| a["at"].as_f64().partial_cmp(&b["at"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
    let mut state = "intact".to_string();
    let mut impacts: Vec<Value> = Vec::new();
    for e in entries {
        let s = e["state"].as_str().unwrap_or("intact");
        let imp = e["impacts"].as_array().cloned().unwrap_or_default();
        if e["repair"] == true {
            state = s.to_string();
            impacts = imp;
            continue;
        }
        if rank(s) >= rank(&state) {
            state = s.to_string();
        }
        impacts.extend(imp);
    }
    (state, impacts)
}

fn parse_impact(s: &str) -> Option<Value> {
    let v: Vec<f64> = s.split(',').map(|p| p.trim().parse::<f64>()).collect::<Result<_, _>>().ok()?;
    if v.len() != 4 || v[3] <= 0.0 || v.iter().any(|x| !x.is_finite()) {
        return None;
    }
    Some(json!({ "at": [v[0], v[1], v[2]], "radius": v[3] }))
}

pub fn cmd(argv: &[String], pos: &[String]) -> R {
    let project = project_dir(argv);
    let mut ledger = load(&project);
    match pos.get(2).map(String::as_str) {
        None => Err(usage("kin asset damage <asset> <intact|damaged|destroyed> --at <s> [--impact x,y,z,r] [--repair], or kin asset damage show")),
        Some("show") => {
            if let Some(t) = get(argv, "--at") {
                let t: f64 = t.parse().map_err(|_| usage("--at takes seconds"))?;
                let mut assets: Vec<String> = ledger["entries"].as_array().map(|a| a.iter().filter_map(|e| e["asset"].as_str().map(str::to_string)).collect()).unwrap_or_default();
                assets.sort();
                assets.dedup();
                if let Some(only) = pos.get(3) {
                    assets.retain(|a| a == only);
                }
                let states: Vec<Value> = assets
                    .iter()
                    .map(|a| {
                        let (s, imp) = state_at(&ledger, a, t);
                        json!({ "asset": a, "state": s, "impacts": imp })
                    })
                    .collect();
                return Ok(json!({ "ok": true, "at": t, "assets": states }));
            }
            Ok(json!({ "ok": true, "ledger": project.join(LEDGER_FILE).display().to_string(), "entries": ledger["entries"] }))
        }
        Some(asset) => {
            let Some(state) = pos.get(3).filter(|s| rank(s).is_some()) else {
                return Err(usage("the state is intact, damaged or destroyed"));
            };
            let at: f64 = get(argv, "--at")
                .ok_or_else(|| usage("kin asset damage needs --at <seconds>: when in the film the damage happens"))?
                .parse()
                .map_err(|_| usage("--at takes seconds, e.g. --at 12.5"))?;
            let mut impacts = Vec::new();
            for (i, a) in argv.iter().enumerate() {
                if a == "--impact" {
                    let v = argv.get(i + 1).ok_or_else(|| usage("--impact takes x,y,z,radius"))?;
                    impacts.push(parse_impact(v).ok_or_else(|| usage("--impact takes x,y,z,radius in world units, radius above zero"))?);
                }
            }
            let repair = super::has(argv, "--repair");
            let (before, _) = state_at(&ledger, asset, at);
            if !repair && rank(state) < rank(&before) {
                return Err(json!({ "ok": false, "error": {
                    "code": "damage-goes-back",
                    "message": format!("`{asset}` is already {before} at {at} s; {state} would undo damage"),
                    "hint": "pass --repair if the film repairs it on purpose",
                    "fix_op": null, "doc": "docs/UPGRADE-PLAN.md#workstream-s" } }));
            }
            let mut entry = json!({ "asset": asset, "state": state, "at": at });
            if !impacts.is_empty() {
                entry["impacts"] = json!(impacts);
            }
            if repair {
                entry["repair"] = json!(true);
            }
            if let Some(note) = get(argv, "--note") {
                entry["note"] = json!(note);
            }
            if let Some(a) = ledger["entries"].as_array_mut() {
                a.push(entry.clone());
            }
            let path = project.join(LEDGER_FILE);
            fs::write(&path, format!("{}\n", serde_json::to_string_pretty(&ledger).unwrap_or_default())).map_err(|e| io_err(&path, &e))?;
            Ok(json!({ "ok": true, "ledger": path.display().to_string(), "entry": entry, "was": before }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) -> R {
        let mut argv: Vec<String> = vec!["asset".into(), "damage".into()];
        argv.extend(args.iter().map(|s| s.to_string()));
        argv.push("--project".into());
        argv.push(dir.display().to_string());
        let pos = super::super::positionals(&argv);
        cmd(&argv, &pos)
    }

    #[test]
    fn the_ledger_records_and_refuses_undoing_damage_without_a_repair() {
        let dir = std::env::temp_dir().join(format!("kin-damage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        run(&dir, &["tower", "damaged", "--at", "2", "--impact", "0,10,0,3"]).unwrap();
        run(&dir, &["tower", "destroyed", "--at", "5", "--impact", "1,8,0,6"]).unwrap();
        let err = run(&dir, &["tower", "intact", "--at", "7"]).unwrap_err();
        assert_eq!(err["error"]["code"], json!("damage-goes-back"));
        run(&dir, &["tower", "intact", "--at", "9", "--repair"]).unwrap();
        let ledger = load(&dir);
        let (s, imp) = state_at(&ledger, "tower", 6.0);
        assert_eq!(s, "destroyed");
        assert_eq!(imp.len(), 2);
        assert_eq!(state_at(&ledger, "tower", 10.0).0, "intact");
        let shown = run(&dir, &["show", "--at", "3"]).unwrap();
        assert_eq!(shown["assets"][0]["state"], json!("damaged"));
        assert!(run(&dir, &["tower", "damaged", "--at", "1", "--impact", "1,2,3"]).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
