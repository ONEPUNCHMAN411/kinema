/**
 * Vehicles that drive: a body on four sprung wheels, tyres that grip up to a limit and then slide, and a
 * driver who follows a path at the speed asked for.
 *
 *   const run = drive({ path: curve, speed: 22, ground: (x, z) => height(x, z), seconds: 6 });
 *   run.pose(t)                          // body, and for each wheel its place, turn, spin and spring travel
 *   attachCar(run, { body, wheels })     // moves the meshes: call .set(t) every frame
 *   dust(run.events, ...)                // where tyres slide or land
 *
 * Worked out once at 480 steps a second, the same on every machine. Units: metres, kilograms, seconds.
 */
import * as THREE from 'three';
import type { SimEvent } from './destruct.ts';

export interface CarSpec {
  mass?: number;
  /** Between the axles, and between the wheels of an axle. */
  base?: number; track?: number; wheel?: number;
  /** Height of the middle of the mass above the ground at rest. */
  high?: number;
  /** Size of the body, for how hard it is to turn: width, height, length. */
  size?: [number, number, number];
  /** Bounces a second of the body on its springs: comfort 1.2, sport 1.9, race 3. Damping 0 to 1. */
  spring?: number; damping?: number; travel?: number;
  /** Grip of the tyres: dry road 1, rain 0.6, gravel 0.55, ice 0.12. Rear can differ: lower slides out. */
  grip?: number; rearGrip?: number;
  /** Strongest push and braking, in g. */
  power?: number; brakes?: number;
  /** Front, rear or all wheels pull. */
  drive?: 'front' | 'rear' | 'all';
  /** Largest steering angle, degrees. */
  lock?: number;
}
export interface DriveSpec {
  car?: CarSpec;
  /** Points to pass, or any three.js curve, on the ground plane (y is ignored). */
  path: THREE.Curve<THREE.Vector3> | Array<[number, number]>;
  /** Metres a second, or [[share of the path, speed], ...]. */
  speed: number | Array<[number, number]>;
  /** Speed at the start; default the first of `speed`. */
  from?: number;
  ground?: (x: number, z: number) => number;
  /** Hand brake pulled between these seconds: for a slide. */
  handbrake?: Array<[number, number]>;
  seconds: number;
}
export interface WheelPose { position: THREE.Vector3; quaternion: THREE.Quaternion; travel: number; load: number; slip: number; touching: boolean }
export interface CarPose { position: THREE.Vector3; quaternion: THREE.Quaternion; speed: number; steer: number; wheels: WheelPose[] }
export interface DriveRun { car: Required<CarSpec>; seconds: number; pose(t: number): CarPose; events: SimEvent[]; stats: { top: number; sideG: number; brakeG: number; air: number; offPath: number } }

const G = 9.81; const RATE = 480; const KEEP = 120;

