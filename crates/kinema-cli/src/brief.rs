//! `kin brief`: the context pack an agent reads before it starts a film task.
//!
//! The craft skills are only useful if the agent that makes the film reads them. This verb
//! picks the skills that match the task, adds the numeric corpus slices for the same tags,
//! and prints one deterministic pack. It always carries the two skills every film needs
//! (`craft-contract`, `agent-tells`) and a fixed list of things banned unless justified.
//!
//! Matching is plain keyword scoring over the task text and `--tag`s. A skill scores when a
//! term matches its id, tags, title, summary or trigger, and a few keywords point straight
//! at the skills they mean (a "whip" is a transition, a "headline" is typography). Ties are
//! broken by id, so the same input always gives the same bytes.

use super::{get, get_all, has, io_err, skills_for, usage, Project, R};
use kinema_taste::Skill;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Skills every brief carries, whatever the task says.
const ALWAYS: [&str; 2] = ["craft-contract", "agent-tells"];
/// Matched skills per brief, on top of the always set, unless `--full`.
const MATCH_CAP: usize = 6;
/// The default output budget. `--full` removes it.
const DEFAULT_LIMIT: usize = 20 * 1024;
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

/// Task words that point straight at the skills they mean.
fn group_targets(word: &str) -> &'static [&'static str] {
    match word {
        "transition" | "cut" | "whip" | "push" | "wipe" | "join" => {
            &["transitions", "motion-direction"]
        }
        "type" | "typography" | "headline" | "title" | "font" => &["typography", "kinetic-type"],
        "camera" | "3d" => &["camera-language", "3d-stage"],
        // A flight through a scene is a camera brief even when it never says "camera"
        // (the v6 film's brief said "drone flight" and was given no camera skill).
        "drone" | "flight" | "flythrough" | "fly" => &["drone-flight", "camera-language"],
        "sound" | "music" => &["sound-design"],
        "colour" | "color" | "palette" => &["colour-system"],
        "layout" | "frame" | "composition" => &["shot-composition"],
        "story" | "claim" | "proof" | "storyboard" | "animatic" | "script" | "beat" => {
            &["story-first"]
        }
        _ => &[],
    }
}

/// Corpus section a task word or tag asks for.
fn section_for(word: &str) -> Option<&'static str> {
    match word {
        "motion" | "timing" | "transition" | "whip" | "push" | "cut" | "ease" | "easing"
        | "move" | "duration" => Some("motion"),
        "colour" | "color" | "palette" => Some("colour"),
        "type" | "typography" | "font" | "caption" | "headline" | "title" => Some("type"),
        "camera" | "lens" | "focal" | "dolly" | "drone" | "flight" | "flythrough" => Some("camera"),
        "stage" | "3d" | "scene" => Some("stage"),
        "sound" | "music" | "audio" | "sfx" | "mix" => Some("sound"),
        _ => None,
    }
}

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

/// How well one skill matches the terms. Zero means it does not match at all.
fn score(s: &Skill, terms: &BTreeSet<String>, targets: &BTreeSet<&str>) -> u32 {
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

/// The matched skills, best first, ties broken by id. The always set is left out.
fn select<'a>(
    all: &'a [Skill],
    terms: &BTreeSet<String>,
    targets: &BTreeSet<&str>,
    full: bool,
) -> Vec<(&'a Skill, u32)> {
    let mut scored: Vec<(&Skill, u32)> = all
        .iter()
        .filter(|s| !ALWAYS.contains(&s.id.as_str()))
        .map(|s| (s, score(s, terms, targets)))
        .filter(|(_, n)| *n > 0)
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.id.cmp(&b.0.id)));
    if !full {
        scored.truncate(MATCH_CAP);
    }
    scored
}

