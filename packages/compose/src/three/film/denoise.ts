/**
 * Cleans the last grain out of a traced picture with a small neural network, run by Kinema's own compute
 * shaders. The network's shape and weights are Intel Open Image Denoise's "rt_hdr_alb_nrm" (Apache 2.0, see
 * denoiseWeights.ts); it looks at the light, the plain colour of things and which way they face, so edges and
 * textures stay while noise goes.
 */
import type { GPUBuffer, GPUDevice } from './gpu.ts';
import type { FilmPicture } from './film.ts';

const CONV = /* wgsl */ `
struct P { w: u32, h: u32, ia: u32, ib: u32, up: u32, at: u32, bias: u32, relu: u32 }
@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var<storage, read> a: array<vec4f>;
@group(0) @binding(2) var<storage, read> b: array<vec4f>;
@group(0) @binding(3) var<storage, read> k: array<vec4f>;
@group(0) @binding(4) var<storage, read_write> o: array<vec4f>;
@compute @workgroup_size(8, 8) fn conv(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= p.w || id.y >= p.h) { return; } var s = k[p.bias + id.z]; let n = p.ia + p.ib; let aw = p.w >> p.up; let ah = p.h >> p.up;
  for (var t = 0u; t < 9u; t++) {
    let x = i32(id.x) + i32(t % 3u) - 1; let y = i32(id.y) + i32(t / 3u) - 1; if (x < 0 || y < 0 || x >= i32(p.w) || y >= i32(p.h)) { continue; }
    let ux = u32(x) >> p.up; let uy = u32(y) >> p.up; var m = p.at + (id.z * n * 9u + t) * 4u;
    for (var i = 0u; i < p.ia; i++) { let v = a[(i * ah + uy) * aw + ux]; s += k[m] * v.x + k[m + 1u] * v.y + k[m + 2u] * v.z + k[m + 3u] * v.w; m += 36u; }
    for (var i = 0u; i < p.ib; i++) { let v = b[(i * p.h + u32(y)) * p.w + u32(x)]; s += k[m] * v.x + k[m + 1u] * v.y + k[m + 2u] * v.z + k[m + 3u] * v.w; m += 36u; }
  }
  o[(id.z * p.h + id.y) * p.w + id.x] = select(s, max(s, vec4f(0.0)), p.relu == 1u);
}
@compute @workgroup_size(8, 8) fn pool(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= p.w || id.y >= p.h) { return; } let w = p.w * 2u; let r = (id.z * p.h * 2u + id.y * 2u) * w + id.x * 2u;
  o[(id.z * p.h + id.y) * p.w + id.x] = max(max(a[r], a[r + 1u]), max(a[r + w], a[r + w + 1u]));
}`;

// Light squeezed so that dark and bright count as the eye counts them (the curve the network was trained with).
const [A, B, C, D, E, F, G, Y0, Y1, X0, X1] = [1.41283765e3, 1.64593172, 0.431384981, -2.94139609e-3, 0.192653254, 6.26026094e-3, 0.998620152, 1.5794576e-6, 3.22087631e-2, 2.23151711e-3, 0.370974749];
const squeeze = (y: number) => (y <= Y0 ? A * y : y <= Y1 ? B * y ** C + D : E * Math.log(y + F) + G);
const open = (x: number) => (x <= X0 ? x / A : x <= X1 ? Math.max(0, (x - D) / B) ** (1 / C) : Math.exp((x - G) / E) - F);
const TOP = squeeze(65504);

function halfToFloat(h: number): number { const s = h & 0x8000 ? -1 : 1; const e = (h >> 10) & 31; const m = h & 1023; return e === 0 ? s * m * 2 ** -24 : e === 31 ? (m ? NaN : s * Infinity) : s * (1 + m / 1024) * 2 ** (e - 15); }

interface Layer { at: number; bias: number; ins: number; outs: number }

