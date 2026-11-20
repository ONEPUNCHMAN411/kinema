//! `kin story show | check | set | remove | move` and `kin animatic`.
//!
//! The story is written the way transitions are: `set`, `remove` and `move` emit ops and write
//! nothing themselves, so `kin apply --ops` journals them and each one can be undone. `check`
//! runs the story detectors. `animatic` renders the main comp at the middle of each beat and
//! tiles the frames into one sheet, so the story can be signed off before anything is animated.

use super::{check_expect_version, flag_f64, get, io_err, positionals, usage, Project, Tier, R};
use kinema_doc::story::{Beat, Proof, ProofKind, Role};
use kinema_doc::{Doc, Op};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

/// `kin story <show|check|set|remove|move>`.
pub fn dispatch(argv: &[String]) -> R {
    let pos = positionals(argv);
    match pos.get(1).map(String::as_str).unwrap_or("show") {
        "show" => show(argv),
        "check" => check(argv),
        "set" => set(argv, &pos),
        "remove" => remove(argv, &pos),
        "move" => move_beat(argv, &pos),
        other => Err(usage(&format!(
            "story is show, check, set, remove or move, not `{other}`"
        ))),
    }
}

fn parse_role(s: &str) -> Result<Role, Value> {
    serde_json::from_value(json!(s))
        .map_err(|_| usage("--role is hook, problem, action, proof or cta"))
}

fn parse_kind(s: &str) -> Result<ProofKind, Value> {
    serde_json::from_value(json!(s))
        .map_err(|_| usage("--proof-kind is artifact, cause-effect, number, comparison or none"))
}

fn beat_json(b: &Beat, index: usize) -> Value {
    json!({
        "index": index,
        "id": b.id,
        "role": b.role,
        "claim": b.claim,
        "proof": { "kind": b.proof.kind, "what": b.proof.what, "ref": b.proof.reference },
        "start": b.start,
        "duration": b.duration,
        "comp": b.comp,
        "metaphor": b.metaphor,
        "note": b.note,
    })
}

fn show(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let doc = project.load()?;
    let beats: Vec<Value> = doc
        .story
        .as_ref()
        .map(|s| {
            s.beats
                .iter()
                .enumerate()
                .map(|(i, b)| beat_json(b, i))
                .collect()
        })
        .unwrap_or_default();
    let runtime = doc.story.as_ref().map_or(0.0, |s| s.runtime());
    Ok(json!({
        "ok": true,
        "count": beats.len(),
        "runtime": runtime,
        "beats": beats,
        "version": doc.version,
        "next": if beats.is_empty() {
            "kin story set <id> --role hook --claim \"...\" --proof-kind cause-effect --proof \"what the viewer sees\" --start 0 --duration 4 -o ops.json, then kin apply --ops ops.json"
        } else {
            "kin story check lists the story findings; kin animatic --comp main -o sheet.png renders the sign-off sheet"
        },
    }))
}

fn check(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let doc = project.load()?;
    let defects = kinema_checks::story::check(&doc);
    let errors = defects.iter().filter(|d| d.severity == "error").count();
    let warnings = defects.iter().filter(|d| d.severity == "warn").count();
    let beats = doc.story.as_ref().map_or(0, |s| s.beats.len());
    Ok(json!({
        "ok": true,
        "beats": beats,
        "errors": errors,
        "warnings": warnings,
        "pass": errors == 0 && warnings == 0,
        "defects": defects.iter().map(|d| d.to_json()).collect::<Vec<_>>(),
        "summary": if beats == 0 {
            "no story yet: add beats with kin story set".to_string()
        } else {
            format!("{beats} beats, {errors} error(s), {warnings} warning(s)")
        },
    }))
}

