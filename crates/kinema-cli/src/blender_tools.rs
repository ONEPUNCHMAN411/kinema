//! `kin asset hero-ship` and `kin asset scan-prep`: Kinema's Blender asset tools (L1, L2.1).
//!
//! Both run a script shipped with Kinema (`tools/blender/hero_ship.py`, `tools/blender/scan_prep.py`)
//! in Blender, on this machine or on the server:
//!
//!   kin asset hero-ship <base.glb> --out hero.glb [--seed n] [--panel f] [--greeble f] [--tex px]
//!       [--forward -y] [--render <dir>] [--before] [--samples n] [--res pct]
//!   kin asset scan-prep <scan.glb|gltf|obj|ply|stl> --out <dir> [--mid 0.25] [--far 0.05] [--tex px]
//!
//! Remote: `--remote user@host` (or KINEMA_BLENDER_REMOTE) with `--key` (KINEMA_BLENDER_KEY) and
//! `--remote-blender <path>` (KINEMA_BLENDER_REMOTE_EXE). `--remote-input` says the input path is
//! already on the server (big scans and libraries live there, not on this PC); `--keep-remote <dir>`
//! leaves the results in that server folder instead of copying them back.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{get, has, io_err, positionals, usage, R};

const HERO_SHIP: &str = include_str!("../../../tools/blender/hero_ship.py");
const SCAN_PREP: &str = include_str!("../../../tools/blender/scan_prep.py");
const MODEL_OPS: &str = include_str!("../../../tools/blender/model_ops.py");
const PYRO_SIM: &str = include_str!("../../../tools/blender/pyro_sim.py");
const LIQUID_SIM: &str = include_str!("../../../tools/blender/liquid_sim.py");
const RIG_TOOLS: &str = include_str!("../../../tools/blender/rig_tools.py");
const LIQUID_FLAGS: [&str; 6] = ["--scene", "--res", "--frames", "--fps", "--size", "--viscosity"];
const PYRO_FLAGS: [&str; 14] = [
    "--emitter", "--radius", "--thickness", "--res", "--frames", "--radial", "--gravity", "--vorticity",
    "--flame-vorticity", "--burn", "--fuel", "--noise", "--dissolve", "--report-only",
];

/// Flags passed straight through to each script.
const HERO_FLAGS: [&str; 8] = ["--seed", "--panel", "--greeble", "--tex", "--forward", "--samples", "--res", "--render"];
const SCAN_FLAGS: [&str; 6] = ["--mid", "--far", "--far-iou", "--tex", "--floaters", "--name"];

fn tool_err(code: &'static str, message: String, hint: &str) -> Value {
    json!({ "ok": false, "error": { "code": code, "message": message, "hint": hint, "fix_op": null, "doc": "docs/PLAN-HERO-QUALITY.md" } })
}

/// The script arguments after `--`, with paths replaced by `input` and `output`.
fn script_args(argv: &[String], flags: &[&str], input: &str, output: &str, render: Option<&str>) -> Vec<String> {
    let mut out = vec!["--in".to_string(), input.to_string(), "--out".to_string(), output.to_string()];
    for f in flags {
        if *f == "--render" {
            continue;
        }
        if let Some(v) = get(argv, f) {
            out.push((*f).to_string());
            out.push(v.to_string());
        }
    }
    if let Some(r) = render {
        out.push("--render".into());
        out.push(r.into());
        if has(argv, "--before") {
            out.push("--before".into());
        }
    }
    out
}

pub fn hero_ship(argv: &[String]) -> R {
    let pos = positionals(argv);
    let input = pos.get(2).ok_or_else(|| usage("kin asset hero-ship <base.glb> --out hero.glb [--render dir] [--before] [--remote user@host]"))?;
    let out = get(argv, "--out").or_else(|| get(argv, "-o")).ok_or_else(|| usage("kin asset hero-ship needs --out hero.glb"))?;
    run("hero_ship.py", HERO_SHIP, argv, input, out, true, &HERO_FLAGS)
}

const MODEL_USAGE: &str = "kin model [<mesh>] --ops ops.json --out out.glb [--render dir] [--silhouette side,front,top,shot] [--camera camera.json] [--remote user@host]";
const SILHOUETTE_VIEWS: [&str; 7] = ["front", "back", "side", "right", "left", "top", "shot"];

