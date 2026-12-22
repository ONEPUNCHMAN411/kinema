/**
 * What a scene tells the sound: who makes noise, where, how fast, and what the walls are made of.
 * A scene file exports `sound`, `kc stage <entry> --out stage.json` writes it down, and
 * `kin audio stage stage.json -o mix.wav` mixes it. Everything comes from the same functions of time that
 * move the picture, so sound and picture cannot drift apart.
 *
 *   export const sound = () => stage({ seconds: 9, layout: '5.1', ear: cameraEar((t) => camera(t), 9),
 *     things: [carSound(run, { engine: ['idle.wav', 'low.wav', 'high.wav'], tyres: 'gravel.wav' })] });
 */
import * as THREE from 'three';
import type { DestroyBake, SimEvent } from '../three/destruct.ts';
import type { DriveRun } from '../three/vehicle.ts';

export type Path = Array<[number, number, number, number]>;
export interface Layer { file: string; follow: string; fade?: [number, number, number, number]; pitch_at?: number; level?: number; also?: string; beats?: number }
export interface Hit { t: number; at?: [number, number, number]; what?: string; speed?: number; mass?: number }
export interface Thing { name: string; at?: [number, number, number] | Path; file?: string; from?: number; to?: number; trim?: number; loop?: boolean; level?: number; size?: number; chain?: unknown; send?: number; bass?: number; by?: Record<string, Array<[number, number]>>; layers?: Layer[]; hits?: Hit[]; kit?: string | Record<string, string[]> }
export interface Bed { file: string; level?: number; from?: number; to?: number; trim?: number; loop?: boolean; fade_in?: number; fade_out?: number; around?: number; chain?: unknown }
export interface RoomMesh { mesh: { points: number[]; faces: number[]; stuff: number[]; made_of: string[] }; rays?: number; seconds?: number }
export interface Stage { seconds: number; layout?: 'mono' | 'stereo' | 'headphones' | '5.1' | '7.1' | '7.1.4'; loud?: number; peak?: number; ear?: unknown; room?: RoomMesh | { ir: string; wet?: number } | { box: { size: [number, number, number]; made_of: unknown; low?: [number, number, number] } }; things: Thing[]; beds?: Bed[]; chain?: unknown }

const round = (v: number, d = 3) => { const k = 10 ** d; return Math.round(v * k) / k; };

/** Rows of [time, numbers] from a function of time, with only the rows a straight line would miss. */
export function sampled(f: (t: number) => number[], seconds: number, tolerance = 0.03, fps = 30): number[][] {
  const n = Math.max(1, Math.round(seconds * fps)); const all = Array.from({ length: n + 1 }, (_, i) => { const t = (i / n) * seconds; return [t, ...f(t)]; }); const keep = new Set([0, n]);
  const todo: Array<[number, number]> = [[0, n]];
  while (todo.length) {
    const [a, b] = todo.pop()!; let worst = tolerance; let at = -1; const [p, q] = [all[a]!, all[b]!];
    for (let i = a + 1; i < b; i++) { const r = all[i]!; const k = (r[0]! - p[0]!) / (q[0]! - p[0]!); let e = 0; for (let c = 1; c < r.length; c++) e = Math.max(e, Math.abs(r[c]! - p[c]! - (q[c]! - p[c]!) * k)); if (e > worst) { worst = e; at = i; } }
    if (at > 0) { keep.add(at); todo.push([a, at], [at, b]); }
  }
  return [...keep].sort((a, b) => a - b).map((i) => all[i]!.map((v) => round(v, 4)));
}
export const pathOf = (f: (t: number) => { x: number; y: number; z: number }, seconds: number, tolerance = 0.03): Path => sampled((t) => { const p = f(t); return [p.x, p.y, p.z]; }, seconds, tolerance) as Path;
export const numberOf = (f: (t: number) => number, seconds: number, tolerance = 0.01): Array<[number, number]> => sampled((t) => [f(t)], seconds, tolerance) as Array<[number, number]>;

/** The camera as ears: place and direction over time. */
export function cameraEar(f: (t: number) => { position: THREE.Vector3; look: THREE.Vector3 }, seconds: number): number[][] { return sampled((t) => { const { position: p, look } = f(t); const d = look.clone().sub(p).normalize(); return [p.x, p.y, p.z, d.x, d.y, d.z]; }, seconds, 0.02); }

