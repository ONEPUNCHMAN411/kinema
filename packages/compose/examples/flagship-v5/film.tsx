/**
 * Kinema launch film v5 — one continuous take, 30 s at 60 fps.
 *
 *   I    prompt   an agent types one sentence into a glass bar in the dark
 *   II   unfold   the bar becomes the film's document: glass cards fan out, ops fly in as ember light
 *   III  check    the camera rides the document to one card; a kinked curve is checked and smoothed
 *   IV   rise     the cards turn into screens playing the films the document makes; the wall grows
 *   V    hit      everything converges into the wordmark on the music's hit
 *
 * There are no cuts and no transition presets: every change of idea is a camera move or an object
 * changing state in the same world, so a join cannot be spotted because there is no join.
 * Timing lives in TL (seconds) and is fitted to the score's bars (see score.json).
 */

import * as THREE from 'three';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import { Composition } from '../../src/index.ts';
import { useHdr } from '../../src/three/index.ts';
import { CineCanvas, droneRig, type CineContext, type DroneKey } from '../../src/three/index.ts';
import { useFonts } from './fonts.ts';
import { useSpace, type SpaceAssets } from './space.ts';
import {
  COLOR,
  FPS,
  HEIGHT,
  WIDTH,
  bell,
  clamp01,
  drawText,
  easeIn,
  easeOut,
  font,
  glide,
  mix,
  move,
  prog,
  smooth,
  spline,
  textPlane,
  textTexture,
  type Key,
} from './look.ts';
import { TL } from './timeline.ts';

const DURATION = Math.round(TL.end * FPS);

// ---------------------------------------------------------------------------------------------
// Content

const PROMPT = 'make a 30-second launch film for kinema';

const CARDS: { head: string; body: string[] }[] = [
  { head: 'doc.json', body: ['{ "fps": [60, 1],', '  "comps": ["main"],', '  "version": 214 }'] },
  { head: 'op 001 · create-comp', body: ['{ "op": "create-comp",', '  "comp": "main",', '  "size": [1920, 1080] }'] },
  { head: 'op 014 · add-layer', body: ['{ "op": "add-layer",', '  "kind": "text",', '  "id": "title" }'] },
  { head: 'op 052 · set-key', body: ['{ "op": "set-key",', '  "path": "camera.pos",', '  "ease": "bell" }'] },
  { head: 'op 087 · add-layer', body: ['{ "op": "add-layer",', '  "kind": "scene",', '  "src": "studio.glb" }'] },
  { head: 'op 133 · set-prop', body: ['{ "op": "set-prop",', '  "path": "shutter",', '  "value": 180 }'] },
  { head: 'op 214 · add-layer', body: ['{ "op": "add-layer",', '  "kind": "audio",', '  "src": "score.wav" }'] },
];

const CARD_W = 1.6;
const CARD_H = 0.9;
const CHECK_CARD = 3;
/** The check card's graph: x from -0.6 to 0.6, y from GRAPH_Y0 up GRAPH_H (card-local, metres). */
const GRAPH_Y0 = -0.25;
const GRAPH_H = 0.4;

/**
 * The document is a corridor: seven glass cards stand side by side down the right of a flight line
 * that runs along -z, each turned to face the line and the oncoming drone. The drone flies down it
 * and the cards pass like billboards; a stacked deck (the first cut) cannot be flown past.
 */
const CARD_X = 1.6;
const CARD_Z0 = -1.0;
const CARD_DZ = -2.0;
function cardHome(i: number): THREE.Vector3 {
  return new THREE.Vector3(CARD_X + (i % 2) * 0.25, 1.22 + (i % 2 === 0 ? 0.0 : 0.1), CARD_Z0 + CARD_DZ * i);
}
/** Faces -x (the flight line) and +z (the oncoming drone). */
const CARD_YAW = -0.96;
/** Where the checked op is pulled out to: into the flight line, square to the drone. */
const PRESENT = new THREE.Vector3(0.4, 1.4, -8.2);
/** A card's resting pose at time t: its place in the corridor, or, for the checked op, pulled out. */
function restOf(i: number, t: number): { pos: THREE.Vector3; yaw: number } {
  const home = cardHome(i);
  if (i !== CHECK_CARD) return { pos: home, yaw: CARD_YAW };
  // Pulled out for the check, slid back into the corridor as it turns into a screen.
  const p = bell(prog(t, TL.check - 1.0, 1.5)) * (1 - bell(prog(t, TL.rise + 0.1, 1.7)));
  const pos = home.clone().lerp(PRESENT, p);
  pos.y += Math.sin(p * Math.PI) * 0.18;
  return { pos, yaw: mix(CARD_YAW, 0, p) };
}

