# Reference, measured: "Introducing Google Vids"

`https://www.youtube.com/watch?v=4SCjXcBeW1E` · Google Workspace · 86.72 s · 1920×1080 · 29.97 fps

Pulled 2026-11-16 with yt-dlp (video-only AV1, no audio), for measurement only. The file, its frames
and this analysis are inputs, never assets: nothing from it may enter a render. It lives at
`target/ref-google-vids/4SCjXcBeW1E.mp4` and is not in the repository.

## Why this document exists

"The transitions are so smooth you cannot tell" is a real, measurable property, and the first guess
about how it works was wrong. The guess was: outgoing and incoming moves have the same speed and
direction, and the cut hides inside that match. Measured, that is not what this film does.

## What was measured, and how

Two independent passes:

1. `kin ref probe target/ref-google-vids/4SCjXcBeW1E.mp4 --out target/ref-google-vids/kin` —
   the repository's own reference analyser: 346 frame samples, 45 segments, 12 cuts, 10 fades,
   18 graphic inserts, 2 camera-motion passages, 2 static passages, two contact sheets.
2. `target/ref-google-vids/analyze.py` — every frame decoded (2,599 of them), a 480×270 grey
   difference between consecutive frames, cut detection on a local-median test, Farneback optical
   flow on both sides of every cut, and 17-frame strips at 3-frame steps around each cut. Outputs
   `target/ref-google-vids/analysis/summary.json`, `cut-01…45.png`, `motion-01…04.png`.

## The numbers

| measurement | value |
|---|---|
| cuts detected | **45** in 86.72 s → one every **1.93 s** |
| mean frame-to-frame difference | **4.78 / 255** — the picture is never still |
| static passages (no motion > 0.67 s) | **0** |
| frame difference *at* the cut | min 8.0, **median 26.5**, max 226 |
| luminance change across the cut | **median 12.6**; 23 of 45 cuts move less than 15 levels |
| motion just before the cut (3 frames) | median flow magnitude **3.63** |
| motion just after the cut (3 frames) | median flow magnitude **14.56** → the incoming shot is already moving **~4× faster** |
| direction agreement across the cut | only **28 %** of cuts are within 30° of the outgoing direction |
| luminance range | median 231, max 252, one deliberate dark act 65–72 s |

So the cut is not a velocity *match*. It is a cut **into an accelerating shot**, on a bright frame,
with an object carried across. The eye is given a thing to follow and a direction of travel, not an
identical speed.

## The six mechanics, in the order the film uses them

1. **Typographic match cut.** A phrase is full-bleed in shot A and is a small UI chip in shot B, at
   the same screen position, in the same family, on the same gradient. Example: "sales training
   video" at 9.78 s (`cut-01.png`).
2. **Container morph.** A pill or rounded panel stays exactly where it is while its contents change:
   `Play` becomes `AI powered` inside the same pill at 78.6 s, and the glow rings scale outward around
   it (`cut-42.png`). No cut at all in that passage — the shape is the edit.
3. **Carry-over scroll.** Rows of objects (gradient voice pills) scroll vertically; the next screen
   arrives with the same pill language in the same column positions at 41.2 s (`cut-19.png`).
4. **Text swap inside a live field.** A caret types a line, the line is cut away mid-word, and the
   next shot is the same field with the next line already typing at 18.0 s and 35.1 s
   (`cut-03.png`, `cut-15.png`).
5. **One act break through black.** At 65.2 s a light scene with an aperture icon fades down, and the
   dark act opens on a big red record button that scales up from the same centre (`cut-33.png`).
   This is the film's only fade, and it is an act change, not a transition between two shots of the
   same idea.
6. **Speed-blur type wipe.** At 78.6–86 s the word "power" enters in blue with motion blur, at a
   velocity high enough that the blur does the joining (`cut-42.png`, last cells).

## What this means for our film

- A cut may be 2 s apart. The reference cuts every 1.93 s and never feels rushed, because each shot
  holds **one** proposition and the camera is already moving when the shot begins.
- Therefore "too fast" is not a cut-rate problem. It is a **density** problem: our 3.5 s opening
  carries a command typing, four JSON lines, a plate, a timecode, a bar growing and a caret blink in
  one static frame. The fix is one idea per shot, not fewer cuts.
- Every cut needs a carry-over object: a phrase, a pill, a caret, an aperture, a colour field, at the
  same screen position on both sides, changing scale or medium rather than appearing fresh.
- Keep the frame bright across the join: a cut that also changes exposure flashes, and a flash is the
  loudest possible tell.
- Cut *into* motion: the incoming shot should already be moving faster than the outgoing one, so the
  cut reads as an acceleration rather than a stop-and-start.
- Let the same easing family run through the joins. The reference's smoothness is mostly continuity of
  *speed family*, not of exact velocity.

## Reproduce it

```
target/venv/Scripts/python -m yt_dlp --no-playlist -f "bv*[ext=mp4][height<=1080]" \
  -o "target/ref-google-vids/%(id)s.%(ext)s" "https://www.youtube.com/watch?v=4SCjXcBeW1E"
kin ref probe target/ref-google-vids/4SCjXcBeW1E.mp4 --out target/ref-google-vids/kin
target/venv/Scripts/python target/ref-google-vids/analyze.py
```

`analyze.py` writes `analysis/summary.json` (every cut with its flow before and after, its luminance
either side and the 17-frame strip's frames) plus the strips at 3-frame steps around each cut and
around the four busiest moving passages.
