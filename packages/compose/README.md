# @kinema/compose

A clean-room React and three.js composition runtime with a deterministic headless frame
renderer. A composition is a React component tree. It is a pure function of its props and
the current frame, so the same request always produces the same pixels.

## Clean-room statement

This package is written from scratch against the public behaviour of React (MIT) and
three.js (MIT). It does not use, vendor, copy or depend on Remotion or any `@remotion/*`
package, or on any of their source, docs or code samples. Remotion is not MIT-licensed,
so it must not appear in this package's `package.json`, lockfile or code. The only
dependencies are React, react-dom, three, puppeteer-core (Apache-2.0) and TypeScript and
`@types/*` (MIT).

## Install and run

```sh
cd packages/compose
bun install
bun test                       # unit tests; render tests run only when Chrome is present
bunx tsc --noEmit              # typecheck
bun bin/kc.ts --help
```

No browser is downloaded. `kc` uses an installed Chrome or Edge. It looks at
`KINEMA_CHROME` first, then the standard install paths for Chrome and Edge on Windows,
macOS and Linux. If none is found it fails with `NO_CHROME` and lists what it probed.

## Writing a composition

An entry module default-exports a root component that renders one or more
`<Composition>` elements:

```tsx
import { Composition, Fill, Sequence, interpolate, spring, stagger, useFrame, useVideoConfig } from '@kinema/compose';

function Title({ text }: { text: string }) {
  const frame = useFrame();
  const { fps } = useVideoConfig();
  const enter = spring({ frame, fps });
  return <h1 style={{ opacity: enter, transform: `translateY(${(1 - enter) * 40}px)` }}>{text}</h1>;
}

export default function Root() {
  return (
    <Composition
      id="title"
      width={1280}
      height={720}
      fps={30}
      durationInFrames={90}
      component={Title}
      defaultProps={{ text: 'Hello' }}
    />
  );
}
```

The `component` receives `defaultProps` merged with any `--props` passed on the command line.

### Components

| Component | Purpose |
| --- | --- |
| `<Composition id width height fps durationInFrames component defaultProps>` | Declares a composition. Its content mounts only when the renderer selects it. |
| `<Sequence from durationInFrames>` | Mounts children only in `[from, from + durationInFrames)`. Inside, `useFrame()` counts from `from`. Omit `durationInFrames` to run to the end of the parent. |
| `<Series>` with `<Series.Sequence durationInFrames offset>` | Lays segments back to back. Each starts where the previous ended, plus an optional `offset` (negative overlaps). |
| `<Fill style>` | Absolutely positioned over the whole composition, children centred. |
| `<Stack direction gap align justify>` | A flex box with a fixed gap. |
| `<Audio src startFrom durationInFrames volume>` | Registers an audio placement for the manifest. `volume` is a number or `(localFrame) => number`. Renders nothing. |
| `<Img src alt style>` | A local image. The frame waits until it is decoded. A missing file fails with `ASSET_NOT_FOUND`. |
| `<Video src>` | A typed stub. Install a frame extractor with `setVideoFrameExtractor(fn)`, where `fn(src, frame, fps)` returns a local image path. Without one it fails with `VIDEO_EXTRACTOR_MISSING`. |
| `<ThreeCanvas camera background setup update>` | Imported from `@kinema/compose/three`. A three.js scene drawn once per frame. See below. |

### Hooks and helpers

- `useFrame()` returns the frame relative to the nearest `Sequence` (or the composition).
- `useVideoConfig()` returns `{ id, width, height, fps, durationInFrames }`.
- `useTimeline()` returns `{ frame, fps, durationInFrames, progress, seconds }`. `frame` is relative
  to the nearest `Sequence`, `durationInFrames` is the whole composition, `progress` runs from 0
  at the first frame to 1 at the last (0 for a one-frame composition), and `seconds` is `frame / fps`.
- `interpolate(input, inputRange, outputRange, { easing, extrapolateLeft, extrapolateRight })`.
  Extrapolation is `clamp`, `extend` (the default), `identity` or `wrap`. Easing is any
  entry in `Easing`, a name such as `'easeInOutCubic'`, or a function.
