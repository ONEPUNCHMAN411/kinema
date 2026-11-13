/**
 * Writes the flagship document's ops as JSON on stdout. Run by build.sh / build.ps1 with Bun:
 *
 *   bun make-ops.ts core   > core.ops.json    # comps, fps, act A native shapes, act B planes
 *
 * Plain data, no randomness: the same script always writes the same bytes. The camera's dolly
 * and exploded view are NOT written here; build.sh runs `kin camera push` and `kin camera
 * explode`, so those moves are the engine's own verbs.
 *
 * Coordinates: comp pixels, 1920 x 1080, 60 fps. Times are seconds.
 */

type Kf = [number, unknown];
type Track = { kf: Kf[]; ease?: string } | number;

const EASE = 'bezier(.2,.9,.1,1)';
const EASE_IN_OUT = 'bezier(.65,0,.35,1)';
const ACCENT = '#0a84ff';

/** A keyframed value; a plain value when there is only one key. */
function track(...keys: Kf[]): Track {
  if (keys.length === 1) return keys[0]![1] as number;
  return { kf: keys, ease: EASE };
}

function track2(ease: string, ...keys: Kf[]): Track {
  return { kf: keys, ease };
}

// Act A: native shapes that follow the compose insert (which covers 0 to 4.5 s).
function actANative() {
  const centre = [960, 540];
  return [
    {
      id: 'dot',
      kind: 'shape',
      start: 4.4,
      duration: 2.7,
      transform: { position: centre, anchor: [120, 120] },
      opacity: track2(EASE_IN_OUT, [4.8, 1.0], [5.25, 0.0]),
      blend: 'normal',
      shape: {
        kind: 'ellipse',
        size: track2(EASE, [4.4, [0.0, 0.0]], [4.9, [240.0, 240.0]]),
        color: ACCENT,
      },
    },
    {
      id: 'ring',
      kind: 'shape',
      start: 4.9,
      duration: 2.2,
      transform: { position: centre, anchor: [120, 120] },
      opacity: 1.0,
      blend: 'normal',
      shape: {
        kind: 'ellipse',
        size: [240.0, 240.0],
        stroke: {
          width: 26.0,
          color: ACCENT,
          trim_start: 0.0,
          trim_end: track2(EASE_IN_OUT, [5.0, 0.0], [5.9, 1.0]),
          cap: 'round',
        },
      },
    },
    {
      // A rounded triangle in a 200 x 200 box; the box is centred on the comp.
      id: 'play',
      kind: 'shape',
      start: 5.9,
      duration: 1.1,
      transform: {
        position: centre,
        anchor: [100, 100],
        scale: track2(EASE, [5.9, [0.55, 0.55]], [6.5, [1.0, 1.0]]),
      },
      opacity: track2(EASE_IN_OUT, [5.9, 0.0], [6.25, 1.0], [6.95, 1.0], [7.1, 0.0]),
      blend: 'normal',
      shape: {
        kind: 'path',
        size: [200.0, 200.0],
        color: ACCENT,
        radius: 22.0,
        points: [
          [70.0, 48.0],
          [158.0, 100.0],
          [70.0, 152.0],
        ],
        closed: true,
      },
    },
  ];
}

