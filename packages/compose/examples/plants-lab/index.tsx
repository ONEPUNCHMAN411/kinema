/** Plants test scenes: each species alone, then a forest, a meadow and grass at the lens. */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { BIOMES, CineCanvas, forest, grassField, scatter, skyLight, tree, undergrowth, type Season, type SkyState, type Species } from '../../src/three/index.ts';
import { fbm2 } from '../../src/three/world.ts';

type Shot = Species | 'forest' | 'boreal' | 'meadow' | 'grass' | 'savanna';
const V = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);
const WIDE: Record<string, { biome: keyof typeof BIOMES; size: [number, number]; eye: THREE.Vector3; look: THREE.Vector3; hill: number; sky: SkyState }> = {
  forest: { biome: 'temperate', size: [150, 170], eye: V(0, 1.8, 72), look: V(3, 4.5, 30), hill: 5, sky: { sun: { elevation: 24, azimuth: 318 }, haze: 2.5, clouds: { coverage: 0.3 } } },
  boreal: { biome: 'boreal', size: [420, 420], eye: V(0, 34, 200), look: V(0, 8, 40), hill: 40, sky: { sun: { elevation: 32, azimuth: 250 }, haze: 4, clouds: { coverage: 0.4 } } },
  meadow: { biome: 'meadow', size: [220, 220], eye: V(0, 1.3, 100), look: V(0, 3.2, 40), hill: 7, sky: { sun: { elevation: 20, azimuth: 300 }, haze: 1.5, clouds: { coverage: 0.4 } } },
  savanna: { biome: 'savanna', size: [320, 320], eye: V(0, 2.4, 140), look: V(0, 5, 60), hill: 4, sky: { sun: { elevation: 9, azimuth: 330 }, haze: 3, clouds: { coverage: 0.2 } } },
};

function Lab({ shot = 'oak' as Shot, season: chosen, wind = 4, seed = 3 }: { shot?: Shot; season?: Season; wind?: number; seed?: number }) {
  const season: Season = chosen ?? (shot === 'maple' ? 'autumn' : 'summer'); const wide = WIDE[shot]; const state: SkyState = wide?.sky ?? { sun: { elevation: 38, azimuth: 225 }, clouds: { coverage: 0.35 } };
  const w = { speed: wind, direction: [1, 0.3] as [number, number] };
  return <CineCanvas samples={12} background="#000" sky={() => state} setup={(scene, renderer, camera) => {
    renderer.shadowMap.enabled = true; renderer.shadowMap.type = THREE.PCFSoftShadowMap; camera.near = 0.05; camera.far = 4000; camera.fov = 45; const tick: Array<(t: number) => void> = [];
    const l = skyLight(state); const sun = new THREE.DirectionalLight(l.sun, l.sunIntensity); sun.castShadow = true; scene.add(sun, sun.target, new THREE.HemisphereLight(l.sky, l.ground, l.skyIntensity));
    const cover = (r: number, at: THREE.Vector3) => { sun.position.copy(l.direction).multiplyScalar(r * 4).add(at); sun.target.position.copy(at); Object.assign(sun.shadow.camera, { left: -r, right: r, top: r, bottom: -r, near: 1, far: r * 9 }); sun.shadow.mapSize.set(4096, 4096); sun.shadow.bias = -0.0004; sun.shadow.normalBias = 0.03; };
    const soil = (size: [number, number], h: (x: number, z: number) => number, color: number) => { const g = new THREE.PlaneGeometry(size[0], size[1], 160, 160).rotateX(-Math.PI / 2); const p = g.getAttribute('position'); for (let i = 0; i < p.count; i++) p.setY(i, h(p.getX(i), p.getZ(i))); g.computeVertexNormals(); const m = new THREE.Mesh(g, new THREE.MeshStandardMaterial({ color, roughness: 1 })); m.receiveShadow = true; m.name = 'soil'; scene.add(m); };
    if (wide) {
      const h = (x: number, z: number) => fbm2(x / 95 + 3, z / 95 + 8, 4, 5) * wide.hill; const eye = wide.eye.clone(); if (shot !== 'boreal') eye.y += h(eye.x, eye.z); scene.userData.eye = eye; scene.userData.look = wide.look.clone().add(V(0, shot === 'boreal' ? 0 : h(wide.look.x, wide.look.z), 0));
      const focus = [eye]; const plan = scatter({ size: wide.size, rules: BIOMES[wide.biome], height: h, seed, avoid: [{ points: [eye, eye.clone().lerp(wide.look, 0.6)], radius: shot === 'forest' ? 2.2 : 5 }] });
      for (const [id, spots] of Object.entries(plan)) {
        if (id === 'fern' || id === 'flower') scene.add(undergrowth(spots, { kind: id, seed, petals: [0xf4f0e4, 0xd8557a, 0xe9c13a, 0x7a62c9] }).object);
        else { const f = forest(spots, { species: id as Species, focus, season, wind: w, seed }); scene.add(f.object); tick.push(f.update); console.info(id, spots.length, 'plants', f.leaves, 'leaves', Math.round(f.triangles / 1000), 'k triangles'); }
      }
      soil(wide.size, h, shot === 'savanna' ? 0x8a6f45 : 0x3d3524); const g = grassField({ size: wide.size, ground: h, focus, wind: w, seed, density: shot === 'meadow' ? 1500 : shot === 'forest' ? 260 : 500, height: shot === 'meadow' ? 0.5 : shot === 'savanna' ? 0.7 : 0.22, dry: shot === 'savanna' ? 0.95 : 0.12, max: 500000 }); scene.add(g.object); tick.push(g.update);
      cover(shot === 'forest' ? 60 : 130, V(0, 0, shot === 'boreal' ? 60 : eye.z - 50));
    } else if (shot === 'grass') {
      const g = grassField({ size: [9, 9], wind: w, seed, density: 4200, height: 0.24, focus: [V(0, 0.16, 1.1)] }); scene.add(g.object); tick.push(g.update); soil([9, 9], () => 0, 0x33291a); cover(5, V(0, 0, 0)); scene.userData.eye = V(0, 0.16, 1.1); scene.userData.look = V(0, 0.13, 0);
    } else {
      const t = tree({ species: shot as Species, seed, season, wind: w }); scene.add(t.object); tick.push(t.update); console.info(shot, t.leaves, 'leaves', Math.round(t.triangles / 1000), 'k triangles'); const H = t.height;
      soil([H * 90, H * 90], () => 0, 0x5b6136); cover(H * 1.1, V(0, H / 2, 0)); scene.userData.eye = V(0, H * 0.3, H * 1.55); scene.userData.look = V(0, H * 0.5, 0);
    }
    scene.userData.tick = tick;
  }} update={({ scene, camera, frame }) => { camera.position.copy(scene.userData.eye); camera.lookAt(scene.userData.look); (scene.userData.tick as Array<(t: number) => void>).forEach((f) => f(frame / 24)); }}
    post={() => ({ toneCurve: 'aces2', exposure: skyLight(state).exposure * 2, bloomStrength: 0.05, bloomThreshold: 1.5, grain: 0, vignette: 0, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="plants-lab" component={Lab} width={960} height={540} fps={24} durationInFrames={96} defaultProps={{}} />; }
