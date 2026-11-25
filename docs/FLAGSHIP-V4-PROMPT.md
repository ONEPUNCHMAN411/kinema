# The flagship prompt (v4)

A self-contained brief for an agent that is going to make the next flagship film with kinema. Copy
the section below into the agent. Everything it names exists in this build; when a command is
optional it says so.

---

## The prompt

**Your job.** Make a 34–38 second film, 1920×1080 at 60 fps, with kinema, that argues one claim
about what kinema is, and that a professional editor would not be embarrassed to publish. Seven to
nine beats. Every on-screen fact comes from a real command, captured to `data/*.json` and printed
from that file. Nothing is committed.

**Before you write a single beat, read the craft.** In this order:

```sh
kin skills show craft-contract        # the bar, and the order work happens in
kin skills show story-first           # the claim/proof structure every beat must carry
kin brief --for "a 36 second flagship film about kinema" --project <dir> --save
kin brief check --project <dir>       # every skill the stored brief recorded still matches this build
kin skills report --project <dir> [--check check.json] [--markdown]   # each assert, with its evidence
```

Selection: `kin brief` reads the task's words through the table in
`crates/kinema-taste/assets/selection.json` (word families such as transition/cut, camera/3d,
model/asset, colour/grade/light, story/launch map to skill ids). Every skill a word points at is
listed; only the bodies are trimmed to the 56 KB budget, and `trimmed` names what was cut. A film
(a film-type word, or 20 s or more) always carries story-first, taste-calibration, critique and
polish-pass on top of craft-contract and agent-tells.

`--save` writes `.kinema/brief.json` and the digest of every skill in it, and adds the skills the
film's own content requires even when the task words do not mention them. That file is graded:
`kin check` fails the film with `SKILL-BRIEF` if it is missing or was edited by hand, `SKILL-GAP` if
the film contains something the brief does not cover (audio, two shots cut together, type, a scene
spec, licences, motion), and fails `brief-stale` if a skill's version or bytes changed after you read it (the error names each
skill with its stored and current version; re-run `kin brief` and read the changed skills). Asserts that no
detector reads are `SKILL-SIGNOFF` warnings until you sign them:
`kin brief --project <dir> --sign rubric:agent-tell-audit --note "what you looked at"`.

Then read, by id, the skills your beats will be judged against: `motion-direction`, `motion-curves`,
`colour-system`, `shot-composition`, `camera-language`, `transitions`, `beat-sync`, `sound-design`,
`agent-tells`, `critique`, `polish-pass`. `kin skills list` shows all of them with their asserts.
Do not skip `motion-curves` and `agent-tells`: the last film failed both by name and nobody noticed
because nobody read them.

**The curve table you are working from** (`kin moves presets` prints it as data; it was decoded from
two professional Premiere packs, 21,332 decoded segments):

| band | length | default curve | use |
|---|---|---|---|
| impulse | 1–6 f | `bezier(0.333,0,0.667,1)` at 2.5 f; `bezier(0.333,0.159,0.667,1.267)` at 4 f when it pops | hits, snaps into place, a shake's beats |
| snap | 7–18 f | `bezier(0.333,0,0.667,1)` at 11 f | a word arriving, a UI element landing |
| move | 19–60 f | `bezier(0.333,0,0.667,1)` at 35.8 f; `bezier(0.333,0.722,0.667,1.556)` at 30 f when it settles | a shot's take, a camera push, a title resolve |
| hold | 60 f + | `bezier(0.333,0,0.667,1)` at 116 f; `bezier(0.333,-0.217,0.667,1)` at 232 f for a drift | a slow reveal, a background creep |

Three rules that come out of the numbers: **no linear ease anywhere** (zero of 21,332 measured
segments is linear), **pick the band before the curve** (2.5 frames to 232 is the range, and using
one length for everything is the tell), and **two or three curves for the whole film** (97.7 per cent
of the measured segments share one shape; variety lives in the timing, not in the curve).
`kin moves presets` prints the mean of the fits, which lands within a thousandth of the numbers above.

**Shape of the film.**

1. **The claim.** One sentence, on screen within four seconds, and proven by the end of the film.
   Write it down before you build anything: `docs/FLAGSHIP-V4.md` starts with it.
