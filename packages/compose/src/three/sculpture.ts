/**
 * Sculpture materials and relief light (UPGRADE-PLAN L2.2 and L2.3, tune-up A7).
 *
 * `applySculpture` turns a scanned statue into sandstone, granite, bronze with green patina, or
 * worn gold. Two masks drive every look, the way real objects age:
 * - **cavity** (ambient occlusion, 1 open, 0 deep in a recess): dirt, patina and grime collect there;
 * - **curvature** (0 concave, 0.5 flat, 1 convex): hands and weather polish the high points.
 * They come from `kin asset scan-prep` (`<name>-<tier>-cavity.png` and `-curvature.png`, baked on
 * the tier's own UVs, curvature normalised to 0-1), which is what dense museum scans need. Without
 * maps the vertex masks of `bakeSurfaceMasks` are used (ambient occlusion and convex edges).
 *
 * Metals (bronze, gold) reflect their surroundings: give the scene an environment (even a dim one),
 * or they read as dark orange whatever their colour.
 *
 * `rakingLight` lights relief: carving shows only under a low key, 15-30 deg above the surface, with
 * a warm rim from behind and very little fill, so recesses fall into shadow.
 */
import * as THREE from 'three';
import { bakeSurfaceMasks } from './surface.ts';
import { kelvinToRgb } from './finish.ts';

export type SculptureLook = 'bronze' | 'gold' | 'sandstone' | 'granite';

/** One look: a base, a crevice layer and a high-point layer, each with colour, metal and roughness. */
export interface SculpturePreset {
  base: THREE.ColorRepresentation;
  baseMetal: number;
  baseRough: number;
  /** Recess layer: patina, dirt or grime. */
  crevice: THREE.ColorRepresentation;
  creviceMetal: number;
  creviceRough: number;
  creviceAmount: number;
  /** High-point layer: polish from hands and weather. */
  high: THREE.ColorRepresentation;
  highMetal: number;
  highRough: number;
  highAmount: number;
  /** What shows where the top layer is worn through on the highest points (gilding over bronze). */
  under?: THREE.ColorRepresentation;
  underAmount?: number;
  /** Large-scale tone variation 0-1, and fine flecks 0-1 (stone grain, granite crystals). */
  tone: number;
  speckle: number;
}

export const SCULPTURE_PRESETS: Record<SculptureLook, SculpturePreset> = {
  // Cast bronze: dark brown metal, verdigris in the recesses, bright brassy high points.
  bronze: { base: 0x6b4a2b, baseMetal: 1, baseRough: 0.38, crevice: 0x3f7a63, creviceMetal: 0, creviceRough: 0.85, creviceAmount: 0.9, high: 0xc8a062, highMetal: 1, highRough: 0.16, highAmount: 0.8, tone: 0.25, speckle: 0 },
  // Gilding: polished gold, dark grime in recesses, worn through to bronze on the highest points.
  gold: { base: 0xd4a547, baseMetal: 1, baseRough: 0.26, crevice: 0x2a1f14, creviceMetal: 0.2, creviceRough: 0.8, creviceAmount: 0.85, high: 0xffe2a0, highMetal: 1, highRough: 0.08, highAmount: 0.6, under: 0x7a4f2c, underAmount: 0.55, tone: 0.15, speckle: 0 },
  // Weathered sandstone: warm, rough, darker in recesses, bleached on exposed high points.
  sandstone: { base: 0xb08a66, baseMetal: 0, baseRough: 0.92, crevice: 0x4a3626, creviceMetal: 0, creviceRough: 0.95, creviceAmount: 0.7, high: 0xd9c3a3, highMetal: 0, highRough: 0.86, highAmount: 0.5, tone: 0.35, speckle: 0.15 },
  // Polished granite: grey with crystal flecks, glossier where worn smooth.
  granite: { base: 0x6d6a66, baseMetal: 0, baseRough: 0.55, crevice: 0x2b2927, creviceMetal: 0, creviceRough: 0.8, creviceAmount: 0.6, high: 0x9a958e, highMetal: 0, highRough: 0.3, highAmount: 0.5, tone: 0.12, speckle: 0.5 },
};

