//! `kin ext`: extensions that agents write to give Kinema a capability it lacks (Workstream R).
//!
//! An extension is a folder with a `kinema-ext.json` manifest, an entry, tests, a look test and a
//! skill. This verb scaffolds one, validates it, proves it (licence scan, skill vet, its own tests,
//! determinism by rendering the look test twice) and registers it per project with a trust level:
//!
//! - `candidate`: registered, not yet proven (or changed since it was proven)
//! - `verified`: `kin ext test` passed on exactly these files (content hash)
//! - `trusted`: the owner approved it (`kin ext trust`); only the owner decides this
//!
//! Subcommands: `new <kind> <id> [--dir d]`, `validate <dir>`, `test <dir>`, `add <dir>`, `list`,
//! `info <id|dir>`, `enable <id>`, `disable <id>`, `remove <id>`, `trust <id>`, `run <id>`.
//! Registry: `<project>/.kinema/ext/registry.json` (project = `--project`, else the working directory).
//!
//! Rules enforced here, from docs/UPGRADE-PLAN.md §0 and Workstream R:
//! - licences: only MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, Zlib and CC0-1.0
//! - no GPL/AGPL/LGPL text anywhere in the folder (GPL tools run as separate programs, never copied in)
//! - provenance is required: "clean-room" from named public sources, or "port" of permissive code
//! - capabilities beyond the default (no network, no programs, project files only) need the owner

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use super::{get, io_err, usage, R};

pub const API_VERSION: u64 = 1;
const MANIFEST: &str = "kinema-ext.json";
const REPORT: &str = ".kinema-ext-report.json";

pub const COMPOSE_KINDS: &[&str] = &[
    "material",
    "geometry",
    "deformer",
    "field",
    "effect",
    "particle-behaviour",
    "finish-pass",
    "camera-rig",
    "animator",
    "transition",
    "audio",
];
pub const EXTERNAL_KINDS: &[&str] = &["check", "verb", "blender-op", "skill-pack"];
pub const LICENCES: &[&str] = &["MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "Zlib", "CC0-1.0"];
pub const CAPABILITIES: &[&str] = &["network", "exec", "fs-outside-project"];

fn fail(code: &str, message: impl Into<String>, hint: &str) -> Value {
    json!({ "ok": false, "error": { "code": code, "message": message.into(), "hint": hint, "fix_op": null, "doc": "docs/UPGRADE-PLAN.md#workstream-r" } })
}

pub fn cmd(argv: &[String]) -> R {
    let pos = super::positionals(argv);
    let sub = pos.get(1).map(String::as_str).unwrap_or("list");
    let arg = pos.get(2).cloned();
    match sub {
        "new" => {
            let kind = arg.ok_or_else(|| usage("kin ext new <kind> <id> [--dir <path>]"))?;
            let id = pos.get(3).cloned().ok_or_else(|| usage("kin ext new <kind> <id> [--dir <path>]"))?;
            scaffold(&kind, &id, get(argv, "--dir").map(PathBuf::from))
        }
        "validate" => {
            let dir = PathBuf::from(arg.ok_or_else(|| usage("kin ext validate <dir>"))?);
            let (manifest, problems) = load_and_validate(&dir)?;
            Ok(json!({ "ok": problems.is_empty(), "id": manifest.get("id"), "problems": problems }))
        }
        "test" => test(&PathBuf::from(arg.ok_or_else(|| usage("kin ext test <dir>"))?)),
        "add" => add(&PathBuf::from(arg.ok_or_else(|| usage("kin ext add <dir> [--project p]"))?), &project_dir(argv)),
        "list" => list(&project_dir(argv)),
        "info" => info(&arg.ok_or_else(|| usage("kin ext info <id|dir>"))?, &project_dir(argv)),
        "enable" | "disable" => set_enabled(&arg.ok_or_else(|| usage("kin ext enable|disable <id>"))?, sub == "enable", &project_dir(argv)),
        "remove" => remove(&arg.ok_or_else(|| usage("kin ext remove <id>"))?, &project_dir(argv)),
        "trust" => trust(&arg.ok_or_else(|| usage("kin ext trust <id>"))?, &project_dir(argv)),
        "run" => run(&arg.ok_or_else(|| usage("kin ext run <id> [--project p]"))?, &project_dir(argv), argv),
        "export" => {
            let id = arg.ok_or_else(|| usage("kin ext export <id> --out <dir|file.zip>"))?;
            let out = get(argv, "--out").or_else(|| get(argv, "-o")).ok_or_else(|| usage("kin ext export <id> --out <dir|file.zip>"))?;
            export(&id, Path::new(out), &project_dir(argv))
        }
        "import" => import(&PathBuf::from(arg.ok_or_else(|| usage("kin ext import <dir> [--project p]"))?), &project_dir(argv)),
        other => Err(usage(&format!(
            "ext is new, validate, test, add, list, info, enable, disable, remove, trust, run, export or import, not `{other}`"
        ))),
    }
}

fn project_dir(argv: &[String]) -> PathBuf {
    get(argv, "--project").map(PathBuf::from).unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

// ---------------------------------------------------------------------------------------------
// Manifest

fn read_json(path: &Path) -> Result<Value, Value> {
    let bytes = fs::read(path).map_err(|e| io_err(path, &e))?;
    serde_json::from_slice(&bytes).map_err(|e| fail("ext-manifest", format!("{}: not JSON: {e}", path.display()), "fix the JSON syntax"))
}

pub fn valid_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split('.').collect();
    parts.len() >= 2
        && parts.iter().enumerate().all(|(i, p)| {
            !p.is_empty()
                && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || (i > 0 && c == '-'))
                && !p.starts_with('-')
        })
}

