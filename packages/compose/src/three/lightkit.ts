/**
 * The gaffer's kit: real lamps from IES files, patterns in front of lamps (gobos), barn doors, glowing
 * panels with pictures on them, and lights that only touch what you tell them to.
 *
 *   scene.add(lamp({ ies: readIes(text), at: [0, 3, 0], aim: [0, 0, 0], kelvin: 3000 }));
 *   scene.add(lamp({ lumens: 4000, beam: 40, gobo: gobo('window'), at, aim }));
 *   const tv = panelLight({ width: 1.2, height: 0.7, nits: 900, picture }); scene.add(tv.object); // tv.update(sample)
 *   linkLights(scene, [{ light: rim, only: [actor] }, { light: key, except: [backdrop], specular: 0.3 }]);
 *
 * Intensities are photometric: candela, lumens and nits, 1 unit = 1 metre, divided by `scale` (default
 * 683) so that they sit beside a sun of about 4.
 */
import * as THREE from 'three';
import { lightColorFromKelvin } from './lights.ts';

const DEG = Math.PI / 180;
export type Vec = [number, number, number];

// ---------------------------------------------------------------------------------------------- IES

export interface LampProfile {
  /** Candela at an angle from straight down and around the lamp, degrees. */
  candela(down: number, around: number): number;
  /** Highest candela, all light it gives (from the table itself), and the angle that holds nearly all of it. */
  peak: number; lumens: number; reach: number;
  name: string;
}

/** Read an IESNA LM-63 photometric file (1986 to 2019), type C. */
export function readIes(text: string): LampProfile {
  const lines = text.replace(/\r\n?/g, '\n').split('\n'); const tilt = lines.findIndex((l) => /^\s*TILT\s*=/i.test(l)); if (tilt < 0) throw new Error('IES: no TILT line; is this a photometric file?');
  const name = (lines.find((l) => /^\[LUMINAIRE\]/i.test(l)) ?? lines.find((l) => /^\[LUMCAT\]/i.test(l)) ?? lines[1] ?? '').replace(/^\[\w+\]\s*/, '').trim(); const v = lines.slice(tilt + 1).join(' ').split(/[\s,]+/).filter(Boolean).map(Number); let at = 0; const next = () => { const x = v[at++]; if (x === undefined || !Number.isFinite(x)) throw new Error(`IES: number ${at} is missing or not a number`); return x; };
  if (/INCLUDE/i.test(lines[tilt]!)) { next(); const n = next(); at += n * 2; } next(); next(); const times = next(); const [nv, nh] = [next(), next()]; const type = next(); if (type !== 1) throw new Error('IES: only type C files (type 1) are supported; types A and B are for floodlight and car testing'); next(); next(); next(); next(); const ballast = next(); next(); next();
  const down = Array.from({ length: nv }, next); const around = Array.from({ length: nh }, next); const table = around.map(() => Array.from({ length: nv }, () => next() * times * ballast)); const last = around[nh - 1]!;
  const find = (a: number[], x: number): [number, number, number] => { if (x <= a[0]!) return [0, 0, 0]; if (x >= a[a.length - 1]!) return [a.length - 1, a.length - 1, 0]; let i = 0; while (a[i + 1]! < x) i++; return [i, i + 1, (x - a[i]!) / (a[i + 1]! - a[i]!)]; };
  const candela = (d: number, h: number) => {
    if (d < down[0]! - 1e-6 || d > down[nv - 1]! + 1e-6) return 0; let a = ((h % 360) + 360) % 360; if (last === 0 || nh === 1) a = 0; else if (last === 90) { a %= 180; if (a > 90) a = 180 - a; } else if (last === 180) { if (a > 180) a = 360 - a; } else if (around[0] === 90) { a = a > 270 ? 540 - a : a < 90 ? 180 - a : a; }
    const [i, j, f] = find(down, d); const [k, l, g] = find(around, a); return (table[k]![i]! * (1 - f) + table[k]![j]! * f) * (1 - g) + (table[l]![i]! * (1 - f) + table[l]![j]! * f) * g;
  };
  // Add up over the sphere: this is the light the lamp really gives, whatever the header claims.
  const ring = (d: number) => { let s = 0; for (let h = 0; h < 360; h += 10) s += candela(d, h + 5); return (s / 36) * 2 * Math.PI * Math.sin(d * DEG); }; const all: number[] = [0]; for (let d = 0.25; d < 180; d += 0.5) all.push(all[all.length - 1]! + ring(d) * 0.5 * DEG); const lumens = all[all.length - 1]!; const reach = all.findIndex((x) => x > lumens * 0.985) / 2;
  return { candela, peak: Math.max(...table.flat()), lumens, reach, name };
}

