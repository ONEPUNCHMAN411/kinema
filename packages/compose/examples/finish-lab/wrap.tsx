/**
 * Light wrap look test: a dark sculpture (marked userData.kinemaSubject) against a bright neon
 * backdrop. --props '{"wrap":0}' vs '{"wrap":0.7}'. With wrap the backdrop's light bleeds over the
 * subject's edges, so it sits in the scene instead of looking cut out.
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, type CineContext } from '../../src/three/index.ts';

function Lab({ wrap }: { wrap: number }) {
  return (
    <CineCanvas
      samples={12}
      background="#05060c"
      setup={(scene, _r, camera) => {
        // Backdrop: a glowing gradient wall (magenta to cyan), well above 1.0 so it lights the frame.
        const g = new THREE.PlaneGeometry(14, 8, 64, 1);
        const colors: number[] = [];
        const pos = g.attributes.position!;
        for (let i = 0; i < pos.count; i++) {
          const t = (pos.getX(i) + 7) / 14;
          const c = new THREE.Color().lerpColors(new THREE.Color(3.2, 0.4, 2.4), new THREE.Color(0.3, 2.6, 3.4), t);
          colors.push(c.r, c.g, c.b);
        }
        g.setAttribute('color', new THREE.Float32BufferAttribute(colors, 3));
        const wall = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ vertexColors: true }));
        wall.position.set(0, 0, -4);
        scene.add(wall);
        const subject = new THREE.Mesh(new THREE.TorusKnotGeometry(0.9, 0.3, 256, 32), new THREE.MeshStandardMaterial({ color: 0x2a2622, roughness: 0.55, metalness: 0.2 }));
        subject.userData.kinemaSubject = true;
        scene.add(subject);
        const key = new THREE.DirectionalLight(0xffe2c4, 1.2);
        key.position.set(2, 3, 4);
        scene.add(key);
        camera.position.set(0, 0, 4.2);
        camera.lookAt(0, 0, 0);
      }}
      update={(c: CineContext) => {
        c.scene.children.find((o) => o.userData.kinemaSubject)!.rotation.set(0.3, c.frame * 0.01, 0);
      }}
      post={() => ({ bloomStrength: 0.12, lightWrap: wrap, vignette: 0.2 })}
    />
  );
}

export default function Root() {
  return <Composition id="wrap" width={1280} height={720} fps={30} durationInFrames={1} component={Lab} defaultProps={{ wrap: 0.7 }} />;
}