2. **Seven to nine beats, each with one claim and one proof.** A proof is something the viewer can
   see: a real command, a real number, a real before/after. Never a decorative animation standing in
   for evidence.
3. **Print the real record.** If a beat shows JSON, it shows the JSON the command actually returned,
   imported from `data/*.json`. No synthesised `{"op": ..., "kind": ...}` lines, no filler that looks
   like a record but is not one. (v3 printed five near-identical invented lines and the viewer
   noticed immediately.)
4. **Layout is measured, not eyeballed.** Text lives in a grid with a real gutter. A card must never
   cover the type that explains it, and two pieces of type must never share a box. The gates below
   now catch both, as errors.
5. **Rhythm is contrast, not consistency.** One beat locked off with no camera move, one long
   unbroken take, one fast beat of 2–3 s, one beat at 5–6 s. If every beat is the same length and
   the same move, the film reads as a template no matter how good each beat is.
6. **The ending earns its length.** Five to six seconds: a build (something arrives, something
   draws), a settle, a held resolve. Not a wordmark on a flat field for three seconds, which is what
   v3 did.
7. **Sound follows the picture, not the brightness.** `kin audio cue --motion` cues on luminance and
   lands effects wherever the frame got brighter; `--events` is the path that places on the picture's
   own moments. If you must place by hand, place on the events: an impact or a
   whoosh on a cut (within 8 frames of it, at the transition's motion peak), a tick on a type
   arrival (within 2 frames), a riser 1–2 s into a cut, a bed under everything with a duck under the
   loudest hit. `CUE-ALIGN` and `CUE-SILENT` check this now.

**Palette and look.** Read `colour-system` and `agent-tells` and obey them: one accent plus tinted
neutrals, not three saturated primaries; a neutral ramp with real mid-tones; no full-saturation
fill over large areas. v3 used cobalt `#2B50FF`, coral `#FF5C39` and mint `#19C37D` at full
saturation on flat paper, and it read as generated. If a beat is 3D, light it with a named key, a
sky and a bounce floor, and let the shadows say where the sun is; the `LIGHT-*` gate refuses a scene
with a sun below the horizon or no shadow-casting key.

**How to work, in order.** Every step is a command whose JSON you keep:

1. `kin new <dir>` (or `kin new demo` and rename), then `kin story` for the beat sheet if you are
   using story cards.
2. Per beat: author the composition (TSX under a `packages/compose/examples/<film>/` folder), then
   ```sh
   kin compose add <entry.tsx> --comp <id> --as <asset-id> -o add.ops.json
   kin apply --project <dir> --ops add.ops.json
   kin compose bake --project <dir> <id> --handles 36
   ```
   Handles of 36 frames (0.6 s) are the minimum that lets a join have real motion on both sides.
3. Assemble the beats into `main` with `kin apply`, then the joins:
   `kin transitions apply <id> --project <dir> --comp main --in <layer> --out <layer> --at <s> --duration <s> -o join.ops.json`.
   Six joins, no two of the same family in a row, each motivated by something both shots share. The
   library has `push-*`, `whip-*`, `scale-through` and `cross-dolly`; use the ones your cuts earn.
4. Sound: let the picture place it. `kin events` writes the cuts, the entries and the type arrivals;
   `kin audio cue --events` turns them into a cue sheet and the ops that insert it; `kin apply` puts
   them in the document; `kin audio master` mixes the pass. Every cue lands on an event by
   construction, at its role's loudness, so `CUE-ALIGN` and `CUE-SILENT` pass without being tuned:

   ```sh
   kin events --project <dir> --comp main --out events.json
   kin audio cue --events events.json --pool <assets/audio> --project <dir>        --ops cue.ops.json -o cue.sheet.json
   kin apply --project <dir> --ops cue.ops.json
   ```

   Two things it will tell you that you should act on rather than ignore: `AUDIO-SAME` when the pool
   is too thin to stop repeating a file, and `AUDIO-FLAT` when so many ticks fill the quiet passages
   that the arrangement has no range left.
5. Gates and eyes, in a loop.

**The loop.** After every pass:

```sh
kin review --project <dir> --frames 24 --scale 0.12 -o review.png   # the whole film on one sheet
kin strip --project <dir> --around <join seconds> --step 1 -o join.png  # every join, frame by frame
```

To look at the film with its layers and findings in one place, `kin studio --project <dir>` serves a
local viewer: stills, layer list, check markers, and a pin you can drop on a box or a range. A pin is
a file (`kin requests list`); an agent answers with `kin requests propose <id> --ops fix.json`, you
see the changed frame beside the original, and `--accept` applies it against the version it was
written for. The studio changes nothing on its own: every read and write goes through `kin`.

**Open both images and read them.** For the sheet, say what is wrong in each cell by frame number
(the cells are printed in JSON with their frames and seconds). For a join, check that both shots are
alive through the whole window and that nothing flashes. Fix by frame number, then re-run. A film
nobody looked at is not finished, whatever the checks say: every defect in v3 that reached the user
was visible in one glance at a contact sheet.

**The gates you must clear** (each is a command, and each one fails on a real defect, not on taste):

```sh
kin check --project <dir> --comp main     # errors 0 and warnings 0
```

It now includes the skills gate and, beyond the type and audio graders:

| gate | what it catches |
|---|---|
| `LAYOUT-OVERLAP` | two runs of type sharing more than 12 % of the smaller box — v3 printed `apply --fix` inside `ok: true` |
| `LAYOUT-CLIP` | a run running off the frame |
| `LAYOUT-SAFE` | a run outside the 5 % title-safe box |
| `LAYOUT-CROWD` | two baselines closer than 0.15 × the font size |
| `CAMERA-FROZEN` | three identical frames in a row, including the pre-roll clamp that put a still picture inside every join in v3 |
| `CAMERA-LINEAR` | a move whose speed never varies (coefficient of variation under 5 % over 8 samples) — the constant-velocity push v3 had on six beats |
| `CAMERA-ACCEL` | a speed step over 2.5× between samples |
| `CAMERA-ROLL` | roll over 3° per second |
| `CUE-ALIGN` | a sound that does not sit on an event of its own kind |
| `CUE-SILENT` | a cut with no cue within 0.25 s |
| `SKILL-BRIEF` | no brief, or one whose digest no longer matches its body |
| `SKILL-GAP` | the film needs a skill the brief does not carry; the message names the content |
| `brief-stale` | error: a skill's version or bytes changed after the brief recorded them — re-run `kin brief` and read the changed skills |
| `SKILL-DRIFT` | warn: a skill the brief recorded is no longer in this build |
| `SKILL-SIGNOFF` | a `rubric:`/`manual:` assert nobody has signed (advisory) |

When a finding fires and you want the reading behind it, `kin skills for <CODE>` (or the
`skills_for_fired` block in `kin check`) names the skills whose asserts claim that code.

Then:

```sh
kin ref motion --project <dir> --video <film.mp4>   # pass: longest static ≤ 0.5 s, mean energy ≥ 0.009
kin strip --project <dir> --around <each join> --step 1   # no flash, no dead frames
kin credits --project <dir> --emit                        # release_ok true over every asset
kin render --project <dir> --frames 0-179 --preset proxy  # the offline (no-network) render still runs
```

and the repo gates: `cargo test --no-fail-fast`, `cargo clippy --all-targets -- -D warnings`,
`cargo build --release`, `bun test` and `bunx tsc --noEmit` in `packages/compose`.

**Acceptance.** A viewer who knows nothing about kinema can say what the film claims after one
watch; every beat's proof is a real artefact; the joins are alive on both sides; the sound lands on
the picture; the ending is the longest beat; `kin check` is 0/0 including the skill gates and the gates above (with the brief saved, so
`SKILL-BRIEF` and `SKILL-GAP` are clear); and you have opened the contact sheet and named what you
fixed. Report the numbers for each gate and say
plainly what you did not check.

**Non-goals.** No music composition (a bed and designed accents, unless the brief says otherwise). No
new detectors. No changes to the checks or their thresholds to make a beat pass: if a gate fires and
you believe it is wrong, fix the beat, or bring the evidence that the detector is mis-specified and
change it with a test. No commits.
