/**
 * <ThreeCanvas>: a three.js scene drawn into the composition, one frame at a time.
 *
 * Determinism: the canvas size is fixed to the composition, the pixel ratio is 1, the
 * drawing buffer is preserved, and the scene is drawn exactly once per React commit. There
 * is no requestAnimationFrame and no clock; motion comes only from the `frame` you read
 * in `update`.
 *
 * Motion blur (`shutter` > 0): the scene is drawn at `samples` sub-frame times across the shutter
 * and the results are averaged. The sub-frames are read back as 8-bit RGBA and summed in a Float32
 * accumulator (JS), so the sum is float but each sub-frame is 8-bit. This runs on any WebGL
 * context; no float render targets are needed.
 *
 * Depth of field (`aperture` > 0): each sample also moves the camera to a point on a disc of radius
 * `aperture` in the camera plane, and aims it at the focus point (`focus` along the view axis), so
 * the focus distance stays sharp and nearer or farther things blur. The same `samples` renders
 * carry both offsets: sample i has sub-frame time i and lens offset i. Shutter and aperture share one
 * accumulator. With both at 0 the path is the single draw it always was.
 */

import { useLayoutEffect, useRef } from 'react';
import * as THREE from 'three';
import { useFrame, useVideoConfig } from '../context.ts';
import { KinemaComposeError } from '../errors.ts';
import { isAudioPass } from '../runtime/store.ts';
import { accumulateSubframe, apertureOffsets, resolveAverage, subframeTimes } from './shutter.ts';

export interface ThreeCameraSpec {
  fov?: number;
  near?: number;
  far?: number;
  position?: [number, number, number];
  lookAt?: [number, number, number];
}

export interface ThreeFrameContext {
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  /** Frame relative to the enclosing Sequence. */
  frame: number;
  fps: number;
  width: number;
  height: number;
}

export interface ThreeCanvasProps {
  camera?: ThreeCameraSpec;
  /** Clear colour. Default: transparent, so the composition background shows through. */
  background?: number | string;
  /** Called once per mount to build the scene (lights, meshes, materials). Gets the renderer too, for PMREM and shadows. */
  setup?: (scene: THREE.Scene, renderer: THREE.WebGLRenderer) => void;
  /**
   * Called on every frame to position things from `frame`. Must be a pure function of it. With
   * `shutter` > 0 it is called with fractional frames (the sub-frame times).
   */
  update?: (context: ThreeFrameContext) => void;
  /** Motion blur: shutter angle in degrees (180 = half a frame). Default 0: one sample, no blur. */
  shutter?: number;
  /**
   * Sub-frames averaged per frame when `shutter` > 0 or `aperture` > 0. Default 8 for shutter alone
   * (unchanged output), 12 when the lens is on.
   */
  samples?: number;
  /** Lens aperture radius in world units. Default 0: pinhole, no depth of field. */
  aperture?: number;
  /**
   * Focus distance in world units along the camera's view axis, or a function of the (possibly
   * fractional) frame. Default: the distance from the camera to the origin.
   */
  focus?: number | ((frame: number) => number);
}

interface Blur {
  width: number;
  height: number;
  /** Float sum of the sub-frames, four channels per pixel. */
  acc: Float32Array;
  /** One sub-frame's bytes, as read back from the canvas. */
  read: Uint8Array;
  /** The averaged result, shown through `texture` by a full-screen quad. */
  out: Uint8Array;
  texture: THREE.DataTexture;
  material: THREE.ShaderMaterial;
  quadScene: THREE.Scene;
  quad: THREE.Mesh;
}

interface Live {
  renderer: THREE.WebGLRenderer;
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  blur?: Blur;
}

function createBlur(width: number, height: number): Blur {
  const size = width * height * 4;
  const out = new Uint8Array(size);
  const texture = new THREE.DataTexture(out, width, height, THREE.RGBAFormat, THREE.UnsignedByteType);
  texture.minFilter = THREE.NearestFilter;
  texture.magFilter = THREE.NearestFilter;
  texture.generateMipmaps = false;
  texture.flipY = false;
  texture.needsUpdate = true;
  const material = new THREE.ShaderMaterial({
    uniforms: { tex: { value: texture } },
    vertexShader: 'varying vec2 vUv; void main() { vUv = position.xy * 0.5 + 0.5; gl_Position = vec4(position.xy, 0.0, 1.0); }',
    fragmentShader: 'uniform sampler2D tex; varying vec2 vUv; void main() { gl_FragColor = texture2D(tex, vUv); }',
    blending: THREE.NoBlending,
    depthTest: false,
    depthWrite: false,
  });
  const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), material);
  // The quad sits at the origin in world space and is drawn in clip space; it must never be culled.
  quad.frustumCulled = false;
  const quadScene = new THREE.Scene();
  quadScene.add(quad);
  return { width, height, acc: new Float32Array(size), read: new Uint8Array(size), out, texture, material, quadScene, quad };
}

function disposeBlur(blur: Blur): void {
  blur.texture.dispose();
  blur.material.dispose();
  blur.quad.geometry.dispose();
}

