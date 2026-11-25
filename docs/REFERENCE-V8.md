# Reference, measured: the owner's two v8 references (2026-11-24)

Both videos were downloaded with the owner's permission for measurement only. They are kept in
`target/ref-v8/` and the owner's stills are in `docs/ref-v8/`; both folders are git-ignored. No
frames from them are committed.

| | "Virtual City Animation" (Real Image Production) | "Independence Day: Resurgence" clip (JoBlo) |
| --- | --- | --- |
| URL | https://youtu.be/vu4TUHOP4fA | https://youtu.be/ncBJAXfIsrE |
| length, rate | 41.5 s, 25 fps, 1920x844 | 297.8 s, 25 fps, 1920x1080 letterboxed 2.39:1 |
| measured with | `kin ref probe --fps-sample 10` on an OpenCV re-encode | same |
| cuts / fades | 4 cuts, 3 fades in 41 s | 36 cuts in 298 s (dialogue scenes stretch the mean) |

## The city video: what to take

- **Story shape:** a holographic voxel ring seen from above (the city as a circuit) dives into a
  night neon megacity. The film then crosses between the city and a microchip, as if the city
  were a circuit board. It ends top-down: the streets become glowing circuit traces, light pulses
  run along them to a central node, and the logo resolves on that node.
  - This is the v8 bridge (Earth's cracks become streets) with a ready-made ending: the
    "kinema" title can resolve at the node where the street traces meet.
- **Palette:** a deep navy-blue base, violet and magenta accents on towers, cyan on traces and
  holograms, and a few warm points (windows, street lights). Saturated colour sits on edges and
  emitters, never on large areas.
- **Light:** everything bright blooms. There is depth of field with round bokeh, vertical data
  rain against a hazy horizon, and plexus network lines over the city in the dusk section.
- **Motion:** slow, continuous drone moves, mostly forward and descending, with no shake. The
  shot changes are defocus dissolves and fades. v8 avoids those cuts: its camera stays
  continuous and uses shape matches instead.

## The Resurgence clip: what to take

- **Colour:** fire is amber-orange against teal and steel blue (the teal-orange grade). Smoke is
  dark brown-grey with a warm core, embers are tiny bright points, and the sky behind
  destruction stays cool.
- **Scale:** small ships inside huge burning debris fields. Debris falls with smoke trails, and
  fire breaks through cloud layers. Size comes from slow-moving masses with fast small detail
  on top.
- **Interactive light:** in every cockpit and interior shot, faces and surfaces are lit orange by
  the fire outside. VFX-NOLIGHT in the plan exists for exactly this.
- **Layering:** the debris shots stack foreground fragments, a mid-ground ship, a background
  fire wall, haze and embers, about five layers or more. That matches VFX-LAYERS.
- **Framing:** a 2.39:1 letterbox. v8 stays 16:9; the plan does not change this.

## What the analyser got wrong (engine fixes, added to E8)

1. **Split-stream files:** YouTube's fragmented video-only MP4 cannot be decoded by Media
   Foundation, and neither can its separate DASH m4a audio. Both had to be re-encoded through
   OpenCV first. `kin ref probe` should accept them, or `kin ref acquire` should fetch a muxed
   file.
2. **Letterboxing:** most of the Resurgence frames were classed as "graphic-insert" because of
   the black bars. Bars should be detected and cropped before shots are classified.
3. **Audio:** the separate audio was not analysed, so the music and effect measurements for both
   references are still to do once (1) is fixed.
