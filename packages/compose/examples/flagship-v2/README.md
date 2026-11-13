# Flagship v2: design system and beats

The brief is `docs/FLAGSHIP-V2.md` (storyboard, palette, type, motion budget, quality gates).
This folder is the code that realises it. Every beat is a `@kinema/compose` composition, baked
to PNG frames by `kin compose bake` and placed on one 24.5 s timeline by Kinema.

## Layout

| File | What it is |
| --- | --- |
| `tokens.ts` | The single source for frame rate, safe box, palette, type scale, font families, easing, spring presets, stagger, drift, the card shadow and radii. |
| `fonts.ts` | `<BrandFonts />` loads the bundled OFL fonts from `assets/fonts` with `FontFace`, gated by `delayRender`. |
| `components/motion.ts` | Pure functions of frame: `ramp`, `springIn`, `between`, `drawOn`, `countValue`, `wipeClip`, `whipOffset`, `parallax`, `pushScale`, `drift`, `float`, `hardCut`. |
| `components/MaskText.tsx` | `MaskText`: per-character rise from line masks, with serif-italic segments. `maskTextSpan` gives its length. |
| `components/Draw.tsx` | `DrawPath` (stroke draw-on), `Connector` (a straight line that draws on), `FrameSvg` (a full-frame SVG layer). |
| `components/Card.tsx` | `Card` (the one soft shadow), `CountUp` (tabular count-up numeral), `Stage` (flat background plus the 2% beat push). |
| `components/CodeWindow.tsx` | `CodeWindow` types kin ops in syntax colours with a cursor and a commit sweep. `codeSchedule` and `codeLayout` give its timing and geometry. `tokenize` is the colouring rule. |
| `components/Layers.tsx` | `DotGrid` (drifting dots), `ParallaxLayer`, `WipeBlock` (colour wipe), `Ghosts` (motion-blur echoes inside a comp), `timecode`. |
| `beat1.tsx` | Beat 1, comp `v2-beat1`, 3.2 s, "Dot to line". |
| `beat2.tsx` | Beat 2, comp `v2-beat2`, 3.8 s, "Code to cards". |
| `assemble.ts` | Emits the Kinema ops for the 24.5 s main comp. `--beats` prints the storyboard boundaries. |
| `build.sh`, `build.ps1` | One command: scaffold, add and bake each existing beat, assemble, whip, check, render. |

## Rules every beat follows

- **Pure function of frame.** Time comes only from `useFrame()` or `useTimeline()`. No `Date`,
  no `Math.random`, no timers. `kc lint` must stay clean.
- **Fonts through `<BrandFonts />`.** Render it once at the root of each beat. The families are
  `Kinema Lato`, `Kinema Space Mono` and `Kinema PT Serif`, so a missing face fails the frame
  (`ASSET_NOT_FOUND`) instead of silently falling back to a system font.
- **Flat backgrounds.** Each beat fills its frame with `Stage background`, paper `#F4F2ED` or ink
  `#111214` (or cobalt for the resolve). No gradients, no vignettes.
- **Text at least 40 px**, inside the 90% box (`SAFE` in `tokens.ts`).
- **Use `tokens.ts`.** Palette, easing and springs come from there, not from literals in a beat.
  Lighter tints of cobalt, coral and mint exist only for text on ink (`INK_TEXT`), chosen for
  contrast.
- **Something moves every 0.4-0.6 s.** Secondary life (`DotGrid` drift, `float`, the 2% push) runs
  under every beat, so no static stretch longer than 0.5 s is left.

## Easing and motion tokens

- `EASE.out` (entrances), `EASE.in` (exits), `EASE.inOut` (moves): the three CSS curves from the
  brief, as functions for `interpolate` and `ramp`. `EASE_CSS` has the same curves as strings.
- `SPRING.punch` (about 4% overshoot, a dot landing), `SPRING.settle` (about 2%, cards),
  `SPRING.text` (no visible overshoot). All stay under the brief's 6% limit.
- `STAGGER.chars` is 4 frames, `siblings` 6, `cards` 8.

## The one shadow

`CARD_SHADOW` in `tokens.ts` is the only `boxShadow` in the film. `Card` and `CodeWindow` use it.
Nothing else sets a shadow, and there is no `blur(`, `drop-shadow`, `text-shadow` or glow.

## Building a beat

```sh
cd packages/compose
bun bin/kc.ts still examples/flagship-v2/beat1.tsx --comp v2-beat1 --frame 90 --out /tmp/b1.png
bun bin/kc.ts info  examples/flagship-v2/beat1.tsx --comp v2-beat1      # digests and timing
```

To put beats on the film: `build.sh` (or `build.ps1`) adds and bakes every `beatN.tsx` that exists.
A beat without a file stays a solid placeholder in its background colour. `FLAGSHIP_FRAMES` picks
a range, for example `0-419` for the first 7 seconds.

## Adding a beat

1. Create `beatN.tsx` with a default export `Root` that renders `<Composition id="v2-beatN" ... />`.
   Use the storyboard's duration in frames: `sec(seconds)` from `tokens.ts`.
2. Start the root with `<BrandFonts />` and `<Stage background={...}>`.
3. Build its content from the components above. Keep motion as `ramp` or `springIn` of frame.
4. Bake and look: `kc still` at the cue frames, then `build.sh`. The beat is in the film as soon
   as the file exists. Its storyboard start and length are in `assemble.ts` (`BEATS`).
