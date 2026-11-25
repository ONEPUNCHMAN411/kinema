//! `kin learn`: Kinema keeps what it learns (Workstream Q1 and Q4).
//!
//! The agents that drive Kinema cannot learn past their training. Kinema can: it writes what it
//! learns as **verified, versioned artefacts** that later agents load: skills, presets, style
//! profiles, effect recipes and rules. Nothing learned changes the film's skills until the owner
//! approves it, every item cites its evidence, and a rejected proposal is kept as a negative example
//! so it is not proposed again (the accept/reject loop of the skill-optimisation research).
//!
//! Library: `<project>/.kinema/learned/<id>.json` (scope project) and `~/.kinema/learned/<id>.json`
//! (scope user, with `--user`). Feedback logs: `.kinema/learned/ratings.jsonl` and `picks.jsonl`.
//!
//! Subcommands:
//! - `list [--type t] [--status s] [--user]`, `show <id>`
//! - `propose --type <skill|preset|style|recipe|rule> --id <id> --summary <s> --body-file <f>
//!   [--evidence a,b] [--source <url>] [--user]` adds a candidate (skills are vetted on the way in)
//! - `approve <id>` / `reject <id> --why <s>`: the owner's decision; an approved skill is written to
//!   `.kinema/skills/` (or `~/.kinema/skills/`) where `kin brief` and `kin skills` read it
//! - `export --out <f> [--ids a,b]`, `import <f>`: share learned packs (imports arrive as candidates)
//! - Q4: `rate --score 1-5 --why <s> [--frame n | --from a --to b]`, `pick --namespace <ns> --a <json>
//!   --b <json> --winner a|b`, `feedback [--min 3]` (turn recurring notes into candidate rules),
//!   `prefs --namespace <ns>` (fit a pairwise preference model to A/B picks)

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::{actor, get, has, io_err, now, usage, R};

pub const SCHEMA: &str = "kinema.learned/1";
pub const TYPES: &[&str] = &["skill", "preset", "style", "recipe", "rule"];

fn fail(code: &str, message: impl Into<String>, hint: &str) -> Value {
    json!({ "ok": false, "error": { "code": code, "message": message.into(), "hint": hint, "fix_op": null, "doc": "docs/UPGRADE-PLAN.md#workstream-q" } })
}

/// The `.kinema` folder for the scope: the project's, or the user's home one with `--user`.
fn root(argv: &[String]) -> PathBuf {
    if has(argv, "--user") {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        return home.join(".kinema");
    }
    let project = get(argv, "--project").map(PathBuf::from).unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    project.join(".kinema")
}

fn scope(argv: &[String]) -> &'static str {
    if has(argv, "--user") { "user" } else { "project" }
}

fn lib(root: &Path) -> PathBuf {
    root.join("learned")
}

pub fn cmd(argv: &[String]) -> R {
    let pos = super::positionals(argv);
    let sub = pos.get(1).map(String::as_str).unwrap_or("list");
    let arg = pos.get(2).cloned();
    let root = root(argv);
    match sub {
        "list" => list(&root, get(argv, "--type"), get(argv, "--status")),
        "show" => show(&root, &arg.ok_or_else(|| usage("kin learn show <id>"))?),
        "propose" => propose(&root, argv),
        "approve" => decide(&root, &arg.ok_or_else(|| usage("kin learn approve <id>"))?, true, None),
        "reject" => {
            let why = get(argv, "--why").ok_or_else(|| usage("kin learn reject <id> --why <reason>"))?;
            decide(&root, &arg.ok_or_else(|| usage("kin learn reject <id> --why <reason>"))?, false, Some(why))
        }
        "export" => export(&root, get(argv, "--out").ok_or_else(|| usage("kin learn export --out <file> [--ids a,b]"))?, get(argv, "--ids")),
        "import" => import(&root, &arg.ok_or_else(|| usage("kin learn import <file>"))?, scope(argv)),
        "rate" => rate(&root, argv),
        "pick" => pick(&root, argv),
        "feedback" => feedback(&root, argv),
        "prefs" => prefs(&root, get(argv, "--namespace")),
        other => Err(usage(&format!(
            "learn is list, show, propose, approve, reject, export, import, rate, pick, feedback or prefs, not `{other}`"
        ))),
    }
}

