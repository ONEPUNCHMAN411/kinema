/**
 * One camera for the whole journey. It holds the marble at a place on the screen, at a size, seen from a side; the world moves around it. Where one
 * scene ends and the next begins with the same numbers, going the same way, nobody can say where the one stopped.
 */
import * as THREE from 'three';
import { contacts } from '../../src/three/contact.ts';

/** x, y: where the marble is, in half heights from the middle, right and up. size: its radius in half heights. az, el: the side it is seen from, radians: 0, 0 is from +z; el up. */
export interface View { x: number; y: number; size: number; az: number; el: number; fov: number; roll?: number }
export type Key = Partial<View> & { t: number };
const NAMES = ['x', 'y', 'size', 'az', 'el', 'fov', 'roll'] as const;

/** A smooth curve through keys that never overshoots them (Fritsch and Carlson 1980); it goes on straight past its ends. */
export function curve(ts: number[], vs: number[]): (t: number) => number {
  const n = ts.length; if (n === 1) return () => vs[0]!; const d = ts.slice(1).map((t, i) => (vs[i + 1]! - vs[i]!) / (t - ts[i]!)); const m = ts.map((_, i) => (i === 0 ? d[0]! : i === n - 1 ? d[n - 2]! : d[i - 1]! * d[i]! <= 0 ? 0 : (2 * d[i - 1]! * d[i]!) / (d[i - 1]! + d[i]!)));
  return (t) => { if (t <= ts[0]!) return vs[0]! + m[0]! * (t - ts[0]!); if (t >= ts[n - 1]!) return vs[n - 1]! + m[n - 1]! * (t - ts[n - 1]!); let i = 0; while (t > ts[i + 1]!) i++; const h = ts[i + 1]! - ts[i]!; const u = (t - ts[i]!) / h; const [a, b] = [u * u * u, u * u]; return (2 * a - 3 * b + 1) * vs[i]! + (a - 2 * b + u) * h * m[i]! + (3 * b - 2 * a) * vs[i + 1]! + (a - b) * h * m[i + 1]!; };
}
/** Keys name only what changes at them. Size goes in steps of so many times, as the eye counts it. */
export function views(keys: Key[]): (t: number) => View {
  const c = NAMES.map((k) => { const l = keys.filter((q) => q[k] !== undefined); if (!l.length) return () => 0; return curve(l.map((q) => q.t), l.map((q) => (k === 'size' ? Math.log(q[k]!) : q[k]!))); });
  return (t) => ({ x: c[0]!(t), y: c[1]!(t), size: Math.exp(c[2]!(t)), az: c[3]!(t), el: c[4]!(t), fov: c[5]!(t), roll: c[6]!(t) });
}
/** Metres from the camera to the marble. */
export const reach = (r: number, v: View) => r / (v.size * Math.tan((v.fov * Math.PI) / 360));
export function hold(camera: THREE.PerspectiveCamera, at: THREE.Vector3, r: number, v: View): number {
  const d = reach(r, v); const tan = Math.tan((v.fov * Math.PI) / 360); const back = new THREE.Vector3(Math.cos(v.el) * Math.sin(v.az), Math.sin(v.el), Math.cos(v.el) * Math.cos(v.az)); camera.fov = v.fov; camera.position.copy(at).addScaledVector(back, d); camera.up.set(0, 1, 0); camera.lookAt(at); if (v.roll) camera.rotateZ(v.roll); camera.updateMatrix(); const right = new THREE.Vector3().setFromMatrixColumn(camera.matrix, 0); const up = new THREE.Vector3().setFromMatrixColumn(camera.matrix, 1);
  camera.position.addScaledVector(right, -v.x * tan * d).addScaledVector(up, -v.y * tan * d); camera.updateProjectionMatrix(); camera.updateMatrixWorld(); return d;
}
/** Where one scene hands the marble to the next: both hold these at the join, and move on from them the same way. */
export const JOINS = {
  glass: { x: 0, y: -0.02, size: 0.56 }, surface: { x: 0, y: 0.05, size: 0.4 }, flight: { x: 0.05, y: 0.1, size: 0.3 }, wall: { x: 0, y: 0, size: 1.5 }, dust: { x: 0, y: -0.05, size: 0.5 }, cloud: { x: 0, y: -0.1, size: 0.24 }, sky: { x: 0, y: -0.12, size: 0.2 },
} satisfies Record<string, Pick<View, 'x' | 'y' | 'size'>>;

/** Puts the scene through its time and says what the marble passes through, how deep, and when. */
export function audit(scene: THREE.Object3D, o: { from: number; to: number; step?: number; pose: (t: number) => { at: THREE.Vector3; r: number }; skip?: THREE.Object3D[]; above?: number; slack?: number }): void {
  const seen = new Map<string, { deep: number; from: number; to: number }>(); for (let t = o.from; t <= o.to; t += o.step ?? 1 / 12) { const p = o.pose(t); for (const c of contacts(scene, { at: p.at, r: p.r, skip: o.skip, above: o.above, slack: o.slack })) { const n = `${c.name}${c.copy === undefined ? '' : ` ${c.copy}`}`; const s = seen.get(n); if (!s) seen.set(n, { deep: c.deep, from: t, to: t }); else { s.deep = Math.max(s.deep, c.deep); s.to = t; } } }
  console.info(`film: contacts ${JSON.stringify([...seen].map(([n, s]) => [n, +s.deep.toPrecision(2), +s.from.toFixed(1), +s.to.toFixed(1)]))}`);
}

/** Never below `floor`, and without a corner where it comes near: it eases over `soft` metres. */
export const least = (x: number, floor: number, soft: number) => (x - floor > 30 * soft ? x : floor + soft * Math.log(1 + Math.exp((x - floor) / soft)));
