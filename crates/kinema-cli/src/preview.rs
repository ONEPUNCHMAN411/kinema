//! `kin preview`: play a project's compose asset live, like an editor plays its timeline before
//! export. A thin launcher for `kc preview` (packages/compose/src/preview): it reads the asset's
//! entry and composition from the document, picks the score, and runs the server in the
//! foreground. A person launches it; it prints a URL and never opens a browser itself.

use super::{get, has, usage, R};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The project's compose assets and audio assets, from `doc.json`.
fn assets(project: &Path) -> Result<Vec<Value>, Value> {
    let path = project.join("doc.json");
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| usage(&format!("cannot read {}: {e}", path.display())))?;
    let doc: Value = serde_json::from_str(&raw)
        .map_err(|e| usage(&format!("{} is not JSON: {e}", path.display())))?;
    Ok(match &doc["assets"] {
        Value::Array(list) => list.clone(),
        Value::Object(map) => map.values().cloned().collect(),
        _ => Vec::new(),
    })
}

/// The score to play: `--audio <file|asset id>`, else the only audio asset, else one whose id ends
/// in "score".
fn pick_audio(argv: &[String], list: &[Value]) -> Option<String> {
    if let Some(a) = get(argv, "--audio") {
        if let Some(asset) = list.iter().find(|v| v["id"] == a && v["kind"] == "audio") {
            return asset["path"].as_str().map(str::to_string);
        }
        return Some(a.to_string());
    }
    let audio: Vec<&Value> = list.iter().filter(|v| v["kind"] == "audio").collect();
    if audio.len() == 1 {
        return audio[0]["path"].as_str().map(str::to_string);
    }
    audio
        .iter()
        .find(|v| v["id"].as_str().is_some_and(|id| id.ends_with("score")))
        .and_then(|v| v["path"].as_str().map(str::to_string))
}

pub fn cmd(argv: &[String]) -> R {
    let project = PathBuf::from(get(argv, "--project").unwrap_or("."));
    let list = assets(&project)?;
    let compose: Vec<&Value> = list.iter().filter(|v| v["kind"] == "compose").collect();
    let asset = match get(argv, "--asset") {
        Some(id) => compose
            .iter()
            .find(|v| v["id"] == id)
            .copied()
            .ok_or_else(|| usage(&format!("no compose asset \"{id}\" in the project")))?,
        None => match compose.as_slice() {
            [one] => *one,
            [] => return Err(usage("the project has no compose asset; add one with `kin compose add`")),
            _ => return Err(usage("the project has several compose assets; pass --asset <id>")),
        },
    };
    let id = asset["id"].as_str().unwrap_or_default().to_string();
    let entry_rel = asset["compose"]["entry"]
        .as_str()
        .ok_or_else(|| usage(&format!("compose asset \"{id}\" records no entry")))?;
    let comp = asset["compose"]["comp"]
        .as_str()
        .ok_or_else(|| usage(&format!("compose asset \"{id}\" records no comp")))?;
    let entry = project.join(entry_rel);
    let kc = super::compose::locate_kc()?;
    let bun = std::env::var("BUN").unwrap_or_else(|_| "bun".to_string());
    let kin = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "kin".to_string());
    let audio = pick_audio(argv, &list);
    let port = get(argv, "--port").unwrap_or("7340").to_string();

    let mut args: Vec<String> = vec![
        kc.display().to_string(),
        "preview".into(),
        entry.display().to_string(),
        "--comp".into(),
        comp.into(),
        "--project".into(),
        project.display().to_string(),
        "--asset".into(),
        id.clone(),
        "--port".into(),
        port.clone(),
        "--kin".into(),
        kin,
    ];
    if let Some(a) = &audio {
        args.push("--audio".into());
        args.push(a.clone());
    }
    if has(argv, "--print") {
        return Ok(json!({
            "ok": true,
            "asset": id,
            "entry": entry.display().to_string(),
            "comp": comp,
            "audio": audio,
            "url": format!("http://127.0.0.1:{port}/"),
            "command": format!("{bun} {}", args.join(" ")),
        }));
    }
    eprintln!("kin preview: open http://127.0.0.1:{port}/ in Chrome or Edge; Ctrl+C stops it");
    // Foreground: a person launched it and Ctrl-C ends it. Nothing detaches or restarts.
    let status = std::process::Command::new(&bun)
        .args(&args)
        .status()
        .map_err(|e| usage(&format!("could not start `{bun}`: {e}")))?;
    Ok(json!({ "ok": status.success(), "exit": status.code() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_prefers_the_flag_then_the_only_audio_then_a_score() {
        let list = vec![
            json!({"id": "a", "kind": "audio", "path": "a.wav"}),
            json!({"id": "film-score", "kind": "audio", "path": "s.wav"}),
        ];
        assert_eq!(pick_audio(&[], &list).as_deref(), Some("s.wav"));
        let flag = vec!["--audio".to_string(), "a".to_string()];
        assert_eq!(pick_audio(&flag, &list).as_deref(), Some("a.wav"));
        let file = vec!["--audio".to_string(), "x.mp3".to_string()];
        assert_eq!(pick_audio(&file, &list).as_deref(), Some("x.mp3"));
        let one = vec![json!({"id": "m", "kind": "audio", "path": "m.wav"})];
        assert_eq!(pick_audio(&[], &one).as_deref(), Some("m.wav"));
    }
}
