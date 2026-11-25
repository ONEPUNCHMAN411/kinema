/**
 * Kinema launch film v7: one continuous drone flight, 90 s at 60 fps, with two flat 2D pieces flown
 * into and out of, and an attack on Earth.
 *
 *   Act I (0-24.8) — the document (v5/v6's corridor). The drone flies into the check card: a plane
 *     lock (lockpanel.ts) hands the frame to a Kinema-native 2D comp (make_2d.py, "check") and back.
 *   Act II (24.8-54.4) — the films it makes, on the Moon (v6's four worlds). In the amphitheatre the
 *     drone flies into the centre screen: 2D piece "make", ending on an alert every screen then shows.
 *   Act III (54.4-80.4) — the drone lifts off the Moon, Earth rises over the horizon, an alien
 *     mothership slides out over the camera, fighters stream past, the ship charges and fires, Earth
 *     cracks and breaks apart, and a piece of it comes at the lens (attack.ts).
 *   Finale (80.4-90) — the cut, on the music, to the 3D "kinema"; the end slate is native 2D type over it.
 *
 * Light is one sun and the Moon's bounce; colour is the star map, the Moon, Earth and one ember accent.
 * Timing lives in TL (timeline.ts) on the two cues' measured beats.
 */

import * as THREE from 'three';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import { Composition } from '../../src/index.ts';
import { CineCanvas, droneRig, useGltf, useHdr, useTypeface, type CineContext, type DroneKey, type ExtrudedText, type TypefaceData } from '../../src/three/index.ts';
import { EARTH_C, aimBeam, buildBeam, buildEarth, buildExplosion, buildFleet, motherAt, updateExplosion, type Beam, type Earth, type Explosion, type Fleet } from './attack.ts';
import { lockDistance, lockPanel, type LockPanel } from './lockpanel.ts';
import { useStills, type Stills } from './stills.ts';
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

const PROMPT = 'make a 90-second launch film for kinema';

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
// Plane locks. The check card's display (1.6 x 0.9) at fov 30, and the amphitheatre's centre screen
// (3.04 x 1.71) at fov 36: the eye sits square to the panel at the distance where it exactly fills
// the frame. During a lock the camera is exactly there, at rest, with a pinhole lens and the grade's
// optional parts off (post), so the panel and the 2D comp it hands to are the same pixels.

