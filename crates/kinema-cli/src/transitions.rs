//! `kin transitions list | show <id> | apply <id>`: a transition is a pair, an exit on the
//! outgoing shot and an entrance on the incoming shot, generated together so both shots move at
//! the same edge speed across the cut. `apply` emits set-prop ops and writes nothing itself;
//! `kin apply --ops` writes them, journalled and undoable like any edit.

use super::{check_expect_version, flag_f64, get, io_err, positionals, usage, Project, R};
use kinema_moves::transition;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

fn transition_err(e: kinema_moves::Error) -> Value {
    json!({ "ok": false, "error": e.to_json() })
}

fn unknown(id: &str) -> Value {
    let ids: Vec<&str> = transition::transitions()
        .iter()
        .map(|t| t.id.as_str())
        .collect();
    json!({
        "ok": false,
        "error": {
            "code": "transition-unknown",
            "message": format!("no transition `{id}`"),
            "hint": format!("run `kin transitions list`; the ids are {}", ids.join(", ")),
            "fix_op": null,
            "doc": transition::TRANSITION_DOC,
        }
    })
}

/// `kin transitions <list|show|apply>`.
pub fn dispatch(argv: &[String]) -> R {
    let pos = positionals(argv);
    match pos.get(1).map(String::as_str).unwrap_or("list") {
        "list" => Ok(list()),
        "show" => {
            let Some(id) = pos.get(2) else {
                return Err(usage("kin transitions show <id>"));
            };
            let Some(t) = transition::find_transition(id) else {
                return Err(unknown(id));
            };
            Ok(json!({ "ok": true, "transition": t, "doc": transition::TRANSITION_DOC }))
        }
        "apply" => apply(argv, &pos),
        other => Err(usage(&format!(
            "transitions is list, show or apply, not `{other}`"
        ))),
    }
}

fn list() -> Value {
    let rows: Vec<Value> = transition::transitions()
        .iter()
        .map(|t| {
            json!({
                "id": t.id,
                "title": t.title,
                "family": t.family,
                "summary": t.summary,
                "duration": t.duration,
                "default_duration": t.default_duration,
                "overlap_frames": t.overlap_frames,
                "shutter": t.shutter,
                "ease": t.ease,
                "stack": t.stack,
            })
        })
        .collect();
    json!({
        "ok": true,
        "count": rows.len(),
        "transitions": rows,
        "tip": "kin transitions show <id> for the stages; kin transitions apply <id> --comp <id> --out <layer> --in <layer> --at <s> writes the pair as ops",
        "doc": transition::TRANSITION_DOC,
    })
}

fn apply(argv: &[String], pos: &[String]) -> R {
    let usage_line = "kin transitions apply <id> --comp <id> --out <layer> --in <layer> --at <seconds> [--duration <seconds>] [-o ops.json]";
    let Some(id) = pos.get(2) else {
        return Err(usage(usage_line));
    };
    let Some(t) = transition::find_transition(id) else {
        return Err(unknown(id));
    };
    let (Some(out_id), Some(in_id)) = (get(argv, "--out"), get(argv, "--in")) else {
        return Err(usage(usage_line));
    };
    let comp = get(argv, "--comp").unwrap_or("main").to_string();
    let at = flag_f64(argv, "--at")?.unwrap_or(0.0);
    let duration = flag_f64(argv, "--duration")?.unwrap_or(t.default_duration);
    let project = Project::open(argv)?;
    let doc = project.load()?;
    check_expect_version(argv, &doc)?;
    let plan =
        transition::plan(t, &doc, &comp, out_id, in_id, at, duration).map_err(transition_err)?;
    let ops = Value::Array(plan.ops.clone());
    let count = plan.ops.len();
    let out = get(argv, "-o").or_else(|| get(argv, "--out-file"));
    if let Some(path) = out {
        let p = PathBuf::from(path);
        fs::write(
            &p,
            serde_json::to_string_pretty(&ops)
                .unwrap_or_default()
                .as_bytes(),
        )
        .map_err(|e| io_err(&p, &e))?;
    }
    Ok(json!({
        "ok": true,
        "id": t.id,
        "title": t.title,
        "family": t.family,
        "comp": comp,
        "outgoing": out_id,
        "incoming": in_id,
        "at": at,
        "duration": duration,
        "end": at + duration,
        "ease": t.ease,
        "stack": t.stack,
        "overlap_frames": t.overlap_frames,
        "incoming_above_outgoing": plan.incoming_above_outgoing,
        "shutter": {
            "before": plan.shutter_before,
            "after": plan.shutter_after,
            "scope": "comp",
            "note": "the document has one shutter per comp, so it rises to the recipe for the whole comp and never falls",
        },
        "continuity": serde_json::to_value(&plan.continuity).unwrap_or(Value::Null),
        "sound": t.sound,
        "version": doc.version,
        "doc_hash": crate::deps::hash_doc(&doc),
        "count": count,
        "ops": ops,
        "out_file": out,
        "next": "kin apply --ops <file|-> writes these; each op carries a reason and an inverse, and the transition does not mutate the document by itself",
        "doc": transition::TRANSITION_DOC,
    }))
}

