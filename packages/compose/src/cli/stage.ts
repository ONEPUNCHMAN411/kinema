/** `kc stage <entry.tsx> --out stage.json`: writes down what a scene's `sound` export says, for `kin audio stage`. */
import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { KinemaComposeError } from '../errors.ts';

export async function writeStage(entry: string, flags: Map<string, string>): Promise<Record<string, unknown>> {
  const out = flags.get('out'); if (!out) throw new KinemaComposeError('BAD_ARGS', 'kc stage needs --out', { hint: 'kc stage <entry.tsx> --out stage.json' });
  const m = await import(path.resolve(entry)) as { sound?: unknown }; if (m.sound === undefined) throw new KinemaComposeError('BAD_ARGS', `${entry} has no \`sound\``, { hint: "export const sound = () => stage({ seconds, things: [...] }), with stage from the package's sound helpers" });
  const s = (typeof m.sound === 'function' ? await (m.sound as (p: unknown) => unknown)(JSON.parse(flags.get('props') ?? '{}')) : m.sound) as { seconds?: number; things?: Array<{ name: string; hits?: unknown[]; layers?: unknown[] }>; beds?: unknown[] };
  if (!s || typeof s.seconds !== 'number' || !Array.isArray(s.things)) throw new KinemaComposeError('BAD_ARGS', '`sound` must give { seconds, things: [...] }');
  await mkdir(path.dirname(path.resolve(out)), { recursive: true }); await writeFile(out, JSON.stringify(s));
  return { ok: true, file: out, seconds: s.seconds, things: s.things.map((t) => ({ name: t.name, ...(t.hits ? { hits: t.hits.length } : {}), ...(t.layers ? { layers: t.layers.length } : {}) })), next: `kin audio stage ${out} -o mix.wav` };
}
