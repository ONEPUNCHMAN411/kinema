/**
 * Pictures on things, only as much of them as is seen. Every picture is cut into small pages at every size from full down to one page;
 * a quick first look at the scene marks the pages light needs, and only those go to the card. A page that is not there is read from the
 * next smaller size, so nothing is ever missing, and far things use small sizes, which also keeps them from flickering.
 */
import type * as THREE from 'three';
import type { GPUBuffer, GPUDevice, GPUTexture } from './gpu.ts';

/** A page holds SIDE pixels of the picture and a rim, so reading between pixels never leaves it. */
export const SIDE = 120; const RIM = 4; const WHOLE = SIDE + 2 * RIM; const ACROSS = 16; const LAYER = ACROSS * ACROSS;
/** Room in the shared buffer: the table of pages, then one bit for each that was asked for. */
export const TABLE = 1 << 20; export const ASKED = TABLE / 32;
type Source = CanvasImageSource & { width: number; height: number };
interface Picture { key: string; w: number; h: number; levels: Array<{ w: number; h: number; nx: number; at: number }>; start: number; source: Source | null; flip: boolean; /** Its numbers are colours as screens take them, so they are averaged as light. */ light: boolean; sizes: Array<OffscreenCanvas | null> }

const BRIGHT = Float32Array.from({ length: 256 }, (_, i) => { const v = i / 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); const CODE = Uint8Array.from({ length: 4097 }, (_, i) => { const v = i / 4096; return Math.round(255 * (v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055)); });
/** Half the size: four pixels become one, their light averaged, what is see-through counting less. */
function halved(from: CanvasImageSource & { width: number; height: number }, w: number, h: number): OffscreenCanvas {
  const [W, H] = [from.width, from.height]; let g = (from as unknown as OffscreenCanvas).getContext?.('2d') as OffscreenCanvasRenderingContext2D | null | undefined; if (!g || !(from instanceof OffscreenCanvas)) { g = new OffscreenCanvas(W, H).getContext('2d', { willReadFrequently: true })!; g.drawImage(from, 0, 0); } const a = g.getImageData(0, 0, W, H).data; const out = new ImageData(w, h); const o = out.data;
  for (let y = 0; y < h; y++) { const y0 = Math.min(H - 1, y * 2) * W; const y1 = Math.min(H - 1, y * 2 + 1) * W; for (let x = 0; x < w; x++) { const x0 = Math.min(W - 1, x * 2); const x1 = Math.min(W - 1, x * 2 + 1); const [p, q, r, s] = [(y0 + x0) * 4, (y0 + x1) * 4, (y1 + x0) * 4, (y1 + x1) * 4]; const [i, j, k, l] = [a[p + 3]!, a[q + 3]!, a[r + 3]!, a[s + 3]!]; const sum = i + j + k + l; const at = (y * w + x) * 4; const f = sum > 0 ? 4096 / sum : 1024; const [wi, wj, wk, wl] = sum > 0 ? [i, j, k, l] : [1, 1, 1, 1]; for (let c = 0; c < 3; c++) o[at + c] = CODE[Math.round((BRIGHT[a[p + c]!]! * wi + BRIGHT[a[q + c]!]! * wj + BRIGHT[a[r + c]!]! * wk + BRIGHT[a[s + c]!]! * wl) * f)]!; o[at + 3] = sum / 4; } }
  const c = new OffscreenCanvas(w, h); c.getContext('2d', { willReadFrequently: true })!.putImageData(out, 0, 0); return c;
}

export class Pages {
  texture: GPUTexture; private layers = 0; private list: Picture[] = []; private ids = new Map<string, number>(); private table = new Uint32Array(TABLE); private used = 0; private slots: number[] = []; private free: number[] = []; private stamp = new Int32Array(TABLE); private now = 0; private dirty = true; private page = new OffscreenCanvas(WHOLE, WHOLE); private pen = this.page.getContext('2d', { willReadFrequently: true })!;
  /** Changes when the card holds another texture than before. */
  version = 0; readonly notes = new Set<string>();
  /** `most`: megabytes pictures may take. */
  constructor(private device: GPUDevice, public most = 1024, private deepest = 256) { this.texture = this.make(1); this.layers = 1; this.fill(0); }
  private make(layers: number): GPUTexture { return this.device.createTexture({ size: [WHOLE * ACROSS, WHOLE * ACROSS, Math.max(2, layers)], format: 'rgba8unorm', usage: 7 }); }
  private fill(from: number) { for (let i = (from === 0 ? this.layers : this.layers) * LAYER - 1; i >= from * LAYER; i--) this.free.push(i); }
  /** The table, and the sheets of pages, as bytes. */
  entries(): Uint32Array { return this.table.slice(0, Math.max(4, this.used)); }
  get count() { return this.layers; }
  async layer(i: number): Promise<Uint8Array> { const side = WHOLE * ACROSS; const b = this.device.createBuffer({ size: side * side * 4, usage: 9 }); const e = this.device.createCommandEncoder(); e.copyTextureToBuffer({ texture: this.texture, origin: [0, 0, i] }, { buffer: b, bytesPerRow: side * 4 }, [side, side, 1]); this.device.queue.submit([e.finish()]); await b.mapAsync(1); const o = new Uint8Array(b.getMappedRange().slice(0)); b.unmap(); b.destroy(); return o; }
  /** Megabytes in use. */
  get size() { return (this.slots.length * WHOLE * WHOLE * 4) / 1048576; }

  /** The number of a picture for the shader. `side`: its longest side is used no larger than this. */
  id(t: THREE.Texture, side: number): number {
    const im = t.image as (Source & { data?: ArrayBufferView }) | undefined; if (!im?.width) return -1; const key = `${t.uuid}:${side}`; let i = this.ids.get(key); const stamp = `${t.version}:${im.width}x${im.height}`; if (i !== undefined && this.list[i]!.key === stamp) return i;
    let source: Source = im; if (im.data) { const px = new Uint8ClampedArray(im.width * im.height * 4); const d = im.data as Uint8Array; const k = d.length / (im.width * im.height); for (let j = 0; j < im.width * im.height; j++) for (let v = 0; v < 4; v++) px[j * 4 + v] = v < k ? d[j * k + v]! : 255; const c = new OffscreenCanvas(im.width, im.height); c.getContext('2d')!.putImageData(new ImageData(px, im.width, im.height), 0, 0); source = c as unknown as Source; }
    const old = i !== undefined ? this.list[i]! : null; let [w, h] = [im.width, im.height]; let shrink = 1; while (Math.max(w, h) / shrink > side) shrink *= 2; w = Math.max(1, Math.round(w / shrink)); h = Math.max(1, Math.round(h / shrink));
    if (old && old.w === w && old.h === h) { old.source = source; old.flip = t.flipY; old.sizes = []; old.key = stamp; this.again(old); return i!; }
    const levels: Picture['levels'] = []; let n = 0; for (let [a, b] = [w, h]; ; [a, b] = [Math.max(1, a >> 1), Math.max(1, b >> 1)]) { const nx = Math.ceil(a / SIDE); levels.push({ w: a, h: b, nx, at: n }); n += nx * Math.ceil(b / SIDE); if (nx === 1 && b <= SIDE) break; }
    if (this.used + n + levels.length > TABLE) { this.notes.add('too many pictures for the table of pages: some are left out'); return -1; }
    const p: Picture = { key: stamp, w, h, levels, start: this.used, source, flip: t.flipY, light: t.colorSpace === 'srgb', sizes: [] }; levels.forEach((l, k) => { this.table[p.start + k] = levels.length + l.at; }); this.used += n + levels.length; this.dirty = true; if (i === undefined) { i = this.list.length; this.list.push(p); this.ids.set(key, i); } else { this.drop(this.list[i]!); this.list[i] = p; }
    // The smallest size is always there.
    this.load(p, levels.length - 1, 0, 0); return i;
  }
  private drop(p: Picture) { p.levels.forEach((l) => { for (let k = 0; k < l.nx * Math.ceil(l.h / SIDE); k++) { const e = p.start + p.levels.length + l.at + k; const v = this.table[e]!; if (v) { this.free.push(v - 1); this.slots.splice(this.slots.indexOf(e), 1); this.table[e] = 0; } } }); }
  /** The same pages with new content: a film or a drawing that changed. */
  private again(p: Picture) { p.levels.forEach((l, k) => { for (let i = 0; i < l.nx * Math.ceil(l.h / SIDE); i++) { const v = this.table[p.start + p.levels.length + l.at + i]!; if (v) this.paint(p, k, i % l.nx, Math.floor(i / l.nx), v - 1); } }); }

  /** Rows for the shader: width, height, how many sizes, where its table starts. */
  rows(): number[] { return this.list.flatMap((p) => [p.w, p.h, p.levels.length, p.start]); }
  /** The table on its way to the card, when it changed. */
  send(to: GPUBuffer, at: number) { if (!this.dirty) return; this.dirty = false; if (this.used) this.device.queue.writeBuffer(to, at, this.table.buffer as ArrayBuffer, 0, this.used * 4); }

  /** The picture at half, a quarter ... of its size. */
  private sized(p: Picture, level: number): CanvasImageSource & { width: number; height: number } {
    if (level === 0 && p.source!.width === p.w && p.source!.height === p.h) return p.source!; const had = p.sizes[level]; if (had) return had as unknown as Source; const l = p.levels[level]!; const from = level === 0 ? p.source! : this.sized(p, level - 1); if (level > 0 && p.light) return (p.sizes[level] = halved(from, l.w, l.h)) as unknown as Source; const c = new OffscreenCanvas(l.w, l.h); const g = c.getContext('2d', { willReadFrequently: true })!; g.imageSmoothingQuality = 'high'; g.drawImage(from, 0, 0, from.width, from.height, 0, 0, l.w, l.h); p.sizes[level] = c; return c as unknown as Source;
  }
  private paint(p: Picture, level: number, x: number, y: number, slot: number) {
    // Line 0 of a page is v = 0, the bottom of a picture that is not flipped.
    const l = p.levels[level]!; const im = this.sized(p, level); const g = this.pen; g.setTransform(1, 0, 0, 1, 0, 0); g.globalCompositeOperation = 'copy'; g.imageSmoothingEnabled = false; const [x0, y0] = [x * SIDE - RIM, y * SIDE - RIM]; let first = true;
    for (let a = Math.floor(y0 / l.h); a * l.h < y0 + WHOLE; a++) for (let b = Math.floor(x0 / l.w); b * l.w < x0 + WHOLE; b++) {
      // Only the part of the picture that falls on this page, for each of its repeats.
      const [u0, u1] = [Math.max(x0, b * l.w), Math.min(x0 + WHOLE, (b + 1) * l.w)]; const [v0, v1] = [Math.max(y0, a * l.h), Math.min(y0 + WHOLE, (a + 1) * l.h)]; if (u1 <= u0 || v1 <= v0) continue; if (first) { g.clearRect(0, 0, WHOLE, WHOLE); first = false; g.globalCompositeOperation = 'source-over'; }
      const sx = u0 - b * l.w; const [w, h] = [u1 - u0, v1 - v0]; if (p.flip) { g.setTransform(1, 0, 0, -1, 0, v1 - y0); g.drawImage(im, sx, l.h - (v1 - a * l.h), w, h, u0 - x0, 0, w, h); } else { g.setTransform(1, 0, 0, 1, 0, 0); g.drawImage(im, sx, v0 - a * l.h, w, h, u0 - x0, v0 - y0, w, h); }
    }
    const px = g.getImageData(0, 0, WHOLE, WHOLE).data; const s = slot % LAYER; this.device.queue.writeTexture({ texture: this.texture, origin: [(s % ACROSS) * WHOLE, Math.floor(s / ACROSS) * WHOLE, Math.floor(slot / LAYER)] }, px, { bytesPerRow: WHOLE * 4 }, [WHOLE, WHOLE, 1]);
  }
  private grow(): boolean {
    const can = Math.max(1, Math.min(this.deepest, Math.floor((this.most * 1048576) / (WHOLE * WHOLE * 4 * LAYER)))); if (this.layers >= can) return false; const was = this.layers; const next = Math.min(can, Math.max(2, was * 2)); const t = this.make(next); const e = this.device.createCommandEncoder(); e.copyTextureToTexture({ texture: this.texture }, { texture: t }, [WHOLE * ACROSS, WHOLE * ACROSS, was]); this.device.queue.submit([e.finish()]); this.texture.destroy(); this.texture = t; this.layers = next; this.fill(was); this.version++; return true;
  }
  private load(p: Picture, level: number, x: number, y: number): boolean {
    const l = p.levels[level]!; const e = p.start + p.levels.length + l.at + y * l.nx + x; this.stamp[e] = this.now; if (this.table[e]) return false;
    if (!this.free.length && !this.grow()) {
      // Full: what was not asked for lately makes room.
      let old = -1; let at = this.now; for (let i = 0; i < this.slots.length; i++) { const t = this.stamp[this.slots[i]!]!; if (t < at) { at = t; old = i; } } if (old < 0) { this.notes.add(`the pictures seen need more than the ${this.most} MB they were given; the finest parts are drawn softer`); return false; } const o = this.slots[old]!; this.slots[old] = this.slots[this.slots.length - 1]!; this.slots.pop(); this.free.push(this.table[o]! - 1); this.table[o] = 0;
    }
    const slot = this.free.pop()!; this.paint(p, level, x, y, slot); this.table[e] = slot + 1; this.slots.push(e); this.dirty = true; return true;
  }
  /** Bring what was asked for; how many pages are new. Small sizes come first, so that a full card misses only the finest. */
  bring(asked: Uint32Array): number {
    this.now++; for (const p of this.list) this.stamp[p.start + p.levels.length + p.levels[p.levels.length - 1]!.at] = this.now; let n = 0; const want: Array<[Picture, number, number]> = [];
    for (const p of this.list) p.levels.forEach((l, k) => { const at = p.start + p.levels.length + l.at; const m = l.nx * Math.ceil(l.h / SIDE); for (let i = 0; i < m; i++) if (asked[(at + i) >>> 5]! & (1 << ((at + i) & 31))) { this.stamp[at + i] = this.now; if (!this.table[at + i]) want.push([p, k, i]); } }); want.sort((a, b) => b[1] - a[1]); for (const [p, k, i] of want) if (this.load(p, k, i % p.levels[k]!.nx, Math.floor(i / p.levels[k]!.nx))) n++; for (const p of this.list) p.sizes = p.sizes.map((c, i) => (i >= 3 ? c : null)); return n;
  }
  dispose() { this.texture.destroy(); }
}
