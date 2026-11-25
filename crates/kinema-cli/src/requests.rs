//! `kin requests`: the pin, as a file.
//!
//! A person points at a frame or a range and writes a note. An agent answers with ops, written
//! against the version it made them against. Nothing changes until the ops are accepted with
//! that same version still current, so a fix that has been overtaken is refused rather than
//! applied on top of someone else's change. Requests live in `.kinema/requests/*.json`; the
//! document remains the only thing that decides what the film is.

use super::{
    actor, deps, doc_err, get, get_all, has, io_err, now, positionals, usage, Project, R,
};
use kinema_doc::Op;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// The request file's schema tag.
pub const SCHEMA: &str = "kinema.request/1";

fn root(project: &Project) -> PathBuf {
    project.dir.join(".kinema").join("requests")
}

fn refusal(code: &str, message: String, hint: &str) -> Value {
    json!({
        "ok": false,
        "error": {
            "code": code,
            "message": message,
            "hint": hint,
            "fix_op": null,
            "doc": "docs/PLAN.md#contract"
        }
    })
}

fn load(path: &Path) -> Result<Value, Value> {
    let text = fs::read_to_string(path).map_err(|e| io_err(path, &e))?;
    serde_json::from_str(&text).map_err(|e| {
        refusal(
            "invalid-json",
            format!("`{}` is not JSON: {e}", path.display()),
            "requests are written by `kin requests new`",
        )
    })
}

fn store(path: &Path, v: &Value) -> Result<(), Value> {
    let text = serde_json::to_string_pretty(v)
        .map_err(|_| usage("the request could not be serialised"))?;
    fs::write(path, text).map_err(|e| io_err(path, &e))
}

/// Request ids are file stems, so anything that could climb out of the directory is refused
/// before it reaches the filesystem.
fn checked_id(raw: &str) -> Result<&str, Value> {
    let ok = !raw.is_empty()
        && raw.len() <= 64
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(raw)
    } else {
        Err(refusal(
            "bad-id",
            format!("`{raw}` is not a request id"),
            "ids look like rq-0001",
        ))
    }
}

fn ids(project: &Project) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(root(project))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.strip_suffix(".json").map(str::to_string)
        })
        .collect();
    out.sort();
    out
}

fn find(project: &Project, id: &str) -> Result<(PathBuf, Value), Value> {
    let id = checked_id(id)?;
    let path = root(project).join(format!("{id}.json"));
    if !path.is_file() {
        let known = ids(project);
        let hint = if known.is_empty() {
            "no requests yet; `kin requests new --note \"...\" --project <dir>` writes one"
                .to_string()
        } else {
            format!("known requests: {}", known.join(", "))
        };
        return Err(refusal(
            "unknown-request",
            format!("no request `{id}`"),
            &hint,
        ));
    }
    let v = load(&path)?;
    Ok((path, v))
}

fn status_of(v: &Value) -> &str {
    v["status"].as_str().unwrap_or("open")
}

fn set_status(v: &mut Value, status: &str) {
    v["status"] = json!(status);
}

fn parse_u32(argv: &[String], flag: &str) -> Result<Option<u32>, Value> {
    get(argv, flag)
        .map(|s| {
            s.parse::<u32>()
                .map_err(|_| usage("--frame expects an integer"))
        })
        .transpose()
}

fn parse_f64(argv: &[String], flag: &str) -> Result<Option<f64>, Value> {
    get(argv, flag)
        .map(|s| {
            s.parse::<f64>()
                .map_err(|_| usage("--from and --to expect seconds, e.g. 2.5"))
        })
        .transpose()
}

/// A box on the frame, `x,y,w,h` in comp pixels.
fn parse_box(raw: &str) -> Result<Value, Value> {
    let parts: Vec<&str> = raw.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        return Err(usage("--box expects x,y,w,h in comp pixels"));
    }
    let mut n = [0.0f64; 4];
    for (i, p) in parts.iter().enumerate() {
        n[i] = p
            .parse::<f64>()
            .map_err(|_| usage("--box expects four numbers: x,y,w,h"))?;
    }
    Ok(json!({ "x": n[0], "y": n[1], "w": n[2], "h": n[3] }))
}

