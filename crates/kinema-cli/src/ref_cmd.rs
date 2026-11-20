//! `kin ref`: probe a reference video and measure it. Nothing here downloads, installs or
//! edits a reference; the output is a measurement.

use super::{get, positionals, usage, R};
use kinema_ref::probe::ProbeOptions;
use serde_json::json;
use std::path::Path;

pub fn cmd_ref(argv: &[String]) -> R {
    let pos = positionals(argv);
    match pos.get(1).map(String::as_str).unwrap_or("help") {
        "probe" => probe(argv, &pos),
        "diff" => diff(argv, &pos),
        "motion" => motion(argv, &pos),
        "acquire" => match pos.get(2) {
            Some(url) => kinema_ref::acquire::acquire(url, get(argv, "--out").unwrap_or("target/ref"))
                .map_err(|e| json!({ "ok": false, "error": e.to_json() })),
            None => Err(usage("kin ref acquire needs a URL: kin ref acquire https://...")),
        },
        "doctor" => Ok(kinema_ref::acquire::doctor()),
        other => Err(usage(&format!(
            "`kin ref` takes probe, diff, motion, acquire or doctor, not `{other}`; run `kin capabilities` for the verbs"
        ))),
    }
}

fn number(argv: &[String], flag: &str, example: &str) -> Result<Option<f64>, serde_json::Value> {
    match get(argv, flag) {
        None => Ok(None),
        Some(v) => v
            .parse::<f64>()
            .map(Some)
            .map_err(|_| usage(&format!("{flag} takes a number, e.g. {flag} {example}"))),
    }
}

fn probe(argv: &[String], pos: &[String]) -> R {
    let Some(video) = pos.get(2) else {
        return Err(usage(
            "kin ref probe needs a video, e.g. kin ref probe reference.mp4 --out target/ref",
        ));
    };
    let Some(out) = get(argv, "--out") else {
        return Err(usage(
            "kin ref probe needs --out <dir> for reference.json and the sheets",
        ));
    };
    let defaults = ProbeOptions::default();
    let opts = ProbeOptions {
        max_seconds: number(argv, "--max-seconds", "20")?,
        fps_sample: number(argv, "--fps-sample", "4")?.unwrap_or(defaults.fps_sample),
        sheet_every_s: number(argv, "--sheet-every", "4")?.unwrap_or(defaults.sheet_every_s),
        ..defaults
    };
    kinema_ref::probe::write(Path::new(video), Path::new(out), &opts)
        .map_err(|e| json!({ "ok": false, "error": e.to_json() }))
}

fn motion(argv: &[String], pos: &[String]) -> R {
    let Some(video) = pos.get(2) else {
        return Err(usage(
            "kin ref motion needs a video, e.g. kin ref motion reference.mp4 --max-seconds 60",
        ));
    };
    let defaults = kinema_ref::gate::GateOptions::default();
    let opts = kinema_ref::gate::GateOptions {
        max_seconds: number(argv, "--max-seconds", "60")?,
        fps_sample: number(argv, "--fps-sample", "15")?.unwrap_or(defaults.fps_sample),
        max_static_s: number(argv, "--max-static", "0.5")?.unwrap_or(defaults.max_static_s),
        min_energy: number(argv, "--min-energy", "0.009")?.unwrap_or(defaults.min_energy),
        tolerate_end_hold_s: number(argv, "--tolerate-end-hold", "1.5")?
            .unwrap_or(defaults.tolerate_end_hold_s),
    };
    kinema_ref::gate::measure(Path::new(video), &opts)
        .map_err(|e| json!({ "ok": false, "error": e.to_json() }))
}

fn diff(argv: &[String], pos: &[String]) -> R {
    let (Some(reference), Some(render)) = (pos.get(2), pos.get(3)) else {
        return Err(usage(
            "kin ref diff needs a reference and a render: kin ref diff reference.json render.mp4",
        ));
    };
    let tolerance =
        number(argv, "--tolerance", "0.25")?.unwrap_or(kinema_ref::diff::DEFAULT_TOLERANCE_S);
    let run = || -> Result<serde_json::Value, kinema_ref::RefError> {
        let a = kinema_ref::diff::load(Path::new(reference))?;
        let b = kinema_ref::diff::load(Path::new(render))?;
        kinema_ref::diff::compare(&a, &b, tolerance)
    };
    run().map_err(|e| json!({ "ok": false, "error": e.to_json() }))
}

#[cfg(test)]
mod tests {
    use crate::dispatch;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn probe_refuses_a_missing_video_with_a_typed_error() {
        let err = dispatch(&args(&["ref", "probe", "no-such.mp4", "--out", "target/x"]))
            .expect_err("missing video is an error");
        assert_eq!(err["error"]["code"], "ref-missing-file");
        assert!(err["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("kin ref probe"));
    }

    #[test]
    fn diff_needs_two_documents() {
        let err = dispatch(&args(&["ref", "diff", "a.json"])).expect_err("two inputs");
        assert_eq!(err["error"]["code"], "usage");
    }

    #[test]
    fn probe_needs_an_out_directory() {
        let err = dispatch(&args(&["ref", "probe", "a.mp4"])).expect_err("--out is required");
        assert_eq!(err["error"]["code"], "usage");
    }

    #[test]
    fn probe_refuses_a_non_numeric_window() {
        let err = dispatch(&args(&[
            "ref",
            "probe",
            "a.mp4",
            "--out",
            "o",
            "--max-seconds",
            "soon",
        ]))
        .expect_err("bad number");
        assert_eq!(err["error"]["code"], "usage");
    }

    #[test]
    fn motion_refuses_a_missing_video_and_a_bad_threshold() {
        let err = dispatch(&args(&["ref", "motion"])).expect_err("a video is needed");
        assert_eq!(err["error"]["code"], "usage");
        let err = dispatch(&args(&[
            "ref",
            "motion",
            "no-such.mp4",
            "--min-energy",
            "lots",
        ]))
        .expect_err("bad number");
        assert_eq!(err["error"]["code"], "usage");
        let err = dispatch(&args(&["ref", "motion", "no-such.mp4"])).expect_err("no file");
        assert_eq!(err["error"]["code"], "ref-missing-file");
    }
}
