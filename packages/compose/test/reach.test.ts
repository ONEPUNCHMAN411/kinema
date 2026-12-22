import { expect, test } from 'bun:test';
import { existsSync, readFileSync } from 'node:fs';
import * as THREE from 'three';
import { centreOfMass, limit, reach } from '../src/three/reach.ts';
import type { Human } from '../src/three/human.ts';

/** The skeleton of a made person, without pictures or skin. */
function bones(who = 'man'): Human | null {
  const f = `${process.env.HOME}/models/kinema-workspace/people/${who}.glb`; if (!existsSync(f)) return null; const b = readFileSync(f); const n = b.readUInt32LE(12); const j = JSON.parse(b.subarray(20, 20 + n).toString()); const list: THREE.Bone[] = j.skins[0].joints.map((i: number) => { const o = j.nodes[i]; const x = new THREE.Bone(); x.name = o.name; x.position.fromArray(o.translation); x.userData = o.extras; return x; }); j.skins[0].joints.forEach((i: number, k: number) => (j.nodes[i].children ?? []).forEach((c: number) => list[k]!.add(list[c]!)));
  const root = new THREE.Group(); root.add(list[0]!); root.updateMatrixWorld(true); const bone = new Map(list.map((x) => [x.name, x])); const reachOf = new Map(list.map((x) => [x.name, new THREE.Vector3().fromArray(x.userData.end)])); return { root, bone, reach: reachOf } as unknown as Human;
}
const place = (h: Human, n: string) => new THREE.Vector3().setFromMatrixPosition(h.bone.get(n)!.matrixWorld);

test('hand to the floor, feet stay, the body balances', () => {
  const h = bones(); if (!h) return; const feet = ['leftFoot', 'rightFoot'].map((bone) => ({ bone, at: place(h, bone), turn: new THREE.Quaternion() })); const low = new THREE.Vector3(0.12, 0.3, 0.5); const t = performance.now(); const left = reach(h, [...feet, { bone: 'leftHand', at: low }], { balance: 1, steps: 60 }); const ms = performance.now() - t;
  expect(left).toBeLessThan(0.01); for (const f of feet) expect(place(h, f.bone).distanceTo(f.at)).toBeLessThan(0.01); const com = centreOfMass(h); const mid = place(h, 'leftToes').add(place(h, 'rightToes')).add(place(h, 'leftFoot')).add(place(h, 'rightFoot')).multiplyScalar(0.25); expect(Math.hypot(com.x - mid.x, com.z - mid.z)).toBeLessThan(0.05); expect(com.y).toBeLessThan(0.95); for (const n of h.bone.keys()) expect(limit(h, n)).toBeLessThan(1e-3); console.log(`reach: ${ms.toFixed(0)} ms, ${(left * 1000).toFixed(1)} mm left`);
});
test('an elbow does not bend backwards and what is out of reach is said', () => {
  const h = bones(); if (!h) return; const b = h.bone.get('leftLowerArm')!; const x = h.reach.get('leftLowerArm')!.clone().normalize().cross(new THREE.Vector3(0, 0, 1)).normalize(); b.quaternion.setFromAxisAngle(x, -1); expect(limit(h, 'leftLowerArm')).toBeGreaterThan(0.9); const feet = ['leftFoot', 'rightFoot'].map((bone) => ({ bone, at: place(h, bone) })); expect(reach(h, [...feet, { bone: 'leftHand', at: new THREE.Vector3(3, 3, 0) }], { balance: 0.5 })).toBeGreaterThan(1);
});
test('a goal just out of reach stretches the body and never breaks it', () => {
  for (const who of ['man', 'woman']) { const h = bones(who); if (!h) return; const feet = ['leftFoot', 'rightFoot'].map((bone) => ({ bone, at: place(h, bone), turn: new THREE.Quaternion() })); const left = reach(h, [...feet, { bone: 'leftHand', at: new THREE.Vector3(0.25, 2.12, 0.25) }], { balance: 1, steps: 60 }); expect(Number.isFinite(left)).toBe(true); for (const b of h.bone.values()) { expect(b.matrixWorld.elements.every(Number.isFinite)).toBe(true); } const hips = place(h, 'hips'); expect(Math.hypot(hips.x, hips.z)).toBeLessThan(0.4); console.log(who, `${(left * 100).toFixed(1)} cm left, hips`, hips.toArray().map((x) => x.toFixed(2)).join(' ')); }
});
