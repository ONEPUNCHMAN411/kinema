// Not a test: measures stretch and time for solver settings (bun test/drape-tune.ts).
import * as THREE from 'three';
import { bakeDrape } from '../src/three/drape.ts';

for (const fabric of ['silk', 'cotton', 'leather'] as const) {
  for (const [sub, it] of [[8, 1], [12, 1], [16, 1], [8, 2], [8, 4], [20, 1]] as const) {
    const g = new THREE.PlaneGeometry(0.4, 1, 6, 16);
    g.translate(0, -0.5, 0);
    const t0 = performance.now();
    const b = bakeDrape(g, 60, { fabric, pin: (p) => p.y > -1e-6, substeps: sub, iterations: it, wind: { velocity: [3, 0, 0] } });
    const ms = performance.now() - t0;
    const strain = Math.max(...b.stats.map((s) => s.maxStrain));
    const settled = b.stats[59]!.maxStrain;
    console.log(`${fabric.padEnd(8)} sub ${String(sub).padStart(2)} it ${it}: max strain ${(strain * 100).toFixed(2)}%  end ${(settled * 100).toFixed(2)}%  ${ms.toFixed(0)} ms / 60 frames`);
  }
}
