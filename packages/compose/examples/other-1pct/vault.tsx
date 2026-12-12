/**
 * The vault: one dark stone-and-gold world, built from primitives, lit by one fixed warm key (a high
 * lantern to the upper left) and a dim Poly Haven studio HDRI for reflections only (CC0). Ten stations
 * stand along a gallery, one per Part; each opener is a short drone move (droneRig) past its station's
 * props that ends square on a glowing panel in the station's wall, at rest, at the lock distance. The
 * panel shows that Part's UI first frame through lockpanel.ts (the inverse of CineCanvas's tone curve)
 * and the grade's optional parts are off on the lock, so the cut to the UI lands on identical pixels.
 *
 * Station k sits at x = k * GAP. Its wall faces +z; the panel is centred at (x, PY, WALL_Z + 0.03).
 */

import * as THREE from 'three';
import { useLayoutEffect, useRef, useState } from 'react';
import { continueRender, delayRender, failRender, type DelayHandle } from '../../src/async/delay.ts';
import { KinemaComposeError } from '../../src/errors.ts';
import { CineCanvas, assetUrl, droneRig, useHdr, type CineContext } from '../../src/three/index.ts';
import { lockDistance, lockPanel, prepareStill, type LockPanel } from './lockpanel.ts';
import { FPS, bell, clamp01, glide, mix, prog, smoother } from './look.ts';

export const GAP = 40;
export const PY = 1.55;
const WALL_Z = 0;
export const PANEL = { w: 1.6, h: 0.9, fov: 30 };
export const LOCK_D = lockDistance(PANEL.h, PANEL.fov);
export const OPEN_LEN: Record<string, number> = { p01: 6, p02: 6, p03: 6, p04: 6, p05: 6, p06: 6, p07: 6, p08: 6, p09: 6, p10: 6.5 };
export const LOCK_AT = 5.2;          // seconds into an opener when the camera arrives on the lock
const LOCK_BLEND = 1.3;               // the C2 blend from the drone onto the lock pose
const EXPOSURE = 1.0;
const KEY_DIR = new THREE.Vector3(-0.55, 0.78, 0.42).normalize();
const GOLD = new THREE.Color(0.85, 0.62, 0.26);

type V3 = [number, number, number];
const PARTS = ['p01', 'p02', 'p03', 'p04', 'p05', 'p06', 'p07', 'p08', 'p09', 'p10'];