// -------------------------------------------------------------------------------------------- gobos

/** A pattern in front of a lamp: x and y from -1 to 1 across the beam, result 0 dark to 1 clear, or a colour. */
export type Gobo = (x: number, y: number) => number | [number, number, number];
export type GoboName = 'window' | 'blinds' | 'leaves' | 'breakup' | 'slot' | 'stars' | 'water';

const hash = (x: number, y: number) => { let n = Math.imul(Math.floor(x), 374761393) ^ Math.imul(Math.floor(y), 668265263); n = Math.imul(n ^ (n >>> 13), 1274126177); return ((n ^ (n >>> 16)) >>> 0) / 4294967296; };
const noise = (x: number, y: number) => { const [i, j] = [Math.floor(x), Math.floor(y)]; const s = (t: number) => t * t * (3 - 2 * t); const [u, v] = [s(x - i), s(y - j)]; return (hash(i, j) * (1 - u) + hash(i + 1, j) * u) * (1 - v) + (hash(i, j + 1) * (1 - u) + hash(i + 1, j + 1) * u) * v; };
const fbm = (x: number, y: number) => noise(x, y) * 0.5 + noise(x * 2.1 + 5, y * 2.1) * 0.27 + noise(x * 4.3, y * 4.3 + 9) * 0.15 + noise(x * 8.9, y * 8.9) * 0.08;
const step = (a: number, b: number, x: number) => { const t = Math.max(0, Math.min(1, (x - a) / (b - a))); return t * t * (3 - 2 * t); };

/** Stock patterns. `soft` 0 is in focus, 1 far out of focus. `scale` 2 makes the pattern twice as large. */
export function gobo(name: GoboName, o: { soft?: number; scale?: number; seed?: number; turn?: number } = {}): Gobo {
  const soft = 0.012 + (o.soft ?? 0.15) * 0.16; const k = 1 / (o.scale ?? 1); const s = (o.seed ?? 1) * 17.3; const [c, d] = [Math.cos((o.turn ?? 0) * DEG), Math.sin((o.turn ?? 0) * DEG)]; const inside = (v: number, half: number) => 1 - step(half - soft, half + soft, Math.abs(v));
  const make: Record<GoboName, (x: number, y: number) => number> = {
    window: (x, y) => { const frame = inside(x, 0.62) * inside(y, 0.82); const bar = (v: number, at: number, w: number) => step(w - soft, w + soft, Math.abs(v - at)); return frame * bar(x, 0, 0.035) * bar(y, 0.27, 0.03) * bar(y, -0.27, 0.03); },
    blinds: (x, y) => { const p = y * 6.5; const f = p - Math.floor(p); return inside(x, 0.8) * inside(y, 0.85) * step(0.5 - soft * 5, 0.5 + soft * 5, 0.5 + 0.5 * Math.cos((f - 0.5) * 2 * Math.PI) + 0.08) * (Math.abs(Math.abs(x) - 0.45) < 0.012 + soft * 0.2 ? 0.55 : 1); },
    leaves: (x, y) => { let v = 1; for (let i = 0; i < 3; i++) { const n = 5 + i * 2.6; const [px, py] = [x * n + s + i * 31, y * n + i * 17]; for (let a = -1; a <= 1; a++) for (let b = -1; b <= 1; b++) { const [cx, cy] = [Math.floor(px) + a, Math.floor(py) + b]; if (hash(cx + 7, cy) < 0.28) continue; const t = hash(cx, cy) * 6.28; const [ux, uy] = [px - cx - hash(cx, cy + 3), py - cy - hash(cx + 3, cy)]; const [lx, ly] = [ux * Math.cos(t) + uy * Math.sin(t), -ux * Math.sin(t) + uy * Math.cos(t)]; const w = 0.24 * Math.sqrt(Math.max(0, 1 - (lx / 0.62) ** 2)) * (1 - 0.35 * (lx / 0.62)); v *= step(-soft * n * 0.5, soft * n * 0.5, Math.abs(ly) - w + (Math.abs(lx) > 0.62 ? 1 : 0)); } } return 0.05 + 0.95 * v; },
    breakup: (x, y) => step(0.5 - soft * 1.6, 0.5 + soft * 1.6, fbm(x * 2.6 + s, y * 2.6 + s)), slot: (x, y) => inside(y, 0.09) * inside(x, 0.95),
    stars: (x, y) => { let v = 0; const [px, py] = [x * 6 + s, y * 6]; for (let a = -1; a <= 1; a++) for (let b = -1; b <= 1; b++) { const [cx, cy] = [Math.floor(px) + a, Math.floor(py) + b]; if (hash(cx, cy) < 0.45) continue; const r = Math.hypot(px - cx - 0.2 - 0.6 * hash(cx + 9, cy), py - cy - 0.2 - 0.6 * hash(cx, cy + 9)); v = Math.max(v, 1 - step(0.07, 0.07 + soft * 5, r)); } return v; },
    water: (x, y) => { let v = 0; for (let i = 0; i < 2; i++) { const [px, py] = [x * (3 + i * 2) + s + fbm(y * 3, x * 3) * 0.9, y * (3 + i * 2) + fbm(x * 3 + 7, y * 3) * 0.9]; let [a, b] = [9, 9]; for (let p = -1; p <= 1; p++) for (let q = -1; q <= 1; q++) { const [cx, cy] = [Math.floor(px) + p, Math.floor(py) + q]; const r = Math.hypot(px - cx - hash(cx, cy), py - cy - hash(cx + 5, cy)); if (r < a) { b = a; a = r; } else b = Math.min(b, r); } v += (1 - step(0, 0.16 + soft, b - a)) * (i ? 0.45 : 0.75); } return 0.12 + 0.88 * Math.min(1, v); },
  };
  return (x, y) => make[name]((x * c - y * d) * k, (x * d + y * c) * k);
}