fn valid_semver(v: &str) -> bool {
    let core = v.split('-').next().unwrap_or("");
    let nums: Vec<&str> = core.split('.').collect();
    nums.len() == 3 && nums.iter().all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// Everything wrong with a manifest, as sentences. Empty means valid.
pub fn validate_manifest(m: &Value, dir: &Path) -> Vec<String> {
    let mut p = Vec::new();
    let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("");
    let id = s("id");
    if !valid_id(id) {
        p.push(format!("id `{id}` must be reverse-domain lower case, e.g. owner.neon-tube"));
    }
    if !valid_semver(s("version")) {
        p.push(format!("version `{}` must be MAJOR.MINOR.PATCH", s("version")));
    }
    if m.get("api").and_then(Value::as_u64) != Some(API_VERSION) {
        p.push(format!("api must be {API_VERSION}"));
    }
    let kind = s("kind");
    if !COMPOSE_KINDS.contains(&kind) && !EXTERNAL_KINDS.contains(&kind) {
        p.push(format!("kind `{kind}` is not one of {}, {}", COMPOSE_KINDS.join(", "), EXTERNAL_KINDS.join(", ")));
    }
    if s("name").trim().is_empty() {
        p.push("name is empty".into());
    }
    if s("summary").trim().is_empty() {
        p.push("summary is empty: say in one sentence what it adds".into());
    }
    if !LICENCES.contains(&s("licence")) {
        p.push(format!("licence `{}` is not allowed; use one of {}", s("licence"), LICENCES.join(", ")));
    }
    match m.get("provenance") {
        Some(prov) => match prov.get("type").and_then(Value::as_str) {
            Some("clean-room") => {
                let n = prov.get("sources").and_then(Value::as_array).map_or(0, Vec::len);
                if n == 0 {
                    p.push("provenance clean-room needs at least one public source (docs, paper, video)".into());
                }
            }
            Some("port") => {
                if prov.get("from").and_then(Value::as_str).unwrap_or("").is_empty() {
                    p.push("provenance port needs `from` (the repository it was ported from)".into());
                }
                let lic = prov.get("licence").and_then(Value::as_str).unwrap_or("");
                if !LICENCES.contains(&lic) {
                    p.push(format!("provenance port licence `{lic}` is not permissive; only {} code may be ported", LICENCES.join(", ")));
                }
            }
            Some("original") => {}
            other => p.push(format!("provenance type `{}` must be clean-room, port or original", other.unwrap_or(""))),
        },
        None => p.push("provenance is missing: say where the idea or code came from".into()),
    }
    let caps: Vec<&str> = m.get("capabilities").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    for c in &caps {
        if !CAPABILITIES.contains(c) {
            p.push(format!("capability `{c}` is unknown; known: {}", CAPABILITIES.join(", ")));
        }
    }
    if m.get("deterministic").and_then(Value::as_bool) != Some(true) {
        p.push("deterministic must be true: an extension is a pure function of params, frame and seed".into());
    }
    let need_file = |key: &str, p: &mut Vec<String>| {
        let f = s(key);
        if f.is_empty() {
            p.push(format!("`{key}` is missing"));
        } else if !inside(dir, f) {
            p.push(format!("`{key}` ({f}) must be a relative path inside the extension folder"));
        } else if !dir.join(f).is_file() {
            p.push(format!("`{key}` ({f}) does not exist"));
        }
    };
    need_file("skill", &mut p);
    if COMPOSE_KINDS.contains(&kind) {
        need_file("entry", &mut p);
        match m.get("look_test") {
            Some(lt) => {
                let e = lt.get("entry").and_then(Value::as_str).unwrap_or("");
                if e.is_empty() || !inside(dir, e) || !dir.join(e).is_file() {
                    p.push("look_test.entry must name a .tsx file in the folder".into());
                }
                if lt.get("comp").and_then(Value::as_str).unwrap_or("").is_empty() {
                    p.push("look_test.comp is missing".into());
                }
                if lt.get("frame").and_then(Value::as_u64).is_none() {
                    p.push("look_test.frame is missing".into());
                }
            }
            None => p.push("look_test is missing: every compose extension proves itself with a rendered frame".into()),
        }
    }
    match kind {
        "check" | "verb" => {
            let ok = m.get("command").and_then(Value::as_array).is_some_and(|a| !a.is_empty() && a.iter().all(Value::is_string));
            if !ok {
                p.push("`command` must be a non-empty array of strings (program and arguments), run in the extension folder".into());
            }
            if kind == "check" && !s("code").chars().all(|c| c.is_ascii_uppercase() || c == '-') {
                p.push("`code` must be an upper-case check code such as EXT-NEON-GLOW".into());
            }
            if kind == "check" && s("code").is_empty() {
                p.push("`code` is missing".into());
            }
        }
        "blender-op" => need_file("script", &mut p),
        _ => {}
    }
    p
}

fn inside(dir: &Path, rel: &str) -> bool {
    let path = Path::new(rel);
    !path.is_absolute() && path.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) && dir.join(rel).starts_with(dir)
}

fn load_and_validate(dir: &Path) -> Result<(Value, Vec<String>), Value> {
    let path = dir.join(MANIFEST);
    if !path.is_file() {
        return Err(fail("ext-manifest", format!("{} has no {MANIFEST}", dir.display()), "run `kin ext new <kind> <id>` to scaffold one"));
    }
    let m = read_json(&path)?;
    let problems = validate_manifest(&m, dir);
    Ok((m, problems))
}

// ---------------------------------------------------------------------------------------------
// Scans and hashes

