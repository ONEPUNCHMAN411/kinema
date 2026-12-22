/**
 * Versions from a table: one clip or picture for every row.
 *
 *   kc batch promo.tsx --comp promo --data shops.csv --out "out/{id}" [--still 40] [--frames all] [--at-once 2] [--only 3,7]
 *
 * Column names are props; `style.color` or `items.0.title` reach inside. `{name}` in --out is a column.
 */
import { spawn } from 'node:child_process';
import { mkdir, readFile } from 'node:fs/promises';
import path from 'node:path';
import { KinemaComposeError } from '../errors.ts';
import { readTable, type Row } from '../motion/table.ts';

/** Props of a row, with dotted column names opened up. */
export function rowProps(row: Row): Record<string, unknown> { const out: Record<string, unknown> = {}; for (const [k, v] of Object.entries(row)) { if (v === '') continue; const parts = k.split('.'); let at: Record<string, unknown> = out; parts.forEach((p, i) => { if (i === parts.length - 1) { at[p] = v === 'true' ? true : v === 'false' ? false : v; return; } const list = /^\d+$/.test(parts[i + 1]!); at[p] ??= list ? [] : {}; at = at[p] as Record<string, unknown>; }); } return out; }
/** `out/{shop}-{size}` with the row's values, safe as a file name. */
export function rowName(pattern: string, row: Row, i: number): string { return pattern.replace(/\{([^}]+)\}/g, (_, k: string) => { if (k === 'n') return String(i + 1).padStart(3, '0'); if (!(k in row)) throw new KinemaComposeError('BAD_ARGS', `--out names {${k}}, but the table has ${Object.keys(row).join(', ')} and {n}`); return String(row[k]).trim().replace(/[^\p{L}\p{N}._-]+/gu, '-').replace(/^-+|-+$/g, '') || String(i + 1); }); }

export async function batch(entry: string, flags: Map<string, string>): Promise<Record<string, unknown>> {
  const [comp, data, out] = ['comp', 'data', 'out'].map((k) => { const v = flags.get(k); if (!v) throw new KinemaComposeError('BAD_ARGS', `kc batch needs --${k}`, { hint: 'kc batch <entry.tsx> --comp <id> --data rows.csv --out "out/{column}"' }); return v; }) as [string, string, string]; const all = readTable(await readFile(data, 'utf8')); const only = flags.get('only')?.split(',').map(Number); const rows = all.map((r, i) => ({ r, i })).filter(({ i }) => !only || only.includes(i + 1)); const names = rows.map(({ r, i }) => rowName(out, r, i)); const twice = names.find((n, i) => names.indexOf(n) !== i); if (twice) throw new KinemaComposeError('BAD_ARGS', `two rows would both be written to ${twice}`, { hint: 'use a column that differs in every row, or {n}' }); const still = flags.get('still'); const base = JSON.parse(flags.get('props') ?? '{}') as Record<string, unknown>; const kc = path.resolve(import.meta.dir, '../../bin/kc.ts'); const done: unknown[] = []; const failed: unknown[] = []; const queue = rows.map((x, k) => ({ ...x, name: names[k]! }));
  const one = async () => { for (let q = queue.shift(); q; q = queue.shift()) { const file = still !== undefined ? `${q.name}.png` : q.name; await mkdir(path.dirname(path.resolve(file)), { recursive: true }); const args = [still !== undefined ? 'still' : 'render', entry, '--comp', comp, ...(still !== undefined ? ['--frame', still] : ['--frames', flags.get('frames') ?? 'all']), '--props', JSON.stringify({ ...base, ...rowProps(q.r) }), '--out', file]; const said = await new Promise<string>((resolve) => { const c = spawn(process.execPath, [kc, ...args], { stdio: ['ignore', 'pipe', 'pipe'] }); let s = ''; c.stdout.on('data', (d: Buffer) => { s += d.toString(); }); c.on('close', () => resolve(s)); }); let j: Record<string, unknown> = {}; try { j = JSON.parse(said.slice(said.indexOf('{'))) as Record<string, unknown>; } catch { j = { message: said.trim().slice(0, 300) }; } if (j.message) failed.push({ row: q.i + 1, out: file, problem: j.message }); else done.push({ row: q.i + 1, out: file, ...(j.page_errors ? { page_errors: j.page_errors } : {}) }); } };
  await Promise.all(Array.from({ length: Math.max(1, Math.min(8, Number(flags.get('at-once') ?? 2))) }, one)); return { ok: failed.length === 0, rows: rows.length, done, failed };
}