/// Write an op file the way `kin transitions apply` does, and report the ops.
fn emit(argv: &[String], op: Value, usage_line: &str) -> R {
    // Validate against the real op type, so a bad op is refused here, not at apply time.
    let parsed: Op = serde_json::from_value(op.clone()).map_err(|e| {
        json!({ "ok": false, "error": { "code": "invalid-op", "message": e.to_string(), "hint": usage_line, "fix_op": null } })
    })?;
    let ops = Value::Array(vec![op]);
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
        "op": parsed.name(),
        "count": 1,
        "ops": ops,
        "out_file": out,
        "next": "kin apply --ops <file> writes this; the op carries a reason and an inverse",
    }))
}

fn set(argv: &[String], pos: &[String]) -> R {
    let usage_line = "kin story set <id> --role <hook|problem|action|proof|cta> --claim \"...\" --proof-kind <artifact|cause-effect|number|comparison|none> --proof \"what\" [--ref X] --start <s> --duration <s> [--comp C] [--note N] [--metaphor M] [--index N] [-o ops.json]";
    let Some(id) = pos.get(2) else {
        return Err(usage(usage_line));
    };
    let project = Project::open(argv)?;
    let doc = project.load()?;
    check_expect_version(argv, &doc)?;
    let existing = find(&doc, id).cloned();

    // Fields left out keep their old value when the beat exists, so `set` can change one thing.
    let role = match get(argv, "--role") {
        Some(r) => parse_role(r)?,
        None => existing
            .as_ref()
            .map(|b| b.role)
            .ok_or_else(|| usage("a new beat needs --role"))?,
    };
    let start = match flag_f64(argv, "--start")? {
        Some(s) => s,
        None => existing
            .as_ref()
            .map(|b| b.start)
            .ok_or_else(|| usage("a new beat needs --start <seconds>"))?,
    };
    let duration = match flag_f64(argv, "--duration")? {
        Some(d) => d,
        None => existing
            .as_ref()
            .map(|b| b.duration)
            .ok_or_else(|| usage("a new beat needs --duration <seconds>"))?,
    };
    let old_proof = existing
        .as_ref()
        .map(|b| b.proof.clone())
        .unwrap_or_default();
    let kind = match get(argv, "--proof-kind") {
        Some(k) => parse_kind(k)?,
        None => old_proof.kind,
    };
    let proof = Proof {
        kind,
        what: get(argv, "--proof")
            .map(str::to_string)
            .unwrap_or(old_proof.what),
        reference: get(argv, "--ref")
            .map(str::to_string)
            .or(old_proof.reference),
    };
    let beat = Beat {
        id: id.clone(),
        role,
        claim: get(argv, "--claim")
            .map(str::to_string)
            .or_else(|| existing.as_ref().map(|b| b.claim.clone()))
            .unwrap_or_default(),
        proof,
        start,
        duration,
        comp: get(argv, "--comp")
            .map(str::to_string)
            .or_else(|| existing.as_ref().and_then(|b| b.comp.clone())),
        metaphor: get(argv, "--metaphor")
            .map(str::to_string)
            .or_else(|| existing.as_ref().and_then(|b| b.metaphor.clone())),
        note: get(argv, "--note")
            .map(str::to_string)
            .or_else(|| existing.as_ref().and_then(|b| b.note.clone())),
    };
    let mut op = json!({
        "op": "set-beat",
        "beat": beat,
        "reason": format!("story: set beat {id}"),
    });
    if existing.is_none() {
        if let Some(i) = get(argv, "--index") {
            let index: usize = i
                .parse()
                .map_err(|_| usage("--index takes a position, e.g. --index 0"))?;
            op["index"] = json!(index);
        }
    }
    emit(argv, op, usage_line)
}

fn find<'a>(doc: &'a Doc, id: &str) -> Option<&'a Beat> {
    doc.story.as_ref()?.beats.iter().find(|b| b.id == id)
}

fn require_beat(doc: &Doc, id: &str) -> Result<(), Value> {
    if find(doc, id).is_some() {
        return Ok(());
    }
    Err(json!({
        "ok": false,
        "error": {
            "code": "not-found",
            "message": format!("no beat `{id}`"),
            "hint": "list beats with kin story show",
            "fix_op": null,
        }
    }))
}

