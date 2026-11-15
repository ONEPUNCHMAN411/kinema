# Plan: make the films good, and add a studio to steer them (2026-11-15)

Status: proposal, nothing built. Written after the user reviewed the flagship v2 film (`film-v3.mp4`):
liked it "for the most part"; the 3D beat feels off (bland assets, camera not smooth); the sound reads as
AI-made (wrong effects, wrong music for a commercial); the motion graphics tell little except the card
beat; mixed black-sans plus blue-italic-serif headlines read as AI. Direction from the user: fix these
**in the pipeline, not by correcting an agent**; port the LottieFiles motion-design skill; add an
editing app where a human can change things, or highlight something and ask the agent to change it,
styled with the unslop skill.

`PLAN-ORIGINAL.md` still wins and is never edited. Where this plan touches it, the section "Contract
questions" says so and waits for a decision.

## 1. Why it happened (honest root causes)

Short version: **mostly process, partly unimplemented engine.** The craft knowledge already ships in
Kinema (25 skills via `kin skills`) and was never in the loop; the brief I wrote prescribed several of
the tells; and the engine cannot yet see, source or render the things that matter.

| Symptom | Root cause | Kind |
|---|---|---|
| Black sans + blue serif italic on one headline | `docs/FLAGSHIP-V2.md` (my brief) prescribed "PT Serif italic for the single emphasised word". Kinema's own `design` skill lists "italic serif" as the stock editorial look; `kinetic-type` bans fake italics; the unslop skill says "no italic for emphasis". None of that reached the agents: briefs said "read the storyboard", not "run `kin skills`". And the detector that could catch it is blind: compose-baked text is a video layer with no text in the document (gap G-07). | Process + engine gap |
| Sound sounds AI-made | Everything is synthesised from sines and noise by four generators (`kin audio synth tick/impact/whoosh/riser`). Professionals layer recorded or designed elements, put them in one shared reverb space, EQ each role, and use real or commissioned music. `kin assets` (search, licence, credits) is "P5, not in this build", so there is no sample library, and the agent cannot audition anything it picks. | Engine not implemented |
| Wrong music for a commercial | A synthesised A-minor sine pad is a placeholder, not music. A commercial is cut to a track: the edit follows the music's beat grid. Ours is the reverse: picture first, a bed added later. | Process + engine gap |
| 3D feels off, camera not smooth | The brief asked for 3-4 degrees of roll and a sine lateral sway; the code hand-rolls smoothstep + sine; speed is 12 world units per second with no speed or acceleration check; `lookAt` target moves separately from position. No motion blur on the 3D layer (new comps default to shutter 0, gap G6), no depth of field (`ThreeCanvas` has no post pass), no environment light. | Process + engine not implemented |
| Bland 3D assets | Only procedural rounded boxes: `ThreeCanvas` has no glTF loader, no HDRI/IBL, no AO, and the Blender bridge and 3D asset pipeline are P6 (not built). The `3d-asset-craft` and `camera-language` skills exist as text with nothing to enforce them. | Engine not implemented |
| Graphics "tell little" except the cards | No story layer. Beat sheet = a list of visual events (dot, line, numerals, slabs, frames, hits) with no claim and no proof. The card beat works because it shows cause and effect (code line commits, object appears). Pros go brief, script, styleframes, storyboard, animatic, then animate; the two steps most often skipped are the storyboard and animatic, and we skipped both plus the script. Kinema has no storyboard or animatic object at all. | Process + engine gap |
| Quiet seconds, thin motion | `kin ref motion` measures mean luma change on a 160x90 thumbnail, so thin outlines and small text barely register (G27). Agents optimise the number, not the story. | Engine gap |
| Strong model not used where taste matters | The design-heavy beats were built by haiku, which is weak at visual taste (noted in the handoff). | Process |

Also true: `kin check` passes with 0 errors on all of this. The checks measure legality (contrast, safe
area, loudness), not taste or story. Passing them proved nothing about quality.

## 2. How professionals do it (and what we copy)

Practitioner sources, not rigorous studies; where a claim is only opinion it is marked.

