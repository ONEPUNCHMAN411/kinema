//! `kin audio cue --events`: place cues on the picture's events, not on luminance peaks.
//!
//! The motion path of `kin audio cue` reads a series of per-frame energy and puts a sound wherever
//! the picture got brighter. That is how v3 got two effects on nothing at all and no tick when five
//! lines typed: brightness is not an event. This module is the other path. It reads `kin events`
//! (the same file the `CUE-ALIGN` gate reads) and places each sound on a moment that exists:
//!
//! - a **cut** gets a hit — an impact or a whoosh, chosen by the cut's energy at that frame, so the
//!   loudest joins get the impacts and the quieter ones the transitions;
//! - a **type arrival** gets a tick, one per text block rather than one per character, and never
//!   two inside [`TICK_GAP_S`] of each other;
//! - one **riser** leads the last cut, and its head is trimmed so the rise lands on the cut rather
//!   than before it. The lead is capped at two seconds, which is exactly what `CUE-ALIGN` allows.
//!
//! Placement is by construction inside the gate's tolerance: a hit lands on the cut's own time and
//! a tick on the arrival's own frame, so the tolerance is not what makes this pass — the times are.
//! The planner is pure and unit-tested; the command only adds files to it.
//!
//! Two reasons a placement can still sit outside the window, and both are reported rather than
//! smoothed:
//!
//! - a role has no usable file in the pool, so the cut is left silent (`missing_roles`);
//! - a pool file is not an asset in the document, so it cannot be placed as a layer without
//!   registering it first (`unregistered`).

use kinema_audio::pick::PickRole;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::{audio_in_dir, flag_f64, get, io_err, load_audio_any, usage, Project, R};

/// Seconds between two ticks. A tick per character reads as a machine gun; one per line reads as a
/// typewriter, which is the sound the picture is making.
pub const TICK_GAP_S: f64 = 0.30;

/// The most ticks one film gets, so a screen full of small type cannot turn the mix into a rattle.
pub const MAX_TICKS: usize = 90;

/// Seconds a hit may trail its cut, mirroring `kinema_checks::cue::CUT_SLACK_FRAMES` at 60 fps. The
/// placer does not use this slack (it lands on the frame); it is here so the report can say whether
/// a placement would pass.
pub const HIT_SLACK_S: f64 = 8.0 / 60.0;

/// Seconds a riser may lead its cut, mirroring `kinema_checks::cue::RISER_LEAD_S`. A longer lead
/// would be reported by the gate, so the head of the source is trimmed to this.
pub const RISER_LEAD_S: f64 = 2.0;

/// The loudness each role is placed at, in LUFS: the same table `kin audio master` mixes to, so a
/// cue sheet and a document mix describe one balance. A hit sits 9 LU above a tick because that is
/// the distance the role table asks for, and the difference is what keeps the arrangement from
/// flattening once every event has a sound.
pub fn role_lufs(role: PickRole) -> f64 {
    match role {
        PickRole::Impact => -18.0,
        PickRole::Whoosh => -24.0,
        PickRole::Riser => -25.0,
        PickRole::Tick => -27.0,
        PickRole::Bed => -30.0,
    }
}

/// One sound on the timeline, with the reason it exists.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub at: f64,
    pub role: PickRole,
    pub why: String,
}

/// Knobs the planner reads, so tests can set them without a command line.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub tick_gap: f64,
    pub max_ticks: usize,
    pub riser_lead: f64,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            tick_gap: TICK_GAP_S,
            max_ticks: MAX_TICKS,
            riser_lead: RISER_LEAD_S,
        }
    }
}

/// What a pool of files can cover.
pub struct Pool {
    pub by_role: Vec<(PickRole, Vec<PathBuf>)>,
    pub flat: Vec<PathBuf>,
    pub vetted: BTreeMap<&'static str, usize>,
    pub unvetted: Vec<Value>,
    pub missing: Vec<&'static str>,
}

