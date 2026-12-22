//! `kin audio chain | clean | room | stage | kit`: mixing, cleaning, rooms and the sound stage.
//!
//! - `chain <in> --steps <chain.json | name> -o out.wav`: EQ, compressors, de-esser, saturation, gate, limiter,
//!   reverb and cleaning, in order. `chain --show voice` prints a ready-made one to change.
//! - `clean <in> -o out.wav [--amount 12]`: clicks, mains hum and steady noise out.
//! - `room <room.json> --from x,y,z --ear x,y,z [--look x,y,z] [--layout stereo] -o ir.wav`: what a room answers.
//! - `stage <stage.json> -o mix.wav [--layout 5.1] [--objects master.wav]`: everything that sounds in a scene, at
//!   its place, heard by the camera.
//! - `transcribe <in> -o words.json [--model small.en] [--fetch]`: speech to text with a time for every word.
//! - `cut <words.json> [--text edited.txt] [--drop ums] [--pause 0.4] [--retakes] [--in talk.wav -o out.wav]`: edit a
//!   recording by its words.
//! - `score <score.json> -o music.wav [--midi m.mid] [--parts <folder>]`: a written score played by recorded instruments.
//! - `instruments [--fetch] [--dir <folder>]`: who can play.
//! - `kit <folder> [-o kit.json]`: sorts a folder of recorded hits by what they are made of.

use super::{audio_err, get, io_err, load_audio_any, looks_like_audio, positionals, usage, R};
use kinema_audio::{chain, players, room, score, speech, stage, surround, textedit, AudioError, Wav};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

const RATE: f64 = 48_000.0;

fn out(argv: &[String]) -> Option<&str> { get(argv, "-o").or_else(|| get(argv, "--out")) }
fn json_file(path: &str) -> Result<(Value, PathBuf), Value> { let p = Path::new(path); let t = fs::read_to_string(p).map_err(|e| io_err(p, &e))?; Ok((serde_json::from_str(&t).map_err(|e| json!({"ok": false, "code": "AUDIO-JSON", "message": format!("{path}: {e}"), "hint": "the file is not JSON"}))?, p.parent().unwrap_or(Path::new("")).to_path_buf())) }
fn save(path: &str, w: &Wav, bits: u16) -> Result<(), Value> { let b = kinema_audio::wavwrite::write_wav(w, bits).map_err(audio_err)?; let p = Path::new(path); if let Some(d) = p.parent() { let _ = fs::create_dir_all(d); } fs::write(p, b).map_err(|e| io_err(p, &e)) }
/// Reads sounds next to the JSON first, then as written; each only once.
fn loader(base: PathBuf) -> impl FnMut(&str) -> Result<Wav, AudioError> {
    let mut kept: HashMap<String, Wav> = HashMap::new();
    move |f: &str| {
        if let Some(w) = kept.get(f) { return Ok(w.clone()); }
        let p = [base.join(f), PathBuf::from(f)].into_iter().find(|p| p.is_file()).ok_or_else(|| AudioError { code: "audio-missing", message: format!("{f} is not there"), hint: "sound files are looked for next to the JSON file, then from the current folder" })?;
        let w = load_audio_any(&p).map_err(|e| AudioError { code: "audio-unreadable", message: format!("{f}: {}", e["error"]["message"].as_str().unwrap_or("cannot be decoded")), hint: "WAV, MP3, OGG, FLAC or AIFF" })?;
        kept.insert(f.to_string(), w.clone());
        Ok(w)
    }
}
fn place(argv: &[String], flag: &str) -> Result<Option<[f64; 3]>, Value> { match get(argv, flag) { None => Ok(None), Some(s) => { let v: Vec<f64> = s.split(',').filter_map(|v| v.trim().parse().ok()).collect(); v.try_into().map(Some).map_err(|_| usage(&format!("{flag} is x,y,z in metres"))) } } }

