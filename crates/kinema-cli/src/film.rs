//! `kin film`: pictures of the film renderer, traced without a browser.
//!
//! - `kin film cards`: the graphics cards that can trace.
//! - `kin film trace <folder of kc pack> [--samples n] [--gpu 0,1] [--memory-mb 1024] [--frames a-b]`: traces every packed frame that is
//!   not traced yet, on all cards at once; stopped, it goes on where it was. Finish with `kc render ... --traced <folder>`.
use super::{get, has, io_err, positionals, usage, R};
use kinema_gpu::film;
use serde_json::json;
use std::{fs, path::Path};

const USAGE: &str = "kin film cards | trace <folder of kc pack> [--samples n] [--gpu 0,1] [--memory-mb 1024] [--frames a-b] [--again]";
pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    match pos.get(1).map(|s| s.as_str()) {
        Some("cards") => Ok(json!({"ok": true, "cards": film::cards().iter().map(|(i, n, real)| json!({"gpu": i, "name": n, "real": real})).collect::<Vec<_>>()})),
        Some("trace") => trace(argv, Path::new(pos.get(2).ok_or_else(|| usage(USAGE))?)),
        _ => Err(usage(USAGE)),
    }
}
fn trace(argv: &[String], dir: &Path) -> R {
    let num = |k: &str| get(argv, k).map(|v| v.parse::<u64>().map_err(|_| usage(&format!("{k} is a whole number")))).transpose(); let cards = get(argv, "--gpu").map_or(Ok(vec![]), |v| v.split(',').map(|x| x.trim().parse().map_err(|_| usage("--gpu is numbers from kin film cards, such as 0,1"))).collect::<Result<Vec<usize>, _>>())?; let o = film::Options { samples: num("--samples")?.map(|n| n.clamp(1, 1 << 20) as u32), cards, memory: num("--memory-mb")?.unwrap_or(1024) << 20 };
    let range = get(argv, "--frames").map(|r| { let (a, b) = r.split_once('-').unwrap_or((r, r)); a.parse::<i64>().ok().zip(b.parse::<i64>().ok()).ok_or_else(|| usage("--frames is a number or a range such as 0-47")) }).transpose()?; let mut lists: Vec<(i64, std::path::PathBuf)> = fs::read_dir(dir).map_err(|e| io_err(dir, &e))?.filter_map(|e| { let p = e.ok()?.path(); let n = p.file_name()?.to_str()?.strip_prefix("frame-")?.strip_suffix(".json")?.parse().ok()?; Some((n, p)) }).filter(|(n, _)| range.is_none_or(|(a, b)| (a..=b).contains(n))).collect(); lists.sort(); if lists.is_empty() { return Err(usage(&format!("{} holds no packed frames; write them with kc pack", dir.display()))); }
    let mut out = vec![]; for (n, list) in &lists { let light = list.with_extension("light"); let note = list.with_extension("light.json"); if note.exists() && light.exists() && !has(argv, "--again") { out.push(json!({"frame": n, "already": true})); continue; }
        let last = std::sync::Mutex::new(-1i32); let t = film::trace(list, &o, &dir.join(".parts"), &|x| { let p = (x * 10.0) as i32; let mut l = last.lock().expect("lock"); if p > *l { *l = p; eprintln!("frame {n}: {}%", p * 10); } }).map_err(|e| json!({"ok": false, "error": e.to_json()}))?; let bytes: Vec<u8> = t.data.iter().flat_map(|v| v.to_le_bytes()).collect(); let tmp = light.with_extension("tmp"); fs::write(&tmp, bytes).and_then(|()| fs::rename(&tmp, &light)).map_err(|e| io_err(&light, &e))?; fs::write(&note, film::told(list, &t).map_err(|e| json!({"ok": false, "error": e.to_json()}))?.to_string()).map_err(|e| io_err(&note, &e))?; out.push(json!({"frame": n, "samples": t.samples, "seconds": (t.seconds * 100.0).round() / 100.0, "cards": t.cards, "strips_kept": t.kept})); }
    Ok(json!({"ok": true, "out": dir, "frames": out, "next": "kc render <entry> --comp <id> --frames ... --out <dir> --traced <this folder>"}))
}