// ---------------------------------------------------------------------------------------------
// Library items

fn valid_item_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 80 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
        && !id.starts_with(['.', '-'])
}

fn item_path(root: &Path, id: &str) -> PathBuf {
    lib(root).join(format!("{id}.json"))
}

fn load_item(root: &Path, id: &str) -> Result<Value, Value> {
    let p = item_path(root, id);
    let bytes = fs::read(&p).map_err(|_| fail("learn-unknown", format!("nothing learned with id `{id}` in {}", lib(root).display()), "`kin learn list` shows the library"))?;
    serde_json::from_slice(&bytes).map_err(|e| fail("learn-corrupt", format!("{}: {e}", p.display()), "fix or remove the file"))
}

fn save_item(root: &Path, item: &Value) -> Result<PathBuf, Value> {
    let dir = lib(root);
    fs::create_dir_all(&dir).map_err(|e| io_err(&dir, &e))?;
    let p = item_path(root, item["id"].as_str().unwrap_or("item"));
    fs::write(&p, serde_json::to_vec_pretty(item).unwrap_or_default()).map_err(|e| io_err(&p, &e))?;
    Ok(p)
}

fn all_items(root: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(lib(root)) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("json") {
                if let Some(v) = fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
                    if v["schema"] == json!(SCHEMA) {
                        out.push(v);
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    out
}

fn history(item: &mut Value, action: &str, note: Option<&str>) {
    let entry = json!({ "at": now(), "actor": actor(), "action": action, "note": note });
    match item["history"].as_array_mut() {
        Some(h) => h.push(entry),
        None => item["history"] = json!([entry]),
    }
}

/// Vet a body by type. Skills must pass the same vet as `kin skills vet`; other types need an object.
fn vet_body(kind: &str, body: &Value) -> Vec<String> {
    match kind {
        "skill" => match kinema_taste::parse_pack(body.to_string().as_bytes()) {
            Ok(pack) => kinema_taste::vet(&pack),
            Err(e) => vec![e],
        },
        _ if !body.is_object() => vec![format!("a {kind} body must be a JSON object")],
        "style" => {
            let mut p = Vec::new();
            if !body.get("measures").is_some_and(Value::is_object) {
                p.push("a style needs `measures`: named numbers with tolerated ranges".into());
            }
            p
        }
        "recipe" => {
            let mut p = Vec::new();
            if !body.get("layers").is_some_and(Value::is_array) {
                p.push("a recipe needs `layers`: the building blocks it stacks".into());
            }
            p
        }
        _ => Vec::new(),
    }
}

fn list(root: &Path, kind: Option<&str>, status: Option<&str>) -> R {
    let rows: Vec<Value> = all_items(root)
        .into_iter()
        .filter(|v| kind.is_none_or(|k| v["type"] == json!(k)))
        .filter(|v| status.is_none_or(|s| v["status"] == json!(s)))
        .map(|v| json!({ "id": v["id"], "type": v["type"], "status": v["status"], "version": v["version"], "summary": v["summary"], "evidence": v["provenance"]["evidence"].as_array().map_or(0, Vec::len) }))
        .collect();
    Ok(json!({ "ok": true, "library": lib(root), "items": rows }))
}

fn show(root: &Path, id: &str) -> R {
    Ok(json!({ "ok": true, "item": load_item(root, id)? }))
}

fn propose(root: &Path, argv: &[String]) -> R {
    let kind = get(argv, "--type").ok_or_else(|| usage("--type is skill, preset, style, recipe or rule"))?;
    if !TYPES.contains(&kind) {
        return Err(usage(&format!("--type `{kind}` is not one of {}", TYPES.join(", "))));
    }
    let id = get(argv, "--id").ok_or_else(|| usage("--id <lower-case-id> is required"))?;
    if !valid_item_id(id) {
        return Err(usage(&format!("id `{id}` must be lower case letters, digits, dots and hyphens")));
    }
    let summary = get(argv, "--summary").ok_or_else(|| usage("--summary <one sentence> is required"))?;
    let body_file = get(argv, "--body-file").ok_or_else(|| usage("--body-file <json> is required"))?;
    let body: Value = serde_json::from_slice(&fs::read(body_file).map_err(|e| io_err(Path::new(body_file), &e))?)
        .map_err(|e| fail("learn-body", format!("{body_file}: not JSON: {e}"), "write the body as JSON"))?;
    let evidence: Vec<String> = get(argv, "--evidence").map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default();
    let sources: Vec<String> = super::get_all(argv, "--source").into_iter().map(String::from).collect();
    if evidence.is_empty() && sources.is_empty() {
        return Err(fail("learn-no-evidence", "a learned item must cite its evidence (--evidence ids) or sources (--source url)", "say what it was learned from"));
    }
    if let Ok(prev) = load_item(root, id) {
        if prev["status"] == json!("rejected") {
            return Err(fail("learn-rejected-before", format!("`{id}` was rejected: {}", prev["history"].as_array().and_then(|h| h.last()).map(|h| h["note"].clone()).unwrap_or(Value::Null)), "propose something different, or ask the owner"));
        }
    }
    let problems = vet_body(kind, &body);
    let mut item = json!({
        "schema": SCHEMA,
        "id": id,
        "type": kind,
        "version": "0.1.0",
        "status": if problems.is_empty() { "verified" } else { "candidate" },
        "scope": scope(argv),
        "summary": summary,
        "provenance": { "evidence": evidence, "sources": sources, "created_at": now(), "actor": actor() },
        "evaluation": { "problems": problems },
        "body": body,
    });
    history(&mut item, "proposed", None);
    let path = save_item(root, &item)?;
    Ok(json!({ "ok": true, "item": item["id"], "status": item["status"], "problems": item["evaluation"]["problems"], "path": path, "next": "the owner approves with `kin learn approve <id>` or rejects with `kin learn reject <id> --why ...`" }))
}

/// The owner's decision. Approving a skill (or a rule carrying one) writes it where briefs read skills.
fn decide(root: &Path, id: &str, approve: bool, why: Option<&str>) -> R {
    let mut item = load_item(root, id)?;
    if approve && item["status"] == json!("candidate") {
        return Err(fail("learn-not-verified", format!("`{id}` still has problems: {}", item["evaluation"]["problems"]), "fix them and propose it again"));
    }
    let mut installed = Value::Null;
    if approve {
        let skill = match item["type"].as_str() {
            Some("skill") => Some(item["body"].clone()),
            Some("rule") => item["body"].get("skill").cloned(),
            _ => None,
        };
        if let Some(skill) = skill {
            let problems = vet_body("skill", &skill);
            if !problems.is_empty() {
                return Err(fail("learn-skill-invalid", format!("the skill in `{id}` fails vet: {}", problems.join("; ")), "fix the skill and propose again"));
            }
            let dir = root.join("skills");
            fs::create_dir_all(&dir).map_err(|e| io_err(&dir, &e))?;
            let sid = skill["id"].as_str().unwrap_or(id).to_string();
            let p = dir.join(format!("{sid}.json"));
            fs::write(&p, serde_json::to_vec_pretty(&skill).unwrap_or_default()).map_err(|e| io_err(&p, &e))?;
            installed = json!(p);
        }
        item["status"] = json!("approved");
        history(&mut item, "approved", None);
    } else {
        item["status"] = json!("rejected");
        history(&mut item, "rejected", why);
    }
    save_item(root, &item)?;
    Ok(json!({ "ok": true, "id": id, "status": item["status"], "installed_skill": installed }))
}

fn export(root: &Path, out: &str, ids: Option<&str>) -> R {
    let want: Option<BTreeSet<&str>> = ids.map(|s| s.split(',').map(str::trim).collect());
    let items: Vec<Value> = all_items(root)
        .into_iter()
        .filter(|v| v["status"] != json!("rejected"))
        .filter(|v| want.as_ref().is_none_or(|w| w.contains(v["id"].as_str().unwrap_or(""))))
        .collect();
    let pack = json!({ "schema": "kinema.learned-pack/1", "exported_at": now(), "items": items });
    fs::write(out, serde_json::to_vec_pretty(&pack).unwrap_or_default()).map_err(|e| io_err(Path::new(out), &e))?;
    Ok(json!({ "ok": true, "out": out, "items": pack["items"].as_array().map_or(0, Vec::len) }))
}

fn import(root: &Path, file: &str, scope: &str) -> R {
    let pack: Value = serde_json::from_slice(&fs::read(file).map_err(|e| io_err(Path::new(file), &e))?)
        .map_err(|e| fail("learn-pack", format!("{file}: not JSON: {e}"), "export it with `kin learn export`"))?;
    let mut added = Vec::new();
    let mut skipped = Vec::new();
    for mut item in pack["items"].as_array().cloned().unwrap_or_default() {
        let id = item["id"].as_str().unwrap_or("").to_string();
        if !valid_item_id(&id) || item["schema"] != json!(SCHEMA) {
            skipped.push(json!({ "id": id, "why": "not a learned item" }));
            continue;
        }
        if load_item(root, &id).is_ok() {
            skipped.push(json!({ "id": id, "why": "already in this library" }));
            continue;
        }
        // Imported knowledge is someone else's: it starts as a candidate here and needs this owner's approval.
        let kind = item["type"].as_str().unwrap_or("").to_string();
        let problems = vet_body(&kind, &item["body"]);
        item["status"] = json!(if problems.is_empty() { "verified" } else { "candidate" });
        item["scope"] = json!(scope);
        item["evaluation"]["problems"] = json!(problems);
        history(&mut item, "imported", Some(file));
        save_item(root, &item)?;
        added.push(id);
    }
    Ok(json!({ "ok": true, "added": added, "skipped": skipped, "note": "imported items need the owner's approval here before they affect any film" }))
}

// ---------------------------------------------------------------------------------------------
// Q4: feedback

fn append_line(path: &Path, v: &Value) -> Result<(), Value> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
    }
    let mut f = fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| io_err(path, &e))?;
    writeln!(f, "{v}").map_err(|e| io_err(path, &e))
}

