/**
 * Kinema launch film v6: one continuous drone flight, 60 s at 60 fps.
 *
 *   Act I (0-24.8) — the document. v5's take: an agent types one sentence into a glass bar; the bar
 *     becomes the film's document, glass cards in a corridor the drone flies down; it hovers on one
 *     card while a kinked camera curve is checked and smoothed; the cards turn into screens and the
 *     drone climbs to the corridor's end, where it hangs over the drop for the music's breath. The two
 *     claims are real extruded metal type standing in the corridor.
 *   Act II (24.8-51.3) — the films it makes, as sets on the Moon, one per 4-bar phrase: on the hit the
 *     drone tips over the ledge and dives to (a) an eleven-metre chrome sculpture on a plinth, "light"
 *     at its foot; (b) threads the gap in "motion", letters 3.2 m tall; (c) drops into a canyon and
 *     runs it to "cut" on its floor, climbing out over the word; (d) arrives in an amphitheatre of
 *     screens with "frame" on its floor.
 *   Finale (51.3-60) — on the final chord the screens converge into a 3D extruded "kinema"; tagline
 *     and credits over the composer's ring-out.
 *
 * No cuts: every change of idea is the drone moving through one world. Light is one sun and the
 * Moon's bounce; colour is the star map, the Moon, the screens and one ember accent. Timing lives in
 * TL (timeline.ts) on the music's measured bars.
 */

import * as THREE from 'three';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import { Composition } from '../../src/index.ts';
import { CineCanvas, droneRig, useHdr, useTypeface, type CineContext, type DroneKey, type ExtrudedText, type TypefaceData } from '../../src/three/index.ts';
import { useFonts } from './fonts.ts';
import { useSpace, type SpaceAssets } from './space.ts';
import { COLOR, FPS, HEIGHT, WIDTH, bell, clamp01, drawText, easeIn, easeOut, font, glide, mix, move, prog, smooth, spline, textPlane, textTexture, type Key } from './look.ts';
import { MOON_C, MOON_R, MOON_ROT, SUN_DIR, buildGround, groundY, moonMaterial, worldEnvironment, type Ground } from './moon.ts';
import { AMPH, CANYON, MARK_AT, SCULPT, WORD_CUT, WORD_FRAME, WORD_MOTION, buildSets, flip, groundSpec, metal, metalText, motionGapX, motionLetterXs, type Sets } from './sets.ts';
import { TL } from './timeline.ts';

const DURATION = Math.round(TL.end * FPS);
const settle = (x: number) => {
  // The one overshoot in the film (motion-curves: the settle, kept for the finale's hit):
  // bezier(0.333, 0.722, 0.667, 1.556) solved for y at x.
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < 40; i++) {
    const s = (lo + hi) / 2;
    const bx = 3 * (1 - s) * (1 - s) * s * 0.333 + 3 * (1 - s) * s * s * 0.667 + s * s * s;
    if (bx < x) lo = s;
    else hi = s;
  }
  const s = (lo + hi) / 2;
  return 3 * (1 - s) * (1 - s) * s * 0.722 + 3 * (1 - s) * s * s * 1.556 + s * s * s;
};

// ---------------------------------------------------------------------------------------------
// Content

const PROMPT = 'make a 60-second launch film for kinema';

const CARDS: { head: string; body: string[] }[] = [
  { head: 'doc.json', body: ['{ "fps": [60, 1],', '  "comps": ["main"],', '  "version": 214 }'] },
  { head: 'op 001 · create-comp', body: ['{ "op": "create-comp",', '  "comp": "main",', '  "size": [1920, 1080] }'] },
  { head: 'op 014 · add-layer', body: ['{ "op": "add-layer",', '  "kind": "text",', '  "id": "title" }'] },
  { head: 'op 052 · set-key', body: ['{ "op": "set-key",', '  "path": "camera.pos",', '  "ease": "bell" }'] },
  { head: 'op 087 · add-layer', body: ['{ "op": "add-layer",', '  "kind": "scene",', '  "src": "moon.glb" }'] },
  { head: 'op 133 · set-prop', body: ['{ "op": "set-prop",', '  "path": "shutter",', '  "value": 180 }'] },
  { head: 'op 214 · add-layer', body: ['{ "op": "add-layer",', '  "kind": "audio",', '  "src": "score.wav" }'] },
];

const CARD_W = 1.6;
const CARD_H = 0.9;
const CHECK_CARD = 3;
const GRAPH_Y0 = -0.25;
const GRAPH_H = 0.4;

const CARD_X = 1.6;
const CARD_Z0 = -1.0;
const CARD_DZ = -2.0;
function cardHome(i: number): THREE.Vector3 {
  return new THREE.Vector3(CARD_X + (i % 2) * 0.25, 1.22 + (i % 2 === 0 ? 0.0 : 0.1), CARD_Z0 + CARD_DZ * i);
}
const CARD_YAW = -0.96;
const PRESENT = new THREE.Vector3(0.4, 1.4, -8.2);
function restOf(i: number, t: number): { pos: THREE.Vector3; yaw: number } {
  const home = cardHome(i);
  if (i !== CHECK_CARD) return { pos: home, yaw: CARD_YAW };
  const p = bell(prog(t, TL.check - 1.0, 1.5)) * (1 - bell(prog(t, TL.rise + 0.1, 1.7)));
  const pos = home.clone().lerp(PRESENT, p);
  pos.y += Math.sin(p * Math.PI) * 0.18;
  return { pos, yaw: mix(CARD_YAW, 0, p) };
}

const SUN_INTENSITY = 3.2;
const STAR_GAIN = 0.85;
const SKY_ROT = new THREE.Matrix3().setFromMatrix4(
  new THREE.Matrix4()
    .makeRotationZ(-0.157)
    .multiply(new THREE.Matrix4().makeRotationX(0.56))
    .multiply(new THREE.Matrix4().makeRotationY(-Math.PI / 2)),
);

// The ground is built in setup; the layout needs its heights before that (camera keys, marks), so
// the same height function is made once here from the same spec.
let GROUND_SPEC = groundSpec([]);
const gy = (x: number, z: number) => groundY(GROUND_SPEC, x, z);

// ---------------------------------------------------------------------------------------------
// Camera: a drone (drone-flight). The route is laid out in sets.ts; these waypoints fly it, on the
// measured bars (timeline.ts). Eye heights in Act II are given above the ground under them.

const above = (x: number, h: number, z: number): [number, number, number] => [x, gy(x, z) + h, z];

