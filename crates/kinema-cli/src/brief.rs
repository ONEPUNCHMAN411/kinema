//! `kin brief`: the context pack an agent reads before it starts a film task.
//!
//! The craft skills are only useful if the agent that makes the film reads them. This verb
//! picks the skills the task's words point at, adds the numeric corpus slices for the same
//! families, and prints one deterministic pack. Every selected skill is listed; the bodies are
//! trimmed to fit the budget, never the list.
//!
//! Selection reads `kinema_taste::selection()` (`assets/selection.json`): word families map to
//! skill ids and corpus sections. A skill is selected when a word points at it, or when one of
//! its id words is a term (so "colour" finds colour-system). A brief that describes a film (a
//! film-type word, or 20 s or more) always carries the film set as well: story-first,
//! taste-calibration, critique and polish-pass, on top of craft-contract and agent-tells.

use super::{get, get_all, has, io_err, skills_for, usage, Project, R};
use kinema_taste::{Skill, SelectionGroup};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// The default output budget for the brief. The list of skills is never cut to fit it; the
/// procedures, tables and corpus slices are added in priority order while the brief stays under
/// it. Sized for the anti-patterns and asserts of a film set (about 43 KB for 24 skills). `--full` removes it.
const DEFAULT_LIMIT: usize = 56 * 1024;
/// The most `--tokens` text a brief will carry.
const TOKENS_CAP: usize = 6 * 1024;

/// Fixed, always present. Each line names a habit that makes a film look generated.
const BANNED: [&str; 8] = [
    "gradients (decorative colour ramps on backgrounds, type or shapes)",
    "glow (outer glow, bloom or halo on type or objects)",
    "mixed-family or mixed-colour headlines (one family and one colour per headline)",
    "italic for emphasis (use weight, size or position)",
    "constant-velocity moves (linear speed on spatial travel)",
    "exit-only transitions (the incoming shot must move too)",
    "tracked ALL-CAPS labels (wide letter-spacing on capitals)",
    "bounce everywhere (overshoot on every move; pick one personality)",
];

/// Words that carry no meaning for matching.
const STOP: [&str; 24] = [
    "a", "an", "and", "the", "of", "to", "for", "in", "on", "at", "by", "with", "from", "into",
    "or", "as", "is", "are", "be", "it", "this", "that", "use", "so",
];

/// Lowercase, with a plural `s` folded away so "transitions" and "transition" meet.
fn norm(word: &str) -> String {
    let w = word.to_ascii_lowercase();
    if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") {
        w[..w.len() - 1].to_string()
    } else {
        w
    }
}

/// The matchable words in a piece of text, normalised, without stop words.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(norm)
        .filter(|w| !STOP.contains(&w.as_str()))
        .collect()
}

/// The terms a brief is matched on: the task's words, then the words of each `--tag`.
fn terms_of(task: &str, tags: &[String]) -> BTreeSet<String> {
    let mut terms: BTreeSet<String> = words(task).into_iter().collect();
    for t in tags {
        terms.extend(words(t));
    }
    terms
}

/// The skills and corpus sections the terms point at, from the bundled word table.
fn group_hits(terms: &BTreeSet<String>) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut skills = BTreeSet::new();
    let mut sections = BTreeSet::new();
    for g in &kinema_taste::selection().groups {
        if hits(g, terms) {
            skills.extend(g.skills.iter().cloned());
            if let Some(sec) = &g.section {
                sections.insert(sec.clone());
            }
        }
    }
    (skills, sections)
}

fn hits(g: &SelectionGroup, terms: &BTreeSet<String>) -> bool {
    g.words.iter().any(|w| terms.contains(&norm(w)))
}

/// Whether the task describes a film: it names a film-type word, or a length of at least the
/// film minimum ("90 second", "90s", "2 min").
fn is_film(task: &str) -> bool {
    let sel = kinema_taste::selection();
    if words(task)
        .iter()
        .any(|w| sel.film_words.iter().any(|f| norm(f) == *w))
    {
        return true;
    }
    let raw: Vec<String> = task
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect();
    for (i, tok) in raw.iter().enumerate() {
        let digits: String = tok.chars().take_while(|c| c.is_ascii_digit()).collect();
        let Ok(n) = digits.parse::<u32>() else {
            continue;
        };
        let inline = &tok[digits.len()..];
        let unit = if inline.is_empty() {
            raw.get(i + 1).map(String::as_str).unwrap_or("")
        } else {
            inline
        };
        if !sel.duration_units.iter().any(|u| u == unit) {
            continue;
        }
        let seconds = if unit.starts_with("min") {
            n.saturating_mul(60)
        } else {
            n
        };
        if seconds >= sel.film_min_seconds {
            return true;
        }
    }
    false
}

/// How well one skill matches the terms, for ordering only. Zero means it does not match.
fn score(s: &Skill, terms: &BTreeSet<String>, targets: &BTreeSet<String>) -> u32 {
    let mut total = 0;
    if targets.contains(s.id.as_str()) {
        total += 4;
    }
    let tags: BTreeSet<String> = s.tags.iter().map(|t| norm(t)).collect();
    let ids: BTreeSet<String> = s.id.split('-').map(norm).collect();
    let text: BTreeSet<String> = words(&format!("{} {} {}", s.title, s.summary, s.trigger))
        .into_iter()
        .collect();
    for t in terms {
        if tags.contains(t) || ids.contains(t) {
            total += 2;
        } else if text.contains(t) {
            total += 1;
        }
    }
    total
}

