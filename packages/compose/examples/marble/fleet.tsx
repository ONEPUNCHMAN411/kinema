/** The fleet over the Earth, and the marble that ends it. Units of 10 km. */
import { useMemo } from 'react';
import * as THREE from 'three';
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js';
import { useLoaded } from '../../src/index.ts';
import { FilmCanvas } from '../../src/three/index.ts';
import { aroundPicture, earth, earthMaps, RADIUS, type Earth, type EarthMaps } from './earth.ts';
import { clamp, dice, ease, glide, lerp, marble, part, shine, V } from './kit.ts';
import { hold, JOINS, views } from './rig.ts';

/** Three kinds of ship, our own: masks of blocks, mirrored left to right. o: a block, *: a block that glows. */
export const MASKS = [
  ['.o...o...o.', '..oo.o.oo..', '..ooooooo..', '.oo*ooo*oo.', 'ooooooooooo', 'o..ooooo..o', 'o.oo.o.oo.o', '...o...o...'],
  ['....ooo....', '..ooooooo..', '.ooooooooo.', 'oo**ooo**oo', 'ooooooooooo', '.oo.ooo.oo.', 'oo..o.o..oo', '.o.o...o.o.'],
  ['oo.......oo', 'oooo...oooo', '.ooooooooo.', '..o*ooo*o..', '..ooooooo..', '.ooooooooo.', 'oo.o.o.o.oo', 'o..o...o..o'],
];
export interface Bit { at: THREE.Vector3; glow: boolean; size: number; /** how dark or pale its plate is, 0 to 1 */ tone?: number; /** a lit window */ lamp?: boolean }
/** The mothership: left half and middle column; the right half is its mirror. */
const HALF = ['...........o..', '.....o....oo..', '.....oo..ooooo', 'o.....oooooooo', 'oo..oooooooooo', 'ooooooo**ooooo', 'oooooo****oo**', 'ooooooo**ooo**', '.ooooooooooooo', '..oooo.oooo.oo', '...oo...oo..oo', '...o....oo...o', '.........o...*'];
const MOTHER = HALF.map((h) => h + [...h.slice(0, 13)].reverse().join(''));
/** Small cubes of a shape drawn in blocks: every block a stack in depth, thicker away from the edge, its surface nibbled and built up. */
function cubesOf(m: string[], fine: number, seed: number, reachOf: number, thick: (edge: number) => number, rough: number): Bit[] {
  const [W, H] = [m[0]!.length, m.length]; const has = (x: number, y: number) => m[y]?.[x] !== undefined && m[y]![x] !== '.'; const l: Bit[] = [];
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) { if (!has(x, y)) continue; let edge = reachOf + 1; for (let r = 1; r <= reachOf && edge > reachOf; r++) for (const [p, q] of [[r, 0], [-r, 0], [0, r], [0, -r]] as const) if (!has(x + p, y + q)) { edge = r; break; } const glow = m[y]![x] === '*'; const deep = thick(edge);
    for (let i = 0; i < fine; i++) for (let j = 0; j < fine; j++) { const id = seed * 9973 + (y * W + x) * 97 + i * 11 + j; const D = Math.round(deep * fine * (glow ? 0.62 : 1 - rough / 2 + rough * dice(id, 1))); for (let k = -D; k <= D; k++) { const inside = Math.abs(k) < D - 1 && i > 0 && i < fine - 1 && j > 0 && j < fine - 1; if (inside && edge > 1) continue; if (!inside && edge > 2 && Math.abs(k) < D - 2) continue; if (!glow && Math.abs(k) >= D - 1 && dice(id, k + 50) > 0.88) continue; l.push({ at: V(x - (W - 1) / 2 + (i + 0.5) / fine - 0.5, (H - 1) / 2 - y - (j + 0.5) / fine + 0.5, k / fine), glow: glow && Math.abs(k) >= D - 1, size: 1 / fine }); } } }
  return l;
}
export const shipCubes = (kind: number, seed: number): Bit[] => cubesOf(MASKS[kind % 3]!, 3, seed, 3, (e) => Math.min(3, e) + 0.5, 0.16);
/**
 * Twenty-seven blocks across, seven cubes to a block. Built like something that was built: decks that step up towards the middle, plates of two
 * sizes at their own heights, trenches between them, towers; behind grilles, what drives it; fittings, and rows of windows, by which its size can be read.
 */