let GAP_X = 0;

function flight(): { path: DroneKey[]; look: DroneKey[] } {
  const S = SCULPT;
  const sY = gy(S.x, S.z) + S.plinthH + 5.6;
  const mY = gy(GAP_X, WORD_MOTION.z);
  const cz = (z: number) => CANYON.centre(z);
  const floor = (z: number) => gy(cz(z), z);
  const cutX = cz(WORD_CUT.z);
  const cutY = gy(cutX, WORD_CUT.z);
  const markY = gy(MARK_AT.x, MARK_AT.z) + MARK_AT.lift;
  const path: DroneKey[] = [
    // Act I (v5's flight to the check)
    { t: 0.0, at: [0.25, 1.28, 4.4] },
    { t: 2.6, at: [0.08, 1.24, 2.9] },
    { t: TL.unfold + 1.5, at: [-0.15, 1.36, 0.3] },
    { t: TL.docTitle + 0.2, at: [-0.45, 1.46, -1.9] },
    { t: TL.docTitle + 2.2, at: [-0.7, 1.5, -3.9] },
    { t: TL.check - 0.8, at: [0.0, 1.44, -5.4] },
    { t: TL.check + 1.0, at: [0.36, 1.42, -6.05] },
    { t: TL.checkEnd - 0.25, at: [0.4, 1.41, -6.4] },
    // The climb to the corridor's end, and the hang over the drop for the breath.
    { t: TL.rise + 2.2, at: [-0.35, 2.75, -8.7] },
    { t: TL.rise + 4.5, at: [0.75, 3.55, -10.6] },
    { t: TL.breath - 0.1, at: [0.45, 3.35, -11.85] },
    { t: TL.swell, at: [0.42, 3.3, -12.05] },
    // Act II (a): the dive (the act's one burst of speed), then past the sculpture on its right.
    { t: TL.hit + 1.4, at: [1.8, -1.2, -20.0] },
    { t: TL.hit + 2.8, at: above(5.6, 9.4, -30.5) },
    { t: TL.hit + 4.1, at: above(9.0, 7.0, -40.5) },
    // (b) "motion" is read on the approach, then the drone threads its T|I gap and drops over the lip.
    { t: TL.p2 - 1.1, at: above(8.4, 5.8, -50.0) },
    { t: TL.p2 + 0.5, at: above(3.8, 4.0, -58.5) },
    { t: TL.p2 + 1.9, at: above(1.6, 2.6, -66.0) },
    // Aimed 0.4 m left of the gap's centre: the damped path swings right through it (measured).
    { t: TL.p2 + 3.35, at: [GAP_X - 0.4, mY + 1.05, WORD_MOTION.z] },
    // (c) over the lip (held up off it), down into the canyon, along its floor, slow to read "cut",
    // up over it and out.
    { t: TL.p2 + 4.3, at: [cz(-79.5), mY + 2.3, -79.5] },
    { t: TL.p3 - 0.6, at: [cz(-84.0), floor(-84.0) + 5.4, -84.0] },
    { t: TL.p3 + 0.4, at: [cz(-87.5), floor(-87.5) + 4.0, -87.5] },
    { t: TL.p3 + 2.0, at: [cz(-91.5) - 0.3, floor(-91.5) + 3.7, -91.5] },
    { t: TL.p4 - 2.4, at: [cutX - 0.2, cutY + 4.6, WORD_CUT.z + 5.0] },
    { t: TL.p4 - 0.6, at: [cutX - 0.3, cutY + 8.2, WORD_CUT.z - 1.5] },
    // (d) out over the ramp into the amphitheatre, slowing to a hover on the wordmark's place.
    { t: TL.p4 + 1.3, at: above(2.0, 5.6, -110.0) },
    { t: TL.p4 + 3.2, at: above(1.7, 4.2, -117.0) },
    { t: TL.fin + 0.2, at: [1.5, markY - 0.62, -124.6] },
    { t: TL.fin + 3.0, at: [1.5, markY - 0.74, -125.6] },
    { t: TL.end, at: [1.5, markY - 0.8, -126.2] },
  ];
  const look: DroneKey[] = [
    { t: 0.0, at: [0.0, 1.1, 0.0] },
    { t: 2.6, at: [0.0, 1.12, -0.5] },
    { t: TL.unfold + 1.5, at: [0.9, 1.25, -3.5] },
    { t: TL.docTitle + 0.2, at: [1.4, 1.3, -4.6] },
    { t: TL.docTitle + 2.2, at: [1.2, 1.32, -6.4] },
    { t: TL.check - 0.8, at: [0.5, 1.4, -8.0] },
    { t: TL.check + 1.0, at: [PRESENT.x, PRESENT.y + 0.02, PRESENT.z] },
    { t: TL.checkEnd - 0.25, at: [PRESENT.x + 0.01, PRESENT.y + 0.01, PRESENT.z] },
    { t: TL.rise + 2.2, at: [1.0, 1.4, -12.5] },
    // Over the ledge: out to the landscape, the sculpture first.
    { t: TL.rise + 4.5, at: [-1.0, -5.0, -36.0] },
    { t: TL.breath - 0.1, at: [S.x + 1.0, sY - 1.0, S.z] },
    { t: TL.hit + 2.8, at: [S.x, sY - 1.5, S.z] },
    { t: TL.hit + 4.1, at: [S.x, sY - 2.0, S.z] },
    // A 2.3 s turn from the sculpture to the word (about 30 deg/s), then the gap, then the canyon.
    { t: TL.p2 - 0.2, at: [0.0, mY + 1.2, WORD_MOTION.z] },
    { t: TL.p2 + 1.9, at: [GAP_X, mY + 1.0, WORD_MOTION.z] },
    { t: TL.p2 + 3.35, at: [cz(-90), floor(-90) + 2.2, -90] },
    { t: TL.p3 + 0.4, at: [cutX, cutY + 1.3, WORD_CUT.z] },
    { t: TL.p4 - 2.4, at: [cutX, cutY + 1.1, WORD_CUT.z] },
    { t: TL.p4 - 0.8, at: [MARK_AT.x, markY - 1.0, AMPH.z] },
    { t: TL.p4 + 3.2, at: [WORD_FRAME.x, gy(WORD_FRAME.x, WORD_FRAME.z) + 2.6, AMPH.z - 3] },
    { t: TL.fin - 0.6, at: [MARK_AT.x, markY - 0.5, MARK_AT.z] },
    { t: TL.end, at: [MARK_AT.x, markY - 0.6, MARK_AT.z] },
  ];
  return { path, look };
}