/// A skill is selected when a word points at it, or when one of its id words is a term. Skills
/// tagged `teardown` (learned from tutorial videos, many and narrow) are selected only by their
/// selection words, so common id words like "camera" or "cut" do not crowd the brief.
fn selected_by(s: &Skill, terms: &BTreeSet<String>, targets: &BTreeSet<String>) -> bool {
    targets.contains(s.id.as_str())
        || (!s.tags.iter().any(|t| t == "teardown") && s.id.split('-').map(norm).any(|w| terms.contains(&w)))
}

/// The matched skills, best first, ties broken by id. Nothing is capped: every skill a word
/// points at is returned. The lead set (always, film) is left out.
fn select<'a>(
    all: &'a [Skill],
    terms: &BTreeSet<String>,
    targets: &BTreeSet<String>,
    lead: &[&str],
) -> Vec<(&'a Skill, u32)> {
    let mut scored: Vec<(&Skill, u32)> = all
        .iter()
        .filter(|s| !lead.contains(&s.id.as_str()))
        .filter(|s| selected_by(s, terms, targets))
        .map(|s| (s, score(s, terms, targets)))
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.id.cmp(&b.0.id)));
    scored
}

/// The skill as a brief lists it. Level 0 is the trigger, anti-patterns and asserts (the list
/// always carries these); level 1 adds the procedure; level 2 adds the tables.
fn skill_json(s: &Skill, selected: &str, score: u32, level: u8) -> Value {
    let mut v = json!({
        "id": s.id,
        "title": s.title,
        "version": s.version,
        "licence": s.licence,
        "selected": selected,
        "score": score,
        "trigger": s.trigger,
        "procedure": if level >= 1 { json!(s.procedure) } else { json!([]) },
        "tables": if level >= 2 { json!(s.tables) } else { json!([]) },
        "anti_patterns": s.anti_patterns,
        "asserts": s.asserts,
    });
    if level < 2 && !s.tables.is_empty() {
        v["tables_dropped"] = json!(true);
    }
    v
}

/// Read the `--tokens` file, capped at a character boundary.
fn tokens_json(path: &str) -> Result<Value, Value> {
    let text = fs::read_to_string(path).map_err(|e| io_err(Path::new(path), &e))?;
    let total = text.len();
    let mut end = total.min(TOKENS_CAP);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let truncated = end < total;
    Ok(json!({
        "path": path,
        "bytes": total,
        "truncated": truncated,
        "text": &text[..end],
    }))
}

/// Build the brief as JSON. Errors follow the usual shape.
fn assemble(argv: &[String]) -> R {
    let task = get(argv, "--for")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            usage(
                "kin brief needs --for \"<task>\" [--tag t] [--tokens path] [--full] [--markdown]",
            )
        })?;
    let mut tags: Vec<String> = get_all(argv, "--tag")
        .iter()
        .map(|s| s.to_string())
        .collect();
    tags.sort();
    tags.dedup();
    let full = has(argv, "--full");
    let all = skills_for(argv)?;
    let sel = kinema_taste::selection();

    let terms = terms_of(task, &tags);
    let (targets, mut sections) = group_hits(&terms);
    let film = is_film(task);

    // The lead set: always, then (for a film) the film set. Each is listed whatever the task.
    let mut lead_ids: Vec<&str> = sel.always.iter().map(String::as_str).collect();
    if film {
        lead_ids.extend(sel.film_always.iter().map(String::as_str));
    }
    let mut picks: Vec<(&Skill, &str, u32)> = lead_ids
        .iter()
        .filter_map(|id| all.iter().find(|s| s.id == *id))
        .map(|s| {
            let label = if sel.always.iter().any(|a| a == &s.id) { "always" } else { "film" };
            (s, label, 0)
        })
        .collect();
    picks.extend(
        select(&all, &terms, &targets, &lead_ids)
            .into_iter()
            .map(|(s, n)| (s, "match", n)),
    );

    let mut out = json!({
        "ok": true,
        "for": task,
        "tags": tags,
        "terms": terms,
        "film": film,
        "cap": if full { "none".to_string() } else { format!("no skill is dropped; bodies trimmed to {DEFAULT_LIMIT} bytes") },
        "truncated": false,
        "skills": [],
        "corpus": {},
        "banned_unless_justified": BANNED,
        "tip": "read every skill's trigger and anti_patterns before writing a beat; kin brief --markdown prints this as text",
    });
    if let Some(path) = get(argv, "--tokens") {
        out["tokens"] = tokens_json(path)?;
    }

    if full {
        out["skills"] = json!(picks
            .iter()
            .map(|(s, label, n)| skill_json(s, label, *n, 2))
            .collect::<Vec<_>>());
        for name in &sections {
            if let Some(v) = kinema_taste::corpus_section(name) {
                out["corpus"][name.as_str()] = corpus_slice(name, v, true);
            }
        }
        return Ok(out);
    }

    // Budget, in priority order. Every picked skill goes in first at level 0, so none is ever
    // dropped. Then the corpus for the task's own words, then each skill's procedure, then its
    // tables, then the corpus the matched skills' tags add. What does not fit is trimmed and
    // named in `trimmed`.
    let mut trimmed: Vec<Value> = Vec::new();
    out["skills"] = json!(picks
        .iter()
        .map(|(s, label, n)| skill_json(s, label, *n, 0))
        .collect::<Vec<_>>());
    let mut levels = vec![0u8; picks.len()];

    let wanted: Vec<String> = sections.iter().cloned().collect();
    for name in &wanted {
        add_corpus(&mut out, name, &mut trimmed);
    }
    for level in 1..=2u8 {
        for i in 0..picks.len() {
            if levels[i] != level - 1 {
                continue;
            }
            let (s, label, n) = picks[i];
            let trial = skill_json(s, label, n, level);
            if keep_if_fits(&mut out, |o| o["skills"][i] = trial) {
                levels[i] = level;
            }
        }
    }
    for (i, (s, _, _)) in picks.iter().enumerate() {
        if levels[i] < 2 && !s.tables.is_empty() {
            trimmed.push(json!({
                "id": s.id,
                "kept": if levels[i] == 0 { "trigger, anti-patterns and asserts" } else { "procedure, without tables" },
            }));
        }
    }
    // Extra corpus: the sections the matched skills' own tags point at.
    for (s, _, _) in &picks {
        for t in &s.tags {
            sections.extend(group_hits(&BTreeSet::from([norm(t)])).1);
        }
    }
    for name in sections.iter().filter(|n| !wanted.iter().any(|w| w == *n)) {
        add_corpus(&mut out, name, &mut trimmed);
    }

    out["truncated"] = json!(!trimmed.is_empty());
    if !trimmed.is_empty() {
        out["trimmed"] = json!(trimmed);
    }
    Ok(out)
}