export function motherCubes(): Bit[] {
  const F = 7; const [W, H] = [27, 13]; const [U, D] = [W * F, H * F]; const cell = (u: number, v: number) => MOTHER[Math.floor(v / F)]?.[Math.floor(u / F)]; const solid = (u: number, v: number) => { const c = cell(u, v); return c !== undefined && c !== '.'; }; const hot = (u: number, v: number) => cell(u, v) === '*';
  // How far in from the outline, in cubes, by sweeps over the grid.
  const far = new Float32Array(U * D).fill(999); for (let v = 0; v < D; v++) for (let u = 0; u < U; u++) if (!solid(u, v)) far[v * U + u] = 0; const at = (u: number, v: number) => (u < 0 || v < 0 || u >= U || v >= D ? 0 : far[v * U + u]!); for (let v = 0; v < D; v++) for (let u = 0; u < U; u++) far[v * U + u] = Math.min(at(u, v), at(u - 1, v) + 1, at(u, v - 1) + 1, at(u - 1, v - 1) + 1.41, at(u + 1, v - 1) + 1.41); for (let v = D - 1; v >= 0; v--) for (let u = U - 1; u >= 0; u--) far[v * U + u] = Math.min(at(u, v), at(u + 1, v) + 1, at(u, v + 1) + 1, at(u + 1, v + 1) + 1.41, at(u - 1, v + 1) + 1.41);
  const mirror = (u: number) => Math.min(u, U - 1 - u); const plate = (u: number, v: number) => { const m = mirror(u); const [p, q] = [Math.floor(m / 11), Math.floor((v + 3) / 9)]; const row = Math.floor(dice(p * 13 + q * 7, 85) * 3); return { m, big: p * 31 + q * 17, small: Math.floor(m / 4) * 53 + Math.floor((v + row) / 5) * 29 }; };
  const high = (u: number, v: number): number => { if (!solid(u, v)) return -1; const { m, big, small } = plate(u, v); const deck = Math.floor(at(u, v) / 5); if (hot(u, v)) return 3 + deck * 7; let h = 6 + deck * 7 + Math.floor(dice(big, 81) * 6) + (dice(small, 82) > 0.6 ? 1 + Math.floor(dice(small, 83) * 3) : 0); if (m % 11 === 0 || (v + 3) % 9 === 0) h -= 3; if (deck >= 1 && dice(small, 84) > 0.95) h += 6 + Math.floor(12 * dice(small, 88)); return Math.max(1, h); };
  const l: Bit[] = []; for (let v = 0; v < D; v++) for (let u = 0; u < U; u++) {
    const h = high(u, v); if (h < 0) continue; const sides = [high(u - 1, v), high(u + 1, v), high(u, v - 1), high(u, v + 1)]; const low = Math.min(...sides); const { m, big, small } = plate(u, v); const tone = 0.55 * dice(big, 91) + 0.45 * dice(small, 92); const [x, y] = [(u + 0.5) / F - W / 2, H / 2 - (v + 0.5) / F]; const back = -Math.round(6 + h * 0.6);
    // The top, and as much of the sides as stands clear of the neighbours; the back is a plain shell.
    const grille = hot(u, v) && m % 4 !== 0 && v % 6 !== 0; for (let k = h; k > Math.max(low < 0 ? back : low - 1, back); k--) l.push({ at: V(x, y, k / F), glow: k === h && grille, size: 1 / F, tone }); l.push({ at: V(x, y, back / F), glow: false, size: 1 / F, tone }); if (hot(u, v)) continue;
    // Fittings on the plates; windows in rows, on the plates and down the tall sides.
    const id = m * 7 + v * 911; if (dice(id, 93) > 0.64) { const w = 0.3 + 0.4 * dice(id, 94); l.push({ at: V(x + (m === u ? 1 : -1) * (dice(id, 95) - 0.5) * 0.4 / F, y + (dice(id, 96) - 0.5) * 0.4 / F, (h + 0.5 + w * 0.4) / F), glow: false, size: w / F, tone: dice(id, 97) }); }
    const lived = dice(Math.floor(m / 7) * 41 + Math.floor(v / 5), 87) > 0.58; if (lived && v % 3 === 0 && dice(id, 86) > 0.5) l.push({ at: V(x, y, (h + 0.42) / F), glow: false, lamp: true, size: 0.26 / F });
    if (lived) sides.forEach((s, i) => { for (let k = Math.max(s, back) + 2; k < h; k += 3) if (s < h - 3 && dice(id + k * 13, 98 + i) > 0.55) l.push({ at: V(x + (i === 0 ? -0.42 : i === 1 ? 0.42 : 0) / F, y + (i === 2 ? 0.42 : i === 3 ? -0.42 : 0) / F, k / F), glow: false, lamp: true, size: 0.26 / F }); });
  }
  return l;
}

