/**
 * Flight audit for the vault openers (drone-flight step 12), adapted from flagship-v7/dronecheck.ts:
 * eye speed every 0.25 s, the distance to the station wall (the nearest large surface ahead), the
 * angular sweep speed / distance, and the peak bank. Run: bun examples/other-1pct/dronecheck.ts
 */
import { GAP, LOCK_AT, OPEN_LEN, cameraAt } from './vault.tsx';

const PARTS = ['p01', 'p02', 'p03', 'p04', 'p05', 'p06', 'p07', 'p08', 'p09', 'p10'];
let worst = 0;
for (const pid of PARTS) {
  const len = OPEN_LEN[pid];
  let vmax = 0, sweepMax = 0, roll = 0, endSpeed = 0;
  const dt = 1 / 30;
  for (let t = 0; t + dt <= len; t += dt) {
    const a = cameraAt(pid, t), b = cameraAt(pid, t + dt);
    const v = Math.hypot(b.eye[0] - a.eye[0], b.eye[1] - a.eye[1], b.eye[2] - a.eye[2]) / dt;
    const dist = Math.max(0.3, a.eye[2]); // the station wall is the plane z = 0
    vmax = Math.max(vmax, v);
    sweepMax = Math.max(sweepMax, (v / dist) * (180 / Math.PI));
    roll = Math.max(roll, Math.abs(a.roll));
    if (pid !== 'p10' && t >= LOCK_AT) endSpeed = Math.max(endSpeed, v);
  }
  worst = Math.max(worst, sweepMax);
  console.log(`${pid}  peak ${vmax.toFixed(2)} m/s  peak sweep ${sweepMax.toFixed(1)} deg/s  bank ${roll.toFixed(1)} deg  speed on the lock ${endSpeed.toFixed(4)} m/s`);
}
console.log(`worst sweep ${worst.toFixed(1)} deg/s (limit 60 at the fastest moment); stations ${GAP} m apart`);