export function stage(s: Stage): Stage { if (!(s.seconds > 0)) throw new Error('stage: `seconds` must be above 0'); const names = new Set<string>(); for (const t of s.things) { if (names.has(t.name)) throw new Error(`stage: two things are called "${t.name}"`); names.add(t.name); } return s; }

/** Names of surfaces `kin audio room` knows, by words in material and object names. */
const WALLS: Array<[string, RegExp]> = [['concrete', /concrete|cement|asphalt/i], ['brick', /brick/i], ['marble', /marble|stone_floor|granite/i], ['tiles', /tile/i], ['carpet', /carpet|rug/i], ['curtain', /curtain|drape|cloth|fabric/i], ['window', /window/i], ['glass', /glass/i], ['parquet', /parquet|plank|wood_floor/i], ['wood', /wood|timber|bark/i], ['metal', /metal|steel|iron|rust/i], ['rock', /rock|cliff|cave|boulder/i], ['water', /water|sea|ocean|liquid/i], ['snow', /snow/i], ['grass', /grass|lawn|leaves/i], ['soil', /soil|dirt|sand|mud|ground|forest/i], ['seats', /seat|sofa|chair/i], ['books', /book|shelf/i], ['drywall', /drywall/i], ['plaster', /plaster|wall|ceiling/i]];

/**
 * The scene as walls for sound. What each thing is made of comes from `userData.sounds` ("brick", or `false` to
 * leave it out), else from words in its names. Small things are left out: sound flows round them.
 */
export function roomFrom(root: THREE.Object3D, o: { smallest?: number; made?: string; most?: number } = {}): RoomMesh {
  root.updateMatrixWorld(true); const points: number[] = []; const faces: number[] = []; const stuff: number[] = []; const made: string[] = []; const v = new THREE.Vector3(); const size = new THREE.Vector3();
  root.traverseVisible((x) => {
    const m = x as THREE.Mesh; if (!m.isMesh || (m as unknown as THREE.InstancedMesh).isInstancedMesh || x.userData.sounds === false) return; const g = m.geometry; const p = g.getAttribute('position'); if (!p) return;
    new THREE.Box3().setFromObject(m).getSize(size); if (Math.max(size.x, size.y, size.z) < (o.smallest ?? 0.6)) return;
    const mat = (Array.isArray(m.material) ? m.material[0] : m.material) as THREE.Material | undefined; const name = `${m.name} ${mat?.name ?? ''}`; const see = mat as THREE.MeshPhysicalMaterial | undefined;
    const kind = (typeof x.userData.sounds === 'string' ? x.userData.sounds : undefined) ?? WALLS.find(([, w]) => w.test(name))?.[0] ?? ((see?.transmission ?? 0) > 0.5 ? 'glass' : (see?.metalness ?? 0) > 0.6 ? 'metal' : o.made ?? 'plaster');
    let k = made.indexOf(kind); if (k < 0) { k = made.length; made.push(kind); }
    const n = (g.index ? g.index.count : p.count) / 3; const base = points.length / 3; if (n > (o.most ?? 60000)) throw new Error(`roomFrom: "${m.name || 'a mesh'}" has ${n} faces; give it userData.sounds = false and add a plain wall in its place`);
    for (let i = 0; i < p.count; i++) { v.fromBufferAttribute(p, i).applyMatrix4(m.matrixWorld); points.push(round(v.x), round(v.y), round(v.z)); }
    for (let i = 0; i < n * 3; i++) faces.push(base + (g.index ? g.index.getX(i) : i)); for (let i = 0; i < n; i++) stuff.push(k);
  });
  if (!faces.length) throw new Error('roomFrom: nothing in there is large enough to throw sound back'); return { mesh: { points, faces, stuff, made_of: made } };
}

