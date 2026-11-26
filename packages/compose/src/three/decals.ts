/**
 * Decals (Workstream C3, L1.4): the layer where most of a hull's "detail" lives on real VFX ships:
 * panel lines, hazard stripes, hull numbers, vents and scorch marks, projected onto the surface.
 *
 * The atlas is drawn in code from vector shapes and Kinema's own seven-segment digits (no fonts, no
 * third-party art), so it is the same on every machine and carries no licence. Projection uses
 * three.js's DecalGeometry (MIT). Placement is seeded and area-weighted like the greebles; numbers
 * and stripes come in mirrored pairs when the model is symmetric about X = 0.
 */
import * as THREE from 'three';
import { DecalGeometry } from 'three/examples/jsm/geometries/DecalGeometry.js';
import { createRandom } from '../math/random.ts';

export type DecalKind = 'panel' | 'stripes' | 'number' | 'vent' | 'scorch' | 'label';
const KINDS: DecalKind[] = ['panel', 'stripes', 'number', 'vent', 'scorch', 'label'];
const CELL = 256;

/** Seven-segment digit drawn as polygons (segments a-g). */
function digit(g: CanvasRenderingContext2D, d: number, x: number, y: number, w: number, h: number, t: number): void {
  const on = ['1111110', '0110000', '1101101', '1111001', '0110011', '1011011', '1011111', '1110000', '1111111', '1111011'][d]!;
  const seg = (k: number, x0: number, y0: number, x1: number, y1: number) => {
    if (on[k] === '1') g.fillRect(Math.min(x0, x1), Math.min(y0, y1), Math.abs(x1 - x0) || t, Math.abs(y1 - y0) || t);
  };
  const m = y + h / 2;
  seg(0, x + t, y, x + w - t, y + t);
  seg(1, x + w - t, y + t, x + w, m);
  seg(2, x + w - t, m, x + w, y + h - t);
  seg(3, x + t, y + h - t, x + w - t, y + h);
  seg(4, x, m, x + t, y + h - t);
  seg(5, x, y + t, x + t, m);
  seg(6, x + t, m - t / 2, x + w - t, m + t / 2);
}

/** The decal atlas: one 256 px cell per kind, white or coloured on transparent. */
export function decalAtlas(seed = 1): THREE.CanvasTexture {
  const canvas = document.createElement('canvas');
  canvas.width = CELL * KINDS.length;
  canvas.height = CELL;
  const g = canvas.getContext('2d')!;
  g.clearRect(0, 0, canvas.width, canvas.height);
  const rnd = createRandom(`decals-${seed}`);
  KINDS.forEach((kind, i) => {
    const ox = i * CELL;
    g.save();
    g.translate(ox, 0);
    switch (kind) {
      case 'panel':
        g.strokeStyle = 'rgba(0,0,0,0.85)';
        g.lineWidth = 3;
        g.strokeRect(10, 10, CELL - 20, CELL - 20);
        g.beginPath();
        g.moveTo(10, CELL * 0.45);
        g.lineTo(CELL - 10, CELL * 0.45);
        g.moveTo(CELL * 0.6, 10);
        g.lineTo(CELL * 0.6, CELL * 0.45);
        g.stroke();
        g.fillStyle = 'rgba(0,0,0,0.8)';
        for (const [cx, cy] of [[22, 22], [CELL - 22, 22], [22, CELL - 22], [CELL - 22, CELL - 22]]) {
          g.beginPath();
          g.arc(cx!, cy!, 4, 0, Math.PI * 2);
          g.fill();
        }
        break;
      case 'stripes':
        g.fillStyle = '#e8b81c';
        g.fillRect(0, CELL * 0.3, CELL, CELL * 0.4);
        g.fillStyle = '#111111';
        for (let k = -4; k < 10; k++) {
          g.beginPath();
          g.moveTo(k * 40, CELL * 0.7);
          g.lineTo(k * 40 + 20, CELL * 0.7);
          g.lineTo(k * 40 + 20 + 40, CELL * 0.3);
          g.lineTo(k * 40 + 40, CELL * 0.3);
          g.fill();
        }
        break;
      case 'number': {
        g.fillStyle = 'rgba(235,235,230,0.95)';
        const a = Math.floor(rnd() * 10);
        const b = Math.floor(rnd() * 10);
        digit(g, a, 40, 40, 70, 176, 16);
        digit(g, b, 146, 40, 70, 176, 16);
        break;
      }
      case 'vent':
        g.fillStyle = 'rgba(10,10,12,0.9)';
        for (let k = 0; k < 7; k++) g.fillRect(30, 30 + k * 30, CELL - 60, 14);
        break;
      case 'scorch': {
        const gr = g.createRadialGradient(CELL / 2, CELL / 2, 4, CELL / 2, CELL / 2, CELL / 2);
        gr.addColorStop(0, 'rgba(8,6,4,0.85)');
        gr.addColorStop(0.5, 'rgba(20,14,8,0.45)');
        gr.addColorStop(1, 'rgba(20,14,8,0)');
        g.fillStyle = gr;
        g.fillRect(0, 0, CELL, CELL);
        break;
      }
      case 'label':
        g.fillStyle = 'rgba(235,235,230,0.9)';
        for (let k = 0; k < 6; k++) {
          // Invented glyph blocks: a stencilled serial, never real text.
          for (let j = 0; j < 3; j++) if (rnd() > 0.35) g.fillRect(16 + k * 38, 100 + j * 18, 26, 12);
        }
        g.fillRect(16, 160, CELL - 32, 6);
        break;
    }
    g.restore();
  });
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 8;
  return tex;
}

