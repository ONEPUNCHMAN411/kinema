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

import { useLayoutEffect, useRef } from 'react';
import * as THREE from 'three';
import { useFrame, useVideoConfig } from '../context.ts';
import { reportCamera, reportInk3D } from '../runtime/motion.ts';
import { isMotionSampleFrame } from '../render/motionManifest.ts';
import { probeInk } from './inkProbe.ts';
import { isAudioPass, store } from '../runtime/store.ts';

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
}

export interface CinePost {
  exposure: number;
  bloomStrength: number;
  bloomThreshold: number;
  vignette: number;
  grain: number;
  aberration: number;
  /** Lift in linear units added before tone mapping (milky blacks); keep tiny. */
  lift: number;
  /** Saturation after tone mapping (1 = unchanged). */
  saturation: number;
  /** Split-tone strength: shadows toward blue, highlights toward warm (0 = off). */
  split: number;
}

export interface CineCanvasProps {
  samples?: number;
  /** Shutter angle in degrees. 180 is the film default. */
  shutter?: number;
  background: string;
  setup: (scene: THREE.Scene, renderer: THREE.WebGLRenderer, camera: THREE.PerspectiveCamera) => void;
  update: (ctx: CineContext) => void;
  lens?: (frame: number) => CineLens;
  post?: (frame: number) => Partial<CinePost>;
  /**
   * Called for each sample after the lens has moved the eye, before the draw, with the pose `update`
   * set. Lets a scene keep things at infinity (a star field) from smearing into lens-sample rings.
   */
  onSample?: (camera: THREE.PerspectiveCamera, base: { position: THREE.Vector3; quaternion: THREE.Quaternion }) => void;
}

const POST_DEFAULT: CinePost = {
  exposure: 1,
  bloomStrength: 0.08,
  bloomThreshold: 1.0,
  vignette: 0.28,
  grain: 0.035,
  aberration: 0.0012,
  lift: 0,
  saturation: 1,
  split: 0,
};

const QUAD_VS = /* glsl */ `
varying vec2 vUv;
void main() { vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }
`;

const ACCUM_FS = /* glsl */ `
uniform sampler2D accum;
uniform sampler2D sampleTex;
varying vec2 vUv;
void main() { gl_FragColor = texture2D(accum, vUv) + vec4(texture2D(sampleTex, vUv).rgb, 1.0); }
`;

const PREFILTER_FS = /* glsl */ `
uniform sampler2D src;
uniform float count;
uniform float threshold;
uniform vec2 texel;
varying vec2 vUv;
vec3 tap(vec2 o) { return texture2D(src, vUv + o * texel).rgb / count; }
void main() {
  vec3 c = (tap(vec2(-1.0, -1.0)) + tap(vec2(1.0, -1.0)) + tap(vec2(-1.0, 1.0)) + tap(vec2(1.0, 1.0))) * 0.25;
  float l = max(c.r, max(c.g, c.b));
  float knee = threshold * 0.5;
  float soft = clamp(l - threshold + knee, 0.0, 2.0 * knee);
  soft = soft * soft / (4.0 * knee + 1e-4);
  float w = max(soft, l - threshold) / max(l, 1e-4);
  gl_FragColor = vec4(c * w, 1.0);
}
`;

const DOWN_FS = /* glsl */ `
uniform sampler2D src;
uniform vec2 texel;
varying vec2 vUv;
void main() {
  vec3 c = texture2D(src, vUv).rgb * 4.0;
  c += texture2D(src, vUv + vec2(-1.0, -1.0) * texel).rgb;
  c += texture2D(src, vUv + vec2( 1.0, -1.0) * texel).rgb;
  c += texture2D(src, vUv + vec2(-1.0,  1.0) * texel).rgb;
  c += texture2D(src, vUv + vec2( 1.0,  1.0) * texel).rgb;
  gl_FragColor = vec4(c / 8.0, 1.0);
}
`;

