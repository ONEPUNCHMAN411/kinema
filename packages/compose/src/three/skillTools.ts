/**
 * Tools the video-teardown skills need (docs/SKILLS-VIDEO-TOOLING.md), beyond the finishing stage:
 *
 * - `ringMaskCss(...)`: a CSS mask for any DOM layer: a ring (or its inverse, the hole) with soft
 *   edges, centred on a point; animate `inner`/`outer` for the inverted ring portal.
 * - `ringMatte(...)`: the same matte as a DataTexture (alpha) for three.js materials.
 * - `lightLeak(...)`: a full-frame additive light-leak layer for a 3D scene (a camera-facing quad
 *   with a seeded, drifting warm gradient), for the light-leak join.
 * - `shatter(...)`: a plane carrying a frame (texture) broken into Voronoi shards that fly from one
 *   origin with spin and gravity, for the glass-shatter transition.
 * - `goboTexture(...)` / `applyGobo(...)`: a light cookie (window frame, blinds, leaves) projected by a
 *   spot light (three's SpotLight.map), for strip-softbox and gobo lighting.
 * - `parseIes(...)` / `iesTexture(...)` / `applyIes(...)`: an IES (LM-63) photometric profile turned
 *   into a radial cookie for a spot light, for practical fixtures (rotationally symmetric profiles).
 */

import * as THREE from 'three';
import { createRandom } from '../math/random.ts';

// ---------------------------------------------------------------------------------- ring mattes

export interface RingOptions {
  /** Centre in 0-1 frame units. */
  cx: number;
  cy: number;
  /** Inner and outer radius in 0-1 of the frame's shorter side. */
  inner: number;
  outer: number;
  /** Edge softness, same units. */
  feather?: number;
  /** true: show everything except the ring (and its hole shows what is behind: the portal). */
  invert?: boolean;
}

/** Matte alpha (0-1) at a pixel, given the frame size. Shared by the CSS and texture forms. */
export function ringAlpha(x: number, y: number, w: number, h: number, o: RingOptions): number {
  const s = Math.min(w, h);
  const d = Math.hypot(x - o.cx * w, y - o.cy * h) / s;
  const f = Math.max(1e-6, o.feather ?? 0.01);
  const sm = (a: number, b: number, v: number) => {
    const t = Math.min(1, Math.max(0, (v - a) / (b - a)));
    return t * t * (3 - 2 * t);
  };
  const ring = sm(o.inner - f, o.inner, d) * (1 - sm(o.outer, o.outer + f, d));
  return o.invert ? 1 - ring : ring;
}

/** A CSS `mask-image` value for a ring (or inverted ring) on a DOM layer of the given size. */
export function ringMaskCss(w: number, h: number, o: RingOptions): string {
  const s = Math.min(w, h);
  const f = (o.feather ?? 0.01) * s;
  const r1 = o.inner * s, r2 = o.outer * s;
  const on = o.invert ? 'transparent' : 'black';
  const off = o.invert ? 'black' : 'transparent';
  const stops = [`${off} ${Math.max(0, r1 - f)}px`, `${on} ${r1}px`, `${on} ${r2}px`, `${off} ${r2 + f}px`];
  return `radial-gradient(circle at ${o.cx * 100}% ${o.cy * 100}%, ${stops.join(', ')})`;
}

/** The matte as an alpha DataTexture (red channel and alpha both carry it). */
export function ringMatte(w: number, h: number, o: RingOptions): THREE.DataTexture {
  const data = new Uint8Array(w * h * 4);
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const a = Math.round(ringAlpha(x + 0.5, y + 0.5, w, h, o) * 255);
      data.set([a, a, a, a], (y * w + x) * 4);
    }
  const t = new THREE.DataTexture(data, w, h, THREE.RGBAFormat);
  t.needsUpdate = true;
  return t;
}

// ---------------------------------------------------------------------------------- light leak

