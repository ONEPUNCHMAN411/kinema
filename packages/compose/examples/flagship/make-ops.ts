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

// Act B: the 2.5D scene. Layers are written far to near (the list order is the paint order).
// Every path layer spans the whole comp, so its points are comp pixels and its box is the frame.

type P = [number, number];
const KAPPA = 0.5522847498;
const round2 = (v: number) => Math.round(v * 100) / 100;

/** Handles for a smooth outline through `pts`: Catmull-Rom tangents, zero at the corner indices. */
function smoothHandles(pts: P[], corners: number[] = [], closed = true): number[][] {
  const n = pts.length;
  const cs = new Set(corners);
  return pts.map((_, i) => {
    if (cs.has(i) || (!closed && (i === 0 || i === n - 1))) return [0, 0, 0, 0];
    const prev = pts[(i - 1 + n) % n]!;
    const next = pts[(i + 1) % n]!;
    const tx = (next[0] - prev[0]) / 6;
    const ty = (next[1] - prev[1]) / 6;
    return [round2(-tx), round2(-ty), round2(tx), round2(ty)];
  });
}

/** A circle as four cubic segments, in comp pixels, for a path layer spanning the frame. */
function circleShape(cx: number, cy: number, r: number, color: string, extra: object = {}) {
  const k = KAPPA * r;
  return {
    kind: 'path', size: [1920, 1080], color,
    points: [[cx + r, cy], [cx, cy + r], [cx - r, cy], [cx, cy - r]],
    handles: [
      [0, -k, 0, k].map(round2), [k, 0, -k, 0].map(round2),
      [0, k, 0, -k].map(round2), [-k, 0, k, 0].map(round2),
    ],
    closed: true, ...extra,
  };
}

/** A smooth closed path layer. Its box is 4000 x 2400 centred on the frame, so the outline keeps
 * its edges inside the box when the projection shrinks it (comp pixels are offset by OFF). */
const OFF: P = [1040, 660];
function outlineShape(pts: P[], color: string, corners: number[] = [], extra: object = {}) {
  return {
    kind: 'path', size: [4000, 2400], color,
    points: pts.map((p) => [p[0] + OFF[0], p[1] + OFF[1]]),
    handles: smoothHandles(pts, corners), closed: true, ...extra,
  };
}

function layer(id: string, z: number, shape: object, extra: object = {}) {
  return {
    id, kind: 'shape', start: 0.0, duration: 13.0,
    transform: { position: [960, 540], z }, opacity: 1.0, blend: 'normal',
    shape, ...extra,
  };
}

/** A soft shadow: a blurred copy of the layer's coverage, offset and laid under it. */
function softShadow(offset: [number, number], radius: number, strength: number, color = '#000000') {
  return [{ type: 'drop-shadow', offset, radius, strength, color }];
}