fn files_of(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if name != "node_modules" && name != ".git" && name != "out" {
                    stack.push(p);
                }
            } else if name != REPORT {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// blake3 over every file's relative path and bytes, in a stable order (the report is excluded).
pub fn content_hash(dir: &Path) -> String {
    let mut h = blake3::Hasher::new();
    for f in files_of(dir) {
        let rel = f.strip_prefix(dir).unwrap_or(&f).to_string_lossy().replace('\\', "/");
        h.update(rel.as_bytes());
        h.update(&[0]);
        if let Ok(bytes) = fs::read(&f) {
            h.update(&(bytes.len() as u64).to_le_bytes());
            h.update(&bytes);
        }
    }
    h.finalize().to_hex().to_string()
}

const GPL_MARKERS: &[&str] = &[
    "gnu general public license",
    "gnu affero general public license",
    "gnu lesser general public license",
    "spdx-license-identifier: gpl",
    "spdx-license-identifier: agpl",
    "spdx-license-identifier: lgpl",
];

/// Files that carry GPL-family licence text: (relative path, marker).
pub fn gpl_scan(dir: &Path) -> Vec<(String, String)> {
    let mut hits = Vec::new();
    for f in files_of(dir) {
        let Ok(bytes) = fs::read(&f) else { continue };
        if bytes.len() > 4_000_000 {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes).to_lowercase();
        for m in GPL_MARKERS {
            if text.contains(m) {
                hits.push((f.strip_prefix(dir).unwrap_or(&f).to_string_lossy().replace('\\', "/"), (*m).to_string()));
                break;
            }
        }
    }
    hits
}

// ---------------------------------------------------------------------------------------------
// test

fn step(name: &str, ok: bool, detail: Value) -> Value {
    json!({ "step": name, "ok": ok, "detail": detail })
}

fn test(dir: &Path) -> R {
    let dir = fs::canonicalize(dir).map_err(|e| io_err(dir, &e))?;
    let dir = strip_verbatim(&dir);
    let (m, problems) = load_and_validate(&dir)?;
    let mut steps = vec![step("manifest", problems.is_empty(), json!(problems))];

    let gpl = gpl_scan(&dir);
    steps.push(step("licence-scan", gpl.is_empty(), json!(gpl.iter().map(|(f, mk)| json!({ "file": f, "marker": mk })).collect::<Vec<_>>())));

    // The skill: parses as a Kinema skill pack and passes the same vet `kin skills vet` applies.
    let skill_path = dir.join(m.get("skill").and_then(Value::as_str).unwrap_or("skill.json"));
    let skill_problems = match fs::read(&skill_path) {
        Ok(b) => match kinema_taste::parse_pack(&b) {
            Ok(pack) => kinema_taste::vet(&pack),
            Err(e) => vec![e],
        },
        Err(e) => vec![format!("{}: {e}", skill_path.display())],
    };
    steps.push(step("skill", skill_problems.is_empty(), json!(skill_problems)));

    let kind = m.get("kind").and_then(Value::as_str).unwrap_or("");
    let has_tests = files_of(&dir).iter().any(|f| f.to_string_lossy().ends_with(".test.ts") || f.to_string_lossy().ends_with(".test.tsx"));
    if COMPOSE_KINDS.contains(&kind) {
        // Unit tests: required.
        if has_tests {
            let r = bun(&["test"], &dir);
            steps.push(step("unit-tests", r.0, json!(tail(&r.1, 1200))));
        } else {
            steps.push(step("unit-tests", false, json!("no *.test.ts files: every extension ships tests")));
        }
        // Determinism: render the look test frame twice and compare file hashes.
        if let Some(lt) = m.get("look_test") {
            steps.push(determinism(&dir, lt));
        }
    } else if kind == "check" || kind == "verb" {
        let r = run_command(&m, &dir, &json!({ "probe": true, "project": Value::Null }));
        steps.push(step("protocol", r.is_ok(), r.unwrap_or_else(|e| e)));
    }

    let ok = steps.iter().all(|s| s["ok"] == json!(true));
    let hash = content_hash(&dir);
    let report = json!({
        "ok": ok,
        "id": m.get("id"),
        "version": m.get("version"),
        "status": if ok { "verified" } else { "failed" },
        "content_hash": hash,
        "steps": steps,
    });
    let _ = fs::write(dir.join(REPORT), serde_json::to_vec_pretty(&report).unwrap_or_default());
    if ok {
        Ok(report)
    } else {
        Err(json!({ "ok": false, "error": { "code": "ext-test-failed", "message": format!("{} failed its tests", m.get("id").and_then(Value::as_str).unwrap_or("?")), "hint": "fix the failing steps listed in `report.steps`", "fix_op": null, "doc": "docs/UPGRADE-PLAN.md#workstream-r" }, "report": report }))
    }
}

fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
}

fn tail(s: &str, n: usize) -> String {
    let start = s.len().saturating_sub(n);
    let mut i = start;
    while !s.is_char_boundary(i) {
        i += 1;
    }
    s[i..].to_string()
}

fn bun(args: &[&str], cwd: &Path) -> (bool, String) {
    let bun = match super::compose::locate_bun(std::env::var_os("KINEMA_BUN"), std::env::var_os("PATH")) {
        Ok(b) => b,
        Err(e) => return (false, e.to_string()),
    };
    match Command::new(bun).args(args).current_dir(cwd).output() {
        Ok(o) => (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))),
        Err(e) => (false, e.to_string()),
    }
}

fn determinism(dir: &Path, lt: &Value) -> Value {
    let kc = match super::compose::locate_kc() {
        Ok(k) => k,
        Err(e) => return step("determinism", false, e),
    };
    let entry = dir.join(lt.get("entry").and_then(Value::as_str).unwrap_or(""));
    let comp = lt.get("comp").and_then(Value::as_str).unwrap_or("");
    let frame = lt.get("frame").and_then(Value::as_u64).unwrap_or(0).to_string();
    let out = dir.join("out");
    let _ = fs::create_dir_all(&out);
    let mut hashes = Vec::new();
    for run in ["a", "b"] {
        let file = out.join(format!("look-{frame}-{run}.png"));
        let kc_s = kc.to_string_lossy().to_string();
        let entry_s = entry.to_string_lossy().to_string();
        let file_s = file.to_string_lossy().to_string();
        let r = bun(&[&kc_s, "still", &entry_s, "--comp", comp, "--frame", &frame, "--out", &file_s], dir);
        if !r.0 {
            return step("determinism", false, json!({ "render": run, "error": tail(&r.1, 1200) }));
        }
        match fs::read(&file) {
            Ok(b) => hashes.push(blake3::hash(&b).to_hex().to_string()),
            Err(e) => return step("determinism", false, json!(e.to_string())),
        }
    }
    let same = hashes[0] == hashes[1];
    step("determinism", same, json!({ "frame": frame, "hashes": hashes, "still": out.join(format!("look-{frame}-a.png")) }))
}

