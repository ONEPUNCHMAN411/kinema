// Calibration for a CAMERA-JERK detector: jerk (change of acceleration) of the eye+aim path sampled
// at the motion manifest's rate (60 fps, stride 3 = 20 Hz), raw key spline vs the damped rig.
import { TL } from './timeline.ts';
import { cameraAtForAudit, rawCameraAtForAudit } from './film.tsx';
function stats(f: (t: number) => number[], hz: number) {
  const dt = 1 / hz;
  const p: number[][] = [];
  for (let t = 0; t <= TL.end + 1e-9; t += dt) p.push(f(t));
  const vel = (a: number[], b: number[]) => a.map((x, i) => (b[i] - x) / dt);
  const v = p.slice(1).map((x, i) => vel(p[i], x));
  const a = v.slice(1).map((x, i) => vel(v[i], x));
  const j = a.slice(1).map((x, i) => Math.hypot(...vel(a[i], x)));
  const sorted = [...j].sort((x, y) => x - y);
  const top = j.map((x, i) => [x, (i + 2) * dt] as [number, number]).sort((x, y) => y[0] - x[0]).slice(0, 4);
  return { max: sorted[sorted.length - 1].toFixed(1), p95: sorted[Math.floor(sorted.length * 0.95)].toFixed(1), p50: sorted[Math.floor(sorted.length / 2)].toFixed(2), top: top.map(([x, t]) => `${x.toFixed(1)}@${t.toFixed(2)}s`).join(' ') };
}
const smooth = (t: number) => { const c = cameraAtForAudit(t); return [...c.eye, ...c.aim]; };
for (const hz of [20, 60]) {
  console.log(`${hz} Hz raw   `, JSON.stringify(stats(rawCameraAtForAudit, hz)));
  console.log(`${hz} Hz damped`, JSON.stringify(stats(smooth, hz)));
}

// A key kink is a jerk spike against its own neighbourhood; a hard move is jerk spread over time.
function spikes(f: (t: number) => number[], hz: number) {
  const dt = 1 / hz;
  const p: number[][] = [];
  for (let t = 0; t <= TL.end + 1e-9; t += dt) p.push(f(t));
  const d = (a: number[], b: number[]) => a.map((x, i) => (b[i] - x) / dt);
  const v = p.slice(1).map((x, i) => d(p[i], x));
  const a = v.slice(1).map((x, i) => d(v[i], x));
  const j = a.slice(1).map((x, i) => Math.hypot(...d(a[i], x)));
  const w = Math.round(hz * 1.0);
  const out: [number, number, number][] = [];
  for (let i = 0; i < j.length; i++) {
    const around = j.filter((_, k) => Math.abs(k - i) <= w && Math.abs(k - i) > 2).sort((x, y) => x - y);
    const med = around[Math.floor(around.length / 2)] ?? 0;
    out.push([j[i] / Math.max(med, 0.05), j[i], (i + 2) * dt]);
  }
  return out.sort((x, y) => y[0] - x[0]).slice(0, 5).map(([r, x, t]) => `x${r.toFixed(1)} (${x.toFixed(1)})@${t.toFixed(2)}s`).join('  ');
}
console.log('20 Hz raw    spikes', spikes(rawCameraAtForAudit, 20));
console.log('20 Hz damped spikes', spikes(smooth, 20));
