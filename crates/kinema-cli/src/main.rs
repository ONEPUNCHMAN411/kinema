#![recursion_limit = "512"]
//! `kin` — every surface is a tool call, a schema or a checkable result.
//!
//! Output is JSON on stdout for every verb. Failures print the same
//! `{code, message, hint, fix_op, doc}` envelope, so an agent never has to parse prose.

use kinema_checks as checks;
use kinema_deps as deps;
use kinema_doc::{schema, Doc, Op};
use kinema_raster as raster;
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod asset_providers;
mod assets;
mod audio_source;
mod agents;
mod brief;
mod requests;
mod studio;
mod preview;
mod cache;
mod compose;
mod events;
mod ref_cmd;
mod retime;
mod sim;
mod sound;
mod story_cmd;
mod blender;
mod ext;
mod learn;
mod asset_check;
mod asset_library;
mod blender_tools;
mod damage;
mod text_shape;
mod cue_events;
mod review;
mod qc;
mod vfx;
mod pass;
mod queue;
mod package;
mod look_cvd;
mod look_match;
mod color;
mod comp;
mod look_banding;
mod master;
mod strip;
mod transitions;
mod video;

type R = Result<Value, Value>;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Which tier draws frames.
///
/// `strict` is the CPU reference: bit-identical anywhere, and what every check and manifest
/// compares against. `gpu` draws the same layer pixels on the CPU but composites, mattes,
/// blurs and grades them on wgpu; the two agree to within a few levels, never exactly, so a
/// frame's cache key and every manifest name the tier it came from.
enum Tier {
    Strict,
    /// Boxed: a device holds every pipeline and texture pool, far larger than anything else
    /// in this enum.
    Gpu(Box<kinema_gpu::Gpu>),
}

impl Tier {
    /// Read `--tier`, creating the device once when the GPU tier is asked for.
    fn from_args(argv: &[String]) -> Result<Tier, Value> {
        match get(argv, "--tier").unwrap_or("strict") {
            "strict" | "cpu" => Ok(Tier::Strict),
            "gpu" => Tier::named("gpu"),
            other => Err(usage(&format!("--tier is strict or gpu, not `{other}`"))),
        }
    }

    /// A tier by name: what a manifest records, so verifying re-renders on the tier that
    /// drew the sequence.
    fn named(name: &str) -> Result<Tier, Value> {
        match name {
            "gpu" => kinema_gpu::Gpu::new()
                .map(|g| Tier::Gpu(Box::new(g)))
                .map_err(|e| json!({ "ok": false, "error": e.to_json() })),
            _ => Ok(Tier::Strict),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Tier::Strict => "strict",
            Tier::Gpu(_) => "gpu",
        }
    }

    /// The cache-key variant. The tier is part of a frame's identity because the two tiers
    /// agree only to within a few levels; a cached GPU frame must never answer a CPU render.
    fn variant(&self, scale: f64) -> String {
        format!("{}@{scale}", self.name())
    }

    fn frame(
        &self,
        doc: &Doc,
        comp: &str,
        frame: u32,
        scale: f64,
    ) -> Result<raster::RenderOutput, Value> {
        let out = match self {
            Tier::Strict => raster::render_frame(doc, comp, frame, scale),
            Tier::Gpu(g) => kinema_gpu::render_frame(g, doc, comp, frame, scale),
        };
        out.map_err(|e| json!({ "ok": false, "error": e.to_json() }))
    }

    fn pixels(
        &self,
        doc: &Doc,
        comp: &str,
        frame: u32,
        scale: f64,
    ) -> Result<raster::RenderOutput, Value> {
        let out = match self {
            Tier::Strict => raster::render_pixels(doc, comp, frame, scale),
            Tier::Gpu(g) => kinema_gpu::render_pixels(g, doc, comp, frame, scale),
        };
        out.map_err(|e| json!({ "ok": false, "error": e.to_json() }))
    }
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let pretty = has(&argv, "--pretty");
    if argv.get(1).map(String::as_str) == Some("report")
        && argv.first().map(String::as_str) == Some("skills")
        && has(&argv, "--markdown")
    {
        match brief::report_markdown(&argv) {
            Ok(text) => {
                print!("{text}");
                return;
            }
            Err(e) => {
                print_json(&e, pretty);
                std::process::exit(1);
            }
        }
    }
    if argv.first().map(String::as_str) == Some("brief") && has(&argv, "--markdown") {
        match brief::markdown(&argv) {
            Ok(text) => {
                print!("{text}");
                return;
            }
            Err(e) => {
                print_json(&e, pretty);
                std::process::exit(1);
            }
        }
    }
    match dispatch(&argv) {
        Ok(v) => {
            print_json(&project_fields(v, &argv), pretty);
        }
        Err(e) => {
            print_json(&e, pretty);
            std::process::exit(1);
        }
    }
}

/// `--fields a,b` keeps only the named top-level keys, for token economy. Errors are
/// never projected: an agent needs `code`, `hint` and `fix_op` whatever it asked for.
fn project_fields(v: Value, argv: &[String]) -> Value {
    let Some(spec) = get(argv, "--fields") else {
        return v;
    };
    let Value::Object(map) = v else { return v };
    let mut out = serde_json::Map::new();
    for key in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(value) = map.get(key) {
            out.insert(key.to_string(), value.clone());
        }
    }
    Value::Object(out)
}

fn print_json(v: &Value, pretty: bool) {
    let s = if pretty {
        serde_json::to_string_pretty(v).unwrap_or_else(|_| "{}".into())
    } else {
        serde_json::to_string(v).unwrap_or_else(|_| "{}".into())
    };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{s}");
}

fn dispatch(argv: &[String]) -> R {
    let verb = argv.first().map(String::as_str).unwrap_or("help");
    match verb {
        "capabilities" => Ok(capabilities()),
        "fonts" | "typefaces" => Ok(cmd_fonts()),
        "type" | "scale" => Ok(cmd_type(argv)),
        "typeface" => Ok(cmd_typeface(argv)),
        "palette" => cmd_palette(argv),
        "look" => cmd_look(argv),
        "look-cvd" => look_cvd::cmd(argv),
        "look-match" => look_match::cmd(argv),
        "look-banding" => look_banding::cmd(argv),
        "color" | "colour" => color::cmd(argv),
        "comp" => comp::cmd(argv),
        "sim" => sim::cmd(argv),
        "master" => master::cmd(argv),
        "skills" | "taste" => cmd_skills(argv),
        "requests" | "request" => requests::cmd(argv),
        "studio" => studio::cmd(argv),
        "preview" => preview::cmd(argv),
        "brief" => brief::cmd(argv),
        "corpus" => cmd_corpus(argv),
        "net" => cmd_net(argv),
        "schema" => Ok(schema::doc_schema()),
        "help" | "--help" | "-h" => Ok(help()),
        "version" | "--version" | "-V" => {
            Ok(json!({ "ok": true, "kin": VERSION, "schema": kinema_doc::model::SCHEMA_TAG }))
        }
        "new" => cmd_new(argv),
        "probe" => cmd_probe(argv),
        "eval" => cmd_eval(argv),
        "apply" => cmd_apply(argv),
        "render" => cmd_render(argv),
        "check" => cmd_check(argv),
        "events" => events::cmd(argv),
        "strip" => strip::cmd(argv),
        "review" => review::cmd(argv),
        "qc" => qc::cmd(argv),
        "vfx" => vfx::cmd(argv),
        "pass" => pass::cmd(argv),
        "rig" => blender_tools::rig(argv),
        "model" => blender_tools::model(argv),
        "blender" => blender::cmd(argv),
        "ext" | "extension" | "extensions" => ext::cmd(argv),
        "learn" | "learned" => learn::cmd(argv),
        "detail" => asset_check::cmd_detail(argv),
        "shape-text" => text_shape::cmd(argv),
        "credits" => cmd_credits(argv),
        "package" => package::cmd(argv),
        "log" => cmd_log(argv),
        "undo" => cmd_undo(argv),
        "verify" => cmd_verify(argv),
        "diff" => cmd_diff(argv),
        "asset" | "assets" => cmd_asset(argv),
        "license" | "licence" => assets::cmd_license(argv),
        "audio" => cmd_audio(argv),
        "template" | "templates" => cmd_template(argv),
        "moves" | "move" => cmd_moves(argv),
        "transitions" | "transition" => transitions::dispatch(argv),
        "story" => story_cmd::dispatch(argv),
        "animatic" => story_cmd::animatic(argv),
        "ref" => ref_cmd::cmd_ref(argv),
        "retime" => cmd_retime(argv),
        "compose" => compose::cmd_compose(argv),
        "camera" => cmd_camera(argv),
        "shape" => cmd_shape(argv),
        other => Err(not_implemented(other)),
    }
}

fn not_implemented(verb: &str) -> Value {
    let (hint, phase) = match verb {
        "assets" | "licence" | "license" => (
            "asset search, licence datablocks and credits land in P5",
            "P5",
        ),
        "audio" => (
            "`kin audio info <file.wav>` measures a file now; `hear`, `compare` and `mix` land in P5",
            "P5",
        ),
        "capture" => ("deterministic capture lands in P5", "P5"),
        "font" => (
            "bundled faces are read-only in this build; `kin fonts` lists them, and adding faces lands in P4",
            "P4",
        ),
        "palette from" => (
            "use `kin palette from <image.png>`; video input needs the media crate (P4)",
            "P4",
        ),
        "library" | "save" | "judge" => {
            ("the template library and the judge land in P5", "P5")
        }
        "mix" | "synth" => ("use `kin audio mix` and `kin audio synth`", "P5"),
        _ => ("run `kin capabilities` to see what this build can do", "P0"),
    };
    json!({
        "ok": false,
        "error": {
            "code": "not-implemented",
            "message": format!("`kin {verb}` is not in this build"),
            "hint": hint,
            "planned": phase,
            "fix_op": null,
            "doc": "docs/PLAN.md#plan",
            "verbs": ["capabilities", "fonts", "schema", "new", "probe", "apply", "render", "check", "credits", "log", "diff", "story", "animatic"],
        }
    })
}