/** Drives the path and keeps every pose. */
export function drive(spec: DriveSpec): DriveRun {
  const c: Required<CarSpec> = { mass: 1450, base: 2.7, track: 1.58, wheel: 0.33, high: 0.55, size: [1.8, 1.4, 4.5], spring: 1.6, damping: 0.45, travel: 0.2, grip: 1, rearGrip: spec.car?.grip ?? 1, power: 0.55, brakes: 1, drive: 'rear', lock: 34, ...spec.car };
  const ground = spec.ground ?? (() => 0); const curve = Array.isArray(spec.path) ? new THREE.CatmullRomCurve3(spec.path.map(([x, z]) => new THREE.Vector3(x, 0, z)), false, 'centripetal') : spec.path; const N = 1500; const line = curve.getSpacedPoints(N); const length = curve.getLength(); const step = length / N; const want = (s: number) => { if (typeof spec.speed === 'number') return spec.speed; const k = spec.speed; const f = s / length; if (f <= k[0]![0]) return k[0]![1]; for (let i = 1; i < k.length; i++) if (f <= k[i]![0]) return k[i - 1]![1] + ((k[i]![1] - k[i - 1]![1]) * (f - k[i - 1]![0])) / (k[i]![0] - k[i - 1]![0]); return k[k.length - 1]![1]; };
  // Four springs carry the body; critical damping is a share of 2 sqrt(k m).
  const k = (c.mass / 4) * (2 * Math.PI * c.spring) ** 2; const damp = c.damping * 2 * Math.sqrt((k * c.mass) / 4); const sag = (c.mass * G) / 4 / k; const [w, h, l] = c.size; const inertia = new THREE.Vector3((c.mass / 12) * (h * h + l * l), (c.mass / 12) * (w * w + l * l), (c.mass / 12) * (w * w + h * h)); // Where the wheel's middle is on the body with the spring fully out.
  const hub = c.wheel - c.high - sag;
  const mounts = [[-1, 1], [1, 1], [-1, -1], [1, -1]].map(([x, z]) => new THREE.Vector3((x! * c.track) / 2, hub, (z! * c.base) / 2)); const pos = line[0]!.clone(); const dir = line[8]!.clone().sub(line[0]!).normalize(); const q = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 0, 1), dir); { const n = slope(ground, pos.x, pos.z); q.premultiply(new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 1, 0), n)); pos.y = ground(pos.x, pos.z) + c.high; }
  const v = dir.clone().multiplyScalar(spec.from ?? want(0)); const spinV = new THREE.Vector3(); const turnRate = [0, 0, 0, 0].map(() => v.length() / c.wheel); const angle = [0, 0, 0, 0]; const poses: Float32Array[] = []; const events: SimEvent[] = []; let steer = 0; let at = 0; const stats = { top: 0, sideG: 0, brakeG: 0, air: 0, offPath: 0 }; const was = [true, true, true, true]; const load = [0, 0, 0, 0]; const slips = [0, 0, 0, 0]; const out = [0, 0, 0, 0]; const dt = 1 / RATE; const steps = Math.ceil(spec.seconds * RATE) + RATE / KEEP;
  const [f, r, up, t1, t2, p, fwd, side, arm, vel] = Array.from({ length: 10 }, () => new THREE.Vector3()) as THREE.Vector3[]; const inv = new THREE.Quaternion(); let smoothSide = 0; let smoothBrake = 0;
  for (let i = 0; i <= steps; i++) {
    if (i % (RATE / KEEP) === 0) poses.push(Float32Array.of(pos.x, pos.y, pos.z, q.x, q.y, q.z, q.w, v.length(), steer, ...out, ...angle, ...load, ...slips, ...was.map(Number)));
    const time = i * dt; up.set(0, 1, 0).applyQuaternion(q); fwd.set(0, 0, 1).applyQuaternion(q); const speed = v.length(); const along = v.dot(fwd);
    // The driver: looks ahead by speed, steers for the arc that gets there, and lifts off or brakes in time.
    while (at < N && line[at + 1] && line[at + 1]!.distanceToSquared(t1.set(pos.x, 0, pos.z)) <= line[at]!.distanceToSquared(t1)) at++; const eye = Math.min(N, at + Math.ceil(Math.max(3, speed * 0.45) / step)); t2.copy(line[eye]!); if (eye === N) t2.addScaledVector(t1.copy(line[N]!).sub(line[N - 4]!).normalize(), Math.max(0, Math.max(3, speed * 0.45) - (N - at) * step)); t2.sub(t1.set(pos.x, 0, pos.z)); const flat = Math.hypot(fwd.x, fwd.z) || 1; const [fx, fz] = [fwd.x / flat, fwd.z / flat]; const ahead = t2.x * fx + t2.z * fz; const across = t2.x * fz - t2.z * fx; const reach = Math.max(1, t2.lengthSq()); const lim = (c.lock * Math.PI) / 180; const aim = Math.max(-lim, Math.min(lim, Math.atan((2 * c.base * across) / reach) + (ahead < 0 ? Math.sign(across) * lim : 0) + slide(v, fwd) * 0.6)); steer += Math.max(-dt * 6, Math.min(dt * 6, aim - steer)); if (time < spec.seconds) stats.offPath = Math.max(stats.offPath, Math.hypot(line[at]!.x - pos.x, line[at]!.z - pos.z));
    let goal = want(at * step); for (let d = 1; d < 40; d++) { const s = at * step + d * 2; if (s > length) break; goal = Math.min(goal, Math.sqrt(want(s) ** 2 + 2 * c.brakes * c.grip * 0.7 * G * d * 2)); } const ask = Math.max(-c.brakes, Math.min(c.power, (goal - along) * 0.6)); const pulled = spec.handbrake?.some(([a, b]) => time >= a && time < b) ?? false;
    f.set(0, -c.mass * G, 0); r.set(0, 0, 0); f.addScaledVector(v, -0.42 * speed); inv.copy(q).invert();
    for (let n = 0; n < 4; n++) {
      const front = n < 2; arm.copy(mounts[n]!).applyQuaternion(q); p.copy(pos).add(arm); const g = ground(p.x, p.z); const nrm = slope(ground, p.x, p.z); const gap = (p.y - g) * nrm.y / Math.max(0.2, up.dot(nrm)); const press = c.wheel - gap; out[n] = Math.max(-0.02, Math.min(c.travel, press)); if (press <= 0) { load[n] = 0; slips[n] = 0; if (was[n]) was[n] = false; stats.air = Math.max(stats.air, p.y - g - c.wheel); const spin = front || !pulled ? turnRate[n]! : 0; turnRate[n] = spin; angle[n] = angle[n]! + spin * dt; continue; }
      vel.copy(spinV).cross(arm).add(v); const into = -vel.dot(up); let N1 = Math.max(0, k * press + damp * into * (into > 0 ? 0.8 : 1.2)); if (press > c.travel) N1 += k * 14 * (press - c.travel) + damp * 3 * Math.max(-0.2, into); N1 = Math.max(0, N1); load[n] = N1; if (!was[n]) { was[n] = true; if (into > 1) events.push({ t: time, kind: 'hit', at: [p.x, g, p.z], velocity: [v.x * 0.15, into * 0.25, v.z * 0.15], size: into * c.mass * 0.25 }); }
      const a = front ? steer : 0; side.set(Math.cos(a), 0, -Math.sin(a)).applyQuaternion(q); side.addScaledVector(nrm, -side.dot(nrm)).normalize(); t1.crossVectors(side, nrm).normalize(); const vx = vel.dot(side); const vz = vel.dot(t1); const mu = (front ? c.grip : c.rearGrip) * 1.0; const most = mu * N1;
      // Tyre: sideways push grows with the slip angle, then fades a little once it slides (after Pacejka).
      const drives = c.drive === 'all' ? 1 : (c.drive === 'front') === front ? 1 : 0; const locked = pulled && !front; let fz1 = ask > 0 ? (drives * ask * c.mass * G) / (c.drive === 'all' ? 4 : 2) : ask * N1 * 1.0; if (ask < 0 && Math.abs(vz) < 0.3) fz1 = -vz * c.mass * 2; if (locked) fz1 = -Math.sign(vz) * most; fz1 -= vz * N1 * 0.0008; const slip = Math.atan2(vx, Math.max(0.6, Math.abs(vz))); const curve1 = Math.sin(1.35 * Math.atan(9.5 * slip)); let fx1 = -most * curve1; if (Math.abs(vz) < 1.5) fx1 = -Math.max(-most, Math.min(most, vx * c.mass * 3)); const total = Math.hypot(fx1, fz1); let over = 0; if (total > most) { over = total / most; fx1 *= most / total; fz1 *= most / total; }
      const spin = locked ? 0 : vz / c.wheel + (over > 1 && ask > 0 && drives ? Math.min(30, (over - 1) * 25) : 0); turnRate[n] = turnRate[n]! + (spin - turnRate[n]!) * Math.min(1, dt * 40); angle[n] = angle[n]! + turnRate[n]! * dt; const rub = Math.hypot(vx, locked ? vz : turnRate[n]! * c.wheel - vz); slips[n] = rub; if (rub > 1.2 && i % 8 === 0) events.push({ t: time, kind: 'hit', at: [p.x, g + 0.02, p.z], velocity: [vel.x * 0.25, 0.5 + rub * 0.12, vel.z * 0.25], size: rub * N1 * dt * 8 });
      // The springs push along the body; the road's grip acts at the tyre's foot.
      t2.copy(up).multiplyScalar(N1); f.add(t2); r.add(p.copy(arm).cross(t2)); t2.copy(side).multiplyScalar(fx1).addScaledVector(t1, fz1); f.add(t2); arm.addScaledVector(up, -(c.wheel - press)); r.add(p.copy(arm).cross(t2));
    }
    v.addScaledVector(f, dt / c.mass); r.applyQuaternion(inv); t1.copy(spinV).applyQuaternion(inv); t1.x += ((r.x - (inertia.z - inertia.y) * t1.y * t1.z) / inertia.x) * dt; t1.y += ((r.y - (inertia.x - inertia.z) * t1.z * t1.x) / inertia.y) * dt; t1.z += ((r.z - (inertia.y - inertia.x) * t1.x * t1.y) / inertia.z) * dt; spinV.copy(t1).applyQuaternion(q); pos.addScaledVector(v, dt); const an = spinV.length(); if (an > 1e-9) q.premultiply(new THREE.Quaternion().setFromAxisAngle(t1.copy(spinV).divideScalar(an), an * dt)).normalize();
    { const s = Math.hypot(v.x, v.z); if (s > 1) { smoothSide += (Math.abs(f.x * v.z - f.z * v.x) / s / c.mass / G - smoothSide) * dt * 6; smoothBrake += (-(f.x * v.x + f.z * v.z) / s / c.mass / G - smoothBrake) * dt * 12; } } if (i > RATE * 0.4) stats.sideG = Math.max(stats.sideG, smoothSide); stats.top = Math.max(stats.top, v.length()); stats.brakeG = Math.max(stats.brakeG, i > RATE * 0.4 ? smoothBrake : 0); if (!Number.isFinite(pos.x)) throw new Error('drive: the car left the world; check that `ground` gives a number everywhere on the path');
  }
  const pose = (t: number): CarPose => {
    const x = Math.max(0, Math.min(poses.length - 1.001, t * KEEP)); const i = Math.floor(x); const e = x - i; const [a, b] = [poses[i]!, poses[i + 1]!]; const m = (j: number) => a[j]! + (b[j]! - a[j]!) * e; const body = new THREE.Quaternion(a[3], a[4], a[5], a[6]).slerp(new THREE.Quaternion(b[3], b[4], b[5], b[6]), e); const position = new THREE.Vector3(m(0), m(1), m(2)); const st = m(8);
    return { position, quaternion: body, speed: m(7), steer: st, wheels: mounts.map((mount, n) => { const travel = m(9 + n); const local = mount.clone(); local.y += Math.max(0, travel); const quaternion = body.clone().multiply(new THREE.Quaternion().setFromEuler(new THREE.Euler(m(13 + n), n < 2 ? st : 0, 0, 'YXZ'))); return { position: local.applyQuaternion(body).add(position), quaternion, travel, load: m(17 + n), slip: m(21 + n), touching: a[25 + n]! > 0.5 }; }) };
  };
  return { car: c, seconds: spec.seconds, pose, events, stats };
}
function slope(ground: (x: number, z: number) => number, x: number, z: number): THREE.Vector3 { const e = 0.06; return new THREE.Vector3(ground(x - e, z) - ground(x + e, z), 2 * e, ground(x, z - e) - ground(x, z + e)).normalize(); }
/** How far the car slides sideways of where it points, radians: the driver steers into it. */
function slide(v: THREE.Vector3, fwd: THREE.Vector3): number { const s = Math.hypot(v.x, v.z); if (s < 3) return 0; const cross = v.x * fwd.z - v.z * fwd.x; const a = Math.asin(Math.max(-1, Math.min(1, cross / s))); return Math.abs(a) < 0.05 ? 0 : a; }