/// Run a check or verb extension: JSON request on stdin, JSON reply on stdout.
fn run_command(m: &Value, dir: &Path, request: &Value) -> Result<Value, Value> {
    let parts: Vec<String> = m.get("command").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let Some((prog, args)) = parts.split_first() else {
        return Err(json!("no command"));
    };
    let mut child = Command::new(prog).args(args).current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| json!(format!("could not start {prog}: {e}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(request.to_string().as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| json!(e.to_string()))?;
    let reply: Value = serde_json::from_slice(&out.stdout).map_err(|e| json!({ "error": format!("reply is not JSON: {e}"), "stderr": tail(&String::from_utf8_lossy(&out.stderr), 800) }))?;
    if m.get("kind").and_then(Value::as_str) == Some("check") && !reply.get("findings").is_some_and(Value::is_array) {
        return Err(json!({ "error": "a check reply needs a `findings` array", "reply": reply }));
    }
    Ok(reply)
}

// ---------------------------------------------------------------------------------------------
// Registry

fn registry_path(project: &Path) -> PathBuf {
    project.join(".kinema").join("ext").join("registry.json")
}

fn load_registry(project: &Path) -> BTreeMap<String, Value> {
    fs::read(registry_path(project))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.get("extensions").and_then(Value::as_object).cloned())
        .map(|m: Map<String, Value>| m.into_iter().collect())
        .unwrap_or_default()
}

fn save_registry(project: &Path, reg: &BTreeMap<String, Value>) -> Result<(), Value> {
    let path = registry_path(project);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
    }
    let body = json!({ "api": API_VERSION, "extensions": reg });
    fs::write(&path, serde_json::to_vec_pretty(&body).unwrap_or_default()).map_err(|e| io_err(&path, &e))
}

/// The trust level an entry has right now: a verified or trusted entry whose files changed falls back to candidate.
fn current_status(entry: &Value) -> String {
    let dir = PathBuf::from(entry.get("path").and_then(Value::as_str).unwrap_or(""));
    let recorded = entry.get("content_hash").and_then(Value::as_str).unwrap_or("");
    let status = entry.get("status").and_then(Value::as_str).unwrap_or("candidate");
    if !dir.is_dir() {
        return "missing".into();
    }
    if status != "candidate" && content_hash(&dir) != recorded {
        return "candidate (changed since it was proven)".into();
    }
    status.into()
}