const UP_FS = /* glsl */ `
uniform sampler2D low;
uniform sampler2D cur;
uniform vec2 texel;
varying vec2 vUv;
void main() {
  vec3 c = vec3(0.0);
  c += texture2D(low, vUv + vec2(-2.0, 0.0) * texel).rgb;
  c += texture2D(low, vUv + vec2( 2.0, 0.0) * texel).rgb;
  c += texture2D(low, vUv + vec2(0.0, -2.0) * texel).rgb;
  c += texture2D(low, vUv + vec2(0.0,  2.0) * texel).rgb;
  c += texture2D(low, vUv + vec2(-1.0, -1.0) * texel).rgb * 2.0;
  c += texture2D(low, vUv + vec2( 1.0, -1.0) * texel).rgb * 2.0;
  c += texture2D(low, vUv + vec2(-1.0,  1.0) * texel).rgb * 2.0;
  c += texture2D(low, vUv + vec2( 1.0,  1.0) * texel).rgb * 2.0;
  gl_FragColor = vec4(c / 12.0 + texture2D(cur, vUv).rgb, 1.0);
}
`;

const FINAL_FS = /* glsl */ `
uniform sampler2D accum;
uniform sampler2D bloom;
uniform float count;
uniform float exposure;
uniform float bloomStrength;
uniform float vignette;
uniform float grain;
uniform float aberration;
uniform float lift;
uniform float saturation;
uniform float split;
uniform float frame;
uniform vec2 resolution;
varying vec2 vUv;

vec3 hdr(vec2 uv) {
  return texture2D(accum, uv).rgb / count + texture2D(bloom, uv).rgb * bloomStrength;
}
// ACES fitted (Stephen Hill), the curve three.js uses for ACESFilmicToneMapping.
vec3 rrtOdt(vec3 v) {
  vec3 a = v * (v + 0.0245786) - 0.000090537;
  vec3 b = v * (0.983729 * v + 0.4329510) + 0.238081;
  return a / b;
}
vec3 aces(vec3 color) {
  const mat3 inM = mat3(vec3(0.59719, 0.07600, 0.02840), vec3(0.35458, 0.90834, 0.13383), vec3(0.04823, 0.01566, 0.83777));
  const mat3 outM = mat3(vec3(1.60475, -0.10208, -0.00327), vec3(-0.53108, 1.10813, -0.07276), vec3(-0.07367, -0.00605, 1.07602));
  color *= exposure / 0.6;
  color = inM * color;
  color = rrtOdt(color);
  color = outM * color;
  return clamp(color, 0.0, 1.0);
}
vec3 srgb(vec3 c) {
  return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c));
}
float hash(vec2 p) {
  vec3 p3 = fract(vec3(p.xyx) * 0.1031);
  p3 += dot(p3, p3.yzx + 33.33);
  return fract((p3.x + p3.y) * p3.z);
}
void main() {
  vec2 d = vUv - 0.5;
  vec3 c;
  c.r = hdr(vUv - d * aberration).r;
  c.g = hdr(vUv).g;
  c.b = hdr(vUv + d * aberration).b;
  c += lift;
  vec3 mapped = aces(c);
  float l0 = dot(mapped, vec3(0.2126, 0.7152, 0.0722));
  mapped = mix(vec3(l0), mapped, saturation);
  mapped += split * (vec3(-0.004, 0.002, 0.012) * (1.0 - smoothstep(0.0, 0.45, l0)) + vec3(0.022, 0.008, -0.014) * smoothstep(0.45, 1.0, l0));
  mapped = clamp(mapped, 0.0, 1.0);
  float v = 1.0 - vignette * smoothstep(0.25, 0.95, length(d * vec2(resolution.x / resolution.y, 1.0)) * 0.9);
  mapped *= v;
  vec3 outc = srgb(mapped);
  float n = hash(vUv * resolution + vec2(frame * 17.0, frame * 31.0)) + hash(vUv * resolution * 1.7 + vec2(frame * 7.0, 3.0)) - 1.0;
  float luma = dot(outc, vec3(0.299, 0.587, 0.114));
  outc += n * grain * (0.6 + 0.4 * (1.0 - luma));
  gl_FragColor = vec4(outc, 1.0);
}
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
  renderer: THREE.WebGLRenderer;
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  sampleRT: THREE.WebGLRenderTarget;
  acc: [THREE.WebGLRenderTarget, THREE.WebGLRenderTarget];
  bloomDown: THREE.WebGLRenderTarget[];
  bloomUp: THREE.WebGLRenderTarget[];
  quadScene: THREE.Scene;
  quadCamera: THREE.OrthographicCamera;
  quad: THREE.Mesh;
  accumMat: THREE.ShaderMaterial;
  prefilterMat: THREE.ShaderMaterial;
  downMat: THREE.ShaderMaterial;
  upMat: THREE.ShaderMaterial;
  finalMat: THREE.ShaderMaterial;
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
  const bloomDown: THREE.WebGLRenderTarget[] = [];
  const bloomUp: THREE.WebGLRenderTarget[] = [];
  let w = Math.floor(width / 2);
  let h = Math.floor(height / 2);
  for (let i = 0; i < 6; i++) {
    bloomDown.push(rt(Math.max(w, 1), Math.max(h, 1)));
    bloomUp.push(rt(Math.max(w, 1), Math.max(h, 1)));
    w = Math.floor(w / 2);
    h = Math.floor(h / 2);
  }
  const quadScene = new THREE.Scene();
  const quadCamera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
  const accumMat = material(ACCUM_FS, { accum: { value: null }, sampleTex: { value: null } });
  const prefilterMat = material(PREFILTER_FS, { src: { value: null }, count: { value: 1 }, threshold: { value: 1 }, texel: { value: new THREE.Vector2() } });
  const downMat = material(DOWN_FS, { src: { value: null }, texel: { value: new THREE.Vector2() } });
  const upMat = material(UP_FS, { low: { value: null }, cur: { value: null }, texel: { value: new THREE.Vector2() } });
  const finalMat = material(FINAL_FS, {
    accum: { value: null },
    bloom: { value: null },
    count: { value: 1 },
    exposure: { value: 1 },
    bloomStrength: { value: 0 },
    vignette: { value: 0 },
    grain: { value: 0 },
    aberration: { value: 0 },
    lift: { value: 0 },
    saturation: { value: 1 },
    split: { value: 0 },
    frame: { value: 0 },
    resolution: { value: new THREE.Vector2(width, height) },
  });
  const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), accumMat);
  quad.frustumCulled = false;
  quadScene.add(quad);
  return { renderer, scene, camera, sampleRT, acc, bloomDown, bloomUp, quadScene, quadCamera, quad, accumMat, prefilterMat, downMat, upMat, finalMat };
}

function pass(p: Pipeline, mat: THREE.ShaderMaterial, target: THREE.WebGLRenderTarget | null): void {
  p.quad.material = mat;
  p.renderer.setRenderTarget(target);
  p.renderer.render(p.quadScene, p.quadCamera);
}

export function CineCanvas(props: CineCanvasProps) {
  const frame = useFrame();
  const { width, height, fps, durationInFrames } = useVideoConfig();
  const host = useRef<HTMLDivElement>(null);
  const live = useRef<Pipeline | null>(null);
  const latest = useRef(props);
  latest.current = props;

  useLayoutEffect(() => {
    const element = host.current;
    if (element === null) return;
    const p = build(width, height, element, store.preview?.scale ?? 1);
    p.scene.background = new THREE.Color(latest.current.background);
    latest.current.setup(p.scene, p.renderer, p.camera);
    live.current = p;
    return () => {
      p.renderer.dispose();
      p.renderer.domElement.remove();
      live.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useLayoutEffect(() => {
    const p = live.current;
    if (p === null) return;
    // The audio pass seeks every frame and captures none: draw nothing.
    if (isAudioPass()) return;
    const props = latest.current;
    const n = Math.max(1, store.preview?.samples ?? props.samples ?? 16);
    const shutter = (props.shutter ?? 180) / 360;
    const { renderer, scene, camera } = p;

    // The pose this frame is drawn around (the shutter centre, before any lens offset) is what the
    // motion manifest records, so CAMERA-JERK and the other camera checks can see a 3D camera.
    camera.clearViewOffset();
    props.update({ scene, camera, renderer, frame, baseFrame: frame, sample: -1, fps, width, height });
    // Bakes only: how much of each 3D letter this frame shows, for TYPE-INK-HIDDEN.
    reportInk3D(store.preview === null && isMotionSampleFrame(frame, durationInFrames) ? { words: probeInk(renderer, scene, camera) } : null);
    {
      const look = new THREE.Vector3(0, 0, -3).applyQuaternion(camera.quaternion).add(camera.position);
      reportCamera({ eye: [camera.position.x, camera.position.y, camera.position.z], look: [look.x, look.y, look.z], fov: camera.fov });
    }

    // Clear the accumulator.
    renderer.setRenderTarget(p.acc[0]);
    renderer.setClearColor(0x000000, 0);
    renderer.clear(true, false, false);
    let read = 0;

    for (let i = 0; i < n; i++) {
      const t = frame + shutter * ((i + 0.5) / n - 0.5);
      camera.clearViewOffset();
      props.update({ scene, camera, renderer, frame: t, baseFrame: frame, sample: i, fps, width, height });
      const basePose = { position: camera.position.clone(), quaternion: camera.quaternion.clone() };
      // Lens: move the eye across the aperture disc, aimed at the focus point.
      const lens = props.lens?.(t);
      if (lens !== undefined && lens.aperture > 0) {
        const forward = new THREE.Vector3(0, 0, -1).applyQuaternion(camera.quaternion);
        const right = new THREE.Vector3(1, 0, 0).applyQuaternion(camera.quaternion);
        const up = new THREE.Vector3(0, 1, 0).applyQuaternion(camera.quaternion);
        const target = camera.position.clone().addScaledVector(forward, lens.focus);
        const r = lens.aperture * Math.sqrt((i + 0.5) / n);
        const a = i * 2.399963229728653;
        camera.position.addScaledVector(right, Math.cos(a) * r).addScaledVector(up, Math.sin(a) * r);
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
      camera.updateMatrixWorld();
      props.onSample?.(camera, basePose);
      renderer.setRenderTarget(p.sampleRT);
      renderer.setClearColor(new THREE.Color(props.background), 1);
      renderer.clear(true, true, true);
      renderer.render(scene, camera);
      camera.clearViewOffset();
      // acc[1 - read] = acc[read] + sample
      p.accumMat.uniforms.accum.value = p.acc[read].texture;
      p.accumMat.uniforms.sampleTex.value = p.sampleRT.texture;
      pass(p, p.accumMat, p.acc[1 - read]);
      read = 1 - read;
    }

    const post = { ...POST_DEFAULT, ...(props.post?.(frame) ?? {}) };
    const accTex = p.acc[read].texture;
    // Bloom pyramid.
    p.prefilterMat.uniforms.src.value = accTex;
    p.prefilterMat.uniforms.count.value = n;
    p.prefilterMat.uniforms.threshold.value = post.bloomThreshold;
    (p.prefilterMat.uniforms.texel.value as THREE.Vector2).set(0.5 / width, 0.5 / height);
    pass(p, p.prefilterMat, p.bloomDown[0]);
    for (let i = 1; i < p.bloomDown.length; i++) {
      const src = p.bloomDown[i - 1];
      p.downMat.uniforms.src.value = src.texture;
      (p.downMat.uniforms.texel.value as THREE.Vector2).set(1 / src.width, 1 / src.height);
      pass(p, p.downMat, p.bloomDown[i]);
    }
    const last = p.bloomDown.length - 1;
    let low = p.bloomDown[last];
    for (let i = last - 1; i >= 0; i--) {
      p.upMat.uniforms.low.value = low.texture;
      p.upMat.uniforms.cur.value = p.bloomDown[i].texture;
      (p.upMat.uniforms.texel.value as THREE.Vector2).set(1 / low.width, 1 / low.height);
      pass(p, p.upMat, p.bloomUp[i]);
      low = p.bloomUp[i];
    }
    const u = p.finalMat.uniforms;
    u.accum.value = accTex;
    u.bloom.value = p.bloomUp[0].texture;
    u.count.value = n;
    u.exposure.value = post.exposure;
    u.bloomStrength.value = post.bloomStrength;
    u.vignette.value = post.vignette;
    u.grain.value = post.grain;
    u.aberration.value = post.aberration;
    u.lift.value = post.lift;
    u.saturation.value = post.saturation;
    u.split.value = post.split;
    u.frame.value = frame;
    pass(p, p.finalMat, null);
  });

  return <div ref={host} style={{ position: 'absolute', inset: 0, width, height }} />;
}