/** Puts meshes on a drive. `body` is centred over the wheels with its origin on the ground at rest; wheels are front left, front right, rear left, rear right, axles along x. */
export function attachCar(run: DriveRun, parts: { body: THREE.Object3D; wheels: THREE.Object3D[] }): { set(t: number): CarPose } {
  const drop = new THREE.Vector3(); return { set(t) { const p = run.pose(t); parts.body.quaternion.copy(p.quaternion); parts.body.position.copy(p.position).add(drop.set(0, -run.car.high, 0).applyQuaternion(p.quaternion)); p.wheels.forEach((w, i) => { const o = parts.wheels[i]; if (o) { o.position.copy(w.position); o.quaternion.copy(w.quaternion); } }); return p; } };
}

/** Marks the tyres leave: a dark ribbon where they slid, as strong as they rubbed. */
export function tyreMarks(run: DriveRun, o: { from?: number; width?: number; color?: THREE.ColorRepresentation; ground?: (x: number, z: number) => number } = {}): { object: THREE.Mesh; set(t: number): void } {
  const p: number[] = []; const a: number[] = []; const time: number[] = []; const idx: number[] = []; const half = (o.width ?? 0.2) / 2; const from = o.from ?? 0.8; const g = o.ground ?? (() => 0); const rate = 60; const last = [-1, -1, -1, -1]; for (let i = 0; i <= run.seconds * rate; i++) { const c = run.pose(i / rate); const right = new THREE.Vector3(1, 0, 0).applyQuaternion(c.quaternion); c.wheels.forEach((w, n) => { const s = w.touching ? Math.min(1, Math.max(0, (w.slip - from) / 3)) : 0; if (s <= 0) { last[n] = -1; return; } const at = p.length / 3; for (const e of [-1, 1]) { const x = w.position.x + right.x * half * e; const z = w.position.z + right.z * half * e; p.push(x, g(x, z) + 0.006, z); a.push(1, 1, 1, s * 0.85); time.push(i / rate); } if (last[n]! >= 0) { const b = last[n]!; idx.push(b, at, b + 1, b + 1, at, at + 1); } last[n] = at; }); }
  const geo = new THREE.BufferGeometry(); geo.setAttribute('position', new THREE.Float32BufferAttribute(p, 3)); geo.setAttribute('color', new THREE.Float32BufferAttribute(a, 4)); geo.setIndex(idx); geo.computeVertexNormals(); const object = new THREE.Mesh(geo, new THREE.MeshStandardMaterial({ color: o.color ?? 0x0a0a0a, roughness: 0.95, vertexColors: true, transparent: true, depthWrite: false, side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: -2 })); object.receiveShadow = true; object.name = 'tyre marks'; const ends: number[] = []; for (let i = 0; i < idx.length; i += 6) ends.push(time[idx[i + 1]!]!); return { object, set(t) { let lo = 0; let hi = ends.length; while (lo < hi) { const m = (lo + hi) >> 1; if (ends[m]! <= t) lo = m + 1; else hi = m; } geo.setDrawRange(0, lo * 6); } };
}

