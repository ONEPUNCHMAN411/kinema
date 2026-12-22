/**
 * Maps from real geography: countries, projections, routes and globes.
 *
 *   const p = fit(projection('natural'), world(), { x: 0, y: 0, width: 1600, height: 900 });
 *   <path d={geoPath(p, world())} />   <path d={geoPath(p, greatCircle(PARIS, TOKYO))} />
 *
 * Coordinates are [longitude, latitude] in degrees. Land and borders are Natural Earth's (public domain).
 */
import * as THREE from 'three';
import { WORLD } from './world110.ts';

export type Lon = [number, number];
export interface Shape { type: 'area' | 'line'; name?: string; id?: string; /** Areas: polygons, each a list of rings, the first its outline. Lines: one polygon of lines. */ rings: Lon[][][] }
export type ProjectionName = 'natural' | 'mercator' | 'equirect' | 'equal' | 'globe' | 'conic';
export interface Projection { name: ProjectionName; scale: number; x: number; y: number; /** Turn of the earth before it is drawn: lon, lat, roll. */ turn: [number, number, number]; /** Place on the picture, or null when it is on the far side. */ at(p: Lon): [number, number] | null; /** The same for a place already turned; flat maps only. */ flat(lon: number, lat: number): [number, number] }
const R = Math.PI / 180;

function raw(name: ProjectionName, parallels: [number, number]): (l: number, p: number) => [number, number] {
  switch (name) {
    case 'equirect': return (l, p) => [l, p]; case 'mercator': return (l, p) => [l, Math.log(Math.tan(Math.PI / 4 + Math.min(1.4844, Math.max(-1.4844, p)) / 2))];
    case 'natural': return (l, p) => { const a = p * p; const b = a * a; return [l * (0.8707 - 0.131979 * a + b * (-0.013791 + b * (0.003971 * a - 0.001529 * b))), p * (1.007226 + a * (0.015085 + b * (-0.044475 + 0.028874 * a - 0.005916 * b)))]; };
    case 'equal': return (l, p) => { const M = Math.sqrt(3) / 2; const t = Math.asin(M * Math.sin(p)); const a = t * t; const b = a * a * a; return [(l * Math.cos(t)) / (M * (1.340264 + 3 * -0.081106 * a + b * (7 * 0.000893 + 9 * 0.003796 * a))), t * (1.340264 - 0.081106 * a + b * (0.000893 + 0.003796 * a))]; };
    case 'conic': { const [a, b] = parallels.map((v) => v * R) as [number, number]; const n = Math.abs(Math.sin(a) + Math.sin(b)) < 1e-6 ? 1e-6 : (Math.sin(a) + Math.sin(b)) / 2; const c = Math.cos(a) ** 2 + 2 * n * Math.sin(a); const r0 = Math.sqrt(Math.max(0, c - 2 * n * Math.sin((a + b) / 2))) / n; return (l, p) => { const r = Math.sqrt(Math.max(0, c - 2 * n * Math.sin(p))) / n; return [r * Math.sin(n * l), r0 - r * Math.cos(n * l)]; }; }
    default: return (l, p) => [Math.cos(p) * Math.sin(l), Math.sin(p)];
  }
}
/** `natural` for the whole world, `equal` when areas must compare, `mercator` for streets and cities, `conic` for one continent, `globe` from space. */
export function projection(name: ProjectionName, o: { scale?: number; x?: number; y?: number; turn?: [number, number, number]; center?: Lon; parallels?: [number, number] } = {}): Projection {
  const turn: [number, number, number] = o.turn ?? (o.center ? [-o.center[0], name === 'conic' || name === 'globe' ? -o.center[1] : 0, 0] : [0, 0, 0]); const f = raw(name, o.parallels ?? (o.center ? [o.center[1] - 12, o.center[1] + 12] : [30, 60])); const [sp, cp, sg, cg] = [Math.sin(turn[1] * R), Math.cos(turn[1] * R), Math.sin(turn[2] * R), Math.cos(turn[2] * R)]; const tilt = name === 'globe';
  const self: Projection = { name, scale: o.scale ?? 100, x: o.x ?? 0, y: o.y ?? 0, turn, at([lon, lat]) { let l = ((((lon + turn[0] + 180) % 360) + 360) % 360 - 180) * R; let p = lat * R; if (tilt) { const c = Math.cos(p); const [x, y, z] = [Math.cos(l) * c, Math.sin(l) * c, Math.sin(p)]; const k = z * cp + x * sp; const x2 = x * cp - z * sp; const y2 = y * cg - k * sg; const z2 = k * cg + y * sg; if (x2 < 0) return null; l = Math.atan2(y2, x2); p = Math.asin(Math.max(-1, Math.min(1, z2))); } const [u, v] = f(l, p); return [self.x + u * self.scale, self.y - v * self.scale]; }, flat(lon, lat) { const [u, v] = f(lon * R, lat * R); return [self.x + u * self.scale, self.y - v * self.scale]; } }; return self;
}