- `Easing` and `cubicBezier(x1, y1, x2, y2)` (Newton's method with a bisection fallback,
  CSS-style, y may overshoot). `bezier.ease`, `bezier.easeIn`, `bezier.easeOut` and
  `bezier.easeInOut` are the CSS named curves.
- `spring({ frame, fps, config: { damping, stiffness, mass }, from, to, durationInFrames, overshootClamping })`.
  This is a closed-form damped harmonic oscillator, written from its equations. Pass
  `durationInFrames` to fit the settle time into a fixed length; the value lands exactly on
  `to` at that frame. `measureSpring(config, fps)` returns the natural settle length.
- `stagger(count, { each, from })` returns per-item frame offsets. `from` is `'start'`,
  `'end'`, `'center'` or an item index.
- `random(seed)`, `randomBetween`, `randomInt`, `randomPick` and `createRandom(seed)` are
  seeded splitmix64. They are the only sanctioned randomness.
- `delayRender(label, { timeoutInMilliseconds })` and `continueRender(handle)`. A handle
  that is never continued fails the frame with `RENDER_TIMEOUT`, naming the label.

### ThreeCanvas

```tsx
import { ThreeCanvas, addLitCube, LIT_CUBE_CAMERA } from '@kinema/compose/three';

<ThreeCanvas
  camera={{ fov: 40, position: [2.6, 2.1, 4.2], lookAt: [0, 0, 0] }}
  setup={(scene) => addLitCube(scene)}
  update={({ scene, frame }) => { scene.rotation.y = frame * 0.05; }}
/>
```

The canvas is the composition's size, pixel ratio 1, with a preserved drawing buffer. It
draws once per React commit. There is no animation-frame loop and no clock. Motion comes
from the `frame` in `update`.

### 3D type

`extrudedText` builds a string as extruded, bevelled glyph meshes: kerned (the font's GPOS
pairs), tracked in em, sized by cap height in world units, one mesh per glyph with its pivot
on the baseline (so per-letter entrances are a transform), material group 0 for the faces and
1 for the walls and bevel, creased normals so a polished bevel has no bands.

```sh
python -I tools/typeface.py Inter.ttf inter-650.json --wght 650 --opsz 32
```

```tsx
import { extrudedText, useTypeface } from '@kinema/compose/three';

const type = useTypeface('assets/type/inter-650.json');   // holds the frame until loaded
const title = extrudedText(type, 'kinema', [chrome, edge], { height: 1.4, tracking: -0.03 });
```

`tools/typeface.py` instances a variable font at a weight (fontTools), removes overlapping
contours (skia-pathops), and writes three.js typeface JSON with a `kern` table. `layoutText`
gives the layout alone. Type inside a canvas is invisible to the layout detectors
(LAYOUT-BLIND): check it on contact sheets.

### Assets, damage, VFX and animation tools (2026-11)

All from `@kinema/compose/three` (or `src/index.ts` for the animation tools). Each tags what it
makes so `kin check` can see it in the bake's motion manifest.