/// Who is acting: `--by`, or the environment's actor when it is not given.
fn by(argv: &[String]) -> String {
    get(argv, "--by").map(str::to_string).unwrap_or_else(actor)
}

fn one(pos: &[String]) -> Result<String, Value> {
    match pos.get(2) {
        Some(id) => Ok(checked_id(id)?.to_string()),
        None => Err(usage("kin requests <verb> <id> --project <dir>")),
    }
}

/// Write a request. It is a note about the film, not a change to it.
fn new(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let doc = project.load()?;
    let comp = get(argv, "--comp").unwrap_or("main").to_string();
    doc.comp(&comp).map_err(|e| doc_err(&e))?;
    let note = get(argv, "--note")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            usage("kin requests new --note \"<what is wrong>\" [--comp c] [--frame n] [--from s --to s] [--layer id] [--box x,y,w,h] [--crop png] [--check CODE] --project <dir>")
        })?;
    let frame = parse_u32(argv, "--frame")?;
    let from = parse_f64(argv, "--from")?;
    let to = parse_f64(argv, "--to")?;
    let range = match (from, to) {
        (Some(from), Some(to)) if to > from => Some(json!({ "from": from, "to": to })),
        (Some(_), Some(_)) => return Err(usage("--to must be later than --from")),
        (None, None) => None,
        _ => return Err(usage("a range needs both --from and --to")),
    };
    let boxx = get(argv, "--box").map(parse_box).transpose()?;
    let layers: Vec<String> = get_all(argv, "--layer")
        .iter()
        .map(|s| s.to_string())
        .collect();
    let checks: Vec<String> = get_all(argv, "--check")
        .iter()
        .map(|s| s.to_string())
        .collect();

    let next = ids(&project)
        .iter()
        .filter_map(|f| f.strip_prefix("rq-"))
        .filter_map(|f| f.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
        + 1;
    let id = format!("rq-{next:04}");
    let request = json!({
        "schema": SCHEMA,
        "id": id,
        "status": "open",
        "created": { "at": now(), "by": actor() },
        "comp": comp,
        "frame": frame,
        "range": range,
        "layers": layers,
        "box": boxx,
        "crop": get(argv, "--crop"),
        "note": note,
        "checks": checks,
        "claim": Value::Null,
        "proposal": Value::Null,
        "resolution": Value::Null,
    });
    let dir = root(&project);
    fs::create_dir_all(&dir).map_err(|e| io_err(&dir, &e))?;
    let path = dir.join(format!("{id}.json"));
    store(&path, &request)?;
    Ok(json!({
        "ok": true,
        "id": id,
        "request": path.display().to_string(),
        "status": "open",
        "next": "an agent answers with `kin requests propose <id> --ops fix.json`",
    }))
}

fn list(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let want = get(argv, "--status");
    let mut out = Vec::new();
    for id in ids(&project) {
        let path = root(&project).join(format!("{id}.json"));
        let Ok(v) = load(&path) else { continue };
        if let Some(want) = want {
            if status_of(&v) != want {
                continue;
            }
        }
        out.push(json!({
            "id": v["id"],
            "status": v["status"],
            "comp": v["comp"],
            "frame": v["frame"],
            "range": v["range"],
            "layers": v["layers"],
            "box": v["box"],
            "crop": v["crop"],
            "note": v["note"],
            "created": v["created"],
            "proposed": v["proposal"]["ops"].as_array().map(|a| a.len()),
        }));
    }
    let open = out.iter().filter(|v| v["status"] == "open").count();
    let proposed = out.iter().filter(|v| v["status"] == "proposed").count();
    Ok(json!({
        "ok": true,
        "count": out.len(),
        "open": open,
        "proposed": proposed,
        "requests": out,
    }))
}