let DRONE: ReturnType<typeof droneRig>;
function makeDrone() {
  const { path, look } = flight();
  DRONE = droneRig({
    duration: TL.end,
    path,
    look,
    bank: { gain: 3.0, maxDeg: 4 },
    damp: {
      hz: 240,
      sigma: (t) => {
        const near = (c: number) => Math.exp(-((t - c) ** 2) / (2 * 0.55 ** 2));
        // Narrow only where a move lands on a beat (the dive on the hit); at the final chord the drone
        // is already settling, and narrowing there exposed its braking (CAMERA-JERK, 51.0 s).
        return mix(0.5, 0.28, near(TL.hit - 0.15));
      },
    },
  });
}
makeDrone();

const LENS: Key<number[]>[] = [
  // fov, aperture (lens radius, metres)
  { t: 0.0, v: [30, 0.045] },
  { t: TL.unfold - 0.1, v: [30, 0.045] },
  { t: TL.unfold + 1.4, v: [34, 0.03] },
  { t: TL.check - 0.9, v: [34, 0.03] },
  { t: TL.check + 0.7, v: [30, 0.035] },
  { t: TL.checkEnd - 0.2, v: [30, 0.035] },
  { t: TL.rise + 2.2, v: [38, 0.02] },
  { t: TL.breath, v: [42, 0.02] },
  { t: TL.hit + 1.5, v: [44, 0.03] },
  { t: TL.p2 - 0.2, v: [50, 0.03] },
  { t: TL.p2 + 2.0, v: [50, 0.025] },
  { t: TL.p3 + 1.0, v: [44, 0.03] },
  { t: TL.p4 + 1.0, v: [40, 0.04] },
  { t: TL.fin - 0.4, v: [36, 0.045] },
  { t: TL.end, v: [35, 0.045] },
];

export function cameraAtForAudit(t: number) {
  return cameraAt(t);
}
export function groundForAudit(x: number, z: number) {
  return gy(x, z);
}

function cameraAt(t: number) {
  const pose = DRONE(t);
  const [fov, aperture] = spline(LENS, t);
  const eye = pose.eye;
  const aim = pose.look;
  const focus = Math.hypot(eye[0] - aim[0], eye[1] - aim[1], eye[2] - aim[2]);
  return { eye, aim, up: pose.up, roll: pose.rollDeg, fov, aperture, focus };
}

// ---------------------------------------------------------------------------------------------
// Mini films for the screens (v5's three, kept: they are the worlds the drone visits).

interface Mini {
  rt: THREE.WebGLRenderTarget;
  draw: (renderer: THREE.WebGLRenderer, t: number) => void;
}

function miniProduct(env: THREE.Texture): Mini {
  const rt = new THREE.WebGLRenderTarget(768, 432, { type: THREE.HalfFloatType });
  rt.texture.colorSpace = THREE.LinearSRGBColorSpace;
  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x0e2238);
  scene.environment = env;
  scene.environmentIntensity = 0.55;
  const cam = new THREE.PerspectiveCamera(30, 16 / 9, 0.1, 50);
  const knot = new THREE.Mesh(new THREE.TorusKnotGeometry(0.42, 0.14, 220, 32), new THREE.MeshPhysicalMaterial({ color: 0xd8d4cc, metalness: 1, roughness: 0.22, clearcoat: 0.4 }));
  knot.position.y = 0.75;
  scene.add(knot);
  const plinth = new THREE.Mesh(new THREE.CylinderGeometry(0.6, 0.6, 0.18, 96), new THREE.MeshStandardMaterial({ color: 0x1b1c1f, roughness: 0.4 }));
  plinth.position.y = 0.09;
  scene.add(plinth);
  const key = new THREE.SpotLight(COLOR.keyLight, 40, 12, 0.6, 0.7, 2);
  key.position.set(-2, 3, 2);
  scene.add(key);
  const sweep = new THREE.PointLight(0xff8a3d, 6, 4, 2);
  scene.add(sweep);
  return {
    rt,
    draw(renderer, t) {
      knot.rotation.set(0.3, t * 0.55, 0);
      sweep.position.set(Math.sin(t * 1.3) * 1.4, 1.0, Math.cos(t * 1.3) * 1.4);
      const a = 0.5 + t * 0.18;
      cam.position.set(Math.sin(a) * 2.6, 1.15, Math.cos(a) * 2.6);
      cam.lookAt(0, 0.62, 0);
      renderer.setRenderTarget(rt);
      renderer.render(scene, cam);
    },
  };
}

function miniType(): Mini {
  const rt = new THREE.WebGLRenderTarget(768, 432, { type: THREE.HalfFloatType });
  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0xeeebe5);
  const cam = new THREE.OrthographicCamera(-0.5, 0.5, 0.28125, -0.28125, 0, 2);
  cam.position.z = 1;
  const { texture, g, canvas } = textTexture({ lines: [], width: 1536, height: 864 });
  scene.add(new THREE.Mesh(new THREE.PlaneGeometry(1, 0.5625), new THREE.MeshBasicMaterial({ map: texture })));
  let last = '';
  return {
    rt,
    draw(renderer, t) {
      const words = ['frame', 'cut', 'light', 'motion'];
      const k = Math.floor(t / 0.9) % words.length;
      const local = (t % 0.9) / 0.9;
      const s = bell(clamp01(local / 0.45));
      const key = `${k}:${Math.round(s * 60)}`;
      if (key !== last) {
        last = key;
        drawText(g, {
          width: canvas.width,
          height: canvas.height,
          align: 'center',
          background: '#151A2B',
          lines: [{ text: words[k], font: font.display(Math.round(mix(250, 300, s)), 700), color: '#FFE3C7', tracking: mix(30, -10, s), dy: 520 + (1 - s) * 60 }],
        });
        g.fillStyle = '#FF8A3D';
        g.fillRect(canvas.width / 2 - 120 * s, 600, 240 * s, 10);
        texture.needsUpdate = true;
      }
      renderer.setRenderTarget(rt);
      renderer.render(scene, cam);
    },
  };
}