#[cfg(test)]
mod tests {
    use crate::dispatch;
    use serde_json::{json, Value};
    use std::fs;

    fn call(args: &[&str]) -> Result<Value, Value> {
        let argv: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        dispatch(&argv)
    }

    fn scratch(name: &str) -> String {
        let mut p = std::env::temp_dir();
        p.push(format!("kinema-transitions-{name}-{}", std::process::id()));
        p.to_string_lossy().to_string()
    }

    /// A fresh project with two shots: `shot-a` runs 0 to 3 s and `shot-b` starts at 1 s, so
    /// both are on screen at a cut at 1 s.
    fn two_shots(name: &str) -> String {
        let root = scratch(name);
        let _ = fs::remove_dir_all(&root);
        call(&["new", &root]).unwrap();
        let ops = json!([
            {"op": "insert-layer", "comp": "main", "layer": {"id": "shot-a", "kind": "solid", "start": 0.0, "duration": 3.0, "solid": {"color": "#202020"}}, "reason": "test: outgoing shot"},
            {"op": "insert-layer", "comp": "main", "layer": {"id": "shot-b", "kind": "solid", "start": 1.0, "duration": 2.0, "solid": {"color": "#404040"}}, "reason": "test: incoming shot"}
        ]);
        let path = format!("{root}/shots.json");
        fs::write(&path, ops.to_string()).unwrap();
        call(&["apply", "--project", &root, "--ops", &path]).unwrap();
        root
    }

    fn apply_pair(
        root: &str,
        id: &str,
        out: &str,
        inn: &str,
        at: &str,
        dur: &str,
        file: &str,
    ) -> Result<Value, Value> {
        let ops_path = format!("{root}/{file}");
        call(&[
            "transitions",
            "apply",
            id,
            "--project",
            root,
            "--comp",
            "main",
            "--out",
            out,
            "--in",
            inn,
            "--at",
            at,
            "--duration",
            dur,
            "-o",
            &ops_path,
        ])
    }

