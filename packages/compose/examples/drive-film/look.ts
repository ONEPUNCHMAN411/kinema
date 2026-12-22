import { run } from './run.ts';
for (let t = 0.4; t < 4; t += 0.2) { const p = run.pose(t); console.log(t.toFixed(1), 'v', p.speed.toFixed(1), 'slip', p.wheels.map((w) => w.slip.toFixed(1)).join(' '), p.wheels.map((w) => (w.touching ? 'x' : '-')).join('')); }
