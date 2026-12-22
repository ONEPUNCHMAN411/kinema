//! `kin footage`: work on real shots. A shot is a video file or a folder of pictures.
//!
//! - `info <shot>`
//! - `camera <shot> -o camera.json [--fov 40] [--high 1.6] [--without shapes.json] [--check sheet.png]`: where the camera
//!   stood in every frame, for three.js (`footageCamera` in a scene), with points of the place.
//! - `track <shot> --at x,y [--frame n] [--size 21] -o track.json`: one point, also after it was hidden.
//! - `plane <shot> --quad x,y,x,y,x,y,x,y [--frame n] -o plane.json`: a flat thing with its perspective: signs, screens, walls.
//! - `steady <shot> -o <out> [--calm 0.7 | --lock] [--zoom 1.25]`
//! - `slow <shot> -o <out> --speed 0.25 | "0:1,1.5:0.2,3:1" [--shutter 180]`: frames in between are made, not repeated.
//! - `blur <shot> -o <out> [--shutter 180]`: motion blur a short shutter left out.
//! - `remove <shot> --shape shapes.json | --mask <folder> -o <out>`: takes something out of the shot.
//! - `plate <shot> [--shape shapes.json] -o plate.png`: the empty place, without what moves.
//! - `depth <shot> -o <folder> [--camera camera.json] [--normals]`: how far away everything is, as EXR (metres with a
//!   solved camera, else nearness) with a picture to look at.
//! - `clone <shot> --shape shapes.json --by dx,dy -o <out>`: paints over a place with another one nearby; shapes may follow a track.
//! - `match <shot>... --hero <shot> -o <folder> [--strength 0.9]`: brings the look of many shots to one, a grade file for each.
//! - `grain <shot>`: its grain as a node for the compositor, so added things carry the same.
//! - `larger <shot> -o <out> [--times 2|4]`: a sharper enlargement.
//! - `people <shot> -o people.json [--face] [--hands] [--body] [--calm 1]`: what a filmed person does, for a made one: shapes of
//!   the face, turns of the head, every finger joint, the whole body. All three when none is named.
//!
//! <out> is a folder of PNG files, or a name ending in .mp4. `--from a --to b` picks frames; long shots are worked in parts.

use super::{get, has, io_err, positionals, usage, R};
use kinema_footage::{flow, lin, look, mend, net, solve, steady, track, Colour, Plane};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const USAGE: &str = "kin footage info | camera | track | plane | steady | slow | blur | remove | plate | clone | match | grain | depth | people | place | larger <video or folder> -o <out>";
pub fn err(code: &str, message: String, hint: &str) -> Value { json!({"ok": false, "error": {"code": code, "message": message, "hint": hint, "fix_op": null, "doc": "kin skills show real-footage"}}) }
pub fn out(argv: &[String]) -> Result<&str, Value> { get(argv, "-o").or_else(|| get(argv, "--out")).ok_or_else(|| usage("-o names the result")) }

pub struct Shot { pub w: usize, pub h: usize, pub fps: f64, rate: (u32, u32), first: usize, frames: Vec<Vec<u8>> }
impl Shot {
    pub fn len(&self) -> usize { self.frames.len() }
    pub fn colour(&self, i: usize) -> Colour { Colour::from_rgba(self.w, self.h, &self.frames[i]) }
    pub fn grey(&self, i: usize) -> Plane { let f = &self.frames[i]; Plane { w: self.w, h: self.h, v: f.chunks_exact(4).map(|p| (0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2])) / 255.0).collect() } }
    pub fn load(argv: &[String], path: &str) -> Result<Shot, Value> {
        let p = Path::new(path);
        let num = |k: &str| get(argv, k).map(|v| v.parse::<usize>().map_err(|_| usage(&format!("{k} is a frame number")))).transpose();
        let (from, to) = (num("--from")?.unwrap_or(0), num("--to")?);
        let fps_flag = get(argv, "--fps").map(|v| v.parse::<f64>().map_err(|_| usage("--fps is a number"))).transpose()?;
        const MOST: usize = 9_000_000_000;
        let full = |w: usize, h: usize, n: usize| (w * h * 4 * n > MOST).then(|| err("FOOTAGE-LONG", format!("{n} frames of {w}x{h} do not fit in memory at once"), "work in parts with --from and --to"));
        if p.is_dir() {
            let mut files: Vec<PathBuf> = fs::read_dir(p).map_err(|e| io_err(p, &e))?.flatten().map(|e| e.path()).filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp"))).collect();
            files.sort();
            let files: Vec<PathBuf> = files.into_iter().skip(from).take(to.map_or(usize::MAX, |t| (t + 1).saturating_sub(from))).collect();
            if files.is_empty() { return Err(err("FOOTAGE-EMPTY", format!("no pictures in {path}"), "a folder of PNG or JPEG frames")); }
            let one = |p: &PathBuf| -> Result<kinema_media::Image, Value> { let b = fs::read(p).map_err(|e| io_err(p, &e))?; kinema_media::image::decode_image(&b).map_err(|e| err("FOOTAGE-READ", format!("{}: {}", p.display(), e.message), "PNG or JPEG")) };
            let a = one(&files[0])?;
            let (w, h) = (a.width as usize, a.height as usize);
            if let Some(e) = full(w, h, files.len()) { return Err(e); }
            let got: Vec<Result<Vec<u8>, Value>> = kinema_sim::par::map(files.len(), |i| { let m = one(&files[i])?; if (m.width as usize, m.height as usize) != (w, h) { return Err(err("FOOTAGE-SIZE", format!("{} is {}x{}, the first is {w}x{h}", files[i].display(), m.width, m.height), "all frames must be the same size")); } Ok(m.rgba) });
            let fps = fps_flag.unwrap_or(24.0);
            return Ok(Shot { w, h, fps, rate: ((fps * 1000.0).round() as u32, 1000), first: from, frames: got.into_iter().collect::<Result<_, _>>()? });
        }
        if !p.is_file() { return Err(err("FOOTAGE-MISSING", format!("{path} is not there"), "a video file or a folder of pictures")); }
        // The system's own reader where there is one, else ffmpeg.
        if let Ok(mut r) = kinema_media::video::VideoReader::open(p) {
            let i = r.info().clone();
            let (w, h) = (i.width as usize, i.height as usize);
            let fps = f64::from(i.fps.0) / f64::from(i.fps.1.max(1));
            let last = to.unwrap_or(usize::MAX).min(((i.duration_s * fps).round() as usize).saturating_sub(1));
            if let Some(e) = full(w, h, (last + 1).saturating_sub(from)) { return Err(e); }
            let mut frames = Vec::new();
            for k in from..=last { match r.frame_at((k as f64 + 0.5) / fps) { Ok(f) => frames.push(f.rgba), Err(_) => break } }
            if frames.is_empty() { return Err(err("FOOTAGE-EMPTY", format!("no frames in {path}"), "is it a video?")); }
            return Ok(Shot { w, h, fps, rate: i.fps, first: from, frames });
        }
        let probe = Command::new("ffprobe").args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,r_frame_rate:stream_side_data=rotation", "-of", "json"]).arg(p).output().map_err(|_| err("FOOTAGE-DECODER", "this system has no video decoder Kinema can use".into(), "install ffmpeg, or pass a folder of pictures"))?;
        let v: Value = serde_json::from_slice(&probe.stdout).unwrap_or(Value::Null);
        let s = &v["streams"][0];
        let (Some(mut w), Some(mut h)) = (s["width"].as_u64().map(|v| v as usize), s["height"].as_u64().map(|v| v as usize)) else { return Err(err("FOOTAGE-READ", format!("{path} has no picture in it"), "is it a video?")) };
        if s["side_data_list"].as_array().is_some_and(|l| l.iter().any(|d| d["rotation"].as_f64().is_some_and(|r| (r.abs() - 90.0).abs() < 1.0))) { std::mem::swap(&mut w, &mut h); }
        let rate = s["r_frame_rate"].as_str().and_then(|r| r.split_once('/')).and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))).unwrap_or((24, 1));
        let fps = f64::from(rate.0) / f64::from(rate.1.max(1));
        let mut c = Command::new("ffmpeg");
        c.args(["-v", "error", "-nostdin", "-i"]).arg(p).args(["-vf", &format!("select=gte(n\\,{from})"), "-vsync", "0"]);
        if let Some(t) = to { c.args(["-frames:v", &((t + 1).saturating_sub(from)).to_string()]); }
        let mut child = c.args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| err("FOOTAGE-DECODER", "ffmpeg cannot be started".into(), "install ffmpeg, or pass a folder of pictures"))?;
        let mut pipe = child.stdout.take().expect("piped");
        let mut frames = Vec::new();
        loop { let mut b = vec![0u8; w * h * 4]; if pipe.read_exact(&mut b).is_err() { break; } frames.push(b); if let Some(e) = full(w, h, frames.len()) { let _ = child.kill(); return Err(e); } }
        let _ = child.wait();
        if frames.is_empty() { return Err(err("FOOTAGE-EMPTY", format!("no frames read from {path}"), "check --from and --to")); }
        Ok(Shot { w, h, fps, rate, first: from, frames })
    }
}