    #[test]
    fn the_library_lists_and_shows_the_pairs() {
        let all = call(&["transitions", "list"]).unwrap();
        assert_eq!(all["count"], 8);
        let ids: Vec<&str> = all["transitions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap())
            .collect();
        for id in [
            "push-left",
            "push-right",
            "push-up",
            "push-down",
            "whip-left",
            "whip-right",
            "scale-through",
            "cross-dolly",
        ] {
            assert!(ids.contains(&id), "missing {id}");
        }
        let shown = call(&["transitions", "show", "push-left"]).unwrap();
        assert_eq!(shown["transition"]["id"], "push-left");
        assert!(shown["transition"]["in"].as_array().unwrap().len() >= 2);
        let unknown = call(&["transitions", "show", "dissolve-x"]).unwrap_err();
        assert_eq!(unknown["error"]["code"], "transition-unknown");
    }

    /// Push-left on two real shots: both sides are ops, their speeds match, and the ops pass a
    /// dry run through `kin apply`.
    #[test]
    fn push_left_applies_as_a_matched_pair_that_validates() {
        let root = two_shots("push");
        let r = apply_pair(
            &root,
            "push-left",
            "shot-a",
            "shot-b",
            "1.0",
            "0.4",
            "push.ops.json",
        )
        .unwrap();
        assert_eq!(r["ok"], true);
        let c = &r["continuity"];
        assert!(c["speed_match_error"].as_f64().unwrap() < 0.02, "{c}");
        let (pa, pb) = (
            c["out"]["peak_px_s"].as_f64().unwrap(),
            c["in"]["peak_px_s"].as_f64().unwrap(),
        );
        assert!(
            pa > 1000.0,
            "a 1920 px push should peak well above 1000 px/s, got {pa}"
        );
        assert!((pa - pb).abs() / pa < 0.02, "peaks {pa} and {pb}");
        let ops = r["ops"].as_array().unwrap();
        let paths: Vec<&str> = ops.iter().map(|o| o["path"].as_str().unwrap()).collect();
        assert!(
            paths.contains(&"comp:main/layer:shot-a/transform.position"),
            "{paths:?}"
        );
        assert!(
            paths.contains(&"comp:main/layer:shot-b/transform.position"),
            "{paths:?}"
        );
        let dry = call(&[
            "apply",
            "--project",
            &root,
            "--ops",
            &format!("{root}/push.ops.json"),
            "--dry-run",
        ])
        .unwrap();
        assert_eq!(dry["ok"], true, "{dry}");
    }

    #[test]
    fn a_window_the_shots_cannot_cover_is_refused() {
        let root = two_shots("window");
        // Outgoing shot A ends at 3 s, so it cannot carry a window that runs to 3.4 s.
        let late = apply_pair(
            &root,
            "push-left",
            "shot-a",
            "shot-b",
            "3.0",
            "0.4",
            "late.json",
        )
        .unwrap_err();
        assert_eq!(late["error"]["code"], "transition-window");
        // Incoming shot B starts at 1 s, after a cut at 0.5 s.
        let early = apply_pair(
            &root,
            "push-left",
            "shot-a",
            "shot-b",
            "0.5",
            "0.4",
            "early.json",
        )
        .unwrap_err();
        assert_eq!(early["error"]["code"], "transition-window");
        let short = apply_pair(
            &root,
            "push-left",
            "shot-a",
            "shot-b",
            "1.0",
            "0.1",
            "short.json",
        )
        .unwrap_err();
        assert_eq!(short["error"]["code"], "move-bad-duration");
    }

    /// Whip-left raises the comp shutter to 360, and reports that it is comp-wide.
    #[test]
    fn a_whip_raises_the_comp_shutter_and_says_so() {
        let root = two_shots("whip");
        let r = apply_pair(
            &root,
            "whip-left",
            "shot-a",
            "shot-b",
            "1.0",
            "0.3",
            "whip.ops.json",
        )
        .unwrap();
        assert_eq!(r["shutter"]["after"], 360.0);
        assert_eq!(r["shutter"]["scope"], "comp");
        assert!(r["continuity"]["speed_match_error"].as_f64().unwrap() < 0.02);
    }

    /// Two transitions on one layer, its entrance then its exit: the exit must keep the
    /// entrance keys, or the layer would lose the arrival it already has.
    /// A join that moves only its outgoing shot: `kin check` names TRANS-ONESIDED as an error,
    /// with the moving and the still layer as evidence. The full push passes the same check.
    #[test]
    fn check_names_a_one_sided_join_with_its_evidence() {
        let root = scratch("check-onesided");
        let _ = fs::remove_dir_all(&root);
        call(&["new", &root]).unwrap();
        // Out at 1.4 s, in at 1.0 s: a join, both shots full frame.
        let shots = json!([
            {"op": "insert-layer", "comp": "main", "layer": {"id": "shot-a", "kind": "solid", "start": 0.0, "duration": 1.4, "solid": {"color": "#202020"}}, "reason": "test: outgoing shot"},
            {"op": "insert-layer", "comp": "main", "layer": {"id": "shot-b", "kind": "solid", "start": 1.0, "duration": 2.0, "solid": {"color": "#404040"}}, "reason": "test: incoming shot"}
        ]);
        let shots_path = format!("{root}/join-shots.json");
        fs::write(&shots_path, shots.to_string()).unwrap();
        call(&["apply", "--project", &root, "--ops", &shots_path]).unwrap();

        let full = apply_pair(
            &root,
            "push-left",
            "shot-a",
            "shot-b",
            "1.0",
            "0.4",
            "join-full.json",
        )
        .unwrap();
        let all_ops = full["ops"].as_array().unwrap();
        let exit_only: Vec<Value> = all_ops
            .iter()
            .filter(|o| o["path"].as_str().unwrap().contains("layer:shot-a"))
            .cloned()
            .collect();
        let exit_path = format!("{root}/join-exit.json");
        fs::write(&exit_path, json!(exit_only).to_string()).unwrap();
        call(&["apply", "--project", &root, "--ops", &exit_path]).unwrap();

        let checked = call(&["check", "--project", &root, "--comp", "main"]);
        let report = checked.unwrap_or_else(|e| e);
        let found = report["defects"].as_array().unwrap();
        let d = found
            .iter()
            .find(|d| d["code"] == "TRANS-ONESIDED")
            .unwrap_or_else(|| panic!("TRANS-ONESIDED missing: {report}"));
        assert_eq!(d["severity"], "error", "{d}");
        assert_eq!(d["evidence"]["moving"], "shot-a", "{d}");
        assert_eq!(d["evidence"]["still"], "shot-b", "{d}");
        assert_eq!(d["at"]["comp"], "main", "{d}");
    }

    #[test]
    fn a_later_exit_keeps_the_earlier_entrance_on_the_same_layer() {
        let root = two_shots("chain");
        let first = apply_pair(
            &root,
            "push-left",
            "shot-a",
            "shot-b",
            "1.0",
            "0.4",
            "first.json",
        )
        .unwrap();
        assert_eq!(first["ok"], true);
        call(&[
            "apply",
            "--project",
            &root,
            "--ops",
            &format!("{root}/first.json"),
        ])
        .unwrap();
        // Shot B now exits at 2.5 s, over shot A, which takes the entrance role.
        let second = apply_pair(
            &root,
            "whip-left",
            "shot-b",
            "shot-a",
            "2.5",
            "0.3",
            "second.json",
        )
        .unwrap();
        assert_eq!(second["ok"], true, "{second}");
        let b_pos = second["ops"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["path"] == "comp:main/layer:shot-b/transform.position")
            .unwrap();
        let times: Vec<f64> = b_pos["value"]["kf"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k[0].as_f64().unwrap())
            .collect();
        assert!(
            times.iter().any(|t| (t - 1.0).abs() < 1e-6),
            "entrance key lost: {times:?}"
        );
        assert!(
            times.iter().any(|t| (t - 2.5).abs() < 1e-6),
            "exit key missing: {times:?}"
        );
        assert!(second["continuity"]["speed_match_error"].as_f64().unwrap() < 0.02);
    }
}
