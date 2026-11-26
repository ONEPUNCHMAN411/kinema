/**
 * Asset lineup (2026-11-25): one frame per asset, so the owner can see what Kinema actually has.
 * Frames 0-10: the eleven Quaternius "Ultimate Spaceships" (CC0) v7 used; 11: the Sketchfab
 * "Spaceship EAV 2 Crab" (CC BY 4.0, Ilya Shevchuk); 12: Earth from the NASA 21600 px Blue Marble
 * with the 2048 px cloud layer; 13: the same Earth close up. Studio HDRI light, raster CineCanvas.
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, applyWear, decals, greeble, navLights, normaliseModel, useGltf, useHdr, useTexture, type CineContext } from '../../src/three/index.ts';

const SHIPS = ['Bob', 'Challenger', 'Dispatcher', 'Executioner', 'Imperial', 'Insurgent', 'Omen', 'Pancake', 'Spitfire', 'Striker', 'Zenith', 'Crab-sketchfab'];
const W: { items: THREE.Object3D[]; earth?: THREE.Group } = { items: [] };

function Lineup({ wear, greebles, hero }: { wear?: boolean; greebles?: boolean; hero?: boolean }) {
  const gltfs = SHIPS.map((n) => useGltf(`assets/${n}.glb`));
  const hdr = useHdr('assets/studio_small_09_2k.hdr');
  const day = useTexture('assets/earth21600.jpg');
  const clouds = useTexture('assets/clouds_2048.jpg', { kind: 'data' });
  if (gltfs.some((g) => g === undefined) || hdr === undefined || day === undefined || clouds === undefined) return null;
  return (
    <CineCanvas
      samples={16}
      shutter={0}
      background="#0d0f14"
      setup={(scene, renderer, camera) => {
        const pm = new THREE.PMREMGenerator(renderer);
        scene.environment = pm.fromEquirectangular(hdr).texture;
        scene.environmentIntensity = 0.9;
        pm.dispose();
        const key = new THREE.DirectionalLight(0xfff1e0, 2.2);
        key.position.set(4, 6, 5);
        scene.add(key);
        const rim = new THREE.DirectionalLight(0x9fb8ff, 1.4);
        rim.position.set(-5, 3, -6);
        scene.add(rim);
        for (const g of gltfs) {
          const m = normaliseModel(g!, 4);
          // C2 wear look test: --props '{"wear":true}'.
          // C4 greebles look test: --props '{"greebles":true}' (greebles first, so wear covers them too).
          if (greebles) greeble(m, { seed: 3 });
          // Full hero treatment: --props '{"hero":true}' = greebles, decals, wear and running lights.
          if (hero) {
            greeble(m, { seed: 3 });
            decals(m, { seed: 3 });
            navLights(m);
          }
          if (wear || hero) applyWear(m, { edgeWear: 0.45, grime: 0.5, panelSize: 0.35, noiseScale: 0.06 });
          m.visible = false;
          scene.add(m);
          W.items.push(m);
        }
        // Earth: the 21600 px Blue Marble loaded directly (useTexture downsizes it to what the GPU
        // accepts), a cloud shell, a thin atmosphere rim.
        const earth = new THREE.Group();
        earth.add(new THREE.Mesh(new THREE.SphereGeometry(2, 256, 128), new THREE.MeshStandardMaterial({ map: day, roughness: 0.85, metalness: 0 })));
        earth.add(new THREE.Mesh(new THREE.SphereGeometry(2.015, 256, 128), new THREE.MeshStandardMaterial({ color: 0xffffff, alphaMap: clouds, transparent: true, depthWrite: false, roughness: 1 })));
        earth.add(new THREE.Mesh(new THREE.SphereGeometry(2.08, 128, 64), new THREE.MeshBasicMaterial({ color: 0x5aa0ff, transparent: true, opacity: 0.12, side: THREE.BackSide })));
        earth.visible = false;
        scene.add(earth);
        W.earth = earth;
        camera.near = 0.01;
        camera.far = 100;
      }}
      update={(c: CineContext) => {
        const f = c.baseFrame;
        W.items.forEach((m, i) => (m.visible = i === f));
        if (W.earth) W.earth.visible = f >= SHIPS.length;
        if (f < SHIPS.length) {
          W.items[f]!.rotation.y = 0.6;
          c.camera.position.set(2.9, 1.5, 3.7);
          c.camera.lookAt(0, 0, 0);
        } else if (f === SHIPS.length) {
          W.earth!.rotation.set(0.35, -1.6, 0);
          c.camera.position.set(0, 0.4, 6.2);
          c.camera.lookAt(0, 0, 0);
        } else {
          W.earth!.rotation.set(0.35, -1.6, 0);
          c.camera.position.set(0.5, 0.9, 2.6);
          c.camera.lookAt(0.3, 0.7, 1.4);
        }
      }}
      post={() => ({ exposure: 1.0, bloomStrength: 0.2, bloomThreshold: 1.2, vignette: 0.2, grain: 0.01 })}
    />
  );
}

export default function Root() {
  return <Composition id="lineup" width={1280} height={720} fps={30} durationInFrames={SHIPS.length + 2} component={Lineup} defaultProps={{ wear: false, greebles: false, hero: false }} />;
}
