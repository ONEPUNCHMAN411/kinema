/**
 * v6 sets: the 3D type's materials and moves, and Act II's four worlds on the Moon.
 *
 * The route is laid out first (drone-flight): every set stands beside the flight line or across it
 * with a gap to fly through, never stacked along it. Coordinates are metres; the route runs toward
 * -z from the end of the card corridor (z = -12) to the amphitheatre (z = -137).
 *
 *   (a) a chrome sculpture on a plinth, the word "light" stood at its foot   z = -46
 *   (b) the word "motion" in 2.2 m letters on the canyon's lip, a gap at its middle (T|I)   z = -76
 *   (c) a canyon cut into the regolith, the word "cut" on its floor near the exit   z = -81 .. -115
 *   (d) an amphitheatre of screens on pylons, the word "frame" on its floor   z = -134
 */

import * as THREE from 'three';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import { extrudedText, layoutText, type ExtrudedText, type ExtrudedTextOptions, type TypefaceData } from '../../src/three/index.ts';
import type { Canyon, Crater, GroundSpec, Pad } from './moon.ts';

// ---------------------------------------------------------------------------------------------
// Layout.

export const SCULPT = { x: -5, z: -46, plinthR: 3.6, plinthH: 1.6 };
/** Stood on the plinth's top at its front-right edge, turned to the passing drone: the product's name plate. */
export const WORD_LIGHT = { x: -5 + 2.2, z: -46 + 1.9, cap: 0.75, yaw: 0.85 };
/** Read on the approach from 20-25 m (about 20 m wide), so it fits a 50-degree lens; tracked open for a 1.7 m T|I gap. */
export const WORD_MOTION = { x: 0, z: -76, cap: 2.2, tracking: 0.45 };
export const CANYON: Canyon = {
  centre: (z: number) => 1.5 + 2.8 * Math.sin(((z + 81) / 23) * Math.PI),
  z0: -81,
  z1: -104,
  depth: 9.5,
  floorHalf: 6.5,
  rimHalf: 14,
  entry: 5,
  exit: 11,
};
export const WORD_CUT = { z: -100.5, cap: 2.4 };
/** span: the arc's angle in radians; nine 3.2 m screens need about 31 m of arc at r = 12.5. */
export const AMPH = { x: 1.5, z: -134, r: 12.5, cols: 9, rows: 3, span: 2.45 };
export const WORD_FRAME = { x: 1.5, z: -128.5, cap: 1.1 };
/** The wordmark's place: the arena's centre, at eye height. */
export const MARK_AT = { x: 1.5, z: -137, lift: 3.1 };

const CRATERS: Crater[] = [
  { x: -24, z: -40, r: 9, depth: 1.6 },
  { x: 22, z: -63, r: 6, depth: 1.1 },
  { x: -20, z: -88, r: 7, depth: 1.3 },
  { x: 26, z: -110, r: 11, depth: 2.0 },
  { x: -28, z: -135, r: 8, depth: 1.4 },
  { x: 30, z: -170, r: 7, depth: 1.2 },
  { x: -18, z: -185, r: 12, depth: 2.2 },
  { x: 11, z: -30, r: 3.5, depth: 0.6 },
  { x: -12, z: -72, r: 3, depth: 0.5 },
  { x: 14, z: -82, r: 2.5, depth: 0.45 },
];

export function groundSpec(motionLetters: number[]): GroundSpec {
  const pads: Pad[] = [
    { x: SCULPT.x, z: SCULPT.z, r: SCULPT.plinthR + 1.0, blend: 6 },
    ...motionLetters.map((x) => ({ x, z: WORD_MOTION.z, r: 2.6, blend: 3 })),
    { x: CANYON.centre(WORD_CUT.z), z: WORD_CUT.z, r: 3, blend: 2 },
    { x: AMPH.x, z: AMPH.z, r: AMPH.r + 3, blend: 7 },
  ];
  return { x0: -70, x1: 70, z0: -14, z1: -185, step: 0.5, edge: 16, pads, canyon: CANYON, craters: CRATERS };
}