const HULL = 7.5; /** From where the Earth is last seen, how it is turned, and where its sun stands: the marble on the bench shows the very same. */
export const LEAVES_FROM = V(0.16, 0.3, 1).normalize(); export const TURNED = new THREE.Euler(0.55, 2.2, 0.25); export const SUN = V(-0.86, 0.36, 0.12).normalize();
export const EARTH = V(-40, -RADIUS - 34, -90); const MOTHER_AT = V(10, 46, -62); const TURN = new THREE.Quaternion().setFromEuler(new THREE.Euler(0.3, -0.62, 0.06, 'YXZ'));
export interface Ship { at: THREE.Vector3; size: number; turn: THREE.Quaternion; kind: number; dive: number; drift: THREE.Vector3 }
/** One huge ship and what flies with it: loose wedges that keep their own distance and heading, small ones ahead, heavy ones close in, some already on their way down. */
export function armada(mother: THREE.Vector3): Ship[] {
  const l: Ship[] = [{ at: mother.clone(), size: HULL, turn: TURN.clone(), kind: 3, dive: 0, drift: V(0.12, -0.35, 0.3) }]; const back = TURN.clone().invert();
  const groups: Array<[number, number, number, number, number, number]> = [[-62, -32, 78, 9, 0.3, 0.5], [44, -26, 92, 6, 0.22, -0.4], [-96, 10, 10, 6, 0.75, 0.3], [94, -34, 44, 8, 0.34, -0.7], [-128, 34, -40, 5, 1.05, 0.6], [-30, -14, 96, 5, 0.17, 0.1], [128, 6, -40, 5, 0.9, -0.5], [-20, -50, 20, 7, 0.36, 0], [-84, 46, 30, 6, 0.42, 0.4]];
  let id = 0; for (const [x, y, z, n, size, yaw] of groups) for (let i = 0; i < n; i++) { const row = Math.floor((Math.sqrt(8 * i + 1) - 1) / 2); const col = i - (row * (row + 1)) / 2 - row / 2; for (let tries = 0; tries < 30; tries++) { const k = id * 40 + tries; const s = size * (0.7 + 0.75 * dice(k, 1) ** 2); const gap = 15 * size; const at = V(mother.x + x + col * gap * 1.25 + (dice(k, 2) - 0.5) * gap * 1.2, mother.y + y - row * gap * 0.62 + (dice(k, 3) - 0.5) * gap * 1.2, mother.z + z - row * gap * 0.8 + (dice(k, 4) - 0.5) * gap * 1.8); const q = at.clone().sub(mother).applyQuaternion(back); const clear = 6 * s; if (Math.abs(q.x) < 13.5 * HULL + clear && Math.abs(q.y) < 6.5 * HULL + clear && Math.abs(q.z) < 7 * HULL + clear) continue; if (l.slice(1).some((o) => o.at.distanceTo(at) < 7.2 * (o.size + s))) continue; const dive = dice(k, 5) > 0.74 && size < 0.8 ? 0.4 + dice(k, 6) : 0; l.push({ at, size: s, turn: new THREE.Quaternion().setFromEuler(new THREE.Euler(0.12 + 0.3 * (dice(k, 7) - 0.5) + dive * 0.35, yaw + 0.5 * (dice(k, 8) - 0.5), 0.5 * (dice(k, 9) - 0.5))), kind: Math.floor(dice(k, 10) * 3), dive, drift: V(yaw * 1.6 + (dice(k, 11) - 0.5) * 1.4, -0.7 - 0.8 * dice(k, 12), 1.2 * (dice(k, 13) - 0.3)) }); break; } id++; }
  return l;
}
/** The drum under this part of the film: one stroke every 0.727 s, the first 0.27 s in. */
export const STROKE = 0.727; export const FIRST = 0.27;
/** Where a ship is: all press on in heavy steps, one to each stroke of the drum, and each wavers a little by itself; divers drop out and are gone downwards. */
export function sail(s: Ship, i: number, t: number, into: THREE.Vector3): THREE.Vector3 { const at = Math.max(0, (t - FIRST) / STROKE + 1); const beat = Math.floor(at) + ease(clamp((at % 1) * 2.4)); into.copy(s.at).addScaledVector(s.drift, beat); const w = i ? 0.5 * s.size : 0; into.x += w * Math.sin(t * 0.9 + i * 1.7); into.y += w * Math.sin(t * 1.1 + i * 2.9); if (s.dive) { const d = Math.max(0, t - 1.2 - 2.6 * dice(i, 40)); into.y -= s.dive * 2.4 * d * d; into.z += s.dive * 0.8 * d * d; } return into; }