export class Denoiser {
  private pipes!: { conv: object; pool: object; layout: object }; private weights!: GPUBuffer; private layers = new Map<string, Layer>();
  private constructor(private device: GPUDevice) {}
  static async create(device: GPUDevice, file: Uint8Array): Promise<Denoiser> {
    const d = new Denoiser(device); const v = new DataView(file.buffer, file.byteOffset, file.byteLength); if (v.getUint16(0, true) !== 0x41d7) throw new Error('the denoiser weights are damaged'); let p = Number(v.getBigUint64(4, true)); const count = v.getUint32(p, true); p += 4; const raw = new Map<string, { dims: number[]; at: number }>();
    for (let i = 0; i < count; i++) { const l = v.getUint16(p, true); p += 2; const name = new TextDecoder().decode(file.subarray(p, p + l)); p += l; const nd = v.getUint8(p++); const dims: number[] = []; for (let k = 0; k < nd; k++) { dims.push(v.getUint32(p, true)); p += 4; } p += nd + 1; raw.set(name, { dims, at: Number(v.getBigUint64(p, true)) }); p += 8; }
    // Four channels go together, so weights become 4 by 4 blocks: [out block][in block][3x3 place][in channel] -> four outs.
    const all: number[] = []; for (const [name, w] of raw) { if (!name.endsWith('.weight')) continue; const n = name.slice(0, -7); const bias = raw.get(`${n}.bias`)!; const [o, c] = w.dims as [number, number]; const [os, cs] = [Math.ceil(o / 4), Math.ceil(c / 4)]; const at = all.length / 4; const get = (a: number, b: number, t: number) => (a < o && b < c ? halfToFloat(v.getUint16(w.at + ((a * c + b) * 9 + t) * 2, true)) : 0); for (let a = 0; a < os; a++) for (let b = 0; b < cs; b++) for (let t = 0; t < 9; t++) for (let k = 0; k < 4; k++) for (let j = 0; j < 4; j++) all.push(get(a * 4 + j, b * 4 + k, t)); const ba = all.length / 4; for (let a = 0; a < os * 4; a++) all.push(a < o ? halfToFloat(v.getUint16(bias.at + a * 2, true)) : 0); d.layers.set(n, { at, bias: ba, ins: cs, outs: os }); }
    const f = Float32Array.from(all); d.weights = device.createBuffer({ size: f.byteLength, usage: 0x88 }); device.queue.writeBuffer(d.weights, 0, f.buffer as ArrayBuffer); const module = device.createShaderModule({ code: CONV }); const bad = (await module.getCompilationInfo()).messages.filter((m) => m.type === 'error'); if (bad.length) throw new Error(`denoiser shader: ${bad[0]!.lineNum}:${bad[0]!.linePos} ${bad[0]!.message}`);
    const layout = device.createBindGroupLayout({ entries: [{ binding: 0, visibility: 4, buffer: { type: 'uniform' } }, ...[1, 2, 3].map((binding) => ({ binding, visibility: 4, buffer: { type: 'read-only-storage' } })), { binding: 4, visibility: 4, buffer: { type: 'storage' } }] }); const pl = device.createPipelineLayout({ bindGroupLayouts: [layout] }); const [conv, pool] = await Promise.all(['conv', 'pool'].map((entryPoint) => device.createComputePipelineAsync({ layout: pl, compute: { module, entryPoint } }))); d.pipes = { conv: conv!, pool: pool!, layout }; return d;
  }

  /** The network on one piece whose sides are multiples of 16. `x`: 12 numbers a place, in blocks of four. */
  private async net(x: Float32Array, w: number, h: number): Promise<Float32Array> {
    const dev = this.device; const made: GPUBuffer[] = []; const buf = (n: number, usage = 0x80 | 0x4) => { const b = dev.createBuffer({ size: n, usage }); made.push(b); return b; }; const e = dev.createCommandEncoder(); const none = buf(16); interface T { b: GPUBuffer; w: number; h: number; s: number }
    const run = (pipe: object, a: T, b: T | null, out: { w: number; h: number; s: number }, u: number[]): T => { const o = { b: buf(out.w * out.h * out.s * 16), ...out }; const q = buf(32, 0x48); dev.queue.writeBuffer(q, 0, Uint32Array.from(u).buffer as ArrayBuffer); const c = e.beginComputePass(); c.setPipeline(pipe); c.setBindGroup(0, dev.createBindGroup({ layout: this.pipes.layout, entries: [q, a.b, b?.b ?? none, this.weights, o.b].map((buffer, binding) => ({ binding, resource: { buffer } })) })); c.dispatchWorkgroups(Math.ceil(out.w / 8), Math.ceil(out.h / 8), out.s); c.end(); return o; };
    const conv = (n: string, a: T, b: T | null = null, relu = 1): T => { const l = this.layers.get(n)!; const up = b ? 1 : 0; const [ow, oh] = [a.w << up, a.h << up]; return run(this.pipes.conv, a, b, { w: ow, h: oh, s: l.outs }, [ow, oh, a.s, b?.s ?? 0, up, l.at, l.bias, relu]); }; const pool = (a: T): T => run(this.pipes.pool, a, null, { w: a.w / 2, h: a.h / 2, s: a.s }, [a.w / 2, a.h / 2, a.s, 0, 0, 0, 0, 0]);
    const inp: T = { b: buf(x.byteLength, 0x88), w, h, s: 3 }; dev.queue.writeBuffer(inp.b, 0, x.buffer as ArrayBuffer, x.byteOffset, x.byteLength);
    const p1 = pool(conv('enc_conv1', conv('enc_conv0', inp))); const p2 = pool(conv('enc_conv2', p1)); const p3 = pool(conv('enc_conv3', p2)); const p4 = pool(conv('enc_conv4', p3)); let t = conv('enc_conv5b', conv('enc_conv5a', p4));
    t = conv('dec_conv4b', conv('dec_conv4a', t, p3)); t = conv('dec_conv3b', conv('dec_conv3a', t, p2)); t = conv('dec_conv2b', conv('dec_conv2a', t, p1)); t = conv('dec_conv0', conv('dec_conv1b', conv('dec_conv1a', t, inp)), null, 0);
    const r = buf(w * h * 16, 9); e.copyBufferToBuffer(t.b, 0, r, 0, w * h * 16); dev.queue.submit([e.finish()]); await r.mapAsync(1); const out = new Float32Array(r.getMappedRange().slice(0)); r.unmap(); for (const b of made) b.destroy(); return out;
  }