fn remove(argv: &[String], pos: &[String]) -> R {
    let Some(id) = pos.get(2) else {
        return Err(usage("kin story remove <id> [-o ops.json]"));
    };
    let project = Project::open(argv)?;
    let doc = project.load()?;
    check_expect_version(argv, &doc)?;
    require_beat(&doc, id)?;
    let op = json!({ "op": "remove-beat", "id": id, "reason": format!("story: remove beat {id}") });
    emit(argv, op, "kin story remove <id> [-o ops.json]")
}

fn move_beat(argv: &[String], pos: &[String]) -> R {
    let usage_line = "kin story move <id> --to <position> [-o ops.json]";
    let (Some(id), Some(to)) = (pos.get(2), get(argv, "--to")) else {
        return Err(usage(usage_line));
    };
    let to: usize = to
        .parse()
        .map_err(|_| usage("--to takes a position, e.g. --to 0"))?;
    let project = Project::open(argv)?;
    let doc = project.load()?;
    check_expect_version(argv, &doc)?;
    require_beat(&doc, id)?;
    let len = doc.story.as_ref().map_or(0, |s| s.beats.len());
    if to >= len {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "out-of-range",
                "message": format!("cannot move to {to}: the story has {len} beats"),
                "hint": "the target is a position from 0 to beats minus one",
                "fix_op": null,
            }
        }));
    }
    let op = json!({ "op": "move-beat", "id": id, "to": to, "reason": format!("story: move beat {id} to {to}") });
    emit(argv, op, usage_line)
}

