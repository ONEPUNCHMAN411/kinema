//! `kin sim`: simulations baked on every core of the machine, for `simCache` in a scene.
//!
//! - `kin sim check <spec.json>`: names mistakes, and says how large and how long the run is.
//! - `kin sim run <spec.json> --out <dir> [--fps 24] [--seconds 4]`: one small file a frame and a
//!   `cache.json`. A finished run of the same spec is kept, unless `--again`. `"retime": [[0, 0], [1, 1], [3, 1.4]]`
//!   in the spec plays the simulation slower or faster: at second 3 of the clip it is 1.4 seconds in.
//! - `kin sim vary <spec.json> --out <dir> --set seed=1,2,3 --set fill.0.velocity.0=1,2`: every combination, each
//!   in its own folder, two at a time. Look at all, keep one.

use super::{get, io_err, positionals, usage, R};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;

const USAGE: &str = "kin sim check <spec.json> | run <spec.json> --out <dir> [--fps 24] [--seconds 4] [--again] | vary <spec.json> --out <dir> --set <path>=<a>,<b>,... [--set ...] [--at-once 2]";

fn err(code: &str, message: String, hint: &str) -> Value { json!({"ok": false, "code": code, "message": message, "hint": hint}) }

struct Plan { spec: Value, fps: f64, seconds: f64, warm: f64, mark: String, retime: Vec<[f32; 2]> }
impl Plan {
    /// How far the simulation is at a second of the clip.
    fn moment(&self, t: f64) -> f64 { if self.retime.is_empty() { t } else { f64::from(kinema_sim::guide::keyed(&self.retime, t as f32)) } }
}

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
    let retime: Vec<[f32; 2]> = match spec.get("retime") { None => vec![], Some(v) => serde_json::from_value(v.clone()).map_err(|_| usage("retime is a list of [second of the clip, second of the simulation]"))? };
    if retime.windows(2).any(|w| w[1][0] <= w[0][0] || w[1][1] < w[0][1]) { return Err(usage("retime goes forward: a simulation cannot run backwards")); }
    Ok(Plan { spec, fps, seconds, warm, mark, retime })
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
        (Some("vary"), Some(p)) => vary(argv, p),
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
        s.advance((p.warm + p.moment(i as f64 / p.fps)) as f32);
        if send.send((i, s.frame())).is_err() { break; }
        if i > 0 && i % 12 == 0 { eprintln!("{i}/{} frames, {:.0} s", frames - 1, t.elapsed().as_secs_f64()); }
    }
    drop(send);
    let (bytes, facts) = writer.join().map_err(|_| err("SIM-WRITE", "the writer stopped".into(), "check the disk"))?.map_err(|e| err("SIM-WRITE", e, "check the disk's free space"))?;
    let v = about(s.size(), true)?;
    Ok(json!({"ok": true, "out": out, "frames": frames, "took_seconds": (t.elapsed().as_secs_f64() * 10.0).round() / 10.0, "megabytes": (bytes as f64 / 1e5).round() / 10.0, "last": facts, "cache": v}))
}

/// Put a value at a path such as `fill.0.velocity.1`.
fn set(v: &mut Value, path: &str, to: Value) -> Result<(), Value> {
    let mut at = v;
    let parts: Vec<&str> = path.split('.').collect();
    for (i, k) in parts.iter().enumerate() {
        let last = i + 1 == parts.len();
        at = match at {
            Value::Object(o) => { if !last && !o.contains_key(*k) { return Err(usage(&format!("--set {path}: there is no `{k}` in the spec"))); } o.entry((*k).to_string()).or_insert(Value::Null) }
            Value::Array(a) => { let n = a.len(); k.parse::<usize>().ok().and_then(|j| a.get_mut(j)).ok_or_else(|| usage(&format!("--set {path}: `{k}` is not one of the {n} there")))? }
            _ => return Err(usage(&format!("--set {path}: nothing inside `{}`", parts[..i].join(".")))),
        };
    }
    *at = to;
    Ok(())
}

