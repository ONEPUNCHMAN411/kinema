/** Sky test scenes: one mountain landscape under different suns, a flight through cloud, and orbit. */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, skyLight, type SkyState } from '../../src/three/index.ts';
import { generateTerrain, terrainMesh, thermalErode } from '../../src/three/world.ts';

type Shot = 'top' | 'noon' | 'golden' | 'dusk' | 'overcast' | 'inside' | 'above' | 'orbit' | 'space';
const STATES: Record<Shot, SkyState> = {
  top: { sun: { elevation: 60, azimuth: 180 }, clouds: { coverage: 1, type: 0.5, density: 2 } },
  noon: { sun: { elevation: 52, azimuth: 150 }, clouds: { coverage: 0.42 } },
  golden: { sun: { elevation: 5, azimuth: 338 }, haze: 1.6, clouds: { coverage: 0.45, base: 1700, top: 3900 } },
  dusk: { sun: { elevation: -3, azimuth: 350 }, haze: 1.3, clouds: { coverage: 0.3 } },
  overcast: { sun: { elevation: 40, azimuth: 60 }, haze: 3, clouds: { coverage: 0.95, type: 0.2, base: 1300 } },
  inside: { sun: { elevation: 22, azimuth: 320 }, clouds: { coverage: 0.55, base: 1500, top: 4500, type: 0.8 } },
  above: { sun: { elevation: 9, azimuth: 330 }, clouds: { coverage: 0.62, base: 1500, top: 4200, type: 0.7 } },
  orbit: { sun: { elevation: 8, azimuth: 0 }, ground: 0x0a1a2c, clouds: { coverage: 0.4, base: 2000, top: 9000, scale: 9, density: 0.4 } },
  space: { sun: { elevation: -14, azimuth: 0 }, ground: 0x0a1a2c },
};

function Lab({ shot = 'golden' as Shot }: { shot?: Shot }) {
  const state = STATES[shot];
  const land = shot !== 'top' && !['orbit', 'space'].includes(shot);
  return <CineCanvas samples={16} background="#000" sky={(f) => ({ ...state, clouds: state.clouds ? { ...state.clouds, drift: [f * 4, 0], evolve: f * 0.4 } : null })}
    setup={(scene, _r, camera) => {
      camera.far = 60000; camera.near = 1; camera.fov = 50; camera.updateProjectionMatrix();
      const l = skyLight(state);
      const sun = new THREE.DirectionalLight(l.sun, l.sunIntensity); sun.position.copy(l.direction); scene.add(sun);
      scene.add(new THREE.HemisphereLight(l.sky, l.ground, l.skyIntensity));
      if (!land) return;
      const hf = thermalErode(generateTerrain({ cols: 256, rows: 256, sizeM: 16000, heightM: 1900, seed: 5 }), 20);
      const m = terrainMesh(hf); m.name = 'land'; m.material = new THREE.MeshStandardMaterial({ color: 0x6d6a55, roughness: 1 }); m.position.y = -350; scene.add(m);
      const ship = new THREE.Mesh(new THREE.CapsuleGeometry(9, 60, 8, 24).rotateZ(Math.PI / 2), new THREE.MeshStandardMaterial({ color: 0xc8ccd2, metalness: 0.3, roughness: 0.35 }));
      ship.name = 'ship'; scene.add(ship);
    }}
    update={({ scene, camera, frame }) => {
      const x = frame * 3; const ship = scene.getObjectByName('ship');
      if (shot === 'orbit') { camera.position.set(0, 400000, 0); camera.lookAt(0, 250000, -500000); return; }
      if (shot === 'space') { camera.position.set(0, 900000, 0); camera.lookAt(0, -400000, -3000000); return; }
      if (shot === 'top') { camera.position.set(0, 9000, 5200); camera.lookAt(0, 0, 5199); return; }
      const y = shot === 'inside' ? 2500 : shot === 'above' ? 4700 : 900;
      camera.position.set(x, y, 5200); camera.lookAt(x, y + (shot === 'above' ? -500 : shot === 'inside' ? 60 : 330), 2000);
      ship!.position.set(x + 60, y + 25, 5200 - (shot === 'inside' ? 330 : 260));
    }}
    post={() => ({ toneCurve: 'agx', exposure: ['orbit', 'space'].includes(shot) ? 1 : skyLight(state).exposure, bloomStrength: 0.12, bloomThreshold: 1.5, grain: 0, vignette: 0 })} />;
}

export default function Root() {
  return <Composition id="sky-lab" component={Lab} width={960} height={540} fps={24} durationInFrames={96} defaultProps={{}} />;
}