// ---------------------------------------------------------------------------------------------
// Metal type.

export interface Metal {
  face: THREE.MeshPhysicalMaterial;
  edge: THREE.MeshStandardMaterial;
}

/**
 * Polished metal faces and an ember edge. The ember lives on the bevel only (weighted by how far the
 * normal tilts toward the face), so the walls stay dark metal and the letter reads as metal lit from
 * its own edge, not as a glowing block.
 */
export function metal(env: THREE.Texture, ember: THREE.Color, edgeGlow: number): Metal {
  const face = new THREE.MeshPhysicalMaterial({
    color: 0xe2ddd5,
    metalness: 1,
    roughness: 0.17,
    clearcoat: 0.35,
    clearcoatRoughness: 0.12,
    envMap: env,
    envMapIntensity: 1.15,
  });
  const edge = new THREE.MeshStandardMaterial({
    color: 0x9a8a78,
    metalness: 1,
    roughness: 0.3,
    envMap: env,
    envMapIntensity: 0.9,
    emissive: ember,
    emissiveIntensity: edgeGlow,
  });
  edge.onBeforeCompile = (shader) => {
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', '#include <common>\nattribute float aEdge;\nvarying float vEdge;')
      .replace('#include <begin_vertex>', '#include <begin_vertex>\nvEdge = aEdge;');
    shader.fragmentShader = shader.fragmentShader
      .replace('#include <common>', '#include <common>\nvarying float vEdge;')
      .replace('#include <emissivemap_fragment>', '#include <emissivemap_fragment>\ntotalEmissiveRadiance *= vEdge;');
  };
  edge.customProgramCacheKey = () => 'kinema-ember-edge';
  return { face, edge };
}

/** Bevel weight per vertex: 0 on the walls, rising to 1 where the bevel turns toward the face. */
function tagEdges(g: ExtrudedText): void {
  const seen = new Set<THREE.BufferGeometry>();
  for (const m of g.userData.glyphs) {
    const geo = m.geometry;
    if (seen.has(geo)) continue;
    seen.add(geo);
    const n = geo.getAttribute('normal');
    const a = new Float32Array(n.count);
    for (let i = 0; i < n.count; i++) {
      const z = Math.abs(n.getZ(i));
      a[i] = z < 0.12 ? 0 : z > 0.97 ? 0.55 : Math.min(1, Math.max(0, (z - 0.12) / 0.5));
    }
    geo.setAttribute('aEdge', new THREE.BufferAttribute(a, 1));
  }
}

export function metalText(font: TypefaceData, text: string, m: Metal, opts: ExtrudedTextOptions): ExtrudedText {
  const g = extrudedText(font, text, [m.face, m.edge], { tracking: -0.02, bevelSegments: 5, curveSegments: 12, ...opts });
  tagEdges(g);
  return g;
}

/**
 * Kinetic type for 3D letters: each glyph flips up about its baseline from lying on its back, in
 * reading order (stagger 0.03 s, 0.45 s each, decelerating), and leaves in reverse order, faster.
 * Edge-on glyphs are hidden so a flat letter never shows as a sliver.
 */
export function flip(text: ExtrudedText, t: number, enter: number, exit: number | null, ease: (x: number) => number, easeIn: (x: number) => number): void {
  const n = text.userData.glyphs.length;
  for (const m of text.userData.glyphs) {
    const k = m.userData.order as number;
    const pIn = ease(Math.min(1, Math.max(0, (t - enter - k * 0.03) / 0.45)));
    const pOut = exit === null ? 0 : easeIn(Math.min(1, Math.max(0, (t - exit - (n - 1 - k) * 0.02) / 0.26)));
    const a = (-Math.PI / 2) * (1 - pIn) + (-Math.PI / 2) * pOut;
    m.rotation.x = a;
    m.visible = Math.abs(a) < Math.PI / 2 - 0.02;
  }
}

// ---------------------------------------------------------------------------------------------
// The worlds.

