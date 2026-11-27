/**
 * Render passes (AOVs, Workstream B1): extra images of the same frame that compositing reads.
 * `kc render --aovs depth,normal,id,albedo` writes them next to the frames as `aov-<name>/frame-N.png`.
 *
 * - depth: distance along the view axis, log-scaled between the camera's near and far planes and
 *   packed base 256 into 24 bits of RGB: d = (R * 65536 + G * 256 + B) / 16777215, distance =
 *   near * (far/near)^d (see `decodeDepth`; `kin pass defocus` reads it the same way).
 *   Empty sky is white (d = 1, the far plane).
 * - normal: view-space normals, n * 0.5 + 0.5.
 * - id: a flat colour per object (from `userData.kinemaId`, else the object's name, else its
 *   uuid), the same colour every frame, for mattes.
 * - albedo: each material's base colour and colour map, unlit, sRGB.
 *
 * Passes are drawn once per frame at the shutter centre with no jitter, lens or motion blur, so
 * they line up with the beauty frame's geometry, not with its blur.
 */
import * as THREE from 'three';

export const AOV_NAMES = ['depth', 'normal', 'id', 'albedo'] as const;
export type AovName = (typeof AOV_NAMES)[number];

export function isAovName(s: string): s is AovName {
  return (AOV_NAMES as readonly string[]).includes(s);
}

const DEPTH_VS = /* glsl */ `
#include <common>
varying float vViewZ;
void main() {
  #include <begin_vertex>
  #include <project_vertex>
  vViewZ = -mvPosition.z;
}
`;

const DEPTH_FS = /* glsl */ `
uniform float near;
uniform float far;
varying float vViewZ;
void main() {
  float d = clamp(log(max(vViewZ, near) / near) / log(far / near), 0.0, 1.0);
  // 24-bit fixed point split over three bytes.
  float v = d * 16777215.0;
  float r = floor(v / 65536.0);
  float g = floor((v - r * 65536.0) / 256.0);
  float b = v - r * 65536.0 - g * 256.0;
  gl_FragColor = vec4(r / 255.0, g / 255.0, b / 255.0, 1.0);
}
`;

/** Decode a depth AOV pixel back to a distance in world units. */
export function decodeDepth(r: number, g: number, b: number, near: number, far: number): number {
  const d = (r * 65536 + g * 256 + b) / 16777215;
  return near * Math.pow(far / near, d);
}