/** A gobo from a picture: draws the picture across the beam, in colour. */
export function goboImage(p: { width: number; height: number; data: ArrayLike<number> }): Gobo { return (x, y) => { const i = (Math.max(0, Math.min(p.height - 1, Math.floor((0.5 - y / 2) * p.height))) * p.width + Math.max(0, Math.min(p.width - 1, Math.floor((0.5 + x / 2) * p.width)))) * 4; const g = (v: number) => (v / 255) ** 2.2; return [g(p.data[i]!), g(p.data[i + 1]!), g(p.data[i + 2]!)]; }; }

// --------------------------------------------------------------------------------------------- lamp

export interface LampOptions {
  at: Vec; aim: Vec;
  /** Total light. With an IES profile the file decides, and this overrides it. */
  lumens?: number;
  ies?: LampProfile;
  /** Full angle of the beam, degrees, without a profile. Default 50. */
  beam?: number;
  /** 0 a hard edge, 1 fades from the middle. Default 0.35. */
  edge?: number;
  kelvin?: number; color?: THREE.ColorRepresentation; gobo?: Gobo;
  /** Barn doors: degrees from the middle at which each side cuts: left, right, top, bottom. */
  doors?: [number, number, number, number];
  /** Radius of the bulb or lens, metres: softens shadows. Default 0.04. */
  size?: number;
  /** Turn the lamp about its own axis, degrees. */
  turn?: number;
  shadows?: boolean | number; scale?: number;
  /** Side of the beam picture. Default 512; 1024 for a sharp gobo. */
  detail?: number;
}