fn add(dir: &Path, project: &Path) -> R {
    let dir = strip_verbatim(&fs::canonicalize(dir).map_err(|e| io_err(dir, &e))?);
    let (m, problems) = load_and_validate(&dir)?;
    if !problems.is_empty() {
        return Err(fail("ext-invalid", format!("the manifest has {} problem(s): {}", problems.len(), problems.join("; ")), "run `kin ext validate <dir>`"));
    }
    let id = m["id"].as_str().unwrap_or("").to_string();
    let hash = content_hash(&dir);
    let report = fs::read(dir.join(REPORT)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let verified = report.as_ref().is_some_and(|r| r["status"] == json!("verified") && r["content_hash"] == json!(hash));
    let caps: Vec<Value> = m.get("capabilities").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut reg = load_registry(project);
    let entry = json!({
        "id": id,
        "version": m["version"],
        "kind": m["kind"],
        "name": m["name"],
        "path": dir.to_string_lossy(),
        "content_hash": hash,
        "status": if verified { "verified" } else { "candidate" },
        "enabled": true,
        "capabilities": caps,
        "needs_owner": !caps.is_empty(),
    });
    reg.insert(id.clone(), entry.clone());
    save_registry(project, &reg)?;
    Ok(json!({ "ok": true, "added": entry, "note": if verified { "verified: its test report matches these files" } else { "candidate: run `kin ext test <dir>` and add it again to verify" } }))
}

fn list(project: &Path) -> R {
    let reg = load_registry(project);
    let rows: Vec<Value> = reg
        .values()
        .map(|e| json!({ "id": e["id"], "version": e["version"], "kind": e["kind"], "name": e["name"], "status": current_status(e), "enabled": e["enabled"], "needs_owner": e["needs_owner"] }))
        .collect();
    Ok(json!({ "ok": true, "registry": registry_path(project), "extensions": rows }))
}

fn info(what: &str, project: &Path) -> R {
    let dir = Path::new(what);
    if dir.join(MANIFEST).is_file() {
        let (m, problems) = load_and_validate(dir)?;
        return Ok(json!({ "ok": true, "manifest": m, "problems": problems, "content_hash": content_hash(dir) }));
    }
    let reg = load_registry(project);
    let e = reg.get(what).ok_or_else(|| fail("ext-unknown", format!("no extension `{what}` in this project"), "`kin ext list` shows what is registered"))?;
    let dir = PathBuf::from(e["path"].as_str().unwrap_or(""));
    let manifest = read_json(&dir.join(MANIFEST)).ok();
    Ok(json!({ "ok": true, "entry": e, "status": current_status(e), "manifest": manifest }))
}

fn with_entry(id: &str, project: &Path, f: impl FnOnce(&mut Value) -> Result<(), Value>) -> R {
    let mut reg = load_registry(project);
    let e = reg.get_mut(id).ok_or_else(|| fail("ext-unknown", format!("no extension `{id}` in this project"), "`kin ext list` shows what is registered"))?;
    f(e)?;
    let out = e.clone();
    save_registry(project, &reg)?;
    Ok(json!({ "ok": true, "entry": out }))
}

fn set_enabled(id: &str, on: bool, project: &Path) -> R {
    with_entry(id, project, |e| {
        e["enabled"] = json!(on);
        Ok(())
    })
}

fn remove(id: &str, project: &Path) -> R {
    let mut reg = load_registry(project);
    if reg.remove(id).is_none() {
        return Err(fail("ext-unknown", format!("no extension `{id}` in this project"), "`kin ext list` shows what is registered"));
    }
    save_registry(project, &reg)?;
    Ok(json!({ "ok": true, "removed": id, "note": "the folder itself was left alone" }))
}

/// Mark an extension trusted. The owner decides this; agents never run it on their own.
fn trust(id: &str, project: &Path) -> R {
    with_entry(id, project, |e| {
        let status = current_status(e);
        if status != "verified" && status != "trusted" {
            return Err(fail("ext-not-verified", format!("{id} is `{status}`; only a verified extension can be trusted"), "run `kin ext test <dir>` and `kin ext add <dir>` first"));
        }
        e["status"] = json!("trusted");
        e["trusted_by"] = json!(std::env::var("KIN_ACTOR").unwrap_or_else(|_| "owner".into()));
        Ok(())
    })
}

/// Run a check or verb extension against a project. Candidates refuse to run; capabilities need trust.
fn run(id: &str, project: &Path, argv: &[String]) -> R {
    let reg = load_registry(project);
    let e = reg.get(id).ok_or_else(|| fail("ext-unknown", format!("no extension `{id}` in this project"), "`kin ext list` shows what is registered"))?;
    let status = current_status(e);
    if status != "verified" && status != "trusted" {
        return Err(fail("ext-not-verified", format!("{id} is `{status}` and will not run"), "run `kin ext test <dir>` then `kin ext add <dir>`"));
    }
    if e["needs_owner"] == json!(true) && status != "trusted" {
        return Err(fail("ext-needs-owner", format!("{id} asks for capabilities {} and is not trusted", e["capabilities"]), "ask the owner to review it and run `kin ext trust`"));
    }
    if e["enabled"] != json!(true) {
        return Err(fail("ext-disabled", format!("{id} is disabled"), "`kin ext enable` it first"));
    }
    let dir = PathBuf::from(e["path"].as_str().unwrap_or(""));
    let m = read_json(&dir.join(MANIFEST))?;
    let kind = m["kind"].as_str().unwrap_or("");
    if kind != "check" && kind != "verb" {
        return Err(fail("ext-not-runnable", format!("{id} is a {kind}; only check and verb extensions run from the CLI"), "compose extensions are imported by the film"));
    }
    let args: Vec<&String> = argv.iter().skip_while(|a| a.as_str() != "--").skip(1).collect();
    let request = json!({ "probe": false, "project": project, "args": args });
    run_command(&m, &dir, &request).map_err(|err| fail("ext-run-failed", format!("{id} failed: {err}"), "run its command by hand in the extension folder to see the error"))
}

/// Findings from every enabled, verified or trusted check extension in the project (for `kin check`).
pub fn project_check_findings(project: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    for (id, e) in load_registry(project) {
        if e["kind"] != json!("check") || e["enabled"] != json!(true) {
            continue;
        }
        let status = current_status(&e);
        if (status != "verified" && status != "trusted") || (e["needs_owner"] == json!(true) && status != "trusted") {
            continue;
        }
        let dir = PathBuf::from(e["path"].as_str().unwrap_or(""));
        let Ok(m) = read_json(&dir.join(MANIFEST)) else { continue };
        match run_command(&m, &dir, &json!({ "probe": false, "project": project })) {
            Ok(reply) => {
                for f in reply["findings"].as_array().cloned().unwrap_or_default() {
                    let mut f = f;
                    if f.get("code").is_none() {
                        f["code"] = m["code"].clone();
                    }
                    f["extension"] = json!(id);
                    out.push(f);
                }
            }
            Err(err) => out.push(json!({ "code": "EXT-CHECK-FAILED", "severity": "warning", "extension": id, "message": err })),
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// new

fn rel_import(from_dir: &Path, target: &Path) -> String {
    let a: Vec<_> = from_dir.components().collect();
    let b: Vec<_> = target.components().collect();
    let common = a.iter().zip(&b).take_while(|(x, y)| x.as_os_str().eq_ignore_ascii_case(y.as_os_str())).count();
    let mut parts: Vec<String> = std::iter::repeat_n("..".to_string(), a.len() - common).collect();
    parts.extend(b[common..].iter().map(|c| c.as_os_str().to_string_lossy().to_string()));
    let s = parts.join("/");
    if s.starts_with("..") { s } else { format!("./{s}") }
}

fn camel(id: &str) -> String {
    let last = id.rsplit('.').next().unwrap_or(id);
    let mut out = String::new();
    let mut up = true;
    for c in last.chars() {
        if c == '-' {
            up = true;
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

fn run_body(kind: &str) -> &'static str {
    match kind {
        "material" => "  run(p) {\n    return new THREE.MeshStandardMaterial({ color: p.color as string, roughness: p.amount as number });\n  },",
        "geometry" => "  run(p) {\n    const s = p.amount as number;\n    return new THREE.BoxGeometry(s, s, s);\n  },",
        "deformer" => "  run(positions, p, ctx) {\n    const a = p.amount as number;\n    for (let i = 0; i < positions.length; i += 3) positions[i + 1]! += a * Math.sin(positions[i]! * 2 + ctx.t);\n  },",
        "field" => "  run(pos, p) {\n    const d = Math.hypot(pos[0], pos[1], pos[2]);\n    return Math.max(0, Math.min(1, 1 - d / (p.amount as number)));\n  },",
        "effect" => "  run(copy, p) {\n    return { ...copy, position: [copy.position[0], copy.position[1] + (p.amount as number) * copy.index, copy.position[2]] };\n  },",
        "particle-behaviour" => "  run(pt, p, _ctx, dt) {\n    pt.velocity[1] -= (p.amount as number) * dt;\n  },",
        "finish-pass" => "  run(p) {\n    return { glsl: 'return vec4(color.rgb * amount, color.a);', uniforms: { amount: p.amount as number } };\n  },",
        "camera-rig" => "  run(p, ctx) {\n    const a = ctx.t * 0.2;\n    const r = p.amount as number;\n    return { position: [Math.cos(a) * r, 1.5, Math.sin(a) * r], target: [0, 0.5, 0] };\n  },",
        "animator" => "  run(base, p, ctx) {\n    return base + (p.amount as number) * Math.sin(ctx.t * 2 * Math.PI);\n  },",
        "transition" => "  run(progress) {\n    return { outgoing: 1 - progress, incoming: progress };\n  },",
        "audio" => "  run(samples, _rate, p) {\n    const g = p.amount as number;\n    return samples.map((s) => s * g);\n  },",
        _ => "",
    }
}

fn scaffold(kind: &str, id: &str, dir: Option<PathBuf>) -> R {
    if !valid_id(id) {
        return Err(usage(&format!("id `{id}` must be reverse-domain lower case, e.g. owner.neon-tube")));
    }
    if !COMPOSE_KINDS.contains(&kind) && !EXTERNAL_KINDS.contains(&kind) {
        return Err(usage(&format!("kind `{kind}` is not one of {}, {}", COMPOSE_KINDS.join(", "), EXTERNAL_KINDS.join(", "))));
    }
    let dir = dir.unwrap_or_else(|| PathBuf::from(id));
    if dir.join(MANIFEST).exists() {
        return Err(fail("ext-exists", format!("{} already has a {MANIFEST}", dir.display()), "pick another --dir"));
    }
    fs::create_dir_all(&dir).map_err(|e| io_err(&dir, &e))?;
    let abs = strip_verbatim(&fs::canonicalize(&dir).map_err(|e| io_err(&dir, &e))?);
    let skill_id = format!("ext-{}", id.replace('.', "-"));
    let name = camel(id);
    let mut written = Vec::new();
    let mut write = |rel: &str, body: String| -> Result<(), Value> {
        let p = abs.join(rel);
        fs::write(&p, body).map_err(|e| io_err(&p, &e))?;
        written.push(rel.to_string());
        Ok(())
    };
    let mut manifest = json!({
        "id": id,
        "version": "0.1.0",
        "api": API_VERSION,
        "kind": kind,
        "name": name,
        "summary": "TODO: one sentence on what this adds to Kinema.",
        "licence": "MIT",
        "provenance": { "type": "clean-room", "sources": ["TODO: public docs, paper or demo video URL"], "notes": "Describe what the original tool does; never copy closed or GPL code." },
        "deterministic": true,
        "capabilities": [],
        "skill": "skill.json",
        "depends": []
    });
    if COMPOSE_KINDS.contains(&kind) {
        let ext_api = super::compose::locate_kc()
            .ok()
            .and_then(|kc| kc.parent().and_then(Path::parent).map(|p| p.join("src").join("ext").join("index.ts")))
            .map(|p| rel_import(&abs, &strip_verbatim(&fs::canonicalize(&p).unwrap_or(p))))
            .unwrap_or_else(|| "@kinema/compose/ext".to_string());
        let compose_src = ext_api.trim_end_matches("ext/index.ts").to_string();
        // `three` is imported by file from the compose package, so an extension folder anywhere on
        // disk bundles the same module the runtime uses (one copy of three, not two).
        let three_mod = if ext_api.starts_with("@kinema") {
            "three".to_string()
        } else {
            format!("{}node_modules/three/build/three.module.js", compose_src.trim_end_matches("src/"))
        };
        manifest["entry"] = json!("index.ts");
        manifest["params"] = json!({ "amount": { "type": "number", "default": 1, "min": 0, "max": 10 }, "color": { "type": "color", "default": "#d9a441" } });
        manifest["look_test"] = json!({ "entry": "look.tsx", "comp": "look", "frame": 30 });
        let three = if matches!(kind, "material" | "geometry") { format!("import * as THREE from '{three_mod}';\n") } else { String::new() };
        write("index.ts", format!(
            "/**\n * {name} ({kind} extension {id}). TODO: say what it does and where the idea comes from.\n * Must stay a pure function of params, ctx and seed: no clocks, no Math.random (use hashRandom).\n */\n{three}import {{ EXT_API_VERSION, defineExtension }} from '{ext_api}';\n\nexport default defineExtension({{\n  id: '{id}',\n  version: '0.1.0',\n  api: EXT_API_VERSION,\n  kind: '{kind}',\n  name: '{name}',\n  params: {{\n    amount: {{ type: 'number', default: 1, min: 0, max: 10, description: 'TODO' }},\n    color: {{ type: 'color', default: '#d9a441', description: 'TODO' }},\n  }},\n{}\n}});\n",
            run_body(kind)
        ))?;
        write(&format!("{}.test.ts", id.rsplit('.').next().unwrap_or("ext")), format!(
            "import {{ expect, test }} from 'bun:test';\nimport ext from './index.ts';\n\ntest('{id} resolves its default params', () => {{\n  expect(ext.resolve()).toEqual({{ amount: 1, color: '#d9a441' }});\n}});\n\ntest('{id} is pure: same input, same output', () => {{\n  // TODO: call ext.run twice with the same input and compare.\n  expect(ext.kind).toBe('{kind}');\n}});\n"
        ))?;
        write("look.tsx", format!(
            "/** Look test for {id}: `kin ext test` renders frame 30 twice and compares hashes. TODO: show the extension at work. */\nimport * as THREE from '{three_mod}';\nimport {{ Composition }} from '{compose_src}index.ts';\nimport {{ registerExtension }} from '{ext_api}';\nimport {{ CineCanvas }} from '{compose_src}three/index.ts';\nimport ext from './index.ts';\n\nregisterExtension(ext);\n\nfunction Look() {{\n  return (\n    <CineCanvas\n      samples={{8}}\n      background=\"#101318\"\n      setup={{(scene, _r, camera) => {{\n        scene.add(new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), new THREE.MeshStandardMaterial({{ color: 0xd9a441 }})));\n        scene.add(new THREE.HemisphereLight(0x8899bb, 0x221a10, 1));\n        camera.position.set(2, 1.5, 3);\n        camera.lookAt(0, 0, 0);\n      }}}}\n      update={{() => {{}}}}\n    />\n  );\n}}\n\nexport default function Root() {{\n  return <Composition id=\"look\" width={{960}} height={{540}} fps={{30}} durationInFrames={{60}} component={{Look}} defaultProps={{{{}}}} />;\n}}\n"
        ))?;
    } else if kind == "check" || kind == "verb" {
        manifest["command"] = json!(["bun", "run.ts"]);
        if kind == "check" {
            manifest["code"] = json!(format!("EXT-{}", name.to_uppercase()));
        }
        write("run.ts", "// Reads one JSON request on stdin ({ probe, project, args }) and prints one JSON reply.\n// A check replies { findings: [{ code, severity, message, frame? }] }.\nconst req = JSON.parse(await Bun.stdin.text());\nconsole.log(JSON.stringify({ ok: true, probe: req.probe === true, findings: [] }));\n".to_string())?;
    } else if kind == "blender-op" {
        manifest["script"] = json!("op.py");
        write("op.py", "# Runs inside Blender (a separate GPL program) via the Kinema bridge.\n# Kinema's own code, licensed MIT. Read the job from the JSON file passed after --.\n".to_string())?;
    }
    write("skill.json", serde_json::to_string_pretty(&json!({
        "id": skill_id,
        "title": format!("{name} (extension {id})"),
        "version": "0.1.0",
        "licence": "MIT",
        "phase": "R",
        "tags": ["extension", kind],
        "summary": "TODO: one sentence an agent can match against a brief.",
        "trigger": "TODO: when to use this extension, and when not to.",
        "procedure": ["TODO: first step", "TODO: second step"],
        "anti_patterns": [
            { "tell": "TODO", "why": "TODO", "instead": "TODO" },
            { "tell": "TODO", "why": "TODO", "instead": "TODO" }
        ],
        "asserts": [{ "check": format!("manual:{}", id.replace('.', "-")), "why": "reviewed by eye until a measured check exists" }],
        "sources": []
    })).unwrap_or_default())?;
    write(MANIFEST, serde_json::to_string_pretty(&manifest).unwrap_or_default())?;
    Ok(json!({ "ok": true, "dir": abs, "files": written, "next": "fill every TODO, then `kin ext test <dir>` and `kin ext add <dir>`" }))
}

// ---------------------------------------------------------------------------------------------
// export / import

fn entry_json(id: &str, entry: &Value) -> Value {
    json!({
        "id": id,
        "version": entry["version"],
        "kind": entry["kind"],
        "name": entry["name"],
        "content_hash": entry["content_hash"],
        "status": "candidate",
        "enabled": true,
        "note": "exported as a candidate; import never restores verified or trusted",
    })
}

/// `kin ext export <id> --out <dir|file.zip>`: the extension's files (out/, the report and
/// node_modules excluded) plus registry-entry.json.
fn export(id: &str, out: &Path, project: &Path) -> R {
    let reg = load_registry(project);
    let entry = reg.get(id).ok_or_else(|| fail("ext-unknown", format!("no extension `{id}` in this project"), "`kin ext list` shows what is registered"))?;
    let dir = PathBuf::from(entry["path"].as_str().unwrap_or(""));
    if !dir.is_dir() {
        return Err(fail("ext-missing", format!("{id} is registered at {}, which is not a folder", dir.display()), "re-add the extension, or fix its path"));
    }
    let files = files_of(&dir);
    let registry_entry = entry_json(id, entry);
    let rel = |p: &Path| p.strip_prefix(&dir).unwrap_or(p).to_string_lossy().replace('\\', "/");
    if out.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        for f in &files {
            let bytes = fs::read(f).map_err(|e| io_err(f, &e))?;
            entries.push((rel(f), bytes));
        }
        entries.push(("registry-entry.json".to_string(), serde_json::to_vec_pretty(&registry_entry).unwrap_or_default()));
        let bytes = zip_stored(&entries);
        if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
        }
        fs::write(out, &bytes).map_err(|e| io_err(out, &e))?;
        return Ok(json!({ "ok": true, "id": id, "out": out.display().to_string(), "files": entries.len(), "bytes": bytes.len(), "format": "zip-stored" }));
    }
    fs::create_dir_all(out).map_err(|e| io_err(out, &e))?;
    let mut copied = 0usize;
    for f in &files {
        let rel = rel(f);
        let dst = out.join(&rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
        }
        fs::copy(f, &dst).map_err(|e| io_err(&dst, &e))?;
        copied += 1;
    }
    fs::write(out.join("registry-entry.json"), serde_json::to_vec_pretty(&registry_entry).unwrap_or_default()).map_err(|e| io_err(out, &e))?;
    Ok(json!({ "ok": true, "id": id, "out": out.display().to_string(), "files": copied + 1, "format": "dir" }))
}

/// `kin ext import <dir>`: validate, scan for GPL, copy to `<project>/.kinema/ext/<id>/` and
/// register it as a candidate. Import never verifies or trusts anything.
fn import(src: &Path, project: &Path) -> R {
    let src = strip_verbatim(&fs::canonicalize(src).map_err(|e| io_err(src, &e))?);
    let (m, problems) = load_and_validate(&src)?;
    if !problems.is_empty() {
        return Err(fail("ext-invalid", format!("the manifest has {} problem(s): {}", problems.len(), problems.join("; ")), "run `kin ext validate <dir>`"));
    }
    let gpl = gpl_scan(&src);
    if !gpl.is_empty() {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "ext-gpl",
                "message": format!("{} file(s) carry GPL-family licence text and cannot be imported", gpl.len()),
                "hint": "GPL tools run as separate programs, never copied into an extension",
                "fix_op": null,
                "doc": "docs/UPGRADE-PLAN.md#workstream-r",
                "files": gpl.iter().map(|(f, mk)| json!({ "file": f, "marker": mk })).collect::<Vec<_>>(),
            }
        }));
    }
    let id = m["id"].as_str().unwrap_or("").to_string();
    let dest = project.join(".kinema").join("ext").join(&id);
    if dest.exists() {
        return Err(fail("ext-exists", format!("{id} is already imported at {}", dest.display()), "remove the folder or the registry entry before importing again"));
    }
    let files = files_of(&src);
    for f in &files {
        let rel = f.strip_prefix(&src).unwrap_or(f);
        if rel == Path::new("registry-entry.json") {
            continue;
        }
        let dst = dest.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
        }
        fs::copy(f, &dst).map_err(|e| io_err(&dst, &e))?;
    }
    let hash = content_hash(&dest);
    let caps: Vec<Value> = m.get("capabilities").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut reg = load_registry(project);
    let entry = json!({
        "id": id,
        "version": m["version"],
        "kind": m["kind"],
        "name": m["name"],
        "path": dest.to_string_lossy(),
        "content_hash": hash,
        "status": "candidate",
        "enabled": true,
        "capabilities": caps,
        "needs_owner": !caps.is_empty(),
        "imported": true,
    });
    reg.insert(id.clone(), entry.clone());
    save_registry(project, &reg)?;
    Ok(json!({ "ok": true, "imported": entry, "files": files.len(), "dir": dest.display().to_string(), "note": "candidate: run `kin ext test` in the imported folder, then add it again to verify; trust is the owner's decision" }))
}

