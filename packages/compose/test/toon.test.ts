import { expect, test } from 'bun:test';
import * as THREE from 'three';
import { addOutlines, applyToon, toonGradient } from '../src/three/toon.ts';
import { FINISH_DEFAULTS } from '../src/three/finish.ts';

test('toon keeps colour and textures, outlines add one back-face shell per mesh', () => {
  const g = new THREE.Group();
  const tex = new THREE.Texture();
  const m = new THREE.Mesh(new THREE.SphereGeometry(1), new THREE.MeshStandardMaterial({ color: 0xff8800, map: tex }));
  g.add(m);
  applyToon(g, { bands: 4 });
  const t = m.material as unknown as THREE.MeshToonMaterial;
  expect(t.isMeshToonMaterial).toBe(true);
  expect(t.color.getHex()).toBe(0xff8800);
  expect(t.map).toBe(tex);
  const shells = addOutlines(g, { width: 0.02 });
  expect(shells.length).toBe(1);
  expect((shells[0]!.material as THREE.Material).side).toBe(THREE.BackSide);
  // Toon again does not touch the outline shell.
  applyToon(g);
  expect((shells[0]!.material as THREE.MeshBasicMaterial).isMeshBasicMaterial).toBe(true);
});

test('the gradient has hard bands and the screen modes are off by default', () => {
  const tex = toonGradient(3, 0.2);
  expect(tex.image.width).toBe(3);
  expect(tex.magFilter).toBe(THREE.NearestFilter);
  expect(FINISH_DEFAULTS.ink).toBe(0);
  expect(FINISH_DEFAULTS.halftone).toBe(0);
});