fn capabilities() -> Value {
    json!({
        "ok": true,
        "kin": VERSION,
        "schema": kinema_doc::model::SCHEMA_TAG,
        "tiers": {
            "strict": { "available": true, "engine": "cpu", "guarantee": "bit-identical across machines" },
            "gpu": { "available": true, "engine": "wgpu", "select": "kin render --tier gpu", "requires": "a wgpu adapter; without one the command fails with gpu-unavailable and the strict tier renders the same frame", "guarantee": "matches the strict tier to within a few 8-bit levels, not bit-identical", "cache": "gpu frames are cached separately from strict frames" },
            "fast": { "available": false, "hint": "needs the GPU tier first" }
        },
        "verbs": [
            {"name": "capabilities", "summary": "what this build can do, machine-readable"},
            {"name": "schema", "summary": "JSON Schema for the document"},
            {"name": "new", "summary": "create a project: doc.json plus a journal", "args": ["<dir>", "--force"]},
            {"name": "probe", "summary": "resolved layers at a time", "args": ["--at <seconds>", "--comp <id>", "--layer <id>"]},
            {"name": "eval", "summary": "evaluate one expression against the document", "args": ["<expr>", "--at <seconds>", "--project <dir>"]},
            {"name": "apply", "summary": "apply typed ops, returning their inverses", "args": ["--ops <file|->", "--expect-version <n>", "--dry-run"]},
            {"name": "render", "summary": "render one frame to PNG, a PNG sequence with a hash manifest, or an MP4 (H.264 and AAC through Media Foundation on Windows, AV1 elsewhere) with the comp's audio layers mixed in; frames are cached by content hash", "args": ["--frame <n>", "--frames all|a-b", "-o <file.png|dir|file.mp4>", "--scale <f>", "--comp <id>", "--backend auto|mf|av1", "--bitrate-kbps <n>", "--audio mix|raw|none", "--target youtube|podcast|broadcast", "--tier strict|gpu", "--no-cache", "--cache-max-mb <n>"]},
            {"name": "check", "summary": "run craft detectors on every comp, or one with --comp (findings carry their comp id); LOOK-DRIFT measures a comp against its own look when it has one (set-prop comp:<id>/look); MOTION-KINK, MOTION-ABRUPT and the TRANS-* detectors read motion and joins between shots; LAYOUT-* grades type boxes against each other, the frame and the safe area; CAMERA-* reads the bake hashes and motion-manifest.json for frozen, linear, stepped and rolling moves; CUE-ALIGN and CUE-SILENT grade sound against the events; LIGHT-* grades a 3D scene's sky, sun, key and exposure", "args": ["--comp <id>", "--frame <n>", "--fix", "--max-steps <n>"]},
            {"name": "story", "summary": "the story layer: show the ordered beats, check them with the STORY-* detectors, or set, remove and move a beat as ops for kin apply (each beat has a one-sentence claim and a named proof)", "args": ["show", "check", "set <id> --role R --claim \"...\" --proof-kind K --proof \"what\" [--ref X] --start S --duration D [--comp C] [--note N] [--metaphor M] [--index N] [-o ops.json]", "remove <id> [-o ops.json]", "move <id> --to N [-o ops.json]"]},
            {"name": "animatic", "summary": "render the main comp at the midpoint of each beat and tile the frames in beat order into one contact-sheet PNG, with each beat's claim, proof and timing as JSON; a beat with nothing on screen yet is a grey placeholder", "args": ["--comp <id>", "--scale <f>", "-o <sheet.png>", "--tier strict|gpu"]},
            {"name": "events", "summary": "what the picture does, as data: every layer entry and exit with its frame, every cut where one shot leaves as another arrives (with the join midpoint, the incoming shot’s entry and the outgoing shot’s exit), every type arrival with its block, and one motion-energy value per frame; the output is a valid --motion file and a valid --events file for kin audio cue, so cue placement reads the document instead of a hand-made series", "args": ["--comp <id>", "--out <file.json>"]},
            {"name": "strip", "summary": "render the frames around one moment (--around seconds, --frames -12:12 offsets, --step frames) into one contact strip PNG, and report per-frame mean luminance, the largest step, flash (a luminance step above 0.25) and dead (flat-colour) frames", "args": ["--around <seconds>", "--comp <id>", "--frames a:b", "--step <n>", "--scale <f>", "--tier strict|gpu", "-o <file.png>"]},
            {"name": "review", "summary": "the whole film on one sheet: evenly spaced frames tiled in order, with each cell's frame and seconds as JSON, so a pass can be looked at instead of described", "args": ["--comp <id>", "--frames <n>", "--columns <n>", "--scale <f>", "-o <sheet.png>"]},
            {"name": "blender", "summary": "path-traced frames for a 3D beat through Cycles, built from the same assets/scenes/<name>.json spec the LIGHT-* gate checks: check finds Blender and its GPU backend, render writes a PNG sequence a video layer takes directly; an external dependency, not a bundled renderer", "args": ["check", "render --scene <spec.json> --out <dir> [--frames a:b] [--samples n]"]},
            {"name": "credits", "summary": "licence roll-up and release gate; --emit writes credits.json, credits.txt and end_slate_required", "args": ["--emit <dir>"]},
            {"name": "assets verify", "summary": "measure each asset: digest, decode, pixel size and cover scale per comp, alpha, blank frames, duplicates, licence, use; burned-in text, watermarks and NSFW are named as not measured", "args": ["[<asset-id>...]", "--min-width <n>", "--min-height <n>", "--need-alpha", "--max-duration <s>", "--project <dir>"]},
            {"name": "license", "summary": "show an asset's licence datablock in plain language, or set it through the journaled set-asset op; unknown SPDX ids are refused with the accepted list", "args": ["<asset-id>", "--spdx <id>", "--credit <text>", "--url <url>", "--author <name>", "--attribution-required"]},
            {"name": "asset add", "summary": "record an asset, its digest and its licence", "args": ["<file>", "--spdx <id>", "--source-url <url>", "--author <name>", "--kind <kind>", "--id <id>"]},
            {"name": "audio info", "summary": "measure a WAV: duration, sample peak, RMS, BS.1770 integrated LUFS, clipping, DC, silence; unmeasured quantities are named as such", "args": ["<file.wav|asset-id>", "--project <dir>"]},
            {"name": "audio hear", "summary": "one bounded bundle: true peak, per-second LUFS, LRA, bands, noise floor, hum, width, mono-compat, onsets; VAD, diarisation, words, tempo, key, sections, reverb are named as not measured", "args": ["<file.wav>"]},
            {"name": "audio fingerprint", "summary": "attack, centroid, slope, tonal/noise, glide, RT60, width, loudness, loopability; with --role, whether it fits the slot, in numbers", "args": ["<file.wav>", "--role riser|impact|transition|bed", "--beat-ms <n>"]},
            {"name": "audio compare", "summary": "loudness-matched, onset-aligned comparison of two sounds with a winner and why; --sheet writes labelled spectrograms", "args": ["<a.wav>", "<b.wav>", "--slot <role>", "--sheet <prefix>"]},
            {"name": "audio synth", "summary": "rights-clean riser, tick, impact or whoosh, deterministic from --seed", "args": ["riser|tick|impact|whoosh", "-o <out.wav>", "--duration <s>", "--hz <n>", "--from-hz <n>", "--to-hz <n>", "--seed <n>", "--bits 16|24|32"]},
            {"name": "audio mix", "summary": "dialogue to the target loudness, beds 6 LU under with ducking, 100 Hz high-pass, -1 dBTP limit; every change is reported", "args": ["--dialogue <wav>", "--bed <wav>", "--sfx <wav>[@seconds]", "--target youtube|podcast|broadcast", "-o <out.wav>"]},
            {"name": "assets audio search", "summary": "search real recorded sound anonymously (Openverse: CC0, CC BY, CC BY-SA; ND and NC refused with the reason on the item); reports the licence, the credit line and the anonymous quota", "args": ["\"<query>\"", "--limit <n>", "--from-file <response.json>"]},
            {"name": "assets audio pull", "summary": "fetch one item, decode it (symphonia, already in the tree), resample to 48 kHz with the engine's own sinc, pin the WAV with its sha256 and a record beside it, and optionally record it as a project asset with its licence", "args": ["--search <response.json>", "(--index <n> | --key <source:id>)", "--out <dir>", "--from-file <audio>", "--project <dir>", "--rate <hz>"]},
            {"name": "assets search", "summary": "search pictures and models by provider: polyhaven (CC0 hdri, texture, model), sketchfab (model; CC0 and CC BY only, NoAI refused, search needs no token), nasa (public-domain image); each item carries its licence verdict and any refusal reason", "args": ["--provider polyhaven|sketchfab|nasa", "--kind hdri|texture|model|image", "--query <q>", "--limit <n>", "--min-tris <n>", "--max-tris <n>"]},
            {"name": "assets pull", "summary": "fetch one item as <provider>:<id> into <project>/assets/<provider>/<id>/, through the net governor, and record it with kin asset add (spdx, author, source url, provider and id) plus a source.json beside it; a Sketchfab pull needs SKETCHFAB_TOKEN or ~/.kinema/sketchfab-token.txt and refuses non-CC0/CC BY and NoAI models", "args": ["<provider>:<id>", "--project <dir>", "--res 1k|2k|4k|8k", "--format glb|gltf|hdr|exr|jpg|png"]},
            {"name": "assets doctor", "summary": "which picture and model providers this build can use, their licence policy, and whether a Sketchfab token is present (true or false only; the value is never shown)", "args": []},
            {"name": "assets audio doctor", "summary": "whether this build can fetch sound, which optional keys are set (names only), the licence policy and the quota; --probe spends one anonymous search to check the endpoint", "args": ["--probe"]},
            {"name": "audio pick", "summary": "choose the sound for a role by measurement: octave shares (sub, body, click), attack, tail, centroid and its movement, internal range; the winner passes every check, otherwise the set is refused with the failing numbers", "args": ["--role impact|tick|whoosh|bed|riser", "<file>...", "--candidates <dir>"]},
            {"name": "audio cue", "summary": "place cues from the picture: --events reads `kin events` and puts a hit on each cut’s incoming frame (impacts on the louder half, whooshes elsewhere), one tick on each text block’s first frame, and one riser into the last cut with a two second lead, each at its role’s loudness from the master table, emitting the cue sheet and the insert-layer ops so CUE-ALIGN can pass by construction; --motion keeps the older luminance path (peaks, round-robin per role, trim and up to 5% speed)", "args": ["--events <events.json>", "--motion <motion.json>", "--pool <dir>", "--project <dir>", "--duration <s>", "--bed <wav>", "--bed-from <s>", "--min-gap <s>", "--headroom <db>", "-o <sheet.json>", "--ops <ops.json>"]},
            {"name": "audio master", "summary": "render a cue sheet with each cue set to its role's loudness (impact -18, whoosh -24, riser -25, tick -27, bed -30 LUFS), master to -16 LUFS (pass --lufs -14 for a platform that normalises to -14), limit true peaks at -1 dBTP only, and report LRA against a 6 LU gate with AUDIO-FLAT when the arrangement has no range", "args": ["--sheet <sheet.json>", "--in <mix.wav>", "--lufs <n>", "--min-lra <n>", "--rate <hz>", "-o <out.wav>", "--bits 16|24|32"]},
            {"name": "audio audit", "summary": "what one sound is wrong for, in the mix's vocabulary: AUDIO-FLAT, AUDIO-THIN, AUDIO-BEEP, AUDIO-DRY, each with the number that failed", "args": ["<file>..."]},
            {"name": "palette from", "summary": "extract roles from a PNG or brand colours in OKLab, gamut-mapped to Rec.709, every text pair proven", "args": ["<image.png>", "--colors '#a,#b'", "--scheme dark|light|auto", "--clusters <n>", "--accent <#hex>"]},
            {"name": "template save", "summary": "extract a layer into a template manifest, promoting literal text, size and colour to params; reports what was promoted", "args": ["--from comp:<id>/layer:<id>", "--id <name>", "-o <file.json>"]},
            {"name": "template check", "summary": "validate a template manifest", "args": ["<template.json>"]},
            {"name": "template apply", "summary": "instantiate a template as ops with overrides and an instance link; kin apply --ops changes the document", "args": ["<template.json>", "--comp <id>", "--at <seconds>", "--instance <id>", "--set name=value", "-o <ops.json>"]},
            {"name": "moves list", "summary": "the native 2D motion vocabulary: 13 recipes with family, duration range, easing, stage count, hold and shutter", "args": ["--family <family>"]},
            {"name": "moves show", "summary": "one recipe in full: stages, notes, rig hint and the limits it is honest about", "args": ["<id>"]},
            {"name": "transitions list", "summary": "the pair recipes: an exit on the outgoing shot and an entrance on the incoming one, with duration range, overlap, shutter and stacking", "args": []},
            {"name": "transitions show", "summary": "one transition in full: the out and in stages, the ease and the notes", "args": ["<id>"]},
            {"name": "transitions apply", "summary": "write both sides of a cut as one pair of set-prop ops with the same ease, so both shots move at the same speed; reports the measured speeds in a continuity block and refuses a mismatch", "args": ["<id>", "--comp <id>", "--out <layer>", "--in <layer>", "--at <seconds>", "--duration <seconds>", "-o <ops.json>", "--expect-version <n>"]},
            {"name": "moves apply", "summary": "turn a recipe into absolute set-prop keyframe ops for the layers named, one parallax factor per plane; it reads the document and emits ops, and kin apply --ops writes them", "args": ["<id>", "--comp <id>", "--targets <layer>[:<parallax>],...", "--at <seconds>", "--duration <seconds>", "--intensity <f>", "-o <ops.json>", "--expect-version <n>"]},
            {"name": "ref probe", "summary": "decode a reference video, measure cuts, graphic inserts, camera motion, energy, palettes and audio, and write reference.json plus labelled contact sheets; a measurement, never an edit", "args": ["<video>", "--out <dir>", "--max-seconds <s>", "--fps-sample <n>", "--sheet-every <s>"]},
            {"name": "ref motion", "summary": "gate a video's motion: mean energy (0..1), per-second energy, static spans of 0.3 s or more, the longest dead stretch after a tolerated final hold, a moving-layer proxy and a pass/fail verdict per criterion; a measurement, never an edit", "args": ["<video>", "--max-seconds <s>", "--fps-sample <n>", "--max-static <s>", "--min-energy <e>", "--tolerate-end-hold <s>"]},
            {"name": "ref diff", "summary": "compare a render with a reference: cut alignment, shot durations, energy correlation, OKLab palette distance, insert-vs-cut mismatch; scores and findings with fix hints", "args": ["<reference.json|video>", "<render.mp4|render.json>", "--tolerance <s>"]},
            {"name": "ref acquire", "summary": "print the exact yt-dlp commands and a provenance skeleton for a reference URL; runs nothing", "args": ["<url>", "--out <dir>"]},
            {"name": "ref doctor", "summary": "report whether yt-dlp is on PATH and the exact install commands; installs nothing", "args": []},
            {"name": "compose list", "summary": "list the compositions in a @kinema/compose entry, through kc under Bun; needs no browser", "args": ["<entry.tsx>"]},
            {"name": "compose bake", "summary": "render every frame of a compose asset with a transparent background into a content-addressed bake directory and record its digests; skipped when the recorded digests match and the bake is intact", "args": ["<asset-id>", "--project <dir>", "--force"]},
            {"name": "compose add", "summary": "turn a composition into a compose asset (set-asset), and with --into a video layer over it (insert-layer); emits ops and changes nothing, like kin moves apply", "args": ["<entry.tsx>", "--comp <id>", "--props <json>", "--as <asset-id>", "--into <comp>", "--layer <id>", "--at <seconds>", "-o <ops.json>"]},
            {"name": "undo", "summary": "replay the journal's inverses", "args": ["--steps <n>", "--dry-run"]},
            {"name": "verify", "summary": "check a sequence manifest against disk, and with --render against a fresh render", "args": ["--manifest <file>", "--render"]},
            {"name": "diff", "summary": "what changed since a document, and which frames it invalidates", "args": ["--from <doc.json>", "--comp <id>"]},
            {"name": "fonts", "summary": "bundled families, weights, licence and attribution", "args": []},
            {"name": "type", "summary": "the modular scale with optical tracking and leading", "args": ["--base <px>", "--ratio <f>", "--steps <n>"]},
            {"name": "typeface", "summary": "pick a pairing from a brief, with reasons and a role assignment", "args": ["recommend <brief>"]},
            {"name": "palette", "summary": "roles and contrast proofs from one accent", "args": ["--accent <#rrggbb>", "--scheme dark|light"]},
            {"name": "look", "summary": "the project's stated design system, resolved, with drift and a ready op", "args": ["--accent <#rrggbb>", "--scheme dark|light", "--comp <id>"]},
            {"name": "preview", "summary": "play a compose asset live in the browser before rendering, like an editor timeline: real-time playback with the score in sync, draft/preview/full quality, a render bar of frames already rendered for the current source, render in-out, hot reload, and boxed notes on the picture that land in `kin requests`; foreground, prints the URL", "args": ["--project <dir>", "--asset <id>", "--audio <file|asset id>", "--port <n>", "--print"]},
            {"name": "studio", "summary": "launch the local editing app: a client of the engine that shells out to kin for every read and write", "args": ["--project <dir>", "--port <n>", "--window", "--dir <packages/studio>", "--print"]},
            {"name": "requests", "summary": "the pin as a file: a note on a frame or range, answered with ops that are accepted against the version they were written for", "args": ["new|list|show <id>|claim <id>|propose <id> --ops <file>|resolve <id> --accept|--reject --reason <text>", "--comp <c>", "--frame <n>", "--from <s> --to <s>", "--layer <id>", "--box x,y,w,h", "--crop <png>", "--check <CODE>", "--note <text>", "--status <s>", "--project <dir>"]},
            {"name": "skills", "summary": "the craft layer as data: every bundled skill with trigger, procedure, tables, anti-patterns, an example and asserts", "args": ["list|show <id>|vet <path>|add <path>", "--tag <tag>", "--markdown", "--project <dir>", "--force"]},
            {"name": "brief", "summary": "the context pack an agent reads before a film task: every craft skill the task's words point at (none dropped), corpus slices, banned habits; JSON by default, deterministic, bodies trimmed to the 20 KB budget unless --full", "args": ["--for <task>", "--tag <tag>", "--tokens <file>", "--full", "--markdown", "--save", "--project <dir>"]},
            {"name": "brief check", "summary": "compares the skills a saved brief recorded with this build: fails brief-stale, naming each changed skill with its stored and current version", "args": ["--project <dir>"]},
            {"name": "skills report", "summary": "for each skill in the saved brief: stored and current version, digest match, and every assert with its evidence (detector pass/fail from a kin check result, rubric and manual asserts as needing review)", "args": ["--project <dir>", "--check <check.json>", "--markdown"]},
            {"name": "corpus", "summary": "the numeric half of taste: durations, easing, stagger, contrast, type ladder, camera and mix levels", "args": ["[motion|colour|type|camera|stage|sound]"]},
            {"name": "net wait", "summary": "reserve one request slot for a host in a shared token bucket, so concurrent agents queue instead of bursting", "args": ["--host <host>", "--rate <rps>|--per-minute <n>|--per-hour <n>", "--burst <n>", "--max-wait <s>", "--state <dir>", "--project <dir>"]},
            {"name": "net status", "summary": "tokens, cooldown, next slot and request counts for a host", "args": ["--host <host>", "--rate <rps>|--per-minute <n>|--per-hour <n>", "--burst <n>", "--state <dir>"]},
            {"name": "net cooldown", "summary": "pause a host for every process after a 429, drain its bucket and restart the queue one gap later", "args": ["--host <host>", "--seconds <n>", "--state <dir>"]},
            {"name": "net retry", "summary": "plan one retry: Retry-After as a floor, otherwise capped exponential backoff with full jitter", "args": ["--attempt <n>", "--retry-after <s>", "--base-ms <n>", "--cap-ms <n>", "--max-attempts <n>", "--seed <n>"]},
            {"name": "asset check", "summary": "measure a model before use: scale, normals, UVs, embedded texture size, PBR ranges; with --tier, triangle and texture budgets (ASSET-BUDGET)", "args": ["<model.glb|gltf>", "--tier hero|mid|background"]},
            {"name": "asset tier", "summary": "record an asset's quality tier; budgets and the ASSET-TIER frame-share check read it", "args": ["<id>", "hero|mid|background|none", "--project <dir>"]},
            {"name": "asset library", "summary": "index a shared asset folder (licence records, tags, measured or recorded tier, thumbnails), search it, or record a tier", "args": ["index|search|tier", "[words...]", "--kind <k>", "--tier <t>", "--library <dir>", "--thumbs"]},
            {"name": "asset damage", "summary": "the damage ledger: record intact/damaged/destroyed with impacts at a film time, or show the state at a time (DAMAGE-CONTINUITY reads it)", "args": ["<asset> <state> --at <s> [--impact x,y,z,r] [--repair]", "show [<asset>] [--at <s>]", "--project <dir>"]},
            {"name": "asset hero-ship", "summary": "Blender hero treatment of a ship (panel seams, three greeble scales, baked wear, nav lights, portholes) to a GLB; locally or on the server", "args": ["<base.glb>", "--out hero.glb", "--render <dir>", "--before", "--remote user@host", "--key <file>", "--remote-blender <path>"]},
            {"name": "asset scan-prep", "summary": "Blender scan preparation: clean, hero/mid/far tiers, baked normal, colour, roughness and mask maps; big inputs can stay on the server", "args": ["<scan>", "--out <dir>", "--mid 0.25", "--far 0.05", "--remote user@host", "--remote-input", "--keep-remote <dir>"]},
            {"name": "audio fit-music", "summary": "shorten or lengthen a music cue on its own bar grid with equal-power joins at real edits only; writes the WAV and an edit list", "args": ["<music.wav>", "--bpm <n>", "--downbeat <s>", "--length <s>", "--end cut|tail", "-o out.wav"]},
            {"name": "render queue", "summary": "a resumable local render queue: 24-frame chunks, hero shots first, sha256 resume, retries, progress file", "args": ["<queue.json>"]},
            {"name": "qc flash", "summary": "WCAG 2.3.1 general-flash check on a PNG sequence (FLASH-SAFETY)", "args": ["<frames-dir>", "--fps <n>"]},
            {"name": "qc frames", "summary": "final technical QC: black, frozen, missing frames; with --audio, loudness, true peak, mono loss and duration (QC-*)", "args": ["<frames-dir>", "--fps <n>", "--audio <wav>"]},
            {"name": "look-cvd", "summary": "colour-vision-deficiency contrast of a frame's main colours (CVD-CONTRAST)", "args": ["<frame.png>"]},
            {"name": "look-match", "summary": "shot-to-shot match: luma, black level, highlights, chroma, a/b, grain, sharpness (TIER-MATCH); --suggest gives finish settings, --save-profile keeps a tier look profile", "args": ["<a.png|profile.json>", "<b.png>", "[--suggest]", "[--wb <kelvin>]", "[--tint <t>]", "[--save-profile <out.json>]"]},
            {"name": "sim", "summary": "simulations baked on every core for simCache in a scene: liquids with splashes and foam; one small file a frame, kept until the spec changes", "args": ["check <spec.json>", "run <spec.json> --out <dir> [--fps 24] [--seconds 4] [--again]"]},
            {"name": "comp", "summary": "node compositor in scene-linear float: merges, keying, roto, Cryptomatte, grades, lens, grain; `kin comp ops` lists every operation", "args": ["ops", "check <graph.json>", "run <graph.json> --frames a-b --out <dir> [--view agx|aces2|plain] [--space <id>] [--bits 8|16] [--exr]"]},
            {"name": "master", "summary": "finished PNG or EXR frames plus a mix into one MP4: 8-bit, 10-bit, HDR10 (PQ) or HLG, up to 7.1 lossless sound", "args": ["<frame-%06d.exr|png> --frames a-b --fps 24 -o <film.mp4> [--audio <mix.wav>] [--format sdr8|sdr10|pq|hlg] [--peak 1000] [--view agx|aces2|plain]"]},
            {"name": "color", "summary": "colour spaces (ACES, displays, HDR, camera logs), .cube LUTs and ASC CDL", "args": ["spaces", "convert <r,g,b> --from <space> --to <space>", "lut --out <file.cube> [--from acescct] [--to srgb] [--cdl <file>] [--view agx|aces2|plain]", "cdl --out <file.cc> [--slope r,g,b] [--offset r,g,b] [--power r,g,b] [--saturation s]"]},
            {"name": "look-banding", "summary": "dark-gradient banding in a frame (BANDING)", "args": ["<frame.png>"]},
            {"name": "vfx library", "summary": "index pre-simulated VDB volume sets (frames, pattern, size, licence, tags), or search them", "args": ["[search <words>]", "--library <dir>"]},
            {"name": "vfx pyro-sim", "summary": "hero fire with Blender's gas solver on the server: a ring (prabhamandala), sphere, plane or mesh emitter, buoyancy and an optional radial push, wavelet noise; VDB frames stay on the server and the log gives the scene-spec volume entry (placement corrected, grid names and value ranges measured)", "args": ["--out <name>", "--emitter ring|sphere|plane|mesh", "--in mesh.glb", "--radius 1", "--thickness 0.06", "--res 160", "--frames 96", "--radial 0", "--gravity 1", "--vorticity 0.5", "--flame-vorticity 1", "--burn 0.6", "--fuel 1.5", "--noise 0", "--dissolve 40", "--report-only 1", "--remote user@host"]},
            {"name": "rig mannequin", "summary": "a CC0 skinned human mannequin (19 standard bones) for previs and as a retarget target, built in Blender", "args": ["--height 1.75", "--out m.glb", "--remote user@host"]},
            {"name": "rig retarget", "summary": "move clips from one rig to another (GLB, BVH or FBX source): bones matched by normalised name (sides, prefixes, synonyms; IK controls outside the limb chain skipped), rest-relative world rotations, hips travel scaled by hip height and measured from the clip's first frame; reports matched bones and a foot-slide estimate per clip", "args": ["<source>", "--target <rig.glb>", "--out out.glb", "--clips Dance,Wave|all", "--root keep|in-place", "--map map.json", "--remote user@host"]},
            {"name": "pass relight", "summary": "add a key or rim light to rendered frames from their normal and albedo passes, without re-rendering", "args": ["<frames-dir>", "--normal <aov-normal dir>", "--albedo <aov-albedo dir>", "--light x,y,z", "--color #rrggbb", "--intensity 0.6", "--rim 3", "--out <dir>"]},
            {"name": "pass defocus", "summary": "depth of field from the depth pass (blur px = blur x |1 - focus/distance|, no foreground smear)", "args": ["<frames-dir>", "--depth <aov-depth dir>", "--focus <distance>", "--blur 10", "--near 0.05", "--far 400", "--out <dir>"]},
            {"name": "pass deflicker", "summary": "even out frame-to-frame brightness flicker (path-traced noise, auto exposure); reports the gains", "args": ["<frames-dir>", "--window 7", "--out <dir>"]},
            {"name": "pass matte", "summary": "a matte for one object from the ID pass, or grade only that object", "args": ["<frames-dir>", "--id <aov-id dir>", "--pick x,y | --color #rrggbb", "--exposure <stops>", "--saturation 1", "--out <dir>"]},
            {"name": "vfx liquid-sim", "summary": "liquid with Blender's FLIP solver on the server: a dam-break wave into a pillar, a pour or a drop splash; the surface as Alembic (changing topology) plus the set as GLB, kept on the server; the log gives the scene-spec entries (gltf, alembic with water material, camera)", "args": ["--out <name>", "--scene dam|pour|drop", "--res 96", "--frames 72", "--fps 24", "--size 1", "--viscosity 0", "--remote user@host"]},
            {"name": "vfx check", "summary": "explosion timing of a rendered sequence: onset, peak, time to 70% size (VFX-EXPANSION)", "args": ["<frames-dir>", "--fps <n>"]},
            {"name": "package", "summary": "a movable project bundle: doc, assets (outside paths rewritten), compose sources, licences, credits, hashes and tool versions", "args": ["<project>", "--out <dir>"]},
            {"name": "ext", "summary": "agent-built extensions: new, validate, test, add, list, info, enable, disable, remove, trust, run, export, import", "args": ["<subcommand>", "..."]},
            {"name": "learn", "summary": "the learned library: propose, approve, reject, export, import, rate, pick, feedback, prefs", "args": ["<subcommand>", "..."]},
            {"name": "detail", "summary": "detail density per 64x64 tile against a reference (DETAIL-DENSITY)", "args": ["<frames>", "--ref <frame>"]},
            {"name": "shape-text", "summary": "complex-script shaping (rustybuzz) into a typeface for extrudedText", "args": ["<font>", "<text>", "-o <typeface.json>"]},
            {"name": "retime", "summary": "time remapping of a layer or clip", "args": ["..."]},
            {"name": "camera", "summary": "camera rig operations on a document", "args": ["..."]},
            {"name": "shape", "summary": "vector shapes and SVG paths into a document", "args": ["..."]},
            {"name": "model", "summary": "granular Blender modelling steps (primitive, bevel, crease and bevel weights, mirror with clipping, extrude, inset, bridge loops, grid fill, subdivide, shrinkwrap with normal transfer, origin, normals, weighted normals, modifier order, apply, decimate), each step reported with topology checks; renders: grey clay, black-on-white silhouettes (orthographic views or the shot camera) measured for box and aspect, and the model seen from the shot's camera; locally or on the server", "args": ["[<mesh>]", "--ops ops.json", "--out out.glb", "--render <dir>", "--silhouette side,front,top,shot", "--camera camera.json", "--remote user@host"]},
            {"name": "log", "summary": "the op journal", "args": []}
        ],
        "licences": ["cc0-1.0", "cc-by-4.0", "cc-by-sa-4.0", "cc-by-nc-4.0", "cc-by-nd-4.0", "mit", "apache-2.0", "bsd-3-clause", "ofl-1.1", "public-domain", "unknown"],
        "ops": kinema_doc::ops::op_schema(),
        "checks": [
            {"code": "AUDIO-JOIN", "severity": "warning", "detects": "kin audio master: two music cues that switch with under 0.5 s of crossfade, or whose loudness jumps over 4 LU across the join", "fix": false},
            {"code": "SFX-LOUD", "severity": "warning", "detects": "kin audio master: an effect whose loudest 400 ms stands over its role cap (impact 10, whoosh 6, riser 6, tick 4 LU) above the score under it", "fix": false},
            {"code": "SFX-HARSH", "severity": "warning", "detects": "kin audio master: an effect whose 2-5 kHz energy share is still over 0.45 after shaping", "fix": false},
            {"code": "SFX-CHOP", "severity": "warning", "detects": "kin audio master: an effect with a fade forced to 0 on an edge that starts or ends mid-wave", "fix": false},
            {"code": "SFX-PILEUP", "severity": "warning", "detects": "kin audio master: more than three effects in their loud first 1.2 s at once", "fix": false},
            {"code": "HARD-CUT", "severity": "error", "detects": "a 3D camera that jumps to another shot (over 50 m, or a turn over 60 degrees, in one motion sample) inside one continuous render without a declareCuts entry and reason", "fix": false},
            {"code": "TYPE-INK-HIDDEN", "severity": "error", "detects": "a 3D letter the set hides (sunk into or clipped by geometry) while the rest of its word shows, from the bake ink probe; a word mostly covered for over 1 s is a warning", "fix": false},
            {"code": "TYPE-FAKE", "severity": "error", "detects": "synthesised italic/bold/small caps, unbundled family", "fix": true},
            {"code": "READ", "severity": "error", "detects": "text under its contrast target; outside the title-safe area; over picture with no scrim (advisory)", "fix": true},
            {"code": "CHROMA", "severity": "warn", "detects": "saturated text under 32 px on a saturated ground", "fix": true},
            {"code": "PALETTE", "severity": "warn", "detects": "more than one accent hue, or a rainbow gradient (three or more stops over 120 degrees of hue, advisory)", "fix": true},
            {"code": "EASE-FLAT", "severity": "warn", "detects": "linear or symmetric easing on moves over 200 ms or 2% of frame", "fix": true},
            {"code": "SHUTTER", "severity": "warn", "detects": "motion above 1.5 px/frame with no shutter", "fix": true},
            {"code": "HOLD-NONE", "severity": "warn", "detects": "no still moment in over three seconds", "fix": false},
            {"code": "RETIME-AUDIO", "severity": "warn", "detects": "a keyframed media.time ramp, reverse or freeze on a clip whose sound is in the document; the sound does not follow (advisory)", "fix": false},
            {"code": "COMPOSE-STALE", "severity": "warn", "detects": "a video layer samples a compose asset whose bake is missing, has missing frames, or whose manifest no longer matches the recorded digest; file existence and the manifest hash only, so source edits are seen by kin compose bake (advisory)", "fix": false},
            {"code": "STAGGER", "severity": "warn", "detects": "more than 70% of layers entering on one frame", "fix": true},
            {"code": "TYPE-SCALE", "severity": "warn", "detects": "a size off the modular scale, or more than four sizes", "fix": true},
            {"code": "TYPE-MIXED-RUN", "severity": "warn", "detects": "a text block (data-block, or the nearest block or positioned element) whose runs differ in family, colour or slant, or in weight by more than one step, read from a compose bake's text manifest", "fix": false},
            {"code": "TYPE-ITALIC-EMPHASIS", "severity": "warn", "detects": "a text block that mixes italic and roman runs, read from a compose bake's text manifest", "fix": false},
            {"code": "LOOK-DRIFT", "severity": "warn", "detects": "a chromatic colour more than 25 degrees from the look's accent hue", "fix": true},
            {"code": "BANDING", "severity": "warn", "detects": "a ramp holding one colour for more than 16 px, or under 2 codes per 100 px, over more than 2% of the frame, with dither off", "fix": true},
            {"code": "MATTE-COVER", "severity": "warn", "detects": "a matte that never overlaps the layer it cuts", "fix": true},
            {"code": "EMPTY-COMP", "severity": "warn", "detects": "a comp layer whose nested comp has nothing live while it shows", "fix": true},
            {"code": "DEPTH-FLAT", "severity": "warn", "detects": "a comp with a camera where three or more visible layers sit within 5% of the focal length in depth (advisory)", "fix": false},
            {"code": "CAMERA-INSIDE", "severity": "warn", "detects": "a layer within 1% of the focal length of the lens plane, at any keyframe of the camera or the layer (advisory)", "fix": false},
            {"code": "MODIFIER", "severity": "error", "detects": "a modifier this build cannot draw, before a render is spent on it", "fix": true},
            {"code": "LOUD", "severity": "warn", "detects": "dialogue off -14/-16 LUFS, bed under 6 LU, no ducking, summed true peak over -1 dBTP (an error); needs decoded audio", "fix": true},
            {"code": "CUT-TIMING", "severity": "warn", "detects": "a dialogue cut more than six frames after the last speech; needs decoded audio", "fix": false},
            {"code": "JUMPCUT", "severity": "warn", "detects": "a same-subject cut with rotation under 30 degrees and scale change under 30%", "fix": false}
        ],
        "checks_advisory": {"DEPTH-FLAT": "the remedy is a choice of depths; the hint names a spread that gives parallax", "CAMERA-INSIDE": "the remedy is where the plane should sit in z; moving it automatically would change the composition", "HOLD-NONE": "the remedy is which beat to hold; every moving layer must freeze in one window, and the hint names the beat", "RETIME-AUDIO": "the sound is not retimed by the mixer, so the remedy is to mute or detach it and cut it by hand", "CUT-TIMING": "moving a cut is two boundary edits, which one op cannot make without a gap", "JUMPCUT": "the remedy is a framing or cutaway choice; the document has no camera, so rotation and scale stand in", "MATTE-COVER": "a keyframed matte stays advisory, since moving it would lose its motion", "COMPOSE-STALE": "the remedy is a bake, which needs Bun and a browser, so kin check names the command and runs nothing", "READ": "busy-media is approximated: the checks crate does not read pixels"},
        "taste": {
            "skills": kinema_taste::skills().iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
            "packs": ["craft", "design", "motion", "motion-direction", "transitions", "stage", "assets", "depth"],
            "sections": ["motion", "colour", "type", "camera", "stage", "sound"],
            "verbs": ["kin skills list", "kin skills show <id> --markdown", "kin skills vet <path>", "kin skills add <path> --project <dir>", "kin skills report --project <dir> [--check <check.json>] [--markdown]", "kin corpus [section]", "kin brief --for \"<task>\" [--tag t] [--tokens path] [--full] [--markdown]", "kin brief check --project <dir>"],
            "asserts": "a real detector code, or rubric:<name> and manual:<name> for what no detector measures",
            "licences": kinema_taste::LICENCES,
        },
        "net": {
            "verbs": ["kin net wait", "kin net status", "kin net cooldown", "kin net retry"],
            "state": "<project>/.kinema/net/<host>.json, or --state <dir>",
            "shared": "reservations and cooldowns are file-locked and shared by every kin process using the same state directory",
            "retry": "Retry-After is a floor; otherwise capped exponential backoff with full jitter, 6 attempts by default",
            "not_built": "this build makes no HTTP requests: kin net reserves a slot and plans a wait, then the agent makes the request",
        },
        "assets": {
            "verbs": ["kin assets verify [<asset-id>...] [--min-width N] [--min-height N] [--need-alpha] [--max-duration S]"],
            "measures": ["file digest", "decode (PNG, JPEG, BMP stills; MP4 frames on Windows)", "pixel size and cover scale per comp", "alpha coverage", "flat, near-black and near-white frames", "exact duplicates", "near duplicates (difference hash, 5 bits)", "licence record and credit", "unused assets"],
            "not_measured": assets::NOT_MEASURED,
            "not_measured_note": "absent rather than estimated; a finding never claims a fact the build did not measure",
        },
        "license": {
            "verbs": ["kin license <asset-id>", "kin license <asset-id> --spdx <id> [--credit <text>] [--url <url>] [--author <name>] [--attribution-required]"],
            "accepted_spdx": assets::ACCEPTED_SPDX,
            "writes": "the set-asset op, journaled and invertible",
        },
        "camera": {
            "model": "2.5D: flat layers at Transform.z, a comp camera with position, focal, focus_z and aperture; layers face the lens (no per-layer rotation)",
            "verbs": ["kin camera create <comp> [--focal <px>] [-o ops.json]", "kin camera push <comp> --from-z <z> --to-z <z> --at <s> --duration <s> [--ease <e>] [-o ops.json]", "kin camera explode <comp> --spread <px> [--at <s> --duration <s> --ease <e>] [-o ops.json]"],
            "ops": ["set-camera", "set-prop comp:<id>/camera.<field>", "set-prop comp:<id>/layer:<id>/transform.z"],
            "doc": "README.md#25d-camera",
        },
        "transitions": {
            "count": kinema_moves::transition::transitions().len(),
            "ids": kinema_moves::transition::transitions().iter().map(|t| t.id.clone()).collect::<Vec<_>>(),
            "verbs": ["kin transitions list", "kin transitions show <id>", "kin transitions apply <id> --comp <id> --out <layer> --in <layer> --at <s> [--duration <s>] [-o ops.json]"],
            "pairs": "each transition is an exit on the outgoing shot and an entrance on the incoming shot, on one ease, so both move at the same edge speed",
            "continuity": "apply reports the measured peak and boundary speeds of both sides and speed_match_error; it refuses at 0.02 or more",
            "shutter": "the shutter is comp-wide: apply raises the comp to the recipe value and never lowers it",
            "limits": ["the incoming layer must start at or before the cut, because set-prop cannot move a layer start", "the outgoing layer must run through the whole window", "one ease per property track: a chained track takes the ease of its latest transition"],
            "doc": kinema_moves::MOVE_DOC,
        },
        "moves": {
            "count": kinema_moves::moves().len(),
            "families": kinema_moves::families(),
            "recipes": kinema_moves::moves().iter().map(|m| m.id.clone()).collect::<Vec<_>>(),
            "verbs": ["kin moves list [--family <family>]", "kin moves show <id>", "kin moves apply <id> --comp <id> --targets <layer>[:<parallax>],... --at <s> --duration <s> [--intensity <f>] [-o ops.json]"],
            "targets": "a layer id, or id:parallax where 1.0 moves with the camera, 0.0 is locked, 0.2 is a distant plane and a negative factor moves against the camera (the vertigo counter-zoom)",
            "emits": "set-prop ops with absolute keyframes, read from each layer at --at; kin moves apply never writes the document, kin apply --ops does",
            "reason": "every op it emits names the recipe, the layer and the parallax, so the journal says what moved and why",
            "ranges": "each recipe carries its own duration range; an out-of-range --duration is refused with the bounds rather than clamped",
            "limits": ["a recipe moves, scales and rolls a layer: no shape morph, no camera, no depth and no 3D", "it writes a whole property track, so a move replaces the keyframes on the properties it touches", "bullet-time reads only on frozen or near-frozen source; the recipe says so itself"],
            "doc": kinema_moves::MOVE_DOC,
        },
        "retime": {
            "verbs": ["kin retime <comp> <layer> --ramp <from>:<to> [--at T --duration D --ease E] [-o ops.json]", "kin retime <comp> <layer> --freeze <at>:<duration> [-o ops.json]", "kin retime <comp> <layer> --reverse [--at T --duration D] [-o ops.json]"],
            "emits": "set-prop ops for media.time (a keyframed source-seconds track, layer-local), plus set-prop media when the layer has none and the layer duration for a freeze; keys are absolute and read from the layer as it is now",
            "times": "--at is comp seconds; a ramp's --ease shapes its speed change; a freeze inserts its duration and the rest of the clip plays after it",
            "limits": ["video layers only: an image has no time to remap", "a ramp's sound is not retimed; kin check reports RETIME-AUDIO when the clip has sound"],
            "doc": "README.md#retime",
        },
        "compose": {
            "verbs": ["kin compose list <entry.tsx>", "kin compose bake --project <dir> <asset-id> [--force]", "kin compose add <entry.tsx> --comp <id> [--props '{...}'] [--as <asset-id>] [--into <comp> --layer <id> --at <seconds>] [-o ops.json]"],
            "renderer": "packages/compose (@kinema/compose) run as `bun packages/compose/bin/kc.ts`; Bun is found on PATH or in KINEMA_BUN, never installed; KINEMA_COMPOSE_KC overrides the renderer path",
            "needs": "bake needs Bun and a system Google Chrome or Microsoft Edge; list and add need Bun only; kin render never starts a browser",
            "emits": "add emits set-asset (kind compose) and, with --into, insert-layer for a video layer over the baked frames; bake applies one set-asset and journals it, and reuses an intact bake unless --force",
            "frames": "each frame is a PNG with alpha named frame-NNNNNN.png; the sampled frame is round(source seconds * fps) clamped to the sequence, so retime, speed and loop apply",
            "errors": ["bun-missing", "no-chrome", "compose-not-baked", "compose-stale", "compose-missing", "entry-missing"],
            "limits": ["no live preview", "no Video component", "no props animation across time", "a bake is one full render of the composition, not a sample"],
            "doc": "packages/compose/README.md",
        },
        "audio": {
            "decoders": ["wav"],
            "wav": "PCM 8/16/24/32 bit, float 32/64 bit, extensible",
            "measures": ["sample_peak_dbfs", "rms_dbfs", "lufs_integrated (BS.1770-4)", "clipping", "dc_offset", "leading/trailing silence"],
            "not_measured": ["VAD", "diarisation", "word timings", "tempo", "key", "sections", "reverb"],
        },
        "text_anim": {
            "types": ["reveal", "rise"],
            "units": ["char", "word", "line"],
            "clock": "layer-local seconds, so the entrance travels with the layer",
            "fields": {"stagger": "seconds between units", "duration": "seconds per unit", "ease": "linear|hold|bezier(x1,y1,x2,y2)", "distance": "pixels for rise"},
            "path": "comp:<id>/layer:<id>/text.anim",
        },
        "motion_blur": {
            "setting": "comp:<id>/shutter, degrees; 0 disables",
            "film_default": 180,
            "samples": "comp:<id>/samples, 2-64 (default 8)",
            "cost": "linear in samples",
        },
        "layer_kinds": ["solid", "text", "shape", "image", "video", "audio", "comp", "adjustment"],
        "layer_kinds_notes": {
            "image": "PNG, JPEG (EXIF orientation applied) and BMP; fit is contain, cover, fill or none",
            "shape": "rect, ellipse or path; a rect's radius rounds its fill and stroke; a stroke takes width, color, trim_start and trim_end (0 to 1 of the outline) and cap butt or round; a path takes points (pixels from the box top-left), handles (optional per-point curve tangents) and closed; set-prop shape.points and shape.handles set the whole lists",
            "video": "frame-accurate through Windows Media Foundation; on other platforms a video layer fails with media-unavailable",
            "audio": "draws nothing; carries a role (dialogue, bed, sfx), trim, fades and a file offset for the mix",
            "source": "image, video and audio layers name an asset in `source`; a comp layer names a comp",
            "masks": "rect, ellipse and bezier path masks with add, subtract, intersect and difference, feather, expansion and invert; position, opacity and feather are properties and animate, while a path's points are static in this build",
            "rotation": "applied about the layer centre, clockwise, after masks; a turned layer is resampled so it is slightly softer than an upright one"
        },
        "props": ["value", "kf", "expr", "link", "graph"],
        "props_working": ["value", "kf", "link", "expr"],
        "expressions": {
            "constants": ["t", "frame", "fps", "width", "height", "duration", "PI", "TAU", "E"],
            "functions": kinema_expr::FUNCTIONS.iter().map(|(n, d)| json!({"name": n, "usage": d})).collect::<Vec<_>>(),
            "bounded": ["no loops, no assignment, no I/O", "4096 byte source", "32 deep", "20000 steps"],
        },
        "fonts": fonts_catalogue(),
        "path_syntax": "comp:main/layer:title/transform.position",
        "projection": "every verb accepts --fields a,b to keep only those top-level keys",
        "error_contract": {"code": "string", "message": "string", "hint": "string", "fix_op": "op|null", "doc": "string"},
        "stateless": "every verb reads the project and writes it back; `--expect-version` gives compare-and-swap for parallel agents",
    })
}

/// The bundle as data: what a document may name, what each family ships, and where its
/// licence text lives.
fn cmd_look(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let doc = project.load()?;
    let comp = get(argv, "--comp").unwrap_or("main").to_string();
    let existing = doc.look.clone();

    // Flags override the stated look, so an agent can trial one before committing it.
    let accent = match get(argv, "--accent") {
        Some(spec) => kinema_doc::Rgba::parse(spec).map_err(|e| {
            json!({
                "ok": false,
                "error": {
                    "code": "bad-colour",
                    "message": e,
                    "hint": "pass --accent as #rgb or #rrggbb",
                    "fix_op": null,
                    "doc": "docs/PLAN.md#type-and-colour"
                }
            })
        })?,
        None => existing
            .as_ref()
            .map(|l| l.accent)
            .unwrap_or_else(|| kinema_doc::Rgba::opaque(0x4c, 0x8f, 0xff)),
    };
    let dark = match get(argv, "--scheme") {
        Some("light") => false,
        Some("dark") => true,
        Some(other) => return Err(usage(&format!("--scheme is dark or light, not `{other}`"))),
        None => !matches!(
            existing.as_ref().map(|l| l.scheme),
            Some(kinema_doc::Scheme::Light)
        ),
    };
    let scale = existing.as_ref().map(|l| l.scale).unwrap_or_default();
    let ladder = kinema_type::ladder(scale.base, scale.ratio, scale.steps);
    let pairing_id = existing
        .as_ref()
        .and_then(|l| l.pairing.clone())
        .unwrap_or_else(|| "editorial".to_string());
    let pairing = kinema_type::PAIRINGS
        .iter()
        .find(|p| p.id == pairing_id)
        .unwrap_or(&kinema_type::PAIRINGS[0]);

    let tokens = kinema_palette::scheme(accent, dark);
    let look = kinema_doc::Look {
        accent,
        scheme: if dark {
            kinema_doc::Scheme::Dark
        } else {
            kinema_doc::Scheme::Light
        },
        scale,
        pairing: Some(pairing.id.to_string()),
    };
    let drift: Vec<Value> = kinema_checks::run(&doc, &comp, None)
        .into_iter()
        .filter(|d| d.code == "LOOK-DRIFT" || d.code == "TYPE-SCALE")
        .map(|d| d.to_json())
        .collect();
    let proofs: Vec<Value> = tokens
        .proofs()
        .iter()
        .map(|p| json!({"pair": format!("{} on {}", p.fg, p.bg), "ratio": p.ratio, "target": p.target, "pass": p.pass}))
        .collect();
    Ok(json!({
        "ok": true,
        "stated": existing.is_some(),
        "look": serde_json::to_value(&look).unwrap_or(Value::Null),
        "tokens": tokens.roles().iter().map(|(role, colour)| json!({"role": role, "value": colour.to_hex()})).collect::<Vec<_>>(),
        "proofs": proofs,
        "ladder": ladder.iter().map(|s| json!({"role": kinema_type::role_of(s.index), "size": s.size, "tracking": s.tracking, "leading": s.leading})).collect::<Vec<_>>(),
        "pairing": {"id": pairing.id, "display": pairing.display, "body": pairing.body, "mono": pairing.mono, "why": pairing.why},
        "drift": drift,
        "op": {"op": "set-look", "look": serde_json::to_value(&look).unwrap_or(Value::Null), "reason": "state the project's look once, so the checks can hold it"},
        "next": "write that op to a file and run `kin apply --ops ops.json`; `kin check` then measures against it",
    }))
}