const LEAK_FRAG = /* glsl */ `
uniform float uTime; uniform float uAmount; uniform float uSeed; uniform vec3 uColor; uniform vec2 uDrift;
varying vec2 vUv;
float h(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7)) + uSeed * 13.7) * 43758.5453); }
float n(vec2 p) { vec2 i = floor(p); vec2 f = fract(p); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(h(i), h(i + vec2(1, 0)), f.x), mix(h(i + vec2(0, 1)), h(i + vec2(1, 1)), f.x), f.y); }
void main() {
  vec2 p = vUv * 2.2 + uDrift * uTime;
  float v = 0.55 * n(p) + 0.3 * n(p * 2.1 + 4.0) + 0.15 * n(p * 4.3 - 2.0);
  // A leak enters from one side: weight towards a seeded edge, with speckle.
  float side = mix(vUv.x, 1.0 - vUv.x, step(0.5, fract(uSeed * 0.37)));
  float glow = smoothstep(0.35, 0.95, v) * smoothstep(0.85, 0.0, side);
  float speck = step(0.985, h(floor(vUv * 380.0) + floor(uTime * 24.0))) * glow;
  gl_FragColor = vec4(uColor * (glow + speck * 0.6) * uAmount, 1.0);
}`;

export interface LeakOptions {
  /** 0-1 strength over time (animate it: 0 → peak on the cut → 0 over 6-12 frames). */
  amount: (t: number) => number;
  /** Colour; warm by default (a red-orange burn). */
  color?: THREE.ColorRepresentation;
  seed?: number;
  /** Drift of the pattern in frame widths per second. */
  drift?: [number, number];
}

/** A camera-facing additive quad; add to the scene and call update(t, camera) each frame. */
export function lightLeak(o: LeakOptions): { mesh: THREE.Mesh; update(t: number, camera: THREE.PerspectiveCamera): void } {
  const mat = new THREE.ShaderMaterial({
    vertexShader: 'varying vec2 vUv; void main() { vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }',
    fragmentShader: LEAK_FRAG,
    uniforms: { uTime: { value: 0 }, uAmount: { value: 0 }, uSeed: { value: o.seed ?? 1 }, uColor: { value: new THREE.Color(o.color ?? 0xff6a2a) }, uDrift: { value: new THREE.Vector2(...(o.drift ?? [0.12, 0.03])) } },
    blending: THREE.AdditiveBlending,
    depthTest: false,
    depthWrite: false,
    transparent: true,
  });
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), mat);
  mesh.frustumCulled = false;
  mesh.renderOrder = 1000;
  mesh.userData.kinemaVfx = { group: 'leak', layer: 'flare' };
  return {
    mesh,
    update(t) {
      mat.uniforms.uTime!.value = t;
      const a = Math.max(0, o.amount(t));
      mat.uniforms.uAmount!.value = a;
      mesh.visible = a > 0.001;
    },
  };
}

// ---------------------------------------------------------------------------------- shatter

/** Voronoi cells of `count` seeded sites, clipped to the rectangle [0,w] x [0,h] (polygons, CCW). */
export function voronoiCells(w: number, h: number, count: number, seed: number | string = 'shatter', bias?: [number, number]): Array<Array<[number, number]>> {
  const r = createRandom(seed);
  const sites: Array<[number, number]> = [];
  for (let i = 0; i < count; i++) {
    // Optional bias: more, smaller shards near the impact point.
    if (bias && r() < 0.5) {
      const a = r() * Math.PI * 2, d = Math.min(w, h) * 0.25 * r() ** 1.5;
      sites.push([Math.min(w, Math.max(0, bias[0] + Math.cos(a) * d)), Math.min(h, Math.max(0, bias[1] + Math.sin(a) * d))]);
    } else sites.push([r() * w, r() * h]);
  }
  const clip = (poly: Array<[number, number]>, px: number, py: number, nx: number, ny: number) => {
    // Keep the side where (p - P) . n <= 0.
    const out: Array<[number, number]> = [];
    for (let i = 0; i < poly.length; i++) {
      const a = poly[i]!, b = poly[(i + 1) % poly.length]!;
      const da = (a[0] - px) * nx + (a[1] - py) * ny;
      const db = (b[0] - px) * nx + (b[1] - py) * ny;
      if (da <= 0) out.push(a);
      if (da * db < 0) {
        const t = da / (da - db);
        out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
      }
    }
    return out;
  };
  return sites.map((s, i) => {
    let poly: Array<[number, number]> = [[0, 0], [w, 0], [w, h], [0, h]];
    for (let j = 0; j < sites.length && poly.length > 0; j++) {
      if (j === i) continue;
      const o = sites[j]!;
      const mx = (s[0] + o[0]) / 2, my = (s[1] + o[1]) / 2;
      poly = clip(poly, mx, my, o[0] - s[0], o[1] - s[1]);
    }
    return poly;
  }).filter((p) => p.length >= 3);
}

