/**
 * Whole-body posing: say where hands, feet, head or hips should be, and the rest of the body follows as one, inside
 * what joints can do, keeping its balance.
 *
 *   reach(hero, [{ bone: 'leftHand', at: cup }, { bone: 'leftFoot', at: mark, turn: flat }, ...], { balance: 1 });
 *
 * Damped least squares over all joints at once (Buss 2004), with the centre of mass as one more goal. It starts from
 * the pose the body is in, so it works over a clip as well as from rest, and gives the same answer for the same start.
 */
import * as THREE from 'three';
import type { Human } from './human.ts';

export interface Goal { bone: string; /** World place for the bone's start, or for `tip` (an offset in the bone's own space; true is its far end). */ at?: THREE.Vector3; tip?: THREE.Vector3 | true; /** World turn of the bone. */ turn?: THREE.Quaternion; /** 1 is held firmly. */ weight?: number }
export interface ReachOptions {
  /** 0 to 1: how firmly the centre of mass stays over the feet. */
  balance?: number;
  /** Share of the weight on the left foot, 0 to 1. Default 0.5. */
  onLeft?: number;
  /** How the body speeds up, metres a second squared: it leans into it. */
  push?: THREE.Vector3;
  /** false lets the head go where the body takes it. */
  level?: boolean;
  steps?: number; /** Bones that stay as they are. */ keep?: string[];
}
/** Shares of the body's weight, with the point between a bone's start and its far end where they sit (Winter 2009). */
const MASS: Record<string, [number, number]> = { hips: [0.142, 0.4], spine: [0.07, 0.5], spine2: [0.069, 0.5], chest: [0.07, 0.5], chest2: [0.07, 0.5], upperChest: [0.076, 0.5], head: [0.081, 0.6] };
for (const s of ['left', 'right']) Object.assign(MASS, { [`${s}UpperArm`]: [0.028, 0.436], [`${s}LowerArm`]: [0.016, 0.43], [`${s}Hand`]: [0.006, 0.5], [`${s}UpperLeg`]: [0.1, 0.433], [`${s}LowerLeg`]: [0.0465, 0.433], [`${s}Foot`]: [0.0145, 0.5] });
/** How readily each joint gives way. */
const GIVE: Record<string, number> = { spine: 0.16, spine2: 0.16, chest: 0.13, chest2: 0.12, upperChest: 0.1, neck: 0.4, neck2: 0.4, neck3: 0.4, head: 0.4 };
for (const s of ['left', 'right']) Object.assign(GIVE, { [`${s}Shoulder`]: 0.3, [`${s}UpperArm`]: 1, [`${s}LowerArm`]: 1, [`${s}Hand`]: 0.7, [`${s}UpperLeg`]: 2, [`${s}LowerLeg`]: 2.4, [`${s}Foot`]: 1.6 });
const D = Math.PI / 180;
/** Hinges bend one way: least and most angle, and how far they twist. Others: how far they swing and twist. */
const HINGE: Record<string, [number, number, number]> = { LowerArm: [-2 * D, 148 * D, 85 * D], LowerLeg: [-2 * D, 150 * D, 12 * D] };
const BALL: Record<string, [number, number]> = { spine: [20 * D, 12 * D], spine2: [18 * D, 10 * D], chest: [16 * D, 10 * D], chest2: [14 * D, 10 * D], upperChest: [14 * D, 10 * D], neck: [22 * D, 25 * D], neck2: [18 * D, 20 * D], neck3: [18 * D, 20 * D], head: [22 * D, 25 * D], Shoulder: [28 * D, 15 * D], UpperArm: [135 * D, 85 * D], Hand: [72 * D, 12 * D], UpperLeg: [118 * D, 42 * D], Foot: [48 * D, 18 * D] };
const plain = (n: string) => n.replace(/^(left|right)/, '');

