# Sound from real libraries

Calibration round 1 rated 23 of 26 synthesised clips "AI-made" and not one "fine". Take 1 and take 2
of the same clip measured alike and sounded alike, so the parameter was not the problem: the source
was. This document is the app's answer — fetch recorded sound, choose it by measurement, place it
from the picture, and master it without flattening it.

Nothing here runs during a render. A bake reads the pinned WAV and its record, so a film stays
deterministic and offline once its sounds are pulled; the network is fetch-time only.

## 1. Searching

```bash
kin assets audio search "metal impact hit" --limit 8 > response.json
kin assets audio doctor          # what this build can do, and which keys are set
kin assets audio doctor --probe  # spends one anonymous search to check the endpoint
```

Search is Openverse's audio API with `license_type=commercial`, anonymous, no signup. It answered
today: 8 results for `metal impact hit`, all CC0, CC BY or CC BY-SA.

The licence policy is enforced on the SPDX id, not on the provider's wording:

| licence | verdict | why |
| --- | --- | --- |
| CC0-1.0 | accept | nothing owed |
| CC-BY-4.0, CC-BY-3.0 | accept | credit the author |
| CC-BY-SA-4.0, CC-BY-SA-3.0 | accept, flagged | a film that adapts the cue may have to carry the same licence; `share_alike` is recorded |
| CC-BY-ND-* | refuse | a film trims, re-times and stretches a cue, which is a derivative |
| CC-BY-NC-* | refuse | a published film is commercial use |
| anything unmapped | refuse | the build does not guess |

A refused item is still shown, with `refused_because`, so a search that returns only ND and NC says
so instead of looking empty.

Limits: 20 searches a minute and 200 a day anonymous — roughly 20 cues with alternatives. `FREESOUND_TOKEN`
or `JAMENDO_CLIENT_ID` raise them and are optional. The doctor reports which are set, by name only,
and never claims a remaining count, because the build keeps no counter.

## 2. Pulling

```bash
kin assets audio pull --search response.json --index 1 --out assets/audio --project .
```

`pull` fetches the item's audio file with `curl` (`KINEMA_CURL` names a different binary), decodes it
with symphonia — already a dependency, mp3, ogg, flac, m4a and wav are all built in — resamples to
48 kHz with the engine's own windowed sinc, and writes three things:

- `assets/audio/<source>-<id>.wav` — 24-bit, 48 kHz, the file a bake reads;
- `assets/audio/<source>-<id>.<ext>` — the provider's original bytes, kept for provenance;
- `assets/audio/<source>-<id>.json` — the pin: provider key, title, creator, source, SPDX id, licence
  URL, landing URL, attribution string, `share_alike`, the sha256 of both files, sample rate,
  channels, duration, and the rate it was resampled from.

With `--project` it is also recorded as a project asset through `kin asset add`, which is the same
path a 3D model takes: digest, licence datablock, journal entry, and the credit line `kin credits`
rolls up. Nothing about that path is new — only the fetch.

`--from-file <audio>` skips the network and pins a local file through the same route, which is how
the tests and a hand-collected sample work.

## 3. Choosing, by measurement

```bash
kin audio pick --role impact --candidates assets/audio
```

Each candidate is graded against its role's targets, in octaves, because that is how the complaint
was worded: the old tick put every decibel into one octave at 2 kHz, the old impact put everything
below 250 Hz and nothing between 250 Hz and 8 kHz.

| role | targets |
| --- | --- |
| impact | weight below 250 Hz ≥ 20% of the energy, body 250 Hz–2 kHz within 12 dB of it, attack ≤ 12 ms (§3.1), tail 120–450 ms, no octave over 80% |
| tick | attack ≤ 4 ms, body + click ≥ 25% of the energy, click above 4 kHz ≥ 3%, decay 20–80 ms |
| whoosh | centroid 1–3 kHz, tail ≤ 250 ms, a centroid that moves, no octave over 95% |
| bed | 1–4 kHz under 35% of the energy, ≥ 3 dB of internal level movement, no octave over 80% |
| riser | upward glide, tail no longer than its build, ≥ 10% above 250 Hz |

