//! `kin sim`: simulations baked on every core of the machine, for `simCache` in a scene.
//!
//! - `kin sim check <spec.json>`: names mistakes, and says how large and how long the run is.
//! - `kin sim run <spec.json> --out <dir> [--fps 24] [--seconds 4]`: one small file a frame and a
//!   `cache.json`. A finished run of the same spec is kept, unless `--again`.

use super::{get, io_err, positionals, usage, R};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;

const USAGE: &str = "kin sim check <spec.json> | run <spec.json> --out <dir> [--fps 24] [--seconds 4] [--again]";

fn err(code: &str, message: String, hint: &str) -> Value { json!({"ok": false, "code": code, "message": message, "hint": hint}) }

struct Plan { spec: Value, fps: f64, seconds: f64, warm: f64, mark: String }

fn load(argv: &[String], path: &str) -> Result<Plan, Value> {
    let p = Path::new(path);
    let text = fs::read_to_string(p).map_err(|e| io_err(p, &e))?;
    let mut spec: Value = serde_json::from_str(&text).map_err(|e| err("SIM-SPEC", format!("{path}: {e}"), "the spec is a JSON file with a `kind`"))?;
    let number = |flag: &str, key: &str, usual: f64| -> Result<f64, Value> {
        match get(argv, flag) { Some(v) => v.parse().map_err(|_| usage(&format!("{flag} is a number"))), None => Ok(spec.get(key).and_then(Value::as_f64).unwrap_or(usual)) }
    };
    let (fps, seconds, warm) = (number("--fps", "fps", 24.0)?, number("--seconds", "seconds", 4.0)?, number("--warm", "warm", 0.0)?);
    if !(fps > 0.0 && fps <= 1000.0 && seconds > 0.0 && seconds <= 600.0 && warm >= 0.0) { return Err(usage("fps is 1 to 1000, seconds up to 600, warm 0 or more")); }
    meshes(&mut spec, p.parent().unwrap_or(Path::new("")))?;
    let mark = blake3::hash(json!([env!("CARGO_PKG_VERSION"), kinema_sim::ROUND, spec, fps, seconds, warm]).to_string().as_bytes()).to_hex()[..24].to_string();
    Ok(Plan { spec, fps, seconds, warm, mark })
}

/// `{"mesh": {"file": "rock.obj"}}` anywhere in a spec becomes the points and faces of that file.
fn meshes(v: &mut Value, root: &Path) -> Result<(), Value> {
    match v {
        Value::Array(a) => a.iter_mut().try_for_each(|x| meshes(x, root)),
        Value::Object(o) => {
            if let Some(f) = o.get("mesh").and_then(|m| m.get("file")).and_then(Value::as_str) {
                let p = root.join(f);
                let text = fs::read_to_string(&p).map_err(|e| io_err(&p, &e))?;
                o.insert("mesh".into(), obj(&text).map_err(|e| err("SIM-MESH", format!("{}: {e}", p.display()), "save the closed mesh as a .obj file"))?);
                return Ok(());
            }
            o.values_mut().try_for_each(|x| meshes(x, root))
        }
        _ => Ok(()),
    }
}

fn obj(text: &str) -> Result<Value, String> {
    let (mut points, mut faces): (Vec<f32>, Vec<u32>) = (vec![], vec![]);
    for (n, l) in text.lines().enumerate() {
        let mut w = l.split_whitespace();
        match w.next() {
            Some("v") => { let p: Vec<f32> = w.take(3).filter_map(|x| x.parse().ok()).collect(); if p.len() != 3 { return Err(format!("line {} is not a point", n + 1)); } points.extend(p); }
            Some("f") => {
                let count = points.len() as i64 / 3;
                let i: Vec<u32> = w.map(|x| x.split('/').next().and_then(|s| s.parse::<i64>().ok()).map(|k| if k < 0 { count + k } else { k - 1 }).filter(|k| (0..count).contains(k)).map(|k| k as u32)).collect::<Option<_>>().ok_or(format!("line {} names a point that is not there", n + 1))?;
                for k in 1..i.len().saturating_sub(1) { faces.extend([i[0], i[k], i[k + 1]]); }
            }
            _ => {}
        }
    }
    if faces.is_empty() { return Err("no faces".into()); }
    Ok(json!({"points": points, "faces": faces}))
}

fn start(p: &Plan) -> Result<Box<dyn kinema_sim::Sim>, Value> { kinema_sim::open(&p.spec).map_err(|e| err("SIM-SPEC", e, "see `kin taste skill` for the simulation skills, each with a full example")) }

pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    match (pos.get(1).map(String::as_str), pos.get(2)) {
        (Some("check"), Some(p)) => check(argv, p),
        (Some("run"), Some(p)) => run(argv, p),
        _ => Err(usage(USAGE)),
    }
}

