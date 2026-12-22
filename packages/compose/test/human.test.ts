import { expect, test } from 'bun:test';
import * as THREE from 'three';
import { twistOf } from '../src/three/human.ts';

test('a turn splits into swing and twist', () => {
  const axis = new THREE.Vector3(0.2, -0.9, 0.1).normalize(); const twist = new THREE.Quaternion().setFromAxisAngle(axis, 0.8); const side = new THREE.Vector3(1, 0, 0).cross(axis).normalize(); const swing = new THREE.Quaternion().setFromAxisAngle(side, 0.5);
  const got = twistOf(swing.clone().multiply(twist), axis); expect(got.angleTo(twist)).toBeLessThan(1e-6);
  const left = swing.clone().multiply(twist).multiply(got.invert()); expect(left.angleTo(swing)).toBeLessThan(1e-6);
});
