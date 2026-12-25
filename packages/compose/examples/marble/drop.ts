/** Where the marble is from the bench to the bottom of the glass. Plain numbers, used by the scenes and to write the bake (`bun drop.ts`). */
export const R = 0.012; export const EDGE = 0.42; export const LEAVES = 6.1; const OUT = 0.22; const G = 9.81; /** It falls harder than on Earth: played this slowly nobody can tell, and the water leaps as it should. */ const FALL = 27;
/** The glass: outer radius, wall, height; where its foot stands; how high the water is in it. */
export const GLASS = { r: 0.043, wall: 0.0028, high: 0.13, x: 0, y: -0.4, z: 0, water: 0.095 };
/** When the shaking gets it going, and how long it takes to come up to speed. */ export const WAKES = 1.9; const ROLLS = 3.9;
const side = (t: number) => 0.02 * Math.sin(t * 0.5);
const fallen = Math.sqrt((2 * (R - (GLASS.y + GLASS.water))) / FALL); /* It rolls round the edge of the bench, not through it: that much further out. */ const ROUND = 0.0085; GLASS.x = EDGE + OUT * fallen + ROUND + 0.002; GLASS.z = side(LEAVES);
/** When its middle is level with the water. */
export const HITS = LEAVES + fallen;
/** Through the water: pushed on by its weight, held back by the water it moves (added mass) and by drag; it stops on the bottom. */
const wet = (() => { const l: Array<[number, number, number, number]> = []; let [x, y, u, v] = [EDGE + OUT * fallen + ROUND, GLASS.y + GLASS.water, OUT, -FALL * fallen]; const h = 1e-5; const floor = GLASS.y + GLASS.wall + R; for (let i = 0; i <= 60000; i++) { if (i % 50 === 0) l.push([i * h, x, y, v]); const s = Math.hypot(u, v); const k = ((3 / 8) * 0.45 * s) / R; const m = 2.5 + 0.5; u += (h * -k * u) / m; v += h * ((-1.5 * G - k * v) / m); x += u * h; y += v * h; if (y < floor) { y = floor; v = -v * 0.3; u *= 0.6; if (Math.abs(v) < 0.02) v = 0; } } return l; })();
export function track(t: number): { x: number; y: number; z: number; way: number } {
  const d = LEAVES - t; if (d >= 0) { /* It lies still until the bench begins to shake, trembles, and is off. */ const u = Math.min(1, Math.max(0, (t - WAKES) / ROLLS)); const x = EDGE - OUT * (d < LEAVES - WAKES - ROLLS ? d : LEAVES - WAKES - ROLLS) - OUT * ROLLS * (0.5 - (u ** 3 - u ** 4 / 2)); return { x, y: R, z: side(t < WAKES ? WAKES : t), way: x }; }
  const k = Math.min(1, -d / 0.026); if (t < HITS) return { x: EDGE - OUT * d + ROUND * k * (2 - k), y: R - 0.5 * FALL * d * d, z: GLASS.z, way: EDGE - OUT * d }; const i = Math.min(wet.length - 1.001, (t - HITS) / 5e-4); const a = wet[Math.floor(i)]!; const b = wet[Math.floor(i) + 1]!; const f = i - Math.floor(i); return { x: a[1] + (b[1] - a[1]) * f, y: a[2] + (b[2] - a[2]) * f, z: GLASS.z, way: EDGE + OUT * (HITS - LEAVES) + 0.1 * (t - HITS) };
}
/** The bake begins this long before the marble is level with the water, and runs in real seconds. */
export const EARLY = 0.016;
export function spec(cell: number): object { const keys = []; for (let t = 0; t <= 0.4; t += 0.001) { const p = track(HITS - EARLY + t); keys.push({ t: +t.toFixed(4), at: [+(p.x - GLASS.x).toFixed(6), +(p.y - GLASS.y).toFixed(6), 0] }); } const w = GLASS.r - GLASS.wall; return { kind: 'liquid', fps: 480, seconds: 0.3, note: 'The marble falls into the glass.', seat: 0.6, low: [-0.047, 0, -0.047], size: [0.094, 0.24, 0.094], cell, splash: 0.97, foam: 0.7, open: ['x-', 'x+', 'y+', 'z-', 'z+'], fill: [{ shape: { form: { cylinder: { r: w, half: (GLASS.water - GLASS.wall) / 2 } }, at: [0, GLASS.wall + (GLASS.water - GLASS.wall) / 2, 0] } }], solids: [{ form: { cylinder: { r: GLASS.r, half: GLASS.high / 2, open: GLASS.wall } }, at: [0, GLASS.high / 2, 0] }, { form: { sphere: { r: R } }, keys }] }; }
if ((import.meta as { main?: boolean }).main) console.log(JSON.stringify(spec(Number(process.argv[2] ?? 0.0009))));
