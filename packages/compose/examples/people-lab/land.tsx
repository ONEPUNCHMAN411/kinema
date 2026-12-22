/** Land with its water and plants. `place` names a view. */
import * as THREE from 'three';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { BIOMES, FilmCanvas, forest, grassField, scatter, skyLight, type SkyState, type Species } from '../../src/three/index.ts';
import { loadLand, type LandLook } from '../../src/three/land.ts';
/** `from` and `to`: x, metres over the ground there, z. */
interface View { land: string; from: [number, number, number]; to: [number, number, number]; fov?: number; sun?: [number, number]; look?: LandLook; bright?: number; plants?: keyof typeof BIOMES; grass?: number }
export const VIEWS: Record<string, View> = {
  peaks: { land: 'mountains', from: [500, 160, 1700], to: [-350, 0, -900], fov: 42, look: { snow: 650 } },
  beach: { land: 'coast', from: [560, 3, 330], to: [900, 3, 330], fov: 55, sun: [28, 200] },
  coast: { land: 'coast', from: [200, 120, 900], to: [300, 0, 200], fov: 50, sun: [35, 230], plants: 'coast' },
  canyon: { land: 'canyon', from: [250, 60, 1300], to: [-100, 0, 0], fov: 50, sun: [24, 250] },
  hills: { land: 'hills', from: [-400, 22, 1300], to: [-300, 10, 300], fov: 45, sun: [26, 245], plants: 'temperate', grass: 60 },
  river: { land: 'hills', from: [-500, 1.6, 1050], to: [-420, 0, 900], fov: 55, sun: [32, 230], plants: 'temperate', grass: 40 },
};
function Lab({ place = 'peaks', spot, samples = 32, from, to, fov, sun: s2, bright = 3.2, bare = false, cloudy = true, only, clean, many = 1e9 }: { spot?: string; clean?: false; only?: string; many?: number; place?: string; samples?: number; from?: [number, number, number]; to?: [number, number, number]; fov?: number; sun?: [number, number]; bright?: number; bare?: boolean; cloudy?: boolean }) {
  const v = VIEWS[place]!; const land = useLoaded(`land-${v.land}`, () => loadLand(assetUrl(`people/land/${v.land}`)), []); if (!land) return null; const sun = s2 ?? v.sun ?? [22, 235]; const state: SkyState = { sun: { elevation: sun[0]!, azimuth: sun[1]! }, haze: 1.4, clouds: cloudy ? { coverage: 0.3 } : null };
  return <FilmCanvas samples={samples} clean={clean} bounces={4} photons={0} sky={() => state} setup={(scene, _r, camera) => {
    scene.add(land.ground({ look: v.look })); const w = land.water(); scene.userData.water = w; scene.add(w.object); const at = (p: [number, number, number]) => new THREE.Vector3(p[0], Math.max(land.heightAt(p[0], p[2]), land.file.sea ? 0 : -1e9) + p[1], p[2]); const mark = land.file.places?.find((p) => p.name === spot); const eye = mark ? new THREE.Vector3(...mark.eye) : at(from ?? v.from); const look = mark ? new THREE.Vector3(...mark.look) : at(to ?? v.to);
    camera.fov = fov ?? v.fov ?? 40; camera.position.copy(eye); camera.lookAt(look); camera.near = 0.1; camera.far = 30000; camera.updateProjectionMatrix();
    if (v.plants && !bare) { const [wood, lawn] = [only !== 'grass', !only || only === 'grass'];
      const g = land.growing; const mid = eye.clone().lerp(look, 0.35); const rules = BIOMES[v.plants].filter((r) => r.id !== 'fern' && r.id !== 'flower').map((r) => ({ ...r, density: r.density * 0.55 })); const plan = scatter({ size: [900, 900], center: [mid.x, mid.z], rules, height: g.height, moisture: g.moisture, seed: 5, avoid: [{ points: [eye, eye.clone().lerp(look, 0.12)], radius: 7 }, ...land.file.rivers.map((r) => ({ points: r.points.filter((_, i) => i % 6 === 0).map((p) => new THREE.Vector3(p[0], 0, p[1])).filter((p) => Math.hypot(p.x - mid.x, p.z - mid.z) < 700), radius: 4 })).filter((a) => a.points.length > 1)] });
      for (const [id, spots] of Object.entries(plan)) if (wood && spots.length && (!only || only === 'trees' || only === id)) { const f = forest(spots.filter((p) => g.mask(p.position.x, p.position.z) > 0.7).sort((p, q) => p.position.distanceTo(eye) - q.position.distanceTo(eye)).slice(0, many), { species: id as Species, focus: [eye], season: 'summer', seed: 3, variants: 3 }); scene.add(f.object); console.info(id, spots.length, Math.round(f.triangles / 1000), 'k triangles'); }
      if (v.grass && lawn) { const f = grassField({ size: [v.grass * 2, v.grass * 2], center: [eye.x, eye.z], ground: g.height, mask: g.mask, focus: [eye], density: 900, height: 0.35, dry: 0.3, max: 350000, seed: 2 }); scene.add(f.object); }
    }
  }} update={({ scene, frame, fps }) => { (scene.userData.water as { update(t: number): void }).update(20 + frame / fps); }} post={() => ({ toneCurve: 'aces2', exposure: skyLight(state).exposure * bright, bloomStrength: 0, bloomThreshold: 2, grain: 0, vignette: 0.05, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="land" component={Lab} width={1400} height={788} fps={24} durationInFrames={240} defaultProps={{}} />; }
