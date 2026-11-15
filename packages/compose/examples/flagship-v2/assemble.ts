/**
 * Assembly for flagship v2: emits the Kinema ops that put the seven beats on one 24.5 s timeline.
 *
 *   FLAGSHIP_BAKED=1,2 bun assemble.ts > assemble.ops.json
 *
 * The output is plain JSON ops for `kin apply --ops`: fps 60, the starter `main` comp replaced by
 * a 1920x1080 comp of 24.5 s. Each beat becomes one layer at its storyboard start:
 *   - a baked beat (listed in FLAGSHIP_BAKED) is a `video` layer sampling compose asset `v2-beatN`
 *     (the asset itself is written by `kin compose add`, which build.sh runs first);
 *   - an unbaked beat is a `solid` placeholder in its background colour, id `slot-bN`, so the
 *     timeline stays whole and missing beats are visible in the render, never silently absent.
 * A flat paper base sits at the bottom so no gap can show. Each beat is baked with HANDLES frames
 * of pre-roll and post-roll (its first and last frame held), and the beats overlap by their join's
 * length, so every join has two live shots. Transitions are not written here: build.sh applies one
 * `kin transitions apply <id>` per join (JOINS), both shots moving at the same speed (Kinema's own verb).
 *
 * Deterministic: the same FLAGSHIP_BAKED gives the same bytes. Times are seconds.
 */

const PAPER = '#F4F2ED';
const INK = '#111214';
const COBALT = '#2B50FF';

interface Beat {
  n: number;
  start: number;
  end: number;
  /** The flat background the beat uses; also the colour of its placeholder. */
  bg: string;
  /** Storyboard title, for the reason strings and the placeholder label. */
  title: string;
}

/** The storyboard timeline (docs/FLAGSHIP-V2.md, "Beat sheet"). */
export const BEATS: Beat[] = [
  { n: 1, start: 0.0, end: 3.2, bg: PAPER, title: 'Dot to line' },
  { n: 2, start: 3.2, end: 7.0, bg: INK, title: 'Code to cards' },
  { n: 3, start: 7.0, end: 10.5, bg: PAPER, title: 'Stack' },
  { n: 4, start: 10.5, end: 15.0, bg: INK, title: 'Depth' },
  { n: 5, start: 15.0, end: 19.0, bg: PAPER, title: 'Time is a keyframe' },
  { n: 6, start: 19.0, end: 22.0, bg: PAPER, title: 'Hits' },
  { n: 7, start: 22.0, end: 24.5, bg: COBALT, title: 'Resolve' },
];

export const FILM_SECONDS = 24.5;

/** Frames baked on each side of every beat (`kin compose bake --handles`): the pre-roll and post-roll. */
export const HANDLES = 16;

/** The film's frame rate; the beats are baked at it, so HANDLES frames are HANDLES / FILM_FPS seconds. */
export const FILM_FPS = 60;

/**
 * The six joins, one transition each (`kin transitions apply <id>`). A join of `seconds` is centred on
 * the storyboard boundary: the outgoing beat runs seconds/2 past it and the incoming beat starts
 * seconds/2 before it, so both shots are live for the whole window. Durations stay in 0.3 to 0.45 s.
 */
export interface Join {
  from: number;
  to: number;
  id: string;
  seconds: number;
}

export const JOINS: Join[] = [
  { from: 1, to: 2, id: 'push-left', seconds: 0.4 },
  { from: 2, to: 3, id: 'push-left', seconds: 0.4 },
  { from: 3, to: 4, id: 'whip-left', seconds: 0.3 },
  { from: 4, to: 5, id: 'push-up', seconds: 0.4 },
  { from: 5, to: 6, id: 'whip-left', seconds: 0.3 },
  { from: 6, to: 7, id: 'cross-dolly', seconds: 0.35 },
];

/** Beat numbers that have a bake, from FLAGSHIP_BAKED (for example "1,2"). */
export function bakedFromEnv(raw: string | undefined): Set<number> {
  const out = new Set<number>();
  for (const part of (raw ?? '').split(',')) {
    const n = Number.parseInt(part.trim(), 10);
    if (Number.isInteger(n) && n >= 1 && n <= BEATS.length) out.add(n);
  }
  return out;
}

const round = (x: number) => Math.round(x * 1000) / 1000;

/** Seconds the beat starts early: half the join that brings it in (0 for beat 1). */
export function preRoll(beat: Beat): number {
  const join = JOINS.find((j) => j.to === beat.n);
  return join ? join.seconds / 2 : 0;
}

/** Seconds the beat runs past its end: half the join that takes it out (0 for the last beat). */
export function postRoll(beat: Beat): number {
  const join = JOINS.find((j) => j.from === beat.n);
  return join ? join.seconds / 2 : 0;
}

/** The layer starts early by its pre-roll, so both shots of a join are on screen for the window. */
export function layerStart(beat: Beat): number {
  return round(beat.start - preRoll(beat));
}

/** The layer lasts the storyboard length plus both overlaps. */
export function beatDuration(beat: Beat): number {
  return round(beat.end - beat.start + preRoll(beat) + postRoll(beat));
}

/**
 * The layer's source offset in seconds: at the storyboard start the layer is at local time preRoll,
 * so the file reads HANDLES / FILM_FPS there, which is composition frame 0 (file HANDLES).
 */
export function sourceOffset(beat: Beat): number {
  return HANDLES / FILM_FPS - preRoll(beat);
}

/**
 * Stack order, bottom to top. Beat 7 sits above beat 6 because the cross-dolly into beat 7 needs the
 * incoming shot above the outgoing one (kin transitions refuses otherwise); the other joins do not care.
 */
export function stackOrder(): Beat[] {
  return [6, 7, 5, 4, 3, 2, 1].map((n) => BEATS.find((b) => b.n === n)!);
}

/**
 * The main comp's layers, bottom to top. Later beats sit lower, so each earlier beat is on top
 * while it whips out and reveals the next one beneath it.
 */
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
        source: `v2-beat${beat.n}`,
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
        `flagship v2: seven beats on 24.5 s; baked: ${[...baked].sort((a, b) => a - b).join(',') || 'none'}` +
        (missing.length > 0 ? `; placeholders: ${missing.join(', ')}` : ''),
      layers: layersFor(baked),
    },
    {
      op: 'set-prop',
      path: 'comp:main/shutter',
      value: 180.0,
      reason: 'film default: a 180 degree shutter, so the whips and the fast moves carry motion blur',
    },
  ];
}

// Run as a script only when executed directly (bun assemble.ts), not when imported by a test.
if (import.meta.main && process.argv.includes('--beats')) {
  // `bun assemble.ts --beats` prints "n start end bg" per beat, for build.sh's bake and placeholder loops.
  for (const beat of BEATS) process.stdout.write(`${beat.n} ${beat.start} ${beat.end} ${beat.bg}\n`);
} else if (import.meta.main && process.argv.includes('--joins')) {
  // `--joins` prints "from to id seconds window_start" per join: build.sh's transition step.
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