/// Where new frames go.
enum Put { Folder(PathBuf, usize), Film(Box<dyn kinema_encode::Sink>, usize) }
impl Put {
    fn open(path: &str, w: usize, h: usize, rate: (u32, u32)) -> Result<Put, Value> {
        if path.to_ascii_lowercase().ends_with(".mp4") { let s = kinema_encode::VideoSpec { width: w as u32, height: h as u32, fps: rate, bitrate_kbps: 0, format: kinema_encode::Format::Sdr8 }; return kinema_encode::open(Path::new(path), &s, None, kinema_encode::Backend::Auto).map(|s| Put::Film(s, 0)).map_err(|e| json!({"ok": false, "error": e.to_json()})); }
        fs::create_dir_all(path).map_err(|e| io_err(Path::new(path), &e))?;
        Ok(Put::Folder(PathBuf::from(path), 0))
    }
    fn frame(&mut self, c: &Colour) -> Result<(), Value> {
        match self {
            Put::Folder(d, n) => { let f = d.join(format!("frame-{n:06}.png")); *n += 1; save(&f, c) }
            Put::Film(s, n) => { *n += 1; s.video_frame(&bytes(c, *n as u64)).map_err(|e| json!({"ok": false, "error": e.to_json()})) }
        }
    }
    fn done(self) -> Result<usize, Value> { match self { Put::Folder(_, n) => Ok(n), Put::Film(s, n) => s.finish().map(|_| n).map_err(|e| json!({"ok": false, "error": e.to_json()})) } }
}
/// 8 bits with a fine fixed noise, so soft skies do not band.
fn bytes(c: &Colour, f: u64) -> Vec<u8> { let w = c.w(); let mut o = Vec::with_capacity(w * c.h() * 4); for i in 0..c.c[0].v.len() { let (x, y) = ((i % w) as f64 + 5.588_238 * (f % 64) as f64, (i / w) as f64); let n = (52.982_918_9 * (0.067_110_56 * x + 0.005_837_15 * y).fract()).fract() as f32 - 0.5; for k in 0..3 { o.push((c.c[k].v[i] * 255.0 + n * 0.98).round().clamp(0.0, 255.0) as u8); } o.push(255); } o }
fn save(p: &Path, c: &Colour) -> Result<(), Value> { let mut b = Vec::new(); { let mut e = png::Encoder::new(&mut b, c.w() as u32, c.h() as u32); e.set_color(png::ColorType::Rgba); e.set_depth(png::BitDepth::Eight); e.set_compression(png::Compression::Fast); e.write_header().and_then(|mut w| w.write_image_data(&bytes(c, 0))).map_err(|e| usage(&e.to_string()))?; } fs::write(p, b).map_err(|e| io_err(p, &e)) }

/// Shapes as in the compositor's roto node, drawn as a mask; `wide` pixels are added all round.
struct Mask { shapes: Vec<kinema_comp::roto::Shape>, folder: Option<Vec<PathBuf>>, wide: f32, w: usize, h: usize, first: usize }
impl Mask {
    fn open(argv: &[String], s: &Shot, flag: &str) -> Result<Option<Mask>, Value> {
        let wide = get(argv, "--grow").map_or(Ok(3.0), str::parse::<f32>).map_err(|_| usage("--grow is pixels"))?;
        if let Some(f) = get(argv, flag) {
            let p = Path::new(f);
            let v: Value = serde_json::from_str(&fs::read_to_string(p).map_err(|e| io_err(p, &e))?).map_err(|e| err("FOOTAGE-SHAPE", format!("{f}: {e}"), "[{\"points\": [[x, y], ...]}] or with keys: [{\"frame\": 0, \"points\": [...]}]"))?;
            let list = v.as_array().cloned().or_else(|| v.get("shapes").and_then(Value::as_array).cloned()).unwrap_or_else(|| vec![v.clone()]);
            let base = p.parent().unwrap_or(Path::new("")).to_path_buf();
            let text = |n: &str| fs::read_to_string(base.join(n)).or_else(|_| fs::read_to_string(n)).map_err(|e| format!("{n}: {e}"));
            let shapes = list.iter().map(|s| kinema_comp::roto::Shape::load(s, &text)).collect::<Result<Vec<_>, _>>().map_err(|e| err("FOOTAGE-SHAPE", e, "a shape has points, or keys with a frame and points each; `follow` names a file from kin footage track or plane"))?;
            return Ok(Some(Mask { shapes, folder: None, wide, w: s.w, h: s.h, first: s.first }));
        }
        if let Some(d) = get(argv, "--mask") { let mut f: Vec<PathBuf> = fs::read_dir(d).map_err(|e| io_err(Path::new(d), &e))?.flatten().map(|e| e.path()).collect(); f.sort(); return Ok(Some(Mask { shapes: vec![], folder: Some(f), wide, w: s.w, h: s.h, first: s.first })); }
        Ok(None)
    }
    /// Frame counted in the whole shot.
    fn at(&self, i: usize) -> Result<Plane, Value> {
        let m = match &self.folder {
            Some(f) => { let p = f.get((self.first + i).min(f.len().saturating_sub(1))).ok_or_else(|| usage("the mask folder is empty"))?; let b = fs::read(p).map_err(|e| io_err(p, &e))?; let m = kinema_media::image::decode_image(&b).map_err(|e| err("FOOTAGE-READ", e.message, "PNG or JPEG"))?; let q = Plane { w: m.width as usize, h: m.height as usize, v: m.rgba.chunks_exact(4).map(|p| f32::from(p[0]) / 255.0 * f32::from(p[3]) / 255.0).collect() }; if (q.w, q.h) == (self.w, self.h) { q } else { q.resized(self.w, self.h) } }
            None => { let m = kinema_comp::roto::draw(&self.shapes, self.w, self.h, (self.first + i) as f64, 0.0); Plane { w: self.w, h: self.h, v: m.px.iter().map(|p| p[3]).collect() } }
        };
        if self.wide <= 0.0 { return Ok(m); }
        // Wider, with a soft rim outside the thing itself.
        let r = self.wide.ceil() as isize;
        let a = Plane::build(m.w, m.h, |x, y| (-r..=r).map(|i| m.at(x as isize + i, y as isize)).fold(0.0, f32::max));
        let b = Plane::build(m.w, m.h, |x, y| (-r..=r).map(|j| a.at(x as isize, y as isize + j)).fold(0.0, f32::max));
        let s = b.blur(1.2);
        Ok(Plane { w: m.w, h: m.h, v: b.v.iter().zip(&s.v).map(|(b, s)| if *b > 0.0 { (s * 1.6).min(1.0) } else { 0.0 }).collect() })
    }
}

pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let (Some(verb), Some(file)) = (pos.get(1), pos.get(2)) else { return Err(usage(USAGE)) };
    let begun = std::time::Instant::now();
    let mut r = match verb.as_str() {
        "info" => { let s = Shot::load(argv, file)?; Ok(json!({"ok": true, "size": [s.w, s.h], "fps": s.fps, "frames": s.len()})) }
        "camera" => camera(argv, file), "track" => point(argv, file), "plane" => plane(argv, file), "steady" => calm(argv, file), "slow" => slow(argv, file), "blur" => blur(argv, file), "remove" => remove(argv, file), "plate" => plate(argv, file), "depth" => depth(argv, file), "larger" => larger(argv, file), "clone" => clone_(argv, file), "match" => match_(argv, &pos[2..]), "grain" => grain(argv, file), "people" => people(argv, file), "place" => super::place::cmd(argv, file),
        _ => Err(usage(USAGE)),
    }?;
    r["took_seconds"] = json!((begun.elapsed().as_secs_f64() * 10.0).round() / 10.0);
    Ok(r)
}

fn people(argv: &[String], file: &str) -> R {
    use kinema_footage::people as who;
    let s = Shot::load(argv, file)?; let (f, h, b) = (has(argv, "--face"), has(argv, "--hands"), has(argv, "--body")); let all = !(f || h || b);
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default(); let dir = home.join(".kinema/models/capture");
    let mut w = who::Watcher::open(&dir, f || all, h || all, b || all).map_err(|e| err("FOOTAGE-NET", e, "three folders belong in ~/.kinema/models/capture: face_landmarker, hand_landmarker and pose_landmarker_heavy, the unpacked .task files from storage.googleapis.com/mediapipe-models"))?;
    let mut l: Vec<who::Seen> = (0..s.len()).map(|i| w.see(&who::Picture { w: s.w, h: s.h, rgba: &s.frames[i] })).collect();
    let amount = get(argv, "--calm").map_or(Ok(1.0), str::parse::<f32>).map_err(|_| usage("--calm is a number, 0 leaves the shiver in"))?; let raw = l.clone(); who::tidy(&mut l, s.fps as f32, amount);
    let r = |v: f32| (f64::from(v) * 10_000.0).round() / 10_000.0; let p3 = |p: &[f32; 3]| json!([r(p[0]), r(p[1]), r(p[2])]);
    let frames: Vec<Value> = l.iter().map(|x| { let mut o = json!({}); if let Some(f) = &x.face { o["face"] = json!({"shapes": f.shapes.iter().map(|v| r(*v)).collect::<Vec<_>>(), "head": f.head.iter().map(p3).collect::<Vec<_>>(), "at": [r(f.at[0]), r(f.at[1])], "wide": r(f.wide)}); } for h in &x.hands { o[if h.left { "left" } else { "right" }] = json!({"joints": h.joints.iter().map(p3).collect::<Vec<_>>(), "wrist": [r(h.wrist[0]), r(h.wrist[1])]}); } if let Some(b) = &x.body { o["body"] = json!({"joints": b.joints.iter().map(|(p, v)| json!([r(p[0]), r(p[1]), r(p[2]), r(*v)])).collect::<Vec<_>>(), "hips": [r(b.hips[0]), r(b.hips[1])], "tall": r(b.tall)}); } o }).collect();
    let to = out(argv)?; let p = Path::new(to); fs::write(p, json!({"kind": "people", "fps": s.fps, "size": [s.w, s.h], "shapes": who::SHAPES.to_vec(), "frames": frames}).to_string()).map_err(|e| io_err(p, &e))?;
    let n = |f: &dyn Fn(&who::Seen) -> bool| raw.iter().filter(|x| f(x)).count(); Ok(json!({"ok": true, "file": to, "frames": s.len(), "seen": {"face": n(&|x| x.face.is_some()), "left_hand": n(&|x| x.hands.iter().any(|h| h.left)), "right_hand": n(&|x| x.hands.iter().any(|h| !h.left)), "body": n(&|x| x.body.is_some())}}))
}

fn follow(s: &Shot, mask: Option<&Mask>, want: usize) -> Result<Vec<track::Trail>, Value> {
    let masks: Vec<Plane> = match mask { Some(m) => (0..s.len()).map(|i| m.at(i)).collect::<Result<_, _>>()?, None => vec![] };
    Ok(track::trails(s.len(), &mut |i| s.grey(i), want, &|f, x, y| masks.get(f).is_none_or(|m| m.get(x, y) < 0.01)))
}

fn camera(argv: &[String], file: &str) -> R {
    let to = out(argv)?;
    let s = Shot::load(argv, file)?;
    let mask = Mask::open(argv, &s, "--without")?;
    let trails = follow(&s, mask.as_ref(), if s.w > 1400 { 700 } else { 450 })?;
    let fov = get(argv, "--fov").map(|v| v.parse::<f64>().map_err(|_| usage("--fov is the angle of view from top to bottom, degrees"))).transpose()?;
    let c = solve::solve(&trails, s.len(), s.w, s.h, fov.map(|f| s.h as f64 / 2.0 / (f.to_radians() / 2.0).tan())).map_err(|e| err("FOOTAGE-CAMERA", e, "a shot needs detail and a moving camera; mask people and cars with --without shapes.json"))?;
    let high: f64 = get(argv, "--high").map_or(Ok(1.6), str::parse).map_err(|_| usage("--high is metres above the floor"))?;
    let w = c.world(high);
    let mut j = c.to_json(s.fps, &w);
    j["first"] = json!(s.first);
    fs::write(to, j.to_string()).map_err(|e| io_err(Path::new(to), &e))?;
    if let Some(p) = get(argv, "--check") { check(&s, &c, &w, p)?; }
    let found = c.cameras.iter().flatten().count();
    let place = |i: usize| c.cameras[i].map(|p| lin::scale(lin::apply(&w.turn, lin::sub(p.place(), w.middle)), w.scale));
    let way: f64 = (1..s.len()).filter_map(|i| Some(lin::len(lin::sub(place(i)?, place(i - 1)?)))).sum();
    let round = |v: f64| (v * 100.0).round() / 100.0;
    Ok(json!({"ok": true, "file": to, "frames": s.len(), "found": found, "points": c.points.len(), "off_px": round(c.off), "fov": j["fov"], "k1": j["k1"], "tripod": c.tripod, "floor": w.floor.is_some(), "travelled_m": round(way),
        "lens_sure": c.lens_sure, "judge": if c.off < 0.5 && found == s.len() && !c.lens_sure { "sticks, but the shot does not tell its lens: give --fov (phone 50, 35 mm film lens 38, both top to bottom) or use more frames" } else if c.off < 0.5 && found == s.len() { "sticks" } else if c.off < 1.2 { "usable: look at --check" } else { "does not fit: mask what moves, or give --fov" }, "check": get(argv, "--check")}))
}

