//! `kin film`: pictures of the film renderer, traced without a browser.
//!
//! - `kin film cards`: the graphics cards that can trace.
//! - `kin film trace <folder of kc pack> [--samples n] [--gpu 0,1] [--memory-mb 1024] [--frames a-b]`: traces every packed frame that is
//!   not traced yet, on all cards at once; stopped, it goes on where it was. Finish with `kc render ... --traced <folder>`.
//! - `kin film clean <exr/frame-%06d.exr> --frames a-b -o <out/frame-%06d.exr> [--reach 2] [--keep 0]`: takes the grain out of a traced film
//!   using the pictures before and after; needs `kc render --exr beauty,albedo,normal,depth,motion,noise` with `clean={false}`.
use super::{get, has, io_err, positionals, usage, R};
use kinema_comp::{calm, exr, graph::frame_path};
use kinema_gpu::film;
use serde_json::json;
use std::{fs, path::Path};

const USAGE: &str = "kin film cards | trace <folder of kc pack> [--samples n] [--gpu 0,1] [--memory-mb 1024] [--frames a-b] [--again] | clean <exr/frame-%06d.exr> --frames a-b -o <out/frame-%06d.exr> [--reach 2] [--keep 0]";
pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    match pos.get(1).map(|s| s.as_str()) {
        Some("cards") => Ok(json!({"ok": true, "cards": film::cards().iter().map(|(i, n, real)| json!({"gpu": i, "name": n, "real": real})).collect::<Vec<_>>()})),
        Some("trace") => trace(argv, Path::new(pos.get(2).ok_or_else(|| usage(USAGE))?)),
        Some("clean") => clean(argv, pos.get(2).ok_or_else(|| usage(USAGE))?),
        _ => Err(usage(USAGE)),
    }
}
fn clean(argv: &[String], pattern: &str) -> R {
    let out = get(argv, "-o").or_else(|| get(argv, "--out")).ok_or_else(|| usage(USAGE))?; let r = get(argv, "--frames").ok_or_else(|| usage("--frames is a range such as 0-47"))?; let (a, b) = r.split_once('-').unwrap_or((r, r)); let (a, b) = a.parse::<i64>().ok().zip(b.parse::<i64>().ok()).filter(|(a, b)| 0 <= *a && a <= b).ok_or_else(|| usage("--frames is a range such as 0-47"))?; let num = |k: &str, d: f64| get(argv, k).map_or(Ok(d), |v| v.parse::<f64>().map_err(|_| usage(&format!("{k} is a number")))); let s = calm::Settings { reach: num("--reach", 2.0)?.clamp(0.0, 6.0) as i64, keep: num("--keep", 0.0)?.clamp(0.0, 1.0) as f32, time: !has(argv, "--alone"), network: !has(argv, "--no-network") };
    let load = |t: i64| -> Result<Option<calm::Frame>, String> { if t < 0 { return Ok(None); } let f = frame_path(pattern, t)?; match fs::read(&f) { Ok(b) => calm::Frame::read(&exr::read(&b).map_err(|e| format!("{f}: {e}"))?).map(Some).map_err(|e| format!("{f}: {e}")), Err(_) if t < a || t > b => Ok(None), Err(e) => Err(format!("{f}: {e}")) } }; let fail = |e: String| json!({"ok": false, "code": "FILM-CLEAN", "message": e}); let began = std::time::Instant::now(); let mut c = calm::Calm::new(load, s).map_err(fail)?;
    for t in a..=b { let px = c.at(t).map_err(fail)?; let from = frame_path(pattern, t).map_err(fail)?; let mut e = exr::read(&fs::read(&from).map_err(|e| io_err(Path::new(&from), &e))?).map_err(fail)?; for (k, n) in ["R", "G", "B"].iter().enumerate() { e.channels.insert((*n).into(), px.iter().map(|v| v[k]).collect()); } if !has(argv, "--layers") { e.channels.retain(|k, _| ["R", "G", "B", "A"].contains(&k.as_str())); } let to = frame_path(out, t).map_err(fail)?; if let Some(d) = Path::new(&to).parent() { fs::create_dir_all(d).map_err(|e| io_err(d, &e))?; } fs::write(&to, exr::write(&e)).map_err(|e| io_err(Path::new(&to), &e))?; eprintln!("frame {t} clean"); }
    Ok(json!({"ok": true, "out": out, "frames": b - a + 1, "seconds": (began.elapsed().as_secs_f64() * 10.0).round() / 10.0}))
}
fn trace(argv: &[String], dir: &Path) -> R {
    let num = |k: &str| get(argv, k).map(|v| v.parse::<u64>().map_err(|_| usage(&format!("{k} is a whole number")))).transpose(); let cards = get(argv, "--gpu").map_or(Ok(vec![]), |v| v.split(',').map(|x| x.trim().parse().map_err(|_| usage("--gpu is numbers from kin film cards, such as 0,1"))).collect::<Result<Vec<usize>, _>>())?; let o = film::Options { samples: num("--samples")?.map(|n| n.clamp(1, 1 << 20) as u32), cards, memory: num("--memory-mb")?.unwrap_or(1024) << 20 };
    let range = get(argv, "--frames").map(|r| { let (a, b) = r.split_once('-').unwrap_or((r, r)); a.parse::<i64>().ok().zip(b.parse::<i64>().ok()).ok_or_else(|| usage("--frames is a number or a range such as 0-47")) }).transpose()?; let mut lists: Vec<(i64, std::path::PathBuf)> = fs::read_dir(dir).map_err(|e| io_err(dir, &e))?.filter_map(|e| { let p = e.ok()?.path(); let n = p.file_name()?.to_str()?.strip_prefix("frame-")?.strip_suffix(".json")?.parse().ok()?; Some((n, p)) }).filter(|(n, _)| range.is_none_or(|(a, b)| (a..=b).contains(n))).collect(); lists.sort(); if lists.is_empty() { return Err(usage(&format!("{} holds no packed frames; write them with kc pack", dir.display()))); }
    let mut out = vec![]; for (n, list) in &lists { let light = list.with_extension("light"); let note = list.with_extension("light.json"); if note.exists() && light.exists() && !has(argv, "--again") { out.push(json!({"frame": n, "already": true})); continue; }
        let last = std::sync::Mutex::new(-1i32); let t = film::trace(list, &o, &dir.join(".parts"), &|x| { let p = (x * 10.0) as i32; let mut l = last.lock().expect("lock"); if p > *l { *l = p; eprintln!("frame {n}: {}%", p * 10); } }).map_err(|e| json!({"ok": false, "error": e.to_json()}))?; let bytes: Vec<u8> = t.data.iter().flat_map(|v| v.to_le_bytes()).collect(); let tmp = light.with_extension("tmp"); fs::write(&tmp, bytes).and_then(|()| fs::rename(&tmp, &light)).map_err(|e| io_err(&light, &e))?; fs::write(&note, film::told(list, &t).map_err(|e| json!({"ok": false, "error": e.to_json()}))?.to_string()).map_err(|e| io_err(&note, &e))?; out.push(json!({"frame": n, "samples": t.samples, "seconds": (t.seconds * 100.0).round() / 100.0, "cards": t.cards, "strips_kept": t.kept})); }
    Ok(json!({"ok": true, "out": dir, "frames": out, "next": "kc render <entry> --comp <id> --frames ... --out <dir> --traced <this folder>"}))
}