/// `kin palette from <image.png>` or `kin palette from --colors '#aabbcc,#112233'`.
fn cmd_palette_from(argv: &[String], pos: &[String]) -> R {
    use kinema_palette::extract as ex;
    let mut opts = ex::Options::default();
    match get(argv, "--scheme") {
        None | Some("auto") => {}
        Some("dark") => opts.dark = Some(true),
        Some("light") => opts.dark = Some(false),
        Some(_) => return Err(usage("--scheme is dark, light or auto")),
    }
    if let Some(n) = get(argv, "--clusters") {
        opts.clusters = n.parse().map_err(|_| usage("--clusters takes a number"))?;
    }
    if let Some(spec) = get(argv, "--accent") {
        opts.accent = Some(kinema_doc::Rgba::parse(spec).map_err(|e| usage(&e))?);
    }
    let extraction = if let Some(list) = get(argv, "--colors") {
        let mut colours = Vec::new();
        for part in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            colours
                .push(kinema_doc::Rgba::parse(part).map_err(|e| usage(&format!("{part}: {e}")))?);
        }
        ex::from_colors(&colours, &opts)
    } else if let Some(file) = pos.get(2) {
        let path = PathBuf::from(file);
        let bytes = fs::read(&path).map_err(|e| io_err(&path, &e))?;
        ex::from_png(&bytes, &opts)
    } else {
        return Err(usage(
            "kin palette from <image.png> [--scheme dark|light|auto] [--clusters n] [--accent #hex], or kin palette from --colors '#aabbcc,#112233'",
        ));
    };
    extraction
        .map(|e| e.to_json())
        .map_err(|e| json!({ "ok": false, "error": e.to_json() }))
}

fn cmd_palette(argv: &[String]) -> R {
    let pos = positionals(argv);
    if pos.get(1).map(String::as_str) == Some("from") {
        return cmd_palette_from(argv, &pos);
    }
    let spec = get(argv, "--accent").unwrap_or("#3b82f6");
    let accent = kinema_doc::Rgba::parse(spec).map_err(|e| {
        json!({
            "ok": false,
            "error": {
                "code": "bad-colour",
                "message": e,
                "hint": "pass --accent as #rgb or #rrggbb, e.g. --accent '#3b82f6'",
                "fix_op": null,
                "doc": "docs/PLAN.md#type-and-colour"
            }
        })
    })?;
    let scheme = get(argv, "--scheme").unwrap_or("dark");
    if scheme != "dark" && scheme != "light" {
        return Err(usage("--scheme is dark or light"));
    }
    let tokens = kinema_palette::scheme(accent, scheme == "dark");
    let proofs: Vec<Value> = tokens
        .proofs()
        .iter()
        .map(|p| {
            json!({
                "pair": format!("{} on {}", p.fg, p.bg),
                "ratio": p.ratio,
                "target": p.target,
                "pass": p.pass,
            })
        })
        .collect();
    let roles: Vec<Value> = tokens
        .roles()
        .iter()
        .map(|(name, colour)| json!({ "role": name, "value": colour.to_hex() }))
        .collect();
    Ok(json!({
        "ok": true,
        "scheme": scheme,
        "accent": accent.to_hex(),
        "tokens": roles,
        "proofs": proofs,
        "clean": proofs.iter().all(|p| p["pass"] == json!(true)),
        "rules": [
            "one accent hue, neutrals tinted with it, no rainbow gradient",
            "text is proven on both the ground and the raised surface",
            "accent_ink is proven on the accent itself, so a button label always reads",
            "PALETTE reports a document that reaches for a second accent hue"
        ],
    }))
}

fn cmd_type(argv: &[String]) -> Value {
    let num = |flag: &str, default: f64| {
        get(argv, flag)
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(default)
    };
    let base = num("--base", kinema_type::HOUSE_BASE);
    let ratio = num("--ratio", kinema_type::HOUSE_RATIO);
    let steps = get(argv, "--steps")
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|n| (2..=16).contains(n))
        .unwrap_or(kinema_type::HOUSE_STEPS);
    let ladder = kinema_type::ladder(base, ratio, steps);
    json!({
        "ok": true,
        "base": base,
        "ratio": ratio,
        "ladder": ladder
            .iter()
            .map(|s| json!({
                "index": s.index,
                "role": kinema_type::role_of(s.index),
                "size": s.size,
                "tracking": s.tracking,
                "leading": s.leading,
            }))
            .collect::<Vec<_>>(),
        "rules": [
            "every text size should be a step here; TYPE-SCALE reports the ones that are not",
            "tracking is optical: display tightens, small text opens up",
            "leading follows the same curve: 1.5 at 16 px down to 1.1 at 96 px",
            "at most four sizes per comp; a fifth reads as a slide deck"
        ],
    })
}

fn cmd_typeface(argv: &[String]) -> Value {
    let pos = positionals(argv);
    let brief = pos.iter().skip(2).cloned().collect::<Vec<_>>().join(" ");
    let (pairing, matched) = kinema_type::recommend(&brief);
    let ladder = kinema_type::house_ladder();
    let role = |name: &str, index: usize| {
        let s = ladder[index.min(ladder.len() - 1)];
        json!({
            "role": name,
            "family": kinema_type::family_for(pairing, name),
            "size": s.size,
            "tracking": s.tracking,
            "leading": s.leading,
        })
    };
    json!({
        "ok": true,
        "brief": brief,
        "pairing": {
            "id": pairing.id,
            "display": pairing.display,
            "body": pairing.body,
            "mono": pairing.mono,
            "why": pairing.why,
        },
        "matched_keywords": matched,
        "assignment": [
            role("title", 4),
            role("body", 1),
            role("mono", 1),
            role("caption", 0),
        ],
        "pairing_catalogue": kinema_type::PAIRINGS.iter().map(|p| json!({
            "id": p.id, "display": p.display, "body": p.body, "mono": p.mono, "use_when": p.use_when
        })).collect::<Vec<_>>(),
        "apply_with": "set text.font, text.size, text.tracking and text.line_height from the assignment; `kin apply` takes them as ops",
    })
}

fn fonts_catalogue() -> Value {
    let families: Vec<Value> = kinema_text::families()
        .iter()
        .map(|family| {
            let faces: Vec<Value> = kinema_text::FACES
                .iter()
                .filter(|f| f.family == *family)
                .map(|f| {
                    json!({
                        "weight": f.weight,
                        "italic": f.italic,
                        "file": f.file,
                        "spdx": f.spdx,
                        "author": f.author,
                        "licence_file": f.licence_file,
                    })
                })
                .collect();
            json!({
                "family": family,
                "weights": kinema_text::weights(family),
                "italic": kinema_text::has_italic(family),
                "faces": faces,
            })
        })
        .collect();
    json!({
        "families": families,
        "default": kinema_text::DEFAULT_FAMILY,
        "bundled": true,
        "note": "names are exact; anything else falls back and TYPE-FAKE reports it",
    })
}

fn cmd_fonts() -> Value {
    json!({
        "ok": true,
        "fonts": fonts_catalogue(),
        "advice": [
            "pair a grotesque with a mono, and let weight carry hierarchy",
            "there is no italic for the mono: emphasis there is weight or size, never a slant",
            "the faces are OFL, so `kin credits` already includes their attribution"
        ],
    })
}

fn help() -> Value {
    json!({
        "ok": true,
        "usage": "kin <verb> [args] [--project <dir>] [--pretty]",
        "verbs": ["capabilities", "fonts", "schema", "new", "probe", "apply", "render", "check", "credits", "log", "diff", "skills", "brief", "corpus", "net", "templates", "moves", "transitions", "retime", "compose", "camera", "ref", "assets", "license", "strip", "review", "blender", "story", "animatic", "requests", "studio", "preview"],
        "examples": [
            "kin new demo",
            "kin render --project demo --frame 0 -o demo/frame0.png",
            "kin probe --project demo --at 1.5",
            "kin check --project demo"
        ]
    })
}

// ---------------------------------------------------------------- project

struct Project {
    dir: PathBuf,
}

impl Project {
    fn at(dir: PathBuf) -> Self {
        Project { dir }
    }

    fn open(argv: &[String]) -> Result<Self, Value> {
        let dir = get(argv, "--project").unwrap_or(".").to_string();
        let p = Project::at(PathBuf::from(&dir));
        if !p.doc_path().exists() {
            return Err(json!({
                "ok": false,
                "error": {
                    "code": "no-project",
                    "message": format!("no doc.json in `{}`", p.dir.display()),
                    "hint": "run `kin new <dir>` first, or pass --project",
                    "fix_op": null,
                    "doc": "docs/PLAN.md#contract"
                }
            }));
        }
        raster::set_media_root(&p.dir);
        Ok(p)
    }

    fn doc_path(&self) -> PathBuf {
        self.dir.join("doc.json")
    }

    fn journal_path(&self) -> PathBuf {
        self.dir.join(".kinema").join("journal.jsonl")
    }

    fn load(&self) -> Result<Doc, Value> {
        let src = fs::read_to_string(self.doc_path()).map_err(|e| io_err(&self.doc_path(), &e))?;
        Doc::parse(&src).map_err(|e| doc_err(&e))
    }

    /// Atomic: a crash mid-write never leaves a half document behind.
    fn save(&self, doc: &Doc) -> Result<(), Value> {
        let body = doc.to_pretty().map_err(|e| doc_err(&e))?;
        let tmp = self.doc_path().with_extension("json.tmp");
        fs::write(&tmp, body.as_bytes()).map_err(|e| io_err(&tmp, &e))?;
        fs::rename(&tmp, self.doc_path()).map_err(|e| io_err(&self.doc_path(), &e))
    }

    fn append_journal(&self, entry: &Value) -> Result<(), Value> {
        let path = self.journal_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
        }
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| io_err(&path, &e))?;
        writeln!(f, "{}", serde_json::to_string(entry).unwrap_or_default())
            .map_err(|e| io_err(&path, &e))
    }
}

fn io_err(path: &Path, e: &std::io::Error) -> Value {
    json!({
        "ok": false,
        "error": {
            "code": "io",
            "message": format!("{}: {e}", path.display()),
            "hint": "check the path exists and is writable",
            "fix_op": null,
            "doc": "docs/PLAN.md#contract"
        }
    })
}

fn doc_err(e: &kinema_doc::DocError) -> Value {
    let mut err = e.to_json();
    err["ok"] = json!(false);
    json!({ "ok": false, "error": err, "code": err.get("code") })
}

fn cmd_new(argv: &[String]) -> R {
    let pos = positionals(argv);
    // `pos[0]` is the verb itself; the directory is the first real argument.
    let dir = PathBuf::from(pos.get(1).cloned().unwrap_or_else(|| ".".to_string()));
    let doc_path = dir.join("doc.json");
    if doc_path.exists() && !has(argv, "--force") {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "exists",
                "message": format!("`{}` already exists", doc_path.display()),
                "hint": "pass --force to overwrite, or pick another directory",
                "fix_op": null,
                "doc": "docs/PLAN.md#contract"
            }
        }));
    }
    let project = Project::at(dir.clone());
    fs::create_dir_all(&dir).map_err(|e| io_err(&dir, &e))?;
    fs::create_dir_all(dir.join("assets")).map_err(|e| io_err(&dir, &e))?;
    let doc = Doc::starter();
    project.save(&doc)?;
    project.append_journal(&json!({
        "seq": 0,
        "at": now(),
        "actor": actor(),
        "op": "new",
        "reason": "created from the starter document",
        "doc_after": deps::hash_doc(&doc),
    }))?;
    // The page an outside agent reads first, in the project, not only in this repo.
    let agents = dir.join("AGENTS.md");
    if !agents.exists() {
        fs::write(&agents, agents::TEXT).map_err(|e| io_err(&agents, &e))?;
    }
    Ok(json!({
        "ok": true,
        "project": dir.display().to_string(),
        "agents": agents.display().to_string(),
        "doc": doc_path.display().to_string(),
        "version": doc.version,
        "doc_hash": deps::hash_doc(&doc),
        "comp": "main",
        "next": [
            "kin render --project <dir> --frame 0 -o frame0.png",
            "kin apply --project <dir> --ops ops.json",
            "kin check --project <dir> --fix"
        ]
    }))
}

fn cmd_probe(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let doc = project.load()?;
    let comp_id = get(argv, "--comp").unwrap_or("main").to_string();
    let at = get(argv, "--at")
        .map(|s| s.parse::<f64>())
        .transpose()
        .map_err(|_| usage("--at expects seconds, e.g. --at 1.5"))?
        .unwrap_or(0.0);
    let only = get(argv, "--layer").map(str::to_string);
    let comp = doc.comp(&comp_id).map_err(|e| doc_err(&e))?;
    let frame = doc.fps.ticks_to_frame(kinema_time::seconds_to_ticks(at));
    let ev = doc.eval_comp(&comp_id, at).map_err(|e| doc_err(&e))?;
    // A layer used as someone's matte does not draw itself, so the probe says so rather
    // than reporting a layer that will never appear.
    let matte_sources: std::collections::BTreeSet<&str> = comp
        .layers
        .iter()
        .filter_map(|l| l.mattes.as_ref())
        .flat_map(|m| [m.alpha.as_deref(), m.luma.as_deref()])
        .flatten()
        .collect();
    let layers: Vec<Value> = comp
        .layers
        .iter()
        .zip(ev.iter())
        .filter(|(l, _)| only.as_ref().map(|o| &l.id == o).unwrap_or(true))
        .map(|(l, e)| {
            json!({
                "id": l.id,
                "kind": l.kind.as_str(),
                "start": l.start,
                "duration": l.duration,
                "visible": e.visible,
                "opacity": (e.opacity * 1000.0).round() / 1000.0,
                "bbox": e.bbox.map(|v| (v * 100.0).round() / 100.0),
                "position": [e.position[0], e.position[1]],
                "scale": e.scale,
                "rotation": e.rotation,
                "text": e.text,
                "font": e.font,
                "opacity_prop": l.opacity.kind(),
                "source": l.source,
                "modifiers": l.modifiers.iter().map(|m| m.kind.clone()).collect::<Vec<_>>(),
                "matte": l.mattes.as_ref().map(|m| match (&m.luma, &m.alpha) {
                    (Some(id), _) => format!("luma through `{id}`"),
                    (None, Some(id)) => format!("alpha through `{id}`"),
                    (None, None) => "declared without a source".to_string(),
                }),
                "draws": !matte_sources.contains(l.id.as_str()),
            })
        })
        .collect();
    Ok(json!({
        "ok": true,
        "version": doc.version,
        "doc_hash": deps::hash_doc(&doc),
        "fps": [doc.fps.0.num, doc.fps.0.den],
        "time": at,
        "frame": frame,
        "timecode": kinema_time::timecode(kinema_time::seconds_to_ticks(at), doc.fps),
        "comp": {
            "id": comp_id,
            "size": comp.size,
            "duration": comp.duration,
            "frames": doc.frame_count(&comp_id).map_err(|e| doc_err(&e))?,
        },
        "layers": layers,
    }))
}

fn cmd_eval(argv: &[String]) -> R {
    let pos = positionals(argv);
    let src = get(argv, "--expr")
        .map(str::to_string)
        .or_else(|| pos.get(1).cloned());
    let Some(src) = src else {
        return Err(usage(
            "pass an expression: kin eval 'clamp(t, 0, 1)' --at 1.5",
        ));
    };
    let doc = if get(argv, "--project").is_some() {
        Project::open(argv)?.load()?
    } else {
        Doc::starter()
    };
    let t: f64 = get(argv, "--at")
        .map(|s| s.parse())
        .transpose()
        .map_err(|_| usage("--at expects seconds, e.g. --at 1.5"))?
        .unwrap_or(0.0);
    let value = kinema_doc::prop::eval_source(&doc, &src, t, 0)
        .map_err(|e| json!({ "ok": false, "error": e.to_json() }))?;
    Ok(json!({
        "ok": true,
        "expr": src,
        "at": t,
        "frame": doc.fps.ticks_to_frame(kinema_time::seconds_to_ticks(t)),
        "value": value,
    }))
}

/// Compare-and-swap for a write, and a guard for a verb that reads a document to build ops:
/// ops computed against one version must not be applied on top of another.
fn check_expect_version(argv: &[String], doc: &Doc) -> Result<(), Value> {
    let Some(v) = get(argv, "--expect-version") else {
        return Ok(());
    };
    let expect: u64 = v
        .parse()
        .map_err(|_| usage("--expect-version expects an integer"))?;
    if expect != doc.version {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "version-conflict",
                "message": format!("document is at version {}, you expected {}", doc.version, expect),
                "hint": "rebase: reload with `kin probe`, re-read the value, and retry with the current version",
                "fix_op": null,
                "doc": "docs/PLAN.md#contract",
                "current_version": doc.version
            }
        }));
    }
    Ok(())
}

fn cmd_apply(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let mut doc = project.load()?;
    check_expect_version(argv, &doc)?;
    let src = match get(argv, "--ops") {
        Some(path) if path != "-" => {
            fs::read_to_string(path).map_err(|e| io_err(Path::new(path), &e))?
        }
        _ => {
            let mut buf = String::new();
            std::io::stdin()
                .read_to_string(&mut buf)
                .map_err(|e| json!({ "ok": false, "error": { "code": "io", "message": e.to_string(), "hint": "pipe ops as JSON on stdin", "fix_op": null, "doc": "docs/PLAN.md#contract" } }))?;
            buf
        }
    };
    let parsed: Value = serde_json::from_str(&src).map_err(|e| {
        json!({
            "ok": false,
            "error": {
                "code": "invalid-json",
                "message": e.to_string(),
                "hint": "ops are a JSON array, or one op object",
                "fix_op": null,
                "doc": "docs/PLAN.md#contract"
            }
        })
    })?;
    let ops: Vec<Op> = match &parsed {
        Value::Array(_) => serde_json::from_value(parsed.clone()).map_err(|e| op_err(&e))?,
        Value::Object(_) => vec![serde_json::from_value(parsed.clone()).map_err(|e| op_err(&e))?],
        _ => return Err(usage("ops must be an array or a single op object")),
    };

    let before = deps::hash_doc(&doc);
    let mut applied = Vec::new();
    for op in &ops {
        let res = doc.apply(op).map_err(|e| doc_err(&e))?;
        applied.push(json!({
            "op": res.op,
            "version": res.version,
            "inverse": res.inverse,
            "reason": op.reason(),
        }));
        if !has(argv, "--dry-run") {
            project.append_journal(&json!({
                "seq": doc.version,
                "at": now(),
                "actor": actor(),
                "op": op,
                "reason": op.reason(),
                "inverse": res.inverse,
                "doc_before": before,
                "doc_after": deps::hash_doc(&doc),
            }))?;
        }
    }
    if !has(argv, "--dry-run") {
        project.save(&doc)?;
    }
    let problems = doc.validate();
    Ok(json!({
        "ok": problems.is_empty(),
        "dry_run": has(argv, "--dry-run"),
        "version": doc.version,
        "doc_hash": deps::hash_doc(&doc),
        "applied": applied,
        "problems": problems,
    }))
}

fn op_err(e: &serde_json::Error) -> Value {
    json!({
        "ok": false,
        "error": {
            "code": "invalid-op",
            "message": e.to_string(),
            "hint": "ops are kebab-case tagged: set-prop, unset-prop, insert-layer, delete-layer, set-comp, create-comp, delete-comp, set-asset, remove-asset, set-look, set-gradient, set-mattes, set-masks, set-media, set-instance, remove-instance, set-modifier",
            "fix_op": null,
            "doc": "docs/PLAN.md#contract",
            "schema": "kin capabilities | jq .ops"
        }
    })
}

fn cmd_render(argv: &[String]) -> R {
    if positionals(argv).get(1).map(String::as_str) == Some("queue") {
        return queue::cmd(argv);
    }
    if video::wants_video(argv) {
        return video::render_mp4(argv);
    }
    if let Some(spec) = get(argv, "--frames") {
        return render_sequence(argv, spec);
    }
    let project = Project::open(argv)?;
    let mut doc = project.load()?;
    // `--ops` renders a proposal without saving it, so a fix can be looked at beside the
    // original before anyone accepts it.
    if let Some(path) = get(argv, "--ops") {
        let src = fs::read_to_string(path).map_err(|e| io_err(Path::new(path), &e))?;
        let parsed: Value = serde_json::from_str(&src).map_err(|e| op_err(&e))?;
        let ops: Vec<Op> = match &parsed {
            Value::Array(_) => serde_json::from_value(parsed.clone()).map_err(|e| op_err(&e))?,
            Value::Object(_) => {
                vec![serde_json::from_value(parsed.clone()).map_err(|e| op_err(&e))?]
            }
            _ => return Err(usage("ops must be an array or a single op object")),
        };
        for op in &ops {
            doc.apply(op).map_err(|e| doc_err(&e))?;
        }
    }
    let comp = get(argv, "--comp").unwrap_or("main").to_string();
    let frame: u32 = get(argv, "--frame")
        .map(|s| s.parse())
        .transpose()
        .map_err(|_| usage("--frame expects an integer"))?
        .unwrap_or(0);
    let scale: f64 = get(argv, "--scale")
        .map(|s| s.parse())
        .transpose()
        .map_err(|_| usage("--scale expects a number, e.g. --scale 0.5"))?
        .unwrap_or(1.0);
    let out = get(argv, "-o")
        .or_else(|| get(argv, "--out"))
        .unwrap_or("frame.png")
        .to_string();

    let frames = doc.frame_count(&comp).map_err(|e| doc_err(&e))?;
    if frames > 0 && frame >= frames {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "out-of-range",
                "message": format!("frame {frame} is past the last frame ({})", frames - 1),
                "hint": format!("`{comp}` is {} frames at {} fps", frames, doc.fps.as_f64()),
                "fix_op": {"op": "set-comp", "comp": comp, "duration": kinema_time::ticks_to_seconds(doc.fps.frame_to_ticks(frame + 1)) as f64},
                "doc": "docs/PLAN.md#contract"
            }
        }));
    }

    let tier = Tier::from_args(argv)?;
    let started = Instant::now();
    let rendered = tier.frame(&doc, &comp, frame, scale)?;
    let path = PathBuf::from(&out);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
        }
    }
    fs::write(&path, &rendered.png).map_err(|e| io_err(&path, &e))?;
    let ms = started.elapsed().as_millis();
    Ok(json!({
        "ok": true,
        "comp": comp,
        "frame": frame,
        "time": doc.frame_time(frame),
        "timecode": kinema_time::timecode(doc.fps.frame_to_ticks(frame), doc.fps),
        "out": out,
        "bytes": rendered.png.len(),
        "size": [rendered.width, rendered.height],
        "scale": scale,
        "sha256": deps::hash_bytes(&rendered.png),
        "tier": tier.name(),
        "frame_hash": deps::hash_frame(&doc, &comp, frame, tier.name()),
        "layers": rendered.layers.iter().map(|l| json!({"id": l.id, "kind": l.kind, "opacity": l.opacity, "matte": l.matte})).collect::<Vec<_>>(),
        "matte_sources": rendered.matte_sources,
        "samples": rendered.samples,
        "skipped": rendered.skipped,
        "ms": ms,
    }))
}

/// A sequence is a directory of PNGs plus a manifest of hashes: the manifest is what an
/// encoder, a cache and a golden test all read.
fn render_sequence(argv: &[String], spec: &str) -> R {
    let project = Project::open(argv)?;
    let doc = project.load()?;
    let comp = get(argv, "--comp").unwrap_or("main").to_string();
    let scale: f64 = get(argv, "--scale")
        .map(|s| s.parse())
        .transpose()
        .map_err(|_| usage("--scale expects a number, e.g. --scale 0.5"))?
        .unwrap_or(1.0);
    let total = doc.frame_count(&comp).map_err(|e| doc_err(&e))?;
    let (start, end): (u32, u32) = if spec == "all" {
        (0, total.saturating_sub(1))
    } else {
        let (a, b) = spec
            .split_once('-')
            .ok_or_else(|| usage("--frames is `all` or `first-last`, e.g. --frames 0-59"))?;
        (
            a.trim()
                .parse()
                .map_err(|_| usage("--frames start must be an integer"))?,
            b.trim()
                .parse()
                .map_err(|_| usage("--frames end must be an integer"))?,
        )
    };
    if start > end {
        return Err(usage("the frame range is backwards"));
    }
    if end >= total {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "out-of-range",
                "message": format!("frame {end} is past the last frame ({})", total.saturating_sub(1)),
                "hint": format!("`{comp}` has {total} frames; use --frames all or a smaller end"),
                "fix_op": null,
                "doc": "docs/PLAN.md#contract",
            }
        }));
    }
    let dir = PathBuf::from(
        get(argv, "-o")
            .or_else(|| get(argv, "--out"))
            .unwrap_or("frames"),
    );
    fs::create_dir_all(&dir).map_err(|e| io_err(&dir, &e))?;
    let size = {
        let c = doc.comp(&comp).map_err(|e| doc_err(&e))?;
        [
            ((c.size[0] as f64) * scale).round().max(1.0) as u32,
            ((c.size[1] as f64) * scale).round().max(1.0) as u32,
        ]
    };

    // Incremental re-render: a frame is reusable when its identity is unchanged and the
    // file on disk is still the file we recorded. Anything else is drawn again.
    let tier = Tier::from_args(argv)?;
    let variant = tier.variant(scale);
    let mut previous: std::collections::BTreeMap<u32, Value> = std::collections::BTreeMap::new();
    if let Ok(src) = fs::read_to_string(dir.join("manifest.json")) {
        if let Some(frames) = serde_json::from_str::<Value>(&src)
            .ok()
            .and_then(|m| m.get("frames").and_then(|f| f.as_array()).cloned())
        {
            for f in frames {
                if let Some(n) = f.get("frame").and_then(|v| v.as_u64()) {
                    previous.insert(n as u32, f);
                }
            }
        }
    }

    let started = Instant::now();
    let mut frames = Vec::new();
    let mut rendered = 0usize;
    let mut reused = 0usize;
    for frame in start..=end {
        let frame_hash = deps::hash_frame(&doc, &comp, frame, &variant);
        if let Some(prev) = previous.get(&frame) {
            let file = prev
                .get("file")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let sha = prev
                .get("sha256")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let same_identity =
                prev.get("frame_hash").and_then(|v| v.as_str()) == Some(&frame_hash);
            if same_identity && !file.is_empty() {
                if let Ok(bytes) = fs::read(dir.join(file)) {
                    if deps::hash_bytes(&bytes) == sha {
                        frames.push(prev.clone());
                        reused += 1;
                        continue;
                    }
                }
            }
        }
        let out = tier.frame(&doc, &comp, frame, scale)?;
        let file = format!("frame_{frame:05}.png");
        fs::write(dir.join(&file), &out.png).map_err(|e| io_err(&dir.join(&file), &e))?;
        frames.push(json!({
            "frame": frame,
            "file": file,
            "bytes": out.png.len(),
            "sha256": deps::hash_bytes(&out.png),
            "pixels": deps::hash_bytes(&out.pixels),
            "frame_hash": frame_hash,
        }));
        rendered += 1;
    }
    let ms = started.elapsed().as_millis();
    let manifest = json!({
        "schema": "kinema/sequence/1",
        "engine": VERSION,
        "tier": tier.name(),
        "comp": comp,
        "fps": [doc.fps.0.num, doc.fps.0.den],
        "size": size,
        "doc_hash": deps::hash_doc(&doc),
        "count": frames.len(),
        "first": start,
        "last": end,
        "variant": variant,
        "scale": scale,
        "rendered": rendered,
        "reused": reused,
        "total_ms": ms,
        "frames": frames,
    });
    let manifest_path = dir.join("manifest.json");
    fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).unwrap_or_default(),
    )
    .map_err(|e| io_err(&manifest_path, &e))?;

    let mut summary = manifest.clone();
    summary["frames"] = json!({ "count": manifest["count"] });
    summary["ok"] = json!(true);
    summary["manifest"] = json!(manifest_path.display().to_string());
    Ok(summary)
}

/// Check a sequence manifest against the files on disk, and with `--render`, against a
/// fresh render. The second is the reproducibility claim: same document, same pixels.
/// What a document change actually costs: which layers moved, and how many frames the
/// renderer will have to draw again.
fn cmd_diff(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let after = project.load()?;
    let base_path = get(argv, "--from")
        .ok_or_else(|| usage("pass --from <doc.json>; the working document is the other side"))?;
    let src = fs::read_to_string(base_path).map_err(|e| io_err(Path::new(base_path), &e))?;
    let before = Doc::parse(&src).map_err(|e| doc_err(&e))?;
    let comp = get(argv, "--comp").unwrap_or("main").to_string();

    let mut layers_changed = Vec::new();
    let mut comps_changed = Vec::new();
    for (id, b) in &before.comps {
        match after.comps.get(id) {
            None => comps_changed.push(json!({ "comp": id, "change": "removed" })),
            Some(a) => {
                let mut fields = Vec::new();
                if a.size != b.size {
                    fields.push("size");
                }
                if a.duration != b.duration {
                    fields.push("duration");
                }
                if a.shutter != b.shutter {
                    fields.push("shutter");
                }
                if a.samples != b.samples {
                    fields.push("samples");
                }
                if !fields.is_empty() {
                    comps_changed
                        .push(json!({ "comp": id, "change": "changed", "fields": fields }));
                }
                for bl in &b.layers {
                    match a.layers.iter().find(|l| l.id == bl.id) {
                        None => layers_changed.push(json!({
                            "comp": id, "layer": bl.id, "change": "removed"
                        })),
                        Some(al) => {
                            let fields = differing_fields(
                                &serde_json::to_value(bl).unwrap_or(Value::Null),
                                &serde_json::to_value(al).unwrap_or(Value::Null),
                            );
                            if !fields.is_empty() {
                                layers_changed.push(json!({
                                    "comp": id, "layer": al.id, "change": "changed", "fields": fields
                                }));
                            }
                        }
                    }
                }
                for al in &a.layers {
                    if !b.layers.iter().any(|l| l.id == al.id) {
                        layers_changed.push(json!({
                            "comp": id, "layer": al.id, "change": "added"
                        }));
                    }
                }
            }
        }
    }
    for id in after.comps.keys() {
        if !before.comps.contains_key(id) {
            comps_changed.push(json!({ "comp": id, "change": "added" }));
        }
    }

    let total = after.frame_count(&comp).unwrap_or(0);
    let invalidated = (0..total)
        .filter(|f| {
            deps::hash_frame(&before, &comp, *f, "diff")
                != deps::hash_frame(&after, &comp, *f, "diff")
        })
        .count();

    let assets_changed: Vec<Value> = after
        .assets
        .iter()
        .filter(|(id, a)| before.assets.get(*id).map(|b| b != *a).unwrap_or(true))
        .map(|(id, _)| json!({ "asset": id, "change": "changed" }))
        .chain(
            before
                .assets
                .keys()
                .filter(|id| !after.assets.contains_key(*id))
                .map(|id| json!({ "asset": id, "change": "removed" })),
        )
        .collect();

    Ok(json!({
        "ok": true,
        "comp": comp,
        "doc_hash_before": deps::hash_doc(&before),
        "doc_hash_after": deps::hash_doc(&after),
        "same": deps::hash_doc(&before) == deps::hash_doc(&after),
        "comps": comps_changed,
        "layers": layers_changed,
        "assets": assets_changed,
        "frames_total": total,
        "frames_invalidated": invalidated,
        "frames_reusable": total as usize - invalidated,
    }))
}