/// `kin model [<mesh>] --ops ops.json --out out.glb [--render <dir>]`: granular Blender modelling
/// operations, one step at a time, each reported (tools/blender/model_ops.py lists the ops). Start
/// from a mesh, or from a `primitive` op with no mesh. `--silhouette` adds flat black-on-white
/// orthographic views (and "shot") with their measured box and aspect; `--camera` renders the model
/// from the shot's camera (a bridge camera, a motion-manifest key, or a list of keys).
pub fn model(argv: &[String]) -> R {
    let pos = positionals(argv);
    // `--render` is not a value flag (verify uses it bare), so its folder shows up as a positional.
    let render_dir = get(argv, "--render");
    let input = pos.get(1).map(String::as_str).filter(|p| Some(*p) != render_dir).unwrap_or("");
    let ops_path = get(argv, "--ops").ok_or_else(|| usage(MODEL_USAGE))?;
    if let Some(views) = get(argv, "--silhouette") {
        let bad: Vec<&str> = views.split(',').map(str::trim).filter(|v| !v.is_empty() && !SILHOUETTE_VIEWS.contains(v)).collect();
        if !bad.is_empty() {
            return Err(usage(&format!("unknown silhouette view {bad:?}; use {}", SILHOUETTE_VIEWS.join(", "))));
        }
        if views.split(',').any(|v| v.trim() == "shot") && get(argv, "--camera").is_none() {
            return Err(usage("the shot silhouette needs --camera camera.json"));
        }
    }
    if (has(argv, "--silhouette") || has(argv, "--camera")) && render_dir.is_none() {
        return Err(usage("--silhouette and --camera need --render <dir> for the images"));
    }
    let out = get(argv, "--out").or_else(|| get(argv, "-o")).ok_or_else(|| usage("kin model needs --out out.glb"))?;
    let text = fs::read_to_string(ops_path).map_err(|e| io_err(Path::new(ops_path), &e))?;
    let ops: Value = serde_json::from_str(&text).map_err(|e| usage(&format!("{ops_path} is not JSON: {e}")))?;
    if !ops.is_array() {
        return Err(usage("the ops file is a JSON list of steps"));
    }
    // Ship the op list inside the script, so remote runs need no extra file.
    let mut script = MODEL_OPS.replacen("OPS_INLINE = None", &format!("OPS_INLINE = json.loads({:?})", ops.to_string()), 1);
    if let Some(cam_path) = get(argv, "--camera") {
        let text = fs::read_to_string(cam_path).map_err(|e| io_err(Path::new(cam_path), &e))?;
        let cam: Value = serde_json::from_str(&text).map_err(|e| usage(&format!("{cam_path} is not JSON: {e}")))?;
        if !(cam.is_object() || cam.is_array()) {
            return Err(usage("the camera file is a camera object or a list of motion-manifest keys"));
        }
        script = script.replacen("CAMERA_INLINE = None", &format!("CAMERA_INLINE = json.loads({:?})", cam.to_string()), 1);
    }
    run("model_ops.py", &script, argv, input, out, true, &["--silhouette"])
}

/// `kin vfx pyro-sim --out <name> [--emitter ring|sphere|plane|mesh] [--in mesh.glb] ...`: hero fire
/// with Blender's gas solver (tools/blender/pyro_sim.py lists the settings). On the server the VDB
/// frames stay there, under `$HOME/kinema-assets/pyro/<name>` unless `--keep-remote` says otherwise;
/// the log's `volume` line is the entry to paste into a scene spec's `volumes`.
pub fn pyro_sim(argv: &[String]) -> R {
    let out = get(argv, "--out").or_else(|| get(argv, "-o")).ok_or_else(|| usage("kin vfx pyro-sim --out <name> [--emitter ring|sphere|plane|mesh] [--in mesh.glb] [--radius 1] [--res 160] [--frames 96] [--radial 0] [--gravity 1] [--noise 0] [--remote user@host]"))?;
    let input = get(argv, "--in").unwrap_or("");
    let remote = get(argv, "--remote").is_some() || std::env::var("KINEMA_BLENDER_REMOTE").is_ok();
    let mut args = argv.to_vec();
    // Volume frames are hundreds of megabytes: on the server they stay on the server.
    if remote && get(argv, "--keep-remote").is_none() {
        args.push("--keep-remote".into());
        args.push("$HOME/kinema-assets/pyro".into());
    }
    if !input.is_empty() {
        args.push("--remote-input".into());
    }
    let mut out_val = run("pyro_sim.py", PYRO_SIM, &args, input, out, false, &PYRO_FLAGS)?;
    if let Some(o) = out_val.as_object_mut() {
        o.insert("next".into(), json!("paste the log's `volume` entry into a scene spec's volumes (set blackbody, flame_floor, flame_gamma, kelvin_max), then kin blender render --scene <spec> --remote ..."));
    }
    Ok(out_val)
}

