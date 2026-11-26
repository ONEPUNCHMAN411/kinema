//! `kin render queue <queue.json>`: a resumable local render queue.
//!
//! Shots are split into 24-frame chunks. One chunk runs per local worker, highest priority first.
//! A chunk with a valid manifest and matching frame hashes is skipped, so a crash costs only the
//! chunk in flight. A failing chunk is tried three times, then recorded as failed and the queue
//! moves on. `queue-progress.json` is rewritten after every chunk, and each shot's chunk
//! manifests are merged into `manifest.json` beside its frames.

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

pub const CHUNK_FRAMES: u32 = 24;
const ATTEMPTS: u32 = 3;

#[derive(Debug, Clone)]
pub struct Shot {
    pub id: String,
    pub entry: PathBuf,
    pub comp: String,
    pub start: u32,
    pub end: u32,
    pub tier: String,
    pub out: PathBuf,
    pub priority: i64,
}

#[derive(Debug, Clone)]
pub struct Job {
    pub shot_id: String,
    pub entry: PathBuf,
    pub comp: String,
    pub start: u32,
    pub end: u32,
    pub tier: String,
    pub out: PathBuf,
    pub priority: i64,
    pub worker: usize,
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub frame: u32,
    pub file: String,
    pub sha256: String,
    pub bytes: u64,
}

pub trait Runner: Sync {
    fn run_chunk(&self, job: &Job) -> Result<Vec<Frame>, String>;
}

impl<F> Runner for F
where
    F: Fn(&Job) -> Result<Vec<Frame>, String> + Sync,
{
    fn run_chunk(&self, job: &Job) -> Result<Vec<Frame>, String> {
        self(job)
    }
}

/// An error object in the CLI's normal shape.
fn typed(code: &'static str, message: impl Into<String>, hint: &'static str) -> Value {
    json!({
        "ok": false,
        "error": { "code": code, "message": message.into(), "hint": hint, "fix_op": null, "doc": "" }
    })
}

fn parse_frames(v: &Value) -> Option<(u32, u32)> {
    if let Some(s) = v.as_str() {
        let (a, b) = s.split_once('-')?;
        let a = a.trim().parse().ok()?;
        let b = b.trim().parse().ok()?;
        return Some((a, b));
    }
    if let Some(pair) = v.as_array() {
        if pair.len() == 2 {
            return Some((pair[0].as_u64()? as u32, pair[1].as_u64()? as u32));
        }
    }
    if let Some(o) = v.as_object() {
        return Some((o.get("start")?.as_u64()? as u32, o.get("end")?.as_u64()? as u32));
    }
    None
}

fn shots_from(v: &Value) -> Result<Vec<Shot>, Value> {
    let Some(list) = v.get("shots").and_then(Value::as_array) else {
        return Err(typed(
            "queue-bad",
            "the queue needs a `shots` array",
            "{\"workers\":2,\"shots\":[{\"id\":\"s1\",\"entry\":\"entry.tsx\",\"comp\":\"main\",\"frames\":\"0-47\",\"out\":\"renders/s1\"}]}",
        ));
    };
    let mut shots = Vec::new();
    for (i, item) in list.iter().enumerate() {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("shot-{i}"));
        let entry = item
            .get("entry")
            .and_then(Value::as_str)
            .ok_or_else(|| typed("queue-bad", format!("shot `{id}` has no `entry`"), "entry is the composition's entry module, e.g. packages/compose/examples/flagship-v3/entry.tsx"))?;
        let (start, end) = item
            .get("frames")
            .and_then(parse_frames)
            .ok_or_else(|| typed("queue-bad", format!("shot `{id}` has no valid `frames`"), "frames is \"a-b\", [a,b], or {start,end}"))?;
        if end < start {
            return Err(typed("queue-bad", format!("shot `{id}` ends before it starts"), "frames is an inclusive [start, end] range"));
        }
        let out = item
            .get("out")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("renders/{id}"));
        shots.push(Shot {
            id,
            entry: PathBuf::from(entry),
            comp: item
                .get("comp")
                .and_then(Value::as_str)
                .unwrap_or("main")
                .to_string(),
            start,
            end,
            tier: item
                .get("tier")
                .and_then(Value::as_str)
                .unwrap_or("raster")
                .to_string(),
            out: PathBuf::from(out),
            // Lower runs first. A shot with no priority runs after every prioritised one, so a
            // hero shot marked 1 is never queued behind unmarked shots.
            priority: item.get("priority").and_then(Value::as_i64).unwrap_or(i64::MAX),
        });
    }
    if shots.is_empty() {
        return Err(typed("queue-bad", "the queue has no shots", "add at least one shot"));
    }
    Ok(shots)
}

