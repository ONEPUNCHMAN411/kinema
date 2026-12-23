/**
 * <CineCanvas>: a three.js scene rendered like a film camera, one frame at a time.
 *
 * Every output frame is the average of `samples` renders accumulated on the GPU in half-float:
 *   - each sample is jittered by a sub-pixel (Halton 2,3), so edges are anti-aliased;
 *   - each sample sits at its own time inside the shutter, so motion blurs like a 180° shutter;
 *   - each sample moves the eye across the lens disc aimed at the focus point, so depth of field is
 *     real defocus, not a post blur.
 * The averaged linear HDR image then goes through a post chain: a dual-filter bloom pyramid, ACES
 * filmic tone mapping with exposure, a lens vignette, a whisper of radial chromatic aberration and a
 * film grain seeded by the frame number, so two renders of one frame are identical.
 *
 * Determinism follows the compose contract: `update` must be a pure function of its (fractional)
 * frame; there is no clock and no randomness that is not seeded by the frame.
 */

import { handedOver } from './usd.ts';
import { useLayoutEffect, useRef } from 'react';
import * as THREE from 'three';
import { apertureAt, bendMaterial, breathing, overscan, spreadMaterial, type Glass } from './glass.ts';
import { Finisher, resolveFinish, type FinishSettings } from './finish.ts';
import { useSpeed } from '../components/TimeRemap.tsx';
import { aovTarget, isAovName, renderAov, renderSubjectMask, targetToPng } from './aov.ts';
import {
  Cryptomatte, enterLightPass, floatTarget, lightGroups, LIGHT_PASSES, poseOf, readTopDown, renderDataPass, RESOLVE_FS, SRGB_TO_ACESCG, toBase64,
  type DataPass, type FloatFrame, type LightPass,
} from './passes.ts';
import { SkyPass, type SkyQuality, type SkyState } from './sky.ts';
import { asFailure, continueRender, delayRender, failRender } from '../async/delay.ts';
import { useFrame, useVideoConfig } from '../context.ts';
import { reportCamera, reportCoverage, reportInk3D } from '../runtime/motion.ts';
import { measureCoverage } from './tier.ts';
import { volumesOf } from './volume.ts';
import { vfxInventory } from './vfxLayers.ts';
import { simInventory } from './drape.ts';
import { figureInventory } from './figure.ts';
import { isMotionSampleFrame } from '../render/motionManifest.ts';
import { probeInk } from './inkProbe.ts';
import { isAudioPass, store } from '../runtime/store.ts';
import type { Stage } from '../runtime/store.ts';
import { byHand, handLens } from '../edit/hands.ts';
import { sceneCost, tuned } from './tune.ts';
import { lodReady } from './lod.ts';

/** The glitch amount for the motion manifest (only when on). */
function glitchRecord(post: Partial<CinePost> | undefined): { finish?: { glitch: number } } {
  const g = (post as { glitch?: number } | undefined)?.glitch ?? 0;
  return g > 0.02 ? { finish: { glitch: Math.round(g * 1000) / 1000 } } : {};
}

/**
 * Make a light's shadows soft in CineCanvas: per sample, the light moves across a disc of `radius`
 * (units) perpendicular to its direction, so the accumulated frame has area-light shadows (sharp where
 * an object touches the ground, soft further away). More samples give smoother penumbras.
 */
export function softShadow<T extends THREE.Light>(light: T, radius: number): T {
  light.userData.kinemaSoftRadius = radius;
  return light;
}

function jitterSoftLights(scene: THREE.Scene, i: number, n: number): Array<[THREE.Light, THREE.Vector3]> {
  const moved: Array<[THREE.Light, THREE.Vector3]> = [];
  scene.traverse((o) => {
    const light = o as THREE.Light;
    const r0 = light.userData?.kinemaSoftRadius as number | undefined;
    if (!light.isLight || !r0) return;
    const base = light.position.clone();
    const target = (light as THREE.DirectionalLight).target?.position ?? new THREE.Vector3();
    const dir = target.clone().sub(base).normalize();
    const helper = Math.abs(dir.y) < 0.9 ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(1, 0, 0);
    const u = dir.clone().cross(helper).normalize();
    const v = dir.clone().cross(u).normalize();
    // Golden-angle disc, offset per light so two soft lights do not move in step.
    const r = r0 * Math.sqrt((i + 0.5) / n);
    const a = i * 2.399963229728653 + light.id * 0.7;
    light.position.addScaledVector(u, Math.cos(a) * r).addScaledVector(v, Math.sin(a) * r);
    light.updateMatrixWorld();
    moved.push([light, base]);
  });
  return moved;
}

