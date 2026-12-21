/**
 * PathCanvas: render tier 2. A composition drawn by a path tracer (three-gpu-pathtracer) instead of
 * the raster CineCanvas, for shots whose look depends on light that bounces: emitters that light
 * their surroundings, true reflections, soft shadows, haze that scatters.
 *
 * Every output frame:
 * 1. Motion blur: `subframes` passes spread across the shutter. Each pass poses the scene at its
 *    sub-frame time (`update`), restarts the tracer and takes samples/subframes samples, then is
 *    averaged into a half-float accumulator. (The tracer restarts whenever the camera moves, so
 *    the averaging across the shutter is done here.)
 * 2. Denoise: the tracer's edge-aware DenoiseMaterial over the average (optional).
 * 3. Finish: the same finishing stage as CineCanvas (src/three/finish.ts), so path-traced and raster
 *    shots share one look (N1 tier matching): glow, halation, grade, tone curve, flares, grain.
 * The frame is held with delayRender until every sample is taken, so a bake is complete and
 * deterministic. Samples are taken one per browser tick: the tracer compiles and links its
 * program over several ticks and silently skips samples until it is ready (measured, pt-lab).
 *
 * The scene is static apart from the camera and whatever `update` moves with `rebuild: true`
 * (which rebuilds the BVH; slow on large scenes). The live preview's quality setting lowers the
 * sample count (store.preview.samples) and the buffer scale, like CineCanvas.
 */

import { useLayoutEffect, useRef } from 'react';
import * as THREE from 'three';
import { DenoiseMaterial, PhysicalCamera, WebGLPathTracer } from 'three-gpu-pathtracer';
import { useFrame, useVideoConfig } from '../context.ts';
import { continueRender, delayRender } from '../async/delay.ts';
import { reportCamera, reportCoverage } from '../runtime/motion.ts';
import { isMotionSampleFrame } from '../render/motionManifest.ts';
import { measureCoverage } from './tier.ts';
import { vfxInventory } from './vfxLayers.ts';
import { Finisher, resolveFinish, type FinishSettings } from './finish.ts';
import { isAudioPass, store } from '../runtime/store.ts';

/**
 * Path-tier post: the shared finishing settings, plus the names this canvas used before the finisher
 * (`bloomIntensity` maps to `bloomStrength` x 0.12, `bloomRadius` to `glowFalloff`).
 */
export type PathPost = FinishSettings & { bloomIntensity: number; bloomRadius: number };

/** Defaults for the path tier: a little more glow than raster, since emitters are real light here. */
const PATH_DEFAULT: Partial<FinishSettings> = { bloomStrength: 0.12, bloomThreshold: 0.75, glowFalloff: 0.85, vignette: 0.32, grain: 0.03 };

function pathFinish(post: Partial<PathPost> | undefined): FinishSettings {
  const p = { ...(post ?? {}) };
  const mapped: Partial<FinishSettings> = {};
  if (p.bloomIntensity !== undefined && p.bloomStrength === undefined) mapped.bloomStrength = p.bloomIntensity * 0.12;
  if (p.bloomRadius !== undefined && p.glowFalloff === undefined) mapped.glowFalloff = Math.min(1, Math.max(0.5, 0.5 + p.bloomRadius * 0.5));
  delete p.bloomIntensity;
  delete p.bloomRadius;
  return resolveFinish(PATH_DEFAULT, p, mapped);
}

export interface PathContext {
  scene: THREE.Scene;
  camera: PhysicalCamera;
  /** Composition time in seconds for this pass (the frame plus its shutter offset). */
  t: number;
  frame: number;
  fps: number;
}

export interface PathCanvasProps {
  /** Total path-traced samples per output frame (spread over the sub-frames). Default 256. */
  samples?: number;
  /** Shutter passes per frame for motion blur. Default 4 (1 = no blur). */
  subframes?: number;
  /** Shutter angle in degrees. Default 180. */
  shutter?: number;
  /** Light bounces. Default 6. */
  bounces?: number;
  /** Edge-aware denoise over the average. Default true. */
  denoise?: boolean;
  /** Texture array size the tracer packs every map into (px). Default 4096. */
  textureSize?: number;
  setup: (scene: THREE.Scene, camera: PhysicalCamera) => void;
  /** Pose the scene for time t. Return true when geometry moved (rebuilds the BVH). */
  update: (ctx: PathContext) => boolean | void;
  post?: (frame: number) => Partial<PathPost>;
}

interface Live {
  renderer: THREE.WebGLRenderer;
  scene: THREE.Scene;
  camera: PhysicalCamera;
  pt: WebGLPathTracer;
  acc: THREE.WebGLRenderTarget;
  clean: THREE.WebGLRenderTarget;
  quadScene: THREE.Scene;
  quadCam: THREE.OrthographicCamera;
  addMat: THREE.MeshBasicMaterial;
  denoiseMat: DenoiseMaterial;
  quad: THREE.Mesh;
  finisher: Finisher;
}

const tick = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

