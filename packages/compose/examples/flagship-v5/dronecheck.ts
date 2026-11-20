// The drone camera, measured and exported. Prints its speed profile and peak roll, and writes it as a
// motion-manifest camera track (60 fps, stride 3) to <dir>/v5_camera_drone.json, the fixture that
// tests/camera_checks.rs holds against CAMERA-JERK. The keyed-spline fixtures beside it
// (v5_camera_raw.json, v5_camera_damped.json) were written from commit 69ea0ea, before the drone.
//   bun examples/flagship-v5/dronecheck.ts [fixture-dir]
import { writeFileSync } from 'node:fs';
import * as THREE from 'three';
import { TL } from './timeline.ts';
import { cameraAtForAudit } from './film.tsx';

const rows: string[] = [];
let prev: number[] | null = null;
let peakRoll = 0;
for (let i = 0; i <= TL.end * 4; i++) {
  const t = i / 4;
  const c = cameraAtForAudit(t);
  if (prev) rows.push(`${t.toFixed(2)} ${(Math.hypot(c.eye[0] - prev[0], c.eye[1] - prev[1], c.eye[2] - prev[2]) * 4).toFixed(2)}`);
  peakRoll = Math.max(peakRoll, Math.abs(c.roll));
  prev = c.eye;
}
console.log('eye speed m/s every 0.25 s:', rows.join(' | '));
console.log(`peak bank ${peakRoll.toFixed(2)} deg`);

const dir = process.argv[2];
if (dir) {
  const frames: number[] = [], eye: number[][] = [], look: number[][] = [];
  const last = Math.round(TL.end * 60) - 1;
  for (let f = 0; f <= last; f++) {
    if (!(f === 0 || f === last || f % 3 === 0)) continue;
    const c = cameraAtForAudit(f / 60);
    const e = new THREE.Vector3(...(c.eye as [number, number, number]));
    const l = e.clone().addScaledVector(new THREE.Vector3(...(c.aim as [number, number, number])).sub(e).normalize(), 3);
    frames.push(f);
    eye.push([e.x, e.y, e.z].map((v) => Math.round(v * 1e5) / 1e5));
    look.push([l.x, l.y, l.z].map((v) => Math.round(v * 1e5) / 1e5));
  }
  writeFileSync(`${dir}/v5_camera_drone.json`, JSON.stringify({ stride: 3, tracks: [], camera: { frames, eye, look, fov: [] } }));
}
