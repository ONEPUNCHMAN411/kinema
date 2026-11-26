/**
 * Depth-aware plates (UPGRADE-PLAN E5): put a Blender render (a hero volume, a path-traced hero
 * asset) into a Kinema 3D shot so that Kinema's own objects pass in front of it and behind it.
 *
 * A plate is a full-screen quad drawn after the opaque scene. Each pixel writes the depth of what
 * the plate shows, so the depth test decides per pixel what is in front:
 *   - `depth: { distance }`: one distance for the whole plate (VDB explosions: a volume has no
 *     single depth per pixel; use its centre's distance from the camera).
 *   - `depth: { map }`: per-pixel camera distance from the bridge's depth pass
 *     (`kin blender render` with `"depth_pass": true` writes out/depth/frame-####.exr; load it with
 *     three's EXRLoader). Empty pixels (alpha 0) keep the far plane.
 * The plate colour is the Blender frame (premultiplied alpha, transparent film). The camera must
 * match Blender's: drive Blender from the shot's own camera track (`camera_track` in the spec).
 */

import * as THREE from 'three';

export interface PlateDepth {
  /** Constant camera distance for every pixel. */
  distance?: number;
  /** Per-pixel camera distance (float texture, red channel). */
  map?: THREE.Texture;
}

export interface Plate {
  mesh: THREE.Mesh;
  /** Show this frame's colour (and depth map). */
  set(color: THREE.Texture, depth?: PlateDepth): void;
  /** Keep the projection terms in step with the camera each frame. */
  update(camera: THREE.PerspectiveCamera): void;
}

const VERT = /* glsl */ `
varying vec2 vUv;
void main() { vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }`;

const FRAG = /* glsl */ `
uniform sampler2D uColor; uniform sampler2D uDepth; uniform bool uHasMap; uniform float uDistance;
uniform float uNear; uniform float uFar; uniform float uTanHalf; uniform float uAspect; uniform float uOpacity;
varying vec2 vUv;
// Camera distance along the pixel's ray to the depth buffer value of a perspective camera.
float toDepth(float dist) {
  vec2 ndc = vUv * 2.0 - 1.0;
  vec3 ray = normalize(vec3(ndc.x * uTanHalf * uAspect, ndc.y * uTanHalf, -1.0));
  float z = dist * ray.z;                      // view-space z (negative)
  float zc = -(uFar + uNear) / (uFar - uNear) * z - 2.0 * uFar * uNear / (uFar - uNear);
  return clamp((zc / -z) * 0.5 + 0.5, 0.0, 1.0);
}
void main() {
  vec4 c = texture2D(uColor, vUv);
  if (c.a < 0.003) discard;
  float dist = uHasMap ? texture2D(uDepth, vUv).r : uDistance;
  gl_FragDepth = dist > 0.0 ? toDepth(dist) : 1.0;
  gl_FragColor = vec4(c.rgb, c.a) * uOpacity;
}`;

/** NDC depth (0-1) a perspective camera stores for a point `dist` along the ray through `uv`. */
export function plateDepth(dist: number, uv: [number, number], camera: { near: number; far: number; fov: number; aspect: number }): number {
  const tanHalf = Math.tan(((camera.fov * Math.PI) / 180) / 2);
  const ndc = [uv[0] * 2 - 1, uv[1] * 2 - 1];
  const ray = new THREE.Vector3(ndc[0]! * tanHalf * camera.aspect, ndc[1]! * tanHalf, -1).normalize();
  const z = dist * ray.z;
  const { near: n, far: f } = camera;
  const zc = (-(f + n) / (f - n)) * z - (2 * f * n) / (f - n);
  return Math.min(1, Math.max(0, (zc / -z) * 0.5 + 0.5));
}

export function depthPlate(opts: { opacity?: number } = {}): Plate {
  const blank = new THREE.DataTexture(new Uint8Array([0, 0, 0, 0]), 1, 1);
  blank.needsUpdate = true;
  const mat = new THREE.ShaderMaterial({
    vertexShader: VERT,
    fragmentShader: FRAG,
    uniforms: {
      uColor: { value: blank }, uDepth: { value: blank }, uHasMap: { value: false }, uDistance: { value: 0 },
      uNear: { value: 0.1 }, uFar: { value: 1000 }, uTanHalf: { value: 0.5 }, uAspect: { value: 1 }, uOpacity: { value: opts.opacity ?? 1 },
    },
    transparent: true,
    depthTest: true,
    depthWrite: false,
    premultipliedAlpha: true,
    blending: THREE.CustomBlending,
    blendSrc: THREE.OneFactor,
    blendDst: THREE.OneMinusSrcAlphaFactor,
  });
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), mat);
  mesh.frustumCulled = false;
  mesh.renderOrder = 10;
  mesh.name = 'kinema-plate';
  mesh.userData.kinemaVfx = { group: 'plate', layer: 'volume' };
  return {
    mesh,
    set(color, depth = {}) {
      mat.uniforms.uColor!.value = color;
      mat.uniforms.uHasMap!.value = !!depth.map;
      mat.uniforms.uDepth!.value = depth.map ?? blank;
      mat.uniforms.uDistance!.value = depth.distance ?? 0;
    },
    update(camera) {
      mat.uniforms.uNear!.value = camera.near;
      mat.uniforms.uFar!.value = camera.far;
      mat.uniforms.uTanHalf!.value = Math.tan(((camera.fov * Math.PI) / 180) / 2);
      mat.uniforms.uAspect!.value = camera.aspect;
    },
  };
}