/// Four frames with the floor as a grid, boxes on it, and the points: what sticks to the ground is right.
fn check(s: &Shot, c: &solve::Shot, w: &solve::World, to: &str) -> Result<(), Value> {
    let n = s.len();
    let back = lin::turned(&w.turn);
    let world = |p: [f64; 3]| lin::add(lin::apply(&back, lin::scale(p, 1.0 / w.scale)), w.middle);
    let mut tiles = Vec::new();
    // The floor in front of the first camera, or without a floor the points alone.
    let first = c.cameras.iter().flatten().next().ok_or_else(|| usage("no camera"))?;
    let ahead = lin::apply(&w.turn, first.r[2]);
    let mut spots: Vec<[f64; 3]> = c.points.iter().map(|p| lin::scale(lin::apply(&w.turn, lin::sub(p.1, w.middle)), w.scale)).filter(|p| p[1].abs() < 0.15).collect();
    spots.sort_by(|a, b| a[0].hypot(a[2]).total_cmp(&b[0].hypot(b[2])));
    let mid = spots.get(spots.len() / 3).copied().unwrap_or([ahead[0] * 6.0, 0.0, ahead[2] * 6.0]);
    let size = (mid[0].hypot(mid[2]) / 6.0).max(0.2);
    for k in [0, n / 3, 2 * n / 3, n - 1] {
        let mut img = s.colour(k);
        if let Some(cam) = &c.cameras[k] {
            let put = |p: [f64; 3]| -> Option<[f64; 2]> { let x = lin::add(lin::apply(&cam.r, world(p)), cam.t); if x[2] < 0.05 / w.scale { return None; } let (u, v) = (x[0] / x[2], x[1] / x[2]); let r = u * u + v * v; if r > 6.0 || 1.0 + 3.0 * c.k1 * r < 0.15 { return None; } let a = 1.0 + c.k1 * r; Some([c.f * a * u + (c.w - 1.0) / 2.0, c.f * a * v + (c.h - 1.0) / 2.0]) };
            let mut line = |a: [f64; 3], b: [f64; 3], rgb: [f32; 3], thick: f64| { const N: usize = 40; let mut last: Option<[f64; 2]> = None; for i in 0..=N { let t = i as f64 / N as f64; let q = put(std::array::from_fn(|j| a[j] + (b[j] - a[j]) * t)); if let (Some(p), Some(q)) = (last, q) { let l = (q[0] - p[0]).hypot(q[1] - p[1]); if l < 3000.0 { let m = (l * 1.5).ceil().max(1.0) as usize; for e in 0..=m { let f = e as f64 / m as f64; let (x, y) = (p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f); let r = thick.ceil() as isize; for dy in -r..=r { for dx in -r..=r { let (a, b) = (x.round() as isize + dx, y.round() as isize + dy); if a >= 0 && b >= 0 && (a as usize) < s.w && (b as usize) < s.h && ((dx * dx + dy * dy) as f64) <= thick * thick { for (c, v) in rgb.iter().enumerate() { let o = &mut img.c[c].v[b as usize * s.w + a as usize]; *o = *o * 0.25 + v * 0.75; } } } } } } } last = q; } };
            if w.floor.is_some() {
                for i in -5..=5 { let o = f64::from(i) * size; line([mid[0] + o, 0.0, mid[2] - 5.0 * size], [mid[0] + o, 0.0, mid[2] + 5.0 * size], [0.1, 0.9, 1.0], 1.0); line([mid[0] - 5.0 * size, 0.0, mid[2] + o], [mid[0] + 5.0 * size, 0.0, mid[2] + o], [0.1, 0.9, 1.0], 1.0); }
                for (i, j) in [(0, 0), (-3, -2), (3, -3)] { let (x, z, h) = (mid[0] + f64::from(i) * size, mid[2] + f64::from(j) * size, size); let q = |a: usize, b: usize, c: usize| [x + if a == 1 { h } else { 0.0 }, if b == 1 { h } else { 0.0 }, z + if c == 1 { h } else { 0.0 }]; for a in 0..2 { for b in 0..2 { line(q(0, a, b), q(1, a, b), [1.0, 0.75, 0.0], 1.6); line(q(a, 0, b), q(a, 1, b), [1.0, 0.75, 0.0], 1.6); line(q(a, b, 0), q(a, b, 1), [1.0, 0.75, 0.0], 1.6); } } }
            }
            for (_, p) in &c.points { let q = lin::scale(lin::apply(&w.turn, lin::sub(*p, w.middle)), w.scale); if let Some(p) = put(q) { for d in -2isize..=2 { for (a, b) in [(p[0] as isize + d, p[1] as isize), (p[0] as isize, p[1] as isize + d)] { if a >= 0 && b >= 0 && (a as usize) < s.w && (b as usize) < s.h { let i = b as usize * s.w + a as usize; img.c[0].v[i] = 1.0; img.c[1].v[i] = 0.2; img.c[2].v[i] = 0.3; } } } } }
        }
        tiles.push(img.map(|p| p.resized(s.w.min(960), s.w.min(960) * s.h / s.w)));
    }
    let (w1, h1) = (tiles[0].w(), tiles[0].h());
    save(Path::new(to), &Colour::build(w1 * 2, h1 * 2, |x, y| { let t = &tiles[x / w1 + 2 * (y / h1)]; std::array::from_fn(|k| t.c[k].v[(y % h1) * w1 + x % w1]) }))
}

fn numbers(s: &str, n: usize, what: &str) -> Result<Vec<f64>, Value> { let v: Vec<f64> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect(); if v.len() == n { Ok(v) } else { Err(usage(&format!("{what} is {n} numbers with commas"))) } }
fn frame_flag(argv: &[String], s: &Shot) -> Result<usize, Value> { let f: usize = get(argv, "--frame").map_or(Ok(s.first), str::parse).map_err(|_| usage("--frame is a number"))?; f.checked_sub(s.first).filter(|f| *f < s.len()).ok_or_else(|| usage("--frame is not in the shot")) }

fn point(argv: &[String], file: &str) -> R {
    let to = out(argv)?;
    let at = numbers(get(argv, "--at").ok_or_else(|| usage("--at x,y names the point in pixels"))?, 2, "--at")?;
    let s = Shot::load(argv, file)?;
    let half = (get(argv, "--size").map_or(Ok(23), str::parse::<usize>).map_err(|_| usage("--size is pixels"))? / 2).clamp(4, 60);
    let r = track::point(s.len(), &mut |i| s.grey(i), frame_flag(argv, &s)?, [at[0] as f32, at[1] as f32], half);
    let keys: Vec<Value> = r.iter().enumerate().filter_map(|(f, v)| v.map(|(p, l)| json!([f + s.first, (f64::from(p[0]) * 100.0).round() / 100.0, (f64::from(p[1]) * 100.0).round() / 100.0, (f64::from(l) * 100.0).round() / 100.0]))).collect();
    let hidden: Vec<usize> = r.iter().enumerate().filter(|v| v.1.is_none()).map(|v| v.0 + s.first).collect();
    fs::write(to, json!({"schema": "kinema.track/1", "fps": s.fps, "keys": keys}).to_string()).map_err(|e| io_err(Path::new(to), &e))?;
    let sure = r.iter().flatten().map(|v| v.1).fold(1.0, f32::min);
    Ok(json!({"ok": true, "file": to, "frames": keys.len(), "not_seen_in": hidden, "weakest_match": (f64::from(sure) * 100.0).round() / 100.0, "x": {"keys": keys.iter().map(|k| json!([k[0], k[1]])).step_by((keys.len() / 6).max(1)).collect::<Vec<_>>()}, "note": "each key is [frame, x, y, how sure]"}))
}
fn plane(argv: &[String], file: &str) -> R {
    let to = out(argv)?;
    let q = numbers(get(argv, "--quad").ok_or_else(|| usage("--quad x,y,x,y,x,y,x,y names the four corners in order"))?, 8, "--quad")?;
    let s = Shot::load(argv, file)?;
    let quad: [[f64; 2]; 4] = std::array::from_fn(|i| [q[i * 2], q[i * 2 + 1]]);
    let r = track::surface(s.len(), &mut |i| s.grey(i), frame_flag(argv, &s)?, quad);
    let keys: Vec<Value> = r.iter().enumerate().filter_map(|(f, v)| v.map(|(m, l)| json!({"frame": f + s.first, "corners": quad.map(|c| lin::through(&m, c).map(|v| (v * 100.0).round() / 100.0)), "map": m, "like": (l * 100.0).round() / 100.0}))).collect();
    fs::write(to, json!({"schema": "kinema.plane/1", "fps": s.fps, "keys": keys}).to_string()).map_err(|e| io_err(Path::new(to), &e))?;
    if let Some(p) = get(argv, "--check") { let ks: Vec<usize> = [0, s.len() / 3, 2 * s.len() / 3, s.len() - 1].to_vec(); let tiles: Vec<Colour> = ks.iter().map(|k| { let mut c = s.colour(*k); if let Some((m, _)) = r[*k] { let p = quad.map(|q| lin::through(&m, q)); for i in 0..4 { let (a, b) = (p[i], p[(i + 1) % 4]); for e in 0..=2000 { let t = e as f64 / 2000.0; let (x, y) = ((a[0] + (b[0] - a[0]) * t) as isize, (a[1] + (b[1] - a[1]) * t) as isize); for d in -1..=1 { for (x, y) in [(x + d, y), (x, y + d)] { if x >= 0 && y >= 0 && (x as usize) < s.w && (y as usize) < s.h { for (k, v) in [1.0, 0.8, 0.0].iter().enumerate() { c.c[k].v[y as usize * s.w + x as usize] = *v; } } } } } } } c.map(|p| p.resized(s.w.min(960), s.w.min(960) * s.h / s.w)) }).collect(); let (w1, h1) = (tiles[0].w(), tiles[0].h()); save(Path::new(p), &Colour::build(w1 * 2, h1 * 2, |x, y| { let t = &tiles[x / w1 + 2 * (y / h1)]; std::array::from_fn(|k| t.c[k].v[(y % h1) * w1 + x % w1]) }))?; }
    Ok(json!({"ok": true, "file": to, "frames": keys.len(), "of": s.len(), "weakest_match": r.iter().flatten().map(|v| v.1).fold(1.0, f64::min)}))
}