/** A stable colour for an object id string (FNV-1a hash to RGB, never black). */
export function idColor(key: string): [number, number, number] {
  let h = 0x811c9dc5;
  for (let i = 0; i < key.length; i++) {
    h ^= key.charCodeAt(i);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  const r = (h & 0xff) / 255;
  const g = ((h >>> 8) & 0xff) / 255;
  const b = ((h >>> 16) & 0xff) / 255;
  return [0.15 + 0.85 * r, 0.15 + 0.85 * g, 0.15 + 0.85 * b];
}

function idKey(o: THREE.Object3D): string {
  const k = o.userData?.kinemaId;
  if (typeof k === 'string' && k !== '') return k;
  return o.name !== '' ? o.name : o.uuid;
}

/**
 * Draw one pass of `scene` from `camera` into `target`. Materials are swapped per mesh and
 * restored afterwards; non-mesh objects (points, lines, sprites) are hidden for the pass.
 */
export function renderAov(renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.Camera, name: AovName, target: THREE.WebGLRenderTarget): void {
  const swapped: Array<[THREE.Mesh, THREE.Material | THREE.Material[]]> = [];
  const hidden: THREE.Object3D[] = [];
  const made: THREE.Material[] = [];
  const persp = camera as THREE.PerspectiveCamera;
  const depthMat =
    name === 'depth'
      ? new THREE.ShaderMaterial({ vertexShader: DEPTH_VS, fragmentShader: DEPTH_FS, uniforms: { near: { value: persp.near ?? 0.1 }, far: { value: persp.far ?? 1000 } } })
      : null;
  const normalMat = name === 'normal' ? new THREE.MeshNormalMaterial() : null;
  if (depthMat) made.push(depthMat);
  if (normalMat) made.push(normalMat);
  scene.traverse((o) => {
    if (!o.visible) return;
    if ((o as THREE.Mesh).isMesh) {
      const mesh = o as THREE.Mesh;
      swapped.push([mesh, mesh.material]);
      if (depthMat) mesh.material = depthMat;
      else if (normalMat) mesh.material = normalMat;
      else if (name === 'id') {
        const m = new THREE.MeshBasicMaterial({ color: new THREE.Color(...idColor(idKey(mesh))) });
        made.push(m);
        mesh.material = m;
      } else {
        const src = (Array.isArray(mesh.material) ? mesh.material[0] : mesh.material) as THREE.MeshStandardMaterial | undefined;
        const m = new THREE.MeshBasicMaterial({ color: src?.color?.clone() ?? new THREE.Color(1, 1, 1), map: src?.map ?? null, side: src?.side ?? THREE.FrontSide });
        made.push(m);
        mesh.material = m;
      }
    } else if ((o as THREE.Points).isPoints || (o as THREE.Line).isLine || (o as THREE.Sprite).isSprite) {
      hidden.push(o);
    }
  });
  for (const o of hidden) o.visible = false;
  const savedBg = scene.background;
  const savedFog = scene.fog;
  const savedEnv = scene.environment;
  scene.background = null;
  scene.fog = null;
  const savedClear = renderer.getClearColor(new THREE.Color());
  const savedAlpha = renderer.getClearAlpha();
  const savedTone = renderer.toneMapping;
  renderer.toneMapping = THREE.NoToneMapping;
  renderer.setClearColor(name === 'depth' ? 0xffffff : 0x000000, 1);
  renderer.setRenderTarget(target);
  renderer.clear(true, true, true);
  renderer.render(scene, camera);
  renderer.setRenderTarget(null);
  renderer.setClearColor(savedClear, savedAlpha);
  renderer.toneMapping = savedTone;
  scene.background = savedBg;
  scene.fog = savedFog;
  scene.environment = savedEnv;
  for (const [mesh, mat] of swapped) mesh.material = mat;
  for (const o of hidden) o.visible = true;
  for (const m of made) m.dispose();
}

/** A byte render target for passes (sRGB-encoded for albedo, raw bytes for the rest). */
export function aovTarget(width: number, height: number, name: AovName): THREE.WebGLRenderTarget {
  const t = new THREE.WebGLRenderTarget(width, height, { type: THREE.UnsignedByteType, format: THREE.RGBAFormat, depthBuffer: true, generateMipmaps: false });
  t.texture.colorSpace = name === 'albedo' ? THREE.SRGBColorSpace : THREE.NoColorSpace;
  return t;
}

/** Read a byte target back as a PNG data URL (rows flipped to image order). */
export function targetToPng(renderer: THREE.WebGLRenderer, target: THREE.WebGLRenderTarget): string {
  const { width, height } = target;
  const px = new Uint8Array(width * height * 4);
  renderer.readRenderTargetPixels(target, 0, 0, width, height, px);
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext('2d')!;
  const img = ctx.createImageData(width, height);
  for (let y = 0; y < height; y++) {
    const src = (height - 1 - y) * width * 4;
    img.data.set(px.subarray(src, src + width * 4), y * width * 4);
  }
  for (let i = 3; i < img.data.length; i += 4) img.data[i] = 255;
  ctx.putImageData(img, 0, 0);
  return canvas.toDataURL('image/png');
}

/**
 * A subject mask for light wrap: white where an object marked `userData.kinemaSubject = true` (or
 * any of its ancestors) is visible, black elsewhere (including where other objects hide it).
 * Returns false (and draws nothing) when the scene has no subject.
 */
export function renderSubjectMask(renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.Camera, target: THREE.WebGLRenderTarget): boolean {
  const white = new THREE.MeshBasicMaterial({ color: 0xffffff });
  const black = new THREE.MeshBasicMaterial({ color: 0x000000 });
  const swapped: Array<[THREE.Mesh, THREE.Material | THREE.Material[]]> = [];
  const hidden: THREE.Object3D[] = [];
  let any = false;
  const isSubject = (o: THREE.Object3D | null): boolean => {
    for (let x = o; x !== null; x = x.parent) if (x.userData?.kinemaSubject === true) return true;
    return false;
  };
  scene.traverse((o) => {
    if (!o.visible) return;
    if ((o as THREE.Mesh).isMesh) {
      const mesh = o as THREE.Mesh;
      swapped.push([mesh, mesh.material]);
      const subj = isSubject(mesh);
      any ||= subj;
      mesh.material = subj ? white : black;
    } else if ((o as THREE.Points).isPoints || (o as THREE.Line).isLine || (o as THREE.Sprite).isSprite) hidden.push(o);
  });
  if (any) {
    for (const o of hidden) o.visible = false;
    const savedBg = scene.background;
    const savedFog = scene.fog;
    scene.background = null;
    scene.fog = null;
    const savedClear = renderer.getClearColor(new THREE.Color());
    const savedAlpha = renderer.getClearAlpha();
    renderer.setClearColor(0x000000, 1);
    renderer.setRenderTarget(target);
    renderer.clear(true, true, true);
    renderer.render(scene, camera);
    renderer.setRenderTarget(null);
    renderer.setClearColor(savedClear, savedAlpha);
    scene.background = savedBg;
    scene.fog = savedFog;
    for (const o of hidden) o.visible = true;
  }
  for (const [mesh, mat] of swapped) mesh.material = mat;
  white.dispose();
  black.dispose();
  return any;
}
