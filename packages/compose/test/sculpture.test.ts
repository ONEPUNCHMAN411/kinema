import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { applySculpture, rakingDirection, rakingLight, sculptureMasks, SCULPTURE_PRESETS } from '../src/three/sculpture.ts';

describe('sculpture masks', () => {
  test('recesses get the crevice layer, open convex points the high layer', () => {
    const recess = sculptureMasks(0.2, 0.2);
    const ridge = sculptureMasks(1.0, 0.95);
    const flat = sculptureMasks(0.95, 0.5);
    expect(recess.crevice).toBeGreaterThan(0.6);
    expect(recess.high).toBe(0);
    expect(ridge.high).toBeGreaterThan(0.6);
    expect(ridge.crevice).toBe(0);
    expect(flat.crevice).toBeLessThan(0.1);
    expect(flat.high).toBe(0);
  });

  test('every preset is physically plausible', () => {
    for (const [name, p] of Object.entries(SCULPTURE_PRESETS)) {
      for (const v of [p.baseMetal, p.creviceMetal, p.highMetal, p.baseRough, p.creviceRough, p.highRough, p.creviceAmount, p.highAmount]) {
        expect(v, name).toBeGreaterThanOrEqual(0);
        expect(v, name).toBeLessThanOrEqual(1);
      }
      // Polish lowers roughness: high points are never rougher than the base.
      expect(p.highRough, name).toBeLessThanOrEqual(p.baseRough);
    }
  });

  test('applySculpture clones materials and leaves the originals alone', () => {
    const shared = new THREE.MeshStandardMaterial({ color: 0xffffff });
    const g = new THREE.Group();
    const a = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), shared);
    g.add(a);
    const tex = new THREE.DataTexture(new Uint8Array([255, 255, 255, 255]), 1, 1);
    applySculpture(g, { look: 'gold', cavityMap: tex, curvatureMap: tex });
    expect(a.material).not.toBe(shared);
    expect(shared.onBeforeCompile.toString()).not.toContain('sCrev');
  });
});

describe('raking light', () => {
  test('the key sits at the requested elevation and azimuth', () => {
    const d = rakingDirection(20, 90);
    expect(Math.asin(d.y) * 180 / Math.PI).toBeCloseTo(20, 6);
    expect(d.x).toBeGreaterThan(0.9);
    expect(Math.abs(d.z)).toBeLessThan(1e-9);
  });

  test('the rig is a low shadowed key, a rim from behind and a faint fill', () => {
    const scene = new THREE.Scene();
    const target = new THREE.Vector3(0, 1, 0);
    const rig = rakingLight(scene, target, { elevation: 18, azimuth: 70, size: 2 });
    const toKey = rig.key.position.clone().sub(target).normalize();
    expect(Math.asin(toKey.y) * 180 / Math.PI).toBeCloseTo(18, 4);
    expect(rig.key.castShadow).toBe(true);
    const toRim = rig.rim.position.clone().sub(target).normalize();
    expect(toKey.dot(toRim)).toBeLessThan(-0.5);
    expect(rig.fill.intensity).toBeLessThan(0.3);
    rig.dispose();
    expect(scene.children.length).toBe(0);
  });
});