const PANEL1 = { w: CARD_W, h: CARD_H, z: 0.026, fov: 30 };
const PANEL2 = { w: 3.04, h: 1.71, z: 0.047, fov: 36 };
const LOCK1 = {
  eye: [PRESENT.x, PRESENT.y, PRESENT.z + PANEL1.z + lockDistance(PANEL1.h, PANEL1.fov)] as [number, number, number],
  aim: [PRESENT.x, PRESENT.y, PRESENT.z + PANEL1.z] as [number, number, number],
  fov: PANEL1.fov,
};
/** The centre screen of the amphitheatre (column 4, row 1); set once the ground is known. */
const LOCK2 = { eye: [0, 0, 0] as [number, number, number], aim: [0, 0, 0] as [number, number, number], fov: PANEL2.fov };
function setLock2(): void {
  const y = gy(AMPH.x, AMPH.z - AMPH.r) + 1.25 + 1 * 2.15 + 0.9;
  const z = AMPH.z - AMPH.r + PANEL2.z;
  LOCK2.aim = [AMPH.x, y, z];
  LOCK2.eye = [AMPH.x, y, z + lockDistance(PANEL2.h, PANEL2.fov)];
}
setLock2();
/** 0..1: how locked the camera is at t (eases in over 0.6 s before a lock and out after it). */
function lockWeight(t: number): { w: number; lock: typeof LOCK1 | null } {
  for (const [a, b, L] of [[TL.lock1In, TL.lock1Out, LOCK1], [TL.lock2In, TL.lock2Out, LOCK2]] as const) {
    if (t >= a - 0.6 && t <= b + 0.6) {
      const w = t < a ? smooth(0, 1, (t - (a - 0.6)) / 0.6) : t > b ? 1 - smooth(0, 1, (t - b) / 0.6) : 1;
      return { w, lock: L };
    }
  }
  return { w: 0, lock: null };
}
/** The frame where the title cuts in: the first whole frame at or after TL.fin. */
const CUT_T = Math.ceil(TL.fin * 60) / 60;
/** The title stage: far out in space, away from the Moon and the wreck. */
const STAGE = new THREE.Vector3(6000, 0, 0);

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
  setLock2();
  const path: DroneKey[] = [
    // Act I (v5's flight to the check)
    { t: 0.0, at: [0.25, 1.28, 4.4] },
    { t: 2.6, at: [0.08, 1.24, 2.9] },
    { t: TL.unfold + 1.5, at: [-0.15, 1.36, 0.3] },
    { t: TL.docTitle + 0.2, at: [-0.45, 1.46, -1.9] },
    { t: TL.docTitle + 2.2, at: [-0.7, 1.5, -3.9] },
    { t: TL.check - 0.8, at: [0.0, 1.44, -5.4] },
    { t: TL.check + 1.0, at: [0.36, 1.42, -6.05] },
    // Into the check card until it fills the frame; held while the 2D piece plays; back out.
    { t: TL.lock1In, at: LOCK1.eye },
    { t: TL.lock1Out, at: LOCK1.eye },
    { t: TL.lock1Out + 0.75, at: [0.38, 1.43, -6.05] },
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
    // (d) out over the ramp, over "frame" and into the amphitheatre's centre screen.
    { t: TL.p4 + 1.0, at: above(2.0, 5.6, -110.5) },
    { t: TL.p4 + 2.8, at: above(1.8, 4.9, -119.5) },
    { t: TL.lock2In - 2.2, at: [AMPH.x, LOCK2.eye[1] + 0.5, LOCK2.eye[2] + 8.0] },
    { t: TL.lock2In - 1.4, at: [AMPH.x, LOCK2.eye[1] + 0.2, LOCK2.eye[2] + 4.2] },
    { t: TL.lock2In, at: LOCK2.eye },
    { t: TL.lock2Out, at: LOCK2.eye },
    // Act III: one rising arc off the alerting wall and over it, then a launch toward Earth:
    // from rest to about 70 m/s and back down to a slow drift as Earth breaks.
    { t: TL.liftoff + 1.4, at: [AMPH.x, LOCK2.eye[1] + 3.2, LOCK2.eye[2] + 2.6] },
    { t: TL.earthrise + 0.9, at: [1.6, LOCK2.eye[1] + 9.5, LOCK2.eye[2] - 2.0] },
    { t: 60.0, at: [2.0, 14, -158] },
    { t: 61.6, at: [3.0, 26, -205] },
    { t: 63.2, at: [4.5, 34, -290] },
    { t: 65.0, at: [5.0, 32, -410] },
    { t: 67.0, at: [3.0, 22, -550] },
    { t: 69.0, at: [-1.0, 12, -670] },
    { t: TL.beam, at: [-5.0, 0, -775] },
    { t: 73.0, at: [-8.0, -10, -840] },
    { t: TL.explode, at: [-10.0, -18, -885] },
    { t: TL.explode + 2.5, at: [-11.5, -22, -905] },
    { t: CUT_T, at: [-12.0, -23, -912] },
  ];
  const look: DroneKey[] = [
    { t: 0.0, at: [0.0, 1.1, 0.0] },
    { t: 2.6, at: [0.0, 1.12, -0.5] },
    { t: TL.unfold + 1.5, at: [0.9, 1.25, -3.5] },
    { t: TL.docTitle + 0.2, at: [1.4, 1.3, -4.6] },
    { t: TL.docTitle + 2.2, at: [1.2, 1.32, -6.4] },
    { t: TL.check - 0.8, at: [0.5, 1.4, -8.0] },
    { t: TL.check + 1.0, at: [PRESENT.x, PRESENT.y + 0.02, PRESENT.z] },
    { t: TL.lock1In, at: LOCK1.aim },
    { t: TL.lock1Out, at: LOCK1.aim },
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
    { t: TL.p4 + 2.6, at: [WORD_FRAME.x, gy(WORD_FRAME.x, WORD_FRAME.z) + 2.4, AMPH.z - 6] },
    { t: TL.lock2In, at: LOCK2.aim },
    { t: TL.lock2Out, at: LOCK2.aim },
    { t: TL.liftoff + 1.4, at: [AMPH.x, LOCK2.aim[1] + 0.8, LOCK2.aim[2]] },
    { t: TL.earthrise + 0.9, at: [EARTH_C.x * 0.4, -140, -900] },
    { t: TL.mothership + 1.2, at: [EARTH_C.x, EARTH_C.y + 200, EARTH_C.z] },
    // Up and ahead as the mothership slides out over the camera, then back down to Earth.
    { t: TL.mothership + 3.2, at: [6, 75, -420] },
    { t: TL.fighters + 0.8, at: [EARTH_C.x, EARTH_C.y + 150, EARTH_C.z] },
    { t: TL.charge, at: [-30, -80, -1350] },
    { t: TL.beam, at: [EARTH_C.x - 20, EARTH_C.y + 120, EARTH_C.z] },
    { t: TL.explode, at: [EARTH_C.x, EARTH_C.y + 60, EARTH_C.z] },
    { t: CUT_T, at: [EARTH_C.x, EARTH_C.y + 40, EARTH_C.z] },
  ];
  return { path, look };
}

