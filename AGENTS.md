# AGENTS.md

This repository is **Kinema**: a headless, agent-native engine for motion, 3D and film. The page
an agent gets inside a film project is in `crates/kinema-cli/src/agents.rs`.

## Start here

1. `docs/HANDOFF-*.md`, newest first: the state of the work.
2. `docs/PLAN-MEGA-UPGRADE-2026-12-21.md`: what is built and what is not.
3. `kin skills show owner-taste --markdown`: the owner's verdicts so far.

## The shape of the work

- **A film is a document.** Every change is an op through `kin apply`, which returns its inverse.
- **Checks measure what a model cannot perceive**: sound, flicker, motion between frames, exact
  overlap. Judgement (composition, colour, story, style) is left to the agent and the owner; do
  not add rules for it.
- **Skills are short notes on Kinema's own tools**, plus facts and the owner's feedback. General
  craft lessons do not belong in them.
- **The engine stays headless.** `kin studio` is a client that shells out to `kin`.
- **Nothing auto-starts, nothing deploys itself.** No network calls from a bake.

## Verification

`cargo test --no-fail-fast`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release`,
`cd packages/compose && bun test && bunx tsc --noEmit`, and `kin check` on the film at hand.
Report a check you could not run as not run, never as passed.
