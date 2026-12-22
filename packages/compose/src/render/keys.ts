/** Key files beside an entry: `film.shot.keys.json` for composition `shot`, `film.shot@bold.keys.json` for its take `bold` (edit/hands.ts). */
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import * as path from 'node:path';
import { KinemaComposeError } from '../errors.ts';
import type { KeysFile } from '../edit/hands.ts';

const stem = (entry: string) => path.basename(entry).replace(/\.[jt]sx?$/, '');
/** Where the keys of a composition and take are kept. */
export function keyFile(entry: string, comp: string, take = ''): string { return path.join(path.dirname(entry), `${stem(entry)}.${comp}${take ? `@${take}` : ''}.keys.json`); }
export function keyFiles(entry: string): Array<{ file: string; comp: string; take: string }> {
  const dir = path.dirname(entry); const s = stem(entry); if (!existsSync(dir)) return []; return readdirSync(dir).filter((n) => n.startsWith(`${s}.`) && n.endsWith('.keys.json')).sort().map((n) => { const m = n.slice(s.length + 1, -'.keys.json'.length); const at = m.indexOf('@'); return { file: path.join(dir, n), comp: at < 0 ? m : m.slice(0, at), take: at < 0 ? '' : m.slice(at + 1) }; });
}
export function readKeys(entry: string): Record<string, Record<string, KeysFile>> {
  const out: Record<string, Record<string, KeysFile>> = {}; for (const k of keyFiles(entry)) { let v: KeysFile; try { v = JSON.parse(readFileSync(k.file, 'utf8')) as KeysFile; } catch (e) { throw new KinemaComposeError('BAD_ARGS', `${k.file} is not JSON: ${(e as Error).message}`, { hint: 'kc preview writes these files; mend it or take it away' }); } if (!v || typeof v.tracks !== 'object') throw new KinemaComposeError('BAD_ARGS', `${k.file} has no "tracks"`, { hint: '{"schema": "kinema.keys/1", "tracks": {"box.position.x": {"keys": [{"t": 0, "v": 1}]}}}' }); (out[k.comp] ??= {})[k.take] = v; } return out;
}