/// Which top-level (and one level of nested) keys differ between two values.
fn differing_fields(a: &Value, b: &Value) -> Vec<String> {
    let (Some(x), Some(y)) = (a.as_object(), b.as_object()) else {
        return if a == b {
            Vec::new()
        } else {
            vec!["value".into()]
        };
    };
    let mut out = Vec::new();
    for (k, av) in x {
        match y.get(k) {
            None => out.push(k.clone()),
            Some(bv) if av == bv => {}
            Some(bv) => match (av.as_object(), bv.as_object()) {
                (Some(ao), Some(bo)) => {
                    for (ik, iv) in ao {
                        if bo.get(ik) != Some(iv) {
                            out.push(format!("{k}.{ik}"));
                        }
                    }
                    for ik in bo.keys() {
                        if !ao.contains_key(ik) {
                            out.push(format!("{k}.{ik}"));
                        }
                    }
                }
                _ => out.push(k.clone()),
            },
        }
    }
    for k in y.keys() {
        if !x.contains_key(k) {
            out.push(k.clone());
        }
    }
    out.sort();
    out
}

fn cmd_verify(argv: &[String]) -> R {
    let manifest_path =
        get(argv, "--manifest").ok_or_else(|| usage("pass --manifest <dir>/manifest.json"))?;
    let project = Project::open(argv)?;
    let doc = project.load()?;
    let src =
        fs::read_to_string(manifest_path).map_err(|e| io_err(Path::new(manifest_path), &e))?;
    let manifest: Value = serde_json::from_str(&src).map_err(|e| {
        json!({
            "ok": false,
            "error": {
                "code": "invalid-json",
                "message": e.to_string(),
                "hint": "--manifest takes a manifest.json written by `kin render --frames`",
                "fix_op": null,
                "doc": "docs/PLAN.md#contract",
            }
        })
    })?;
    let comp = manifest["comp"].as_str().unwrap_or("main").to_string();
    let scale = manifest["scale"]
        .as_f64()
        .or_else(|| {
            manifest["variant"]
                .as_str()
                .and_then(|v| v.split('@').nth(1))
                .and_then(|s| s.parse::<f64>().ok())
        })
        .unwrap_or(1.0);
    let entries = manifest["frames"].as_array().cloned().unwrap_or_default();
    if entries.is_empty() {
        return Err(usage("the manifest lists no frames"));
    }
    let re_render = has(argv, "--render");
    // Re-render on the tier that drew the sequence, so a GPU sequence verifies against
    // GPU pixels instead of failing every frame by a level or two.
    let tier = Tier::named(manifest["tier"].as_str().unwrap_or("strict"))?;
    let doc_hash = deps::hash_doc(&doc);
    let doc_changed = manifest["doc_hash"].as_str() != Some(doc_hash.as_str());
    let dir = Path::new(manifest_path).parent().unwrap_or(Path::new("."));

    let mut checked = 0usize;
    let mut mismatched = Vec::new();
    let mut missing = Vec::new();
    for entry in &entries {
        let frame = entry["frame"].as_u64().unwrap_or(0) as u32;
        let file = entry["file"].as_str().unwrap_or_default();
        let path = dir.join(file);
        if file.is_empty() || !path.exists() {
            missing.push(json!({ "frame": frame, "file": file }));
            continue;
        }
        let bytes = fs::read(&path).map_err(|e| io_err(&path, &e))?;
        if deps::hash_bytes(&bytes) != entry["sha256"].as_str().unwrap_or_default() {
            mismatched.push(json!({ "frame": frame, "reason": "file", "file": file }));
            continue;
        }
        if re_render {
            let out = tier.frame(&doc, &comp, frame, scale)?;
            let actual = deps::hash_bytes(&out.pixels);
            if actual != entry["pixels"].as_str().unwrap_or_default() {
                mismatched.push(json!({
                    "frame": frame,
                    "reason": "render",
                    "expected": entry["pixels"],
                    "actual": actual,
                }));
                continue;
            }
        }
        checked += 1;
    }
    let ok = mismatched.is_empty() && missing.is_empty();
    Ok(json!({
        "ok": ok,
        "manifest": manifest_path,
        "comp": comp,
        "checked": checked,
        "mismatched": mismatched,
        "missing": missing,
        "re_rendered": re_render,
        "doc_changed": doc_changed,
        "note": if doc_changed && re_render {
            json!("the document has changed since this sequence was rendered, so render mismatches are expected")
        } else {
            Value::Null
        },
    }))
}

fn cmd_check(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let mut doc = project.load()?;
    // Every comp by default, one with --comp. An unknown id is a typed not-found whose hint
    // lists the comps that exist, so a typo cannot pass as a clean check.
    let scope = get(argv, "--comp").unwrap_or("all").to_string();
    let comps: Vec<String> = match get(argv, "--comp") {
        Some(id) => {
            doc.comp(id).map_err(|e| doc_err(&e))?;
            vec![id.to_string()]
        }
        None => doc.comps.keys().cloned().collect(),
    };
    let frame = get(argv, "--frame").and_then(|s| s.parse::<u32>().ok());

    // Fixes are computed against one snapshot, so a batch of them can fight: the remedy
    // for CHROMA is not the remedy for READ. The fixpoint belongs to the checks crate.
    // LOUD needs the decoded audio, so the check reads the project's own files.
    let decode = |asset: &kinema_doc::Asset| -> Result<kinema_audio::Wav, String> {
        let path = video::asset_path(&project, &asset.path);
        kinema_media::audio::decode_audio(&path).map_err(|e| e.message)
    };
    let decode: checks::loud::Decoder = &decode;

    let mut fixes = Vec::new();
    let mut conflict = Value::Null;
    for comp in comps.iter().filter(|_| has(argv, "--fix")) {
        let max: usize = get(argv, "--max-steps")
            .map(|s| s.parse())
            .transpose()
            .map_err(|_| usage("--max-steps expects an integer"))?
            .unwrap_or(20);
        let report =
            checks::fixpoint_with(&doc, comp, frame, max, Some(decode)).map_err(|e| doc_err(&e))?;
        for step in &report.steps {
            project.append_journal(&json!({
                "seq": step.version,
                "at": now(),
                "actor": actor(),
                "op": step.op,
                "reason": format!("fix for {}", step.code),
                "doc_after": deps::hash_doc(&report.doc),
            }))?;
            fixes.push(json!({
                "code": step.code,
                "layer": step.layer,
                "op": step.op,
                "version": step.version,
            }));
        }
        if let Some(message) = &report.conflict {
            conflict = json!(message);
        }
        if !report.steps.is_empty() {
            project.save(&report.doc)?;
            doc = report.doc;
        }
    }

    // Each finding carries the comp it was found in, so a multi-comp check says where a defect is.
    let mut found = Vec::new();
    let mut defects = Vec::new();
    for comp in &comps {
        let mut here = checks::run_with(&doc, comp, frame, Some(decode));
        here.extend(checks::compose::compose_stale(&doc, comp, &project.dir));
        // The bake's own manifests: where the type sat (LAYOUT-*), and what moved inside it
        // (CAMERA-*). Both read files the bake wrote, so a film whose motion lives in TSX is
        // measurable instead of invisible.
        here.extend(checks::layout::layout(&doc, comp, &project.dir));
        here.extend(checks::camera::camera(&doc, comp, &project.dir));
        here.extend(checks::cue::cue_align(&doc, comp, &project.dir));
        here.extend(checks::light::light(&project.dir));
        here.extend(checks::palette::pixels(&doc, comp, &project.dir));
        here.extend(checks::text::text_defects(&doc, comp, &project.dir));
        here.extend(checks::safe::safe_area(&doc, comp, &project.dir));
        here.extend(checks::damage::damage_continuity(&doc, comp, &project.dir));
        for d in &here {
            let mut j = d.to_json();
            j["comp"] = json!(comp);
            defects.push(j);
        }
        found.extend(here);
    }
    // The craft layer, graded project-wide: was a brief written, does it cover what the film
    // actually contains, and has a skill been reworded since it was read.
    let skill_defects = checks::skills::check(&doc, &project.dir);
    for d in &skill_defects {
        defects.push(d.to_json());
    }
    found.extend(skill_defects);
    // Check extensions (Workstream R): enabled, verified or trusted ones in this project run too.
    let ext_findings = ext::project_check_findings(&project.dir);
    let mut counts = serde_json::Map::new();
    for d in &found {
        let n = counts.get(d.code).and_then(Value::as_u64).unwrap_or(0);
        counts.insert(d.code.to_string(), json!(n + 1));
    }
    for f in &ext_findings {
        let code = f["code"].as_str().unwrap_or("EXT").to_string();
        let n = counts.get(&code).and_then(Value::as_u64).unwrap_or(0);
        counts.insert(code, json!(n + 1));
        defects.push(f.clone());
    }
    let ext_errors = ext_findings.iter().filter(|f| f["severity"] == json!("error")).count();
    let errors = found.iter().filter(|d| d.severity == "error").count() + ext_errors;
    let warnings = found.len() + ext_findings.len() - errors;
    // A fired detector points at the skill whose asserts claim it, so the reading that
    // explains a finding is one lookup away.
    let mut fired = serde_json::Map::new();
    for d in &found {
        let ids = checks::skills::skills_for_code(d.code);
        if !ids.is_empty() {
            fired.insert(d.code.to_string(), json!(ids));
        }
    }
    Ok(json!({
        "ok": errors == 0,
        "version": doc.version,
        "doc_hash": deps::hash_doc(&doc),
        "comp": scope,
        "comps": comps,
        "errors": errors,
        "warnings": warnings,
        "counts": counts,
        "skills_for_fired": fired,
        "fixed": if has(argv, "--fix") { json!(fixes) } else { Value::Null },
        "fix_conflict": conflict,
        "defects": defects,
        "note": if found.is_empty() { Value::Null } else { json!("every defect carries a fix_op you can apply with `kin apply`") },
    }))
}

fn cmd_credits(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let doc = project.load()?;
    let mut entries = Vec::new();
    for (id, asset) in &doc.assets {
        let credit = asset.licence.as_ref().and_then(|l| l.credit_line(asset));
        // A compose asset is this project's own output: frames rendered from a composition in this
        // repository. It has no upstream licence to declare, and demanding one for it would make
        // every baked shot a release blocker. What the frames were built from (a model, a photo)
        // is a separate asset with its own datablock and its own credit.
        if asset.kind == "compose" {
            entries.push(json!({
                "id": id,
                "kind": asset.kind,
                "path": asset.path,
                "spdx": Value::Null,
                "credit": Value::Null,
                "release_ok": true,
                "problem": Value::Null,
                "note": "this project's own render of a composition; its sources carry the credits",
            }));
            continue;
        }
        let known = asset
            .licence
            .as_ref()
            .map(|l| l.is_known())
            .unwrap_or(false);
        let commercial = asset
            .licence
            .as_ref()
            .map(|l| l.commercial_ok)
            .unwrap_or(false);
        entries.push(json!({
            "id": id,
            "kind": asset.kind,
            "path": asset.path,
            "spdx": asset.licence.as_ref().map(|l| l.spdx.clone()),
            "credit": credit,
            "release_ok": known && commercial,
            "problem": match (&asset.licence, known, commercial) {
                (None, _, _) => Some("no licence datablock"),
                (Some(_), false, _) => Some("licence is unknown; it was not guessed for you"),
                (Some(_), true, false) => Some("licence forbids commercial use"),
                _ => None,
            },
        }));
    }
    let licences_ok = entries.iter().all(|e| e["release_ok"] == json!(true));
    // A release render also refuses a film that was made without the craft layer: a missing
    // or tampered brief is a SKILL-BRIEF error, and an incomplete one is a SKILL-GAP. Bake
    // and render stay unblocked, so the engine remains headless.
    let skill_errors: Vec<Value> = checks::skills::check(&doc, &project.dir)
        .iter()
        .filter(|d| d.severity == "error")
        .map(|d| d.to_json())
        .collect();
    let release_ok = licences_ok && skill_errors.is_empty();
    let mut out = json!({
        "ok": true,
        "assets": entries,
        "licences_ok": licences_ok,
        "skills_ok": skill_errors.is_empty(),
        "skill_errors": skill_errors,
        "release_ok": release_ok,
        "note": "a release render refuses unknown licences, missing credits, and a missing or incomplete brief",
    });
    // With --emit the same report is also written to credits.json and credits.txt.
    if let Some(dir) = get(argv, "--emit") {
        let extra = assets::emit_credits(Path::new(dir), &doc, &out)?;
        if let Some(keys) = extra.as_object() {
            for (k, v) in keys {
                out[k.as_str()] = v.clone();
            }
        }
    }
    Ok(out)
}

fn cmd_undo(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let mut doc = project.load()?;
    let steps: usize = get(argv, "--steps")
        .map(|s| s.parse())
        .transpose()
        .map_err(|_| usage("--steps expects an integer"))?
        .unwrap_or(1);
    let path = project.journal_path();
    let src = fs::read_to_string(&path).unwrap_or_default();
    let entries: Vec<Value> = src
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let inverses: Vec<Value> = entries
        .iter()
        .rev()
        .filter_map(|e| e.get("inverse").cloned())
        .filter(|v| !v.is_null())
        .collect();
    if inverses.is_empty() {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "nothing-to-undo",
                "message": "the journal holds no inverses",
                "hint": "only applied ops are invertible; `new` and journal-less edits are not",
                "fix_op": null,
                "doc": "docs/PLAN.md#contract",
            }
        }));
    }
    let mut undone = Vec::new();
    for inv in inverses.iter().take(steps.min(inverses.len())) {
        let op: Op = serde_json::from_value(inv.clone()).map_err(|e| op_err(&e))?;
        let before = deps::hash_doc(&doc);
        let res = doc.apply(&op).map_err(|e| doc_err(&e))?;
        undone.push(json!({
            "op": op,
            "version": res.version,
            "inverse": res.inverse,
        }));
        if !has(argv, "--dry-run") {
            project.append_journal(&json!({
                "seq": doc.version,
                "at": now(),
                "actor": actor(),
                "op": op,
                "reason": "undo",
                "inverse": res.inverse,
                "doc_before": before,
                "doc_after": deps::hash_doc(&doc),
            }))?;
        }
    }
    if !has(argv, "--dry-run") {
        project.save(&doc)?;
    }
    Ok(json!({
        "ok": true,
        "dry_run": has(argv, "--dry-run"),
        "undone": undone,
        "version": doc.version,
        "doc_hash": deps::hash_doc(&doc),
    }))
}

/// Licences are looked up, never guessed. An unrecognised SPDX string is a refusal, not
/// a licence with everything set to false.
fn licence_flags(spdx: &str) -> Option<(bool, bool, bool, bool)> {
    let key = spdx.trim().to_ascii_lowercase();
    let flags = match key.as_str() {
        "cc0-1.0" | "cc0" => (false, true, true, false),
        "cc-by-4.0" | "cc-by-3.0" => (true, true, true, false),
        "cc-by-sa-4.0" | "cc-by-sa-3.0" => (true, true, true, true),
        "cc-by-nc-4.0" | "cc-by-nc-3.0" => (true, false, true, false),
        "cc-by-nd-4.0" => (true, true, false, false),
        "mit" | "apache-2.0" | "bsd-3-clause" => (true, true, true, false),
        "ofl-1.1" | "ofl-1.0" => (true, true, true, false),
        // Public-domain works with no licence to read (a US government work such as NASA's imagery,
        // or a work out of copyright): no attribution owed, commercial use and derivatives allowed.
        "public-domain" | "pd" | "pdm-1.0" => (false, true, true, false),
        "unknown" => (false, false, false, false),
        _ => return None,
    };
    Some(flags)
}

fn kind_from_path(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "tif" | "tiff" | "exr" => "image",
        "wav" | "mp3" | "flac" | "ogg" | "aif" | "aiff" => "audio",
        "mp4" | "mov" | "mkv" | "webm" => "video",
        "ttf" | "otf" | "woff" | "woff2" => "font",
        "glb" | "gltf" | "obj" | "fbx" => "model",
        "hdr" | "hdri" => "hdri",
        _ => "image",
    }
}

/// `kin audio info <file.wav | asset-id>`: what the engine hears in one file.
fn cmd_audio(argv: &[String]) -> R {
    let pos = positionals(argv);
    let sub = pos.get(1).map(String::as_str).unwrap_or("");
    match sub {
        "info" => {}
        "hear" => return cmd_audio_hear(argv, &pos),
        "fingerprint" => return cmd_audio_fingerprint(argv, &pos),
        "compare" => return cmd_audio_compare(argv, &pos),
        "synth" => return cmd_audio_synth(argv, &pos),
        "mix" => return cmd_audio_mix(argv),
        "pick" => return cmd_audio_pick(argv, &pos),
        "master" => return cmd_audio_master(argv),
        "cue" => return cmd_audio_cue(argv, &pos),
        "fit-music" => return cmd_audio_fit_music(argv, &pos),
        "audit" => return cmd_audio_audit(&pos),
        "chain" => return sound::chain_cmd(argv),
        "clean" => return sound::clean_cmd(argv),
        "room" => return sound::room_cmd(argv),
        "stage" => return sound::stage_cmd(argv),
        "kit" => return sound::kit_cmd(argv),
        "transcribe" => return sound::transcribe_cmd(argv),
        "cut" => return sound::cut_cmd(argv),
        _ => return Err(not_implemented("audio")),
    }
    let Some(target) = pos.get(2) else {
        return Err(usage(
            "kin audio info <file.wav|asset-id> [--project <dir>]",
        ));
    };
    // A path on disk wins; otherwise the argument may name an asset in the project.
    let mut path = PathBuf::from(target);
    let mut asset_id = None;
    if !path.exists() {
        if let Ok(project) = Project::open(argv) {
            let doc = project.load()?;
            if let Some(asset) = doc.assets.get(target.as_str()) {
                if asset.kind != "audio" {
                    return Err(json!({
                        "ok": false,
                        "error": {
                            "code": "audio-wrong-kind",
                            "message": format!("asset `{target}` is a {}, not audio", asset.kind),
                            "hint": "pass an audio asset id or a path to a WAV",
                            "fix_op": null,
                            "doc": "docs/PLAN.md#audio",
                        }
                    }));
                }
                let inside = project.dir.join(&asset.path);
                path = if inside.exists() {
                    inside
                } else {
                    PathBuf::from(&asset.path)
                };
                asset_id = Some(asset.id.clone());
            }
        }
    }
    let bytes = fs::read(&path).map_err(|e| io_err(&path, &e))?;
    let wav = kinema_audio::parse_wav(&bytes)
        .map_err(|e| json!({ "ok": false, "error": e.to_json() }))?;
    let mut audio = kinema_audio::analyze(&wav);
    audio["decoder"] = json!("wav");
    Ok(json!({
        "ok": true,
        "file": path.display().to_string(),
        "asset": asset_id,
        "bytes": bytes.len(),
        "digest": deps::hash_bytes(&bytes),
        "audio": audio,
    }))
}

fn template_err(e: kinema_templates::TemplateError) -> Value {
    json!({ "ok": false, "error": e.to_json() })
}

fn read_template(path: &str) -> Result<kinema_templates::Template, Value> {
    let p = PathBuf::from(path);
    let src = fs::read_to_string(&p).map_err(|e| io_err(&p, &e))?;
    serde_json::from_str(&src).map_err(|e| {
        json!({
            "ok": false,
            "error": {
                "code": "template-unreadable",
                "message": e.to_string(),
                "hint": "a template is the manifest JSON that `kin template save` writes; unknown fields are refused",
                "fix_op": null,
                "doc": kinema_templates::TEMPLATE_DOC,
            }
        })
    })
}

/// `kin template save|check|apply`. Stateless like everything else: `apply` returns ops and
/// the instance link, and `kin apply --ops` is what changes the document.
fn cmd_template(argv: &[String]) -> R {
    let pos = positionals(argv);
    match pos.get(1).map(String::as_str).unwrap_or("") {
        "save" => {
            // --from comp:<id>/layer:<id> --id <template id> -o template.json
            let Some(from) = get(argv, "--from") else {
                return Err(usage(
                    "kin template save --from comp:<id>/layer:<id> --id <name> -o <file.json>",
                ));
            };
            let (Some(id), Some(out)) = (
                get(argv, "--id"),
                get(argv, "-o").or_else(|| get(argv, "--out")),
            ) else {
                return Err(usage(
                    "kin template save --from comp:<id>/layer:<id> --id <name> -o <file.json>",
                ));
            };
            let parsed = from
                .strip_prefix("comp:")
                .and_then(|r| r.split_once("/layer:"));
            let Some((comp, layer)) = parsed else {
                return Err(usage(
                    "--from is comp:<comp id>/layer:<layer id>, e.g. comp:main/layer:title",
                ));
            };
            let project = Project::open(argv)?;
            let doc = project.load()?;
            let (template, promoted) = kinema_templates::save_from_reported(&doc, comp, layer, id)
                .map_err(template_err)?;
            let body = serde_json::to_string_pretty(&template).unwrap_or_default();
            let path = PathBuf::from(out);
            fs::write(&path, body.as_bytes()).map_err(|e| io_err(&path, &e))?;
            Ok(json!({
                "ok": true,
                "template": out,
                "id": template.id,
                "version": template.version,
                "layers": template.body.len(),
                "params": template.params.keys().collect::<Vec<_>>(),
                "promoted": promoted.iter().map(|p| json!({"path": p.path, "param": p.param, "value": p.value})).collect::<Vec<_>>(),
                "releasable": template.releasable(),
                "note": "the licence is `unknown` until you fill it in, so a release render will refuse this template",
            }))
        }
        "check" => {
            let Some(file) = pos.get(2) else {
                return Err(usage("kin template check <template.json>"));
            };
            let t = read_template(file)?;
            kinema_templates::validate(&t).map_err(template_err)?;
            Ok(
                json!({ "ok": true, "id": t.id, "version": t.version, "releasable": t.releasable() }),
            )
        }
        "apply" => {
            // kin template apply <template.json> --comp main --at 1.2 --instance intro1 --set text="Hello" -o ops.json
            let Some(file) = pos.get(2) else {
                return Err(usage("kin template apply <template.json> --comp <id> --at <seconds> --instance <id> [--set name=value]... [-o ops.json]"));
            };
            let t = read_template(file)?;
            let comp = get(argv, "--comp").unwrap_or("main");
            let at: f64 = get(argv, "--at")
                .map(|s| s.parse().map_err(|_| usage("--at takes seconds")))
                .transpose()?
                .unwrap_or(0.0);
            let Some(instance) = get(argv, "--instance") else {
                return Err(usage("--instance <id> names this use of the template; its layer ids are prefixed with it"));
            };
            let mut overrides = serde_json::Map::new();
            for kv in get_all(argv, "--set") {
                let Some((k, v)) = kv.split_once('=') else {
                    return Err(usage(&format!("--set takes name=value, got `{kv}`")));
                };
                // JSON where it parses (numbers, bools), a plain string otherwise.
                let val = serde_json::from_str::<Value>(v).unwrap_or_else(|_| json!(v));
                overrides.insert(k.to_string(), val);
            }
            let inst =
                kinema_templates::instantiate(&t, comp, at, &Value::Object(overrides), instance)
                    .map_err(template_err)?;
            // The layers, then the record that they came from this template, so applying the
            // ops leaves the document able to say where they came from.
            let mut all = inst.ops.clone();
            all.push(Op::SetInstance {
                id: inst.instance.instance_id.clone(),
                instance: kinema_doc::Instance {
                    template: inst.instance.template_id.clone(),
                    version: inst.instance.template_version.clone(),
                    comp: comp.to_string(),
                    layers: inst.layer_ids.clone(),
                    overrides: inst.instance.overrides.clone(),
                },
                reason: format!(
                    "record that `{}` came from {}@{}",
                    inst.instance.instance_id,
                    inst.instance.template_id,
                    inst.instance.template_version
                ),
            });
            let ops = serde_json::to_value(&all).unwrap_or(Value::Null);
            if let Some(out) = get(argv, "-o").or_else(|| get(argv, "--out")) {
                let path = PathBuf::from(out);
                fs::write(
                    &path,
                    serde_json::to_string_pretty(&ops)
                        .unwrap_or_default()
                        .as_bytes(),
                )
                .map_err(|e| io_err(&path, &e))?;
            }
            Ok(json!({
                "ok": true,
                "ops": ops,
                "layer_ids": inst.layer_ids,
                "instance": {
                    "instance_id": inst.instance.instance_id,
                    "template_id": inst.instance.template_id,
                    "template_version": inst.instance.template_version,
                    "overrides": inst.instance.overrides,
                },
                "next": "kin apply --ops <file> inserts the layers and records the instance in the document",
            }))
        }
        _ => Err(usage("kin template save|check|apply")),
    }
}

fn audio_err(e: kinema_audio::AudioError) -> Value {
    json!({ "ok": false, "error": e.to_json() })
}

fn load_wav(path: &str) -> Result<(kinema_audio::Wav, Vec<u8>), Value> {
    let p = PathBuf::from(path);
    let bytes = fs::read(&p).map_err(|e| io_err(&p, &e))?;
    let wav = kinema_audio::parse_wav(&bytes).map_err(audio_err)?;
    Ok((wav, bytes))
}

/// Every value of a repeatable flag, in order: `--bed a.wav --bed b.wav`.
fn get_all<'a>(argv: &'a [String], name: &str) -> Vec<&'a str> {
    argv.iter()
        .enumerate()
        .filter(|(_, a)| a.as_str() == name)
        .filter_map(|(i, _)| argv.get(i + 1).map(String::as_str))
        .collect()
}

// ---------------------------------------------------------------- moves

fn move_err(e: kinema_moves::Error) -> Value {
    json!({ "ok": false, "error": e.to_json() })
}

/// A numeric flag, or a usage error naming it.
fn flag_f64(argv: &[String], name: &str) -> Result<Option<f64>, Value> {
    get(argv, name)
        .map(|s| {
            s.parse::<f64>()
                .map_err(|_| usage(&format!("{name} expects a number, got `{s}`")))
        })
        .transpose()
}

/// `--targets title,bg:0.2` into the pairs the library moves: a bare id moves with the
/// camera, `id:factor` gives the plane its own parallax.
fn parse_targets(argv: &[String]) -> Result<Vec<(String, f64)>, Value> {
    let Some(spec) = get(argv, "--targets") else {
        return Err(usage(
            "kin moves apply <id> --comp <id> --targets <layer>[:<parallax>],... --at <seconds> --duration <seconds>",
        ));
    };
    let mut out: Vec<(String, f64)> = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (id, factor) = match part.rsplit_once(':') {
            Some((id, f)) => (
                id.trim(),
                f.trim()
                    .parse::<f64>()
                    .map_err(|_| move_err(kinema_moves::Error::BadTarget(part.to_string())))?,
            ),
            None => (part, 1.0),
        };
        if id.is_empty() || !factor.is_finite() {
            return Err(move_err(kinema_moves::Error::BadTarget(part.to_string())));
        }
        out.push((id.to_string(), factor));
    }
    if out.is_empty() {
        return Err(usage(
            "--targets takes at least one layer id, e.g. --targets title or --targets bg:0.2,hero:1.0",
        ));
    }
    Ok(out)
}

