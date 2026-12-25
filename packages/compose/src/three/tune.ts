/**
 * A scene inside the time a frame may take. `kc tune` measures what each saving brings and what it costs the eye, and writes down the
 * cheapest set; <CineCanvas> and <FilmCanvas> draw by it. Nothing in the scene's code changes, and everything is put back after a frame.
 */
import * as THREE from 'three';
import { simplifyGeometry, triangles } from './lod.ts';

export interface Tune {
  schema?: 'kinema.tune/1';
  /** Samples a frame, instead of the canvas's own. */
  samples?: number;
  /** Share of the picture's width and height that is really drawn. */
  scale?: number;
  /** Shadow maps this many times smaller. */
  shadow?: number;
  /** Things smaller than so many pixels are left out. */
  small?: number;
  /** Most triangles for a pixel a thing covers; more are taken out, the outline kept. */
  shape?: number;
  /** Pictures on things no larger than this. */
  textures?: number;
  /** Film renderer: times a path may turn. */
  bounces?: number;
  /** Film renderer: plain shading instead of light, to judge movement by: a frame costs little more than posing the scene. */
  draft?: boolean;
}
const LEVELS = [0.5, 0.25, 0.12, 0.05]; const less = new WeakMap<THREE.BufferGeometry, THREE.BufferGeometry[]>(); const first = new WeakMap<THREE.Light, THREE.Vector2>(); const big = new WeakMap<THREE.Texture, { image: unknown; by: number }>();
const level = (g: THREE.BufferGeometry, i: number): THREE.BufferGeometry => { let l = less.get(g); if (!l) less.set(g, (l = [])); return (l[i] ??= simplifyGeometry(g, LEVELS[i]!, 0.004 * 2 ** i)); };

/** Draws by the savings until the function it gives back is called. `height`: lines of the picture. */
export function tuned(scene: THREE.Scene, camera: THREE.PerspectiveCamera, tune: Tune, height: number): () => void {
  const undo: Array<() => void> = []; const div = tune.shadow ?? 1; const cap = tune.textures ?? 0; const eye = new THREE.Vector3().setFromMatrixPosition(camera.matrixWorld); const k = height / (2 * Math.tan((camera.fov * Math.PI) / 360)); const c = new THREE.Vector3(); const s = new THREE.Vector3(); scene.updateMatrixWorld();
  scene.traverseVisible((o) => {
    const l = o as THREE.DirectionalLight; if (l.isLight) { if (l.castShadow && l.shadow?.mapSize) { let f = first.get(l); if (!f) first.set(l, (f = l.shadow.mapSize.clone())); const w = Math.max(Math.min(256, f.x), Math.round(f.x / div)); const h = Math.max(Math.min(256, f.y), Math.round(f.y / div)); if (l.shadow.mapSize.x !== w || l.shadow.mapSize.y !== h) { l.shadow.mapSize.set(w, h); l.shadow.map?.dispose(); (l.shadow as { map: unknown }).map = null; } } return; }
    const m = o as THREE.Mesh; if (!m.isMesh || !m.geometry?.attributes.position) return; const one = !(m as THREE.InstancedMesh).isInstancedMesh && !(m as THREE.SkinnedMesh).isSkinnedMesh;
    for (const x of Array.isArray(m.material) ? m.material : [m.material]) for (const t of Object.values(x)) if ((t as THREE.Texture | null)?.isTexture) shrink(t as THREE.Texture, cap);
    if (!one || !(tune.small || tune.shape)) return; const g = m.geometry; if (!g.boundingSphere) g.computeBoundingSphere(); const b = g.boundingSphere; if (!b || !(b.radius > 0)) return; c.copy(b.center).applyMatrix4(m.matrixWorld); s.setFromMatrixScale(m.matrixWorld); const r = b.radius * Math.max(Math.abs(s.x), Math.abs(s.y), Math.abs(s.z)); const far = Math.max(1e-6, c.distanceTo(eye) - r * 0.5); const px = (2 * r * k) / far;
    if (tune.small && px < tune.small) { m.visible = false; undo.push(() => { m.visible = true; }); return; }
    if (tune.shape && !Object.keys(g.morphAttributes).length && g.drawRange.count === Infinity && (g.groups?.length ?? 0) === 0) { const n = triangles(g); if (n < 600) return; const want = (Math.PI / 4) * px * px * tune.shape; let i = -1; for (let j = 0; j < LEVELS.length; j++) if (n * LEVELS[j]! >= Math.max(200, want)) i = j; if (i >= 0) { m.geometry = level(g, i); undo.push(() => { m.geometry = g; }); } }
  });
  return () => { for (const f of undo.reverse()) f(); };
}
function shrink(t: THREE.Texture, cap: number) { const was = big.get(t); const im = (was?.image ?? t.image) as { width?: number; height?: number; data?: unknown } | undefined; if (!im?.width || !im.height || im.data || (t as THREE.CompressedTexture).isCompressedTexture || (t as THREE.VideoTexture).isVideoTexture || typeof OffscreenCanvas === 'undefined') return; let by = 1; if (cap) while (Math.max(im.width, im.height) / by > cap) by *= 2; if ((was?.by ?? 1) === by) return; if (by === 1) { t.image = was!.image as never; big.delete(t); } else { const c = new OffscreenCanvas(Math.max(1, im.width / by), Math.max(1, im.height / by)); const g = c.getContext('2d')!; g.imageSmoothingQuality = 'high'; g.drawImage(im as CanvasImageSource, 0, 0, c.width, c.height); big.set(t, { image: im, by }); t.image = c as never; } t.dispose(); t.needsUpdate = true; }