/** The axis an elbow or knee bends about, in the bone's rest frame. */
export function hingeOf(h: Human, bone: string): THREE.Vector3 { const d = h.reach.get(bone)!.clone().normalize(); return plain(bone) === 'LowerLeg' ? new THREE.Vector3(1, 0, 0).addScaledVector(d, -d.x).normalize() : d.clone().cross(new THREE.Vector3(0, 0, 1)).normalize(); }
/** Brings a joint back inside what it can do; returns how far it was outside, in radians. */
export function limit(h: Human, bone: string): number {
  const b = h.bone.get(bone); const n = plain(bone); const end = h.reach.get(bone); if (!b || !end) return 0; const q = b.quaternion; if (q.w < 0) q.set(-q.x, -q.y, -q.z, -q.w); const a = end.clone().normalize(); const was = q.clone();
  const d = q.x * a.x + q.y * a.y + q.z * a.z; let tw = 2 * Math.atan2(d, q.w); if (tw > Math.PI) tw -= 2 * Math.PI; if (tw < -Math.PI) tw += 2 * Math.PI; const swing = q.clone().multiply(new THREE.Quaternion().setFromAxisAngle(a, -tw)); if (swing.w < 0) swing.set(-swing.x, -swing.y, -swing.z, -swing.w); const clamp = THREE.MathUtils.clamp;
  const hinge = HINGE[n]; if (hinge) { const x = hingeOf(h, bone); const bent = 2 * Math.atan2(swing.x * x.x + swing.y * x.y + swing.z * x.z, swing.w); q.setFromAxisAngle(x, clamp(bent, hinge[0], hinge[1])).multiply(new THREE.Quaternion().setFromAxisAngle(a, clamp(tw, -hinge[2], hinge[2]))); return q.angleTo(was); }
  const ball = BALL[n]; if (!ball) return 0; const ang = 2 * Math.acos(Math.min(1, swing.w)); if (ang > ball[0]) swing.slerp(new THREE.Quaternion(), 1 - ball[0] / ang); q.copy(swing).multiply(new THREE.Quaternion().setFromAxisAngle(a, clamp(tw, -ball[1], ball[1]))); return q.angleTo(was);
}
/** Where the weight of the body is, in the world. */
export function centreOfMass(h: Human, out = new THREE.Vector3()): THREE.Vector3 { out.set(0, 0, 0); let sum = 0; const p = new THREE.Vector3(); for (const [n, [m, at]] of Object.entries(MASS)) { const b = h.bone.get(n); if (!b) continue; p.copy(h.reach.get(n)!).multiplyScalar(at).applyMatrix4(b.matrixWorld); out.addScaledVector(p, m); sum += m; } return out.multiplyScalar(1 / sum); }

/** Solves A x = b for a symmetric positive matrix, in place. */
function solve(A: Float64Array, b: Float64Array, n: number) { for (let j = 0; j < n; j++) { let d = A[j * n + j]!; for (let k = 0; k < j; k++) d -= A[j * n + k]! ** 2; d = Math.sqrt(Math.max(d, 1e-12)); A[j * n + j] = d; for (let i = j + 1; i < n; i++) { let s = A[i * n + j]!; for (let k = 0; k < j; k++) s -= A[i * n + k]! * A[j * n + k]!; A[i * n + j] = s / d; } } for (let i = 0; i < n; i++) { let s = b[i]!; for (let k = 0; k < i; k++) s -= A[i * n + k]! * b[k]!; b[i] = s / A[i * n + i]!; } for (let i = n - 1; i >= 0; i--) { let s = b[i]!; for (let k = i + 1; k < n; k++) s -= A[k * n + i]! * b[k]!; b[i] = s / A[i * n + i]!; } }