/// Keep a change to the brief only if the brief stays under the default budget.
fn keep_if_fits(out: &mut Value, apply: impl FnOnce(&mut Value)) -> bool {
    let before = out.clone();
    apply(out);
    if size(out) <= DEFAULT_LIMIT {
        true
    } else {
        *out = before;
        false
    }
}

/// Add one corpus section if it exists and fits; otherwise record that it was trimmed.
fn add_corpus(out: &mut Value, name: &str, trimmed: &mut Vec<Value>) {
    if out["corpus"].get(name).is_some() {
        return;
    }
    let Some(v) = kinema_taste::corpus_section(name) else {
        return;
    };
    let slice = corpus_slice(name, v, false);
    if !keep_if_fits(out, |o| o["corpus"][name] = slice) {
        trimmed.push(json!({ "corpus": name, "kept": "not included" }));
    }
}

fn size(v: &Value) -> usize {
    serde_json::to_string(v).map(|s| s.len()).unwrap_or(0)
}

/// The corpus slice for one section. The default brief keeps only the motion keys a shot
/// needs (durations, easings, stagger); `--full` keeps the whole section.
fn corpus_slice(name: &str, value: &Value, full: bool) -> Value {
    if full || name != "motion" {
        return value.clone();
    }
    let mut keep = serde_json::Map::new();
    for key in ["duration_s", "easing", "stagger_s"] {
        if let Some(v) = value.get(key) {
            keep.insert(key.to_string(), v.clone());
        }
    }
    Value::Object(keep)
}

/// A brief-shaped error, so a bad file reports a code instead of a bare string.
fn brief_err(message: String) -> Value {
    json!({
        "ok": false,
        "error": {
            "code": "brief",
            "message": message,
            "hint": "`kin brief --for \"<task>\" --project <dir> --save` writes one",
            "fix_op": null,
            "doc": "docs/PLAN.md#skills"
        }
    })
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn brief_dir(argv: &[String]) -> std::path::PathBuf {
    std::path::PathBuf::from(get(argv, "--project").unwrap_or("."))
}

/// The index of a pack: every skill it actually contains, with the digest of its bytes.
fn index(pack: &Value, all: &[Skill]) -> Vec<Value> {
    pack["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let id = s["id"].as_str()?;
            let digest = all
                .iter()
                .find(|k| k.id == id)
                .map(kinema_checks::skills::digest_of)
                .or_else(|| kinema_taste::skill(id).map(kinema_checks::skills::digest_of));
            digest.map(|digest| {
                json!({
                    "id": id,
                    "version": s["version"],
                    "digest": digest,
                    "selected": s["selected"],
                })
            })
        })
        .collect()
}

/// The skills the film itself needs, when `--project` points at a document. A brief is graded
/// against the film's content, so the stored pack must carry them even when the task words do
/// not happen to mention them.
fn required_index(argv: &[String], task: &str, present: &[Value]) -> Vec<Value> {
    let dir = brief_dir(argv);
    let mut needs: Vec<(String, String)> = required_by_words(task)
        .into_iter()
        .map(|(id, why)| (id.to_string(), why.to_string()))
        .collect();
    if let Ok(doc) = Project::at(dir.clone()).load() {
        needs.extend(
            kinema_checks::skills::required(&doc, &dir)
                .into_iter()
                .map(|r| (r.skill, r.why)),
        );
    }
    let mut have: BTreeSet<String> = present
        .iter()
        .filter_map(|s| s["id"].as_str().map(str::to_string))
        .collect();
    let mut out = Vec::new();
    for (id, why) in needs {
        if !have.insert(id.clone()) {
            continue;
        }
        if let Some(s) = kinema_taste::skill(&id) {
            out.push(json!({
                "id": s.id,
                "version": s.version,
                "digest": kinema_checks::skills::digest_of(s),
                "selected": "required",
                "why": why,
            }));
        }
    }
    out
}

/// Skills the task's own words make certain, whatever the project holds yet. The right order of
/// work saves the brief before the score and the assets exist, so the project cannot show them;
/// the v6 film's brief said "a recorded orchestral score" and "recorded sound effects" and was
/// still graded SKILL-GAP for sound-design, beat-sync and asset-legal after the bake.
fn required_by_words(task: &str) -> Vec<(&'static str, &'static str)> {
    let terms: BTreeSet<String> = words(task).into_iter().collect();
    let any = |list: &[&str]| list.iter().any(|w| terms.contains(*w));
    let mut out = Vec::new();
    if any(&["music", "score", "sound", "audio", "sfx", "soundtrack", "song", "voiceover"]) {
        out.push(("sound-design", "the brief says the film has sound"));
        out.push(("beat-sync", "the brief says the film has sound"));
    }
    if any(&["recorded", "licensed", "licence", "license", "library", "stock", "footage", "cc0", "photo"]) {
        out.push(("asset-legal", "the brief names third-party material"));
    }
    out
}

