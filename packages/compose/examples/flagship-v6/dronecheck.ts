// The v6 drone, measured before the bake (drone-flight: "audit the flight as numbers").
// Prints, every 0.25 s: eye speed, height above the ground under it, the distance to the nearest set
// piece (the ground counts by its sweep at the frame's bottom edge) and the angular sweep that gives,
// the gimbal's turn rate, and
// the peak bank. With a directory, also writes the flight as a motion-manifest camera track (60 fps,
// stride 3) to <dir>/v6_camera_drone.json for the CAMERA-JERK fixture.
//   bun examples/flagship-v6/dronecheck.ts [fixture-dir]
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import * as THREE from 'three';
import type { TypefaceData } from '../../src/three/index.ts';
import { TL } from './timeline.ts';
import { cameraAtForAudit, groundForAudit, useLayoutForAudit } from './film.tsx';
import { AMPH, CANYON, MARK_AT, SCULPT, WORD_CUT, WORD_FRAME, WORD_LIGHT, WORD_MOTION, motionLetterXs } from './sets.ts';

const type = JSON.parse(readFileSync(join(import.meta.dir, 'assets/type/inter-650.json'), 'utf8')) as TypefaceData;
useLayoutForAudit(type);

// Set pieces as points with a radius (metres): the distance is to their surface, roughly.
const g = groundForAudit;
const pieces: { name: string; at: [number, number, number]; r: number }[] = [
  { name: 'corridor', at: [1.7, 1.25, -7], r: 0.6 },
  { name: 'sculpture', at: [SCULPT.x, g(SCULPT.x, SCULPT.z) + 7.2, SCULPT.z], r: 5.5 },
  { name: 'plinth', at: [SCULPT.x, g(SCULPT.x, SCULPT.z) + 0.8, SCULPT.z], r: 3.6 },
  { name: 'light', at: [WORD_LIGHT.x, g(WORD_LIGHT.x, WORD_LIGHT.z) + 2.0, WORD_LIGHT.z], r: 1.0 },
  ...motionLetterXs(type).map((x) => ({ name: 'motion', at: [x, g(x, WORD_MOTION.z) + WORD_MOTION.cap / 2, WORD_MOTION.z] as [number, number, number], r: WORD_MOTION.cap * 0.45 })),
  { name: 'cut', at: [CANYON.centre(WORD_CUT.z), g(CANYON.centre(WORD_CUT.z), WORD_CUT.z) + 1.2, WORD_CUT.z], r: 2.0 },
  { name: 'frame', at: [WORD_FRAME.x, g(WORD_FRAME.x, WORD_FRAME.z) + 0.6, WORD_FRAME.z], r: 1.8 },
  { name: 'screens', at: [AMPH.x, g(AMPH.x, AMPH.z) + 3.5, AMPH.z - AMPH.r], r: 3.0 },
  { name: 'mark', at: [MARK_AT.x, g(MARK_AT.x, MARK_AT.z) + MARK_AT.lift, MARK_AT.z], r: 3.0 },
];

const rows: string[] = [];
let prev: { eye: number[]; dir: THREE.Vector3 } | null = null;
let peakRoll = 0;
let peakRatio = { v: 0, t: 0 };
let peakTurn = { v: 0, t: 0 };
let peakSpeed = { v: 0, t: 0 };
for (let i = 0; i <= TL.end * 4; i++) {
  const t = i / 4;
  const c = cameraAtForAudit(t);
  const dir = new THREE.Vector3(c.aim[0] - c.eye[0], c.aim[1] - c.eye[1], c.aim[2] - c.eye[2]).normalize();
  const above = c.eye[1] - g(c.eye[0], c.eye[2]);
  let near = Infinity;
  let nearName = '';
  for (const p of pieces) {
    const d = Math.hypot(c.eye[0] - p.at[0], c.eye[1] - p.at[1], c.eye[2] - p.at[2]) - p.r;
    if (d < near) {
      near = d;
      nearName = p.name;
    }
  }
  // The ground, for a camera looking forward: what sweeps fastest is the bottom edge of the frame,
  // at v * sin^2(theta) / h rad/s, theta the edge's angle below the horizon. Expressed as an
  // equivalent distance so it ranks with the set pieces.
  const pitchDown = Math.asin(Math.max(-1, Math.min(1, -dir.y)));
  const theta = pitchDown + (c.fov * Math.PI) / 360;
  if (t > TL.hit && theta > 0.02) {
    const eqD = above / Math.sin(Math.min(theta, Math.PI / 2)) ** 2;
    if (eqD < near) {
      near = eqD;
      nearName = 'ground';
    }
  }
  if (prev) {
    const v = Math.hypot(c.eye[0] - prev.eye[0], c.eye[1] - prev.eye[1], c.eye[2] - prev.eye[2]) * 4;
    const turn = (prev.dir.angleTo(dir) * 180) / Math.PI * 4;
    const ratio = v / Math.max(0.3, near);
    if (ratio > peakRatio.v) peakRatio = { v: ratio, t };
    if (turn > peakTurn.v) peakTurn = { v: turn, t };
    if (v > peakSpeed.v) peakSpeed = { v, t };
    rows.push(`${t.toFixed(2)}  v ${v.toFixed(2)}  h ${above.toFixed(1)}  near ${nearName} ${near.toFixed(1)}  sweep ${((ratio * 180) / Math.PI).toFixed(0)} deg/s  turn ${turn.toFixed(0)}`);
  }
  peakRoll = Math.max(peakRoll, Math.abs(c.roll));
  prev = { eye: c.eye, dir };
}
console.log(rows.join('\n'));
console.log(`peak speed ${peakSpeed.v.toFixed(2)} m/s at ${peakSpeed.t}; peak sweep ${((peakRatio.v * 180) / Math.PI).toFixed(0)} deg/s at ${peakRatio.t}; peak gimbal turn ${peakTurn.v.toFixed(0)} deg/s at ${peakTurn.t}; peak bank ${peakRoll.toFixed(2)} deg`);

const dir = process.argv[2];
if (dir) {
  const frames: number[] = [];
  const eye: number[][] = [];
  const look: number[][] = [];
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
  writeFileSync(`${dir}/v6_camera_drone.json`, JSON.stringify({ stride: 3, tracks: [], camera: { frames, eye, look, fov: [] } }));
}