pub fn chain_cmd(argv: &[String]) -> R {
    if let Some(n) = get(argv, "--show") { return chain::preset(n).map(|c| json!({"ok": true, "name": n, "steps": c})).ok_or_else(|| usage(&format!("ready-made chains: {}", chain::PRESETS.join(", ")))); }
    let pos = positionals(argv);
    let (Some(file), Some(steps), Some(to)) = (pos.get(2), get(argv, "--steps"), out(argv)) else { return Err(usage("kin audio chain <in.wav> --steps <chain.json | voice | radio | telephone | next_room | underwater | bus | impact> -o <out.wav>  |  kin audio chain --show voice")) };
    let (steps, base) = if Path::new(steps).is_file() { json_file(steps)? } else if steps.trim_start().starts_with('[') { (serde_json::from_str(steps).map_err(|e| usage(&format!("--steps: {e}")))?, PathBuf::new()) } else { (json!(steps), PathBuf::new()) };
    run(file, to, &steps, base)
}
pub fn clean_cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let (Some(file), Some(to)) = (pos.get(2), out(argv)) else { return Err(usage("kin audio clean <in.wav> -o <out.wav> [--amount 12]")) };
    let amount: f64 = get(argv, "--amount").map_or(Ok(12.0), str::parse).map_err(|_| usage("--amount is dB, 6 light to 30 strong"))?;
    run(file, to, &json!([{"op": "declick"}, {"op": "dehum"}, {"op": "denoise", "amount": amount}]), PathBuf::new())
}
fn run(file: &str, to: &str, steps: &Value, base: PathBuf) -> R {
    let steps = chain::steps(steps).map_err(audio_err)?;
    let w = load_audio_any(Path::new(file))?;
    let rate = f64::from(w.sample_rate);
    let before = kinema_audio::integrated_lufs(&w);
    let (y, did) = chain::run(chain::planes(&w), rate, &steps, &mut loader(base)).map_err(audio_err)?;
    let y = chain::wav(&y, rate);
    save(to, &y, 24)?;
    Ok(json!({"ok": true, "file": to, "steps": did, "lufs_before": before, "lufs": kinema_audio::integrated_lufs(&y), "true_peak": kinema_audio::hear::true_peak_dbtp(&y)}))
}

pub fn room_cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let (Some(file), Some(from), Some(ear), Some(to)) = (pos.get(2), place(argv, "--from")?, place(argv, "--ear")?, out(argv)) else { return Err(usage("kin audio room <room.json> --from x,y,z --ear x,y,z [--look x,y,z] [--layout stereo|5.1|7.1|7.1.4|mono] -o <ir.wav>")) };
    let look = place(argv, "--look")?.unwrap_or([from[0] - ear[0], from[1] - ear[1], from[2] - ear[2]]);
    let layout = surround::Layout::parse(get(argv, "--layout").unwrap_or("stereo")).ok_or_else(|| usage("--layout is mono, stereo, headphones, 5.1, 7.1 or 7.1.4"))?;
    let (v, _) = json_file(file)?;
    let r: room::Room = serde_json::from_value(v).map_err(|e| usage(&format!("{file}: {e}")))?;
    let s = room::Shape::new(&r).map_err(|e| usage(&e))?;
    let (ir, note) = room::response(&s, from, ear, look, layout, r.rays, r.seconds, RATE);
    save(to, &chain::wav(&ir, RATE), 32)?;
    Ok(json!({"ok": true, "file": to, "room": note}))
}

pub fn stage_cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let (Some(file), Some(to)) = (pos.get(2), out(argv)) else { return Err(usage("kin audio stage <stage.json> -o <mix.wav> [--layout stereo|headphones|5.1|7.1|7.1.4] [--objects <master.wav>]")) };
    let (mut v, base) = json_file(file)?;
    if let Some(l) = get(argv, "--layout") { v["layout"] = json!(l); }
    let objects = get(argv, "--objects");
    if objects.is_some() { v["layout"] = json!("5.1"); }
    // A kit may be a file of its own.
    if let Some(list) = v["things"].as_array_mut() { for t in list { if let Some(k) = t["kit"].as_str().map(str::to_string) { let p = [base.join(&k), PathBuf::from(&k)].into_iter().find(|p| p.is_file()).ok_or_else(|| usage(&format!("the kit {k} is not there: kin audio kit <folder> -o {k}")))?; let (kit, kb) = json_file(&p.display().to_string())?; let mut m = kit["kit"].clone(); if let Some(o) = m.as_object_mut() { for f in o.values_mut().filter_map(Value::as_array_mut).flatten() { if let Some(s) = f.as_str().map(str::to_string) { if Path::new(&s).is_relative() { let q = kb.join(&s); let q = fs::canonicalize(&q).unwrap_or(q); *f = json!(q.display().to_string()); } } } } t["kit"] = m; } } }
    let s: stage::Stage = serde_json::from_value(v).map_err(|e| usage(&format!("{file}: {e}")))?;
    let d = stage::render(&s, RATE, &mut loader(base)).map_err(audio_err)?;
    save(to, &chain::wav(&d.mix, RATE), 24)?;
    let mut said = json!({"ok": true, "file": to, "stage": d.report});
    if let Some(o) = objects { let b = surround::object_master(&d.bed, &d.objects, RATE as u32); let p = Path::new(o); fs::write(p, &b).map_err(|e| io_err(p, &e))?; said["objects"] = json!({"file": o, "bed": "5.1", "objects": d.objects.iter().map(|x| x.0.name.clone()).collect::<Vec<_>>(), "note": "hits, beds and the room are in the bed; things with a path are objects"}); }
    Ok(said)
}