/// `kin vfx liquid-sim --out <name> [--scene dam|pour|drop] [--res 96] [--frames 72] ...`: liquid with
/// Blender's FLIP solver (tools/blender/liquid_sim.py). On the server the Alembic surface and the set
/// stay there (`$HOME/kinema-assets/liquid/<name>`); the log's `spec` line gives the scene-spec
/// `gltf`, `alembic` and camera to render it with `kin blender render`.
pub fn liquid_sim(argv: &[String]) -> R {
    let out = get(argv, "--out").or_else(|| get(argv, "-o")).ok_or_else(|| usage("kin vfx liquid-sim --out <name> [--scene dam|pour|drop] [--res 96] [--frames 72] [--fps 24] [--size 1] [--viscosity 0] [--remote user@host]"))?;
    let remote = get(argv, "--remote").is_some() || std::env::var("KINEMA_BLENDER_REMOTE").is_ok();
    let mut args = argv.to_vec();
    if remote && get(argv, "--keep-remote").is_none() {
        args.push("--keep-remote".into());
        args.push("$HOME/kinema-assets/liquid".into());
    }
    let mut v = run("liquid_sim.py", LIQUID_SIM, &args, "", out, false, &LIQUID_FLAGS)?;
    if let Some(o) = v.as_object_mut() {
        o.insert("next".into(), json!("put the log's spec (gltf, alembic, camera) in a scene spec with a sky or world and a sun, then kin blender render --scene <spec> --remote ..."));
    }
    Ok(v)
}

/// `kin rig mannequin --height 1.75 --out m.glb` builds a CC0 skinned mannequin;
/// `kin rig retarget <source.glb|bvh|fbx> --target <rig.glb> --out out.glb [--clips Dance,Wave|all]
/// [--root keep|in-place] [--map map.json]` moves clips onto another rig (tools/blender/rig_tools.py).
/// With --remote the target must already be on the server (pass its server path).
pub fn rig(argv: &[String]) -> R {
    let pos = positionals(argv);
    let out = get(argv, "--out").or_else(|| get(argv, "-o")).ok_or_else(|| usage("kin rig mannequin|retarget ... --out <file.glb>"))?;
    let mut args = argv.to_vec();
    match pos.get(1).map(String::as_str) {
        Some("mannequin") => {
            args.push("--mannequin".into());
            args.push(get(argv, "--height").unwrap_or("1.75").into());
            run("rig_tools.py", RIG_TOOLS, &args, "", out, true, &["--mannequin"])
        }
        Some("retarget") => {
            let input = pos.get(2).ok_or_else(|| usage("kin rig retarget <source.glb|bvh|fbx> --target <rig.glb> --out out.glb"))?;
            if get(argv, "--target").is_none() {
                return Err(usage("kin rig retarget needs --target <rig.glb> (on the server when --remote)"));
            }
            args.push("--retarget".into());
            args.push("1".into());
            run("rig_tools.py", RIG_TOOLS, &args, input, out, true, &["--retarget", "--target", "--clips", "--root", "--map"])
        }
        other => Err(usage(&format!("rig is mannequin or retarget, not `{}`", other.unwrap_or("")))),
    }
}

pub fn scan_prep(argv: &[String]) -> R {
    let pos = positionals(argv);
    let input = pos.get(2).ok_or_else(|| usage("kin asset scan-prep <scan> --out <dir> [--mid 0.25] [--far 0.05] [--far-iou 0.98] [--remote user@host]"))?;
    let out = get(argv, "--out").or_else(|| get(argv, "-o")).ok_or_else(|| usage("kin asset scan-prep needs --out <dir>"))?;
    run("scan_prep.py", SCAN_PREP, argv, input, out, false, &SCAN_FLAGS)
}

/// The files a model input needs: a .gltf brings its .bin and textures (its whole folder).
fn input_files(input: &Path) -> Vec<PathBuf> {
    let is_gltf = input.extension().is_some_and(|e| e.eq_ignore_ascii_case("gltf"));
    if !is_gltf {
        return vec![input.to_path_buf()];
    }
    vec![input.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))]
}