/** The swarm: small craft without number, pouring out of the lit mouth below and down to the Earth along three bending roads, in packs. They burn where the air begins. */
const SWARM = 620; const ROADS = [[V(-6, -30, 26), V(-96, -84, 84)], [V(20, -34, 10), V(118, -92, 34)], [V(6, -26, 40), V(30, -96, -20)]] as const;
export function swarm(i: number, t: number, mouth: THREE.Vector3, at: THREE.Vector3, turn: THREE.Quaternion): { size: number; burn: number } {
  const pack = Math.floor(i / 9); const r = dice(pack, 71); const way = ROADS[r < 0.44 ? 0 : r < 0.76 ? 1 : 2]!; const pace = 0.035 + 0.012 * dice(pack, 72); const u = (dice(pack, 73) + 0.035 * (dice(i, 74) - 0.5) + pace * t + 1) % 1; const [a, b] = [2 * u * (1 - u), u * u]; const wide = 2 + 17 * u;
  at.copy(mouth).addScaledVector(way[0], a).addScaledVector(way[1], b); at.x += wide * ((dice(pack, 75) - 0.5) * 1.3 + 0.32 * (dice(i, 76) - 0.5)) + 1.2 * Math.sin(t * 1.3 + i); at.y += wide * ((dice(pack, 77) - 0.5) * 0.7 + 0.26 * (dice(i, 78) - 0.5)) + 0.8 * Math.sin(t * 1.7 + i * 2.3); at.z += wide * ((dice(pack, 79) - 0.5) * 1.3 + 0.32 * (dice(i, 80) - 0.5));
  const go = way[0].clone().multiplyScalar(2 - 4 * u).addScaledVector(way[1], 2 * u).normalize(); turn.setFromUnitVectors(V(0, 0, 1), go); return { size: (0.075 + 0.11 * dice(i, 81) ** 3) * clamp(u * 25) * clamp((1 - u) * 14), burn: clamp((u - 0.74) / 0.16) };
}

