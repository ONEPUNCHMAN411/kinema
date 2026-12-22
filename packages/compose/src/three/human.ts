/**
 * People from `kin human make`: body, face, eyes, hair and clothes, ready to pose, act and speak.
 *
 *   const hero = readHuman(useAsset('hero.glb'));
 *   scene.add(hero.root);
 *   hero.face({ mouthSmileLeft: 0.6, mouthSmileRight: 0.5 }); hero.look(cameraPosition); hero.settle();
 *
 * Bones rest unturned and are named as in VRM (`leftUpperArm`, `spine`, `head`), so a turn means the same on every body.
 */
import * as THREE from 'three';
import { Figure, type FigureOptions } from './figure.ts';

export type FaceShapes = Record<string, number>;
interface About { helpers: Array<{ bone: string; of?: string; untwist?: number; follow?: string; twist?: number }>; eyes: { left: number[]; right: number[]; radius: number }; mouth: number[]; chin: number[]; nose: number[]; top: number; gender: number; age: number; about: { height: number } }
/** One set of strands on the head: hair, beard, brows or lashes. */
export interface HairSet { name: string; object: THREE.LineSegments; per: number; /** Points at rest, relative to the head bone. */ rest: Float32Array; points: Float32Array; thick: Float32Array; shade: Float32Array; /** How many strands at the start are guides, and which three each strand follows with what shares. */ guides: number; on: Float32Array | null; share: Float32Array | null; shapes: Array<{ name: string; move: Float32Array }>; version: number }

const V = (a: number[]) => new THREE.Vector3(a[0], a[1], a[2]);
/** The part of a turn about an axis. */
export function twistOf(q: THREE.Quaternion, axis: THREE.Vector3, out = new THREE.Quaternion()): THREE.Quaternion { const d = q.x * axis.x + q.y * axis.y + q.z * axis.z; out.set(axis.x * d, axis.y * d, axis.z * d, q.w); const l = out.length(); return l < 1e-8 ? out.identity() : out.set(out.x / l, out.y / l, out.z / l, out.w / l); }