/// The native 2D motion vocabulary: 13 recipes that turn into ordinary keyframe ops.
/// `kin retime <comp> <layer> (--ramp <from>:<to> | --freeze <at>:<duration> | --reverse)`:
/// emits the set-prop ops for a keyframed `media.time`. Does not mutate the document.
fn cmd_retime(argv: &[String]) -> R {
    let usage_line = "kin retime <comp> <layer> (--ramp <from>:<to> | --freeze <at>:<duration> | --reverse) [--at T --duration D --ease E] [-o ops.json]";
    let pos = positionals(argv);
    let (Some(comp), Some(layer)) = (pos.get(1), pos.get(2)) else {
        return Err(usage(usage_line));
    };
    let pair = |name: &str, s: &str| -> Result<(f64, f64), Value> {
        let (a, b) = s
            .split_once(':')
            .ok_or_else(|| usage(&format!("{name} takes two numbers, `<a>:<b>`, not `{s}`")))?;
        let parse = |x: &str| {
            x.trim()
                .parse::<f64>()
                .map_err(|_| usage(&format!("{name} expects numbers, got `{s}`")))
        };
        Ok((parse(a)?, parse(b)?))
    };
    let ramp = get(argv, "--ramp");
    let freeze = get(argv, "--freeze");
    let reverse = argv.iter().any(|a| a == "--reverse");
    let chosen = [ramp.is_some(), freeze.is_some(), reverse]
        .iter()
        .filter(|x| **x)
        .count();
    if chosen != 1 {
        return Err(usage(usage_line));
    }
    let spec = if let Some(s) = ramp {
        let (from, to) = pair("--ramp", s)?;
        retime::Spec::Ramp { from, to }
    } else if let Some(s) = freeze {
        let (at, duration) = pair("--freeze", s)?;
        retime::Spec::Freeze { at, duration }
    } else {
        retime::Spec::Reverse
    };
    let at = flag_f64(argv, "--at")?;
    let duration = flag_f64(argv, "--duration")?;
    let ease = get(argv, "--ease");
    let project = Project::open(argv)?;
    let doc = project.load()?;
    check_expect_version(argv, &doc)?;
    let plan = retime::plan(&doc, comp, layer, spec, at, duration, ease).map_err(|r| {
        json!({"ok": false, "error": {"code": r.code, "message": r.message, "hint": r.hint, "fix_op": null}})
    })?;
    let ops = Value::Array(plan.ops.clone());
    let count = plan.ops.len();
    let out = get(argv, "-o").or_else(|| get(argv, "--out"));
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
    let mut body = plan.to_json();
    body["ok"] = json!(true);
    body["comp"] = json!(comp);
    body["layer"] = json!(layer);
    body["count"] = json!(count);
    body["ops"] = ops;
    body["out"] = json!(out);
    body["version"] = json!(doc.version);
    body["doc_hash"] = json!(deps::hash_doc(&doc));
    body["next"] = json!(if matches!(spec, retime::Spec::Freeze { .. }) {
        "kin apply --ops <file|-> writes these; the layer is longer by the freeze, and the comp keeps its own duration, so extend the comp if the clip should not be cut"
    } else {
        "kin apply --ops <file|-> writes these; every op carries a reason and an inverse, and the retime does not mutate the document by itself"
    });
    Ok(body)
}

fn cmd_moves(argv: &[String]) -> R {
    let pos = positionals(argv);
    match pos.get(1).map(String::as_str).unwrap_or("list") {
        "list" => {
            let family = get(argv, "--family");
            if let Some(f) = family {
                if !kinema_moves::families().contains(&f) {
                    return Err(json!({
                        "ok": false,
                        "error": {
                            "code": "move-family-unknown",
                            "message": format!("no family `{f}`"),
                            "hint": format!("families: {}", kinema_moves::families().join(", ")),
                            "fix_op": null,
                            "doc": kinema_moves::MOVE_DOC,
                        }
                    }));
                }
            }
            let picked: Vec<&kinema_moves::Move> = match family {
                Some(f) => kinema_moves::by_family(f),
                None => kinema_moves::moves().iter().collect(),
            };
            let moves: Vec<Value> = picked
                .iter()
                .map(|m| {
                    json!({
                        "id": m.id,
                        "title": m.title,
                        "family": m.family,
                        "summary": m.summary,
                        "when": m.when,
                        "duration": m.duration,
                        "default_duration": m.default_duration,
                        "ease": m.ease,
                        "stages": m.stages.len(),
                        "hold_s": m.hold_s,
                        "shutter": m.shutter,
                        "rig_hint": m.rig_hint,
                    })
                })
                .collect();
            Ok(json!({
                "ok": true,
                "count": moves.len(),
                "family": family,
                "families": kinema_moves::families(),
                "moves": moves,
                "tip": "kin moves show <id> for the stages and the notes; kin moves apply <id> --comp <id> --targets <layer>,... --at <s> --duration <s> turns one into ops",
            }))
        }
        "show" => {
            let Some(id) = pos.get(2) else {
                return Err(usage("kin moves show <id>"));
            };
            let Some(m) = kinema_moves::find(id) else {
                return Err(move_err(kinema_moves::Error::UnknownMove(id.clone())));
            };
            Ok(json!({
                "ok": true,
                "move": m,
                "doc": kinema_moves::MOVE_DOC,
            }))
        }
        "apply" => {
            // kin moves apply rise --comp main --targets title --at 0 --duration 0.6 -o ops.json
            let usage_line = "kin moves apply <id> --comp <id> --targets <layer>[:<parallax>],... --at <seconds> --duration <seconds> [--intensity <f>] [-o ops.json]";
            let Some(id) = pos.get(2) else {
                return Err(usage(usage_line));
            };
            let Some(m) = kinema_moves::find(id) else {
                return Err(move_err(kinema_moves::Error::UnknownMove(id.clone())));
            };
            let comp = get(argv, "--comp").unwrap_or("main").to_string();
            let at = flag_f64(argv, "--at")?.unwrap_or(0.0);
            let duration = flag_f64(argv, "--duration")?.unwrap_or(m.default_duration);
            let intensity = flag_f64(argv, "--intensity")?.unwrap_or(1.0);
            let targets = parse_targets(argv)?;
            let project = Project::open(argv)?;
            let doc = project.load()?;
            check_expect_version(argv, &doc)?;
            let ops = kinema_moves::apply(m, &doc, &comp, &targets, at, duration, intensity)
                .map_err(move_err)?;
            let ops = Value::Array(ops);
            let count = ops.as_array().map(Vec::len).unwrap_or(0);
            let out = get(argv, "-o").or_else(|| get(argv, "--out"));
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
                "id": m.id,
                "title": m.title,
                "family": m.family,
                "comp": comp,
                "at": at,
                "duration": duration,
                "intensity": intensity,
                "ease": m.ease,
                "hold_s": m.hold_s,
                "shutter": m.shutter,
                "sound": m.sound,
                "targets": targets.iter().map(|(l, p)| json!({"layer": l, "parallax": p})).collect::<Vec<_>>(),
                "version": doc.version,
                "doc_hash": deps::hash_doc(&doc),
                "count": count,
                "ops": ops,
                "out": out,
                "next": if count == 0 {
                    "this recipe moves nothing on these layers; check the recipe's stages against what the layer already does"
                } else {
                    "kin apply --ops <file|-> writes these; every op carries a reason and an inverse, and the move does not mutate the document by itself"
                },
            }))
        }
        "curves" => cmd_moves_curves(argv),
        "presets" => {
            // The generated catalogue, so an agent gets the curve numbers offline.
            match kinema_moves::curves::bundled() {
                Some(catalog) => Ok(json!({
                    "ok": true,
                    "catalog": catalog,
                    "skill": "motion-curves",
                    "tip": "kin skills show motion-curves reads the prose; kin moves curves --from <pack.prfpset> re-derives the numbers from a Premiere pack",
                })),
                None => Err(json!({
                    "ok": false,
                    "error": {
                        "code": "curves-missing",
                        "message": "the bundled curve catalogue could not be read",
                        "hint": "regenerate it with `kin moves curves --from <pack.prfpset> -o crates/kinema-moves/assets/curves.json`",
                        "fix_op": null,
                        "doc": kinema_moves::MOVE_DOC,
                    }
                })),
            }
        }
        other => Err(usage(&format!(
            "moves is list, show, apply, curves or presets, not `{other}`"
        ))),
    }
}

/// `kin moves curves --from <pack.prfpset> [--from <pack2>] [--field-map a|b] [--min-count <n>] [-o out.json]`:
/// decode Premiere packs into curve families with their numbers and durations. The packs are read
/// where they lie and nothing of theirs is copied out; only the curve numbers and timings are
/// reported.
fn cmd_moves_curves(argv: &[String]) -> R {
    const USAGE: &str = "kin moves curves --from <pack.prfpset> [--from <pack2>] [--field-map a|b] [--min-count <n>] [-o <out.json>]";
    let mut froms: Vec<PathBuf> = Vec::new();
    let mut i = 0usize;
    while i < argv.len() {
        if argv[i] == "--from" {
            match argv.get(i + 1) {
                Some(v) => froms.push(PathBuf::from(v)),
                None => return Err(usage(USAGE)),
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    if froms.is_empty() {
        return Err(usage(USAGE));
    }
    let forced = match get(argv, "--field-map").unwrap_or("auto") {
        "a" | "out-first" => Some(kinema_moves::curves::HYPOTHESES[0]),
        "b" | "in-first" => Some(kinema_moves::curves::HYPOTHESES[1]),
        "auto" => None,
        other => {
            return Err(json!({
                "ok": false,
                "error": {
                    "code": "curves-bad-field-map",
                    "message": format!("`{other}` is not a field map"),
                    "hint": "--field-map takes auto (default), a (out handle first) or b (in handle first)",
                    "fix_op": null,
                    "doc": kinema_moves::MOVE_DOC,
                }
            }))
        }
    };
    let min_count = flag_f64(argv, "--min-count")?.unwrap_or(3.0).max(1.0) as usize;
    let mut packs = Vec::new();
    for path in &froms {
        packs.push(
            kinema_moves::curves::read_pack(path, forced).map_err(|message| {
                json!({
                    "ok": false,
                    "error": {
                        "code": "curves-unreadable",
                        "message": message,
                        "hint": "pass a Premiere .prfpset (XML) file; the two reference packs are \"Lava's Everything Editing Pack.prfpset\" and \"Malice Smooth Editing Pack.prfpset\"",
                        "fix_op": null,
                        "doc": kinema_moves::MOVE_DOC,
                    }
                })
            })?,
        );
    }
    let mut catalog = kinema_moves::curves::catalogue_json(&packs);
    // Re-derive the families at the requested minimum, which the shared helper fixed at 3. Only
    // the segments the compositor model explains are counted, so a non-Bézier mode cannot put a
    // shape into a family it does not belong to.
    let segments = kinema_moves::curves::plausible_segments(&packs);
    if let Some(obj) = catalog.as_object_mut() {
        let rows: Vec<Value> = kinema_moves::curves::catalogue(&segments, min_count)
            .into_iter()
            .map(|f| {
                json!({
                    "id": f.id,
                    "ease": f.bezier.css(),
                    "count": f.count,
                    "share": (f.share * 1000.0).round() / 1000.0,
                    "median_duration_s": (f.median_duration_s * 1000.0).round() / 1000.0,
                    "duration_range_s": [
                        (f.duration_range_s[0] * 1000.0).round() / 1000.0,
                        (f.duration_range_s[1] * 1000.0).round() / 1000.0,
                    ],
                    "median_frames": (f.median_frames * 10.0).round() / 10.0,
                })
            })
            .collect();
        obj.insert("families".into(), Value::Array(rows));
    }
    let out = get(argv, "-o").or_else(|| get(argv, "--out"));
    if let Some(path) = out {
        let p = PathBuf::from(path);
        fs::write(
            &p,
            serde_json::to_string_pretty(&catalog)
                .unwrap_or_default()
                .as_bytes(),
        )
        .map_err(|e| io_err(&p, &e))?;
    }
    Ok(json!({
        "ok": true,
        "catalog": catalog,
        "out": out,
        "tip": "write the families into the motion-curves skill; the numbers are the reference, the prose is the judgement",
    }))
}

/// The default ease for a camera move: the house ease-out, the one the starter document uses.
const CAMERA_EASE: &str = "bezier(.2,.9,.1,1)";

fn required_f64(argv: &[String], name: &str) -> Result<f64, Value> {
    flag_f64(argv, name)?.ok_or_else(|| usage(&format!("{name} is required")))
}

/// `kin camera create|push|explode`: 2.5D camera moves as ops. Nothing is written here. The
/// emitted ops go through `kin apply`, where they are journalled and undoable like any edit.
/// `kin shape svg "<path data>" --comp <comp> --layer <id> [--no-fit] [-o <ops.json>]`: turn SVG
/// path data (M L H V C S Q T Z, absolute or relative, one subpath) into a path layer's points,
/// handles and closed flag, as set-prop ops. The path is fitted to a box of its own size unless
/// `--no-fit`, which keeps its coordinates as written.
fn cmd_shape(argv: &[String]) -> R {
    let pos = positionals(argv);
    const USAGE: &str =
        "kin shape svg \"<path data>\" --comp <comp> --layer <id> [--no-fit] [-o <ops.json>]";
    if pos.get(1).map(String::as_str) != Some("svg") {
        return Err(usage(USAGE));
    }
    let Some(d) = pos.get(2).cloned() else {
        return Err(usage(USAGE));
    };
    let (Some(comp), Some(layer)) = (get(argv, "--comp"), get(argv, "--layer")) else {
        return Err(usage(USAGE));
    };
    let parsed = kinema_doc::svg_path::parse_svg_path(&d).map_err(|e| doc_err(&e))?;
    let fit = !argv.iter().any(|a| a == "--no-fit");
    let (path, size) = if fit {
        let (f, s) = parsed.fitted();
        (f, Some(s))
    } else {
        (parsed, None)
    };
    let base = format!("comp:{comp}/layer:{layer}/shape");
    let mut ops: Vec<Value> = vec![
        json!({"op": "set-prop", "path": format!("{base}.points"), "value": path.points,
               "reason": format!("svg path: {} anchors", path.points.len())}),
        json!({"op": "set-prop", "path": format!("{base}.handles"), "value": path.handles,
               "reason": "svg path: curve handles (empty when the path is straight)"}),
        json!({"op": "set-prop", "path": format!("{base}.closed"), "value": path.closed,
               "reason": "svg path: closed when the data ends with Z"}),
    ];
    if let Some(s) = size {
        ops.push(
            json!({"op": "set-prop", "path": format!("{base}.size"), "value": s,
                        "reason": "fit the layer box to the path"}),
        );
    }
    let count = ops.len();
    let out = get(argv, "-o").or_else(|| get(argv, "--out"));
    if let Some(p) = out {
        let p = PathBuf::from(p);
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
        "verb": "shape svg",
        "comp": comp,
        "layer": layer,
        "anchors": path.points.len(),
        "curved": !path.handles.is_empty(),
        "closed": path.closed,
        "count": count,
        "ops": ops,
        "out": out,
        "next": "kin apply --ops <file|-> writes these; the path shape must already exist as kind path",
    }))
}

fn cmd_camera(argv: &[String]) -> R {
    let pos = positionals(argv);
    let verb = pos.get(1).map(String::as_str).unwrap_or("");
    const USAGE: &str = "kin camera create <comp> [--focal <px>] | push <comp> --from-z <z> --to-z <z> --at <s> --duration <s> [--ease <e>] | explode <comp> --spread <px> [--at <s> --duration <s> --ease <e>]";
    if !matches!(verb, "create" | "push" | "explode") {
        return Err(usage(USAGE));
    }
    let Some(comp) = pos.get(2).cloned() else {
        return Err(usage(USAGE));
    };
    let ease = get(argv, "--ease").unwrap_or(CAMERA_EASE).to_string();
    let project = Project::open(argv)?;
    let doc = project.load()?;
    check_expect_version(argv, &doc)?;
    let c = doc.comp(&comp).map_err(|e| doc_err(&e))?;
    let (w, h) = (c.size[0] as f64, c.size[1] as f64);

    let mut ops: Vec<Value> = Vec::new();
    match verb {
        "create" => {
            let mut camera = json!({});
            if let Some(f) = flag_f64(argv, "--focal")? {
                camera["focal"] = json!(f);
            }
            ops.push(json!({
                "op": "set-camera", "comp": comp, "camera": camera,
                "reason": "create a 2.5D camera",
            }));
        }
        "push" => {
            let from = required_f64(argv, "--from-z")?;
            let to = required_f64(argv, "--to-z")?;
            let at = flag_f64(argv, "--at")?.unwrap_or(0.0);
            let duration = flag_f64(argv, "--duration")?.unwrap_or(1.0);
            if duration <= 0.0 {
                return Err(usage("--duration must be above zero"));
            }
            let position = c.camera.as_ref().and_then(|cam| cam.position.as_ref());
            // The dolly keeps the camera's x and y. A keyframed x or y is not overwritten silently.
            let (x, y) = match position {
                Some(p) if p.kf.is_some() => {
                    return Err(usage(
                        "the camera position is keyframed; edit its track with set-prop comp:<id>/camera.position",
                    ))
                }
                Some(p) => match p.value.as_ref().and_then(Value::as_array) {
                    Some(a) if a.len() == 3 => (
                        a[0].as_f64().unwrap_or(w / 2.0),
                        a[1].as_f64().unwrap_or(h / 2.0),
                    ),
                    _ => (w / 2.0, h / 2.0),
                },
                None => (w / 2.0, h / 2.0),
            };
            if c.camera.is_none() {
                ops.push(json!({"op": "set-camera", "comp": comp, "camera": {}, "reason": "the dolly needs a camera"}));
            }
            ops.push(json!({
                "op": "set-prop",
                "path": format!("comp:{comp}/camera.position"),
                "value": {
                    "kf": [[at, [x, y, from]], [at + duration, [x, y, to]]],
                    "ease": ease,
                },
                "reason": format!("dolly the camera from z {from} to z {to} over {duration} s"),
            }));
        }
        _ => {
            let spread = required_f64(argv, "--spread")?;
            let at = flag_f64(argv, "--at")?.unwrap_or(0.0);
            let duration = flag_f64(argv, "--duration")?.unwrap_or(1.0);
            if duration <= 0.0 {
                return Err(usage("--duration must be above zero"));
            }
            // Rank the planes by where they are now, near to far (ascending camera z, the same
            // order `paint_order` uses reversed), so the explode keeps the depth order and does
            // not depend on how the layer list runs. Ties break on the layer id.
            let mut ranked: Vec<(f64, &str, &kinema_doc::Layer)> = c
                .layers
                .iter()
                .filter(|l| l.kind != kinema_doc::LayerKind::Audio)
                .map(|l| {
                    let z = match &l.transform.z {
                        Some(p) => p.eval_f64(at, &doc).unwrap_or(0.0),
                        None => 0.0,
                    };
                    (z, l.id.as_str(), l)
                })
                .collect();
            ranked.sort_by(|a, b| {
                a.0.partial_cmp(&b.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.1.cmp(b.1))
            });
            let layers = ranked;
            // Each plane moves for half the window, and the starts are spread so the last one
            // ends with the window: the planes separate one after another, nearest first.
            let window = duration * 0.5;
            let stagger = if layers.len() > 1 {
                (duration - window) / (layers.len() as f64 - 1.0)
            } else {
                0.0
            };
            for (i, (z0, _, l)) in layers.iter().enumerate() {
                let t0 = at + i as f64 * stagger;
                let t1 = t0 + window;
                let z0 = *z0;
                let zt = i as f64 * spread;
                ops.push(json!({
                    "op": "set-prop",
                    "path": format!("comp:{comp}/layer:{}/transform.z", l.id),
                    "value": {"kf": [[t0, z0], [t1, zt]], "ease": ease},
                    "reason": format!("explode: layer {} moves to depth {zt} px", l.id),
                }));
            }
        }
    }

    let count = ops.len();
    let out = get(argv, "-o").or_else(|| get(argv, "--out"));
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
        "verb": verb,
        "comp": comp,
        "count": count,
        "ops": ops,
        "out": out,
        "version": doc.version,
        "doc_hash": deps::hash_doc(&doc),
        "next": if count == 0 {
            "no layers to move; add layers first"
        } else {
            "kin apply --ops <file|-> writes these; the camera does not change the document by itself"
        },
    }))
}

fn parse_role(
    argv: &[String],
    flag: &str,
) -> Result<Option<kinema_audio::fingerprint::Role>, Value> {
    match get(argv, flag) {
        None => Ok(None),
        Some(s) => kinema_audio::fingerprint::Role::parse(s)
            .map(Some)
            .ok_or_else(|| {
                json!({
                    "ok": false,
                    "error": {
                        "code": "audio-unknown-role",
                        "message": format!("no role named `{s}`"),
                        "hint": "roles: riser, impact, transition, bed",
                        "fix_op": null,
                        "doc": "docs/PLAN.md#audio",
                    }
                })
            }),
    }
}

// ---------------------------------------------------------------- audio: choosing and placing

/// The extensions `kin audio pick` reads off a folder.
const AUDIO_EXTS: [&str; 6] = ["wav", "mp3", "ogg", "flac", "aif", "aiff"];

/// Load audio at its own rate, WAV or compressed. Unlike `load_wav` this is the decode path, because
/// a library hand-back is usually an mp3 or an ogg and refusing it would send the user to ffmpeg.
fn load_audio_any(path: &Path) -> Result<kinema_audio::Wav, Value> {
    kinema_media::audio::decode_audio(path)
        .map_err(|e| json!({ "ok": false, "error": e.to_json() }))
}

fn looks_like_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Every audio file directly inside `dir`, in name order, so a ranking never depends on the
/// filesystem's iteration order.
fn audio_in_dir(dir: &Path) -> Result<Vec<PathBuf>, Value> {
    let entries = fs::read_dir(dir).map_err(|e| io_err(dir, &e))?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && looks_like_audio(p))
        .collect();
    files.sort();
    // A pulled sound is stored twice on purpose: the decoded 48 kHz WAV and the provider's
    // original. The WAV is what a bake reads, so the original is not a second candidate.
    let stems: std::collections::BTreeSet<String> = files
        .iter()
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
        })
        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_string))
        .collect();
    files.retain(|p| {
        let is_wav = p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("wav"));
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        is_wav || !stems.contains(stem)
    });
    Ok(files)
}

/// `kin audio pick --role impact --candidates <dir>` or `kin audio pick --role tick a.wav b.wav`.
///
/// The app chooses the sound, not the film. Each candidate is graded against the role's targets and
/// ranked; a candidate that fails prints the number that failed, so "the only download" is not a
/// quiet pass.
fn cmd_audio_pick(argv: &[String], pos: &[String]) -> R {
    use kinema_audio::pick::PickRole;
    let Some(role_raw) = get(argv, "--role").or_else(|| get(argv, "--slot")) else {
        return Err(usage(
            "kin audio pick --role impact|tick|whoosh|bed|riser (<file>... | --candidates <dir>)",
        ));
    };
    let Some(role) = PickRole::parse(role_raw) else {
        return Err(usage(&format!(
            "--role is impact, tick, whoosh, bed or riser, not `{role_raw}`"
        )));
    };
    let mut files: Vec<PathBuf> = pos
        .get(2..)
        .unwrap_or(&[])
        .iter()
        .map(PathBuf::from)
        .collect();
    if let Some(dir) = get(argv, "--candidates") {
        files.extend(audio_in_dir(Path::new(dir))?);
    }
    if files.is_empty() {
        return Err(usage(
            "nothing to pick from: name files, or point --candidates at a folder of audio",
        ));
    }
    let mut candidates = Vec::new();
    let mut unreadable = Vec::new();
    for file in &files {
        match load_audio_any(file) {
            Ok(wav) => candidates.push((file.display().to_string(), wav)),
            Err(e) => unreadable.push(json!({
                "file": file.display().to_string(),
                "why": e["error"]["message"].clone(),
            })),
        }
    }
    if candidates.is_empty() {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "audio-nothing-readable",
                "message": "not one of the candidates could be decoded",
                "hint": "supported: wav, mp3, ogg, flac, m4a and aiff; the decode error is in `unreadable`",
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
                "unreadable": unreadable,
            }
        }));
    }
    let mut out = kinema_audio::pick::pick(role, &candidates);
    out["ok"] = json!(true);
    out["unreadable"] = json!(unreadable);
    out["how"] = json!(
        "checks are measured from the samples; the winner passes every one, otherwise the set is refused"
    );
    Ok(out)
}

/// `kin audio master --sheet <sheet.json> -o out.wav [--lufs -16] [--min-lra 6]`
///
/// The default is -16 LUFS: the v5 launch film mastered at -14 was heard as "slightly loud" on the
/// owner's speakers (2026-11-20). -14 is still one flag away for platform delivery.
///
/// Render the placed cues, then master to the loudness target. The master only normalises and
/// limits peaks; the contrast comes from the role targets and the gaps between cues.
fn cmd_audio_master(argv: &[String]) -> R {
    use kinema_audio::master;
    let Some(out_path) = get(argv, "-o").or_else(|| get(argv, "--out")) else {
        return Err(usage(
            "kin audio master (--sheet <sheet.json> | --in <mix.wav>) -o out.wav [--lufs -16] [--min-lra 6] [--rate 48000]",
        ));
    };
    let target = flag_f64(argv, "--lufs")?.unwrap_or(-16.0);
    let min_lra = flag_f64(argv, "--min-lra")?.unwrap_or(master::MIN_LRA_LU);
    let rate = get(argv, "--rate")
        .map(|s| {
            s.parse::<f64>()
                .map_err(|_| usage(&format!("--rate takes a number, got `{s}`")))
        })
        .transpose()?
        .unwrap_or(48_000.0);

    let (rendered, sheet_report) = if let Some(sheet_file) = get(argv, "--sheet") {
        let path = PathBuf::from(sheet_file);
        let raw = fs::read_to_string(&path).map_err(|e| io_err(&path, &e))?;
        let parsed: Value = serde_json::from_str(&raw).map_err(|e| {
            json!({
                "ok": false,
                "error": {
                    "code": "audio-bad-cue-sheet",
                    "message": format!("{} is not JSON: {e}", path.display()),
                    "hint": "a cue sheet is {\"duration_s\":24.5,\"cues\":[{\"file\":\"a.wav\",\"role\":\"impact\",\"at\":1.95}],\"bed\":{...}}",
                    "fix_op": null,
                    "doc": "docs/AUDIO-SOURCING.md",
                }
            })
        })?;
        let sheet = master::sheet_from_json(&parsed).map_err(audio_err)?;
        // Cue paths are read relative to the sheet first, then as written, so a sheet and its
        // folder travel together.
        let base = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let mut load = |file: &str| -> Result<kinema_audio::Wav, kinema_audio::AudioError> {
            let given = PathBuf::from(file);
            let resolved = if given.exists() {
                given
            } else if base.join(file).exists() {
                base.join(file)
            } else {
                return Err(kinema_audio::AudioError {
                    code: "audio-cue-missing",
                    message: format!("the cue sheet names `{file}` and it is not on disk"),
                    hint: "pull the sound first, or write the path relative to the sheet's folder",
                });
            };
            kinema_media::audio::decode_audio(&resolved).map_err(|e| kinema_audio::AudioError {
                code: "audio-cue-unreadable",
                message: format!("{}: {}", resolved.display(), e.message),
                hint:
                    "a cue is a wav, mp3, ogg, flac or m4a; a broken file is reported, not skipped",
            })
        };
        let (wav, report) =
            master::render(&sheet, rate, master::Room::default(), &mut load).map_err(audio_err)?;
        (wav, report)
    } else if let Some(input) = get(argv, "--in") {
        let wav = load_audio_any(Path::new(input))?;
        (
            wav,
            json!({ "source": input, "note": "a premixed file: the master normalises and limits it and can only report its range" }),
        )
    } else {
        return Err(usage(
            "give --sheet <sheet.json> to place cues, or --in <mix.wav> to master a mix you already have",
        ));
    };

    let (mastered, report) = master::master(&rendered, target, min_lra);
    let bits: u16 = get(argv, "--bits")
        .and_then(|s| s.parse().ok())
        .unwrap_or(24);
    let (bytes, clipped) =
        kinema_audio::wavwrite::write_wav_counted(&mastered, bits).map_err(audio_err)?;
    let path = PathBuf::from(out_path);
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
    }
    fs::write(&path, &bytes).map_err(|e| io_err(&path, &e))?;
    let count = |v: &Value| v.get("findings").and_then(Value::as_array).map(|f| f.len()).unwrap_or(0);
    // The mix's own findings (AUDIO-JOIN, SFX-*) count as much as the master's.
    let findings = count(&report) + count(&sheet_report);
    Ok(json!({
        "ok": findings == 0,
        "file": out_path,
        "bits": bits,
        "clipped_samples": clipped,
        "digest": deps::hash_bytes(&bytes),
        "render": sheet_report,
        "master": report,
        "audio": kinema_audio::analyze(&mastered),
        "hear": kinema_audio::hear::hear(&mastered),
    }))
}