fn show(argv: &[String], pos: &[String]) -> R {
    let project = Project::open(argv)?;
    let id = one(pos)?;
    let (path, v) = find(&project, &id)?;
    Ok(json!({
        "ok": true,
        "request": path.display().to_string(),
        "body": v,
    }))
}

fn claim(argv: &[String], pos: &[String]) -> R {
    let project = Project::open(argv)?;
    let id = one(pos)?;
    let (path, mut v) = find(&project, &id)?;
    match status_of(&v) {
        "open" | "claimed" => {}
        "proposed" => {
            return Err(refusal(
                "wrong-state",
                format!("`{id}` already has a proposed fix waiting; resolve or reject it"),
                "kin requests resolve <id> --accept|--reject --reason \"...\"",
            ))
        }
        other => {
            return Err(refusal(
                "wrong-state",
                format!("`{id}` is {other}; a closed request is not claimed again"),
                "kin requests new --note \"...\" makes a new one",
            ))
        }
    }
    set_status(&mut v, "claimed");
    v["claim"] = json!({ "by": by(argv), "at": now() });
    store(&path, &v)?;
    Ok(json!({ "ok": true, "id": id, "status": "claimed", "claim": v["claim"] }))
}

/// Attach ops to a request, dry-run against the current document, recording the version they
/// were written against. Nothing is saved to the film.
fn propose(argv: &[String], pos: &[String]) -> R {
    let project = Project::open(argv)?;
    let id = one(pos)?;
    let (path, mut v) = find(&project, &id)?;
    match status_of(&v) {
        "open" | "claimed" | "proposed" => {}
        other => {
            return Err(refusal(
                "wrong-state",
                format!("`{id}` is {other}; only a live request takes a proposal"),
                "kin requests new --note \"...\" makes a new one",
            ))
        }
    }
    let ops_path = get(argv, "--ops").ok_or_else(|| {
        usage("kin requests propose <id> --ops <file|-> [--note \"...\"] --project <dir>")
    })?;
    let src = if ops_path == "-" {
        let mut buf = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut buf)
            .map_err(|e| io_err(Path::new("-"), &e))?;
        buf
    } else {
        fs::read_to_string(ops_path).map_err(|e| io_err(Path::new(ops_path), &e))?
    };
    let parsed: Value = serde_json::from_str(&src).map_err(|e| {
        refusal(
            "invalid-json",
            format!("the ops are not JSON: {e}"),
            "ops are a JSON array, or one op object",
        )
    })?;
    let ops: Vec<Op> = match &parsed {
        Value::Array(_) => serde_json::from_value(parsed.clone()).map_err(|e| {
            refusal(
                "bad-op",
                format!("an op does not fit the schema: {e}"),
                "kin schema shows the shape a layer takes",
            )
        })?,
        Value::Object(_) => vec![serde_json::from_value(parsed.clone()).map_err(|e| {
            refusal(
                "bad-op",
                format!("the op does not fit the schema: {e}"),
                "kin schema shows the shape a layer takes",
            )
        })?],
        _ => return Err(usage("ops must be an array or a single op object")),
    };
    if ops.is_empty() {
        return Err(usage("a proposal needs at least one op"));
    }

    // Dry run on a copy: a fix that cannot apply to the film as it stands is refused here.
    let doc = project.load()?;
    let mut preview = doc.clone();
    let mut inverses = Vec::new();
    for op in &ops {
        let res = preview.apply(op).map_err(|e| doc_err(&e))?;
        inverses.push(res.inverse);
    }
    let problems = preview.validate();

    set_status(&mut v, "proposed");
    v["proposal"] = json!({
        "ops": ops,
        "inverses": inverses,
        "base_version": doc.version,
        "doc_before": deps::hash_doc(&doc),
        "by": by(argv),
        "at": now(),
        "note": get(argv, "--note"),
        "doc_hash_after": deps::hash_doc(&preview),
    });
    store(&path, &v)?;
    Ok(json!({
        "ok": problems.is_empty(),
        "id": id,
        "status": "proposed",
        "base_version": doc.version,
        "ops": ops.len(),
        "doc_hash_after": deps::hash_doc(&preview),
        "problems": problems,
        "next": "look at it, then `kin requests resolve <id> --accept` or --reject --reason \"...\"",
    }))
}