fn write_brief(dir: &Path, body: &Value) -> Result<std::path::PathBuf, Value> {
    let path = kinema_checks::skills::brief_path(dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
    }
    let text = serde_json::to_string_pretty(body)
        .map_err(|_| brief_err("the brief could not be serialised".to_string()))?;
    fs::write(&path, text).map_err(|e| io_err(&path, &e))?;
    Ok(path)
}

/// Write the pack into the project as `.kinema/brief.json`, so what the agent read is a file
/// with a digest instead of a claim.
fn save(argv: &[String], pack: &Value) -> R {
    let dir = brief_dir(argv);
    let all = skills_for(argv)?;
    // A re-save keeps the sign-offs that were made against the old brief.
    let signoff = kinema_checks::skills::read_brief(&dir)
        .map(|b| b["signoff"].clone())
        .unwrap_or_else(|_| json!({}));
    let corpus: Vec<String> = pack["corpus"]
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    let mut skills = index(pack, &all);
    let added = required_index(argv, pack["for"].as_str().unwrap_or(""), &skills);
    let added_ids: Vec<Value> = added.iter().map(|s| s["id"].clone()).collect();
    skills.extend(added);
    let mut body = json!({
        "schema": kinema_checks::skills::SCHEMA,
        "for": pack["for"],
        "tags": pack["tags"],
        "full": has(argv, "--full"),
        "skills": skills,
        "corpus_sections": corpus,
        "banned_unless_justified": pack["banned_unless_justified"],
        "truncated": pack["truncated"],
        "required": true,
        "signoff": signoff,
        "generated": { "unix": now_unix() },
    });
    let digest = kinema_checks::skills::body_digest(&body);
    body["digest"] = json!(digest);
    let path = write_brief(&dir, &body)?;
    let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    Ok(json!({
        "ok": true,
        "brief": path.display().to_string(),
        "for": pack["for"],
        "skills": body["skills"].as_array().map(|a| a.len()).unwrap_or(0),
        "required_added": added_ids,
        "digest": digest,
        "bytes": bytes,
        "next": "kin check --project <dir> grades this brief: SKILL-BRIEF, SKILL-GAP, SKILL-DRIFT",
    }))
}

/// Compare the stored brief against what this build would produce now for the same task.
fn check_stored(argv: &[String]) -> R {
    let dir = brief_dir(argv);
    let brief = kinema_checks::skills::read_brief(&dir).map_err(brief_err)?;
    let mut args: Vec<String> = vec![
        "brief".to_string(),
        "--for".to_string(),
        brief["for"].as_str().unwrap_or("").to_string(),
    ];
    if brief["full"] == true {
        args.push("--full".to_string());
    }
    for tag in brief["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        args.push("--tag".to_string());
        args.push(tag.to_string());
    }
    let pack = assemble(&args)?;
    let all = skills_for(&args)?;
    let recorded = kinema_checks::skills::recorded(&brief);
    let mut fresh = index(&pack, &all);
    // The same rule `--save` used: the film's own needs are part of the pack.
    let task = brief["for"].as_str().unwrap_or("").to_string();
    fresh.extend(required_index(argv, &task, &fresh));
    let recorded_ids: BTreeSet<String> = recorded.iter().map(|(id, _, _)| id.clone()).collect();
    let fresh_ids: BTreeSet<String> = fresh
        .iter()
        .filter_map(|s| s["id"].as_str().map(str::to_string))
        .collect();
    // A recorded skill the current pack no longer selects is still read; one the pack selects
    // and the brief does not record was never in front of the agent.
    let dropped: Vec<&String> = recorded_ids.difference(&fresh_ids).collect();
    let unread: Vec<&String> = fresh_ids.difference(&recorded_ids).collect();
    let mut drift = Vec::new();
    for (id, version, digest) in &recorded {
        match kinema_taste::skill(id) {
            None => drift.push(json!({ "id": id, "why": "not in this build" })),
            Some(s) => {
                if &kinema_checks::skills::digest_of(s) != digest {
                    drift.push(json!({ "id": id, "why": "the skill's bytes changed since the brief" }));
                } else if &s.version != version {
                    drift.push(json!({ "id": id, "why": format!("v{} in this build, v{version} in the brief", s.version) }));
                }
            }
        }
    }
    let digest_matches =
        kinema_checks::skills::body_digest(&brief) == brief["digest"].as_str().unwrap_or("");
    Ok(json!({
        "ok": digest_matches && dropped.is_empty() && unread.is_empty(),
        "brief": kinema_checks::skills::brief_path(&dir).display().to_string(),
        "for": brief["for"],
        "digest_matches": digest_matches,
        "skills_recorded": recorded.len(),
        "skills_now": fresh.len(),
        "no_longer_selected": dropped,
        "not_recorded": unread,
        "drift": drift,
        "stale": kinema_checks::skills::stale(&brief, &all).iter().map(|s| json!({
            "id": s.id, "stored_version": s.stored_version, "current_version": s.current_version,
            "digest_match": s.digest_match,
        })).collect::<Vec<_>>(),
        "tip": "`kin check` treats a missing or tampered brief as SKILL-BRIEF and an absent skill as SKILL-GAP",
    }))
}

