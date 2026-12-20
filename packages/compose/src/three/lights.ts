/**
 * Physical light units (UPGRADE-PLAN S2) following Lagarde & de Rousiers,
 * "Moving Frostbite to Physically Based Rendering" (SIGGRAPH 2014).
 *
 * Lights are declared in lumens (point/spot), lux (directional/sun) and nits (emissive surfaces)
 * with colour temperature in Kelvin, so raster, path-traced and Blender tiers share one
 * photometric scale when paired with `exposureFromPhysical` (physicalCamera.ts).
 */
import * as THREE from 'three';
import { kelvinToRgb } from './finish.ts';

export interface PhysicalLightOptions {
  /** Colour temperature in Kelvin (e.g. 2700 warm tungsten, 5600 daylight, 6500 D65). Default 6500. */
  kelvin?: number;
  /** Optional RGB tint multiplied on top of the blackbody colour. */
  tint?: THREE.ColorRepresentation;
  /** Cast shadows. Default false. */
  castShadow?: boolean;
  /** Maximum light range in metres (0 = infinite inverse-square). Default 0. */
  distance?: number;
  /** Shadow map resolution. Default 1024. */
  shadowMapSize?: number;
}

export interface PhysicalSpotOptions extends PhysicalLightOptions {
  /** Full cone angle in radians. Default Math.PI / 4. */
  angle?: number;
  /** Penumbra softness 0..1. Default 0.35. */
  penumbra?: number;
}

export interface BlenderLightSpec {
  kind: 'POINT' | 'SPOT' | 'SUN';
  energy: number;
  color: [number, number, number];
  spot_size?: number;
  spot_blend?: number;
}

/** Convert luminous flux (lumens) of an isotropic point emitter to luminous intensity (candela). */
export function candelaFromLumens(lumens: number): number {
  return Math.max(0, lumens) / (4 * Math.PI);
}

/**
 * Convert luminous flux (lumens) of a spotlight with half-angle `halfAngleRad` to candela.
 * Solid angle of a cone of half-angle theta is 2 * pi * (1 - cos(theta)).
 */
export function spotCandelaFromLumens(lumens: number, halfAngleRad: number): number {
  const clamped = Math.max(1e-4, Math.min(Math.PI, halfAngleRad));
  const omega = 2 * Math.PI * (1 - Math.cos(clamped));
  return Math.max(0, lumens) / Math.max(1e-4, omega);
}

/** Convert Kelvin temperature (+ optional tint) to a linear THREE.Color. */
export function lightColorFromKelvin(kelvin = 6500, tint?: THREE.ColorRepresentation): THREE.Color {
  const [r, g, b] = kelvinToRgb(kelvin);
  const c = new THREE.Color(r, g, b);
  if (tint !== undefined) c.multiply(new THREE.Color(tint));
  return c;
}

/**
 * Point light specified in lumens and Kelvin.
 * Three.js (r155+) interprets PointLight.intensity as candela with decay = 2.
 */
export function physicalPointLight(lumens: number, opts: PhysicalLightOptions = {}): THREE.PointLight {
  const color = lightColorFromKelvin(opts.kelvin ?? 6500, opts.tint);
  const light = new THREE.PointLight(color, candelaFromLumens(lumens), opts.distance ?? 0, 2);
  if (opts.castShadow) {
    light.castShadow = true;
    const sz = opts.shadowMapSize ?? 1024;
    light.shadow.mapSize.set(sz, sz);
  }
  light.userData.physical = { kind: 'point', lumens, kelvin: opts.kelvin ?? 6500 };
  return light;
}

/**
 * Spot light specified in lumens, full cone angle and Kelvin.
 * Uses cone solid angle so narrowing the beam concentrates intensity as on a real luminaire.
 */
export function physicalSpotLight(lumens: number, opts: PhysicalSpotOptions = {}): THREE.SpotLight {
  const angle = opts.angle ?? Math.PI / 4;
  const penumbra = opts.penumbra ?? 0.35;
  const color = lightColorFromKelvin(opts.kelvin ?? 6500, opts.tint);
  const light = new THREE.SpotLight(color, spotCandelaFromLumens(lumens, angle * 0.5), opts.distance ?? 0, angle, penumbra, 2);
  if (opts.castShadow) {
    light.castShadow = true;
    const sz = opts.shadowMapSize ?? 1024;
    light.shadow.mapSize.set(sz, sz);
  }
  light.userData.physical = { kind: 'spot', lumens, angle, penumbra, kelvin: opts.kelvin ?? 6500 };
  return light;
}

/**
 * Directional light (sun/moon) specified in illuminance (lux = lm/m^2) and Kelvin.
 * Typical values: direct noon sun ~100000 lux, overcast ~10000 lux, full moon ~0.25 lux.
 */
export function physicalDirectionalLight(lux: number, opts: PhysicalLightOptions = {}): THREE.DirectionalLight {
  const color = lightColorFromKelvin(opts.kelvin ?? 5600, opts.tint);
  const light = new THREE.DirectionalLight(color, Math.max(0, lux));
  if (opts.castShadow) {
    light.castShadow = true;
    const sz = opts.shadowMapSize ?? 2048;
    light.shadow.mapSize.set(sz, sz);
  }
  light.userData.physical = { kind: 'directional', lux, kelvin: opts.kelvin ?? 5600 };
  return light;
}

/**
 * Emissive surface calibration in nits (cd/m^2) and Kelvin.
 * Apply the returned color & intensity to MeshStandardMaterial / MeshPhysicalMaterial.
 */
export function emissiveNits(nits: number, kelvin = 6500, tint?: THREE.ColorRepresentation): {
  emissive: THREE.Color;
  emissiveIntensity: number;
} {
  return {
    emissive: lightColorFromKelvin(kelvin, tint),
    emissiveIntensity: Math.max(0, nits),
  };
}

/**
 * Convert a physical light into a Blender Cycles light spec.
 * Cycles uses radiant watts for POINT/SPOT (luminous efficacy ~683 lm/W for monochromatic 555 nm,
 * ~100 lm/W for typical white sources; we convert via 1/683 W/lm for photometric consistency with
 * three.js's PI-normalised radiometric units) and W/m^2 for SUN.
 */
export function blenderLight(
  light: THREE.PointLight | THREE.SpotLight | THREE.DirectionalLight,
  efficacyLmPerW = 683,
): BlenderLightSpec {
  const c: [number, number, number] = [light.color.r, light.color.g, light.color.b];
  const eff = Math.max(1, efficacyLmPerW);
  if (light instanceof THREE.DirectionalLight) {
    return { kind: 'SUN', energy: light.intensity / eff, color: c };
  }
  if (light instanceof THREE.SpotLight) {
    const omega = 2 * Math.PI * (1 - Math.cos(light.angle * 0.5));
    const lumens = light.intensity * omega;
    return {
      kind: 'SPOT',
      energy: lumens / eff,
      color: c,
      spot_size: light.angle,
      spot_blend: light.penumbra,
    };
  }
  const lumens = light.intensity * 4 * Math.PI;
  return { kind: 'POINT', energy: lumens / eff, color: c };
}