export function PathCanvas(props: PathCanvasProps) {
  const frame = useFrame();
  const { width, height, fps, durationInFrames } = useVideoConfig();
  const host = useRef<HTMLDivElement>(null);
  const live = useRef<Live | null>(null);
  const latest = useRef(props);
  latest.current = props;

  useLayoutEffect(() => {
    const el = host.current;
    if (el === null) return;
    const scale = store.preview?.scale ?? 1;
    const w = Math.max(2, Math.round(width * scale));
    const h = Math.max(2, Math.round(height * scale));
    const renderer = new THREE.WebGLRenderer({ antialias: false, preserveDrawingBuffer: true, powerPreference: 'high-performance' });
    renderer.setPixelRatio(1);
    renderer.setSize(w, h, false);
    renderer.domElement.style.width = `${width}px`;
    renderer.domElement.style.height = `${height}px`;
    renderer.domElement.style.display = 'block';
    renderer.toneMapping = THREE.NoToneMapping;
    el.appendChild(renderer.domElement);
    // Without this a lost context ends as a white picture that looks like a result.
    renderer.domElement.addEventListener('webglcontextlost', () => { setTimeout(() => { throw new Error('PathCanvas: the graphics context was lost, so this picture is not valid. On Linux run again with KINEMA_ANGLE=vulkan; otherwise lower textureSize or samples.'); }, 0); });

    const scene = new THREE.Scene();
    const camera = new PhysicalCamera(35, width / height, 0.1, 6000);
    latest.current.setup(scene, camera);
    const pt = new WebGLPathTracer(renderer);
    pt.renderToCanvas = false;
    pt.renderDelay = 0;
    pt.fadeDuration = 0;
    pt.minSamples = 0;
    pt.rasterizeScene = false;
    pt.bounces = latest.current.bounces ?? 6;
    pt.tiles.set(1, 1);
    const ts = latest.current.textureSize ?? 4096;
    (pt as unknown as { textureSize: THREE.Vector2 }).textureSize.set(ts, ts);
    pt.setScene(scene, camera);

    const rt = () => new THREE.WebGLRenderTarget(w, h, { type: THREE.HalfFloatType, format: THREE.RGBAFormat, depthBuffer: false });
    const acc = rt();
    const clean = rt();
    const quadScene = new THREE.Scene();
    const quadCam = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
    const addMat = new THREE.MeshBasicMaterial({ transparent: true, blending: THREE.AdditiveBlending, depthTest: false, depthWrite: false, toneMapped: false });
    const denoiseMat = new DenoiseMaterial({ blending: THREE.NoBlending, premultipliedAlpha: false });
    const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), addMat);
    quadScene.add(quad);

    const finisher = new Finisher(renderer, w, h);

    live.current = { renderer, scene, camera, pt, acc, clean, quadScene, quadCam, addMat, denoiseMat, quad, finisher };
    return () => {
      pt.dispose();
      finisher.dispose();
      acc.dispose();
      clean.dispose();
      renderer.dispose();
      renderer.domElement.remove();
      live.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [width, height]);

  useLayoutEffect(() => {
    const l = live.current;
    if (l === null || isAudioPass()) return;
    const p = latest.current;
    const total = Math.max(1, store.preview?.samples ?? p.samples ?? 256);
    const subframes = Math.max(1, Math.min(total, p.subframes ?? 4));
    const per = Math.max(1, Math.round(total / subframes));
    const shutter = (p.shutter ?? 180) / 360;
    const handle = delayRender(`path-trace frame ${frame}`, { timeoutInMilliseconds: 30 * 60 * 1000 });
    const run = async () => {
      const { renderer, pt, camera, scene } = l;
      // Report the shutter-centre pose for the camera checks (CAMERA-JERK, HARD-CUT).
      p.update({ scene, camera, t: frame / fps, frame, fps });
      const look = new THREE.Vector3(0, 0, -3).applyQuaternion(camera.quaternion).add(camera.position);
      reportCamera({ eye: [camera.position.x, camera.position.y, camera.position.z], look: [look.x, look.y, look.z], fov: camera.fov });
      reportCoverage(store.preview === null && isMotionSampleFrame(frame, durationInFrames) ? { objects: measureCoverage(scene, camera), vfx: vfxInventory(scene) } : null);

      renderer.setRenderTarget(l.acc);
      renderer.setClearColor(0x000000, 0);
      renderer.clear();
      for (let k = 0; k < subframes; k++) {
        const t = (frame + (subframes === 1 ? 0 : shutter * ((k + 0.5) / subframes - 0.5))) / fps;
        const moved = p.update({ scene, camera, t, frame, fps });
        camera.updateMatrixWorld();
        if (moved === true) pt.setScene(scene, camera);
        else pt.updateCamera();
        pt.reset();
        const started = performance.now();
        while (pt.samples < per && performance.now() - started < 20 * 60 * 1000) {
          pt.renderSample();
          await tick();
        }
        // Average this pass into the accumulator.
        l.quad.material = l.addMat;
        l.addMat.map = pt.target.texture;
        l.addMat.opacity = 1 / subframes;
        l.addMat.color.setScalar(1 / subframes);
        renderer.setRenderTarget(l.acc);
        renderer.autoClear = false;
        renderer.render(l.quadScene, l.quadCam);
        renderer.autoClear = true;
      }
      // Denoise (or copy) into `clean`.
      const post = pathFinish(p.post?.(frame));
      if (p.denoise ?? true) {
        l.denoiseMat.map = l.acc.texture;
        l.quad.material = l.denoiseMat;
      } else {
        l.quad.material = new THREE.MeshBasicMaterial({ map: l.acc.texture, toneMapped: false });
      }
      renderer.setRenderTarget(l.clean);
      renderer.render(l.quadScene, l.quadCam);
      renderer.setRenderTarget(null);
      // Finish to the canvas (one sample-average in `clean`).
      l.finisher.render(l.clean.texture, 1, post, frame, null);
      continueRender(handle);
    };
    void run();
  }, [frame, fps]);

  return <div ref={host} style={{ width, height }} />;
}