export interface Sets {
  /** Everything in Act II, so it can stay out of Act I's frames until the reveal. */
  root: THREE.Group;
  sculpture: THREE.Mesh;
  light: ExtrudedText;
  motion: ExtrudedText;
  cut: ExtrudedText;
  frame: ExtrudedText;
  screens: { group: THREE.Group; screen: THREE.Mesh; home: THREE.Vector3; yaw: number; col: number; row: number }[];
  pylons: THREE.Mesh[];
}

/** The middle of the T|I gap in "motion" (world x): the hole the drone flies through. */
export function motionGapX(font: TypefaceData): number {
  const l = layoutText(font, 'motion', { height: WORD_MOTION.cap, tracking: WORD_MOTION.tracking, anchor: 'baseline' });
  const t = l.glyphs[2];
  const i = l.glyphs[3];
  return WORD_MOTION.x + (t.x + t.inkMax + i.x + i.inkMin) / 2;
}

/** Where each letter of "motion" stands (x), so the ground can be flattened under them first. */
export function motionLetterXs(font: TypefaceData): number[] {
  const probe = extrudedText(font, 'motion', new THREE.MeshBasicMaterial(), { height: WORD_MOTION.cap, tracking: WORD_MOTION.tracking, bevelThickness: 0, depth: 0.01 });
  const xs = probe.userData.glyphs.map((m) => WORD_MOTION.x + (m.userData.home as THREE.Vector3).x);
  for (const m of probe.userData.glyphs) m.geometry.dispose();
  return xs;
}

/** Stand a text on the ground: its baseline on the ground under its centre, turned by yaw. */
function standOn(g: ExtrudedText, x: number, z: number, y: (x: number, z: number) => number, yaw: number): void {
  g.position.set(x, y(x, z) - 0.02, z);
  g.rotation.y = yaw;
  // Baseline at the group's origin (anchor 'baseline'), so letters touch the ground.
}