  /** The picture without its grain. `keep`: 0 fully cleaned, 1 as it was. */
  async clean(p: Omit<FilmPicture, 'layers'>, keep = 0): Promise<Float32Array> {
    const { width: W, height: H, light, albedo, normal } = p; let logs = 0; let some = 0; for (let y = 0; y < H; y += 16) for (let x = 0; x < W; x += 16) { let s = 0; let c = 0; for (let j = y; j < Math.min(H, y + 16); j += 2) for (let i = x; i < Math.min(W, x + 16); i += 2) { const k = (j * W + i) * 4; s += 0.212671 * light[k]! + 0.71516 * light[k + 1]! + 0.072169 * light[k + 2]!; c++; } const l = s / c; if (l > 1e-8) { logs += Math.log2(l); some++; } } const scale = some ? 0.18 / 2 ** (logs / some) : 1;
    const out = new Float32Array(W * H * 4); const EDGE = 96; const MOST = 1024; const cut = (n: number) => { if (n <= MOST) return [[0, n]]; const parts: number[][] = []; const step = MOST - 2 * EDGE; for (let a = 0; a < n; a += step) parts.push([a, Math.min(n, a + step)]); return parts; };
    for (const [y0, y1] of cut(H) as Array<[number, number]>) for (const [x0, x1] of cut(W) as Array<[number, number]>) {
      const [ax, ay] = [Math.max(0, x0 - EDGE), Math.max(0, y0 - EDGE)]; const [bx, by] = [Math.min(W, x1 + EDGE), Math.min(H, y1 + EDGE)]; const w = Math.ceil((bx - ax) / 16) * 16; const h = Math.ceil((by - ay) / 16) * 16; const x = new Float32Array(w * h * 12); const n = w * h * 4;
      for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) { const sx = ax + i < bx ? ax + i : 2 * bx - 1 - ax - i; const sy = ay + j < by ? ay + j : 2 * by - 1 - ay - j; const k = (Math.max(0, sy) * W + Math.max(0, sx)) * 4; const o = (j * w + i) * 4; const f = (v: number) => squeeze(Math.min(65504, Math.max(0, v) * scale)) / TOP; const a = (v: number) => Math.min(1, Math.max(0, v)); const m = (v: number) => a(v * 0.5 + 0.5); x[o] = f(light[k]!); x[o + 1] = f(light[k + 1]!); x[o + 2] = f(light[k + 2]!); x[o + 3] = a(albedo[k]!); x[n + o] = a(albedo[k + 1]!); x[n + o + 1] = a(albedo[k + 2]!); x[n + o + 2] = m(normal[k]!); x[n + o + 3] = m(normal[k + 1]!); x[2 * n + o] = m(normal[k + 2]!); }
      const r = await this.net(x, w, h); for (let y = y0; y < y1; y++) for (let q = x0; q < x1; q++) { const k = (y * W + q) * 4; const o = ((y - ay) * w + q - ax) * 4; for (let c = 0; c < 3; c++) { const v = open(Math.max(0, r[o + c]!) * TOP) / scale; out[k + c] = v + (light[k + c]! - v) * keep; } out[k + 3] = 1; }
    }
    return out;
  }
  dispose() { this.weights.destroy(); }
}