/// `kin animatic --comp main -o sheet.png [--scale 0.25]`: one frame per beat, tiled in order.
pub fn animatic(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let doc = project.load()?;
    let comp = get(argv, "--comp").unwrap_or("main").to_string();
    let scale = flag_f64(argv, "--scale")?.unwrap_or(0.25);
    if !(scale > 0.0 && scale <= 1.0) {
        return Err(usage("--scale is between 0 and 1, e.g. --scale 0.25"));
    }
    let out = get(argv, "-o").unwrap_or("animatic.png").to_string();
    let Some(story) = doc.story.as_ref().filter(|s| !s.beats.is_empty()) else {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "no-story",
                "message": "the document has no beats",
                "hint": "add beats with kin story set before making an animatic",
                "fix_op": null,
            }
        }));
    };
    let c = doc.comp(&comp).map_err(|e| super::doc_err(&e))?;
    let frames_total = doc.frame_count(&comp).map_err(|e| super::doc_err(&e))?;
    let tier = Tier::from_args(argv)?;
    let (tw, th) = kinema_raster::canvas_size(&doc, &comp, scale)
        .map_err(|e| json!({ "ok": false, "error": e.to_json() }))?;

    // Work out each beat's frame and whether the comp has anything on screen at that moment.
    let mut tiles: Vec<Vec<u8>> = Vec::with_capacity(story.beats.len());
    let mut rows = Vec::with_capacity(story.beats.len());
    let mut placeholders = 0usize;
    for (i, b) in story.beats.iter().enumerate() {
        let mid = b.start + b.duration / 2.0;
        let frame = doc
            .fps
            .ticks_to_frame(kinema_time::seconds_to_ticks(mid))
            .min(frames_total.saturating_sub(1));
        let active = c
            .layers
            .iter()
            .any(|l| l.start <= mid && mid < l.start + l.duration);
        let placeholder = !active;
        if placeholder {
            placeholders += 1;
            tiles.push(slate(tw, th));
        } else {
            let rendered = tier.frame(&doc, &comp, frame, scale)?;
            if rendered.width != tw || rendered.height != th {
                return Err(
                    json!({ "ok": false, "error": { "code": "size-mismatch", "message": "a rendered frame is not the comp's size", "hint": "check the comp size", "fix_op": null } }),
                );
            }
            tiles.push(rendered.pixels);
        }
        rows.push(json!({
            "index": i,
            "id": b.id,
            "role": b.role,
            "claim": b.claim,
            "proof": { "kind": b.proof.kind, "what": b.proof.what, "ref": b.proof.reference },
            "start": b.start,
            "duration": b.duration,
            "frame": frame,
            "time": doc.frame_time(frame),
            "placeholder": placeholder,
        }));
    }

    // Contact sheet: left to right, wrapping after four tiles, on a dark gutter.
    let gutter = 4u32;
    let cols = (tiles.len() as u32).clamp(1, 4);
    let rows_n = (tiles.len() as u32).div_ceil(cols);
    let (sw, sh) = (
        cols * tw + (cols - 1) * gutter,
        rows_n * th + (rows_n - 1) * gutter,
    );
    let mut sheet: Vec<u8> = [16u8, 16, 16, 255].repeat((sw * sh) as usize);
    for (n, tile) in tiles.iter().enumerate() {
        let (col, row) = (n as u32 % cols, n as u32 / cols);
        let (x0, y0) = (col * (tw + gutter), row * (th + gutter));
        for y in 0..th {
            let src = (y * tw * 4) as usize;
            let dst = (((y0 + y) * sw + x0) * 4) as usize;
            let len = (tw * 4) as usize;
            sheet[dst..dst + len].copy_from_slice(&tile[src..src + len]);
        }
    }
    let png = encode_png(&sheet, sw, sh).map_err(|m| json!({ "ok": false, "error": { "code": "png", "message": m, "hint": "the sheet could not be encoded", "fix_op": null } }))?;
    let path = PathBuf::from(&out);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
        }
    }
    fs::write(&path, &png).map_err(|e| io_err(&path, &e))?;

    // Totals: runtime, the share of beat time per proof kind, and the count per role.
    let total: f64 = story
        .beats
        .iter()
        .map(|b| b.duration.max(0.0))
        .fold(0.0, |a, x| a + x);
    let kinds = [
        ProofKind::Artifact,
        ProofKind::CauseEffect,
        ProofKind::Number,
        ProofKind::Comparison,
        ProofKind::None,
    ];
    let mut shares = serde_json::Map::new();
    for k in kinds {
        let secs: f64 = story
            .beats
            .iter()
            .filter(|b| b.proof.kind == k)
            .map(|b| b.duration.max(0.0))
            .fold(0.0, |a, x| a + x);
        let share = if total > 0.0 { secs / total } else { 0.0 };
        let key = serde_json::to_value(k).unwrap_or(Value::Null);
        shares.insert(
            key.as_str().unwrap_or("").to_string(),
            json!((share * 1000.0).round() / 1000.0),
        );
    }
    let mut roles = serde_json::Map::new();
    for r in [
        Role::Hook,
        Role::Problem,
        Role::Action,
        Role::Proof,
        Role::Cta,
    ] {
        let n = story.beats.iter().filter(|b| b.role == r).count();
        let key = serde_json::to_value(r).unwrap_or(Value::Null);
        roles.insert(key.as_str().unwrap_or("").to_string(), json!(n));
    }
    let real_share: f64 = shares
        .iter()
        .filter(|(k, _)| matches!(k.as_str(), "artifact" | "cause-effect" | "number"))
        .map(|(_, v)| v.as_f64().unwrap_or(0.0))
        .fold(0.0, |a, x| a + x);
    Ok(json!({
        "ok": true,
        "comp": comp,
        "out": out,
        "size": [sw, sh],
        "tile": [tw, th],
        "scale": scale,
        "columns": cols,
        "beats": rows,
        "runtime": story.runtime(),
        "totals": {
            "beats": story.beats.len(),
            "beat_seconds": total,
            "share_by_proof": shares,
            "real_share": (real_share * 1000.0).round() / 1000.0,
            "roles": roles,
            "placeholders": placeholders,
        },
        "sha256": crate::deps::hash_bytes(&png),
        "next": "view the PNG to sign off the beats; placeholder tiles have no comp content yet",
    }))
}

/// A flat mid-grey tile for a beat whose comp has nothing on screen yet.
fn slate(w: u32, h: u32) -> Vec<u8> {
    [128u8, 128, 128, 255].repeat((w * h) as usize)
}

