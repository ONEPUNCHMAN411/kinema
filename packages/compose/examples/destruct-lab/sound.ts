/** The wall under the wrecking ball, by ear. First: kin audio kit <folder of hits> -o kit.json */
import * as THREE from 'three';
import { destroy, fracture } from '../../src/three/index.ts';
import { breakSound, stage } from '../../src/sound/index.ts';

export const sound = () => {
  const wall = fracture(new THREE.BoxGeometry(6, 3.4, 0.28).translate(0, 1.7, 0), { pieces: 420, focus: [new THREE.Vector3(0.3, 1.9, 0)], gather: 0.55, seed: 3 });
  const bake = destroy({ frames: 72, solids: [{ fracture: wall, material: 'brick', anchored: (c) => c.y < 0.16 || Math.abs(c.x) > 2.85 }], movers: [{ geometry: new THREE.IcosahedronGeometry(0.55, 1), pose: (t, p) => { const a = 1.15 - 2.0 * Math.min(1, t / 0.95) ** 1.7; p.set(0.3, 7.4 - 5.5 * Math.cos(a), 5.5 * Math.sin(a) + 0.2); } }] });
  return stage({ seconds: 4, layout: '5.1', loud: -18, ear: [4.6, 1.7, -7.2, -0.54, 0, 0.84], room: { box: { size: [40, 12, 40], made_of: { floor: 'concrete', ceiling: 'open', walls: 'open' } } }, things: [breakSound(bake, { kit: 'kit.json', what: 'stone' })] });
};
