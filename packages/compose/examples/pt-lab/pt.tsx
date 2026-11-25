/**
 * Path-tracing smoke test (render tier 2, 2026-11-25): three-gpu-pathtracer 0.0.23 inside a
 * Kinema composition. A wet street between two neon-lit slabs: emissive signs lighting glossy
 * ground and walls is what raster cannot do and path tracing does. Each frame accumulates
 * SAMPLES path-traced samples synchronously, so a bake is deterministic and complete.
 */
import { useLayoutEffect, useRef } from 'react';
import * as THREE from 'three';
import { WebGLPathTracer } from 'three-gpu-pathtracer';
import { Composition, continueRender, delayRender, useFrame, useVideoConfig } from '../../src/index.ts';

const SAMPLES = Number((globalThis as { __PT_SAMPLES__?: number }).__PT_SAMPLES__ ?? 64);

function buildScene(): { scene: THREE.Scene; camera: THREE.PerspectiveCamera } {
  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x02030a);
  // Dim night environment so reflections and fill come from the scene's own emitters.
  scene.environmentIntensity = 0.05;
  const camera = new THREE.PerspectiveCamera(40, 16 / 9, 0.1, 500);
  const asphalt = new THREE.MeshPhysicalMaterial({ color: 0x0a0b0f, roughness: 0.12, metalness: 0.0, clearcoat: 1.0, clearcoatRoughness: 0.05 });
  const ground = new THREE.Mesh(new THREE.PlaneGeometry(40, 120), asphalt);
  ground.rotation.x = -Math.PI / 2;
  scene.add(ground);
  const wall = new THREE.MeshStandardMaterial({ color: 0x1a1d26, roughness: 0.5, metalness: 0.3 });
  for (const x of [-7, 7]) {
    const slab = new THREE.Mesh(new THREE.BoxGeometry(4, 30, 100), wall);
    slab.position.set(x, 15, -30);
    scene.add(slab);
  }
  const sign = (hex: number, x: number, y: number, z: number, w: number, h: number, power: number) => {
    const m = new THREE.Mesh(new THREE.BoxGeometry(0.2, h, w), new THREE.MeshStandardMaterial({ color: 0x000000, emissive: hex, emissiveIntensity: power }));
    m.position.set(x, y, z);
    scene.add(m);
  };
  sign(0x36d6ff, -4.85, 6, -10, 6, 1.2, 12);
  sign(0xff3fb4, 4.85, 9, -22, 8, 1.6, 12);
  sign(0xffb36b, -4.85, 4, -34, 3, 3, 10);
  sign(0x36d6ff, 4.85, 3, -46, 10, 0.6, 14);
  const chrome = new THREE.Mesh(new THREE.SphereGeometry(1.2, 64, 32), new THREE.MeshPhysicalMaterial({ color: 0xffffff, metalness: 1, roughness: 0.05 }));
  chrome.position.set(0.8, 1.2, -16);
  scene.add(chrome);
  return { scene, camera };
}

function PathTraced() {
  const frame = useFrame();
  const { width, height, fps } = useVideoConfig();
  const host = useRef<HTMLDivElement>(null);
  const live = useRef<{ renderer: THREE.WebGLRenderer; pt: WebGLPathTracer; camera: THREE.PerspectiveCamera } | null>(null);
  useLayoutEffect(() => {
    const el = host.current;
    if (el === null) return;
    const renderer = new THREE.WebGLRenderer({ antialias: false, preserveDrawingBuffer: true });
    renderer.setPixelRatio(1);
    renderer.setSize(width, height, false);
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    el.appendChild(renderer.domElement);
    const { scene, camera } = buildScene();
    camera.aspect = width / height;
    camera.updateProjectionMatrix();
    const pt = new WebGLPathTracer(renderer);
    pt.renderDelay = 0;
    pt.fadeDuration = 0;
    pt.minSamples = 0;
    pt.rasterizeScene = false;
    pt.bounces = 6;
    pt.tiles.set(1, 1);
    pt.setScene(scene, camera);
    live.current = { renderer, pt, camera };
    return () => {
      pt.dispose();
      renderer.dispose();
      renderer.domElement.remove();
    };
  }, [width, height]);
  useLayoutEffect(() => {
    const l = live.current;
    if (l === null) return;
    const t = frame / fps;
    l.camera.position.set(Math.sin(t * 0.4) * 0.6, 1.6, 8 - t * 2.0);
    l.camera.lookAt(0, 3, -40);
    l.camera.updateMatrixWorld();
    l.pt.updateCamera();
    // Shaders compile asynchronously (KHR_parallel_shader_compile); renderSample does nothing until
    // they are ready, so the frame is held until compilation ends and every sample is taken.
    const handle = delayRender(`path-trace frame ${frame}`, { timeoutInMilliseconds: 120000 });
    // The tracer compiles and links its program over several browser ticks and skips samples
    // until it is ready, so samples are taken one per tick until the count is reached.
    const started = performance.now();
    const step = () => {
      if (l.pt.samples < SAMPLES && performance.now() - started < 110000) {
        l.pt.renderSample();
        setTimeout(step, 0);
        return;
      }
      continueRender(handle);
    };
    step();
  }, [frame, fps]);
  return <div ref={host} style={{ width, height }} />;
}

export default function Root() {
  return <Composition id="pt-lab" width={1920} height={1080} fps={30} durationInFrames={60} component={PathTraced} defaultProps={{}} />;
}