fn encode_png(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    let mut enc = png::Encoder::new(&mut buf, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    drop(writer);
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_and_a_proof_kind_parse_or_are_refused() {
        assert_eq!(parse_role("cta").unwrap(), Role::Cta);
        assert!(parse_role("outro").is_err());
        assert_eq!(parse_kind("cause-effect").unwrap(), ProofKind::CauseEffect);
        assert!(parse_kind("vibes").is_err());
    }

    #[test]
    fn a_slate_is_flat_mid_grey_and_opaque() {
        let s = slate(2, 1);
        assert_eq!(s, vec![128, 128, 128, 255, 128, 128, 128, 255]);
    }

    fn argv(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }

    /// set writes an op file, apply journals it, show lists it, move reorders it and remove
    /// takes it out: the story verbs are the same ops a hand edit would produce.
    #[test]
    fn beats_go_in_and_out_through_ops_and_apply() {
        let dir = std::env::temp_dir().join(format!("kinema-story-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("doc.json"),
            serde_json::to_string(&Doc::starter()).unwrap(),
        )
        .unwrap();
        let project = dir.to_string_lossy().to_string();
        let ops = dir.join("ops.json").to_string_lossy().to_string();
        let apply = |ops: &str| {
            crate::dispatch(&argv(&["apply", "--project", &project, "--ops", ops])).unwrap()
        };
        for (id, start) in [("hook-1", "0"), ("proof-1", "3"), ("cta-1", "6")] {
            let role = match id {
                "hook-1" => "hook",
                "proof-1" => "proof",
                _ => "cta",
            };
            crate::dispatch(&argv(&[
                "story",
                "set",
                id,
                "--role",
                role,
                "--claim",
                "One specific thing.",
                "--proof-kind",
                "artifact",
                "--proof",
                "the rendered frame",
                "--start",
                start,
                "--duration",
                "3",
                "--project",
                &project,
                "-o",
                &ops,
            ]))
            .unwrap();
            apply(&ops);
        }
        let shown = crate::dispatch(&argv(&["story", "show", "--project", &project])).unwrap();
        assert_eq!(shown["count"], 3);
        let ids = |v: &Value| -> Vec<String> {
            v["beats"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b["id"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(ids(&shown), ["hook-1", "proof-1", "cta-1"]);

        crate::dispatch(&argv(&[
            "story",
            "move",
            "cta-1",
            "--to",
            "1",
            "--project",
            &project,
            "-o",
            &ops,
        ]))
        .unwrap();
        apply(&ops);
        let moved = crate::dispatch(&argv(&["story", "show", "--project", &project])).unwrap();
        assert_eq!(ids(&moved), ["hook-1", "cta-1", "proof-1"]);

        crate::dispatch(&argv(&[
            "story",
            "remove",
            "cta-1",
            "--project",
            &project,
            "-o",
            &ops,
        ]))
        .unwrap();
        apply(&ops);
        let removed = crate::dispatch(&argv(&["story", "show", "--project", &project])).unwrap();
        assert_eq!(ids(&removed), ["hook-1", "proof-1"]);

        // A missing beat is refused before any op is written.
        assert!(
            crate::dispatch(&argv(&["story", "remove", "ghost", "--project", &project])).is_err()
        );
        // A bad role is refused with the list of roles.
        let bad = crate::dispatch(&argv(&[
            "story",
            "set",
            "x",
            "--role",
            "outro",
            "--start",
            "0",
            "--duration",
            "1",
            "--project",
            &project,
        ]));
        assert!(bad.unwrap_err().to_string().contains("hook"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_png_round_trips_its_size() {
        let px = slate(3, 2);
        let bytes = encode_png(&px, 3, 2).unwrap();
        let decoder = png::Decoder::new(bytes.as_slice());
        let reader = decoder.read_info().unwrap();
        assert_eq!((reader.info().width, reader.info().height), (3, 2));
    }
}
