//! `kin package <project> --out <dir>`: a self-contained copy of a project that can be moved to
//! another machine and opened without guessing.
//!
//! It copies doc.json, every non-compose asset (at its project-relative path, or under
//! `external/<id>/` with the packaged doc.json rewritten when the path is absolute or outside the
//! project), and each compose asset's entry folder sources under `compose/<id>/`. package.json records the engine, Bun and Chrome versions, the blake3 and
//! byte count of every copied file, and each asset's licence and credit line. credits.json is the
//! credit roll-up. A non-compose asset with no licence, an unknown licence, or a licence that
//! forbids commercial use is refused before anything is written; compose assets are the project's
//! own renders and are exempt, exactly as `kin credits` treats them.

use kinema_doc::Doc;
use serde_json::{json, Value};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use crate::deps;

fn typed(code: &'static str, message: impl Into<String>, hint: &'static str) -> Value {
    json!({
        "ok": false,
        "error": { "code": code, "message": message.into(), "hint": hint, "fix_op": null, "doc": "" }
    })
}

/// Where an asset file comes from and where it goes in the package. A plain project-relative
/// path keeps its place. An absolute path, or one that climbs out of the project (real projects
/// point at shared libraries this way), is copied to `external/<id>/<file>` and the packaged
/// doc.json is rewritten to that path, so the bundle opens without the original folders.
fn place(project: &Path, rel: &str, id: &str) -> Result<(PathBuf, String, bool), Value> {
    let path = Path::new(rel);
    let climbs = path
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)));
    if !path.is_absolute() && !climbs {
        return Ok((project.join(path), rel.replace('\\', "/"), false));
    }
    let src = if path.is_absolute() { path.to_path_buf() } else { project.join(path) };
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty() && *n != "..")
        .ok_or_else(|| {
            typed(
                "package-bad-path",
                format!("`{rel}` does not name a file"),
                "asset paths must name a file",
            )
        })?;
    let packaged = format!("external/{}/{name}", safe_id(id));
    Ok((src, packaged, true))
}

/// An asset id as a folder name: anything but letters, digits, `-`, `_` and `.` becomes `_`.
fn safe_id(id: &str) -> String {
    let s: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' })
        .collect();
    if s.is_empty() || s.chars().all(|c| c == '.') { "_".into() } else { s }
}