function miniLand(): Mini {
  const rt = new THREE.WebGLRenderTarget(768, 432, { type: THREE.HalfFloatType });
  const scene = new THREE.Scene();
  // A landscape film: a grey moonscape under a low sun, the canyon's world in miniature.
  const sky = new THREE.Color(0x05070c);
  scene.background = sky;
  scene.fog = new THREE.Fog(sky, 18, 40);
  const cam = new THREE.PerspectiveCamera(42, 16 / 9, 0.1, 60);
  const geo = new THREE.PlaneGeometry(40, 40, 160, 160);
  const pos = geo.attributes.position as THREE.BufferAttribute;
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i);
    const y = pos.getY(i);
    pos.setZ(i, Math.sin(x * 0.55) * 0.35 + Math.sin(y * 0.4 + x * 0.2) * 0.45 + Math.sin(x * 1.7 + y * 1.3) * 0.08);
  }
  geo.computeVertexNormals();
  const land = new THREE.Mesh(geo, new THREE.MeshStandardMaterial({ color: 0x8a8580, roughness: 0.95 }));
  land.rotation.x = -Math.PI / 2;
  scene.add(land);
  const sun = new THREE.DirectionalLight(0xfff3e6, 6.5);
  sun.position.set(-6, 2.4, -4);
  scene.add(sun);
  scene.add(new THREE.HemisphereLight(0x1a2236, 0x8d8880, 1.1));
  return {
    rt,
    draw(renderer, time) {
      // The ground is 40 m long: the little film loops (a cut) every 16 s rather than flying off its end.
      const t = time % 16;
      cam.position.set(Math.sin(t * 0.2) * 0.6, 1.25, 6 - t * 0.9);
      cam.lookAt(Math.sin(t * 0.2) * 0.6 - 0.4, 0.7, -6 - t * 0.9);
      renderer.setRenderTarget(rt);
      renderer.render(scene, cam);
    },
  };
}

// ---------------------------------------------------------------------------------------------
// The world

interface World {
  bar: THREE.Group;
  barText: { texture: THREE.CanvasTexture; g: CanvasRenderingContext2D; canvas: HTMLCanvasElement };
  caret: THREE.Mesh;
  cards: THREE.Group[];
  cardScreens: THREE.Mesh[];
  cardFaces: THREE.Mesh[];
  trails: THREE.Mesh[];
  curve: THREE.Mesh;
  curveGlow: THREE.PointLight;
  scan: THREE.Mesh;
  checkLabel: THREE.Mesh;
  checkOk: THREE.Mesh;
  graph: THREE.Group;
  docTitle: ExtrudedText;
  checkTitle: ExtrudedText;
  ground: Ground;
  sets: Sets;
  mark: ExtrudedText;
  markLine: THREE.Mesh;
  tagline: THREE.Mesh;
  credit: THREE.Mesh;
  music: THREE.Mesh;
  flash: THREE.Mesh;
  emberLight: THREE.PointLight;
  key: THREE.DirectionalLight;
  rim: THREE.DirectionalLight;
  minis: Mini[];
  lastTyped: number;
}

const W: { world?: World } = {};
const SKY: { mesh?: THREE.Mesh } = {};
const skyQ = new THREE.Quaternion();

function onSample(camera: THREE.PerspectiveCamera, base: { position: THREE.Vector3; quaternion: THREE.Quaternion }): void {
  const sky = SKY.mesh;
  if (sky === undefined) return;
  sky.position.copy(camera.position);
  skyQ.copy(base.quaternion).multiply(camera.quaternion.clone().invert());
  ((sky.material as THREE.ShaderMaterial).uniforms.lensFix.value as THREE.Matrix3).setFromMatrix4(new THREE.Matrix4().makeRotationFromQuaternion(skyQ));
}

function frosted(): THREE.MeshPhysicalMaterial {
  return new THREE.MeshPhysicalMaterial({
    color: 0x8a9ab2,
    transmission: 1,
    thickness: 0.05,
    roughness: 0.4,
    ior: 1.45,
    metalness: 0,
    specularIntensity: 0.45,
    envMapIntensity: 0.45,
    attenuationColor: new THREE.Color(0x1c2a40),
    attenuationDistance: 0.35,
  });
}

function cardTexture(i: number): THREE.CanvasTexture {
  const c = CARDS[i];
  return textTexture({
    width: 1600,
    height: 900,
    padX: 96,
    lines: [
      { text: c.head, font: font.mono(46, 500), color: COLOR.muted, dy: 150 },
      ...c.body.map((line, k) => ({ text: line, font: font.mono(66, 400), color: COLOR.ink, dy: k === 0 ? 170 : 104 })),
    ],
  }).texture;
}

function skyMaterial(space: SpaceAssets): THREE.ShaderMaterial {
  return new THREE.ShaderMaterial({
    side: THREE.BackSide,
    depthWrite: false,
    fog: false,
    uniforms: {
      map: { value: space.stars },
      gain: { value: STAR_GAIN },
      rot: { value: SKY_ROT },
      lensFix: { value: new THREE.Matrix3() },
    },
    vertexShader: 'varying vec3 vDir; void main() { vDir = position; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); gl_Position.z = gl_Position.w; }',
    fragmentShader: `uniform sampler2D map; uniform float gain; uniform mat3 rot; uniform mat3 lensFix; varying vec3 vDir;
      void main() {
        vec3 d = normalize(rot * (lensFix * normalize(vDir)));
        vec2 uv = vec2(atan(d.z, d.x) / 6.28318530718 + 0.5, asin(clamp(d.y, -1.0, 1.0)) / 3.14159265359 + 0.5);
        vec3 c = texture2D(map, uv).rgb * gain;
        c = mix(vec3(dot(c, vec3(0.2126, 0.7152, 0.0722))), c, 0.78);
        gl_FragColor = vec4(c, 1.0);
      }`,
  });
}

