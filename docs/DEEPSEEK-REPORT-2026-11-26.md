# DeepSeek plumbing report — 2026-11-26

Branch `track/deepseek-plumbing`, created from `track/flagship-v8` at `1854ec0`.
Ten commits implement the eleven approved tasks; T1 and T2 share one commit because both live in
`crates/kinema-cli/src/qc.rs` and share its dispatch. Nothing was pushed or merged.

## Verification

Final run on the committed tree, after the last repair:

- `cargo test --release --workspace --no-fail-fast --target-dir target/ds-build` — exit 0, 976 tests
  passed across 47 test binaries, 0 failed.
- `cargo clippy --release --workspace --target-dir target/ds-build -- -D warnings` — exit 0.
- `cd packages/compose && bunx tsc --noEmit -p .` — exit 0.
- `cd packages/compose && bun test` — 257 pass, 0 fail, 19,050 expectations across 30 files.

The earlier combined log `target/ds-checks-all.log` records one clippy failure from before the last
two lint repairs; the final run above is the one that counts. `target/ds-final.log` holds the full
final output.

## Tasks and commits

| Task | Commit | What landed | Tests |
| --- | --- | --- | --- |
| T1 + T2 | `6db94db` | `kin qc flash` and `kin qc frames` in the new `qc.rs`; 64x36 linear-luma grid, 3-flash windows, black/frozen/gap/loudness/true-peak/mono/duration findings, timecodes; public `true_peak_dbtp` in kinema-audio | 8 `qc::tests` passed, including one per code and the clean -14 LUFS sequence |
| T3 | `132aa78` | `SAFE-AREA` in `checks/safe.rs`, wired beside `text_defects`; title-safe 90 percent enforced, action-safe 93 percent reported as context; `SAFE-AREA` added to `kinema_taste::DETECTORS` | 3 safe tests: inside, crossing, exactly on the margin |
| T4 | `80d2d3b` | `kin look-cvd`, six extracted colours, Machado 2009 protan/deutan matrices in linear RGB, CIE76 pairs, `CVD-CONTRAST` | 3 tests: red/green warns, blue/yellow does not, an image reaches the same answer |
| T5 | `88a90e8` | `kin look-match`: luma mean and p5/p95, Lab chroma and a/b, grain, Laplacian sharpness; thresholds marked to calibrate | 3 tests: self, brightened, noisy |
| T6 | `2ffa44a` | `kin look-banding`: smooth dark pixels, horizontal/vertical 12 px runs, one-code steps, 20 percent gate | 2 tests: gradient warns, dithered gradient does not |
| T7 | `fa76d14` | `containers.rs` take selection and variation; shared bus renderer with dialogue/music/effects/ambience stems; accent flag, accent curve and `SFX-NO-CONTRAST`; `shape::sub_layer` | 4 container tests, 1 sub-layer test, 2 master tests (stems sum, accent curve); full kinema-audio suite 130 passed |
| T8 | `dc34499` | `kin audio fit-music` with BPM/downbeat/bar grid, middle-bar remove/repeat, 50 ms equal-power joins, bar-line ending, tail mode, WAV plus edit list | 2 tests: 8 bars to 5 keeps every click within 1 ms of the 0.5 s grid; tail adds the decay |
| T9 | `3fcc2be` | `kin render queue`: 24-frame chunks, workers, priority, sha256 resume, three attempts, per-chunk and merged manifests, progress file | 4 tests: sha256 vectors, resume skips, three attempts, priority order |
| T10 | `e7166b7` | `kin package`: doc, assets, compose entries, versions, blake3 and bytes, licences, credits.json, `package-unlicensed` gate | 3 tests: two licensed assets with matching hashes, missing licence refused, non-commercial refused |
| T11 | `9c7a4e7` | `kin ext export` to folder or stored-entry ZIP and `kin ext import` as a candidate; registry entry, GPL scan | 9 ext tests, including export/import round trip, GPL refusal, ZIP headers and CRC32 vector |