/// Read a motion series: `{"fps":24,"energy":[...]}`, `{"samples":[{"t":s,"energy":e}]}` or a
/// bare array of energies.
fn motion_series(v: &Value, default_fps: f64) -> Result<Vec<(f64, f64)>, Value> {
    let fps = v.get("fps").and_then(Value::as_f64).unwrap_or(default_fps);
    if fps <= 0.0 || !fps.is_finite() {
        return Err(usage("fps has to be above zero"));
    }
    if let Some(items) = v.get("samples").and_then(Value::as_array) {
        let mut out = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let t = item
                .get("t")
                .or_else(|| item.get("time"))
                .and_then(Value::as_f64)
                .unwrap_or(i as f64 / fps);
            let e = item
                .get("energy")
                .or_else(|| item.get("e"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            out.push((t.max(0.0), e.max(0.0)));
        }
        out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        return Ok(out);
    }
    let energies = v
        .get("energy")
        .and_then(Value::as_array)
        .or_else(|| v.as_array());
    match energies {
        Some(list) => Ok(list
            .iter()
            .enumerate()
            .map(|(i, e)| (i as f64 / fps, e.as_f64().unwrap_or(0.0).max(0.0)))
            .collect()),
        None => Err(json!({
            "ok": false,
            "error": {
                "code": "audio-bad-motion",
                "message": "the motion file holds no series",
                "hint": "pass {\"fps\":24,\"energy\":[0.1,0.4,...]} or {\"samples\":[{\"t\":0.25,\"energy\":0.4}]}",
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
            }
        })),
    }
}

/// The motion peaks a cue sheet is built from: local maxima above the mean plus half a standard
/// deviation, thinned so two cues are never closer than `min_gap`.
fn motion_peaks(series: &[(f64, f64)], min_gap: f64) -> Vec<(f64, f64)> {
    if series.len() < 3 {
        return Vec::new();
    }
    let n = series.len() as f64;
    let mean = series.iter().map(|s| s.1).sum::<f64>() / n;
    let sd = (series.iter().map(|s| (s.1 - mean).powi(2)).sum::<f64>() / n).sqrt();
    let threshold = (mean + 0.5 * sd).max(1e-6);
    let mut peaks: Vec<(f64, f64)> = (1..series.len() - 1)
        .filter(|i| {
            let (_, e) = series[*i];
            e >= threshold && e > series[i - 1].1 && e >= series[i + 1].1
        })
        .map(|i| series[i])
        .collect();
    // Strongest first, then drop anything within min_gap of a kept peak.
    peaks.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut kept: Vec<(f64, f64)> = Vec::new();
    for peak in peaks {
        if kept.iter().all(|(t, _)| (t - peak.0).abs() >= min_gap) {
            kept.push(peak);
        }
    }
    kept.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    kept
}

/// `kin audio cue`: place real files on the measured motion instead of on a fixed grid.
///
/// The roles come from the peaks themselves: the strongest quarter are hits, the next third are
/// transitions, the rest are accents. Files are taken round-robin from `--pool <dir>/<role>/` so two
/// cues of the same role are different sounds, which is the audio answer to "the same transition
/// everywhere". A transition leads its peak by 8 or 12 ms depending on which side of the phrase it
/// sits, and a cue longer than the gap to the next event is trimmed (and, within 5%, played faster)
/// to land inside it.
fn cmd_audio_cue(argv: &[String], _pos: &[String]) -> R {
    use kinema_audio::pick::PickRole;
    // The event path places on the picture's moments; the motion path (below) places on brightness.
    if get(argv, "--events").is_some() {
        return cue_events::cmd(argv);
    }
    let Some(motion) = get(argv, "--motion") else {
        return Err(usage(
            "kin audio cue (--events <events.json> | --motion <motion.json>) --pool <dir> [--duration <s>] [-o sheet.json] [--bed <wav>] [--min-gap <s>]"
        ));
    };
    let motion_path = PathBuf::from(motion);
    let raw = fs::read_to_string(&motion_path).map_err(|e| io_err(&motion_path, &e))?;
    let parsed: Value = serde_json::from_str(&raw).map_err(|e| {
        json!({
            "ok": false,
            "error": {
                "code": "audio-bad-motion",
                "message": format!("{} is not JSON: {e}", motion_path.display()),
                "hint": "the motion file is {\"fps\":24,\"energy\":[...]}, one energy per frame",
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
            }
        })
    })?;
    let default_fps = flag_f64(argv, "--fps")?.unwrap_or(24.0);
    let series = motion_series(&parsed, default_fps)?;
    let duration = flag_f64(argv, "--duration")?.or_else(|| series.last().map(|(t, _)| *t));
    let Some(duration) = duration.filter(|d| *d > 0.0) else {
        return Err(usage(
            "--duration <s> is required when the motion series does not end at the film's last frame",
        ));
    };
    let min_gap = flag_f64(argv, "--min-gap")?.unwrap_or(0.35).max(0.05);
    let pool = get(argv, "--pool").map(PathBuf::from);

    // The pool: one folder per role, or a flat folder used for every role.
    let mut role_files: Vec<(PickRole, Vec<PathBuf>)> = Vec::new();
    let mut roles_missing = Vec::new();
    for role in [
        PickRole::Impact,
        PickRole::Tick,
        PickRole::Whoosh,
        PickRole::Riser,
    ] {
        let files = match &pool {
            Some(dir) => {
                let sub = dir.join(role.name());
                if sub.is_dir() {
                    audio_in_dir(&sub)?
                } else {
                    Vec::new()
                }
            }
            None => Vec::new(),
        };
        if files.is_empty() {
            roles_missing.push(role.name());
        }
        role_files.push((role, files));
    }
    let flat: Vec<PathBuf> = match &pool {
        Some(dir) => audio_in_dir(dir)?,
        None => Vec::new(),
    };

    // Vet the pool before placing anything: a role only draws from files that pass its checks. If
    // nothing passes, the best-scoring file is used and marked, because silent cuts are worse than
    // a cue the report already names as weak.
    let mut vetted = std::collections::BTreeMap::<&'static str, usize>::new();
    let mut unvetted = Vec::new();
    for (role, files) in role_files.iter_mut() {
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

    let peaks = motion_peaks(&series, min_gap);
    if peaks.is_empty() {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "audio-no-motion-peaks",
                "message": "the motion series has no peak above the mean",
                "hint": "an all-quiet or one-frame series has nothing to cue; check that the energy came from the frame differences, not a constant",
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
                "samples": series.len(),
            }
        }));
    }

    // Rank the peaks so the strongest quarter are hits.
    let mut order: Vec<usize> = (0..peaks.len()).collect();
    order.sort_by(|a, b| {
        peaks[*b]
            .1
            .partial_cmp(&peaks[*a].1)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let hits = (peaks.len() as f64 * 0.25).ceil() as usize;
    let moves = (peaks.len() as f64 * 0.35).ceil() as usize;
    let mut role_of = vec![PickRole::Tick; peaks.len()];
    for (rank, index) in order.iter().enumerate() {
        role_of[*index] = if rank < hits {
            PickRole::Impact
        } else if rank < hits + moves {
            PickRole::Whoosh
        } else {
            PickRole::Tick
        };
    }

    let mut used = std::collections::BTreeMap::<&'static str, Vec<String>>::new();
    let mut cues = Vec::new();
    let mut offsets = Vec::new();
    for (i, (t, energy)) in peaks.iter().enumerate() {
        let role = role_of[i];
        let files = role_files
            .iter()
            .find(|(r, _)| *r == role)
            .map(|(_, f)| f.clone())
            .unwrap_or_default();
        // Round-robin: the same role never repeats a file until the pool is used up.
        let picked = if files.is_empty() {
            flat.get(i % flat.len().max(1)).cloned()
        } else {
            Some(files[i % files.len()].clone())
        };
        let Some(file) = picked else {
            continue;
        };
        let next_gap = peaks.get(i + 1).map(|(n, _)| n - t).filter(|g| *g > 0.0);
        let mut rate = 1.0;
        let mut trim: Option<(f64, f64)> = None;
        if let Some(gap) = next_gap {
            let len = load_audio_any(&file).map(|w| w.duration()).unwrap_or(0.0);
            if len > gap * 0.98 {
                // Stretch the source rather than let it cross the next event, within a semitone.
                rate = (len / gap).clamp(1.0, 1.05);
                trim = Some((0.0, (gap * rate).max(0.01)));
            } else if len > 0.0 && len < gap * 0.35 {
                // A short cue in a long space stays as it is: space is arrangement, not a defect.
            }
        }
        // A transition leads its peak; hits and accents land on it.
        let lead = match role {
            PickRole::Whoosh | PickRole::Riser => {
                if i % 2 == 0 {
                    0.012
                } else {
                    0.008
                }
            }
            _ => 0.0,
        };
        let at = (t - lead).max(0.0);
        let mut cue = json!({
            "file": file.display().to_string(),
            "role": role.name(),
            "at": (at * 1000.0).round() / 1000.0,
            "rate": (rate * 1000.0).round() / 1000.0,
            "send": if role == PickRole::Bed { 0.1 } else { 0.25 },
        });
        if let Some((from, to)) = trim {
            cue["trim"] = json!([
                (from * 1000.0).round() / 1000.0,
                (to * 1000.0).round() / 1000.0
            ]);
        }
        offsets.push(json!({
            "peak_s": (t * 1000.0).round() / 1000.0,
            "energy": (energy * 1000.0).round() / 1000.0,
            "role": role.name(),
            "lead_ms": (lead * 1000.0).round(),
            "rate": (rate * 1000.0).round() / 1000.0,
        }));
        used.entry(role.name())
            .or_default()
            .push(file.display().to_string());
        cues.push(cue);
    }

    // The bed: one real track, trimmed to the film, with a hole around the strongest hit.
    //
    // Arrangement space is the point. A bed that runs unbroken under every cue leaves nothing for
    // the hit to land in, and that is the flat mix this work exists to avoid.
    let bed = Value::Null;
    let mut bed_gaps = Vec::new();
    let mut bed_to_short = Value::Null;
    if let Some(file) = get(argv, "--bed") {
        let from = flag_f64(argv, "--bed-from")?.unwrap_or(0.0).max(0.0);
        let len = load_audio_any(Path::new(file))
            .map(|w| w.duration())
            .unwrap_or(0.0);
        if len > 0.0 && from >= len {
            return Err(usage(&format!(
                "--bed-from {from} is past the end of a {len:.2} s bed"
            )));
        }
        let to = if len > 0.0 {
            (from + duration).min(len)
        } else {
            duration
        };
        if len > 0.0 && to - from < duration - 0.05 {
            bed_to_short =
                json!({ "bed_s": ((to - from) * 1000.0).round() / 1000.0, "film_s": duration });
        }
        let gap = flag_f64(argv, "--bed-gap")?.unwrap_or(0.6).max(0.0);
        let mut spans = vec![(from, to)];
        if gap > 0.0 {
            if let Some((hit_t, _)) = order.first().map(|i| peaks[*i]) {
                let cut_in = (hit_t - 0.15).max(from);
                let cut_out = (hit_t + gap).min(to);
                if cut_in > from + 0.25 && cut_out < to - 0.25 {
                    spans = vec![(from, cut_in), (cut_out, to)];
                    bed_gaps.push(json!({
                        "from_s": (cut_in * 1000.0).round() / 1000.0,
                        "to_s": (cut_out * 1000.0).round() / 1000.0,
                        "why": "the strongest hit gets a hole to land in",
                    }));
                }
            }
        }
        for (a, b) in spans {
            cues.push(json!({
                "file": file,
                "role": "bed",
                "at": (a * 1000.0).round() / 1000.0,
                "trim": [(a * 1000.0).round() / 1000.0, (b * 1000.0).round() / 1000.0],
                "send": 0.1,
            }));
        }
    }

    // A riser that lands on the strongest hit: the one place a cue has to peak on a frame.
    if let Some((_, risers)) = role_files.iter().find(|(r, _)| *r == PickRole::Riser) {
        if let (Some(file), Some((hit_t, _))) = (risers.first(), order.first().map(|i| peaks[*i])) {
            let len = load_audio_any(file).map(|w| w.duration()).unwrap_or(0.0);
            // Its peak is its end, so a riser longer than the lead is trimmed from the head and
            // the last `lead` seconds are what plays: the rise still lands on the frame.
            let lead = hit_t.min(len);
            if len > 0.0 && lead > 0.3 {
                let head = len - lead;
                cues.push(json!({
                    "file": file.display().to_string(),
                    "role": "riser",
                    "at": ((hit_t - lead) * 1000.0).round() / 1000.0,
                    "trim": if head > 0.005 {
                        json!([(head * 1000.0).round() / 1000.0, (len * 1000.0).round() / 1000.0])
                    } else {
                        Value::Null
                    },
                    "send": 0.25,
                }));
                offsets.push(json!({
                    "peak_s": (hit_t * 1000.0).round() / 1000.0,
                    "energy": 1.0,
                    "role": "riser",
                    "lead_ms": (lead * 1000.0).round() / 1000.0,
                    "rate": 1.0,
                }));
                used.entry("riser")
                    .or_default()
                    .push(file.display().to_string());
            }
        }
    }

    let mut variety = Vec::new();
    for (role, files) in &used {
        let distinct: std::collections::BTreeSet<&String> = files.iter().collect();
        variety.push(json!({
            "role": role,
            "cues": files.len(),
            "distinct": distinct.len(),
            "same_sound": distinct.len() < files.len(),
        }));
    }
    let caught = json!({
        "duration_s": (duration * 1000.0).round() / 1000.0,
        "cues": cues,
        "bed": bed,
    });
    let report = json!({
        "ok": true,
        "peaks": peaks.len(),
        "cues": cues.len(),
        "offsets": offsets,
        "variety": variety,
        "vetted": vetted,
        "unvetted": unvetted,
        "bed_gaps": bed_gaps,
        "bed_short": bed_to_short,
        "roles_without_pool": roles_missing,
        "flat_pool": flat.len(),
        "min_gap_s": min_gap,
        "source": motion,
        "how": "peaks from the motion series; strongest quarter impact, next third transition, rest accent; round-robin per role",
    });
    match get(argv, "-o").or_else(|| get(argv, "--out")) {
        Some(out) => {
            let path = PathBuf::from(out);
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
            }
            fs::write(
                &path,
                format!(
                    "{}\n",
                    serde_json::to_string_pretty(&caught).unwrap_or_default()
                ),
            )
            .map_err(|e| io_err(&path, &e))?;
            let mut out = report;
            out["sheet"] = json!(path.display().to_string());
            Ok(out)
        }
        None => Ok(report),
    }
}

/// `kin audio audit <file>...`: what each sound is wrong for, in the mix's vocabulary.
fn cmd_audio_audit(pos: &[String]) -> R {
    let files: Vec<&String> = pos.get(2..).unwrap_or(&[]).iter().collect();
    if files.is_empty() {
        return Err(usage("kin audio audit <file>... [--role <role>]"));
    }
    let mut audited = Vec::new();
    let mut by_code = std::collections::BTreeMap::<String, usize>::new();
    for file in files {
        let wav = load_audio_any(Path::new(file.as_str()))?;
        let findings = kinema_audio::master::audit(&wav);
        for f in &findings {
            let code = f["code"].as_str().unwrap_or("?").to_string();
            *by_code.entry(code).or_default() += 1;
        }
        audited.push(json!({
            "file": file,
            "duration_s": (wav.duration() * 1000.0).round() / 1000.0,
            "findings": findings,
            "audio": kinema_audio::analyze(&wav),
        }));
    }
    let total: usize = by_code.values().sum();
    Ok(json!({
        "ok": total == 0,
        "files": audited,
        "findings": total,
        "by_code": by_code,
        "how": "each finding names the number that failed; AUDIO-FLAT, AUDIO-THIN, AUDIO-BEEP and AUDIO-DRY are measured from the samples",
    }))
}

/// `kin audio hear <file.wav>`: the bounded bundle an agent reads instead of listening.
fn cmd_audio_hear(_argv: &[String], pos: &[String]) -> R {
    let Some(file) = pos.get(2) else {
        return Err(usage("kin audio hear <file.wav>"));
    };
    let (wav, bytes) = load_wav(file)?;
    Ok(json!({
        "ok": true,
        "file": file,
        "digest": deps::hash_bytes(&bytes),
        "info": kinema_audio::analyze(&wav),
        "hear": kinema_audio::hear::hear(&wav),
    }))
}

/// `kin audio fingerprint <file.wav> [--role riser|impact|transition|bed] [--beat-ms n]`
fn cmd_audio_fingerprint(argv: &[String], pos: &[String]) -> R {
    use kinema_audio::fingerprint as fp;
    let Some(file) = pos.get(2) else {
        return Err(usage("kin audio fingerprint <file.wav> [--role <role>]"));
    };
    let (wav, _) = load_wav(file)?;
    let print = fp::fingerprint(&wav);
    let mut out = json!({ "ok": true, "file": file, "fingerprint": print.to_json() });
    if let Some(role) = parse_role(argv, "--role")? {
        out["fitness"] = match get(argv, "--beat-ms").and_then(|s| s.parse::<f64>().ok()) {
            Some(beat) => fp::fitness_with_beat(&print, role, beat),
            None => fp::fitness(&print, role),
        };
    }
    Ok(out)
}

/// `kin audio compare <a.wav> <b.wav> [--slot role] [--sheet <prefix>]`
fn cmd_audio_compare(argv: &[String], pos: &[String]) -> R {
    use kinema_audio::fingerprint as fp;
    let (Some(a), Some(b)) = (pos.get(2), pos.get(3)) else {
        return Err(usage(
            "kin audio compare <a.wav> <b.wav> [--slot riser|impact|transition|bed] [--sheet <prefix>]",
        ));
    };
    let (wa, _) = load_wav(a)?;
    let (wb, _) = load_wav(b)?;
    let role = parse_role(argv, "--slot")?;
    let mut out = fp::compare(&wa, &wb, role);
    out["ok"] = json!(true);
    out["a"] = json!(a);
    out["b"] = json!(b);
    // The sheet: spectrograms an agent that cannot hear can look at instead.
    if let Some(prefix) = get(argv, "--sheet") {
        let mut sheet = Vec::new();
        for (tag, wav) in [("a", &wa), ("b", &wb)] {
            let path = PathBuf::from(format!("{prefix}-{tag}.png"));
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
            }
            fs::write(&path, fp::spectrogram_png(wav, 768, 256)).map_err(|e| io_err(&path, &e))?;
            sheet.push(json!({
                "side": tag,
                "png": path.display().to_string(),
                "legend": fp::spectrogram_legend(wav, 768, 256),
            }));
        }
        out["sheet"] = json!(sheet);
    }
    Ok(out)
}

/// `kin audio synth <riser|tick|impact|whoosh> -o out.wav [--duration s --hz n ...]`
fn cmd_audio_synth(argv: &[String], pos: &[String]) -> R {
    let Some(kind) = pos.get(2) else {
        return Err(usage(&format!(
            "kin audio synth <{}> -o out.wav [--duration s] [--hz n] [--seed n]",
            kinema_audio::synth::KINDS.join("|")
        )));
    };
    let Some(out_path) = get(argv, "-o").or_else(|| get(argv, "--out")) else {
        return Err(usage("kin audio synth <kind> -o out.wav"));
    };
    let mut params = serde_json::Map::new();
    for (flag, key) in [
        ("--duration", "duration"),
        ("--from-hz", "from_hz"),
        ("--to-hz", "to_hz"),
        ("--hz", "hz"),
        ("--decay-ms", "decay_ms"),
        ("--centre-hz", "centre_hz"),
        ("--sample-rate", "sample_rate"),
        ("--seed", "seed"),
    ] {
        if let Some(raw) = get(argv, flag) {
            // Integers stay integers: `seed` and `sample_rate` are refused as floats.
            let v = if let Ok(n) = raw.parse::<u64>() {
                json!(n)
            } else {
                let f: f64 = raw
                    .parse()
                    .map_err(|_| usage(&format!("{flag} takes a number, got `{raw}`")))?;
                json!(f)
            };
            params.insert(key.to_string(), v);
        }
    }
    let wav =
        kinema_audio::synth::synth(kind, &Value::Object(params.clone())).map_err(audio_err)?;
    let bits: u16 = get(argv, "--bits")
        .and_then(|s| s.parse().ok())
        .unwrap_or(24);
    let (bytes, clipped) =
        kinema_audio::wavwrite::write_wav_counted(&wav, bits).map_err(audio_err)?;
    let path = PathBuf::from(out_path);
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
    }
    fs::write(&path, &bytes).map_err(|e| io_err(&path, &e))?;
    Ok(json!({
        "ok": true,
        "kind": kind,
        "file": out_path,
        "bits": bits,
        "clipped_samples": clipped,
        "params": params,
        "digest": deps::hash_bytes(&bytes),
        "rights": "generated from scratch by this build; no third-party material, no attribution owed",
        "audio": kinema_audio::analyze(&wav),
    }))
}

/// `kin audio fit-music <music.wav> --bpm 120 --downbeat 0 --length 10 -o out.wav`
/// Shortens or lengthens a cue on its own 4/4 grid, writes the WAV and an edit list beside it.
fn cmd_audio_fit_music(argv: &[String], pos: &[String]) -> R {
    use kinema_audio::musicfit::{fit, End};
    let Some(file) = pos.get(2) else {
        return Err(usage(
            "kin audio fit-music <music.wav> --bpm <n> --downbeat <s> --length <s> [--end cut|tail] -o out.wav",
        ));
    };
    let bpm = get(argv, "--bpm")
        .ok_or_else(|| usage("fit-music needs --bpm, the cue's tempo"))?
        .parse::<f64>()
        .map_err(|_| usage("--bpm takes a number, e.g. --bpm 120"))?;
    let downbeat = get(argv, "--downbeat")
        .ok_or_else(|| usage("fit-music needs --downbeat, the first downbeat in seconds"))?
        .parse::<f64>()
        .map_err(|_| usage("--downbeat takes seconds, e.g. --downbeat 0.25"))?;
    let length = get(argv, "--length")
        .ok_or_else(|| usage("fit-music needs --length, the cut's length in seconds"))?
        .parse::<f64>()
        .map_err(|_| usage("--length takes seconds, e.g. --length 10.0"))?;
    let end = End::parse(get(argv, "--end").unwrap_or("cut"))
        .ok_or_else(|| usage("--end is `cut` (stop on the bar line) or `tail` (add the last bar's decay)"))?;
    let Some(out_path) = get(argv, "-o").or_else(|| get(argv, "--out")) else {
        return Err(usage("fit-music needs -o, e.g. -o music-fit.wav"));
    };
    let (wav, _) = load_wav(file)?;
    let (fitted, report) = fit(&wav, bpm, downbeat, length, end).map_err(audio_err)?;
    let bytes = kinema_audio::wavwrite::write_wav(&fitted, 32).map_err(audio_err)?;
    let path = PathBuf::from(out_path);
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
    }
    fs::write(&path, &bytes).map_err(|e| io_err(&path, &e))?;
    let edit_path = path.with_extension("edit.json");
    let edit_json = serde_json::to_vec_pretty(&report).map_err(|e| {
        json!({ "ok": false, "error": { "code": "audio-json", "message": e.to_string(), "hint": "", "fix_op": null, "doc": "" } })
    })?;
    fs::write(&edit_path, &edit_json).map_err(|e| io_err(&edit_path, &e))?;
    Ok(json!({
        "ok": true,
        "file": out_path,
        "edit_list": edit_path.display().to_string(),
        "bits": 32,
        "digest": deps::hash_bytes(&bytes),
        "fit": report,
        "audio": kinema_audio::analyze(&fitted),
    }))
}

/// `kin audio mix --dialogue a.wav --bed b.wav --sfx c.wav@1.5 --target youtube -o out.wav`
fn cmd_audio_mix(argv: &[String]) -> R {
    use kinema_audio::mix::{Track, TrackRole};
    let Some(out_path) = get(argv, "-o").or_else(|| get(argv, "--out")) else {
        return Err(usage(
            "kin audio mix --dialogue <wav> [--bed <wav>]... [--sfx <wav>[@seconds]]... --target youtube|podcast|broadcast -o out.wav",
        ));
    };
    let target = kinema_audio::mix::Target::parse(get(argv, "--target").unwrap_or("youtube"))
        .map_err(audio_err)?;
    let mut tracks = Vec::new();
    for (flag, role) in [
        ("--dialogue", TrackRole::Dialogue),
        ("--bed", TrackRole::Bed),
        ("--sfx", TrackRole::Sfx),
    ] {
        for spec in get_all(argv, flag) {
            // `file@seconds` offsets a track; a Windows drive colon is not an offset marker.
            let (file, start) = match spec.rsplit_once('@') {
                Some((f, s)) => (
                    f,
                    s.parse::<f64>().map_err(|_| {
                        usage(&format!("`{s}` in `{spec}` is not a start time in seconds"))
                    })?,
                ),
                None => (spec, 0.0),
            };
            let (wav, _) = load_wav(file)?;
            tracks.push(Track {
                name: file.to_string(),
                role,
                wav,
                start,
            });
        }
    }
    let (mixed, report) = kinema_audio::mix::mix(&tracks, target).map_err(audio_err)?;
    let bits: u16 = get(argv, "--bits")
        .and_then(|s| s.parse().ok())
        .unwrap_or(24);
    let (bytes, clipped) =
        kinema_audio::wavwrite::write_wav_counted(&mixed, bits).map_err(audio_err)?;
    let path = PathBuf::from(out_path);
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
    }
    fs::write(&path, &bytes).map_err(|e| io_err(&path, &e))?;
    Ok(json!({
        "ok": true,
        "file": out_path,
        "bits": bits,
        "clipped_samples": clipped,
        "digest": deps::hash_bytes(&bytes),
        "mix": report,
        "audio": kinema_audio::analyze(&mixed),
    }))
}

/// Read what a file is, without pretending. A format this build cannot read gives `None`
/// and the reason, so the asset is still recorded and the report says what is missing.
fn probe_media(
    kind: &str,
    path: &Path,
    bytes: &[u8],
) -> (Option<kinema_doc::MediaInfo>, Option<String>) {
    let info = |width, height, duration_s, sample_rate, channels| kinema_doc::MediaInfo {
        width,
        height,
        duration_s,
        sample_rate,
        channels,
    };
    match kind {
        "image" => match kinema_media::image::image_info(bytes) {
            Ok((w, h, _format)) => (Some(info(Some(w), Some(h), None, None, None)), None),
            Err(e) => (None, Some(e.message)),
        },
        "audio" => match kinema_media::audio::decode_audio(path) {
            Ok(wav) => (
                Some(info(
                    None,
                    None,
                    Some(wav.duration()),
                    Some(wav.sample_rate),
                    Some(wav.channels),
                )),
                None,
            ),
            Err(e) => (None, Some(e.message)),
        },
        "video" => match kinema_media::video::VideoReader::open(path) {
            Ok(reader) => {
                let v = reader.info();
                (
                    Some(info(
                        Some(v.width),
                        Some(v.height),
                        Some(v.duration_s),
                        None,
                        None,
                    )),
                    None,
                )
            }
            Err(e) => (None, Some(e.message)),
        },
        _ => (None, None),
    }
}

// ---------------------------------------------------------------- taste

fn skill_err(path: &Path, code: &str, why: &str) -> Value {
    json!({
        "ok": false,
        "error": {
            "code": code,
            "message": format!("{}: {why}", path.display()),
            "hint": "a pack is one skill object or an array of them; see `kin skills show craft-contract`",
            "fix_op": null,
            "doc": "docs/PLAN.md#motion-taste"
        }
    })
}

/// Bundled skills, overridden by any packs installed in the project.
fn skills_for(argv: &[String]) -> Result<Vec<kinema_taste::Skill>, Value> {
    let mut all: Vec<kinema_taste::Skill> = kinema_taste::skills().to_vec();
    if get(argv, "--project").is_none() {
        return Ok(all);
    }
    let project = Project::open(argv)?;
    let dir = project.dir.join(".kinema").join("skills");
    if dir.exists() {
        for s in read_pack(&dir)? {
            all.retain(|x| x.id != s.id);
            all.push(s);
        }
    }
    Ok(all)
}

fn read_pack(path: &Path) -> Result<Vec<kinema_taste::Skill>, Value> {
    if path.is_dir() {
        let mut paths: Vec<PathBuf> = fs::read_dir(path)
            .map_err(|e| io_err(path, &e))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
            .collect();
        paths.sort();
        let mut out = Vec::new();
        for p in paths {
            let bytes = fs::read(&p).map_err(|e| io_err(&p, &e))?;
            let pack = kinema_taste::parse_pack(&bytes)
                .map_err(|why| skill_err(&p, "bad-skill-pack", &why))?;
            out.extend(pack);
        }
        if out.is_empty() {
            return Err(skill_err(
                path,
                "empty-pack",
                "no .json files in the directory",
            ));
        }
        Ok(out)
    } else {
        let bytes = fs::read(path).map_err(|e| io_err(path, &e))?;
        kinema_taste::parse_pack(&bytes).map_err(|why| skill_err(path, "bad-skill-pack", &why))
    }
}

fn cmd_skills(argv: &[String]) -> R {
    let pos = positionals(argv);
    match pos.get(1).map(String::as_str).unwrap_or("list") {
        "for" => {
            let codes: Vec<String> = pos.iter().skip(2).cloned().collect();
            if codes.is_empty() {
                return Err(usage(
                    "kin skills for <DETECTOR> [<DETECTOR>...]: the skills whose asserts claim a detector",
                ));
            }
            let rows: Vec<Value> = codes
                .iter()
                .map(|c| json!({ "code": c, "skills": kinema_checks::skills::skills_for_code(c) }))
                .collect();
            Ok(json!({
                "ok": true,
                "codes": rows,
                "tip": "`kin check` prints the same map as skills_for_fired",
            }))
        }
        "report" => brief::report(argv),
        "list" => {
            let all = skills_for(argv)?;
            let tag = get(argv, "--tag");
            let picked: Vec<&kinema_taste::Skill> = all
                .iter()
                .filter(|s| tag.is_none_or(|t| s.tags.iter().any(|x| x == t)))
                .collect();
            let skills: Vec<Value> = picked
                .iter()
                .map(|s| {
                    json!({
                        "id": s.id.clone(),
                        "title": s.title.clone(),
                        "phase": s.phase.clone(),
                        "tags": s.tags.clone(),
                        "summary": s.summary.clone(),
                        "asserts": s.asserts.iter().map(|a| a.check.clone()).collect::<Vec<_>>(),
                    })
                })
                .collect();
            Ok(json!({
                "ok": true,
                "count": skills.len(),
                "skills": skills,
                "tip": "kin skills show <id>; add --markdown for the full text"
            }))
        }
        "show" => {
            let Some(id) = pos.get(2) else {
                return Err(usage("kin skills show <id> [--markdown] [--project <dir>]"));
            };
            let all = skills_for(argv)?;
            let Some(s) = all.iter().find(|s| &s.id == id) else {
                return Err(json!({
                    "ok": false,
                    "error": {
                        "code": "unknown-skill",
                        "message": format!("no skill `{id}`"),
                        "hint": format!("known ids: {}", all.iter().map(|s| s.id.as_str()).collect::<Vec<_>>().join(", ")),
                        "fix_op": null,
                        "doc": "docs/PLAN.md#motion-taste"
                    }
                }));
            };
            if has(argv, "--markdown") {
                Ok(json!({"ok": true, "id": s.id.clone(), "markdown": kinema_taste::markdown(s)}))
            } else {
                Ok(json!({"ok": true, "skill": s}))
            }
        }
        "vet" => {
            let Some(path) = pos.get(2) else {
                return Err(usage("kin skills vet <file.json|dir>"));
            };
            let pack = read_pack(Path::new(path))?;
            let problems = kinema_taste::vet(&pack);
            Ok(json!({
                "ok": true,
                "path": path,
                "valid": problems.is_empty(),
                "skills": pack.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
                "problems": problems,
            }))
        }
        "add" => {
            let Some(path) = pos.get(2) else {
                return Err(usage(
                    "kin skills add <file.json|dir> --project <dir> [--force]",
                ));
            };
            let project = Project::open(argv)?;
            let pack = read_pack(Path::new(path))?;
            let problems = kinema_taste::vet(&pack);
            if !problems.is_empty() {
                return Err(json!({
                    "ok": false,
                    "error": {
                        "code": "skill-vet-failed",
                        "message": format!("{} problem(s); nothing was installed", problems.len()),
                        "hint": "run `kin skills vet <path>` to see them",
                        "problems": problems,
                        "fix_op": null,
                        "doc": "docs/PLAN.md#motion-taste"
                    }
                }));
            }
            let dir = project.dir.join(".kinema").join("skills");
            fs::create_dir_all(&dir).map_err(|e| io_err(&dir, &e))?;
            let mut installed = Vec::new();
            let mut skipped = Vec::new();
            for s in &pack {
                let dest = dir.join(format!("{}.json", s.id));
                if dest.exists() && !has(argv, "--force") {
                    skipped.push(s.id.clone());
                    continue;
                }
                let body = serde_json::to_string_pretty(s)
                    .map_err(|e| skill_err(&dest, "skill-encode", &e.to_string()))?;
                fs::write(&dest, body).map_err(|e| io_err(&dest, &e))?;
                installed.push(s.id.clone());
            }
            Ok(json!({
                "ok": true,
                "dir": dir.display().to_string(),
                "installed": installed,
                "skipped": skipped,
                "next": "kin skills list --project <dir> reads these packs; a pack that fails vet is never installed"
            }))
        }
        other => Err(usage(&format!(
            "skills is list, show, vet or add, not `{other}`"
        ))),
    }
}