fn read_lines(path: &Path) -> Vec<Value> {
    fs::read_to_string(path).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn rate(root: &Path, argv: &[String]) -> R {
    let score: u8 = get(argv, "--score").and_then(|s| s.parse().ok()).filter(|s| (1..=5).contains(s)).ok_or_else(|| usage("--score must be 1 to 5"))?;
    let why = get(argv, "--why").ok_or_else(|| usage("--why <what you saw or heard> is required"))?;
    let entry = json!({
        "at": now(),
        "actor": actor(),
        "score": score,
        "why": why,
        "frame": get(argv, "--frame").and_then(|s| s.parse::<u64>().ok()),
        "from": get(argv, "--from").and_then(|s| s.parse::<f64>().ok()),
        "to": get(argv, "--to").and_then(|s| s.parse::<f64>().ok()),
    });
    append_line(&lib(root).join("ratings.jsonl"), &entry)?;
    Ok(json!({ "ok": true, "rated": entry }))
}

fn pick(root: &Path, argv: &[String]) -> R {
    let ns = get(argv, "--namespace").ok_or_else(|| usage("--namespace <what was compared, e.g. finish.glow>"))?;
    let parse = |k: &str| -> Result<Value, Value> {
        let s = get(argv, k).ok_or_else(|| usage(&format!("{k} <json params> is required")))?;
        let v: Value = serde_json::from_str(s).map_err(|e| usage(&format!("{k} is not JSON: {e}")))?;
        if v.is_object() { Ok(v) } else { Err(usage(&format!("{k} must be a JSON object of params"))) }
    };
    let a = parse("--a")?;
    let b = parse("--b")?;
    let winner = get(argv, "--winner").filter(|w| *w == "a" || *w == "b").ok_or_else(|| usage("--winner is a or b"))?;
    let entry = json!({ "at": now(), "actor": actor(), "namespace": ns, "a": a, "b": b, "winner": winner });
    append_line(&lib(root).join("picks.jsonl"), &entry)?;
    Ok(json!({ "ok": true, "picked": entry }))
}

/// One kind of recurring complaint: the words that signal it, the skill it belongs to, and the
/// rule Kinema proposes when it keeps coming back. Words were taken from the owner's own reviews.
pub struct Theme {
    pub key: &'static str,
    pub words: &'static [&'static str],
    pub skill: &'static str,
    pub proposal: &'static str,
}