fn calm(argv: &[String], file: &str) -> R {
    let to = out(argv)?;
    let s = Shot::load(argv, file)?;
    let calm = if has(argv, "--lock") { 0.0 } else { get(argv, "--calm").map_or(Ok(0.7), str::parse).map_err(|_| usage("--calm is seconds"))? };
    let zoom: f64 = get(argv, "--zoom").map_or(Ok(1.25), str::parse).map_err(|_| usage("--zoom is the most it may zoom in, 1.25"))?;
    let trails = follow(&s, None, 350)?;
    let steps = steady::steps(&trails, s.len());
    let cuts: Vec<usize> = steps.iter().enumerate().filter(|v| v.1.is_none()).map(|v| v.0 + 1 + s.first).collect();
    let p = steady::plan(&steps, s.w, s.h, s.fps, calm, zoom);
    let mut o = Put::open(to, s.w, s.h, s.rate)?;
    for i in 0..s.len() { o.frame(&steady::draw(&s.colour(i), &p.to_source[i]))?; }
    let r = |v: f64| (v * 100.0).round() / 100.0;
    Ok(json!({"ok": true, "file": to, "frames": o.done()?, "shake_px_before": r(p.before), "shake_px": r(p.after), "zoom": r(p.zoom), "edges_may_show": p.zoom >= zoom - 1e-9, "not_followed_at": cuts}))
}

fn speeds(v: &str) -> Result<Vec<[f64; 2]>, Value> { let bad = || usage("--speed is a number such as 0.25, or \"0:1,1.5:0.2,3:1\" (second of the result: speed)"); if let Ok(n) = v.parse::<f64>() { return if n > 0.0 { Ok(vec![[0.0, n]]) } else { Err(bad()) }; } let r: Vec<[f64; 2]> = v.split(',').map(|p| p.split_once(':').and_then(|(a, b)| Some([a.trim().parse().ok()?, b.trim().parse().ok()?]))).collect::<Option<_>>().ok_or_else(bad)?; if r.is_empty() || r.windows(2).any(|w| w[1][0] <= w[0][0]) || r.iter().any(|r| r[1] <= 0.0) { Err(bad()) } else { Ok(r) } }

/// Pictures at any moment of the shot, one pair of frames at a time.
struct Any<'a> { s: &'a Shot, pair: Option<(usize, flow::Between)>, quality: usize, worst: (f32, usize), far: f32 }
impl Any<'_> {
    fn at(&mut self, k: usize, t: f32) -> Colour {
        if t <= 0.001 || k + 1 >= self.s.len() { return self.s.colour(k.min(self.s.len() - 1)); }
        if self.pair.as_ref().is_none_or(|p| p.0 != k) { let b = flow::Between::new(self.s.colour(k), self.s.colour(k + 1), self.quality); let l = b.lost(); if l > self.worst.0 { self.worst = (l, k); } self.far = self.far.max(b.far()); self.pair = Some((k, b)); }
        let p = &self.pair.as_ref().expect("made").1;
        // A cut is not a movement.
        if p.lost() > 0.6 { return if t < 0.5 { p.a.clone() } else { p.b.clone() }; }
        p.at(t)
    }
    /// With the blur of a shutter that is open for `open` frames, half before and half after.
    fn blurred(&mut self, at: f64, open: f64) -> Colour {
        if open <= 0.01 { return self.at(at as usize, at.fract() as f32); }
        let far = { let _ = self.at(at as usize, 0.5f32.min(1.0)); self.far };
        let n = ((f64::from(far) * open / 2.5).ceil() as usize).clamp(4, 24);
        let mut sum: Option<Colour> = None;
        for i in 0..n { let t = (at + ((i as f64 + 0.5) / n as f64 - 0.5) * open).clamp(0.0, self.s.len() as f64 - 1.0); let c = self.at(t as usize, t.fract() as f32); match &mut sum { None => sum = Some(c.map(|p| Plane { w: p.w, h: p.h, v: p.v.iter().map(|v| v.powf(2.2)).collect() })), Some(s) => for (a, b) in s.c.iter_mut().zip(&c.c) { for (x, y) in a.v.iter_mut().zip(&b.v) { *x += y.powf(2.2); } } } }
        sum.expect("some").map(|p| Plane { w: p.w, h: p.h, v: p.v.iter().map(|v| (v / n as f32).powf(1.0 / 2.2)).collect() })
    }
}
fn slow(argv: &[String], file: &str) -> R {
    let to = out(argv)?;
    let speed = speeds(get(argv, "--speed").ok_or_else(|| usage("--speed 0.25"))?)?;
    let shutter: f64 = get(argv, "--shutter").map_or(Ok(0.0), str::parse).map_err(|_| usage("--shutter is degrees, 180 usual"))?;
    let s = Shot::load(argv, file)?;
    let plan = flow::plan(s.len(), s.fps, &speed);
    let mut a = Any { s: &s, pair: None, quality: if has(argv, "--best") { 2 } else { 1 }, worst: (0.0, 0), far: 0.0 };
    let mut o = Put::open(to, s.w, s.h, s.rate)?;
    for w in 0..plan.len() { let (k, t) = plan[w]; let step = plan.get(w + 1).map_or(0.0, |n| n.0 as f64 + f64::from(n.1) - k as f64 - f64::from(t)); let c = if shutter > 0.0 { a.blurred(k as f64 + f64::from(t), step * shutter / 360.0) } else { a.at(k, t) }; o.frame(&c)?; }
    Ok(json!({"ok": true, "file": to, "frames": o.done()?, "from_frames": s.len(), "fastest_px": f64::from(a.far).round(), "least_sure": {"frame": a.worst.1 + s.first, "share": (f64::from(a.worst.0) * 1000.0).round() / 1000.0}, "note": if a.worst.0 > 0.12 { Some("a good part of the picture could not be matched there: look at those frames") } else { None }}))
}
fn blur(argv: &[String], file: &str) -> R {
    let to = out(argv)?;
    let shutter: f64 = get(argv, "--shutter").map_or(Ok(180.0), str::parse).map_err(|_| usage("--shutter is degrees, 180 usual"))?;
    let s = Shot::load(argv, file)?;
    let mut a = Any { s: &s, pair: None, quality: 1, worst: (0.0, 0), far: 0.0 };
    let mut o = Put::open(to, s.w, s.h, s.rate)?;
    for i in 0..s.len() { o.frame(&a.blurred(i as f64, shutter / 360.0))?; }
    Ok(json!({"ok": true, "file": to, "frames": o.done()?, "fastest_px": f64::from(a.far).round()}))
}