/** Splits long steps so that straight lines on the earth curve on the map as they should. */
function dense(r: Lon[], step = 2.5): Lon[] { const out: Lon[] = []; for (let i = 0; i < r.length; i++) { const a = r[i]!; out.push(a); const c = r[i + 1]; if (!c) break; const b: Lon = [c[0] - a[0] > 180 ? c[0] - 360 : c[0] - a[0] < -180 ? c[0] + 360 : c[0], c[1]]; const n = Math.ceil(Math.max(Math.abs(b[0] - a[0]), Math.abs(b[1] - a[1])) / step); for (let j = 1; j < n; j++) out.push([a[0] + ((b[0] - a[0]) * j) / n, a[1] + ((b[1] - a[1]) * j) / n]); } return out; }

/** Shapes as SVG path data. On a globe the far side is cut away along the horizon; on flat maps shapes that cross the map's edge are cut there. */
export function geoPath(p: Projection, shapes: Shape | Shape[]): string {
  const list = Array.isArray(shapes) ? shapes : [shapes]; let d = ''; const n = (v: number) => Math.round(v * 100) / 100; const globe = p.name === 'globe';
  for (const s of list) for (const poly of s.rings) for (const ring of poly) {
    const pts = dense(ring); const closed = s.type === 'area';
    if (globe) {
      const seen = pts.map((q) => p.at(q)); if (seen.every((q) => !q)) continue; const edge = (a: Lon, b: Lon): [number, number] => { let [u, v] = [a, b]; for (let i = 0; i < 18; i++) { const m: Lon = [(u[0] + v[0]) / 2, (u[1] + v[1]) / 2]; if (p.at(m)) u = m; else v = m; } return p.at(u)!; };
      const runs: Array<Array<[number, number]>> = []; let run: Array<[number, number]> | null = null; const m = pts.length; const start = closed ? Math.max(0, seen.findIndex((q) => !q)) : 0; for (let i = 0; i < m; i++) { const k = (start + i) % m; const q = seen[k]; const next = (k + 1) % m; const last = !closed && k === m - 1; if (q) { if (!run) { run = []; runs.push(run); } run.push(q); } if (last) break; if (!!q !== !!seen[next]) { if (q) { run!.push(edge(pts[k]!, pts[next]!)); run = null; } else { run = [edge(pts[next]!, pts[k]!)]; runs.push(run); } } }
      if (!closed) { for (const r of runs) if (r.length > 1) d += `M${r.map((q) => `${n(q[0])} ${n(q[1])}`).join('L')}`; continue; }
      if (seen.every(Boolean)) { d += `M${runs[0]!.map((q) => `${n(q[0])} ${n(q[1])}`).join('L')}Z`; continue; }
      // Where a shape leaves the visible half it follows the horizon to where it comes back.
      const an = (q: [number, number]) => Math.atan2(q[1] - p.y, q[0] - p.x); for (const r of runs) { if (r.length < 2) continue; const [a, b] = [an(r[r.length - 1]!), an(r[0]!)]; let t = b - a; while (t > Math.PI) t -= 2 * Math.PI; while (t < -Math.PI) t += 2 * Math.PI; const k = Math.max(1, Math.ceil(Math.abs(t) / 0.06)); const arc: Array<[number, number]> = []; for (let i = 1; i < k; i++) arc.push([p.x + Math.cos(a + (t * i) / k) * p.scale, p.y + Math.sin(a + (t * i) / k) * p.scale]); d += `M${[...r, ...arc].map((q) => `${n(q[0])} ${n(q[1])}`).join('L')}Z`; } continue;
    }
    const lon = (v: number) => ((((v + p.turn[0] + 180) % 360) + 360) % 360) - 180; const parts: Lon[][] = [[]]; for (let i = 0; i < pts.length; i++) { const a = pts[i]!; const b = pts[i + 1]; parts[parts.length - 1]!.push([lon(a[0]), a[1]]); if (b && Math.abs(lon(b[0]) - lon(a[0])) > 180) { const side = lon(a[0]) > 0 ? 1 : -1; const f = (180 - Math.abs(lon(a[0]))) / Math.max(1e-9, 360 - Math.abs(lon(b[0]) - lon(a[0]))); const lat = a[1] + (b[1] - a[1]) * f; parts[parts.length - 1]!.push([side * 179.999, lat]); parts.push([[-side * 179.999, lat]]); } } if (closed && parts.length > 1) { const lastP = parts.pop()!; parts[0] = [...lastP, ...parts[0]!]; }
    for (const q of parts) { if (q.length < 2) continue; const e = closed && parts.length > 1 ? dense([...q, q[0]!]) : q; d += `M${e.map((c) => p.flat(c[0], c[1])).map((c) => `${n(c[0])} ${n(c[1])}`).join('L')}${closed ? 'Z' : ''}`; }
  }
  return d;
}
/** The projection scaled and placed so that the shapes fill a box. */
export function fit(p: Projection, shapes: Shape | Shape[], box: { x: number; y: number; width: number; height: number }, margin = 0): Projection {
  let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity]; for (const s of Array.isArray(shapes) ? shapes : [shapes]) for (const g of s.rings) for (const r of g) for (const q of r) { const c = p.at(q); if (!c) continue; x0 = Math.min(x0, c[0]); x1 = Math.max(x1, c[0]); y0 = Math.min(y0, c[1]); y1 = Math.max(y1, c[1]); } if (p.name === 'globe') { [x0, x1, y0, y1] = [p.x - p.scale, p.x + p.scale, p.y - p.scale, p.y + p.scale]; } const k = Math.min((box.width - 2 * margin) / (x1 - x0), (box.height - 2 * margin) / (y1 - y0)); p.scale *= k; p.x = box.x + box.width / 2 - ((x0 + x1) / 2 - p.x) * k; p.y = box.y + box.height / 2 - ((y0 + y1) / 2 - p.y) * k; return p;
}

