import { expect, test } from 'bun:test';
import * as THREE from 'three';
import { readFootageCamera } from '../src/three/index.ts';

test('a solved camera stands and looks where it should', () => {
  const h = Math.SQRT1_2; const c = readFootageCamera({ schema: 'kinema.camera/1', width: 1920, height: 1080, fps: 24, fov: 40, k1: 0, floor: true, frames: [[0, [0, 1.6, 0], [0, 0, 0, 1]], [10, [2, 1.6, 0], [0, h, 0, h]]], points: [[0, 0, -5]] });
  const cam = new THREE.PerspectiveCamera(); c.set(cam, 0); const v = new THREE.Vector3(0, 0, -5).project(cam); expect(v.x).toBeCloseTo(0, 6); expect(v.y).toBeLessThan(0); expect(cam.fov).toBe(40);
  c.set(cam, 5); expect(cam.position.x).toBeCloseTo(1, 6); c.set(cam, 99); expect(cam.position.x).toBe(2);
  // Turned a quarter to the left: looks along -x.
  const d = cam.getWorldDirection(new THREE.Vector3()); expect(d.x).toBeCloseTo(-1, 5); expect(c.points().geometry.getAttribute('position').count).toBe(1); expect(() => readFootageCamera({})).toThrow('kin footage camera');
});