export function polygonArea(p: Array<[number, number]>): number {
  let a = 0;
  for (let i = 0; i < p.length; i++) {
    const [x0, y0] = p[i]!, [x1, y1] = p[(i + 1) % p.length]!;
    a += x0 * y1 - x1 * y0;
  }
  return Math.abs(a) / 2;
}

export interface ShatterOptions {
  /** The frame the glass carries (the outgoing shot). */
  map: THREE.Texture;
  width: number;
  height: number;
  shards?: number;
  /** Impact point in plane units from the bottom-left; shards fly from here. */
  origin?: [number, number];
  /** Time of impact (s), outward speed (plane widths per second), spin (rad/s), gravity (widths/s²). */
  start: number;
  speed?: number;
  spin?: number;
  gravity?: number;
  thickness?: number;
  seed?: number | string;
}

/** Shards in a group (plane centred on the origin, facing +z); call update(t). */
export function shatter(o: ShatterOptions): { group: THREE.Group; update(t: number): void; cells: number } {
  const cells = voronoiCells(o.width, o.height, o.shards ?? 48, o.seed ?? 'shatter', o.origin);
  const group = new THREE.Group();
  group.name = 'kinema-shatter';
  const origin = o.origin ?? [o.width / 2, o.height / 2];
  const r = createRandom(`${String(o.seed ?? 'shatter')}-motion`);
  const mat = new THREE.MeshStandardMaterial({ map: o.map, roughness: 0.15, metalness: 0, side: THREE.DoubleSide });
  const pieces: Array<{ mesh: THREE.Mesh; c: THREE.Vector2; dir: THREE.Vector3; axis: THREE.Vector3; jitter: number }> = [];
  for (const poly of cells) {
    const c = poly.reduce((acc, p) => acc.add(new THREE.Vector2(p[0], p[1])), new THREE.Vector2()).multiplyScalar(1 / poly.length);
    const shape = new THREE.Shape(poly.map(([x, y]) => new THREE.Vector2(x - c.x, y - c.y)));
    const g = new THREE.ExtrudeGeometry(shape, { depth: o.thickness ?? o.width * 0.004, bevelEnabled: false });
    // UVs from the plane position, so each shard carries its own piece of the frame.
    const pos = g.getAttribute('position') as THREE.BufferAttribute;
    const uv = new Float32Array(pos.count * 2);
    for (let i = 0; i < pos.count; i++) {
      uv[i * 2] = (pos.getX(i) + c.x) / o.width;
      uv[i * 2 + 1] = (pos.getY(i) + c.y) / o.height;
    }
    g.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
    const mesh = new THREE.Mesh(g, mat);
    mesh.position.set(c.x - o.width / 2, c.y - o.height / 2, 0);
    group.add(mesh);
    const away = new THREE.Vector3(c.x - origin[0], c.y - origin[1], 0);
    const dist = away.length();
    away.normalize();
    // One force: shards near the impact go first and fastest, all mostly outward and towards camera.
    const dir = away.multiplyScalar(1).add(new THREE.Vector3(0, 0, 0.6 + 0.4 * r())).normalize();
    pieces.push({ mesh, c, dir, axis: new THREE.Vector3(r() - 0.5, r() - 0.5, r() - 0.5).normalize(), jitter: dist / Math.hypot(o.width, o.height) });
  }
  return {
    group,
    cells: cells.length,
    update(t) {
      for (const p of pieces) {
        const u = Math.max(0, t - o.start - p.jitter * 0.12);
        const v = (o.speed ?? 0.8) * o.width * (1.2 - p.jitter);
        p.mesh.position.set(p.c.x - o.width / 2 + p.dir.x * v * u, p.c.y - o.height / 2 + p.dir.y * v * u - 0.5 * (o.gravity ?? 0.6) * o.width * u * u, p.dir.z * v * u);
        p.mesh.setRotationFromAxisAngle(p.axis, (o.spin ?? 3) * u * (1.4 - p.jitter));
      }
    },
  };
}

// ---------------------------------------------------------------------------------- gobos

export type GoboPattern = 'window' | 'blinds' | 'leaves' | 'grid';