/** Each opener's flight in station-local coordinates (x relative to the station). */
const FLIGHTS: Record<string, { path: [number, V3][]; look: [number, V3][] }> = {
  // 1: the vault floats in darkness; a slow push from far out, past a dormant insignia
  p01: { path: [[0, [-3.2, 3.2, 14]], [2.2, [-1.4, 2.4, 7.5]], [4.25, [0, PY, LOCK_D + 0.9]]], look: [[0, [0, 2.2, 0]], [4.25, [0, PY, 0]]] },
  // 2: low past the pedestal while the block splits along its seams
  p02: { path: [[0, [3.9, 1.35, 8.2]], [2.0, [2.5, 1.55, 5.2]], [4.25, [0, PY, LOCK_D + 0.9]]], look: [[0, [1.0, 1.15, 3.0]], [2.2, [0.4, 1.3, 1.5]], [4.25, [0, PY, 0]]] },
  // 3: through the hall of doors
  p03: { path: [[0, [0.15, 1.6, 15]], [2.4, [0.1, 1.6, 6.5]], [4.25, [0, PY, LOCK_D + 0.9]]], look: [[0, [0, 1.7, 6]], [4.25, [0, PY, 0]]] },
  // 4: over the cipher garden's turning dials
  p04: { path: [[0, [-3.0, 2.9, 9]], [2.2, [-1.0, 2.2, 4.8]], [4.25, [0, PY, LOCK_D + 0.9]]], look: [[0, [0, 0.8, 4.5]], [2.0, [0, 1.0, 2.5]], [4.25, [0, PY, 0]]] },
  // 5: through the nested frames, room inside room
  p05: { path: [[0, [0, 1.7, 13]], [2.4, [0, 1.6, 5.8]], [4.25, [0, PY, LOCK_D + 0.9]]], look: [[0, [0, 1.6, 4]], [4.25, [0, PY, 0]]] },
  // 6: past the clockwork
  p06: { path: [[0, [3.6, 2.2, 8.5]], [2.2, [1.4, 1.8, 4.6]], [4.25, [0, PY, LOCK_D + 0.9]]], look: [[0, [1.6, 1.8, 2.2]], [2.4, [0.6, 1.6, 1.0]], [4.25, [0, PY, 0]]] },
  // 7: along the wall of drawers
  p07: { path: [[0, [-4.2, 1.7, 5.0]], [2.2, [-1.8, 1.6, 3.6]], [4.25, [0, PY, LOCK_D + 0.9]]], look: [[0, [-2.4, 1.6, 0.6]], [2.4, [-0.8, 1.6, 0.3]], [4.25, [0, PY, 0]]] },
  // 8: under the observatory ring
  p08: { path: [[0, [0, 0.9, 11]], [2.3, [0.4, 1.3, 5.6]], [4.25, [0, PY, LOCK_D + 0.9]]], look: [[0, [0, 3.6, 2]], [2.4, [0, 2.2, 1]], [4.25, [0, PY, 0]]] },
  // 9: above the control room, arms reaching into the chambers
  p09: { path: [[0, [2.8, 4.2, 9]], [2.3, [1.2, 2.8, 5.2]], [4.25, [0, PY, LOCK_D + 0.9]]], look: [[0, [0, 0.8, 2.6]], [2.4, [0, 1.3, 1.2]], [4.25, [0, PY, 0]]] },
  // 10: every insignia blazes; the drone settles on the gem (no lock: the close holds this frame)
  p10: { path: [[0, [-2.0, 2.6, 10]], [3.0, [-0.5, 2.0, 6.2]], [6.0, [0, 1.9, 4.6]]], look: [[0, [0, 2.4, 0.5]], [6.0, [0, 1.95, 1.4]]] },
};

function station(pid: string) { return PARTS.indexOf(pid) * GAP; }

const DRONES: Record<string, ReturnType<typeof droneRig>> = {};
for (const pid of PARTS) {
  const f = FLIGHTS[pid];
  const x0 = station(pid);
  const dur = pid === 'p10' ? OPEN_LEN.p10 : LOCK_AT;
  // the flights were drawn for 4.25 s; stretch their times to the opener and start them 20% closer
  const ts = pid === 'p10' ? OPEN_LEN.p10 / 6.0 : LOCK_AT / 4.25;
  const end = f.path[f.path.length - 1][1];
  const near = (p: V3, i: number): V3 => (i === 0 ? [end[0] + (p[0] - end[0]) * 0.8, end[1] + (p[1] - end[1]) * 0.8, end[2] + (p[2] - end[2]) * 0.8] : p);
  DRONES[pid] = droneRig({
    duration: dur,
    path: f.path.map(([t, p], i) => { const q = near(p, i); return { t: t === 4.25 ? LOCK_AT : t * ts, at: [q[0] + x0, q[1], q[2]] as V3 }; }),
    look: f.look.map(([t, p]) => ({ t: t === 4.25 ? LOCK_AT : t * ts, at: [p[0] + x0, p[1], p[2]] as V3 })),
    bank: { gain: 3.0, maxDeg: 4 },
    damp: { hz: 240, sigma: () => 0.4 },
  });
}