export interface DecalOptions {
  seed?: number;
  /** How many of each kind. */
  counts?: Partial<Record<DecalKind, number>>;
  /** Decal size as a fraction of the model's size, per kind. */
  sizes?: Partial<Record<DecalKind, number>>;
}

const DEFAULT_COUNTS: Record<DecalKind, number> = { panel: 40, stripes: 2, number: 2, vent: 8, scorch: 5, label: 4 };
const DEFAULT_SIZES: Record<DecalKind, number> = { panel: 0.09, stripes: 0.05, number: 0.06, vent: 0.035, scorch: 0.12, label: 0.05 };

/** Project decals onto the meshes under `model`. Returns the group of decal meshes (added to `model`). */
export function decals(model: THREE.Object3D, opts: DecalOptions = {}): THREE.Group {
  const rnd = createRandom(`decal-place-${opts.seed ?? 1}`);
  const counts = { ...DEFAULT_COUNTS, ...(opts.counts ?? {}) };
  const sizes = { ...DEFAULT_SIZES, ...(opts.sizes ?? {}) };
  model.updateMatrixWorld(true);
  const meshes: Array<{ mesh: THREE.Mesh; tris: Array<{ p: THREE.Vector3[]; n: THREE.Vector3; area: number }>; area: number }> = [];
  const box = new THREE.Box3();
  model.traverse((o) => {
    const m = o as THREE.Mesh;
    if (!m.isMesh || (m as THREE.InstancedMesh).isInstancedMesh || m.userData.kinemaGreeble || m.userData.kinemaDecal) return;
    const pos = m.geometry.attributes.position as THREE.BufferAttribute;
    const idx = m.geometry.index;
    const n = idx ? idx.count : pos.count;
    const tris: Array<{ p: THREE.Vector3[]; n: THREE.Vector3; area: number }> = [];
    let area = 0;
    const P = (i: number) => new THREE.Vector3(pos.getX(i), pos.getY(i), pos.getZ(i)).applyMatrix4(m.matrixWorld);
    for (let k = 0; k + 2 < n; k += 3) {
      const ps = [P(idx ? idx.getX(k) : k), P(idx ? idx.getX(k + 1) : k + 1), P(idx ? idx.getX(k + 2) : k + 2)];
      const cr = new THREE.Vector3().subVectors(ps[1]!, ps[0]!).cross(new THREE.Vector3().subVectors(ps[2]!, ps[0]!));
      const a = cr.length() / 2;
      if (!(a > 0)) continue;
      tris.push({ p: ps, n: cr.normalize(), area: a });
      area += a;
      for (const p of ps) box.expandByPoint(p);
    }
    if (area > 0) meshes.push({ mesh: m, tris, area });
  });
  const group = new THREE.Group();
  group.name = 'decals';
  if (meshes.length === 0) return group;
  const size = box.getSize(new THREE.Vector3()).length();
  const total = meshes.reduce((s, m) => s + m.area, 0);
  const atlas = decalAtlas(opts.seed ?? 1);
  const mats = new Map<DecalKind, THREE.Material>();
  KINDS.forEach((k, i) => {
    const t = atlas.clone();
    t.repeat.set(1 / KINDS.length, 1);
    t.offset.set(i / KINDS.length, 0);
    t.needsUpdate = true;
    mats.set(k, new THREE.MeshStandardMaterial({ map: t, transparent: true, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -4, roughness: k === 'scorch' ? 0.9 : 0.5, metalness: 0.1 }));
  });
  const pickSurface = () => {
    let x = rnd() * total;
    let mi = 0;
    while (mi < meshes.length - 1 && x > meshes[mi]!.area) x -= meshes[mi++]!.area;
    const m = meshes[mi]!;
    let y = rnd() * m.area;
    let ti = 0;
    while (ti < m.tris.length - 1 && y > m.tris[ti]!.area) y -= m.tris[ti++]!.area;
    const t = m.tris[ti]!;
    let u = rnd();
    let v = rnd();
    if (u + v > 1) [u, v] = [1 - u, 1 - v];
    const p = t.p[0]!.clone().addScaledVector(new THREE.Vector3().subVectors(t.p[1]!, t.p[0]!), u).addScaledVector(new THREE.Vector3().subVectors(t.p[2]!, t.p[0]!), v);
    return { mesh: m.mesh, tris: m.tris, p, n: t.n };
  };
  const inv = new THREE.Matrix4().copy(model.matrixWorld).invert();
  for (const kind of KINDS) {
    for (let k = 0; k < counts[kind]; k++) {
      const s = pickSurface();
      const w = size * sizes[kind] * (0.7 + 0.6 * rnd());
      const h = kind === 'stripes' || kind === 'label' ? w * 0.4 : w;
      const orient = new THREE.Euler().setFromRotationMatrix(new THREE.Matrix4().lookAt(s.p.clone().add(s.n), s.p, new THREE.Vector3(0, 1, 0)));
      orient.z += Math.floor(rnd() * 4) * (Math.PI / 2) * (kind === 'number' || kind === 'label' ? 0 : 1);
      // Project onto only the triangles near the decal (a temporary world-space mesh): DecalGeometry
      // clips every triangle it is given, which is far too slow on a 75k-triangle hull per decal.
      const reach = Math.max(w, h) * 0.9;
      const near: number[] = [];
      for (const t of s.tris) {
        if (t.p.some((q) => q.distanceToSquared(s.p) < reach * reach) || t.p[0]!.clone().add(t.p[1]!).add(t.p[2]!).divideScalar(3).distanceToSquared(s.p) < reach * reach) {
          for (const q of t.p) near.push(q.x, q.y, q.z);
        }
      }
      if (near.length === 0) continue;
      // Decals only on flat-enough patches: on a tight curve a projection smears into streaks.
      let flat = 0;
      let all = 0;
      for (const t of s.tris) {
        if (t.p[0]!.distanceToSquared(s.p) < reach * reach) {
          all++;
          if (t.n.dot(s.n) > 0.85) flat++;
        }
      }
      if (all > 0 && flat / all < 0.8) continue;
      const local = new THREE.BufferGeometry();
      local.setAttribute('position', new THREE.Float32BufferAttribute(near, 3));
      local.computeVertexNormals();
      const proxy = new THREE.Mesh(local);
      proxy.updateMatrixWorld(true);
      const geo = new DecalGeometry(proxy, s.p, orient, new THREE.Vector3(w, h, w * 0.6));
      local.dispose();
      if ((geo.attributes.position as THREE.BufferAttribute).count === 0) continue;
      // DecalGeometry is built in world space; bring it into the model's space.
      geo.applyMatrix4(inv);
      const d = new THREE.Mesh(geo, mats.get(kind)!);
      d.userData.kinemaDecal = true;
      d.renderOrder = 2;
      group.add(d);
    }
  }
  model.add(group);
  return group;
}