## What was not verified

- **T1 red flash.** Deliberately not implemented: the code says the official W3C red-flash
  threshold must be read first. The general flash detector is tested on synthetic PNGs only, not
  on a real rendered sequence.
- **T2 frozen frames.** Detection is byte-identical RGBA, as specified; a real encoder's noise may
  make two visually frozen frames differ. Only synthetic frames were tested.
- **T3 action-safe.** The 93 percent box is reported as context; only the 90 percent title-safe box
  is enforced.
- **T5 and T6 thresholds.** The numbers are first-pass and the output says "to calibrate". Both were
  tested on synthetic images, not on graded footage.
- **T7 stems.** The cue sheet has no dialogue role, so `dialogue.wav` is silence; the report says so.
  The stems-sum test used zero room send, so the split of the room return into the effects stem was
  not exercised by that test, though the effects bus is built from dry effects plus return.
- **T7 sub layer.** The 2-pole filter's phase at 50 Hz gives about +5.2 dB rather than exactly +6 dB
  for a 6 dB setting; the high band stays within 0.5 dB. This is stated in the test.
- **T8 real music.** Only a synthetic 120 BPM click track was fitted. No recorded cue was available
  in the repository, so join quality on real decays is unheard.
- **T9 production runner.** The queue was tested with an injected fake runner. `KcRunner` was not run
  end to end, because that needs Bun, Chrome and a real composition render. `tier` is recorded only;
  local `kc` renders raster.
- **T10 Chrome version.** The newest compose bake manifest is read for `chrome.version`, but the test
  project has no compose asset, so that path returned null in tests. Bun may also be null when Bun is
  not on PATH.
- **T11 ZIP.** The archive's local headers, central directory, EOCD and CRC32 are tested, but it was
  not opened by an external unzip tool. Import accepts a folder, not a ZIP.
- **No video production and no new dependencies.** No render or video was produced; the only files
  touched are the task files and this report.

## Repository state

The three pre-existing untracked paths were left alone and are not in any commit:
`.kinema/`, `docs/HANDOFF-2026-11-20-other-1pct.md`, `packages/compose/examples/other-1pct/`.

## Claude's review (2026-11-26)

Re-ran everything on the branch: 976 Rust tests, clippy, tsc and 257 bun tests all passed, as reported.
File ownership and the no-new-dependencies rule were respected. The mixer refactor (T7) renders
`target/audio-join-test/sheet.json` byte-identical to the pre-branch binary.

End-to-end runs on real material (not only the unit tests) found four bugs, fixed in one commit on
this branch with new tests (982 Rust tests pass after the fix):

1. **T1 flash count doubled.** Every opposing transition was counted as a flash; WCAG counts a pair.
   Sequences at about 2 flashes a second failed. Now opposing transitions are counted per one-second
   window in whole frames and halved; failing windows are merged into spans.
2. **T8 +3 dB at untouched bar lines.** Every bar line was crossfaded, including bars that were
   neighbours in the source, so the same audio summed with itself. Only real edits are crossfaded now.
3. **T9 hero shots queued last.** A shot with no priority defaulted to 0 and ran before priority 1.
   Unmarked shots now run after all prioritised ones; the unset tier defaults to `raster`.
4. **T10 no real project could be packaged.** Absolute and outside-project asset paths were refused
   (every real project uses them) and only the compose entry file was copied, not the modules it
   imports. Such assets now go to `external/<id>/`, the entry folder's sources to `compose/<id>/`, and
   the packaged doc.json is rewritten (recorded in `rewritten_paths`). `kin package` on
   `target/film-v7/film` now gives 45 files, 27 paths rewritten.

Also: QC-DURATION now measures the frame timeline (last frame number + 1), not the count of frames
present. Left as is: `true_peak_dbtp` in hear.rs duplicates `mix::track_true_peak_dbtp`; SAFE-AREA is
an error, so titles that fly in from off frame will fail `kin check` (consider an exemption for motion).