// ---------------------------------------------------------------------------------------------- the world's shapes
// biome-ignore lint: file formats
type J = any;
/** Shapes from GeoJSON or TopoJSON, for borders of your own. */
export function readGeo(j: J, object?: string): Shape[] {
  if (j.type === 'Topology') { const t = j.transform; const arcs: Lon[][] = j.arcs.map((a: number[][]) => { let [x, y] = [0, 0]; return a.map((p) => { if (!t) return [p[0], p[1]] as Lon; x += p[0]!; y += p[1]!; return [x * t.scale[0] + t.translate[0], y * t.scale[1] + t.translate[1]] as Lon; }); }); const line = (ids: number[]): Lon[] => ids.flatMap((i, k) => { const a = i < 0 ? [...arcs[~i]!].reverse() : arcs[i]!; return k ? a.slice(1) : a; }); const go = (g: J): Shape[] => (g.type === 'GeometryCollection' ? g.geometries.flatMap(go) : g.type === 'Polygon' ? [{ type: 'area', name: g.properties?.name, id: g.id, rings: [g.arcs.map(line)] }] : g.type === 'MultiPolygon' ? [{ type: 'area', name: g.properties?.name, id: g.id, rings: g.arcs.map((p: number[][]) => p.map(line)) }] : g.type === 'LineString' ? [{ type: 'line', name: g.properties?.name, rings: [[line(g.arcs)]] }] : g.type === 'MultiLineString' ? [{ type: 'line', name: g.properties?.name, rings: [g.arcs.map(line)] }] : []); return go(j.objects[object ?? Object.keys(j.objects)[0]!]); }
  const one = (g: J, p: J): Shape[] => { const o = { name: p?.name ?? p?.NAME ?? p?.ADMIN, id: p?.iso_a3 ?? p?.id }; switch (g?.type) { case 'Polygon': return [{ type: 'area', ...o, rings: [g.coordinates] }]; case 'MultiPolygon': return [{ type: 'area', ...o, rings: g.coordinates }]; case 'LineString': return [{ type: 'line', ...o, rings: [[g.coordinates]] }]; case 'MultiLineString': return [{ type: 'line', ...o, rings: [g.coordinates] }]; case 'GeometryCollection': return g.geometries.flatMap((x: J) => one(x, p)); default: return []; } }; return j.type === 'FeatureCollection' ? j.features.flatMap((f: J) => one(f.geometry, f.properties)) : j.type === 'Feature' ? one(j.geometry, j.properties) : one(j, {});
}
let lands: Shape[] | null = null;
/** Every country, with its name. Antarctica is left out unless asked for. */
export function world(o: { antarctica?: boolean } = {}): Shape[] { lands ??= readGeo(WORLD, 'countries'); return o.antarctica ? lands : lands.filter((s) => s.name !== 'Antarctica'); }
export function country(name: string): Shape { const s = world({ antarctica: true }).find((c) => c.name?.toLowerCase() === name.toLowerCase()); if (!s) throw new Error(`no country named "${name}"; close: ${world().filter((c) => c.name!.toLowerCase().startsWith(name[0]!.toLowerCase())).map((c) => c.name).join(', ')}`); return s; }
/** Lines of longitude and latitude. */
export function graticule(step = 15): Shape { const l: Lon[][] = []; for (let x = -180; x < 180; x += step) l.push(Array.from({ length: 67 }, (_, i): Lon => [x, -82.5 + i * 2.5])); for (let y = -75; y <= 75; y += step) l.push(Array.from({ length: 145 }, (_, i): Lon => [-180 + i * 2.5, y])); return { type: 'line', rings: [l] }; }
const xyz = ([l, p]: Lon): [number, number, number] => [Math.cos(p * R) * Math.cos(l * R), Math.cos(p * R) * Math.sin(l * R), Math.sin(p * R)];
/** Kilometres over the ground. */
export function distance(a: Lon, b: Lon): number { const [u, v] = [xyz(a), xyz(b)]; return 6371.0088 * Math.atan2(Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]), u[0] * v[0] + u[1] * v[1] + u[2] * v[2]); }
/** A place part of the way along the shortest route. */
export function between(a: Lon, b: Lon, t: number): Lon { const [u, v] = [xyz(a), xyz(b)]; const w = distance(a, b) / 6371.0088; if (w < 1e-9) return a; const [p, q] = [Math.sin((1 - t) * w) / Math.sin(w), Math.sin(t * w) / Math.sin(w)]; const c = [0, 1, 2].map((i) => u[i]! * p + v[i]! * q) as [number, number, number]; return [Math.atan2(c[1], c[0]) / R, Math.atan2(c[2], Math.hypot(c[0], c[1])) / R]; }
/** The shortest route, from `from` to `to` of its length (0 to 1): animate `to` to draw it. */
export function greatCircle(a: Lon, b: Lon, from = 0, to = 1): Shape { const n = Math.max(2, Math.ceil((distance(a, b) * (to - from)) / 120)); return { type: 'line', rings: [[Array.from({ length: n + 1 }, (_, i) => between(a, b, from + ((to - from) * i) / n))]] }; }