/// Maps from frame to frame of the ground around the hole.
fn ground(s: &Shot, trails: &[track::Trail], holes: &[Plane], a: usize, b: usize) -> Option<lin::M3> {
    let m = &holes[a];
    let (mut lo, mut hi) = ([s.w as f64, s.h as f64], [0.0f64, 0.0]);
    for y in (0..s.h).step_by(4) { for x in (0..s.w).step_by(4) { if m.v[y * s.w + x] > 0.0 { lo = [lo[0].min(x as f64), lo[1].min(y as f64)]; hi = [hi[0].max(x as f64), hi[1].max(y as f64)]; } } }
    let pad = ((hi[0] - lo[0]).max(hi[1] - lo[1]) * 0.6).max(s.w as f64 * 0.06);
    let all: Vec<([f64; 2], [f64; 2])> = trails.iter().filter_map(|t| Some((t.on(a)?.map(f64::from), t.on(b)?.map(f64::from)))).collect();
    let near: Vec<([f64; 2], [f64; 2])> = all.iter().copied().filter(|(p, _)| p[0] > lo[0] - pad && p[1] > lo[1] - pad && p[0] < hi[0] + pad && p[1] < hi[1] + pad).collect();
    for set in [near, all] { if set.len() < 10 { continue; } let (p, q): (Vec<_>, Vec<_>) = set.into_iter().unzip(); if let Some((h, ok)) = track::agree(&p, &q, 1.2, (a * 977 + b) as u64) { if ok.iter().filter(|o| **o).count() >= 8 { return Some(h); } } }
    None
}
fn remove(argv: &[String], file: &str) -> R {
    let to = out(argv)?;
    let s = Shot::load(argv, file)?;
    let mask = Mask::open(argv, &s, "--shape")?.ok_or_else(|| usage("--shape shapes.json or --mask <folder> says what goes"))?;
    let holes: Vec<Plane> = (0..s.len()).map(|i| mask.at(i)).collect::<Result<_, _>>()?;
    let trails = track::trails(s.len(), &mut |i| s.grey(i), 600, &|f, x, y| holes[f].get(x, y) < 0.003);
    let mut o = Put::open(to, s.w, s.h, s.rate)?;
    let (mut made, mut most) = (Vec::new(), 0.0f64);
    let mut last: Option<(usize, Colour)> = None;
    let still = has(argv, "--invent");
    for f in 0..s.len() {
        let hole = &holes[f];
        if hole.v.iter().all(|v| *v <= 0.0) { o.frame(&s.colour(f))?; continue; }
        // Other frames, near ones first and then further and further.
        let mut order: Vec<usize> = Vec::new();
        let mut d = 1usize;
        while !still && d < s.len() { if f + d < s.len() { order.push(f + d); } if f >= d { order.push(f - d); } d += (d / 3).max(2); }
        order.truncate(26);
        let maps: Vec<(usize, lin::M3)> = kinema_sim::par::map(order.len(), |i| ground(&s, &trails, &holes, f, order[i]).map(|m| (order[i], m))).into_iter().flatten().collect();
        let here = s.colour(f);
        let others: Vec<(Colour, usize, lin::M3)> = maps.iter().map(|(k, m)| (s.colour(*k), *k, *m)).collect();
        let list: Vec<(&Colour, &Plane, lin::M3)> = others.iter().map(|(c, k, m)| (c, &holes[*k], *m)).collect();
        let (mut fill, left) = mend::from_others(&here, hole, &list);
        let open = left.v.iter().filter(|v| **v > 0.0).count();
        if open > 0 {
            most = most.max(open as f64 / (s.w * s.h) as f64);
            made.push(f + s.first);
            // What nobody saw: carried on from the frame before, so it does not boil; the first time it is made up.
            let known = Colour { c: std::array::from_fn(|k| fill.c[k].clone()) };
            let carried = last.as_ref().and_then(|(k, c)| ground(&s, &trails, &holes, f, *k).map(|m| (c, m)));
            let mut rest = left.clone();
            if let Some((c, m)) = carried { let (w, h) = (s.w, s.h); for y in 0..h { for x in 0..w { let i = y * w + x; if rest.v[i] > 0.0 { let q = lin::through(&m, [x as f64, y as f64]).map(|v| v as f32); if q[0] >= 0.0 && q[1] >= 0.0 && q[0] <= w as f32 - 1.0 && q[1] <= h as f32 - 1.0 { for (j, p) in fill.c.iter_mut().enumerate() { p.v[i] = c.c[j].fine(q[0], q[1]).clamp(0.0, 1.0); } rest.v[i] = 0.0; } } } } }
            if rest.v.iter().any(|v| *v > 0.0) { let base = if last.is_some() { fill.clone() } else { known }; fill = mend::invent(&base, &rest, 11); }
        }
        let c = mend::seam(&here, &fill, hole);
        o.frame(&c)?;
        last = Some((f, c));
    }
    Ok(json!({"ok": true, "file": to, "frames": o.done()?, "partly_made_up_in": if made.len() > 12 { json!(format!("{} frames", made.len())) } else { json!(made) }, "largest_made_up_share": (most * 10_000.0).round() / 10_000.0, "note": if most > 0.02 { Some("a large part was never seen in any frame and is invented: look at it") } else { None }}))
}
fn plate(argv: &[String], file: &str) -> R {
    let to = out(argv)?;
    let s = Shot::load(argv, file)?;
    let mask = Mask::open(argv, &s, "--shape")?;
    let holes: Vec<Plane> = (0..s.len()).map(|i| mask.as_ref().map_or_else(|| Ok(Plane::new(s.w, s.h)), |m| m.at(i))).collect::<Result<_, _>>()?;
    let trails = follow(&s, mask.as_ref(), 500)?;
    let mid = frame_flag(argv, &s).unwrap_or(s.len() / 2);
    let picks: Vec<usize> = { let n = s.len().min(41); (0..n).map(|i| i * (s.len() - 1) / (n - 1).max(1)).collect() };
    let used: Vec<(Colour, usize, lin::M3)> = picks.iter().filter_map(|k| { let m = if *k == mid { lin::ONE } else { let (p, q): (Vec<_>, Vec<_>) = trails.iter().filter_map(|t| Some((t.on(mid)?.map(f64::from), t.on(*k)?.map(f64::from)))).unzip(); track::agree(&p, &q, 1.2, *k as u64)?.0 }; Some((s.colour(*k), *k, m)) }).collect();
    if used.len() < 3 { return Err(err("FOOTAGE-PLATE", "too few frames show the same place".into(), "the camera must stay or pan; for a moving camera use remove")); }
    // At every spot the middle value over time: whatever only passes by is outvoted.
    let c = Colour::build(s.w, s.h, |x, y| { let mut v: [Vec<f32>; 3] = Default::default(); for (c, k, m) in &used { let q = lin::through(m, [x as f64, y as f64]).map(|v| v as f32); if q[0] < 0.0 || q[1] < 0.0 || q[0] > s.w as f32 - 1.0 || q[1] > s.h as f32 - 1.0 || holes[*k].get(q[0], q[1]) > 0.003 { continue; } for (j, v) in v.iter_mut().enumerate() { v.push(c.c[j].fine(q[0], q[1])); } } std::array::from_fn(|j| { let n = v[j].len(); if n == 0 { return 0.0; } let (_, m, _) = v[j].select_nth_unstable_by(n / 2, f32::total_cmp); *m }) });
    save(Path::new(to), &c)?;
    Ok(json!({"ok": true, "file": to, "frames_used": used.len(), "seen_as_in_frame": mid + s.first}))
}

/// A network's folder; with --fetch it is downloaded once.
fn weights(argv: &[String], name: &str, files: &[(&str, &str)], size: &str) -> Result<PathBuf, Value> {
    let d = match kinema_nn::find(get(argv, "--model").unwrap_or(name), files[0].0) { Ok(d) => return Ok(d), Err(d) => d };
    if !has(argv, "--fetch") { return Err(err("FOOTAGE-NO-MODEL", format!("the network for this is not in {}", d.display()), &format!("add --fetch to download it once ({size})"))); }
    fs::create_dir_all(&d).map_err(|e| io_err(&d, &e))?;
    for (f, url) in files { let part = d.join(format!("{f}.part")); if !Command::new("curl").args(["-sSfL", "--retry", "3", "-o"]).arg(&part).arg(url).status().is_ok_and(|s| s.success()) { return Err(usage(&format!("could not fetch {url}"))); } fs::rename(&part, d.join(f)).map_err(|e| io_err(&d, &e))?; }
    Ok(d)
}
fn exr(p: &Path, w: usize, h: usize, list: Vec<(&str, Vec<f32>)>) -> Result<(), Value> { let mut e = kinema_comp::exr::Exr { width: w, height: h, ..Default::default() }; for (n, v) in list { e.channels.insert(n.into(), v); } fs::write(p, kinema_comp::exr::write(&e)).map_err(|e| io_err(p, &e)) }

