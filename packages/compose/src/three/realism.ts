/**
 * Raster realism & tier-matching utilities (UPGRADE-PLAN Step 11: P6, P8, S5, S8, S10, N1).
 *
 * Clean-room implementations with zero extra dependencies:
 * - transmissionGlass (P6): physical glass/crystal with IOR, thickness, attenuation & dispersion
 * - reflectiveFloor (P6 + S10): planar mirror reflection with roughness blur & distance fade
 * - causticsTexture / causticsLight (P6): animated projected interference caustics
 * - applySpecularAA (S5): geometric specular anti-aliasing (Tokuyoshi & Kaplanyan 2016)
 * - contactShadowPlane (P8): radial soft contact AO shadow beneath hero objects
 * - countFireflies (S8): isolated bright-pixel spike counter for path-traced frames
 * - applyLookSuggestion (N1): apply `kin look-match --suggest` post JSON onto FinishSettings
 */
import * as THREE from 'three';
import type { FinishSettings } from './finish.ts';

export interface TransmissionGlassOptions {
  color?: THREE.ColorRepresentation;
  /** Index of refraction (glass ~1.5, water 1.33, crystal 1.7, diamond 2.4). Default 1.5. */
  ior?: number;
  /** Volume thickness in metres for refraction & absorption. Default 0.35. */
  thickness?: number;
  /** Surface roughness 0..1. Default 0.04. */
  roughness?: number;
  /** Transmission 0..1. Default 0.96. */
  transmission?: number;
  /** Absorption tint colour. Default white. */
  attenuationColor?: THREE.ColorRepresentation;
  /** Distance (m) at which light attenuates to attenuationColor. Default 1.2. */
  attenuationDistance?: number;
  /** Spectral dispersion (three.js MeshPhysicalMaterial.dispersion, ~0.04 for crown glass). Default 0.04. */
  dispersion?: number;
  /** Clearcoat 0..1. Default 0.25. */
  clearcoat?: number;
}

/** Physical transmission glass material for raster & path-traced studio looks (P6). */
export function transmissionGlass(opts: TransmissionGlassOptions = {}): THREE.MeshPhysicalMaterial {
  const mat = new THREE.MeshPhysicalMaterial({
    color: opts.color ?? 0xffffff,
    ior: opts.ior ?? 1.5,
    thickness: opts.thickness ?? 0.35,
    roughness: opts.roughness ?? 0.04,
    metalness: 0,
    transmission: opts.transmission ?? 0.96,
    attenuationColor: new THREE.Color(opts.attenuationColor ?? 0xffffff),
    attenuationDistance: opts.attenuationDistance ?? 1.2,
    clearcoat: opts.clearcoat ?? 0.25,
    clearcoatRoughness: 0.03,
    transparent: true,
  });
  if ('dispersion' in mat) {
    (mat as THREE.MeshPhysicalMaterial & { dispersion: number }).dispersion = opts.dispersion ?? 0.04;
  }
  return mat;
}

export interface SpecularAAOptions {
  /** Normal-variance scale (higher = stronger sparkle suppression). Default 0.25. */
  variance?: number;
  /** Maximum roughness boost squared. Default 0.18. */
  threshold?: number;
}

/**
 * Geometric specular anti-aliasing (S5: Kaplanyan et al. 2016 / Tokuyoshi).
 * Widens `roughnessFactor` using screen-space normal derivatives (`dFdx`/`dFdy`) so thin bright
 * edges and wet streets do not sparkle across frames in the raster tier.
 */
export function applySpecularAA<T extends THREE.MeshStandardMaterial>(
  material: T,
  opts: SpecularAAOptions = {},
): T {
  const variance = Math.max(0, opts.variance ?? 0.25);
  const threshold = Math.max(0, Math.min(1, opts.threshold ?? 0.18));
  const prev = material.onBeforeCompile;
  material.onBeforeCompile = (shader, renderer) => {
    if (prev) prev(shader, renderer);
    shader.fragmentShader = shader.fragmentShader.replace(
      '#include <roughnessmap_fragment>',
      `#include <roughnessmap_fragment>
      {
        vec3 kinDndu = dFdx(normal);
        vec3 kinDndv = dFdy(normal);
        float kinVar = ${variance.toFixed(4)} * (dot(kinDndu, kinDndu) + dot(kinDndv, kinDndv));
        float kinKernel = min(2.0 * kinVar, ${threshold.toFixed(4)});
        roughnessFactor = sqrt(clamp(roughnessFactor * roughnessFactor + kinKernel, 0.0, 1.0));
      }`,
    );
  };
  material.customProgramCacheKey = () => `kinema-specaa-${variance.toFixed(3)}-${threshold.toFixed(3)}`;
  material.userData.specularAA = { variance, threshold };
  material.needsUpdate = true;
  return material;
}

