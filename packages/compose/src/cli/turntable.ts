/**
 * `kc turntable <model.glb> --out <dir>` (L5.2): every hero asset gets a turntable before it enters a
 * scene. Renders the model rotating once, normalised to a 2-unit size on a soft floor, in two
 * lightings: a neutral studio (key, rim, fill, environment) and a night look (cool rim, warm neon
 * accent, dark environment), so problems that only show in one light are seen.
 *
 * The model (and an optional .hdr) are copied into a temporary entry folder next to a generated
 * composition, because a render may only read files from its entry's own folder.
 */
import { copyFileSync, mkdirSync, writeFileSync } from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';

const COMPOSE_SRC = path.resolve(import.meta.dir, '..').replace(/\\/g, '/');

export interface TurntableSetup {
  entry: string;
  dir: string;
}

export function writeTurntableEntry(model: string, hdr?: string): TurntableSetup {
  const dir = path.join(os.tmpdir(), `kc-turntable-${Date.now()}`);
  mkdirSync(dir, { recursive: true });
  const ext = path.extname(model).toLowerCase() || '.glb';
  copyFileSync(model, path.join(dir, `model${ext}`));
  if (hdr) copyFileSync(hdr, path.join(dir, 'env.hdr'));
  const entry = path.join(dir, 'turntable.tsx');
  writeFileSync(
    entry,
    `import * as THREE from 'three';
import { Composition, useFrame, useVideoConfig } from '${COMPOSE_SRC}/index.ts';
import { CineCanvas, normaliseModel, useGltf${hdr ? ', useHdr' : ''}, type CineContext } from '${COMPOSE_SRC}/three/index.ts';

const W: { model?: THREE.Object3D; night?: THREE.Group; studio?: THREE.Group } = {};

function Table({ light }: { light: string }) {
  const gltf = useGltf('model${ext}');
  ${hdr ? "const hdr = useHdr('env.hdr');\n  if (gltf === undefined || hdr === undefined) return null;" : 'if (gltf === undefined) return null;'}
  const { durationInFrames } = useVideoConfig();
  return (
    <CineCanvas
      samples={12}
      shutter={0}
      background={light === 'night' ? '#05060c' : '#2a2c30'}
      setup={(scene, renderer, camera) => {
        const m = normaliseModel(gltf!, 2);
        scene.add(m);
        W.model = m;
        ${hdr ? "const pm = new THREE.PMREMGenerator(renderer);\n        scene.environment = pm.fromEquirectangular(hdr!).texture;\n        pm.dispose();" : ''}
        scene.environmentIntensity = light === 'night' ? 0.15 : 0.8;
        const floor = new THREE.Mesh(new THREE.CircleGeometry(4, 64), new THREE.MeshStandardMaterial({ color: light === 'night' ? 0x0a0b10 : 0x3a3c40, roughness: 0.85 }));
        floor.rotation.x = -Math.PI / 2;
        const box = new THREE.Box3().setFromObject(m);
        floor.position.y = box.min.y;
        scene.add(floor);
        if (light === 'night') {
          const rim = new THREE.DirectionalLight(0x6fa8ff, 2.6);
          rim.position.set(-4, 3, -4);
          const neon = new THREE.PointLight(0xff4fb8, 30, 12);
          neon.position.set(2.5, 1.2, 1.5);
          scene.add(rim, neon, new THREE.HemisphereLight(0x223355, 0x050308, 0.25));
        } else {
          const key = new THREE.DirectionalLight(0xfff1e0, 2.4);
          key.position.set(4, 6, 5);
          const rim = new THREE.DirectionalLight(0x9fb8ff, 1.4);
          rim.position.set(-5, 3, -6);
          scene.add(key, rim, new THREE.HemisphereLight(0xdde6ff, 0x302820, 0.5));
        }
        // Frame the model's own bounds: aim at its centre from 25 degrees above, at the distance where
        // its bounding sphere fills the frame height (flat models then still read clearly).
        const centre = box.getCenter(new THREE.Vector3());
        const radius = box.getBoundingSphere(new THREE.Sphere()).radius;
        const dist = radius / Math.sin((camera.fov * Math.PI) / 180 / 2) / 1.0;
        camera.near = 0.01;
        camera.far = 100;
        camera.position.set(centre.x, centre.y + dist * Math.sin(0.44), centre.z + dist * Math.cos(0.44));
        camera.lookAt(centre);
      }}
      update={(c: CineContext) => {
        if (W.model) W.model.rotation.y = (c.frame / durationInFrames) * Math.PI * 2;
      }}
      post={() => ({ bloomStrength: light === 'night' ? 0.15 : 0.05, vignette: 0.2, grain: 0.01 })}
    />
  );
}

export default function Root() {
  return (
    <>
      <Composition id="studio" width={1280} height={720} fps={24} durationInFrames={48} component={Table} defaultProps={{ light: 'studio' }} />
      <Composition id="night" width={1280} height={720} fps={24} durationInFrames={48} component={Table} defaultProps={{ light: 'night' }} />
    </>
  );
}
`,
  );
  return { entry, dir };
}