/** The camera for an opener at t: the drone, blended (C2) onto the lock pose, then at rest on it. */
export function cameraAt(pid: string, t: number) {
  const x0 = station(pid);
  const pose = DRONES[pid](Math.min(t, pid === 'p10' ? OPEN_LEN.p10 : LOCK_AT));
  let eye = pose.eye, aim = pose.look, up = pose.up, fov = pid === 'p10' ? 36 : mix(40, PANEL.fov, glide(prog(t, 0.8, LOCK_AT - 0.8)));
  let w = 0;
  if (pid !== 'p10') {
    w = smoother(prog(t, LOCK_AT - LOCK_BLEND, LOCK_BLEND));
    const L = { eye: [x0, PY, WALL_Z + 0.03 + LOCK_D] as V3, aim: [x0, PY, WALL_Z + 0.03] as V3 };
    eye = [mix(eye[0], L.eye[0], w), mix(eye[1], L.eye[1], w), mix(eye[2], L.eye[2], w)];
    aim = [mix(aim[0], L.aim[0], w), mix(aim[1], L.aim[1], w), mix(aim[2], L.aim[2], w)];
    up = [mix(up[0], 0, w), mix(up[1], 1, w), mix(up[2], 0, w)];
    fov = mix(fov, PANEL.fov, w);
  }
  return { eye, aim, up, fov, w, roll: pose.rollDeg * (1 - w) };
}

// ------------------------------------------------------------------------------------- materials

function stone(shade = 0.11, rough = 0.86) {
  const v = shade * 0.5;
  return new THREE.MeshStandardMaterial({ color: new THREE.Color(v, v, v * 1.03), roughness: rough, metalness: 0 });
}
function gold(rough = 0.32, emissive = 0) {
  const m = new THREE.MeshStandardMaterial({ color: GOLD, metalness: 1, roughness: rough });
  m.emissive = GOLD.clone();
  m.emissiveIntensity = emissive;
  return m;
}

interface World {
  key: THREE.DirectionalLight;
  panels: Record<string, LockPanel>;
  anim: ((pid: string, t: number) => void)[];
  insignias: THREE.Mesh[];
  gem: THREE.Mesh;
  gemLight: THREE.PointLight;
}
const W: { world?: World; pid: string } = { pid: 'p01' };

function insignia(r: number, mat: THREE.Material) {
  const g = new THREE.Group();
  const ring = new THREE.Mesh(new THREE.TorusGeometry(r, r * 0.07, 16, 64), mat);
  const inner = new THREE.Mesh(new THREE.TorusGeometry(r * 0.62, r * 0.045, 12, 48), mat);
  g.add(ring, inner);
  for (let i = 0; i < 4; i++) {
    const bar = new THREE.Mesh(new THREE.BoxGeometry(r * 0.08, r * 0.55, r * 0.06), mat);
    bar.position.set(Math.cos((i * Math.PI) / 2) * r * 0.81, Math.sin((i * Math.PI) / 2) * r * 0.81, 0);
    bar.rotation.z = (i * Math.PI) / 2;
    g.add(bar);
  }
  return g;
}