fn workers_from(v: &Value) -> usize {
    match v.get("workers") {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(1).max(1) as usize,
        Some(Value::Array(a)) => a.len().max(1),
        Some(Value::Object(o)) => o.len().max(1),
        _ => 1,
    }
}

fn resolve(base: &Path, p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    }
}

fn shot_manifest_path(out: &Path) -> PathBuf {
    out.join("manifest.json")
}

fn chunk_manifest_path(out: &Path, start: u32, end: u32) -> PathBuf {
    out.join("chunks").join(format!("chunk-{start:06}-{end:06}.json"))
}

fn frame_name(frame: u32) -> String {
    format!("frame-{frame:06}.png")
}

/// True when the chunk manifest lists every frame in the chunk and every file still hashes to the
/// recorded sha256.
fn chunk_is_complete(out: &Path, start: u32, end: u32) -> bool {
    let path = chunk_manifest_path(out, start, end);
    let Ok(text) = fs::read_to_string(&path) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    let Some(frames) = v.get("frames").and_then(Value::as_array) else {
        return false;
    };
    for frame in start..=end {
        let Some(rec) = frames
            .iter()
            .find(|f| f.get("frame").and_then(Value::as_u64) == Some(frame as u64))
        else {
            return false;
        };
        let Some(file) = rec.get("file").and_then(Value::as_str) else {
            return false;
        };
        let Some(want) = rec.get("sha256").and_then(Value::as_str) else {
            return false;
        };
        let Ok(bytes) = fs::read(out.join(file)) else {
            return false;
        };
        if sha256_hex(&bytes) != want {
            return false;
        }
    }
    true
}

