/** The performance autopilot: savings are undone, and the search gives up what shows least. */
import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { lodReady, triangles } from '../src/three/lod.ts';
import { sceneCost, search, tuned, type Tune } from '../src/three/tune.ts';

describe('kc tune', () => {
  test('a scene is drawn lighter and then put back as it was', async () => {
    await lodReady(); const s = new THREE.Scene(); const c = new THREE.PerspectiveCamera(40, 1, 0.1, 500); c.updateMatrixWorld(); const m = (r: number, z: number, n: string) => { const o = new THREE.Mesh(new THREE.SphereGeometry(r, 128, 96), new THREE.MeshStandardMaterial()); o.name = n; o.position.z = -z; s.add(o); return o; }; const near = m(1, 4, 'near'); const far = m(1, 60, 'far'); const speck = m(0.01, 40, 'speck'); const l = new THREE.DirectionalLight(); l.castShadow = true; l.shadow.mapSize.set(2048, 2048); s.add(l); const g = far.geometry;
    const back = tuned(s, c, { shape: 1, small: 2, shadow: 4 }, 1080); expect(speck.visible).toBe(false); expect(triangles(far.geometry)).toBeLessThan(triangles(g) * 0.3); expect(triangles(near.geometry)).toBe(triangles(g)); expect(l.shadow.mapSize.x).toBe(512); back(); expect(speck.visible).toBe(true); expect(far.geometry).toBe(g); tuned(s, c, {}, 1080)(); expect(l.shadow.mapSize.x).toBe(2048); const k = sceneCost(s, c, 1080); expect(k).toMatchObject({ draws: 3, lights: 1, shadows: 1 });
  });
  test('it takes the saving that costs the eye least, and stops when a frame fits', async () => {
    // Shapes save much and show nothing; fewer samples save much and show a little; small things bring nothing.
    let asked = 0; const measure = async (t: Tune) => { asked++; const n = t.samples ?? 16; const shape = t.shape ? 0.4 : 1; return { ms: 10 + n * 8 * shape * (t.scale ?? 1) ** 2, loss: (16 - n) * 0.3 + (t.shape ? 0.05 : 0) + (1 - (t.scale ?? 1)) * 20, mb: t.textures ? 300 : 900 }; };
    const a = await search(measure, { ms: 65, samples: 16, film: false }); expect(a.fits).toBe(true); expect(a.tune).toEqual({ schema: 'kinema.tune/1', shape: 4 }); expect(asked).toBeLessThan(30); const b = await search(measure, { ms: 40, samples: 16, film: false }); expect(b.fits).toBe(true); expect(b.tune.shape).toBeDefined(); expect(b.tune.samples).toBeLessThan(16); expect(b.tune.scale).toBeUndefined(); const c = await search(measure, { ms: 1, samples: 16, film: false, worst: 2 }); expect(c.fits).toBe(false); expect(c.after.loss).toBeLessThanOrEqual(2); expect((await search(measure, { ms: 500, mb: 400, samples: 16, film: false })).tune.textures).toBe(2048); expect((await search(measure, { ms: 500, samples: 16, film: false })).steps).toEqual([]);
  });
});
