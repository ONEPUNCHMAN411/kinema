/**
 * A scene on its way to `kin film trace`: everything the light tracer reads, written once, so that a picture can be traced without a
 * browser, on any machine and on several cards. What frames have in common is written once; names are fingerprints of the content.
 */
import { store } from '../../runtime/store.ts';

export interface Keep { put(name: string, b: ArrayBufferView | string): Promise<void>; blob(b: ArrayBufferView): Promise<string>; get(name: string): Promise<ArrayBuffer | null> }
const had = new Set<string>();
/** The folder the command was given, as the page reaches it. */
export function keep(): Keep {
  const base = new URL('__keep/', store.assetServer!).href;
  const send = async (name: string, body: BodyInit) => { const r = await fetch(base + name, { method: 'POST', body }); if (!r.ok) throw new Error(`could not write ${name}: ${await r.text()}`); };
  return {
    put: (name, b) => send(name, typeof b === 'string' ? b : (b as unknown as BodyInit)),
    async blob(b) { const h = new Uint8Array(await crypto.subtle.digest('SHA-256', b as unknown as BufferSource)); const name = `${Array.from(h.subarray(0, 16), (x) => x.toString(16).padStart(2, '0')).join('')}.bin`; if (!had.has(name)) { if (!(await fetch(base + name, { method: 'HEAD' })).ok) await send(name, b as unknown as BodyInit); had.add(name); } return name; },
    async get(name) { const r = await fetch(base + name); return r.ok ? r.arrayBuffer() : null; },
  };
}
export const packetName = (frame: number) => `frame-${String(frame).padStart(6, '0')}`;
