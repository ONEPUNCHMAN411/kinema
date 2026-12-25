/**
 * <FilmCanvas>: the same scene code as <CineCanvas>, drawn by following light instead of by game-style
 * drawing. Water bends and focuses light, glass and smoke are real, fire lights what is around it.
 *
 *   <FilmCanvas samples={256} setup={(scene, renderer, camera) => ...} update={({ frame }) => ...} />
 *
 * It needs a browser with WebGPU and a graphics card. Work with 32 samples, finish with 256 or more.
 */
import { useLayoutEffect, useRef } from 'react';
import * as THREE from 'three';
import { asFailure, continueRender, delayRender, failRender } from '../../async/delay.ts';
import { useSpeed } from '../../components/TimeRemap.tsx';
import { useFrame, useVideoConfig } from '../../context.ts';
import { reportCamera } from '../../runtime/motion.ts';
import { byHand, handLens } from '../../edit/hands.ts';
import { isAudioPass, store, type Stage } from '../../runtime/store.ts';
import type { CineContext, CineLens } from '../CineCanvas.tsx';
import { Finisher, resolveFinish, type FinishSettings } from '../finish.ts';
import { skyEnvironment } from '../ocean.ts';
import { FilmAir } from './air.ts';
import { sceneCost } from '../tune.ts';
import { skyLight, type SkyState } from '../sky.ts';
import { handedOver } from '../usd.ts';
import { Cryptomatte, readTopDown } from '../passes.ts';
import { FilmTracer, nextOf, type FilmPicture } from './film.ts';
import { keep, packetName } from './packet.ts';
import { filmCover, filmLayers, filmWants } from './layers.ts';

export interface FilmCanvasProps {
  /** Paths of light for each pixel. Default 128. */
  samples?: number;
  shutter?: number;
  /** Moments the exposure is made of, for things placed by `update`. Default 8; 24 for things that fly past fast, or their blur shows steps. */
  moments?: number;
  /** Times a path may be turned by surfaces. Default 8; light through glass and foam goes on longer. */
  bounces?: number;
  /** Photons a sample for light focused by water and glass. 0 turns caustics off. Default 262144. */
  photons?: number;
  /** Metres within which photons are averaged. Default: a two-hundredth of what bends the light. */
  spread?: number;
  /** Brightest single path once light has been scattered: lower for less noise. Default 30. */
  clamp?: number;
  /** Grain left in after cleaning, 0 to 1; false leaves the picture as traced. Default 0. */
  clean?: number | false;
  /** No picture is used larger than this. Left out, each is used at its own size, as far as it is seen. */
  textureSize?: number;
  /** Megabytes of the card pictures may take. Only the parts that are seen are loaded; past this the finest go. Default 1024. */
  textures?: number;
  /** Colour behind the scene. Left out, the surroundings show; `none` leaves it see-through, for putting things into real footage. */
  background?: string;
  /** Light from all around: an equirectangular picture or a cube, in scene-linear light. */
  surroundings?: THREE.Texture; strength?: number;
  /** The real sky: blue air, clouds, its sun (unless the scene has its own DirectionalLight), and haze over distance. */
  sky?: (frame: number) => SkyState;
  /** A picture of your own behind everything, in scene-linear light with no limit: `width x height` pixels, four floats each, the bottom row first. It is what the camera sees past the scene; what lights the scene is still `surroundings`. */
  behind?: (camera: THREE.PerspectiveCamera, frame: number, width: number, height: number) => Float32Array;
  setup: (scene: THREE.Scene, renderer: THREE.WebGLRenderer, camera: THREE.PerspectiveCamera) => void;
  prepare?: (frame: number) => Promise<void>;
  update: (ctx: CineContext) => void;
  /** `bend` is the `k1` of a camera from `kin footage camera`: straight lines curve as they do in that footage. */
  lens?: (frame: number) => CineLens & { bend?: number };
  post?: (frame: number) => Partial<FinishSettings>;
  /** Sets the exposure from the picture as a camera's meter does: 1 puts the middle of it at middle grey, 0.4 keeps a night a night. What it chose is printed; put that number in `post` to hold it through a shot. */
  meter?: number;
  /** Megabytes of the card a picture may take; a larger one is made in pieces and joined. Default 1024. */
  memory?: number;
}