export function ThreeCanvas(props: ThreeCanvasProps) {
  const frame = useFrame();
  const { width, height, fps } = useVideoConfig();
  const host = useRef<HTMLDivElement>(null);
  const live = useRef<Live | null>(null);
  const latest = useRef(props);
  latest.current = props;

  useLayoutEffect(() => {
    const element = host.current;
    if (element === null) return;
    let renderer: THREE.WebGLRenderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: false, alpha: true, preserveDrawingBuffer: true });
    } catch (cause) {
      throw new KinemaComposeError('RENDER_FAILED', 'WebGL is unavailable for <ThreeCanvas>', {
        hint: 'launch the renderer with WebGL enabled (kc uses --use-angle=swiftshader); on a headless machine without GPU this is still software-rendered',
        cause,
      });
    }
    renderer.setPixelRatio(1);
    renderer.setSize(width, height, false);
    renderer.domElement.style.width = `${width}px`;
    renderer.domElement.style.height = `${height}px`;
    renderer.domElement.style.display = 'block';
    element.appendChild(renderer.domElement);

    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(50, width / height, 0.1, 1000);
    const bg = latest.current.background;
    if (bg !== undefined) {
      scene.background = new THREE.Color(bg);
    }
    latest.current.setup?.(scene, renderer);
    live.current = { renderer, scene, camera };

    return () => {
      if (live.current?.blur) disposeBlur(live.current.blur);
      renderer.dispose();
      renderer.domElement.remove();
      live.current = null;
    };
    // The renderer is created once per mount; resizing happens in the draw effect below.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useLayoutEffect(() => {
    const current = live.current;
    if (current === null) return;
    // The audio pass seeks every frame and captures none: draw nothing.
    if (isAudioPass()) return;
    const { renderer, scene, camera } = current;
    const spec = latest.current.camera ?? {};
    camera.fov = spec.fov ?? 50;
    camera.near = spec.near ?? 0.1;
    camera.far = spec.far ?? 1000;
    camera.aspect = width / height;
    camera.position.set(...(spec.position ?? [0, 0, 5]));
    camera.lookAt(...(spec.lookAt ?? [0, 0, 0]));
    camera.updateProjectionMatrix();
    renderer.setSize(width, height, false);
    const drawAt = (at: number, lens: [number, number] | null) => {
      latest.current.update?.({ scene, camera, frame: at, fps, width, height });
      if (lens === null) {
        renderer.render(scene, camera);
        return;
      }
      // The pose `update` just set is the base; the lens moves the eye and aims it at the focus point.
      const base = { position: camera.position.clone(), quaternion: camera.quaternion.clone(), up: camera.up.clone() };
      const forward = new THREE.Vector3(0, 0, -1).applyQuaternion(base.quaternion);
      const right = new THREE.Vector3(1, 0, 0).applyQuaternion(base.quaternion);
      const up = new THREE.Vector3(0, 1, 0).applyQuaternion(base.quaternion);
      const focusSpec = latest.current.focus;
      const distance = typeof focusSpec === 'function' ? focusSpec(at) : (focusSpec ?? base.position.length());
      if (!(distance > 0) || !Number.isFinite(distance)) {
        throw new KinemaComposeError('BAD_ARGS', `<ThreeCanvas> focus must be a positive distance, got ${distance}`);
      }
      const target = base.position.clone().addScaledVector(forward, distance);
      camera.position.copy(base.position).addScaledVector(right, lens[0]).addScaledVector(up, lens[1]);
      camera.up.copy(base.up);
      camera.lookAt(target);
      renderer.render(scene, camera);
      camera.position.copy(base.position);
      camera.quaternion.copy(base.quaternion);
      camera.up.copy(base.up);
    };

    const shutter = latest.current.shutter ?? 0;
    const aperture = latest.current.aperture ?? 0;
    if (!(shutter > 0) && !(aperture > 0)) {
      drawAt(frame, null);
      return;
    }

    // Shutter and lens: draw `count` samples, read each back, sum them in floats, then show the mean.
    const count = Math.max(1, Math.floor(latest.current.samples ?? (aperture > 0 ? 12 : 8)));
    if (current.blur === undefined || current.blur.width !== width || current.blur.height !== height) {
      if (current.blur) disposeBlur(current.blur);
      current.blur = createBlur(width, height);
    }
    const blur = current.blur;
    const gl = renderer.getContext();
    blur.acc.fill(0);
    const times = shutter > 0 ? subframeTimes(frame, shutter, count) : new Array<number>(count).fill(frame);
    const lenses = aperture > 0 ? apertureOffsets(count, aperture) : null;
    for (let i = 0; i < count; i += 1) {
      drawAt(times[i]!, lenses === null ? null : lenses[i]!);
      gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, blur.read);
      accumulateSubframe(blur.acc, blur.read);
    }
    resolveAverage(blur.acc, count, blur.out);
    blur.texture.needsUpdate = true;
    renderer.render(blur.quadScene, camera);
  });

  return <div ref={host} style={{ position: 'absolute', inset: 0, width, height }} />;
}