function buildWorld(scene: THREE.Scene, env: THREE.Texture, stills: Record<string, THREE.Texture>): World {
  scene.environment = env;
  scene.environmentIntensity = 0.1;
  scene.fog = new THREE.Fog(0x050505, 14, 46);
  const key = new THREE.DirectionalLight(0xffd9a8, 2.2);
  key.castShadow = true;
  key.shadow.mapSize.set(2048, 2048);
  key.shadow.camera.left = -12; key.shadow.camera.right = 12; key.shadow.camera.top = 12; key.shadow.camera.bottom = -12;
  key.shadow.camera.near = 1; key.shadow.camera.far = 80;
  key.shadow.normalBias = 0.03;
  scene.add(key, key.target);
  scene.add(new THREE.HemisphereLight(0x1c1b1a, 0x050505, 0.18));

  const floor = new THREE.Mesh(new THREE.PlaneGeometry(GAP * 12, 60), stone(0.075, 0.92));
  floor.rotation.x = -Math.PI / 2;
  floor.position.set(GAP * 4.5, 0, 10);
  floor.receiveShadow = true;
  scene.add(floor);

  const panels: Record<string, LockPanel> = {};
  const anim: World['anim'] = [];
  const insignias: THREE.Mesh[] = [];
  const goldDim = gold(0.36, 0);
  const add = (o: THREE.Object3D, x0: number) => { o.position.x += x0; o.traverse((c) => { if ((c as THREE.Mesh).isMesh) { c.castShadow = true; c.receiveShadow = true; } }); scene.add(o); return o; };

  PARTS.forEach((pid, k) => {
    const x0 = k * GAP;
    // the wall with its recessed, framed panel
    const wall = new THREE.Mesh(new THREE.BoxGeometry(9, 5.2, 0.6), stone(0.1));
    wall.position.set(0, 2.6, WALL_Z - 0.3);
    add(wall, x0);
    if (pid !== 'p10') {
      const frame = new THREE.Mesh(new THREE.BoxGeometry(PANEL.w + 0.16, PANEL.h + 0.16, 0.05), gold(0.4));
      frame.position.set(0, PY, WALL_Z + 0.0);
      add(frame, x0);
    }
    if (pid !== 'p10') {
      const p = lockPanel(PANEL.w, PANEL.h);
      p.mesh.position.set(x0, PY, WALL_Z + 0.03);
      p.show(stills[pid]);
      p.setExposure(EXPOSURE);
      scene.add(p.mesh);
      panels[pid] = p;
    }
    // a dormant insignia above every panel (they blaze in Part 10)
    const ins = insignia(0.42, goldDim.clone());
    ins.position.set(0, PY + 1.25, WALL_Z + 0.05);
    add(ins, x0);
    ins.traverse((c) => { if ((c as THREE.Mesh).isMesh) insignias.push(c as THREE.Mesh); });
    // two pillars frame each station
    for (const sx of [-3.6, 3.6]) {
      const pil = new THREE.Mesh(new THREE.BoxGeometry(0.7, 5.2, 0.7), stone(0.12));
      pil.position.set(sx, 2.6, 0.5);
      add(pil, x0);
    }
  });

  // --- station props
  const S = (pid: string) => station(pid);
  { // p01: the vault itself, a huge dark block floating, a big dormant insignia beside the flight
    const ins = insignia(1.1, gold(0.38, 0));
    ins.position.set(-2.4, 3.3, 5.0); ins.rotation.y = 0.5;
    add(ins, S('p01'));
    anim.push((pid, t) => { if (pid === 'p01') ins.rotation.z = 0.15 * bell(prog(t, 0, 5)); });
  }
  { // p02: the pedestal and the block that splits along four seams
    const ped = new THREE.Mesh(new THREE.CylinderGeometry(0.42, 0.52, 1.0, 40), stone(0.14, 0.7));
    ped.position.set(0.9, 0.5, 2.8);
    add(ped, S('p02'));
    const pieces: THREE.Mesh[] = [];
    const glow = new THREE.MeshStandardMaterial({ color: GOLD, emissive: GOLD, emissiveIntensity: 0.55, metalness: 0.3, roughness: 0.4 });
    for (let i = 0; i < 4; i++) {
      const m = new THREE.Mesh(new THREE.BoxGeometry(0.13, 0.26, 0.13), glow);
      m.position.set(0.9 + (i % 2 ? 0.065 : -0.065), 1.13, 2.8 + (i < 2 ? 0.1 : -0.1));
      add(m, S('p02'));
      pieces.push(m);
    }
    anim.push((pid, t) => {
      if (pid !== 'p02') return;
      pieces.forEach((m, i) => {
        const k = glide(prog(t, 0.6 + i * 0.35, 1.2));
        m.position.x = S('p02') + 0.9 + (i % 2 ? 0.065 : -0.065) * (1 + 1.8 * k);
        m.position.z = 2.8 + (i < 2 ? 0.065 : -0.065) * (1 + 1.8 * k);
        m.rotation.y = 0.4 * k * (i % 2 ? 1 : -1);
      });
    });
  }
  { // p03: hall of doors, frames along the approach
    for (let i = 0; i < 4; i++) {
      const z = 3 + i * 2.6;
      for (const sx of [-1.1, 1.1]) {
        const post = new THREE.Mesh(new THREE.BoxGeometry(0.22, 3.0, 0.3), stone(0.13));
        post.position.set(sx, 1.5, z);
        add(post, S('p03'));
      }
      const lintel = new THREE.Mesh(new THREE.BoxGeometry(2.44, 0.24, 0.3), gold(0.42));
      lintel.position.set(0, 3.1, z);
      add(lintel, S('p03'));
    }
  }
  { // p04: the cipher garden, short plinths each with a turning dial
    const dials: THREE.Group[] = [];
    for (let i = 0; i < 9; i++) {
      const x = ((i % 3) - 1) * 1.3 - 0.4, z = 2.2 + Math.floor(i / 3) * 1.4;
      const pl = new THREE.Mesh(new THREE.BoxGeometry(0.5, 0.6, 0.5), stone(0.13));
      pl.position.set(x, 0.3, z);
      add(pl, S('p04'));
      const d = insignia(0.22, gold(0.34));
      d.rotation.x = -Math.PI / 2;
      d.position.set(x, 0.62, z);
      add(d, S('p04'));
      dials.push(d);
    }
    anim.push((pid, t) => { if (pid === 'p04') dials.forEach((d, i) => { d.rotation.z = (i % 2 ? 1 : -1) * 1.2 * bell(prog(t, 0.2 + i * 0.12, 3.2)); }); });
  }
  { // p05: nested rooms, frames within frames receding to the wall
    for (let i = 0; i < 5; i++) {
      const s = 1 + i * 0.55, z = 1.1 + i * 1.5;
      const m = gold(0.4);
      const parts: [number, number, number, number][] = [[0, PY + 0.9 * s, 2.6 * s, 0.08], [0, PY - 0.9 * s, 2.6 * s, 0.08], [-1.3 * s, PY, 0.08, 1.8 * s], [1.3 * s, PY, 0.08, 1.8 * s]];
      for (const [x, y, w, h] of parts) {
        const b = new THREE.Mesh(new THREE.BoxGeometry(w, h, 0.08), m);
        b.position.set(x, Math.max(0.04, y), z);
        add(b, S('p05'));
      }
    }
  }
  { // p06: clockwork, three gears turning against each other
    const gears: [THREE.Group, number][] = [];
    const gear = (r: number, teeth: number) => {
      const g = new THREE.Group();
      g.add(new THREE.Mesh(new THREE.CylinderGeometry(r, r, 0.12, 48), gold(0.3)));
      for (let i = 0; i < teeth; i++) {
        const tb = new THREE.Mesh(new THREE.BoxGeometry(0.1, 0.12, r * 0.22), gold(0.3));
        const a = (i / teeth) * Math.PI * 2;
        tb.position.set(Math.cos(a) * r * 1.06, 0, Math.sin(a) * r * 1.06);
        tb.rotation.y = -a;
        g.add(tb);
      }
      g.rotation.x = Math.PI / 2;
      return g;
    };
    for (const [x, y, r, n, dir] of [[1.6, 2.0, 0.7, 18, 1], [2.55, 1.2, 0.45, 12, -1.55], [0.7, 0.9, 0.38, 10, -1.84]] as const) {
      const g = gear(r, n);
      g.position.set(x, y, 1.4);
      add(g, S('p06'));
      gears.push([g, dir]);
    }
    anim.push((pid, t) => { if (pid === 'p06') gears.forEach(([g, d]) => { g.rotation.y = d * 0.35 * t; }); });
  }
  { // p07: the vault of drawers, a wall of them; a few slide out
    const drawers: THREE.Mesh[] = [];
    for (let r = 0; r < 6; r++) for (let c = 0; c < 6; c++) {
      const d = new THREE.Group();
      const box = new THREE.Mesh(new THREE.BoxGeometry(0.42, 0.32, 0.4), stone(0.15, 0.6));
      const handle = new THREE.Mesh(new THREE.BoxGeometry(0.14, 0.03, 0.04), gold(0.3));
      handle.position.set(0, 0, 0.21);
      d.add(box, handle);
      d.position.set(-3.75 + c * 0.46, 0.5 + r * 0.36, 0.25);
      add(d, S('p07'));
      drawers.push(d as unknown as THREE.Mesh);
    }
    const open = [4, 15, 22, 33];
    anim.push((pid, t) => { if (pid === 'p07') open.forEach((i, k) => { drawers[i].position.z = 0.25 + 0.3 * glide(prog(t, 0.5 + k * 0.45, 0.9)); }); });
  }
  { // p08: observatory, a ring overhead and a telescope
    const ring = new THREE.Mesh(new THREE.TorusGeometry(2.4, 0.06, 12, 96), gold(0.35));
    ring.rotation.x = Math.PI / 2;
    ring.position.set(0, 3.9, 2.4);
    add(ring, S('p08'));
    const scope = new THREE.Mesh(new THREE.CylinderGeometry(0.12, 0.2, 2.2, 32), gold(0.3));
    scope.position.set(1.5, 1.6, 2.2); scope.rotation.z = 0.7; scope.rotation.x = -0.3;
    add(scope, S('p08'));
    const stand = new THREE.Mesh(new THREE.CylinderGeometry(0.06, 0.1, 1.2, 16), stone(0.16));
    stand.position.set(1.5, 0.6, 2.2);
    add(stand, S('p08'));
    anim.push((pid, t) => { if (pid === 'p08') ring.rotation.z = 0.25 * bell(prog(t, 0, 5)); });
  }
  { // p09: control room, two segmented arms reaching toward the chambers
    const arms: THREE.Group[] = [];
    for (const sx of [-1.6, 1.6]) {
      const base = new THREE.Group();
      base.position.set(sx, 0, 2.2);
      const seg1 = new THREE.Group(), seg2 = new THREE.Group();
      const a1 = new THREE.Mesh(new THREE.BoxGeometry(0.16, 1.4, 0.16), gold(0.34)); a1.position.y = 0.7;
      const a2 = new THREE.Mesh(new THREE.BoxGeometry(0.12, 1.1, 0.12), gold(0.34)); a2.position.y = 0.55;
      seg1.add(a1); seg2.add(a2); seg2.position.y = 1.4; seg1.add(seg2); base.add(seg1);
      const plinth = new THREE.Mesh(new THREE.CylinderGeometry(0.3, 0.36, 0.3, 32), stone(0.15)); plinth.position.y = 0.15;
      base.add(plinth);
      add(base, S('p09'));
      arms.push(seg1);
    }
    anim.push((pid, t) => {
      if (pid !== 'p09') return;
      arms.forEach((s1, i) => {
        const k = bell(prog(t, 0.3 + i * 0.4, 2.6));
        s1.rotation.z = (i ? 1 : -1) * mix(0.15, 0.7, k);
        (s1.children[1] as THREE.Group).rotation.z = (i ? 1 : -1) * mix(0.3, 1.0, k);
      });
    });
  }
  // p10: the gem
  const gemMat = new THREE.MeshStandardMaterial({ color: GOLD, emissive: GOLD, emissiveIntensity: 0.4, metalness: 0.6, roughness: 0.18, flatShading: true });
  const gem = new THREE.Mesh(new THREE.OctahedronGeometry(0.34, 0), gemMat);
  gem.position.set(S('p10'), 1.95, 1.4);
  gem.castShadow = true;
  scene.add(gem);
  const gemLight = new THREE.PointLight(0xffc870, 0, 9, 2);
  gemLight.position.copy(gem.position);
  scene.add(gemLight);
  return { key, panels, anim, insignias, gem, gemLight };
}