- **Order of work.** Brief, styleframes, storyboard, animatic, animation, sound, export, review. The
  animatic is the storyboard on a timeline with timing; it is where pacing problems are caught, and the
  storyboard and animatic are the steps most often skipped. Explainer storyboards are "visual scripts":
  every frame has intent and rhythm. ([Moon B animatic guide](https://www.moonb.io/blog/how-to-make-an-animatic),
  [animation process](https://www.moonb.io/blog/guide-to-the-animation-process),
  [Milanote styleframes](https://www.milanote.com/guide/motion-design-style-frames),
  [why people skip storyboards](https://medium.com/mowestudio-for-creatives/why-most-motion-designers-ignore-both-storyboard-and-animatic-75f6d34fe26e))
  Copy: a story layer in the document with a sign-off gate before any beat is built.
- **Sound.** Sound effects, music and voice are separate layers blended into one identity; reverb puts
  every sound in the same room, EQ gives each role its own space, pitch and layering add weight; hits
  are layered, not single samples; larger work commissions or licenses music and keeps a consistent
  sonic identity. Sound is now built alongside keyframes, not handed off after a silent render.
  ([Krotos](https://www.krotosaudio.com/sound-effects-motion-graphics-tips/),
  [Violet Recording](https://violetrecording.com/sound-design-for-animation/),
  [FEVR](https://wearefevr.com/sound-design-for-motion-graphics))
  Copy: real samples with provenance, layered hits, a shared reverb bus, and the edit cut to the
  music's measured beat grid. I found no authoritative description of commercial music supervision; the
  decision about music source is the user's (section 6).
- **Camera smoothness.** Easing a position curve does not guarantee smooth velocity or acceleration;
  critically damped springs (Unity `SmoothDamp`, Unreal `CriticallyDampedSmoothing`) are the standard
  way to make follow cameras continuous without overshoot. ([motion matching paper](https://arxiv.org/pdf/2310.05215),
  [Unity SmoothDamp](https://docs.unity.com/en-us/engine/current/script-reference/unityengine/vector3/smoothdamp),
  [Unreal](https://dev.epicgames.com/documentation/unreal-engine/API/Runtime/Core/FMath/CriticallyDampedSmoothing))
  The camera skill adds: a motivated move per beat, 35-50 mm look, arc-length-parameterised path,
  180 degree shutter, no roll, no shake on a locked-off claim. I found nothing sourced on roll; the
  camera-moves skill's guidance (avoid roll on screens) is judgment.
- **Typography.** Swapping one word to a serif italic or colour for "taste" is documented as a leading
  tell of generated work; fix = keep headings in one roman voice, emphasise with weight, size, position or
  motion. ([UX Studio](https://www.uxstudioteam.com/ux-blog/typography-ai),
  [Plus AI](https://plusai.com/blog/how-to-make-ai-slides-that-dont-look-like-ai-slop),
  and Kinema's own `design`, `typography`, `kinetic-type` skills). Opinion consensus, not measured.
- **Motion principles.** The LottieFiles motion-design skill (MIT): three pillars (emotional intent,
  visual narrative, motion craft), three layers (primary, secondary, ambient), one personality per
  project, directional easing, 1/3 rules, stagger budgets, a micro-story per animation.
  ([repo](https://github.com/lottiefiles/motion-design-skill))

## 3. Principles for the fix

1. **Rules live in the engine, not in a prompt.** Every lesson becomes (a) a skill the brief generator
   injects automatically, (b) a detector `kin check` runs, and (c) an acceptance test on the flagship.
2. **The agent cannot hear or feel taste, so the human gets cheap, fast judgement points** (audition
   packs, animatic sign-off, the studio) instead of an agent self-scoring.
3. **Strong model for taste, small model for mechanics.** Design-heavy and story work on a stronger
   model; haiku for mechanical ports. Two agents at a time at most (usage limit).
4. **Acceptance test = the flagship, remade.** It is rebuilt at the end against the new pipeline; the
   user's own review is the gate, with a written list of the complaints above as the rubric.

## 4. Workstreams

Sizes: S under a day of agent time, M a few days, L about a week or more. Order matters; see section 5.

### W0. Skills and briefs that actually reach the agents (S)

- **Port the motion-design skill** (MIT, credit LottieFiles; keep their LICENSE line) to
  `crates/kinema-taste/assets/skills/motion-direction.json`. Adapted, not copied: milliseconds to frames
  at 60 fps and film durations (beats of 0.4 to 0.6 s, not UI 200 ms); UI patterns (button press, modal)
  replaced by film patterns (title hit, object landing, transition, data reveal, logo resolve); archetypes
  kept (Playful, Premium, Corporate, Energetic) but each maps to a Kinema motion token set; the three
  pillars and three layers become checkable ("every beat names claim, proof and its three layers");
  1/3 rules mapped to detectors where measurable (stagger budget exists as STAGGER). Overlaps with
  `motion-principles` and `motion-moves` are merged, not duplicated.
- **`kin brief --for <beat-or-task>`**: emits a context pack (relevant skills' procedures and anti-patterns,
  corpus numbers, the project's tokens, banned list, the cue/story card) for an agent to read first.
  Every agent prompt starts with its output. This is the fix for "the skills never reached the agents".
- Rewrite the flagship brief without the italic-accent and roll prescriptions.
- Done when: `kin skills list` shows the port; a fresh agent brief contains the skills; `kin skills vet` passes.

### W1. A story layer: claim, proof, animatic (M)

- New document object `story`: ordered **beats**, each with `claim` (one sentence), `proof` (the visible
  evidence: a real artifact, a cause-and-effect, a number), `metaphor`, `duration`, `assets`, `sound` intent.
  The arc for a commercial is hook, problem, product in action, proof, call to action; a beat that cannot
  name a proof is a decoration and is flagged.
- `kin story add|show|check`, and `kin animatic` renders the beats as timed stills (or rough blocks) with
  the music grid, for sign-off. **Gate: no beat is built until the animatic is approved** (by the user in
  the studio, or in chat).
- Detector `STORY-PROOF` (every beat has proof; at least a set share of the runtime shows real product
  output, not abstract shapes); `STORY-DENSITY` (not all beats of one kind).
- For Kinema's own film the real product is the proof: real `kin` runs, real op JSON, the real timeline,
  real checks failing and being fixed, real renders appearing. The card beat worked for this reason.
- Done when: the flagship has a story file, an approved animatic, and `kin check` reports each beat's proof.

### W2. Type that does not look generated (S to M)

- **Text manifest from compose bakes** (closes G-07): `kin compose bake` writes the runs it drew (text,
  family, weight, slant, size, colour, box, start/end frames) next to the PNG sequence; `kin check` reads
  it. Then every type detector sees baked text.
- New detectors: `TYPE-MIXED-RUN` (one text block with more than one family, slant or colour by default);
  `TYPE-ROLE` (family used outside its role in `tokens`); `TYPE-ITALIC-EMPHASIS` (italic used for emphasis).
  Emphasis is by weight, size, position or motion. One family per role, from the tokens.
- Replace the three offending headlines (B1 "written.", B4 "decoration", B5 "keyframe") in the remake.
- Done when: the old B1 headline fails `kin check` and the new one passes.

### W3. 3D that feels designed (L)

1. **Camera rig primitive** in `@kinema/compose` (and the document camera verb): arc-length-parameterised
   spline path, critically damped look-at follower, no roll by default, speed and acceleration limits,
   a calm final hold. Detectors `CAMERA-SPEED`, `CAMERA-ACCEL` (discontinuity), `CAMERA-ROLL`.
2. **Render quality**: 180 degree shutter via sub-frame accumulation on the 3D layer (fixes G6 for 3D),
   a depth-of-field post pass, SSAO, environment lighting from an HDRI, tone mapping, flat-colour mode
   kept for the editorial look. Determinism stays (same frame, same bytes), asserted by test.
3. **Assets**: glTF/GLB loader with the `3d-asset-craft` checks (real scale, normals, texel density,
   licence and provenance in the doc). Two routes for hero assets: (a) curated CC0/CC-BY models through
   the new assets verb (W4a), (b) the planned Blender bridge, rendering on the P100 server or Kaggle,
   **not the laptop** (it crashes under sustained Cycles load). Procedural slabs stay for abstract fields
   only.
4. Rule: 3D only where depth carries meaning; the story layer must say what the depth proves.
- Done when: a 4 s fly-through passes the three camera detectors, has no visible roll or judder in a
  strip of every 4th frame, and the user prefers it to the current B4.

### W4. Sound that sounds produced (L)

- **4a. `kin assets` (P5, the part that is not built)**: search CC0 and CC-BY sources (Openverse API,
  Freesound with a user-supplied key, Pixabay/FreePD-type CC0 libraries), download into quarantine,
  decode-only, record licence, URL and creator in the document's credits; `kin credits` writes the file.
  Never an unverified licence ("probably fine" is banned by the asset skills).
- **4b. Sound-design engine** replacing the hand-written cue script: a cue sheet generated from picture
  events (a `kin events` verb that lists visual events with frame times, closing G26); sound **families**
  (a small consistent palette, not five whoosh families); layered hits (transient plus body plus tail);
  a shared reverb bus (synthesised impulse response); per-role EQ; sidechain ducking under hits; pan from
  on-screen position. Synthesis stays available for utility sounds, not as the default.
- **4c. Music**: edit follows music. Pick a track (user-supplied, licensed, or CC0), measure its beat grid
  and sections, and map beats to the grid so cuts and hits land on bars. The `beat-sync` skill already
  covers the frame maths. If no track is supplied the default is **no pretend-music**: a sparse designed
  bed or silence plus effects, rather than a sine pad.
- **4d. Audition pack**: because the agent cannot hear, the engine produces an A/B pack (2 to 3 options
  per decision: music, hit family) that the user listens to in the studio and picks; the choice is
  recorded in the document so it is not re-litigated.
- Measured guards that remain: -14 LUFS, true peak, mono compatibility, onset alignment to picture
  events (+/- 1 frame), SFX density per minute.
- Done when: the user listens to the remake and the sound no longer reads as synthetic; honestly, only
  the user can sign this.

### W5. The studio: an editor you steer by pointing (L)

**What it is.** A desktop-style editing app for a Kinema project. You scrub the film, select a layer or
drag a box on the frame, or mark a time range, then either edit a property directly or type what you want
and send it to the agent. It is a *client* of the engine: the document and its ops remain the only way
anything changes.

**Unslop direction (five lines, per the skill; to be confirmed with you).**
- Product: a timeline editor where you point at a frame and tell an agent what to change.
- Character: exact, quiet, tactile.
- World: an edit suite at night: graphite, one pool of light on the monitor.
- Moments: the preview monitor (the one bright element, real film frames) and the pin popover where you
  ask for a change.
- Signature: the **pin**, a small tab-shaped marker stamped with timecode that attaches to a point, box or
  range on the film and to the timeline; every request is a pin, resolved pins go quiet.
- Chrome: one graphite ramp, three text roles, one accent (Kinema cobalt `#2B50FF`), 4 px grid, real line
  icons from one set, sentence case, no italic for emphasis, no gradients or glows, tabular timecode.

**Capabilities by phase.**
- **S0 Viewer**: open a project, play a proxy MP4 with audio, scrub with frame-exact stills from
  `kin render --frame` (cached by hash), layer list, comp list, `kin check` findings as markers on the
  timeline, document history from `kin log`.
- **S1 Direct edit**: inspector for the selected layer (typed fields from `kin schema`), changes become
  ops through `kin apply` with the compare-and-set version; visible undo via the inverse ops the engine
  already returns; before/after frame compare.
- **S2 Highlight and ask**: select a layer, a box on the frame, or a range on the timeline; type "make this
  slower", "this headline looks AI, fix it". The studio writes a **request** (frame, time range, layer
  ids, box, a crop PNG, the note, the checks nearby) to the project. The agent resolves it by proposing
  ops (dry run); the studio shows the changed frames next to the originals; you accept or reject; accept
  applies with CAS. Rejected requests keep the reason.
- **S3 Timeline and review**: a real multi-track timeline, drag to retime and trim, snap to the beat grid
  and cues, waveform, audition packs (W4d), story/animatic boards (W1) as a mode, pin threads like a
  review tool, version compare.

**Architecture.**
- `packages/studio`: a Bun server on localhost plus a web UI. The server shells out to `kin` for every
  read and write (no second implementation of the engine), serves frames and the proxy, and serves the
  UI. **You launch it** (`kin studio` or a script); nothing auto-starts.
- New small engine surface so agents stay first-class: `kin requests list|show|claim|propose|resolve`,
  operating on `.kinema/requests/*.json`. A running Claude session handles requests by polling that verb
  (or you tell it "handle the requests"); an optional adapter can spawn `claude -p` per request, which
  spends your usage, so it is off by default.
- No live GPU preview in S0: proxy MP4 plus cached stills. A true live preview is a later, separate item.
- Done when (S2): you can circle a headline in the film, type a note, see two proposed fixes as frames,
  accept one, and the document history shows exactly one inverse-able op group.

### W6. Verification and the remake (M)

- Re-bake `flagship-v3` through the new pipeline: story file and animatic approved first; type fixed;
  camera rig; real sounds and a real music track; the studio used for review rounds.
- Acceptance rubric (your complaints, verbatim): 3D assets not bland, camera smooth; sound not
  AI-sounding; graphics tell the story; no mixed-style headlines; the card beat's quality everywhere.
- Quality gates: new detectors clean, `kin ref motion` with an edge-weighted metric (fixes G27),
  determinism tests, probe + stills + your sign-off.

## 5. Order and agents

1. **W0** (skills port, `kin brief`, new brief) and **W2** (text manifest and type detectors): cheap, remove
   the most obvious tells, unblock everything. Strong model for the skill text; haiku for the manifest plumbing.
2. **W1** (story layer, animatic): needed before any rebuild.
3. **W5 S0 and S1** can start in parallel with W1 (separate files, a second agent), since the studio
   is a client and only needs existing verbs plus `kin requests`.
4. **W4a** (`kin assets`) in parallel with W3 step 1 (camera rig): independent code.
5. **W3 steps 2 to 3**, **W4b to d**, **W5 S2 to S3**.
6. **W6** last.

Per-step discipline stays: one worktree per agent, at most two agents at a time, `cargo test`,
clippy and the release build re-run on main after every merge, commits end with the Codebuff footer,
nothing is pushed.

## 6. Decisions needed from you

1. **The studio breaks a line in `PLAN-ORIGINAL.md`** ("No human UI: every surface is a tool call, schema
   or checkable result"). My recommendation: keep the engine headless and agent-only and build the studio
   as a separate client app that only calls the same verbs, recorded as an amendment in `docs/PLAN.md`
   (never in PLAN-ORIGINAL). Is that acceptable?
2. **Music source.** Options: you supply a track or point me at a licensed library you already pay for;
   CC0/CC-BY from public libraries (free, limited, attribution tracking); a commissioned or generated
   track. Which? Without a real track the film will not sound like a commercial.
3. **Hero 3D assets.** Curated CC0 models plus Blender renders on the P100 server or Kaggle; or procedural
   only. Is using the server for Blender renders allowed (the aerospace and Ornith notes restrict
   P100 use in places)?
4. **Model for taste work.** A stronger model for W0, W1, W3 and the studio UI, haiku for plumbing. OK to
   spend that usage?
5. **Which skill.** I assumed the motion-design skill is the LottieFiles one you linked. If you meant
   another, say so.
6. **Scope of the next step.** Recommended: W0 plus W2, then W1; start the studio after.

## 7. What this plan does not claim

- The sound result is unverified until you listen; no number tells me whether music "fits a commercial".
- The camera, 3D and typography rules are sourced from opinion and practitioner guides, not controlled
  studies; they are starting points the engine can measure, not laws.
- Sizes are rough. The 3D render-quality work (SSAO, DOF, HDRI inside a headless browser) is the least
  certain item and may need a different renderer path.