/** A lamp with a real light distribution. The whole beam is one picture that the light projects. */
export function lamp(o: LampOptions): THREE.SpotLight {
  const beam = (o.beam ?? 50) / 2; const half = Math.min(82, o.ies ? Math.max(4, o.ies.reach + 2) : beam); const tan = Math.tan(half * DEG); const n = o.detail ?? 512; const data = new Float32Array(n * n * 3); const edge = o.edge ?? 0.35; let peak = 0; let sum = 0; let mean = 0; let solid = 0; const t = (o.turn ?? 0) * DEG; const cut = o.doors;
  for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) {
    const [u, v] = [((i + 0.5) / n) * 2 - 1, ((j + 0.5) / n) * 2 - 1]; const [x, y] = [u * tan, v * tan]; const r2 = 1 + x * x + y * y; const off = Math.atan(Math.hypot(x, y)) / DEG; const [a, b] = [u * Math.cos(t) + v * Math.sin(t), -u * Math.sin(t) + v * Math.cos(t)]; let k = o.ies ? o.ies.candela(off, Math.atan2(b, a) / DEG) : 1 - step(beam * (1 - edge), beam, off); if (off > half) k = 0;
    if (cut) { const [ax, ay] = [Math.atan(a * tan) / DEG, Math.atan(b * tan) / DEG]; k *= step(-cut[0] - 1, -cut[0] + 1, ax) * (1 - step(cut[1] - 1, cut[1] + 1, ax)) * (1 - step(cut[2] - 1, cut[2] + 1, ay)) * step(-cut[3] - 1, -cut[3] + 1, ay); }
    const w = (2 * tan / n) ** 2 / r2 ** 1.5; sum += k * w; const g = o.gobo ? o.gobo(a, b) : 1; const [r, gg, bb] = typeof g === 'number' ? [g, g, g] : g; const at = (j * n + i) * 3; data.set([k * r, k * gg, k * bb], at); peak = Math.max(peak, k * r, k * gg, k * bb); mean += k * ((r + gg + bb) / 3) * w; if (off <= half) solid += w;
  }
  // A gobo or a door takes light away; the lamp behind it gives what it gave before.
  const lumens = o.lumens ?? o.ies?.lumens ?? 1000; const candela = o.ies && o.lumens === undefined ? 1 : lumens / Math.max(1e-9, sum); const px = new Uint16Array(n * n * 4); for (let i = 0; i < n * n; i++) { for (let c = 0; c < 3; c++) px[i * 4 + c] = THREE.DataUtils.toHalfFloat(data[i * 3 + c]! / (peak || 1)); px[i * 4 + 3] = 15360; } const map = new THREE.DataTexture(px, n, n, THREE.RGBAFormat, THREE.HalfFloatType); map.minFilter = map.magFilter = THREE.LinearFilter; map.colorSpace = THREE.NoColorSpace; map.needsUpdate = true;
  const color = lightColorFromKelvin(o.kelvin ?? 5600, o.color); const s = new THREE.SpotLight(color, (peak * candela) / (o.scale ?? 683) * Math.PI, 0, Math.min(89, half) * DEG, 0, 2); s.map = map; s.position.set(...o.at); s.target.position.set(...o.aim); s.add(s.target); s.target.position.sub(s.position); s.castShadow = o.shadows !== false; s.shadow.mapSize.setScalar(typeof o.shadows === 'number' ? o.shadows : 1024); s.shadow.bias = -0.00003; s.shadow.normalBias = 0.012; s.shadow.camera.near = 0.05; s.shadow.camera.far = 200; s.name = o.ies?.name || 'lamp'; if ((o.size ?? 0.04) > 0) s.userData.kinemaSoftRadius = o.size ?? 0.04;
  s.userData.kinemaMean = solid > 0 && peak > 0 ? mean / solid / peak : 1; return s;
}

// -------------------------------------------------------------------------------------------- panel

export interface PanelOptions {
  width: number; height: number; at?: Vec; aim?: Vec;
  /** Brightness of the surface: a laptop 400, a television 900, a softbox 5000 nits. */
  nits: number; kelvin?: number; color?: THREE.ColorRepresentation;
  /** What it shows, as linear colours: u from the left, v from the top. It colours the light. */
  picture?: (u: number, v: number) => [number, number, number];
  /** Lights drawn per sample. 4 suits 12 or more samples; 9 for few samples. */
  lights?: number; shadows?: boolean; scale?: number; visible?: boolean;
}

/**
 * A glowing rectangle that lights like one: soft shadows, light that falls off to the side, and the
 * colours of its own picture. Each sample of the frame uses other points of the panel.
 *
 * With `bounceLight`, glossy things already mirror the panel: give its lights `specular: 0` in `linkLights`.
 */
