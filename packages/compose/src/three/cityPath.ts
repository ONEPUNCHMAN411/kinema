/**
 * The neon city built for the path tracer (render tier 2/3): the same plan as `buildCity` (shared
 * `cityLayout`), but made only of what a path tracer understands. The owner saw the raster city as
 * low quality; the look of the references comes from light that actually bounces: windows and
 * signs lighting the street and each other, reflections in wet asphalt, and haze carrying it all.
 *
 * - Towers: one merged geometry with world-unit UVs, so a baked window texture (lit panes about
 *   26%, mostly cool LED, some sodium, rare neon) repeats at the true bay and floor size. The
 *   texture is the emissive map, so every lit window is a light.
 * - Roofs: dark, separate geometry.
 * - Neon crowns and corner bars: thin emissive boxes, two colours, real light sources.
 * - Streets: a baked trace texture (grid, ring roads, the plaza node, traffic lights) as the
 *   emissive map of a clear-coated wet asphalt plane.
 * - Rooftop holograms: emissive gyroscope rings; data rain: thin emissive streaks.
 * - Sky: a gradient environment; haze: a FogVolumeMaterial box over the city (real light shafts).
 *
 * Static by design: the path tracer builds its BVH once, so only the camera moves per frame.
 */

import * as THREE from 'three';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import { FogVolumeMaterial, GradientEquirectTexture } from 'three-gpu-pathtracer';
import { cityLayout, type CityOptions, type Tower } from './city.ts';
import { createRandom } from '../math/random.ts';

export interface PathCityOptions extends CityOptions {
  /** Window texture tile in bays x floors, and pixels per cell. Defaults 32 and 24. */
  tileCells?: number;
  cellPx?: number;
  /** Emissive strength of windows, neon and street traces (linear). */
  windowGlow?: number;
  neonGlow?: number;
  traceGlow?: number;
  /** Fog-volume density over the city (per metre). Default 0.0012; 0 removes the haze. */
  fog?: number;
  /** Data-rain streak count. Default 260. */
  streaks?: number;
}

export interface PathCity {
  group: THREE.Group;
  towers: Tower[];
  plaza: THREE.Vector3;
  heightAt(x: number, z: number): number;
  clearance(p: THREE.Vector3): number;
  /** Sky gradient and environment for the scene (set as background and environment). */
  dress(scene: THREE.Scene): void;
}

const BAY = 2.4;
const FLOOR = 3.6;

function lin(hex: string): THREE.Color {
  return new THREE.Color(hex).convertSRGBToLinear();
}

/** The window tile: lit panes in mixed colour temperatures on black, baked to a canvas texture. */
function windowTexture(o: ReturnType<typeof cityLayout>['o'], cells: number, px: number): THREE.CanvasTexture {
  const size = cells * px;
  const canvas = new OffscreenCanvas(size, size);
  const g = canvas.getContext('2d')!;
  g.fillStyle = '#000';
  g.fillRect(0, 0, size, size);
  const rnd = createRandom(`windows-${o.seed}`);
  for (let fy = 0; fy < cells; fy++) {
    for (let bx = 0; bx < cells; bx++) {
      const r = rnd();
      const r2 = rnd();
      const b = 0.25 + 0.75 * rnd();
      if (r < 1 - o.lit) continue;
      let c = r2 < 0.3 ? o.palette.warm : o.palette.cool;
      if (r2 > 0.985) c = rnd() < 0.5 ? o.palette.neonA : o.palette.neonB;
      const col = new THREE.Color(c).multiplyScalar(b);
      g.fillStyle = `rgb(${Math.round(col.r * 255)},${Math.round(col.g * 255)},${Math.round(col.b * 255)})`;
      // Pane inside its cell: mullions left dark.
      g.fillRect(bx * px + px * 0.14, fy * px + px * 0.22, px * 0.72, px * 0.56);
    }
  }
  const t = new THREE.CanvasTexture(canvas as unknown as HTMLCanvasElement);
  t.colorSpace = THREE.SRGBColorSpace;
  t.wrapS = t.wrapT = THREE.RepeatWrapping;
  t.anisotropy = 8;
  t.needsUpdate = true;
  return t;
}