| Function | What it does | Example |
| --- | --- | --- |
| `setTier(obj, tier, assetId)` | Tag an object `hero`, `mid` or `background`; ASSET-TIER warns when a background asset fills over 15% of the frame | `scene.add(setTier(tower, 'background', 'tower-a'))` |
| `measureCoverage(scene, camera)` | Screen share of each tagged object (the canvases call it on bake sample frames) | `measureCoverage(scene, cam)` |
| `applyDamage(obj, state, { impacts })` | Dents, scorch, holes and debris for `damaged` / `destroyed`; tags the state for DAMAGE-CONTINUITY | `applyDamage(tower, 'damaged', { impacts: [{ at: [0, 40, 0], radius: 6 }] })` |
| `damageAt(ledger, id, t)` | State and impacts at film time `t` from the project's `damage.json` (`kin asset damage`) | `const d = damageAt(ledger, 'tower', t)` |
| `tagVfx(obj, layer, group)` / `vfxInventory(scene)` | Name the layers of an effect for VFX-LAYERS and VFX-NOLIGHT | `tagVfx(light, 'light', 'blast-1')` |
| `beam({ from, to, start, duration })` | Core, glow, flares, impact sparks and lights; `update(t, camera)` per frame | `const b = beam({ from, to, start: 1, duration: 2 })` |
| `planet({ radius, day, night, clouds, sunDir })` | Terminator, night lights, ocean glint, two cloud shells, atmosphere rim | `planet({ radius: 40, day, night, clouds, sunDir })` |
| `new PyroSim(spec)` + `pyroVolume(sim)` | Scrubbable smoke-and-fire solver drawn as a blackbody volume (blocking; hero fire comes from Blender/VDB) | `const v = pyroVolume(new PyroSim({ sources: [...] }))` |
| `depthPlate()` | A Blender render placed in the shot with real depth (constant or EXR depth map) | `plate.set(tex, { distance: 760 })` |
| `new ParticleSystem(spec)` + `particlePoints(sys, look)` | Scrubbable particles (emitters, forces, trails) with optional self-shadowing (`light`) | `particlePoints(sys, { light: { lightDir: [1, -1, 0] } })` |
| `vatFromBuffer(meta, buf)` / `loadVat(url)` | Play a Blender simulation baked by `tools/blender/vat_export.py` | `const cloth = await loadVat(assetUrl('cloth.vat.json'))` |
| `motionTrail(pos, { from, to, fps })` / `ghosts(obj, pose, { at, fps })` | Animator views: frame ticks along a path, onion-skin copies | `scene.add(motionTrail(p, { from: 0, to: 2, fps: 30 }))` |
| `showCurves({ name: track })` | Show tracks in `kin preview`'s graph panel (key V) | `showCurves({ height: heightTrack })` |
| `sampleCurve`, `curveTable`, `curveGraphSvg` | Value, speed and acceleration of a track as data, a text table or an SVG (`kc curves keys.json`) | `curveTable(sampleCurve('x', track, 0, 2, 30))` |
| `feelTrack(pairs, feel)` / `FEELS` | Named easing presets (`linear`, `easy-ease`, `ease-in`, `ease-out`, `snappy`, `heavy`, `floaty`, `mechanical`, `whip`) written as bezier handles; `feel` may be one per segment; a key file track may use `"feel"` with `"pairs"` instead of `"keys"` | `const x = feelTrack([[0, 0], [1, 10]], 'snappy')` |
| `applySculpture(root, { look, cavityMap, curvatureMap })` | Statue materials from scan-prep's masks: `bronze` (verdigris in recesses, polished high points), `gold` (worn through to bronze), `sandstone`, `granite`; metals need `scene.environment` | `applySculpture(bust, { look: 'bronze', cavityMap: cav, curvatureMap: curv })` |
| `bakeDrape(geometry, frames, { fabric, pin, pinMatrix, wind, colliders, inflate })`, `applyDrape(mesh, bake, frame)` | Cloth (XPBD): fabric presets `silk`, `chiffon`, `cotton`, `brocade`, `leather`; pins riding a moving transform with long-range tethers; gusting wind; sphere, capsule and plane colliders; `inflate` for balloons (closed meshes: `balloonGeometry`, `refineMesh`). Deterministic; records SIM-STRAIN / SIM-POP / SIM-SCALE data | `const b = bakeDrape(sash, 150, { fabric: 'silk', pin: (p) => p.x < 0.05, wind: { velocity: [4, 0, 1] }, iterations: 8 })` |
| `bakeStrands(frames, { roots, directions, length, rootMatrix })`, `strandMesh`, `applyStrands` | Hair locks, tassels and ropes as tapered tubes, rooted on a moving transform | `const hair = bakeStrands(150, { roots, directions, length: 0.5, rootMatrix: headAt })` |
| `new Lightning({ from, to, start, every, strokes, seed, resolution })`, `.update(t)` | A branching bolt (seeded midpoint displacement) that strikes with return strokes and restrikes, a new shape per strike, and lights the scene with point lights along it | `const bolt = new Lightning({ from: [0, 7, -3], to: [0, 0, -2], start: 0.3, every: 1.6, resolution: size }); scene.add(bolt)` |
| `new EnergyPath(paths, { color, wobble, pulse, lights, resolution })`, `ringPath(r)`, `glyphOutlines(font, text, scale)` | Glowing energy along rings, curves or text outlines: crawling noise wobble, flicker, a travelling pulse, optional lights | `new EnergyPath([ringPath(1.2)], { color: 0xffa630, pulse: 0.3, resolution: size })` |
| `new Plexus({ count, reach, triangles, level, seed })`, `.update(t)` | Network-of-points look: drifting points, lines between neighbours fading with distance, faint triangles; `level(t)` (audio or beat) widens and brightens the web | `const web = new Plexus({ count: 220, reach: 0.55, level: beatEnvelope })` |
| `post: { glitch, glitchBlocks }`, `glitchBurst(t, at)` | Glitch in the finishing stage: block slides, RGB split, smears, re-seeded per frame; recorded for GLITCH-OVERUSE (one moment a minute) | `post={(f) => ({ glitch: glitchBurst(f / 30, 2.0) })}` |
| `applyToon(root, { bands })`, `addOutlines(root, { width })`, `post: { ink, inkLevels, halftone, halftoneSize }` | Stylised modes: toon materials with hard light bands (colour and textures kept), inverted-hull outlines (smoothed so boxes close), and screen-space ink lines with posterised tones or halftone dots | `applyToon(hero, { bands: 3 }); addOutlines(hero, { width: 0.015 })` |
| `new Figure(gltf, { rootMotion, exempt }).setStrips([...])`, `.pose(t)`, `twoBoneIK(upper, lower, end, target, pole)` | Rigged glTF figures: clips laid on the timeline as action strips (start, end, speed, loop, crossfades), sampled per frame; root motion kept or in place; two-bone IK for planted feet and placed hands; records FOOT-SLIDE / ROOT-DOUBLE / JOINT-LIMIT data | `new Figure(robot, { rootMotion: 'in-place' }).setStrips([{ clip: 'Dance', start: 0, loop: true, fadeOut: 0.5 }])` |
| `bakeCrowd({ graph, count, frames })`, `new CrowdView(bake, { clip, clipSpeed, make })`, `walkSpeedOf(figure, clip)` | Crowds on a path graph: seeded routes and lanes, anticipatory avoidance (time-to-collision), deterministic bake; each walk clip plays at the rate its ground speed needs (speed measured from the clip), so feet do not skate | `const bake = bakeCrowd({ graph, count: 20, frames: 240 })` |
| `rakingLight(scene, centre, { elevation, azimuth })` | Relief light: a low shadowed key (15-30 deg), a warm rim from behind, a faint cool fill | `rakingLight(scene, bustCentre, { elevation: 20, azimuth: 75 })` |