/** Engine speed and load of a car as a driver with these gears would have it. */
export function engineOf(run: DriveRun, o: { gears?: number[]; idle?: number; shift?: number; wheel?: number } = {}): { rpm(t: number): number; load(t: number): number; gear(t: number): number } {
  const gears = o.gears ?? [13.5, 7.9, 5.4, 4.1, 3.2]; const idle = o.idle ?? 850; const shift = o.shift ?? 5200; const r = o.wheel ?? 0.36; const step = 1 / 60; const n = Math.ceil(run.seconds / step) + 1; const rpm = new Float32Array(n); const load = new Float32Array(n); const gear = new Uint8Array(n); let g = 0; let wait = 0; let now = idle; let push = 0;
  for (let i = 0; i < n; i++) {
    const t = i * step; const v = run.pose(Math.min(run.seconds, t)).speed; const a = (run.pose(Math.min(run.seconds, t + 0.1)).speed - run.pose(Math.max(0, t - 0.1)).speed) / 0.2; const at = (k: number) => (v / r) * gears[k]! * (60 / (2 * Math.PI));
    if (wait > 0) wait -= step; else if (at(g) > shift && g < gears.length - 1) { g++; wait = 0.35; } else if (g > 0 && at(g) < shift * 0.36) { g--; wait = 0.3; }
    // A slipping clutch when starting; speed falls into place within a tenth of a second at a shift.
    const want = Math.max(idle + (a > 0.4 ? 900 : 0), at(g)); now += (want - now) * (1 - Math.exp(-step / 0.07)); const w = wait > 0.12 ? 0.1 : Math.min(1, Math.max(0.12, 0.35 + a / 5)); push += (w - push) * (1 - Math.exp(-step / 0.06)); rpm[i] = now; load[i] = push; gear[i] = g + 1;
  }
  const read = (x: ArrayLike<number>) => (t: number) => x[Math.max(0, Math.min(n - 1, Math.round(t / step)))]!; return { rpm: read(rpm), load: read(load), gear: read(gear) };
}

export interface CarFiles {
  /** One recording of the engine revving through its range, with its cylinders; or steady recordings and the engine speed of each, from low to high. */
  engine: { file: string; cylinders: number } | Array<{ file: string; rpm: number }>;
  /** Rolling: gravel, wet road; made at about `at` m/s (default 10). */
  tyres?: { file: string; at?: number }; skid?: string; wind?: string;
  level?: number; gears?: number[]; seconds?: number;
}
/** A car that sounds as it drives: engine through its gears, tyres, skids and wind. */
export function carSound(run: DriveRun, f: CarFiles): Thing {
  const s = f.seconds ?? run.seconds; const e = engineOf(run, { gears: f.gears }); const slip = (t: number) => { const w = run.pose(t).wheels; return Math.min(1, w.reduce((a, x) => a + (x.touching ? Math.min(1, x.slip * 1.6) : 0), 0) / w.length); }; const grip = (t: number) => run.pose(t).wheels.filter((w) => w.touching).length / 4;
  const steady = Array.isArray(f.engine) ? f.engine : []; const layers: Layer[] = Array.isArray(f.engine) ? steady.map((x, i) => { const lo = steady[i - 1]?.rpm; const hi = steady[i + 1]?.rpm; return { file: x.file, follow: 'rpm', also: 'effort', pitch_at: x.rpm, fade: [lo ? lo * 1.05 : -1, lo ? x.rpm * 0.95 : 0, hi ? x.rpm * 1.05 : 1e5, hi ? hi * 0.95 : 2e5] }; }) : [{ file: f.engine.file, follow: 'rpm', also: 'effort', beats: f.engine.cylinders / 2 }];
  const by: Record<string, Array<[number, number]>> = { rpm: numberOf(e.rpm, s, 25), effort: numberOf((t) => 0.42 + 0.58 * e.load(t), s), speed: numberOf((t) => run.pose(t).speed, s, 0.15) };
  if (f.tyres) { layers.push({ file: f.tyres.file, follow: 'speed', also: 'grip', pitch_at: f.tyres.at ?? 10, fade: [0.2, 14, 1e5, 2e5], level: -4 }); by.grip = numberOf(grip, s, 0.05); }
  if (f.skid) { layers.push({ file: f.skid, follow: 'slip', fade: [0.12, 0.7, 9, 10], level: -3 }); by.slip = numberOf(slip, s); }
  if (f.wind) layers.push({ file: f.wind, follow: 'speed', fade: [6, 32, 1e5, 2e5], level: -8 });
  return { name: 'car', at: pathOf((t) => run.pose(t).position, s, 0.05), size: 2.2, level: f.level ?? -12, bass: 0.35, by, layers };
}