fn vary(argv: &[String], path: &str) -> R {
    let out = PathBuf::from(get(argv, "--out").ok_or_else(|| usage("kin sim vary needs --out <dir>"))?);
    let sets: Vec<(String, Vec<Value>)> = argv.iter().zip(argv.iter().skip(1)).filter(|(a, _)| *a == "--set").map(|(_, v)| { let (k, l) = v.split_once('=').ok_or_else(|| usage("--set is <path>=<a>,<b>"))?; Ok((k.to_string(), l.split(',').map(|x| serde_json::from_str(x).unwrap_or_else(|_| json!(x))).collect())) }).collect::<Result<_, Value>>()?;
    if sets.is_empty() { return Err(usage(USAGE)); }
    let base = fs::read_to_string(path).map_err(|e| io_err(Path::new(path), &e))?;
    let base: Value = serde_json::from_str(&base).map_err(|e| err("SIM-SPEC", format!("{path}: {e}"), "the spec is a JSON file with a `kind`"))?;
    let mut all: Vec<(String, Value)> = vec![(String::new(), base)];
    for (k, l) in &sets { let mut next = Vec::new(); for (name, v) in &all { for x in l { let mut w = v.clone(); set(&mut w, k, x.clone())?; let short = k.rsplit('.').find(|p| p.parse::<usize>().is_err()).unwrap_or(k); next.push((format!("{name}{}{short}-{}", if name.is_empty() { "" } else { "_" }, x.to_string().replace(['"', ' '], "")), w)); } } all = next; }
    if all.len() > 64 { return Err(usage(&format!("{} runs are more than 64; set fewer values", all.len()))); }
    let together = get(argv, "--at-once").and_then(|v| v.parse::<usize>().ok()).unwrap_or(2).clamp(1, 16);
    let exe = std::env::current_exe().map_err(|e| err("SIM-VARY", e.to_string(), "run kin from its own file"))?;
    let cores = (kinema_sim::par::cores() / together).max(1);
    // The spec's files are looked up beside it, so the variants go there under hidden names.
    let near = Path::new(path).parent().unwrap_or(Path::new("")).to_path_buf();
    fs::create_dir_all(&out).map_err(|e| io_err(&out, &e))?;
    let (mut done, mut bad) = (Vec::new(), Vec::new());
    for part in all.chunks(together) {
        let mut running = Vec::new();
        for (name, v) in part {
            let f = near.join(format!(".{name}.vary.json"));
            fs::write(&f, v.to_string()).map_err(|e| io_err(&f, &e))?;
            let child = std::process::Command::new(&exe).args(["sim", "run"]).arg(&f).arg("--out").arg(out.join(name)).env("KINEMA_THREADS", cores.to_string()).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().map_err(|e| err("SIM-VARY", e.to_string(), "check that kin can be started"))?;
            running.push((name, f, child));
        }
        for (name, f, c) in running { let o = c.wait_with_output().map_err(|e| err("SIM-VARY", e.to_string(), "run it again"))?; let _ = fs::remove_file(&f); let said: Value = serde_json::from_slice(&o.stdout).unwrap_or(Value::Null); if said["ok"] == true { done.push(json!({"name": name, "out": out.join(name), "seconds": said["took_seconds"], "last": said["last"]})); } else { bad.push(json!({"name": name, "problem": said["message"]})); } }
    }
    Ok(json!({"ok": bad.is_empty(), "runs": done, "failed": bad}))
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
        // Slow motion: the clip's end is a third of the way in, so less water has moved.
        let mut v: Value = serde_json::from_str(&fs::read_to_string(d.join("s.json")).unwrap()).unwrap();
        set(&mut v, "fill.0.shape.at.1", json!(0.1)).unwrap();
        assert_eq!(v["fill"][0]["shape"]["at"][1], 0.1);
        assert!(set(&mut v, "fill.3.shape", json!(1)).is_err());
        let p = Plan { spec: v, fps: 24.0, seconds: 1.0, warm: 0.0, mark: String::new(), retime: vec![[0.0, 0.0], [1.0, 0.25]] };
        assert!((p.moment(0.5) - 0.125).abs() < 1e-6);
        fs::remove_dir_all(&d).unwrap();
    }
}
