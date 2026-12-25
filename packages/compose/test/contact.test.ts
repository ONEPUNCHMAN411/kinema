import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { contacts } from '../src/three/contact.ts';

describe('contacts', () => {
  const scene = new THREE.Scene(); const post = new THREE.Mesh(new THREE.BoxGeometry(0.2, 4, 0.2), new THREE.MeshBasicMaterial()); post.name = 'post'; post.position.set(2, 2, 0); const floor = new THREE.Mesh(new THREE.PlaneGeometry(20, 20).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial()); floor.name = 'floor'; scene.add(post, floor);
  const ball = (x: number) => contacts(scene, { at: new THREE.Vector3(x, 1, 0), r: 1, above: 0.05 });
  test('beside a post there is none; half in it, it is named and measured', () => { expect(ball(0.8)).toEqual([]); const [c] = ball(1.4); expect(c!.name).toBe('post'); expect(c!.deep).toBeCloseTo(0.5, 5); });
  test('the floor counts only when asked for', () => { expect(contacts(scene, { at: new THREE.Vector3(-3, 0.8, 0), r: 1 }).map((c) => c.name)).toEqual(['floor']); });
  test('a copy among many is found by its number, also when it is turned and stretched', () => {
    const many = new THREE.InstancedMesh(new THREE.BoxGeometry(1, 1, 1), new THREE.MeshBasicMaterial(), 3); many.name = 'crates'; const m = new THREE.Matrix4(); for (let i = 0; i < 3; i++) many.setMatrixAt(i, m.compose(new THREE.Vector3(10 * i, 0.5, 8), new THREE.Quaternion(), new THREE.Vector3(1, 1, 4))); const s = new THREE.Scene(); s.add(many);
    const l = contacts(s, { at: new THREE.Vector3(11, 0.9, 8), r: 0.8, above: 0.05 }); expect(l.length).toBe(1); expect(l[0]!.copy).toBe(1); expect(l[0]!.deep).toBeCloseTo(0.3, 5);
  });
});