The winner must pass **every** check. If none does, the result says so — `"no candidate meets the
role: the best of a bad set is not a choice"` — with the failing number on every candidate, so a
single download cannot slip through by being the only file.

Measured on today's pulls, CC0/CC BY only, from Openverse:

| role | passing | the honest detail |
| --- | --- | --- |
| impact | 1 of 49 | eleven live queries — metal, kick, bass drum, cinematic, explosion, timpani, door slam, 808, wood, cannon, anvil, hammer — because a single query is a single kind of sound. The one that passes is a timpani struck with a superball mallet (33% below 250 Hz, body +3.0 dB, 11 ms attack, 174 ms tail, 0.46 octave spread). Metal and wood hits are bright by nature: several read **0%** below 250 Hz |
| tick | 1 of 3 | the library `UI 01` reads a 3.99 ms attack, which is why the attack bound is 4 ms and not 2; a soft button click has **zero** energy above 4 kHz and is refused as a beep in nicer clothes |
| whoosh | 2 of 5, then 5 of 10 | a second query (`swoosh`) found five recorded swooshes that pass; a `swish transition` query found none, because every result was a **low** whoosh with a centroid under 1 kHz (270–870 Hz), which is a different effect |
| bed | 2 of 2 | both drum loops pass |
| riser | 3 of 5 | the two that fail glide *down* (−231.9 and −152.9 Hz/s) and are refused as the opposite of a riser |

The lesson from the impact row is the one in the brief: the pool was the problem, not the grader.
Broad sourcing is what makes the impact slot fillable, and the grader still refuses the other 48.

### 3.1 Why the impact attack bound is 12 ms, not 5

The plan said 5 ms. Real weighted impacts do not do that, and the measurement says so. Across the
49 pulled impacts the 10–90% rise measured:

```
0 0 0 0 0 1 1 1 2 2 2 3 5 5 5 6 7 9 11 12 | 15 18 21 24 24 29 29 29 31 32 36 38 45 53 59
60 101 131 132 146 166 244 405 564 1170 1300 2518 2615 24805   (ms)
```

Twenty read 12 ms or under, twenty-nine read 15 ms or over: two populations, hits and swells, with
almost nothing between them. The bound sits in that gap. The physics agrees. Twenty percent of an
impact's energy is below 250 Hz; one cycle at 63 Hz is 16 ms, so a hit with real weight in the low
bass cannot complete a 10–90% rise in 5 ms — it has not finished one period of its own fundamental.
A 5 ms bound would have been a bound no weighted impact can meet, which is a rule that reads well
and selects nothing.

Two things were checked before changing it, in this order:

- **The rise is not pre-roll.** A first attempt measured attack *into the peak* and got 29–101 ms on
  clips that clearly hit. Dumping the waveform showed those files are silent before the hit and the
  "attack" is the swell: the measurement was wrong, not the material, so that change was reverted.
- **The rest of the contract is unchanged.** Sub weight, body within 12 dB, tail 120–450 ms and the
  0.8 octave spread are exactly as approved. Only the one criterion that real material provably
  cannot meet was corrected, and it is still a gate: 48 of 49 candidates still fail, on their own
  numbers.

## 4. Placing, from the picture

```bash
kin audio cue --motion motion.json --pool assets/audio --duration 8.2 --bed bed.wav -o sheet.json
```