export interface SculptureOptions {
  look?: SculptureLook;
  /** Override any preset field. */
  preset?: Partial<SculpturePreset>;
  /** Baked masks on the mesh's UVs (from scan-prep). Without them, vertex masks are baked. */
  cavityMap?: THREE.Texture;
  curvatureMap?: THREE.Texture;
  /** The masks were decoded upright (Kinema's useTexture or three's TextureLoader), so V is flipped
   * to the glTF convention the scan's UVs use. Default true; false for textures loaded like glTF's. */
  flipMasks?: boolean;
  /** How much of the scan's own colour detail survives as light and dark (0 = none). Default 0.25. */
  keepScanDetail?: number;
  /** Noise feature size as a fraction of the model's size (patina blotches, stone tone). Default 0.03. */
  noiseScale?: number;
  seed?: number;
}

/** CPU twin of the mask logic, for tests and for agents reasoning about a pixel. */
export function sculptureMasks(cavity: number, curvature: number, noise = 0.5): { crevice: number; high: number } {
  const ss = (a: number, b: number, x: number) => {
    const t = Math.min(1, Math.max(0, (x - a) / (b - a)));
    return t * t * (3 - 2 * t);
  };
  const clamp = (x: number) => Math.min(1, Math.max(0, x));
  const crevice = clamp((ss(0.08, 0.45, 1 - cavity) * 0.7 + ss(0.5, 0.15, curvature) * 0.5) * (0.6 + 0.8 * noise));
  const high = clamp(ss(0.6, 0.9, curvature) * ss(0.7, 0.95, cavity) * (0.7 + 0.6 * noise));
  return { crevice, high };
}

const NOISE_GLSL = /* glsl */ `
float kHash(vec3 p) { p = fract(p * 0.3183099 + 0.1); p *= 17.0; return fract(p.x * p.y * p.z * (p.x + p.y + p.z)); }
float kNoise(vec3 x) {
  vec3 i = floor(x); vec3 f = fract(x); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(kHash(i), kHash(i + vec3(1,0,0)), f.x), mix(kHash(i + vec3(0,1,0)), kHash(i + vec3(1,1,0)), f.x), f.y),
             mix(mix(kHash(i + vec3(0,0,1)), kHash(i + vec3(1,0,1)), f.x), mix(kHash(i + vec3(0,1,1)), kHash(i + vec3(1,1,1)), f.x), f.y), f.z);
}
float kFbm(vec3 p) { return 0.5 * kNoise(p) + 0.25 * kNoise(p * 2.03 + 7.1) + 0.125 * kNoise(p * 4.07 + 3.3) + 0.0625 * kNoise(p * 8.11 + 1.7); }
`;

/**
 * Wrap the standard materials under `root` with a sculpture look. Materials are cloned, so shared
 * materials elsewhere are untouched. Returns the preset used.
 */
