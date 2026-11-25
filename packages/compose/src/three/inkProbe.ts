/**
 * How much of each 3D letter's ink a frame actually shows. Two small renders, both with the frame's
 * own camera: (1) the type alone, every glyph in its own flat ID colour, counts the pixels each
 * glyph would cover; (2) the whole scene with everything else in black (depth-writing) counts the
 * pixels each glyph still owns once the set is in front of it or around it. visible / expected per
 * glyph is what the TYPE-INK-HIDDEN check reads: the v7 film rested "light" on a plinth with its
 * baseline 1 cm under the top, so the plinth hid the g's descender and the word read "liaht" while
 * every other letter showed in full.
 *
 * Runs only in bakes (never in the live preview), on motion-sample frames, at 480 px wide.
 */

import * as THREE from 'three';

export interface InkGlyph {
  char: string;
  /** Index in the string (spaces count), as in the layout. */
  index: number;
  /** Pixels at probe resolution the glyph covers with nothing in front of it. */
  expected: number;
  /** Pixels it still shows in the full scene. */
  visible: number;
}

export interface InkWord {
  /** Stable within a bake: the string plus its order of appearance in the scene graph. */
  id: string;
  text: string;
  glyphs: InkGlyph[];
}

const PROBE_WIDTH = 480;

interface Probe {
  rt: THREE.WebGLRenderTarget;
  black: THREE.MeshBasicMaterial;
  ids: THREE.MeshBasicMaterial[];
  pixels: Uint8Array;
}

const probes = new WeakMap<THREE.WebGLRenderer, Probe>();

function probeFor(renderer: THREE.WebGLRenderer, aspect: number): Probe {
  const w = PROBE_WIDTH;
  const h = Math.max(1, Math.round(PROBE_WIDTH / aspect));
  let p = probes.get(renderer);
  if (p === undefined || p.rt.width !== w || p.rt.height !== h) {
    p?.rt.dispose();
    p = {
      rt: new THREE.WebGLRenderTarget(w, h, { depthBuffer: true, minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter }),
      black: new THREE.MeshBasicMaterial({ color: 0x000000 }),
      ids: p?.ids ?? [],
      pixels: new Uint8Array(w * h * 4),
    };
    probes.set(renderer, p);
  }
  return p;
}

/** ID n (1-based) as a colour with 8 bits in red and green each. */
function idMaterial(p: Probe, n: number): THREE.MeshBasicMaterial {
  while (p.ids.length < n) {
    const k = p.ids.length + 1;
    const m = new THREE.MeshBasicMaterial({ toneMapped: false });
    m.color.setRGB((k & 0xff) / 255, ((k >> 8) & 0xff) / 255, 1, THREE.LinearSRGBColorSpace);
    p.ids.push(m);
  }
  return p.ids[n - 1]!;
}

function count(renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.Camera, p: Probe, n: number): number[] {
  const prevTarget = renderer.getRenderTarget();
  const prevColor = renderer.getClearColor(new THREE.Color());
  const prevAlpha = renderer.getClearAlpha();
  const prevBackground = scene.background;
  const prevFog = scene.fog;
  const prevTone = renderer.toneMapping;
  scene.background = null;
  scene.fog = null;
  renderer.toneMapping = THREE.NoToneMapping;
  renderer.setRenderTarget(p.rt);
  renderer.setClearColor(0x000000, 1);
  renderer.clear(true, true, true);
  renderer.render(scene, camera);
  renderer.readRenderTargetPixels(p.rt, 0, 0, p.rt.width, p.rt.height, p.pixels);
  renderer.setRenderTarget(prevTarget);
  renderer.setClearColor(prevColor, prevAlpha);
  renderer.toneMapping = prevTone;
  scene.background = prevBackground;
  scene.fog = prevFog;
  const counts = new Array<number>(n + 1).fill(0);
  const px = p.pixels;
  for (let i = 0; i < px.length; i += 4) {
    if (px[i + 2]! < 128) continue; // blue marks an ID pixel; black is everything else
    const id = px[i]! + (px[i + 1]! << 8);
    if (id > 0 && id <= n) counts[id]! += 1;
  }
  return counts;
}

/**
 * Probe every visible ExtrudedText (a Group whose userData carries `text` and `glyphs`) in the scene.
 * Restores every material and visibility flag it touches before returning.
 */
export function probeInk(renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.PerspectiveCamera): InkWord[] {
  const words: Array<{ id: string; text: string; meshes: THREE.Mesh[] }> = [];
  const seen = new Map<string, number>();
  scene.traverseVisible((o) => {
    const u = o.userData as { text?: unknown; glyphs?: unknown };
    if (typeof u.text === 'string' && Array.isArray(u.glyphs) && u.glyphs.length > 0) {
      const k = (seen.get(u.text) ?? 0) + 1;
      seen.set(u.text, k);
      const meshes = (u.glyphs as THREE.Mesh[]).filter((m) => m.visible);
      if (meshes.length > 0) words.push({ id: `${u.text}#${k}`, text: u.text, meshes });
    }
  });
  if (words.length === 0) return [];

  const p = probeFor(renderer, camera.aspect || 16 / 9);
  const glyphMeshes: THREE.Mesh[] = [];
  for (const w of words) glyphMeshes.push(...w.meshes);
  const idOf = new Map<THREE.Mesh, number>();
  glyphMeshes.forEach((m, i) => idOf.set(m, i + 1));
  const n = glyphMeshes.length;

  // Remember what we change.
  const saved = new Map<THREE.Object3D, { material?: THREE.Material | THREE.Material[]; visible: boolean }>();
  const others: THREE.Object3D[] = [];
  scene.traverse((o) => {
    saved.set(o, { material: (o as THREE.Mesh).material, visible: o.visible });
    if ((o as THREE.Mesh).isMesh || (o as THREE.Points).isPoints || (o as THREE.Line).isLine || (o as THREE.Sprite).isSprite) {
      if (!idOf.has(o as THREE.Mesh)) others.push(o);
    }
  });
  try {
    for (const m of glyphMeshes) m.material = idMaterial(p, idOf.get(m)!);
    // (1) the type alone.
    for (const o of others) o.visible = false;
    const expected = count(renderer, scene, camera, p, n);
    // (2) the whole set, everything else black and depth-writing.
    for (const o of others) {
      // Points, lines and sprites (stars, streaks) keep their own colours and could read as IDs;
      // they occlude next to nothing, so they stay hidden.
      if (!(o as THREE.Mesh).isMesh) continue;
      o.visible = saved.get(o)!.visible;
      (o as THREE.Mesh).material = p.black;
    }
    const visible = count(renderer, scene, camera, p, n);
    return words.map((w) => ({
      id: w.id,
      text: w.text,
      glyphs: w.meshes.map((m) => {
        const id = idOf.get(m)!;
        const u = m.userData as { char?: string; index?: number };
        return { char: u.char ?? '', index: u.index ?? 0, expected: expected[id]!, visible: Math.min(visible[id]!, expected[id]!) };
      }),
    }));
  } finally {
    for (const [o, s] of saved) {
      o.visible = s.visible;
      if (s.material !== undefined) (o as THREE.Mesh).material = s.material;
    }
  }
}