interface Piece { ship: number; at: THREE.Vector3; size: number; tone: number }
interface Part { l: Piece[]; f: Fate[]; mesh: THREE.InstancedMesh }
interface State { earth: Earth; host: Host; ball: THREE.Group; sparks: THREE.InstancedMesh; glow: THREE.PointLight[] }
let s: State;
/** The marble's road: from beside the camera, in at the near end of the mothership and along its whole length; at `T` it is in the middle. */
const T = 5; const BALL = 28; const PACE = 44; const AHEAD = V(-1, 0, 0).applyQuaternion(TURN); const RUSH = AHEAD.clone().multiplyScalar(PACE); const THROUGH = MOTHER_AT.clone().addScaledVector(V(0, -0.35, 1).applyQuaternion(TURN), 13); /** It comes from the Earth in a long bend, and is on its line just before it strikes. */ const BEND = V(3.2, -8.6, 7.4); export const road = (t: number) => THROUGH.clone().addScaledVector(RUSH, t - T).addScaledVector(BEND, Math.max(0, 1.75 - t) ** 2);
/** When and how each cube comes loose. What the marble strikes is thrown ahead and aside; the rest of a struck ship breaks up after it. The mothership goes in great lumps. */
interface Fate { t: number; v: THREE.Vector3; axis: THREE.Vector3; spin: number; mid: THREE.Vector3 }
function fates(l: Piece[], ships: Ship[]): Fate[] {
  /** When the marble is abreast of a point, and how far off it passes. */
  const pass = (p: THREE.Vector3): [number, number] => { const d = p.clone().sub(THROUGH); const x = d.dot(AHEAD); return [T + x / PACE, Math.sqrt(Math.max(0, d.lengthSq() - x * x))]; };
  const met = ships.map((s) => { if (s.kind === 3) return T - (13.5 * HULL + BALL) / PACE; const r = BALL + 5.5 * s.size; for (let t = -3.2; t < 12; t += 0.02) if (road(t).distanceToSquared(s.at) < r * r) return t; return Infinity; }); const p = V();
  return l.map((c, i) => {
    const ship = ships[c.ship]!; const big = ship.kind === 3; const t0 = met[c.ship]!; const lump = big ? 1.5 : 1; const cell = V(Math.round(c.at.x / lump) * lump, Math.round(c.at.y / lump) * lump, big ? Math.round(c.at.z / 2.5) * 2.5 : 0); const id = c.ship * 131 + (Math.round(cell.x * 3) + 60) * 17 + (Math.round(cell.y * 3) + 30) * 3 + Math.round(cell.z) * 7; const whole = dice(id, 9) > (big ? 0.3 : 0.42); const mid = p.copy(whole ? cell : c.at).multiplyScalar(ship.size).applyQuaternion(ship.turn).add(ship.at).clone(); if (t0 === Infinity) return { t: Infinity, v: V(), axis: V(0, 1, 0), spin: 0, mid };
    const [by, off] = pass(mid); const R = BALL + 0.4; const struck = big ? off < R : dice(id, 14) > 0.35; const k = whole ? id : i + 5000; const jolt = V(dice(k, 1) - 0.5, dice(k, 2) - 0.5, dice(k, 3) - 0.5); const t = struck ? (big ? Math.max(t0, by - Math.sqrt(R * R - off * off) / PACE) : t0 + 0.06 * dice(k, 15)) : big ? by + 0.1 + (off - R) / 40 + 0.35 * dice(id, 4) : t0 + 0.1 + 0.25 * dice(id, 4);
    const n = mid.clone().sub(road(struck || !big ? t : by)).normalize(); const v = struck ? n.multiplyScalar(22 + 30 * dice(k, 5) ** 2).addScaledVector(RUSH, 0.45 + 0.35 * dice(k, 6)).addScaledVector(jolt, 16) : n.multiplyScalar((big ? 3 : 5) + 8 * dice(k, 5)).addScaledVector(RUSH, 0.14 * dice(k, 6)).addScaledVector(jolt, big ? 5 : 9);
    return { t, v, axis: V(dice(k, 7) - 0.5, dice(k, 8) - 0.5, dice(k, 10) - 0.5).normalize(), spin: (struck ? 5 : big ? 0.7 : 2) * (0.3 + dice(k, 11)), mid };
  });
}

