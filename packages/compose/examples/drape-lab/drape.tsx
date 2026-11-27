/**
 * Cloth, strands and inflate look tests (step 13, Workstream F). Three compositions:
 * - `sash`: a silk sash tied to a pole, flowing in gusting wind (F acceptance);
 * - `locks`: flying locks of hair on a head that turns like a dancer's (the Nataraja's jata);
 * - `inflate`: 3D text inflating like a balloon (F acceptance).
 */
import * as THREE from 'three';
import { useRef } from 'react';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { Composition } from '../../src/index.ts';
import { CineCanvas, applyDrape, applyStrands, bakeDrape, bakeStrands, balloonGeometry, glyphShapes, strandMesh, useTypeface, type SimBake, type DrapeMesh } from '../../src/three/index.ts';

const FRAMES = 150;

function env(scene: THREE.Scene, renderer: THREE.WebGLRenderer, k = 0.5) {
  const pm = new THREE.PMREMGenerator(renderer);
  scene.environment = pm.fromScene(new RoomEnvironment(), 0.04).texture;
  scene.environmentIntensity = k;
  pm.dispose();
}

function lights(scene: THREE.Scene) {
  const key = new THREE.DirectionalLight(0xfff0dd, 2.4);
  key.position.set(3, 4, 4);
  key.castShadow = true;
  key.shadow.mapSize.set(2048, 2048);
  scene.add(key, new THREE.HemisphereLight(0x9fb3d9, 0x2a2018, 0.5));
}

function Sash() {
  const S = useRef<{ mesh?: THREE.Mesh; bake?: SimBake & { mesh: DrapeMesh } }>({}).current;
  return (
    <CineCanvas
      samples={8}
      background="#101318"
      setup={(scene, renderer, camera) => {
        env(scene, renderer);
        lights(scene);
        const pole = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.03, 3, 24), new THREE.MeshStandardMaterial({ color: 0x5a4632, roughness: 0.6 }));
        pole.position.y = 0.5;
        scene.add(pole);
        // A 0.22 m x 1.6 m sash tied at the top of the pole, hanging along +x.
        const g = new THREE.PlaneGeometry(1.6, 0.22, 64, 9);
        g.translate(0.8 + 0.04, 1.85, 0);
        S.bake = bakeDrape(g, FRAMES, {
          name: 'sash',
          fabric: 'silk',
          pin: (p) => p.x < 0.05,
          wind: { velocity: [4.5, 0.4, 1.2], gust: 0.55, gustPeriod: 2.2, turbulence: 0.45, turbulenceScale: 0.4 },
          colliders: [{ type: 'capsule', a: [0, -1, 0], b: [0, 2, 0], radius: 0.03 }],
          seed: 4,
          // Gusty wind on a 64-edge sash: 8 iterations keep silk near 3-5% stretch (4 gave 5-7%).
          iterations: 8,
        });
        S.mesh = new THREE.Mesh(g, new THREE.MeshPhysicalMaterial({ color: 0xb3172c, roughness: 0.35, sheen: 1, sheenColor: new THREE.Color(0xff9aa8), sheenRoughness: 0.3, side: THREE.DoubleSide }));
        S.mesh.castShadow = true;
        scene.add(S.mesh);
        camera.position.set(1.0, 1.6, 3.4);
        camera.lookAt(0.8, 1.6, 0);
      }}
      update={({ frame }) => applyDrape(S.mesh!, S.bake!, frame)}
      post={() => ({ bloomStrength: 0.02, vignette: 0.2 })}
    />
  );
}

function Locks() {
  const S = useRef<{ tubes?: THREE.Mesh; head?: THREE.Group; bake?: SimBake & { strands: number; points: number } }>({}).current;
  // The head turns back and forth at dance speed (peaks near 8 rad/s): locks fly out when the turn's
  // pull beats gravity (omega^2 r > g), as the Nataraja's jata do.
  const turn = (t: number) => 1.3 * Math.sin(t * 4.2) + 0.3 * Math.sin(t * 9.7);
  const headM = (t: number) => new THREE.Matrix4().makeTranslation(0, 1.6, 0).multiply(new THREE.Matrix4().makeRotationY(turn(t)));
  return (
    <CineCanvas
      samples={8}
      background="#0e0c0b"
      setup={(scene, renderer, camera) => {
        env(scene, renderer, 0.35);
        lights(scene);
        // Roots around the back half of a 0.12 m head, locks pointing out and down.
        const roots: [number, number, number][] = [];
        const dirs: [number, number, number][] = [];
        const lens: number[] = [];
        for (let i = 0; i < 36; i++) {
          const a = Math.PI * (0.15 + 0.7 * (i / 35)) + Math.PI / 2;
          const y = 0.04 * Math.sin(i * 2.1);
          roots.push([0.11 * Math.cos(a), y, 0.11 * Math.sin(a)]);
          dirs.push([Math.cos(a), -0.6, Math.sin(a)]);
          lens.push(0.45 + 0.15 * Math.sin(i * 1.7));
        }
        // Matted locks: heavier and stiffer than loose hair.
        S.bake = bakeStrands(FRAMES, { name: 'jata', roots, directions: dirs, length: lens, segments: 14, fabric: { density: 0.012, stretch: 1e-6, bend: 0.06, damping: 0.5, drag: 0.06 }, rootMatrix: headM, wind: { velocity: [0.3, 0, 0], turbulence: 0.6, turbulenceScale: 0.25 }, seed: 9 });
        S.tubes = strandMesh(S.bake, new THREE.MeshStandardMaterial({ color: 0x5a3a22, roughness: 0.6 }), 0.016, 0.35);
        S.tubes.castShadow = true;
        scene.add(S.tubes);
        S.head = new THREE.Group();
        S.head.add(new THREE.Mesh(new THREE.SphereGeometry(0.115, 48, 32), new THREE.MeshStandardMaterial({ color: 0x8a6a3f, roughness: 0.4, metalness: 0.6 })));
        scene.add(S.head);
        camera.position.set(0.2, 1.75, 1.6);
        camera.lookAt(0, 1.45, 0);
      }}
      update={({ frame, fps }) => {
        applyStrands(S.tubes!, S.bake!, frame);
        S.head!.matrixAutoUpdate = false;
        S.head!.matrix.copy(headM(frame / fps));
      }}
      post={() => ({ bloomStrength: 0.02, vignette: 0.25 })}
    />
  );
}