fn skill_json(s: &Skill, selected: &str, score: u32) -> Value {
    json!({
        "id": s.id,
        "title": s.title,
        "version": s.version,
        "licence": s.licence,
        "selected": selected,
        "score": score,
        "trigger": s.trigger,
        "procedure": s.procedure,
        "tables": s.tables,
        "anti_patterns": s.anti_patterns,
        "asserts": s.asserts,
    })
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

    let mut terms: BTreeSet<String> = words(task).into_iter().collect();
    for t in &tags {
        terms.extend(words(t));
    }
    let mut targets: BTreeSet<&str> = BTreeSet::new();
    for t in &terms {
        targets.extend(group_targets(t).iter().copied());
    }

    let always_skills: Vec<&Skill> = ALWAYS
        .iter()
        .filter_map(|id| all.iter().find(|s| s.id == *id))
        .collect();
    let matched = select(&all, &terms, &targets, full);

    // Corpus slices for the task words first; the tags of the skills that are chosen add more
    // below, one section at a time, while the budget allows.
    let slice_of =
        |name: &str| kinema_taste::corpus_section(name).map(|v| corpus_slice(name, v, full));
    let wanted: BTreeSet<&str> = terms.iter().filter_map(|t| section_for(t)).collect();
    let corpus: BTreeMap<&str, Value> = wanted
        .iter()
        .filter_map(|name| slice_of(name).map(|v| (*name, v)))
        .collect();

    let mut out = json!({
        "ok": true,
        "for": task,
        "tags": tags,
        "terms": terms,
        "cap": if full { "none".to_string() } else { format!("{MATCH_CAP} matched + always, {DEFAULT_LIMIT} bytes") },
        "truncated": false,
        "skills": [],
        "corpus": corpus,
        "banned_unless_justified": BANNED,
        "tip": "read every skill's trigger and anti_patterns before writing a beat; kin brief --markdown prints this as text",
    });
    if let Some(path) = get(argv, "--tokens") {
        out["tokens"] = tokens_json(path)?;
    }
    if full {
        for s in &always_skills {
            out["skills"]
                .as_array_mut()
                .expect("skills is an array")
                .push(skill_json(s, "always", 0));
        }
        for (s, n) in &matched {
            out["skills"]
                .as_array_mut()
                .expect("skills is an array")
                .push(skill_json(s, "match", *n));
        }
        return Ok(out);
    }
    // Default: take matched skills in rank order while the brief stays under the budget. A
    // skill that does not fit with its tables is kept without them; one that does not fit at
    // all is named in `dropped`, so an agent knows to ask for it.
    let mut dropped: Vec<Value> = Vec::new();
    // Always skills go in bare first, so the contract and the anti-tells are never crowded
    // out. Matched skills then take the budget in rank order, and the always tables come back
    // in last if there is room.
    for s in &always_skills {
        // The always skills go in compact: trigger, anti-patterns and asserts only. The matched
        // skills carry the procedures and tables the task needs, so they must not be crowded out.
        let mut bare = skill_json(s, "always", 0);
        bare["tables"] = json!([]);
        bare["procedure"] = json!([]);
        bare["tables_dropped"] = json!(true);
        out["skills"]
            .as_array_mut()
            .expect("skills is an array")
            .push(bare);
    }
    for (s, n) in &matched {
        if push_if_fits(&mut out, skill_json(s, "match", *n)) {
            continue;
        }
        let mut bare = skill_json(s, "match", *n);
        bare["tables"] = json!([]);
        bare["tables_dropped"] = json!(true);
        if !push_if_fits(&mut out, bare) {
            dropped.push(json!(s.id));
        }
    }
    for (i, s) in always_skills.iter().enumerate() {
        let with_tables = skill_json(s, "always", 0);
        let bare = out["skills"][i].clone();
        out["skills"][i] = with_tables;
        if size(&out) > DEFAULT_LIMIT {
            out["skills"][i] = bare;
        }
    }
    if !full {
        let mut extra: BTreeSet<&str> = BTreeSet::new();
        for (s, _) in &matched {
            if out["skills"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|k| k["id"] == s.id.as_str())
            {
                extra.extend(s.tags.iter().filter_map(|t| section_for(&norm(t))));
            }
        }
        for name in extra {
            if out["corpus"].get(name).is_some() {
                continue;
            }
            if let Some(v) = slice_of(name) {
                out["corpus"][name] = v;
                if size(&out) > DEFAULT_LIMIT {
                    out["corpus"]
                        .as_object_mut()
                        .expect("corpus is an object")
                        .remove(name);
                }
            }
        }
    }
    let tables_left_out = out["skills"]
        .as_array()
        .expect("skills is an array")
        .iter()
        .any(|s| s["tables_dropped"] == true);
    out["truncated"] = json!(tables_left_out || !dropped.is_empty());
    if !dropped.is_empty() {
        out["dropped"] = json!(dropped);
    }
    Ok(out)
}

/// Append a skill to the brief if the brief stays under the default budget.
fn push_if_fits(out: &mut Value, skill: Value) -> bool {
    out["skills"]
        .as_array_mut()
        .expect("skills is an array")
        .push(skill);
    if size(out) <= DEFAULT_LIMIT {
        return true;
    }
    out["skills"]
        .as_array_mut()
        .expect("skills is an array")
        .pop();
    false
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
/// `--check` compares the stored one against this build, `--sign` owns a manual assert.
pub fn cmd(argv: &[String]) -> R {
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
    fn default_match_is_capped_and_full_is_not() {
        let task = "transition camera 3d sound music colour palette layout frame type headline title motion whip cut push";
        let capped = assemble(&argv(&["brief", "--for", task])).unwrap();
        let matched = capped["skills"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["selected"] == "match")
            .count();
        assert!(matched <= MATCH_CAP, "{matched}");
        assert!(size(&capped) <= DEFAULT_LIMIT, "{}", size(&capped));
        let full = assemble(&argv(&["brief", "--for", task, "--full"])).unwrap();
        assert_eq!(full["cap"], "none");
        assert!(size(&full) >= size(&capped));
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
}
