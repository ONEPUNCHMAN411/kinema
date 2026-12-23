//! The one page an outside agent reads before it touches a film. Scaffolded by `kin new`
//! into every project, and kept at the repo root, because a skill an agent never opens is
//! not a requirement.

pub const TEXT: &str = r#"# AGENTS.md

This folder is a Kinema film: a `doc.json` document, its assets, and a journal of every
change. The engine is headless.

## Read once

- `kin skills show owner-taste --markdown`: what the owner likes and has turned down.
- `kin tools <words>`: finds commands, notes and scene functions for what you want to do.
- `kin skills show make-a-film --markdown`: the commands, from an empty folder to delivery.

Before you use one of Kinema's tools for the first time (the film renderer, water, fire, a
flight, a mix), read its note: `kin skills list`. The rest of the craft is yours to judge.

## The loop

1. Change the film as ops: `kin apply --project . --ops ops.json`. It returns the inverse of
   each one. Do not edit `doc.json` by hand; a change no op can make is worth reporting.
2. Look at what you made: `kin render --frame <n> -o f.png`, `kc still`, or `kin review` for a
   sheet. A frame you did not look at is unverified.
3. `kin check --project .` measures what eyes and ears miss: unreadable type, flicker, sliding
   feet, camera jerks, clipping letters, loudness, masked sounds. Fix the errors.
4. Release when `kin credits --emit .` reports `release_ok: true`: it refuses unknown asset
   licences and missing credits.

## House rules

- Say what you checked and what you did not.
- Nothing auto-starts. `kin studio` is launched by a person, not by a film.
"#;
