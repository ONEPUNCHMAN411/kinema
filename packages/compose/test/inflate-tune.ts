// Not a test: inflate on the box and the lab's letters (bun test/inflate-tune.ts).
import * as THREE from 'three';
import { balloonGeometry, bakeDrape, glyphShapes, refineMesh, weldGeometry } from '../src/three/index.ts';
import type { TypefaceData } from '../src/three/text3d.ts';

const vol = (p: ArrayLike<number>, T: number[]) => {
  let v = 0;
  for (let e = 0; e < T.length; e += 3) {
    const [a, b, c] = [3 * T[e]!, 3 * T[e + 1]!, 3 * T[e + 2]!];
    v += p[a]! * (p[b + 1]! * p[c + 2]! - p[b + 2]! * p[c + 1]!) - p[a + 1]! * (p[b]! * p[c + 2]! - p[b + 2]! * p[c]!) + p[a + 2]! * (p[b]! * p[c + 1]! - p[b + 1]! * p[c]!);
  }
  return v / 6;
};
const type = JSON.parse(await Bun.file('examples/drape-lab/assets/type/inter-650.json').text()) as TypefaceData;
const cases: [string, THREE.BufferGeometry][] = [
  ['box e0.1', refineMesh(new THREE.BoxGeometry(0.6, 0.6, 0.2), 0.1)],
  ['O balloon c0.03', balloonGeometry(glyphShapes(type, 'O', 0.0012), { depth: 0.14, cell: 0.03 })],
  ['M balloon c0.03', balloonGeometry(glyphShapes(type, 'M', 0.0012), { depth: 0.14, cell: 0.03 })],
];
for (const [name, g] of cases) {
  const t0 = performance.now();
  const b = bakeDrape(g, 150, { fabric: { density: 0.25, stretch: 2e-6, bend: 0.02, damping: 4, drag: 0.3 }, gravity: 0, stylisedTime: true, inflate: { pressure: (t) => 1 + 0.9 * Math.min(1, t / 2.5) ** 1.5 } });
  const ms = performance.now() - t0;
  const v = vol(b.positions[149]!, b.mesh.tris) / vol(b.mesh.rest, b.mesh.tris);
  const W = weldGeometry(g); const uses = new Map<string, number>(); for (let t = 0; t < W.tris.length; t += 3) for (let k = 0; k < 3; k++) { const a = W.tris[t + k]!, c = W.tris[t + ((k + 1) % 3)]!; const key = a < c ? `${a}_${c}` : `${c}_${a}`; uses.set(key, (uses.get(key) ?? 0) + 1); }
  console.log(`${name} open ${[...uses.values()].filter((c) => c === 1).length} nonmanifold ${[...uses.values()].filter((c) => c > 2).length}`);
  console.log(`${name} (${weldGeometry(g).rest.length / 3} pts): volume x${v.toFixed(3)}, p98 strain ${(Math.max(...b.stats.map((s) => s.strainP98)) * 100).toFixed(1)}%, worst edge ${(Math.max(...b.stats.map((s) => s.maxStrain)) * 100).toFixed(1)}%, ${b.failedAt ?? 'no'} failure, ${(ms / 1000).toFixed(1)} s for 150 frames`);
}
