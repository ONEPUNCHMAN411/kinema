/**
 * A sun whose shadows are sharp at your feet and still there half a kilometre away.
 *
 *   const sun = sunLight({ direction: l.direction, color: l.sun, intensity: l.sunIntensity, distance: 300 });
 *   scene.add(sun);
 *
 * One shadow map over a whole landscape gives every tree a blurred blob. This sun splits the view into
 * four zones by distance, each with its own map, blends them where they meet, and keeps their pixels
 * still while the camera moves. It needs no placing: it follows the camera. It works with every material.
 *
 * Built on three.js's SunLight (MIT), which has two zones; the splits, bias and count here are ours.
 */
import * as THREE from 'three';
import { SunLight } from 'three/examples/jsm/lights/SunLight.js';
import { SunLightShadow } from 'three/examples/jsm/lights/SunLightShadow.js';

const ZONES = 4;

/* The shader side: four zones, and a bias that grows with the size of each zone's pixels. */
{
  const chunk = THREE.ShaderChunk as Record<string, string>; const from = chunk.shadowmap_pars_fragment!;
  if (!from.includes('KINEMA_SUN')) {
    const swap = (s: string, a: string, b: string) => { if (!s.includes(a)) throw new Error(`sun.ts: three.js changed its sun shadow shader; look for "${a.slice(0, 40)}"`); return s.replace(a, b); };
    let s = swap(from, '#define SUN_LIGHT_CASCADES 2', `#define SUN_LIGHT_CASCADES ${ZONES} // KINEMA_SUN`);
    s = swap(s, 'vec4 shadowWorldPosition = vec4( vSunShadowWorldPosition.xyz + vSunShadowWorldNormal * sunLightShadow.shadowNormalBias, 1.0 );', '');
    s = swap(s, 'vec4 cascade = sunShadowCascade[ cascadeOffset + i ];', 'vec4 cascade = sunShadowCascade[ cascadeOffset + i ]; vec4 shadowWorldPosition = vec4( vSunShadowWorldPosition.xyz + vSunShadowWorldNormal * sunLightShadow.shadowNormalBias * cascade.w, 1.0 );');
    chunk.shadowmap_pars_fragment = s; if (chunk.shadowmap_pars_vertex?.includes('SUN_LIGHT_CASCADES 2')) chunk.shadowmap_pars_vertex = chunk.shadowmap_pars_vertex.replace('SUN_LIGHT_CASCADES 2', `SUN_LIGHT_CASCADES ${ZONES}`);
  }
}

/** Where each zone ends, as distances from the camera. Mostly even in proportion, so each step looks the same on screen. */
export function sunZones(near: number, far: number, count = ZONES, lean = 0.86): number[] {
  const from = Math.max(near, Math.min(far * 0.02, 1.5)); return Array.from({ length: count + 1 }, (_, i) => (i === 0 ? near : i === count ? far : lean * from * (far / from) ** (i / count) + (1 - lean) * (near + ((far - near) * i) / count)));
}

interface Insides { _cameras: THREE.OrthographicCamera[]; _matrices: THREE.Matrix4[]; _frustums: THREE.Frustum[]; _cascadeData: THREE.Vector4[]; _viewports: THREE.Vector4[]; _viewportCount: number; _frameExtents: THREE.Vector2; _updateMatrix(c: THREE.Camera, m: THREE.Matrix4, f: THREE.Frustum, v: THREE.Vector4): void }

