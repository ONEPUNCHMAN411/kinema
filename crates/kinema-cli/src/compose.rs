//! `kin compose`: a composition as a layer source.
//!
//! `@kinema/compose` renders a composition with headless Chrome. Kinema turns that into an asset
//! the document can use. `bake` writes every frame of the composition, with a transparent
//! background, into a content-addressed directory, and records the frames and digests on a
//! `compose` asset. A video layer then samples that asset like any clip, so retime, speed,
//! masks, mattes, motion blur and the camera all apply to it. `kin render` never starts Chrome:
//! baking is the explicit, cacheable step.
//!
//! The renderer is `kc` (packages/compose/bin/kc.ts), run under Bun. Kinema finds Bun on PATH or
//! in KINEMA_BUN and never installs it. `kc` finds Chrome or Edge itself.

use super::*;
use kinema_doc::{Asset, ComposeAsset, Layer, LayerKind, Op};
use std::ffi::OsString;
use std::process::Command;

const BUN_HINT: &str = "install Bun from https://bun.sh and put it on PATH, or set KINEMA_BUN to its executable; Kinema never installs it";
const CHROME_HINT: &str = "install Google Chrome or Microsoft Edge, or set KINEMA_CHROME to its executable; Kinema never downloads a browser";
const DOC: &str = "packages/compose/README.md";
const USAGE: &str = "kin compose list <entry.tsx> | kin compose bake --project <dir> <asset-id> [--force] [--handles N] | kin compose add <entry.tsx> --comp <id> [--props JSON] [--as <asset-id>] [--into <comp> --layer <id> --at <seconds>] [-o ops.json]";

fn typed(code: &str, message: impl Into<String>, hint: &str) -> Value {
    json!({"ok": false, "error": {"code": code, "message": message.into(), "hint": hint, "fix_op": null, "doc": DOC}})
}

pub(crate) fn cmd_compose(argv: &[String]) -> R {
    let pos = positionals(argv);
    match pos.get(1).map(String::as_str) {
        Some("list") => list(&pos),
        Some("bake") => bake(argv, &pos),
        Some("add") => add(argv, &pos),
        _ => Err(usage(USAGE)),
    }
}

/// Where Bun is: the explicit override first, then PATH. Pure over its inputs, so it can be tested.
pub(crate) fn locate_bun(explicit: Option<OsString>, path: Option<OsString>) -> Result<PathBuf, Value> {
    if let Some(raw) = explicit {
        let p = PathBuf::from(raw);
        return if p.is_file() {
            Ok(p)
        } else {
            Err(typed(
                "bun-missing",
                format!("KINEMA_BUN is {}, which is not a file", p.display()),
                BUN_HINT,
            ))
        };
    }
    let names: &[&str] = if cfg!(windows) {
        &["bun.exe", "bun"]
    } else {
        &["bun"]
    };
    if let Some(path) = path {
        for dir in std::env::split_paths(&path) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
    }
    Err(typed(
        "bun-missing",
        "bun was not found on PATH and KINEMA_BUN is not set",
        BUN_HINT,
    ))
}