// ------------------------------------------------------------------------------------- the canvas

function update(ctx: CineContext) {
  const w = W.world;
  if (!w) return;
  const pid = W.pid;
  const t = ctx.frame / FPS;
  const cam = cameraAt(pid, t);
  const { camera } = ctx;
  camera.position.set(...cam.eye);
  camera.fov = cam.fov;
  camera.near = 0.05;
  camera.far = 120;
  camera.updateProjectionMatrix();
  camera.up.set(...cam.up);
  camera.lookAt(...cam.aim);
  // one fixed key for the whole world; only its shadow box follows the station
  w.key.target.position.set(station(pid), 1.5, 2);
  w.key.position.copy(KEY_DIR).multiplyScalar(40).add(w.key.target.position);
  for (const f of w.anim) f(pid, t);
  // Part 10: every insignia blazes, the gem turns and brightens
  const blaze = pid === 'p10' ? glide(prog(t, 0.6, 2.4)) : 0;
  for (const m of w.insignias) {
    const mat = m.material as THREE.MeshStandardMaterial;
    mat.emissiveIntensity = blaze * 1.3;
    mat.emissive = GOLD;
  }
  w.gem.rotation.y = pid === 'p10' ? 0.6 + 0.35 * t : 0;
  (w.gem.material as THREE.MeshStandardMaterial).emissiveIntensity = pid === 'p10' ? mix(0.3, 1.25, glide(prog(t, 1.4, 3.0))) : 0.3;
  w.gemLight.intensity = pid === 'p10' ? 2.2 * glide(prog(t, 1.4, 3.0)) : 0;
  for (const p of Object.values(w.panels)) p.setExposure(EXPOSURE);
}