let DRONE: ReturnType<typeof droneRig>;
function makeDrone() {
  const { path, look } = flight();
  DRONE = droneRig({
    duration: CUT_T,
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
  { t: TL.lock2In - 0.8, v: [36, 0.03] },
  { t: TL.lock2Out + 0.4, v: [36, 0.03] },
  { t: TL.earthrise, v: [44, 0.02] },
  { t: TL.mothership + 2.0, v: [50, 0.01] },
  { t: TL.fighters + 1.5, v: [46, 0.01] },
  { t: TL.charge, v: [42, 0.01] },
  { t: TL.explode, v: [40, 0.01] },
  // The drone's lens ends at the cut; the title has its own (cameraAt). Keys 1 ms apart in a
  // time-knotted spline swing wildly between them, and the shutter's sub-frame samples smear that
  // into a zoom blur.
  { t: CUT_T, v: [40, 0.01] },
];

export function cameraAtForAudit(t: number) {
  return cameraAt(t);
}
export function groundForAudit(x: number, z: number) {
  return gy(x, z);
}

function cameraAt(t: number) {
  const [lensFov, lensAperture] = spline(LENS, Math.min(t, CUT_T));
  if (t >= CUT_T) {
    // The title: a still, slow push on the wordmark (its own camera; the cut is on the music).
    const k = easeOut(prog(t, CUT_T, TL.end - CUT_T));
    const eye: [number, number, number] = [STAGE.x, STAGE.y + 0.15, STAGE.z + 11.6 - 0.9 * k];
    const aim: [number, number, number] = [STAGE.x, STAGE.y - 0.35, STAGE.z];
    return { eye, aim, up: [0, 1, 0] as [number, number, number], roll: 0, fov: 34 - k, aperture: 0.03, focus: 11.4 - 0.9 * k };
  }
  const pose = DRONE(t);
  let eye = pose.eye;
  let aim = pose.look;
  let up = pose.up;
  let fov = lensFov;
  let aperture = lensAperture;
  const { w, lock } = lockWeight(t);
  if (lock !== null && w > 0) {
    eye = [mix(eye[0], lock.eye[0], w), mix(eye[1], lock.eye[1], w), mix(eye[2], lock.eye[2], w)];
    aim = [mix(aim[0], lock.aim[0], w), mix(aim[1], lock.aim[1], w), mix(aim[2], lock.aim[2], w)];
    up = [mix(up[0], 0, w), mix(up[1], 1, w), mix(up[2], 0, w)];
    fov = mix(fov, lock.fov, w);
    aperture = aperture * (1 - w);
  }
  const focus = Math.hypot(eye[0] - aim[0], eye[1] - aim[1], eye[2] - aim[2]);
  return { eye, aim, up, roll: pose.rollDeg * (1 - w), fov, aperture, focus };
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
  flash: THREE.Mesh;
  panel1: LockPanel;
  panel2: LockPanel;
  stills: Stills;
  earth: Earth;
  fleet: Fleet;
  beam: Beam;
  boom: Explosion;
  drift: THREE.InstancedMesh;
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

function buildWorld(scene: THREE.Scene, renderer: THREE.WebGLRenderer, camera: THREE.PerspectiveCamera, hdr: THREE.DataTexture, space: SpaceAssets, type: TypefaceData, stills: Stills, models: { mother: THREE.Object3D; fighters: THREE.Object3D[] }): World {
  camera.near = 0.06;
  camera.far = 6000;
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
  // Above the card, so the push into the card leaves it behind at the top of the frame.
  checkTitle.position.set(0, 0.6, 0.04);
  cards[CHECK_CARD].add(checkTitle);

  // Act II's worlds.
  const sets = buildSets(scene, type, env, COLOR.emberHot, gy);

  // The plane-lock panels: the check card's display, and the amphitheatre's centre screen.
  const panel1 = lockPanel(PANEL1.w, PANEL1.h);
  panel1.mesh.position.set(0, 0, PANEL1.z);
  panel1.mesh.renderOrder = 12;
  cards[CHECK_CARD].add(panel1.mesh);
  panel1.show(stills.checkIn);
  const panel2 = lockPanel(PANEL2.w, PANEL2.h);
  const centre = sets.screens.find((sc) => sc.col === Math.floor(AMPH.cols / 2) && sc.row === 1)!;
  panel2.mesh.position.set(0, 0, PANEL2.z);
  centre.group.add(panel2.mesh);
  centre.screen.visible = false;
  centre.group.userData.lock = true;
  panel2.show(stills.makeIn);

  // Act III.
  const earth = buildEarth(scene, stills.day, stills.clouds, stills.night, motherAt(TL.beam));
  const fleet = buildFleet(scene, models.mother, models.fighters, env);
  const beam = buildBeam(scene);
  const boom = buildExplosion(scene, earth, stills.day, new THREE.Vector3(...cameraAt(TL.explode).eye));

  // The title stage, far out: the wordmark, and a few embers of the wreck drifting past.
  const markMetal = metal(env, COLOR.emberHot, 0.8);
  const mark = metalText(type, 'kinema', markMetal, { height: 1.45, align: 'center', anchor: 'center', tracking: -0.03, depth: 0.26 });
  mark.position.copy(STAGE);
  scene.add(mark);
  const markLine = new THREE.Mesh(new THREE.PlaneGeometry(1, 0.035), new THREE.MeshBasicMaterial({ color: COLOR.emberHot.clone().multiplyScalar(7), toneMapped: false, transparent: true }));
  markLine.position.set(STAGE.x, STAGE.y - 1.18, STAGE.z + 0.4);
  scene.add(markLine);
  const flash = new THREE.Mesh(new THREE.RingGeometry(0.98, 1.0, 160), new THREE.MeshBasicMaterial({ color: COLOR.emberHot.clone().multiplyScalar(8), toneMapped: false, transparent: true, side: THREE.DoubleSide }));
  flash.position.copy(STAGE);
  scene.add(flash);
  const drift = new THREE.InstancedMesh(new THREE.IcosahedronGeometry(1, 0), new THREE.MeshBasicMaterial({ color: COLOR.emberHot.clone().multiplyScalar(1.6), toneMapped: false }), 60);
  drift.frustumCulled = false;
  scene.add(drift);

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
    flash,
    panel1,
    panel2,
    stills,
    earth,
    fleet,
    beam,
    boom,
    drift,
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
  // Close work needs a close near plane; Act III spans kilometres and needs the depth precision.
  camera.near = t < TL.liftoff + 1.0 ? 0.06 : 0.5;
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
  flip(w.checkTitle, t, TL.check + 0.2, TL.lock1Out + 0.2, glide, easeIn);

  // III — the check card becomes the checker's display (2D piece 1's first frame), the drone flies
  // into it, and after the lock it shows the piece's last frame until the cards become screens.
  w.graph.visible = false;
  w.curveGlow.intensity = 0;
  const faceCheck = 1 - smooth(0, 1, prog(t, TL.check - 0.3, 0.4));
  const ex = post(ctx.frame).exposure;
  w.panel1.show(t < TL.lock1In + 0.5 ? w.stills.checkIn : w.stills.checkOut);
  w.panel1.setExposure(ex);
  w.panel1.setFade(smooth(0, 1, prog(t, TL.check - 0.3, 0.4)));
  // Off once the card has become a screen like the others (its film fades in behind the panel).
  w.panel1.mesh.visible = t > TL.check - 0.3 && t < TL.rise - 0.2 + CHECK_CARD * 0.07 + 0.3;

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

  // (d) the screens play their films; the centre one shows 2D piece 2's first frame until the lock and
  // its last (the alert) after it, and from then every screen shows the alert.
  const alert = t >= TL.lock2Out;
  for (const sc2 of s.screens) {
    const want = alert ? w.stills.makeOut : w.minis[(sc2.col + sc2.row) % 3].rt.texture;
    const sm = sc2.screen.material as THREE.MeshBasicMaterial;
    if (sm.map !== want) {
      sm.map = want;
      sm.needsUpdate = true;
    }
    sc2.group.visible = t > TL.p3 && t < TL.fighters;
  }
  for (const py of s.pylons) py.visible = t > TL.p3 && t < TL.fighters;
  w.panel2.show(t < TL.lock2In + 0.5 ? w.stills.makeIn : w.stills.makeOut);
  w.panel2.setExposure(ex);
  w.panel2.setFade(1);
  if (t > TL.fighters) s.root.visible = false;

  // Act III. The mothership slides over the camera and takes station; its core charges, it fires.
  const fleet = w.fleet;
  const mpos = motherAt(t, tmp);
  fleet.mother.position.copy(mpos);
  fleet.mother.visible = t > TL.mothership - 0.5 && t < CUT_T;
  fleet.mother.lookAt(EARTH_C);
  fleet.mother.rotateY(Math.PI);
  const charge = smooth(0, 1, prog(t, TL.charge, TL.beam - TL.charge));
  const firing = t >= TL.beam && t < TL.explode + 0.4;
  fleet.motherCore.scale.setScalar(Math.max(0.001, 2 + 10 * charge * (firing ? 1.15 : 1) * (t > TL.explode ? Math.max(0, 1 - (t - TL.explode) * 3) : 1)));
  (fleet.motherCore.material as THREE.MeshBasicMaterial).opacity = Math.min(1, 0.15 + charge);
  for (const f of fleet.fighters) {
    const ft = t - f.t0;
    f.obj.visible = ft > -0.6 && t < TL.explode + 2 && t > TL.fighters - 1;
    if (!f.obj.visible) continue;
    // Each starts behind the camera's position at its launch and flies at Earth, faster than the drone.
    const base = cameraAt(Math.max(TL.fighters - 1, f.t0 - 0.6)).eye;
    f.obj.position.set(base[0] + f.from.x, base[1] + f.from.y, base[2] + f.from.z).addScaledVector(f.dir, f.speed * Math.max(0, ft + 0.6));
    f.obj.lookAt(f.obj.position.clone().add(f.dir));
    f.obj.rotateY(Math.PI);
  }
  const from = fleet.motherCore.getWorldPosition(new THREE.Vector3());
  const grow = easeOut(prog(t, TL.beam, 0.22));
  const width = firing ? 3.2 * (t > TL.explode ? Math.max(0, 1 - (t - TL.explode) / 0.4) : 1) * (0.92 + 0.08 * Math.sin(t * 61)) : 0;
  aimBeam(w.beam, from, w.earth.impactPoint, grow, width);
  // Earth cracks from the impact, then breaks.
  w.earth.uniforms.uCrack.value = clamp01((t - TL.beam - 0.15) / (TL.explode - TL.beam - 0.2));
  w.earth.uniforms.uGlow.value = t > TL.beam ? 0.4 + 0.6 * smooth(0, 1, prog(t, TL.beam, TL.explode - TL.beam)) : 0;
  w.earth.group.rotation.y = 2.15 + t * 0.004;
  w.earth.group.updateMatrixWorld(true);
  updateExplosion(w.boom, w.earth, t, camera.position);
  w.earth.group.visible = t > TL.lock2In && t < CUT_T;
  w.boom.shock.visible = w.boom.shock.visible && t < CUT_T;

  // Finale: "kinema" lands on the chord (the film's one settle), centre-out; the slate is 2D.
  markHome.copy(w.mark.position);
  const n = w.mark.userData.glyphs.length;
  for (const m of w.mark.userData.glyphs) {
    const k = m.userData.order as number;
    const order = Math.abs(k - (n - 1) / 2);
    const p = clamp01((t - CUT_T + 0.0 - order * 0.025) / 0.5);
    const sc3 = p <= 0 ? 0 : mix(0.55, 1, settle(p));
    m.scale.setScalar(Math.max(0.001, sc3));
    m.visible = p > 0;
  }
  const lineP = bell(prog(t, CUT_T + 0.55, 0.9));
  w.markLine.scale.x = Math.max(0.001, lineP * 4.6);
  fade(w.markLine, lineP > 0 ? 1 : 0);
  const fl = prog(t, CUT_T, 0.9);
  w.flash.scale.setScalar(1.2 + easeOut(fl) * 6.5);
  fade(w.flash, fl > 0 && fl < 1 ? (1 - fl) * (1 - fl) : 0);
  w.flash.lookAt(camera.position);
  // Embers of the wreck drift slowly past the title, far behind it.
  w.drift.visible = t >= CUT_T;
  if (w.drift.visible) {
    const r = (i: number, k: number) => {
      const x = Math.sin(i * 12.9898 + k * 78.233) * 43758.5453;
      return x - Math.floor(x);
    };
    for (let i = 0; i < 60; i++) {
      const tt = t - CUT_T;
      _dm.makeTranslation(STAGE.x - 60 + r(i, 1) * 120 + tt * (1.5 + r(i, 2) * 3), STAGE.y - 25 + r(i, 3) * 50, STAGE.z - 40 - r(i, 4) * 80);
      _dm.scale(new THREE.Vector3().setScalar(0.03 + r(i, 5) * 0.09));
      w.drift.setMatrixAt(i, _dm);
    }
    w.drift.instanceMatrix.needsUpdate = true;
  }
}
const _dm = new THREE.Matrix4();

function lens(frame: number) {
  const cam = cameraAt(frame / FPS);
  return { aperture: cam.aperture, focus: cam.focus };
}

function post(frame: number) {
  const t = frame / FPS;
  const open = easeOut(prog(t, 0, 1.2));
  const kiss = (at: number) => Math.exp(-Math.max(0, t - at) * 5) * (t >= at ? 1 : 0);
  const hitFlash = Math.max(kiss(TL.hit), kiss(CUT_T), 0.8 * kiss(TL.beam), kiss(TL.explode));
  const out = 1 - smooth(0, 1, prog(t, TL.end - 0.8, 0.8));
  // On a plane lock the grade's optional parts fade out, so the panel and the 2D comp match exactly.
  const g = 1 - lockWeight(t).w;
  return {
    exposure: (0.08 + 1.02 * open) * out * (1 + hitFlash * 0.3),
    bloomStrength: (0.1 + hitFlash * 0.22) * g,
    bloomThreshold: 0.9,
    saturation: mix(1.0, 1.05, g),
    split: 0.5 * g,
    vignette: 0.28 * g,
    grain: 0.035 * g,
    aberration: 0.0012 * g,
    lift: 0,
  };
}

function Film() {
  const hdr = useHdr('assets/hdri/studio_small_09_2k.hdr');
  const fonts = useFonts();
  const space = useSpace();
  const type = useTypeface('assets/type/inter-650.json');
  const stills = useStills();
  const mother = useGltf('assets/models/glb/Pancake.glb');
  const omen = useGltf('assets/models/glb/Omen.glb');
  const bob = useGltf('assets/models/glb/Bob.glb');
  if (hdr === undefined || !fonts || space === undefined || type === undefined || stills === undefined || mother === undefined || omen === undefined || bob === undefined) return null;
  if (GROUND_SPEC.pads.length < 6) {
    // The ground needs the letters' places for its pads; the camera keys need the ground.
    GROUND_SPEC = groundSpec(motionLetterXs(type));
    GAP_X = motionGapX(type);
    setLock2();
    makeDrone();
  }
  return (
    <CineCanvas
      samples={20}
      shutter={180}
      background="#000000"
      setup={(scene, renderer, camera) => {
        W.world = buildWorld(scene, renderer, camera, hdr, space, type, stills, { mother: mother.scene, fighters: [omen.scene, bob.scene] });
      }}
      update={update}
      lens={lens}
      post={post}
      onSample={onSample}
    />
  );
}

export default function Root() {
  return <Composition id="v7" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Film} defaultProps={{}} />;
}

/** For the audit (dronecheck.ts): the same pads as the film, from a typeface on disk. */
export function useLayoutForAudit(type: TypefaceData): void {
  GROUND_SPEC = groundSpec(motionLetterXs(type));
  GAP_X = motionGapX(type);
  setLock2();
  makeDrone();
}