export interface CineContext {
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  renderer: THREE.WebGLRenderer;
  /** Film frame for this sample: the output frame plus its offset inside the shutter. */
  frame: number;
  /** The output frame this sample belongs to. */
  baseFrame: number;
  /** Sample index within the frame; -1 for the pose-only call that reports the camera. */
  sample: number;
  fps: number;
  width: number;
  height: number;
}

export interface CineLens {
  /** Aperture radius in world units at this frame (0 = pinhole). */
  aperture: number;
  /** Focus distance along the view axis in world units. */
  focus: number;
  /** The character of the glass: blades, cat's eyes, distortion, anamorphic squeeze (glass.ts). */
  glass?: Glass;
}

/**
 * The finishing settings (src/three/finish.ts). The original fields (exposure, bloom, vignette,
 * grain, aberration, lift, saturation, split) keep their meaning and defaults; everything newer
 * (glow falloff, halation, white balance, grade, LUT, local exposure, god rays, flares, weave,
 * shake) defaults to off, so older films render as before.
 */
export type CinePost = FinishSettings;

export interface CineCanvasProps {
  samples?: number;
  /** Shutter angle in degrees. 180 is the film default. */
  shutter?: number;
  background: string;
  setup: (scene: THREE.Scene, renderer: THREE.WebGLRenderer, camera: THREE.PerspectiveCamera) => void;
  update: (ctx: CineContext) => void;
  /** Load what a frame needs (a baked simulation, a plate) before it is drawn; the frame waits for it. */
  prepare?: (frame: number) => Promise<void>;
  lens?: (frame: number) => CineLens;
  post?: (frame: number) => Partial<CinePost>;
  /**
   * Physical sky, distance haze and volumetric clouds behind, around and in front of the scene (see
   * sky.ts). It replaces `background`. Light the scene to match with `skyLight(state)`.
   */
  sky?: (frame: number) => SkyState;
  skyQuality?: SkyQuality;
  /**
   * Called for each sample after the lens has moved the eye, before the draw, with the pose `update`
   * set. Lets a scene keep things at infinity (a star field) from smearing into lens-sample rings.
   */
  onSample?: (camera: THREE.PerspectiveCamera, base: { position: THREE.Vector3; quaternion: THREE.Quaternion }) => void;
}



const QUAD_VS = /* glsl */ `
varying vec2 vUv;
void main() { vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }
`;

const ACCUM_FS = /* glsl */ `
uniform sampler2D accum;
uniform sampler2D sampleTex;
varying vec2 vUv;
uniform float weighed;
void main() { vec4 c = texture2D(sampleTex, vUv); gl_FragColor = texture2D(accum, vUv) + vec4(c.rgb, weighed > 0.5 ? c.a : 1.0); }
`;

function rt(w: number, h: number): THREE.WebGLRenderTarget {
  return new THREE.WebGLRenderTarget(w, h, {
    type: THREE.HalfFloatType,
    format: THREE.RGBAFormat,
    minFilter: THREE.LinearFilter,
    magFilter: THREE.LinearFilter,
    depthBuffer: false,
    generateMipmaps: false,
  });
}

function halton(i: number, base: number): number {
  let f = 1;
  let r = 0;
  let n = i;
  while (n > 0) {
    f /= base;
    r += f * (n % base);
    n = Math.floor(n / base);
  }
  return r;
}

interface Pipeline {
  /** Counts draws that waited for data. */
  turn?: number; stage?: Stage; untune?: () => void; tunedOnce?: boolean;
  spread?: { mat: THREE.ShaderMaterial; target: THREE.WebGLRenderTarget };
  bend?: { mat: THREE.ShaderMaterial; target: THREE.WebGLRenderTarget };
  sky?: { pass: SkyPass; target: THREE.WebGLRenderTarget };
  volume?: { target: THREE.WebGLRenderTarget; mat: THREE.ShaderMaterial };
  renderer: THREE.WebGLRenderer;
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  sampleRT: THREE.WebGLRenderTarget;
  acc: [THREE.WebGLRenderTarget, THREE.WebGLRenderTarget];
  finisher: Finisher;
  /** Subject mask for light wrap, made on first use. */
  mask?: THREE.WebGLRenderTarget;
  quadScene: THREE.Scene;
  quadCamera: THREE.OrthographicCamera;
  quad: THREE.Mesh;
  accumMat: THREE.ShaderMaterial;
}

