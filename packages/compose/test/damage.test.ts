import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { applyDamage, damageAt, makeDebrisGroup, scorchDecalTexture, type DamageLedger } from '../src/three/damage.ts';
import { measureCoverage, setTier } from '../src/three/tier.ts';

function hull(): THREE.Group {
  const g = new THREE.Group();
  const m = new THREE.Mesh(new THREE.BoxGeometry(4, 1, 2, 24, 8, 12), new THREE.MeshStandardMaterial({ color: 0xcccccc, roughness: 0.4 }));
  g.add(m);
  g.updateMatrixWorld(true);
  return g;
}

describe('damage states (S18)', () => {
  test('damaged: the hit area is dented and charred, far areas are untouched', () => {
    const g = hull();
    const { deepest } = applyDamage(g, 'damaged', { impacts: [{ at: [0, 0.5, 0], radius: 0.8 }], seed: 1 });
    expect(deepest).toBeGreaterThan(0.05);
    const mesh = g.children[0] as THREE.Mesh;
    const pos = mesh.geometry.getAttribute('position');
    const col = mesh.geometry.getAttribute('color');
    let nearDark = 1;
    let farColour = 0;
    for (let i = 0; i < pos.count; i++) {
      const p = new THREE.Vector3().fromBufferAttribute(pos, i);
      const d = p.distanceTo(new THREE.Vector3(0, 0.5, 0));
      if (d < 0.1) nearDark = Math.min(nearDark, col.getX(i));
      if (d > 2) farColour = Math.max(farColour, col.getX(i));
    }
    expect(nearDark).toBeLessThan(0.3);
    expect(farColour).toBe(1);
    expect(g.userData.kinemaDamage).toBe('damaged');
    expect((mesh.material as THREE.MeshStandardMaterial).vertexColors).toBe(true);
  });

  test('destroyed: a hole is cut and debris is made', () => {
    const g = hull();
    const before = (g.children[0] as THREE.Mesh).geometry.getAttribute('position').count;
    const { debris } = applyDamage(g, 'destroyed', { impacts: [{ at: [0, 0.5, 0], radius: 1 }], seed: 2, debris: 25 });
    expect(debris).not.toBeNull();
    expect(debris!.count).toBe(25);
    const after = (g.children[0] as THREE.Mesh).geometry.getAttribute('position').count;
    expect(after).not.toBe(before);
  });

  test('the same seed builds the same wreck', () => {
    const a = hull();
    const b = hull();
    applyDamage(a, 'damaged', { impacts: [{ at: [1, 0.5, 0], radius: 0.6 }], seed: 'x' });
    applyDamage(b, 'damaged', { impacts: [{ at: [1, 0.5, 0], radius: 0.6 }], seed: 'x' });
    const pa = (a.children[0] as THREE.Mesh).geometry.getAttribute('position').array;
    const pb = (b.children[0] as THREE.Mesh).geometry.getAttribute('position').array;
    expect(Array.from(pa)).toEqual(Array.from(pb));
  });

  test('the ledger accumulates impacts, keeps the worst state, and a repair resets', () => {
    const ledger: DamageLedger = {
      schema: 'kinema.damage/1',
      entries: [
        { asset: 'tower', state: 'damaged', at: 2, impacts: [{ at: [0, 0, 0], radius: 1 }] },
        { asset: 'tower', state: 'destroyed', at: 5, impacts: [{ at: [1, 0, 0], radius: 2 }] },
        { asset: 'tower', state: 'damaged', at: 6, impacts: [{ at: [2, 0, 0], radius: 1 }] },
        { asset: 'tower', state: 'intact', at: 9, repair: true },
      ],
    };
    expect(damageAt(ledger, 'tower', 1).state).toBe('intact');
    expect(damageAt(ledger, 'tower', 3).impacts.length).toBe(1);
    const at7 = damageAt(ledger, 'tower', 7);
    expect(at7.state).toBe('destroyed');
    expect(at7.impacts.length).toBe(3);
    expect(damageAt(ledger, 'tower', 10)).toEqual({ state: 'intact', impacts: [] });
    expect(damageAt(null, 'tower', 10).state).toBe('intact');
  });

  test('coverage records the damage state for the continuity check', () => {
    const scene = new THREE.Scene();
    const g = setTier(hull(), 'mid', 'tower');
    applyDamage(g, 'damaged', { impacts: [{ at: [0, 0.5, 0], radius: 0.5 }] });
    scene.add(g);
    const cam = new THREE.PerspectiveCamera(50, 1.6, 0.1, 100);
    cam.position.set(0, 0, 8);
    cam.lookAt(0, 0, 0);
    cam.updateMatrixWorld();
    scene.updateMatrixWorld(true);
    const cov = measureCoverage(scene, cam);
    expect(cov[0]).toMatchObject({ asset: 'tower', tier: 'mid', damage: 'damaged' });
  });

  test('T2 A10: scorchDecalTexture fades from dark core to clear edge, and makeDebrisGroup has 3 shapes', () => {
    const tex = scorchDecalTexture(64, 7);
    const data = tex.image.data as Uint8Array;
    const cornerA = data[3]!;
    const centerA = data[(32 * 64 + 32) * 4 + 3]!;
    expect(cornerA).toBeLessThan(10);
    expect(centerA).toBeGreaterThan(150);
    const grp = makeDebrisGroup([{ at: [0, 0, 0], radius: 2 }], 9, 0, 'test');
    expect(grp.children.length).toBe(3);
  });
});
