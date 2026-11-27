import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { Figure, jointFolds, twoBoneIK } from '../src/three/figure.ts';

/** Hips > UpperLeg.L > LowerLeg.L > Foot.L, each 0.45 below the last; a walk clip moves the hips +x. */
function rig() {
  const scene = new THREE.Group();
  const hips = new THREE.Bone(); hips.name = 'Hips'; hips.position.set(0, 1, 0);
  const up = new THREE.Bone(); up.name = 'UpperLeg.L'; up.position.set(0.1, 0, 0);
  const low = new THREE.Bone(); low.name = 'LowerLeg.L'; low.position.set(0, -0.45, 0);
  const foot = new THREE.Bone(); foot.name = 'Foot.L'; foot.position.set(0, -0.45, 0);
  hips.add(up); up.add(low); low.add(foot); scene.add(hips);
  const walk = new THREE.AnimationClip('Walk', 1, [new THREE.VectorKeyframeTrack('Hips.position', [0, 1], [0, 1, 0, 1, 1, 0])]);
  const kneel = new THREE.AnimationClip('Kneel', 1, [new THREE.QuaternionKeyframeTrack('LowerLeg.L.quaternion', [0, 1], [...new THREE.Quaternion().toArray(), ...new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(1, 0, 0), THREE.MathUtils.degToRad(170)).toArray()])]);
  return { scene, animations: [walk, kneel] };
}

describe('figure playback', () => {
  test('strips crossfade and sample the right clip time, repeatably', () => {
    const f = new Figure(rig()).setStrips([
      { clip: 'Walk', start: 0, end: 2, loop: true, fadeOut: 0.5 },
      { clip: 'Kneel', start: 1.5, end: 3, fadeIn: 0.5 },
    ]);
    const mid = f.stripState(1.75);
    expect(mid[0]!.weight).toBeCloseTo(0.5, 6);
    expect(mid[1]!.weight).toBeCloseTo(0.5, 6);
    expect(f.stripState(1.25)[0]!.time).toBeCloseTo(0.25, 6);
    f.pose(0.5);
    const x1 = f.bones.find((b) => b.name === 'Hips')!.position.x;
    f.pose(0.9);
    f.pose(0.5);
    expect(f.bones.find((b) => b.name === 'Hips')!.position.x).toBeCloseTo(x1, 9);
    expect(() => f.setStrips([{ clip: 'Fly', start: 0 }])).toThrow(/has Walk, Kneel/);
  });

  test('in-place removes the clip travel; keep reports it', () => {
    const keep = new Figure(rig(), { rootMotion: 'keep' }).setStrips([{ clip: 'Walk', start: 0 }]);
    keep.pose(0);
    keep.record();
    keep.pose(0.8);
    expect(keep.record().clipTravel[0]).toBeCloseTo(0.8, 4);
    const still = new Figure(rig(), { rootMotion: 'in-place' }).setStrips([{ clip: 'Walk', start: 0 }]);
    still.pose(0);
    still.record();
    still.pose(0.8);
    expect(Math.abs(still.record().clipTravel[0])).toBeLessThan(1e-6);
  });

  test('joint folds are measured and reported past 150 degrees', () => {
    const f = new Figure(rig()).setStrips([{ clip: 'Kneel', start: 0 }]);
    f.pose(0);
    expect(jointFolds(f.root)['LowerLeg.L']).toBeCloseTo(0, 3);
    f.pose(1);
    expect(jointFolds(f.root)['LowerLeg.L']).toBeCloseTo(170, 1);
    expect(f.record().folds[0]!.joint).toBe('LowerLeg.L');
    const exempt = new Figure(rig(), { exempt: /LowerLeg/ }).setStrips([{ clip: 'Kneel', start: 0 }]);
    exempt.pose(1);
    expect(exempt.record().folds).toEqual([]);
  });
});

describe('two-bone IK', () => {
  test('the foot reaches a reachable target, bends towards the pole and keeps its bone lengths', () => {
    const { scene } = rig();
    scene.updateMatrixWorld(true);
    const [up, low, foot] = ['UpperLeg.L', 'LowerLeg.L', 'Foot.L'].map((n) => scene.getObjectByName(n) as THREE.Bone);
    const target = new THREE.Vector3(0.3, 0.35, 0.2);
    twoBoneIK(up!, low!, foot!, target, new THREE.Vector3(0.1, 0.6, 1));
    const p = (o: THREE.Object3D) => o.getWorldPosition(new THREE.Vector3());
    expect(p(foot!).distanceTo(target)).toBeLessThan(1e-4);
    expect(p(up!).distanceTo(p(low!))).toBeCloseTo(0.45, 5);
    expect(p(low!).distanceTo(p(foot!))).toBeCloseTo(0.45, 5);
    expect(p(low!).z).toBeGreaterThan(0.2);
  });
});