impl Pool {
    pub fn files(&self, role: PickRole) -> &[PathBuf] {
        self.by_role
            .iter()
            .find(|(r, _)| *r == role)
            .map(|(_, f)| f.as_slice())
            .unwrap_or(&[])
    }

    pub fn roles(&self) -> Vec<PickRole> {
        self.by_role
            .iter()
            .filter(|(_, files)| !files.is_empty())
            .map(|(r, _)| *r)
            .collect()
    }
}

/// Load a pool: one folder per role, or a flat folder used for every role. A file only fills a role
/// its own measurements pass; the best-scoring file is used and named when nothing passes.
pub fn load_pool(pool: Option<&Path>) -> Result<Pool, Value> {
    let flat: Vec<PathBuf> = match pool {
        Some(dir) => audio_in_dir(dir)?,
        None => Vec::new(),
    };
    // One folder per role, or a flat folder graded per role: a pack of effects with every file in
    // one place still fills the roles its measurements pass, which is how most libraries arrive.
    let mut by_role: Vec<(PickRole, Vec<PathBuf>)> = Vec::new();
    for role in [
        PickRole::Impact,
        PickRole::Tick,
        PickRole::Whoosh,
        PickRole::Riser,
    ] {
        let files = match pool {
            Some(dir) => {
                let sub = dir.join(role.name());
                if sub.is_dir() {
                    audio_in_dir(&sub)?
                } else {
                    flat.clone()
                }
            }
            None => Vec::new(),
        };
        by_role.push((role, files));
    }

    let mut vetted = BTreeMap::<&'static str, usize>::new();
    let mut unvetted = Vec::new();
    for (role, files) in by_role.iter_mut() {
        if files.is_empty() {
            continue;
        }
        let mut passing = Vec::new();
        let mut best: Option<(f64, PathBuf, Vec<&'static str>)> = None;
        for file in files.iter() {
            let Ok(wav) = load_audio_any(file) else {
                continue;
            };
            let checks = kinema_audio::pick::grade(&wav, *role);
            let ok = checks.iter().all(|c| c.pass);
            let share = kinema_audio::pick::score(&checks);
            if ok {
                passing.push(file.clone());
            } else if best.as_ref().map(|(s, _, _)| share > *s).unwrap_or(true) {
                let failed = checks.iter().filter(|c| !c.pass).map(|c| c.name).collect();
                best = Some((share, file.clone(), failed));
            }
        }
        if !passing.is_empty() {
            vetted.insert(role.name(), passing.len());
            *files = passing;
        } else if let Some((share, file, failed)) = best {
            unvetted.push(json!({
                "role": role.name(),
                "file": file.display().to_string(),
                "score": (share * 100.0).round() / 100.0,
                "failed": failed,
            }));
            *files = vec![file];
        }
    }
    let missing: Vec<&'static str> = by_role
        .iter()
        .filter(|(_, files)| files.is_empty())
        .map(|(role, _)| role.name())
        .collect();
    Ok(Pool {
        by_role,
        flat,
        vetted,
        unvetted,
        missing,
    })
}

/// The energy at a frame, when the events file carries the series.
fn energy_at(events: &Value, frame: i64) -> f64 {
    events
        .get("energy")
        .and_then(Value::as_array)
        .and_then(|series| {
            if frame < 0 {
                None
            } else {
                series.get(frame as usize).and_then(Value::as_f64)
            }
        })
        .unwrap_or(0.0)
}

fn f64_at(value: &Value, key: &str) -> f64 {
    value.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Every placement the event stream asks for. Pure: same events and options, same sheet.
pub fn plan(events: &Value, roles: &[PickRole], opts: &Options) -> Vec<Placement> {
    let mut out = Vec::new();
    let has = |role: PickRole| roles.contains(&role);

    // Cuts. The louder half of the joins takes the hit; the rest take the transition, which is how
    // an editor picks between them: the crash lands on the biggest change, the whip carries the
    // ones that just move.
    let mut cuts: Vec<(f64, i64, String)> = events
        .get("cuts")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|cut| {
                    let from = cut.get("from").and_then(Value::as_str).unwrap_or("?");
                    let to = cut.get("to").and_then(Value::as_str).unwrap_or("?");
                    // The entry is where the new shot is on screen, which is where a hit lands and
                    // what the gate grades; the midpoint is where the transition is half done. An
                    // older events file without `entry_t` falls back to the midpoint.
                    let at = cut
                        .get("entry_t")
                        .and_then(Value::as_f64)
                        .unwrap_or_else(|| f64_at(cut, "t"));
                    let frame = cut
                        .get("entry_frame")
                        .and_then(Value::as_i64)
                        .unwrap_or_else(|| cut.get("frame").and_then(Value::as_i64).unwrap_or(0));
                    (at, frame, format!("{from} to {to}"))
                })
                .collect()
        })
        .unwrap_or_default();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));

    if !cuts.is_empty() && (has(PickRole::Impact) || has(PickRole::Whoosh)) {
        let mut by_energy: Vec<usize> = (0..cuts.len()).collect();
        by_energy.sort_by(|a, b| {
            energy_at(events, cuts[*b].1).total_cmp(&energy_at(events, cuts[*a].1))
        });
        let loud = if has(PickRole::Whoosh) {
            cuts.len().div_ceil(2)
        } else {
            cuts.len()
        };
        let mut role_of = vec![PickRole::Whoosh; cuts.len()];
        for (rank, index) in by_energy.iter().enumerate() {
            role_of[*index] = if rank < loud && has(PickRole::Impact) {
                PickRole::Impact
            } else if has(PickRole::Whoosh) {
                PickRole::Whoosh
            } else {
                PickRole::Impact
            };
        }
        for (i, (t, _frame, what)) in cuts.iter().enumerate() {
            out.push(Placement {
                at: (*t * 1000.0).round() / 1000.0,
                role: role_of[i],
                why: format!("the cut from {what} at {t:.2} s"),
            });
        }
    }

    // Type arrivals: one tick per block, on the frame the block first appears.
    if has(PickRole::Tick) {
        let mut blocks: BTreeMap<String, (f64, bool)> = BTreeMap::new();
        if let Some(list) = events.get("arrivals").and_then(Value::as_array) {
            for arrival in list {
                let t = f64_at(arrival, "t");
                let block = arrival
                    .get("block")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let small = arrival
                    .get("small")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                // The first frame of a block is the arrival; the rest are the same line typing.
                let entry = blocks.entry(block).or_insert((t, small));
                if t < entry.0 {
                    entry.0 = t;
                }
                entry.1 = entry.1 && small;
            }
        }
        let mut times: Vec<(f64, bool)> = blocks.into_values().collect();
        times.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut last = f64::NEG_INFINITY;
        for (t, small) in times {
            if small || out.len() >= opts.max_ticks {
                continue;
            }
            if t - last < opts.tick_gap {
                continue;
            }
            last = t;
            out.push(Placement {
                at: (t * 1000.0).round() / 1000.0,
                role: PickRole::Tick,
                why: format!("type arriving at {t:.2} s"),
            });
        }
    }

    // One riser into the last cut. Its peak is its end, so the start is the cut minus the lead, and
    // the lead never runs past what the gate allows.
    if has(PickRole::Riser) {
        if let Some((t, _frame, what)) = cuts.last() {
            let lead = opts.riser_lead.clamp(0.3, RISER_LEAD_S).min(*t);
            if lead >= 0.3 {
                out.push(Placement {
                    at: ((t - lead) * 1000.0).round() / 1000.0,
                    role: PickRole::Riser,
                    why: format!("a rise into the cut from {what} at {t:.2} s"),
                });
            }
        }
    }

    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