function material(fs: string, uniforms: Record<string, THREE.IUniform>): THREE.ShaderMaterial {
  return new THREE.ShaderMaterial({
    vertexShader: QUAD_VS,
    fragmentShader: fs,
    uniforms,
    depthTest: false,
    depthWrite: false,
    blending: THREE.NoBlending,
    toneMapped: false,
  });
}

/**
 * `scale` < 1 only in the live preview (store.preview): every buffer is that much smaller and the
 * canvas is stretched back to the composition size, so the picture keeps its framing and look.
 */
function skyParts(p: Pipeline): { pass: SkyPass; target: THREE.WebGLRenderTarget } {
  if (p.sky === undefined) {
    const { width, height } = p.sampleRT;
    // Reading depth needs a depth texture; replacing it drops the plain depth buffer.
    p.sampleRT.dispose();
    p.sampleRT.depthTexture = new THREE.DepthTexture(width, height, THREE.FloatType);
    p.sky = { pass: new SkyPass(), target: rt(width, height) };
  }
  return p.sky;
}

/** The sky and the lens both need to know how far away each pixel is. */
function keepDepth(p: Pipeline): void {
  if (p.sampleRT.depthTexture) return;
  p.sampleRT.dispose();
  p.sampleRT.depthTexture = new THREE.DepthTexture(p.sampleRT.width, p.sampleRT.height, THREE.FloatType);
}

function build(fullWidth: number, fullHeight: number, host: HTMLElement, scale = 1): Pipeline {
  const width = Math.max(2, Math.round(fullWidth * scale));
  const height = Math.max(2, Math.round(fullHeight * scale));
  const renderer = new THREE.WebGLRenderer({ antialias: false, alpha: false, preserveDrawingBuffer: true, powerPreference: 'high-performance' });
  renderer.setPixelRatio(1);
  renderer.setSize(width, height, false);
  renderer.domElement.style.width = `${fullWidth}px`;
  renderer.domElement.style.height = `${fullHeight}px`;
  renderer.domElement.style.display = 'block';
  renderer.toneMapping = THREE.NoToneMapping;
  renderer.outputColorSpace = THREE.LinearSRGBColorSpace;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;
  host.appendChild(renderer.domElement);

  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(35, width / height, 0.05, 400);
  const sampleRT = new THREE.WebGLRenderTarget(width, height, {
    type: THREE.HalfFloatType,
    format: THREE.RGBAFormat,
    depthBuffer: true,
    generateMipmaps: false,
  });
  const acc: [THREE.WebGLRenderTarget, THREE.WebGLRenderTarget] = [rt(width, height), rt(width, height)];
  const finisher = new Finisher(renderer, width, height);
  const quadScene = new THREE.Scene();
  const quadCamera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
  const accumMat = material(ACCUM_FS, { accum: { value: null }, sampleTex: { value: null }, weighed: { value: 0 } });
  const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), accumMat);
  quad.frustumCulled = false;
  quadScene.add(quad);
  return { renderer, scene, camera, sampleRT, acc, finisher, quadScene, quadCamera, quad, accumMat };
}

function pass(p: Pipeline, mat: THREE.ShaderMaterial, target: THREE.WebGLRenderTarget | null): void {
  p.quad.material = mat;
  p.renderer.setRenderTarget(target);
  p.renderer.render(p.quadScene, p.quadCamera);
}

/** Additive glows light the sky behind them but do not hide it: keep them out of the alpha channel for one draw. */
function glowWithoutCover(scene: THREE.Scene): () => void {
  const seen = new Set<THREE.Material>();
  scene.traverseVisible((o) => { const m = (o as THREE.Mesh).material; for (const x of Array.isArray(m) ? m : m ? [m] : []) if (x.blending === THREE.AdditiveBlending) seen.add(x); });
  for (const m of seen) Object.assign(m, { blending: THREE.CustomBlending, blendEquation: THREE.AddEquation, blendSrc: m.premultipliedAlpha ? THREE.OneFactor : THREE.SrcAlphaFactor, blendDst: THREE.OneFactor, blendSrcAlpha: THREE.ZeroFactor, blendDstAlpha: THREE.OneFactor });
  return () => { for (const m of seen) m.blending = THREE.AdditiveBlending; };
}