/// Put a name against a `rubric:` or `manual:` assert, so what no detector reads is at least
/// owned by someone.
fn sign(argv: &[String]) -> R {
    let Some(code) = get(argv, "--sign").filter(|c| !c.trim().is_empty()) else {
        return Err(usage(
            "kin brief --sign <CHECK> [--note \"<what was looked at>\"] [--by <name>] --project <dir>",
        ));
    };
    let dir = brief_dir(argv);
    let mut brief = kinema_checks::skills::read_brief(&dir).map_err(brief_err)?;
    brief["signoff"][code] = json!({
        "by": get(argv, "--by").unwrap_or("operator"),
        "note": get(argv, "--note").unwrap_or(""),
        "unix": now_unix(),
    });
    let digest = kinema_checks::skills::body_digest(&brief);
    brief["digest"] = json!(digest);
    let path = write_brief(&dir, &brief)?;
    Ok(json!({
        "ok": true,
        "signed": code,
        "brief": path.display().to_string(),
        "digest": digest,
    }))
}

/// The JSON brief, as the verb prints it. `--save` writes the same pack into the project,
/// `--check` (or `brief check`) compares the stored one against this build, `--sign` owns a
/// manual assert.
pub fn cmd(argv: &[String]) -> R {
    if argv.get(1).map(String::as_str) == Some("check") {
        return brief_check(argv);
    }
    if has(argv, "--check") {
        return check_stored(argv);
    }
    if has(argv, "--sign") {
        return sign(argv);
    }
    let pack = assemble(argv)?;
    if !has(argv, "--save") {
        return Ok(pack);
    }
    save(argv, &pack)
}

/// `kin brief check --project <dir>`: every skill the stored brief recorded, against the catalog
/// now. A changed skill fails with the typed `brief-stale` error, naming each one with its stored
/// and current version. Nothing else is read or written.
fn brief_check(argv: &[String]) -> R {
    let dir = brief_dir(argv);
    let brief = kinema_checks::skills::read_brief(&dir).map_err(brief_err)?;
    let catalog = skills_for(argv)?;
    let stale = kinema_checks::skills::stale(&brief, &catalog);
    let skills: Vec<Value> = kinema_checks::skills::recorded(&brief)
        .into_iter()
        .map(|(id, version, digest)| {
            let current = catalog.iter().find(|s| s.id == id);
            json!({
                "id": id,
                "stored_version": version,
                "current_version": current.map(|s| s.version.clone()),
                "digest_match": current.is_some_and(|s| kinema_checks::skills::digest_of(s) == digest),
                "stale": stale.iter().any(|x| x.id == id),
                "in_build": current.is_some(),
            })
        })
        .collect();
    let stale_rows: Vec<Value> = stale
        .iter()
        .map(|s| {
            json!({
                "id": s.id,
                "stored_version": s.stored_version,
                "current_version": s.current_version,
                "digest_match": s.digest_match,
            })
        })
        .collect();
    let body = json!({
        "ok": stale.is_empty(),
        "brief": kinema_checks::skills::brief_path(&dir).display().to_string(),
        "for": brief["for"],
        "skills": skills,
        "stale": stale_rows,
        "tip": "kin check reports the same changes as brief-stale; re-read them, then kin brief --save",
    });
    if stale.is_empty() {
        return Ok(body);
    }
    let named: Vec<String> = stale
        .iter()
        .map(|s| format!("`{}` stored v{}, now v{}", s.id, s.stored_version, s.current_version))
        .collect();
    Err(json!({
        "ok": false,
        "error": {
            "code": "brief-stale",
            "message": named.join("; "),
            "hint": "re-run kin brief and read the changed skills",
            "fix_op": null,
            "doc": "docs/PLAN.md#skills"
        },
        "stale": body["stale"],
        "skills": body["skills"],
    }))
}

/// `kin skills report --project <dir> [--check <check.json>] [--markdown]`: each skill in the
/// saved brief, its stored and current version, whether the bytes still match, and every assert
/// with its evidence. Detector codes are cross-referenced with a `kin check` result when one is
/// given; rubric and manual asserts are listed as needing a person or agent review.
pub fn report(argv: &[String]) -> R {
    let dir = brief_dir(argv);
    let brief = kinema_checks::skills::read_brief(&dir).map_err(brief_err)?;
    let catalog = skills_for(argv)?;
    let check_path = get(argv, "--check");
    let fired = match check_path {
        Some(p) => fired_codes(p)?,
        None => BTreeMap::new(),
    };
    let signoff = brief["signoff"].clone();
    let stale = kinema_checks::skills::stale(&brief, &catalog);
    let (mut pass, mut fail, mut not_run, mut review) = (0u32, 0u32, 0u32, 0u32);
    let mut rows = Vec::new();
    for (id, version, digest) in kinema_checks::skills::recorded(&brief) {
        let current = catalog.iter().find(|s| s.id == id);
        let mut evidence = Vec::new();
        for a in current.map(|s| s.asserts.as_slice()).unwrap_or(&[]) {
            let (kind, status, count) = if kinema_checks::skills::is_detector(&a.check) {
                match check_path {
                    None => ("detector", "not-run", 0),
                    Some(_) => {
                        let n = fired.get(&a.check).copied().unwrap_or(0);
                        ("detector", if n > 0 { "fail" } else { "pass" }, n)
                    }
                }
            } else if a.check.starts_with("rubric:") {
                ("rubric", "needs-review", 0)
            } else if a.check.starts_with("manual:") {
                ("manual", "needs-review", 0)
            } else {
                ("other", "not-run", 0)
            };
            match status {
                "pass" => pass += 1,
                "fail" => fail += 1,
                "needs-review" => review += 1,
                _ => not_run += 1,
            }
            evidence.push(json!({
                "check": a.check,
                "kind": kind,
                "status": status,
                "fired": count,
                "signed_by": signoff.get(&a.check).map(|v| v["by"].clone()).unwrap_or(Value::Null),
                "why": a.why,
            }));
        }
        rows.push(json!({
            "id": id,
            "stored_version": version,
            "current_version": current.map(|s| s.version.clone()),
            "in_build": current.is_some(),
            "digest_match": current.is_some_and(|s| kinema_checks::skills::digest_of(s) == digest),
            "stale": stale.iter().any(|x| x.id == id),
            "evidence": evidence,
        }));
    }
    let all_in_build = rows.iter().all(|r| r["in_build"] == true);
    Ok(json!({
        "ok": stale.is_empty() && fail == 0 && all_in_build,
        "brief": kinema_checks::skills::brief_path(&dir).display().to_string(),
        "for": brief["for"],
        "check": check_path,
        "skills": rows,
        "summary": {
            "pass": pass,
            "fail": fail,
            "not_run": not_run,
            "needs_review": review,
            "stale": stale.len(),
        },
        "tip": "pass means the given kin check result carried no defect with that code; kin check does not record which detectors ran, so pass is only as good as the check run. needs_review asserts need a person or an agent to read them; kin brief --sign <CHECK> records one.",
    }))
}

