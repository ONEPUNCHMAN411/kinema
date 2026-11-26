//! `kin package <project> --out <dir>`: a self-contained copy of a project that can be moved to
//! another machine and opened without guessing.
//!
//! It copies doc.json, every non-compose asset at its project-relative path, and each compose
//! asset's entry module. package.json records the engine, Bun and Chrome versions, the blake3 and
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

fn relative_inside(project: &Path, rel: &str) -> Result<PathBuf, Value> {
    let path = Path::new(rel);
    if path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
    {
        return Err(typed(
            "package-bad-path",
            format!("`{rel}` is not a project-relative path"),
            "asset paths must stay inside the project folder",
        ));
    }
    Ok(project.join(path))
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

    copy_one(&doc_path, "doc.json", "doc.json")?;
    for (id, asset) in &doc.assets {
        let rel = if asset.kind == "compose" {
            asset.compose.as_ref().map(|c| c.entry.clone()).ok_or_else(|| {
                typed(
                    "package-bad-asset",
                    format!("compose asset `{id}` has no entry module"),
                    "re-bake the composition with kin compose bake",
                )
            })?
        } else {
            asset.path.clone()
        };
        let src_path = relative_inside(project, &rel)?;
        copy_one(&src_path, &rel, &format!("asset `{id}`"))?;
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
}
