/**
 * Stylised render modes (UPGRADE-PLAN P20): toon shading and outlines on the materials of a model.
 * The screen modes (ink lines with posterised tones, halftone dots) live in the finishing stage
 * (`post: { ink, halftone }`). These give sequences variety, and are a safe way to show figures (L3).
 *
 * - `applyToon(root, { bands })`: standard materials become toon materials with `bands` hard light
 *   steps, keeping their colour, texture, emissive and transparency.
 * - `addOutlines(root, { width, color })`: the inverted-hull outline, a back-face shell pushed out along
 *   the normals by `width` units: robust, works on any mesh, and stays the same width in the world.
 */
import * as THREE from 'three';
import { mergeVertices } from 'three/examples/jsm/utils/BufferGeometryUtils.js';

/** A gradient map of `bands` hard steps (darkest band at `floor`). */
export function toonGradient(bands = 3, floor = 0.25): THREE.DataTexture {
  const n = Math.max(2, Math.round(bands));
  const data = new Uint8Array(n * 4);
  for (let i = 0; i < n; i++) {
    const v = Math.round(255 * (floor + (1 - floor) * (i / (n - 1))));
    data.set([v, v, v, 255], 4 * i);
  }
  const t = new THREE.DataTexture(data, n, 1, THREE.RGBAFormat);
  t.minFilter = t.magFilter = THREE.NearestFilter;
  t.generateMipmaps = false;
  t.needsUpdate = true;
  return t;
}

/** Replace the standard materials under `root` with toon materials of `bands` light steps. */
export function applyToon(root: THREE.Object3D, opts: { bands?: number; floor?: number } = {}): void {
  const gradient = toonGradient(opts.bands ?? 3, opts.floor ?? 0.25);
  const swap = (m: THREE.Material): THREE.Material => {
    const s = m as THREE.MeshStandardMaterial;
    if (!s.isMeshStandardMaterial) return m;
    const t = new THREE.MeshToonMaterial({
      color: s.color.clone(),
      map: s.map,
      gradientMap: gradient,
      emissive: s.emissive.clone(),
      emissiveMap: s.emissiveMap,
      emissiveIntensity: s.emissiveIntensity,
      transparent: s.transparent,
      opacity: s.opacity,
      side: s.side,
      alphaMap: s.alphaMap,
    });
    t.name = `${s.name || 'material'}-toon`;
    return t;
  };
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh || mesh.userData.kinemaOutline) return;
    mesh.material = Array.isArray(mesh.material) ? mesh.material.map(swap) : swap(mesh.material);
  });
}

/** Add an inverted-hull outline to every mesh under `root`: `width` units, `color` (default near black). */
export function addOutlines(root: THREE.Object3D, opts: { width?: number; color?: THREE.ColorRepresentation } = {}): THREE.Mesh[] {
  const width = opts.width ?? 0.01;
  const material = new THREE.MeshBasicMaterial({ color: opts.color ?? 0x111114, side: THREE.BackSide });
  material.onBeforeCompile = (shader) => {
    shader.uniforms.kOutline = { value: width };
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', '#include <common>\nuniform float kOutline;')
      .replace('#include <begin_vertex>', '#include <begin_vertex>\ntransformed += normalize(normal) * kOutline;');
  };
  // The raw normal attribute: unlit materials never define objectNormal (the shell failed to compile).
  material.customProgramCacheKey = () => 'kinema-outline';
  const made: THREE.Mesh[] = [];
  const meshes: THREE.Mesh[] = [];
  root.traverse((o) => {
    const m = o as THREE.Mesh;
    if (m.isMesh && !m.userData.kinemaOutline) meshes.push(m);
  });
  for (const m of meshes) {
    // A shell with smoothed normals (welded by position): hard-edged meshes like boxes have split
    // normals, and pushing those out leaves separate faces with gaps instead of an enclosing hull.
    const pos = new THREE.BufferGeometry();
    pos.setAttribute('position', m.geometry.attributes.position!.clone());
    if (m.geometry.index) pos.setIndex(m.geometry.index.clone());
    const shellGeo = mergeVertices(pos, 1e-5);
    shellGeo.computeVertexNormals();
    pos.dispose();
    const shell = new THREE.Mesh(shellGeo, material);
    shell.userData.kinemaOutline = true;
    shell.castShadow = false;
    shell.receiveShadow = false;
    m.add(shell);
    made.push(shell);
  }
  return made;
}