/// Accept applies the proposal with compare-and-set; reject keeps the reason. Both are final.
fn resolve(argv: &[String], pos: &[String]) -> R {
    let project = Project::open(argv)?;
    let id = one(pos)?;
    let (path, mut v) = find(&project, &id)?;
    let accept = has(argv, "--accept");
    let reject = has(argv, "--reject");
    if accept == reject {
        return Err(usage(
            "kin requests resolve <id> --accept | --reject --reason \"...\" --project <dir>",
        ));
    }
    let reason = get(argv, "--reason").unwrap_or("").trim().to_string();
    let doc = project.load()?;

    if reject {
        if status_of(&v) == "applied" {
            return Err(refusal(
                "wrong-state",
                format!("`{id}` is already applied; rejecting it would lie about the film"),
                "undo it with `kin undo --steps <n>` if the change was wrong",
            ));
        }
        if reason.is_empty() {
            return Err(usage(
                "--reject needs --reason \"<why this does not solve it>\"",
            ));
        }
        set_status(&mut v, "rejected");
        v["resolution"] = json!({
            "status": "rejected",
            "by": by(argv),
            "at": now(),
            "reason": reason,
            "version": doc.version,
        });
        store(&path, &v)?;
        return Ok(json!({
            "ok": true,
            "id": id,
            "status": "rejected",
            "reason": reason,
            "note": "the reason is kept with the request, so the next fix knows what was wrong",
        }));
    }

    if status_of(&v) != "proposed" {
        return Err(refusal(
            "wrong-state",
            format!("`{id}` is {}; only a proposed fix can be accepted", status_of(&v)),
            "an agent proposes with `kin requests propose <id> --ops fix.json`",
        ));
    }
    let base = v["proposal"]["base_version"].as_u64().unwrap_or(0);
    if base != doc.version {
        return Err(refusal(
            "stale",
            format!(
                "`{id}` was written against version {base} and the film is now at version {}",
                doc.version
            ),
            "re-propose the fix against the current version; nothing was changed",
        ));
    }
    let ops: Vec<Op> = serde_json::from_value(v["proposal"]["ops"].clone()).map_err(|e| {
        refusal(
            "bad-op",
            format!("the stored ops no longer parse: {e}"),
            "re-propose the fix",
        )
    })?;

    // Compare-and-set on the document version, then the same op path `kin apply` uses, so the
    // journal carries an inverse for every step.
    let mut next = doc.clone();
    let before = deps::hash_doc(&doc);
    let mut applied = Vec::new();
    for op in &ops {
        let res = next.apply(op).map_err(|e| doc_err(&e))?;
        project.append_journal(&json!({
            "seq": next.version,
            "at": now(),
            "actor": by(argv),
            "op": op,
            "reason": format!("request {id}"),
            "inverse": res.inverse,
            "doc_before": before,
            "doc_after": deps::hash_doc(&next),
        }))?;
        applied.push(json!({ "op": res.op, "version": res.version, "inverse": res.inverse }));
    }
    project.save(&next)?;
    set_status(&mut v, "applied");
    v["resolution"] = json!({
        "status": "applied",
        "by": by(argv),
        "at": now(),
        "reason": reason,
        "version": next.version,
    });
    store(&path, &v)?;
    Ok(json!({
        "ok": true,
        "id": id,
        "status": "applied",
        "version": next.version,
        "doc_hash": deps::hash_doc(&next),
        "applied": applied,
        "undo": "kin undo --project <dir>",
    }))
}

