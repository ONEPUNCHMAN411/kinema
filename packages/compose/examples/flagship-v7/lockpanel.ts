/**
 * A plane-lock panel: a flat screen in the 3D world that shows a 2D comp's still so exactly that the
 * main comp can cut between the 3D film and the 2D comp on a frame where the panel fills the frame.
 *
 * CineCanvas grades every frame: exposure, the fitted ACES curve (Stephen Hill's RRT+ODT with its
 * input and output matrices), saturation, split tone, vignette, aberration and grain. During a lock
 * the film sets the grade's optional parts to zero (vignette, grain, aberration, split, lift; unit
 * saturation), the lens to a pinhole and the camera square to the panel, so what is left between the
 * panel's texel and the output pixel is exposure + ACES + the sRGB encode. This material inverts that:
 * it decodes the still to linear, undoes the output matrix, solves the rational RRT+ODT for its input
 * per channel, undoes the input matrix and divides out the exposure. ACES then maps the panel back to
 * the still's own pixel, so the cut lands on identical images.
 *
 * Off the lock the panel is just a bright, flat screen under the same grade as everything else.
 */

import * as THREE from 'three';

const FRAG = /* glsl */ `
uniform sampler2D map;
uniform float exposure;
uniform float fade;
uniform mat3 inMinv;
uniform mat3 outMinv;
varying vec2 vUv;
vec3 toLinear(vec3 c) {
  return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(0.04045, c));
}
// Inverse of a / b with a = v (v + 0.0245786) - 0.000090537, b = v (0.983729 v + 0.4329510) + 0.238081.
float invRrt(float y) {
  y = clamp(y, 0.0, 1.0);
  float A = 0.983729 * y - 1.0;
  float B = 0.4329510 * y - 0.0245786;
  float C = 0.238081 * y + 0.000090537;
  float D = max(B * B - 4.0 * A * C, 0.0);
  return max((-B - sqrt(D)) / (2.0 * A), 0.0);
}
void main() {
  vec3 target = toLinear(texture2D(map, vUv).rgb);
  vec3 odt = outMinv * target;
  vec3 rrt = vec3(invRrt(odt.r), invRrt(odt.g), invRrt(odt.b));
  vec3 hdr = inMinv * rrt;
  hdr = max(hdr, vec3(0.0)) / (exposure / 0.6);
  gl_FragColor = vec4(hdr * fade, 1.0);
}`;

const VERT = /* glsl */ `
varying vec2 vUv;
void main() { vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`;

export interface LockPanel {
  mesh: THREE.Mesh;
  /** Show this still (a 2D comp's first or last frame). */
  show(tex: THREE.Texture): void;
  /** The exposure the film's post will use on this frame (the inverse must divide it out). */
  setExposure(e: number): void;
  /** 0..1: fades the panel to black (off). */
  setFade(f: number): void;
}

/** CineCanvas's ACES matrices, column-major as the shader writes them, inverted once here. */
const IN_M = new THREE.Matrix3().fromArray([0.59719, 0.076, 0.0284, 0.35458, 0.90834, 0.13383, 0.04823, 0.01566, 0.83777]);
const OUT_M = new THREE.Matrix3().fromArray([1.60475, -0.10208, -0.00327, -0.53108, 1.10813, -0.07276, -0.07367, -0.00605, 1.07602]);

/** Load a 2D still for a panel: raw sRGB bytes (the shader decodes them), no mipmaps, 1:1 sampling. */
export function prepareStill(tex: THREE.Texture): THREE.Texture {
  tex.colorSpace = THREE.NoColorSpace;
  tex.generateMipmaps = false;
  tex.minFilter = THREE.LinearFilter;
  tex.magFilter = THREE.LinearFilter;
  tex.needsUpdate = true;
  return tex;
}

export function lockPanel(width: number, height: number): LockPanel {
  const mat = new THREE.ShaderMaterial({
    uniforms: {
      map: { value: null },
      exposure: { value: 1 },
      fade: { value: 1 },
      inMinv: { value: IN_M.clone().invert() },
      outMinv: { value: OUT_M.clone().invert() },
    },
    vertexShader: VERT,
    fragmentShader: FRAG,
    toneMapped: false,
    depthWrite: true,
  });
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(width, height), mat);
  return {
    mesh,
    show(tex) {
      if (mat.uniforms.map.value !== tex) mat.uniforms.map.value = tex;
    },
    setExposure(e) {
      mat.uniforms.exposure.value = e;
    },
    setFade(f) {
      mat.uniforms.fade.value = f;
    },
  };
}

/** Distance at which a panel `height` tall exactly fills a lens of vertical field `fovDeg`. */
export function lockDistance(height: number, fovDeg: number): number {
  return height / 2 / Math.tan((fovDeg * Math.PI) / 360);
}