/** A light cookie: white passes light, black blocks it. 256 px, seeded for the organic patterns. */
export function goboTexture(pattern: GoboPattern, seed = 1, size = 256): THREE.DataTexture {
  const data = new Uint8Array(size * size * 4);
  const r = createRandom(`gobo-${pattern}-${seed}`);
  const blobs = Array.from({ length: 40 }, () => [r(), r(), 0.03 + 0.08 * r()] as const);
  for (let y = 0; y < size; y++)
    for (let x = 0; x < size; x++) {
      const u = x / size, v = y / size;
      let on = 1;
      if (pattern === 'window') on = Math.abs(u - 0.5) < 0.02 || Math.abs(v - 0.5) < 0.02 || u < 0.08 || u > 0.92 || v < 0.08 || v > 0.92 ? 0 : 1;
      else if (pattern === 'blinds') on = (v * 14) % 1 < 0.55 ? 1 : 0;
      else if (pattern === 'grid') on = (u * 6) % 1 < 0.85 && (v * 6) % 1 < 0.85 ? 1 : 0;
      else on = blobs.some(([bx, by, br]) => Math.hypot(u - bx, v - by) < br) ? 0 : 1;
      const a = on * 255;
      data.set([a, a, a, 255], (y * size + x) * 4);
    }
  const t = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
  t.needsUpdate = true;
  return t;
}

/** Project a cookie through a spot light (three's SpotLight.map needs the light to cast shadows). */
export function applyGobo(light: THREE.SpotLight, cookie: THREE.Texture): THREE.SpotLight {
  light.map = cookie;
  light.castShadow = true;
  return light;
}

// ---------------------------------------------------------------------------------- IES

export interface IesProfile {
  /** Vertical angles in degrees (0 = straight down the light's axis). */
  angles: number[];
  /** Candela per vertical angle, averaged over the horizontal angles (a symmetric approximation). */
  candela: number[];
  maxCandela: number;
}

/** Parse an IES LM-63 file (photometric type C). Multiple horizontal planes are averaged. */
export function parseIes(text: string): IesProfile {
  const tilt = text.search(/TILT\s*=/i);
  if (tilt < 0) throw new Error('not an IES file: no TILT line');
  const afterTilt = text.slice(tilt).split(/\r?\n/).slice(1).join(' ');
  const nums = afterTilt.trim().split(/[\s,]+/).map(Number).filter((n) => Number.isFinite(n));
  // lamps, lumens/lamp, multiplier, nV, nH, type, units, w, l, h, ballast, future, watts
  const mult = nums[2]!;
  const nV = nums[3]!, nH = nums[4]!;
  let i = 13;
  const angles = nums.slice(i, i + nV);
  i += nV;
  i += nH; // horizontal angles
  const candela = new Array<number>(nV).fill(0);
  for (let h = 0; h < nH; h++) {
    for (let v = 0; v < nV; v++) candela[v] += (nums[i + h * nV + v] ?? 0) * mult;
  }
  for (let v = 0; v < nV; v++) candela[v] /= Math.max(1, nH);
  return { angles, candela, maxCandela: Math.max(...candela, 1e-9) };
}

/** Candela at a vertical angle (degrees), linear between the measured angles. */
export function iesAt(p: IesProfile, deg: number): number {
  const a = p.angles;
  if (deg <= a[0]!) return p.candela[0]!;
  for (let k = 1; k < a.length; k++) {
    if (deg <= a[k]!) {
      const u = (deg - a[k - 1]!) / (a[k]! - a[k - 1]!);
      return p.candela[k - 1]! + (p.candela[k]! - p.candela[k - 1]!) * u;
    }
  }
  return p.candela[p.candela.length - 1]!;
}

/** A radial cookie for a spot light of half-angle `cone` (radians): brightness by angle from the axis. */
export function iesTexture(p: IesProfile, cone: number, size = 256): THREE.DataTexture {
  const data = new Uint8Array(size * size * 4);
  const tanC = Math.tan(cone);
  for (let y = 0; y < size; y++)
    for (let x = 0; x < size; x++) {
      const dx = ((x + 0.5) / size) * 2 - 1, dy = ((y + 0.5) / size) * 2 - 1;
      const deg = (Math.atan(Math.hypot(dx, dy) * tanC) * 180) / Math.PI;
      const a = Math.round(Math.min(1, iesAt(p, deg) / p.maxCandela) * 255);
      data.set([a, a, a, 255], (y * size + x) * 4);
    }
  const t = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
  t.needsUpdate = true;
  return t;
}

/** Shape a spot light by an IES profile: the cookie carries the angular falloff; intensity is the peak. */
export function applyIes(light: THREE.SpotLight, p: IesProfile, candelaScale = 1): THREE.SpotLight {
  light.penumbra = 0;
  light.map = iesTexture(p, light.angle);
  light.castShadow = true;
  light.intensity = p.maxCandela * candelaScale;
  return light;
}
