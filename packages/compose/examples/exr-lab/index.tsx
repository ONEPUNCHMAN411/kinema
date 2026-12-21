/** Test scene for float passes: every kind of material, fog, glass, glow, instances and light groups. */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas } from '../../src/three/index.ts';

function setup(scene: THREE.Scene) {
  scene.fog = new THREE.Fog(0x203050, 6, 22);
  const add = (name: string, geo: THREE.BufferGeometry, mat: THREE.Material, x: number, y: number, z: number) => {
    const m = new THREE.Mesh(geo, mat); m.name = name; m.position.set(x, y, z); scene.add(m); return m;
  };
  const ball = new THREE.SphereGeometry(0.8, 48, 32);
  add('floor', new THREE.PlaneGeometry(40, 40).rotateX(-Math.PI / 2), new THREE.MeshStandardMaterial({ color: 0x777777, roughness: 0.6 }), 0, -0.8, 0);
  add('clearcoat', ball, new THREE.MeshPhysicalMaterial({ color: 0xaa2211, roughness: 0.5, clearcoat: 1, clearcoatRoughness: 0.1, emissive: 0x220a00 }), -2.2, 0, 0);
  add('mover', ball, new THREE.MeshStandardMaterial({ color: 0x2266cc, metalness: 0.6, roughness: 0.3 }), 0, 0, 0);
  add('lamp', ball, new THREE.MeshStandardMaterial({ color: 0x111111, emissive: 0xffaa55, emissiveIntensity: 6 }), 2.2, 0, 0);
  add('unlit', new THREE.BoxGeometry(1, 1, 1), new THREE.MeshBasicMaterial({ color: 0x33cc66 }), -3.5, 0, -3);
  add('lambert', new THREE.BoxGeometry(1, 1, 1), new THREE.MeshLambertMaterial({ color: 0xcc99ff }), 3.5, 0, -3);
  add('glass', new THREE.PlaneGeometry(1.6, 1.6), new THREE.MeshStandardMaterial({ color: 0x88ccff, transparent: true, opacity: 0.4 }), 0.4, 0.3, 1.6);
  add('glow', new THREE.PlaneGeometry(1.2, 1.2), new THREE.MeshBasicMaterial({ color: 0x4488ff, transparent: true, opacity: 0.5, blending: THREE.AdditiveBlending, depthWrite: false }), -1, 0.6, 1.4);
  add('shader', new THREE.BoxGeometry(0.7, 0.7, 0.7), new THREE.ShaderMaterial({
    vertexShader: 'varying vec3 p; void main(){ p = position; gl_Position = projectionMatrix * modelViewMatrix * vec4(position,1.); }',
    fragmentShader: 'varying vec3 p; void main(){ gl_FragColor = vec4(abs(p) * 3., 1.); }',
  }), 1.1, -0.4, 1.2);
  const inst = new THREE.InstancedMesh(new THREE.BoxGeometry(0.3, 0.3, 0.3), new THREE.MeshStandardMaterial({ color: 0xffee88 }), 5);
  inst.name = 'boxes';
  for (let i = 0; i < 5; i++) inst.setMatrixAt(i, new THREE.Matrix4().makeTranslation(-2 + i, 1.4, -1));
  scene.add(inst);
  const light = (group: string | null, color: number, power: number, x: number) => {
    const l = new THREE.DirectionalLight(color, power); l.position.set(x, 4, 3); l.castShadow = true;
    if (group) l.userData.kinemaGroup = group; scene.add(l);
  };
  light('key', 0xfff0dd, 2.5, 4); light('rim', 0x66aaff, 1.5, -5); light(null, 0xffffff, 0.4, 0);
  scene.add(new THREE.HemisphereLight(0x8899ff, 0x332211, 0.6));
}

function Lab({ samples = 12 }: { samples?: number }) {
  return <CineCanvas samples={samples} shutter={180} background="#101828" setup={setup}
    lens={() => ({ aperture: 0.03, focus: 7 })}
    update={({ scene, camera, frame }) => {
      camera.position.set(0, 1.2, 7); camera.lookAt(0, 0.1, 0);
      scene.getObjectByName('mover')!.position.x = (frame - 10) * 0.05;
    }} />;
}

export default function Root() {
  return <Composition id="exr-lab" component={Lab} width={640} height={360} fps={24} durationInFrames={24} defaultProps={{}} />;
}
