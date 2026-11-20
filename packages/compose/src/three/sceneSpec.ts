/**
 * One lighting spec, two renderers.
 *
 * `assets/scenes/<name>.json` is the single description of a 3D beat's sky, sun, fill, camera and
 * tone mapping. `kin blender render` reads it to build a Cycles scene, and the `LIGHT-*` gate reads
 * it to say whether the scene is lit like a place. This module is the third reader: the three.js
 * preview, which has to describe the same lighting or the raster preview and the path-traced final
 * become two different films.
 *
 * The validation here is deliberately the Rust one, value for value — `crates/kinema-checks/src/
 * light.rs` — because a spec that the gate rejects must not render a beat. The numbers are copied
 * rather than imported (Rust is not on the page), and a change to one has to be made in both; the
 * tests read the same fixture file the Rust test reads, which is what keeps them honest.
 *
 * What it does to a scene, in order: tone mapping and exposure on the renderer, a sun (directional
 * light) aimed from its elevation and azimuth so it casts real shadows, an optional bounce fill, and
 * an environment from the HDR when one is supplied. It never sets `scene.background` — the
 * composition keeps its own ground, exactly as `studioLighting` does.
 */

import * as THREE from 'three';
import { KinemaComposeError } from '../errors.ts';

/** Below this the sun is set: no key, no direction, no shadow. Mirrors `MIN_SUN_ELEVATION_DEG`. */
export const MIN_SUN_ELEVATION_DEG = 3;
/** A camera exposure outside this range is a mistake, not a look. Mirrors `EXPOSURE_RANGE`. */
export const EXPOSURE_RANGE: readonly [number, number] = [-4, 4];
/** A key below this intensity is not lighting anything. Mirrors `MIN_KEY_INTENSITY`. */
export const MIN_KEY_INTENSITY = 0.05;

export interface SceneSun {
  elevation_deg: number;
  azimuth_deg: number;
  intensity: number;
  colour?: string;
  cast_shadow?: boolean;
  angle_deg?: number;
}

export interface SceneSky {
  model?: string;
  hdr?: string;
  strength?: number;
}

export interface SceneFill {
  kind?: string;
  intensity?: number;
  colour?: string;
}

export interface SceneCamera {
  location: [number, number, number];
  look_at: [number, number, number];
  focal_mm?: number;
}

export interface SceneSpec {
  scene?: string;
  sky?: SceneSky;
  sun?: SceneSun;
  fill?: SceneFill;
  camera?: SceneCamera;
  exposure?: number;
  tone_mapping?: string;
  width?: number;
  height?: number;
  seed?: number;
  gltf?: string;
}

/** Where the sun sits, in world units from the origin, for a given distance. */
export function sunPosition(spec: SceneSpec, distance = 12): [number, number, number] {
  const elevation = ((spec.sun?.elevation_deg ?? 35) * Math.PI) / 180;
  const azimuth = ((spec.sun?.azimuth_deg ?? 135) * Math.PI) / 180;
  return [
    Math.cos(elevation) * Math.cos(azimuth) * distance,
    Math.sin(elevation) * distance,
    Math.cos(elevation) * Math.sin(azimuth) * distance,
  ];
}

/** A fine-weather sky colour from the sun's height, the same fallback the Cycles script uses. */
export function skyColor(spec: SceneSpec): THREE.Color {
  const elevation = Math.max(0, Math.min(1, (spec.sun?.elevation_deg ?? 35) / 90));
  return new THREE.Color(
    0.52 - 0.18 * elevation,
    0.66 - 0.16 * elevation,
    0.88 - 0.14 * elevation,
  );
}

const TONE_MAPPING: Record<string, THREE.ToneMapping> = {
  ACES: THREE.ACESFilmicToneMapping,
  aces: THREE.ACESFilmicToneMapping,
  AgX: THREE.AgXToneMapping,
  agx: THREE.AgXToneMapping,
  Neutral: THREE.NeutralToneMapping,
  neutral: THREE.NeutralToneMapping,
  Linear: THREE.LinearToneMapping,
  linear: THREE.LinearToneMapping,
};

/**
 * Every reason a spec cannot be rendered, as sentences. Empty means it may render.
 *
 * The rules are physical: the sun above the horizon, a key that casts a shadow, a sky or an HDR (a
 * scene lit by neither has no bounce light and reads as a sticker), and an exposure a camera has.
 */