/// The defect codes a `kin check` result carries, with how many of each.
fn fired_codes(path: &str) -> Result<BTreeMap<String, usize>, Value> {
    let text = fs::read_to_string(path).map_err(|e| io_err(Path::new(path), &e))?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| usage(&format!("--check {path} is not JSON: {e}")))?;
    let mut out = BTreeMap::new();
    for d in v["defects"].as_array().into_iter().flatten() {
        if let Some(code) = d["code"].as_str() {
            *out.entry(code.to_string()).or_insert(0) += 1;
        }
    }
    Ok(out)
}

/// `kin skills report --markdown`: the same report as a table a person can scan.
pub fn report_markdown(argv: &[String]) -> Result<String, Value> {
    let v = report(argv)?;
    let mut out = String::from("# kin skills report\n\n");
    out.push_str(&format!("**Task:** {}\n\n", v["for"].as_str().unwrap_or("")));
    out.push_str("| Skill | Stored | Current | Bytes | Assert | Kind | Status |\n| --- | --- | --- | --- | --- | --- | --- |\n");
    for s in v["skills"].as_array().into_iter().flatten() {
        let bytes = if s["stale"] == true {
            "changed"
        } else if s["digest_match"] == true {
            "match"
        } else {
            "not in build"
        };
        for e in s["evidence"].as_array().into_iter().flatten() {
            out.push_str(&format!(
                "| {} | v{} | {} | {} | `{}` | {} | {} |\n",
                s["id"].as_str().unwrap_or(""),
                s["stored_version"].as_str().unwrap_or(""),
                s["current_version"].as_str().unwrap_or("-"),
                bytes,
                cell(e["check"].as_str().unwrap_or("")),
                e["kind"].as_str().unwrap_or(""),
                e["status"].as_str().unwrap_or(""),
            ));
        }
    }
    let t = &v["summary"];
    out.push_str(&format!(
        "\n{} pass, {} fail, {} not run, {} need a person or agent review, {} stale.\n",
        t["pass"], t["fail"], t["not_run"], t["needs_review"], t["stale"]
    ));
    Ok(out)
}

/// The same brief as Markdown text, for `kin brief --markdown`.
pub fn markdown(argv: &[String]) -> Result<String, Value> {
    let v = assemble(argv)?;
    Ok(render_markdown(&v))
}

fn cell(s: &str) -> String {
    s.replace('|', "\\|")
}