// ------------------------------------------------------------------------------------------------------- the globe
/** A place on a globe of a radius: y up, longitude 0 towards +z. */
export function onGlobe([l, p]: Lon, r = 1): THREE.Vector3 { return new THREE.Vector3(Math.cos(p * R) * Math.sin(l * R), Math.sin(p * R), Math.cos(p * R) * Math.cos(l * R)).multiplyScalar(r); }
/** Countries as raised plates on a sphere, ready for any material. `high`: how far they stand out. */
export function globeLand(shapes: Shape[], r = 1, high = 0.008): THREE.BufferGeometry {
  const pos: number[] = []; const push = (p: THREE.Vector3) => pos.push(p.x, p.y, p.z); const top = r + high; const area = (g: Lon[]) => g.reduce((s, a, i) => { const b = g[(i + 1) % g.length]!; return s + a[0] * b[1] - b[0] * a[1]; }, 0);
  for (const s of shapes) for (const poly of s.rings) {
    // Triangles in degrees, cut small so they follow the ball.
    const clean = (g: Lon[]) => { let turn = 0; const flat = g.map((v, i): Lon => { if (i) { const d = v[0] - g[i - 1]![0]; if (d > 180) turn -= 360; else if (d < -180) turn += 360; } return [v[0] + turn, v[1]]; }); const q = dense(flat, 4); const [a, b] = [q[0]!, q[q.length - 1]!]; if (Math.hypot(a[0] - b[0], a[1] - b[1]) < 1e-6) q.pop(); return q; }; const outer = clean(poly[0]!); if (outer.length < 3) continue; const holes = poly.slice(1).map(clean).filter((h) => h.length > 2); if (area(outer) < 0) outer.reverse(); for (const h of holes) if (area(h) > 0) h.reverse(); const all = [...outer, ...holes.flat()]; const tri = THREE.ShapeUtils.triangulateShape(outer.map((q) => new THREE.Vector2(...q)), holes.map((h) => h.map((q) => new THREE.Vector2(...q)))); const cut = (a: Lon, b: Lon, c: Lon, deep: number) => { const l = [Math.hypot(a[0] - b[0], a[1] - b[1]), Math.hypot(b[0] - c[0], b[1] - c[1]), Math.hypot(c[0] - a[0], c[1] - a[1])]; const m = Math.max(...l); if (m < 5 || deep > 7) { push(onGlobe(a, top)); push(onGlobe(b, top)); push(onGlobe(c, top)); return; } const k = l.indexOf(m); const [p, q, o] = [[a, b, c], [b, c, a], [c, a, b]][k] as [Lon, Lon, Lon]; const h: Lon = [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2]; cut(p, h, o, deep + 1); cut(h, q, o, deep + 1); }; for (const t of tri) cut(all[t[0]!]!, all[t[1]!]!, all[t[2]!]!, 0);
    for (const g of [outer, ...holes]) for (let i = 0; i < g.length; i++) { const [a, b] = [g[i]!, g[(i + 1) % g.length]!]; const [p, q, u, v] = [onGlobe(a, top), onGlobe(b, top), onGlobe(a, r * 0.995), onGlobe(b, r * 0.995)]; push(p); push(u); push(q); push(q); push(u); push(v); }
  }
  const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.computeVertexNormals(); const [p, n] = [g.attributes.position!, g.attributes.normal!]; for (let i = 0; i < p.count; i++) { const l = Math.hypot(p.getX(i), p.getY(i), p.getZ(i)); const d = (p.getX(i) * n.getX(i) + p.getY(i) * n.getY(i) + p.getZ(i) * n.getZ(i)) / l; if (Math.abs(d) > 0.9) n.setXYZ(i, p.getX(i) / l, p.getY(i) / l, p.getZ(i) / l); } return g;
}
/** A flight over the globe: a tube that rises with the distance and comes down again. `to` draws it. */
export function globeRoute(a: Lon, b: Lon, o: { r?: number; high?: number; thick?: number; from?: number; to?: number } = {}): THREE.BufferGeometry { const r = o.r ?? 1; const w = distance(a, b) / 20015; const up = o.high ?? 0.02 + w * 0.5; const [f, t] = [o.from ?? 0, Math.max((o.from ?? 0) + 1e-3, o.to ?? 1)]; const n = 64; const pts = Array.from({ length: n + 1 }, (_, i) => { const k = f + ((t - f) * i) / n; return onGlobe(between(a, b, k), r * (1.01 + up * Math.sin(k * Math.PI) ** 0.8)); }); return new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts), n * 2, o.thick ?? 0.004, 10); }
