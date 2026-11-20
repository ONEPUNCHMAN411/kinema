//! `kin studio`: launch the local editing app.
//!
//! The studio is a client of the engine, not a second engine. `packages/studio/server.ts` shells
//! out to this binary for every read and write; this verb only finds that server, points it at
//! the engine that is running, and hands over the terminal. Nothing starts on its own.

use super::{get, has, usage, R};
use serde_json::json;
use std::path::{Path, PathBuf};

/// Walk up from the working directory and from the binary looking for the studio's server, so
/// `kin studio` works from a checkout, from a built binary, and from a project inside one.
fn find_server() -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = std::env::var("KIN_STUDIO_DIR") {
        roots.push(PathBuf::from(dir));
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.to_path_buf());
        }
    }
    for root in roots {
        let mut at: Option<&Path> = Some(root.as_path());
        for _ in 0..6 {
            let Some(dir) = at else { break };
            let candidate = dir.join("packages").join("studio").join("server.ts");
            if candidate.is_file() {
                return Some(candidate);
            }
            at = dir.parent();
        }
    }
    None
}

pub fn cmd(argv: &[String]) -> R {
    let server = match get(argv, "--dir") {
        Some(dir) => Path::new(dir).join("server.ts"),
        None => find_server().ok_or_else(|| {
            usage("no packages/studio/server.ts found; pass --dir <packages/studio>")
        })?,
    };
    if !server.is_file() {
        return Err(usage(&format!("`{}` is not the studio server", server.display())));
    }
    let bun = std::env::var("BUN").unwrap_or_else(|_| "bun".to_string());
    let kin = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "kin".to_string());
    let project = get(argv, "--project").unwrap_or(".").to_string();
    let port = get(argv, "--port").unwrap_or("7331").to_string();
    let window = has(argv, "--window");

    let mut command = std::process::Command::new(&bun);
    command
        .arg(&server)
        .arg("--project")
        .arg(&project)
        .arg("--port")
        .arg(&port)
        .arg("--kin")
        .arg(&kin);
    if window {
        command.arg("--window");
    }
    if has(argv, "--print") {
        return Ok(json!({
            "ok": true,
            "server": server.display().to_string(),
            "bun": bun,
            "project": project,
            "port": port,
            "window": window,
            "kin": kin,
            "command": format!(
                "{bun} {} --project {project} --port {port} --kin {kin}{}",
                server.display(),
                if window { " --window" } else { "" }
            ),
        }));
    }
    // A foreground process: a person launched it, and Ctrl-C is how it ends. Nothing here
    // detaches, daemonises or restarts.
    let status = command
        .status()
        .map_err(|e| usage(&format!("could not start `{bun}`: {e}")))?;
    Ok(json!({
        "ok": status.success(),
        "exit": status.code(),
        "server": server.display().to_string(),
        "note": "the studio is a client of the engine; it stops when this process does",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_is_found_from_a_checkout() {
        // Tests run in the crate directory; the studio is two levels up from there.
        let found = find_server().expect("the studio server is in this repository");
        assert!(found.ends_with("packages/studio/server.ts"), "{}", found.display());
    }

    #[test]
    fn print_reports_the_command_without_starting_anything() {
        let server = find_server().expect("server");
        let args: Vec<String> = vec![
            "studio".into(),
            "--print".into(),
            "--dir".into(),
            server.parent().unwrap().display().to_string(),
        ];
        let out = cmd(&args).expect("print");
        assert_eq!(out["ok"], true);
        assert!(out["command"].as_str().unwrap().contains("server.ts"));
    }
}
