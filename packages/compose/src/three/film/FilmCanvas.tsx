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
import { isAudioPass, store } from '../../runtime/store.ts';
import type { CineContext, CineLens } from '../CineCanvas.tsx';
import { Finisher, resolveFinish, type FinishSettings } from '../finish.ts';
import { skyEnvironment } from '../ocean.ts';
import { FilmAir } from './air.ts';
import { skyLight, type SkyState } from '../sky.ts';
import { handedOver } from '../usd.ts';
import { FilmTracer } from './film.ts';

export interface FilmCanvasProps {
  /** Paths of light for each pixel. Default 128. */
  samples?: number;
  shutter?: number;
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
  textureSize?: number;
  /** Colour behind the scene. Left out, the surroundings show. */
  background?: string;
  /** Light from all around: an equirectangular picture or a cube, in scene-linear light. */
  surroundings?: THREE.Texture; strength?: number;
  /** The real sky: blue air, clouds, its sun (unless the scene has its own DirectionalLight), and haze over distance. */
  sky?: (frame: number) => SkyState;
  setup: (scene: THREE.Scene, renderer: THREE.WebGLRenderer, camera: THREE.PerspectiveCamera) => void;
  prepare?: (frame: number) => Promise<void>;
  update: (ctx: CineContext) => void;
  lens?: (frame: number) => CineLens;
  post?: (frame: number) => Partial<FinishSettings>;
  /** Sets the exposure from the picture as a camera's meter does: 1 puts the middle of it at middle grey, 0.4 keeps a night a night. What it chose is printed; put that number in `post` to hold it through a shot. */
  meter?: number;
}

interface Live { renderer: THREE.WebGLRenderer; scene: THREE.Scene; camera: THREE.PerspectiveCamera; finisher: Finisher; tracer: Promise<FilmTracer>; turn: number; env: string; w: number; h: number; tex: THREE.DataTexture; air?: FilmAir }

/** The surroundings as floats, rows from the top down, with the plain ambient light added. */
function around(renderer: THREE.WebGLRenderer, map: THREE.Texture | null, strength: number, amb: { sky: THREE.Color; ground: THREE.Color }, w: number): { width: number; height: number; data: Float32Array } {
  const h = w / 2; const cube = (map as THREE.CubeTexture | null)?.isCubeTexture === true; const t = new THREE.WebGLRenderTarget(w, h, { type: THREE.FloatType, colorSpace: THREE.NoColorSpace, depthBuffer: false });
  const m = new THREE.ShaderMaterial({ depthTest: false, depthWrite: false, toneMapped: false, uniforms: { map: { value: map }, k: { value: map ? strength : 0 }, up: { value: amb.sky }, down: { value: amb.ground } }, vertexShader: 'varying vec2 v; void main() { v = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }',
    fragmentShader: `varying vec2 v; uniform float k; uniform vec3 up, down; uniform ${cube ? 'samplerCube' : 'sampler2D'} map; void main() { float p = (v.x - 0.5) * 6.28318530718; float t = v.y * 3.14159265359; vec3 d = vec3(sin(t) * cos(p), cos(t), sin(t) * sin(p)); vec3 c = k > 0.0 ? ${cube ? 'textureLod(map, vec3(-d.x, d.yz), 0.0).rgb' : 'textureLod(map, vec2(v.x, 1.0 - v.y), 0.0).rgb'} * k : vec3(0.0); gl_FragColor = vec4(c + mix(down, up, 0.5 + 0.5 * d.y) / 3.14159265359, 1.0); }` });
  const q = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), m); q.frustumCulled = false; const s = new THREE.Scene(); s.add(q); const was = renderer.getRenderTarget(); renderer.setRenderTarget(t); renderer.render(s, new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1)); const data = new Float32Array(w * h * 4); renderer.readRenderTargetPixels(t, 0, 0, w, h, data); renderer.setRenderTarget(was); t.dispose(); m.dispose(); return { width: w, height: h, data };
}