pub const THEMES: &[Theme] = &[
    Theme { key: "sfx-too-loud", words: &["too loud", "loud", "overpowering", "blasting", "drowns"], skill: "sound-design", proposal: "Effects sit lower against the score: lower the default effect level and keep effect peaks under the music's loudest window." },
    Theme { key: "sound-harsh", words: &["harsh", "piercing", "shrill", "ear", "tinny"], skill: "sound-design", proposal: "Tame 2-5 kHz on effects (de-harsh on by default) and soften transients." },
    Theme { key: "audio-join", words: &["music cut", "audio cut", "abrupt sound", "jarring sound", "music join", "smooth join"], skill: "sound-design", proposal: "Cross music joins on the beat with equal-power fades of at least one bar." },
    Theme { key: "motion-rushed", words: &["too fast", "rushed", "quick", "hurried"], skill: "motion-curves", proposal: "Lengthen moves and their ease-outs; hold key poses longer." },
    Theme { key: "motion-dragging", words: &["too slow", "dragging", "sluggish", "boring"], skill: "motion-curves", proposal: "Shorten slow moves, add anticipation and speed variety." },
    Theme { key: "stutter", words: &["stutter", "choppy", "jitter", "judder", "laggy", "jerky"], skill: "motion", proposal: "Check frame pacing and motion blur; no speed jumps at keys." },
    Theme { key: "too-dark", words: &["too dark", "can't see", "cannot see", "underexposed", "murky"], skill: "depth", proposal: "Lift exposure and add a key or rim light on the subject." },
    Theme { key: "too-bright", words: &["too bright", "blown", "washed out", "overexposed"], skill: "depth", proposal: "Lower exposure and roll highlights off softly." },
    Theme { key: "low-detail", words: &["low quality", "bare", "basic", "game", "roblox", "cheap", "plastic", "bare bones"], skill: "assets", proposal: "Add detail layers: wear, decals, greebles, set dressing and lit sources." },
    Theme { key: "text-heavy", words: &["too much text", "text", "words", "show not tell", "features shown"], skill: "story-first", proposal: "Show the feature working on screen instead of naming it in text." },
    Theme { key: "hard-cut", words: &["sharp cut", "hard cut", "abrupt end", "cut off", "end cut"], skill: "transitions", proposal: "Ease out of the last shot and let sound ring out; no hard end cuts." },
    Theme { key: "blurry", words: &["blurry", "soft", "out of focus", "fuzzy"], skill: "depth", proposal: "Raise texture resolution and sharpen focus on the subject." },
];

