/** Renderer probe: glass, metal, a lit floor, HDRI reflections and one line of type. */

import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { useHdr } from '../../src/three/index.ts';
import { CineCanvas } from '../../src/three/index.ts';
import { SANS, useFonts } from './fonts.ts';

function textTexture(text: string, font: string, color: string, w: number, h: number): THREE.CanvasTexture {
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  const g = c.getContext('2d')!;
  g.clearRect(0, 0, w, h);
  g.fillStyle = color;
  g.font = font;
  g.textBaseline = 'middle';
  g.fillText(text, 40, h / 2);
  const t = new THREE.CanvasTexture(c);
  t.colorSpace = THREE.SRGBColorSpace;
  t.anisotropy = 8;
  return t;
}

function Probe() {
  const hdr = useHdr('assets/hdri/studio_small_09_2k.hdr');
  const fonts = useFonts();
  if (hdr === undefined || !fonts) return null;
  return (
    <CineCanvas
      samples={24}
      background="#07080a"
      setup={(scene, renderer) => {
        const pm = new THREE.PMREMGenerator(renderer);
        scene.environment = pm.fromEquirectangular(hdr).texture;
        scene.environmentIntensity = 0.35;
        const floor = new THREE.Mesh(
          new THREE.PlaneGeometry(40, 40),
          new THREE.MeshStandardMaterial({ color: 0x0b0c0e, roughness: 0.32, metalness: 0.0 }),
        );
        floor.rotation.x = -Math.PI / 2;
        floor.receiveShadow = true;
        scene.add(floor);
        const glass = new THREE.Mesh(
          new THREE.BoxGeometry(1.6, 1.0, 0.12, 1, 1, 1),
          new THREE.MeshPhysicalMaterial({ color: 0xffffff, transmission: 1, thickness: 0.12, roughness: 0.08, ior: 1.5, metalness: 0 }),
        );
        glass.position.set(-0.6, 0.62, 0);
        glass.rotation.y = 0.35;
        glass.castShadow = true;
        scene.add(glass);
        const sphere = new THREE.Mesh(
          new THREE.SphereGeometry(0.4, 96, 64),
          new THREE.MeshPhysicalMaterial({ color: 0xd9dde3, metalness: 1, roughness: 0.18, clearcoat: 0.6 }),
        );
        sphere.position.set(0.9, 0.4, 0.3);
        sphere.castShadow = true;
        scene.add(sphere);
        const label = new THREE.Mesh(
          new THREE.PlaneGeometry(1.4, 0.35),
          new THREE.MeshBasicMaterial({ map: textTexture('kinema', `600 140px ${SANS}`, '#f2f2f0', 1024, 256), transparent: true }),
        );
        label.position.set(-0.6, 0.62, 0.08);
        label.rotation.y = 0.35;
        scene.add(label);
        const strip = new THREE.Mesh(
          new THREE.BoxGeometry(3, 0.02, 0.02),
          new THREE.MeshBasicMaterial({ color: new THREE.Color(1.0, 0.55, 0.22).multiplyScalar(6) }),
        );
        strip.position.set(0, 0.01, 0.9);
        scene.add(strip);
        const key = new THREE.SpotLight(0xfff1e0, 60, 20, 0.5, 0.6, 2);
        key.position.set(-3, 4, 3);
        key.castShadow = true;
        key.shadow.mapSize.set(2048, 2048);
        key.shadow.bias = -0.0002;
        scene.add(key);
        const rim = new THREE.SpotLight(0x9fc3ff, 40, 20, 0.6, 0.8, 2);
        rim.position.set(3, 2.5, -3);
        scene.add(rim);
      }}
      update={({ camera, frame }) => {
        const a = 0.2 + frame * 0.004;
        camera.fov = 32;
        camera.position.set(Math.sin(a) * 4.2, 1.4, Math.cos(a) * 4.2);
        camera.lookAt(0, 0.55, 0);
      }}
      lens={() => ({ aperture: 0.03, focus: 4.1 })}
      post={() => ({ exposure: 1.1, bloomStrength: 0.12 })}
    />
  );
}

export default function Root() {
  return <Composition id="probe" width={1920} height={1080} fps={60} durationInFrames={120} component={Probe} defaultProps={{}} />;
}
