/** Test rooms for bounce light, shared by the raster and the path-traced composition. */
import * as THREE from 'three';

export type Room = 'cornell' | 'window' | 'gallery';
const std = (color: THREE.ColorRepresentation, roughness = 0.95, metalness = 0) => new THREE.MeshStandardMaterial({ color, roughness, metalness });
const rgb = (r: number, g: number, b: number) => new THREE.Color().setRGB(r, g, b, THREE.LinearSRGBColorSpace);

export function room(scene: THREE.Scene, kind: Room): { eye: THREE.Vector3; look: THREE.Vector3; fov: number } {
  const add = (g: THREE.BufferGeometry, m: THREE.Material, x: number, y: number, z: number, ry = 0) => { const o = new THREE.Mesh(g, m); o.position.set(x, y, z); o.rotation.y = ry; o.castShadow = o.receiveShadow = true; scene.add(o); return o; };
  const wall = (w: number, h: number, d: number, m: THREE.Material, x: number, y: number, z: number) => add(new THREE.BoxGeometry(w, h, d), m, x, y, z);
  if (kind === 'cornell') {
    const white = std(rgb(0.73, 0.73, 0.73)); wall(4.4, 0.2, 4.4, white, 0, -0.1, 0); wall(4.4, 0.2, 4.4, white, 0, 4.1, 0); wall(4.4, 4, 0.2, white, 0, 2, -2.1); wall(0.2, 4, 4, std(rgb(0.63, 0.06, 0.05)), -2.1, 2, 0); wall(0.2, 4, 4, std(rgb(0.14, 0.45, 0.09)), 2.1, 2, 0);
    add(new THREE.BoxGeometry(1.15, 2.4, 1.15), white, -0.7, 1.2, -0.65, 0.3); add(new THREE.BoxGeometry(1.15, 1.15, 1.15), white, 0.75, 0.575, 0.6, -0.3); const s = new THREE.SpotLight(0xffffff, 60, 0, 1.25, 0.25, 2); s.position.set(0, 3.9, 0); s.target.position.set(0, 0, 0); s.castShadow = true; s.shadow.mapSize.set(2048, 2048); s.shadow.bias = -0.0005; s.shadow.normalBias = 0.01; scene.add(s, s.target);
    return { eye: new THREE.Vector3(0, 2, 7.4), look: new THREE.Vector3(0, 2, 0), fov: 38 };
  }
  if (kind === 'window') {
    // A dim room, one patch of sun: everything else is bounce.
    const plaster = std(rgb(0.72, 0.68, 0.6)); wall(6.4, 0.2, 5.4, std(rgb(0.36, 0.2, 0.1), 0.55), 0, -0.1, 0); wall(6.4, 0.2, 5.4, plaster, 0, 3.1, 0); wall(6.4, 3, 0.2, plaster, 0, 1.5, -2.6); wall(0.2, 3, 5.4, std(rgb(0.12, 0.3, 0.42)), 3.1, 1.5, 0); wall(6.4, 3, 0.2, plaster, 0, 1.5, 2.6);
    wall(0.2, 0.8, 5.4, plaster, -3.1, 0.4, 0); wall(0.2, 0.6, 5.4, plaster, -3.1, 2.7, 0); wall(0.2, 1.6, 1.9, plaster, -3.1, 1.6, -1.75); wall(0.2, 1.6, 1.9, plaster, -3.1, 1.6, 1.75); add(new THREE.BoxGeometry(1.5, 0.1, 0.9), std(rgb(0.5, 0.32, 0.16), 0.3), 0.3, 0.78, -0.9); for (const [x, z] of [[-0.35, -1.25], [0.95, -1.25], [-0.35, -0.55], [0.95, -0.55]]) wall(0.08, 0.74, 0.08, std(rgb(0.5, 0.32, 0.16), 0.4), x!, 0.37, z!); add(new THREE.SphereGeometry(0.24, 48, 32), std(rgb(0.75, 0.12, 0.05), 0.25), 0.4, 1.07, -0.9); add(new THREE.BoxGeometry(1.1, 0.9, 1.1), std(rgb(0.8, 0.62, 0.12)), 1.9, 0.45, 0.8, 0.5);
    const sun = new THREE.DirectionalLight(new THREE.Color(1, 0.86, 0.68), 14); sun.position.set(-8, 7.4, 1.4); sun.castShadow = true; Object.assign(sun.shadow.camera, { left: -6, right: 6, top: 6, bottom: -6, near: 0.5, far: 30 }); sun.shadow.mapSize.set(4096, 4096); sun.shadow.bias = -0.0004; sun.shadow.normalBias = 0.01; scene.add(sun, new THREE.HemisphereLight(new THREE.Color(0.45, 0.62, 1), new THREE.Color(0.2, 0.2, 0.2), 2.4));
    return { eye: new THREE.Vector3(-1.9, 1.55, 2.3), look: new THREE.Vector3(1.1, 1.05, -1.2), fov: 62 };
  }
  // Glowing panels, a polished floor, chrome and lacquer: light only from things that shine.
  const dark = std(rgb(0.3, 0.3, 0.32)); wall(9, 0.2, 9, std(rgb(0.16, 0.16, 0.18), 0.12), 0, -0.1, 0); wall(9, 4, 0.2, dark, 0, 2, -4.4); wall(0.2, 4, 9, dark, -4.4, 2, 0); wall(0.2, 4, 9, dark, 4.4, 2, 0); wall(9, 0.2, 9, dark, 0, 4.1, 0); const glow = (r: number, g: number, b: number, k: number) => { const m = std(0x000000); m.emissive = rgb(r, g, b); m.emissiveIntensity = k; return m; };
  wall(0.08, 2.4, 1.6, glow(1, 0.32, 0.08, 14), -4.2, 1.7, -1.4); wall(1.8, 2.4, 0.08, glow(0.1, 0.45, 1, 12), 1.9, 1.7, -4.2); add(new THREE.SphereGeometry(0.8, 64, 48), std(rgb(0.95, 0.95, 0.95), 0.04, 1), -0.9, 0.8, -1.4); add(new THREE.SphereGeometry(0.55, 64, 48), std(rgb(0.8, 0.8, 0.8)), 0.8, 0.55, -0.3); add(new THREE.TorusKnotGeometry(0.42, 0.15, 160, 32), std(rgb(0.7, 0.04, 0.04), 0.18), 2.2, 0.75, -1.9);
  return { eye: new THREE.Vector3(0.6, 1.7, 4), look: new THREE.Vector3(0.2, 1.05, -1.6), fov: 52 };
}
