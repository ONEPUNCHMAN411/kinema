//! `kin blender`: path-traced frames for a 3D beat, through Blender's Cycles on this machine's GPU.
//!
//! The three.js track renders a beat in the browser: fast, deterministic and raster. It cannot give
//! what a sunny street needs — global illumination, soft shadows, real bounces, depth of field — so
//! a listed skyline reads as a model on a background. Cycles can, and the machine already has it.
//!
//! The bridge is a **scene spec**, the same `assets/scenes/<name>.json` the LIGHT-* gate checks:
//! the spec is the single description of sky, sun, fill, camera and tone mapping; this verb imports
//! the beat's glTF, builds the lighting from the spec, and renders with a fixed seed.
//!
//! Two subcommands:
//!
//! - `kin blender check` finds Blender (PATH, `BLENDER`, or the Windows install folders), prints its
//!   version and the GPU backend it will use. It renders nothing.
//! - `kin blender render --scene <spec.json> --out <dir> [--frames a:b] [--samples n]` renders.
//!   A spec with no `gltf` builds a test scene (a cube on a floor) instead, so the whole path can be
//!   proven in seconds on any machine.
//!
//! Output is a PNG sequence, `frame-0001.png` onwards: exactly what `kin compose add`/`kin apply`
//! takes as a video source, so a path-traced beat is an ordinary layer.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{flag_f64, get, io_err, usage, R};

/// The Python Blender runs. Kept as a file, not a string, so it is readable and reviewable.
const SCRIPT: &str = include_str!("../assets/blender_render.py");

pub fn cmd(argv: &[String]) -> R {
    let pos = super::positionals(argv);
    match pos.get(1).map(String::as_str).unwrap_or("check") {
        "check" => check(argv),
        "render" => render(argv),
        other => Err(usage(&format!(
            "blender is check or render, not `{other}`"
        ))),
    }
}

/// Where Blender is, if this machine has it.
pub fn find() -> Option<(PathBuf, String)> {
    if let Ok(exe) = std::env::var("BLENDER") {
        let path = PathBuf::from(&exe);
        if path.is_file() {
            let version = version_of(&path);
            return Some((path, version));
        }
    }
    if let Ok(out) = Command::new("blender").arg("--version").output() {
        if out.status.success() {
            let path = which("blender").unwrap_or_else(|| PathBuf::from("blender"));
            return Some((path, first_version_line(&out.stdout)));
        }
    }
    // Windows installs do not put Blender on PATH. Take the newest folder that has an executable.
    let mut found: Vec<(PathBuf, String)> = Vec::new();
    for root in [
        r"C:\Program Files\Blender Foundation",
        r"C:\Program Files (x86)\Blender Foundation",
    ] {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            for exe in ["blender.exe", "blender"] {
                let candidate = entry.path().join(exe);
                if candidate.is_file() {
                    let version = version_of(&candidate);
                    found.push((candidate, version));
                }
            }
        }
    }
    found.sort_by(|a, b| a.1.cmp(&b.1));
    found.pop()
}