interface Live { stage?: Stage; renderer: THREE.WebGLRenderer; scene: THREE.Scene; camera: THREE.PerspectiveCamera; finisher: Finisher; tracer: Promise<FilmTracer>; turn: number; env: string; w: number; h: number; tex: THREE.DataTexture; air?: FilmAir; cut?: { rts: THREE.WebGLRenderTarget[]; mat: THREE.ShaderMaterial; scene: THREE.Scene; tex: THREE.DataTexture; cast: THREE.DataTexture; none: THREE.DataTexture } }

/** The surroundings as floats, rows from the top down, with the plain ambient light added. */
function around(renderer: THREE.WebGLRenderer, map: THREE.Texture | null, strength: number, amb: { sky: THREE.Color; ground: THREE.Color }, w: number): { width: number; height: number; data: Float32Array } {
  const h = w / 2; const cube = (map as THREE.CubeTexture | null)?.isCubeTexture === true; const t = new THREE.WebGLRenderTarget(w, h, { type: THREE.FloatType, colorSpace: THREE.NoColorSpace, depthBuffer: false });
  const m = new THREE.ShaderMaterial({ depthTest: false, depthWrite: false, toneMapped: false, uniforms: { map: { value: map }, k: { value: map ? strength : 0 }, up: { value: amb.sky }, down: { value: amb.ground } }, vertexShader: 'varying vec2 v; void main() { v = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }',
    fragmentShader: `varying vec2 v; uniform float k; uniform vec3 up, down; uniform ${cube ? 'samplerCube' : 'sampler2D'} map; void main() { float p = (v.x - 0.5) * 6.28318530718; float t = v.y * 3.14159265359; vec3 d = vec3(sin(t) * cos(p), cos(t), sin(t) * sin(p)); vec3 c = k > 0.0 ? ${cube ? 'textureLod(map, vec3(-d.x, d.yz), 0.0).rgb' : 'textureLod(map, vec2(v.x, 1.0 - v.y), 0.0).rgb'} * k : vec3(0.0); gl_FragColor = vec4(c + mix(down, up, 0.5 + 0.5 * d.y) / 3.14159265359, 1.0); }` });
  const q = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), m); q.frustumCulled = false; const s = new THREE.Scene(); s.add(q); const was = renderer.getRenderTarget(); renderer.setRenderTarget(t); renderer.render(s, new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1)); const data = new Float32Array(w * h * 4); renderer.readRenderTargetPixels(t, 0, 0, w, h, data); renderer.setRenderTarget(was); t.dispose(); m.dispose(); return { width: w, height: h, data };
}

const plain = new WeakMap<THREE.Material, THREE.MeshLambertMaterial>();
/** The scene in plain shading: its own colours, one lamp at the camera and one from above. What only the film renderer knows (gases, sprays) is not there. */
function drawDraft(renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.PerspectiveCamera): void {
  const undo: Array<() => void> = []; const swap = (m: THREE.Material): THREE.Material => { const s = m as THREE.MeshPhysicalMaterial; const clear = (s.transmission ?? 0) > 0.5; const glow = s.emissive && s.emissiveIntensity > 0 ? s.emissive.clone().multiplyScalar(Math.min(1, s.emissiveIntensity)) : new THREE.Color(0); let q = plain.get(m); if (q) { q.emissive.copy(glow); if (s.color) q.color.copy(s.color); return q; } q = new THREE.MeshLambertMaterial({ color: s.color ?? 0x888888, map: s.map ?? null, emissive: glow, emissiveMap: s.emissiveMap ?? null, side: s.side, vertexColors: s.vertexColors, transparent: clear, opacity: clear ? 0.3 : 1, depthWrite: !clear }); plain.set(m, q); return q; };
  scene.traverse((o) => { if ((o as THREE.Light).isLight && o.visible) { o.visible = false; undo.push(() => { o.visible = true; }); } const m = o as THREE.Mesh; if (m.isMesh && m.material) { const was = m.material; m.material = Array.isArray(was) ? was.map(swap) : swap(was); undo.push(() => { m.material = was; }); } });
  const back = scene.background; const sun = new THREE.DirectionalLight(0xffffff, 1.6); const all = new THREE.HemisphereLight(0xcfe0ff, 0x6b5a48, 1.7); sun.position.copy(camera.position).add(new THREE.Vector3(0.4, 1, 0.3)); sun.target.position.copy(camera.position); scene.add(sun, sun.target, all); scene.background = new THREE.Color(0x8fa6bd); renderer.setRenderTarget(null); renderer.render(scene, camera);
  scene.background = back; scene.remove(sun, sun.target, all); for (const f of undo) f(); if (renderer.getContext().isContextLost()) throw new Error('the card took its picture away: a crash of the page');
}