/**
 * A gas simulation of the dust this drive raises, ready for `kin sim run`: a source at the foot of every wheel,
 * on whenever it slides or lands. Give it to `gas()` in the scene.
 */
export function dustSpec(run: DriveRun, o: { cell?: number; detail?: number; fps?: number; much?: number; from?: number; wind?: [number, number, number]; high?: number; margin?: number } = {}): Record<string, unknown> {
  const rate = 12; const from = o.from ?? 0.9; const lo = new THREE.Vector3(Infinity, Infinity, Infinity); const hi = lo.clone().negate(); const sources: unknown[] = []; const count = Math.floor(run.seconds * rate); for (let n = 0; n < 4; n++) {
    let keys: Array<{ t: number; at: number[] }> = []; let most = 0; let push = new THREE.Vector3(); const close = () => { if (keys.length > 1) sources.push({ shape: { form: { sphere: { r: 0.22 + 0.14 * Math.min(1, most / 6) } }, keys }, from: keys[0]!.t, to: keys[keys.length - 1]!.t, smoke: Math.min(1, 0.25 + most * 0.13) * (o.much ?? 1), uneven: 0.95, patch: 0.14, velocity: push.divideScalar(keys.length).toArray().map((v) => Math.round(v * 100) / 100) }); keys = []; most = 0; push = new THREE.Vector3(); };
    for (let i = 0; i <= count; i++) { const t = i / rate; const w = run.pose(t).wheels[n]!; const next = run.pose(t + 0.02).wheels[n]!.position; if (w.touching && w.slip > from) { const at = [w.position.x, w.position.y - run.car.wheel + 0.1, w.position.z]; keys.push({ t: Math.round(t * 1e4) / 1e4, at: at.map((v) => Math.round(v * 1e3) / 1e3) }); most = Math.max(most, w.slip); push.add(next.clone().sub(w.position).multiplyScalar(50 * 0.22)); push.y += 1.3 + Math.min(12, w.slip) * 0.3; lo.min(w.position); hi.max(w.position); if (keys.length >= 8) { const last = keys[keys.length - 1]!; close(); keys.push(last); } } else close(); } close(); }
  if (!sources.length) throw new Error('dustSpec: no wheel slides on this drive, so there is no dust; drive faster, lower the grip or pull the handbrake'); const m = o.margin ?? 4; const cell = o.cell ?? 0.1;
  return { kind: 'gas', fps: o.fps ?? 24, seconds: run.seconds, low: [lo.x - m, lo.y - run.car.wheel, lo.z - m], size: [hi.x - lo.x + 2 * m, o.high ?? 5, hi.z - lo.z + 2 * m], cell, detail: o.detail ?? 2, wind: o.wind ?? [0.6, 0, 0.3], weight: 0.12, swirl: 0.4, turbulence: 1.6, fade: 0.12, cool: 0, sources };
}
