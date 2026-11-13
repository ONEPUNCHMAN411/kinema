/**
 * <ThreeCanvas>: a three.js scene drawn into the composition, one frame at a time.
 *
 * Determinism: the canvas size is fixed to the composition, the pixel ratio is 1, the
 * drawing buffer is preserved, and the scene is drawn exactly once per React commit. There
 * is no requestAnimationFrame and no clock; motion comes only from the `frame` you read
 * in `update`.
 */

import { useLayoutEffect, useRef } from 'react';
import * as THREE from 'three';
import { useFrame, useVideoConfig } from '../context.ts';
import { KinemaComposeError } from '../errors.ts';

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
  /** Called once per mount to build the scene (lights, meshes, materials). */
  setup?: (scene: THREE.Scene) => void;
  /** Called on every frame to position things from `frame`. Must be a pure function of it. */
  update?: (context: ThreeFrameContext) => void;
}

interface Live {
  renderer: THREE.WebGLRenderer;
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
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
    latest.current.setup?.(scene);
    live.current = { renderer, scene, camera };

    return () => {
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
    latest.current.update?.({ scene, camera, frame, fps, width, height });
    renderer.render(scene, camera);
  });

  return <div ref={host} style={{ position: 'absolute', inset: 0, width, height }} />;
}