export function FilmCanvas(props: FilmCanvasProps) {
  const frame = useFrame(); const speed = useSpeed(); const { width, height, fps } = useVideoConfig(); const host = useRef<HTMLDivElement>(null); const live = useRef<Live | null>(null); const latest = useRef(props); latest.current = props;
  useLayoutEffect(() => {
    const el = host.current; if (el === null) return; const k = store.preview?.scale ?? 1; const [w, h] = [Math.max(8, Math.round(width * k)), Math.max(8, Math.round(height * k))];
    const renderer = new THREE.WebGLRenderer({ antialias: false, alpha: true, preserveDrawingBuffer: true, powerPreference: 'high-performance' }); renderer.setPixelRatio(1); renderer.setSize(w, h, false); renderer.toneMapping = THREE.NoToneMapping; renderer.domElement.style.cssText = `width:${width}px;height:${height}px;display:block`; el.appendChild(renderer.domElement);
    const scene = new THREE.Scene(); const camera = new THREE.PerspectiveCamera(35, width / height, 0.1, 6000); latest.current.setup(scene, renderer, camera); const tex = new THREE.DataTexture(new Float32Array(w * h * 4), w, h, THREE.RGBAFormat, THREE.FloatType);
    live.current = { renderer, scene, camera, finisher: new Finisher(renderer, w, h), tracer: FilmTracer.create(), turn: 0, env: '', w, h, tex }; const stage: Stage = { scene, camera, canvas: renderer.domElement, frame, fps, film: true, samples: latest.current.samples ?? 128, cost: () => sceneCost(scene, camera, height) }; live.current.stage = stage; store.stages.add(stage); live.current.tracer.catch(() => {});
    return () => { store.stages.delete(stage); const l = live.current; live.current = null; l?.air?.dispose(); l?.cut?.rts.forEach((x) => x.dispose()); l?.cut?.mat.dispose(); l?.cut?.tex.dispose(); l?.cut?.cast.dispose(); l?.cut?.none.dispose(); void l?.tracer.then((t) => t.dispose(), () => {}); l?.finisher.dispose(); renderer.dispose(); renderer.domElement.remove(); };
  }, [width, height]);

  useLayoutEffect(() => {
    const l = live.current; if (l === null || isAudioPass()) return; const p = latest.current; if (l.stage) l.stage.frame = frame; const turn = ++l.turn; const held = delayRender(`film frame ${frame}`, { timeoutInMilliseconds: 60 * 60 * 1000 }); const gone = () => live.current !== l || l.turn !== turn;
    const run = async () => {
      await p.prepare?.(frame); if (store.tune?.draft) { if (gone()) return; p.update({ scene: l.scene, camera: l.camera, renderer: l.renderer, frame, baseFrame: frame, sample: 0, fps, width, height }); byHand(l.scene, l.camera, frame / fps); l.camera.updateProjectionMatrix(); l.camera.updateMatrixWorld(); drawDraft(l.renderer, l.scene, l.camera); return; } const t = await l.tracer; if (gone()) return; const { scene, camera, renderer } = l; const n = Math.max(1, store.preview?.samples ?? store.tune?.samples ?? p.samples ?? 128); const open = ((p.shutter ?? 180) / 360) * speed; const parts = Math.min(n, open > 0 ? Math.max(1, Math.round(p.moments ?? 8)) : 1); const pose = (f: number, sample: number) => { p.update({ scene, camera, renderer, frame: f, baseFrame: frame, sample, fps, width, height }); byHand(scene, camera, f / fps); camera.updateProjectionMatrix(); camera.updateMatrixWorld(); };
      const start = performance.now(); pose(frame, -1); const look = new THREE.Vector3(0, 0, -3).applyQuaternion(camera.quaternion).add(camera.position); reportCamera({ eye: [camera.position.x, camera.position.y, camera.position.z], look: [look.x, look.y, look.z], fov: camera.fov }); if (handedOver(scene, camera, frame, fps, p.lens?.(frame))) return;
      const half = (open / fps) * 0.5; const ask = new Set(store.preview === null ? store.exr : []); const matte = ask.has('crypto') ? new Cryptomatte(l.w, l.h) : null; t.wants = filmWants(ask, matte, p.background === 'none' || p.behind !== undefined); if (t.wants.motion) { pose(frame + speed, -1); t.next = nextOf(scene, camera, 1 / fps); pose(frame, -1); } else t.next = null; camera.updateMatrixWorld(); t.eye = { at: new THREE.Vector3().setFromMatrixPosition(camera.matrixWorld), pixel: (2 * Math.tan(((camera.getEffectiveFOV() / 2) * Math.PI) / 180)) / l.h, cone: new THREE.Frustum().setFromProjectionMatrix(new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse)) }; const state = p.sky?.(frame); if (state) { let own = false; scene.traverseVisible((o) => { if ((o as THREE.DirectionalLight).isDirectionalLight && o.name !== 'sun of the sky') own = true; }); let sun = scene.getObjectByName('sun of the sky') as THREE.DirectionalLight | undefined; if (!own) { if (!sun) { sun = new THREE.DirectionalLight(); sun.name = 'sun of the sky'; scene.add(sun, sun.target); } const k = skyLight(state); sun.color.copy(k.sun); sun.intensity = k.sunIntensity * (p.strength ?? 1); sun.position.copy(k.direction).multiplyScalar(1000); sun.updateMatrixWorld(); sun.target.updateMatrixWorld(); } const [m, z] = [state.metres ?? 1, state.haze ?? 1]; const fog = state.fog?.density ?? 0; t.air = [5.8e-6 * m + 8.4e-6 * z * m + fog, 13.6e-6 * m + 8.4e-6 * z * m + fog, 33.1e-6 * m + 8.4e-6 * z * m + fog, (state.fog ? state.fog.height ?? 200 : 3000) / m]; } else t.air = [0, 0, 0, 0];
      const from_ = store.film === 'traced' ? keep() : null; const made = from_ ? await from_.get(`${packetName(frame)}.light.json`) : null; const told = made ? (JSON.parse(new TextDecoder().decode(made)) as Parameters<FilmTracer['traced']>[0]) : null; if (gone()) return; if (from_ && !told) throw new Error(`frame ${frame} was not traced yet: kin film trace <folder>`);
      const t0 = performance.now(); t.spent = { cut: 0, trees: 0, send: 0, all: 0 }; if (!told || matte) { await t.warm(scene, half, store.tune?.textures ?? p.textureSize); if (gone()) return; t.sync(scene, half, store.tune?.textures ?? p.textureSize); } if (told) t.catches = told.catches; const t1 = performance.now();
      const a = t.ambient; const key = JSON.stringify([state ?? null, p.surroundings?.uuid, p.surroundings?.version, p.strength, a.sky.toArray(), a.ground.toArray()]);
      if (key !== l.env && !told) { l.env = key; const sky = state ? skyEnvironment(renderer, state, 512) : null; const map = sky ? sky.cube : p.surroundings ?? null; t.setEnv(map || a.sky.r + a.sky.g + a.sky.b + a.ground.r > 0 ? around(renderer, map, p.strength ?? 1, a, map ? 2048 : 64) : null, 1); sky?.dispose(); t.sync(scene, half, store.tune?.textures ?? p.textureSize); }
      if (t.catches) t.wants.open = true; const past = t.wants.open === true; const clear = past && !p.behind; const back = p.background && p.background !== 'none' ? new THREE.Color(p.background) : null; const box = new THREE.Box3(); if (p.spread === undefined) scene.traverseVisible((o) => { if ((o.userData.film as { rank?: number } | undefined)?.rank !== undefined && (o as THREE.Mesh).isMesh) { const g = (o as THREE.Mesh).geometry; g.computeBoundingBox(); if (g.boundingBox && !g.boundingBox.isEmpty()) box.union(g.boundingBox.clone().applyMatrix4(o.matrixWorld)); } }); const spread = p.spread ?? (box.isEmpty() ? 0.01 : box.getSize(new THREE.Vector3()).length() / 200); const seen = performance.now(); if (p.textures) t.pictures = p.textures; const first = handLens<CineLens & { bend?: number }>(p.lens?.(frame), frame / fps); const came = told ? 0 : await t.look(camera, l.w, l.h, { time: 0, lens: first && (first.aperture > 0 || first.bend) ? { aperture: first.aperture, focus: first.focus, bend: first.bend } : undefined, bounces: store.tune?.bounces ?? p.bounces ?? 8, photons: 0, spread, back, clamp: 30, seed: frame }); if (gone()) return; const looked = performance.now() - seen; const began = performance.now(); const ready = began - start;
      let pic: FilmPicture | undefined; const box_ = store.film === 'pack' ? keep() : null; if (box_) { t.begin(l.w, l.h); t.pack(); await t.slice(box_); } if (told) { const f = await from_!.get(`${packetName(frame)}.light`); if (gone()) return; if (!f) throw new Error(`the light of frame ${frame} is missing`); pic = t.traced(told, new Float32Array(f)); } const strips = told ? [] : box_ ? [[0, l.h] as [number, number]] : t.strips(l.w, l.h, (p.memory ?? 1024) * 1048576); for (const [from, to] of strips) { if (!box_) t.begin(l.w, l.h, from, to); if (strips.length > 1 && from > 0 && parts > 1) { pose(frame, -1); t.sync(scene, half, store.tune?.textures ?? p.textureSize); }
      for (let i = 0; i < n; i++) {
        // The exposure in slices: things are posed once a slice, and what flies by its own speed moves on with every sample.
        const part = Math.floor((i * parts) / n); const at = open * ((i + 0.5) / n - 0.5); const f = parts > 1 ? frame + open * ((part + 0.5) / parts - 0.5) : frame; if (parts > 1 && (i === 0 || Math.floor(((i - 1) * parts) / n) !== part)) { pose(f, i); t.sync(scene, half, store.tune?.textures ?? p.textureSize, true, [(open / fps) * (part / parts - 0.5), (open / fps) * ((part + 1) / parts - 0.5)]); if (box_) await t.slice(box_); }
        const lens = handLens<CineLens & { bend?: number }>(p.lens?.(f), f / fps); t.pass(camera, { time: at / fps, lens: lens && (lens.aperture > 0 || lens.bend) ? { aperture: lens.aperture, focus: lens.focus, bend: lens.bend, blades: lens.glass?.blades, squeeze: lens.glass?.squeeze, catEye: lens.glass?.catEye } : undefined, bounces: store.tune?.bounces ?? p.bounces ?? 8, photons: p.photons ?? 262144, spread, back, clamp: p.clamp ?? 30, seed: frame * 131 + 7 }); if (!box_ && (i < 2 || i % 2 === 1 || i === n - 1)) { const w = performance.now(); await t.settle(); if (gone()) return; if (i < 2) t.bands = Math.min(128, Math.max(1, Math.ceil((performance.now() - w) / 300))); }
      }
      if (box_) { await t.packed(box_, packetName(frame), { frame, spread }); if (gone()) return; console.info(`film: packed frame ${frame}, ${n} samples in ${parts} moments, ${t.held.toFixed(0)} MB of pictures`); return; }
      pic = await t.read(pic); if (gone()) return; }
      if (!pic) return; const took = performance.now() - began; const done = pic; const raw = pic.light; const mid = performance.now(); if (p.clean !== false) pic.light = await t.clean(pic, p.clean ?? 0); if (gone()) return; if (past) for (let i = 3; i < raw.length; i += 4) pic.light[i] = raw[i]!;
      if (p.behind) { const b = p.behind(camera, frame, l.w, l.h); const cover = filmCover(pic); for (let y = 0; y < l.h; y++) for (let x = 0; x < l.w; x++) { const i = y * l.w + x; const j = ((l.h - 1 - y) * l.w + x) * 4; const k = 1 - Math.min(1, Math.max(0, cover[i]!)); if (k > 0) for (let q = 0; q < 3; q++) pic.light[i * 4 + q]! += k * b[j + q]!; } } if (pic.layers.shade && p.clean !== false) { const s = pic.layers.shade; const c = await t.clean({ ...pic, light: s, albedo: new Float32Array(s.length).fill(1) }, 0); if (gone()) return; for (let i = 0; i < s.length; i += 4) for (let q = 0; q < 3; q++) s[i + q] = Math.min(1, c[i + q]!); } console.info(`film: scene in ${(ready / 1000).toFixed(1)} s (${((t1 - t0) / 1000).toFixed(1)} s of it shapes: ${(t.spent.cut / 1000).toFixed(1)} cut, ${(t.spent.trees / 1000).toFixed(1)} trees, ${(t.spent.send / 1000).toFixed(1)} sent${came ? `; ${came} parts of pictures in ${(looked / 1000).toFixed(1)} s, ${t.held.toFixed(0)} MB` : ''}), ${n} samples in ${(took / 1000).toFixed(1)} s, cleaned in ${((performance.now() - mid) / 1000).toFixed(1)} s${t.notes.size ? `; ${[...t.notes].join('; ')}` : ''}`);
      // The first row of the picture is the top; a texture starts at the bottom.
      const d = l.tex.image.data as Float32Array; for (let y = 0; y < l.h; y++) d.set(pic.light.subarray(y * l.w * 4, (y + 1) * l.w * 4), (l.h - 1 - y) * l.w * 4); l.tex.needsUpdate = true; pose(frame, -1); const alpha = clear ? filmCover(pic) : null; let shown: THREE.Texture = l.tex; if (state && !back && !clear) { if (t.hazy && p.clean !== false) { const w = new Float32Array(pic.albedo.length); for (let i = 0; i < w.length; i += 4) { w[i] = w[i + 1] = w[i + 2] = pic.albedo[i + 3]!; w[i + 3] = 1; } const c = await t.clean({ ...done, light: w }, 0); if (gone()) return; pic.albedo = pic.albedo.slice(); for (let i = 0; i < w.length; i += 4) pic.albedo[i + 3] = Math.min(1, Math.max(0, c[i]!)); } l.air ??= new FilmAir(l.w, l.h); shown = l.air.over(renderer, camera, state, pic.light, pic.normal, pic.albedo); } if (ask.size) {
        let whole = pic.light; if (shown !== l.tex) whole = readTopDown(renderer, l.air!.target, 4, (k) => new Float32Array(k)); store.exrFrame = await filmLayers(pic, { ask, camera, matte, whole, clean: p.clean === false ? null : (v) => t.clean({ ...done, light: v }, p.clean || 0) }); if (gone()) return;
      }
      const finish = resolveFinish(p.post?.(frame)); if (p.meter) { let s = 0; let n = 0; let m = 0; const f = pic.light; for (let i = 0; i < f.length; i += 16) { if ((state || clear) && pic.albedo[i + 3]! > 0.5) continue; const v = 0.2126 * f[i]! + 0.7152 * f[i + 1]! + 0.0722 * f[i + 2]!; const y = Math.floor(i / 4 / l.w) / l.h - 0.5; const x = ((i / 4) % l.w) / l.w - 0.5; const w = Math.exp(-3 * (x * x + y * y)); s += w * Math.log(Math.max(1e-6, v)); m += w * v; n += w; } if (n > 0) { finish.exposure = (p.meter * 0.18) / Math.sqrt(Math.exp(s / n) * (m / n)); /* between the two means: black corners and bright lamps both count, neither alone */ console.info(`film: metered exposure ${finish.exposure.toPrecision(4)}`); } } if (!clear) { l.finisher.render(shown, 1, finish, frame, null, null); return; }
      // See-through: finished as if things filled their pixels, then made as solid as they are.
      if (!l.cut) { const tex = new THREE.DataTexture(new Float32Array(l.w * l.h * 2), l.w, l.h, THREE.RGFormat, THREE.FloatType); const rts = [0, 1, 2].map(() => new THREE.WebGLRenderTarget(l.w, l.h, { depthBuffer: false })); const [rt, lit, dull] = rts as [THREE.WebGLRenderTarget, THREE.WebGLRenderTarget, THREE.WebGLRenderTarget]; const mat = new THREE.ShaderMaterial({ depthTest: false, depthWrite: false, toneMapped: false, uniforms: { a: { value: rt.texture }, k: { value: tex }, lit: { value: lit.texture }, dull: { value: dull.texture }, add: { value: 0 } }, vertexShader: 'varying vec2 v; void main() { v = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }', fragmentShader: 'varying vec2 v; uniform sampler2D a, k, lit, dull; uniform float add; void main() { vec2 c = texture2D(k, v).rg; vec3 x = texture2D(a, v).rgb; gl_FragColor = vec4(x * c.x + add * max(vec3(0.0), texture2D(lit, v).rgb - texture2D(dull, v).rgb), c.y); }', blending: THREE.NoBlending }); const s = new THREE.Scene(); const q = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), mat); q.frustumCulled = false; s.add(q); l.cut = { rts, mat, scene: s, tex, cast: new THREE.DataTexture(new Float32Array(l.w * l.h * 4), l.w, l.h, THREE.RGBAFormat, THREE.FloatType), none: new THREE.DataTexture(new Float32Array(4), 1, 1, THREE.RGBAFormat, THREE.FloatType) }; l.cut.none.needsUpdate = true; }
      const cut = l.cut;
      const k = cut.tex.image.data as unknown as Float32Array; const whole = d.slice(); const cast = done.layers.cast; const Y = (v: Float32Array, j: number) => 0.2126 * v[j]! + 0.7152 * v[j + 1]! + 0.0722 * v[j + 2]!; for (let i = 0; i < l.w * l.h; i++) { const c = Math.min(1, Math.max(0, d[i * 4 + 3]!)); const up = (l.h - 1 - Math.floor(i / l.w)) * l.w + (i % l.w); k[i * 2] = c; k[i * 2 + 1] = alpha![up]!; const own = cast ? 1 - Math.min(1, Y(cast, up * 4) / Math.max(1e-9, Y(raw, up * 4))) : 1; for (let q = 0; q < 3; q++) d[i * 4 + q] = c > 1e-4 ? (d[i * 4 + q]! * own) / c : 0; d[i * 4 + 3] = 1; } l.tex.needsUpdate = true; l.cut.tex.needsUpdate = true; l.finisher.render(l.tex, 1, { ...finish, bloomStrength: 0 }, frame, cut.rts[0]!, null);
      // Glow, and what new lamps throw on the footage, are light of their own: they go on top of what lies behind.
      if (finish.bloomStrength > 0 || cast) { const own = cut.cast.image.data as unknown as Float32Array; for (let i = 0; i < l.w * l.h; i++) { for (let q = 0; q < 3; q++) own[i * 4 + q] = Math.max(0, whole[i * 4 + q]! - d[i * 4 + q]! * k[i * 2]!); own[i * 4 + 3] = 1; whole[i * 4 + 3] = 1; } cut.cast.needsUpdate = true; d.set(whole); l.tex.needsUpdate = true; l.finisher.render(l.tex, 1, finish, frame, cut.rts[1]!, null, cut.cast); l.finisher.render(l.tex, 1, { ...finish, bloomStrength: 0 }, frame, cut.rts[2]!, null, cut.none); }
      cut.mat.uniforms.add!.value = finish.bloomStrength > 0 || cast ? 1 : 0; renderer.setRenderTarget(null); renderer.setClearColor(0, 0); renderer.clear(); renderer.render(cut.scene, new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1));
    };
    run().then(() => continueRender(held)).catch((e: unknown) => failRender(held, asFailure(e)));
  });
  return <div ref={host} style={{ position: 'absolute', inset: 0, width, height }} />;
}