## The determinism contract

1. A composition is a pure function of `(props, frame)`. Time is read only from
   `useFrame()` and `useVideoConfig()`. Randomness only from `random(seed)`.
2. Composition code uses no wall clock (`Date.now`, `new Date(`, `performance.now`), no
   `Math.random`, no `requestAnimationFrame`, no timers and no `fetch`. `kc lint` reports
   these with file, line and a hint, and exits nonzero when it finds any.
3. Assets are local. Remote `http(s)` sources are refused, because the network would make
   frames depend on timing.
4. The renderer uses a fresh browser profile, a viewport equal to the composition size at
   device scale 1, and a white page ground. Frames are PNGs. The manifest has no timestamps.
5. Two identical requests produce byte-identical PNGs and manifests. `test/render.test.ts`
   checks this against a real Chrome run.

## CLI: `kc`

```sh
bun bin/kc.ts list   <entry.tsx>
bun bin/kc.ts still  <entry.tsx> --comp <id> --frame <n> --out <file.png> [--props '{...}'] [--timeout <ms>]
bun bin/kc.ts render <entry.tsx> --comp <id> --frames <a-b|a|all> --out <dir> [--props '{...}'] [--timeout <ms>] [--transparent]
bun bin/kc.ts info   <entry.tsx> --comp <id> [--props '{...}']
bun bin/kc.ts lint   <files...>
```

