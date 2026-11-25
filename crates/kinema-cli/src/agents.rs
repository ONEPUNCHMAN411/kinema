//! The one page an outside agent reads before it touches a film. Scaffolded by `kin new`
//! into every project, and kept at the repo root, because a skill an agent never opens is
//! not a requirement.

pub const TEXT: &str = r#"# AGENTS.md

This folder is a Kinema film: a `doc.json` document, its assets, and a journal of every
change. The engine is headless. Read this page before you change anything.

## First: the brief

Nothing else until this exists:

    kin brief --for "<what you are making, in one sentence>" --project . --save

It writes `.kinema/brief.json`: the craft skills that match the task, the numeric corpus
slices for it, the things banned unless you justify them, and the digest of every skill it
names. Read each skill's trigger, procedure, tables and anti-patterns before you write an
op, and take the numbers from the tables rather than estimating them.

The brief is graded, not trusted. `kin check` reports:

- `SKILL-BRIEF` — the brief is missing, from another schema, or was edited after it was
  written (its digest does not match its body).
- `SKILL-GAP` — the film contains something that needs a skill the brief does not carry, and
  the finding names the content: audio layers, two shots cut together, type, a scene spec,
  licences on assets, motion.
- `brief-stale` — a skill's version or bytes changed after the brief was written, so the text you
  read is stale. The error names each skill with its stored and current version. Re-run
  `kin brief --for "<task>" --save` and read the changed skills with `kin skills show <id>`.
- `SKILL-DRIFT` — a skill the brief recorded is no longer in this build.
- `SKILL-SIGNOFF` — a skill asserts something no detector measures and nobody has signed off.
- `SKILL-LATE` — the brief was written after a compose asset was baked, so its skills could not
  have shaped those frames. Brief first, read, then bake; a brief saved only to clear
  `SKILL-BRIEF` after the fact is exactly what this catches.

Two more gates exist because a silent check was once read as a pass: `LAYOUT-BLIND` (the bake
recorded no text, so the layout detectors measured nothing) and `CAMERA-JERK` (a 3D camera
that hits its keys; a `<CineCanvas>` reports its pose so the check can see it).

Re-run `kin brief check --project .` to compare the stored brief's skills with this build, and
`kin skills report --project . --check <check.json>` for each assert with its evidence.

## Then: the loop

1. `kin schema` for the shape of a layer, and `kin skills show <id>` for the craft.
2. Make the change as ops: `kin apply --project . --ops ops.json`. Ops are the only way the
   document changes, and `kin apply` returns the inverse of each one.
3. `kin check --project .` until the errors are gone. Every defect carries a `fix_op`.
4. Look at what you made: `kin render --project . --frame <n> -o f.png`, or `kin review` for
   a contact sheet. A frame you did not look at is unverified.
5. Release only when `kin credits --emit .` reports `release_ok: true`. It refuses unknown
   asset licences, missing credits, and a missing or incomplete brief.

## House rules

- Sentence case. One family and one colour per headline. No gradients, glow, or italic for
  emphasis. No constant-velocity moves. Both shots move in a transition.
- Numbers come from `kin corpus` and the skill tables: durations, easings, stagger budgets,
  contrast floors, mix levels.
- Do not hand-edit `doc.json`. If a change is not expressible as an op, the op is missing and
  that is a bug worth reporting, not a reason to edit the file.
- Nothing auto-starts. `kin studio` is launched by a person, not by a film.
"#;