export function applySculpture(root: THREE.Object3D, opts: SculptureOptions = {}): SculpturePreset {
  const p: SculpturePreset = { ...SCULPTURE_PRESETS[opts.look ?? 'bronze'], ...opts.preset };
  const maps = !!(opts.cavityMap && opts.curvatureMap);
  if (!maps) {
    let needsBake = false;
    root.traverse((m) => {
      if ((m as THREE.Mesh).isMesh && !(m as THREE.Mesh).geometry.attributes.kEdge) needsBake = true;
    });
    if (needsBake) bakeSurfaceMasks(root);
  }
  const col = (c: THREE.ColorRepresentation | undefined) => new THREE.Color(c ?? 0x000000);
  // The geometry's own size (before any parent scale), so noise sizes mean the same on every scan.
  let size = 0;
  root.traverse((m) => {
    const g = (m as THREE.Mesh).geometry;
    if ((m as THREE.Mesh).isMesh && g) {
      g.computeBoundingBox();
      size = Math.max(size, g.boundingBox!.getSize(new THREE.Vector3()).length());
    }
  });
  const uniforms = {
    sBase: { value: col(p.base) }, sBaseMR: { value: new THREE.Vector2(p.baseMetal, p.baseRough) },
    sCrev: { value: col(p.crevice) }, sCrevMR: { value: new THREE.Vector2(p.creviceMetal, p.creviceRough) }, sCrevAmt: { value: p.creviceAmount },
    sHigh: { value: col(p.high) }, sHighMR: { value: new THREE.Vector2(p.highMetal, p.highRough) }, sHighAmt: { value: p.highAmount },
    sUnder: { value: col(p.under) }, sUnderAmt: { value: p.under === undefined ? 0 : p.underAmount ?? 0.5 },
    sTone: { value: p.tone }, sSpeckle: { value: p.speckle },
    sKeep: { value: opts.keepScanDetail ?? 0.25 }, sNoise: { value: (opts.noiseScale ?? 0.03) * (size || 1) }, sSeed: { value: opts.seed ?? 1 },
    sCavMap: { value: opts.cavityMap ?? null }, sCurvMap: { value: opts.curvatureMap ?? null }, sFlipV: { value: opts.flipMasks === false ? 0 : 1 },
  };
  root.traverse((m) => {
    const mesh = m as THREE.Mesh;
    if (!mesh.isMesh) return;
    if (!maps && !mesh.geometry.attributes.kEdge) return;
    const wrap = (mat: THREE.Material): THREE.Material => {
      if (!(mat as THREE.MeshStandardMaterial).isMeshStandardMaterial) return mat;
      const c = (mat as THREE.MeshStandardMaterial).clone();
      c.onBeforeCompile = (shader) => {
        Object.assign(shader.uniforms, uniforms);
        const head = maps ? '#define S_MAPS\n' : '';
        shader.vertexShader = shader.vertexShader
          .replace('#include <common>', `#include <common>\n${head}#ifndef S_MAPS\nattribute float kEdge;\nattribute float kAO;\n#endif\nvarying float vSEdge;\nvarying float vSAO;\nvarying vec3 vSPos;\nvarying vec2 vSUv;`)
          .replace('#include <begin_vertex>', `#include <begin_vertex>\nvSPos = position;\nvSUv = uv;\n#ifndef S_MAPS\nvSEdge = kEdge;\nvSAO = kAO;\n#else\nvSEdge = 0.0;\nvSAO = 1.0;\n#endif`);
        shader.fragmentShader = shader.fragmentShader
          .replace(
            '#include <common>',
            `#include <common>\n${head}uniform vec3 sBase; uniform vec2 sBaseMR; uniform vec3 sCrev; uniform vec2 sCrevMR; uniform float sCrevAmt; uniform vec3 sHigh; uniform vec2 sHighMR; uniform float sHighAmt; uniform vec3 sUnder; uniform float sUnderAmt; uniform float sTone; uniform float sSpeckle; uniform float sKeep; uniform float sNoise; uniform float sSeed;\nuniform sampler2D sCavMap; uniform sampler2D sCurvMap; uniform float sFlipV;\nvarying float vSEdge; varying float vSAO; varying vec3 vSPos; varying vec2 vSUv;\n${NOISE_GLSL}`,
          )
          .replace(
            '#include <color_fragment>',
            `#include <color_fragment>
  #ifdef S_MAPS
  vec2 sUv = vec2(vSUv.x, mix(vSUv.y, 1.0 - vSUv.y, sFlipV));
  float sCav = texture2D(sCavMap, sUv).r;
  float sCurv = texture2D(sCurvMap, sUv).r;
  #else
  float sCav = vSAO;
  float sCurv = 0.5 + 0.5 * vSEdge;
  #endif
  vec3 sp = vSPos / sNoise + sSeed * 13.1;
  float sn = kFbm(sp);
  float sCrevM = clamp((smoothstep(0.08, 0.45, 1.0 - sCav) * 0.7 + smoothstep(0.5, 0.15, sCurv) * 0.5) * (0.6 + 0.8 * sn), 0.0, 1.0) * sCrevAmt;
  float sHighM = clamp(smoothstep(0.6, 0.9, sCurv) * smoothstep(0.7, 0.95, sCav) * (0.7 + 0.6 * sn), 0.0, 1.0) * sHighAmt;
  // The scan's own colour survives only as light and dark detail around mid grey.
  float sLum = dot(diffuseColor.rgb, vec3(0.2126, 0.7152, 0.0722));
  vec3 sCol = sBase * mix(1.0, clamp(sLum / 0.45, 0.4, 1.6), sKeep);
  sCol *= 1.0 + (kFbm(sp * 0.3) - 0.5) * 2.0 * sTone;
  float sFleck = kNoise(sp * 9.7 + 3.1);
  sCol *= 1.0 + (smoothstep(0.68, 0.78, sFleck) * 0.6 - smoothstep(0.32, 0.22, sFleck) * 0.5) * sSpeckle;
  sCol = mix(sCol, sCrev, sCrevM);
  sCol = mix(sCol, sHigh, sHighM);
  float sWorn = sHighM * smoothstep(0.45, 0.75, sn) * sUnderAmt;
  sCol = mix(sCol, sUnder, sWorn);
  diffuseColor.rgb = sCol;
  vec2 sMR = mix(mix(sBaseMR, sCrevMR, sCrevM), sHighMR, sHighM);`,
          )
          .replace('#include <roughnessmap_fragment>', '#include <roughnessmap_fragment>\n  roughnessFactor = clamp(sMR.y + (sn - 0.5) * 0.15, 0.04, 1.0);')
          .replace('#include <metalnessmap_fragment>', '#include <metalnessmap_fragment>\n  metalnessFactor = sMR.x;');
      };
      c.customProgramCacheKey = () => `kinema-sculpture-${maps ? 'maps' : 'verts'}`;
      return c;
    };
    mesh.material = Array.isArray(mesh.material) ? mesh.material.map(wrap) : wrap(mesh.material);
  });
  return p;
}