fn matches_word(text: &str, word: &str) -> bool {
    let t = text.to_lowercase();
    let w = word.to_lowercase();
    let mut start = 0;
    while let Some(i) = t[start..].find(&w) {
        let a = start + i;
        let b = a + w.len();
        let before = t[..a].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after = t[b..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        if before && after {
            return true;
        }
        start = a + w.len().max(1);
    }
    false
}

/// The themes a note points at.
pub fn themes_of(text: &str) -> Vec<&'static str> {
    THEMES.iter().filter(|t| t.words.iter().any(|w| matches_word(text, w))).map(|t| t.key).collect()
}

/// Every note and low rating in the project, as (source id, text).
fn notes(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(root.join("requests")) {
        for e in rd.flatten() {
            if let Some(v) = fs::read(e.path()).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
                if let Some(n) = v["note"].as_str() {
                    out.push((format!("request:{}", v["id"].as_str().unwrap_or("?")), n.to_string()));
                }
            }
        }
    }
    for (i, r) in read_lines(&lib(root).join("ratings.jsonl")).iter().enumerate() {
        if r["score"].as_u64().unwrap_or(5) <= 3 {
            out.push((format!("rating:{i}"), r["why"].as_str().unwrap_or("").to_string()));
        }
    }
    out.sort();
    out
}