/// Source files of a compose entry's folder: the entry imports its neighbours, so the module
/// alone does not render. Media folders and build output stay behind (media the document uses
/// is packaged as assets); only code and small data files are taken.
fn entry_sources(dir: &Path) -> Vec<PathBuf> {
    const SKIP_DIRS: [&str; 6] = ["assets", "node_modules", "out", "renders", ".kinema", "target"];
    const EXTS: [&str; 13] = ["ts", "tsx", "js", "jsx", "mjs", "json", "py", "sh", "md", "glsl", "wgsl", "frag", "vert"];
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                    stack.push(path);
                }
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
                && fs::metadata(&path).is_ok_and(|m| m.len() <= 4 * 1024 * 1024)
            {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

fn bun_version() -> Option<String> {
    let bun = crate::compose::locate_bun(std::env::var_os("KINEMA_BUN"), std::env::var_os("PATH")).ok()?;
    let out = Command::new(bun).arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if v.is_empty() { None } else { Some(v) }
}

/// Chrome from the newest compose bake manifest that records it. The manifest schema has
/// `chrome: {version}`; an older bake may use `chrome_version`.
fn chrome_version(doc: &Doc, project: &Path) -> Option<String> {
    let mut newest: Option<(std::time::SystemTime, String)> = None;
    for asset in doc.assets.values() {
        let Some(compose) = &asset.compose else {
            continue;
        };
        let path = project.join(&compose.bake_dir).join("manifest.json");
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        let Ok(time) = meta.modified() else {
            continue;
        };
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let version = v
            .get("chrome")
            .and_then(|c| c.get("version"))
            .and_then(Value::as_str)
            .or_else(|| v.get("chrome_version").and_then(Value::as_str));
        if let Some(version) = version {
            if newest.as_ref().is_none_or(|(t, _)| time >= *t) {
                newest = Some((time, version.to_string()));
            }
        }
    }
    newest.map(|(_, v)| v)
}

pub fn package(project: &Path, out: &Path) -> Result<Value, Value> {
    let doc_path = project.join("doc.json");
    let src = fs::read_to_string(&doc_path).map_err(|e| {
        typed(
            "package-missing",
            format!("cannot read {}: {e}", doc_path.display()),
            "pass a project folder that contains doc.json",
        )
    })?;
    let doc = Doc::parse(&src)
        .map_err(|e| typed("package-bad-doc", format!("{e}"), "the project's doc.json must parse before it can be packaged"))?;

    // The release rule is the same as `kin credits`: a non-compose asset needs a known licence
    // that allows commercial use. Compose assets are this project's own output.
    let mut unlicensed = Vec::new();
    for (id, asset) in &doc.assets {
        if asset.kind == "compose" {
            continue;
        }
        let known = asset.licence.as_ref().is_some_and(|l| l.is_known());
        let commercial = asset.licence.as_ref().is_some_and(|l| l.commercial_ok);
        if !known || !commercial {
            unlicensed.push(json!({
                "id": id,
                "spdx": asset.licence.as_ref().map(|l| l.spdx.clone()),
                "problem": if asset.licence.is_none() {
                    "no licence datablock"
                } else if !known {
                    "licence is unknown; it was not guessed"
                } else {
                    "licence forbids commercial use"
                },
            }));
        }
    }
    if !unlicensed.is_empty() {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "package-unlicensed",
                "message": format!("{} asset(s) cannot be packaged for release", unlicensed.len()),
                "hint": "add a known, commercial licence with kin license <id> --spdx <id> --url <url> --author <name>, or remove the asset",
                "fix_op": null,
                "doc": "docs/PLAN.md#assets",
                "assets": unlicensed,
            }
        }));
    }

    fs::create_dir_all(out).map_err(|e| typed("package-io", format!("cannot create {}: {e}", out.display()), "choose a writable output folder"))?;
    let mut files: Vec<Value> = Vec::new();
    let mut assets: Vec<Value> = Vec::new();
    let mut credit_lines: Vec<String> = Vec::new();
    let mut copied = 0usize;

    let mut copy_one = |src_path: &Path, rel: &str, label: &str| -> Result<(), Value> {
        let bytes = fs::read(src_path).map_err(|e| {
            typed(
                "package-missing",
                format!("{label} is missing at {}: {e}", src_path.display()),
                "restore the file, or remove the asset from doc.json",
            )
        })?;
        let dst = out.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| typed("package-io", format!("cannot create {}: {e}", parent.display()), "choose a writable output folder"))?;
        }
        fs::write(&dst, &bytes).map_err(|e| typed("package-io", format!("cannot write {}: {e}", dst.display()), "choose a writable output folder"))?;
        files.push(json!({
            "path": rel.replace('\\', "/"),
            "bytes": bytes.len(),
            "blake3": deps::hash_bytes(&bytes),
        }));
        copied += 1;
        Ok(())
    };

    // The packaged doc.json, rewritten only where a path had to move; otherwise copied as is.
    let mut packaged_doc: Value = serde_json::from_str(&src)
        .map_err(|e| typed("package-bad-doc", e.to_string(), "the project's doc.json must be JSON"))?;
    let mut rewritten = Vec::new();
    for (id, asset) in &doc.assets {
        let rel = if asset.kind == "compose" {
            let entry = asset.compose.as_ref().map(|c| c.entry.clone()).ok_or_else(|| {
                typed(
                    "package-bad-asset",
                    format!("compose asset `{id}` has no entry module"),
                    "re-bake the composition with kin compose bake",
                )
            })?;
            let entry_path = if Path::new(&entry).is_absolute() { PathBuf::from(&entry) } else { project.join(&entry) };
            let dir = entry_path.parent().map(Path::to_path_buf).unwrap_or_else(|| project.to_path_buf());
            let file = entry_path.file_name().and_then(|n| n.to_str()).unwrap_or("entry.tsx").to_string();
            let base = format!("compose/{}", safe_id(id));
            if !entry_path.is_file() {
                return Err(typed(
                    "package-missing",
                    format!("asset `{id}` entry module is missing at {}", entry_path.display()),
                    "restore the entry, or remove the asset from doc.json",
                ));
            }
            for f in entry_sources(&dir) {
                let inner = f.strip_prefix(&dir).unwrap_or(&f).to_string_lossy().replace('\\', "/");
                copy_one(&f, &format!("{base}/{inner}"), &format!("asset `{id}` source"))?;
            }
            let packaged = format!("{base}/{file}");
            packaged_doc["assets"][id.as_str()]["compose"]["entry"] = json!(packaged);
            rewritten.push(json!({ "asset": id, "field": "compose.entry", "from": entry, "to": packaged }));
            packaged
        } else {
            let (src_path, packaged, moved) = place(project, &asset.path, id)?;
            copy_one(&src_path, &packaged, &format!("asset `{id}`"))?;
            if moved {
                packaged_doc["assets"][id.as_str()]["path"] = json!(packaged);
                rewritten.push(json!({ "asset": id, "field": "path", "from": asset.path, "to": packaged }));
            }
            packaged
        };
        let licence = asset.licence.as_ref().map(|l| {
            json!({
                "spdx": l.spdx,
                "source_url": l.source_url,
                "author": l.author,
                "attribution_required": l.attribution_required,
                "commercial_ok": l.commercial_ok,
                "derivatives_ok": l.derivatives_ok,
                "share_alike": l.share_alike,
                "model_release": l.model_release,
                "credit": l.credit,
            })
        });
        let credit_line = asset.licence.as_ref().and_then(|l| l.credit_line(asset));
        if let Some(line) = &credit_line {
            credit_lines.push(line.clone());
        }
        assets.push(json!({
            "id": id,
            "kind": asset.kind,
            "path": asset.path,
            "file": rel.replace('\\', "/"),
            "licence": licence,
            "credit_line": credit_line,
            "exempt": asset.kind == "compose",
            "note": if asset.kind == "compose" { "this project's own composition render; its sources carry the credits" } else { "" },
        }));
    }

    if rewritten.is_empty() {
        copy_one(&doc_path, "doc.json", "doc.json")?;
    } else {
        let bytes = format!(
            "{}
",
            serde_json::to_string_pretty(&packaged_doc).map_err(|e| typed("package-io", e.to_string(), ""))?
        )
        .into_bytes();
        let dst = out.join("doc.json");
        fs::write(&dst, &bytes)
            .map_err(|e| typed("package-io", format!("cannot write {}: {e}", dst.display()), "choose a writable output folder"))?;
        files.push(json!({ "path": "doc.json", "bytes": bytes.len(), "blake3": deps::hash_bytes(&bytes) }));
        copied += 1;
    }
    files.sort_by(|a, b| a["path"].as_str().unwrap_or("").cmp(b["path"].as_str().unwrap_or("")));
    let chrome = chrome_version(&doc, project);
    let package = json!({
        "schema": "kinema-package/1",
        "project": project.file_name().and_then(|s| s.to_str()).unwrap_or("project"),
        "versions": {
            "kin": env!("CARGO_PKG_VERSION"),
            "bun": bun_version(),
            "chrome": chrome,
        },
        "assets": assets,
        "files": files,
        "rewritten_paths": rewritten,
        "compose_note": "compose entries are packaged with the source files of their folder; they import the Kinema compose runtime at the versions above, and their bake caches are not packaged (kin compose bake rebuilds them)",
        "end_slate_required": !credit_lines.is_empty(),
        "credits": credit_lines,
    });
    let package_path = out.join("package.json");
    fs::write(&package_path, format!("{}\n", serde_json::to_string_pretty(&package).map_err(|e| typed("package-io", e.to_string(), ""))?))
        .map_err(|e| typed("package-io", format!("cannot write {}: {e}", package_path.display()), "choose a writable output folder"))?;
    let credits = json!({
        "schema": "kinema-credits/1",
        "end_slate_required": !credit_lines.is_empty(),
        "credits": credit_lines,
        "assets": package["assets"],
    });
    let credits_path = out.join("credits.json");
    fs::write(&credits_path, format!("{}\n", serde_json::to_string_pretty(&credits).map_err(|e| typed("package-io", e.to_string(), ""))?))
        .map_err(|e| typed("package-io", format!("cannot write {}: {e}", credits_path.display()), "choose a writable output folder"))?;

    Ok(json!({
        "ok": true,
        "project": project.display().to_string(),
        "out": out.display().to_string(),
        "files": copied,
        "package": package_path.display().to_string(),
        "credits": credits_path.display().to_string(),
        "versions": package["versions"],
        "end_slate_required": !credit_lines.is_empty(),
    }))
}