fn depth(argv: &[String], file: &str) -> R {
    let to = Path::new(out(argv)?).to_path_buf();
    let d = weights(argv, "depth-small", &[("model.safetensors", "https://huggingface.co/depth-anything/Depth-Anything-V2-Small-hf/resolve/main/model.safetensors")], "100 MB, Apache 2.0")?;
    let short: usize = get(argv, "--detail").map_or(Ok(518), str::parse).map_err(|_| usage("--detail is the short side it looks at in pixels: 518 usual, 714 finer"))?;
    let s = Shot::load(argv, file)?;
    let n = net::Depth::open(&d).map_err(|e| err("FOOTAGE-MODEL", e, "fetch it again with --fetch"))?;
    fs::create_dir_all(&to).map_err(|e| io_err(&to, &e))?;
    // A solved camera knows how far its points are.
    let cam: Option<Value> = get(argv, "--camera").map(|p| -> Result<Value, Value> { serde_json::from_str(&fs::read_to_string(p).map_err(|e| io_err(Path::new(p), &e))?).map_err(|e| usage(&format!("{p}: {e}"))) }).transpose()?;
    let trails = if cam.is_none() && s.len() > 1 { follow(&s, None, 300)? } else { vec![] };
    let mut before: Option<(Plane, f64, f64)> = None;
    let (mut lo, mut hi) = (0.0, 0.0);
    let mut tied = 0;
    for f in 0..s.len() {
        let c = s.colour(f);
        let near = n.see(&c, short);
        let mut focal = s.w as f64;
        let (z, metres): (Plane, bool) = if let Some(cam) = &cam {
            let num = |v: &Value| v.as_f64().unwrap_or(0.0);
            focal = num(&cam["focal_px"]);
            let first = cam["first"].as_u64().unwrap_or(0) as usize;
            let row = cam["frames"].as_array().and_then(|a| a.iter().find(|r| r[0].as_u64().map(|v| v as usize + first) == Some(f + s.first))).ok_or_else(|| err("FOOTAGE-CAMERA", format!("the camera file has no frame {}", f + s.first), "solve the same frames"))?;
            let (p, q): ([f64; 3], [f64; 4]) = (std::array::from_fn(|k| num(&row[1][k])), std::array::from_fn(|k| num(&row[2][k])));
            let turn: lin::M3 = { let [x, y, z, w] = q; [[1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)], [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)], [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)]] };
            let back = lin::turned(&turn);
            let k1 = num(&cam["k1"]);
            let seen: Vec<([f32; 2], f64)> = cam["points"].as_array().into_iter().flatten().filter_map(|v| { let w: [f64; 3] = std::array::from_fn(|k| num(&v[k])); let c = lin::apply(&back, lin::sub(w, p)); let z = -c[2]; if z <= 0.0 { return None; } let (u, v) = (c[0] / z, -c[1] / z); let a = 1.0 + k1 * (u * u + v * v); let q = [(focal * a * u + (s.w as f64 - 1.0) / 2.0) as f32, (focal * a * v + (s.h as f64 - 1.0) / 2.0) as f32]; (q[0] >= 0.0 && q[1] >= 0.0 && q[0] < s.w as f32 && q[1] < s.h as f32).then_some((q, z)) }).collect();
            match net::fit(&near, &seen) { Some((k, b)) => { tied += 1; (Plane { w: near.w, h: near.h, v: near.v.iter().map(|v| (1.0 / (k * f64::from(*v) + b).max(1e-4)) as f32).collect() }, true) } None => return Err(err("FOOTAGE-DEPTH", format!("too few points of the camera are in frame {}", f + s.first), "leave out --camera for nearness without a unit")) }
        } else {
            // Its unit may differ from frame to frame: hold on to the points that both see.
            let (k, b) = match &before { None => (1.0, 0.0), Some((p, pk, pb)) => { let q: Vec<(f64, f64)> = trails.iter().filter_map(|t| { let (a, c) = (t.on(f - 1)?, t.on(f)?); Some((f64::from(near.get(c[0], c[1])), f64::from(p.get(a[0], a[1])) * pk + pb)) }).collect(); net::line(&q).unwrap_or((1.0, 0.0)) } };
            before = Some((near.clone(), k, b));
            (Plane { w: near.w, h: near.h, v: near.v.iter().map(|v| (f64::from(*v) * k + b).max(0.0) as f32).collect() }, false)
        };
        let show = if metres { Plane { w: z.w, h: z.h, v: z.v.iter().map(|v| 1.0 / v).collect() } } else { z.clone() };
        if f == 0 { let mut v: Vec<f32> = show.v.iter().step_by(17).copied().collect(); v.sort_by(f32::total_cmp); lo = v[v.len() / 100]; hi = v[v.len() * 99 / 100]; }
        exr(&to.join(format!("depth-{f:06}.exr")), z.w, z.h, vec![(if metres { "Z" } else { "Y" }, z.v.clone())])?;
        save(&to.join(format!("look-{f:06}.png")), &Colour::build(z.w, z.h, |x, y| { let t = ((show.v[y * z.w + x] - lo) / (hi - lo).max(1e-9)).clamp(0.0, 1.0); [(1.5 - (4.0 * t - 3.0).abs()).clamp(0.0, 1.0), (1.5 - (4.0 * t - 2.0).abs()).clamp(0.0, 1.0), (1.5 - (4.0 * t - 1.0).abs()).clamp(0.0, 1.0)] }))?;
        if has(argv, "--normals") { let m = if metres { z.clone() } else { Plane { w: z.w, h: z.h, v: z.v.iter().map(|v| 1.0 / (v / hi.max(1e-9) + 0.08)).collect() } }; save(&to.join(format!("normal-{f:06}.png")), &net::normals(&m, focal))?; }
    }
    Ok(json!({"ok": true, "file": to, "frames": s.len(), "unit": if cam.is_some() { "metres, channel Z" } else { "nearness, larger is closer, channel Y; no unit without --camera" }, "tied_to_camera_in": tied}))
}
fn larger(argv: &[String], file: &str) -> R {
    let to = out(argv)?;
    const NAME: &str = "realesr-general-x4v3.pth";
    let d = weights(argv, "upscale", &[(NAME, "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesr-general-x4v3.pth")], "5 MB, BSD 3-clause")?;
    let times: usize = get(argv, "--times").map_or(Ok(2), str::parse).ok().filter(|t| matches!(t, 2..=4)).ok_or_else(|| usage("--times is 2, 3 or 4"))?;
    // How much of it is new: 1 all, 0.5 half with the plain enlargement, for faces that look too smooth.
    let mix: f32 = get(argv, "--mix").map_or(Ok(1.0), str::parse).map_err(|_| usage("--mix is 0 to 1"))?;
    let s = Shot::load(argv, file)?;
    let n = net::Larger::open(&d.join(NAME)).map_err(|e| err("FOOTAGE-MODEL", e, "fetch it again with --fetch"))?;
    let (w, h) = (s.w * times, s.h * times);
    let mut o = Put::open(to, w, h, s.rate)?;
    for f in 0..s.len() { let c = s.colour(f); let big = n.go(&c); let big = if times == 4 { big } else { big.map(|p| p.resized(w, h)) }; o.frame(&if mix >= 1.0 { big } else { let (kx, ky) = (s.w as f32 / w as f32, s.h as f32 / h as f32); Colour::build(w, h, |x, y| std::array::from_fn(|k| { let a = c.c[k].fine((x as f32 + 0.5) * kx - 0.5, (y as f32 + 0.5) * ky - 0.5); (a + (big.c[k].v[y * w + x] - a) * mix).clamp(0.0, 1.0) })) })?; }
    Ok(json!({"ok": true, "file": to, "frames": o.done()?, "size": [w, h]}))
}