- `list` prints the compositions as JSON. It renders the root on the server, so it needs no
  browser.
- `still` writes one PNG and prints its size and sha256.
- `render --transparent` leaves the page unpainted and keeps alpha in every PNG: a pixel that no
  layer covers comes out with alpha 0. The manifest records `"transparent": true|false`.
- `info` prints the composition's size, timing, `sourceDigest`, `propsDigest` and `toolVersion`
  as JSON, without rendering. `sourceDigest` is a sha256 over the entry and every local file
  it imports, directly or through other local files, each as its path relative to the entry
  folder and its content hash, in sorted path order. Packages from `node_modules` are not
  part of it. `propsDigest` is a sha256 of the props as JSON with sorted keys. The manifest
  records the same two values under `"digests": { "source": "...", "props": "..." }`.
- `render` writes `frame-NNNNNN.png` files and a `manifest.json`. `--frames a-b` is
  inclusive on both ends. `all` is the whole composition.
- `lint` checks composition source files for impure APIs.

The manifest has this shape:

```json
{
  "schema": "kinema.compose.manifest/1",
  "tool": { "name": "@kinema/compose", "version": "0.1.0" },
  "chrome": { "version": "..." },
  "entry": "apple-insert.tsx",
  "composition": { "id": "apple-insert", "width": 1280, "height": 720, "fps": 30, "durationInFrames": 150 },
  "props": {},
  "frames": [{ "frame": 0, "file": "frame-000000.png", "sha256": "...", "bytes": 1234 }],
  "audio": [{ "src": "bg.wav", "startFrame": 0, "endFrame": 150, "samples": [0.5, 0.5] }]
}
```

Audio `samples` holds one gain per frame in `[startFrame, endFrame)`.

Results are JSON on stdout. Errors are JSON on stderr, shaped `{ code, message, hint }`.
The exit codes are 0 for success, 1 for a failure or lint findings, and 2 for bad
arguments or an out-of-range frame.

### Error codes

| Code | Meaning |
| --- | --- |
| `NO_CHROME` | No Chrome or Edge found. Set `KINEMA_CHROME`. |
| `RENDER_TIMEOUT` | A `delayRender` handle was not continued in time. |
| `FRAME_OUT_OF_RANGE` | The requested frame is outside `[0, durationInFrames)`. |
| `IMPURE_API` | A lint finding: wall clock, randomness, timer or network in composition code. |
| `COMPOSITION_NOT_FOUND` | No composition has that id. The error lists the available ids. |
| `ENTRY_BUNDLE_FAILED` | The entry could not be bundled or loaded. |
| `RUNTIME_BOOT_FAILED` | Chrome started but the page did not expose the runtime. |
| `LAUNCH_FAILED` | Chrome could not be started. |
| `RENDER_FAILED` | A frame failed while rendering. |
| `BAD_ARGS` | Bad CLI or library arguments. |
| `VIDEO_EXTRACTOR_MISSING` | `<Video>` was used without a frame extractor. |
| `ASSET_NOT_FOUND` | An image or audio file is missing, or a remote source was given. |

## Limits in v0

- `<Video>` is a stub. Frame-exact decoding is not implemented; use an extractor.
- Only local assets are supported.
- Fonts are not loaded by the runtime. Use `delayRender` around your own font loading.
- `kc` bundles the entry with Bun. An entry outside this package must be able to resolve
  `react` and `@kinema/compose` from its own location.
- The lint is a token scan, not a type-aware analysis. It does not look inside `${...}`
  template placeholders.