fn render_markdown(v: &Value) -> String {
    let mut out = String::new();
    out.push_str("# kin brief\n\n");
    out.push_str(&format!(
        "**Task:** {}\n\n",
        v["for"].as_str().unwrap_or("")
    ));
    let tags: Vec<&str> = v["tags"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if !tags.is_empty() {
        out.push_str(&format!("**Tags:** {}\n\n", tags.join(", ")));
    }
    out.push_str(&format!("**Cap:** {}\n\n", v["cap"].as_str().unwrap_or("")));
    if v["truncated"] == true {
        out.push_str("_Truncated to the default budget. Use --full for everything._\n\n");
    }
    for s in v["skills"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "## {} (`{}`)\n\n`v{}` · {} · {}\n\n**Trigger.** {}\n\n",
            s["title"].as_str().unwrap_or(""),
            s["id"].as_str().unwrap_or(""),
            s["version"].as_str().unwrap_or(""),
            s["licence"].as_str().unwrap_or(""),
            s["selected"].as_str().unwrap_or(""),
            s["trigger"].as_str().unwrap_or("")
        ));
        if let Some(steps) = s["procedure"].as_array() {
            out.push_str("**Procedure**\n\n");
            for (i, step) in steps.iter().enumerate() {
                out.push_str(&format!("{}. {}\n", i + 1, step.as_str().unwrap_or("")));
            }
            out.push('\n');
        }
        for t in s["tables"].as_array().into_iter().flatten() {
            out.push_str(&format!("**{}**\n\n", t["title"].as_str().unwrap_or("")));
            let cols: Vec<&str> = t["columns"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            out.push_str(&format!(
                "| {} |\n| {} |\n",
                cols.join(" | "),
                cols.iter().map(|_| "---").collect::<Vec<_>>().join(" | ")
            ));
            for row in t["rows"].as_array().into_iter().flatten() {
                let cells: Vec<String> = row
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|c| cell(c.as_str().unwrap_or("")))
                    .collect();
                out.push_str(&format!("| {} |\n", cells.join(" | ")));
            }
            out.push('\n');
        }
        if s["tables_dropped"] == true {
            out.push_str("_Tables left out to fit the budget; run kin skills show with --markdown for them._\n\n");
        }
        for a in s["anti_patterns"].as_array().into_iter().flatten() {
            out.push_str(&format!(
                "- **{}** — {}. Instead: {}\n",
                a["tell"].as_str().unwrap_or(""),
                a["why"].as_str().unwrap_or(""),
                a["instead"].as_str().unwrap_or("")
            ));
        }
        out.push('\n');
        for a in s["asserts"].as_array().into_iter().flatten() {
            out.push_str(&format!(
                "- `{}` — {}\n",
                a["check"].as_str().unwrap_or(""),
                a["why"].as_str().unwrap_or("")
            ));
        }
        out.push('\n');
    }
    if let Some(corpus) = v["corpus"].as_object() {
        out.push_str("## Corpus\n\n");
        for (name, value) in corpus {
            out.push_str(&format!(
                "### {name}\n\n```json\n{}\n```\n\n",
                serde_json::to_string_pretty(value).unwrap_or_default()
            ));
        }
    }
    if let Some(tok) = v.get("tokens") {
        out.push_str(&format!(
            "## Tokens ({})\n\n",
            tok["path"].as_str().unwrap_or("")
        ));
        out.push_str(tok["text"].as_str().unwrap_or(""));
        if tok["truncated"] == true {
            out.push_str(&format!(
                "\n\n_Tokens truncated at {TOKENS_CAP} bytes of {}._",
                tok["bytes"]
            ));
        }
        out.push_str("\n\n");
    }
    out.push_str("## Banned unless justified\n\n");
    for b in BANNED {
        out.push_str(&format!("- {b}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| s.to_string()).collect()
    }

    fn ids(v: &Value) -> Vec<String> {
        v["skills"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn words_fold_plurals_and_drop_stop_words() {
        assert_eq!(
            words("The transitions of a whip"),
            vec!["transition", "whip"]
        );
        assert_eq!(norm("headlines"), "headline");
        assert_eq!(norm("class"), "class");
        assert_eq!(norm("3d"), "3d");
    }

    #[test]
    fn the_always_skills_and_the_banned_list_are_present() {
        let v = assemble(&argv(&["brief", "--for", "a quiet product reel"])).unwrap();
        let got = ids(&v);
        assert_eq!(got[0], "craft-contract");
        assert_eq!(got[1], "agent-tells");
        assert_eq!(
            v["banned_unless_justified"].as_array().unwrap().len(),
            BANNED.len()
        );
    }

    #[test]
    fn a_whip_brief_reads_the_transition_skills() {
        let v = assemble(&argv(&[
            "brief",
            "--for",
            "smooth whip transition between two scenes",
        ]))
        .unwrap();
        let got = ids(&v);
        assert!(got.contains(&"transitions".to_string()), "{got:?}");
        assert!(
            v["corpus"].get("motion").is_some(),
            "motion slice for a whip"
        );
        assert!(size(&v) <= DEFAULT_LIMIT, "{}", size(&v));
    }

    #[test]
    fn a_brief_that_names_a_score_and_recordings_requires_their_skills() {
        let got: Vec<&str> = required_by_words(
            "a launch film with a recorded orchestral score and recorded sound effects",
        )
        .into_iter()
        .map(|(id, _)| id)
        .collect();
        assert_eq!(got, vec!["sound-design", "beat-sync", "asset-legal"]);
        assert!(required_by_words("a quiet silent product reel").is_empty());
    }

    #[test]
    fn a_drone_flight_brief_reads_the_camera_skills() {
        let v = assemble(&argv(&[
            "brief",
            "--for",
            "a 60 second film: one continuous drone flight through a space world",
        ]))
        .unwrap();
        let got = ids(&v);
        assert!(got.contains(&"drone-flight".to_string()), "{got:?}");
        assert!(got.contains(&"camera-language".to_string()), "{got:?}");
    }

    #[test]
    fn a_headline_brief_reads_typography() {
        let v = assemble(&argv(&[
            "brief",
            "--for",
            "big headline title for the opener",
        ]))
        .unwrap();
        let got = ids(&v);
        assert!(
            got.contains(&"typography".to_string()) || got.contains(&"kinetic-type".to_string()),
            "{got:?}"
        );
    }

    #[test]
    fn tags_count_as_terms() {
        let v = assemble(&argv(&[
            "brief",
            "--for",
            "opening shot",
            "--tag",
            "colour",
        ]))
        .unwrap();
        assert!(ids(&v).contains(&"colour-system".to_string()));
        assert!(v["corpus"].get("colour").is_some());
    }

    #[test]
    fn default_brief_lists_every_match_and_trims_bodies_not_the_list() {
        let task = "transition camera 3d sound music colour palette layout frame type headline title motion whip cut push";
        let capped = assemble(&argv(&["brief", "--for", task])).unwrap();
        let full = assemble(&argv(&["brief", "--for", task, "--full"])).unwrap();
        assert_eq!(full["cap"], "none");
        // The list is the same in both: trimming never drops a skill.
        assert_eq!(ids(&capped), ids(&full));
        assert!(capped["truncated"] == true || size(&capped) <= DEFAULT_LIMIT);
        assert!(size(&capped) <= size(&full));
        assert!(size(&capped) <= DEFAULT_LIMIT + 2 * 1024, "{}", size(&capped));
    }

    #[test]
    fn a_trimmed_brief_still_lists_every_selected_skill_and_says_what_it_trimmed() {
        let v = assemble(&argv(&["brief", "--for", V7_TEXT])).unwrap();
        let got = ids(&v);
        for s in V7_SELECTED {
            assert!(got.contains(&s.to_string()), "{s} missing from {got:?}");
        }
        let trimmed: Vec<&str> = v["trimmed"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t["id"].as_str())
            .collect();
        for id in &trimmed {
            assert!(got.contains(&id.to_string()), "{id} trimmed but not listed");
        }
    }

    #[test]
    fn the_same_input_gives_the_same_bytes() {
        let a = assemble(&argv(&[
            "brief",
            "--for",
            "smooth whip transition",
            "--tag",
            "motion",
        ]))
        .unwrap();
        let b = assemble(&argv(&[
            "brief",
            "--for",
            "smooth whip transition",
            "--tag",
            "motion",
        ]))
        .unwrap();
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        );
    }

    #[test]
    fn a_missing_task_is_a_usage_error() {
        let err = assemble(&argv(&["brief"])).unwrap_err();
        assert_eq!(err["error"]["code"], "usage");
    }

    #[test]
    fn tokens_are_capped_and_say_so() {
        let mut p = std::env::temp_dir();
        p.push(format!("kinema-brief-tokens-{}.md", std::process::id()));
        fs::write(&p, "é".repeat(TOKENS_CAP)).unwrap();
        let path = p.to_string_lossy().to_string();
        let v = assemble(&argv(&["brief", "--for", "a title", "--tokens", &path])).unwrap();
        let _ = fs::remove_file(&p);
        assert_eq!(v["tokens"]["truncated"], true);
        assert!(v["tokens"]["text"].as_str().unwrap().len() <= TOKENS_CAP);
    }

    #[test]
    fn markdown_has_the_sections_an_agent_scans_for() {
        let md = markdown(&argv(&["brief", "--for", "smooth whip transition"])).unwrap();
        for heading in ["# kin brief", "## Banned unless justified", "## Corpus"] {
            assert!(md.contains(heading), "missing {heading}");
        }
    }

    /// The v7 film's brief, as it was written. Its words must pull every skill the v7 brief
    /// missed, and keep the ten it had.
    const V7_TEXT: &str = "a 90 second cinematic launch film for Kinema: one continuous 3D drone flight through a space world (the Moon, a star map, Earth), extruded metal 3D type, flat 2D motion graphics joined by camera transitions through screens, licensed free 3D models of an alien mothership and fighters attacking Earth, Earth exploding into debris toward the camera and a cut to the title, two recorded orchestral music cues joined on a hit, recorded sound effects";

    /// The ten the v7 brief selected, then the twelve it missed.
    const V7_SELECTED: [&str; 22] = [
        "craft-contract",
        "agent-tells",
        "drone-flight",
        "kinetic-type",
        "sound-design",
        "beat-sync",
        "asset-legal",
        "typography",
        "motion-curves",
        "motion-direction",
        "transitions",
        "camera-language",
        "3d-stage",
        "3d-asset-craft",
        "asset-direction",
        "story-first",
        "taste-calibration",
        "colour-pipeline",
        "motion-moves",
        "shot-composition",
        "critique",
        "polish-pass",
    ];

    #[test]
    fn teardown_skills_come_only_from_their_own_words() {
        let v = assemble(&argv(&["brief", "--for", "a mocap walk retargeted onto our rig, then a match cut with a zoom punch"])).unwrap();
        let got = ids(&v);
        for s in ["mocap-retarget-to-rig", "match-cut-centre-lock", "tile-zoom-punch"] {
            assert!(got.contains(&s.to_string()), "{s} missing from {got:?}");
        }
        let plain = ids(&assemble(&argv(&["brief", "--for", "a slow camera move with one cut"])).unwrap());
        assert!(!plain.iter().any(|s| s == "camera-speed-hump" || s == "match-cut-centre-lock"), "{plain:?}");
    }

    #[test]
    fn the_v7_brief_selects_every_skill_it_missed() {
        let v = assemble(&argv(&["brief", "--for", V7_TEXT])).unwrap();
        let got = ids(&v);
        for s in V7_SELECTED {
            assert!(got.contains(&s.to_string()), "{s} missing from {got:?}");
        }
        assert_eq!(v["film"], true);
        assert!(size(&v) <= DEFAULT_LIMIT + 2 * 1024, "{}", size(&v));
    }

    #[test]
    fn a_film_of_twenty_seconds_or_more_always_carries_the_film_set() {
        for task in ["a 20 second title card", "a 36s opener", "a 2 min explainer of the engine", "a launch"] {
            let v = assemble(&argv(&["brief", "--for", task])).unwrap();
            let got = ids(&v);
            for s in ["craft-contract", "agent-tells", "story-first", "taste-calibration", "critique", "polish-pass"] {
                assert!(got.contains(&s.to_string()), "{task}: {s} missing from {got:?}");
            }
        }
        // A short piece that is not a film carries only the always set.
        let short = assemble(&argv(&["brief", "--for", "a 5 second button hover"])).unwrap();
        assert!(!ids(&short).contains(&"polish-pass".to_string()));
        assert_eq!(short["film"], false);
    }

    #[test]
    fn the_selection_table_points_only_at_skills_and_sections_that_exist() {
        let sel = kinema_taste::selection();
        for g in &sel.groups {
            for id in &g.skills {
                assert!(kinema_taste::skill(id).is_some(), "table names missing skill {id}");
            }
            if let Some(sec) = &g.section {
                assert!(kinema_taste::corpus_section(sec).is_some(), "no corpus section {sec}");
            }
        }
        for id in sel.always.iter().chain(&sel.film_always) {
            assert!(kinema_taste::skill(id).is_some(), "lead names missing skill {id}");
        }
    }
}
