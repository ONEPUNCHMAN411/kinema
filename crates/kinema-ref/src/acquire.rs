//! `kin ref acquire` and `kin ref doctor`. Both only print and inspect. Nothing here runs
//! yt-dlp, downloads a file, installs a tool or opens a network connection.

use serde_json::{json, Value};
use std::path::PathBuf;

/// The exact install commands, shown to the user and never run.
pub const WINGET_INSTALL: &str = "winget install --id yt-dlp.yt-dlp -e";
pub const PIP_INSTALL: &str = "python -m pip install -U yt-dlp";

/// A URL must be plain http or https with no whitespace or control characters.
pub fn check_url(url: &str) -> Result<(), crate::RefError> {
    let ok_scheme = url.starts_with("https://") || url.starts_with("http://");
    let clean = !url.chars().any(|c| c.is_whitespace() || c.is_control());
    if ok_scheme && clean && url.len() > 10 {
        Ok(())
    } else {
        Err(crate::RefError::new(
            "ref-bad-url",
            format!("`{url}` is not a plain http or https URL"),
            "pass the reference link exactly, for example https://www.youtube.com/watch?v=...",
        ))
    }
}

/// Commands the user runs, and a provenance skeleton to fill in. `out_dir` is where the
/// user's download would land; it is not created here.
pub fn acquire(url: &str, out_dir: &str) -> Result<Value, crate::RefError> {
    check_url(url)?;
    Ok(json!({
        "ok": true,
        "runs_nothing": true,
        "commands": [
            format!("yt-dlp --no-playlist -f \"bv*[height<=1080]+ba/b[height<=1080]\" --write-info-json -o \"{out_dir}/%(id)s.%(ext)s\" \"{url}\""),
        ],
        "if_missing": {
            "doctor": "kin ref doctor",
            "install_commands": [WINGET_INSTALL, PIP_INSTALL],
            "note": "the install is yours to run; kin does not install anything",
        },
        "provenance": {
            "url": url,
            "acquired_on": "YYYY-MM-DD (fill in when you download)",
            "tool": "yt-dlp (version: fill in from `yt-dlp --version`)",
            "file": null,
            "sha256": null,
            "licence": "unknown",
            "rights_note": "Downloaded for measurement only. Confirm the rights before any use of the file, its frames or its audio in a render; a reference is never copied into an output.",
        },
        "next": "after the download, `kin ref probe <file> --out <dir>`; record the provenance beside reference.json",
    }))
}

/// Find an executable on PATH without running it.
fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT".to_string())
            .split(';')
            .map(str::to_string)
            .collect()
    } else {
        vec![String::new()]
    };
    for dir in std::env::split_paths(&path) {
        for ext in &exts {
            let candidate = dir.join(format!("{name}{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// What this machine can do for a reference probe, reported without changing anything.
pub fn doctor() -> Value {
    let ytdlp = find_on_path("yt-dlp");
    json!({
        "ok": true,
        "runs_nothing": true,
        "yt_dlp": {
            "on_path": ytdlp.is_some(),
            "path": ytdlp.map(|p| p.display().to_string()),
            "install_commands": [WINGET_INSTALL, PIP_INSTALL],
        },
        "video_decode": {
            "backend": if cfg!(windows) { "Media Foundation (kinema-media)" } else { "unavailable on this platform" },
            "available": cfg!(windows),
        },
        "ffmpeg_required": false,
        "hint": "probing and diffing need only the video decode backend; yt-dlp is needed only to fetch a reference",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_url_must_be_plain_http() {
        assert!(check_url("https://www.youtube.com/watch?v=cpQzSKuEAkM").is_ok());
        assert_eq!(
            check_url("ftp://example.com/x.mp4").unwrap_err().code,
            "ref-bad-url"
        );
        assert_eq!(
            check_url("https://a b.example/x").unwrap_err().code,
            "ref-bad-url"
        );
    }

    #[test]
    fn acquire_prints_commands_and_never_claims_a_licence() {
        let v = acquire("https://www.youtube.com/watch?v=cpQzSKuEAkM", "target/ref").unwrap();
        assert_eq!(v["runs_nothing"], true);
        assert_eq!(v["provenance"]["licence"], "unknown");
        let cmd = v["commands"][0].as_str().unwrap();
        assert!(cmd.starts_with("yt-dlp --no-playlist"), "{cmd}");
        assert!(cmd.contains("https://www.youtube.com/watch?v=cpQzSKuEAkM"));
    }

    #[test]
    fn doctor_reports_without_installing() {
        let v = doctor();
        assert!(v["yt_dlp"]["on_path"].is_boolean());
        assert_eq!(v["yt_dlp"]["install_commands"][0], WINGET_INSTALL);
        assert_eq!(v["ffmpeg_required"], false);
    }
}