/// Words in file names and what they are made of.
const WORDS: [(&str, &[&str]); 15] = [
    ("wood", &["wood", "plank", "timber", "tree"]), ("metal", &["metal", "iron", "steel", "tin", "bell", "anvil", "sword"]), ("glass", &["glass", "bottle", "window"]), ("stone", &["stone", "rock", "concrete", "brick", "mining", "rubble", "debris"]),
    ("ceramic", &["plate", "ceramic", "cup", "tile", "porcelain"]), ("water", &["water", "splash", "drip", "drop"]), ("gravel", &["gravel", "pebble"]), ("dirt", &["dirt", "soil", "mud", "earth"]), ("grass", &["grass", "leaves", "leaf", "bush"]), ("snow", &["snow", "ice"]), ("sand", &["sand", "beach"]),
    ("carpet", &["carpet", "rug"]), ("soft", &["soft", "cloth", "pillow", "body", "flesh", "punch"]), ("plastic", &["plastic", "box", "cardboard"]), ("any", &["generic", "impact", "hit", "thud"]),
];
pub fn kit_cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let Some(dir) = pos.get(2) else { return Err(usage("kin audio kit <folder> [--only footstep] [-o <kit.json>]")) };
    let only = get(argv, "--only").map(str::to_lowercase);
    let mut kit: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut unsorted = Vec::new();
    let mut todo = vec![PathBuf::from(dir)];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).map_err(|e| io_err(&d, &e))?.flatten() {
            let p = e.path();
            if p.is_dir() { todo.push(p); continue; }
            if !looks_like_audio(&p) { continue; }
            let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
            if only.as_ref().is_some_and(|o| !name.contains(o)) { continue; }
            let full = fs::canonicalize(&p).unwrap_or(p).display().to_string();
            match WORDS.iter().find(|(_, w)| w.iter().any(|w| name.contains(w))) { Some((k, _)) => kit.entry((*k).to_string()).or_default().push(full), None => unsorted.push(name) }
        }
    }
    for v in kit.values_mut() { v.sort(); }
    if kit.is_empty() { return Err(usage(&format!("no sound in {dir} says what it is made of; name files like wood_1.wav or metal_heavy_2.ogg"))); }
    let body = json!({"kit": kit});
    if let Some(o) = out(argv) { let p = Path::new(o); fs::write(p, serde_json::to_string_pretty(&body).unwrap_or_default()).map_err(|e| io_err(p, &e))?; }
    Ok(json!({"ok": true, "file": out(argv), "sounds": kit.iter().map(|(k, v)| (k.clone(), v.len())).collect::<BTreeMap<_, _>>(), "unsorted": unsorted.len(), "kit": if out(argv).is_some() { Value::Null } else { json!(kit) }}))
}

/// Folder of a speech model: a path, or a name kept under ~/.kinema/models/whisper.
fn model(argv: &[String]) -> Result<PathBuf, Value> {
    let name = get(argv, "--model").unwrap_or("small.en");
    if Path::new(name).join("model.safetensors").is_file() { return Ok(PathBuf::from(name)); }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')) { return Err(usage(&format!("there is no model.safetensors in {name}"))); }
    let home = std::env::var("KINEMA_MODELS").map(PathBuf::from).or_else(|_| std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).map(|h| Path::new(&h).join(".kinema/models"))).map_err(|_| usage("no home folder; name the model with --model <folder>"))?;
    let dir = home.join("whisper").join(name);
    const FILES: [&str; 5] = ["config.json", "generation_config.json", "vocab.json", "added_tokens.json", "model.safetensors"];
    if FILES.iter().all(|f| dir.join(f).is_file()) { return Ok(dir); }
    if !argv.iter().any(|a| a == "--fetch") { return Err(json!({"ok": false, "error": {"code": "speech-no-model", "message": format!("the speech model {name} is not in {}", dir.display()), "hint": "add --fetch to download it once (base.en 290 MB, small.en 970 MB; open weights, Apache 2.0), or --model <folder>", "fix_op": null, "doc": "docs/AUDIO-SOURCING.md"}})); }
    fs::create_dir_all(&dir).map_err(|e| io_err(&dir, &e))?;
    for f in FILES {
        let to = dir.join(f);
        if to.is_file() { continue; }
        let part = dir.join(format!("{f}.part"));
        let ok = std::process::Command::new("curl").args(["-sSfL", "--retry", "3", "-o"]).arg(&part).arg(format!("https://huggingface.co/openai/whisper-{name}/resolve/main/{f}")).status().is_ok_and(|s| s.success());
        if !ok { return Err(usage(&format!("could not fetch {f} of whisper-{name}; names are tiny.en, base.en, small.en, medium.en, or without .en for all languages"))); }
        fs::rename(&part, &to).map_err(|e| io_err(&to, &e))?;
    }
    Ok(dir)
}