export function panelLight(o: PanelOptions): { object: THREE.Group; update(sample: number): void; lights: THREE.SpotLight[] } {
  const object = new THREE.Group(); object.name = 'panel'; const count = o.lights ?? 4; const base = lightColorFromKelvin(o.kelvin ?? 6500, o.color); const show = o.picture ?? (() => [1, 1, 1] as [number, number, number]); const scale = o.scale ?? 683; const n = 256; const tex = new Uint16Array(n * n * 4); for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) tex.set([...show((i + 0.5) / n, 1 - (j + 0.5) / n).map((v) => THREE.DataUtils.toHalfFloat(v)), 15360], (j * n + i) * 4); const pic = new THREE.DataTexture(tex, n, n, THREE.RGBAFormat, THREE.HalfFloatType); pic.minFilter = pic.magFilter = THREE.LinearFilter; pic.needsUpdate = true;
  const nits = (o.nits / scale) * Math.PI; const glow = new THREE.MeshStandardMaterial({ color: 0, emissive: base, emissiveMap: pic, emissiveIntensity: nits / Math.PI, roughness: 1 }); const face = new THREE.Mesh(new THREE.PlaneGeometry(o.width, o.height), glow); face.name = 'panel_face'; face.castShadow = false; face.userData.kinemaLampFace = true; face.visible = o.visible !== false; object.add(face);
  // A flat glowing surface is dimmer to the side by the cosine of the angle. The beam picture holds that.
  const half = 80; const tan = Math.tan(half * DEG); const m = 256; const px = new Uint16Array(m * m * 4); for (let j = 0; j < m; j++) for (let i = 0; i < m; i++) { const [x, y] = [(((i + 0.5) / m) * 2 - 1) * tan, (((j + 0.5) / m) * 2 - 1) * tan]; const c = 1 / Math.sqrt(1 + x * x + y * y); const h = THREE.DataUtils.toHalfFloat(c < Math.cos(half * DEG) ? 0 : c); px.set([h, h, h, 15360], (j * m + i) * 4); } const falloff = new THREE.DataTexture(px, m, m, THREE.RGBAFormat, THREE.HalfFloatType); falloff.minFilter = falloff.magFilter = THREE.LinearFilter; falloff.needsUpdate = true;
  const lights = Array.from({ length: count }, () => { const s = new THREE.SpotLight(0xffffff, 0, 0, half * DEG, 0, 2); s.map = falloff; s.castShadow = o.shadows !== false; s.shadow.mapSize.setScalar(1024); s.shadow.bias = -0.00004; s.shadow.normalBias = 0.015; s.shadow.camera.near = 0.08; s.shadow.camera.far = 200; s.userData.kinemaMean = 0.5; s.add(s.target); object.add(s); return s; });
  const update = (sample: number) => { const i = Math.max(0, sample); lights.forEach((l, k) => { const q = i * count + k; const [u, v] = [(0.5 + (q + 1) * 0.7548776662466927) % 1, (0.5 + (q + 1) * 0.5698402909980532) % 1]; l.position.set((u - 0.5) * o.width, (0.5 - v) * o.height, 0.002); l.target.position.set(0, 0, 1); const [r, g, b] = show(u, v); l.color.setRGB(r * base.r, g * base.g, b * base.b); l.intensity = (nits * o.width * o.height) / count; l.updateMatrixWorld(true); }); };
  if (o.at) object.position.set(...o.at); if (o.aim) object.lookAt(...o.aim); update(0); return { object, update, lights };
}

// ------------------------------------------------------------------------------------------ linking

export interface LightLink { light: THREE.Light; /** Objects it lights; everything else stays untouched. */ only?: THREE.Object3D[]; /** Objects it skips. */ except?: THREE.Object3D[]; /** Strength of its matt light and of its highlights, 1 is normal. */ diffuse?: number; specular?: number }

const KINDS = [['Point', 'NUM_POINT_LIGHTS', 'isPointLight'], ['Spot', 'NUM_SPOT_LIGHTS', 'isSpotLight'], ['Sun', 'NUM_SUN_LIGHTS', 'isSunLight'], ['Directional', 'NUM_DIR_LIGHTS', 'isDirectionalLight']] as const;