/** Seconds it takes to come up to the ship; when we have seen enough and turn to the Earth; and the end, when it is as small as the world in a marble. */
export const NEARS = 2.3; export const TURNS = NEARS + 8.9; export const SMALL = TURNS + 3.4; /** Radius of the Earth in the last picture, in half heights. */ export const WORLD = 0.4; export const LAST = 30;
const COMES = views([{ t: 0, ...JOINS.sky, az: 0.95, el: -0.06, fov: 46 }, { t: 0.9, x: 0.12, y: -0.14, size: 0.23, az: 0.72, el: -0.02 }, { t: 2.3, x: 0.6, y: -0.02, size: 0.3, az: 0.35, el: 0.04, fov: 50 }, { t: 3.6, x: 0.95, y: 0.02, size: 0.36, az: 0.1, el: 0.02, fov: 50 }]);
/** The smash plays slowly from the first touch, and lets go again at the end. */
export const slowed = (real: number) => { const t = real - NEARS; const a = 1.6; if (t < a) return t * 1.35 + 0.1; const u = t - a; const base = a * 1.35 + 0.1; return base + 0.4 * u + 1.05 * 0.35 * (1 - Math.exp(-u / 0.35)) * 0.6 + 0.35 * Math.max(0, u - 5.2) ** 2; };
export const plateColour = (tone: number, into: THREE.Color) => into.setRGB(0.05 + 0.13 * tone * tone, 0.055 + 0.135 * tone * tone, 0.066 + 0.145 * tone * tone);
export interface Host { /** Where the swarm and the beams come out, in the fleet's units. */ mouth: THREE.Vector3; object: THREE.Group; ships: Ship[]; parts: Part[]; set(t: number, sailing?: boolean): void }
/** All of them, in the fleet's own units, for whichever scene they come down on: the mothership, its escorts, the swarm. `light`: how bright what burns in them is. */
export function host({ light = 1, spill = 1, scale = 1, doomed = false, escorts = true, burning = true }: { /** Whether the swarm glows where it meets the air. */ burning?: boolean; light?: number; /** how much of it falls on the hull */ spill?: number; scale?: number; doomed?: boolean; escorts?: boolean } = {}): Host {
  const object = new THREE.Group(); object.scale.setScalar(scale); const cast = light * spill * scale * scale; const hull = new THREE.MeshPhysicalMaterial({ color: 0xffffff, metalness: 0.6, roughness: 0.42 }); const lit = (c: number, k: number) => new THREE.MeshStandardMaterial({ color: 0x020202, emissive: c, emissiveIntensity: k * light }); const [fire, lamps] = [lit(0xff1a05, 3.2), lit(0xffb26a, 16)];
  const ships = escorts ? armada(MOTHER_AT) : armada(MOTHER_AT).slice(0, 1); const kinds = [0, 1, 2].map((k) => shipCubes(k, k + 2)); const plain = [0, 1, 2].map((k) => cubesOf(MASKS[k]!, 2, k + 2, 3, (e) => Math.min(3, e) * 0.7 + 0.4, 0.1)); const mother = motherCubes(); const round = new RoundedBoxGeometry(0.985, 0.985, 0.985, 2, 0.066); const box = new THREE.BoxGeometry(1, 1, 1); const parts: Part[] = []; const colour = new THREE.Color();
  const part = (l: Piece[], g: THREE.BufferGeometry, m: THREE.Material, painted: boolean) => { if (!l.length) return; const mesh = new THREE.InstancedMesh(g, m, l.length); mesh.frustumCulled = false; if (painted) l.forEach((c, i) => mesh.setColorAt(i, plateColour(c.tone, colour))); object.add(mesh); parts.push({ l, mesh, f: doomed ? fates(l, ships) : [] }); };
  const piece = (ship: number, q: Bit, i: number): Piece => ({ ship, at: q.at, size: q.size, tone: q.tone ?? dice(i + ship * 77, 1) }); const small = ships.slice(1).flatMap((x, n) => (x.size < 0.3 ? plain : kinds)[x.kind]!.map((q, i) => ({ q, p: piece(n + 1, q, i) })));
  part(mother.filter((q) => !q.glow && !q.lamp).map((q, i) => piece(0, q, i)), box, hull, true); part(small.filter((x) => !x.q.glow).map((x) => x.p), round, hull, true); part(mother.filter((q) => q.glow).map((q, i) => piece(0, q, i)), box, fire, false); part(small.filter((x) => x.q.glow).map((x) => x.p), box, lit(0xff1a05, 8), false); part(mother.filter((q) => q.lamp).map((q, i) => piece(0, q, i)), box, lamps, false);
  const tiny = cubesOf(MASKS[2]!, 1, 3, 3, (d) => Math.min(2, d) * 0.6, 0); const flock = [false, true].map((g) => { const l = tiny.filter((q) => q.glow === g); const mesh = new THREE.InstancedMesh(box, g ? lit(0xff1a05, 14) : hull, l.length * SWARM); mesh.frustumCulled = false; if (!g) for (let i = 0; i < l.length * SWARM; i++) mesh.setColorAt(i, plateColour(dice(i, 3), colour)); object.add(mesh); return { l, mesh }; });
  const trails = new THREE.InstancedMesh(new THREE.CylinderGeometry(0.5, 0.02, 1, 8).translate(0, -0.5, 0).rotateX(Math.PI / 2), lit(0xff7a2a, 22), SWARM); trails.frustumCulled = false; if (burning) object.add(trails);
  // What burns behind the grilles, thrown on the plates around them.
  const throws = [[-6.5, 0.6, 1], [0, -0.4, 0.8], [6.5, 0.6, 1], [0, -6.4, 0.3]].map(([x, y, k]) => { const l = new THREE.PointLight(0xff2408, 2600 * k! * cast, 0, 2); l.userData.film = { radius: 4 * scale }; l.userData.at = V(x!, y!, k! > 0.5 ? 6.4 : 2.4); object.add(l); return l; });
  const [m, q, p, k3, o] = [new THREE.Matrix4(), new THREE.Quaternion(), V(), V(), V()];
  const mouth = V(); return { mouth, object, ships, parts, set(t, sailing = true) {
    const spots = ships.map((x, i) => (sailing ? sail(x, i, t, V()) : x.at)); for (const l of throws) { l.position.copy(l.userData.at).multiplyScalar(HULL).applyQuaternion(TURN).add(spots[0]!); if (doomed) l.intensity = l.position.clone().sub(road(t)).dot(AHEAD) > BALL ? 2600 * cast : 0; }
    for (const { l, f, mesh } of parts) { for (let i = 0; i < l.length; i++) { const c = l[i]!; const ship = ships[c.ship]!; const e = f[i]; k3.setScalar(c.size * ship.size); p.copy(c.at).multiplyScalar(ship.size).applyQuaternion(ship.turn).add(spots[c.ship]!); if (e && t > e.t) { const d = t - e.t; q.setFromAxisAngle(e.axis, e.spin * d); p.sub(e.mid).applyQuaternion(q).add(e.mid).addScaledVector(e.v, d); q.multiply(ship.turn); m.compose(p, q, k3); } else m.compose(p, ship.turn, k3); mesh.setMatrixAt(i, m); } mesh.instanceMatrix.needsUpdate = true; }
    mouth.set(0, -5.9, 0).multiplyScalar(HULL).applyQuaternion(TURN).add(spots[0]!); for (let i = 0; i < SWARM; i++) { const { size, burn } = swarm(i, t, mouth, o, q); for (const { l, mesh } of flock) for (let j = 0; j < l.length; j++) { k3.setScalar(Math.max(1e-5, l[j]!.size * size)); p.copy(l[j]!.at).multiplyScalar(size).applyQuaternion(q).add(o); m.compose(p, q, k3); mesh.setMatrixAt(i * l.length + j, m); } const w = Math.max(1e-5, size * 5 * burn); m.compose(o, q, k3.set(w, w, w * (9 + 8 * dice(i, 82)))); trails.setMatrixAt(i, m); } for (const { mesh } of flock) mesh.instanceMatrix.needsUpdate = true; trails.instanceMatrix.needsUpdate = true;
  } };
}
export function Fleet({ samples = 32, shot = 'march', from = 0 }: { samples?: number; shot?: 'march' | 'smash'; from?: number }) {
  const maps = useLoaded<EarthMaps>('earth', earthMaps, []); const sun = SUN; const around = useMemo(aroundPicture, []); if (!maps) return null; const smash = shot === 'smash';
  const pose = (camera: THREE.PerspectiveCamera, t: number) => { if (!smash) { /* Close along the flank first, so that its size is felt; then away and down, until the Earth is there. */ const u = glide(t / 8.2); const by = (x: number, y: number, z: number) => V(x, y, z).applyQuaternion(TURN).add(MOTHER_AT); const [a, b, c] = [by(118, -14, 44), by(18, -46, 84), V(-24, -13, 100)]; camera.fov = lerp(60, 50, u); camera.position.copy(a.multiplyScalar((1 - u) ** 2).addScaledVector(b, 2 * u * (1 - u)).addScaledVector(c, u * u)); const w = ease(clamp((u - 0.08) / 0.8)); camera.lookAt(by(-30, 2, 22).lerp(V(6, 14, -50), w)); } else { t -= NEARS; const u = glide(Math.max(0, t) / 10); camera.fov = 50; camera.position.set(lerp(-52, -36, u), lerp(-4, 0, u), lerp(116, 90, u)); camera.lookAt(lerp(26, -14, u), 22, -50); } if (smash) { const real = t + NEARS; const w = ease((real - 1.5) / 2.1); if (w < 1) { camera.updateMatrixWorld(); const [p1, q1, f1] = [camera.position.clone(), camera.quaternion.clone(), camera.fov]; hold(camera, road(slowed(real)), BALL, COMES(real)); camera.position.lerp(p1, w); camera.quaternion.slerp(q1, w); camera.fov = lerp(camera.fov, f1, w); }
      // Back from it all: the wreck is left behind, the Earth shrinks to a ball in the dark.
      const back = clamp((real - TURNS) / (SMALL - TURNS)); if (back > 0) { const away = RADIUS / Math.sin(Math.atan(WORLD * Math.tan((LAST * Math.PI) / 360))); const from = camera.position.clone(); const out = from.clone().sub(EARTH); const near = out.length(); const to = LEAVES_FROM; const u2 = back * back * (3 - 2 * back); const dist = near * (away / near) ** u2; const way = out.normalize().lerp(to, u2).normalize(); const was = camera.quaternion.clone(); camera.position.copy(EARTH).addScaledVector(way, dist); camera.up.set(0, 1, 0); camera.lookAt(EARTH); camera.quaternion.slerpQuaternions(was, camera.quaternion.clone(), ease(back / 0.55)); camera.fov = lerp(camera.fov, LAST, u2); } } camera.near = 0.5; camera.far = 60000; camera.updateProjectionMatrix(); camera.updateMatrixWorld(); };
  return <FilmCanvas samples={samples} moments={smash ? 24 : 8} bounces={6} photons={0} clamp={12} strength={1} surroundings={around} setup={(scene, renderer, camera) => {
    pose(camera, from); const e = earth(renderer, maps, { centre: EARTH, sun, turn: TURNED, around });
    const lamp = new THREE.DirectionalLight(0xfff4e6, 26); lamp.position.copy(sun).multiplyScalar(1000); lamp.userData.film = { radius: 0.00465 }; scene.add(lamp);
    /* What the Earth sends up. A lamp, not a wide sun: a sun's disc would be seen in the glass. */ const shine = new THREE.PointLight(0x8fb4ff, 4.5 * 830000, 0, 2); shine.position.set(-300, -700, 500); shine.userData.film = { radius: 270 }; scene.add(shine);
    const h = host({ doomed: smash }); scene.add(h.object); console.info(`fleet: ${h.parts.map((x) => x.l.length)} pieces`);
    const ball = marble(BALL, { deep: 8, glow: 0.5 }); void part; void shine; if (smash) scene.add(ball); // The light it carries, falling on what it is about to hit.
    const glow = smash ? Array.from({ length: 12 }, () => { const l = new THREE.PointLight(0xff6a2a, 24000, 0, 2); l.userData.film = { radius: 5 }; scene.add(l); return l; }) : [];
    // Sparks: bits too small to see but for their heat.
    const sparks = new THREE.InstancedMesh(new THREE.BoxGeometry(0.12, 0.12, 0.12), new THREE.MeshStandardMaterial({ color: 0, emissive: 0xffa04a, emissiveIntensity: 60 }), 5000); sparks.frustumCulled = false; if (smash) scene.add(sparks);
    s = { earth: e, host: h, ball, sparks, glow };
  }} behind={(camera, frame, w, h) => s.earth.draw(camera, w, h, { drift: (from + frame / 24) * 0.00002 })} update={({ camera, frame }) => {
    const real = from + frame / 24; pose(camera, real); const t = smash ? slowed(real) : real; const m = new THREE.Matrix4(); const p = V(); const q = new THREE.Quaternion(); const k3 = V();
    const b = road(t); s.ball.position.copy(b); s.ball.quaternion.setFromAxisAngle(V(0.25, 0.2, 1).normalize(), t * 0.9); q.setFromUnitVectors(V(0, 1, 0), b.clone().sub(camera.position).normalize()); s.glow.forEach((l, i) => { const y = 1 - ((i + 0.5) / 12) * 1.1; const a = i * 2.39996; const q2 = Math.sqrt(1 - y * y); l.position.copy(b).addScaledVector(V(Math.cos(a) * q2, y, Math.sin(a) * q2).applyQuaternion(q), BALL * 1.3); }); /* on the side away from the camera, so none is seen in the glass */
    s.host.set(t, !smash);
    if (smash) { const f = s.host.parts[0]!.f; for (let i = 0; i < 5000; i++) { const e = f[Math.floor(dice(i, 1) * f.length)]!; const d = t - e.t; const life = 0.5 + 1.8 * dice(i, 2); const size = d > 0 && d < life ? 1 - d / life : 0; p.copy(e.mid).addScaledVector(e.v, Math.max(0, d) * (0.7 + 0.8 * dice(i, 3))).add(V(dice(i, 4) - 0.5, dice(i, 5) - 0.5, dice(i, 6) - 0.5).multiplyScalar(26 * Math.max(0, d))); m.compose(p, q.identity(), k3.setScalar(size)); s.sparks.setMatrixAt(i, m); } s.sparks.instanceMatrix.needsUpdate = true; }
  }} lens={() => ({ aperture: 0.12, focus: 135, glass: { blades: 9, round: 0.7 } })} post={() => ({ toneCurve: 'aces2', exposure: 0.6, bloomStrength: 0.09, bloomThreshold: 1.5, grain: 0.012, vignette: 0.12, chromaticAberration: 0 })} />;
}