pub fn cmd(argv: &[String]) -> crate::R {
    let pos = super::positionals(argv);
    let project = pos
        .get(1)
        .map(PathBuf::from)
        .or_else(|| super::get(argv, "--project").map(PathBuf::from))
        .ok_or_else(|| super::usage("kin package <project> --out <dir>"))?;
    let out = super::get(argv, "--out")
        .or_else(|| super::get(argv, "-o"))
        .map(PathBuf::from)
        .ok_or_else(|| super::usage("kin package <project> --out <dir>"))?;
    package(&project, &out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kin-package-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn project(dir: &Path, assets: Value) {
        let doc = json!({
            "schema": "kinema/1",
            "version": 1,
            "fps": [24, 1],
            "comps": {},
            "assets": assets,
        });
        fs::write(dir.join("doc.json"), serde_json::to_string_pretty(&doc).unwrap()).unwrap();
    }

    fn licence(commercial: bool) -> Value {
        json!({
            "spdx": "CC-BY-4.0",
            "source_url": "https://example.com/a",
            "author": "A. Maker",
            "retrieved_at": "2026-11-26",
            "attribution_required": true,
            "commercial_ok": commercial,
            "derivatives_ok": true,
        })
    }

    #[test]
    fn two_licensed_assets_package_with_matching_hashes() {
        let dir = temp("ok");
        fs::create_dir_all(dir.join("media")).unwrap();
        fs::write(dir.join("media/pic.png"), b"picture bytes").unwrap();
        fs::write(dir.join("media/sound.wav"), b"sound bytes").unwrap();
        project(
            &dir,
            json!({
                "pic": { "id": "pic", "kind": "image", "path": "media/pic.png",
                    "licence": { "spdx": "CC0-1.0", "source_url": "", "author": "", "retrieved_at": "2026-11-26",
                        "commercial_ok": true, "derivatives_ok": true } },
                "sound": { "id": "sound", "kind": "audio", "path": "media/sound.wav", "licence": licence(true) }
            }),
        );
        let out = dir.join("package");
        let report = package(&dir, &out).unwrap();
        assert_eq!(report["files"], 3);
        let pkg: Value = serde_json::from_str(&fs::read_to_string(out.join("package.json")).unwrap()).unwrap();
        for file in pkg["files"].as_array().unwrap() {
            let rel = file["path"].as_str().unwrap();
            let src = dir.join(rel);
            assert_eq!(file["blake3"], json!(deps::hash_bytes(&fs::read(&src).unwrap())));
            assert_eq!(file["bytes"], json!(fs::metadata(&src).unwrap().len()));
        }
        assert!(out.join("credits.json").exists());
        assert_eq!(pkg["end_slate_required"], json!(true));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unlicensed_asset_is_refused_before_writing() {
        let dir = temp("unlicensed");
        fs::write(dir.join("asset.png"), b"x").unwrap();
        project(
            &dir,
            json!({ "pic": { "id": "pic", "kind": "image", "path": "asset.png" } }),
        );
        let out = dir.join("package");
        let err = package(&dir, &out).unwrap_err();
        assert_eq!(err["error"]["code"], json!("package-unlicensed"));
        assert!(!out.exists(), "the package folder was created for a refused project");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_non_commercial_licence_is_refused() {
        let dir = temp("nc");
        fs::write(dir.join("asset.png"), b"x").unwrap();
        project(
            &dir,
            json!({ "pic": { "id": "pic", "kind": "image", "path": "asset.png", "licence": licence(false) } }),
        );
        let err = package(&dir, &dir.join("package")).unwrap_err();
        assert_eq!(err["error"]["code"], json!("package-unlicensed"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn outside_assets_and_compose_sources_are_copied_and_the_doc_rewritten() {
        // Real projects point at shared folders with absolute or climbing paths; the first
        // version refused every one of them, so no real project could be packaged.
        let root = temp("outside");
        let dir = root.join("proj");
        let lib = root.join("library");
        let entry_dir = root.join("entries/film");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&lib).unwrap();
        fs::create_dir_all(entry_dir.join("assets")).unwrap();
        fs::write(lib.join("music.wav"), b"music bytes").unwrap();
        fs::write(entry_dir.join("film.tsx"), b"import { a } from './look.ts';").unwrap();
        fs::write(entry_dir.join("look.ts"), b"export const a = 1;").unwrap();
        fs::write(entry_dir.join("assets/huge.glb"), b"not code").unwrap();
        let abs = lib.join("music.wav").display().to_string();
        project(
            &dir,
            json!({
                "music": { "id": "music", "kind": "audio", "path": abs, "licence": licence(true) },
                "film": { "id": "film", "kind": "compose", "path": ".kinema/cache/compose/film",
                    "compose": { "entry": "../entries/film/film.tsx", "comp": "main", "width": 64, "height": 36,
                        "fps": 24.0, "frames": 1, "bake_dir": ".kinema/cache/compose/film" } }
            }),
        );
        let out = root.join("package");
        let report = package(&dir, &out).unwrap();
        assert_eq!(report["ok"], json!(true), "{report}");
        assert_eq!(fs::read(out.join("external/music/music.wav")).unwrap(), b"music bytes");
        assert!(out.join("compose/film/film.tsx").exists());
        assert!(out.join("compose/film/look.ts").exists(), "the entry's neighbour module is packaged");
        assert!(!out.join("compose/film/assets/huge.glb").exists(), "media folders stay behind");
        let doc: Value = serde_json::from_str(&fs::read_to_string(out.join("doc.json")).unwrap()).unwrap();
        assert_eq!(doc["assets"]["music"]["path"], json!("external/music/music.wav"));
        assert_eq!(doc["assets"]["film"]["compose"]["entry"], json!("compose/film/film.tsx"));
        let pkg: Value = serde_json::from_str(&fs::read_to_string(out.join("package.json")).unwrap()).unwrap();
        let doc_rec = pkg["files"].as_array().unwrap().iter().find(|f| f["path"] == "doc.json").unwrap();
        assert_eq!(doc_rec["blake3"], json!(deps::hash_bytes(&fs::read(out.join("doc.json")).unwrap())));
        assert_eq!(pkg["rewritten_paths"].as_array().unwrap().len(), 2);
        let _ = fs::remove_dir_all(&root);
    }
}