/// `kin requests list|show|claim|propose|resolve`.
pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    match pos.get(1).map(String::as_str).unwrap_or("list") {
        "new" => new(argv),
        "list" => list(argv),
        "show" => show(argv, &pos),
        "claim" => claim(argv, &pos),
        "propose" => propose(argv, &pos),
        "resolve" => resolve(argv, &pos),
        other => Err(usage(
            "kin requests list|show|claim|propose|resolve|new [<id>] --project <dir>",
        ))
        .or_else(|_| {
            if other.is_empty() {
                list(argv)
            } else {
                Err(refusal(
                    "unknown-verb",
                    format!("no request verb `{other}`"),
                    "list, show, claim, propose, resolve, new",
                ))
            }
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_doc::Doc;

    fn project(name: &str) -> (PathBuf, String) {
        let dir = std::env::temp_dir().join(format!("kin-requests-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        let p = Project::at(dir.clone());
        p.save(&Doc::starter()).expect("starter saves");
        let path = dir.display().to_string();
        (dir, path)
    }

    fn argv(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }

    fn note(dir: &Path, text: &str) -> Vec<String> {
        argv(&[
            "requests",
            "new",
            "--note",
            text,
            "--project",
            &dir.display().to_string(),
        ])
    }

    fn ops_file(dir: &Path, name: &str, ops: Value) -> String {
        let path = dir.join(name);
        fs::write(&path, ops.to_string()).expect("ops file");
        path.display().to_string()
    }

    #[test]
    fn a_note_becomes_an_open_request_with_its_context() {
        let (dir, root) = project("new");
        let out = cmd(&argv(&[
            "requests",
            "new",
            "--note",
            "this headline looks AI",
            "--frame",
            "48",
            "--layer",
            "title",
            "--box",
            "10,20,300,80",
            "--check",
            "READ",
            "--project",
            &root,
        ]))
        .expect("a request is written");
        assert_eq!(out["id"], "rq-0001");
        assert_eq!(out["status"], "open");
        let stored: Value = serde_json::from_str(
            &fs::read_to_string(dir.join(".kinema/requests/rq-0001.json")).expect("file"),
        )
        .expect("json");
        assert_eq!(stored["frame"], 48);
        assert_eq!(stored["layers"], json!(["title"]));
        assert_eq!(stored["box"]["w"], 300.0);
        assert_eq!(stored["checks"], json!(["READ"]));
        assert_eq!(stored["note"], "this headline looks AI");
    }

    #[test]
    fn claim_is_idempotent_and_a_closed_request_is_not_reclaimed() {
        let (dir, root) = project("claim");
        let made = cmd(&note(&dir, "fix the type")).expect("new");
        let id = made["id"].as_str().expect("id");
        let claimed = cmd(&argv(&["requests", "claim", id, "--by", "user", "--project", &root]))
            .expect("claim");
        assert_eq!(claimed["status"], "claimed");
        assert_eq!(claimed["claim"]["by"], "user");
        // Claiming again is fine: the same person may come back to it.
        cmd(&argv(&["requests", "claim", id, "--project", &root])).expect("re-claim");
    }

    #[test]
    fn a_proposal_is_a_dry_run_against_the_current_version() {
        let (dir, root) = project("propose");
        let made = cmd(&note(&dir, "move the title")).expect("new");
        let id = made["id"].as_str().expect("id");
        let ops = ops_file(
            &dir,
            "fix.json",
            json!([{ "op": "set-comp", "comp": "main", "duration": 7.0, "reason": "quieter" }]),
        );
        let out = cmd(&argv(&[
            "requests", "propose", id, "--ops", &ops, "--project", &root,
        ]))
        .expect("proposal");
        assert_eq!(out["status"], "proposed");
        assert_eq!(out["ops"], 1);
        // The film did not move: a proposal is not an edit.
        let doc = Project::at(dir.clone()).load().expect("doc");
        assert_eq!(out["base_version"], doc.version);
    }

    #[test]
    fn accepting_applies_the_ops_and_rejecting_keeps_the_reason() {
        let (dir, root) = project("resolve");
        let made = cmd(&note(&dir, "move the title")).expect("new");
        let id = made["id"].as_str().expect("id");
        let ops = ops_file(
            &dir,
            "fix.json",
            json!([{ "op": "set-comp", "comp": "main", "duration": 7.0, "reason": "quieter" }]),
        );
        cmd(&argv(&[
            "requests", "propose", id, "--ops", &ops, "--project", &root,
        ]))
        .expect("proposal");
        let before = Project::at(dir.clone()).load().expect("doc").version;
        let applied = cmd(&argv(&[
            "requests", "resolve", id, "--accept", "--project", &root,
        ]))
        .expect("accept");
        assert_eq!(applied["status"], "applied");
        let doc = Project::at(dir.clone()).load().expect("doc");
        assert_eq!(doc.version, before + 1, "one op, one version");
        assert_eq!(doc.comp("main").expect("main").duration, 7.0);

        // A second request, rejected, keeps the reason and changes nothing.
        let made = cmd(&note(&dir, "another note")).expect("new");
        let second = made["id"].as_str().expect("id");
        let before = Project::at(dir.clone()).load().expect("doc").version;
        let rejected = cmd(&argv(&[
            "requests",
            "resolve",
            second,
            "--reject",
            "--reason",
            "it is a choice, not a mistake",
            "--project",
            &root,
        ]))
        .expect("reject");
        assert_eq!(rejected["status"], "rejected");
        assert_eq!(
            Project::at(dir.clone()).load().expect("doc").version,
            before
        );
        let stored = cmd(&argv(&["requests", "show", second, "--project", &root])).expect("show");
        assert_eq!(
            stored["body"]["resolution"]["reason"],
            "it is a choice, not a mistake"
        );
    }

    #[test]
    fn a_stale_proposal_is_refused_and_changes_nothing() {
        let (dir, root) = project("stale");
        let made = cmd(&note(&dir, "move the title")).expect("new");
        let id = made["id"].as_str().expect("id");
        let ops = ops_file(
            &dir,
            "fix.json",
            json!([{ "op": "set-comp", "comp": "main", "duration": 7.0, "reason": "quieter" }]),
        );
        cmd(&argv(&[
            "requests", "propose", id, "--ops", &ops, "--project", &root,
        ]))
        .expect("proposal");
        // Someone else moves the film before the fix is accepted.
        let later = ops_file(
            &dir,
            "later.json",
            json!([{ "op": "set-comp", "comp": "main", "duration": 9.0, "reason": "longer" }]),
        );
        crate::dispatch(&argv(&["apply", "--project", &root, "--ops", &later])).expect("apply");
        let version_now = Project::at(dir.clone()).load().expect("doc").version;

        let refused =
            cmd(&argv(&["requests", "resolve", id, "--accept", "--project", &root])).unwrap_err();
        assert_eq!(refused["error"]["code"], "stale", "{refused}");
        assert_eq!(
            Project::at(dir.clone()).load().expect("doc").version,
            version_now,
            "a refused accept must not touch the document"
        );
        let stored = cmd(&argv(&["requests", "show", id, "--project", &root])).expect("show");
        assert_eq!(stored["body"]["status"], "proposed");
    }

    #[test]
    fn a_reject_needs_a_reason_and_an_unknown_id_is_typed() {
        let (dir, root) = project("guards");
        let made = cmd(&note(&dir, "x")).expect("new");
        let id = made["id"].as_str().expect("id");
        let refused = cmd(&argv(&[
            "requests", "resolve", id, "--reject", "--project", &root,
        ]))
        .unwrap_err();
        assert_eq!(refused["ok"], false);
        let unknown = cmd(&argv(&["requests", "show", "rq-9999", "--project", &root])).unwrap_err();
        assert_eq!(unknown["error"]["code"], "unknown-request");
        // A path that tries to climb out of the requests directory is refused.
        let climb = cmd(&argv(&["requests", "show", "../doc", "--project", &root])).unwrap_err();
        assert_eq!(climb["error"]["code"], "bad-id");
    }

    #[test]
    fn an_unknown_verb_is_refused_rather_than_listed() {
        let (_dir, root) = project("verb");
        let bad = cmd(&argv(&["requests", "invent", "--project", &root])).unwrap_err();
        assert_eq!(bad["error"]["code"], "unknown-verb");
    }
}