/// A path as a person writes it: Windows hands back a `\?\` verbatim prefix after
/// canonicalisation, which is correct for the filesystem and noise in a report.
fn tidy(path: &Path) -> String {
    path.display()
        .to_string()
        .trim_start_matches(r"\\?\")
        .to_string()
}

fn which(name: &str) -> Option<PathBuf> {
    let out = Command::new("where").arg(name).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().map(PathBuf::from)
}

fn version_of(exe: &Path) -> String {
    Command::new(exe)
        .arg("--version")
        .output()
        .ok()
        .map(|o| first_version_line(&o.stdout))
        .unwrap_or_default()
}

fn first_version_line(out: &[u8]) -> String {
    String::from_utf8_lossy(out)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

fn check(_argv: &[String]) -> R {
    match find() {
        Some((path, version)) => Ok(json!({
            "ok": true,
            "found": true,
            "path": path.display().to_string(),
            "version": version,
            "renderer": "Cycles",
            "device": "GPU (OptiX when the card supports it, Cycles' own backend otherwise)",
            "next": "kin blender render --scene assets/scenes/<name>.json --out <dir> --frames 0:0 --samples 32",
            "note": "an external dependency: pin the version in the film's record, because Cycles output changes between releases",
        })),
        None => Err(json!({
            "ok": false,
            "found": false,
            "error": {
                "code": "blender-missing",
                "message": "no Blender found on PATH, in BLENDER, or in the usual install folders",
                "hint": "install Blender 4.2 or newer, or set BLENDER to the executable; a raster three.js preview still works without it",
                "fix_op": null,
                "doc": "docs/PLAN-QC.md",
            }
        })),
    }
}

fn render(argv: &[String]) -> R {
    let usage_line = "kin blender render --scene <spec.json> --out <dir> [--frames a:b] [--samples n] [--timeout <s>]";
    let Some(scene) = get(argv, "--scene") else {
        return Err(usage(usage_line));
    };
    let Some(out) = get(argv, "--out") else {
        return Err(usage(usage_line));
    };
    let scene_path = PathBuf::from(scene);
    let spec_text = fs::read_to_string(&scene_path).map_err(|e| io_err(&scene_path, &e))?;
    let mut spec: Value = serde_json::from_str(&spec_text).map_err(|e| {
        json!({
            "ok": false,
            "error": {
                "code": "blender-bad-scene",
                "message": format!("{} is not JSON: {e}", scene_path.display()),
                "hint": "a scene spec is the file the LIGHT-* gate reads; `kin check` reports what is wrong with it",
                "fix_op": null,
                "doc": "docs/PLAN-QC.md",
            }
        })
    })?;

    let (lo, hi) = match get(argv, "--frames") {
        Some(range) => {
            let (a, b) = range
                .split_once(':')
                .ok_or_else(|| usage("--frames takes a:b, for example 0:0"))?;
            let lo: i64 = a
                .trim()
                .parse()
                .map_err(|_| usage("--frames: the first frame is not a whole number"))?;
            let hi: i64 = b
                .trim()
                .parse()
                .map_err(|_| usage("--frames: the second frame is not a whole number"))?;
            if hi < lo {
                return Err(usage("--frames: the last frame must not be before the first"));
            }
            (lo, hi)
        }
        None => (0, 0),
    };
    let samples = flag_f64(argv, "--samples")?
        .or_else(|| spec.get("samples").and_then(Value::as_f64))
        .unwrap_or(64.0)
        .max(1.0) as u32;

    let Some((exe, version)) = find() else {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "blender-missing",
                "message": "no Blender found, so nothing can path-trace this scene",
                "hint": "set BLENDER or install Blender; the three.js preview still renders without it",
                "fix_op": null,
                "doc": "docs/PLAN-QC.md",
            }
        }));
    };

    // The spec the script reads: the file as written, plus the frame range, sample count and the
    // glTF resolved against the spec's own directory.
    if let Some(obj) = spec.as_object_mut() {
        obj.insert("frames".into(), json!([lo, hi]));
        obj.insert("samples".into(), json!(samples));
        if let Some(gltf) = obj.get("gltf").and_then(Value::as_str).map(str::to_string) {
            let candidate = scene_path
                .parent()
                .map(|p| p.join(&gltf))
                .filter(|p| p.is_file())
                .unwrap_or_else(|| PathBuf::from(&gltf));
            obj.insert("gltf".into(), json!(candidate.display().to_string()));
        }
    }

    let out_dir = PathBuf::from(out);
    fs::create_dir_all(&out_dir).map_err(|e| io_err(&out_dir, &e))?;
    // Blender resolves a relative render path against its own working directory, not ours, so the
    // sequence is written to an absolute path and then counted.
    let out_dir = fs::canonicalize(&out_dir).map_err(|e| io_err(&out_dir, &e))?;
    let work = std::env::temp_dir().join(format!("kinema-blender-{}", std::process::id()));
    fs::create_dir_all(&work).map_err(|e| io_err(&work, &e))?;
    let script_path = work.join("kinema_blender_render.py");
    let spec_path = work.join("scene.json");
    fs::write(&script_path, SCRIPT).map_err(|e| io_err(&script_path, &e))?;
    fs::write(
        &spec_path,
        serde_json::to_string_pretty(&spec).unwrap_or_default(),
    )
    .map_err(|e| io_err(&spec_path, &e))?;

    let started = std::time::Instant::now();
    let output = Command::new(&exe)
        .arg("-b")
        .arg("-P")
        .arg(&script_path)
        .arg("--")
        .arg(&spec_path)
        .arg(&out_dir)
        .output()
        .map_err(|e| io_err(&exe, &e))?;
    let ms = started.elapsed().as_millis() as u64;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let failed = !output.status.success() || !stdout.contains("kinema: rendered frames");
    let tail: Vec<&str> = stderr
        .lines()
        .chain(stdout.lines())
        .filter(|l| !l.trim().is_empty())
        .rev()
        .take(12)
        .collect();

    let mut frames: Vec<String> = Vec::new();
    for i in lo..=hi {
        for name in [
            format!("frame-{:04}.png", i + 1),
            format!("frame-{:04}.png", i),
        ] {
            let p = out_dir.join(&name);
            if p.is_file() {
                frames.push(tidy(&p));
                break;
            }
        }
    }

    let _ = fs::remove_dir_all(&work);
    // A render that wrote nothing is a failure even when Blender exited zero: the honest signal is
    // the files on disk, not the exit status.
    let failed = failed || frames.is_empty();
    if failed {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "blender-failed",
                "message": format!("Blender exited with {} and no completion line", output.status),
                "hint": "read the tail: a missing glTF, a GPU without OptiX, or a Cycles build without denoising are the usual causes",
                "fix_op": null,
                "doc": "docs/PLAN-QC.md",
            },
            "blender": { "path": exe.display().to_string(), "version": version },
            "tail": tail,
            "render_ms": ms,
        }));
    }
    Ok(json!({
        "ok": true,
        "blender": { "path": exe.display().to_string(), "version": version },
        "renderer": "Cycles",
        "samples": samples,
        "frames": frames,
        "frames_written": frames.len(),
        "out": tidy(&out_dir),
        "render_ms": ms,
        "scene": scene_path.display().to_string(),
        "next": "the PNG sequence is an ordinary source: `kin assets video add <dir>` (or point a video layer at it), then bake the beat with `kin compose bake`",
    }))
}
