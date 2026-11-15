import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { addLitCube, LIT_CUBE_CAMERA } from '../src/three/testScene.ts';
import { ThreeCanvas, type ThreeCanvasProps } from '../src/three/ThreeCanvas.tsx';

describe('three track', () => {
  test('the lit cube scene has a cube, a key light and a fill light', () => {
    const scene = new THREE.Scene();
    const mesh = addLitCube(scene);
    const lights = scene.children.filter((c) => (c as THREE.Light).isLight);
    expect(mesh.geometry).toBeInstanceOf(THREE.BoxGeometry);
    expect(mesh.material).toBeInstanceOf(THREE.MeshStandardMaterial);
    expect(lights.length).toBe(2);
  });

  test('the reference camera looks at the origin from a fixed position', () => {
    expect(LIT_CUBE_CAMERA.lookAt).toEqual([0, 0, 0]);
    expect(LIT_CUBE_CAMERA.position).toHaveLength(3);
  });

  test('ThreeCanvas is a function component export', () => {
    expect(typeof ThreeCanvas).toBe('function');
  });

  test('ThreeCanvas props accept the lens (aperture, focus as a number or a function) and setup with a renderer', () => {
    // Compile-time check (tsc runs over test/): these literals must type-check against the props.
    const fixed: ThreeCanvasProps = { aperture: 0.05, focus: 4, shutter: 180, samples: 16 };
    const moving: ThreeCanvasProps = { aperture: 0.05, focus: (frame: number) => 4 + 0 * frame };
    const setup: NonNullable<ThreeCanvasProps['setup']> = (scene: THREE.Scene, renderer: THREE.WebGLRenderer) => {
      void scene;
      void renderer;
    };
    expect(fixed.aperture).toBe(0.05);
    expect(typeof moving.focus).toBe('function');
    expect(typeof setup).toBe('function');
  });
});