// Act B: the 2.5D scene. Planes at depths z; the camera sits at z = -2304 (one focal length
// in front of the comp plane) and dollies forward with `kin camera push`.
function actBScene() {
  const layers: unknown[] = [];

  // The dark ground for the exploded view is a black solid under the scene in the main comp,
  // not a plane here: `kin camera explode` moves every layer of this comp in depth.
  layers.push({
    id: 'sky', kind: 'solid', start: 0.0, duration: 13.0,
    transform: { z: 1500.0, scale: [1.7, 1.7] },
    opacity: track2(EASE_IN_OUT, [8.8, 1.0], [9.8, 0.0]),
    blend: 'normal',
    solid: {
      color: '#2f5f9e',
      gradient: {
        kind: 'linear',
        angle: 90,
        dither: true,
        stops: [
          { at: 0.0, color: '#2f5f9e' },
          { at: 0.55, color: '#8fb8dc' },
          { at: 1.0, color: '#f1dcc0' },
        ],
      },
    },
  });

  layers.push({
    id: 'hills_far', kind: 'shape', start: 0.0, duration: 13.0,
    transform: { position: [960, 860], anchor: [1300, 350], z: 900.0 },
    opacity: 1.0, blend: 'normal',
    shape: { kind: 'ellipse', size: [2600.0, 700.0], color: '#3c6e52' },
  });
  layers.push({
    id: 'hills_near', kind: 'shape', start: 0.0, duration: 13.0,
    transform: { position: [1180, 930], anchor: [1000, 330], z: 620.0 },
    opacity: 1.0, blend: 'normal',
    shape: { kind: 'ellipse', size: [2200.0, 560.0], color: '#2a5a3c' },
  });
  layers.push({
    id: 'grass', kind: 'shape', start: 0.0, duration: 13.0,
    transform: { position: [960, 1010], anchor: [2100, 300], z: 380.0 },
    opacity: 1.0, blend: 'normal',
    shape: { kind: 'rect', size: [4200.0, 600.0], color: '#1f4a30', radius: 0.0 },
  });

  // Statue: a pedestal and a torso as one closed path, a head as an ellipse. Stone white.
  const stone = '#ebe7de';
  layers.push({
    id: 'statue_body', kind: 'shape', start: 0.0, duration: 13.0,
    transform: { position: [1300, 800], anchor: [120, 260], z: 150.0 },
    opacity: 1.0, blend: 'normal',
    shape: {
      kind: 'path', size: [240.0, 520.0], color: stone, radius: 6.0,
      points: [
        [24.0, 520.0], [216.0, 520.0], [204.0, 486.0], [176.0, 470.0],
        [166.0, 430.0], [176.0, 350.0], [188.0, 300.0], [174.0, 190.0],
        [150.0, 150.0], [126.0, 128.0], [96.0, 128.0], [72.0, 150.0],
        [60.0, 190.0], [74.0, 300.0], [64.0, 350.0], [74.0, 430.0],
        [64.0, 470.0], [36.0, 486.0],
      ],
      closed: true,
    },
  });
  // The head shares the body's box, so both project through the same anchor.
  const head: [number, number][] = [];
  for (let k = 0; k < 24; k++) {
    const a = (k / 24) * Math.PI * 2;
    head.push([+(120 + 40 * Math.cos(a)).toFixed(2), +(62 + 46 * Math.sin(a)).toFixed(2)]);
  }
  layers.push({
    id: 'statue_head', kind: 'shape', start: 0.0, duration: 13.0,
    transform: { position: [1300, 800], anchor: [120, 260], z: 150.0 },
    opacity: 1.0, blend: 'normal',
    shape: { kind: 'path', size: [240.0, 520.0], color: stone, points: head, closed: true },
  });

  // Two trees: a trunk and a canopy each, nearer than the statue.
  for (const [i, x] of [[0, 560], [1, 1420]] as const) {
    layers.push({
      id: `trunk_${i}`, kind: 'shape', start: 0.0, duration: 13.0,
      transform: { position: [x, 760], anchor: [70, 230], z: -150.0 },
      opacity: 1.0, blend: 'normal',
      shape: { kind: 'rect', size: [140.0, 460.0], color: '#3a2a20', radius: 60.0 },
    });
    layers.push({
      id: `canopy_${i}`, kind: 'shape', start: 0.0, duration: 13.0,
      transform: { position: [x, 560], anchor: [190, 200], z: -150.0 },
      opacity: 1.0, blend: 'normal',
      shape: { kind: 'ellipse', size: [380.0, 400.0], color: '#22553a' },
    });
  }

  // Title, nearest plane. Projection magnifies about the frame centre, so the title sits on the
  // centre line: a higher position would fly off the top as the dolly brings it nearer.
  layers.push({
    id: 'title', kind: 'text', start: 0.6, duration: 12.4,
    transform: { position: [960, 540], z: -300.0 },
    opacity: track2(EASE, [0.6, 0.0], [1.4, 1.0]),
    text: {
      string: 'QUIET MOTION', size: 96.0, font: 'Lato', weight: 700,
      color: '#f4f6fa', align: 'center',
    },
  });

  // kin camera explode assigns depths in list order (the first layer lands nearest), so the
  // list runs near to far here; paint order with a camera is far to near by depth regardless.
  layers.reverse();

  return {
    op: 'create-comp',
    comp: 'scene',
    size: [1920, 1080],
    duration: 13.0,
    reason: 'act B: a four-depth 2.5D scene with a dolly and an exploded view',
    layers,
  };
}

function core() {
  const mainLayers: unknown[] = [];
  // Act A's paper: the white field, held until the scene's hard cut at 7 s.
  mainLayers.push({
    id: 'paper', kind: 'solid', start: 0.0, duration: 7.0,
    transform: {}, opacity: 1.0, blend: 'normal',
    solid: { color: '#ffffff' },
  });
  mainLayers.push(...actANative());
  // Black ground under act B, revealed as the sky fades for the exploded view.
  mainLayers.push({
    id: 'stage', kind: 'solid', start: 7.0, duration: 13.0,
    transform: {}, opacity: track2(EASE_IN_OUT, [8.8, 0.0], [9.8, 1.0]), blend: 'normal',
    solid: { color: '#0b0d12' },
  });
  mainLayers.push({
    id: 'scene', kind: 'comp', start: 7.0, duration: 13.0,
    transform: {}, opacity: 1.0, blend: 'normal',
    source: 'scene',
  });

  return [
    { op: 'set-prop', path: 'fps', value: [60, 1], reason: 'the film runs at 60 fps' },
    { op: 'delete-comp', comp: 'main', reason: 'the starter comp is replaced by the film' },
    actBScene(),
    {
      op: 'create-comp',
      comp: 'main',
      size: [1920, 1080],
      duration: 20.0,
      reason: 'the film: act A (0 to 7 s) then act B (7 to 20 s)',
      layers: mainLayers,
    },
  ];
}

/** Depth of field, after `kin camera push` has created the camera: focus on the title plane. */
function cameraTune() {
  return [
    {
      op: 'set-prop', path: 'comp:scene/camera.focus_z', value: -300.0,
      reason: 'focus on the title plane, the nearest one',
    },
    {
      op: 'set-prop', path: 'comp:scene/camera.aperture', value: 4.0,
      reason: 'shallow depth of field: the far planes soften as the lens dollies',
    },
  ];
}

const which = process.argv[2] ?? 'core';
const sets: Record<string, () => unknown> = { core, tune: cameraTune };
const build = sets[which];
if (build === undefined) {
  console.error(`unknown ops set "${which}"; the sets are: ${Object.keys(sets).join(', ')}`);
  process.exit(2);
}
process.stdout.write(JSON.stringify(build(), null, 2) + '\n');
