/** Bounce light: the same rooms drawn by the raster canvas with probes, without them, and by the path tracer. */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { bounceLight, CineCanvas, type BounceLight } from '../../src/three/index.ts';
import { PathCanvas } from '../../src/three/PathCanvas.tsx';
import { room, type Room } from './scene.ts';

const POST = { toneCurve: 'agx' as const, bloomStrength: 0, grain: 0, vignette: 0, chromaticAberration: 0, split: 0, halation: 0, lift: 0 };
const EXPOSE: Record<Room, number> = { cornell: 0.9, window: 1.5, gallery: 1.3 };

function Raster({ shot = 'cornell' as Room, on = true, quick = false }: { shot?: Room; on?: boolean; /** Fewer samples and probes, for tests on a CPU. */ quick?: boolean }) {
  return <CineCanvas samples={quick ? 1 : 16} background="#000" setup={(scene, renderer, camera) => {
    renderer.shadowMap.enabled = true; const v = room(scene, shot); camera.fov = v.fov; camera.near = 0.05; camera.updateProjectionMatrix(); camera.position.copy(v.eye); camera.lookAt(v.look); if (on) scene.userData.gi = bounceLight(renderer, scene, quick ? { probes: 900, rays: 96, smooth: 3 } : { probes: 3500 });
  }} update={({ scene, sample }) => { const gi = scene.userData.gi as BounceLight | undefined; gi?.update({ sample }); if (sample === 0 && gi) console.info('bounce', JSON.stringify(gi.stats)); }} post={() => ({ ...POST, exposure: EXPOSE[shot] })} />;
}
function Reference({ shot = 'cornell' as Room }: { shot?: Room }) {
  return <PathCanvas samples={400} bounces={6} subframes={1} denoise={false} textureSize={16} setup={(scene, camera) => { const v = room(scene, shot); camera.fov = v.fov; camera.updateProjectionMatrix(); camera.position.copy(v.eye); camera.lookAt(v.look); }} update={() => {}} post={() => ({ ...POST, exposure: EXPOSE[shot] })} />;
}
export default function Root() {
  return <><Composition id="bounce-lab" component={Raster} width={960} height={540} fps={24} durationInFrames={24} defaultProps={{}} /><Composition id="bounce-ref" component={Reference} width={960} height={540} fps={24} durationInFrames={1} defaultProps={{}} /></>;
}
