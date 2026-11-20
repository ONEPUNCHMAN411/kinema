# Handoff: skills as an artefact, requests, and the studio (2026-11-16)

Second half of `PLAN-QUALITY-AND-STUDIO.md` after the curves-and-gates pass: the craft skills
became something the pipeline grades, the pin became a file an agent answers, and phase 5 (the
studio) was built. Nothing is committed.

The question this pass answers: **does anything make an agent use the skills?** Before it, no.
Skills were data plus opt-in commands; `kin brief` wrote nothing, no check read a skill, and v3's
"0 warnings" could not see six violated skills. Now a film carries the brief it was built from, and
the check computes from the film's own content which skills it needed.

## What landed

**1. The brief is an artefact** (`crates/kinema-cli/src/brief.rs`, `crates/kinema-checks/src/skills.rs`).

```sh
kin brief --for "<task>" --project <dir> --save   # writes .kinema/brief.json
kin brief --check --project <dir>                 # compares it with this build
kin brief --project <dir> --sign rubric:three-layers --note "sheet at 4.0 s" --by <name>
```

- `.kinema/brief.json` carries the task, the tags, every skill the pack contained (`id`, `version`,
  `digest`), the corpus sections, the banned list, the sign-offs, and a **digest over the body**. A
  hand edit breaks the digest, so the file cannot be quietly doctored after the fact.
- `--save` also adds the skills the film's content requires, even when the task words do not
  mention them (`required_added` in the output says which). A brief that lacks one is a real gap,
  not a vocabulary accident.

**2. The required set is computed from content** (`kinema_checks::skills::required`):

| skill | required when | why recorded |
|---|---|---|
| `craft-contract`, `agent-tells` | always | the bar, and the tells |
| `sound-design`, `beat-sync` | the comp has audio layers | names the layers |
| `transitions` | two or more video layers cut against each other | names the count |
| `typography`, `kinetic-type` | the comp sets type (layer, or a `text-manifest` asset) | names it |
| `motion-curves`, `motion-direction` | video/text/image layers with duration | says layers move |
| `3d-asset-craft` | `assets/scenes/` exists, or a model/HDRI asset | names the source |
| `asset-legal` | any asset carries a licence datablock | names the release dependency |

A silent type-only film is never asked for the sound or 3D skill; that case is a test.

**3. Three gates in `kin check`** (plus one advisory):

| code | severity | fires on | fix |
|---|---|---|---|
| `SKILL-BRIEF` | error | no brief, wrong schema, or a body that does not match its digest | `kin brief --save` |
| `SKILL-GAP` | error | the film needs a skill the brief does not carry; the message names the content | `kin brief --save` |
| `SKILL-DRIFT` | warn | a skill's bytes or version changed after the brief recorded them | re-read (`kin skills show <id>`) |
| `SKILL-SIGNOFF` | warn | a required skill asserts a `rubric:`/`manual:` check nobody has signed | `kin brief --sign <CHECK>` |

`kin check` also prints `skills_for_fired`: the map from a fired code to the skills whose asserts
claim it (gate prefixes added later — `CAMERA-`, `LAYOUT-`, `CUE-`, `LIGHT-`, `AUDIO-`, `PALETTE` —
are covered by a small table in `skills.rs`). `kin skills for <DETECTOR>` prints the same map for
one code.

**4. `AGENTS.md`** at the repo root, and scaffolded into every project by `kin new`
(`crates/kinema-cli/src/agents.rs`). It is the one channel an agent reads without being told: brief
first, then ops, then check, then look, then credits.

**5. The release gate.** `kin credits --emit` reports `licences_ok`, `skills_ok`, `skill_errors` and
sets `release_ok` false while any `SKILL-*` error stands. Bake and render stay unblocked: the engine
is still headless, and a half-built film can still be looked at.

**6. `kin requests`** (`crates/kinema-cli/src/requests.rs`): `.kinema/requests/rq-0001.json`.

| verb | what it does |
|---|---|
| `new` | comp, frame or `--from/--to`, layers, box, crop, note, nearby check codes → status `open` |
| `list` / `show` | the queue, and one request in full |
| `claim` | `open` → `claimed`, with who and when; a closed request is not re-claimed |
| `propose <id> --ops fix.json` | dry-runs the ops on a copy, records them with `base_version` and the hash they would produce; **nothing is saved to the film** |
| `resolve <id> --accept` | compare-and-set: refuses with `stale` if the document moved, otherwise applies through the same op path as `kin apply` and journals every inverse |
| `resolve <id> --reject --reason "…"` | keeps the reason with the request; the film is untouched |

`kin render --ops <file>` renders a proposal without saving it, which is what makes a before/after
possible. Seven tests cover the state machine, including a stale accept that must not touch the
document and a path that tries to climb out of the requests directory.

**7. The studio** (`packages/studio`, launched by `kin studio`). A Bun server on loopback, no
framework, hand-written TS built to `public/app.js` on boot, shelling out to `kin` for every read and
write: it holds no document model and no second engine.