/// The renderer entry, `packages/compose/bin/kc.ts`: KINEMA_COMPOSE_KC, else the first checkout
/// found walking up from the build directory or the working directory.
pub(crate) fn locate_kc() -> Result<PathBuf, Value> {
    if let Some(raw) = std::env::var_os("KINEMA_COMPOSE_KC") {
        let p = PathBuf::from(raw);
        return if p.is_file() {
            Ok(p)
        } else {
            Err(typed(
                "compose-missing",
                format!("KINEMA_COMPOSE_KC is {}, which is not a file", p.display()),
                "point KINEMA_COMPOSE_KC at packages/compose/bin/kc.ts",
            ))
        };
    }
    let mut starts = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR"))];
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in starts {
        for dir in start.ancestors() {
            let candidate = dir
                .join("packages")
                .join("compose")
                .join("bin")
                .join("kc.ts");
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err(typed(
        "compose-missing",
        "packages/compose/bin/kc.ts was not found above the build or the working directory",
        "run from the Kinema checkout, or set KINEMA_COMPOSE_KC to the path of kc.ts",
    ))
}

/// Runs `bun kc.ts <args>` and returns what it printed as JSON. A failing `kc` reports a typed
/// error on stderr. A missing browser becomes `no-chrome`; every other `kc` code is kept under a
/// `compose-` prefix, with the original error attached.
fn run_kc(args: &[String]) -> R {
    let bun = locate_bun(std::env::var_os("KINEMA_BUN"), std::env::var_os("PATH"))?;
    let kc = locate_kc()?;
    let out = Command::new(&bun)
        .arg(&kc)
        .args(args)
        .output()
        .map_err(|e| {
            typed(
                "bun-missing",
                format!("could not start {}: {e}", bun.display()),
                BUN_HINT,
            )
        })?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    if out.status.success() {
        return serde_json::from_str::<Value>(stdout.trim()).map_err(|e| {
            typed(
                "compose-failed",
                format!("kc printed no JSON: {e}"),
                "run the same kc command by hand to see its output",
            )
        });
    }
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let inner: Value = stderr
        .find('{')
        .and_then(|i| serde_json::from_str(&stderr[i..]).ok())
        .unwrap_or(Value::Null);
    let message = inner["message"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| stderr.trim().to_string());
    if inner["code"] == "NO_CHROME" {
        return Err(typed("no-chrome", message, CHROME_HINT));
    }
    let code = match inner["code"].as_str() {
        Some(c) => format!("compose-{}", c.to_lowercase().replace('_', "-")),
        None => "compose-failed".into(),
    };
    let hint = inner["hint"]
        .as_str()
        .unwrap_or("run the same kc command by hand to see its output");
    Err(
        json!({"ok": false, "error": {"code": code, "message": message, "hint": hint, "fix_op": null, "doc": DOC, "kc": inner}}),
    )
}

/// The entry as the user typed it, made absolute against the working directory.
fn absolute_entry(entry: &str) -> Result<PathBuf, Value> {
    let p = PathBuf::from(entry);
    let abs = if p.is_absolute() {
        p
    } else {
        std::env::current_dir()
            .map_err(|e| io_err(Path::new("."), &e))?
            .join(p)
    };
    if abs.is_file() {
        Ok(abs)
    } else {
        Err(typed(
            "entry-missing",
            format!("entry not found: {entry}"),
            "pass the path to a .tsx file that default-exports a root component",
        ))
    }
}

/// The entry as an asset records it: relative to the project when it is reachable from it, with
/// `..` where it lives beside or above the project. Only a path on another drive stays absolute,
/// because no relative path can reach it. A moved project or checkout then still bakes.
fn stored_entry(project: &Path, abs: &Path) -> String {
    if let (Ok(root), Ok(full)) = (fs::canonicalize(project), fs::canonicalize(abs)) {
        if let Some(rel) = relative_to(&root, &full) {
            return rel.to_string_lossy().replace('\\', "/");
        }
    }
    abs.to_string_lossy().to_string()
}

/// `target` relative to `base`, or None when the two share no root (another drive).
fn relative_to(base: &Path, target: &Path) -> Option<PathBuf> {
    use std::path::Component;
    let b: Vec<Component> = base.components().collect();
    let t: Vec<Component> = target.components().collect();
    let root_of =
        |c: &[Component]| matches!(c.first(), Some(Component::Prefix(_) | Component::RootDir));
    if root_of(&b) != root_of(&t) || (root_of(&b) && b.first() != t.first()) {
        return None;
    }
    let common = b.iter().zip(&t).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in common..b.len() {
        out.push("..");
    }
    for c in &t[common..] {
        out.push(c.as_os_str());
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    Some(out)
}

/// The entry an asset points at, resolved against its project.
fn project_entry(project: &Path, stored: &str) -> PathBuf {
    let p = PathBuf::from(stored);
    if p.is_absolute() {
        p
    } else {
        project.join(p)
    }
}

fn info_for(entry: &Path, comp: &str, props: &Value) -> R {
    let mut args = vec![
        "info".to_string(),
        entry.display().to_string(),
        "--comp".into(),
        comp.into(),
    ];
    if props.as_object().is_some_and(|m| !m.is_empty()) {
        args.push("--props".into());
        args.push(props.to_string());
    }
    run_kc(&args)
}

fn info_str(info: &Value, key: &str) -> Result<String, Value> {
    info[key].as_str().map(str::to_string).ok_or_else(|| {
        typed(
            "compose-failed",
            format!("kc info gave no {key}"),
            "run kc info by hand to see its output",
        )
    })
}

fn info_u32(info: &Value, key: &str) -> Result<u32, Value> {
    info[key].as_u64().map(|n| n as u32).ok_or_else(|| {
        typed(
            "compose-failed",
            format!("kc info gave no {key}"),
            "run kc info by hand to see its output",
        )
    })
}

fn info_f64(info: &Value, key: &str) -> Result<f64, Value> {
    info[key].as_f64().ok_or_else(|| {
        typed(
            "compose-failed",
            format!("kc info gave no {key}"),
            "run kc info by hand to see its output",
        )
    })
}

/// The bake directory for one set of digests. It is content-addressed: a new source or new props
/// name a new directory, so a changed bake never overwrites an older one.
fn bake_dir_for(id: &str, source_digest: &str, props_digest: &str) -> String {
    let safe: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let short = |d: &str| d.get(..16).unwrap_or(d).to_string();
    format!(
        ".kinema/cache/compose/{safe}/{}-{}",
        short(source_digest),
        short(props_digest)
    )
}

/// The blake3 of a bake's manifest, when there is one.
fn manifest_digest(dir: &Path) -> Option<String> {
    fs::read(dir.join("manifest.json"))
        .ok()
        .map(|bytes| deps::hash_bytes(&bytes))
}

/// The blake3 of a bake's text manifest, when it has one. Empty means "text unknown".
fn text_manifest_digest(dir: &Path) -> String {
    fs::read(dir.join(kinema_checks::text::TEXT_MANIFEST_FILE))
        .ok()
        .map(|bytes| deps::hash_bytes(&bytes))
        .unwrap_or_default()
}

fn frames_complete(dir: &Path, frames: u32) -> bool {
    (0..frames).all(|i| dir.join(format!("frame-{i:06}.png")).is_file())
}

/// `--handles N`: frames rendered before and after the composition, N each side (default 0).
fn handles_arg(argv: &[String]) -> Result<u32, Value> {
    match get(argv, "--handles") {
        None => Ok(0),
        Some(s) => s.parse::<u32>().map_err(|_| {
            typed(
                "bad-args",
                format!("--handles must be a whole number of frames, not `{s}`"),
                "for example --handles 12",
            )
        }),
    }
}

fn list(pos: &[String]) -> R {
    let Some(entry) = pos.get(2) else {
        return Err(usage(USAGE));
    };
    let abs = absolute_entry(entry)?;
    let out = run_kc(&["list".to_string(), abs.display().to_string()])?;
    Ok(json!({"ok": true, "entry": abs.display().to_string(), "compositions": out["compositions"]}))
}

fn bake(argv: &[String], pos: &[String]) -> R {
    let Some(id) = pos.get(2) else {
        return Err(usage(USAGE));
    };
    let force = has(argv, "--force");
    let project = Project::open(argv)?;
    let mut doc = project.load()?;
    check_expect_version(argv, &doc)?;
    let asset = doc.assets.get(id).cloned().ok_or_else(|| {
        typed(
            "unknown-asset",
            format!("the document has no asset `{id}`"),
            "add the composition first with `kin compose add`",
        )
    })?;
    let c = match (asset.kind.as_str(), asset.compose.clone()) {
        ("compose", Some(c)) => c,
        _ => {
            return Err(typed(
                "not-a-compose-asset",
                format!("`{id}` is not a compose asset"),
                "only assets added with `kin compose add` can be baked",
            ))
        }
    };
    let props = Value::Object(c.props.clone());
    let entry = project_entry(&project.dir, &c.entry);
    let info = info_for(&entry, &c.comp, &props)?;
    let source = info_str(&info, "sourceDigest")?;
    let props_digest = info_str(&info, "propsDigest")?;
    let frames = info_u32(&info, "durationInFrames")?;
    let handles = handles_arg(argv)?;
    let total = frames + 2 * handles;
    let bake_rel = bake_dir_for(id, &source, &props_digest);
    let target = project.dir.join(&bake_rel);

    // Nothing changed and the bake is intact: no render and no document write.
    let intact = c.bake_dir == bake_rel
        && c.source_digest == source
        && c.props_digest == props_digest
        && c.frames == frames
        && c.handles == handles
        && !c.manifest_digest.is_empty()
        && manifest_digest(&target).as_deref() == Some(c.manifest_digest.as_str())
        && !c.text_manifest_digest.is_empty()
        && text_manifest_digest(&target) == c.text_manifest_digest
        && frames_complete(&target, total);
    if intact && !force {
        return Ok(json!({
            "ok": true, "asset": id, "baked": false, "reused": true,
            "bake_dir": bake_rel, "frames": frames, "manifest_digest": c.manifest_digest,
            "reason": "the recorded source and props digests match and the bake is intact; pass --force to bake again",
            "version": doc.version, "doc_hash": deps::hash_doc(&doc),
        }));
    }

    if target.exists() {
        fs::remove_dir_all(&target).map_err(|e| io_err(&target, &e))?;
    }
    fs::create_dir_all(&target).map_err(|e| io_err(&target, &e))?;
    let mut args = vec![
        "render".to_string(),
        entry.display().to_string(),
        "--comp".into(),
        c.comp.clone(),
        "--frames".into(),
        "all".into(),
        "--out".into(),
        target.display().to_string(),
        "--transparent".into(),
        "--text-manifest".into(),
    ];
    if handles > 0 {
        args.push("--handles".into());
        args.push(handles.to_string());
    }
    if !c.props.is_empty() {
        args.push("--props".into());
        args.push(props.to_string());
    }
    let rendered = run_kc(&args)?;
    let digest = manifest_digest(&target).ok_or_else(|| {
        typed(
            "compose-failed",
            "kc finished without writing manifest.json",
            "run kc render by hand to see why",
        )
    })?;
    let text_digest = text_manifest_digest(&target);
    if text_digest.is_empty() {
        return Err(typed(
            "compose-failed",
            "kc finished without writing text-manifest.json",
            "run kc render --text-manifest by hand to see why",
        ));
    }
    let written = rendered["frames"].as_u64().unwrap_or(0) as u32;
    if written != total || !frames_complete(&target, total) {
        return Err(typed(
            "compose-failed",
            format!("kc wrote {written} frames for a composition of {total} ({frames} plus {handles} handles each side)"),
            "run kc render by hand to see why frames are missing",
        ));
    }

    let mut next = asset.clone();
    next.path = bake_rel.clone();
    next.compose = Some(ComposeAsset {
        handles,
        entry: c.entry.clone(),
        comp: c.comp.clone(),
        props: c.props.clone(),
        fps: info_f64(&info, "fps")?,
        frames,
        width: info_u32(&info, "width")?,
        height: info_u32(&info, "height")?,
        bake_dir: bake_rel.clone(),
        source_digest: source.clone(),
        props_digest: props_digest.clone(),
        manifest_digest: digest.clone(),
        text_manifest_digest: text_digest.clone(),
    });
    let reason = format!("bake composition `{}` into {frames} frames", c.comp);
    let op = Op::SetAsset {
        asset: next,
        reason: reason.clone(),
    };
    let res = doc.apply(&op).map_err(|e| doc_err(&e))?;
    project.append_journal(&json!({
        "seq": doc.version,
        "at": now(),
        "actor": actor(),
        "op": op,
        "reason": reason,
        "inverse": res.inverse,
        "doc_after": deps::hash_doc(&doc),
    }))?;
    project.save(&doc)?;
    Ok(json!({
        "ok": true, "asset": id, "baked": true, "reused": false,
        "bake_dir": bake_rel, "frames": total, "handles": handles, "manifest_digest": digest,
        "text_manifest_digest": text_digest,
        "source_digest": source, "props_digest": props_digest,
        "version": doc.version, "doc_hash": deps::hash_doc(&doc),
    }))
}

/// The asset a composition becomes, from what `kc info` reported. Its manifest digest stays empty
/// until a bake records one, so a render before the bake fails with compose-not-baked.
fn asset_from_info(
    id: &str,
    comp: &str,
    stored: &str,
    props: &Value,
    info: &Value,
) -> Result<Asset, Value> {
    let source = info_str(info, "sourceDigest")?;
    let props_digest = info_str(info, "propsDigest")?;
    let bake_rel = bake_dir_for(id, &source, &props_digest);
    Ok(Asset {
        tier: None,
        id: id.to_string(),
        kind: "compose".into(),
        path: bake_rel.clone(),
        digest: String::new(),
        licence: None,
        compose: Some(ComposeAsset {
            handles: 0,
            entry: stored.to_string(),
            comp: comp.to_string(),
            props: props.as_object().cloned().unwrap_or_default(),
            fps: info_f64(info, "fps")?,
            frames: info_u32(info, "durationInFrames")?,
            width: info_u32(info, "width")?,
            height: info_u32(info, "height")?,
            bake_dir: bake_rel,
            source_digest: source,
            props_digest,
            manifest_digest: String::new(),
            text_manifest_digest: String::new(),
        }),
        media: None,
    })
}

/// A video layer that samples the composition asset, lasting as long as its baked sequence.
fn layer_for(layer_id: &str, asset_id: &str, at: f64, asset: &Asset) -> Layer {
    let mut layer = Doc::starter().comps["main"].layers[0].clone();
    layer.id = layer_id.to_string();
    layer.kind = LayerKind::Video;
    layer.solid = None;
    layer.start = at;
    layer.duration = asset
        .compose
        .as_ref()
        .map(|c| c.frames as f64 / c.fps)
        .unwrap_or(1.0);
    layer.source = Some(asset_id.to_string());
    layer.media = None;
    layer
}

/// The ops that place a composition layer in a comp. A layer already there with the same id is
/// replaced in the same apply: a journaled delete, then the insert. Without the delete, the insert
/// fails as a duplicate and the first add's layer stays.
fn place_ops(existing: bool, into: &str, layer_name: &str, comp: &str, layer: Layer) -> Vec<Op> {
    let mut ops = Vec::new();
    if existing {
        ops.push(Op::DeleteLayer {
            comp: into.to_string(),
            layer: layer_name.to_string(),
            reason: format!("replace layer `{layer_name}` with composition `{comp}`"),
        });
    }
    ops.push(Op::InsertLayer {
        comp: into.to_string(),
        index: None,
        layer: Box::new(layer),
        reason: format!("place composition `{comp}` as layer `{layer_name}`"),
    });
    ops
}

fn add(argv: &[String], pos: &[String]) -> R {
    let (Some(entry), Some(comp)) = (pos.get(2), get(argv, "--comp")) else {
        return Err(usage(USAGE));
    };
    let props = match get(argv, "--props") {
        None => json!({}),
        Some(raw) => serde_json::from_str::<Value>(raw)
            .ok()
            .filter(|v| v.is_object())
            .ok_or_else(|| {
                usage("--props must be a JSON object, for example '{\"title\":\"Hi\"}'")
            })?,
    };
    let abs = absolute_entry(entry)?;
    let project_dir = PathBuf::from(get(argv, "--project").unwrap_or("."));
    let stored = stored_entry(&project_dir, &abs);
    let info = info_for(&abs, comp, &props)?;
    let id = get(argv, "--as")
        .map(str::to_string)
        .unwrap_or_else(|| comp.to_string());
    let asset = asset_from_info(&id, comp, &stored, &props, &info)?;

    let mut ops = vec![serde_json::to_value(Op::SetAsset {
        asset: asset.clone(),
        reason: format!("add composition `{comp}` of {stored} as asset `{id}`"),
    })
    .map_err(|e| typed("compose-failed", e.to_string(), "report this as a bug"))?];

    let mut layer_id = None;
    if let Some(into) = get(argv, "--into") {
        let project = Project::open(argv)?;
        let doc = project.load()?;
        if !doc.comps.contains_key(into) {
            return Err(typed(
                "unknown-comp",
                format!("the document has no comp `{into}`"),
                "pass a comp id that the document has",
            ));
        }
        let at = flag_f64(argv, "--at")?.unwrap_or(0.0);
        let layer_name = get(argv, "--layer")
            .map(str::to_string)
            .unwrap_or_else(|| id.clone());
        let layer = layer_for(&layer_name, &id, at, &asset);
        let existing = doc
            .comps
            .get(into)
            .is_some_and(|c| c.layers.iter().any(|l| l.id == layer_name));
        for op in place_ops(existing, into, &layer_name, comp, layer) {
            ops.push(
                serde_json::to_value(op)
                    .map_err(|e| typed("compose-failed", e.to_string(), "report this as a bug"))?,
            );
        }
        layer_id = Some(layer_name);
    }

    let count = ops.len();
    let out = get(argv, "-o").or_else(|| get(argv, "--out"));
    if let Some(path) = out {
        let p = PathBuf::from(path);
        fs::write(
            &p,
            serde_json::to_string_pretty(&Value::Array(ops.clone()))
                .unwrap_or_default()
                .as_bytes(),
        )
        .map_err(|e| io_err(&p, &e))?;
    }
    Ok(json!({
        "ok": true,
        "entry": stored,
        "comp": comp,
        "asset": id,
        "layer": layer_id,
        "count": count,
        "ops": Value::Array(ops),
        "out": out,
        "next": "kin apply --ops <file|-> writes these; a render fails compose-not-baked until kin compose bake has run",
    }))
}

/// The whole path: add, apply, bake, a no-op re-bake, and deterministic renders. It needs Bun and a
/// browser. Where either is missing it says so and passes without running, so `cargo test` stays
/// green on a machine without them.
#[cfg(test)]
mod end_to_end {
    use super::*;

    const CHROME_PATHS: [&str; 5] = [
        "C:/Program Files/Google/Chrome/Application/chrome.exe",
        "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
        "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
    ];

    fn repo_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
    }

    /// Why the end-to-end test cannot run here, or None when it can.
    fn skip_reason() -> Option<String> {
        if locate_bun(std::env::var_os("KINEMA_BUN"), std::env::var_os("PATH")).is_err() {
            return Some("bun is not on PATH and KINEMA_BUN is not set".into());
        }
        if locate_kc().is_err() {
            return Some("packages/compose/bin/kc.ts was not found".into());
        }
        let chrome = std::env::var_os("KINEMA_CHROME")
            .map(PathBuf::from)
            .into_iter()
            .chain(CHROME_PATHS.iter().map(PathBuf::from))
            .any(|p| p.is_file());
        if !chrome {
            return Some("no Chrome or Edge was found (set KINEMA_CHROME to run it)".into());
        }
        None
    }

    /// Removes the scaled copy when the test ends, however it ends.
    struct Scaled(PathBuf);

    impl Drop for Scaled {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    /// The example scaled to 320 by 180 and 6 frames, so it bakes in seconds. The copy sits beside
    /// the example so its imports of react and three resolve from the package's node_modules.
    fn small_example(name: &str) -> Scaled {
        let dir = repo_root()
            .join("packages")
            .join("compose")
            .join("examples");
        let text = fs::read_to_string(dir.join("apple-insert.tsx"))
            .unwrap()
            .replace("width={1280}", "width={320}")
            .replace("height={720}", "height={180}")
            .replace("durationInFrames={150}", "durationInFrames={6}");
        assert!(
            text.contains("durationInFrames={6}"),
            "the example changed shape; update the scaling in this test"
        );
        let file = dir.join(format!(".e2e-{name}-{}.tsx", std::process::id()));
        fs::write(&file, text).unwrap();
        Scaled(file)
    }

    fn run(args: &[&str]) -> R {
        let argv: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        crate::dispatch(&argv)
    }

    #[test]
    fn a_composition_bakes_renders_deterministically_and_rebakes_as_a_no_op() {
        if let Some(reason) = skip_reason() {
            eprintln!("skipping the compose end-to-end test: {reason}");
            return;
        }
        let root = std::env::temp_dir().join(format!("kin-e2e-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let project_dir = root.join("project");
        fs::create_dir_all(&project_dir).unwrap();
        Project::at(project_dir.clone())
            .save(&Doc::starter())
            .unwrap();
        let proj = project_dir.display().to_string();
        let scaled = small_example("apple-small");
        let entry = scaled.0.display().to_string();
        let ops_file = root.join("ops.json").display().to_string();

        let added = run(&[
            "compose",
            "add",
            &entry,
            "--comp",
            "apple-insert",
            "--as",
            "shot",
            "--into",
            "main",
            "--layer",
            "shot",
            "--at",
            "0",
            "--project",
            &proj,
            "-o",
            &ops_file,
        ])
        .expect("compose add");
        assert_eq!(added["count"], 2, "{added}");
        let applied =
            run(&["apply", "--ops", &ops_file, "--project", &proj]).expect("apply the add");
        assert_eq!(applied["ok"], true, "{applied}");

        let baked = run(&["compose", "bake", "--project", &proj, "shot"]).expect("first bake");
        assert_eq!(baked["baked"], true, "{baked}");
        assert_eq!(baked["frames"], 6, "{baked}");

        let again = run(&["compose", "bake", "--project", &proj, "shot"]).expect("second bake");
        assert_eq!(
            again["reused"], true,
            "a bake with nothing changed must not render again: {again}"
        );
        assert_eq!(
            again["doc_hash"], baked["doc_hash"],
            "a no-op bake must not change the document"
        );

        let render = |name: &str, frame: &str| -> String {
            let png = root.join(name).display().to_string();
            let out =
                run(&["render", "--project", &proj, "--frame", frame, "-o", &png]).expect("render");
            out["sha256"]
                .as_str()
                .expect("render reports sha256")
                .to_string()
        };
        let first = render("first.png", "2");
        assert_eq!(
            first,
            render("second.png", "2"),
            "the same frame must hash the same across runs"
        );
        assert_ne!(
            first,
            render("other.png", "0"),
            "two frames that sample different baked frames must differ"
        );
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_are_parsed_and_default_to_zero() {
        let none: Vec<String> = ["compose", "bake", "shot"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(handles_arg(&none).unwrap(), 0);
        let some: Vec<String> = ["compose", "bake", "--handles", "12"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(handles_arg(&some).unwrap(), 12);
        let bad: Vec<String> = ["--handles", "-3"].iter().map(|s| s.to_string()).collect();
        assert_eq!(handles_arg(&bad).unwrap_err()["error"]["code"], "bad-args");
    }

    #[test]
    fn an_asset_baked_before_handles_existed_reads_as_zero_handles() {
        let old = json!({"entry": "e.tsx", "comp": "c", "fps": 30.0, "frames": 6, "width": 1, "height": 1, "bake_dir": "d"});
        let c: kinema_doc::ComposeAsset = serde_json::from_value(old).unwrap();
        assert_eq!(
            c.handles, 0,
            "a bake recorded before handles existed has none"
        );
        assert!(
            !serde_json::to_string(&c).unwrap().contains("handles"),
            "zero handles are not written"
        );
    }

    fn info_json(source: &str, props: &str) -> Value {
        json!({"comp": "apple", "width": 320, "height": 180, "fps": 30.0, "durationInFrames": 6,
               "sourceDigest": source, "propsDigest": props, "toolVersion": "0.1.0"})
    }

    #[test]
    fn bun_comes_from_the_override_then_path_and_is_never_installed() {
        let dir = std::env::temp_dir().join(format!("kin-bun-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let fake = dir.join(if cfg!(windows) { "bun.exe" } else { "bun" });
        fs::write(&fake, b"not bun").unwrap();

        assert_eq!(locate_bun(Some(fake.clone().into()), None).unwrap(), fake);
        assert_eq!(
            locate_bun(None, Some(dir.clone().into_os_string())).unwrap(),
            fake
        );

        let missing = locate_bun(Some(dir.join("nope").into()), None).unwrap_err();
        assert_eq!(missing["error"]["code"], "bun-missing");
        assert!(missing["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("never installs"));
        let none = locate_bun(None, Some(OsString::new())).unwrap_err();
        assert_eq!(none["error"]["code"], "bun-missing");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_bake_directory_is_content_addressed_by_its_digests() {
        let a = bake_dir_for("shot", &"a".repeat(64), &"b".repeat(64));
        assert_eq!(a, bake_dir_for("shot", &"a".repeat(64), &"b".repeat(64)));
        assert_ne!(a, bake_dir_for("shot", &"c".repeat(64), &"b".repeat(64)));
        assert_ne!(a, bake_dir_for("shot", &"a".repeat(64), &"d".repeat(64)));
        assert!(a.starts_with(".kinema/cache/compose/shot/"), "{a}");
        assert_eq!(
            bake_dir_for("we ird/id", "ab", "cd"),
            ".kinema/cache/compose/we_ird_id/ab-cd"
        );
    }

    #[test]
    fn an_asset_from_info_records_the_digests_and_an_empty_manifest_until_baked() {
        let info = info_json(&"s".repeat(64), &"p".repeat(64));
        let asset =
            asset_from_info("shot", "apple", "apple.tsx", &json!({"title": "Hi"}), &info).unwrap();
        assert_eq!(asset.kind, "compose");
        assert_eq!(asset.path, asset.compose.as_ref().unwrap().bake_dir);
        let c = asset.compose.unwrap();
        assert_eq!((c.fps, c.frames, c.width, c.height), (30.0, 6, 320, 180));
        assert_eq!(c.source_digest, "s".repeat(64));
        assert_eq!(c.props["title"], "Hi");
        assert_eq!(c.manifest_digest, "");
    }

    #[test]
    fn a_layer_samples_the_asset_for_the_length_of_its_baked_sequence() {
        let asset = asset_from_info(
            "shot",
            "apple",
            "apple.tsx",
            &json!({}),
            &info_json("s", "p"),
        )
        .unwrap();
        let layer = layer_for("shot", "shot", 2.0, &asset);
        assert_eq!(layer.kind, LayerKind::Video);
        assert_eq!(layer.source.as_deref(), Some("shot"));
        assert_eq!(layer.start, 2.0);
        assert!(
            (layer.duration - 0.2).abs() < 1e-9,
            "6 frames at 30 fps is 0.2 s, got {}",
            layer.duration
        );
    }

    #[test]
    fn stored_entries_are_relative_inside_the_project_and_reachable_from_it() {
        let root = std::env::temp_dir().join(format!("kin-entry-{}", std::process::id()));
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        let inside = src.join("apple.tsx");
        fs::write(&inside, "export {};\n").unwrap();
        assert_eq!(stored_entry(&root, &inside), "src/apple.tsx");

        // A sibling of the project is stored with `..`, and it resolves back to the same file.
        let elsewhere =
            std::env::temp_dir().join(format!("kin-entry-other-{}", std::process::id()));
        fs::create_dir_all(&elsewhere).unwrap();
        let outside = elsewhere.join("apple.tsx");
        fs::write(&outside, "export {};\n").unwrap();
        let stored = stored_entry(&root, &outside);
        assert!(stored.starts_with("../"), "{stored}");
        assert_eq!(
            fs::canonicalize(project_entry(&root, &stored)).unwrap(),
            fs::canonicalize(&outside).unwrap()
        );
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&elsewhere);
    }

    #[test]
    fn relative_paths_go_up_only_as_far_as_needed_and_stop_at_a_drive() {
        let base = Path::new("/work/demo/project");
        assert_eq!(
            relative_to(base, Path::new("/work/demo/project/src/a.tsx")).unwrap(),
            PathBuf::from("src/a.tsx")
        );
        assert_eq!(
            relative_to(
                base,
                Path::new("/work/demo/packages/compose/examples/insert.tsx")
            )
            .unwrap(),
            PathBuf::from("../packages/compose/examples/insert.tsx")
        );
        assert_eq!(
            relative_to(base, Path::new("/elsewhere/x.tsx")).unwrap(),
            PathBuf::from("../../../elsewhere/x.tsx")
        );
        // A different drive has no relative path; the caller keeps it absolute.
        if cfg!(windows) {
            assert!(relative_to(Path::new("C:/a/b"), Path::new("D:/a/x.tsx")).is_none());
        }
    }

    #[test]
    fn a_second_add_into_the_same_layer_replaces_it_in_one_apply() {
        let mut doc = kinema_doc::Doc::starter();
        let layer = doc.comps["main"]
            .layers
            .iter()
            .find(|l| l.id == "bg")
            .unwrap()
            .clone();

        // The first add into an empty id is a plain insert.
        let fresh = place_ops(false, "main", "bg", "apple-insert", layer.clone());
        assert_eq!(fresh.len(), 1);

        // A second add finds the layer and replaces it: a delete, then the insert, both journaled.
        let replaced = place_ops(true, "main", "bg", "apple-insert", layer.clone());
        assert_eq!(replaced.len(), 2);
        assert!(matches!(replaced[0], Op::DeleteLayer { .. }));
        assert!(matches!(replaced[1], Op::InsertLayer { .. }));
        for op in &replaced {
            doc.apply(op).expect("the replacement applies");
        }
        let bgs = doc.comps["main"]
            .layers
            .iter()
            .filter(|l| l.id == "bg")
            .count();
        assert_eq!(bgs, 1, "one layer with that id after the replacement");
    }

    #[test]
    fn compose_reads_its_entry_after_the_subcommand_and_skips_boolean_flags() {
        let argv: Vec<String> = [
            "compose",
            "add",
            "x.tsx",
            "--comp",
            "apple",
            "--props",
            "{\"a\":1}",
            "--as",
            "shot",
            "--force",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(positionals(&argv), vec!["compose", "add", "x.tsx"]);
    }

    #[test]
    fn compose_is_advertised_by_capabilities_and_help() {
        let c = crate::capabilities();
        let names: Vec<&str> = c["verbs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v["name"].as_str())
            .collect();
        for verb in ["compose list", "compose bake", "compose add"] {
            assert!(names.contains(&verb), "capabilities has no `{verb}`");
        }
        assert_eq!(c["compose"]["errors"].as_array().unwrap().len(), 6);
        assert!(crate::help()["verbs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "compose"));
    }
}