export interface RakingLightOptions {
  /** Key elevation above the surface plane, degrees. Relief reads at 15-30. Default 22. */
  elevation?: number;
  /** Key azimuth around the subject, degrees (0 = from the camera side, 90 = from the right). Default 70. */
  azimuth?: number;
  /** Key colour temperature and intensity. Defaults 3600 K, 3.2. */
  keyKelvin?: number;
  keyIntensity?: number;
  /** Warm rim from behind: temperature and intensity. Defaults 2600 K, 2.0. Intensity 0 = off. */
  rimKelvin?: number;
  rimIntensity?: number;
  /** Cool fill from the opposite side, kept low so recesses stay dark. Default 0.12. */
  fill?: number;
  /** The subject's size, for shadow framing. Default 2. */
  size?: number;
}

export interface RakingLight {
  key: THREE.DirectionalLight;
  rim: THREE.DirectionalLight;
  fill: THREE.HemisphereLight;
  dispose(): void;
}

/** Direction from the subject to a light at `elevation` above the horizontal and `azimuth` around it. */
export function rakingDirection(elevationDeg: number, azimuthDeg: number): THREE.Vector3 {
  const e = THREE.MathUtils.degToRad(elevationDeg);
  const a = THREE.MathUtils.degToRad(azimuthDeg);
  return new THREE.Vector3(Math.sin(a) * Math.cos(e), Math.sin(e), Math.cos(a) * Math.cos(e));
}

/**
 * A relief rig around `target` (a world position, the subject's centre): a low shadowed key that
 * rakes across the carving, a warm rim from behind and a faint cool fill.
 */
export function rakingLight(scene: THREE.Scene, target: THREE.Vector3, opts: RakingLightOptions = {}): RakingLight {
  const size = opts.size ?? 2;
  const kc = kelvinToRgb(opts.keyKelvin ?? 3600);
  const key = new THREE.DirectionalLight(new THREE.Color(kc[0], kc[1], kc[2]), opts.keyIntensity ?? 3.2);
  key.position.copy(target).addScaledVector(rakingDirection(opts.elevation ?? 22, opts.azimuth ?? 70), size * 4);
  key.target.position.copy(target);
  key.castShadow = true;
  key.shadow.mapSize.set(2048, 2048);
  const cam = key.shadow.camera as THREE.OrthographicCamera;
  cam.left = cam.bottom = -size;
  cam.right = cam.top = size;
  cam.near = size * 0.5;
  cam.far = size * 8;
  key.shadow.bias = -0.0004;
  key.shadow.normalBias = size * 0.004;
  const rc = kelvinToRgb(opts.rimKelvin ?? 2600);
  const rim = new THREE.DirectionalLight(new THREE.Color(rc[0], rc[1], rc[2]), opts.rimIntensity ?? 2.0);
  rim.position.copy(target).addScaledVector(rakingDirection(35, (opts.azimuth ?? 70) + 160), size * 4);
  rim.target.position.copy(target);
  const fill = new THREE.HemisphereLight(0x8fa3c8, 0x1a120a, opts.fill ?? 0.12);
  scene.add(key, key.target, rim, rim.target, fill);
  return {
    key,
    rim,
    fill,
    dispose() {
      scene.remove(key, key.target, rim, rim.target, fill);
      key.dispose();
      rim.dispose();
      fill.dispose();
    },
  };
}