fn run(name: &str, script: &str, argv: &[String], input: &str, out: &str, out_is_file: bool, flags: &[&str]) -> R {
    let remote = get(argv, "--remote").map(str::to_string).or_else(|| std::env::var("KINEMA_BLENDER_REMOTE").ok());
    let Some(host) = remote else {
        return run_local(name, script, argv, input, out, flags);
    };
    let key = get(argv, "--key").map(str::to_string).or_else(|| std::env::var("KINEMA_BLENDER_KEY").ok());
    let exe = get(argv, "--remote-blender")
        .map(str::to_string)
        .or_else(|| std::env::var("KINEMA_BLENDER_REMOTE_EXE").ok())
        .unwrap_or_else(|| "blender".into());
    let exe = super::remote_path(&exe);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let dir = format!("kinema-blender/{}-{stamp}", std::process::id());
    let ssh = |cmd: &str| -> Result<std::process::Output, Value> {
        let mut c = Command::new("ssh");
        if let Some(k) = &key {
            c.arg("-i").arg(k);
        }
        c.args(["-o", "BatchMode=yes"]).arg(&host).arg(cmd);
        c.output().map_err(|e| usage(&format!("could not run ssh: {e}")))
    };
    let scp = |args: &[String]| -> Result<std::process::Output, Value> {
        let mut c = Command::new("scp");
        if let Some(k) = &key {
            c.arg("-i").arg(k);
        }
        c.args(["-q", "-r", "-o", "BatchMode=yes"]).args(args);
        c.output().map_err(|e| usage(&format!("could not run scp: {e}")))
    };
    let check = |o: std::process::Output, what: &str| -> Result<std::process::Output, Value> {
        if o.status.success() {
            Ok(o)
        } else {
            Err(tool_err("blender-remote", format!("{what} failed: {}", String::from_utf8_lossy(&o.stderr).trim()), "check --remote, --key and --remote-blender"))
        }
    };
    check(ssh(&format!("mkdir -p {dir}/in {dir}/out"))?, "creating the remote folder")?;
    let work = std::env::temp_dir().join(format!("kin-tool-{}", std::process::id()));
    fs::create_dir_all(&work).map_err(|e| io_err(&work, &e))?;
    let local_script = work.join(name);
    fs::write(&local_script, script).map_err(|e| io_err(&local_script, &e))?;
    check(scp(&[local_script.display().to_string(), format!("{host}:{dir}/{name}")])?, "copying the script")?;
    // The input: already on the server, or copied there (a .gltf with its folder).
    let remote_input = if input.is_empty() {
        String::new()
    } else if has(argv, "--remote-input") {
        super::remote_path(input)
    } else {
        let p = Path::new(input);
        if !p.exists() {
            return Err(tool_err("tool-input-missing", format!("no input at {input}"), "pass --remote-input when the file is on the server"));
        }
        for f in input_files(p) {
            check(scp(&[f.display().to_string(), format!("{host}:{dir}/in/")])?, "copying the input")?;
        }
        let file = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gltf")) {
            let folder = p.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            format!("$HOME/{dir}/in/{folder}/{file}")
        } else {
            format!("$HOME/{dir}/in/{file}")
        }
    };
    let keep = get(argv, "--keep-remote").map(super::remote_path);
    let out_name = Path::new(out).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "out".into());
    let remote_out_root = keep.clone().unwrap_or_else(|| format!("$HOME/{dir}/out"));
    let remote_out = format!("{remote_out_root}/{out_name}");
    let remote_render = get(argv, "--render").map(|_| format!("{remote_out_root}/renders"));
    let quoted: Vec<String> = script_args(argv, flags, &remote_input, &remote_out, remote_render.as_deref())
        .into_iter()
        .map(|a| if a.contains('$') { format!("\"{a}\"") } else { format!("'{}'", a.replace('\'', "'\\''")) })
        .collect();
    let cmd = format!("mkdir -p {remote_out_root} && cd {dir} && {exe} -b --factory-startup --python {name} -- {} 2>&1 | grep -E '^\\[(hero_ship|scan_prep|model_ops|pyro_sim|liquid_sim|rig_tools)|Error|Traceback' | tail -30", quoted.join(" "));
    let ran = ssh(&cmd)?;
    let log = String::from_utf8_lossy(&ran.stdout).to_string();
    if !log.contains("] done") {
        let _ = ssh(&format!("rm -rf {dir}"));
        let err = String::from_utf8_lossy(&ran.stderr).to_string();
        let tail: Vec<&str> = log.lines().chain(err.lines()).rev().take(12).collect::<Vec<_>>().into_iter().rev().collect();
        return Err(tool_err("blender-tool-failed", format!("{name} did not finish on {host}"), &tail.join("
")));
    }
    // scp (SFTP mode) does not expand $HOME: the copies below use home-relative paths.
    let mut fetched = Vec::new();
    if keep.is_none() {
        let local_out = PathBuf::from(out);
        let dest = if out_is_file { local_out.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from(".")) } else { local_out.clone() };
        fs::create_dir_all(&dest).map_err(|e| io_err(&dest, &e))?;
        if out_is_file {
            let stem = Path::new(&out_name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            for remote_file in [remote_out.clone(), format!("{remote_out_root}/{stem}.json")] {
                check(scp(&[format!("{host}:{}", remote_file.replace("$HOME/", "")), dest.display().to_string()])?, "copying results back")?;
            }
            fetched.push(local_out.display().to_string());
        } else {
            check(scp(&[format!("{host}:{}/.", remote_out.replace("$HOME/", "")), dest.display().to_string()])?, "copying results back")?;
            fetched.push(dest.display().to_string());
        }
        if let (Some(r), Some(local_r)) = (&remote_render, get(argv, "--render")) {
            fs::create_dir_all(local_r).map_err(|e| io_err(Path::new(local_r), &e))?;
            check(scp(&[format!("{host}:{}/.", r.replace("$HOME/", "")), local_r.to_string()])?, "copying renders back")?;
            fetched.push(local_r.to_string());
        }
        let _ = ssh(&format!("rm -rf {dir}"));
    } else {
        let _ = ssh(&format!("rm -rf {dir}/in {dir}/{name}"));
    }
    let _ = fs::remove_dir_all(&work);
    Ok(json!({ "ok": true, "tool": name, "host": host, "log": log.lines().collect::<Vec<_>>(),
        "results": if keep.is_some() { json!({ "on_server": remote_out }) } else { json!(fetched) } }))
}

fn run_local(name: &str, script: &str, argv: &[String], input: &str, out: &str, flags: &[&str]) -> R {
    let Some((exe, version)) = super::blender::find() else {
        return Err(tool_err("blender-missing", "no Blender on this machine".into(), "pass --remote user@host to run it on the server, or install Blender 4.2+"));
    };
    let work = std::env::temp_dir().join(format!("kin-tool-{}", std::process::id()));
    fs::create_dir_all(&work).map_err(|e| io_err(&work, &e))?;
    let path = work.join(name);
    fs::write(&path, script).map_err(|e| io_err(&path, &e))?;
    if let Some(parent) = Path::new(out).parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
    }
    let args = script_args(argv, flags, input, out, get(argv, "--render"));
    let o = Command::new(&exe)
        .args(["-b", "--factory-startup", "--python"])
        .arg(&path)
        .arg("--")
        .args(&args)
        .output()
        .map_err(|e| usage(&format!("could not start Blender: {e}")))?;
    let text = String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr);
    let log: Vec<&str> = text.lines().filter(|l| l.starts_with("[hero_ship") || l.starts_with("[scan_prep") || l.starts_with("[model_ops") || l.starts_with("[pyro_sim") || l.starts_with("[liquid_sim") || l.starts_with("[rig_tools") || l.contains("Error") || l.contains("Traceback")).collect();
    let _ = fs::remove_dir_all(&work);
    if !text.contains("] done") {
        return Err(tool_err("blender-tool-failed", format!("{name} did not finish"), &log.join("\n")));
    }
    Ok(json!({ "ok": true, "tool": name, "blender": { "path": exe.display().to_string(), "version": version }, "log": log, "results": out }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_are_embedded_and_flags_pass_through() {
        assert!(HERO_SHIP.contains("L1.1") && SCAN_PREP.contains("L2.1"));
        let argv: Vec<String> = ["asset", "hero-ship", "a.glb", "--out", "h.glb", "--seed", "3", "--render", "r", "--before", "--panel", "0.1"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let a = script_args(&argv, &HERO_FLAGS, "IN", "OUT", Some("R"));
        assert_eq!(&a[..4], &["--in", "IN", "--out", "OUT"]);
        assert!(a.windows(2).any(|w| w[0] == "--seed" && w[1] == "3"));
        assert!(a.windows(2).any(|w| w[0] == "--panel" && w[1] == "0.1"));
        assert!(a.windows(2).any(|w| w[0] == "--render" && w[1] == "R"));
        assert!(a.contains(&"--before".to_string()));
    }

    #[test]
    fn a_gltf_input_brings_its_folder() {
        assert_eq!(input_files(Path::new("scans/bust/bust.gltf")), vec![PathBuf::from("scans/bust")]);
        assert_eq!(input_files(Path::new("ship.glb")), vec![PathBuf::from("ship.glb")]);
    }
}