fn clone_(argv: &[String], file: &str) -> R {
    let to = out(argv)?;
    let s = Shot::load(argv, file)?;
    let m = Mask::open(argv, &s, "--shape")?.ok_or_else(|| usage("--shape shapes.json says where to paint"))?;
    let by = numbers(get(argv, "--by").ok_or_else(|| usage("--by dx,dy: how far away the good place is, pixels"))?, 2, "--by")?;
    let mut o = Put::open(to, s.w, s.h, s.rate)?;
    for f in 0..s.len() { o.frame(&look::clone_over(&s.colour(f), &m.at(f)?, [by[0] as f32, by[1] as f32]))?; }
    Ok(json!({"ok": true, "file": to, "frames": o.done()?}))
}
/// A few frames spread over a shot, without reading all of it.
fn some(argv: &[String], file: &str, n: usize) -> Result<Vec<Colour>, Value> {
    if Path::new(file).is_file() && get(argv, "--from").is_none() && get(argv, "--to").is_none() {
        let long = Command::new("ffprobe").args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(file).output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok());
        if let Some(long) = long {
            let got: Vec<Option<Colour>> = kinema_sim::par::map(n, |i| { let t = long * (2 * i + 1) as f64 / (2 * n) as f64; let o = Command::new("ffmpeg").args(["-v", "error", "-nostdin", "-ss", &format!("{t:.3}"), "-i", file, "-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "-"]).output().ok()?; let m = kinema_media::image::decode_image(&o.stdout).ok()?; Some(Colour::from_rgba(m.width as usize, m.height as usize, &m.rgba)) });
            let got: Vec<Colour> = got.into_iter().flatten().collect();
            if !got.is_empty() { return Ok(got); }
        }
    }
    let s = Shot::load(argv, file)?;
    let n = n.min(s.len());
    Ok((0..n).map(|i| s.colour((2 * i + 1) * s.len() / (2 * n))).collect())
}
fn grain(argv: &[String], file: &str) -> R {
    let g = look::grain(&some(argv, file, 6)?, get(argv, "--space").unwrap_or("srgb")).map_err(|e| err("FOOTAGE-GRAIN", e, "try other frames with --from and --to"))?;
    let r = |v: f64| (v * 1000.0).round() / 1000.0;
    Ok(json!({"ok": true, "node": {"op": "grain", "amount": r(g.amount), "size": r(g.size), "color": r(g.colour)}, "patches": g.patches, "note": if g.amount < 0.02 { "hardly any grain: the camera or the encoder has smoothed it away" } else { "put this node after what you add to the shot, before the view" }}))
}
fn match_(argv: &[String], files: &[String]) -> R {
    let to = PathBuf::from(out(argv)?);
    let hero = get(argv, "--hero").ok_or_else(|| usage("--hero <shot> is the one the others are brought to"))?;
    let from = get(argv, "--space").unwrap_or("srgb");
    let strength: f64 = get(argv, "--strength").map_or(Ok(0.9), str::parse).map_err(|_| usage("--strength is 0 to 1"))?;
    fs::create_dir_all(&to).map_err(|e| io_err(&to, &e))?;
    let bad = |e: String| usage(&e);
    let hero_frames = some(argv, hero, 5)?;
    let aim = look::look(&look::light(&hero_frames, from).map_err(bad)?);
    let (w, h) = (480usize, 270usize);
    let mut rows: Vec<(Colour, Colour)> = vec![(hero_frames[hero_frames.len() / 2].map(|p| p.resized(w, h)), hero_frames[hero_frames.len() / 2].map(|p| p.resized(w, h)))];
    let (there, back) = (kinema_color::Convert::new(kinema_color::space(from).ok_or_else(|| usage("--space is not a colour space"))?, kinema_color::space("acescg").expect("exists")), kinema_color::Convert::new(kinema_color::space("acescg").expect("exists"), kinema_color::space(from).expect("checked")));
    let (mut all, mut said) = (Vec::new(), Vec::new());
    for (i, f) in files.iter().filter(|f| f.as_str() != hero).enumerate() {
        let frames = some(argv, f, 5)?;
        let px = look::light(&frames, from).map_err(bad)?;
        let now = look::look(&px);
        let mut g = look::bring(&now, &aim, strength);
        let name = Path::new(f).file_stem().and_then(|s| s.to_str()).unwrap_or("shot").to_string();
        g.id = format!("{:02}-{name}", i + 1);
        let after = look::look(&px.iter().map(|p| g.apply(*p)).collect::<Vec<_>>());
        let file = to.join(format!("{}.cc", g.id));
        fs::write(&file, g.to_cc()).map_err(|e| io_err(&file, &e))?;
        let a = frames[frames.len() / 2].map(|p| p.resized(w, h));
        let b = Colour::build(w, h, |x, y| { let i = y * w + x; back.rgb(g.apply(there.rgb([f64::from(a.c[0].v[i]), f64::from(a.c[1].v[i]), f64::from(a.c[2].v[i])]))).map(|v| v.clamp(0.0, 1.0) as f32) });
        rows.push((a, b));
        let r = |v: f64| (v * 100.0).round() / 100.0;
        said.push(json!({"shot": f, "grade": file, "apart_before": r(look::apart(&now, &aim)), "apart": r(look::apart(&after, &aim)), "was": look::to_json(&now), "exposure": r(g.slope[1].log2()), "contrast": r(g.power[0]), "saturation": r(g.saturation)}));
        all.push(g);
    }
    fs::write(to.join("match.ccc"), kinema_color::cdl::to_ccc(&all)).map_err(|e| io_err(&to, &e))?;
    save(&to.join("sheet.png"), &Colour::build(w * 2, h * rows.len(), |x, y| { let r = &rows[y / h]; let p = if x < w { &r.0 } else { &r.1 }; std::array::from_fn(|k| p.c[k].v[(y % h) * w + x % w]) }))?;
    Ok(json!({"ok": true, "folder": to, "hero": look::to_json(&aim), "shots": said, "sheet": to.join("sheet.png"), "use": "a grade node with \"cdl\": \"<file>.cc\", or kin color lut --cdl"}))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct None_;
    impl kinema_comp::Source for None_ { fn picture(&self, _: &str) -> Result<kinema_comp::Image, String> { Err("no".into()) } fn exr(&self, _: &str) -> Result<std::sync::Arc<kinema_comp::exr::Exr>, String> { Err("no".into()) } fn text(&self, _: &str) -> Result<String, String> { Err("no".into()) } }
    #[test]
    fn grain_that_is_measured_is_the_grain_that_was_added() {
        let to = kinema_color::Convert::new(kinema_color::space("acescg").unwrap(), kinema_color::space("srgb").unwrap());
        for (a, s, c) in [(0.5, 1.6, 0.3), (0.25, 2.4, 0.6)] {
            let g = kinema_comp::Graph::parse(&json!({"size": [480, 320], "nodes": [{"id": "r", "op": "ramp", "from": [0, 0], "to": [480, 0], "color0": [0.05, 0.05, 0.05], "color1": [0.5, 0.45, 0.4]}, {"id": "g", "op": "grain", "in": "r", "amount": a, "size": s, "color": c}]})).unwrap();
            let f: Vec<Colour> = (0..3).map(|k| { let i = g.frame(f64::from(k), &None_).unwrap(); Colour::build(480, 320, |x, y| { let p = i.at(x, y); to.rgb([f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]).map(|v| (v * 255.0).round() as f32 / 255.0) }) }).collect();
            let m = look::grain(&f, "srgb").unwrap();
            assert!((m.amount / a - 1.0).abs() < 0.2 && (m.size - s).abs() < 0.35 && (m.colour - c).abs() < 0.1, "{a} {s} {c}: {} {} {}", m.amount, m.size, m.colour);
        }
    }
    #[test]
    fn speeds_are_read() { assert_eq!(speeds("0.5").unwrap(), [[0.0, 0.5]]); assert_eq!(speeds("0:1, 2:0.25").unwrap().len(), 2); assert!(speeds("fast").is_err() && speeds("0:1,0:2").is_err()); }
}