export interface ReflectiveFloorOptions {
  width?: number;
  depth?: number;
  /** Base floor colour. Default 0x16181f. */
  color?: THREE.ColorRepresentation;
  /** Mirror reflection mix 0..1. Default 0.55. */
  reflectivity?: number;
  /** Blur radius in texels (0 = sharp mirror, 2..6 = frosted floor). Default 2.5. */
  blur?: number;
  /** Render target resolution. Default 512. */
  resolution?: number;
  /** Fade reflection with distance from the floor centre (m). Default 18. */
  fadeDistance?: number;
}

export interface ReflectiveFloor {
  mesh: THREE.Mesh;
  target: THREE.WebGLRenderTarget;
  /** Render the mirrored scene into the floor's reflection target before the main camera pass. */
  update: (renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.PerspectiveCamera) => void;
  dispose: () => void;
}

/**
 * Blurred planar reflective floor (P6 + S10).
 * Mirrors the camera across the floor plane (Y = mesh.position.y) into an offscreen target and
 * samples it with a 9-tap blur + Fresnel + radial distance fade.
 */
export function reflectiveFloor(opts: ReflectiveFloorOptions = {}): ReflectiveFloor {
  const width = opts.width ?? 24;
  const depth = opts.depth ?? 24;
  const res = Math.max(64, opts.resolution ?? 512);
  const reflectivity = Math.max(0, Math.min(1, opts.reflectivity ?? 0.55));
  const blur = Math.max(0, opts.blur ?? 2.5);
  const fadeDist = Math.max(0.5, opts.fadeDistance ?? 18);

  const target = new THREE.WebGLRenderTarget(res, res, {
    minFilter: THREE.LinearFilter,
    magFilter: THREE.LinearFilter,
    format: THREE.RGBAFormat,
  });

  const mirrorCam = new THREE.PerspectiveCamera();
  const textureMatrix = new THREE.Matrix4();
  const baseColor = new THREE.Color(opts.color ?? 0x16181f);

  const material = new THREE.ShaderMaterial({
    uniforms: {
      tReflect: { value: target.texture },
      uMatrix: { value: textureMatrix },
      uColor: { value: baseColor },
      uReflectivity: { value: reflectivity },
      uTexel: { value: new THREE.Vector2(blur / res, blur / res) },
      uFade: { value: fadeDist },
    },
    vertexShader: `
      uniform mat4 uMatrix;
      varying vec4 vProj;
      varying vec3 vWorld;
      void main() {
        vec4 wp = modelMatrix * vec4(position, 1.0);
        vWorld = wp.xyz;
        vProj = uMatrix * wp;
        gl_Position = projectionMatrix * viewMatrix * wp;
      }
    `,
    fragmentShader: `
      uniform sampler2D tReflect;
      uniform vec3 uColor;
      uniform float uReflectivity;
      uniform vec2 uTexel;
      uniform float uFade;
      varying vec4 vProj;
      varying vec3 vWorld;
      void main() {
        vec2 uv = vProj.xy / max(vProj.w, 1e-4);
        vec3 refl = vec3(0.0);
        float wsum = 0.0;
        for (int dx = -1; dx <= 1; dx++) {
          for (int dy = -1; dy <= 1; dy++) {
            float w = (dx == 0 && dy == 0) ? 4.0 : ((dx == 0 || dy == 0) ? 2.0 : 1.0);
            vec2 suv = clamp(uv + vec2(float(dx), float(dy)) * uTexel, vec2(0.001), vec2(0.999));
            refl += texture2D(tReflect, suv).rgb * w;
            wsum += w;
          }
        }
        refl /= wsum;
        vec3 viewDir = normalize(cameraPosition - vWorld);
        float fresnel = pow(1.0 - clamp(abs(viewDir.y), 0.0, 1.0), 3.0);
        float radial = 1.0 - smoothstep(uFade * 0.4, uFade, length(vWorld.xz));
        float mixAmt = clamp(uReflectivity * (0.35 + 0.65 * fresnel) * radial, 0.0, 1.0);
        gl_FragColor = vec4(mix(uColor, refl, mixAmt), 1.0);
      }
    `,
  });

  const geo = new THREE.PlaneGeometry(width, depth);
  geo.rotateX(-Math.PI / 2);
  const mesh = new THREE.Mesh(geo, material);
  mesh.name = 'reflective-floor';

  const bias = new THREE.Matrix4().set(
    0.5, 0, 0, 0.5,
    0, 0.5, 0, 0.5,
    0, 0, 0.5, 0.5,
    0, 0, 0, 1,
  );

  function update(renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.PerspectiveCamera): void {
    const planeY = mesh.position.y;
    mirrorCam.copy(camera);
    mirrorCam.position.y = 2 * planeY - camera.position.y;
    const look = new THREE.Vector3(0, 0, -1).applyQuaternion(camera.quaternion).add(camera.position);
    look.y = 2 * planeY - look.y;
    mirrorCam.up.set(0, -1, 0);
    mirrorCam.lookAt(look);
    mirrorCam.updateMatrixWorld();
    mirrorCam.updateProjectionMatrix();

    textureMatrix.copy(bias).multiply(mirrorCam.projectionMatrix).multiply(mirrorCam.matrixWorldInverse);
    const prevTarget = renderer.getRenderTarget();
    const prevVis = mesh.visible;
    mesh.visible = false;
    renderer.setRenderTarget(target);
    renderer.clear();
    renderer.render(scene, mirrorCam);
    mesh.visible = prevVis;
    renderer.setRenderTarget(prevTarget);
  }

  function dispose(): void {
    geo.dispose();
    material.dispose();
    target.dispose();
  }

  return { mesh, target, update, dispose };
}