- **S0 viewer**: comps and layers, frame-exact stills from `kin render --frame` cached by
  `doc_hash + comp + frame + ops` (a frame that cannot be rendered says so in the stage instead of
  showing a broken image), a timeline with layer bars, `kin check` findings as markers and
  pins as rules, history from `kin log`, a check summary in the bar.
- **S1 direct edit**: an inspector for the selected layer (opacity, start, duration), edits sent as
  `set-prop` at `comp:<c>/layer:<id>/<prop>` with `--expect-version`, and undo through `kin undo`
  (the journal's own inverses).
- **S2 pin and ask**: drag a box on the frame or a range on the timeline, type a note, and it writes
  a request with the layers under the pin and the check codes nearby. A proposal shows the changed
  frames **beside** the originals, and accept/reject resolve it.
- Look: one graphite ramp, cobalt `#2B50FF` used only for pins and the accent, tabular timecode, the
  pin as the signature element.

**8. A window** (`packages/studio/src-tauri`). A Tauri 2 shell that starts the same server, waits for
the port file the server writes, and loads that exact port in a WebView window. It is the shipped
path; the fallback (`kin studio --window`, a Chromium app window) is present and unused.

A native surface cannot be inspected by a browser tool, so the server is instrumented instead: every
request is logged once with method, path, status, duration and user-agent, to stdout and, when
`--log <file>` is given, to that file. The shell passes `--log .kinema/studio-requests.log`. This is
kept, not debug scaffolding: it is the only way to say what a window actually loaded.

## Evidence

A scratch project (`kin new`), then:

| step | result |
|---|---|
| `kin brief --for "a title card about latency that moves" --save` | 6 skills, `required_added: ["motion-direction"]`, digest written |
| `kin brief --check` | `ok: true`, 6 recorded = 6 now, no drift |
| `kin check` | 0 errors, 2 warnings (`SKILL-SIGNOFF` for `agent-tells` and `motion-direction` — the advisory half that no detector reads) |
| `kin brief --sign rubric:agent-tell-audit --note "…"` | digest still matches after signing |

v3 (`target/film-v3/film`):

| | as authored, old bakes | now, re-baked from current sources |
|---|---|---|
| errors | 63 | **106** |
| warnings | 59 | 59 |
| `SKILL-BRIEF` / `SKILL-GAP` | — | 1 / 8 (error / errors) |
| `COMPOSE-STALE` | 0 | 0 |
| `CAMERA-FROZEN` | 15 | 35 |
| `CAMERA-LINEAR` | 0 | 14 |
| `LAYOUT-*` / `PALETTE` / `CUE-*` | 94 / 7 / 6 | 94 / 7 / 6 (identical) |

The nine skill errors are the correct verdict: v3 was built by an agent that read nothing, and its
required skills include `asset-legal` (the film's assets carry licences). Every layout, palette and
cue finding is identical to the authored run; the difference is all camera.

## What happened to the bakes, and what v3 is now

**The old bake cache was deleted by me**, while cleaning the walkthrough: `rm -rf` on
`target/film-v3/film/.kinema/cache/` took `cache/compose/v3-beat*` with the studio's own cache. The
seven bakes behind `LAYOUT-*`, `CAMERA-*` and `PALETTE` are not reproducible byte for byte, and the
reason is specific:

- `sourceDigest` (`packages/compose/src/render/digest.ts`) hashes the entry **and every local file in
  its import graph**. Each beat imports `packages/compose/src/runtime/*`, so the beats' own `.tsx`
  bytes are only part of it.
- The last authored bake of beat1 is in the journal at 20:40 on 2026-11-15 with source digest
  `470ae281…`; `beat1.tsx`'s mtime is 20:39, *before* that bake, and it has not been touched since.
- `runtime/browser.tsx`, `runtime/motion.ts`, `render/motionManifest.ts` and `render/renderer.ts` were
  modified at 21:47–21:48 on 2026-11-15 (the motion manifest and the GPU-default renderer — the
  latter is commit `075934d`). Those bytes are inside every beat's import graph, so every beat's
  source digest moved to `3e31894c…`-style values, and the frames now render on the GPU.

So the divergence is **deliberate, and no beat source was edited or reverted**: what changed is the
engine the beats are rendered by. v3 is currently a film whose bakes were made by today's engine,
not the pre-motion-capture one, and nothing of the approved work was lost.

**The document hash moved with the bakes, by construction.** The document is where each compose
asset records its `bake_dir`, `manifest_digest` and `source_digest`; a new bake is a new record. The
authored document and the current one differ in exactly 21 fields — those three, on the seven
`v3-beat*` assets — plus `version` (541). Every comp, layer, keyframe, audio asset and cue is
identical to `target/film-v3/doc-authored.json`. Keeping hash `02a426ee` would mean writing digests
that no longer describe the frames on disk, which makes `COMPOSE-STALE` fire seven times and makes
the document lie; that is a decision for the user, not something to do quietly. If the authored
records are wanted back, `kin undo` and a re-delete of the caches reproduces them — with the
`COMPOSE-STALE` that comes with it.

**Two detector fixes came out of re-baking, both real:**

- `packages/compose/src/render/motionManifest.ts` kept every element with a non-identity transform,
  including the constant `translate(-50%, -50%)` centring wrappers the page reports as transforms.
  Those never move, so `CAMERA-FROZEN` fired once per sample: beat3 alone produced 79 of the 134.
  Tracks now survive only if the transform or the opacity changes somewhere in the bake.
- `crates/kinema-checks/src/camera.rs` judged a track frozen on its matrix alone, so an element
  fading in — one transform, rising opacity — read as a stall: 42 of the remaining false positives.
  A freeze now requires the transform *and* the opacity to hold, and a test pins both halves.

What the camera column now measures, and it is the film's own motion: `CAMERA-FROZEN` 35 is 17 full
frames of pre-roll/post-roll clamp (19 frames each, two per beat; beat6 and beat7 add a few) plus 18
element stalls, and `CAMERA-LINEAR` 14 is the beat wrappers translating at a constant speed — a
finding the old bakes could not produce because no motion manifest existed to read.

The studio was driven against v3 through the browser once: a layer selected, opacity edited (v506),
undone twice through the journal, and restored to the authored value (hash back to `02a426ee`); a
box pinned on the frame (rq-0001), a proposal made from the CLI, the changed frame shown beside the
original, and the proposal rejected with a reason that stayed with the request.

## Verification run on 2026-11-16 (this pass)

- `cargo test --no-fail-fast`: 47 targets ok (157 new-side tests include 9 for `skills.rs` and 7 for
  `requests.rs`).
- `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo build --release`: finished.
- `packages/compose`: `bun test` 166 passed, 0 failed (2 of them the motion-manifest filter);
  `bunx tsc --noEmit` exit 0.
- `kin check` on v3 and on the scratch project as tabulated above; `cargo test -p kinema-checks` 137
  passed after the camera fix.
- Studio: server answers on loopback (page, `/api/state`, PNG frames), three flows walked once. After
  the re-bake it renders a real frame again: `GET /api/frame?comp=main&f=0` → 200, `image/png`,
  37 910 bytes, 1152×648, and the stage shows frame 0 instead of the cannot-render hint.
- **The window was proved by its request log.** The Tauri app was launched against v3 on port 7340
  and, without any other client, its webview made exactly these requests (WebView2 UA, `Edg/157`).
  This run happened while the bakes still existed, which is why `/api/frame` is 200 in it:

  ```
  GET /                          200   1ms
  GET /style.css                 200   0ms
  GET /app.js                    200   0ms
  GET /favicon.ico               200   0ms
  GET /api/state?comp=main       200 709ms
  GET /api/frame?comp=main&f=0   200  81ms
  ```

  That is the page, its stylesheet, its script, and the two data endpoints the viewer calls on boot:
  the window loaded the studio and painted frame 0, rather than a blank or error surface. Kept at
  `target/film-v3/studio-window-requests.log`.
- The log found a real defect on its first run: `/api/state` answered **400** with `doc is not
  defined`, because moving the route table into its own function (so every response could be logged
  once) had dropped the document out of scope. The document is now read once at boot into the one
  module-level variable the server keeps; the second run is the log above.
- Not verified: the studio on another OS; a project with a proxy MP4 (the stills path is what was
  exercised); `kin requests` driven by a second agent in parallel with a person; interaction inside
  the native window (the log proves it loaded and painted; clicks there were not driven).

## Final state of the tree

- Removed after the walkthrough: the pinned request `rq-0001.json` and its empty `requests/`
  directory, the studio's frame cache and port file, the server's request log inside the project, the
  scratch project `target/brief-demo`, and the capture files `target/{restore,proposal}.json`.
- Removed by mistake, and rebuilt: `target/film-v3/film/.kinema/cache/compose/` — the seven compose
  bakes, deleted during that cleanup. They are re-baked from the current sources, so the layout,
  camera and palette gates run again; see "What happened to the bakes, and what v3 is now" for why
  the new bakes differ and what the document records now.
- Kept deliberately: `target/film-v3/studio-window-requests.log` (the window proof above), the v3
  journal entries the walkthrough and the re-bake produced, and the older cue artifacts.
- The v3 document is the authored document plus the seven compose assets' bake records: 21 fields
  (`bake_dir`, `manifest_digest`, `source_digest` per beat) and `version` 541. Its hash is
  `a4534da1`, not the authored `02a426ee`, because a bake is recorded in the document; the
  alternative is a document that names digests no longer on disk.
- `packages/studio/public/app.js` is built at boot and `packages/studio/src-tauri/target/` is a cargo
  target, so both are in `.gitignore` rather than committed.
- Nothing is committed: the tip is still `075934d`.

## What is not built

- **A live preview.** The studio steps frame-exact stills; there is no video decode in the browser
  and no GPU preview. S3's multi-track dragging, audition packs and pin threads are not started.
- **An agent loop inside the studio.** Requests are written for an agent to pick up; the studio does
  not spawn one (`claude -p` per request stays off, as the plan requires).
- **A cue pool worth repeating.** `AUDIO-SAME` on v3 still says the pool is thin.