/** Say which lights touch which objects, and how much shine each gives. Call again after adding objects or lights. */
export function linkLights(scene: THREE.Scene, links: LightLink[]): void {
  scene.updateMatrixWorld(true); const all: THREE.Light[] = []; scene.traverseVisible((x) => { if ((x as THREE.Light).isLight) all.push(x as THREE.Light); }); const map = (l: THREE.Light) => ((l as THREE.SpotLight).map ? 1 : 0); all.sort((a, b) => (b.castShadow ? 2 : 0) - (a.castShadow ? 2 : 0) + map(b) - map(a)); // three.js numbers its lights in this order
  const within = (o: THREE.Object3D, set: THREE.Object3D[]) => { for (let p: THREE.Object3D | null = o; p; p = p.parent) if (set.includes(p)) return true; return false; }; const of = KINDS.map(([, , flag]) => all.filter((l) => (l as unknown as Record<string, boolean>)[flag])); const done = new Map<THREE.Material, Record<string, { value: THREE.Vector2[] }>>();
  scene.traverse((x) => {
    const mesh = x as THREE.Mesh; if (!mesh.isMesh) return; const values = of.map((list) => list.map((l) => { const k = links.find((q) => q.light === l); if (!k) return new THREE.Vector2(1, 1); const on = (k.only ? within(mesh, k.only) : true) && !(k.except && within(mesh, k.except)) ? 1 : 0; return new THREE.Vector2(on * (k.diffuse ?? 1), on * (k.specular ?? 1)); }));
    for (const m of Array.isArray(mesh.material) ? mesh.material : [mesh.material]) { if (!(m instanceof THREE.MeshStandardMaterial) || done.has(m)) continue; const u = Object.fromEntries(KINDS.map(([k], i) => [`uLink${k}`, { value: values[i]! }])); done.set(m, u); patchLinks(m, u); }
    const uniforms = (Array.isArray(mesh.material) ? mesh.material : [mesh.material]).map((m) => [m, done.get(m)] as const).filter((q) => q[1]); if (!uniforms.length) return; const before = mesh.userData.kinemaLinkBefore as typeof mesh.onBeforeRender | undefined ?? mesh.onBeforeRender; mesh.userData.kinemaLinkBefore = before;
    // Objects may share a material: each brings its own table when it is drawn.
    mesh.onBeforeRender = function (...a) { before.apply(this, a); for (const [m, u] of uniforms) { KINDS.forEach(([k], i) => { u![`uLink${k}`]!.value = values[i]!; }); (m as THREE.ShaderMaterial).uniformsNeedUpdate = true; } };
  });
}

function patchLinks(m: THREE.MeshStandardMaterial, u: Record<string, { value: THREE.Vector2[] }>): void {
  const held = m.userData.kinemaLinks as typeof u | undefined; if (held) { Object.assign(held, u); for (const k of Object.keys(u)) held[k]!.value = u[k]!.value; return; } m.userData.kinemaLinks = u; const before = m.onBeforeCompile; const key = m.customProgramCacheKey();
  m.onBeforeCompile = (s, r) => {
    before?.call(m, s, r); Object.assign(s.uniforms, u); s.fragmentShader = s.fragmentShader.replace('#include <common>', `#include <common>\n${KINDS.map(([k, n]) => `#if ${n} > 0\nuniform vec2 uLink${k}[ ${n} ];\n#endif`).join('\n')}`); let chunk = s.fragmentShader.includes('#include <lights_fragment_begin>') ? THREE.ShaderChunk.lights_fragment_begin : null; const whole = chunk === null; if (whole) chunk = s.fragmentShader;
    for (const [k] of KINDS) { const at = chunk!.indexOf(`get${k}LightInfo( `); const call = chunk!.indexOf('RE_Direct( directLight,', at); const end = chunk!.indexOf(';', call); if (at < 0 || call < 0) continue; chunk = `${chunk!.slice(0, call)}{ vec3 linkD = reflectedLight.directDiffuse, linkS = reflectedLight.directSpecular; ${chunk!.slice(call, end + 1)} vec2 linkW = uLink${k}[ i ]; reflectedLight.directDiffuse = mix( linkD, reflectedLight.directDiffuse, linkW.x ); reflectedLight.directSpecular = mix( linkS, reflectedLight.directSpecular, linkW.y ); }${chunk!.slice(end + 1)}`; }
    s.fragmentShader = whole ? chunk! : s.fragmentShader.replace('#include <lights_fragment_begin>', chunk!);
  };
  m.customProgramCacheKey = () => `${key}|links`; m.needsUpdate = true;
}
