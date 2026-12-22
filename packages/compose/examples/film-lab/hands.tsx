/** A small stage for trying the editor of kc preview (key E). */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas } from '../../src/three/index.ts';
const Table = () => <CineCanvas samples={8} background="#2b3038" setup={(s, _r, c) => {
  const P = (color: number, o: THREE.MeshStandardMaterialParameters = {}) => new THREE.MeshStandardMaterial({ color, roughness: 0.55, ...o }); const put = (n: string, g: THREE.BufferGeometry, m: THREE.Material, x: number, y: number, z: number) => { const o = new THREE.Mesh(g, m); o.name = n; o.position.set(x, y, z); s.add(o); return o; };
  put('floor', new THREE.PlaneGeometry(12, 12).rotateX(-Math.PI / 2), P(0x8d8578), 0, 0, 0); put('box', new THREE.BoxGeometry(0.8, 0.8, 0.8), P(0xc4502f), -1, 0.4, 0); put('ball', new THREE.SphereGeometry(0.45, 48, 32), P(0x3f74c9, { roughness: 0.25 }), 0.9, 0.45, 0.3); put('post', new THREE.CylinderGeometry(0.12, 0.16, 1.6, 32), P(0xd9d2c3), 0, 0.8, -1.1); const l = new THREE.DirectionalLight(0xfff1dd, 2.6); l.name = 'sun'; l.position.set(3, 5, 2); s.add(l, new THREE.HemisphereLight(0x9fb4d8, 0x6a5a48, 1.1)); c.fov = 38; c.position.set(0.4, 1.9, 5); c.lookAt(0, 0.5, 0);
}} update={() => {}} />;
export default function Root() { return <Composition id="table" component={Table} width={960} height={540} fps={24} durationInFrames={72} defaultProps={{}} />; }
