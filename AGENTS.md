# AGENTS.md

This repository is **Kinema**: a headless video engine where a film is a JSON document and
every change is an op. The rules an agent needs are in `crates/kinema-cli/src/agents.rs` and
are scaffolded into every project by `kin new`; this copy is the one a visiting agent finds
at the root.

## Start here

1. `docs/PLAN-QUALITY-AND-STUDIO.md` — what the engine is for, what is built, what is not.
2. `docs/HANDOFF-*.md` — the state of the film and the gates, newest first.
3. `kin brief --for "<task>" --project <dir> --save`, **before the first bake** (`SKILL-LATE`
   fails a brief written after the frames) — the craft skills for the task, written
   into the project and graded by `kin check` as `SKILL-BRIEF`, `SKILL-GAP` and `SKILL-DRIFT`.

## The shape of the work

- **A film is a document.** `doc.json` plus assets plus a journal. Every change is an op
  through `kin apply`, which returns the inverse of each one. Nothing hand-edits the document.
- **Checks are measurements.** `kin check` reports defects with a `fix_op`; a detector that
  cannot measure something says so with a `rubric:` or `manual:` assert instead of pretending.
- **Skills are required, not suggested.** `crates/kinema-taste` ships them, `kin brief` selects
  them, `.kinema/brief.json` records what was read with a digest, and `kinema-checks::skills`
  computes from the film's own content which of them were necessary.
- **The engine stays headless.** `kin studio` is a client of the engine, launched by a person,
  that shells out to `kin` for every read and write. It holds no second implementation.
- **Nothing auto-starts, nothing deploys itself.** No background processes, no network calls
  from a bake.

## Numbers, not adjectives

Durations, easings, stagger budgets, contrast floors, type ladders, focal lengths and mix
levels live in `assets/curves.json` and the skill corpus; `kin corpus` and `kin moves curves`
print them. A claim about timing that is not one of those numbers is a guess.

## Verification

`cargo test --no-fail-fast`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release`,
`cd packages/compose && bun test && bunx tsc --noEmit`, and `kin check` on the film at hand.
Report a check you could not run as not run, never as passed.