/**
 * Procedural caustic intensity field at (u, v) in [0, 1] and time t (P6).
 * Deterministic interference of 3 rotated wave fronts sharpened into bright filaments.
 */
export function causticSample(u: number, v: number, t: number, scale = 4): number {
  const x = u * scale * Math.PI * 2;
  const y = v * scale * Math.PI * 2;
  const w1 = Math.sin(x + Math.cos(y * 0.9 + t * 1.1) * 1.6 + t * 0.7);
  const w2 = Math.sin(x * 0.6 - y * 0.85 + Math.sin(x * 0.8 - t * 0.9) * 1.4 - t * 0.5);
  const w3 = Math.sin(-x * 0.75 - y * 0.65 + Math.cos((x + y) * 0.5 + t * 0.8) * 1.3);
  const ridge = 1 - Math.abs(w1 + w2 + w3) / 3;
  return Math.pow(Math.max(0, ridge), 4);
}

/** Generate a deterministic RGBA DataTexture of projected caustics at time t (P6). */
export function causticsTexture(t: number, size = 128, scale = 3.5, tint: THREE.ColorRepresentation = 0xc8f0ff): THREE.DataTexture {
  const c = new THREE.Color(tint);
  const data = new Uint8Array(size * size * 4);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const k = causticSample(x / size, y / size, t, scale);
      const i = (y * size + x) * 4;
      data[i] = Math.min(255, Math.round(c.r * k * 255));
      data[i + 1] = Math.min(255, Math.round(c.g * k * 255));
      data[i + 2] = Math.min(255, Math.round(c.b * k * 255));
      data[i + 3] = 255;
    }
  }
  const tex = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.needsUpdate = true;
  return tex;
}

/**
 * Soft radial contact shadow plane for grounding hero objects in the raster tier (P8).
 * Sits slightly above the ground plane with multiplicative darkening.
 */
