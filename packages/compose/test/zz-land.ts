import * as THREE from 'three';
import { readFileSync } from 'fs';
import { Land } from '../src/three/land.ts';
const d = `${process.env.HOME}/models/kinema-workspace/people/land/${process.argv[2] ?? 'coast'}`; const f = JSON.parse(readFileSync(`${d}/land.json`, 'utf8')); const b = readFileSync(`${d}/land.bin`); const land = new Land(f, b.buffer.slice(b.byteOffset, b.byteOffset + b.length) as ArrayBuffer);
const cam = new THREE.PerspectiveCamera(50, 1400 / 788, 0.1, 30000); cam.position.set(760, 7, 620); cam.lookAt(560, 0, 700); cam.updateMatrixWorld(); cam.updateProjectionMatrix(); const eye = { at: cam.position, pixel: 2 * Math.tan(25 * Math.PI / 180) / 788, cone: new THREE.Frustum().setFromProjectionMatrix(new THREE.Matrix4().multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse)) };
const run = (n: string, f: () => THREE.BufferGeometry) => { const a = performance.now(); const g = f(); console.log(n, g.index?.count ? g.index.count / 3 : 0, 'triangles', g.attributes.position?.count, 'points', (performance.now() - a).toFixed(0), 'ms'); };
const shape = (m: THREE.Object3D) => (m.userData.film as { shape: (e: unknown) => THREE.BufferGeometry }).shape; run('ground', () => shape(land.ground())(eye)); const w = land.water(); w.update(20); for (const m of w.object.children) run(m.name, () => shape(m)(eye));