fn cmd_corpus(_argv: &[String]) -> R {
    const SECTIONS: [&str; 6] = ["motion", "colour", "type", "camera", "stage", "sound"];
    let pos = positionals(_argv);
    match pos.get(1) {
        None => Ok(json!({
            "ok": true,
            "sections": SECTIONS,
            "values": kinema_taste::corpus(),
            "tip": "kin corpus <section> for one table"
        })),
        Some(name) => match kinema_taste::corpus_section(name) {
            Some(v) => Ok(json!({"ok": true, "section": name, "values": v})),
            None => Err(json!({
                "ok": false,
                "error": {
                    "code": "unknown-section",
                    "message": format!("no corpus section `{name}`"),
                    "hint": format!("sections: {}", SECTIONS.join(", ")),
                    "fix_op": null,
                    "doc": "docs/PLAN.md#motion-taste"
                }
            })),
        },
    }
}

// ---------------------------------------------------------------- net

fn net_err(e: kinema_net::Error) -> Value {
    let hint = match &e {
        kinema_net::Error::WaitTooLong { .. } => {
            "wait at least retry_after_ms, or do other work and come back; never retry immediately"
        }
        kinema_net::Error::StateCorrupt(_) => {
            "inspect or remove the bucket file; it is not reset automatically, because a silent reset would cause a burst"
        }
        _ => "the bucket lives under .kinema/net; inspect it with kin net status",
    };
    let mut error = json!({
        "code": e.code(),
        "message": e.to_string(),
        "hint": hint,
        "fix_op": null,
        "doc": "docs/PLAN.md#assets"
    });
    if let Some(ms) = e.retry_after_ms() {
        error["retry_after_ms"] = json!(ms);
    }
    json!({ "ok": false, "error": error })
}

fn net_budget(argv: &[String]) -> Result<kinema_net::Budget, Value> {
    let burst = match get(argv, "--burst") {
        Some(raw) => raw
            .parse::<f64>()
            .map_err(|_| usage("--burst takes a number"))?,
        None => 1.0,
    };
    let mut chosen: Option<f64> = None;
    for (flag, scale) in [
        ("--rate", 1.0),
        ("--per-minute", 1.0 / 60.0),
        ("--per-hour", 1.0 / 3600.0),
    ] {
        if let Some(raw) = get(argv, flag) {
            if chosen.is_some() {
                return Err(usage(
                    "give one of --rate, --per-minute or --per-hour, not several",
                ));
            }
            let n: f64 = raw
                .parse()
                .map_err(|_| usage(&format!("{flag} takes a number")))?;
            chosen = Some(n * scale);
        }
    }
    let Some(rate) = chosen else {
        return Err(usage(
            "pass --rate <per-second>, --per-minute <n> or --per-hour <n>",
        ));
    };
    kinema_net::Budget::per_second(rate, burst).map_err(net_err)
}

fn net_root(argv: &[String]) -> PathBuf {
    if let Some(state) = get(argv, "--state") {
        return PathBuf::from(state);
    }
    match get(argv, "--project") {
        Some(project) => PathBuf::from(project).join(".kinema").join("net"),
        None => PathBuf::from(".kinema").join("net"),
    }
}

fn cmd_net(argv: &[String]) -> R {
    let pos = positionals(argv);
    let sub = pos.get(1).map(String::as_str).unwrap_or("");
    let governor = kinema_net::Governor::new(net_root(argv));
    match sub {
        "wait" => {
            let Some(host) = get(argv, "--host") else {
                return Err(usage(
                    "kin net wait --host <host> --per-hour <n> [--burst 1] [--max-wait 30]",
                ));
            };
            let budget = net_budget(argv)?;
            let max_wait = match get(argv, "--max-wait") {
                Some(raw) => {
                    let s: f64 = raw.parse().map_err(|_| usage("--max-wait takes seconds"))?;
                    (s * 1000.0) as i64
                }
                None => 30_000,
            };
            let now = kinema_net::now_ms();
            let lease = governor
                .reserve(host, budget, now, max_wait)
                .map_err(net_err)?;
            if lease.waited_ms > 0 {
                std::thread::sleep(Duration::from_millis(lease.waited_ms as u64));
            }
            Ok(json!({
                "ok": true,
                "lease": serde_json::to_value(&lease).unwrap_or(Value::Null),
                "next": "make exactly one request now; on 429 run kin net cooldown for this host before anything else"
            }))
        }
        "status" => {
            let Some(host) = get(argv, "--host") else {
                return Err(usage(
                    "kin net status --host <host> --per-hour <n> [--burst 1]",
                ));
            };
            let budget = net_budget(argv)?;
            let now = kinema_net::now_ms();
            let status = governor.status(host, budget, now).map_err(net_err)?;
            let next_in_ms = (status.next_ms - now).max(0);
            Ok(json!({
                "ok": true,
                "status": serde_json::to_value(&status).unwrap_or(Value::Null),
                "next_in_ms": next_in_ms,
            }))
        }
        "cooldown" => {
            let Some(host) = get(argv, "--host") else {
                return Err(usage("kin net cooldown --host <host> --seconds <n>"));
            };
            let seconds: u64 = match get(argv, "--seconds") {
                Some(raw) => raw
                    .parse()
                    .map_err(|_| usage("--seconds takes a whole number"))?,
                None => 60,
            };
            let until = governor
                .cooldown(host, seconds, kinema_net::now_ms())
                .map_err(net_err)?;
            Ok(json!({
                "ok": true,
                "host": host,
                "blocked_until_ms": until,
                "seconds": seconds,
                "note": "every kin net wait for this host now pauses until then, in every process sharing this state"
            }))
        }
        "retry" => {
            let attempt: u32 = match get(argv, "--attempt") {
                Some(raw) => raw
                    .parse()
                    .map_err(|_| usage("--attempt takes a whole number"))?,
                None => 1,
            };
            let base_ms: u64 = match get(argv, "--base-ms") {
                Some(raw) => raw.parse().map_err(|_| usage("--base-ms takes a number"))?,
                None => 500,
            };
            let cap_ms: u64 = match get(argv, "--cap-ms") {
                Some(raw) => raw.parse().map_err(|_| usage("--cap-ms takes a number"))?,
                None => 30_000,
            };
            let max_attempts: u32 = match get(argv, "--max-attempts") {
                Some(raw) => raw
                    .parse()
                    .map_err(|_| usage("--max-attempts takes a whole number"))?,
                None => 6,
            };
            let retry_after = match get(argv, "--retry-after") {
                Some(raw) => Some(
                    raw.parse::<u64>()
                        .map_err(|_| usage("--retry-after takes whole seconds"))?,
                ),
                None => None,
            };
            let seed = match get(argv, "--seed") {
                Some(raw) => raw
                    .parse::<u64>()
                    .map_err(|_| usage("--seed takes a number"))?,
                None => kinema_net::now_ms() as u64,
            };
            let decision = kinema_net::retry_delay(
                kinema_net::RetryPolicy {
                    base_ms,
                    cap_ms,
                    max_attempts,
                },
                attempt,
                retry_after,
                seed,
            );
            let next = if decision.retrying {
                "sleep delay_ms, then make one request; never retry in parallel"
            } else {
                "stop retrying and report the failure"
            };
            Ok(json!({
                "ok": true,
                "decision": serde_json::to_value(&decision).unwrap_or(Value::Null),
                "next": next,
            }))
        }
        other => Err(usage(&format!(
            "net is wait, status, cooldown or retry, not `{other}`"
        ))),
    }
}

/// `kin asset tier <id> <hero|mid|background|none>`: record an asset's quality tier. Budgets
/// (`kin asset check --tier`) and the ASSET-TIER frame-share check read it.
fn cmd_asset_tier(argv: &[String], pos: &[String]) -> R {
    let (Some(id), Some(tier)) = (pos.get(2), pos.get(3)) else {
        return Err(usage("kin asset tier <id> <hero|mid|background|none>"));
    };
    let tier = tier.to_ascii_lowercase();
    if tier != "none" && !kinema_doc::model::ASSET_TIERS.contains(&tier.as_str()) {
        return Err(usage(&format!("`{tier}` is not a tier; use hero, mid, background, or none to clear it")));
    }
    let project = Project::open(argv)?;
    let mut doc = project.load()?;
    let Some(existing) = doc.assets.get(id.as_str()) else {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "unknown-asset",
                "message": format!("no asset `{id}` in this project"),
                "hint": "list assets with kin assets verify, or add one with kin asset add",
                "fix_op": null,
                "doc": "docs/UPGRADE-PLAN.md#workstream-c",
            }
        }));
    };
    let mut asset = existing.clone();
    let before = asset.tier.clone();
    asset.tier = if tier == "none" { None } else { Some(tier.clone()) };
    let reason = format!("set the quality tier of `{id}` to {tier}");
    let op = Op::SetAsset { asset: asset.clone(), reason: reason.clone() };
    let res = doc.apply(&op).map_err(|e| doc_err(&e))?;
    project.append_journal(&json!({
        "seq": doc.version,
        "at": now(),
        "actor": actor(),
        "op": op,
        "reason": reason,
        "inverse": res.inverse,
        "doc_after": deps::hash_doc(&doc),
    }))?;
    project.save(&doc)?;
    let budget = asset_check::tier_budget(asset.tier.as_deref().unwrap_or("hero"));
    Ok(json!({
        "ok": true,
        "asset": id,
        "tier": asset.tier,
        "was": before,
        "budget": if asset.tier.is_some() { json!({ "triangles": budget.0, "texture_px": budget.1 }) } else { Value::Null },
        "version": doc.version,
    }))
}

fn cmd_asset(argv: &[String]) -> R {
    let pos = positionals(argv);
    let sub = pos.get(1).map(String::as_str).unwrap_or("");
    if sub == "audio" {
        return audio_source::cmd_audio(argv);
    }
    if sub == "verify" {
        let project = Project::open(argv)?;
        let doc = project.load()?;
        return assets::verify(&project, &doc, argv, pos.get(2..).unwrap_or(&[]));
    }
    if sub == "search" {
        return asset_providers::cmd_search(argv);
    }
    if sub == "pull" {
        return asset_providers::cmd_pull(argv, &pos);
    }
    if sub == "doctor" {
        return asset_providers::cmd_doctor(argv);
    }
    if sub == "check" {
        return asset_check::cmd_check(argv);
    }
    if sub == "tier" {
        return cmd_asset_tier(argv, &pos);
    }
    if sub == "library" {
        return asset_library::cmd(argv, &pos);
    }
    if sub == "damage" {
        return damage::cmd(argv, &pos);
    }
    if sub == "hero-ship" {
        return blender_tools::hero_ship(argv);
    }
    if sub == "scan-prep" {
        return blender_tools::scan_prep(argv);
    }
    if sub != "add" {
        return Err(not_implemented("assets"));
    }
    let Some(file) = pos.get(2) else {
        return Err(usage(
            "kin asset add <file> --spdx CC0-1.0 --source-url <url> --author <name>",
        ));
    };
    let project = Project::open(argv)?;
    let mut doc = project.load()?;
    let path = PathBuf::from(file);
    let bytes = fs::read(&path).map_err(|e| io_err(&path, &e))?;
    let spdx = get(argv, "--spdx").unwrap_or("unknown").to_string();
    let Some((attribution, commercial, derivatives, share_alike)) = licence_flags(&spdx) else {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "unknown-licence",
                "message": format!("`{spdx}` is not a licence this build can describe"),
                "hint": "licences are looked up, not guessed: use cc0-1.0, cc-by-4.0, cc-by-sa-4.0, cc-by-nc-4.0, cc-by-nd-4.0, mit, apache-2.0, bsd-3-clause, ofl-1.1, public-domain, or `unknown`",
                "fix_op": null,
                "doc": "docs/PLAN.md#assets",
                "offered": spdx,
            }
        }));
    };
    let source_url = get(argv, "--source-url").unwrap_or("").to_string();
    if attribution && source_url.is_empty() {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "credit-incomplete",
                "message": format!("`{spdx}` requires attribution, so a source URL is required"),
                "hint": "pass --source-url; the credit line is emitted by `kin credits`",
                "fix_op": null,
                "doc": "docs/PLAN.md#assets",
            }
        }));
    }
    let id = get(argv, "--id").map(str::to_string).unwrap_or_else(|| {
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("asset")
            .to_string()
    });
    let kind = get(argv, "--kind")
        .unwrap_or(kind_from_path(&path))
        .to_string();
    // Size and duration are read from the file, never asked of the caller. A format this
    // build cannot read leaves them absent and says why, rather than inventing zeros.
    let (media, probe_error) = probe_media(&kind, &path, &bytes);
    let asset = kinema_doc::Asset {
        tier: None,
        id: id.clone(),
        kind,
        compose: None,
        path: file.to_string(),
        digest: deps::hash_bytes(&bytes),
        media,
        licence: Some(kinema_doc::Licence {
            spdx: spdx.clone(),
            source_url,
            author: get(argv, "--author").unwrap_or("").to_string(),
            retrieved_at: get(argv, "--retrieved")
                .map(str::to_string)
                .unwrap_or_else(today),
            attribution_required: attribution,
            commercial_ok: commercial,
            derivatives_ok: derivatives,
            share_alike,
            model_release: has(argv, "--model-release"),
            credit: None,
        }),
    };
    let op = Op::SetAsset {
        asset: asset.clone(),
        reason: "record an asset and its licence".into(),
    };
    let res = doc.apply(&op).map_err(|e| doc_err(&e))?;
    project.append_journal(&json!({
        "seq": doc.version,
        "at": now(),
        "actor": actor(),
        "op": op,
        "reason": "record an asset and its licence",
        "inverse": res.inverse,
        "doc_after": deps::hash_doc(&doc),
    }))?;
    project.save(&doc)?;
    let credit = asset.licence.as_ref().and_then(|l| l.credit_line(&asset));
    Ok(json!({
        "ok": true,
        "asset": {
            "id": id,
            "kind": asset.kind,
            "bytes": bytes.len(),
            "digest": asset.digest,
            "media": asset.media,
            "licence": asset.licence,
            "credit": credit,
        },
        "metadata": match (&asset.media, probe_error) {
            (_, Some(why)) => json!({ "read": false, "why": why }),
            (Some(_), None) => json!({ "read": true }),
            (None, None) => json!({
                "read": false,
                "why": format!("a `{}` asset has no size or duration to read", asset.kind),
            }),
        },
        "version": doc.version,
    }))
}

/// `YYYY-MM-DD` in UTC, from the system clock. Used for retrieval dates only; it never
/// enters a hash.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 }.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

fn cmd_log(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let path = project.journal_path();
    let src = fs::read_to_string(&path).unwrap_or_default();
    let entries: Vec<Value> = src
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    Ok(
        json!({ "ok": true, "journal": path.display().to_string(), "entries": entries.len(), "log": entries }),
    )
}

// ---------------------------------------------------------------- args

fn get<'a>(argv: &'a [String], name: &str) -> Option<&'a str> {
    let mut i = 0;
    while i < argv.len() {
        let a = argv[i].as_str();
        if a == name {
            return argv.get(i + 1).map(String::as_str);
        }
        if let Some(rest) = a.strip_prefix(&format!("{name}=")) {
            return Some(rest);
        }
        i += 1;
    }
    None
}

fn has(argv: &[String], name: &str) -> bool {
    argv.iter().any(|a| a == name) || argv.iter().any(|a| a.starts_with(&format!("{name}=")))
}

/// Undo Git Bash's path conversion for an argument meant for another machine. Git Bash rewrites
/// `/home/user/x` into `C:/Program Files/Git/home/user/x` before a Windows program sees it; a remote
/// path must reach the server as written. Anything else is returned unchanged.
pub(crate) fn remote_path(arg: &str) -> String {
    let norm = arg.replace('\\', "/");
    if let Some(i) = norm.find("/Git/") {
        let rest = &norm[i + 4..];
        let top = rest.trim_start_matches('/').split('/').next().unwrap_or("");
        let drive = norm.as_bytes().get(1) == Some(&b':');
        if drive && ["home", "usr", "tmp", "opt", "mnt", "etc", "var", "srv", "root", "data", "media"].contains(&top) {
            return rest.to_string();
        }
    }
    arg.to_string()
}