function buildWorld(scene: THREE.Scene, renderer: THREE.WebGLRenderer, camera: THREE.PerspectiveCamera, hdr: THREE.DataTexture, space: SpaceAssets, type: TypefaceData): World {
  camera.near = 0.06;
  camera.far = 900;
  camera.updateProjectionMatrix();
  const pm = new THREE.PMREMGenerator(renderer);
  const studio = pm.fromEquirectangular(hdr).texture;
  scene.environment = studio;
  scene.environmentIntensity = 0.14;

  const skyMat = skyMaterial(space);
  const sky = new THREE.Mesh(new THREE.SphereGeometry(100, 48, 24), skyMat);
  sky.frustumCulled = false;
  sky.renderOrder = -10;
  scene.add(sky);
  SKY.mesh = sky;

  // The Moon: the far sphere, and the patch of it Act II flies over.
  const moon = new THREE.Mesh(new THREE.SphereGeometry(MOON_R, 384, 192), moonMaterial(space.moon, false, GROUND_SPEC));
  moon.position.copy(MOON_C);
  moon.rotation.copy(MOON_ROT);
  moon.receiveShadow = true;
  scene.add(moon);
  const ground = buildGround(GROUND_SPEC, space.moon);
  scene.add(ground.mesh);

  // The world's light as an environment for the metal: captured over the sets.
  const env = worldEnvironment(renderer, skyMat, space.moon, new THREE.Vector3(2, gy(2, -90) + 6, -90), COLOR.sun, SUN_INTENSITY);

  const key = new THREE.DirectionalLight(COLOR.sun, 0);
  key.castShadow = true;
  key.shadow.mapSize.set(4096, 4096);
  key.shadow.bias = -0.0004;
  key.shadow.normalBias = 0.02;
  key.shadow.camera.near = 1;
  key.shadow.camera.far = 160;
  scene.add(key);
  scene.add(key.target);
  scene.add(new THREE.HemisphereLight(0x0b1222, 0x7d766c, 0.55));
  const rim = new THREE.DirectionalLight(COLOR.rimLight, 0);
  rim.position.set(6, 6, -18);
  rim.target.position.set(3, 1.4, -3);
  scene.add(rim);
  scene.add(rim.target);
  const emberLight = new THREE.PointLight(COLOR.emberHot, 0, 3.5, 2);
  scene.add(emberLight);

  // I — the prompt bar.
  const bar = new THREE.Group();
  const barBody = new THREE.Mesh(new RoundedBoxGeometry(2.5, 0.34, 0.05, 6, 0.04), frosted());
  barBody.castShadow = true;
  bar.add(barBody);
  const barText = textTexture({ lines: [], width: 2500, height: 340 });
  const barLabel = new THREE.Mesh(new THREE.PlaneGeometry(2.5, 0.34), new THREE.MeshBasicMaterial({ map: barText.texture, transparent: true, depthWrite: false, toneMapped: false }));
  barLabel.position.z = 0.03;
  barLabel.renderOrder = 10;
  bar.add(barLabel);
  const caret = new THREE.Mesh(new THREE.PlaneGeometry(0.012, 0.13), new THREE.MeshBasicMaterial({ color: COLOR.emberHot.clone().multiplyScalar(5), toneMapped: false }));
  caret.position.z = 0.031;
  bar.add(caret);
  bar.position.set(0, 1.1, 0);
  scene.add(bar);

  // II — the document's cards.
  const cards: THREE.Group[] = [];
  const cardFaces: THREE.Mesh[] = [];
  const cardScreens: THREE.Mesh[] = [];
  for (let i = 0; i < CARDS.length; i++) {
    const g = new THREE.Group();
    const body = new THREE.Mesh(new RoundedBoxGeometry(CARD_W, CARD_H, 0.035, 6, 0.05), frosted());
    body.castShadow = true;
    g.add(body);
    const face = new THREE.Mesh(new THREE.PlaneGeometry(CARD_W, CARD_H), new THREE.MeshBasicMaterial({ map: cardTexture(i), transparent: true, depthWrite: false, toneMapped: false }));
    face.position.z = 0.02;
    face.renderOrder = 10;
    g.add(face);
    cardFaces.push(face);
    const screen = new THREE.Mesh(new THREE.PlaneGeometry(CARD_W * 0.94, CARD_H * 0.9), new THREE.MeshBasicMaterial({ toneMapped: false, transparent: true }));
    screen.position.z = 0.021;
    screen.renderOrder = 11;
    g.add(screen);
    cardScreens.push(screen);
    g.visible = false;
    scene.add(g);
    cards.push(g);
  }

  const trails: THREE.Mesh[] = [];
  const trailMat = new THREE.MeshBasicMaterial({ color: COLOR.emberHot.clone().multiplyScalar(9), toneMapped: false });
  for (let i = 0; i < 18; i++) {
    const m = new THREE.Mesh(new THREE.SphereGeometry(0.014, 12, 8), trailMat);
    m.visible = false;
    scene.add(m);
    trails.push(m);
  }

  // III — the curve on the check card.
  const graph = new THREE.Group();
  const axisMat = new THREE.MeshBasicMaterial({ color: new THREE.Color(COLOR.dim), toneMapped: false, transparent: true });
  const xAxis = new THREE.Mesh(new THREE.PlaneGeometry(1.2, 0.004), axisMat);
  xAxis.position.set(0, GRAPH_Y0, 0);
  graph.add(xAxis);
  const yAxis = new THREE.Mesh(new THREE.PlaneGeometry(0.004, GRAPH_H), axisMat);
  yAxis.position.set(-0.6, GRAPH_Y0 + GRAPH_H / 2, 0);
  graph.add(yAxis);
  const curve = new THREE.Mesh(new THREE.BufferGeometry(), new THREE.MeshBasicMaterial({ color: COLOR.emberHot.clone().multiplyScalar(6), toneMapped: false }));
  graph.add(curve);
  const scan = new THREE.Mesh(new THREE.PlaneGeometry(0.006, GRAPH_H + 0.06), new THREE.MeshBasicMaterial({ color: new THREE.Color(COLOR.ink).multiplyScalar(2.2), toneMapped: false, transparent: true }));
  graph.add(scan);
  const checkLabel = textPlane({ width: 1400, height: 100, padX: 0, lines: [{ text: 'CAMERA-LINEAR · 3 kinks', font: font.mono(50, 500), color: COLOR.ember, dy: 70 }] }, 0.7);
  checkLabel.position.set(-0.25, -0.36, 0);
  graph.add(checkLabel);
  const checkOk = textPlane({ width: 1400, height: 100, padX: 0, lines: [{ text: 'kin check · 0 errors', font: font.mono(50, 500), color: COLOR.muted, dy: 70 }] }, 0.7);
  checkOk.position.set(-0.25, -0.36, 0);
  graph.add(checkOk);
  graph.position.set(0, 0.03, 0.03);
  cards[CHECK_CARD].add(graph);
  graph.visible = false;
  const curveGlow = new THREE.PointLight(COLOR.emberHot, 0, 2.0, 2);
  cards[CHECK_CARD].add(curveGlow);
  curveGlow.position.set(0, 0, 0.25);

  // The two claims, as metal type standing in the world.
  const titleMetal = metal(env, COLOR.emberHot, 0.9);
  const docTitle = metalText(type, 'A film is a document.', titleMetal, { height: 0.105, align: 'left', anchor: 'center', depth: 0.28 });
  {
    const tt = TL.docTitle + 1.2;
    const cam = cameraAt(tt);
    const probe = new THREE.PerspectiveCamera(cam.fov, WIDTH / HEIGHT, 0.05, 100);
    probe.position.set(cam.eye[0], cam.eye[1], cam.eye[2]);
    probe.lookAt(cam.aim[0], cam.aim[1], cam.aim[2]);
    probe.updateMatrixWorld();
    const depth = 3.6;
    const dir = new THREE.Vector3(-0.78, 0.6, 0.5).unproject(probe).sub(probe.position).normalize();
    const fwd = new THREE.Vector3(0, 0, -1).applyQuaternion(probe.quaternion);
    docTitle.position.copy(probe.position).addScaledVector(dir, depth / dir.dot(fwd));
    docTitle.quaternion.copy(probe.quaternion);
  }
  scene.add(docTitle);
  const checkTitle = metalText(type, 'Every frame, checked.', titleMetal, { height: 0.078, align: 'center', anchor: 'center', depth: 0.3 });
  checkTitle.position.set(0, 0.31, 0.04);
  cards[CHECK_CARD].add(checkTitle);

  // Act II's worlds.
  const sets = buildSets(scene, type, env, COLOR.emberHot, gy);

  // Finale: the wordmark at the arena's centre, its slate under it.
  const markY = gy(MARK_AT.x, MARK_AT.z) + MARK_AT.lift;
  const markMetal = metal(env, COLOR.emberHot, 0.8);
  const mark = metalText(type, 'kinema', markMetal, { height: 1.45, align: 'center', anchor: 'center', tracking: -0.03, depth: 0.26 });
  mark.position.set(MARK_AT.x, markY, MARK_AT.z);
  scene.add(mark);
  const slateZ = MARK_AT.z + 0.4;
  const markLine = new THREE.Mesh(new THREE.PlaneGeometry(1, 0.035), new THREE.MeshBasicMaterial({ color: COLOR.emberHot.clone().multiplyScalar(7), toneMapped: false, transparent: true }));
  markLine.position.set(MARK_AT.x, markY - 1.18, slateZ);
  scene.add(markLine);
  const tagline = textPlane({ width: 2400, height: 160, align: 'center', lines: [{ text: 'The video engine your agent can drive.', font: font.display(96, 400), color: COLOR.muted, tracking: 0, dy: 110 }] }, 7.6);
  tagline.position.set(MARK_AT.x, markY - 1.62, slateZ);
  scene.add(tagline);
  const credit = textPlane({ width: 2400, height: 120, align: 'center', lines: [{ text: 'This film was made by an agent, with Kinema.', font: font.mono(50, 400), color: '#D3D8E2', dy: 80 }] }, 6.8);
  credit.position.set(MARK_AT.x, markY - 2.5, slateZ);
  scene.add(credit);
  // The score is CC BY 3.0: the end slate carries its attribution (kin credits: end_slate_required).
  const music = textPlane({ width: 2400, height: 100, align: 'center', lines: [{ text: 'Music: "Arctic Orchestral Cue" by graham_makes, CC BY 3.0', font: font.mono(44, 400), color: '#AEB6C6', dy: 70 }] }, 5.8);
  music.position.set(MARK_AT.x, markY - 2.92, slateZ);
  scene.add(music);
  const flash = new THREE.Mesh(new THREE.RingGeometry(0.98, 1.0, 160), new THREE.MeshBasicMaterial({ color: COLOR.emberHot.clone().multiplyScalar(8), toneMapped: false, transparent: true, side: THREE.DoubleSide }));
  flash.position.set(MARK_AT.x, markY, MARK_AT.z);
  scene.add(flash);

  return {
    bar,
    barText,
    caret,
    cards,
    cardScreens,
    cardFaces,
    trails,
    curve,
    curveGlow,
    scan,
    checkLabel,
    checkOk,
    graph,
    docTitle,
    checkTitle,
    ground,
    sets,
    mark,
    markLine,
    tagline,
    credit,
    music,
    flash,
    emberLight,
    key,
    rim,
    minis: [miniProduct(studio), miniType(), miniLand()],
    lastTyped: -1,
  };
}

