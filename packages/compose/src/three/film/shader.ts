/** The light tracer, as WGSL compute. `film.ts` fills the buffers; the layout notes here are the contract. */

export const FILM_WGSL = /* wgsl */ `
struct U {
  eye: vec4f, right: vec4f, up: vec4f, ahead: vec4f,      // camera; ahead points at the middle of the picture, all scaled to the picture plane at distance 1
  lens: vec4f,                                             // radius, focus distance, cat's eye, squeeze
  size: vec2u, sample: u32, bounces: u32,
  insts: u32, mats: u32, lights: u32, emitters: u32,       // counts
  atMats: u32, atLights: u32, atEmit: u32, atEnv: u32,     // where each table starts in the data buffer, in floats
  env: vec4f,                                              // width, height, strength, turn
  time: f32, photons: u32, radius: f32, cell: f32,         // seconds from the middle of the shutter; photons this pass; gather radius; hash cell
  casterC: vec4f,                                          // ball around what bends light (xyz, r)
  gasN: u32, fires: u32, atFire: u32, clampAt: f32,
  gasLo: array<vec4f, 2>, gasSize: array<vec4f, 2>,        // lo.w thickness, size.w smoke top
  gasA: array<vec4f, 2>, gasB: array<vec4f, 2>,            // albedo + flame top; glow, hotter, has fire, coarse cells
  gasN3: array<vec4f, 2>,                                  // cells of the coarse grid; w: how many fine cells wide
  back: vec4f, blades: f32, seed: u32, wide: vec2f,        // back.w: 1 = plain colour behind the scene for the camera only
}
struct Node { lo: vec3f, a: u32, hi: vec3f, n: u32 }
struct Inst { toLocal: mat3x4f, toWorld: mat3x4f, root: u32, kind: u32, mat: u32, flags: u32, at: u32, attr: u32, motion: u32, light: u32, tint: vec4f }
// kind 0 triangles, 1 drops. flags: 1 stops every shadow ray, 2 hidden from the camera, 4 moves, 8 one tint per thing

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> nodes: array<Node>;
@group(0) @binding(2) var<storage, read> tris: array<vec4f>;     // triangle: corner, edge, edge. drop: centre+radius, speed+kind
@group(0) @binding(3) var<storage, read> attrs: array<u32>;      // triangle: 3 normals, 3 uvs. motion: 9 floats
@group(0) @binding(4) var<storage, read> insts: array<Inst>;
@group(0) @binding(5) var<storage, read> data: array<f32>;
@group(0) @binding(6) var<storage, read_write> film: array<vec4f>;   // three a pixel: light + count, albedo + light squared, normal + depth
@group(0) @binding(7) var<storage, read_write> photons: array<vec4f>;  // two each: place + next, flux + packed normal
@group(0) @binding(8) var<storage, read_write> heads: array<atomic<u32>>;
@group(0) @binding(9) var tEnv: texture_2d<f32>;
@group(0) @binding(10) var tMaps: texture_2d_array<f32>;
@group(0) @binding(11) var sLin: sampler;
@group(0) @binding(12) var sBox: sampler;
@group(0) @binding(13) var tSmoke0: texture_3d<f32>;
@group(0) @binding(14) var tFire0: texture_3d<f32>;
@group(0) @binding(15) var tMost0: texture_3d<f32>;
@group(0) @binding(16) var tSmoke1: texture_3d<f32>;
@group(0) @binding(17) var tFire1: texture_3d<f32>;
@group(0) @binding(18) var tMost1: texture_3d<f32>;

const PI = 3.14159265359;
const FAR = 1e30;
const HASH = 1048576u;

// ---------------------------------------------------------------- chance: scrambled Sobol pairs (Burley 2020)
var<private> seedP: u32; var<private> dimP: u32; var<private> idxP: u32;
fn mixu(a: u32) -> u32 { var x = a; x ^= x >> 16u; x *= 0x7feb352du; x ^= x >> 15u; x *= 0x846ca68bu; x ^= x >> 16u; return x; }
fn owen(v: u32, s: u32) -> u32 { var x = reverseBits(v); x += s; x ^= x * 0x6c50b47cu; x ^= x * 0xb82f1e52u; x ^= x * 0xc7afe638u; x ^= x * 0x8d22f6e6u; return reverseBits(x); }
fn unitf(x: u32) -> f32 { return min(f32(x >> 8u) * 5.9604645e-8, 0.99999994); }
fn rnd2() -> vec2f {
  dimP += 1u; let s = mixu(seedP ^ (dimP * 0x9e3779b9u)); let i = owen(idxP, s); var y = 0u; var v = 0x80000000u; var k = i;
  for (var j = 0u; j < 32u && k != 0u; j++) { if ((k & 1u) == 1u) { y ^= v; } k >>= 1u; v ^= v >> 1u; }
  return vec2f(unitf(owen(reverseBits(i), mixu(s ^ 0xa511e9b3u))), unitf(owen(y, mixu(s ^ 0x63d83595u))));
}
fn rnd() -> f32 { return rnd2().x; }

// ---------------------------------------------------------------- small things
fn lum(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
fn frame(n: vec3f) -> mat3x3f { let s = select(-1.0, 1.0, n.z >= 0.0); let a = -1.0 / (s + n.z); let b = n.x * n.y * a; return mat3x3f(vec3f(1.0 + s * n.x * n.x * a, s * b, -s * n.x), vec3f(b, s + n.y * n.y * a, -n.y), n); }
fn oct(v: u32) -> vec3f { let e = unpack2x16snorm(v); var n = vec3f(e, 1.0 - abs(e.x) - abs(e.y)); if (n.z < 0.0) { n = vec3f((1.0 - abs(e.yx)) * select(vec2f(-1.0), vec2f(1.0), e >= vec2f(0.0)), n.z); } return normalize(n); }
fn unoct(n: vec3f) -> u32 { let q = n / (abs(n.x) + abs(n.y) + abs(n.z)); var e = q.xy; if (q.z < 0.0) { e = (1.0 - abs(q.yx)) * select(vec2f(-1.0), vec2f(1.0), q.xy >= vec2f(0.0)); } return pack2x16snorm(e); }
fn d4(i: u32) -> vec4f { return vec4f(data[i], data[i + 1u], data[i + 2u], data[i + 3u]); }
fn power(a: f32, b: f32) -> f32 { return a * a / max(a * a + b * b, 1e-30); }

// ---------------------------------------------------------------- finding what a ray meets
struct Hit { t: f32, u: f32, v: f32, prim: u32, inst: u32 }
var<private> stack: array<u32, 48>;

fn boxes(o: vec3f, inv: vec3f, lo: vec3f, hi: vec3f, t: f32) -> f32 { let a = (lo - o) * inv; let b = (hi - o) * inv; let n = min(a, b); let f = max(a, b); let s = max(max(n.x, n.y), max(n.z, 0.0)); let e = min(min(f.x, f.y), min(f.z, t)); return select(FAR, s, s <= e * 1.0000004); }

fn descend(root: u32, o: vec3f, d: vec3f, best: ptr<function, Hit>, inst: u32, base: u32, any: bool) {
  let inv = 1.0 / select(d, vec3f(1e-20), abs(d) < vec3f(1e-20)); var sp = base; var at = root; let me = insts[inst];
  if (boxes(o, inv, nodes[at].lo, nodes[at].hi, (*best).t) >= FAR) { return; }
  loop {
    let q = nodes[at];
    if (q.n > 0u) {
      for (var i = q.a; i < q.a + q.n; i++) {
        if (me.kind == 0u) {
          let k = me.at + i * 3u; var p = tris[k].xyz; var a = tris[k + 1u].xyz; var b = tris[k + 2u].xyz;
          if ((me.flags & 4u) != 0u) { let m = me.motion + i * 9u; let v0 = vec3f(bitcast<f32>(attrs[m]), bitcast<f32>(attrs[m + 1u]), bitcast<f32>(attrs[m + 2u])); let v1 = vec3f(bitcast<f32>(attrs[m + 3u]), bitcast<f32>(attrs[m + 4u]), bitcast<f32>(attrs[m + 5u])); let v2 = vec3f(bitcast<f32>(attrs[m + 6u]), bitcast<f32>(attrs[m + 7u]), bitcast<f32>(attrs[m + 8u])); p += v0 * u.time; a += (v1 - v0) * u.time; b += (v2 - v0) * u.time; }
          let h = cross(d, b); let det = dot(a, h); if (abs(det) < 1e-30) { continue; } let f = 1.0 / det; let s = o - p; let x = f * dot(s, h); if (x < 0.0 || x > 1.0) { continue; } let r = cross(s, a); let y = f * dot(d, r); if (y < 0.0 || x + y > 1.0) { continue; } let t = f * dot(b, r);
          if (t > 0.0 && t < (*best).t) { *best = Hit(t, x, y, i, inst); if (any) { return; } }
        } else {
          let k = me.at + i * 2u; let c = tris[k]; let e = o - (c.xyz + tris[k + 1u].xyz * u.time); let a = dot(d, d); let b = dot(e, d); let w = e - d * (b / a); let disc = c.w * c.w - dot(w, w); if (disc < 0.0) { continue; } let r = sqrt(disc / a); let m = -b / a; var t = m - r; if (t <= 1e-6) { t = m + r; }
          if (t > 1e-6 && t < (*best).t) { *best = Hit(t, 0.0, 0.0, i, inst); if (any) { return; } }
        }
      }
      if (sp == base) { return; } sp -= 1u; at = stack[sp]; continue;
    }
    let l = boxes(o, inv, nodes[q.a].lo, nodes[q.a].hi, (*best).t); let r = boxes(o, inv, nodes[q.a + 1u].lo, nodes[q.a + 1u].hi, (*best).t);
    if (l >= FAR && r >= FAR) { if (sp == base) { return; } sp -= 1u; at = stack[sp]; continue; }
    if (l <= r) { at = q.a; if (r < FAR && sp < 47u) { stack[sp] = q.a + 1u; sp += 1u; } } else { at = q.a + 1u; if (l < FAR && sp < 47u) { stack[sp] = q.a; sp += 1u; } }
  }
}

/// skip: instances with any of these flags are not there. any: stop at the first thing that is solid.
fn trace(o: vec3f, d: vec3f, far: f32, skip: u32, any: bool) -> Hit {
  var best = Hit(far, 0.0, 0.0, 0u, 0xffffffffu); if (u.insts == 0u) { return best; }
  let inv = 1.0 / select(d, vec3f(1e-20), abs(d) < vec3f(1e-20)); var sp = 0u; var at = 0u;
  if (boxes(o, inv, nodes[0].lo, nodes[0].hi, far) >= FAR) { return best; }
  loop {
    let q = nodes[at];
    if (q.n > 0u) {
      for (var i = q.a; i < q.a + q.n; i++) {
        let f = insts[i].flags; if ((f & skip) != 0u) { continue; }
        let m = insts[i].toLocal; let lo = vec4f(o, 1.0) * m; let ld = vec4f(d, 0.0) * m;
        let was = best.t; descend(insts[i].root, lo, ld, &best, i, sp, any && (f & 1u) != 0u); if (any && (f & 1u) != 0u && best.t < was) { return best; }
      }
      if (sp == 0u) { break; } sp -= 1u; at = stack[sp]; continue;
    }
    let l = boxes(o, inv, nodes[q.a].lo, nodes[q.a].hi, best.t); let r = boxes(o, inv, nodes[q.a + 1u].lo, nodes[q.a + 1u].hi, best.t);
    if (l >= FAR && r >= FAR) { if (sp == 0u) { break; } sp -= 1u; at = stack[sp]; continue; }
    if (l <= r) { at = q.a; if (r < FAR) { stack[sp] = q.a + 1u; sp += 1u; } } else { at = q.a + 1u; if (l < FAR) { stack[sp] = q.a; sp += 1u; } }
  }
  return best;
}

// ---------------------------------------------------------------- what is there
struct Mat { base: vec3f, rough: f32, metal: f32, ior: f32, glass: f32, coat: f32, glow: vec3f, coatRough: f32, absorb: vec3f, scatter: f32, thin: f32, rank: f32, milk: vec3f, sheen: f32 }
struct Spot { p: vec3f, ng: vec3f, n: vec3f, uv: vec2f, m: Mat, id: u32, inside: bool, alpha: f32, light: f32 }
// Materials: 8 rows of 4. base+rough; metal ior glass coat; glow+coat rough; absorb+scatter; maps(colour, rough+metal, normal, glow); uv scale+shift; milk+sheen; thin, rank, normal strength, alpha cut
fn lin(c: vec3f) -> vec3f { return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045)); }
fn mapAt(i: f32, uv: vec2f) -> vec4f { return textureSampleLevel(tMaps, sLin, uv, i32(i), 0.0); }

fn matAt(id: u32, uv0: vec2f) -> Mat {
  let k = u.atMats + id * 32u; let a = d4(k); let b = d4(k + 4u); let c = d4(k + 8u); let e = d4(k + 12u); let t = d4(k + 16u); let w = d4(k + 20u); let g = d4(k + 24u); let h = d4(k + 28u); let uv = uv0 * w.xy + w.zw;
  var m = Mat(a.xyz, a.w, b.x, b.y, b.z, b.w, c.xyz, c.w, e.xyz, e.w, h.x, h.y, g.xyz, g.w);
  if (t.x >= 0.0) { m.base *= lin(mapAt(t.x, uv).rgb); } if (t.y >= 0.0) { let r = mapAt(t.y, uv); m.rough *= r.g; m.metal *= r.b; } if (t.w >= 0.0) { m.glow *= lin(mapAt(t.w, uv).rgb); }
  return m;
}

/// How wet a floor is here, 0 to 1, from the map a simulation keeps of where its water has been.
fn wetAt(p: vec3f) -> f32 {
  let k = u32(u.wide.y); if (k == 0u) { return 0.0; } let a = d4(k); let b = d4(k + 4u); if (abs(p.y - b.z) > b.w) { return 0.0; }
  let g = (p.xz - a.xy) * a.zw - 0.5; if (g.x < 0.0 || g.y < 0.0 || g.x >= b.x - 1.0 || g.y >= b.y - 1.0) { return 0.0; } let i = vec2u(g); let f = fract(g); let n = u32(b.x); let at = k + 8u + i.y * n + i.x;
  return mix(mix(data[at], data[at + 1u], f.x), mix(data[at + n], data[at + n + 1u], f.x), f.y);
}

fn spotAt(o: vec3f, d: vec3f, h: Hit) -> Spot {
  let q = insts[h.inst]; var s: Spot; s.p = o + d * h.t; s.alpha = 1.0; s.light = 0.0;
  if (q.kind == 1u) {
    let k = q.at + h.prim * 2u; let c = tris[k]; let v = tris[k + 1u]; let lp = vec4f(s.p, 1.0) * q.toLocal; let n = normalize(lp - (c.xyz + v.xyz * u.time)); s.ng = normalize((vec4f(n, 0.0) * q.toWorld)); s.n = s.ng; s.id = q.mat + u32(v.w); s.m = matAt(s.id, vec2f(0.0)); s.m.base *= 1.0 - fract(v.w);
  } else {
    let k = q.at + h.prim * 3u; var a = tris[k + 1u].xyz; var b = tris[k + 2u].xyz; let j = q.attr + h.prim * 6u; let w = vec3f(1.0 - h.u - h.v, h.u, h.v);
    if ((q.flags & 4u) != 0u) { let m = q.motion + h.prim * 9u; let v0 = vec3f(bitcast<f32>(attrs[m]), bitcast<f32>(attrs[m + 1u]), bitcast<f32>(attrs[m + 2u])); let v1 = vec3f(bitcast<f32>(attrs[m + 3u]), bitcast<f32>(attrs[m + 4u]), bitcast<f32>(attrs[m + 5u])); let v2 = vec3f(bitcast<f32>(attrs[m + 6u]), bitcast<f32>(attrs[m + 7u]), bitcast<f32>(attrs[m + 8u])); a += (v1 - v0) * u.time; b += (v2 - v0) * u.time; }
    let ln = oct(attrs[j]) * w.x + oct(attrs[j + 1u]) * w.y + oct(attrs[j + 2u]) * w.z; let t0 = unpack2x16float(attrs[j + 3u]); let t1 = unpack2x16float(attrs[j + 4u]); let t2 = unpack2x16float(attrs[j + 5u]); s.uv = t0 * w.x + t1 * w.y + t2 * w.z;
    // Normals turn with the inverse transpose.
    let nm = q.toLocal; let up = cross(a, b); s.ng = normalize(vec3f(dot(up, vec3f(nm[0].x, nm[1].x, nm[2].x)), dot(up, vec3f(nm[0].y, nm[1].y, nm[2].y)), dot(up, vec3f(nm[0].z, nm[1].z, nm[2].z))));
    s.n = normalize(vec3f(dot(ln, vec3f(nm[0].x, nm[1].x, nm[2].x)), dot(ln, vec3f(nm[0].y, nm[1].y, nm[2].y)), dot(ln, vec3f(nm[0].z, nm[1].z, nm[2].z)))); if (dot(s.n, s.ng) < 0.0) { s.ng = -s.ng; }
    s.id = q.mat; s.m = matAt(s.id, s.uv); s.m.base *= q.tint.xyz; let paint = bitcast<u32>(q.tint.w); if (paint > 0u) { let c = unpack4x8unorm(attrs[paint - 1u + h.prim * 3u]).xyz; let c1 = unpack4x8unorm(attrs[paint + h.prim * 3u]).xyz; let c2 = unpack4x8unorm(attrs[paint + 1u + h.prim * 3u]).xyz; s.m.base *= c * c * w.x + c1 * c1 * w.y + c2 * c2 * w.z; } let r = u.atMats + s.id * 32u; let nmap = data[r + 18u]; let uvs = d4(r + 20u);
    if (nmap >= 0.0) { let du = (t1 - t0) * uvs.xy; let dv = (t2 - t0) * uvs.xy; let det = du.x * dv.y - du.y * dv.x; if (abs(det) > 1e-12) { let tw = normalize(vec4f(a * dv.y - b * du.y, 0.0) * q.toWorld) * sign(det); let e = mapAt(nmap, s.uv * uvs.xy + uvs.zw).xyz * 2.0 - 1.0; let k2 = data[r + 30u]; let tt = normalize(tw - s.n * dot(tw, s.n)); let bt = cross(s.n, tt) * select(-1.0, 1.0, det > 0.0); s.n = normalize(tt * e.x * k2 + bt * e.y * k2 + s.n * e.z); } }
    let cutAt = data[r + 31u]; if (cutAt >= 0.0) { let c = data[r + 16u]; s.alpha = select(1.0, 0.0, c >= 0.0 && mapAt(c, s.uv * uvs.xy + uvs.zw).a < cutAt); }
  }
  // Wet ground: light that would leave is thrown back into it by the water, so it is darker and deeper in
  // colour; while water still stands on it, it shines.
  if (u.wide.y > 0.0 && s.ng.y > 0.5 && s.m.glass == 0.0 && s.m.metal < 0.5) { let w = wetAt(s.p); if (w > 0.0) { let x = smoothstep(0.05, 0.6, w); s.m.base = mix(s.m.base, pow(s.m.base, vec3f(1.35)) * 0.78, x); let film = smoothstep(0.35, 0.95, w); s.m.coat = max(s.m.coat, film); s.m.coatRough = mix(0.3, 0.05, film); s.m.rough = mix(s.m.rough, s.m.rough * 0.8, x); } }
  s.inside = dot(d, s.ng) > 0.0; if (s.inside) { s.ng = -s.ng; s.n = -s.n; }
  // A smooth normal may lean away from the eye at the rim: bring it back to the edge.
  let c = dot(s.n, -d); if (c < 0.01) { s.n = normalize(s.n - d * (0.01 - c)); }
  s.m.rough = clamp(s.m.rough, 0.0, 1.0); return s;
}

// ---------------------------------------------------------------- how surfaces scatter
fn fresnel(c: f32, eta: f32) -> f32 { let s = eta * eta * (1.0 - c * c); if (s >= 1.0) { return 1.0; } let t = sqrt(1.0 - s); let a = (eta * c - t) / (eta * c + t); let b = (c - eta * t) / (c + eta * t); return 0.5 * (a * a + b * b); }
// Mirrors hardly there at the front (below 2%) do not appear at the rim either.
fn schlick(f0: vec3f, c: f32) -> vec3f { let x = clamp(1.0 - c, 0.0, 1.0); let y = x * x; return f0 + (clamp(50.0 * f0, vec3f(0.0), vec3f(1.0)) - f0) * y * y * x; }
fn ggxD(c: f32, a: f32) -> f32 { let k = c * c * (a * a - 1.0) + 1.0; return a * a / (PI * k * k); }
fn ggxL(c: f32, a: f32) -> f32 { return 0.5 * (sqrt(1.0 + a * a * max(0.0, 1.0 / (c * c) - 1.0)) - 1.0); }
fn vndf(v: vec3f, a: f32, r: vec2f) -> vec3f { let w = normalize(vec3f(a * v.xy, v.z)); let phi = 2.0 * PI * r.x; let z = (1.0 - r.y) * (1.0 + w.z) - w.z; let s = sqrt(clamp(1.0 - z * z, 0.0, 1.0)); let h = vec3f(s * cos(phi), s * sin(phi), z) + w; return normalize(vec3f(a * h.xy, max(0.0, h.z))); }

/// What a rough mirror loses because light that bounces twice between its bumps is not counted: give it back (Turquin 2019).
fn kept(rough: f32, c: f32) -> f32 { let x = clamp(c, 0.0, 1.0) * 15.0; let y = rough * 15.0; let i = min(u32(x), 14u); let j = min(u32(y), 14u); let k = u32(u.wide.x) + j * 16u + i; let f = vec2f(x - f32(i), y - f32(j)); return mix(mix(data[k], data[k + 1u], f.x), mix(data[k + 16u], data[k + 17u], f.x), f.y); }
fn regain(f0: vec3f, rough: f32, c: f32) -> vec3f { return 1.0 + f0 * (1.0 / kept(rough, c) - 1.0); }
struct Lobes { f: vec3f, pdf: f32 }
fn alphaOf(r: f32) -> f32 { return max(r * r, 0.0009); }
fn shares(m: Mat, c: f32) -> vec3f { // coat, mirror, diffuse
  let f0 = mix(vec3f(pow((m.ior - 1.0) / (m.ior + 1.0), 2.0)), m.base, m.metal); let s = lum(schlick(f0, c)); let dd = lum(m.base) * (1.0 - m.metal); let k = m.coat * (0.04 + 0.96 * pow(1.0 - c, 5.0)); let r = (1.0 - k) * vec2f(max(s, 0.02), dd * (1.0 - s)); let t = k + r.x + r.y; return vec3f(k, r) / max(t, 1e-6); }
fn evalSurface(m: Mat, wo: vec3f, wi: vec3f) -> Lobes {
  if (wo.z <= 0.0 || wi.z <= 0.0) { return Lobes(vec3f(0.0), 0.0); } let h = normalize(wo + wi); let c = dot(wo, h); let a = alphaOf(m.rough); let f0 = mix(vec3f(pow((m.ior - 1.0) / (m.ior + 1.0), 2.0)), m.base, m.metal); let F = schlick(f0, c); let D = ggxD(h.z, a); let lo = ggxL(wo.z, a); let li = ggxL(wi.z, a); let sh = shares(m, wo.z);
  let spec = regain(f0, m.rough, wo.z) * F * D / ((1.0 + lo + li) * 4.0 * wo.z * wi.z); let ds = vec3f(1.0) - schlick(f0, wo.z); let di = vec3f(1.0) - schlick(f0, wi.z); var f = spec + m.base * (1.0 - m.metal) / PI * ds * di / max(0.05, 1.0 - lum(f0 + (clamp(50.0 * f0, vec3f(0.0), vec3f(1.0)) - f0) / 21.0)); if (m.sheen > 0.0) { f += vec3f(m.sheen) * m.base * pow(1.0 - c, 5.0) / PI; }
  var pdf = sh.y * D / (1.0 + lo) / (4.0 * wo.z) + sh.z * wi.z / PI;
  if (m.coat > 0.0) { let b = alphaOf(m.coatRough); let k = m.coat * (0.04 + 0.96 * pow(1.0 - c, 5.0)); let Dc = ggxD(h.z, b); let l2 = ggxL(wo.z, b); f = f * (1.0 - k) + vec3f(k * Dc / ((1.0 + l2 + ggxL(wi.z, b)) * 4.0 * wo.z * wi.z)); pdf += sh.x * Dc / (1.0 + l2) / (4.0 * wo.z); }
  return Lobes(f, pdf);
}
fn sampleSurface(m: Mat, wo: vec3f) -> vec3f { let sh = shares(m, wo.z); let pick = rnd(); let r = rnd2(); if (pick < sh.x + sh.y) { let a = alphaOf(select(m.rough, m.coatRough, pick < sh.x)); return reflect(-wo, vndf(wo, a, r)); } let q = sqrt(r.x); let p = 2.0 * PI * r.y; return vec3f(q * cos(p), q * sin(p), sqrt(max(0.0, 1.0 - r.x))); }

// ---------------------------------------------------------------- the sky or room around
fn envUv(d: vec3f) -> vec2f { return vec2f(fract(atan2(d.z, d.x) / (2.0 * PI) + 0.5 + u.env.w), acos(clamp(d.y, -1.0, 1.0)) / PI); }
fn envAt(d: vec3f) -> vec3f { if (u.env.x < 1.0) { return vec3f(0.0); } let q = envUv(d) * u.env.xy; let w = i32(u.env.x); let h = i32(u.env.y); let f = q - 0.5; let i = vec2i(floor(f)); let k = f - floor(f); let g = array<vec3f, 4>(textureLoad(tEnv, vec2i((i.x + w) % w, clamp(i.y, 0, h - 1)), 0).rgb, textureLoad(tEnv, vec2i((i.x + 1 + w) % w, clamp(i.y, 0, h - 1)), 0).rgb, textureLoad(tEnv, vec2i((i.x + w) % w, clamp(i.y + 1, 0, h - 1)), 0).rgb, textureLoad(tEnv, vec2i((i.x + 1 + w) % w, clamp(i.y + 1, 0, h - 1)), 0).rgb); return mix(mix(g[0], g[1], k.x), mix(g[2], g[3], k.x), k.y) * u.env.z; }
// The table: h+1 row sums, then h rows of w+1 sums, all rising from 0 to 1.
fn find(at: u32, n: u32, x: f32) -> u32 { var a = 0u; var b = n; while (a + 1u < b) { let m = (a + b) / 2u; if (data[at + m] <= x) { a = m; } else { b = m; } } return a; }
fn envPdf(d: vec3f) -> f32 { let w = u32(u.env.x); let h = u32(u.env.y); let q = envUv(d); let x = min(u32(q.x * f32(w)), w - 1u); let y = min(u32(q.y * f32(h)), h - 1u); let r = u.atEnv + h + 1u + y * (w + 1u); let p = (data[u.atEnv + y + 1u] - data[u.atEnv + y]) * (data[r + x + 1u] - data[r + x]); return p * f32(w * h) / (2.0 * PI * PI * max(sin(q.y * PI), 1e-4)); }
fn envPick(r: vec2f) -> vec3f { let w = u32(u.env.x); let h = u32(u.env.y); let y = find(u.atEnv, h, r.x); let a = data[u.atEnv + y]; let b = data[u.atEnv + y + 1u]; let k = u.atEnv + h + 1u + y * (w + 1u); let x = find(k, w, r.y); let c = data[k + x]; let e = data[k + x + 1u]; let v = (f32(y) + clamp((r.x - a) / max(b - a, 1e-20), 0.0, 1.0)) / f32(h) * PI; let p = ((f32(x) + clamp((r.y - c) / max(e - c, 1e-20), 0.0, 1.0)) / f32(w) - 0.5 - u.env.w) * 2.0 * PI; return vec3f(sin(v) * cos(p), cos(v), sin(v) * sin(p)); }

// ---------------------------------------------------------------- smoke and fire
fn gasTex(g: u32, q: vec3f) -> f32 { let v = select(textureSampleLevel(tSmoke1, sBox, q, 0.0).r, textureSampleLevel(tSmoke0, sBox, q, 0.0).r, g == 0u) * u.gasSize[g].w; return v * v; }
fn fireTex(g: u32, q: vec3f) -> vec2f { if (u.gasB[g].z < 0.5) { return vec2f(0.0); } let v = select(textureSampleLevel(tFire1, sBox, q, 0.0).rg, textureSampleLevel(tFire0, sBox, q, 0.0).rg, g == 0u); let f = v.x * u.gasA[g].w; return vec2f(f * f, v.y * 2600.0 + 293.0 + u.gasB[g].y); }
fn planck(t: f32) -> vec3f { let e = 14388000.0 / (vec3f(610.0, 550.0, 465.0) * max(t, 600.0)); return vec3f(1.0, 1.678, 3.885) * exp(-min(e - 13.104, vec3f(40.0))); }
fn mostTex(g: u32, c: vec3i) -> f32 { return select(textureLoad(tMost1, c, 0).r, textureLoad(tMost0, c, 0).r, g == 0u); }
const SOOT = 0.35;

struct Gas { t: f32, g: u32, albedo: vec3f, shine: vec3f, thru: f32 }
/// Walks through one gas, cell by coarse cell. mode 0: stops where light is turned (t), collecting glow. mode 1: how much light passes (pass).
fn gasWalk(g: u32, o: vec3f, d: vec3f, far: f32, mode: u32) -> Gas {
  var r = Gas(FAR, g, vec3f(1.0), vec3f(0.0), 1.0); let lo = u.gasLo[g].xyz; let size = u.gasSize[g].xyz; let thick = u.gasLo[g].w; let dd = select(d, vec3f(1e-12), abs(d) < vec3f(1e-12)); let a = (lo - o) / dd; let b = (lo + size - o) / dd; let n3 = min(a, b); let f3 = max(a, b); var t = max(max(n3.x, n3.y), max(n3.z, 0.0)); let end = min(min(f3.x, f3.y), min(f3.z, far)); if (t >= end) { return r; }
  let cells = u.gasN3[g].xyz; let count = ceil(cells); let wide = size / cells; t += 1e-5 * length(size); var c = vec3i(clamp(floor((o + d * t - lo) / wide), vec3f(0.0), count - 1.0)); let st = vec3i(sign(dd)); let dt = abs(wide / dd); var nx = (lo + (vec3f(c) + select(vec3f(0.0), vec3f(1.0), dd > vec3f(0.0))) * wide - o) / dd; let last = vec3i(count) - 1;
  for (var i = 0; i < 512; i++) {
    let m = mostTex(g, c) * thick; let e = min(min(nx.x, min(nx.y, nx.z)), end);
    if (m > 0.0) { for (var j = 0; j < 256; j++) {
      t -= log(1.0 - rnd()) / m; if (t >= e) { break; }
      let q = (o + d * t - lo) / size; let s = gasTex(g, q); let f = fireTex(g, q); let k = (s + f.x * SOOT) * thick;
      if (mode == 1u) { r.thru *= 1.0 - k / m; if (r.thru < 0.02) { if (rnd() > 0.2) { r.thru = 0.0; return r; } r.thru *= 5.0; } continue; }
      if (f.x > 0.0) { r.shine += f.x * planck(f.y) * u.gasB[g].x / m; }
      if (rnd() * m < k) { r.t = t; r.albedo = u.gasA[g].xyz * s / max(s + f.x * SOOT, 1e-9); return r; }
    } }
    t = e; if (t >= end) { return r; }
    if (nx.x <= nx.y && nx.x <= nx.z) { c.x += st.x; nx.x += dt.x; } else if (nx.y <= nx.z) { c.y += st.y; nx.y += dt.y; } else { c.z += st.z; nx.z += dt.z; }
    if (any(c < vec3i(0)) || any(c > last)) { return r; }
  }
  return r;
}
fn hg(c: f32, g: f32) -> f32 { return (1.0 - g * g) / (4.0 * PI * pow(1.0 + g * g - 2.0 * g * c, 1.5)); }
fn smokePhase(c: f32) -> f32 { return mix(hg(c, 0.7), hg(c, -0.15), 0.35); }
fn samplePhase(d: vec3f) -> vec3f { let g = select(0.7, -0.15, rnd() < 0.35); let r = rnd2(); let s = (1.0 - g * g) / (1.0 - g + 2.0 * g * r.x); let c = (1.0 + g * g - s * s) / (2.0 * g); let k = sqrt(max(0.0, 1.0 - c * c)); let p = 2.0 * PI * r.y; return frame(d) * vec3f(k * cos(p), k * sin(p), c); }

// ---------------------------------------------------------------- light that gets through to a point
/// straight: also through liquids and glass, without bending (for places inside them).
fn passes(o0: vec3f, d: vec3f, far: f32, straight: bool) -> vec3f {
  var o = o0; var left = far; var T = vec3f(1.0);
  for (var i = 0; i < 24; i++) {
    let h = trace(o, d, left, 0u, true); if (h.inst == 0xffffffffu) { break; } let s = spotAt(o, d, h);
    if (s.alpha > 0.5) {
      if (s.m.glass < 0.5) { return vec3f(0.0); }
      let c = abs(dot(d, s.n)); let F = fresnel(c, 1.0 / s.m.ior);
      if (s.m.thin > 0.5) { T *= s.m.base * (1.0 - 2.0 * F / (1.0 + F)); } else if (straight) { if (s.inside) { T *= exp(-s.m.absorb * h.t); } T *= 1.0 - F; } else { return vec3f(0.0); }
    }
    let e = h.t + 1e-4 * max(1.0, h.t * 0.01); o += d * e; left -= e; if (left <= 0.0) { break; }
  }
  if (max(T.x, max(T.y, T.z)) <= 0.0) { return T; }
  for (var g = 0u; g < u.gasN; g++) { T *= gasWalk(g, o0, d, far, 1u).thru; }
  return T;
}

// Lights: 4 rows. kind(0 sun,1 lamp,2 cone) x x x; colour + size; place or direction to it + cone inner; aim + cone outer. Emitters: 5 rows: corner+rising share, edge, edge, light + area, x
struct Light { d: vec3f, far: f32, L: vec3f, pdf: f32, point: bool }
fn kinds() -> f32 { return f32(u32(u.env.x > 0.0) + u32(u.lights > 0u) + u32(u.emitters > 0u) + u32(u.fires > 0u)); }
fn cone(ax: vec3f, cosm: f32, r: vec2f) -> vec3f { let c = 1.0 - r.x * (1.0 - cosm); let s = sqrt(max(0.0, 1.0 - c * c)); let p = 2.0 * PI * r.y; return frame(ax) * vec3f(s * cos(p), s * sin(p), c); }
fn lampAt(i: u32, p: vec3f, r: vec2f) -> Light {
  let k = u.atLights + i * 16u; let kind = data[k]; let c = d4(k + 4u); let q = d4(k + 8u); let aim = d4(k + 12u); var l: Light; l.point = true;
  if (kind < 0.5) { l.d = cone(q.xyz, c.w, r); l.far = 1e29; let sa = 2.0 * PI * (1.0 - c.w); l.L = c.xyz / sa; l.pdf = 1.0 / sa; l.point = false; return l; }
  let z = 1.0 - 2.0 * r.x; let w = sqrt(max(0.0, 1.0 - z * z)); let at = q.xyz + vec3f(w * cos(6.2831853 * r.y), z, w * sin(6.2831853 * r.y)) * c.w; let e = at - p; let dist = length(e); l.d = e / dist; l.far = dist * 0.9999; l.L = c.xyz / (dist * dist); l.pdf = 1.0;
  if (kind > 1.5) { l.L *= smoothstep(aim.w, q.w, dot(-l.d, aim.xyz)); } return l;
}
fn pickLight(p: vec3f) -> Light {
  var l: Light; let n = kinds(); if (n < 0.5) { l.pdf = 0.0; return l; } var k = min(u32(rnd() * n), u32(n) - 1u); let r = rnd2();
  if (u.env.x > 0.0) { if (k == 0u) { l.d = envPick(r); l.far = 1e29; l.L = envAt(l.d); l.pdf = envPdf(l.d) / n; return l; } k -= 1u; }
  if (u.lights > 0u) { if (k == 0u) { let i = min(u32(rnd() * f32(u.lights)), u.lights - 1u); l = lampAt(i, p, r); l.pdf /= f32(u.lights) * n; return l; } k -= 1u; }
  if (u.emitters > 0u) { if (k == 0u) {
    let x = rnd(); var a = 0u; var b = u.emitters; while (a + 1u < b) { let m = (a + b) / 2u; if (data[u.atEmit + m * 16u + 3u] <= x) { a = m; } else { b = m; } } let e = u.atEmit + a * 16u; let c = d4(e); let e1 = d4(e + 4u); let e2 = d4(e + 8u); let g = d4(e + 12u);
    let s = sqrt(r.x); let at = c.xyz + e1.xyz * (s * (1.0 - r.y)) + e2.xyz * (s * r.y); let v = at - p; let dist = length(v); l.d = v / dist; l.far = dist * 0.9999; let nn = normalize(cross(e1.xyz, e2.xyz)); let co = dot(-l.d, nn); if (co <= 1e-4 && e2.w < 0.5) { l.pdf = 0.0; return l; } l.L = g.xyz; l.pdf = e1.w / g.w * dist * dist / max(abs(co), 1e-4) / n; return l; } }
  // Fire: a cell picked by how much it shines, then a place in it.
  let x = rnd(); var a = 0u; var b = u.fires; while (a + 1u < b) { let m = (a + b) / 2u; if (data[u.atFire + m * 8u + 3u] <= x) { a = m; } else { b = m; } } let c = d4(u.atFire + a * 8u); let w = d4(u.atFire + a * 8u + 4u); let g = u32(w.w); let next = select(1.0, data[u.atFire + a * 8u + 11u], a + 1u < u.fires); let at = c.xyz + w.xyz * vec3f(r, rnd()); let v = at - p; let dist = max(length(v), length(w.xyz) * 0.25); l.d = v / max(length(v), 1e-6); l.far = length(v); let f = fireTex(g, (at - u.gasLo[g].xyz) / u.gasSize[g].xyz); l.L = f.x * planck(f.y) * u.gasB[g].x * w.x * w.y * w.z / max(next - c.w, 1e-9) / (dist * dist) * n; l.pdf = 1.0; l.point = true; return l;
}

// ---------------------------------------------------------------- photons: light bent onto things by water and glass
fn key(c: vec3i) -> u32 { return (mixu(u32(c.x)) ^ mixu(u32(c.y) * 0x9e3779b1u + 7u) ^ mixu(u32(c.z) * 0x85ebca77u + 13u)) % HASH; }
fn gather(p: vec3f, n: vec3f) -> vec3f {
  var sum = vec3f(0.0); let r2 = u.radius * u.radius; let base = vec3i(floor((p - u.radius) / u.cell)); let top = vec3i(floor((p + u.radius) / u.cell));
  for (var z = base.z; z <= top.z; z++) { for (var y = base.y; y <= top.y; y++) { for (var x = base.x; x <= top.x; x++) {
    let c = vec3i(x, y, z); var i = atomicLoad(&heads[key(c)]); for (var k = 0; k < 4096 && i != 0u; k++) { let a = photons[(i - 1u) * 2u]; let b = photons[(i - 1u) * 2u + 1u]; let e = a.xyz - p; let q = dot(e, e); if (q < r2 && all(vec3i(floor(a.xyz / u.cell)) == c)) { let m = oct(bitcast<u32>(b.w)); if (dot(m, n) > 0.6 && abs(dot(e, n)) < 0.35 * u.radius) { sum += b.xyz * (1.0 - q / r2) * 2.0; } } i = bitcast<u32>(a.w); }
  } } }
  return sum / (PI * r2);
}

// ---------------------------------------------------------------- media one inside the other: the one with the highest rank fills the place
struct Media { id: array<u32, 5>, n: u32 }
fn rank(id: u32) -> f32 { return data[u.atMats + id * 32u + 29u]; }
fn inner(m: ptr<function, Media>, without: u32) -> i32 { var best = -1; var r = -1.0; for (var i = 0u; i < (*m).n; i++) { let k = (*m).id[i]; if (k != without && rank(k) > r) { r = rank(k); best = i32(k); } } return best; }
fn enter(m: ptr<function, Media>, id: u32) { if ((*m).n < 5u) { (*m).id[(*m).n] = id; (*m).n += 1u; } }
fn leave(m: ptr<function, Media>, id: u32) { for (var i = 0u; i < (*m).n; i++) { if ((*m).id[i] == id) { (*m).n -= 1u; (*m).id[i] = (*m).id[(*m).n]; return; } } }
fn iorOf(k: i32) -> f32 { return select(1.0, data[u.atMats + u32(max(k, 0)) * 32u + 5u], k >= 0); }

struct Bend { d: vec3f, w: vec3f, delta: bool, pdf: f32 }
/// Glass and water. Changes the media when light goes through.
fn throughGlass(s: Spot, d: vec3f, m: ptr<function, Media>) -> Bend {
  var b: Bend; b.w = vec3f(1.0); b.delta = true; b.pdf = -1.0;
  if (s.m.thin > 0.5) { let c = abs(dot(d, s.n)); let f = fresnel(c, 1.0 / s.m.ior); let r = 2.0 * f / (1.0 + f); if (rnd() < r) { b.d = reflect(d, s.n); if (dot(b.d, s.ng) < 0.0) { b.d = reflect(d, s.ng); } } else { b.d = d; b.w = s.m.base; } return b; }
  let other = inner(m, s.id); if (other >= 0 && rank(u32(other)) > s.m.rank) { b.d = d; if (s.inside) { leave(m, s.id); } else { enter(m, s.id); } return b; }
  let out = iorOf(other); let eta = select(out / s.m.ior, s.m.ior / out, s.inside); var h = s.n; let a = s.m.rough * s.m.rough; let fr = frame(s.n);
  if (a > 0.0004) { let wo = -d * fr; h = fr * vndf(vec3f(wo.xy, max(wo.z, 0.001)), a, rnd2()); }
  let c = clamp(dot(-d, h), 0.0, 1.0); let F = fresnel(c, eta);
  if (rnd() < F) { b.d = reflect(d, h); if (dot(b.d, s.ng) <= 0.0) { b.d = reflect(d, s.ng); } }
  else { let k = 1.0 - eta * eta * (1.0 - c * c); b.d = normalize(eta * d + (eta * c - sqrt(max(k, 0.0))) * h); if (dot(b.d, s.ng) >= 0.0) { b.d = normalize(b.d - s.ng * (dot(b.d, s.ng) + 1e-3)); } b.w = select(vec3f(1.0), s.m.base, !s.inside); if (s.inside) { leave(m, s.id); } else { enter(m, s.id); } }
  if (a > 0.0004) { let wi = b.d * fr; b.w *= 1.0 / (1.0 + ggxL(max(abs(wi.z), 1e-3), a)); }
  return b;
}
fn off(p: vec3f, n: vec3f) -> vec3f { return p + n * (2e-5 * max(1.0, max(abs(p.x), max(abs(p.y), abs(p.z)))) + 1e-6); }

// ---------------------------------------------------------------- one path from the eye
@compute @workgroup_size(8, 8) fn eye(@builtin(global_invocation_id) id: vec3u) {
  if (any(id.xy >= u.size)) { return; } let px = id.y * u.size.x + id.x; seedP = mixu(px * 0x2545f491u + u.seed * 0x9e3779b9u); idxP = u.sample; dimP = 0u;
  // Spread over the neighbours like a good film scan: a soft, slightly sharpening-free filter 1.5 pixels wide.
  let j = rnd2(); let g = vec2f(id.xy) + 0.5 + 0.95 * vec2f(sign(j.x - 0.5) * (1.0 - sqrt(1.0 - abs(2.0 * j.x - 1.0))), sign(j.y - 0.5) * (1.0 - sqrt(1.0 - abs(2.0 * j.y - 1.0)))); let q = g / vec2f(u.size) * 2.0 - 1.0;
  var o = u.eye.xyz; var d = u.ahead.xyz + u.right.xyz * q.x - u.up.xyz * q.y; var T = vec3f(1.0);
  if (u.lens.x > 0.0) {
    var a = vec2f(0.0); var ok = false; let cat = q * u.lens.z;
    for (var i = 0; i < 6 && !ok; i++) { let r = rnd2(); let w = sqrt(r.x); let p = 2.0 * PI * r.y; a = w * vec2f(cos(p), sin(p)); ok = length(a + cat) <= 1.0; if (u.blades > 2.5) { let s = PI / u.blades; let e = (p + 100.0 * s) % (2.0 * s) - s; ok = ok && w * cos(e) <= cos(s) * 1.12; } }
    a.x /= u.lens.w; let f = o + d * u.lens.y; o += (normalize(u.right.xyz) * a.x + normalize(u.up.xyz) * a.y) * u.lens.x; d = f - o;
  }
  d = normalize(d); var L = vec3f(0.0); var media: Media; var pdf = -1.0; var rough = false; var fireSeen = false; var guide = false; var albedo = vec3f(1.0); var normal = vec3f(0.0); var depth = 0.0; var bounce = 0u; var solidBehind = true; var cover = 0.0;
  let nk = max(kinds(), 1.0);
  for (var seg = 0u; seg < 160u; seg++) {
    let h = trace(o, d, FAR, select(0u, 2u, seg == 0u), false); var end = h.t; let hit = h.inst != 0xffffffffu; let cap = select(u.clampAt, 1e9, !rough); let now = inner(&media, 0xffffffffu);
    // Inside a liquid: it takes light away by colour, and cloudy ones turn it aside.
    if (now >= 0) {
      let m = matAt(u32(now), vec2f(0.0)); if (m.scatter > 0.0) { let t = -log(1.0 - rnd()) / m.scatter; if (t < end) {
        T *= exp(-m.absorb * t) * m.milk; o += d * t; let l = pickLight(o); if (l.pdf > 0.0) { let v = passes(o, l.d, l.far, true); L += min(T * l.L * v / (4.0 * PI * l.pdf), vec3f(cap)); } let r = rnd2(); let z = 1.0 - 2.0 * r.x; let w = sqrt(max(0.0, 1.0 - z * z)); d = vec3f(w * cos(6.2831853 * r.y), z, w * sin(6.2831853 * r.y)); pdf = 1.0 / (4.0 * PI); rough = true; bounce += 1u; if (!guide) { guide = true; albedo = m.milk; }
        if (bounce > u.bounces * 4u) { break; } if (bounce > 6u) { let p = min(max(T.x, max(T.y, T.z)), 0.97); if (rnd() > p) { break; } T /= p; } continue; } }
      T *= exp(-m.absorb * min(end, 1e4));
    }
    // Smoke and fire on the way: the nearest event of all of them.
    if (u.gasN > 0u) {
      var e = Gas(FAR, 0u, vec3f(1.0), vec3f(0.0), 1.0); for (var g = 0u; g < u.gasN; g++) { let k = gasWalk(g, o, d, min(end, e.t), 0u); if (!fireSeen) { L += min(T * k.shine, vec3f(cap)); } if (k.t < e.t) { e = k; } }
      if (e.t < end) {
        o += d * e.t; T *= e.albedo; bounce += 1u; let l = pickLight(o); if (l.pdf > 0.0 && bounce <= u.bounces * 2u) { let f = smokePhase(dot(d, l.d)); let w = select(power(l.pdf, f), 1.0, l.point); let v = passes(o, l.d, l.far, false); L += min(T * l.L * v * f * w / l.pdf, vec3f(cap)); }
        let nd = samplePhase(d); pdf = smokePhase(dot(d, nd)); d = nd; rough = true; fireSeen = u.fires > 0u; cover = 1.0; if (!guide) { guide = true; albedo = vec3f(1.0); depth = e.t; }
        let p = clamp(max(T.x, max(T.y, T.z)), 0.02, 0.99); if (bounce > u.bounces * 6u || rnd() > p) { break; } T /= p; continue;
      }
    }
    if (!hit) {
      if (u.back.w > 0.5 && !rough && seg < 12u) { L += T * u.back.xyz; } else if (u.env.x > 0.0) { let w = select(power(pdf, envPdf(d) / nk), 1.0, pdf < 0.0); L += min(T * envAt(d) * w, vec3f(cap)); }
      for (var i = 0u; i < u.lights; i++) { let k = u.atLights + i * 16u; let cs = data[k + 7u]; if (data[k] < 0.5 && cs < 0.9999999 && dot(d, vec3f(data[k + 8u], data[k + 9u], data[k + 10u])) > cs) { let sa = 2.0 * PI * (1.0 - cs); if (pdf < 0.0) { if (!(rough && u.photons > 0u)) { L += min(T * vec3f(data[k + 4u], data[k + 5u], data[k + 6u]) / sa, vec3f(select(cap, 400.0, !rough))); } } else { let q2 = 1.0 / (sa * nk * f32(u.lights)); L += min(T * vec3f(data[k + 4u], data[k + 5u], data[k + 6u]) / sa * power(pdf, q2), vec3f(cap)); } } }
      if (!guide) { guide = true; albedo = vec3f(1.0); depth = 1e6; } break;
    }
    let s = spotAt(o, d, h); if (seg == 0u) { normal = s.n; depth = h.t; }
    if (s.alpha < 0.5) { o = s.p + d * 1e-4; continue; }
    if (any(s.m.glow > vec3f(0.0)) && (!s.inside || s.m.thin > 1.5)) { var w = 1.0; let e = insts[h.inst].light; if (pdf > 0.0 && e != 0u) { let k = u.atEmit + (e - 1u + h.prim) * 16u; let area = data[k + 15u]; let pl = data[k + 7u] / area * h.t * h.t / max(abs(dot(d, s.ng)), 1e-4) / nk; w = power(pdf, pl); } L += min(T * s.m.glow * w, vec3f(cap)); }
    if (s.m.glass > 0.5) {
      let b = throughGlass(s, d, &media); T *= b.w; let side = dot(b.d, s.ng); o = off(s.p, select(-s.ng, s.ng, side > 0.0)); d = b.d; pdf = -1.0; if (s.m.thin < 0.5) { bounce += u32(bounce < 2u || (seg & 3u) == 0u); }
      let p = clamp(max(T.x, max(T.y, T.z)), 0.0, 1.0); if (seg > 24u) { if (rnd() > p * 0.96) { break; } T /= p * 0.96; } continue;
    }
    bounce += 1u; let fr = frame(s.n); let wo = -d * fr; if (!guide) { guide = true; albedo = mix(s.m.base, vec3f(1.0), 0.0) * (1.0 - s.m.metal * 0.0); if (length(normal) < 0.5) { normal = s.n; } }
    let p0 = off(s.p, s.ng);
    if (u.photons > 0u && s.m.rough > 0.2 && bounce <= 2u) { L += min(T * s.m.base * (1.0 - s.m.metal) / PI * gather(s.p, s.ng), vec3f(max(cap, 200.0))); }
    let l = pickLight(p0); if (l.pdf > 0.0) { let wi = l.d * fr; if (wi.z > 0.0 && dot(l.d, s.ng) > 0.0) { let e = evalSurface(s.m, wo, wi); if (e.pdf > 0.0) { let v = passes(p0, l.d, l.far, u.photons == 0u && now >= 0); let w = select(power(l.pdf, e.pdf), 1.0, l.point); L += min(T * e.f * wi.z * l.L * v * w / l.pdf, vec3f(cap)); } } }
    if (bounce >= u.bounces) { break; }
    let wi = sampleSurface(s.m, wo); let e = evalSurface(s.m, wo, wi); let nd = fr * wi; if (e.pdf <= 0.0 || dot(nd, s.ng) <= 0.0) { break; } T *= e.f * wi.z / e.pdf; o = p0; d = nd; pdf = e.pdf; if (s.m.rough > 0.08 || s.m.metal < 0.5) { rough = true; fireSeen = u.fires > 0u && s.m.rough > 0.15; }
    if (bounce > 3u) { let p = min(max(T.x, max(T.y, T.z)), 0.95); if (rnd() > p) { break; } T /= p; }
  }
  if (any(L != L)) { L = vec3f(0.0); } let v = lum(L);
  film[px * 3u] += vec4f(L, 1.0); film[px * 3u + 1u] += vec4f(albedo, v * v); film[px * 3u + 2u] += vec4f(normal, min(depth, 1e6));
}

// ---------------------------------------------------------------- photons from sun and lamps, kept where they land after being bent
@compute @workgroup_size(256) fn wipe(@builtin(global_invocation_id) id: vec3u) { if (id.x < HASH) { atomicStore(&heads[id.x], 0u); } }
@compute @workgroup_size(256) fn shoot(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= u.photons || u.lights == 0u) { return; } seedP = mixu(u.seed * 77u + 0x51ed27u); idxP = u.sample * u.photons + id.x; dimP = 1000u; photons[id.x * 2u] = vec4f(1e30, 0.0, 0.0, 0.0);
  let li = min(u32(rnd() * f32(u.lights)), u.lights - 1u); let k = u.atLights + li * 16u; let kind = data[k]; let col = d4(k + 4u); let q = d4(k + 8u); let c = u.casterC; let r = rnd2(); let rr = sqrt(r.x); let ph = 2.0 * PI * r.y; var o: vec3f; var d: vec3f; var F: vec3f; let n = f32(u.photons) / f32(u.lights);
  if (kind < 0.5) { d = -cone(q.xyz, min(col.w, 0.99999999), rnd2()); let f = frame(-q.xyz); o = c.xyz + f * vec3f(rr * cos(ph) * c.w, rr * sin(ph) * c.w, -c.w * 1.5); o += (-q.xyz - d) * -c.w * 1.5 * 0.0; F = col.xyz * PI * c.w * c.w / n; }
  else { let e = c.xyz - q.xyz; let dist = length(e); let s = min(c.w / max(dist, 1e-6), 1.0); let cm = select(sqrt(1.0 - s * s), -1.0, dist <= c.w); d = cone(normalize(e), cm, r); o = q.xyz; F = col.xyz * 2.0 * PI * (1.0 - cm) / n; if (kind > 1.5) { let aim = d4(k + 12u); F *= smoothstep(aim.w, q.w, dot(d, aim.xyz)); } }
  var media: Media; var bent = false; let top = max(F.x, max(F.y, F.z));
  for (var i = 0; i < 24; i++) {
    let h = trace(o, d, FAR, 0u, false); if (h.inst == 0xffffffffu) { return; } let now = inner(&media, 0xffffffffu); if (now >= 0) { F *= exp(-matAt(u32(now), vec2f(0.0)).absorb * h.t); if (matAt(u32(now), vec2f(0.0)).scatter * h.t > 3.0 * rnd()) { return; } }
    let s = spotAt(o, d, h); if (s.alpha < 0.5) { o = s.p + d * 1e-4; continue; }
    if (s.m.glass > 0.5) { let b = throughGlass(s, d, &media); if (s.m.thin < 0.5 || dot(b.d, d) < 0.999) { bent = true; } F *= b.w; o = off(s.p, select(-s.ng, s.ng, dot(b.d, s.ng) > 0.0)); d = b.d; if (max(F.x, max(F.y, F.z)) < top * 1e-3) { return; } continue; }
    if (!bent) { return; }
    let at = key(vec3i(floor(s.p / u.cell))); let old = atomicExchange(&heads[at], id.x + 1u); photons[id.x * 2u] = vec4f(s.p, bitcast<f32>(old)); photons[id.x * 2u + 1u] = vec4f(F, bitcast<f32>(unoct(s.ng))); return;
  }
}
`;