export function contactShadowPlane(radius = 1.5, opacity = 0.55, softness = 0.75): THREE.Mesh {
  const size = 128;
  const data = new Uint8Array(size * size * 4);
  const s = Math.max(0.05, Math.min(1, softness));
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const dx = (x / (size - 1)) * 2 - 1;
      const dy = (y / (size - 1)) * 2 - 1;
      const r = Math.hypot(dx, dy);
      const t = Math.max(0, Math.min(1, (1 - r) / s));
      const a = t * t * (3 - 2 * t) * Math.max(0, Math.min(1, opacity));
      const i = (y * size + x) * 4;
      data[i] = 0;
      data[i + 1] = 0;
      data[i + 2] = 0;
      data[i + 3] = Math.round(a * 255);
    }
  }
  const tex = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
  tex.needsUpdate = true;
  const geo = new THREE.PlaneGeometry(radius * 2, radius * 2);
  geo.rotateX(-Math.PI / 2);
  const mat = new THREE.MeshBasicMaterial({ map: tex, transparent: true, depthWrite: false });
  const mesh = new THREE.Mesh(geo, mat);
  mesh.position.y = 0.002;
  mesh.name = 'contact-shadow';
  return mesh;
}

export interface FireflyReport {
  count: number;
  ratio: number;
  maxSpike: number;
}

/**
 * Count isolated bright firefly pixels in an RGBA8 buffer (UPGRADE-PLAN S8).
 * A pixel is a firefly when its luminance exceeds `minLuma` AND exceeds `spikeFactor` times the
 * median luminance of its 8 immediate neighbours.
 */
export function countFireflies(
  rgba: Uint8Array | Uint8ClampedArray,
  width: number,
  height: number,
  spikeFactor = 3.0,
  minLuma = 0.45,
): FireflyReport {
  if (width < 3 || height < 3) return { count: 0, ratio: 0, maxSpike: 0 };
  const luma = (x: number, y: number): number => {
    const i = (y * width + x) * 4;
    return (0.2126 * rgba[i]! + 0.7152 * rgba[i + 1]! + 0.0722 * rgba[i + 2]!) / 255;
  };
  let count = 0;
  let maxSpike = 0;
  const ring = new Float64Array(8);
  for (let y = 1; y < height - 1; y++) {
    for (let x = 1; x < width - 1; x++) {
      const c = luma(x, y);
      if (c < minLuma) continue;
      ring[0] = luma(x - 1, y - 1);
      ring[1] = luma(x, y - 1);
      ring[2] = luma(x + 1, y - 1);
      ring[3] = luma(x - 1, y);
      ring[4] = luma(x + 1, y);
      ring[5] = luma(x - 1, y + 1);
      ring[6] = luma(x, y + 1);
      ring[7] = luma(x + 1, y + 1);
      ring.sort();
      const med = 0.5 * (ring[3]! + ring[4]!);
      const ratio = c / Math.max(med, 0.02);
      if (ratio >= spikeFactor) {
        count++;
        if (ratio > maxSpike) maxSpike = ratio;
      }
    }
  }
  const interior = (width - 2) * (height - 2);
  return { count, ratio: interior > 0 ? count / interior : 0, maxSpike };
}

export interface LookMatchSuggestion {
  ev?: number;
  contrast?: number;
  lift?: number;
  saturation?: number;
  whiteBalance?: number;
  tint?: number;
}

/**
 * Convert `kin look-match --suggest` output (`suggest.post`) into Partial<FinishSettings> (N1).
 * Keeps raster, path-traced and Blender tiers visually matched without hand-transcribing numbers.
 */
export function applyLookSuggestion(
  suggest: LookMatchSuggestion,
  base: Partial<FinishSettings> = {},
): Partial<FinishSettings> {
  const out: Partial<FinishSettings> = { ...base };
  if (suggest.ev !== undefined) out.exposure = (base.exposure ?? 1) * Math.pow(2, suggest.ev);
  if (suggest.contrast !== undefined) out.contrast = suggest.contrast;
  if (suggest.lift !== undefined) out.lift = suggest.lift;
  if (suggest.saturation !== undefined) out.saturation = suggest.saturation;
  if (suggest.whiteBalance !== undefined) out.whiteBalance = suggest.whiteBalance;
  if (suggest.tint !== undefined) out.tint = suggest.tint;
  return out;
}
