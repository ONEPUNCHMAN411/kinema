# Handoff: "The Other 1%" (CTFKit explainer), 2026-11-20

**Delivered:** `Downloads\the-other-1pct.mp4` (1080p30) and `Downloads\the-other-1pct-phone.mp4` (720p, 6 Mbps cap).
Nothing has been watched in motion or heard by a person yet. No commit, nothing pushed.

## What was built

A 22:02 narrated explainer about CTFKit, in ten Parts. Each Part opens with a 6 s shot in a dark stone-and-gold
3D vault (6.5 s for Part 10), ending in a plane lock into an on-screen rebuild of CTFKit's real window. The narration
is verbatim (Kokoro bm_george, speed 0.95). It ran 16:18, shorter than the brief's estimate; the owner then dropped
the 30-minute target, so the extra time is real demo beats with no padding.

- **The window:** CTFKit's real `index.html` structure, `app.js` behaviour (Guide map, Case log, Send to…, folder mode,
  drop-to-open, flag wallet) and `style.css` verbatim. Inter and JetBrains Mono stand in for Segoe UI and Cascadia Mono.
  It is laid out at 1600×900 and scaled ×1.2. Interactions are a pure function of the frame (`engine.ts`), anchored to
  narration words (`parts.ts`).
- **Every console output on screen is real:** 64 runs of `ctfkit-cli.exe` on small sample files in `C:\ctf\`
  (`tools/make_demos.py` reproduces them into `data/demos.json`). Tool text comes from `ctfkit-cli show`; guided playbooks come
  from `src/tools/guided.rs`. The bitplane and spectrogram images shown are the files CTFKit itself wrote.
  The web and OSINT runs that needed a live target were captured by the demo agent and are used unedited.
- **The vault** (`vault.tsx`): primitives, one fixed warm key, a dim CC0 HDRI for reflections, droneRig flights,
  `lockpanel.ts` from v7. CineCanvas samples = 8.
- **Sound** (`mix.py`): narration sets the level. The bed is 6 LU under the voice and ducks 6 dB under speech;
  recorded clicks and keystrokes play on UI actions; one whoosh per opener ends on its lock; one swell plays in Part 10.
  Mastered with `kin audio master`.

## Measurements

| what | value |
| --- | --- |
| final file (decoded back) | 1920×1080, 30 fps, 39,674 frames, 1322.69 s, H.264 CRF 18 (~2.6 Mbps), AAC 192k |
| audio | −16.0 LUFS integrated, −1.45 dBTP, LRA 6.1 LU, decoded peak −1.44 dBFS, no clipping |
| bed vs voice | −6.0 LU unducked, −12.1 LU while speech runs |
| plane locks (last vault frame vs first UI frame) | Parts 1–9: mean 0.996/255 (p99 31: text-edge filtering on the panel); Part 10 → close: 0.71/255 |
| drone audit (`dronecheck.ts`) | peak speed/distance-to-wall 53–85 °/s (above the 60 °/s guide; conservative, since it scores the head-on approach); bank ≤ 1°; speed 0 on every lock |
| render | UI ~11 fps per kc process, 12 processes in parallel (37k frames in ~5–10 min); vault 3 processes |
| kin check (main = the film + the mix) | 0 errors, 4 warnings, all SKILL-SIGNOFF (rubric items a person must sign: agent-tells, sound-design loudness/true-peak, motion-direction, asset-legal) |
| contact sheets | `target/other-1pct/stills/sheet-*.png` (per Part), `sheet-vault.png`, `final-sheet.png` (20 frames from the decoded film) |

## Narration claims CTFKit could not show (narration unchanged)

- **crypto.vigenere.crack** gives the wrong key (length 15/20, garbage) on 260- and 613-char LEMON ciphertext. On screen it is filled, not run.
- **crypto.rsa.wiener** panics (BigUint underflow, `src/tools/crypto.rs:859-861`). On screen it is opened only.
- **osint.dns** returns HTTP 400 for every record (malformed DoH request). On screen it is filled, not run.
- **web.login.bruteforce** reported a false positive on a 501 in the live test. On screen the form is filled, not run.
- **pw.hashcat.command / pw.john.command** label a bcrypt hash as MD5 (`-m 0`, `raw-md5`). The film shows them on an MD5 hash.
- **rev.protections** on a PE prints ASLR/DEP/CFG. Canaries, RELRO and PIE (ELF) were not shown: there was no ELF sample. There was no UPX sample either; the packer demo detects Rust on a small crackme built for the film (`C:\ctf\vault.exe`).
- **for.strings**: double-byte (UTF-16) strings were not demonstrated.
- **osint.username** lists every platform (hit / none / ?), not only the hits.
- **web.cookie.decode** needs the bare value; its help says it splits a header.
- **Drop-to-open** opens File type identification only when no tool is open (`app.js`). Part 1 cuts to a fresh window for it.
- **The Part 6 decompiler view** is an illustration written for the film, labelled as such on screen.

## Licences (recorded with `kin asset add`; `kin credits` → `target/other-1pct/credits/`)

| asset | author | licence |
| --- | --- | --- |
| "Vestigium" (bed) | Vrymaa | CC0 |
| "Movie Short Swell" | jordivburgel | CC0 |
| tick | Jummit | CC0 |
| typing | mccreery | CC0 |
| whoosh | qubodup | CC0 |
| studio_small_09 HDRI | Poly Haven | CC0 |
| Inter | Rasmus Andersson | OFL 1.1 |
| JetBrains Mono | JetBrains | OFL 1.1 |

The narration is synthetic (Kokoro-82M, Apache-2.0); this is disclosed on the end slate. There are no CC-BY assets.

## Where things are

- **Source:** `packages/compose/examples/other-1pct/`
  - picture: `film.tsx`, `ui.tsx`, `ctfkit_css.ts`, `engine.ts`, `parts.ts`, `timeline.ts`, `overlays.tsx`, `vault.tsx`, `lockpanel.ts`
  - sound and checks: `mix.py`, `cues.ts`, `dronecheck.ts`
  - tools: `tools/make_demos.py`, `tools/render_queue.py`, `tools/sheets.sh`, `tools/assemble.py`
- **Data:** `data/demos.json`, `data/tools.json`, `data/sentences.json`
- **Outputs:** `target/other-1pct/`: frames, audio, logs, the kin project (`film/`), `check.json`
- **Rebuild:**
  1. `python -I tools/make_demos.py` (from `other-1pct/`)
  2. `bun bin/kc.ts still … ui-pNN --frame 0` into `assets/ui0`
  3. `render_queue.py` (UI and vault)
  4. `bun cues.ts > timeline.json`, then `mix.py` and `kin audio master`
  5. `assemble.py full`, then `assemble.py phone`

## Bugs found and fixed during the run

- Scroll positions carried over from the renderer's pre-pass into the first frame of each chunk. Every scroller is now set on every frame.
- Part 7's drawers stood inside the lock frustum. They were moved out.
- Part 10's close faded in from alpha 0 on frame 0, which flashed the app window. It is now on from frame 0.

## Not checked

- Nobody has watched or listened to the film.
- The four SKILL-SIGNOFF rubric items are unsigned (they need a person).
- `kin check`'s motion detectors see the finished film as one video layer, so they did not inspect the compose comps' internal easing.
- The licence URL for `o1-film` is a placeholder.