export interface SceneCost { triangles: number; draws: number; lights: number; shadows: number; textures_mb: number; heaviest: Array<{ name: string; triangles: number; pixels: number }> }
/** What is in the scene, heaviest first. */
export function sceneCost(scene: THREE.Scene, camera: THREE.PerspectiveCamera, height: number): SceneCost {
  const out: SceneCost = { triangles: 0, draws: 0, lights: 0, shadows: 0, textures_mb: 0, heaviest: [] }; const seen = new Set<unknown>(); const eye = new THREE.Vector3().setFromMatrixPosition(camera.matrixWorld); const k = height / (2 * Math.tan((camera.fov * Math.PI) / 360)); scene.updateMatrixWorld();
  scene.traverseVisible((o) => { const l = o as THREE.Light; if (l.isLight) { out.lights++; if (l.castShadow) out.shadows++; return; } const m = o as THREE.Mesh; if (!m.isMesh || !m.geometry?.attributes.position) return; const n = triangles(m.geometry) * ((m as THREE.InstancedMesh).isInstancedMesh ? (m as THREE.InstancedMesh).count : 1); out.triangles += n; out.draws++; for (const x of Array.isArray(m.material) ? m.material : [m.material]) for (const t of Object.values(x)) { const im = (t as THREE.Texture | null)?.isTexture ? ((t as THREE.Texture).image as { width?: number; height?: number } | undefined) : undefined; if (im?.width && !seen.has(im)) { seen.add(im); out.textures_mb += (im.width * im.height! * 4 * 1.33) / 1048576; } } const b = new THREE.Box3().setFromObject(m); const r = b.getSize(new THREE.Vector3()).length() / 2; let name = m.name; for (let p = m.parent; !name && p; p = p.parent) name = p.name; out.heaviest.push({ name: name || m.type, triangles: Math.round(n), pixels: Math.round((2 * r * k) / Math.max(1e-3, b.getCenter(new THREE.Vector3()).distanceTo(eye))) }); });
  out.triangles = Math.round(out.triangles); out.textures_mb = Math.round(out.textures_mb * 10) / 10; out.heaviest.sort((a, b) => b.triangles - a.triangles); out.heaviest.length = Math.min(8, out.heaviest.length); return out;
}

/** Each saving, from none to most. */
export const LADDERS: { [K in keyof Omit<Tune, 'schema' | 'draft'>]-?: number[] } = { samples: [24, 16, 12, 8, 6, 4, 3, 2, 1], scale: [0.85, 0.75, 0.6, 0.5], shadow: [2, 4], small: [2, 4, 8], shape: [4, 2, 1, 0.5], textures: [2048, 1024, 512], bounces: [6, 4, 3] };
export interface Measured { ms: number; loss: number; mb: number }
export interface Step { saving: string; ms: number; loss: number; mb: number }
/** Goes down the ladders one rung at a time, always where a millisecond costs the eye least, until a frame fits. */
export async function search(measure: (t: Tune) => Promise<Measured>, o: { ms: number; mb?: number; samples: number; film: boolean; worst?: number; said?: (s: Step) => void }): Promise<{ tune: Tune; before: Measured; after: Measured; steps: Step[]; fits: boolean }> {
  const before = await measure({}); let now = before; let tune: Tune = {}; const steps: Step[] = []; const worst = o.worst ?? 12; const keys = (o.film ? ['samples', 'bounces', 'textures'] : ['shape', 'small', 'shadow', 'samples', 'scale', 'textures']) as Array<keyof typeof LADDERS>; const dead = new Set<string>(); const fits = (m: Measured) => m.ms <= o.ms && (o.mb === undefined || m.mb <= o.mb);
  for (let turn = 0; turn < 40 && !fits(now); turn++) {
    let best: { t: Tune; m: Measured; worth: number; text: string } | null = null; const heavy = o.mb !== undefined && now.mb > o.mb;
    for (const k of keys) { if (dead.has(k) || (k === 'textures' && !heavy)) continue; const have = tune[k] ?? (k === 'samples' ? o.samples : undefined); const rung = LADDERS[k].find((v) => have === undefined || (k === 'shadow' || k === 'small' ? v > have : v < have)); if (rung === undefined) { dead.add(k); continue; } const t = { ...tune, [k]: rung }; const m = await measure(t); const saved = now.ms - m.ms; if (m.loss > worst) { dead.add(k); continue; } if (k === 'textures' ? m.mb >= now.mb : saved < Math.max(0.3, now.ms * 0.02)) { if (m.loss - now.loss < 0.15 && k !== 'textures') { /* costs nothing to see, brings nothing yet: maybe the next rung does */ const more = LADDERS[k].slice(LADDERS[k].indexOf(rung) + 1); if (!more.length) dead.add(k); else { const m2 = await measure({ ...tune, [k]: more[0]! }); if (now.ms - m2.ms < Math.max(0.3, now.ms * 0.02) || m2.loss > worst) dead.add(k); else { const worth = (now.ms - m2.ms) / Math.max(0.05, m2.loss - now.loss); if (!best || worth > best.worth) best = { t: { ...tune, [k]: more[0]! }, m: m2, worth, text: `${k} ${more[0]}` }; } } } else dead.add(k); continue; } const worth = k === 'textures' ? 1e9 : saved / Math.max(0.05, m.loss - now.loss); if (!best || worth > best.worth) best = { t, m, worth, text: `${k} ${rung}` }; }
    if (!best) break; tune = best.t; now = best.m; const s = { saving: best.text, ms: Math.round(now.ms * 10) / 10, loss: Math.round(now.loss * 100) / 100, mb: Math.round(now.mb) }; steps.push(s); o.said?.(s);
  }
  return { tune: { schema: 'kinema.tune/1', ...tune }, before, after: now, steps, fits: fits(now) };
}