pub fn transcribe_cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let Some(file) = pos.get(2) else { return Err(usage("kin audio transcribe <recording> [-o words.json] [--srt out.srt] [--text out.txt] [--model small.en | <folder>] [--fetch] [--language en]")) };
    let w = load_audio_any(Path::new(file))?;
    let begun = std::time::Instant::now();
    let m = speech::Speech::open(&model(argv)?).map_err(audio_err)?;
    let (words, note) = m.transcribe(&w, get(argv, "--language")).map_err(audio_err)?;
    // The sound itself says where words begin and end; the recogniser may slide over a pause.
    let words = if note["language"].as_str().is_none_or(|l| l == "en") { let n = usize::from(w.channels.max(1)); let x: Vec<f64> = w.samples.chunks_exact(n).map(|c| c.iter().map(|v| f64::from(*v)).sum::<f64>() / n as f64).collect(); let said = kinema_audio::lips::align(&x, f64::from(w.sample_rate), &words, &dictionary()); kinema_audio::lips::retime(&words, &said) } else { words };
    let took = begun.elapsed().as_secs_f64();
    let text = lines(&words).iter().map(|l| l.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n");
    let put = |to: &str, s: String| -> Result<(), Value> { let p = Path::new(to); fs::write(p, s).map_err(|e| io_err(p, &e)) };
    let body = json!({"source": file, "seconds": note["seconds"], "language": note["language"], "words": speech::to_json(&words)});
    if let Some(o) = out(argv) { put(o, body.to_string())?; }
    if let Some(o) = get(argv, "--text") { put(o, text.clone() + "\n")?; }
    if let Some(o) = get(argv, "--srt") { put(o, srt(&words))?; }
    let unsure: Vec<Value> = words.iter().filter(|w| w.sure < 0.35).take(20).map(|w| json!({"text": w.text, "at": (w.from * 10.0).round() / 10.0})).collect();
    Ok(json!({"ok": true, "file": out(argv), "words": words.len(), "language": note["language"], "seconds": note["seconds"], "took_seconds": (took * 10.0).round() / 10.0, "text": if text.len() > 4000 { format!("{}...", text.chars().take(4000).collect::<String>()) } else { text }, "check_these": unsure}))
}
fn dictionary() -> kinema_audio::lips::Sounds { let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(std::path::PathBuf::from).unwrap_or_default(); kinema_audio::lips::Sounds::open(&home.join(".kinema/models/words/cmudict.dict")) }
pub fn lips_cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let Some(file) = pos.get(2) else { return Err(usage("kin audio lips <recording> [--words words.json] -o lips.json [--fps 60] [--model small.en]")) };
    let w = load_audio_any(Path::new(file))?;
    let words = match get(argv, "--words") { Some(f) => { let (v, _) = json_file(f)?; speech::from_json(&v).ok_or_else(|| usage(&format!("{f} is not what kin audio transcribe writes")))? } None => speech::Speech::open(&model(argv)?).map_err(audio_err)?.transcribe(&w, None).map_err(audio_err)?.0 };
    let fps: f64 = get(argv, "--fps").map_or(Ok(60.0), str::parse).ok().filter(|f| (12.0..=240.0).contains(f)).ok_or_else(|| usage("--fps goes from 12 to 240"))?;
    let n = usize::from(w.channels.max(1)); let x: Vec<f64> = w.samples.chunks_exact(n).map(|c| c.iter().map(|v| f64::from(*v)).sum::<f64>() / n as f64).collect(); let rate = f64::from(w.sample_rate);
    let dict = dictionary();
    let said = kinema_audio::lips::align(&x, rate, &words, &dict); if said.is_empty() { return Err(usage(&format!("no speech was found in {file}"))); }
    let words = kinema_audio::lips::retime(&words, &said); let to = out(argv).ok_or_else(|| usage("-o names the result"))?; let p = Path::new(to); fs::write(p, kinema_audio::lips::track(&said, &x, rate, fps, &words).to_string()).map_err(|e| io_err(p, &e))?;
    let sounds: Vec<String> = said.iter().filter(|s| !s.sound.is_empty()).take(40).map(|s| format!("{} {:.2}", s.sound, s.from)).collect();
    Ok(json!({"ok": true, "file": to, "words": words.len(), "sounds": said.iter().filter(|s| !s.sound.is_empty()).count(), "first": sounds.join(", "), "note": if dict.known() == 0 { "the pronouncing dictionary is not in ~/.kinema/models/words, so words were read by their spelling" } else { "" }}))
}
/// Lines of at most 42 letters that end where the speaker breathes.
fn lines(w: &[speech::Word]) -> Vec<Vec<&speech::Word>> { let mut out: Vec<Vec<&speech::Word>> = Vec::new(); for x in w { let new = out.last().is_none_or(|l| { let n: usize = l.iter().map(|w| w.text.chars().count() + 1).sum(); let b = l[l.len() - 1]; b.text.ends_with(['.', '?', '!']) || x.from - b.to > 0.7 || n + x.text.chars().count() > 42 }); if new { out.push(vec![x]); } else { out.last_mut().expect("a line").push(x); } } out }
fn srt(w: &[speech::Word]) -> String { let t = |s: f64| { let ms = (s * 1000.0).round() as u64; format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000) }; lines(w).iter().enumerate().map(|(i, l)| format!("{}\n{} --> {}\n{}\n\n", i + 1, t(l[0].from), t(l[l.len() - 1].to), l.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "))).collect() }

pub fn cut_cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let Some(file) = pos.get(2) else { return Err(usage("kin audio cut <words.json> [--text edited.txt] [--drop ums | \"word,word\"] [--pause 0.4] [--retakes] [--in talk.wav -o out.wav] [--plan cut.json] [--words after.json]")) };
    let (v, _) = json_file(file)?;
    let words = speech::from_json(&v).ok_or_else(|| usage(&format!("{file} is not what kin audio transcribe writes")))?;
    if words.is_empty() { return Err(usage("nobody says anything in there")); }
    let source = get(argv, "--in").map(|p| load_audio_any(Path::new(p))).transpose()?;
    let length = source.as_ref().map(Wav::duration).or_else(|| v["seconds"].as_f64()).unwrap_or(words[words.len() - 1].to + 0.5);
    let (order, missing) = match get(argv, "--text") { Some(p) => { let t = fs::read_to_string(p).map_err(|e| io_err(Path::new(p), &e))?; textedit::follow(&words, &t) } None => ((0..words.len()).collect(), vec![]) };
    let drop = get(argv, "--drop").map_or(vec![], |d| if d == "ums" { textedit::UMS.map(str::to_string).to_vec() } else { d.split(',').map(|s| s.trim().to_string()).collect() });
    let pause: f64 = get(argv, "--pause").map_or(Ok(0.0), str::parse).map_err(|_| usage("--pause is seconds"))?;
    let (keep, note) = textedit::cut(&words, &order, &textedit::Rules { pause, drop, retakes: argv.iter().any(|a| a == "--retakes"), ..Default::default() }, length);
    let after = textedit::moved(&words, &keep);
    let segments: Vec<Value> = keep.iter().map(|k| json!([(k.from * 1000.0).round() / 1000.0, (k.to * 1000.0).round() / 1000.0])).collect();
    let put = |to: &str, s: String| -> Result<(), Value> { let p = Path::new(to); fs::write(p, s).map_err(|e| io_err(p, &e)) };
    if let Some(o) = get(argv, "--plan") { put(o, json!({"source": v["source"], "keep": segments}).to_string())?; }
    if let Some(o) = get(argv, "--words") { put(o, json!({"seconds": note["seconds"], "words": speech::to_json(&after)}).to_string())?; }
    if let Some(o) = out(argv) { let w = source.ok_or_else(|| usage("--in names the recording to cut"))?; let r = f64::from(w.sample_rate); save(o, &chain::wav(&textedit::join(&chain::planes(&w), &keep, r), r), 24)?; }
    Ok(json!({"ok": true, "file": out(argv), "cut": note, "keep": if segments.len() > 60 { json!(segments.len()) } else { json!(segments) }, "never_said": missing, "text": after.iter().map(|w| w.text.clone()).collect::<Vec<_>>().join(" ").chars().take(1500).collect::<String>()}))
}

/// Folders with instruments: --dir, KINEMA_INSTRUMENTS, ~/.kinema/instruments.
fn orchestra(argv: &[String]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = super::get_all(argv, "--dir").into_iter().map(PathBuf::from).collect();
    if let Ok(d) = std::env::var("KINEMA_INSTRUMENTS") { out.push(d.into()); }
    if let Ok(h) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) { out.push(Path::new(&h).join(".kinema/instruments")); }
    out
}
pub fn instruments_cmd(argv: &[String]) -> R {
    let dirs = orchestra(argv);
    if argv.iter().any(|a| a == "--fetch") {
        let to = dirs.last().cloned().ok_or_else(|| usage("--dir names the folder to fetch into"))?;
        fs::create_dir_all(&to).map_err(|e| io_err(&to, &e))?;
        for (name, url) in [("VSCO-2-CE", "https://codeload.github.com/sgossner/VSCO-2-CE/tar.gz/refs/heads/SFZ"), ("VCSL", "https://codeload.github.com/sgossner/VCSL/tar.gz/refs/heads/sfz")] {
            if fs::read_dir(&to).is_ok_and(|r| r.flatten().any(|e| e.file_name().to_string_lossy().starts_with(name))) { continue; }
            let pack = to.join(format!("{name}.tar.gz"));
            let ok = std::process::Command::new("curl").args(["-sSfL", "--retry", "3", "-o"]).arg(&pack).arg(url).status().is_ok_and(|s| s.success()) && std::process::Command::new("tar").arg("xzf").arg(&pack).arg("-C").arg(&to).status().is_ok_and(|s| s.success());
            let _ = fs::remove_file(&pack);
            if !ok { return Err(usage(&format!("could not fetch {name}; get it from github.com/sgossner and pass --dir <folder>"))); }
        }
    }
    let all = players::shelf(&dirs);
    let ready: Vec<Value> = players::PLAYERS.iter().map(|p| { let how: Vec<&str> = p.1.iter().filter(|h| all.contains_key(h.1)).map(|h| h.0).collect(); let range = p.1.iter().find_map(|h| all.get(h.1)).and_then(|f| players::Instrument::open(f).ok()).map(|i| { let (a, b) = i.range(); format!("{} to {}", players::name_of(a), players::name_of(b)) }); json!({"play": p.0, "how": how, "range": range}) }).collect();
    let mut others: Vec<&String> = all.keys().filter(|k| !players::PLAYERS.iter().any(|p| p.1.iter().any(|h| h.1 == k.as_str()))).collect();
    others.sort();
    Ok(json!({"ok": true, "folders": dirs, "players": ready, "more": others, "hint": if all.is_empty() { Some("nothing here yet: --fetch gets VSCO 2 and VCSL, recorded and in the public domain (CC0), 6 GB on disk") } else { None }}))
}
pub fn score_cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let (Some(file), Some(to)) = (pos.get(2), out(argv)) else { return Err(usage("kin audio score <score.json> -o <music.wav> [--midi out.mid] [--parts <folder>] [--layout stereo|5.1|7.1.4] [--dir <instruments>]")) };
    let (mut v, _) = json_file(file)?;
    if let Some(l) = get(argv, "--layout") { v["layout"] = json!(l); }
    let s: score::Score = serde_json::from_value(v).map_err(|e| usage(&format!("{file}: {e}")))?;
    let read = |p: &Path| load_audio_any(p).map_err(|e| AudioError { code: "audio-unreadable", message: format!("{}: {}", p.display(), e["error"]["message"].as_str().unwrap_or("cannot be decoded")), hint: "a recording of the instrument is missing or broken" });
    let d = score::play(&s, &orchestra(argv), RATE, &read).map_err(audio_err)?;
    save(to, &chain::wav(&d.mix, RATE), 24)?;
    if let Some(m) = get(argv, "--midi") { fs::write(m, &d.midi).map_err(|e| io_err(Path::new(m), &e))?; }
    if let Some(p) = get(argv, "--parts") { for (n, x) in &d.parts { save(&format!("{p}/{}.wav", n.replace(' ', "-")), &chain::wav(&vec![x.clone()], RATE), 24)?; } }
    Ok(json!({"ok": true, "file": to, "score": d.report}))
}