/** The street traces: grid streets, ring roads, the plaza node and traffic, baked top-down. */
function streetTexture(o: ReturnType<typeof cityLayout>['o'], extent: number, px: number): THREE.CanvasTexture {
  const canvas = new OffscreenCanvas(px, px);
  const g = canvas.getContext('2d')!;
  g.fillStyle = '#000';
  g.fillRect(0, 0, px, px);
  const toPx = (m: number) => ((m + extent / 2) / extent) * px;
  const s = px / extent; // pixels per metre
  const trace = o.palette.trace;
  g.strokeStyle = trace;
  g.lineWidth = Math.max(1.5, 0.7 * s);
  const half = Math.ceil(o.radius / o.block);
  for (let i = -half; i <= half; i++) {
    const v = i * o.block;
    const reach = Math.sqrt(Math.max(0, o.radius * o.radius - v * v));
    g.beginPath();
    g.moveTo(toPx(v), toPx(-reach));
    g.lineTo(toPx(v), toPx(reach));
    g.moveTo(toPx(-reach), toPx(v));
    g.lineTo(toPx(reach), toPx(v));
    g.stroke();
  }
  g.lineWidth = Math.max(2, 1.0 * s);
  for (const rr of o.rings) {
    g.beginPath();
    g.arc(toPx(0), toPx(0), rr * s, 0, Math.PI * 2);
    g.stroke();
  }
  // The plaza node.
  g.lineWidth = Math.max(3, 2.4 * s);
  g.beginPath();
  g.arc(toPx(0), toPx(0), o.plaza * s, 0, Math.PI * 2);
  g.stroke();
  g.strokeStyle = o.palette.neonB;
  g.lineWidth = Math.max(2, 1.2 * s);
  g.beginPath();
  g.arc(toPx(0), toPx(0), o.plaza * 0.55 * s, 0, Math.PI * 2);
  g.stroke();
  // Traffic: warm head and red tail light dashes along the lanes, 3 m either side of each axis.
  const rnd = createRandom(`traffic-${o.seed}`);
  for (let i = -half; i <= half; i++) {
    for (const lane of [-3, 3]) {
      for (let k = 0; k < 40; k++) {
        const along = (rnd() * 2 - 1) * o.radius;
        const v = i * o.block + lane;
        const len = 4 * s;
        g.fillStyle = lane < 0 ? o.palette.warm : '#ff2a2a';
        if (rnd() < 0.5) g.fillRect(toPx(v) - 0.4 * s, toPx(along), 0.8 * s, len);
        else g.fillRect(toPx(along), toPx(v) - 0.4 * s, len, 0.8 * s);
      }
    }
  }
  const t = new THREE.CanvasTexture(canvas as unknown as HTMLCanvasElement);
  t.colorSpace = THREE.SRGBColorSpace;
  t.anisotropy = 8;
  t.needsUpdate = true;
  return t;
}

/** Facade quads for every tower in one geometry, UVs in window cells / tile size. */
function facadeGeometry(towers: Tower[], cells: number, rnd: () => number): { walls: THREE.BufferGeometry; roofs: THREE.BufferGeometry } {
  const pos: number[] = [];
  const nor: number[] = [];
  const uv: number[] = [];
  const idx: number[] = [];
  const rpos: number[] = [];
  const rnor: number[] = [];
  const ridx: number[] = [];
  const tileW = BAY * cells;
  const tileH = FLOOR * cells;
  const quad = (a: number[], b: number[], c: number[], d: number[], n: number[], u0: number, u1: number, v0: number, v1: number) => {
    const base = pos.length / 3;
    pos.push(...a, ...b, ...c, ...d);
    for (let k = 0; k < 4; k++) nor.push(...n);
    uv.push(u0, v0, u1, v0, u1, v1, u0, v1);
    idx.push(base, base + 1, base + 2, base, base + 2, base + 3);
  };
  for (const t of towers) {
    const du = rnd() * 4;
    const dv = rnd() * 4;
    if (t.round) {
      const seg = 28;
      const r0 = t.w;
      const r1 = t.w * 0.82;
      for (let k = 0; k < seg; k++) {
        const a0 = (k / seg) * Math.PI * 2;
        const a1 = ((k + 1) / seg) * Math.PI * 2;
        const p = (a: number, r: number, y: number) => [t.x + Math.cos(a) * r, y, t.z + Math.sin(a) * r];
        const am = (a0 + a1) / 2;
        const n = [Math.cos(am), 0.04, Math.sin(am)];
        quad(p(a0, r0, 0), p(a1, r0, 0), p(a1, r1, t.h), p(a0, r1, t.h), n, du + (a0 * r0) / tileW, du + (a1 * r0) / tileW, dv, dv + t.h / tileH);
      }
      const base = rpos.length / 3;
      rpos.push(t.x, t.h, t.z);
      rnor.push(0, 1, 0);
      for (let k = 0; k <= seg; k++) {
        const a = (k / seg) * Math.PI * 2;
        rpos.push(t.x + Math.cos(a) * r1, t.h, t.z + Math.sin(a) * r1);
        rnor.push(0, 1, 0);
        if (k > 0) ridx.push(base, base + k + 1, base + k);
      }
      continue;
    }
    const x0 = t.x - t.w;
    const x1 = t.x + t.w;
    const z0 = t.z - t.d;
    const z1 = t.z + t.d;
    const h = t.h;
    const W = (2 * t.w) / tileW;
    const D = (2 * t.d) / tileW;
    const V = h / tileH;
    quad([x0, 0, z1], [x1, 0, z1], [x1, h, z1], [x0, h, z1], [0, 0, 1], du, du + W, dv, dv + V);
    quad([x1, 0, z1], [x1, 0, z0], [x1, h, z0], [x1, h, z1], [1, 0, 0], du + 1.3, du + 1.3 + D, dv, dv + V);
    quad([x1, 0, z0], [x0, 0, z0], [x0, h, z0], [x1, h, z0], [0, 0, -1], du + 2.1, du + 2.1 + W, dv, dv + V);
    quad([x0, 0, z0], [x0, 0, z1], [x0, h, z1], [x0, h, z0], [-1, 0, 0], du + 3.4, du + 3.4 + D, dv, dv + V);
    const base = rpos.length / 3;
    rpos.push(x0, h, z0, x1, h, z0, x1, h, z1, x0, h, z1);
    for (let k = 0; k < 4; k++) rnor.push(0, 1, 0);
    ridx.push(base, base + 2, base + 1, base, base + 3, base + 2);
  }
  const walls = new THREE.BufferGeometry();
  walls.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  walls.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3));
  walls.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
  walls.setIndex(idx);
  const roofs = new THREE.BufferGeometry();
  roofs.setAttribute('position', new THREE.Float32BufferAttribute(rpos, 3));
  roofs.setAttribute('normal', new THREE.Float32BufferAttribute(rnor, 3));
  roofs.setAttribute('uv', new THREE.Float32BufferAttribute(new Array((rpos.length / 3) * 2).fill(0), 2));
  roofs.setIndex(ridx);
  return { walls, roofs };
}