/** The screens in the rise: an amphitheatre at the end of the corridor, facing back up it. */
const WALL_COLS = 8;
const WALL_COUNT = 32;
const WALL_C = new THREE.Vector3(0.4, 0, -14);
function wallHome(j: number): { pos: THREE.Vector3; yaw: number } {
  const row = Math.floor(j / WALL_COLS);
  const col = j % WALL_COLS;
  const a = (col - (WALL_COLS - 1) / 2) * 0.235;
  const r = 7.6;
  return {
    pos: new THREE.Vector3(WALL_C.x + Math.sin(a) * r, 0.95 + row * 1.12, WALL_C.z - Math.cos(a) * r - (row % 2) * 0.35),
    yaw: -a,
  };
}

/** Space: the Moon below the action, and one sun. */
const MOON_R = 520;
const MOON_C = new THREE.Vector3(6, -MOON_R - 20, -150);
const SUN_DIR = new THREE.Vector3(-0.86, 0.36, 0.36).normalize();
const SUN_INTENSITY = 3.2;
const STAR_GAIN = 0.85;
/**
 * World view direction -> star-map direction. Galactic centre (+x in the map) is turned onto the
 * camera's main look (-z), lifted 9 degrees above the Moon's limb, and rolled 32 degrees so the
 * Milky Way crosses the frame on a diagonal.
 */
const SKY_ROT = new THREE.Matrix3().setFromMatrix4(
  new THREE.Matrix4()
    .makeRotationZ(-0.157)
    .multiply(new THREE.Matrix4().makeRotationX(0.56))
    .multiply(new THREE.Matrix4().makeRotationY(-Math.PI / 2)),
);

/** The wordmark's place: the centre of the amphitheatre, facing back up the corridor. */
const MARK = new THREE.Vector3(0.4, 2.15, -18.5);

// ---------------------------------------------------------------------------------------------
// Camera: a drone. `droneRig` (compose/three) flies the eye along a smooth path through these
// waypoints, arriving at each at its time with progress that only ever moves forward; the gimbal
// aims at the points of interest; the airframe banks into turns; everything is damped. Times land on
// the score's bars (timeline.ts).

const FLIGHT: DroneKey[] = [
  { t: 0.0, at: [0.25, 1.28, 4.4] },
  { t: 2.6, at: [0.08, 1.24, 2.9] },
  { t: TL.unfold + 1.5, at: [-0.15, 1.36, 0.3] },
  { t: TL.docTitle + 0.2, at: [-0.45, 1.46, -1.9] },
  { t: TL.docTitle + 2.2, at: [-0.7, 1.5, -3.9] },
  { t: TL.check - 0.8, at: [0.0, 1.44, -5.4] },
  { t: TL.check + 1.0, at: [0.36, 1.42, -6.05] },
  { t: TL.checkEnd - 0.25, at: [0.4, 1.41, -6.4] },
  { t: TL.rise + 2.2, at: [-0.55, 3.0, -8.6] },
  { t: TL.rise + 4.5, at: [0.95, 3.7, -10.4] },
  { t: TL.breath - 0.1, at: [0.42, 2.85, -11.3] },
  { t: TL.swell, at: [0.4, 2.72, -11.55] },
  { t: TL.hit + 0.9, at: [0.4, 2.25, -14.6] },
  { t: TL.end, at: [0.4, 2.2, -15.0] },
];
const GIMBAL: DroneKey[] = [
  { t: 0.0, at: [0.0, 1.1, 0.0] },
  { t: 2.6, at: [0.0, 1.12, -0.5] },
  { t: TL.unfold + 1.5, at: [0.9, 1.25, -3.5] },
  { t: TL.docTitle + 0.2, at: [1.4, 1.3, -4.6] },
  { t: TL.docTitle + 2.2, at: [1.2, 1.32, -6.4] },
  { t: TL.check - 0.8, at: [0.5, 1.4, -8.0] },
  { t: TL.check + 1.0, at: [PRESENT.x, PRESENT.y + 0.02, PRESENT.z] },
  { t: TL.checkEnd - 0.25, at: [PRESENT.x + 0.01, PRESENT.y + 0.01, PRESENT.z] },
  { t: TL.rise + 2.2, at: [0.4, 2.2, -15.0] },
  { t: TL.rise + 4.5, at: [0.4, 2.4, -19.0] },
  { t: TL.breath - 0.1, at: [0.4, 2.35, -18.5] },
  { t: TL.hit + 0.9, at: [MARK.x, MARK.y - 0.12, MARK.z] },
  { t: TL.end, at: [MARK.x, MARK.y - 0.16, MARK.z] },
];
const DRONE = droneRig({
  duration: TL.end,
  path: FLIGHT,
  look: GIMBAL,
  bank: { gain: 3.5, maxDeg: 5 },
  damp: { hz: 240, sigma: (t) => mix(0.45, 0.28, Math.exp(-((t - (TL.hit - 0.15)) ** 2) / (2 * 0.55 ** 2))) },
});

