/** `kc motion <file.bvh>... --out walks.motion [--fps 30] [--mirror]`: motion-capture files as one small library. */
import { readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { KinemaComposeError } from '../errors.ts';
import { packMotions } from '../three/library.ts';
import { readBvh, type Motion } from '../three/motion.ts';

export async function writeMotions(files: string[], flags: Map<string, string>): Promise<Record<string, unknown>> {
  const out = flags.get('out'); if (!out || !files.length) throw new KinemaComposeError('BAD_ARGS', 'kc motion needs files and --out', { hint: 'kc motion walk.bvh run.bvh --out walks.motion' }); const list: Motion[] = []; const bad: string[] = []; const fps = Number(flags.get('fps') ?? 30);
  for (const f of files) { try { const m = readBvh(await readFile(f, 'utf8'), path.basename(f).replace(/\.bvh$/i, ''), { fps }); list.push(m); if (flags.has('mirror')) list.push(m.mirrored()); } catch (e) { bad.push(`${f}: ${(e as Error).message}`); } }
  if (!list.length) throw new KinemaComposeError('BAD_ARGS', bad[0] ?? 'nothing to read'); const b = packMotions(list); await writeFile(out, b);
  return { ok: true, file: out, bytes: b.length, motions: list.length, seconds: Math.round(list.reduce((s, m) => s + m.length, 0)), ...(bad.length ? { not_read: bad } : {}), first: list.slice(0, 12).map((m) => `${m.name} ${m.length.toFixed(1)}s`) };
}