export function buildCityPathTraced(options: PathCityOptions = {}): PathCity {
  const { o, towers, rnd } = cityLayout(options);
  const cells = options.tileCells ?? 32;
  const group = new THREE.Group();
  group.name = 'city-path';
  const pal = o.palette;

  // Towers.
  const { walls, roofs } = facadeGeometry(towers, cells, rnd);
  const facade = new THREE.MeshPhysicalMaterial({
    color: lin(pal.glass),
    metalness: 0.45,
    roughness: 0.2,
    clearcoat: 0.6,
    clearcoatRoughness: 0.08,
    emissive: new THREE.Color(1, 1, 1),
    emissiveMap: windowTexture(o, cells, options.cellPx ?? 24),
    emissiveIntensity: options.windowGlow ?? 6,
  });
  group.add(new THREE.Mesh(walls, facade));
  group.add(new THREE.Mesh(roofs, new THREE.MeshStandardMaterial({ color: lin('#07080c'), roughness: 0.8, metalness: 0.2 })));

  // Neon crowns and corner bars.
  const neon = (hex: string) => new THREE.MeshStandardMaterial({ color: 0x000000, emissive: lin(hex), emissiveIntensity: options.neonGlow ?? 10 });
  const accents: Record<'a' | 'b', THREE.BufferGeometry[]> = { a: [], b: [] };
  const crown = createRandom(`crowns-${o.seed}`);
  for (const t of towers) {
    const k = crown();
    if (t.round || k < 0.7) continue;
    const which = crown() < 0.6 ? 'a' : 'b';
    const y = t.h - 1.2;
    const th = 0.35;
    accents[which].push(
      new THREE.BoxGeometry(2 * t.w + 0.3, th, th).translate(t.x, y, t.z + t.d + 0.1),
      new THREE.BoxGeometry(2 * t.w + 0.3, th, th).translate(t.x, y, t.z - t.d - 0.1),
      new THREE.BoxGeometry(th, th, 2 * t.d + 0.3).translate(t.x + t.w + 0.1, y, t.z),
      new THREE.BoxGeometry(th, th, 2 * t.d + 0.3).translate(t.x - t.w - 0.1, y, t.z),
    );
    if (k > 0.9) {
      for (const [sx, sz] of [
        [1, 1],
        [1, -1],
        [-1, 1],
        [-1, -1],
      ]) {
        accents[which].push(new THREE.BoxGeometry(0.3, t.h * 0.8, 0.3).translate(t.x + sx * (t.w + 0.1), t.h * 0.45, t.z + sz * (t.d + 0.1)));
      }
    }
  }
  if (accents.a.length) group.add(new THREE.Mesh(mergeGeometries(accents.a), neon(pal.neonA)));
  if (accents.b.length) group.add(new THREE.Mesh(mergeGeometries(accents.b), neon(pal.neonB)));

  // Streets.
  const extent = o.radius * 2.6;
  const asphalt = new THREE.MeshPhysicalMaterial({
    color: lin('#05060a'),
    roughness: 0.16,
    metalness: 0.0,
    clearcoat: 1.0,
    clearcoatRoughness: 0.06,
    emissive: new THREE.Color(1, 1, 1),
    emissiveMap: streetTexture(o, extent, 4096),
    emissiveIntensity: options.traceGlow ?? 3,
  });
  const ground = new THREE.Mesh(new THREE.PlaneGeometry(extent, extent).rotateX(-Math.PI / 2), asphalt);
  group.add(ground);

  // Rooftop holograms: three gyroscope rings each.
  const ringMat = neon(pal.neonA);
  const ringMatB = neon(pal.neonB);
  const ringGeoms: THREE.BufferGeometry[] = [];
  const ringGeomsB: THREE.BufferGeometry[] = [];
  for (const t of [...towers].sort((a, b) => b.h - a.h).slice(0, o.globes)) {
    const r = Math.max(8, Math.min(t.w, t.d) * 0.9);
    const c = new THREE.Vector3(t.x, t.h + r * 1.6, t.z);
    for (let k = 0; k < 3; k++) {
      const torus = new THREE.TorusGeometry(r * (1 + 0.12 * k), 0.22, 8, 96);
      torus.applyMatrix4(new THREE.Matrix4().makeRotationFromEuler(new THREE.Euler(Math.PI / 2 + k * 0.9, k * 0.7, 0)));
      torus.translate(c.x, c.y, c.z);
      (k === 2 ? ringGeomsB : ringGeoms).push(torus);
    }
  }
  if (ringGeoms.length) group.add(new THREE.Mesh(mergeGeometries(ringGeoms), ringMat));
  if (ringGeomsB.length) group.add(new THREE.Mesh(mergeGeometries(ringGeomsB), ringMatB));

  // Data rain: thin static streaks (the path tracer's BVH is built once).
  const streaks: THREE.BufferGeometry[] = [];
  const rr = createRandom(`streaks-${o.seed}`);
  for (let k = 0; k < (options.streaks ?? 260); k++) {
    const a = rr() * Math.PI * 2;
    const d = Math.sqrt(rr()) * o.radius;
    const len = 20 + 60 * rr();
    streaks.push(new THREE.BoxGeometry(0.18, len, 0.18).translate(Math.cos(a) * d, 120 + rr() * 420, Math.sin(a) * d));
  }
  if (streaks.length) group.add(new THREE.Mesh(mergeGeometries(streaks), neon(pal.neonA)));

  // Haze: a fog volume over the whole city, in the city's own blue.
  const density = options.fog ?? 0.0012;
  if (density > 0) {
    const fog = new THREE.Mesh(
      new THREE.BoxGeometry(extent * 0.98, 600, extent * 0.98).translate(0, 300.6, 0),
      new FogVolumeMaterial({ color: lin(pal.haze).lerp(new THREE.Color(1, 1, 1), 0.35), density }),
    );
    group.add(fog);
  }

  const plaza = new THREE.Vector3(0, 0, 0);
  const heightAt = (x: number, z: number) => {
    let h = 0;
    for (const t of towers) {
      const inside = t.round ? Math.hypot(x - t.x, z - t.z) <= t.w : Math.abs(x - t.x) <= t.w && Math.abs(z - t.z) <= t.d;
      if (inside) h = Math.max(h, t.h);
    }
    return h;
  };
  const clearance = (p: THREE.Vector3) => {
    let best = Infinity;
    for (const t of towers) {
      const dx = t.round ? Math.hypot(p.x - t.x, p.z - t.z) - t.w : Math.abs(p.x - t.x) - t.w;
      const dz = t.round ? -Infinity : Math.abs(p.z - t.z) - t.d;
      const dy = p.y - t.h;
      best = Math.min(best, Math.hypot(Math.max(dx, 0), Math.max(dz, 0), Math.max(dy, 0)) + Math.min(Math.max(dx, dz, dy), 0));
    }
    return Math.min(best, p.y);
  };
  return {
    group,
    towers,
    plaza,
    heightAt,
    clearance,
    dress(scene) {
      const sky = new GradientEquirectTexture(512);
      sky.topColor.copy(lin(pal.zenith));
      sky.bottomColor.copy(lin(pal.horizon));
      sky.exponent = 1.6;
      sky.update();
      scene.background = sky;
      scene.environment = sky;
      scene.environmentIntensity = 0.35;
    },
  };
}
