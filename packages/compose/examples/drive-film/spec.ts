/** Writes sims/dust.json for `kin sim run`: bun examples/drive-film/spec.ts */
import { mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { dustSpec } from '../../src/three/vehicle.ts';
import { run } from './run.ts';
mkdirSync(path.join(import.meta.dir, 'sims'), { recursive: true }); const s = dustSpec(run, { cell: 0.11, high: 4.5, much: 0.9 }); writeFileSync(path.join(import.meta.dir, 'sims/dust.json'), JSON.stringify(s)); console.log(JSON.stringify({ stats: run.stats, sources: (s.sources as unknown[]).length, low: s.low, size: s.size, at: [0, 1, 2, 3, 3.5].map((t) => run.pose(t).position.toArray().map((v) => +v.toFixed(1))) }));