function fade(mesh: THREE.Mesh, o: number): void {
  const m = mesh.material as THREE.MeshBasicMaterial;
  m.opacity = o;
  mesh.visible = o > 0.002;
}

// ---------------------------------------------------------------------------------------------
// Per-sample update: a pure function of t.

const tmp = new THREE.Vector3();
const markHome = new THREE.Vector3();

function curvePoints(kink: number): THREE.Vector3[] {
  const pts: THREE.Vector3[] = [];
  const kinks = [0, 0.18, 0.42, 0.5, 0.78, 1];
  const vals = [0, 0.32, 0.36, 0.7, 0.74, 1];
  for (let i = 0; i <= 96; i++) {
    const x = i / 96;
    let k = 0;
    while (k < kinks.length - 2 && x > kinks[k + 1]) k++;
    const lin = mix(vals[k], vals[k + 1], (x - kinks[k]) / (kinks[k + 1] - kinks[k]));
    const y = mix(bell(x), lin, kink);
    pts.push(new THREE.Vector3(-0.6 + x * 1.2, GRAPH_Y0 + y * GRAPH_H, 0));
  }
  return pts;
}

/** Shadow box half-size: tight on the glass in Act I, wide enough for the sets in Act II. */
function shadowExtent(t: number): number {
  return mix(11, 34, smooth(0, 1, prog(t, TL.breath - 1.5, 3.5)));
}