export class Human extends Figure {
  readonly about: About; readonly bone = new Map<string, THREE.Bone>(); readonly rest = new Map<string, THREE.Vector3>(); readonly hair: HairSet[] = []; readonly skins: THREE.SkinnedMesh[] = [];
  /** Where a bone's far end lies from its start, at rest. */
  readonly reach = new Map<string, THREE.Vector3>(); private faceNow = ''; private want: FaceShapes = {};
  constructor(gltf: { scene: THREE.Object3D; animations: THREE.AnimationClip[] }, opts: FigureOptions = {}) {
    super(gltf, { name: 'human', ...opts }); let about: About | undefined; this.root.traverse((o) => { if (o.userData.human) about = o.userData.human as About; }); if (!about) throw new Error('readHuman: this file was not made by `kin human make`; use Figure for other models'); this.about = about;
    for (const b of this.bones) { this.bone.set(b.name, b); if (b.userData.end) this.reach.set(b.name, V(b.userData.end as number[])); } this.root.updateMatrixWorld(true); const back = this.root.matrixWorld.clone().invert(); for (const b of this.bones) this.rest.set(b.name, new THREE.Vector3().setFromMatrixPosition(b.matrixWorld).applyMatrix4(back));
    const dots: THREE.Points[] = []; this.root.traverse((o) => { if ((o as THREE.SkinnedMesh).isSkinnedMesh) this.skins.push(o as THREE.SkinnedMesh); if ((o as THREE.Points).isPoints) dots.push(o as THREE.Points); }); for (const m of this.skins) { m.frustumCulled = false; m.castShadow = m.receiveShadow = true; this.dress(m); }
    for (const d of dots) { d.removeFromParent(); const name = d.userData.strands as string | undefined; if (!name) continue; const n = dots.find((x) => x.userData.numbers === name); if (n) this.grow(d, n, name); }
  }
  private dress(m: THREE.SkinnedMesh) {
    const mat = m.material as THREE.MeshPhysicalMaterial; const kind = mat.userData.kind as string | undefined; m.userData.kind = kind;
    if (kind === 'skin') { mat.userData.film = { under: [0.0021, 0.00085, 0.00047] }; if (mat.map) mat.map.anisotropy = 8; } else if (kind === 'cornea') { mat.userData.film = { thin: true }; mat.thickness = 0; m.castShadow = false; } else if (kind === 'teeth') mat.userData.film = { under: [0.0009, 0.0007, 0.0005] }; else if (kind === 'tongue') mat.userData.film = { under: [0.002, 0.0007, 0.0005] };
  }
  private grow(d: THREE.Points, n: THREE.Points, name: string) {
    const head = this.bone.get('head')!; const at = this.rest.get('head')!; const g = d.geometry; const p = g.attributes.position!; const count = p.count; const rest = new Float32Array(count * 3); d.updateMatrix(); const q = new THREE.Vector3(); for (let i = 0; i < count; i++) { q.fromBufferAttribute(p, i).applyMatrix4(d.matrix).sub(at); rest[i * 3] = q.x; rest[i * 3 + 1] = q.y; rest[i * 3 + 2] = q.z; }
    const per = d.userData.per as number; const m = n.geometry.attributes.position!; const thick = new Float32Array(m.count); const shade = new Float32Array(m.count * 2); for (let i = 0; i < m.count; i++) { thick[i] = m.getX(i); shade[i * 2] = m.getY(i); shade[i * 2 + 1] = m.getZ(i); }
    const names = Object.entries((d as unknown as THREE.Mesh).morphTargetDictionary ?? {}).sort((a, b) => a[1] - b[1]).map((e) => e[0]); const shapes = (g.morphAttributes.position ?? []).map((a, i) => { const v = new Float32Array(count * 3); for (let k = 0; k < count; k++) { v[k * 3] = a.getX(k); v[k * 3 + 1] = a.getY(k); v[k * 3 + 2] = a.getZ(k); } return { name: names[i] ?? '', move: v }; }).filter((s) => s.move.some((x) => x !== 0));
    const index = new Uint32Array((m.count * (per - 1)) * 2); for (let i = 0, k = 0; i < m.count; i++) for (let j = 0; j < per - 1; j++) { index[k++] = i * per + j; index[k++] = i * per + j + 1; }
    const c = V(d.userData.colour as number[]); const colour = new THREE.Color(c.x, c.y, c.z); const geo = new THREE.BufferGeometry(); const points = rest.slice(); geo.setAttribute('position', new THREE.BufferAttribute(points, 3)); geo.setIndex(new THREE.BufferAttribute(index, 1)); const line = new THREE.LineSegments(geo, new THREE.LineBasicMaterial({ color: colour.clone().multiplyScalar(0.8), transparent: true, opacity: 0.55 })); line.name = `${name}-strands`; line.frustumCulled = false; line.userData.hair = new THREE.MeshPhysicalMaterial({ color: colour, roughness: name === 'hair' ? 0.24 : 0.32 });
    const set: HairSet = { name, object: line, per, rest, points, thick, shade, guides: (d.userData.guides as number | undefined) ?? 0, on: (n.geometry.attributes._on?.array as Float32Array | undefined) ?? null, share: (n.geometry.attributes._share?.array as Float32Array | undefined) ?? null, shapes, version: 0 }; line.userData.film = { strands: () => ({ points: set.points, per: set.per, thick: set.thick, shade: set.shade, version: set.version }) }; head.add(line); this.hair.push(set);
  }
  /** Shapes of the face, 0 to 1 each, by their usual names (`jawOpen`, `browInnerUp`, `viseme_O`…). What is not named goes back to rest. */
  face(shapes: FaceShapes): this {
    this.want = shapes; const key = JSON.stringify(shapes); if (key === this.faceNow) return this; this.faceNow = key; const first = this.skins.find((m) => m.userData.kind === 'skin'); const known = first?.morphTargetDictionary ?? {}; for (const n of Object.keys(shapes)) if (!(n in known)) throw new Error(`face: no shape called ${n}; there are ${Object.keys(known).join(', ')}`);
    for (const m of this.skins) { const d = m.morphTargetDictionary; if (!d || !m.morphTargetInfluences) continue; m.morphTargetInfluences.fill(0); for (const [n, w] of Object.entries(shapes)) if (n in d) m.morphTargetInfluences[d[n]!] = w; }
    for (const h of this.hair) { if (h.shapes.length === 0) continue; h.points.set(h.rest); for (const s of h.shapes) { const w = shapes[s.name] ?? 0; if (w) for (let i = 0; i < h.points.length; i++) h.points[i]! += w * s.move[i]!; } this.moved(h); } return this;
  }
  get faceShapes(): FaceShapes { return this.want; }
  /** Say that strands were changed. */
  moved(h: HairSet) { h.version++; h.object.geometry.attributes.position!.needsUpdate = true; }
  /** Turns the eyes to a place in the world, up to `most` radians, and the lids with them. */
  look(at: THREE.Vector3, most = 0.6): this {
    this.root.updateMatrixWorld(true); const head = this.bone.get('head')!; const q = new THREE.Vector3(); const inv = head.matrixWorld.clone().invert(); const local = at.clone().applyMatrix4(inv);
    for (const n of ['leftEye', 'rightEye']) { const b = this.bone.get(n)!; q.copy(local).sub(b.position); const yaw = THREE.MathUtils.clamp(Math.atan2(q.x, q.z), -most, most); const pitch = THREE.MathUtils.clamp(Math.atan2(q.y, Math.hypot(q.x, q.z)), -most * 0.7, most * 0.6); b.quaternion.setFromEuler(new THREE.Euler(-pitch, yaw, 0, 'YXZ')); } return this;
  }
  /** Turns of the eyes, for the shapes that carry the lids along. */
  lids(): FaceShapes { const o: FaceShapes = {}; for (const [n, s] of [['leftEye', 'Left'], ['rightEye', 'Right']] as const) { const e = new THREE.Euler().setFromQuaternion(this.bone.get(n)!.quaternion, 'YXZ'); const up = -e.x / 0.42; o[`eyeLookUp${s}`] = Math.max(0, Math.min(1, up)); o[`eyeLookDown${s}`] = Math.max(0, Math.min(1, -up)); } return o; }
  /** Shares twists along arms and legs, as the skin over them does. Call it after posing, before drawing. */
  settle(): this {
    const t = new THREE.Quaternion(); const a = new THREE.Vector3(); const one = new THREE.Quaternion();
    for (const h of this.about.helpers) { const b = this.bone.get(h.bone); if (!b) continue; if (h.of) { a.copy(this.reach.get(h.of)!).normalize(); twistOf(this.bone.get(h.of)!.quaternion, a, t).invert(); b.quaternion.copy(one).slerp(t, h.untwist ?? 0.7); } else if (h.follow) { a.copy(this.reach.get(b.parent!.name)!).normalize(); twistOf(this.bone.get(h.follow)!.quaternion, a, t); b.quaternion.copy(one).slerp(t, h.twist ?? 0.6); } }
    this.root.updateMatrixWorld(true); return this;
  }
}
export function readHuman(gltf: { scene: THREE.Object3D; animations: THREE.AnimationClip[] }, opts?: FigureOptions): Human { return new Human(gltf, opts); }
