/**
 * Demo: a 3D beat lit from a scene spec, so the raster preview and the path-traced final cannot
 * describe different lighting.
 *
 * The spec is `crates/kinema-checks/assets/scenes/avenue.json`, imported from the repo rather than
 * copied: it is the same file `kin blender render` builds a Cycles scene from and the same file the
 * `LIGHT-*` gate grades, and there is exactly one of it. `kin check` refuses a spec whose sun is
 * below the horizon, whose key casts no shadow, or which has neither a sky nor an HDR; this
 * composition renders through the same validation, so a spec the gate rejects cannot bake.
 *
 * The subject is one cube on a shadow-receiving floor under a 24 degree sun. It exists to prove the
 * path — spec to three.js to pixels — rather than to be interesting on its own.
 *
 * Render: bun bin/kc.ts render examples/scene-spec/lit.tsx --comp scene-spec-lit --frames all --out out/scene-spec
 */

import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { ThreeCanvas } from '../../src/three/index.ts';
import { applySceneSpec, parseSceneSpec, skyColor, type SceneSpec } from '../../src/three/sceneSpec.ts';
import rawSpec from '../../../../crates/kinema-checks/assets/scenes/avenue.json';

const SPEC: SceneSpec = parseSceneSpec(rawSpec as unknown);
const WIDTH = 1280;
const HEIGHT = 720;
const FPS = 30;
const DURATION = 60;
/** The subject's name, so `update` finds it without keeping module state. */
const SUBJECT = 'spec-subject';

function Scene() {
  return (
      <ThreeCanvas
        camera={{ fov: 40, near: 0.1, far: 120, position: [4.2, 2.6, 5.6], lookAt: [0, 0.8, 0] }}
        background={skyColor(SPEC).getHex()}
        setup={(scene, renderer) => {
          applySceneSpec(scene, renderer, SPEC, { shadowExtent: 8 });

          const subject = new THREE.Mesh(
            new THREE.BoxGeometry(1.4, 1.4, 1.4),
            new THREE.MeshStandardMaterial({ color: '#8f9aa6', roughness: 0.55, metalness: 0.05 }),
          );
          subject.name = SUBJECT;
          subject.position.set(0, 0.7, 0);
          subject.castShadow = true;
          subject.receiveShadow = true;
          scene.add(subject);

          const floor = new THREE.Mesh(
            new THREE.PlaneGeometry(24, 24),
            new THREE.MeshStandardMaterial({ color: '#55504a', roughness: 0.9 }),
          );
          floor.rotation.x = -Math.PI / 2;
          floor.receiveShadow = true;
          scene.add(floor);

          // A low warm kicker on the shadow side, so the sun's direction reads in the frame.
          const kicker = new THREE.DirectionalLight(
            new THREE.Color(SPEC.sun?.colour ?? '#ffe9c4'),
            0.15,
          );
          kicker.position.set(-6, 2, -4);
          scene.add(kicker);
        }}
        update={({ scene, frame }) => {
          const subject = scene.getObjectByName(SUBJECT);
          if (subject) {
            subject.rotation.y = (frame / DURATION) * Math.PI * 0.35;
          }
        }}
      />
  );
}

export default function SceneSpecLit() {
  return (
    <Composition
      id="scene-spec-lit"
      width={WIDTH}
      height={HEIGHT}
      fps={FPS}
      durationInFrames={DURATION}
      component={Scene}
    />
  );
}