export function buildSets(world: THREE.Scene, font: TypefaceData, env: THREE.Texture, ember: THREE.Color, ground: (x: number, z: number) => number): Sets {
  const scene = new THREE.Group();
  world.add(scene);
  const big = metal(env, ember, 0.55);
  const small = metal(env, ember, 0.9);

  // (a) The sculpture: the product film's chrome knot, eleven metres of it, on a stone plinth.
  const baseY = ground(SCULPT.x, SCULPT.z);
  const plinth = new THREE.Mesh(
    new THREE.CylinderGeometry(SCULPT.plinthR, SCULPT.plinthR + 0.15, SCULPT.plinthH, 96, 1),
    new THREE.MeshStandardMaterial({ color: 0x1e1f22, roughness: 0.55, metalness: 0.2, envMap: env, envMapIntensity: 0.4 }),
  );
  plinth.position.set(SCULPT.x, baseY + SCULPT.plinthH / 2 - 0.05, SCULPT.z);
  plinth.castShadow = true;
  plinth.receiveShadow = true;
  scene.add(plinth);
  const sculpture = new THREE.Mesh(
    new THREE.TorusKnotGeometry(3.1, 0.82, 420, 48, 2, 3),
    new THREE.MeshPhysicalMaterial({ color: 0xe6e2da, metalness: 1, roughness: 0.14, clearcoat: 0.4, clearcoatRoughness: 0.08, envMap: env, envMapIntensity: 1.7 }),
  );
  sculpture.position.set(SCULPT.x, baseY + SCULPT.plinthH + 5.6, SCULPT.z);
  sculpture.castShadow = true;
  sculpture.receiveShadow = true;
  scene.add(sculpture);
  // A chrome stem carries it: the knot is held, not floating over its plinth.
  const stem = new THREE.Mesh(
    new THREE.CylinderGeometry(0.32, 0.42, 5.2, 48),
    new THREE.MeshPhysicalMaterial({ color: 0xd6d2ca, metalness: 1, roughness: 0.22, envMap: env, envMapIntensity: 1.4 }),
  );
  stem.position.set(SCULPT.x, baseY + SCULPT.plinthH + 2.5, SCULPT.z);
  stem.castShadow = true;
  stem.receiveShadow = true;
  scene.add(stem);

  const light = metalText(font, 'light', small, { height: WORD_LIGHT.cap, anchor: 'baseline', depth: 0.3 });
  light.position.set(WORD_LIGHT.x, baseY + SCULPT.plinthH - 0.06, WORD_LIGHT.z);
  light.rotation.y = WORD_LIGHT.yaw;
  scene.add(light);

  // (b) "motion": monumental letters across the route, tracked open so the T|I gap can be flown.
  const motion = metalText(font, 'motion', big, { height: WORD_MOTION.cap, tracking: WORD_MOTION.tracking, anchor: 'baseline', depth: 0.28 });
  motion.position.set(WORD_MOTION.x, 0, WORD_MOTION.z);
  // Each letter stands on the ground under itself (the Moon curves under a 25 m word).
  for (const m of motion.userData.glyphs) {
    const home = m.userData.home as THREE.Vector3;
    home.y = ground(WORD_MOTION.x + home.x, WORD_MOTION.z) - 0.03;
    m.position.copy(home);
  }
  scene.add(motion);

  // (c) "cut", on the canyon floor at its exit, facing up the canyon.
  const cut = metalText(font, 'cut', big, { height: WORD_CUT.cap, anchor: 'baseline', depth: 0.3 });
  const cx = CANYON.centre(WORD_CUT.z);
  standOn(cut, cx, WORD_CUT.z, ground, 0.12);
  scene.add(cut);

  // (d) The amphitheatre: screens on dark metal pylons in an arc facing back up the route.
  const screens: Sets['screens'] = [];
  const pylons: THREE.Mesh[] = [];
  const bezelGeo = new RoundedBoxGeometry(3.2, 1.8, 0.08, 4, 0.05);
  const bezelMat = new THREE.MeshPhysicalMaterial({ color: 0x1a1b1e, metalness: 0.9, roughness: 0.35, envMap: env, envMapIntensity: 0.6 });
  const pylonMat = new THREE.MeshStandardMaterial({ color: 0x232428, metalness: 0.85, roughness: 0.4, envMap: env, envMapIntensity: 0.5 });
  for (let c = 0; c < AMPH.cols; c++) {
    const ang = ((c - (AMPH.cols - 1) / 2) / ((AMPH.cols - 1) / 2)) * (AMPH.span / 2);
    const x = AMPH.x + Math.sin(ang) * AMPH.r;
    const z = AMPH.z - Math.cos(ang) * AMPH.r;
    const gy = ground(x, z);
    const top = 1.25 + (AMPH.rows - 1) * 2.15 + 0.9;
    const pylon = new THREE.Mesh(new THREE.BoxGeometry(0.22, top, 0.22), pylonMat);
    pylon.position.set(x, gy + top / 2 - 0.05, z - 0.25 * Math.cos(ang));
    pylon.castShadow = true;
    pylon.receiveShadow = true;
    pylon.userData.y0 = pylon.position.y;
    scene.add(pylon);
    pylons.push(pylon);
    for (let r = 0; r < AMPH.rows; r++) {
      const g = new THREE.Group();
      const bezel = new THREE.Mesh(bezelGeo, bezelMat);
      bezel.castShadow = true;
      g.add(bezel);
      const screen = new THREE.Mesh(new THREE.PlaneGeometry(3.04, 1.71), new THREE.MeshBasicMaterial({ toneMapped: false }));
      screen.position.z = 0.045;
      g.add(screen);
      const home = new THREE.Vector3(x, gy + 1.25 + r * 2.15 + 0.9, z);
      g.position.copy(home);
      g.rotation.y = -ang;
      scene.add(g);
      screens.push({ group: g, screen, home, yaw: -ang, col: c, row: r });
    }
  }

  const frame = metalText(font, 'frame', small, { height: WORD_FRAME.cap, anchor: 'baseline', depth: 0.3 });
  standOn(frame, WORD_FRAME.x, WORD_FRAME.z, ground, 0);
  scene.add(frame);

  return { root: scene, sculpture, light, motion, cut, frame, screens, pylons };
}
