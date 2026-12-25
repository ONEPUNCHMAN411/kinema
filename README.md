# Kinema

A film and motion graphics engine made for AI agents. You describe a film; an agent builds it with Kinema's
commands. Everything is a command, a schema or a result that can be checked, and the same input always gives the
same pictures.

It covers the whole way from an empty folder to a finished file: flat motion graphics, 3D scenes, a path-traced film
renderer, water, fire and breaking walls, people, land and sky, sound, colour and delivery. It runs on an ordinary
computer with a graphics card.

| | | |
| --- | --- | --- |
| ![A calm sea at sunset](bench/ocean-sunset.png) | ![A wall breaking](bench/break-wall.png) | ![A black hole](bench/space-hole.png) |
| ![Above the clouds](bench/sky-above.png) | ![A savanna](bench/plants-savanna.png) | ![A city from above](bench/city.png) |
| ![Neon letters](bench/energy.png) | ![A 3D chart](bench/chart3d.png) | ![A flat character bending](bench/puppet.png) |

**Watch:** [a one-minute preview of the launch trailer, "Marble"](packages/compose/examples/marble/trailer-preview.mp4),
made with Kinema. It is a small 640x360 preview, not the finished film.
[What it is made with](packages/compose/examples/marble/CREDITS.md).

## What it can do

| Area | What is there | Try |
| --- | --- | --- |
| Motion graphics | A typed document with layers, keyframes, expressions, masks, mattes, nested comps, shapes, real type, a 2.5D camera; undo for every change | `kin new`, `kin apply`, `kin render` |
| 3D and code | Compositions in React and three.js, rendered one frame at a time, with a live preview | `kc preview`, `kc render` |
| Film renderer | Path tracing on the graphics card: glass and caustics, smoke, clouds, skin, hair; runs in the page or natively on several cards | `kc pack`, `kin film trace`, `kin film clean` |
| Simulation | Water with air and spray, gas and fire, sand, snow, jelly, cloth, breaking solids, the sea | `kin sim run`, `examples/tank-film`, `examples/destruct-lab` |
| Worlds | Sky, clouds, weather, plants, towns, underwater, space; land shaped by rain and rivers | `kin land make`, `examples/sky-lab`, `examples/plants-lab`, `examples/space-lab` |
| People | Bodies, faces, skin, hair, clothes and a skeleton made from numbers; talking, crowds, animals | `kin human make`, `examples/people-lab` |
| Real footage | Finding the camera, tracking, slow motion, steadying, removing and matching | `kin footage` |
| Colour and compositing | Colour spaces, HDR, LUTs, a node compositor in scene-linear light, EXR in and out | `kin color`, `kin comp` |
| Sound | Loudness, mixing, mastering, effects, captions, lip movement; it tells an agent in numbers what it cannot hear | `kin audio` |
| Delivery | MP4 in SDR and HDR, lossless files, cinema packages (DCP) and IMF | `kin master` |
| Checks | Unreadable text, uneven motion, flashes, bad joins, sound that is too loud; many come with their own fix | `kin check --fix`, `kin review` |
| Work with others | Versions, notes drawn on frames, approvals; renders shared over several machines | `kc review`, `kin farm` |

## Start

Needs Rust 1.88 or newer. The 3D side also needs [Bun](https://bun.sh) and an installed Chrome or Edge; Kinema
downloads neither.

```sh
cargo build --release                               # target/release/kin

kin new demo                                        # a small project to start from
kin render --project demo --frame 30 -o frame.png   # one picture
kin render --project demo --frames all -o demo.mp4  # a video, with its sound
kin check --project demo --fix                      # find faults and mend them
```

For 3D:

```sh
cd packages/compose && bun install
bun bin/kc.ts preview examples/ocean-lab/index.tsx --comp ocean-lab   # plays in the browser
bun bin/kc.ts render  examples/ocean-lab/index.tsx --comp ocean-lab --frames all --out frames
```

More: [the document, layers, checks and audio in detail](docs/REFERENCE.md) and
[writing compositions](packages/compose/README.md).

## For agents

```sh
kin capabilities            # what this build can do, as JSON
kin tools water splash      # find commands by plain words
kin mcp                     # every command as a tool, over MCP
kin skills list             # short notes on Kinema's own tools
kin schema                  # JSON Schema of the document
```

- **Every command prints JSON.** An error carries `code`, `message`, `hint`, `fix_op` and `doc`; when `fix_op` is
  there it can be applied as it stands.
- **A film is a document.** Changes are typed ops with a reason, checked against a version so that several agents
  can work on one film, and each one can be undone.
- **Nothing is hidden in a running program.** State is rebuilt from the document and its journal, so any session can
  pick up where another stopped.
- **Checks measure what a model cannot sense**, such as sound, flicker and exact overlap. Taste is left to you.

Agents working on Kinema itself start with [`AGENTS.md`](AGENTS.md).

## How it is built

| Folder | What is in it |
| --- | --- |
| `crates/` | The engine in Rust: the `kin` command, document, drawing, film renderer, simulation, people, land, sound, colour, video files |
| `packages/compose` | `@kinema/compose`: the React and three.js side, the `kc` command, and the examples |
| `packages/studio` | A small desktop window that calls `kin` |
| `bench/` | Reference pictures from the examples |
| `docs/` | The reference, plans and notes from each stage of the work |

## Known limits

- Close-ups of people take about 30 seconds a frame in the film renderer (measured on a Tesla P100). Towns at night are
  noisy below about 64 samples.
- Heavy white water makes a film frame about twice as slow.
- Breaking about 1,450 pieces takes 6 seconds for 3 seconds of film.
- AAC sound in MP4 is written only on Windows; elsewhere it is FLAC, which browsers, VLC and FFmpeg play but
  QuickTime and some TVs do not. ProRes is not written.
- Not yet tried on real equipment: the phone as a camera, `kin farm` with a second machine, HDR on an HDR screen, and
  a DCP in a cinema. The cinema packages pass the reference readers.

## Licence

MIT or Apache-2.0, as you choose. No GPL code is linked, and Blender is only ever run as a separate program. Fonts,
sounds and models used by the examples keep their own licences, named beside them.