/** Moves the whole body so the goals are met. Returns the greatest distance left, in metres. */
export function reach(h: Human, asked: Goal[], o: ReachOptions = {}): number {
  // What is not asked for behaves as people do: arms hang as they hung, the head goes only part of the way with the back.
  h.root.updateMatrixWorld(true); const free: Goal[] = []; const world = (n: string) => h.bone.get(n)!.getWorldQuaternion(new THREE.Quaternion()); let headWas: THREE.Quaternion | null = null; let head: Goal | null = null;
  if (o.level !== false) { if (!asked.some((g) => g.bone === 'head')) { headWas = world('head'); head = { bone: 'head', turn: headWas.clone(), weight: 0.3 }; free.push(head); } for (const s of ['left', 'right']) if (!asked.some((g) => g.bone.startsWith(s) && /Arm|Hand|Thumb|Index|Middle|Ring|Little/.test(g.bone))) free.push({ bone: `${s}UpperArm`, turn: world(`${s}UpperArm`), weight: 0.6 }); } const goals = [...asked, ...free];
  const keep = new Set(o.keep ?? []); const joints = Object.keys(GIVE).filter((n) => h.bone.has(n) && !keep.has(n)); const hips = h.bone.get('hips')!; const steps = o.steps ?? 24; const at = goals.map((g) => { const b = h.bone.get(g.bone); if (!b) throw new Error(`reach: no bone called ${g.bone}`); return b; });
  const above = goals.map((_, i) => { const s = new Set<THREE.Object3D>(); for (let b: THREE.Object3D | null = at[i]!; b; b = b.parent) s.add(b); return s; }); const heavy = Object.entries(MASS).filter(([n]) => h.bone.has(n)).map(([n, [m, k]]) => { const b = h.bone.get(n)!; const s = new Set<THREE.Object3D>(); for (let x: THREE.Object3D | null = b; x; x = x.parent) s.add(x); return { b, m, off: h.reach.get(n)!.clone().multiplyScalar(k), s }; });
  const cols = joints.length * 3 + 6; const rows = goals.reduce((a, g) => a + (g.at ? 3 : 0) + (g.turn ? 3 : 0), 0) + ((o.balance ?? 0) > 0 ? 2 : 0); const J = new Float64Array(rows * cols); const e = new Float64Array(rows); const give = new Float64Array(cols); joints.forEach((n, i) => give.fill(GIVE[n]!, i * 3, i * 3 + 3)); give.fill(0.5, cols - 6, cols - 3); give.fill(0.9, cols - 3); const arm = joints.map((n) => /Shoulder|Arm|Hand/.test(n));
  const all = [...joints.map((n) => h.bone.get(n)!), hips]; const [p, q, r, c] = [new THREE.Vector3(), new THREE.Quaternion(), new THREE.Vector3(), new THREE.Vector3()]; const axes = [new THREE.Vector3(1, 0, 0), new THREE.Vector3(0, 1, 0), new THREE.Vector3(0, 0, 1)]; const places = all.map(() => new THREE.Vector3()); let left = 0;
  for (let step = 0; step <= steps; step++) {
    h.root.updateMatrixWorld(true); if (head) head.turn!.copy(world('upperChest')).slerp(headWas!, 0.35); J.fill(0); let row = 0; left = 0; all.forEach((b, i) => places[i]!.setFromMatrixPosition(b.matrixWorld));
    goals.forEach((g, i) => { const w = g.weight ?? 1; const b = at[i]!;
      if (g.at) { p.copy(g.tip === true ? h.reach.get(g.bone)! : g.tip ?? r.set(0, 0, 0)).applyMatrix4(b.matrixWorld); r.copy(g.at).sub(p); left = Math.max(left, w >= 1 ? r.length() : 0); if (r.length() > 0.12) r.setLength(0.12); for (let k = 0; k < 3; k++) e[row + k] = r.getComponent(k) * w; all.forEach((x, j) => { if (!above[i]!.has(x)) return; r.copy(p).sub(places[j]!); for (let a = 0; a < 3; a++) { c.copy(axes[a]!).cross(r); for (let k = 0; k < 3; k++) J[(row + k) * cols + j * 3 + a] = c.getComponent(k) * w; } }); for (let k = 0; k < 3; k++) J[(row + k) * cols + cols - 3 + k] = w; row += 3; }
      if (g.turn) { b.getWorldQuaternion(q); const d = g.turn.clone().multiply(q.invert()); if (d.w < 0) d.set(-d.x, -d.y, -d.z, -d.w); const s = Math.hypot(d.x, d.y, d.z); const ang = 2 * Math.atan2(s, d.w); const f = (s > 1e-9 ? Math.min(ang, 0.4) / s : 0) * w * 0.3; e[row] = d.x * f; e[row + 1] = d.y * f; e[row + 2] = d.z * f; all.forEach((x, j) => { if (above[i]!.has(x)) for (let a = 0; a < 3; a++) J[(row + a) * cols + j * 3 + a] = w * 0.3; }); row += 3; } });
    if ((o.balance ?? 0) > 0) { const w = o.balance!; const com = centreOfMass(h); const foot = (n: string) => new THREE.Vector3().setFromMatrixPosition(h.bone.get(n)!.matrixWorld).lerp(r.setFromMatrixPosition(h.bone.get(n.replace('Foot', 'Toes'))!.matrixWorld), 0.45); const l = o.onLeft ?? 0.5; const want = foot('rightFoot').lerp(foot('leftFoot'), l); const floor = want.y; if (o.push) want.addScaledVector(o.push, (com.y - floor) / 9.81); e[row] = THREE.MathUtils.clamp(want.x - com.x, -0.1, 0.1) * w; e[row + 1] = THREE.MathUtils.clamp(want.z - com.z, -0.1, 0.1) * w;
      for (const m of heavy) { p.copy(m.off).applyMatrix4(m.b.matrixWorld); all.forEach((x, j) => { if (arm[j] || !m.s.has(x)) return; r.copy(p).sub(places[j]!); for (let a = 0; a < 3; a++) { c.copy(axes[a]!).cross(r); J[row * cols + j * 3 + a]! += c.x * m.m * w; J[(row + 1) * cols + j * 3 + a]! += c.z * m.m * w; } }); } J[row * cols + cols - 3] = w; J[(row + 1) * cols + cols - 1] = w; }
    if (step === steps || rows === 0) break; const damp = 0.002 + 0.25 * Math.min(1, left) ** 2; const A = new Float64Array(rows * rows); for (let i = 0; i < rows; i++) for (let j = 0; j <= i; j++) { let s = 0; for (let k = 0; k < cols; k++) s += J[i * cols + k]! * give[k]! * J[j * cols + k]!; A[i * rows + j] = A[j * rows + i] = s + (i === j ? damp : 0); } const y = e.slice(); solve(A, y, rows); const x = new Float64Array(cols); for (let k = 0; k < cols; k++) { let s = 0; for (let i = 0; i < rows; i++) s += J[i * cols + k]! * y[i]!; x[k] = s * give[k]!; }
    all.forEach((b, j) => { r.set(x[j * 3]!, x[j * 3 + 1]!, x[j * 3 + 2]!); const a = Math.min(r.length(), 0.35); if (a < 1e-9) return; b.parent!.getWorldQuaternion(q); r.normalize().applyQuaternion(q.invert()); b.quaternion.premultiply(new THREE.Quaternion().setFromAxisAngle(r, a)).normalize(); }); r.set(x[cols - 3]!, x[cols - 2]!, x[cols - 1]!); if (r.length() > 0.12) r.setLength(0.12); hips.parent!.getWorldQuaternion(q); hips.position.add(r.applyQuaternion(q.invert())); for (const n of joints) limit(h, n);
  }
  return left;
}
