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
 * A flat paper base sits at the bottom so no gap can show. Whip transitions are not written here:
 * build.sh applies `kin moves apply whip-left` at each beat boundary (Kinema's own verb).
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

/**
 * Whip length in seconds. A beat exits with `kin moves apply whip-left` over the next beat, so it
 * runs this long past its boundary, and the next beat sits underneath it. (`whip-left` moves a
 * layer out to the left, so it can only be an exit; the incoming beat is the one revealed.)
 */
export const WHIP_SECONDS = 0.3;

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

/** The whip's end is a boundary, so every beat but the last runs WHIP_SECONDS past its end. */
export function beatDuration(beat: Beat): number {
  const isLast = beat.n === BEATS[BEATS.length - 1]!.n;
  return round(beat.end - beat.start + (isLast ? 0 : WHIP_SECONDS));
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
  for (const beat of [...BEATS].reverse()) {
    const duration = beatDuration(beat);
    if (baked.has(beat.n)) {
      layers.push({
        id: `beat${beat.n}`,
        kind: 'video',
        start: beat.start,
        duration,
        transform: {},
        opacity: 1.0,
        blend: 'normal',
        source: `v2-beat${beat.n}`,
      });
    } else {
      layers.push({
        id: `slot-b${beat.n}`,
        kind: 'solid',
        start: beat.start,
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
  // `bun assemble.ts --beats` prints "n start end bg" per beat, for build.sh's whip step.
  for (const beat of BEATS) process.stdout.write(`${beat.n} ${beat.start} ${beat.end} ${beat.bg}\n`);
} else if (import.meta.main) {
  const baked = bakedFromEnv(process.env.FLAGSHIP_BAKED);
  process.stdout.write(JSON.stringify(ops(baked), null, 2) + '\n');
  const summary = BEATS.map((b) => `B${b.n} ${baked.has(b.n) ? 'baked' : 'placeholder'}`).join(', ');
  process.stderr.write(`assemble: ${summary}\n`);
}