function Inflate() {
  const type = useTypeface('assets/type/inter-650.json');
  const S = useRef<{ mesh?: THREE.Mesh; bake?: SimBake & { mesh: DrapeMesh } }>({}).current;
  if (!type) return null;
  return (
    <CineCanvas
      samples={8}
      background="#16131c"
      setup={(scene, renderer, camera) => {
        env(scene, renderer, 0.9);
        lights(scene);
        const shapes = [...glyphShapes(type, 'O', 0.0012), ...glyphShapes(type, 'M', 0.0012).map((s) => { s.getPoints(); return s; })];
        // Lay the letters out from their real widths, 0.1 apart, centred.
        const parts = ['O', 'M'].map((ch) => balloonGeometry(glyphShapes(type, ch, 0.0012), { depth: 0.07, cell: 0.025 }));
        const boxes = parts.map((g) => new THREE.Box3().setFromBufferAttribute(g.attributes.position as THREE.BufferAttribute));
        const gap = 0.1;
        const total = boxes.reduce((w, b) => w + (b.max.x - b.min.x), 0) + gap * (parts.length - 1);
        let x = -total / 2;
        parts.forEach((g, k) => {
          g.translate(x - boxes[k]!.min.x, 0, 0);
          x += boxes[k]!.max.x - boxes[k]!.min.x + gap;
        });
        void shapes;
        const merged = new THREE.BufferGeometry();
        // Inflate each letter separately (each is its own closed balloon).
        const geos = parts;
        const group = new THREE.Group();
        const meshes: THREE.Mesh[] = [];
        const bakes: (SimBake & { mesh: DrapeMesh })[] = [];
        for (const g of geos) {
          const b = bakeDrape(g, FRAMES, { name: 'inflate-text', fabric: { density: 0.25, stretch: 2e-6, bend: 0.02, damping: 4, drag: 0.3 }, gravity: 0, stylisedTime: true, inflate: { pressure: (t) => 1 + 0.7 * Math.min(1, t / 2.5) ** 1.5 },
            // The welded seam round the outline (the shell's middle plane) holds the letter's shape while
            // the faces pillow, as on real foil letters; tethers off so the faces can bulge from it.
            pin: (p) => Math.abs(p.z) < 0.012, tethers: false });
          const m = new THREE.Mesh(g, new THREE.MeshPhysicalMaterial({ color: 0xc9cdd6, metalness: 1, roughness: 0.12, clearcoat: 1 }));
          meshes.push(m);
          bakes.push(b);
          group.add(m);
        }
        void merged;
        scene.add(group);
        S.mesh = group as unknown as THREE.Mesh;
        (S as { all?: [THREE.Mesh, SimBake & { mesh: DrapeMesh }][] }).all = meshes.map((m, i) => [m, bakes[i]!]);
        camera.position.set(0, 0.5, 5.2);
        camera.lookAt(0, 0.42, 0);
      }}
      update={({ frame }) => {
        for (const [m, b] of (S as { all?: [THREE.Mesh, SimBake & { mesh: DrapeMesh }][] }).all ?? []) applyDrape(m, b, frame);
      }}
      post={() => ({ bloomStrength: 0.03, vignette: 0.2 })}
    />
  );
}

export default function Root() {
  return (
    <>
      <Composition id="sash" width={960} height={720} fps={30} durationInFrames={FRAMES} component={Sash} defaultProps={{}} />
      <Composition id="locks" width={960} height={720} fps={30} durationInFrames={FRAMES} component={Locks} defaultProps={{}} />
      <Composition id="inflate" width={960} height={720} fps={30} durationInFrames={FRAMES} component={Inflate} defaultProps={{}} />
    </>
  );
}