fn write_chunk_manifest(job: &Job, frames: &[Frame]) -> Result<(), String> {
    let path = chunk_manifest_path(&job.out, job.start, job.end);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let value = json!({
        "shot": job.shot_id,
        "entry": job.entry.display().to_string(),
        "comp": job.comp,
        "tier": job.tier,
        "start": job.start,
        "end": job.end,
        "frames": frames.iter().map(|f| json!({ "frame": f.frame, "file": f.file, "sha256": f.sha256, "bytes": f.bytes })).collect::<Vec<_>>(),
    });
    let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn merge_shot_manifests(shots: &[Shot], frames: &[(String, Frame)], chunks: &[Value]) -> Result<(), String> {
    for shot in shots {
        let mut mine: Vec<&Frame> = frames
            .iter()
            .filter(|(id, _)| id == &shot.id)
            .map(|(_, f)| f)
            .collect();
        mine.sort_by_key(|f| f.frame);
        let chunk_list: Vec<&Value> = chunks
            .iter()
            .filter(|c| c.get("shot").and_then(Value::as_str) == Some(shot.id.as_str()))
            .collect();
        let value = json!({
            "shot": shot.id,
            "entry": shot.entry.display().to_string(),
            "comp": shot.comp,
            "tier": shot.tier,
            "frames": mine.iter().map(|f| json!({ "frame": f.frame, "file": f.file, "sha256": f.sha256, "bytes": f.bytes })).collect::<Vec<_>>(),
            "chunks": chunk_list,
        });
        let path = shot_manifest_path(&shot.out);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        fs::write(&path, serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(())
}

fn write_progress(path: &Path, queue_path: &Path, chunks: &[Value], total: usize) -> Result<(), String> {
    let done = chunks.iter().filter(|c| c.get("status").and_then(Value::as_str) == Some("done")).count();
    let skipped = chunks.iter().filter(|c| c.get("status").and_then(Value::as_str) == Some("skipped")).count();
    let failed = chunks.iter().filter(|c| c.get("status").and_then(Value::as_str) == Some("failed")).count();
    let value = json!({
        "ok": failed == 0,
        "queue": queue_path.display().to_string(),
        "total_chunks": total,
        "done": done,
        "skipped": skipped,
        "failed": failed,
        "remaining": total.saturating_sub(chunks.len()),
        "chunks": chunks,
    });
    fs::write(path, serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?)
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Run a parsed queue with an injected runner. Returns the queue report.
pub fn run_queue(queue_path: &Path, runner: &dyn Runner) -> Result<Value, Value> {
    let text = fs::read_to_string(queue_path)
        .map_err(|e| typed("queue-bad", format!("cannot read {}: {e}", queue_path.display()), "pass a JSON queue file"))?;
    let spec: Value = serde_json::from_str(&text)
        .map_err(|e| typed("queue-bad", format!("{} is not JSON: {e}", queue_path.display()), "the queue is JSON with a shots array"))?;
    let base = queue_path.parent().unwrap_or(Path::new("."));
    let mut shots = shots_from(&spec)?;
    for shot in &mut shots {
        shot.entry = resolve(base, &shot.entry);
        shot.out = resolve(base, &shot.out);
    }
    let workers = workers_from(&spec).min(
        shots
            .iter()
            .map(|s| ((s.end - s.start) / CHUNK_FRAMES + 1) as usize)
            .sum::<usize>(),
    );
    let progress_path = base.join("queue-progress.json");
    let mut jobs: Vec<Job> = Vec::new();
    for shot in &shots {
        let mut start = shot.start;
        while start <= shot.end {
            let end = (start + CHUNK_FRAMES - 1).min(shot.end);
            jobs.push(Job {
                shot_id: shot.id.clone(),
                entry: shot.entry.clone(),
                comp: shot.comp.clone(),
                start,
                end,
                tier: shot.tier.clone(),
                out: shot.out.clone(),
                priority: shot.priority,
                worker: 0,
            });
            start = end + 1;
        }
    }
    jobs.sort_by(|a, b| a.priority.cmp(&b.priority).then(a.shot_id.cmp(&b.shot_id)).then(a.start.cmp(&b.start)));
    let total = jobs.len();
    let mut completed: Vec<Value> = Vec::new();
    let mut all_frames: Vec<(String, Frame)> = Vec::new();
    let mut pending = VecDeque::new();
    for job in jobs {
        if chunk_is_complete(&job.out, job.start, job.end) {
            let text = fs::read_to_string(chunk_manifest_path(&job.out, job.start, job.end)).unwrap_or_default();
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if let Some(frames) = v.get("frames").and_then(Value::as_array) {
                for f in frames {
                    all_frames.push((
                        job.shot_id.clone(),
                        Frame {
                            frame: f.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32,
                            file: f.get("file").and_then(Value::as_str).unwrap_or("").to_string(),
                            sha256: f.get("sha256").and_then(Value::as_str).unwrap_or("").to_string(),
                            bytes: f.get("bytes").and_then(Value::as_u64).unwrap_or(0),
                        },
                    ));
                }
            }
            completed.push(json!({ "shot": job.shot_id, "start": job.start, "end": job.end, "status": "skipped" }));
        } else {
            pending.push_back(job);
        }
    }
    write_progress(&progress_path, queue_path, &completed, total).map_err(|e| typed("queue-io", e, "choose a writable queue directory"))?;

    let pending = Arc::new(Mutex::new(pending));
    let completed = Arc::new(Mutex::new(completed));
    let frames = Arc::new(Mutex::new(all_frames));
    let progress_path = Arc::new(progress_path);
    let queue_path = Arc::new(queue_path.to_path_buf());
    let worker_count = workers.max(1).min(total.max(1));

    std::thread::scope(|scope| {
        for worker in 0..worker_count {
            let pending = Arc::clone(&pending);
            let completed = Arc::clone(&completed);
            let frames = Arc::clone(&frames);
            let progress_path = Arc::clone(&progress_path);
            let queue_path = Arc::clone(&queue_path);
            scope.spawn(move || loop {
                let Some(mut job) = pending.lock().unwrap().pop_front() else {
                    break;
                };
                job.worker = worker + 1;
                let mut last_error = String::new();
                let mut attempts = 0;
                let mut ok: Option<Vec<Frame>> = None;
                while attempts < ATTEMPTS {
                    attempts += 1;
                    match runner.run_chunk(&job) {
                        Ok(records) => {
                            if let Err(e) = write_chunk_manifest(&job, &records) {
                                last_error = e;
                                continue;
                            }
                            ok = Some(records);
                            break;
                        }
                        Err(e) => last_error = e,
                    }
                }
                let mut done = completed.lock().unwrap();
                match ok {
                    Some(records) => {
                        let mut all = frames.lock().unwrap();
                        for rec in &records {
                            all.push((job.shot_id.clone(), rec.clone()));
                        }
                        done.push(json!({ "shot": job.shot_id, "start": job.start, "end": job.end,
                            "status": "done", "attempts": attempts, "worker": job.worker,
                            "frames": records.len() }));
                    }
                    None => {
                        done.push(json!({ "shot": job.shot_id, "start": job.start, "end": job.end,
                            "status": "failed", "attempts": attempts, "worker": job.worker,
                            "error": last_error }));
                    }
                }
                let _ = write_progress(&progress_path, &queue_path, &done, total);
            });
        }
    });

    let completed = Arc::try_unwrap(completed).ok().unwrap().into_inner().unwrap();
    let all_frames = Arc::try_unwrap(frames).ok().unwrap().into_inner().unwrap();
    merge_shot_manifests(&shots, &all_frames, &completed).map_err(|e| typed("queue-io", e, "choose a writable output directory"))?;
    write_progress(&progress_path, queue_path.as_ref(), &completed, total).map_err(|e| typed("queue-io", e, "choose a writable queue directory"))?;
    let failed = completed.iter().filter(|c| c["status"] == "failed").count();
    Ok(json!({
        "ok": failed == 0,
        "queue": queue_path.display().to_string(),
        "workers": worker_count,
        "total_chunks": total,
        "done": completed.iter().filter(|c| c["status"] == "done").count(),
        "skipped": completed.iter().filter(|c| c["status"] == "skipped").count(),
        "failed": failed,
        "chunks": completed,
        "progress": progress_path.display().to_string(),
    }))
}

/// The production runner: `bun packages/compose/bin/kc.ts render <entry> --comp <id> --frames a-b
/// --out <dir>`, then hash every frame the chunk promised. The tier is recorded, but the local kc
/// renders raster; it is not passed as a flag kc does not have.
struct KcRunner;

impl Runner for KcRunner {
    fn run_chunk(&self, job: &Job) -> Result<Vec<Frame>, String> {
        let bun = crate::compose::locate_bun(
            std::env::var_os("KINEMA_BUN"),
            std::env::var_os("PATH"),
        )
        .map_err(|e| e["error"]["message"].as_str().unwrap_or("bun missing").to_string())?;
        let kc = crate::compose::locate_kc()
            .map_err(|e| e["error"]["message"].as_str().unwrap_or("kc missing").to_string())?;
        fs::create_dir_all(&job.out).map_err(|e| format!("cannot create {}: {e}", job.out.display()))?;
        let output = Command::new(&bun)
            .arg(&kc)
            .arg("render")
            .arg(&job.entry)
            .arg("--comp")
            .arg(&job.comp)
            .arg("--frames")
            .arg(format!("{}-{}", job.start, job.end))
            .arg("--out")
            .arg(&job.out)
            .output()
            .map_err(|e| format!("could not start {}: {e}", bun.display()))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
        let mut records = Vec::new();
        for frame in job.start..=job.end {
            let name = frame_name(frame);
            let path = job.out.join(&name);
            let bytes = fs::read(&path).map_err(|e| format!("{} was not written: {e}", path.display()))?;
            records.push(Frame {
                frame,
                file: name,
                sha256: sha256_hex(&bytes),
                bytes: bytes.len() as u64,
            });
        }
        Ok(records)
    }
}

pub fn cmd(argv: &[String]) -> crate::R {
    let pos = super::positionals(argv);
    // Dispatched as `kin render queue <file>`, so the file follows the queue verb.
    let path = if pos.get(1).map(String::as_str) == Some("queue") {
        pos.get(2)
    } else {
        pos.get(1)
    };
    let Some(path) = path else {
        return Err(super::usage("kin render queue <queue.json>"));
    };
    run_queue(Path::new(path), &KcRunner)
}

// ---------------------------------------------------------------------------------------------
// SHA-256 (FIPS 180-4), local so the queue verifies kc's manifests without a new dependency.

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for block in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(v);
        }
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kin-queue-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_queue(dir: &Path, value: Value) -> PathBuf {
        let path = dir.join("queue.json");
        fs::write(&path, serde_json::to_string_pretty(&value).unwrap()).unwrap();
        path
    }

    fn good_runner(calls: &AtomicUsize) -> impl Fn(&Job) -> Result<Vec<Frame>, String> + Sync + '_ {
        move |job: &Job| {
            calls.fetch_add(1, Ordering::SeqCst);
            fs::create_dir_all(&job.out).unwrap();
            let mut out = Vec::new();
            for frame in job.start..=job.end {
                let name = frame_name(frame);
                let bytes = format!("frame {frame}").into_bytes();
                fs::write(job.out.join(&name), &bytes).unwrap();
                out.push(Frame {
                    frame,
                    file: name,
                    sha256: sha256_hex(&bytes),
                    bytes: bytes.len() as u64,
                });
            }
            Ok(out)
        }
    }

    #[test]
    fn sha256_matches_the_standard_vectors() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn resume_skips_chunks_whose_frames_still_match() {
        let dir = temp("resume");
        let path = write_queue(
            &dir,
            json!({ "shots": [{ "id": "s", "entry": "entry.tsx", "comp": "main", "frames": "0-47", "out": "out" }] }),
        );
        let calls = AtomicUsize::new(0);
        let first = run_queue(&path, &good_runner(&calls)).unwrap();
        assert_eq!(first["done"], 2);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        let calls = AtomicUsize::new(0);
        let second = run_queue(&path, &good_runner(&calls)).unwrap();
        assert_eq!(second["skipped"], 2);
        assert_eq!(second["done"], 0);
        assert_eq!(calls.load(Ordering::SeqCst), 0, "a complete chunk was rendered again");
        let manifest: Value = serde_json::from_str(&fs::read_to_string(dir.join("out/manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["frames"].as_array().unwrap().len(), 48);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failing_chunk_gets_three_attempts_then_is_reported() {
        let dir = temp("fail");
        let path = write_queue(
            &dir,
            json!({ "workers": 1, "shots": [{ "id": "s", "entry": "entry.tsx", "frames": "0-0", "out": "out" }] }),
        );
        let calls = AtomicUsize::new(0);
        let runner = |_: &Job| -> Result<Vec<Frame>, String> {
            calls.fetch_add(1, Ordering::SeqCst);
            Err("fake renderer failed".into())
        };
        let out = run_queue(&path, &runner).unwrap();
        assert_eq!(out["ok"], json!(false));
        assert_eq!(out["failed"], 1);
        assert_eq!(out["chunks"][0]["attempts"], 3);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn priority_one_runs_before_priority_two() {
        let dir = temp("priority");
        let path = write_queue(
            &dir,
            json!({ "workers": 1, "shots": [
                { "id": "late", "entry": "entry.tsx", "frames": "0-0", "out": "late", "priority": 2 },
                { "id": "first", "entry": "entry.tsx", "frames": "0-0", "out": "first", "priority": 1 }
            ]}),
        );
        let order = Mutex::new(Vec::new());
        let runner = |job: &Job| -> Result<Vec<Frame>, String> {
            order.lock().unwrap().push(job.shot_id.clone());
            fs::create_dir_all(&job.out).unwrap();
            let bytes = b"x".to_vec();
            fs::write(job.out.join(frame_name(job.start)), &bytes).unwrap();
            Ok(vec![Frame { frame: job.start, file: frame_name(job.start), sha256: sha256_hex(&bytes), bytes: 1 }])
        };
        run_queue(&path, &runner).unwrap();
        assert_eq!(&*order.lock().unwrap(), &["first".to_string(), "late".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unmarked_shot_runs_after_a_hero_shot() {
        let dir = temp("unmarked");
        let path = write_queue(
            &dir,
            json!({ "workers": 1, "shots": [
                { "id": "aaa-plain", "entry": "entry.tsx", "frames": "0-0", "out": "plain" },
                { "id": "zzz-hero", "entry": "entry.tsx", "frames": "0-0", "out": "hero", "priority": 1 }
            ]}),
        );
        let order = Mutex::new(Vec::new());
        let runner = |job: &Job| -> Result<Vec<Frame>, String> {
            order.lock().unwrap().push(job.shot_id.clone());
            fs::create_dir_all(&job.out).unwrap();
            let bytes = b"x".to_vec();
            fs::write(job.out.join(frame_name(job.start)), &bytes).unwrap();
            Ok(vec![Frame { frame: job.start, file: frame_name(job.start), sha256: sha256_hex(&bytes), bytes: 1 }])
        };
        run_queue(&path, &runner).unwrap();
        assert_eq!(&*order.lock().unwrap(), &["zzz-hero".to_string(), "aaa-plain".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }
}
