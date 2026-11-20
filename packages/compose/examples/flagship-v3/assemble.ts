/**
 * Assembly for flagship v3: the seven story beats on one 28.0 s timeline, 1920x1080 at 60 fps.
 *
 *   FLAGSHIP_BAKED=1,2 bun assemble.ts > assemble.ops.json
 *
 * The output is plain JSON ops for `kin apply --ops`. Each beat becomes a layer at its story start:
 * a baked beat is a `video` layer sampling compose asset `v3-beatN`; an unbaked beat is a solid
 * placeholder in its background colour, so a missing beat is visible in the render instead of
 * silently absent. Beats are baked with HANDLES frames of pre-roll and post-roll and overlap by
 * their join's length, so every join has two live shots.
 *
 * Joins are deliberately varied: six joins, six different transitions. Round 1 of the ratings said
 * "you are using the same transition for everything", so this file cannot repeat one.
 */

const PAPER = '#F4F2ED';
const INK = '#111214';
const COBALT = '#2B50FF';

interface Beat {
  n: number;
  start: number;
  end: number;
  bg: string;
  title: string;
}

/** The story table in docs/FLAGSHIP-V3.md. */
export const BEATS: Beat[] = [
  { n: 1, start: 0.0, end: 3.5, bg: INK, title: 'One command' },
  { n: 2, start: 3.5, end: 8.5, bg: INK, title: 'Typed, reversible ops' },
  { n: 3, start: 8.5, end: 13.0, bg: PAPER, title: 'The engine checks its work' },
  { n: 4, start: 13.0, end: 17.0, bg: PAPER, title: 'Same input, same pixels' },
  { n: 5, start: 17.0, end: 21.5, bg: INK, title: 'Velocity-matched pairs' },
  { n: 6, start: 21.5, end: 25.0, bg: INK, title: 'Cameras on smooth paths' },
  { n: 7, start: 25.0, end: 28.0, bg: COBALT, title: 'Resolve' },
];

export const FILM_SECONDS = 28.0;
export const HANDLES = 18;
export const FILM_FPS = 60;

export interface Join {
  from: number;
  to: number;
  id: string;
  seconds: number;
}

/** Six joins, six ids: the round-1 complaint was one transition used everywhere. */
export const JOINS: Join[] = [
  { from: 1, to: 2, id: 'push-left', seconds: 0.4 },
  { from: 2, to: 3, id: 'whip-left', seconds: 0.3 },
  // `scale-through` wants the incoming shot above the outgoing one in the stack, and this film
  // stacks chronologically. `push-down` is the same family and needs no re-stack.
  { from: 3, to: 4, id: 'push-down', seconds: 0.35 },
  { from: 4, to: 5, id: 'push-up', seconds: 0.4 },
  { from: 5, to: 6, id: 'whip-right', seconds: 0.3 },
  { from: 6, to: 7, id: 'cross-dolly', seconds: 0.35 },
];

export function bakedFromEnv(raw: string | undefined): Set<number> {
  const out = new Set<number>();
  for (const part of (raw ?? '').split(',')) {
    const n = Number.parseInt(part.trim(), 10);
    if (Number.isInteger(n) && n >= 1 && n <= BEATS.length) out.add(n);
  }
  return out;
}

const round = (x: number) => Math.round(x * 1000) / 1000;

export function preRoll(beat: Beat): number {
  const join = JOINS.find((j) => j.to === beat.n);
  return join ? join.seconds / 2 : 0;
}

export function postRoll(beat: Beat): number {
  const join = JOINS.find((j) => j.from === beat.n);
  return join ? join.seconds / 2 : 0;
}

export function layerStart(beat: Beat): number {
  return round(beat.start - preRoll(beat));
}

export function beatDuration(beat: Beat): number {
  return round(beat.end - beat.start + preRoll(beat) + postRoll(beat));
}

/** The file offset at the layer's start: file frame HANDLES is composition frame 0. */
export function sourceOffset(beat: Beat): number {
  return HANDLES / FILM_FPS - preRoll(beat);
}

/** Bottom to top: later beats below, so an earlier beat reveals the next one as it leaves. */
export function stackOrder(): Beat[] {
  return [6, 7, 5, 4, 3, 2, 1].map((n) => BEATS.find((b) => b.n === n)!);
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
      solid: { color: PAPER },
    },
  ];
  for (const beat of stackOrder()) {
    const duration = beatDuration(beat);
    if (baked.has(beat.n)) {
      layers.push({
        id: `beat${beat.n}`,
        kind: 'video',
        start: layerStart(beat),
        duration,
        transform: {},
        opacity: 1.0,
        blend: 'normal',
        source: `v3-beat${beat.n}`,
        media: { offset: sourceOffset(beat) },
      });
    } else {
      layers.push({
        id: `slot-b${beat.n}`,
        kind: 'solid',
        start: layerStart(beat),
        duration,
        transform: {},
        opacity: 1.0,
        blend: 'normal',
        solid: { color: beat.bg },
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
        `flagship v3: seven beats on 28.0 s; baked: ${[...baked].sort((a, b) => a - b).join(',') || 'none'}` +
        (missing.length > 0 ? `; placeholders: ${missing.join(', ')}` : ''),
      layers: layersFor(baked),
    },
    {
      op: 'set-prop',
      path: 'comp:main/shutter',
      value: 180.0,
      reason: 'film default: a 180 degree shutter, so fast moves carry motion blur',
    },
  ];
}

if (import.meta.main && process.argv.includes('--beats')) {
  for (const beat of BEATS) process.stdout.write(`${beat.n} ${beat.start} ${beat.end} ${beat.bg}\n`);
} else if (import.meta.main && process.argv.includes('--joins')) {
  for (const j of JOINS) {
    const boundary = BEATS.find((b) => b.n === j.from)!.end;
    process.stdout.write(`${j.from} ${j.to} ${j.id} ${j.seconds} ${round(boundary - j.seconds / 2)}\n`);
  }
} else if (import.meta.main && process.argv.includes('--handles')) {
  process.stdout.write(`${HANDLES}\n`);
} else if (import.meta.main) {
  const baked = bakedFromEnv(process.env.FLAGSHIP_BAKED);
  process.stdout.write(JSON.stringify(ops(baked), null, 2) + '\n');
  const summary = BEATS.map((b) => `B${b.n} ${baked.has(b.n) ? 'baked' : 'placeholder'}`).join(', ');
  process.stderr.write(`assemble: ${summary}\n`);
}
