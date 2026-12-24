/** The marble leaves the sea as a whale does: aslant, dragging a sheet of water after it. Plain numbers; `bun rise.ts` writes the bake. Seconds are real ones, metres from the calm surface. */
export const BIG = 2.1; export const LEAVES = 0.42; export const CELL = 0.13; export const BOX = { half: 11, deep: 6, high: 15 };
const [UP, ALONG, FALLS, FROM] = [12.5, 5.6, 3.4, -5.4];
/** How far along and how high. */
export function rise(t: number): [number, number] { const d = t - LEAVES; return [FROM + ALONG * d, UP * d - (d > 0 ? FALLS * d * d : 0)]; }
if ((import.meta as { main?: boolean }).main) { const keys = []; for (let t = 0; t <= 3.2; t += 0.02) { const [x, y] = rise(t); keys.push({ t: +t.toFixed(3), at: [+x.toFixed(4), +y.toFixed(4), 0] }); } const h = BOX.half; console.log(JSON.stringify({ kind: 'liquid', fps: 48, seconds: 2.9, note: 'The marble bursts out of the sea.', low: [-h, -BOX.deep, -h], size: [2 * h, BOX.deep + BOX.high, 2 * h], cell: CELL, splash: 0.97, foam: 0.35, open: ['y+'], fill: [{ shape: { form: { box: { half: [h, BOX.deep / 2, h] } }, at: [0, -BOX.deep / 2, 0] } }], solids: [{ form: { sphere: { r: BIG } }, keys }] })); }
