// Camera motion audit: speed and acceleration of the eye and aim over the film, sampled at 240 Hz.
// A jerk in either is what reads as "not smooth"; this prints the peaks and where they are.
import { TL } from './timeline.ts';
import { cameraAtForAudit } from './film.tsx';
const dt = 1 / 240;
let prev: number[] | null = null, prevV = 0, maxA = 0, maxAt = 0;
const rows: string[] = [];
for (let t = 0; t <= TL.end; t += dt) {
  const c = cameraAtForAudit(t);
  const p = [...c.eye, ...c.aim.map((x: number) => x * 0.5)];
  if (prev) {
    const v = Math.hypot(...p.map((x, i) => x - prev![i])) / dt;
    const a = Math.abs(v - prevV) / dt;
    if (t > 0.05 && a > maxA) { maxA = a; maxAt = t; }
    prevV = v;
    if (Math.abs((t * 4) - Math.round(t * 4)) < dt * 2) rows.push(`${t.toFixed(2)} ${v.toFixed(2)}`);
  }
  prev = p;
}
console.log(rows.join(' | '));
console.log(`max |accel| ${maxA.toFixed(2)} m/s^2 at ${maxAt.toFixed(3)} s`);