function post(frame: number) {
  const pid = W.pid;
  const t = frame / FPS;
  const g = 1 - cameraAt(pid, t).w;   // the grade's optional parts fade out onto the lock
  const open = pid === 'p01' ? glide(prog(t, 0, 1.2)) : 1;
  return { exposure: EXPOSURE * mix(0.15, 1, open), bloomStrength: 0.12 * g + (pid === 'p10' ? 0.12 : 0), bloomThreshold: 0.9,
    vignette: 0.26 * g, grain: 0.03 * g, aberration: 0.001 * g, saturation: 1, split: 0, lift: 0 };
}
function lens(frame: number) {
  const cam = cameraAt(W.pid, frame / FPS);
  const focus = Math.hypot(cam.eye[0] - cam.aim[0], cam.eye[1] - cam.aim[1], cam.eye[2] - cam.aim[2]);
  return { aperture: 0.02 * (1 - cam.w), focus };
}

// panels' stills: each Part's UI first frame, loaded once
let stillsP: Promise<Record<string, THREE.Texture>> | undefined;
function useStills(): Record<string, THREE.Texture> | undefined {
  const [v, setV] = useState<Record<string, THREE.Texture>>();
  const h = useRef<DelayHandle | null>(null);
  useLayoutEffect(() => {
    if (v) { if (h.current) { continueRender(h.current); h.current = null; } return; }
    const held = delayRender('vault stills');
    h.current = held;
    stillsP ??= (async () => {
      const l = new THREE.TextureLoader();
      const out: Record<string, THREE.Texture> = {};
      for (const pid of PARTS.slice(0, 9)) out[pid] = prepareStill(await l.loadAsync(assetUrl(`assets/ui0/${pid}.png`)));
      return out;
    })();
    stillsP.then(setV, (e) => failRender(held, new KinemaComposeError('ASSET_NOT_FOUND', String(e), { hint: 'render assets/ui0 first' })));
  }, [v]);
  return v;
}

export function Vault({ part }: { part: string }) {
  const hdr = useHdr('assets/hdri/studio_small_09_2k.hdr');
  const stills = useStills();
  if (!hdr || !stills) return null;
  W.pid = part;
  return (
    <CineCanvas samples={8} shutter={180} background="#050505"
      setup={(scene) => { W.world = buildWorld(scene, hdr, stills); }}
      update={update} lens={lens} post={post} />
  );
}

export { clamp01 };