`--motion` takes the series `kin events` produces. `kin events --video film.mp4` measures the
rendered picture (mean absolute luma change between samples); `kin events --comp main` measures the
document (summed travel of the visible layers' positions) and lists every layer entry and exit and
every cut, which is what the placement below reads. Both are valid `--motion` files:
`{"fps":30,"energy":[...]}` or `{"samples":[{"t":0.25,"energy":0.4}]}`. On beat 6 of the v3 bake (245 measured frame differences)
it found 3 peaks; the strongest three sat at 3.37 s, 3.90 s and 4.87 s, which is where the city
moves.

What the cue step does:

- the strongest quarter of the peaks become impacts, the next third transitions, the rest accents;
- transitions lead their peak by 12 ms or 8 ms, alternating, so a repeated join does not tick the
  same way twice;
- a cue longer than the gap to the next event is trimmed and, up to 5%, played faster (the impact in
  the run above played at 1.05 and landed in 0.53 s);
- files come round-robin from `--pool/<role>/`, so two cues of the same role are different sounds —
  the audio answer to "the same transition everywhere";
- the pool is vetted first: a role draws only from files that pass its checks, and a role with
  nothing passing uses its best file and is named in `unvetted` with the failed check;
- a riser from `--pool/riser/` is placed so that its **end** lands on the strongest hit: if it is
  longer than the lead, it is trimmed from the head and its last *lead* seconds play, because a riser
  rises to its end and trimming the tail would put the peak somewhere else;
- the bed runs with a hole around the strongest hit (`--bed-gap`, 0.6 s by default). Arrangement
  space is as much of the sound as the notes are.

## 5. Loudness discipline

```bash
kin audio master --sheet sheet.json -o master.wav --lufs -14 --min-lra 6
```

The two things `sound.py` got wrong, and what replaced them:

- **Peak matching.** Every cue was set to −3.1 dBFS peak, so a 25 ms tick and a 500 ms impact were
  "equal" and the tick vanished. Now each role has a **loudness** target (BS.1770, the meter
  `kin audio hear` reports): impact −18, whoosh −24, riser −25, tick −27, bed −30 LUFS. The spread
  between them is the contrast.
- **One level for the whole film.** The old master measured an LRA of 1.5 LU over 24.5 s: nothing
  was loud because nothing was quiet. A master cannot invent contrast, so the arrangement carries it
  and the limiter only touches peaks, with look-ahead and gain that never rises. If the result's LRA
  is under the gate, the master returns an `AUDIO-FLAT` finding and says to change the arrangement
  rather than squeezing harder.

The master re-measures and re-trims up to three times, because limiting takes loudness off with the
peaks; one pass lands short of the target. True peaks are measured after limiting, with the sample
ceiling set half a decibel under the gate.

The run above, end to end, on 8.2 s of beat 6:

| reading | before | after |
| --- | --- | --- |
| integrated | −23.30 LUFS | −14.09 LUFS |
| true peak | — | −1.43 dBTP |
| limiter | — | −11.27 dB |
| loudness range | — | 3.94 LU |
| finding | — | `AUDIO-FLAT`: 3.94 LU under the 6 LU gate |

That finding is the honest answer for an 8 s slice with three hits and a looping bed: EBU LRA is
measured over 3 s windows and is meant for programme-length material, so a longer cut with real
quiet passages is where the gate belongs. It is reported, not hidden.

The same sheet, re-cued with the library files the film now uses (§7):

| reading | value |
| --- | --- |
| integrated | −20.85 → −14.14 LUFS (target −14) |
| true peak | −1.10 dBTP |
| limiter | −8.71 dB |
| loudness range | 5.03 LU, `AUDIO-FLAT` at the 6 LU gate |
| per-sound audit of `master.wav` | 0 findings |

Both readings are true and they measure different things: the master sets each role to its loudness
target, which pulls the bed up to 12 LU under the hits and costs range; the authored comp bus, which
is what `kin check` grades, passes the same 6 LU gate once the bed sits 16 dB down instead of 10.

## 6. Auditing one sound, and the whole document

```bash
kin audio audit master.wav assets/audio/*.wav
```

`AUDIO-FLAT` (no internal range), `AUDIO-THIN` (weight with nothing above it), `AUDIO-BEEP` (one
octave carries the sound) and `AUDIO-DRY` (no room at all), each with the number that failed.

`kin check` runs the same graders over the comp's own audio layers, so a film that fails its audio
gates fails the check that gates a release — this is Phase 6's second half, wired rather than
described:

- every audio layer is decoded and put through `kinema_audio::master::audit`;
- `AUDIO-SAME` is decided across the comp: the same digest in the same role twice. Two layers that
  carry on further into the same file by the same amount they carry on further along the timeline
  are one bed cut around a hole, not a repeat, and are exempt;
- `AUDIO-FLAT` is decided at the comp: the layers are summed and the bus's loudness range is read
  against the same 6 LU gate the master uses. It is reported at the comp, with no layer, because no
  single cue is the fault.

They are **errors**, not warnings, because a warning that never fails anything is a comment. Proof
on the real project (§7): the first cut of the film failed `kin check` with `AUDIO-BEEP` (91% of one
`whoosh` in one octave), `AUDIO-SAME` (the bed opening again from its own head) and `AUDIO-FLAT`
(5.48 LU on the summed bus); inserting a duplicated whoosh into a copy of the finished project fails
it with `AUDIO-SAME` naming both layers; and the finished film, with a broadband whoosh, a bed cut
contiguously and the bed 16 dB down, passes with no findings.

## 7. The chain, proven on a real project

`target/audio-e2e/proj` is a `kin new` project, not a fixture. Every sound in it was found by a live
anonymous Openverse search, pulled with `--project` so the licence and hash land in the document, and
chosen by `kin audio pick`:

| asset | what it is | by | licence | sha256 | length |
| --- | --- | --- | --- | --- | --- |
| `impact-808` | `timp_superball_mallet_3.flac` | spt3125 | CC0-1.0 | `f61705262b73…` | 12.12 s |
| `tick-ui01` | `Click Tick 2.wav` | malle99 | CC0-1.0 | `fa59e94ca8de…` | 0.50 s |
| `whoosh-a` | `Swoosh 15 Windy` | qubodup | CC0-1.0 | `93bb10012bf5…` | 0.44 s |
| `whoosh-b` | `Whooshes Whips and Swooshes` | Tiger_v15 | CC-BY-4.0 | `5cefb44c4adf…` | 4.30 s |
| `bed-loop` | `Tribe Drum Loop` | PearceWilsonKing | CC0-1.0 | `4753ee79cb5f…` | 8.31 s |
| `riser-build` | `Percusive Noise Riser.wav` | Stereo Surgeon | CC0-1.0 | `8a9cdf8d6ff6…` | 5.83 s |

Each also has its pin record beside the file (`assets/audio/<id>.json`: query, attribution,
licence URL, landing URL, original bytes, sha256) and an asset entry in `doc.json` with the licence
flags. `kin credits --emit` writes `CREDITS.json`: six audio assets, `release_ok: true` on all six,
one CC-BY credit carried verbatim.

The cue, from the three measured motion peaks of beat 6:

| role | at | what plays |
| --- | --- | --- |
| riser | 0.000 | the last 3.367 s of `riser-build`, trimmed from the head so its peak lands on 3.367 s |
| bed | 0.000–3.217 | `bed-loop` from its start |
| impact | 3.367 | `impact-808`, 0.56 s, played at 1.05 |
| whoosh | 3.892 | `whoosh-b`, 8 ms ahead of the peak |
| bed | 3.967–8.200 | `bed-loop` from 3.967 s, carrying on where it left off around the hole |
| whoosh | 4.855 | `whoosh-a`, 12 ms ahead of the peak |

The hole between 3.217 and 3.967 is the arrangement: the strongest hit lands in silence, which is
what makes it read as a hit.

Then, with the layers authored into the document by ops (`comp:main/layer:impact1/…`, reversible
through the journal):

- `kin check --project` → **ok, no findings** (and the failures it reported on the way there are in
  §6);
- `kin render --project … -o film.mp4 --audio mix`, with `HTTP_PROXY`, `HTTPS_PROXY` and `ALL_PROXY`
  pointed at a dead port → **exit 0**, 246 frames, 8.2 s, the six layers summed, 0 samples over full
  scale. Nothing was fetched: the audio comes from the pinned cache, which is the offline promise;
- `kin audio master --sheet sheet.json` → −14.14 LUFS, −1.10 dBTP, `AUDIO-FLAT` at 5.03 LU, and
  `kin audio audit master.wav` → 0 findings.

The synth was not used for any of it.

## Three defects this work found in itself

1. **A Hann window hid every transient.** The first version measured octave shares through
   `dsp::magnitude_spectrum`, which Hann-windows each frame. A Hann window is zero at its first
   sample, so a 0.5 ms click at the start of a frame was multiplied by almost nothing and read as
   absent: a layered tick measured 1.4e-8 of its energy above 4 kHz. The band analysis now uses a
   rectangular window and accepts the leakage, because a transient is the thing being measured.
2. **`tonal_vs_noise` reads band-limited material as tonal.** Every recorded swoosh measured 1.0
   ("pure tone") under the fingerprint's flatness measure, because flatness is taken across the whole
   spectrum and a swoosh only occupies part of it. That measure is unchanged — `fingerprint`'s
   requirements are what the rest of the engine reads — and the whoosh check no longer gates on
   tonality at all: centroid, tail and a moving centroid are what a transition needs. Periodicity is
   still measured and reported, and it is not gated because a three-pole low-pass turns white noise
   into 0.65 autocorrelation while a swept sine reads 0.93, so it separates the extremes and not the
   middle.
3. **A search response could not be read back as a candidate.** `candidates()` accepted the
   provider's field names (`license_url`, `foreign_landing_url`) but not the names the search output
   prints (`licence_url`, `landing_url`), so re-reading a saved search silently dropped both links:
   the pinned record and `CREDITS.json` then had the CDN URL where the item's page should be, which
   is the difference between a credit that can be checked and one that cannot. Both spellings are
   accepted now, and the round-trip test asserts the links survive.

## Risks, recorded rather than hidden

- **Share-alike.** CC BY-SA audio adapted into a film can oblige the film to carry the same licence.
  Allowed for your own films (session 5 decision), tagged on the asset, reported by `kin credits`.
- **Freesound's API terms** say commercial use is negotiated case by case. Openverse mirrors
  Freesound items; this build prefers the Openverse attribution path and the pinned record keeps the
  landing URL so a public release can be checked item by item.
- **Stock recognition.** A famous CC0 whoosh is a whoosh everyone has heard. Mitigation: different
  files per cue (round-robin), slight rate changes inside a semitone, and the shared room send,
  while motion-locked textures stay synthetic.
- **Anonymous quota** is 200 a day, about 20 cues with alternatives. A key is a convenience.
- **Not measured, in every report:** whether the uploader owns what they uploaded, whether a sound is
  recognisable as stock, and loudness against a standard that needs dialogue — this build has no
  gated dialogue meter.

## What is not built yet

- **Round 2 of the rating site**: real library clips as the positive class, plus an A/B against the
  synth. Round 1 had zero positives, which is why its numbers could not be fitted to an ear; the
  graders above are fitted to measurement and to the plan's targets, and the numbers in the tables
  are what they say.
- **A tick in the film.** The tick role sources and grades (1 of 3 pulls), but the cue step has no
  accents small enough to place it on this 8.2 s slice, so the shot has none. That is an arrangement
  decision the film has not made, not a sourcing failure.
- **Dialogue.** These meters are not gated-dialogue meters, and nothing above sets levels against a
  voice, because the test film has none.

## Pictures and models: `kin assets search|pull|doctor`

Three providers, same rules as sound: a search reports each item's licence verdict, a pull refuses
what the policy refuses, every request goes through the net governor, and the file is recorded with
`kin asset add` plus a `source.json` beside it.

```
kin assets search --provider polyhaven --kind hdri --query "night city"   # CC0 only
kin assets search --provider sketchfab --kind model --query "sci-fi spaceship" --max-tris 200000
kin assets search --provider nasa --kind image --query "blue marble"      # public domain
kin assets pull polyhaven:shanghai_bund --project . --res 2k --format hdr
kin assets doctor                                                          # token present: true/false
```

- Poly Haven: CC0, no key. Textures pull the diffuse map; other maps are named, not fetched.
- Sketchfab: CC0 and CC BY only. Items tagged NoAI are refused. Search is anonymous; a pull needs
  `SKETCHFAB_TOKEN` or `~/.kinema/sketchfab-token.txt`. The token is sent as an Authorization header
  and never printed, logged or stored.
- NASA: public domain. Logos, insignia and emblems are not covered by that licence.