fn feedback(root: &Path, argv: &[String]) -> R {
    let min: usize = get(argv, "--min").and_then(|s| s.parse().ok()).unwrap_or(3);
    let mut by_theme: BTreeMap<&str, Vec<(String, String)>> = BTreeMap::new();
    for (src, text) in notes(root) {
        for key in themes_of(&text) {
            by_theme.entry(key).or_default().push((src.clone(), text.clone()));
        }
    }
    let mut proposed = Vec::new();
    let mut held = Vec::new();
    for (key, hits) in &by_theme {
        let id = format!("rule.{key}");
        if hits.len() < min {
            held.push(json!({ "theme": key, "notes": hits.len(), "why": format!("fewer than {min} notes") }));
            continue;
        }
        if let Ok(prev) = load_item(root, &id) {
            held.push(json!({ "theme": key, "notes": hits.len(), "why": format!("already {}", prev["status"].as_str().unwrap_or("?")) }));
            continue;
        }
        let theme = THEMES.iter().find(|t| t.key == *key).expect("theme exists");
        let mut item = json!({
            "schema": SCHEMA,
            "id": id,
            "type": "rule",
            "version": "0.1.0",
            "status": "verified",
            "scope": "project",
            "summary": theme.proposal,
            "provenance": { "evidence": hits.iter().map(|h| h.0.clone()).collect::<Vec<_>>(), "sources": [], "created_at": now(), "actor": "kin learn feedback" },
            "evaluation": { "problems": [], "notes": hits.len() },
            "body": {
                "theme": key,
                "skill_to_edit": theme.skill,
                "proposal": theme.proposal,
                "quotes": hits.iter().take(8).map(|h| h.1.clone()).collect::<Vec<_>>(),
            },
        });
        history(&mut item, "proposed", Some("recurring feedback"));
        save_item(root, &item)?;
        proposed.push(json!({ "id": item["id"], "notes": hits.len(), "proposal": theme.proposal }));
    }
    Ok(json!({ "ok": true, "notes_read": notes(root).len(), "proposed": proposed, "held": held, "next": "show each proposal to the owner; approve or reject it" }))
}

/// Fit a Bradley-Terry preference with a linear utility over the numeric params of A/B picks.
/// Returns per-param weights on standardised values and the mean winning value as a suggested default.
pub fn fit_prefs(picks: &[Value]) -> Value {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for p in picks {
        for side in ["a", "b"] {
            if let Some(o) = p[side].as_object() {
                for (k, v) in o {
                    if v.is_number() {
                        names.insert(k.clone());
                    }
                }
            }
        }
    }
    let names: Vec<String> = names.into_iter().collect();
    let num = |o: &Value, k: &str| o[k].as_f64().unwrap_or(0.0);
    // Standardise every param by its spread across all shown options.
    let mut scale = vec![1.0; names.len()];
    for (j, k) in names.iter().enumerate() {
        let vals: Vec<f64> = picks.iter().flat_map(|p| [num(&p["a"], k), num(&p["b"], k)]).collect();
        let mean = vals.iter().sum::<f64>() / vals.len().max(1) as f64;
        let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / vals.len().max(1) as f64;
        scale[j] = if var > 1e-12 { var.sqrt() } else { 1.0 };
    }
    let rows: Vec<(Vec<f64>, f64)> = picks
        .iter()
        .map(|p| {
            let x: Vec<f64> = names.iter().enumerate().map(|(j, k)| (num(&p["a"], k) - num(&p["b"], k)) / scale[j]).collect();
            (x, if p["winner"] == json!("a") { 1.0 } else { 0.0 })
        })
        .collect();
    let mut w = vec![0.0; names.len()];
    let lambda = 0.5;
    for _ in 0..2000 {
        let mut grad = vec![0.0; names.len()];
        for (x, y) in &rows {
            let z: f64 = x.iter().zip(&w).map(|(a, b)| a * b).sum();
            let p = 1.0 / (1.0 + (-z).exp());
            for j in 0..w.len() {
                grad[j] += (y - p) * x[j];
            }
        }
        for j in 0..w.len() {
            w[j] += 0.05 * (grad[j] - lambda * w[j]);
        }
    }
    let params: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(j, k)| {
            let winners: Vec<f64> = picks.iter().filter_map(|p| p[p["winner"].as_str().unwrap_or("a")].get(k).and_then(Value::as_f64)).collect();
            let mean = if winners.is_empty() { Value::Null } else { json!(winners.iter().sum::<f64>() / winners.len() as f64) };
            json!({ "param": k, "weight": w[j], "prefers": if w[j] > 0.15 { "higher" } else if w[j] < -0.15 { "lower" } else { "no clear preference" }, "mean_of_winners": mean })
        })
        .collect();
    json!({ "picks": picks.len(), "params": params })
}