export function CineCanvas(props: CineCanvasProps) {
  const frame = useFrame();
  const speed = useSpeed();
  const { width, height, fps, durationInFrames } = useVideoConfig();
  const host = useRef<HTMLDivElement>(null);
  const live = useRef<Pipeline | null>(null);
  const latest = useRef(props);
  latest.current = props;

  useLayoutEffect(() => {
    const element = host.current;
    if (element === null) return;
    const p = build(width, height, element, (store.preview?.scale ?? 1) * (store.tune?.scale ?? 1));
    p.scene.background = new THREE.Color(latest.current.background);
    latest.current.setup(p.scene, p.renderer, p.camera);
    live.current = p;
    p.stage = { scene: p.scene, camera: p.camera, canvas: p.renderer.domElement, frame, fps, samples: latest.current.samples ?? 16, cost: () => sceneCost(p.scene, p.camera, height) }; store.stages.add(p.stage);
    return () => {
      if (p.stage) store.stages.delete(p.stage);
      p.finisher.dispose();
      p.sky?.pass.dispose();
      p.renderer.dispose();
      p.renderer.domElement.remove();
      live.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [store.tune?.scale ?? 1]);

  useLayoutEffect(() => {
    const p = live.current;
    if (p === null) return;
    // The audio pass seeks every frame and captures none: draw nothing.
    if (isAudioPass()) return;
    const props = latest.current;
    const ready = store.tune?.shape ? Promise.all([lodReady(), props.prepare?.(frame)]) : props.prepare?.(frame);
    if (ready) {
      const held = delayRender(`data for frame ${frame}`, { timeoutInMilliseconds: 180_000 }); const turn = (p.turn = (p.turn ?? 0) + 1);
      // A newer frame may have come while this one was loading.
      ready.then(() => { if (live.current === p && p.turn === turn) draw(p, props); continueRender(held); }).catch((e: unknown) => failRender(held, asFailure(e)));
      return;
    }
    draw(p, props);
  });

  const draw = (p: Pipeline, props: CineCanvasProps) => {
    const n = Math.max(1, store.preview?.samples ?? store.tune?.samples ?? props.samples ?? 16);
    // In slow motion (TimeRemap) the shutter shrinks with the speed, as a high-speed camera's does.
    const shutter = ((props.shutter ?? 180) / 360) * speed;
    const { renderer, scene, camera } = p;
    const posed = (c: CineContext) => { p.untune?.(); p.untune = undefined; props.update(c); byHand(scene, camera, c.frame / fps); const t = store.tune; if (t && (t.shadow || t.small || t.shape || t.textures || p.tunedOnce)) { p.tunedOnce = true; camera.updateMatrixWorld(); p.untune = tuned(scene, camera, t, p.sampleRT.height); } else if (p.tunedOnce) { p.tunedOnce = false; tuned(scene, camera, {}, p.sampleRT.height); } };
    if (p.stage) p.stage.frame = frame;

    // The pose this frame is drawn around (the shutter centre, before any lens offset) is what the
    // motion manifest records, so CAMERA-JERK and the other camera checks can see a 3D camera.
    camera.clearViewOffset();
    posed({ scene, camera, renderer, frame, baseFrame: frame, sample: -1, fps, width, height });
    // Bakes only: how much of each 3D letter this frame shows, for TYPE-INK-HIDDEN.
    reportInk3D(store.preview === null && isMotionSampleFrame(frame, durationInFrames) ? { words: probeInk(renderer, scene, camera) } : null);
    // Bakes only: screen share of tier-tagged assets, for ASSET-TIER.
    reportCoverage(store.preview === null && isMotionSampleFrame(frame, durationInFrames) ? { objects: measureCoverage(scene, camera), vfx: vfxInventory(scene), ...(simInventory(scene).length ? { sims: simInventory(scene) } : {}), ...glitchRecord(props.post?.(frame)), ...(figureInventory(scene).length ? { figures: figureInventory(scene) } : {}) } : null);
    {
      const look = new THREE.Vector3(0, 0, -3).applyQuaternion(camera.quaternion).add(camera.position);
      reportCamera({ eye: [camera.position.x, camera.position.y, camera.position.z], look: [look.x, look.y, look.z], fov: camera.fov });
    }
    if (handedOver(scene, camera, frame, fps)) return;

    // Every pass that must line up with the picture is drawn with these same samples.
    const accumulate = (light: LightPass | null, crypto: { matte: Cryptomatte; target: THREE.WebGLRenderTarget } | null): THREE.WebGLRenderTarget => {
    // Clear the accumulator.
    renderer.setRenderTarget(p.acc[0]);
    renderer.setClearColor(0x000000, 0);
    renderer.clear(true, false, false);
    let read = 0;

    for (let i = 0; i < n; i++) {
      const t = frame + shutter * ((i + 0.5) / n - 0.5);
      camera.clearViewOffset();
      posed({ scene, camera, renderer, frame: t, baseFrame: frame, sample: i, fps, width, height });
      const basePose = { position: camera.position.clone(), quaternion: camera.quaternion.clone() };
      // Lens: move the eye across the aperture disc, aimed at the focus point.
      const lens = handLens(props.lens?.(t), t / fps);
      if (lens !== undefined && lens.aperture > 0) {
        const forward = new THREE.Vector3(0, 0, -1).applyQuaternion(camera.quaternion);
        const right = new THREE.Vector3(1, 0, 0).applyQuaternion(camera.quaternion);
        const up = new THREE.Vector3(0, 1, 0).applyQuaternion(camera.quaternion);
        const target = camera.position.clone().addScaledVector(forward, lens.focus);
        const r = lens.aperture * Math.sqrt((i + 0.5) / n);
        // The patches reach past their centres, so the centres stay a little inside the rim.
        const [ax, ay] = lens.glass ? apertureAt(i, n, lens.glass).map((v) => v * (1 - 0.9 * Math.sqrt(1.15 / n))) as [number, number] : [0, 0];
        const a = i * 2.399963229728653;
        camera.position.addScaledVector(right, lens.glass ? ax * lens.aperture : Math.cos(a) * r).addScaledVector(up, lens.glass ? ay * lens.aperture : Math.sin(a) * r);
        const savedUp = camera.up.clone();
        camera.up.copy(up);
        camera.lookAt(target);
        camera.up.copy(savedUp);
      }
      // Sub-pixel jitter for anti-aliasing.
      const jx = halton(i + 1, 2) - 0.5;
      const jy = halton(i + 1, 3) - 0.5;
      camera.setViewOffset(width, height, jx, jy, width, height);
      camera.updateProjectionMatrix();
      const glass = lens?.glass;
      const wide = glass ? overscan(glass, width / height) / breathing(glass, lens!.focus) : 1;
      if (wide !== 1) { camera.projectionMatrix.elements[0]! /= wide; camera.projectionMatrix.elements[5]! /= wide; camera.projectionMatrixInverse.copy(camera.projectionMatrix).invert(); }
      camera.updateMatrixWorld();
      props.onSample?.(camera, basePose);
      // Soft shadows: lights tagged with softShadow() move across a disc per sample (an area light,
      // averaged by the accumulation), then return.
      const moved = jitterSoftLights(scene, i, n);
      let drawn: THREE.Texture = p.sampleRT.texture;
      if (crypto !== null) {
        renderDataPass(renderer, scene, camera, crypto.target, 'id', { idOf: crypto.matte.idOf });
        const px = new Float32Array(width * height * 4);
        renderer.readRenderTargetPixels(crypto.target, 0, 0, width, height, px);
        crypto.matte.add(px);
      } else {
        const leave = light === null ? null : enterLightPass(scene, light);
        const lit = light !== null && !('kind' in light && light.kind === 'emission');
        renderer.setRenderTarget(p.sampleRT);
        // Under a sky, alpha records how much smoke, dust and glass cover it.
        renderer.setClearColor(new THREE.Color(lit || props.sky ? 0x000000 : props.background), props.sky ? 0 : 1);
        const flat = scene.background;
        if (props.sky) scene.background = null;
        renderer.clear(true, true, true);
        const undo = props.sky ? glowWithoutCover(scene) : null;
        renderer.render(scene, camera);
        undo?.();
        // Smoke and fire: each against the depth of the solid scene, then laid over it.
        const seen = p.sampleRT.depthTexture ? volumesOf(scene, camera) : [];
        for (const v of seen) {
          const g = (p.volume ??= { target: rt(width, height), mat: new THREE.ShaderMaterial({ vertexShader: QUAD_VS, fragmentShader: 'uniform sampler2D tex; uniform float light; varying vec2 vUv; void main() { vec4 c = texture2D(tex, vUv); gl_FragColor = vec4(c.rgb * light, c.a); }', uniforms: { tex: { value: null }, light: { value: 1 } }, depthTest: false, depthWrite: false, transparent: true, blending: THREE.CustomBlending, blendSrc: THREE.OneFactor, blendDst: THREE.OneMinusSrcAlphaFactor, toneMapped: false }) });
          // Among the passes for compositing, a volume belongs to emission; the others only see its cover.
          v.draw(renderer, camera, p.sampleRT.depthTexture!, g.target, i); g.mat.uniforms.tex!.value = g.target.texture; g.mat.uniforms.light!.value = lit ? 0 : 1; const clear = renderer.autoClear; renderer.autoClear = false; pass(p, g.mat, p.sampleRT); renderer.autoClear = clear;
        }
        if (props.sky) {
          scene.background = flat;
          const sky = skyParts(p);
          sky.pass.set(props.sky(t), camera, i, !lit, props.skyQuality);
          sky.pass.material.uniforms.tScene!.value = p.sampleRT.texture;
          sky.pass.material.uniforms.tDepth!.value = p.sampleRT.depthTexture;
          pass(p, sky.pass.material, sky.target);
          drawn = sky.target.texture;
        }
        if (glass && lens!.aperture > 0) {
          // This sample stands for a patch of the aperture, not a point: spread it by its share, by depth.
          const s = (p.spread ??= { mat: spreadMaterial(), target: rt(width, height) }); const u = s.mat.uniforms; const [ax, ay] = apertureAt(i, n, glass); const px = height / (2 * Math.tan((camera.fov * Math.PI) / 360) * wide); const share = Math.sqrt(1.15 / n); const near = Math.max(camera.near, lens!.focus * 0.25);
          u.tColor!.value = drawn; u.tDepth!.value = p.sampleRT.depthTexture; u.uSize!.value.set(width, height); u.uNear!.value.set(camera.near, camera.far); const most = Math.max(1 / lens!.focus, 1 / near - 1 / lens!.focus) * lens!.aperture * px * share; u.uCoc!.value.set(lens!.aperture * px, 1 / lens!.focus, share, Math.min(28, most)); u.uAt!.value.set(ax, ay, glass.catEye ?? 0, glass.rim ?? 0); u.uShape!.value.set(glass.squeeze ?? 1, glass.blades ?? 0, glass.round ?? 0.15, ((glass.turn ?? 0) * Math.PI) / 180); u.uSeed!.value = i;
          pass(p, s.mat, s.target); drawn = s.target.texture;
        }
        leave?.();
      }
      for (const [light, pos] of moved) {
        light.position.copy(pos);
        light.updateMatrixWorld();
      }
      camera.clearViewOffset();
      if (crypto !== null) continue;
      // acc[1 - read] = acc[read] + sample
      p.accumMat.uniforms.accum.value = p.acc[read].texture;
      p.accumMat.uniforms.sampleTex.value = drawn;
      p.accumMat.uniforms.weighed.value = p.spread !== undefined && drawn === p.spread.target.texture ? 1 : 0;
      pass(p, p.accumMat, p.acc[1 - read]);
      read = 1 - read;
    }
    const g = props.lens?.(frame)?.glass;
    if (g && crypto === null) {
      // Bend the average as the glass does. Layers for compositing are bent the same way.
      const b = (p.bend ??= { mat: bendMaterial(), target: rt(width, height) }); const u = b.mat.uniforms; u.tSum!.value = p.acc[read]!.texture; u.uK!.value.set(g.k1 ?? 0, g.k2 ?? 0, g.fringe ?? 0, 0); u.uAspect!.value = width / height; u.uOver!.value = overscan(g, width / height); u.uCount!.value = n; pass(p, b.mat, b.target); return b.target;
    }
    return p.acc[read]!;
    };

    if (props.sky) skyParts(p);
    if (props.lens?.(frame)?.glass || volumesOf(scene, camera).length > 0) keepDepth(p);
    const beauty = accumulate(null, null);
    const post = resolveFinish(props.post?.(frame));
    let mask: THREE.Texture | null = null;
    if (post.lightWrap > 0) {
      // The subject mask is drawn at the shutter centre, like the passes.
      camera.clearViewOffset();
      posed({ scene, camera, renderer, frame, baseFrame: frame, sample: -1, fps, width, height });
      camera.updateProjectionMatrix();
      camera.updateMatrixWorld();
      p.mask ??= new THREE.WebGLRenderTarget(p.sampleRT.width, p.sampleRT.height, { type: THREE.UnsignedByteType, depthBuffer: true });
      if (renderSubjectMask(renderer, scene, camera, p.mask)) mask = p.mask.texture;
    }
    p.finisher.render(beauty.texture, n, post, frame, null, mask);

    // Render passes for compositing (bakes with --aovs only): drawn at the shutter centre, no jitter.
    if (store.preview === null && store.aovs.length > 0) {
      camera.clearViewOffset();
      posed({ scene, camera, renderer, frame, baseFrame: frame, sample: -1, fps, width, height });
      camera.updateProjectionMatrix();
      camera.updateMatrixWorld();
      for (const name of store.aovs) {
        if (!isAovName(name)) continue;
        const target = aovTarget(width, height, name);
        renderAov(renderer, scene, camera, name, target);
        store.aovFrame[name] = targetToPng(renderer, target);
        target.dispose();
      }
    }

    // Float passes (bakes with --exr only), before any finishing: scene-linear ACEScg.
    if (store.preview === null && store.exr.length > 0) {
      const want = new Set(store.exr);
      const out: FloatFrame = { width, height, layers: [], strings: {} };
      const half = new THREE.WebGLRenderTarget(width, height, { type: THREE.HalfFloatType, format: THREE.RGBAFormat, depthBuffer: false });
      const working = new THREE.Matrix3().fromArray(SRGB_TO_ACESCG).transpose();
      const resolve = material(RESOLVE_FS, { tex: { value: null }, scale: { value: 1 }, toWorking: { value: working } });
      const keep = (source: THREE.WebGLRenderTarget, scale: number, prefix: string) => {
        resolve.uniforms.tex.value = source.texture;
        resolve.uniforms.scale.value = scale;
        pass(p, resolve, half);
        const alpha = prefix === '';
        const channels = (alpha ? ['R', 'G', 'B', 'A'] : ['R', 'G', 'B']).map((c) => prefix + c);
        out.layers.push({ channels, type: 'half', data: toBase64(readTopDown(renderer, half, channels.length, (k) => new Uint16Array(k))) });
      };
      if (want.has('beauty')) keep(accumulate(null, null), 1 / n, '');
      for (const kind of LIGHT_PASSES) if (want.has(kind)) keep(accumulate({ kind }, null), 1 / n, `${kind}.`);
      if (want.has('groups')) for (const group of lightGroups(scene)) keep(accumulate({ group }, null), 1 / n, `light_${group}.`);
      if (want.has('crypto')) {
        const matte = new Cryptomatte(width, height);
        const target = floatTarget(width, height);
        accumulate(null, { matte, target });
        target.dispose();
        const c = matte.layers();
        out.layers.push(...c.layers);
        Object.assign(out.strings, c.strings);
      }
      const data = (['depth', 'normal', 'position', 'albedo', 'motion'] as DataPass[]).filter((d) => want.has(d));
      if (data.length > 0) {
        const at = (f: number) => {
          camera.clearViewOffset();
          posed({ scene, camera, renderer, frame: f, baseFrame: frame, sample: -1, fps, width, height });
          camera.updateProjectionMatrix();
          return poseOf(scene, camera);
        };
        const next = want.has('motion') ? at(frame + speed) : undefined;
        at(frame);
        const target = floatTarget(width, height);
        for (const name of data) {
          renderDataPass(renderer, scene, camera, target, name, next === undefined ? {} : { next });
          if (name === 'albedo') { keep(target, 1, 'albedo.'); continue; }
          const channels = name === 'depth' ? ['Z'] : name === 'normal' ? ['N.X', 'N.Y', 'N.Z'] : name === 'position' ? ['P.X', 'P.Y', 'P.Z'] : ['motion.X', 'motion.Y'];
          out.layers.push({ channels, type: 'float', data: toBase64(readTopDown(renderer, target, channels.length, (k) => new Float32Array(k))) });
        }
        target.dispose();
      }
      half.dispose();
      resolve.dispose();
      renderer.setRenderTarget(null);
      store.exrFrame = out;
    }
  };

  return <div ref={host} style={{ position: 'absolute', inset: 0, width, height }} />;
}