function actBScene() {
  const layers: unknown[] = [];

  // Far: the sky gradient with a sun glow, then the hills and ground.
  layers.push({
    id: 'sky', kind: 'solid', start: 0.0, duration: 13.0,
    transform: { z: 1500.0, scale: [1.7, 1.7] },
    opacity: track2(EASE_IN_OUT, [8.8, 1.0], [9.8, 0.0]),
    blend: 'normal',
    solid: {
      color: '#2f5f9e',
      gradient: {
        kind: 'linear', angle: 90, dither: true,
        stops: [
          { at: 0.0, color: '#3d6aa3' },
          { at: 0.5, color: '#9cc0df' },
          { at: 1.0, color: '#f3e3c8' },
        ],
      },
    },
  });
  layers.push(layer('sun', 1200.0,
    circleShape(1420, 330, 90, '#fff1d6', {}),
    { modifiers: softShadow([0, 0], 120, 0.55, '#ffd9a0') }));
  layers.push(layer('hills_far', 900.0,
    outlineShape([[0, 600], [480, 520], [960, 575], [1440, 500], [1920, 590], [1920, 1500], [0, 1500]], '#8fb3a0', [5, 6])));
  layers.push(layer('hills_near', 620.0,
    outlineShape([[0, 690], [620, 630], [1100, 690], [1600, 625], [1920, 680], [1920, 1500], [0, 1500]], '#4f7f63', [5, 6])));
  layers.push(layer('ground', 380.0,
    outlineShape([[0, 850], [960, 812], [1920, 858], [1920, 1500], [0, 1500]], '#2b5a3d', [3, 4])));

  // Trees: a curved trunk and a layered canopy of three ellipses, at two depths.
  const tree = (id: string, x: number, base: number, z: number) => {
    const trunk: P[] = [[x - 17, base], [x + 17, base], [x + 11, base - 120], [x + 9, base - 200], [x - 9, base - 200], [x - 11, base - 120]];
    layers.push(layer(`${id}_trunk`, z, outlineShape(trunk, '#4a3426', [0, 1]),
      { modifiers: softShadow([14, 18], 22, 0.4) }));
    const top = base - 300;
    const canopy: [number, number, number, number, string][] = [
      [x, top, 210, 190, '#2f6b4c'],
      [x - 60, top + 40, 130, 120, '#3b7d59'],
      [x + 55, top + 30, 120, 110, '#25563c'],
    ];
    canopy.forEach(([cx, cy, rx, ry, color], k) => {
      layers.push(layer(`${id}_canopy_${k}`, z, {
        kind: 'ellipse', size: [rx * 2, ry * 2], color,
      }, { transform: { position: [cx, cy], z }, modifiers: softShadow([12, 16], 26, 0.35) }));
    });
  };
  tree('tree_far', 520, 850, 170.0);
  tree('tree_near', 1720, 860, -20.0);

  // The statue: a draped figure on a plinth, to the right of the title. Smooth curves throughout.
  const body: P[] = [
    [1570, 770], [1600, 752], [1640, 748], [1680, 752], [1710, 770],
    [1712, 860], [1690, 930], [1700, 1000], [1722, 1040], [1728, 1060],
    [1552, 1060], [1558, 1040], [1580, 1000], [1590, 930], [1568, 860],
  ];
  // The statue is scaled 0.8 about its plinth and centred at x = 1380, so the dolly keeps it in frame.
  const S = (p: P): P => [1380 + (p[0] - 1640) * 0.8, 1060 - (1060 - p[1]) * 0.8];
  layers.push(layer('statue_body', 150.0, outlineShape(body.map(S), '#efe9dc', [9, 10]),
    { modifiers: softShadow([18, 24], 30, 0.45) }));
  layers.push(layer('statue_head', 150.0, circleShape(S([1640, 716])[0], S([1640, 716])[1], 34, '#efe9dc'),
    { modifiers: softShadow([18, 24], 30, 0.45) }));
  layers.push(layer('plinth', 150.0, {
    kind: 'rect', size: [200.0, 22.0], color: '#d8d1c0', radius: 3.0,
  }, { transform: { position: [1380, 1068], z: 150.0 } }));

  // Near: the title, on the centre line so the dolly keeps it on screen.
  layers.push({
    id: 'title', kind: 'text', start: 0.6, duration: 12.4,
    transform: { position: [960, 540], z: -300.0 },
    opacity: track2(EASE, [0.6, 0.0], [1.4, 1.0]),
    text: {
      string: 'QUIET MOTION', size: 96.0, font: 'Lato', weight: 700,
      color: '#f4f6fa', align: 'center',
    },
  });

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

/**
 * The exploded view, written as depth keyframes on the scene's own clock: from 9.0 s to 10.5 s each
 * plane moves to an exploded depth, so the planes separate in the order they were built. This does
 * not depend on the order of `kin camera explode`. The sun and sky keep their depth; the focus plane
 * (the title) stays where the lens is focused.
 */
function explodeZ(z: number): number {
  if (z >= 1000) return z;
  if (z > 150) return 150 + (z - 150) * 2.5;
  if (z < 150 && z > -400) return 150 + (z - 150) * 1.5;
  return z;
}

function explodeOps() {
  const scene = actBScene() as { layers: { id: string; transform: { z?: number } }[] };
  const ops: unknown[] = [];
  for (const l of scene.layers) {
    const z0 = l.transform.z;
    if (z0 === undefined || l.id === 'title' || l.id === 'sky') continue;
    const z1 = explodeZ(z0);
    if (z1 === z0) continue;
    ops.push({
      op: 'set-prop',
      path: `comp:scene/layer:${l.id}/transform.z`,
      value: { kf: [[9.0, z0], [10.5, z1]], ease: EASE_IN_OUT },
      reason: `exploded view: ${l.id} moves from depth ${z0} to ${z1}`,
    });
  }
  return ops;
}

const which = process.argv[2] ?? 'core';
const sets: Record<string, () => unknown> = { core, tune: cameraTune, explode: explodeOps };
const build = sets[which];
if (build === undefined) {
  console.error(`unknown ops set "${which}"; the sets are: ${Object.keys(sets).join(', ')}`);
  process.exit(2);
}
process.stdout.write(JSON.stringify(build(), null, 2) + '\n');