function update(ctx: CineContext): void {
  const w = W.world;
  if (w === undefined) return;
  const t = ctx.frame / FPS;
  const { camera, renderer } = ctx;

  const cam = cameraAt(t);
  camera.position.set(cam.eye[0], cam.eye[1], cam.eye[2]);
  camera.fov = cam.fov;
  camera.updateProjectionMatrix();
  camera.up.set(cam.up[0], cam.up[1], cam.up[2]);
  camera.lookAt(cam.aim[0], cam.aim[1], cam.aim[2]);

  // One sun for the whole take; only its shadow box follows the gimbal's target.
  const ext = shadowExtent(t);
  w.key.target.position.set(cam.aim[0], cam.aim[1], cam.aim[2]);
  w.key.position.copy(SUN_DIR).multiplyScalar(70).add(w.key.target.position);
  const sc = w.key.shadow.camera;
  if (sc.right !== ext) {
    sc.left = -ext;
    sc.right = ext;
    sc.top = ext;
    sc.bottom = -ext;
    sc.updateProjectionMatrix();
  }
  w.key.shadow.normalBias = mix(0.02, 0.06, (ext - 11) / 23);
  const open = easeOut(prog(t, 0, 1.4));
  const hush = 1 - 0.35 * smooth(0, 1, prog(t, TL.breath - 0.3, 0.45)) * (1 - smooth(0, 1, prog(t, TL.swell, 0.5)));
  w.key.intensity = SUN_INTENSITY * open * hush;
  w.rim.intensity = 0.7 * open * hush * (1 - smooth(0, 1, prog(t, TL.hit, 2.0)));

  // I — typing.
  const typed = Math.max(0, Math.min(PROMPT.length, Math.floor((t - TL.typeStart) / ((TL.typeEnd - TL.typeStart) / PROMPT.length))));
  if (typed !== w.lastTyped) {
    w.lastTyped = typed;
    const g = w.barText.g;
    g.clearRect(0, 0, w.barText.canvas.width, w.barText.canvas.height);
    g.font = font.mono(80, 500);
    g.fillStyle = COLOR.ember;
    (g as unknown as { letterSpacing: string }).letterSpacing = '0px';
    g.fillText('›', 100, 198);
    g.font = font.mono(80, 400);
    g.fillStyle = COLOR.ink;
    g.fillText(PROMPT.slice(0, typed), 175, 198);
    w.barText.texture.needsUpdate = true;
  }
  {
    const g = w.barText.g;
    g.font = font.mono(80, 400);
    const px = 175 + g.measureText(PROMPT.slice(0, typed)).width + 10;
    w.caret.position.x = -1.25 + (px / 2500) * 2.5;
    const blinking = t < TL.typeStart || t > TL.typeEnd;
    const on = blinking ? (Math.floor(t * 2.2) % 2 === 0 ? 1 : 0) : 1;
    const gone = 1 - prog(t, TL.unfold, 0.3);
    w.caret.visible = on * gone > 0.5;
  }

  // II — unfold.
  const u = prog(t, TL.unfold, 2.2);
  const barScale = mix(1, 0.0, smooth(0, 0.35, u));
  w.bar.visible = barScale > 0.01;
  w.bar.scale.set(1, Math.max(barScale, 0.001), 1);
  for (let i = 0; i < w.cards.length; i++) {
    const card = w.cards[i];
    const local = glide(prog(t, TL.unfold + 0.1 + i * 0.09, 0.95 + i * 0.14));
    const grow = glide(prog(t, TL.unfold + 0.1 + i * 0.09, 0.5));
    const rest = restOf(i, t);
    const home = rest.pos;
    card.visible = grow > 0.001;
    card.position.set(mix(0, home.x, local), mix(1.1, home.y, local), mix(0, home.z, local));
    card.rotation.set(0, mix(0, rest.yaw, local), 0);
    card.scale.set(mix(1.56, 1, local) * Math.max(grow, 0.001), Math.max(grow, 0.001) * mix(0.38, 1, local), 1);
  }
  for (let k = 0; k < w.trails.length; k++) {
    const target = k % w.cards.length;
    const start = TL.unfold + 0.15 + k * 0.06;
    const p = prog(t, start, 0.7);
    const m = w.trails[k];
    m.visible = p > 0 && p < 1;
    if (m.visible) {
      const e = bell(p);
      const home = restOf(target, t).pos;
      tmp.set(mix(-0.6 + (k % 3) * 0.5, home.x, e), mix(1.1, home.y, e) + Math.sin(e * Math.PI) * 0.35, mix(0.1, home.z + 0.05, e));
      m.position.copy(tmp);
      m.scale.setScalar(Math.max(0.001, smooth(0.9, 2.2, tmp.distanceTo(camera.position))));
    }
  }
  w.emberLight.position.set(cam.aim[0], 1.2, cam.aim[2] + 0.6);
  w.emberLight.intensity = t < 12 ? 3.5 * smooth(0, 0.2, prog(t, TL.unfold + 0.5, 3.8)) * (1 - prog(t, TL.unfold + 3.6, 1.0)) : 0;

  // The claims: metal letters flip up in reading order and fall back in reverse.
  flip(w.docTitle, t, TL.docTitle, TL.docTitle + 2.3, glide, easeIn);
  w.docTitle.visible = t > TL.docTitle - 0.1 && t < TL.docTitle + 3.2;
  flip(w.checkTitle, t, TL.check + 0.2, TL.checkEnd - 0.4, glide, easeIn);

  // III — the check.
  const gIn = smooth(0, 1, prog(t, TL.check, 0.6));
  const gOut = 1 - smooth(0, 1, prog(t, TL.checkEnd - 0.35, 0.45));
  w.graph.visible = gIn * gOut > 0.002;
  const faceCheck = 1 - smooth(0, 1, prog(t, TL.check - 0.1, 0.4));
  if (w.graph.visible) {
    const scanP = prog(t, TL.check + 0.9, 1.5);
    const kink = 1 - bell(prog(t, TL.check + 1.6, 1.3));
    const pts = curvePoints(kink);
    const grown = Math.max(2, Math.floor(pts.length * easeOut(prog(t, TL.check + 0.1, 0.8))));
    w.curve.geometry.dispose();
    w.curve.geometry = new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts.slice(0, grown)), 160, 0.0055, 8, false);
    (w.curve.material as THREE.MeshBasicMaterial).color.copy(COLOR.emberHot).multiplyScalar(6 * gIn * gOut);
    w.scan.position.set(-0.6 + 1.2 * scanP, GRAPH_Y0 + GRAPH_H / 2, 0);
    fade(w.scan, (scanP > 0 && scanP < 1 ? 1 : 0) * gIn * gOut);
    fade(w.checkLabel, gIn * (1 - prog(t, TL.check + 2.2, 0.35)) * gOut);
    fade(w.checkOk, prog(t, TL.check + 2.45, 0.35) * gOut);
  }
  w.curveGlow.intensity = 1.6 * gIn * gOut;

  // IV — the cards turn into screens playing the films the document makes.
  const playing = t >= TL.rise - 0.4;
  if (playing) {
    const lt = t - (TL.rise - 0.4);
    for (const mini of w.minis) mini.draw(renderer, lt);
  }
  for (let i = 0; i < w.cards.length; i++) {
    const on = smooth(0, 1, prog(t, TL.rise - 0.2 + i * 0.07, 0.5));
    const screen = w.cardScreens[i];
    const mat = screen.material as THREE.MeshBasicMaterial;
    if (mat.map !== w.minis[i % 3].rt.texture) {
      mat.map = w.minis[i % 3].rt.texture;
      mat.needsUpdate = true;
    }
    mat.opacity = on;
    screen.visible = on > 0.002;
    fade(w.cardFaces[i], i === CHECK_CARD ? faceCheck * (1 - on) : 1 - on);
  }
  // The corridor is behind the drone once it dives; stop drawing it.
  const corridorLive = t < TL.hit + 3.0;
  for (const c of w.cards) if (!corridorLive) c.visible = false;

  // Act II. The sculpture turns slowly, a product on a turntable.
  const s = w.sets;
  s.sculpture.rotation.set(0.35, 0.22 * t, 0.12);
  // Act II's sets stay out of Act I's frames; they arrive while the check card's screen fills the frame.
  s.root.visible = t > TL.rise + 0.3;

  // (d) the screens play, and on the final chord converge into the wordmark.
  markHome.copy(w.mark.position);
  const conv0 = TL.fin - 0.78;
  for (const sc2 of s.screens) {
    const want = w.minis[(sc2.col + sc2.row) % 3].rt.texture;
    const sm = sc2.screen.material as THREE.MeshBasicMaterial;
    if (sm.map !== want) {
      sm.map = want;
      sm.needsUpdate = true;
    }
    const k = sc2.col * 3 + sc2.row;
    const c = easeIn(prog(t, conv0 + (k % 5) * 0.015, TL.fin - conv0 - 0.06));
    sc2.group.visible = t > TL.p3 && c < 0.999;
    sc2.group.position.set(mix(sc2.home.x, markHome.x, c), mix(sc2.home.y, markHome.y, c), mix(sc2.home.z, markHome.z, c));
    sc2.group.rotation.set(0, sc2.yaw * (1 - c), 0);
    sc2.group.scale.setScalar(Math.max(0.001, 1 - c));
  }
  // With the screens gone the pylons retract into the ground: the stage is struck.
  {
    const r = smooth(0, 1, prog(t, TL.fin - 0.3, 1.4));
    for (const py of s.pylons) {
      const h = (py.geometry as THREE.BoxGeometry).parameters.height;
      py.position.y = (py.userData.y0 as number) - r * (h + 0.1);
      py.visible = t > TL.p3 && r < 0.999;
    }
  }
  // "frame" goes into the mark with them, letter by letter.
  {
    const fr = s.frame;
    for (const m of fr.userData.glyphs) {
      const home = m.userData.home as THREE.Vector3;
      const c = easeIn(prog(t, conv0 + (m.userData.order as number) * 0.02, TL.fin - conv0 - 0.08));
      const local = fr.worldToLocal(tmp.copy(markHome));
      m.position.set(mix(home.x, local.x, c), mix(home.y, local.y, c), mix(home.z, local.z, c));
      m.scale.setScalar(Math.max(0.001, 1 - c));
      m.visible = c < 0.999;
    }
  }

  // Finale: "kinema" lands on the chord (the film's one settle), centre-out.
  const n = w.mark.userData.glyphs.length;
  for (const m of w.mark.userData.glyphs) {
    const k = m.userData.order as number;
    const order = Math.abs(k - (n - 1) / 2);
    const p = clamp01((t - TL.fin + 0.02 - order * 0.025) / 0.5);
    const sc3 = p <= 0 ? 0 : mix(0.55, 1, settle(p));
    m.scale.setScalar(Math.max(0.001, sc3));
    m.visible = p > 0;
  }
  const lineP = bell(prog(t, TL.fin + 0.55, 0.9));
  w.markLine.scale.x = Math.max(0.001, lineP * 4.6);
  fade(w.markLine, lineP > 0 ? 1 : 0);
  fade(w.tagline, smooth(0, 1, prog(t, TL.tagline, 0.8)));
  w.tagline.position.y = markHome.y - 1.62 - (1 - move(t, TL.tagline, 1.0)) * 0.12;
  fade(w.credit, smooth(0, 1, prog(t, TL.credit, 0.8)));
  fade(w.music, smooth(0, 1, prog(t, TL.credit + 0.3, 0.8)));
  const fl = prog(t, TL.fin - 0.04, 0.9);
  w.flash.scale.setScalar(1.2 + easeOut(fl) * 6.5);
  fade(w.flash, fl > 0 && fl < 1 ? (1 - fl) * (1 - fl) : 0);
  w.flash.lookAt(camera.position);
}

