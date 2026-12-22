/** What the buggy scene sounds like. bun ../../bin/kc.ts stage sound.ts --out stage.json; kin audio stage stage.json -o mix.wav
 *  sounds/engine.wav: a V8 revving (Ford Bronco 1979, CC BY 3.0, Wikimedia Commons). */
import * as THREE from 'three';
import { cameraEar, carSound, stage } from '../../src/sound/index.ts';
import { run } from './run.ts';

export const sound = () => stage({
  seconds: 4, layout: 'stereo', loud: -16,
  ear: cameraEar((t) => ({ position: new THREE.Vector3(10.5, 1, 21), look: run.pose(Math.max(0, t - 0.06)).position }), 4),
  things: [carSound(run, { engine: { file: 'sounds/engine.wav', cylinders: 8 }, seconds: 4 })],
});