fn positionals(argv: &[String]) -> Vec<String> {
    let value_flags = [
        "--project",
        "--comp",
        "--layer",
        "--frame",
        "-o",
        "--out",
        "--scale",
        "--at",
        "--ops",
        "--expect-version",
        "--slot",
        "--sheet",
        "--bpm",
        "--downbeat",
        "--length",
        "--end",
        "--role",
        "--claim",
        "--proof-kind",
        "--proof",
        "--ref",
        "--start",
        "--note",
        "--metaphor",
        "--to",
        "--index",
        "--target",
        "--dialogue",
        "--bed",
        "--sfx",
        "--bits",
        "--seed",
        "--duration",
        "--from-hz",
        "--to-hz",
        "--hz",
        "--decay-ms",
        "--centre-hz",
        "--sample-rate",
        "--beat-ms",
        "--colors",
        "--clusters",
        "--tier",
        "--library",
        "--impact",
        "--remote",
        "--remote-blender",
        "--keep-remote",
        "--silhouette",
        "--camera",
        "--panel",
        "--greeble",
        "--tex",
        "--forward",
        "--samples",
        "--res",
        "--mid",
        "--far",
        "--far-iou",
        "--height",
        "--map",
        "--root",
        "--clips",
        "--viscosity",
        "--size",
        "--scene",
        "--depth",
        "--color",
        "--normal",
        "--albedo",
        "--light",
        "--rim",
        "--focus",
        "--blur",
        "--near",
        "--window",
        "--pick",
        "--exposure",
        "--saturation",
        "--emitter",
        "--radius",
        "--thickness",
        "--radial",
        "--gravity",
        "--vorticity",
        "--flame-vorticity",
        "--burn",
        "--fuel",
        "--noise",
        "--dissolve",
        "--report-only",
        "--floaters",
        "--name",
        "--kind",
        "--mp4",
        "--no-cache",
        "--backend",
        "--bitrate-kbps",
        "--audio",
        "--from",
        "--id",
        "--instance",
        "--set",
        "--accent",
        "--scheme",
        "--tag",
        "--host",
        "--rate",
        "--per-minute",
        "--per-hour",
        "--burst",
        "--max-wait",
        "--state",
        "--seconds",
        "--attempt",
        "--base-ms",
        "--cap-ms",
        "--retry-after",
        "--max-attempts",
        "--min-width",
        "--min-height",
        "--max-duration",
        "--spdx",
        "--credit",
        "--url",
        "--author",
        "--source-url",
        "--emit",
        "--seed",
        "--family",
        "--targets",
        "--intensity",
        "--max-seconds",
        "--fps-sample",
        "--sheet-every",
        "--ramp",
        "--freeze",
        "--ease",
        "--props",
        "--as",
        "--into",
        "--search",
        "--key",
        "--index",
        "--from-file",
        "--limit",
        "--candidates",
        "--pool",
        "--motion",
        "--lufs",
        "--min-lra",
        "--min-gap",
        "--bed-from",
        "--query",
        "--in",
        "--fps",
        "--dir",
        "--font",
        "--text",
        "--type",
        "--status",
        "--body-file",
        "--evidence",
        "--source",
        "--summary",
        "--why",
        "--score",
        "--winner",
        "--a",
        "--b",
        "--namespace",
        "--min",
        "--ids",
        "--pairs",
        "--frames",
        "--view",
        "--space",
        "--cdl",
        "--slope",
        "--offset",
        "--power",
        "--format",
        "--peak",
    ];
    let mut out = Vec::new();
    let mut i = 0;
    while i < argv.len() {
        let a = argv[i].as_str();
        if value_flags.contains(&a) {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        out.push(a.to_string());
        i += 1;
    }
    out
}

fn usage(hint: &str) -> Value {
    json!({
        "ok": false,
        "error": {
            "code": "usage",
            "message": hint,
            "hint": "run `kin capabilities` for the argument list of each verb",
            "fix_op": null,
            "doc": "docs/PLAN.md#contract"
        }
    })
}

fn actor() -> String {
    std::env::var("KIN_ACTOR").unwrap_or_else(|_| "cli".to_string())
}

/// Wall clock for the journal only. It never enters a hash, so renders stay reproducible.
fn now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_parse_both_forms() {
        let argv: Vec<String> = ["render", "--frame", "3", "--project=./demo"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(get(&argv, "--frame"), Some("3"));
        assert_eq!(get(&argv, "--project"), Some("./demo"));
        assert!(has(&argv, "--project"));
        assert_eq!(positionals(&argv), vec!["render".to_string()]);
    }

    fn call(args: &[&str]) -> Result<Value, Value> {
        let argv: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        dispatch(&argv)
    }

    fn scratch(name: &str) -> String {
        let mut p = std::env::temp_dir();
        p.push(format!("kinema-cli-{name}-{}", std::process::id()));
        p.to_string_lossy().to_string()
    }

    /// The brief a film needs, for a test that is about something else. The gate itself is
    /// tested in `kinema-checks`; here it only has to be satisfied the way an agent must.
    fn skill_brief(dir: &str) {
        let doc = Project::at(std::path::PathBuf::from(dir))
            .load()
            .expect("the project loads");
        kinema_checks::skills::scaffold_brief(&doc, std::path::Path::new(dir), "a test film")
            .expect("the brief is written");
    }

    /// `kin brief` always carries the two skills every film needs, picks the transition skills
    /// for a whip brief, stays under the default budget, and its markdown form is text.
    #[test]
    fn brief_carries_the_always_skills_and_matches_a_whip() {
        let out = call(&[
            "brief",
            "--for",
            "smooth whip transition between two scenes",
        ])
        .unwrap();
        assert_eq!(out["ok"], true);
        let ids: Vec<&str> = out["skills"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_str().unwrap())
            .collect();
        assert_eq!(&ids[..2], &["craft-contract", "agent-tells"]);
        assert!(ids.contains(&"transitions"), "{ids:?}");
        assert!(serde_json::to_string(&out).unwrap().len() <= 58 * 1024);
        let again = call(&[
            "brief",
            "--for",
            "smooth whip transition between two scenes",
        ])
        .unwrap();
        assert_eq!(out, again, "the same input gives the same brief");
        let err = call(&["brief"]).unwrap_err();
        assert_eq!(err["error"]["code"], "usage");
        let md = brief::markdown(&[
            "brief".to_string(),
            "--for".to_string(),
            "a whip".to_string(),
        ])
        .unwrap();
        assert!(md.starts_with("# kin brief"), "{md}");
    }

    /// The camera verbs emit ops. Those ops go through the same apply path as anything else,
    /// the document still validates, and the check has no errors.
    #[test]
    fn camera_verbs_emit_ops_that_apply_and_check_clean() {
        let root = scratch("camera");
        let _ = fs::remove_dir_all(&root);
        call(&["new", &root]).unwrap();
        let ops_at = |name: &str| format!("{root}/{name}.json");

        let step = |verb_args: &[&str], name: &str, expect: &str| -> Value {
            let path = ops_at(name);
            let mut args: Vec<&str> = verb_args.to_vec();
            args.extend_from_slice(&["--project", &root, "-o", &path]);
            call(&args).unwrap();
            let applied = call(&[
                "apply",
                "--project",
                &root,
                "--ops",
                &path,
                "--expect-version",
                expect,
            ])
            .unwrap();
            assert_eq!(applied["ok"], true, "{applied}");
            assert_eq!(applied["problems"], json!([]), "{applied}");
            applied
        };

        let created = step(
            &["camera", "create", "main", "--focal", "480"],
            "create",
            "0",
        );
        assert_eq!(created["version"], 1);
        let doc = Project::open(&args(&["probe", "--project", &root]))
            .unwrap()
            .load()
            .unwrap();
        assert_eq!(
            doc.comp("main")
                .unwrap()
                .camera
                .as_ref()
                .unwrap()
                .focal
                .as_ref()
                .unwrap()
                .value,
            Some(json!(480.0))
        );

        let pushed = step(
            &[
                "camera",
                "push",
                "main",
                "--from-z",
                "-480",
                "--to-z",
                "0",
                "--at",
                "0",
                "--duration",
                "2",
            ],
            "push",
            "1",
        );
        assert_eq!(
            pushed["applied"].as_array().unwrap().len(),
            1,
            "the camera exists, so no set-camera"
        );
        assert_eq!(pushed["applied"][0]["op"], "set-prop");
        let doc = Project::open(&args(&["probe", "--project", &root]))
            .unwrap()
            .load()
            .unwrap();
        let kf = doc
            .comp("main")
            .unwrap()
            .camera
            .as_ref()
            .unwrap()
            .position
            .as_ref()
            .unwrap()
            .kf
            .clone()
            .unwrap();
        assert_eq!(kf.len(), 2, "a dolly has two keys");
        assert_eq!(kf[1].t, 2.0);

        // A keyframed camera position is not overwritten by a second push.
        let refused = call(&[
            "camera",
            "push",
            "main",
            "--from-z",
            "0",
            "--to-z",
            "1",
            "--project",
            &root,
        ]);
        assert!(refused.is_err(), "a keyed x or y is refused, not replaced");

        let exploded = step(
            &[
                "camera",
                "explode",
                "main",
                "--spread",
                "200",
                "--at",
                "0",
                "--duration",
                "1",
            ],
            "explode",
            "2",
        );
        assert_eq!(
            exploded["applied"].as_array().unwrap().len(),
            3,
            "the starter has three layers"
        );
        assert_eq!(
            exploded["version"], 5,
            "each op bumps the version once: 1 create + 1 push + 3 explode"
        );
        skill_brief(&root);

        let check = call(&["check", "--project", &root]).unwrap();
        assert_eq!(check["errors"], 0, "{check}");
    }

    #[test]
    fn check_covers_every_comp_and_names_an_unknown_one() {
        let root = scratch("check-all-comps");
        let _ = fs::remove_dir_all(&root);
        call(&["new", &root]).unwrap();
        let ops_path = format!("{root}/second.json");
        fs::write(
            &ops_path,
            json!([{"op": "create-comp", "comp": "second", "duration": 1.0, "reason": "a second comp"}]).to_string(),
        )
        .unwrap();
        call(&["apply", "--project", &root, "--ops", &ops_path]).unwrap();
        skill_brief(&root);

        // The default check covers every comp and says so.
        let all = call(&["check", "--project", &root]).unwrap();
        assert_eq!(all["comp"], "all", "{all}");
        assert_eq!(all["comps"], json!(["main", "second"]), "{all}");

        // --comp restricts to one comp, and the shape is still the one a single comp had.
        let one = call(&["check", "--project", &root, "--comp", "second"]).unwrap();
        assert_eq!(one["comp"], "second", "{one}");
        assert_eq!(one["comps"], json!(["second"]), "{one}");
        assert_eq!(one["ok"], true, "{one}");

        // An unknown comp is a typed error that lists the comps that do exist.
        let unknown = call(&["check", "--project", &root, "--comp", "nope"]).unwrap_err();
        assert_eq!(unknown["ok"], false, "{unknown}");
        let hint = unknown["error"]["hint"].as_str().unwrap_or_default();
        assert!(
            hint.contains("main") && hint.contains("second"),
            "the hint lists the valid ids: {unknown}"
        );
    }

    #[test]
    fn explode_orders_planes_by_current_depth_not_list_order() {
        // The same three planes, far, middle and near, in two list orders. The explode must give
        // each plane the same depth whichever way the list runs: the far plane lands farthest.
        let mut depth_of_far = Vec::new();
        let mut depth_of_near = Vec::new();
        for (tag, far_first) in [("far-first", true), ("near-first", false)] {
            let root = scratch(&format!("explode-order-{tag}"));
            let _ = fs::remove_dir_all(&root);
            call(&["new", &root]).unwrap();
            let doc = Project::open(&args(&["probe", "--project", &root]))
                .unwrap()
                .load()
                .unwrap();
            let ids: Vec<String> = doc
                .comp("main")
                .unwrap()
                .layers
                .iter()
                .map(|l| l.id.clone())
                .collect();
            assert_eq!(ids.len(), 3, "the starter has three layers");
            // Depth is camera z, larger is farther. Far-first gives the list 2000, 1000, 0.
            let zs: Vec<f64> = if far_first {
                vec![2000.0, 1000.0, 0.0]
            } else {
                vec![0.0, 1000.0, 2000.0]
            };
            let ops: Vec<Value> = ids
                .iter()
                .zip(&zs)
                .map(|(id, z)| json!({"op": "set-prop", "path": format!("comp:main/layer:{id}/transform.z"), "value": z, "reason": "test depth"}))
                .collect();
            let ops_path = format!("{root}/depths.json");
            fs::write(&ops_path, serde_json::to_string(&ops).unwrap()).unwrap();
            let applied = call(&["apply", "--project", &root, "--ops", &ops_path]).unwrap();
            assert_eq!(applied["ok"], true, "{applied}");

            let out = format!("{root}/explode.json");
            let exploded = call(&[
                "camera",
                "explode",
                "main",
                "--spread",
                "200",
                "--at",
                "0",
                "--duration",
                "1",
                "--project",
                &root,
                "-o",
                &out,
            ])
            .unwrap();
            let target: std::collections::HashMap<String, f64> = exploded["ops"]
                .as_array()
                .unwrap()
                .iter()
                .map(|op| {
                    let path = op["path"].as_str().unwrap();
                    let id = path
                        .split("layer:")
                        .nth(1)
                        .unwrap()
                        .split('/')
                        .next()
                        .unwrap()
                        .to_string();
                    (id, op["value"]["kf"][1][1].as_f64().unwrap())
                })
                .collect();
            // The far plane (2000) goes to the farthest depth, the middle one to 200, the near one to 0.
            let far_id = &ids[if far_first { 0 } else { 2 }];
            let near_id = &ids[if far_first { 2 } else { 0 }];
            assert_eq!(target[far_id], 400.0, "{tag}: far plane");
            assert_eq!(target[&ids[1]], 200.0, "{tag}: middle plane");
            assert_eq!(target[near_id], 0.0, "{tag}: near plane");
            depth_of_far.push(target[far_id]);
            depth_of_near.push(target[near_id]);
        }
        assert_eq!(depth_of_far, vec![400.0, 400.0]);
        assert_eq!(depth_of_near, vec![0.0, 0.0]);
    }

    #[test]
    fn fields_projection_keeps_only_what_was_asked_for() {
        let argv: Vec<String> = ["check", "--fields", "ok,errors"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let projected = project_fields(
            json!({ "ok": true, "errors": 0, "warnings": 2, "defects": [] }),
            &argv,
        );
        assert_eq!(projected, json!({ "ok": true, "errors": 0 }));

        // Without the flag nothing is dropped.
        let plain = project_fields(json!({ "ok": true, "n": 1 }), &["check".to_string()]);
        assert_eq!(plain, json!({ "ok": true, "n": 1 }));
    }

    #[test]
    fn diff_reports_the_change_and_its_frame_cost() {
        let root = scratch("diff");
        let _ = fs::remove_dir_all(&root);
        call(&["new", &root]).unwrap();
        let base = format!("{root}/base.json");
        fs::copy(format!("{root}/doc.json"), &base).unwrap();

        // 30 fps, 5 s: 150 frames. The title starts at 0.2 s, so frame 6 is its first.
        let ops = "[{\"op\":\"set-prop\",\"path\":\"comp:main/layer:title/text.color\",\"value\":\"#ffd166\",\"reason\":\"test\"}]";
        let ops_path = format!("{root}/ops.json");
        fs::write(&ops_path, ops).unwrap();
        call(&["apply", "--project", &root, "--ops", &ops_path]).unwrap();

        let report = call(&["diff", "--project", &root, "--from", &base]).unwrap();
        assert_eq!(report["same"], json!(false));
        assert_eq!(report["frames_total"], json!(150));
        assert_eq!(
            report["frames_reusable"],
            json!(6),
            "frames before the title exists"
        );
        assert_eq!(report["frames_invalidated"], json!(144));
        let layers = report["layers"].as_array().unwrap();
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0]["layer"], json!("title"));
        assert_eq!(layers[0]["fields"], json!(["text.color"]));

        // The same document differs in nothing.
        let same = call(&[
            "diff",
            "--project",
            &root,
            "--from",
            &format!("{root}/doc.json"),
        ])
        .unwrap();
        assert_eq!(same["same"], json!(true));
        assert_eq!(same["frames_invalidated"], json!(0));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_project_renders_a_sequence_and_verifies_it() {
        let root = scratch("slice");
        let frames = format!("{root}/frames");
        let _ = fs::remove_dir_all(&root);
        assert_eq!(call(&["new", &root]).unwrap()["ok"], json!(true));

        let out = call(&[
            "render",
            "--project",
            &root,
            "--frames",
            "0-1",
            "-o",
            &frames,
            "--scale",
            "0.25",
        ])
        .unwrap();
        assert_eq!(out["count"], json!(2));
        assert_eq!(out["rendered"], json!(2));

        let manifest = format!("{frames}/manifest.json");
        let verify = call(&["verify", "--project", &root, "--manifest", &manifest]).unwrap();
        assert_eq!(verify["ok"], json!(true), "{verify}");
        assert_eq!(verify["checked"], json!(2));

        // Nothing changed, so the second pass draws nothing.
        let again = call(&[
            "render",
            "--project",
            &root,
            "--frames",
            "0-1",
            "-o",
            &frames,
            "--scale",
            "0.25",
        ])
        .unwrap();
        assert_eq!(again["reused"], json!(2));
        assert_eq!(again["rendered"], json!(0));

        // Re-rendering from the document must reproduce the recorded pixels.
        let fresh = call(&[
            "verify",
            "--project",
            &root,
            "--manifest",
            &manifest,
            "--render",
        ])
        .unwrap();
        assert_eq!(fresh["ok"], json!(true), "{fresh}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn licences_are_looked_up_not_guessed() {
        assert_eq!(licence_flags("cc0-1.0"), Some((false, true, true, false)));
        assert_eq!(licence_flags("public-domain"), Some((false, true, true, false)));
        assert_eq!(licence_flags("CC-BY-4.0"), Some((true, true, true, false)));
        assert_eq!(
            licence_flags("cc-by-sa-4.0"),
            Some((true, true, true, true))
        );
        assert_eq!(
            licence_flags("cc-by-nc-4.0"),
            Some((true, false, true, false))
        );
        assert_eq!(licence_flags("unknown"), Some((false, false, false, false)));
        assert_eq!(
            licence_flags("wtfpl"),
            None,
            "an unrecognised licence must refuse"
        );
    }

    #[test]
    fn today_is_an_iso_date() {
        let d = today();
        assert_eq!(d.len(), 10, "{d}");
        assert_eq!(&d[4..5], "-");
        assert_eq!(&d[7..8], "-");
        let y: i32 = d[..4].parse().unwrap();
        assert!((2024..=9999).contains(&y), "{d}");
    }

    #[test]
    fn kinds_come_from_extensions() {
        assert_eq!(kind_from_path(Path::new("a/b.WAV")), "audio");
        assert_eq!(kind_from_path(Path::new("x.glb")), "model");
        assert_eq!(kind_from_path(Path::new("noextension")), "image");
    }

    #[test]
    fn unknown_verbs_are_typed() {
        let err = not_implemented("audio");
        assert_eq!(err["error"]["code"], "not-implemented");
        assert_eq!(err["error"]["planned"], "P5");
    }

    #[test]
    fn audio_info_measures_a_wav_and_refuses_a_non_wav() {
        let dir = std::env::temp_dir().join(format!("kin-audio-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // One second of a 1 kHz sine at half scale, mono 16-bit 48 kHz.
        let data: Vec<u8> = (0..48_000)
            .flat_map(|i| {
                let v = (0.5
                    * (std::f64::consts::TAU * 1000.0 * i as f64 / 48_000.0).sin()
                    * 32767.0) as i16;
                v.to_le_bytes()
            })
            .collect();
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&48_000u32.to_le_bytes());
        b.extend_from_slice(&96_000u32.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data.len() as u32).to_le_bytes());
        b.extend_from_slice(&data);
        let wav = dir.join("tone.wav");
        fs::write(&wav, &b).unwrap();
        let args = |f: &Path| {
            vec![
                "audio".to_string(),
                "info".to_string(),
                f.display().to_string(),
            ]
        };

        let ok = cmd_audio(&args(&wav)).unwrap();
        assert_eq!(ok["audio"]["sample_rate"], 48_000);
        assert_eq!(ok["audio"]["duration"], 1.0);
        assert_eq!(ok["audio"]["sample_peak_dbfs"], -6.02);
        assert!(ok["audio"]["lufs_integrated"].as_f64().is_some());
        assert_eq!(ok["digest"], deps::hash_bytes(&b));

        let junk = dir.join("junk.wav");
        fs::write(&junk, b"not audio at all").unwrap();
        let err = cmd_audio(&args(&junk)).unwrap_err();
        assert_eq!(err["error"]["code"], "audio-not-wav");

        let err = cmd_audio(&["audio".to_string()]).unwrap_err();
        assert_eq!(err["error"]["code"], "not-implemented");
        let _ = fs::remove_dir_all(&dir);
    }

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn synth_writes_a_wav_that_measures_back_and_is_deterministic() {
        let dir = std::env::temp_dir().join(format!("kin-synth-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (a, b, c) = (dir.join("a.wav"), dir.join("b.wav"), dir.join("c.wav"));
        let run = |out: &Path, seed: &str| {
            let argv = args(&[
                "audio",
                "synth",
                "riser",
                "-o",
                &out.display().to_string(),
                "--seed",
                seed,
                "--duration",
                "1",
            ]);
            cmd_audio(&argv).unwrap()
        };
        let (ra, rb, rc) = (run(&a, "7"), run(&b, "7"), run(&c, "8"));
        assert_eq!(ra["digest"], rb["digest"], "same seed, same bytes");
        assert_ne!(ra["digest"], rc["digest"], "the seed must matter");
        assert_eq!(ra["audio"]["duration"], 1.0);
        let info = cmd_audio(&args(&["audio", "info", &a.display().to_string()])).unwrap();
        assert_eq!(info["audio"]["sample_rate"], 48_000);
        // A synthesised riser must satisfy the riser spec it exists to serve.
        let fit = cmd_audio(&args(&[
            "audio",
            "fingerprint",
            &a.display().to_string(),
            "--role",
            "riser",
        ]))
        .unwrap();
        assert_eq!(fit["fitness"]["pass"], true, "{}", fit["fitness"]);
        let bad = cmd_audio(&args(&[
            "audio",
            "synth",
            "gong",
            "-o",
            &a.display().to_string(),
        ]))
        .unwrap_err();
        assert_eq!(bad["error"]["code"], "audio-unknown-synth");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn render_to_mp4_writes_a_playable_container_and_the_cache_answers_the_second_run() {
        let root = scratch("mp4");
        call(&["new", &root, "--force"]).unwrap();
        let out = format!("{root}/out.mp4");
        let run = || {
            call(&[
                "render",
                "--project",
                &root,
                "--frames",
                "0-5",
                "--scale",
                "0.05",
                "--backend",
                "av1",
                "-o",
                &out,
            ])
            .unwrap()
        };
        let first = run();
        assert_eq!(first["ok"], true);
        assert_eq!(first["size"], json!([96, 54]));
        assert_eq!(first["frames"], json!([0, 5]));
        assert_eq!(first["encode"]["backend"], "av1");
        assert_eq!(first["encode"]["frames"], 6);
        assert_eq!(first["cache"]["misses"], 6);
        assert_eq!(first["cache"]["hits"], 0);
        let bytes = fs::read(&out).unwrap();
        assert_eq!(&bytes[4..8], b"ftyp", "an MP4 starts with an ftyp box");

        let second = run();
        assert_eq!(
            second["cache"]["hits"], 6,
            "every frame came from the cache"
        );
        assert_eq!(second["cache"]["misses"], 0);
        assert_eq!(
            fs::read(&out).unwrap(),
            bytes,
            "cached frames encode to the same file"
        );

        let off = call(&[
            "render",
            "--project",
            &root,
            "--frames",
            "0-1",
            "--scale",
            "0.05",
            "--backend",
            "av1",
            "--no-cache",
            "-o",
            &out,
        ])
        .unwrap();
        assert_eq!(off["cache"], "off");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn render_to_mp4_refuses_what_a_video_cannot_hold() {
        let root = scratch("mp4-bad");
        call(&["new", &root, "--force"]).unwrap();
        let out = format!("{root}/x.mp4");
        // 1920 * 0.0495 rounds to 95: an odd side cannot be 4:2:0.
        let odd = call(&[
            "render",
            "--project",
            &root,
            "--frames",
            "0-1",
            "--scale",
            "0.0495",
            "--backend",
            "av1",
            "-o",
            &out,
        ])
        .unwrap_err();
        assert_eq!(odd["error"]["code"], "encode-odd-size");
        let backwards =
            call(&["render", "--project", &root, "--frames", "5-2", "-o", &out]).unwrap_err();
        assert_eq!(backwards["error"]["code"], "usage");
        let past = call(&[
            "render",
            "--project",
            &root,
            "--frames",
            "0-9999",
            "-o",
            &out,
        ])
        .unwrap_err();
        assert_eq!(past["error"]["code"], "out-of-range");
        let bad_audio =
            call(&["render", "--project", &root, "--audio", "loud", "-o", &out]).unwrap_err();
        assert_eq!(bad_audio["error"]["code"], "usage");
        let bad_backend =
            call(&["render", "--project", &root, "--backend", "vp9", "-o", &out]).unwrap_err();
        assert_eq!(bad_backend["error"]["code"], "usage");
        assert!(
            !std::path::Path::new(&out).exists(),
            "a refused render leaves no file"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn mix_refuses_a_missing_dialogue_track() {
        let err = cmd_audio(&args(&["audio", "mix", "-o", "never.wav"])).unwrap_err();
        assert_eq!(err["error"]["code"], "audio-no-dialogue");
        let err = cmd_audio(&args(&[
            "audio",
            "mix",
            "--target",
            "vinyl",
            "-o",
            "never.wav",
        ]))
        .unwrap_err();
        assert_eq!(err["error"]["code"], "audio-unknown-target");
    }

    #[test]
    fn palette_from_brand_colours_has_one_accent_and_a_neutral_muted() {
        let out = cmd_palette(&args(&[
            "palette",
            "from",
            "--colors",
            "#ff3366,#1a1a2e,#e94560,#f5f5f5",
        ]))
        .unwrap();
        assert_eq!(out["accent_count"], 1);
        assert_eq!(out["clean"], true);
        let muted = kinema_doc::Rgba::parse(out["roles"]["muted"].as_str().unwrap()).unwrap();
        assert!(
            muted.oklab_chroma() < 0.06,
            "muted must stay a neutral, got {}",
            muted.to_hex()
        );
        let err = cmd_palette(&args(&["palette", "from", "/no/such/image.png"])).unwrap_err();
        assert_eq!(err["error"]["code"], "io");
        let err = cmd_palette(&args(&["palette", "from"])).unwrap_err();
        assert_eq!(err["error"]["code"], "usage");
    }

    #[test]
    fn git_bash_rewritten_server_paths_are_restored() {
        assert_eq!(remote_path("C:/Program Files/Git/home/user/x.glb"), "/home/user/x.glb");
        assert_eq!(remote_path(r"C:\Program Files\Git\opt\b"), "/opt/b");
        assert_eq!(remote_path("C:/Users/user/Git/project/x"), "C:/Users/user/Git/project/x");
        assert_eq!(remote_path("/home/user/x"), "/home/user/x");
    }

    #[test]
    fn every_dispatched_verb_is_in_capabilities() {
        // Agents discover kin through `kin capabilities`; a verb missing there does not exist for them.
        let src = include_str!("main.rs");
        let body = &src[src.find("fn dispatch(").unwrap()..];
        let body = &body[..body.find("
}
").unwrap()];
        let c = capabilities();
        let names: Vec<String> = c["verbs"].as_array().unwrap().iter().filter_map(|v| v["name"].as_str().map(str::to_string)).collect();
        let mut missing = Vec::new();
        for line in body.lines() {
            let t = line.trim_start();
            if !t.starts_with('"') || !t.contains("=>") {
                continue;
            }
            let arm = &t[..t.find("=>").unwrap()];
            let aliases: Vec<&str> = arm.split('|').map(|a| a.trim().trim_matches('"')).collect();
            if aliases.iter().any(|a| a.starts_with('-') || *a == "help") {
                continue;
            }
            let found = aliases.iter().any(|a| names.iter().any(|n| n == a || n.starts_with(&format!("{a} "))));
            if !found {
                missing.push(aliases[0].to_string());
            }
        }
        assert!(missing.is_empty(), "verbs missing from kin capabilities: {missing:?}");
    }

    #[test]
    fn capabilities_lists_the_working_surface() {
        let c = capabilities();
        assert_eq!(c["ok"], true);
        let verbs = c["verbs"].as_array().unwrap();
        assert!(verbs.iter().any(|v| v["name"] == "render"));
        assert_eq!(c["tiers"]["strict"]["available"], true);
        assert_eq!(c["tiers"]["gpu"]["select"], "kin render --tier gpu");
        assert_eq!(c["tiers"]["fast"]["available"], false);

        // Asset verification and licences are part of the surface, and say what they skip.
        for name in ["assets verify", "license", "credits"] {
            assert!(
                verbs.iter().any(|v| v["name"] == name),
                "capabilities has no `{name}`"
            );
        }
        assert!(c["assets"]["not_measured"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str().unwrap().contains("watermarks")));
        assert_eq!(
            c["license"]["accepted_spdx"].as_array().unwrap().len(),
            assets::ACCEPTED_SPDX.len()
        );
        assert!(c["license"]["accepted_spdx"]
            .as_array()
            .unwrap()
            .contains(&json!("CC0-1.0")));

        // The motion vocabulary is part of the surface too, and the entry must agree
        // with the library it advertises.
        for name in [
            "moves list",
            "moves show",
            "moves apply",
            "ref probe",
            "ref diff",
            "ref motion",
            "ref acquire",
            "ref doctor",
        ] {
            assert!(
                verbs.iter().any(|v| v["name"] == name),
                "capabilities has no `{name}`"
            );
        }
        assert_eq!(c["moves"]["count"], kinema_moves::moves().len());
        assert_eq!(
            c["moves"]["recipes"],
            json!(kinema_moves::moves()
                .iter()
                .map(|m| m.id.clone())
                .collect::<Vec<_>>())
        );
        assert!(c["moves"]["families"]
            .as_array()
            .unwrap()
            .contains(&json!("push")));
        assert_eq!(c["moves"]["doc"], kinema_moves::MOVE_DOC);

        // The op vocabulary is advertised in full, including the inverse of a creating set-prop.
        let ops = c["ops"]["oneOf"].as_array().unwrap();
        for name in ["set-prop", "unset-prop", "insert-layer", "delete-layer"] {
            assert!(
                ops.iter().any(|o| o["properties"]["op"]["const"] == name),
                "capabilities' op schema has no `{name}`"
            );
        }
        // `moves apply` writes set-prop with absolute keyframes; both verbs must be listed.
        let moves_verbs = c["moves"]["verbs"].as_array().unwrap();
        assert!(moves_verbs
            .iter()
            .any(|v| v.as_str().unwrap().starts_with("kin moves apply")));
        // `retime` emits set-prop ops for media.time; it must be listed with its flags.
        let retime_verbs = c["retime"]["verbs"].as_array().unwrap();
        assert!(retime_verbs
            .iter()
            .any(|v| v.as_str().unwrap().contains("--ramp")));
    }

    #[test]
    fn moves_list_shows_and_refuses_with_a_typed_error() {
        let all = call(&["moves", "list"]).unwrap();
        assert_eq!(all["ok"], true);
        assert_eq!(all["count"], kinema_moves::moves().len());
        assert!(all["moves"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == "push-in"));

        let pushes = call(&["moves", "list", "--family", "push"]).unwrap();
        assert_eq!(pushes["family"], "push");
        assert_eq!(pushes["count"], 2);
        assert!(pushes["moves"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["family"] == "push"));

        let shown = call(&["moves", "show", "vertigo"]).unwrap();
        assert_eq!(shown["move"]["id"], "vertigo");
        assert_eq!(shown["move"]["family"], "zoom");
        assert!(shown["move"]["stages"].as_array().unwrap().len() >= 2);

        let unknown = call(&["moves", "show", "dolly-zoom"]).unwrap_err();
        assert_eq!(unknown["error"]["code"], "move-unknown");
        assert_eq!(unknown["error"]["doc"], kinema_moves::MOVE_DOC);
        assert!(unknown["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("push-in"));

        let family = call(&["moves", "list", "--family", "dolly"]).unwrap_err();
        assert_eq!(family["error"]["code"], "move-family-unknown");
        let verb = call(&["moves", "frobnicate"]).unwrap_err();
        assert_eq!(verb["error"]["code"], "usage");
    }

    /// The whole point of the crate: a recipe becomes ordinary keyframes that go through
    /// the same op path as anything else, and the document still validates and checks clean.
    #[test]
    fn a_move_becomes_keyframes_through_the_real_op_path() {
        let root = scratch("moves");
        let _ = fs::remove_dir_all(&root);
        call(&["new", &root]).unwrap();

        let before = call(&[
            "probe",
            "--project",
            &root,
            "--at",
            "0.0",
            "--layer",
            "title",
        ])
        .unwrap();
        assert_eq!(before["layers"][0]["position"], json!([960.0, 700.0]));
        assert_eq!(before["layers"][0]["scale"], json!([1.0, 1.0]));

        let ops_path = format!("{root}/ops.json");
        let applied = call(&[
            "moves",
            "apply",
            "rise",
            "--project",
            &root,
            "--comp",
            "main",
            "--targets",
            "title",
            "--at",
            "0",
            "--duration",
            "0.6",
            "-o",
            &ops_path,
        ])
        .unwrap();
        assert_eq!(applied["ok"], true);
        assert_eq!(applied["count"], 1, "rise only moves position");
        assert_eq!(applied["version"], 0);
        let ops: Vec<Value> =
            serde_json::from_str(&fs::read_to_string(&ops_path).unwrap()).unwrap();
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0]["path"], "comp:main/layer:title/transform.position");
        assert!(ops[0]["reason"].as_str().unwrap().contains("rise"));

        // Through the real op path: parse, apply, journal, save.
        let out = call(&[
            "apply",
            "--project",
            &root,
            "--ops",
            &ops_path,
            "--expect-version",
            "0",
        ])
        .unwrap();
        assert_eq!(out["ok"], true, "{out}");
        assert_eq!(out["version"], 1);
        assert_eq!(out["problems"], json!([]), "the document still validates");
        assert_eq!(out["applied"][0]["op"], "set-prop");
        assert_eq!(
            out["applied"][0]["inverse"]["op"], "set-prop",
            "a move's keyframes are undoable like any other write"
        );

        // The keyframes are in the document, and they are the recipe's.
        let after = call(&[
            "probe",
            "--project",
            &root,
            "--at",
            "0.0",
            "--layer",
            "title",
        ])
        .unwrap();
        assert_eq!(after["layers"][0]["position"], json!([960.0, 780.0]));
        assert_eq!(after["layers"][0]["opacity_prop"], "value");
        let doc = Project::open(&args(&["probe", "--project", &root]))
            .unwrap()
            .load()
            .unwrap();
        let layer = doc.layer("main", "title").unwrap();
        let kf = layer
            .transform
            .position
            .as_ref()
            .unwrap()
            .kf
            .as_ref()
            .unwrap();
        assert_eq!(kf.len(), 2, "rise has two stages, so two keyframes");
        assert_eq!(kf[0].t, 0.0);
        assert_eq!(kf[1].t, 0.6);
        skill_brief(&root);

        // And the craft detectors have nothing to say about it.
        let check = call(&["check", "--project", &root]).unwrap();
        assert_eq!(check["errors"], 0);
        assert_eq!(check["warnings"], 0, "{check}");

        // A move that would write a track it cannot honour is refused before any op exists.
        let bad = call(&[
            "moves",
            "apply",
            "crash-in",
            "--project",
            &root,
            "--targets",
            "title",
            "--duration",
            "1.5",
        ])
        .unwrap_err();
        assert_eq!(bad["error"]["code"], "move-bad-duration");
        let no_layer = call(&[
            "moves",
            "apply",
            "rise",
            "--project",
            &root,
            "--targets",
            "ghost",
        ])
        .unwrap_err();
        assert_eq!(no_layer["error"]["code"], "move-layer-unknown");
        let stale = call(&[
            "moves",
            "apply",
            "rise",
            "--project",
            &root,
            "--targets",
            "title",
            "--expect-version",
            "0",
        ])
        .unwrap_err();
        assert_eq!(stale["error"]["code"], "version-conflict");
        assert_eq!(stale["error"]["current_version"], 1);
        let _ = fs::remove_dir_all(&root);
    }

    /// A move can land on a property the layer never had. `bg` ships with an empty transform, so a
    /// push-in has to create `transform.scale`; the op that does it is undone by `unset-prop`, and
    /// replaying the journal puts the document back byte for byte.
    #[test]
    fn a_move_that_creates_a_leaf_is_undone_by_unset_prop() {
        let root = scratch("moves-create");
        let _ = fs::remove_dir_all(&root);
        call(&["new", &root]).unwrap();
        let doc_path = format!("{root}/doc.json");
        let before: Value = serde_json::from_str(&fs::read_to_string(&doc_path).unwrap()).unwrap();
        assert_eq!(
            before["comps"]["main"]["layers"][0]["transform"],
            json!({}),
            "the ground layer must start with no properties for this test to mean anything"
        );

        let ops_path = format!("{root}/push.json");
        let applied = call(&[
            "moves",
            "apply",
            "push-in",
            "--project",
            &root,
            "--comp",
            "main",
            "--targets",
            "bg:0.2",
            "--at",
            "0",
            "--duration",
            "1.2",
            "-o",
            &ops_path,
        ])
        .unwrap();
        assert_eq!(applied["ok"], true);
        assert_eq!(
            applied["count"], 1,
            "push-in on a still centre is scale only"
        );
        let ops: Vec<Value> =
            serde_json::from_str(&fs::read_to_string(&ops_path).unwrap()).unwrap();
        assert_eq!(ops[0]["path"], "comp:main/layer:bg/transform.scale");
        // A distant plane travels a fifth of the way, and the recipe scales 1.0 -> 1.06.
        let kf = ops[0]["value"]["kf"].as_array().unwrap();
        assert_eq!(kf[0][0], json!(0.0));
        assert!(
            (kf[1][1][0].as_f64().unwrap() - 1.012).abs() < 1e-9,
            "{kf:?}"
        );

        let out = call(&[
            "apply",
            "--project",
            &root,
            "--ops",
            &ops_path,
            "--expect-version",
            "0",
        ])
        .unwrap();
        assert_eq!(out["ok"], true, "{out}");
        assert_eq!(out["problems"], json!([]));
        assert_eq!(
            out["applied"][0]["inverse"]["op"], "unset-prop",
            "the leaf did not exist, so taking it away again is the inverse"
        );
        assert_eq!(
            out["applied"][0]["inverse"]["path"],
            "comp:main/layer:bg/transform.scale"
        );

        // The keyframes are real and the craft detectors are quiet about them.
        let doc = Project::open(&args(&["probe", "--project", &root]))
            .unwrap()
            .load()
            .unwrap();
        let kf = doc
            .layer("main", "bg")
            .unwrap()
            .transform
            .scale
            .as_ref()
            .unwrap()
            .kf
            .as_ref()
            .unwrap();
        assert_eq!(kf.len(), 2);
        assert_eq!(kf[0].t, 0.0);
        assert_eq!(kf[1].t, 1.2);
        skill_brief(&root);
        let check = call(&["check", "--project", &root]).unwrap();
        assert_eq!(check["errors"], 0);
        assert_eq!(check["warnings"], 0, "{check}");

        // The journal's inverse takes the created leaf away again, leaving no trace.
        let undone = call(&["undo", "--project", &root]).unwrap();
        assert_eq!(undone["ok"], true, "{undone}");
        assert_eq!(undone["undone"][0]["op"]["op"], "unset-prop");
        let after: Value = serde_json::from_str(&fs::read_to_string(&doc_path).unwrap()).unwrap();
        let strip = |mut d: Value| {
            d.as_object_mut().unwrap().remove("version");
            d
        };
        assert_eq!(
            strip(after),
            strip(before),
            "undo must restore the document"
        );
        let clean = call(&["check", "--project", &root]).unwrap();
        assert_eq!(clean["errors"], 0);
        assert_eq!(clean["warnings"], 0, "{clean}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_parallax_target_moves_the_plane_by_its_own_factor() {
        let root = scratch("moves-parallax");
        let _ = fs::remove_dir_all(&root);
        call(&["new", &root]).unwrap();
        let out = call(&[
            "moves",
            "apply",
            "orbit",
            "--project",
            &root,
            "--targets",
            "bg:0.2,title",
            "--duration",
            "1.4",
        ])
        .unwrap();
        assert_eq!(
            out["targets"],
            json!([{"layer": "bg", "parallax": 0.2}, {"layer": "title", "parallax": 1.0}])
        );
        // orbit changes position, scale and rotation, on both planes.
        assert_eq!(out["count"], 6);
        let ops = out["ops"].as_array().unwrap();
        let first = |layer: &str| {
            ops.iter()
                .find(|o| o["path"] == format!("comp:main/layer:{layer}/transform.position"))
                .unwrap()["value"]["kf"][0][1][0]
                .as_f64()
                .unwrap()
        };
        // bg starts at the frame centre and only travels a fifth of the way.
        assert!(
            (first("bg") - (960.0 - 28.0)).abs() < 0.01,
            "{}",
            first("bg")
        );
        assert!(
            (first("title") - (960.0 - 140.0)).abs() < 0.01,
            "{}",
            first("title")
        );
        let _ = fs::remove_dir_all(&root);
    }
}