function lens(frame: number) {
  const cam = cameraAt(frame / FPS);
  return { aperture: cam.aperture, focus: cam.focus };
}

function post(frame: number) {
  const t = frame / FPS;
  const open = easeOut(prog(t, 0, 1.2));
  const kiss = (at: number) => Math.exp(-Math.max(0, t - at) * 5) * (t >= at ? 1 : 0);
  const hitFlash = Math.max(kiss(TL.hit), kiss(TL.fin));
  const out = 1 - smooth(0, 1, prog(t, TL.end - 0.8, 0.8));
  return {
    exposure: (0.08 + 1.02 * open) * out * (1 + hitFlash * 0.3),
    bloomStrength: 0.1 + hitFlash * 0.22,
    bloomThreshold: 0.9,
    saturation: 1.05,
    split: 0.5,
  };
}

function Film() {
  const hdr = useHdr('assets/hdri/studio_small_09_2k.hdr');
  const fonts = useFonts();
  const space = useSpace();
  const type = useTypeface('assets/type/inter-650.json');
  if (hdr === undefined || !fonts || space === undefined || type === undefined) return null;
  if (GROUND_SPEC.pads.length < 6) {
    // The ground needs the letters' places for its pads; the camera keys need the ground.
    GROUND_SPEC = groundSpec(motionLetterXs(type));
    GAP_X = motionGapX(type);
    makeDrone();
  }
  return (
    <CineCanvas
      samples={20}
      shutter={180}
      background="#000000"
      setup={(scene, renderer, camera) => {
        W.world = buildWorld(scene, renderer, camera, hdr, space, type);
      }}
      update={update}
      lens={lens}
      post={post}
      onSample={onSample}
    />
  );
}

export default function Root() {
  return <Composition id="v6" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Film} defaultProps={{}} />;
}

/** For the audit (dronecheck.ts): the same pads as the film, from a typeface on disk. */
export function useLayoutForAudit(type: TypefaceData): void {
  GROUND_SPEC = groundSpec(motionLetterXs(type));
  GAP_X = motionGapX(type);
  makeDrone();
}