/** Hits and breaks of a destruction bake as sounds. `what`: the name of the material in the kit. */
export function breakSound(b: Pick<DestroyBake, 'events'>, o: { kit: Thing['kit']; what?: string; name?: string; level?: number; density?: number; smallest?: number }): Thing {
  const hits = b.events.map((e: SimEvent): Hit => { const v = Math.hypot(...e.velocity); const speed = Math.max(0.2, v); return e.kind === 'break' ? { t: round(e.t), at: e.at.map((x) => round(x)) as [number, number, number], what: o.what, speed: round(Math.max(2, speed)), mass: round(Math.max(0.02, e.size * 0.04 * (o.density ?? 2000)), 4) } : { t: round(e.t), at: e.at.map((x) => round(x)) as [number, number, number], what: o.what, speed: round(speed), mass: round(Math.max(0.001, e.size / speed), 4) }; });
  const least = o.smallest ?? 0.02; return { name: o.name ?? 'breaking', at: hits[0]?.at ?? [0, 0, 0], level: o.level ?? -16, bass: 0.5, size: 0.5, hits: hits.filter((h) => 0.5 * h.mass! * h.speed! ** 2 > least), kit: o.kit };
}

/**
 * Footsteps from the motion itself: a foot sounds when it stops falling close to the ground.
 * `foot`: where the ball or heel of each foot is over time.
 */
export function stepSound(feet: Array<(t: number) => { x: number; y: number; z: number }>, o: { seconds: number; kit: Thing['kit']; what?: string; name?: string; level?: number; weight?: number; ground?: (x: number, z: number) => number }): Thing {
  const hits: Hit[] = []; const step = 1 / 120; const ground = o.ground ?? (() => 0);
  for (const f of feet) {
    // The lowest the foot ever gets is the ground for it: ankles sit above the floor.
    let low = Infinity; for (let t = 0; t <= o.seconds; t += step) { const p = f(t); low = Math.min(low, p.y - ground(p.x, p.z)); }
    let up = false; let fall = 0; let last = f(0); let high = 0;
    for (let t = step; t <= o.seconds; t += step) { const p = f(t); const h = p.y - ground(p.x, p.z) - low; const v = (p.y - last.y) / step; if (v < 0) fall = Math.max(fall, -v); high = Math.max(high, h); if (h > 0.035) up = true; if (up && h < 0.02) { hits.push({ t: round(t), at: [round(p.x), round(p.y - low), round(p.z)], what: o.what, speed: round(Math.min(4, Math.max(0.35, fall))), mass: round((o.weight ?? 70) * 0.03, 2) }); up = false; fall = 0; high = 0; } last = p; }
  }
  hits.sort((a, b) => a.t - b.t); return { name: o.name ?? 'steps', at: hits[0]?.at ?? [0, 0, 0], size: 0.2, level: o.level ?? -28, hits, kit: o.kit };
}

/** Rain, wind and sea as wide beds plus thunder with its true delay. */
export function weatherSound(w: { rain?: string; wind?: string; thunder?: string[] }, o: { seconds: number; rainRate?: (t: number) => number; windSpeed?: (t: number) => number; flashes?: Array<{ t: number; at: [number, number, number] }> }): { things: Thing[] } {
  const things: Thing[] = []; const around: Array<[string, [number, number, number]]> = [['left', [-7, 4, -5]], ['right', [7, 4, -5]], ['back', [0, 4, 8]]];
  // The same recording from three sides, started at different places, is a field and not a point.
  if (w.rain) around.forEach(([n, at], i) => things.push({ name: `rain ${n}`, at, size: 12, level: -14, by: { rain: numberOf((t) => Math.log10(1 + (o.rainRate?.(t) ?? 10)), o.seconds) }, layers: [{ file: w.rain!, follow: 'rain', fade: [0, 1.8, 9, 10] }], trim: i * 3.7, send: 0.3 }));
  if (w.wind) around.forEach(([n, at], i) => things.push({ name: `wind ${n}`, at, size: 12, level: -16, by: { wind: numberOf((t) => (o.windSpeed?.(t) ?? 8) * (1 + 0.12 * Math.sin(t * 0.9 + i * 2.1)), o.seconds, 0.1) }, layers: [{ file: w.wind!, follow: 'wind', fade: [2, 25, 1e4, 2e4], pitch_at: 14 }], send: 0.3 }));
  if (w.thunder?.length) (o.flashes ?? []).forEach((f, i) => things.push({ name: `thunder ${i + 1}`, file: w.thunder![i % w.thunder!.length], at: f.at, from: f.t, size: 400, level: 28, bass: 0.8, send: 0 }));
  return { things };
}