const CRC_TABLE: [u32; 256] = crc_table();

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffffffffu32;
    for b in data {
        crc = CRC_TABLE[((crc ^ u32::from(*b)) & 0xff) as usize] ^ (crc >> 8);
    }
    crc ^ 0xffffffff
}

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// A stored-entry ZIP (method 0). No compression, no external crate, no timestamps: the archive
/// is deterministic from the files.
fn zip_stored(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let offset = out.len() as u32;
        let crc = crc32(data);
        push_u32(&mut out, 0x04034b50);
        push_u16(&mut out, 20);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u32(&mut out, crc);
        push_u32(&mut out, data.len() as u32);
        push_u32(&mut out, data.len() as u32);
        push_u16(&mut out, name.len() as u16);
        push_u16(&mut out, 0);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);

        push_u32(&mut central, 0x02014b50);
        push_u16(&mut central, 20);
        push_u16(&mut central, 20);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, crc);
        push_u32(&mut central, data.len() as u32);
        push_u32(&mut central, data.len() as u32);
        push_u16(&mut central, name.len() as u16);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, offset);
        central.extend_from_slice(name.as_bytes());
    }
    let central_offset = out.len() as u32;
    out.extend_from_slice(&central);
    push_u32(&mut out, 0x06054b50);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, entries.len() as u16);
    push_u16(&mut out, entries.len() as u16);
    push_u32(&mut out, central.len() as u32);
    push_u32(&mut out, central_offset);
    push_u16(&mut out, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_reverse_domain_lower_case() {
        assert!(valid_id("kinema.twist"));
        assert!(valid_id("owner.neon-tube"));
        assert!(!valid_id("twist"));
        assert!(!valid_id("Kinema.Twist"));
        assert!(!valid_id("owner.-x"));
        assert!(!valid_id("my-owner.x"));
    }

    #[test]
    fn semver_is_three_numbers() {
        assert!(valid_semver("0.1.0"));
        assert!(valid_semver("1.2.3-beta.1"));
        assert!(!valid_semver("1.2"));
    }

    #[test]
    fn sample_twist_manifest_is_valid() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages/compose/examples/ext-twist");
        let (m, problems) = load_and_validate(&dir).expect("manifest loads");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(m["kind"], json!("deformer"));
        assert!(gpl_scan(&dir).is_empty());
    }

    #[test]
    fn bad_manifests_name_every_problem() {
        let tmp = std::env::temp_dir().join(format!("kin-ext-bad-{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let m = json!({ "id": "x", "version": "1", "api": 2, "kind": "laser", "licence": "GPL-3.0", "deterministic": false, "capabilities": ["root"] });
        let p = validate_manifest(&m, &tmp);
        let joined = p.join(" | ");
        for needle in ["reverse-domain", "MAJOR.MINOR.PATCH", "api must be", "kind `laser`", "licence `GPL-3.0`", "provenance is missing", "capability `root`", "deterministic", "`skill` is missing"] {
            assert!(joined.contains(needle), "missing `{needle}` in {joined}");
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn gpl_text_is_found_and_hash_ignores_the_report() {
        let tmp = std::env::temp_dir().join(format!("kin-ext-gpl-{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        fs::write(tmp.join("a.ts"), "// SPDX-License-Identifier: GPL-3.0-only\n").unwrap();
        assert_eq!(gpl_scan(&tmp).len(), 1);
        let h1 = content_hash(&tmp);
        fs::write(tmp.join(REPORT), "{}").unwrap();
        assert_eq!(h1, content_hash(&tmp));
        fs::write(tmp.join("a.ts"), "// MIT\n").unwrap();
        assert_ne!(h1, content_hash(&tmp));
        assert!(gpl_scan(&tmp).is_empty());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn export_then_import_registers_a_candidate() {
        let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages/compose/examples/ext-twist");
        let tag = std::env::temp_dir().join(format!("kin-ext-share-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tag);
        let home = tag.join("home");
        let exported = tag.join("exported");
        fs::create_dir_all(&home).unwrap();
        add(&sample, &home).unwrap();
        let out = export("kinema.twist", &exported, &home).unwrap();
        assert_eq!(out["format"], json!("dir"));
        assert!(exported.join(MANIFEST).is_file());
        assert!(exported.join("registry-entry.json").is_file());

        let other = tag.join("other");
        fs::create_dir_all(&other).unwrap();
        let imported = import(&exported, &other).unwrap();
        assert_eq!(imported["imported"]["status"], json!("candidate"));
        assert_eq!(imported["imported"]["enabled"], json!(true));
        assert!(other.join(".kinema/ext/kinema.twist/kinema-ext.json").is_file());
        assert!(!other.join(".kinema/ext/kinema.twist/registry-entry.json").exists());
        let _ = fs::remove_dir_all(&tag);
    }

    #[test]
    fn a_gpl_header_blocks_import() {
        let tag = std::env::temp_dir().join(format!("kin-ext-gpl-import-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tag);
        let src = tag.join("src");
        let project = tag.join("project");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&project).unwrap();
        fs::write(src.join("skill.json"), "{}").unwrap();
        fs::write(src.join("notes.txt"), "GNU General Public License version 3\n").unwrap();
        let manifest = json!({
            "id": "test.gpl",
            "version": "0.1.0",
            "api": 1,
            "kind": "check",
            "name": "GPL",
            "summary": "fixture",
            "licence": "MIT",
            "provenance": { "type": "original" },
            "deterministic": true,
            "capabilities": [],
            "skill": "skill.json",
            "command": ["true"],
            "code": "EXT-GPL"
        });
        fs::write(src.join(MANIFEST), serde_json::to_string_pretty(&manifest).unwrap()).unwrap();
        let err = import(&src, &project).unwrap_err();
        assert_eq!(err["error"]["code"], json!("ext-gpl"));
        assert!(!project.join(".kinema/ext/test.gpl").exists());
        let _ = fs::remove_dir_all(&tag);
    }

    #[test]
    fn a_zip_export_uses_stored_entries_and_our_crc32() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages/compose/examples/ext-twist");
        let tag = std::env::temp_dir().join(format!("kin-ext-zip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tag);
        let home = tag.join("home");
        fs::create_dir_all(&home).unwrap();
        add(&sample, &home).unwrap();
        let zip = tag.join("twist.zip");
        let out = export("kinema.twist", &zip, &home).unwrap();
        assert_eq!(out["format"], json!("zip-stored"));
        let bytes = fs::read(&zip).unwrap();
        assert_eq!(&bytes[..4], b"PK\x03\x04");
        assert!(bytes.windows(4).any(|w| w == b"PK\x05\x06"), "no end-of-central-directory record");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("kinema-ext.json"));
        assert!(text.contains("registry-entry.json"));
        let _ = fs::remove_dir_all(&tag);
    }

    #[test]
    fn relative_imports_walk_up_then_down() {
        let from = Path::new("C:/a/b/ext");
        let to = Path::new("C:/a/pkg/src/ext/index.ts");
        assert_eq!(rel_import(from, to), "../../pkg/src/ext/index.ts");
    }
}
