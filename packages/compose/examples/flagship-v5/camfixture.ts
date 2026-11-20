// Writes the v5 film's camera as motion-manifest camera tracks (60 fps, stride 3): the raw key
// spline the user called not smooth, and the damped rig they accepted. CAMERA-JERK is calibrated on them.
import { writeFileSync } from 'node:fs';
import * as THREE from 'three';
import { TL } from './timeline.ts';
import { cameraAtForAudit, rawCameraAtForAudit } from './film.tsx';
const out = process.argv[2];
function track(pose: (t: number) => { eye: number[]; aim: number[] }) {
  const frames: number[] = [], eye: number[][] = [], look: number[][] = [];
  const last = Math.round(TL.end * 60) - 1;
  for (let f = 0; f <= last; f++) {
    if (!(f === 0 || f === last || f % 3 === 0)) continue;
    const p = pose(f / 60);
    const e = new THREE.Vector3(...(p.eye as [number, number, number]));
    const dir = new THREE.Vector3(...(p.aim as [number, number, number])).sub(e).normalize();
    const l = e.clone().addScaledVector(dir, 3);
    frames.push(f);
    eye.push([e.x, e.y, e.z].map((v) => Math.round(v * 1e5) / 1e5));
    look.push([l.x, l.y, l.z].map((v) => Math.round(v * 1e5) / 1e5));
  }
  return { stride: 3, tracks: [], camera: { frames, eye, look, fov: [] } };
}
writeFileSync(`${out}/v5_camera_raw.json`, JSON.stringify(track((t) => { const r = rawCameraAtForAudit(t); return { eye: r.slice(0, 3), aim: r.slice(3, 6) }; })));
writeFileSync(`${out}/v5_camera_damped.json`, JSON.stringify(track((t) => { const c = cameraAtForAudit(t); return { eye: c.eye, aim: c.aim }; })));