export function sceneSpecProblems(spec: SceneSpec): string[] {
  const problems: string[] = [];
  const sun = spec.sun;
  if (!sun) {
    problems.push('no sun: a key light with no direction is a headlamp');
  } else {
    if (!(sun.elevation_deg >= MIN_SUN_ELEVATION_DEG)) {
      problems.push(
        `the sun is at ${sun.elevation_deg} degrees, at or below the horizon, so nothing casts a shadow`,
      );
    }
    if (sun.cast_shadow !== true) {
      problems.push('the sun does not cast a shadow, so every surface is lit by ambient');
    }
    if (!(sun.intensity >= MIN_KEY_INTENSITY)) {
      problems.push(`the key intensity is ${sun.intensity}, below ${MIN_KEY_INTENSITY}`);
    }
  }
  if (!spec.sky || (spec.sky.model === undefined && spec.sky.hdr === undefined)) {
    problems.push('no sky model and no HDR: a scene lit by nothing has no bounce light either');
  }
  const exposure = spec.exposure ?? 0;
  if (exposure < EXPOSURE_RANGE[0] || exposure > EXPOSURE_RANGE[1]) {
    problems.push(
      `exposure ${exposure} is outside ${EXPOSURE_RANGE[0]} to ${EXPOSURE_RANGE[1]}: that is not a look, it is a mistake`,
    );
  }
  return problems;
}

/** Validate a parsed spec, throwing the typed error the CLI reports as `LIGHT-*`. */
export function parseSceneSpec(raw: unknown): SceneSpec {
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) {
    throw new KinemaComposeError('SCENE_SPEC_INVALID', 'a scene spec is a JSON object', {
      hint: 'pass assets/scenes/<name>.json: the same file `kin blender render` and `kin check` read',
    });
  }
  const spec = raw as SceneSpec;
  const problems = sceneSpecProblems(spec);
  if (problems.length > 0) {
    throw new KinemaComposeError(
      'SCENE_SPEC_INVALID',
      `the scene spec cannot be rendered: ${problems.join('; ')}`,
      {
        hint: 'fix the spec, not the renderer: `kin check` reports the same rules as LIGHT-*',
        details: { problems },
      },
    );
  }
  return spec;
}

export interface AppliedScene {
  key: THREE.DirectionalLight;
  fill: THREE.HemisphereLight | null;
  environment: THREE.Texture | null;
  dispose(): void;
}

/**
 * Light `scene` from a validated spec. `hdr` is the loaded environment when the spec names one;
 * without it the scene is keyed by the sun alone, which is what the Cycles script does too.
 */
export function applySceneSpec(
  scene: THREE.Scene,
  renderer: THREE.WebGLRenderer,
  spec: SceneSpec,
  options: { hdr?: THREE.Texture | null; shadowExtent?: number } = {},
): AppliedScene {
  renderer.toneMapping = TONE_MAPPING[spec.tone_mapping ?? 'ACES'] ?? THREE.ACESFilmicToneMapping;
  // The spec's exposure is in stops, as Cycles' `view_settings.exposure` is: 0 means unchanged.
  // three's `toneMappingExposure` is a linear multiplier, so the stop is exponentiated — using the
  // stop directly would make 0 mean black, which is what the first render of this path came out as.
  renderer.toneMappingExposure = 2 ** (spec.exposure ?? 0);
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;

  const sun = spec.sun!;
  const key = new THREE.DirectionalLight(
    new THREE.Color(sun.colour ?? '#ffffff'),
    sun.intensity,
  );
  key.position.set(...sunPosition(spec));
  key.target.position.set(0, 0, 0);
  key.castShadow = sun.cast_shadow !== false;
  const extent = options.shadowExtent ?? 8;
  key.shadow.mapSize.set(2048, 2048);
  key.shadow.camera.left = -extent;
  key.shadow.camera.right = extent;
  key.shadow.camera.top = extent;
  key.shadow.camera.bottom = -extent;
  key.shadow.camera.near = 0.5;
  key.shadow.camera.far = 60;
  key.shadow.bias = -0.0005;
  key.shadow.normalBias = 0.01;
  key.shadow.camera.updateProjectionMatrix();
  scene.add(key);
  scene.add(key.target);

  let fill: THREE.HemisphereLight | null = null;
  if (spec.fill && (spec.fill.intensity ?? 0) > 0) {
    // A bounce fill: sky above, ground below, no direction of its own. Its intensity is a fraction
    // of the key's, because that is what a bounce is — light the sun put into the sky coming back.
    // Treated as an absolute number it reads as a black shadow beside a bright floor, which is the
    // tell of a scene lit by one light and no bounce.
    const sky = skyColor(spec);
    fill = new THREE.HemisphereLight(
      sky,
      new THREE.Color(spec.fill.colour ?? '#6b6257'),
      (spec.fill.intensity ?? 0.3) * sun.intensity,
    );
    scene.add(fill);
  }

  let environment: THREE.Texture | null = null;
  if (options.hdr) {
    scene.environment = options.hdr;
    scene.environmentIntensity = spec.sky?.strength ?? 1;
    environment = options.hdr;
  }

  return {
    key,
    fill,
    environment,
    dispose() {
      scene.remove(key);
      scene.remove(key.target);
      key.shadow.map?.dispose();
      key.dispose();
      if (fill) {
        scene.remove(fill);
        fill.dispose();
      }
    },
  };
}
