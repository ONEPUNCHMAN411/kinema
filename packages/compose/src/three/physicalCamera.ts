/**
 * One physical camera for all three render tiers (gap audit S1): a 35 mm lens must frame the same in
 * the raster tier, the path-traced tier and Blender, and f-stop, shutter and ISO must mean what they
 * mean on a real camera.
 *
 * Defaults: a full-frame 36 x 24 mm sensor, f/8, a 180 degree shutter, ISO 100, 1 world unit = 1 m.
 */
import type * as THREE from 'three';
import type { CineLens } from './CineCanvas.tsx';

export interface PhysicalCameraSpec {
  /** Sensor width and height in mm. Default [36, 24] (full frame). */
  sensor?: [number, number];
  focalMm: number;
  /** Aperture as an f-number. Default 8. */
  fStop?: number;
  /** Focus distance in metres. Default 10. */
  focusM?: number;
  /** Shutter angle in degrees. Default 180. */
  shutterDeg?: number;
  iso?: number;
  /** World units per metre. Default 1. */
  unitsPerMetre?: number;
}

const DEG = 180 / Math.PI;

/** Vertical field of view in degrees for a focal length on a sensor of this height. */
export function fovFromFocal(focalMm: number, sensorHeightMm = 24): number {
  return 2 * Math.atan(sensorHeightMm / (2 * focalMm)) * DEG;
}

/** The focal length that gives this vertical field of view on a sensor of this height. */
export function focalFromFov(fovDeg: number, sensorHeightMm = 24): number {
  return sensorHeightMm / (2 * Math.tan(fovDeg / DEG / 2));
}

/**
 * The sensor height that is actually used for a frame aspect ratio. A sensor fills the frame by its
 * width (like Blender's horizontal sensor fit), so a 16:9 frame on a 36 mm sensor uses 20.25 mm.
 */
export function usedSensorHeight(spec: PhysicalCameraSpec, aspect: number): number {
  const [w] = spec.sensor ?? [36, 24];
  return w / aspect;
}

/** Set a three.js camera's field of view from the physical spec (horizontal sensor fit). */
export function applyPhysicalCamera(camera: THREE.PerspectiveCamera, spec: PhysicalCameraSpec): void {
  camera.fov = fovFromFocal(spec.focalMm, usedSensorHeight(spec, camera.aspect));
  camera.updateProjectionMatrix();
}

/**
 * The CineCanvas lens for the spec: aperture radius = focal / (2 x f-number), in world units, and
 * the focus distance. Depth of field then matches the real lens at that focus.
 */
export function lensFromPhysical(spec: PhysicalCameraSpec): CineLens {
  const k = spec.unitsPerMetre ?? 1;
  const n = spec.fStop ?? 8;
  return { aperture: (spec.focalMm / n / 2 / 1000) * k, focus: (spec.focusM ?? 10) * k };
}

/** Exposure value at ISO 100 for an f-number, a shutter time in seconds and an ISO. */
export function ev100(fStop: number, shutterSeconds: number, iso = 100): number {
  return Math.log2((fStop * fStop) / shutterSeconds) - Math.log2(iso / 100);
}

/**
 * The exposure multiplier for scenes lit in physical units (S2: lux, lumens, nits), following the
 * photometric camera model in Lagarde and de Rousiers, "Moving Frostbite to PBR" (2014):
 * exposure = 1 / (1.2 * 2^EV100). Use it only when the lights are physical.
 */
export function exposureFromPhysical(spec: PhysicalCameraSpec, fps: number): number {
  const shutterSeconds = (spec.shutterDeg ?? 180) / 360 / fps;
  return 1 / (1.2 * Math.pow(2, ev100(spec.fStop ?? 8, shutterSeconds, spec.iso ?? 100)));
}

/** The same camera for the Blender bridge's scene spec. */
export function blenderCamera(spec: PhysicalCameraSpec): { focal_mm: number; sensor_width: number; sensor_fit: 'HORIZONTAL'; fstop: number; focus_distance: number } {
  return {
    focal_mm: spec.focalMm,
    sensor_width: (spec.sensor ?? [36, 24])[0],
    sensor_fit: 'HORIZONTAL',
    fstop: spec.fStop ?? 8,
    focus_distance: (spec.focusM ?? 10) * (spec.unitsPerMetre ?? 1),
  };
}

/** The same camera for the path tier (three-gpu-pathtracer's PhysicalCamera: fStop, focusDistance). */
export function applyToPathCamera(camera: THREE.PerspectiveCamera & { fStop?: number; focusDistance?: number }, spec: PhysicalCameraSpec): void {
  applyPhysicalCamera(camera, spec);
  camera.fStop = spec.fStop ?? 8;
  camera.focusDistance = (spec.focusM ?? 10) * (spec.unitsPerMetre ?? 1);
}
