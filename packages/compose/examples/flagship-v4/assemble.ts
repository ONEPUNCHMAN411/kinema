/**
 * Assembly for flagship v4: seven shots, hard cuts, 27.2 s at 60 fps.
 *
 *   FLAGSHIP_BAKED=1,2,3 bun assemble.ts > assemble.ops.json
 *
 * Why there are no transition ops. The measured reference for this cut changes shots every ~1.9 s
 * with no dissolve, no wipe and no speed ramp at the joins; what carries the eye is an object that
 * is in the same place on both sides of a hard cut, a kept exposure, and an incoming shot that is
 * already moving faster than the outgoing one (docs/REFERENCE-GOOGLE-VIDS.md). `kin transitions
 * apply` can only build a paired move, which is the effect the previous cuts were caught using. So
 * the joins live inside the shots — each shot ends on the object the next one opens on — and this
 * file only lays them end to end.
 *
 * Each beat is baked with HANDLES frames of pre-roll/post-roll, so a layer starts HANDLES frames
 * into its file and a shot's frame 0 is the file's frame HANDLES.
 */

const GROUND = '#EFF4FD';

export interface Beat {
  n: number;
  id: string;
  start: number;
  duration: number;
  title: string;
}

/** 0.0 + 3.6 + 4.0 + 4.4 + 3.6 + 3.6 + 4.0 + 4.0 = 27.2 s. */
export const BEATS: Beat[] = [
  { n: 1, id: 'v4-shot1', start: 0.0, duration: 3.6, title: 'Make a film.' },
  { n: 2, id: 'v4-shot2', start: 3.6, duration: 4.0, title: 'The ask' },
  { n: 3, id: 'v4-shot3', start: 7.6, duration: 4.4, title: 'The op' },
  { n: 4, id: 'v4-shot4', start: 12.0, duration: 3.6, title: 'The check' },
  { n: 5, id: 'v4-shot5', start: 15.6, duration: 3.6, title: 'Every frame' },
  { n: 6, id: 'v4-shot6', start: 19.2, duration: 4.0, title: 'Cut into motion' },
  { n: 7, id: 'v4-shot7', start: 23.2, duration: 4.0, title: 'Resolve' },
];

/** The last shot ends here; the film is 1632 frames. */
export const FILM_SECONDS = 27.2;
/**
 * No handles. A bake clamps `useFrame()` to the composition's first and last frame, so every
 * handle frame at either end renders the same picture — 12 handles gave each shot a 13-frame still
 * head and a 13-frame still tail, which is exactly the defect `CAMERA-FROZEN` reports. The joins
 * need no overlap anyway: they are hard cuts on a carried object.
 */
export const HANDLES = 0;
export const FILM_FPS = 60;

export function bakedFromEnv(raw: string | undefined): Set<number> {
  const out = new Set<number>();
  for (const part of (raw ?? '').split(',')) {
    const n = Number.parseInt(part.trim(), 10);
    if (Number.isInteger(n) && n >= 1 && n <= BEATS.length) out.add(n);
  }
  return out;
}

/** Where a layer starts sampling its file: file frame HANDLES is composition frame 0. */
export function sourceOffset(): number {
  return HANDLES / FILM_FPS;
}


export function layersFor(baked: Set<number>): unknown[] {
  const layers: unknown[] = [
    {
      id: 'base',
      kind: 'solid',
      start: 0,
      duration: FILM_SECONDS,
      transform: {},
      opacity: 1.0,
      blend: 'normal',
      solid: { color: GROUND },
    },
  ];
  for (const beat of BEATS) {
    if (baked.has(beat.n)) {
      layers.push({
        id: `shot${beat.n}`,
        kind: 'video',
        start: beat.start,
        duration: beat.duration,
        transform: {},
        opacity: 1.0,
        blend: 'normal',
        source: beat.id,
        media: { offset: sourceOffset() },
      });
    } else {
      layers.push({
        id: `slot-b${beat.n}`,
        kind: 'solid',
        start: beat.start,
        duration: beat.duration,
        transform: {},
        opacity: 1.0,
        blend: 'normal',
        solid: { color: GROUND },
      });
    }
  }
  return layers;
}

export function ops(baked: Set<number>): unknown[] {
  const missing = BEATS.filter((b) => !baked.has(b.n)).map((b) => `B${b.n} ${b.title}`);
  return [
    { op: 'set-prop', path: 'fps', value: [60, 1], reason: 'the film runs at 60 fps' },
    { op: 'delete-comp', comp: 'main', reason: 'the starter comp is replaced by the film' },
    {
      op: 'create-comp',
      comp: 'main',
      size: [1920, 1080],
      duration: FILM_SECONDS,
      reason:
        `flagship v4: seven shots, hard cuts, 27.2 s; baked: ${[...baked].sort((a, b) => a - b).join(',') || 'none'}` +
        (missing.length > 0 ? `; placeholders: ${missing.join(', ')}` : ''),
      layers: layersFor(baked),
    },
    {
      op: 'set-prop',
      path: 'comp:main/shutter',
      value: 180.0,
      reason: 'a 180 degree shutter, so the fast entrances carry motion blur',
    },
  ];
}

if (import.meta.main && process.argv.includes('--beats')) {
  for (const beat of BEATS) process.stdout.write(`${beat.n} ${beat.start} ${beat.duration}\n`);
} else if (import.meta.main && process.argv.includes('--handles')) {
  process.stdout.write(`${HANDLES}\n`);
} else if (import.meta.main) {
  const baked = bakedFromEnv(process.env.FLAGSHIP_BAKED);
  process.stdout.write(JSON.stringify(ops(baked), null, 2) + '\n');
  const summary = BEATS.map((b) => `B${b.n} ${baked.has(b.n) ? 'baked' : 'placeholder'}`).join(', ');
  process.stderr.write(`assemble: ${summary}\n`);
}