fn prefs(root: &Path, ns: Option<&str>) -> R {
    let all = read_lines(&lib(root).join("picks.jsonl"));
    let mut by_ns: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for p in all {
        let k = p["namespace"].as_str().unwrap_or("").to_string();
        if ns.is_none_or(|n| n == k) {
            by_ns.entry(k).or_default().push(p);
        }
    }
    let models: Vec<Value> = by_ns
        .iter()
        .map(|(k, picks)| {
            let mut m = fit_prefs(picks);
            m["namespace"] = json!(k);
            m["ready"] = json!(picks.len() >= 5);
            if picks.len() < 5 {
                m["note"] = json!("fewer than 5 picks: the preference is not trusted yet");
            }
            m
        })
        .collect();
    Ok(json!({ "ok": true, "models": models }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_match_whole_words_from_real_reviews() {
        assert_eq!(themes_of("the SFX are way too loud and harsh"), vec!["sfx-too-loud", "sound-harsh"]);
        assert!(themes_of("it looks like a Roblox city").contains(&"low-detail"));
        assert!(themes_of("There is some stutter here and there").contains(&"stutter"));
        // "loudness" is not "loud"; "texture" is not "text".
        assert!(themes_of("loudness target is fine").is_empty());
        assert!(themes_of("nice texture").is_empty());
    }

    #[test]
    fn preferences_find_the_param_the_picks_favour() {
        // The person always picks the option with more glow; grain is noise.
        let picks: Vec<Value> = (0..12)
            .map(|i| {
                let hi = json!({ "glow": 0.6 + 0.01 * i as f64, "grain": (i % 3) as f64 });
                let lo = json!({ "glow": 0.2, "grain": ((i + 1) % 3) as f64 });
                if i % 2 == 0 { json!({ "a": hi, "b": lo, "winner": "a" }) } else { json!({ "a": lo, "b": hi, "winner": "b" }) }
            })
            .collect();
        let m = fit_prefs(&picks);
        let glow = m["params"].as_array().unwrap().iter().find(|p| p["param"] == json!("glow")).unwrap().clone();
        assert_eq!(glow["prefers"], json!("higher"));
        assert!(glow["mean_of_winners"].as_f64().unwrap() > 0.6);
    }

    #[test]
    fn propose_approve_and_reject_round_trip() {
        let root = std::env::temp_dir().join(format!("kin-learn-{}", std::process::id())).join(".kinema");
        let _ = fs::remove_dir_all(&root);
        let body = root.parent().unwrap().join("body.json");
        fs::create_dir_all(root.parent().unwrap()).unwrap();
        fs::write(&body, r#"{"measures":{"contrast":{"value":0.62,"min":0.55,"max":0.7}}}"#).unwrap();
        let project = root.parent().unwrap().to_string_lossy().to_string();
        let argv = |extra: &[&str]| -> Vec<String> {
            let mut v: Vec<String> = ["learn", "propose", "--project", &project].iter().map(|s| s.to_string()).collect();
            v.extend(extra.iter().map(|s| s.to_string()));
            v
        };
        let out = propose(&root, &argv(&["--type", "style", "--id", "neon-noir", "--summary", "Dark neon look", "--body-file", body.to_str().unwrap(), "--source", "https://example.org/ref"])).unwrap();
        assert_eq!(out["status"], json!("verified"));
        decide(&root, "neon-noir", false, Some("too dark for this film")).unwrap();
        let again = propose(&root, &argv(&["--type", "style", "--id", "neon-noir", "--summary", "x", "--body-file", body.to_str().unwrap(), "--source", "https://example.org/ref"]));
        assert!(again.is_err(), "a rejected id is not proposed again");
        let none = propose(&root, &argv(&["--type", "style", "--id", "other", "--summary", "x", "--body-file", body.to_str().unwrap()]));
        assert!(none.is_err(), "no evidence, no item");
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }
}
