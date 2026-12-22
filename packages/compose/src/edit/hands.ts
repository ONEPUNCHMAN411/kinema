/**
 * Keys set by hand, over what the code of a scene does. `kc preview` writes them when things are dragged, a phone writes them when it is
 * the camera, an agent may write them as text: one file beside the entry for each composition and take, `film.shot.keys.json`, in the
 * form `kc curves` reads. Renders apply them by themselves.
 *
 *   { "schema": "kinema.keys/1", "tracks": { "box.position.x": { "keys": [{ "t": 0, "v": 0 }, { "t": 1, "v": 2 }] }, "camera.fov": ... } }
 *
 * The first part is the name of the object, or `camera`, or `#2/0` for one without a name (its place among the children). After it:
 * position.x y z, rotation.x y z (degrees), scale or scale.x y z, look.x y z (where a camera or spotlight points), color.r g b,
 * intensity, visible, opacity, roughness, metalness, fov, focus, aperture.
 */
import * as THREE from 'three';
import { tracksFromKeyFile, type KeyFile } from '../anim/graph.ts';
import type { Track } from '../anim/track.ts';
import { store } from '../runtime/store.ts';

export interface KeysFile extends KeyFile { schema?: 'kinema.keys/1'; note?: string }
const PARTS = /^(.+)\.(position|rotation|scale|look|color)\.([xyzrgb])$/; const ONE = /^(.+)\.(scale|intensity|visible|opacity|roughness|metalness|fov|focus|aperture)$/;
/** `box.position.x` taken apart, or null when it names nothing that can be keyed. */
export function splitName(name: string): { object: string; what: string; part: string } | null { const m = PARTS.exec(name); if (m) return { object: m[1]!, what: m[2]!, part: m[3]! }; const o = ONE.exec(name); return o ? { object: o[1]!, what: o[2]!, part: '' } : null; }

type Row = { object: string; what: string; part: string; track: Track };
let made: { of: unknown; rows: Row[] } | null = null;
function rows(): Row[] {
  const file = store.keys?.[store.activeId ?? '']?.[store.take ?? '']; if (!file) return []; if (made?.of === file) return made.rows;
  const out: Row[] = []; for (const [name, track] of tracksFromKeyFile(file)) { const s = splitName(name); if (!s) throw new Error(`the key file names "${name}", which is not something of an object; see edit/hands.ts for what can be keyed`); out.push({ ...s, track }); } made = { of: file, rows: out }; return out;
}
/** The object a name stands for. */
export function objectOf(scene: THREE.Object3D, camera: THREE.Object3D, name: string): THREE.Object3D | null { if (name === 'camera') return camera; if (name.startsWith('#')) { let o: THREE.Object3D | undefined = scene; for (const i of name.slice(1).split('/')) o = o?.children[Number(i)]; return o ?? null; } return scene.getObjectByName(name) ?? null; }
/** The name keys use for an object. */
export function nameOf(scene: THREE.Object3D, o: THREE.Object3D): string { if ((o as THREE.Camera).isCamera) return 'camera'; if (o.name && scene.getObjectByName(o.name) === o) return o.name; const path: number[] = []; for (let p: THREE.Object3D | null = o; p && p !== scene; p = p.parent) path.unshift(p.parent?.children.indexOf(p) ?? 0); return `#${path.join('/')}`; }

/** Put what is keyed where the keys say, at `t` seconds of the canvas. The canvases call it after a scene's own `update`. */
export function byHand(scene: THREE.Scene, camera: THREE.PerspectiveCamera, t: number): void {
  const list = rows(); if (!list.length) return; const looks = new Map<THREE.Object3D, THREE.Vector3>(); const D = Math.PI / 180;
  for (const r of list) {
    const o = objectOf(scene, camera, r.object); if (!o) continue; const v = r.track.value(t); const k = r.part as 'x' | 'y' | 'z'; const m = (o as THREE.Mesh).material as THREE.MeshStandardMaterial | undefined; const l = o as THREE.Light;
    if (r.what === 'position') o.position[k] = v; else if (r.what === 'rotation') o.rotation[k] = v * D; else if (r.what === 'scale') { if (k) o.scale[k] = v; else o.scale.setScalar(v); }
    else if (r.what === 'look') { let q = looks.get(o); if (!q) { const s = (o as THREE.SpotLight).target; q = s?.isObject3D ? s.position.clone() : new THREE.Vector3(0, 0, -5).applyQuaternion(o.quaternion).add(o.position); looks.set(o, q); } q[k] = v; }
    else if (r.what === 'color') { const c = l.isLight ? l.color : m?.color; if (c) c[r.part as 'r' | 'g' | 'b'] = Math.max(0, v); } else if (r.what === 'visible') o.visible = v > 0.5; else if (r.what === 'intensity') { if (l.isLight) l.intensity = Math.max(0, v); else if (m) m.emissiveIntensity = Math.max(0, v); }
    else if (r.what === 'fov') { if ((o as THREE.PerspectiveCamera).isPerspectiveCamera) (o as THREE.PerspectiveCamera).fov = v; } else if (m && (r.what === 'opacity' || r.what === 'roughness' || r.what === 'metalness')) m[r.what] = Math.min(1, Math.max(0, v));
  }
  for (const [o, q] of looks) { const s = (o as THREE.SpotLight).target; if (s?.isObject3D) { s.position.copy(q); s.updateMatrixWorld(); } else o.lookAt(q); }
}
/** The lens with focus and opening from the keys. */
export function handLens<T extends { aperture: number; focus: number }>(lens: T | undefined, t: number): T | undefined { const list = rows().filter((r) => r.object === 'camera' && (r.what === 'focus' || r.what === 'aperture')); if (!list.length) return lens; const out = { ...(lens ?? { aperture: 0, focus: 5 }) } as T; for (const r of list) out[r.what as 'focus' | 'aperture'] = Math.max(0, r.track.value(t)); return out; }

/** Fewer keys through the same movement: keeps those without which it would be off by more than `off`. */
export function thinned(points: Array<[number, number]>, off: number): Array<[number, number]> { if (points.length < 3) return points; const keep = new Set([0, points.length - 1]); const go = (a: number, b: number) => { let most = 0; let at = -1; const [p, q] = [points[a]!, points[b]!]; for (let i = a + 1; i < b; i++) { const [t, v] = points[i]!; const e = Math.abs(v - (p[1] + ((q[1] - p[1]) * (t - p[0])) / (q[0] - p[0] || 1))); if (e > most) { most = e; at = i; } } if (at >= 0 && most > off) { keep.add(at); go(a, at); go(at, b); } }; go(0, points.length - 1); return [...keep].sort((a, b) => a - b).map((i) => points[i]!); }