class SunShadow extends SunLightShadow {
  /** How far shadows reach, and how far towards the sun things may stand and still cast. */
  distance = 300; reach = 0;
  constructor() {
    super(); const s = this as unknown as Insides; s._viewportCount = ZONES; s._frameExtents.set(2, 2);
    while (s._cameras.length < ZONES) { s._cameras.push(new THREE.OrthographicCamera()); s._matrices.push(new THREE.Matrix4()); s._frustums.push(new THREE.Frustum()); s._cascadeData.push(new THREE.Vector4()); } while (s._viewports.length < ZONES) s._viewports.push(new THREE.Vector4());
  }
  override updateMatrices(light: THREE.Light, view?: THREE.Camera): void {
    const camera = view as THREE.PerspectiveCamera | undefined; if (!camera) return; const s = this as unknown as Insides; const rim = Math.min(0.25, (Math.ceil(this.radius) + 1) / this.mapSize.x); for (let i = 0; i < ZONES; i++) s._viewports[i]!.set((i % 2) + rim, Math.floor(i / 2) + rim, 1 - 2 * rim, 1 - 2 * rim);
    const texels = this.mapSize.x * (1 - 2 * rim); const far = Math.min(this.distance, camera.far); const cuts = sunZones(camera.near, far); const down = new THREE.Vector3().setFromMatrixPosition(light.matrixWorld).negate().normalize(); const turn = new THREE.Matrix4().lookAt(new THREE.Vector3(), down, Math.abs(down.y) > 0.99 ? new THREE.Vector3(0, 0, 1) : new THREE.Vector3(0, 1, 0)); const inLight = turn.clone().transpose().multiply(camera.matrixWorld);
    // Corners of the view, one unit deep, so any depth is a multiple.
    const rays = [[1, 1], [1, -1], [-1, 1], [-1, -1]].map(([x, y]) => { const v = new THREE.Vector3(x, y, -1).applyMatrix4(camera.projectionMatrixInverse); return v.divideScalar(-v.z); }); const eye = new THREE.Vector3().setFromMatrixPosition(inLight); const at = (r: THREE.Vector3, depth: number) => r.clone().multiplyScalar(depth).applyMatrix4(inLight); const up = this.reach || far;
    for (let i = 0; i < ZONES; i++) {
      const begin = i === 0 ? cuts[0]! : s._cascadeData[i - 1]!.z; const end = cuts[i + 1]!; const fade = end - 0.12 * (end - cuts[i]!); const box = rays.flatMap((r) => [at(r, begin), at(r, end)]); const c = new THREE.Vector3(); for (const p of box) c.add(p); c.divideScalar(box.length); let radius = 0; let low = Infinity; let high = eye.z; for (const p of box) { radius = Math.max(radius, p.distanceTo(c)); low = Math.min(low, p.z); high = Math.max(high, p.z); }
      // Whole pixels only, or edges crawl when the camera moves. A round radius keeps the pixel size still as well.
      radius = Math.ceil(radius * 16) / 16 / (1 - 1 / texels); const px = (2 * radius) / texels; c.x = Math.round(c.x / px) * px; c.y = Math.round(c.y / px) * px; c.z = high + up; const cam = s._cameras[i]!; cam.position.copy(c.applyMatrix4(turn)); cam.quaternion.setFromRotationMatrix(turn); cam.left = cam.bottom = -radius; cam.right = cam.top = radius; cam.near = 0.01; cam.far = high + up - low + 1; cam.coordinateSystem = this.camera.coordinateSystem; cam.updateProjectionMatrix(); cam.updateMatrixWorld();
      s._cascadeData[i]!.set(i === 0 ? -1e10 : begin, end, fade, px); s._updateMatrix(cam, s._matrices[i]!, s._frustums[i]!, s._viewports[i]!);
    }
  }
}

export interface SunOptions {
  /** Towards the sun. */
  direction: THREE.Vector3; color?: THREE.ColorRepresentation; intensity?: number;
  /** How far from the camera shadows reach, metres. Default 300. */
  distance?: number;
  /** Side of each of the four maps. Default 2048, together 64 MB. Use 4096 for hero shots. */
  size?: number;
  /** Width of the sun in degrees: shadows blur with distance from what casts them. Default 0.53, the real sun; 3 for thin cloud. */
  width?: number;
}

export function sunLight(o: SunOptions): SunLight {
  const sun = new SunLight(o.color, o.intensity ?? 1); const s = new SunShadow(); (sun as unknown as { shadow: SunShadow }).shadow = s; s.distance = o.distance ?? 300; s.mapSize.setScalar(o.size ?? 2048); s.radius = 1; s.bias = -0.00002; s.normalBias = 1.1;
  sun.position.copy(o.direction).normalize(); sun.updateMatrix(); sun.castShadow = true; sun.name = 'sun'; const w = o.width ?? 0.53; if (w > 0) sun.userData.kinemaSoftRadius = Math.tan((w * Math.PI) / 360); return sun;
}