export function FilmCanvas(props: FilmCanvasProps) {
  const frame = useFrame(); const speed = useSpeed(); const { width, height, fps } = useVideoConfig(); const host = useRef<HTMLDivElement>(null); const live = useRef<Live | null>(null); const latest = useRef(props); latest.current = props;
  useLayoutEffect(() => {
    const el = host.current; if (el === null) return; const k = store.preview?.scale ?? 1; const [w, h] = [Math.max(8, Math.round(width * k)), Math.max(8, Math.round(height * k))];
    const renderer = new THREE.WebGLRenderer({ antialias: false, preserveDrawingBuffer: true, powerPreference: 'high-performance' }); renderer.setPixelRatio(1); renderer.setSize(w, h, false); renderer.toneMapping = THREE.NoToneMapping; renderer.domElement.style.cssText = `width:${width}px;height:${height}px;display:block`; el.appendChild(renderer.domElement);
    const scene = new THREE.Scene(); const camera = new THREE.PerspectiveCamera(35, width / height, 0.1, 6000); latest.current.setup(scene, renderer, camera); const tex = new THREE.DataTexture(new Float32Array(w * h * 4), w, h, THREE.RGBAFormat, THREE.FloatType);
    live.current = { renderer, scene, camera, finisher: new Finisher(renderer, w, h), tracer: FilmTracer.create(), turn: 0, env: '', w, h, tex }; live.current.tracer.catch(() => {});
    return () => { const l = live.current; live.current = null; l?.air?.dispose(); void l?.tracer.then((t) => t.dispose(), () => {}); l?.finisher.dispose(); renderer.dispose(); renderer.domElement.remove(); };
  }, [width, height]);

  useLayoutEffect(() => {
    const l = live.current; if (l === null || isAudioPass()) return; const p = latest.current; const turn = ++l.turn; const held = delayRender(`film frame ${frame}`, { timeoutInMilliseconds: 60 * 60 * 1000 }); const gone = () => live.current !== l || l.turn !== turn;
    const run = async () => {
      await p.prepare?.(frame); const t = await l.tracer; if (gone()) return; const { scene, camera, renderer } = l; const n = Math.max(1, store.preview?.samples ?? p.samples ?? 128); const open = ((p.shutter ?? 180) / 360) * speed; const parts = Math.min(n, open > 0 ? 8 : 1); const pose = (f: number, sample: number) => { p.update({ scene, camera, renderer, frame: f, baseFrame: frame, sample, fps, width, height }); camera.updateProjectionMatrix(); camera.updateMatrixWorld(); };
      const start = performance.now(); pose(frame, -1); const look = new THREE.Vector3(0, 0, -3).applyQuaternion(camera.quaternion).add(camera.position); reportCamera({ eye: [camera.position.x, camera.position.y, camera.position.z], look: [look.x, look.y, look.z], fov: camera.fov }); if (handedOver(scene, camera, frame, fps, p.lens?.(frame))) return;
      const half = (open / fps) * 0.5; t.begin(l.w, l.h); camera.updateMatrixWorld(); t.eye = { at: new THREE.Vector3().setFromMatrixPosition(camera.matrixWorld), pixel: (2 * Math.tan(((camera.getEffectiveFOV() / 2) * Math.PI) / 180)) / l.h, cone: new THREE.Frustum().setFromProjectionMatrix(new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse)) }; const state = p.sky?.(frame); if (state) { let own = false; scene.traverseVisible((o) => { if ((o as THREE.DirectionalLight).isDirectionalLight && o.name !== 'sun of the sky') own = true; }); let sun = scene.getObjectByName('sun of the sky') as THREE.DirectionalLight | undefined; if (!own) { if (!sun) { sun = new THREE.DirectionalLight(); sun.name = 'sun of the sky'; scene.add(sun, sun.target); } const k = skyLight(state); sun.color.copy(k.sun); sun.intensity = k.sunIntensity * (p.strength ?? 1); sun.position.copy(k.direction).multiplyScalar(1000); sun.updateMatrixWorld(); sun.target.updateMatrixWorld(); } const [m, z] = [state.metres ?? 1, state.haze ?? 1]; const fog = state.fog?.density ?? 0; t.air = [5.8e-6 * m + 8.4e-6 * z * m + fog, 13.6e-6 * m + 8.4e-6 * z * m + fog, 33.1e-6 * m + 8.4e-6 * z * m + fog, (state.fog ? state.fog.height ?? 200 : 3000) / m]; } else t.air = [0, 0, 0, 0];
      const t0 = performance.now(); t.spent = { cut: 0, trees: 0, send: 0, all: 0 }; await t.warm(scene, half, p.textureSize); if (gone()) return; t.sync(scene, half, p.textureSize); const t1 = performance.now();
      const a = t.ambient; const key = JSON.stringify([state ?? null, p.surroundings?.uuid, p.surroundings?.version, p.strength, a.sky.toArray(), a.ground.toArray()]);
      if (key !== l.env) { l.env = key; const sky = state ? skyEnvironment(renderer, state, 512) : null; const map = sky ? sky.cube : p.surroundings ?? null; t.setEnv(map || a.sky.r + a.sky.g + a.sky.b + a.ground.r > 0 ? around(renderer, map, p.strength ?? 1, a, map ? 2048 : 64) : null, 1); sky?.dispose(); t.sync(scene, half, p.textureSize); }
      const back = p.background ? new THREE.Color(p.background) : null; const box = new THREE.Box3(); if (p.spread === undefined) scene.traverseVisible((o) => { if ((o.userData.film as { rank?: number } | undefined)?.rank !== undefined && (o as THREE.Mesh).isMesh) { const g = (o as THREE.Mesh).geometry; g.computeBoundingBox(); if (g.boundingBox && !g.boundingBox.isEmpty()) box.union(g.boundingBox.clone().applyMatrix4(o.matrixWorld)); } }); const spread = p.spread ?? (box.isEmpty() ? 0.01 : box.getSize(new THREE.Vector3()).length() / 200); const began = performance.now(); const ready = began - start;
      for (let i = 0; i < n; i++) {
        // The exposure in slices: things are posed once a slice, and what flies by its own speed moves on with every sample.
        const part = Math.floor((i * parts) / n); const at = open * ((i + 0.5) / n - 0.5); const f = parts > 1 ? frame + open * ((part + 0.5) / parts - 0.5) : frame; if (parts > 1 && (i === 0 || Math.floor(((i - 1) * parts) / n) !== part)) { pose(f, i); t.sync(scene, half, p.textureSize, true, [(open / fps) * (part / parts - 0.5), (open / fps) * ((part + 1) / parts - 0.5)]); }
        const lens = p.lens?.(f); t.pass(camera, { time: at / fps, lens: lens && lens.aperture > 0 ? { aperture: lens.aperture, focus: lens.focus, blades: lens.glass?.blades, squeeze: lens.glass?.squeeze, catEye: lens.glass?.catEye } : undefined, bounces: p.bounces ?? 8, photons: p.photons ?? 262144, spread, back, clamp: p.clamp ?? 30, seed: frame * 131 + 7 }); if (i < 2 || i % 2 === 1 || i === n - 1) { const w = performance.now(); await t.settle(); if (gone()) return; if (i < 2) t.bands = Math.min(64, Math.max(t.bands, Math.ceil((performance.now() - w) / 400))); }
      }
      const took = performance.now() - began; const pic = await t.read(); if (gone()) return; const mid = performance.now(); if (p.clean !== false) pic.light = await t.clean(pic, p.clean ?? 0); if (gone()) return; console.info(`film: scene in ${(ready / 1000).toFixed(1)} s (${((t1 - t0) / 1000).toFixed(1)} s of it shapes: ${(t.spent.cut / 1000).toFixed(1)} cut, ${(t.spent.trees / 1000).toFixed(1)} trees, ${(t.spent.send / 1000).toFixed(1)} sent), ${n} samples in ${(took / 1000).toFixed(1)} s, cleaned in ${((performance.now() - mid) / 1000).toFixed(1)} s${t.notes.size ? `; ${[...t.notes].join('; ')}` : ''}`);
      // The first row of the picture is the top; a texture starts at the bottom.
      const d = l.tex.image.data as Float32Array; for (let y = 0; y < l.h; y++) d.set(pic.light.subarray(y * l.w * 4, (y + 1) * l.w * 4), (l.h - 1 - y) * l.w * 4); l.tex.needsUpdate = true; pose(frame, -1); let shown: THREE.Texture = l.tex; if (state && !back) { l.air ??= new FilmAir(l.w, l.h); shown = l.air.over(renderer, camera, state, pic.light, pic.normal, pic.albedo); } const finish = resolveFinish(p.post?.(frame)); if (p.meter) { let s = 0; let n = 0; let m = 0; const f = pic.light; for (let i = 0; i < f.length; i += 16) { if (pic.albedo[i + 3]! > 0.5) continue; const v = 0.2126 * f[i]! + 0.7152 * f[i + 1]! + 0.0722 * f[i + 2]!; const y = Math.floor(i / 4 / l.w) / l.h - 0.5; const x = ((i / 4) % l.w) / l.w - 0.5; const w = Math.exp(-3 * (x * x + y * y)); s += w * Math.log(Math.max(1e-6, v)); m += w * v; n += w; } if (n > 0) { finish.exposure = (p.meter * 0.18) / Math.sqrt(Math.exp(s / n) * (m / n)); /* between the two means: black corners and bright lamps both count, neither alone */ console.info(`film: metered exposure ${finish.exposure.toPrecision(4)}`); } } l.finisher.render(shown, 1, finish, frame, null, null);
    };
    run().then(() => continueRender(held)).catch((e: unknown) => failRender(held, asFailure(e)));
  });
  return <div ref={host} style={{ position: 'absolute', inset: 0, width, height }} />;
}
