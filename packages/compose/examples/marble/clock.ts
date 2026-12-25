/** The clock of the first shot: how fast the world runs, and what time it is there. Real until the edge, then slower and slower, until the water. */
import { EARLY, HITS } from './drop.ts';
import { curve } from './rig.ts';

/** Seconds of the bake for a moment under slow time: a crawl while it goes in, then faster as the water closes. */
const crawl = (t: number) => { const u = Math.max(0, t - 3.6); return 0.005 + 0.0062 * t + 0.0075 * u * u; };
const SLOWS = 5.75; const FROM = 1; const SLOWEST = Math.log(0.0062); const WATER = HITS - EARLY + crawl(FROM); const STEP = 1 / 480;
/** Time falls from full speed to a sixth, waits there through the drop, and falls again to a crawl just over the water. `fall`: how long it waits. */
const speeds = (fall: number) => { const c = curve([SLOWS, 6.45, 6.45 + fall, 6.45 + fall + 0.55], [0, Math.log(0.16), Math.log(0.15), SLOWEST]); return (t: number) => (t <= SLOWS ? 1 : t >= 6.45 + fall + 0.55 ? 0.0062 : Math.exp(Math.min(0, Math.max(SLOWEST, c(t))))); };
const run = (fall: number) => { const v = speeds(fall); const l = [SLOWS]; for (let i = 0; i * STEP < 0.7 + fall + 0.55; i++) l.push(l[i]! + v(SLOWS + (i + 0.5) * STEP) * STEP); return l; };
// The wait is found so that the crawl begins exactly where the bake is.
const FALL = (() => { let [a, b] = [0.05, 4]; for (let i = 0; i < 50; i++) { const m = (a + b) / 2; if (run(m).at(-1)! < WATER) a = m; else b = m; } return (a + b) / 2; })(); const CLOCK = run(FALL);
/** When the crawl begins. */
export const ENTERS = SLOWS + (CLOCK.length - 1) * STEP;
/** When this shot hands over to the sea: the marble is still on its way down, water and air all around it. */
export const OVER = ENTERS + 2.85;
export const world = (t: number): number => { if (t <= SLOWS) return t; const i = (t - SLOWS) / STEP; if (i >= CLOCK.length - 1) return CLOCK.at(-1)! + crawl(FROM + t - ENTERS) - crawl(FROM); const k = Math.floor(i); return CLOCK[k]! + (CLOCK[k + 1]! - CLOCK[k]!) * (i - k); };
