/** Far more than its picture needs: for trying `kc tune`. */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas } from '../../src/three/index.ts';
const Heavy = () => <CineCanvas samples={16} background="#1c222b" setup={(s, _r, c) => {
  const P = (color: number) => new THREE.MeshStandardMaterial({ color, roughness: 0.5 }); const ground = new THREE.Mesh(new THREE.PlaneGeometry(60, 60).rotateX(-Math.PI / 2), P(0x8a8478)); ground.name = 'ground'; ground.receiveShadow = true; s.add(ground); const fine = new THREE.SphereGeometry(0.4, 512, 256); const dust = new THREE.SphereGeometry(0.004, 24, 16);
  for (let i = 0; i < 60; i++) { const m = new THREE.Mesh(fine, P([0xb34a36, 0x3f6fae, 0xc8a24a, 0x5a8a62][i % 4]!)); m.name = `ball ${i}`; m.position.set(((i % 10) - 4.5) * 1.1, 0.4, -Math.floor(i / 10) * 1.6); m.castShadow = m.receiveShadow = true; s.add(m); } for (let i = 0; i < 400; i++) { const m = new THREE.Mesh(dust, P(0xffffff)); m.position.set(Math.sin(i * 12.9) * 8, 0.3 + (i % 17) * 0.1, Math.cos(i * 7.3) * 8 - 6); s.add(m); }
  for (const [x, z, k] of [[5, 4, 0xfff0dd], [-6, 3, 0xbfd2ff], [0, -9, 0xffffff]] as const) { const l = new THREE.DirectionalLight(k, 1.1); l.position.set(x, 8, z); l.castShadow = true; l.shadow.mapSize.set(4096, 4096); Object.assign(l.shadow.camera, { left: -9, right: 9, top: 9, bottom: -9 }); s.add(l); } s.add(new THREE.HemisphereLight(0x8899bb, 0x554433, 0.6)); c.fov = 40; c.position.set(0, 2.6, 6); c.lookAt(0, 0.3, -2);
}} update={({ scene, frame }) => { scene.getObjectByName('ball 4')!.position.y = 0.4 + Math.abs(Math.sin(frame / 8)); }} />;
export default function Root() { return <Composition id="heavy" component={Heavy} width={1280} height={720} fps={24} durationInFrames={48} defaultProps={{}} />; }