fn check(argv: &[String], path: &str) -> R {
    let p = load(argv, path)?;
    let mut s = start(&p)?;
    let size = s.size();
    let t = Instant::now();
    s.advance((0.5 / p.fps) as f32);
    let half = t.elapsed().as_secs_f64();
    let frames = (p.seconds * p.fps).round();
    Ok(json!({"ok": true, "kind": p.spec["kind"], "size": size, "frames": frames, "about_seconds": ((frames + p.warm * p.fps) * half * 2.0 * 10.0).round() / 10.0, "cores": kinema_sim::par::cores()}))
}

fn run(argv: &[String], path: &str) -> R {
    let out = PathBuf::from(get(argv, "--out").ok_or_else(|| usage("kin sim run needs --out <dir>"))?);
    let p = load(argv, path)?;
    let list = out.join("cache.json");
    let frames = (p.seconds * p.fps).round() as usize + 1;
    if !argv.iter().any(|a| a == "--again") {
        if let Some(old) = fs::read_to_string(&list).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            if old["mark"] == json!(p.mark) && old["done"] == true && (0..frames).all(|i| out.join(format!("{i:04}.ksf")).exists()) { return Ok(json!({"ok": true, "kept": true, "out": out, "frames": frames, "cache": old})); }
        }
    }
    let mut s = start(&p)?;
    fs::create_dir_all(&out).map_err(|e| io_err(&out, &e))?;
    // The list is there from the start, marked unfinished: a scene can already show the frames that are done.
    let about = |size: Value, done: bool| -> R {
        let v = json!({"schema": "kinema.sim/1", "kind": p.spec["kind"], "fps": p.fps, "frames": frames, "done": done, "mark": p.mark, "size": size, "low": p.spec["low"], "extent": p.spec["size"], "cell": p.spec["cell"]});
        fs::write(&list, format!("{v:#}\n")).map_err(|e| io_err(&list, &e))?;
        Ok(v)
    };
    about(s.size(), false)?;
    let t = Instant::now();
    s.advance(p.warm as f32);
    // Packing and writing happen beside the simulation; at most three frames wait.
    let (send, take) = mpsc::sync_channel::<(usize, kinema_sim::cache::Frame)>(3);
    let dir = out.clone();
    let writer = std::thread::spawn(move || -> Result<(u64, Value), String> {
        let (mut total, mut last) = (0, Value::Null);
        for (i, f) in take { let b = f.packed(); total += b.len() as u64; last = Value::Object(f.facts); let q = dir.join(format!("{i:04}.ksf")); fs::write(&q, b).map_err(|e| format!("{}: {e}", q.display()))?; }
        Ok((total, last))
    });
    for i in 0..frames {
        s.advance((p.warm + i as f64 / p.fps) as f32);
        if send.send((i, s.frame())).is_err() { break; }
        if i > 0 && i % 12 == 0 { eprintln!("{i}/{} frames, {:.0} s", frames - 1, t.elapsed().as_secs_f64()); }
    }
    drop(send);
    let (bytes, facts) = writer.join().map_err(|_| err("SIM-WRITE", "the writer stopped".into(), "check the disk"))?.map_err(|e| err("SIM-WRITE", e, "check the disk's free space"))?;
    let v = about(s.size(), true)?;
    Ok(json!({"ok": true, "out": out, "frames": frames, "took_seconds": (t.elapsed().as_secs_f64() * 10.0).round() / 10.0, "megabytes": (bytes as f64 / 1e5).round() / 10.0, "last": facts, "cache": v}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_is_written_and_kept() {
        let d = std::env::temp_dir().join(format!("kin-sim-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("box.obj"), "v 0 0 0\nv .4 0 0\nv .4 .4 0\nv 0 .4 0\nv 0 0 .4\nv .4 0 .4\nv .4 .4 .4\nv 0 .4 .4\nf 4 3 2 1\nf 5 6 7 8\nf 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf 4 1 5 8\n").unwrap();
        fs::write(d.join("s.json"), r#"{"kind":"liquid","low":[0,0,0],"size":[1,0.6,0.5],"cell":0.05,"seconds":0.2,"fps":20,"fill":[{"shape":{"form":{"mesh":{"file":"box.obj"}},"at":[0.02,0.02,0.02]}}]}"#).unwrap();
        let a = |c: &str| c.replace('@', d.to_str().unwrap()).split(' ').map(String::from).collect::<Vec<_>>();
        let r = cmd(&a("sim check @/s.json")).unwrap();
        assert!(r["size"]["drops"].as_u64().unwrap() > 3000, "{r}");
        let r = cmd(&a("sim run @/s.json --out @/c")).unwrap();
        assert_eq!((r["frames"].as_u64(), r["kept"].as_bool()), (Some(5), None));
        assert!(d.join("c/0004.ksf").exists());
        assert_eq!(cmd(&a("sim run @/s.json --out @/c")).unwrap()["kept"], true);
        assert!(cmd(&a("sim run @/s.json --out @/c --seconds 0.1")).unwrap()["kept"].is_null());
        fs::remove_dir_all(&d).unwrap();
    }
}