const LENS: Key<number[]>[] = [
  // fov, aperture
  { t: 0.0, v: [30, 0.045] },
  { t: TL.unfold - 0.1, v: [30, 0.045] },
  { t: TL.unfold + 1.4, v: [34, 0.03] },
  { t: TL.check - 0.9, v: [34, 0.03] },
  { t: TL.check + 0.7, v: [30, 0.035] },
  { t: TL.checkEnd - 0.2, v: [30, 0.035] },
  { t: TL.rise + 2.2, v: [40, 0.02] },
  { t: TL.swell, v: [44, 0.012] },
  { t: TL.hit + 0.9, v: [34, 0.02] },
  { t: TL.end, v: [34, 0.02] },
];

export function cameraAtForAudit(t: number) {
  return cameraAt(t);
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
// Mini films: three tiny scenes rendered to textures for the screens.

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
  const knot = new THREE.Mesh(
    new THREE.TorusKnotGeometry(0.42, 0.14, 220, 32),
    new THREE.MeshPhysicalMaterial({ color: 0xd8d4cc, metalness: 1, roughness: 0.22, clearcoat: 0.4 }),
  );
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
  const plane = new THREE.Mesh(new THREE.PlaneGeometry(1, 0.5625), new THREE.MeshBasicMaterial({ map: texture }));
  scene.add(plane);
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
          background: '#1E2766',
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
  const sky = new THREE.Color(0xe08a78);
  scene.background = sky;
  scene.fog = new THREE.Fog(sky, 2, 14);
  const cam = new THREE.PerspectiveCamera(42, 16 / 9, 0.1, 60);
  const geo = new THREE.PlaneGeometry(40, 40, 160, 160);
  const pos = geo.attributes.position as THREE.BufferAttribute;
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i);
    const y = pos.getY(i);
    pos.setZ(i, Math.sin(x * 0.55) * 0.35 + Math.sin(y * 0.4 + x * 0.2) * 0.45 + Math.sin(x * 1.7 + y * 1.3) * 0.08);
  }
  geo.computeVertexNormals();
  const land = new THREE.Mesh(geo, new THREE.MeshStandardMaterial({ color: 0x7a4a36, roughness: 0.95, flatShading: false }));
  land.rotation.x = -Math.PI / 2;
  scene.add(land);
  const sun = new THREE.DirectionalLight(0xffd2a8, 3.2);
  sun.position.set(-4, 2, -8);
  scene.add(sun);
  scene.add(new THREE.HemisphereLight(0xffc49a, 0x2a1a14, 0.9));
  return {
    rt,
    draw(renderer, t) {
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
  docTitle: THREE.Mesh;
  checkTitle: THREE.Mesh;
  wall: THREE.Group[];
  mark: THREE.Mesh;
  markLine: THREE.Mesh;
  tagline: THREE.Mesh;
  credit: THREE.Mesh;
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

/** Per sample: the sky rides with the eye and ignores the lens tilt. */
function onSample(camera: THREE.PerspectiveCamera, base: { position: THREE.Vector3; quaternion: THREE.Quaternion }): void {
  const sky = SKY.mesh;
  if (sky === undefined) return;
  sky.position.copy(camera.position);
  skyQ.copy(base.quaternion).multiply(camera.quaternion.clone().invert());
  ((sky.material as THREE.ShaderMaterial).uniforms.lensFix.value as THREE.Matrix3).setFromMatrix4(new THREE.Matrix4().makeRotationFromQuaternion(skyQ));
}

/** Smoked glass: dark enough that warm off-white type holds 4.5:1 on it, highlights kept soft. */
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

function buildWorld(scene: THREE.Scene, renderer: THREE.WebGLRenderer, hdr: THREE.DataTexture, space: SpaceAssets): World {
  const pm = new THREE.PMREMGenerator(renderer);
  const env = pm.fromEquirectangular(hdr).texture;
  scene.environment = env;
  // The studio HDRI stays only as a faint reflection source so glass and metal read; the light is the sun.
  scene.environmentIntensity = 0.14;
  // Space. The sky is NASA's Deep Star Maps 2020 (galactic orientation, so the Milky Way is one band),
  // tilted so the band crosses the frame on a diagonal. It is a backdrop: unlit, no fog, no depth write.
  // The sky: NASA's Deep Star Maps 2020 (galactic orientation, so the Milky Way is one band), drawn by a
  // shader that samples the equirect map by view direction (no pole seam, no mip collapse) on a sphere
  // that rides with the eye. `lensFix` undoes each lens sample's tilt, so stars stay points while the
  // foreground takes the depth of field; the AA jitter still applies.
  const skyMat = new THREE.ShaderMaterial({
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
        // A touch under the photograph's saturation, so the sky sits below the palette's chroma ceiling
        // and the ember accent stays the one saturated hue (PALETTE).
        c = mix(vec3(dot(c, vec3(0.2126, 0.7152, 0.0722))), c, 0.78);
        gl_FragColor = vec4(c, 1.0);
      }`,
  });
  const sky = new THREE.Mesh(new THREE.SphereGeometry(100, 48, 24), skyMat);
  sky.frustumCulled = false;
  sky.renderOrder = -10;
  scene.add(sky);
  SKY.mesh = sky;

  // The Moon (LRO colour map), large and close below the action: its limb is the film's horizon.
  const moon = new THREE.Mesh(
    new THREE.SphereGeometry(MOON_R, 384, 192),
    new THREE.MeshStandardMaterial({ color: 0x6b6b6b, map: space.moon, bumpMap: space.moon, bumpScale: 3, roughness: 0.97, metalness: 0, envMapIntensity: 0 }),
  );
  moon.position.copy(MOON_C);
  moon.rotation.set(0.2, -0.9, 0.1);
  scene.add(moon);

  // One sun: a fixed, raking key from the upper left and slightly in front, so every card face
  // takes the same light from the same side for the whole take. Shadows between the glass.
  const key = new THREE.DirectionalLight(COLOR.sun, 0);
  key.position.copy(SUN_DIR).multiplyScalar(30).add(new THREE.Vector3(3, 1.4, -3));
  key.target.position.set(3, 1.4, -3);
  key.castShadow = true;
  key.shadow.mapSize.set(4096, 4096);
  key.shadow.bias = -0.0004;
  key.shadow.normalBias = 0.02;
  const sc = key.shadow.camera;
  sc.left = -11;
  sc.right = 11;
  sc.top = 11;
  sc.bottom = -11;
  sc.near = 1;
  sc.far = 80;
  scene.add(key);
  scene.add(key.target);
  // The Moon's bounce: grey-warm light from below, deep space from above.
  scene.add(new THREE.HemisphereLight(0x0b1222, 0x7d766c, 0.55));
  // A faint cool rim from behind (earthshine), to separate glass edges from the dark.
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
  const barLabel = new THREE.Mesh(
    new THREE.PlaneGeometry(2.5, 0.34),
    new THREE.MeshBasicMaterial({ map: barText.texture, transparent: true, depthWrite: false, toneMapped: false }),
  );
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
    const face = new THREE.Mesh(
      new THREE.PlaneGeometry(CARD_W, CARD_H),
      new THREE.MeshBasicMaterial({ map: cardTexture(i), transparent: true, depthWrite: false, toneMapped: false }),
    );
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

  // Ops in flight: short ember streaks (motion blur stretches them).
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
  const scan = new THREE.Mesh(new THREE.PlaneGeometry(0.006, GRAPH_H + 0.06),new THREE.MeshBasicMaterial({ color: new THREE.Color(COLOR.ink).multiplyScalar(2.2), toneMapped: false, transparent: true }));
  graph.add(scan);
  const checkLabel = textPlane({ width: 1400, height: 100, padX: 0, lines: [{ text: 'CAMERA-LINEAR · 3 kinks', font: font.mono(50, 500), color: COLOR.ember, dy: 70 }] }, 0.7);
  checkLabel.position.set(-0.25, -0.36, 0);
  graph.add(checkLabel);
  const checkOk = textPlane({ width: 1400, height: 100, padX: 0, lines: [{ text: 'kin check · 0 errors', font: font.mono(50, 500), color: COLOR.muted, dy: 70 }] }, 0.7);
  checkOk.position.set(-0.25, -0.36, 0);
  graph.add(checkOk);
  graph.position.set(0, 0.03, 0.03);
  graph.scale.setScalar(1.0);
  cards[CHECK_CARD].add(graph);
  graph.visible = false;
  const curveGlow = new THREE.PointLight(COLOR.emberHot, 0, 2.0, 2);
  cards[CHECK_CARD].add(curveGlow);
  curveGlow.position.set(0, 0, 0.25);

  // Titles in the world.
  const docTitle = textPlane({ width: 2400, height: 300, padX: 0, lines: [{ text: 'A film is a document.', font: font.display(170, 600), color: COLOR.ink, tracking: -4, dy: 200 }] }, 1.95);
  {
    const tt = TL.docTitle + 1.2;
    const cam = cameraAt(tt);
    const probe = new THREE.PerspectiveCamera(cam.fov, WIDTH / HEIGHT, 0.05, 100);
    probe.position.set(cam.eye[0], cam.eye[1], cam.eye[2]);
    probe.lookAt(cam.aim[0], cam.aim[1], cam.aim[2]);
    probe.updateMatrixWorld();
    const depth = 3.6;
    const dir = new THREE.Vector3(-0.3, 0.58, 0.5).unproject(probe).sub(probe.position).normalize();
    // Scale the ray so the point sits `depth` metres along the view axis.
    const fwd = new THREE.Vector3(0, 0, -1).applyQuaternion(probe.quaternion);
    docTitle.position.copy(probe.position).addScaledVector(dir, depth / dir.dot(fwd));
    docTitle.quaternion.copy(probe.quaternion);
  }
  scene.add(docTitle);
  // The check card's proposition sits on the card itself, above its curve.
  const checkTitle = textPlane({ width: 2400, height: 260, padX: 0, lines: [{ text: 'Every frame, checked.', font: font.display(150, 600), color: COLOR.ink, tracking: -3, dy: 175 }] }, 1.28);
  checkTitle.position.set(-0.07, 0.31, 0.031);
  cards[CHECK_CARD].add(checkTitle);

  // IV — the screen wall.
  const wall: THREE.Group[] = [];
  const bezelGeo = new RoundedBoxGeometry(1.5, 0.86, 0.04, 4, 0.03);
  const bezelMat = new THREE.MeshPhysicalMaterial({ color: 0x1a1b1e, metalness: 0.9, roughness: 0.35 });
  for (let j = 0; j < WALL_COUNT; j++) {
    const g = new THREE.Group();
    const bezel = new THREE.Mesh(bezelGeo, bezelMat);
    g.add(bezel);
    const s = new THREE.Mesh(new THREE.PlaneGeometry(1.42, 0.8), new THREE.MeshBasicMaterial({ toneMapped: false }));
    s.position.z = 0.021;
    g.add(s);
    g.visible = false;
    scene.add(g);
    wall.push(g);
  }

  // V — the wordmark.
  const mark = textPlane({ width: 2400, height: 600, align: 'center', lines: [{ text: 'kinema', font: font.display(440, 650), color: COLOR.ink, tracking: -14, dy: 420 }] }, 3.2);
  mark.position.copy(MARK);
  scene.add(mark);
  const haze = new THREE.Mesh(
    new THREE.PlaneGeometry(9, 5),
    new THREE.ShaderMaterial({
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
      fog: false,
      uniforms: { a: { value: 0 }, c1: { value: new THREE.Color(COLOR.indigo) }, c2: { value: new THREE.Color(COLOR.cyan) } },
      vertexShader: 'varying vec2 vUv; void main() { vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }',
      fragmentShader: `uniform float a; uniform vec3 c1; uniform vec3 c2; varying vec2 vUv;
        void main() {
          vec2 d = (vUv - 0.5) * vec2(1.8, 1.0);
          float r = length(d);
          vec3 c = mix(c2 * 0.5, c1, smoothstep(0.0, 0.5, r));
          gl_FragColor = vec4(c * a * exp(-r * r * 6.0), 1.0);
        }`,
    }),
  );
  haze.position.set(MARK.x, MARK.y - 0.2, MARK.z - 0.8);
  haze.renderOrder = 5;
  scene.add(haze);
  mark.userData.haze = haze;
  const markLine = new THREE.Mesh(new THREE.PlaneGeometry(1, 0.012), new THREE.MeshBasicMaterial({ color: COLOR.emberHot.clone().multiplyScalar(7), toneMapped: false, transparent: true }));
  markLine.position.set(MARK.x, MARK.y - 0.43, MARK.z);
  scene.add(markLine);
  const tagline = textPlane({ width: 2400, height: 160, align: 'center', lines: [{ text: 'The video engine your agent can drive.', font: font.display(96, 400), color: COLOR.muted, tracking: 0, dy: 110 }] }, 2.6);
  tagline.position.set(MARK.x, MARK.y - 0.64, MARK.z);
  scene.add(tagline);
  const credit = textPlane({ width: 2400, height: 120, align: 'center', lines: [{ text: 'This film was made by an agent, with Kinema.', font: font.mono(50, 400), color: '#D3D8E2', dy: 80 }] }, 2.1);
  credit.position.set(MARK.x, MARK.y - 1.02, MARK.z);
  scene.add(credit);
  // The score is CC BY 3.0: the end slate carries its attribution (kin credits: end_slate_required).
  const music = textPlane({ width: 2400, height: 100, align: 'center', lines: [{ text: 'Music: "Arctic Orchestral Cue" by graham_makes, CC BY 3.0', font: font.mono(44, 400), color: '#AEB6C6', dy: 70 }] }, 1.75);
  music.position.set(MARK.x, MARK.y - 1.16, MARK.z);
  scene.add(music);
  credit.userData.music = music;
  const flash = new THREE.Mesh(new THREE.RingGeometry(0.98, 1.0, 128), new THREE.MeshBasicMaterial({ color: COLOR.emberHot.clone().multiplyScalar(8), toneMapped: false, transparent: true, side: THREE.DoubleSide }));
  flash.position.copy(MARK);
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
    wall,
    mark,
    markLine,
    tagline,
    credit,
    flash,
    emberLight,
    key,
    rim,
    minis: [miniProduct(env), miniType(), miniLand()],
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

function curvePoints(kink: number): THREE.Vector3[] {
  // A bell move (the corpus default) blended with a kinked, piecewise-linear path.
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

function update(ctx: CineContext): void {
  const w = W.world;
  if (w === undefined) return;
  const t = ctx.frame / FPS;
  const { camera, renderer } = ctx;

  // Camera.
  const cam = cameraAt(t);
  camera.position.set(cam.eye[0], cam.eye[1], cam.eye[2]);
  camera.fov = cam.fov;
  camera.updateProjectionMatrix();
  // The drone's banked up vector, so its roll survives the lookAt.
  camera.up.set(cam.up[0], cam.up[1], cam.up[2]);
  camera.lookAt(cam.aim[0], cam.aim[1], cam.aim[2]);

  // The sun keeps one direction for the whole take; only its shadow frustum follows the gimbal's
  // target, so the corridor and the amphitheatre are both inside the shadow map.
  w.key.target.position.set(cam.aim[0], cam.aim[1], cam.aim[2]);
  w.key.position.copy(SUN_DIR).multiplyScalar(30).add(w.key.target.position);
  const open = easeOut(prog(t, 0, 1.4));
  // The breath: the light leans back for the 0.75 s the music drops out, then returns with the swell.
  const hush = 1 - 0.35 * smooth(0, 1, prog(t, TL.breath - 0.3, 0.45)) * (1 - smooth(0, 1, prog(t, TL.swell, 0.5)));
  w.key.intensity = SUN_INTENSITY * open * hush;
  w.rim.intensity = 0.7 * open * hush;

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
    w.caret.position.y = 0.0;
    const blinking = t < TL.typeStart || t > TL.typeEnd;
    const on = blinking ? (Math.floor(t * 2.2) % 2 === 0 ? 1 : 0) : 1;
    const gone = 1 - prog(t, TL.unfold, 0.3);
    w.caret.visible = on * gone > 0.5;
  }

  // II — unfold: the bar becomes card 0; the other cards slide out of it along the document.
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
  // Ops arriving: ember streaks fly from the bar into each card.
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
      // A spark that passes close to the lens defocuses into a blob: it shrinks away near the camera.
      const near = tmp.distanceTo(camera.position);
      m.scale.setScalar(Math.max(0.001, smooth(0.9, 2.2, near)));
    }
  }
  w.emberLight.position.set(cam.aim[0], 1.2, cam.aim[2] + 0.6);
  w.emberLight.intensity = 3.5 * smooth(0, 0.2, prog(t, TL.unfold + 0.5, 3.8)) * (1 - prog(t, TL.unfold + 3.6, 1.0));

  // Titles.
  fade(w.docTitle, smooth(0, 1, prog(t, TL.docTitle, 0.8)) * (1 - smooth(0, 1, prog(t, TL.docTitle + 2.3, 0.7))));
  w.docTitle.translateY(0); // placed once in buildWorld; the camera's drift gives it parallax
  fade(w.checkTitle, smooth(0, 1, prog(t, TL.check + 0.2, 0.7)) * (1 - smooth(0, 1, prog(t, TL.checkEnd - 0.35, 0.45))));

  // III — the check: graph fades in, the scan passes, the kinked curve becomes a bell.
  const checkCard = w.cards[CHECK_CARD];
  const gIn = smooth(0, 1, prog(t, TL.check, 0.6));
  const gOut = 1 - smooth(0, 1, prog(t, TL.checkEnd - 0.35, 0.45));
  w.graph.visible = gIn * gOut > 0.002;
  // The card's JSON gives way entirely to the check; it never shows through the curve.
  const faceCheck = 1 - smooth(0, 1, prog(t, TL.check - 0.1, 0.4));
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
  w.curveGlow.intensity = 1.6 * gIn * gOut;
  void checkCard;

  // IV — rise: the cards turn into screens; the wall of screens grows around the document.
  const playing = t >= TL.rise - 0.4;
  if (playing) {
    const lt = t - (TL.rise - 0.4);
    // Draw each mini film once per sample; the screens share them.
    for (const mini of w.minis) mini.draw(renderer, lt);
  }
  for (let i = 0; i < w.cards.length; i++) {
    const on = smooth(0, 1, prog(t, TL.rise - 0.2 + i * 0.07, 0.5));
    const screen = w.cardScreens[i];
    const mat = screen.material as THREE.MeshBasicMaterial;
    mat.map = w.minis[i % 3].rt.texture;
    mat.opacity = on;
    mat.needsUpdate = mat.map !== null && mat.userData.map !== mat.map;
    mat.userData.map = mat.map;
    screen.visible = on > 0.002;
    const face = i === CHECK_CARD ? faceCheck * (1 - on) : 1 - on;
    fade(w.cardFaces[i], face);
  }
  for (let j = 0; j < w.wall.length; j++) {
    const g = w.wall[j];
    // Screens arrive row by row through the build, from the centre outwards.
    const col = j % WALL_COLS;
    const row = Math.floor(j / WALL_COLS);
    const appear = TL.rise + 0.5 + Math.abs(col - (WALL_COLS - 1) / 2) * 0.07 + row * 0.62;
    const a = glide(prog(t, appear, 1.0));
    const home = wallHome(j);
    // V — converge: the wall collapses into the wordmark on the swell, landing on the hit.
    const c = easeIn(prog(t, TL.swell + (j % 5) * 0.015, TL.hit - TL.swell - 0.06));
    g.visible = a > 0.001 && c < 0.999;
    g.position.set(mix(home.pos.x, MARK.x, c), mix(home.pos.y - (1 - a) * 0.6, MARK.y, c), mix(home.pos.z, MARK.z, c));
    g.rotation.set(0, home.yaw * (1 - c), 0);
    g.scale.setScalar(Math.max(0.001, a * (1 - c)));
    const s = g.children[1] as THREE.Mesh;
    const sm = s.material as THREE.MeshBasicMaterial;
    const want = w.minis[(j + 1) % 3].rt.texture;
    if (sm.map !== want) {
      sm.map = want;
      sm.needsUpdate = true;
    }
  }
  // The document's cards also collapse into the mark.
  for (let i = 0; i < w.cards.length; i++) {
    const c = easeIn(prog(t, TL.swell + i * 0.012, TL.hit - TL.swell - 0.08));
    if (c > 0) {
      const card = w.cards[i];
      const home = restOf(i, t).pos;
      card.position.set(mix(home.x, MARK.x, c), mix(home.y, MARK.y, c), mix(home.z, MARK.z, c));
      card.scale.setScalar(Math.max(0.001, 1 - c));
      card.visible = c < 0.999;
    }
  }

  // V — the hit.
  const hitIn = glide(prog(t, TL.hit, 1.1));
  fade(w.mark, smooth(0, 1, prog(t, TL.hit - 0.06, 0.12)));
  ((w.mark.userData.haze as THREE.Mesh).material as THREE.ShaderMaterial).uniforms.a.value =
    0.16 * smooth(0, 1, prog(t, TL.hit - 0.1, 1.4)) * (1 - 0.25 * smooth(0, 1, prog(t, TL.end - 1.5, 1.5)));
  w.mark.scale.setScalar(mix(0.9, 1, hitIn));
  const lineP = bell(prog(t, TL.hit + 0.5, 0.9));
  w.markLine.scale.x = Math.max(0.001, lineP * 2.4);
  fade(w.markLine, lineP > 0 ? 1 : 0);
  fade(w.tagline, smooth(0, 1, prog(t, TL.tagline, 0.8)));
  w.tagline.position.y = MARK.y - 0.64 - (1 - move(t, TL.tagline, 1.0)) * 0.05;
  fade(w.credit, smooth(0, 1, prog(t, TL.credit, 0.8)));
  fade(w.credit.userData.music as THREE.Mesh, smooth(0, 1, prog(t, TL.credit + 0.3, 0.8)));
  const fl = prog(t, TL.hit - 0.04, 0.9);
  w.flash.scale.setScalar(0.9 + easeOut(fl) * 3.4);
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
  const hitFlash = Math.exp(-Math.max(0, t - TL.hit) * 5) * (t >= TL.hit ? 1 : 0);
  const out = 1 - smooth(0, 1, prog(t, TL.end - 0.8, 0.8));
  return {
    exposure: (0.08 + 1.02 * open) * out * (1 + hitFlash * 0.35),
    bloomStrength: 0.1 + hitFlash * 0.25,
    bloomThreshold: 0.9,
    saturation: 1.05,
    split: 0.5,
  };
}

function Film() {
  const hdr = useHdr('assets/hdri/studio_small_09_2k.hdr');
  const fonts = useFonts();
  const space = useSpace();
  if (hdr === undefined || !fonts || space === undefined) return null;
  return (
    <CineCanvas
      samples={20}
      shutter={180}
      background="#000000"
      setup={(scene, renderer) => {
        W.world = buildWorld(scene, renderer, hdr, space);
      }}
      update={update}
      lens={lens}
      post={post}
      onSample={onSample}
    />
  );
}

export default function Root() {
  return <Composition id="v5" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Film} defaultProps={{}} />;
}
