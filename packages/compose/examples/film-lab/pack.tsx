/** A small scene with a picture on it, glass and something that moves: drawn here and by `kin film trace` it must be the same. No photons: which of them comes first is up to the card, and sums round differently. */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { FilmCanvas } from '../../src/three/index.ts';
const Small = () => <FilmCanvas samples={24} photons={0} background="#203040" setup={(s, _r, c) => {
  const g = new OffscreenCanvas(256, 256); const p = g.getContext('2d')!; for (let i = 0; i < 64; i++) { p.fillStyle = `hsl(${i * 29} 60% ${30 + (i % 5) * 10}%)`; p.fillRect((i % 8) * 32, (i >> 3) * 32, 32, 32); } const t = new THREE.CanvasTexture(g as unknown as HTMLCanvasElement); t.colorSpace = THREE.SRGBColorSpace;
  s.add(new THREE.Mesh(new THREE.PlaneGeometry(6, 6).rotateX(-Math.PI / 2), new THREE.MeshStandardMaterial({ map: t, roughness: 0.6 }))); const b = new THREE.Mesh(new THREE.SphereGeometry(0.4, 48, 32), new THREE.MeshPhysicalMaterial({ transmission: 1, thickness: 1, roughness: 0 })); b.position.set(0.3, 0.4, 0); const m = new THREE.Mesh(new THREE.BoxGeometry(0.4, 0.4, 0.4), new THREE.MeshStandardMaterial({ color: 0xcc4422 })); m.name = 'mover'; m.position.set(-0.8, 0.2, 0.2); const l = new THREE.DirectionalLight(0xffeedd, 3); l.position.set(2, 3, 1); s.add(b, m, l, new THREE.HemisphereLight(0x8899bb, 0x443322, 1)); c.fov = 35; c.position.set(0, 1.4, 3.4); c.lookAt(0, 0.3, 0);
}} update={({ scene, frame }) => { scene.getObjectByName('mover')!.position.x = -0.8 + frame * 0.1; }} />;
export default function Root() { return <Composition id="film-pack" component={Small} width={192} height={108} fps={24} durationInFrames={3} defaultProps={{}} />; }