/// A pool file's asset id: the document names an asset after its file stem, so that is the link
/// between a folder of wavs and the document that can hold them.
fn stem_id(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}

pub fn cmd(argv: &[String]) -> R {
    let usage_line = "kin audio cue --events <events.json> --pool <dir> [--project <dir>] [--duration <s>] [--bed <wav>] [--min-gap <s>] [-o sheet.json] [--ops ops.json]";
    let Some(events_path) = get(argv, "--events") else {
        return Err(usage(usage_line));
    };
    let path = PathBuf::from(events_path);
    let raw = fs::read_to_string(&path).map_err(|e| io_err(&path, &e))?;
    let events: Value = serde_json::from_str(&raw).map_err(|e| {
        json!({
            "ok": false,
            "error": {
                "code": "audio-bad-events",
                "message": format!("{} is not JSON: {e}", path.display()),
                "hint": "pass the file `kin events` writes; it carries cuts, arrivals, fps and duration",
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
            }
        })
    })?;
    if events.get("cuts").is_none() && events.get("arrivals").is_none() {
        return Err(usage(
            "the events file has neither cuts nor arrivals; `kin events --out` writes both",
        ));
    }

    let duration = flag_f64(argv, "--duration")?
        .or_else(|| events.get("duration").and_then(Value::as_f64))
        .filter(|d| *d > 0.0)
        .ok_or_else(|| usage("--duration <s> is required when the events file has no duration"))?;
    let fps = events.get("fps").and_then(Value::as_f64).unwrap_or(24.0).max(1.0);

    let pool = load_pool(get(argv, "--pool").map(Path::new))?;
    // Headroom kept for the film's own mix: a place setting sits a couple of LU under the targets
    // so the sum with the beds stays below the true-peak ceiling.
    let headroom = flag_f64(argv, "--headroom")?.unwrap_or(-2.0);
    let opts = Options {
        tick_gap: flag_f64(argv, "--min-gap")?.unwrap_or(TICK_GAP_S).max(0.05),
        max_ticks: MAX_TICKS,
        riser_lead: RISER_LEAD_S,
    };
    let roles = pool.roles();
    let placements = plan(&events, &roles, &opts);
    if placements.is_empty() {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "audio-no-events-to-cue",
                "message": "the event stream asks for no cue and the pool can fill no role",
                "hint": "check --pool: a role only fills from a file that passes `kin audio pick --role`",
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
                "roles_without_pool": pool.missing,
            }
        }));
    }

    // Which asset ids the document can hold, when a project is given. Without one, every stem is
    // assumed to be an asset; with one, a stem the document does not have is reported instead of
    // written into an op that would fail.
    let known: Option<std::collections::BTreeSet<String>> = match get(argv, "--project") {
        Some(_) => {
            let project = Project::open(argv)?;
            let doc = project.load()?;
            Some(doc.assets.keys().cloned().collect())
        }
        None => None,
    };

    let mut lengths: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    let mut played: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut cues = Vec::new();
    let mut ops = Vec::new();
    let mut unregistered = Vec::new();
    let mut covered_cuts = 0usize;
    // Coverage is measured against the entry, the same anchor the placement used.
    let cut_times: Vec<f64> = events
        .get("cuts")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|c| {
                    c.get("entry_t")
                        .and_then(Value::as_f64)
                        .unwrap_or_else(|| f64_at(c, "t"))
                })
                .collect()
        })
        .unwrap_or_default();

    for (index, placement) in placements.iter().enumerate() {
        let files = pool.files(placement.role);
        let file: Option<PathBuf> = if files.is_empty() {
            pool.flat.first().cloned()
        } else {
            let n = played.entry(placement.role.name()).or_insert(0);
            let pick = files[*n % files.len()].clone();
            *n += 1;
            Some(pick)
        };
        let Some(file) = file else {
            continue;
        };
        let id = stem_id(&file);
        if let Some(known) = &known {
            if !known.contains(&id) {
                unregistered.push(json!({
                    "file": file.display().to_string(),
                    "asset": id,
                    "why": "the document has no asset with this name, so the layer cannot reference it",
                }));
                continue;
            }
        }
        if !lengths.contains_key(&id) {
            let wav = load_audio_any(&file).ok();
            let len = wav.as_ref().map(|w| w.duration()).unwrap_or(0.0);
            let lufs = wav
                .as_ref()
                .and_then(kinema_audio::master::cue_loudness)
                .unwrap_or(role_lufs(placement.role));
            lengths.insert(id.clone(), (len, lufs));
        }
        let (len, lufs) = *lengths.get(&id).unwrap_or(&(0.0, 0.0));
        if len <= 0.0 {
            continue;
        }
        // Place at the role's loudness: the file's own measured level is what it is, so the gain
        // is the difference, clamped to a range a limiter can still work with.
        // The role's loudness, then the film's headroom, so a cue sheet added to a project that is
        // already mixed does not push the timeline's peak past the ceiling.
        let gain_db = ((role_lufs(placement.role) - lufs) * 10.0).round() / 10.0;
        let gain_db = (gain_db + headroom).clamp(-36.0, 6.0);

        // A riser peaks at its end, so only its last `lead` seconds play: the head is trimmed away
        // and the peak lands on the cut. Everything else plays whole.
        let (offset, played_s) = if placement.role == PickRole::Riser {
            let lead = RISER_LEAD_S.min(len);
            ((len - lead).max(0.0), lead)
        } else {
            (0.0, len)
        };
        let at = (placement.at * 1000.0).round() / 1000.0;
        let mut cue = json!({
            "file": file.display().to_string(),
            "role": placement.role.name(),
            "at": at,
            "rate": 1.0,
            "send": 0.25,
            "why": placement.why,
        });
        if offset > 0.005 {
            cue["trim"] = json!([
                (offset * 1000.0).round() / 1000.0,
                (len * 1000.0).round() / 1000.0
            ]);
        }
        cues.push(cue);

        let layer_id = format!("cue-{}-{}", placement.role.name(), index + 1);
        let mut layer = json!({
            "id": layer_id,
            "kind": "audio",
            "start": at,
            "duration": (played_s * 1000.0).round() / 1000.0,
            "transform": {},
            "opacity": 1.0,
            "blend": "normal",
            "source": id,
            "audio": {
                "role": "sfx",
                "cue": placement.role.name(),
                "offset": (offset * 1000.0).round() / 1000.0,
                "gain_db": gain_db,
                "fade_in": 0.03,
                "fade_out": 0.03,
            },
        });
        if layer["duration"].as_f64().unwrap_or(0.0) <= 0.0 {
            layer["duration"] = json!(0.05);
        }
        let comp = get(argv, "--comp").unwrap_or("main").to_string();
        ops.push(json!({
            "op": "insert-layer",
            "comp": comp,
            "layer": layer,
            "reason": format!("{}: {}", placement.why, placement.role.name()),
        }));
        if cut_times
            .iter()
            .any(|t| (t - placement.at).abs() <= HIT_SLACK_S)
        {
            covered_cuts += 1;
        }
    }

    // The bed, when one is given: one continuous layer with the film's own boundaries.
    let mut bed_report = Value::Null;
    if let Some(file) = get(argv, "--bed") {
        let from = flag_f64(argv, "--bed-from")?.unwrap_or(0.0).max(0.0);
        let len = load_audio_any(Path::new(file))
            .map(|w| w.duration())
            .unwrap_or(0.0);
        let played_s = duration.min((len - from).max(0.0));
        if len > 0.0 && played_s > 0.0 {
            let at = 0.0;
            cues.push(json!({
                "file": file,
                "role": "bed",
                "at": at,
                "trim": [(from * 1000.0).round() / 1000.0, ((from + played_s) * 1000.0).round() / 1000.0],
                "send": 0.1,
                "why": "the bed under the film",
            }));
            let id = stem_id(Path::new(file));
            if known.as_ref().map(|k| k.contains(&id)).unwrap_or(true) {
                ops.push(json!({
                    "op": "insert-layer",
                    "comp": get(argv, "--comp").unwrap_or("main"),
                    "layer": {
                        "id": format!("bed-{id}"),
                        "kind": "audio",
                        "start": at,
                        "duration": (played_s * 1000.0).round() / 1000.0,
                        "transform": {},
                        "opacity": 1.0,
                        "blend": "normal",
                        "source": id,
                        "audio": { "role": "bed", "cue": "bed", "offset": (from * 1000.0).round() / 1000.0, "gain_db": -10.0, "fade_in": 0.2, "fade_out": 0.4 },
                    },
                    "reason": "the bed under the film, from the cue sheet",
                }));
            }
            bed_report = json!({ "file": file, "from_s": from, "played_s": (played_s * 1000.0).round() / 1000.0 });
        }
    }

    let sheet = json!({
        "duration_s": (duration * 1000.0).round() / 1000.0,
        "cues": cues,
        "bed": Value::Null,
    });
    let mut report = json!({
        "ok": true,
        "source": path.display().to_string(),
        "mode": "events",
        "fps": fps,
        "placements": placements.len(),
        "cues": sheet["cues"].as_array().map(|c| c.len()).unwrap_or(0),
        "cuts": cut_times.len(),
        "cuts_cued": covered_cuts.min(cut_times.len()),
        "by_role": {
            "impact": placements.iter().filter(|p| p.role == PickRole::Impact).count(),
            "whoosh": placements.iter().filter(|p| p.role == PickRole::Whoosh).count(),
            "tick": placements.iter().filter(|p| p.role == PickRole::Tick).count(),
            "riser": placements.iter().filter(|p| p.role == PickRole::Riser).count(),
        },
        "vetted": pool.vetted,
        "unvetted": pool.unvetted,
        "roles_without_pool": pool.missing,
        "unregistered": unregistered,
        "bed": bed_report,
        "how": "cuts take a hit on the cut's own time (impacts on the louder half, whooshes elsewhere); each text block takes one tick on its first frame; one riser leads the last cut with its head trimmed to a two second lead",
    });

    if let Some(out) = get(argv, "-o").or_else(|| get(argv, "--out")) {
        let out = PathBuf::from(out);
        if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
        }
        fs::write(
            &out,
            format!("{}\n", serde_json::to_string_pretty(&sheet).unwrap_or_default()),
        )
        .map_err(|e| io_err(&out, &e))?;
        report["sheet"] = json!(out.display().to_string());
    }
    if let Some(out) = get(argv, "--ops") {
        let out = PathBuf::from(out);
        if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
        }
        fs::write(
            &out,
            format!("{}\n", serde_json::to_string_pretty(&ops).unwrap_or_default()),
        )
        .map_err(|e| io_err(&out, &e))?;
        report["ops"] = json!({ "file": out.display().to_string(), "count": ops.len() });
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events() -> Value {
        json!({
            "fps": 60.0,
            "duration": 12.0,
            "cuts": [
                { "t": 3.5, "frame": 210, "from": "beat1", "to": "beat2" },
                { "t": 8.5, "frame": 510, "from": "beat2", "to": "beat3" },
            ],
            "arrivals": [
                { "t": 1.0, "frame": 60, "block": "line-a", "text": "k", "small": false },
                { "t": 1.05, "frame": 63, "block": "line-a", "text": "ki", "small": false },
                { "t": 1.1, "frame": 66, "block": "line-a", "text": "kin", "small": false },
                { "t": 2.0, "frame": 120, "block": "line-b", "text": "film", "small": false },
                { "t": 2.05, "frame": 123, "block": "line-c", "text": "too soon", "small": false },
                { "t": 4.0, "frame": 240, "block": "tag", "text": "v4", "small": true },
            ],
            "energy": vec![0.0; 720],
        })
    }

    #[test]
    fn hits_land_on_the_cut_itself() {
        let plan = plan(
            &events(),
            &[PickRole::Impact, PickRole::Whoosh],
            &Options::default(),
        );
        let hits: Vec<&Placement> = plan
            .iter()
            .filter(|p| matches!(p.role, PickRole::Impact | PickRole::Whoosh))
            .collect();
        assert_eq!(hits.len(), 2, "{plan:#?}");
        assert!((hits[0].at - 3.5).abs() < 1e-9);
        assert!((hits[1].at - 8.5).abs() < 1e-9);
    }

    #[test]
    fn a_tick_per_block_on_the_block_s_first_frame_and_none_for_small_type() {
        let plan = plan(&events(), &[PickRole::Tick], &Options::default());
        let ticks: Vec<f64> = plan.iter().map(|p| p.at).collect();
        // `line-a` once at 1.0, `line-b` at 2.0, `line-c` dropped (0.05 s after line-b), the small
        // tag has no tick at all.
        assert_eq!(ticks, vec![1.0, 2.0], "{plan:#?}");
    }

    #[test]
    fn the_riser_leads_the_last_cut_and_never_past_the_gate_s_two_seconds() {
        let plan = plan(&events(), &[PickRole::Riser], &Options::default());
        assert_eq!(plan.len(), 1);
        assert!((plan[0].at - (8.5 - 2.0)).abs() < 1e-9, "{plan:#?}");
        assert!(plan[0].at >= 8.5 - RISER_LEAD_S - 1e-9);
    }

    #[test]
    fn a_riser_near_the_head_does_not_start_before_zero() {
        let mut ev = events();
        ev["cuts"] = json!([{ "t": 0.5, "frame": 30, "from": "a", "to": "b" }]);
        let plan = plan(&ev, &[PickRole::Riser], &Options::default());
        assert_eq!(plan.len(), 1);
        assert!(plan[0].at >= 0.0, "{plan:#?}");
    }

    #[test]
    fn without_a_hit_role_the_join_is_left_alone_rather_than_cued_with_a_tick() {
        let plan = plan(&events(), &[PickRole::Tick], &Options::default());
        assert!(plan.iter().all(|p| p.role == PickRole::Tick));
    }

    #[test]
    fn every_cut_the_pool_can_cover_gets_a_cue() {
        let ev = events();
        let plan = plan(
            &ev,
            &[PickRole::Impact, PickRole::Whoosh],
            &Options::default(),
        );
        for cut in ev["cuts"].as_array().unwrap() {
            let t = cut["t"].as_f64().unwrap();
            assert!(
                plan.iter()
                    .any(|p| (p.at - t).abs() <= HIT_SLACK_S && p.role != PickRole::Tick),
                "no hit for the cut at {t}: {plan:#?}"
            );
        }
    }

    #[test]
    fn the_louder_cut_takes_the_impact() {
        let mut ev = events();
        let mut energy = vec![0.0; 720];
        energy[510] = 1.0; // the cut at 8.5 s is the violent one
        ev["energy"] = json!(energy);
        let plan = plan(&ev, &[PickRole::Impact, PickRole::Whoosh], &Options::default());
        let hits: Vec<&Placement> = plan
            .iter()
            .filter(|p| matches!(p.role, PickRole::Impact | PickRole::Whoosh))
            .collect();
        let loud = hits.iter().find(|p| (p.at - 8.5).abs() < 1e-9).unwrap();
        assert_eq!(loud.role, PickRole::Impact, "{plan:#?}");
    }

    #[test]
    fn the_plan_is_sorted_and_free_of_duplicate_times_per_role() {
        let plan = plan(
            &events(),
            &[
                PickRole::Impact,
                PickRole::Whoosh,
                PickRole::Tick,
                PickRole::Riser,
            ],
            &Options::default(),
        );
        let mut times: Vec<f64> = plan.iter().map(|p| p.at).collect();
        let sorted = {
            let mut s = times.clone();
            s.sort_by(f64::total_cmp);
            s
        };
        assert_eq!(times, sorted);
        times.dedup();
        assert_eq!(times.len(), plan.len(), "{plan:#?}");
    }
}
