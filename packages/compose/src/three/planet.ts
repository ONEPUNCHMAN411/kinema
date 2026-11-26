/**
 * Planet stack (UPGRADE-PLAN E3): an Earth-like planet that holds a close shot.
 *   surface     day map lit by the sun with a soft terminator (a wrapped, smoothed N.L)
 *   night       city lights on the dark side, dimmed under clouds and fading across the terminator
 *   glint       ocean specular (Blinn-Phong) from an ocean mask (given, or estimated from the day
 *               map's blue water), hidden under clouds
 *   clouds      two shells at slightly different heights, drifting at different speeds (parallax),
 *               lit with the same terminator, casting a soft shadow on the ground
 *   atmosphere  a back-face rim shell: blue on the lit limb, warm near the terminator, nothing on
 *               the night side (a Rayleigh-like look without a scattering solve)
 * Units: any; the planet is centred at `center`. `sun` is the direction light travels FROM the sun.
 */

import * as THREE from 'three';

export interface PlanetOptions {
  radius: number;
  center?: THREE.Vector3;
  day: THREE.Texture;
  night?: THREE.Texture;
  clouds?: THREE.Texture;
  /** Ocean mask (white = water). Default: estimated from the day map. */
  ocean?: THREE.Texture;
  /** Direction from the planet towards the sun. */
  sunDir: THREE.Vector3;
  sunColor?: THREE.ColorRepresentation;
  /** Atmosphere colour on the lit limb. */
  atmosphere?: THREE.ColorRepresentation;
  /** Night light strength. Default 1.6. */
  nightStrength?: number;
  /** Cloud drift, radians per second, for the low and high shells. */
  cloudSpeed?: [number, number];
  /** Planet spin, radians per second. */
  spin?: number;
  segments?: number;
}

export interface Planet {
  group: THREE.Group;
  update(t: number): void;
  setSun(dir: THREE.Vector3): void;
}

const VERT = /* glsl */ `
varying vec3 vN; varying vec3 vW; varying vec2 vUv;
void main() {
  vUv = uv;
  vec4 w = modelMatrix * vec4(position, 1.0);
  vW = w.xyz;
  vN = normalize(mat3(modelMatrix) * normal);
  gl_Position = projectionMatrix * viewMatrix * w;
}`;

const TERMINATOR = /* glsl */ `
float terminator(float ndl) { return smoothstep(-0.12, 0.28, ndl); }
`;

const SURFACE_FRAG = /* glsl */ `
uniform sampler2D uDay; uniform sampler2D uNight; uniform sampler2D uClouds; uniform sampler2D uOcean;
uniform bool uHasNight; uniform bool uHasClouds; uniform bool uHasOcean;
uniform vec3 uSun; uniform vec3 uSunColor; uniform float uNightStrength; uniform float uCloudShift;
varying vec3 vN; varying vec3 vW; varying vec2 vUv;
${TERMINATOR}
void main() {
  vec3 n = normalize(vN);
  vec3 v = normalize(cameraPosition - vW);
  float ndl = dot(n, uSun);
  float lit = terminator(ndl);
  vec3 day = texture2D(uDay, vUv).rgb;
  float cloud = uHasClouds ? texture2D(uClouds, vUv + vec2(uCloudShift, 0.0)).r : 0.0;
  // Cloud shadow: the cloud a little towards the sun darkens the ground.
  float shade = uHasClouds ? texture2D(uClouds, vUv + vec2(uCloudShift - 0.002 * uSun.x, 0.002 * uSun.y)).r : 0.0;
  vec3 col = day * uSunColor * lit * max(0.0, ndl * 0.85 + 0.15) * (1.0 - 0.55 * shade);
  float ocean = uHasOcean ? texture2D(uOcean, vUv).r : smoothstep(0.02, 0.12, day.b - max(day.r, day.g));
  vec3 h = normalize(uSun + v);
  float glint = pow(max(dot(n, h), 0.0), 90.0) * ocean * (1.0 - cloud) * lit;
  col += uSunColor * glint * 1.4;
  if (uHasNight) {
    vec3 night = texture2D(uNight, vUv).rgb;
    col += night * uNightStrength * (1.0 - lit) * (1.0 - 0.8 * cloud);
  }
  gl_FragColor = vec4(col, 1.0);
}`;

const CLOUD_FRAG = /* glsl */ `
uniform sampler2D uClouds; uniform vec3 uSun; uniform vec3 uSunColor; uniform float uShift; uniform float uOpacity;
varying vec3 vN; varying vec3 vW; varying vec2 vUv;
${TERMINATOR}
void main() {
  vec3 n = normalize(vN);
  float a = texture2D(uClouds, vUv + vec2(uShift, 0.0)).r * uOpacity;
  float ndl = dot(n, uSun);
  float lit = terminator(ndl);
  // Clouds near the terminator catch warm light.
  vec3 warm = mix(vec3(1.0, 0.55, 0.35), vec3(1.0), smoothstep(0.0, 0.35, ndl));
  gl_FragColor = vec4(uSunColor * warm * lit * (0.25 + 0.75 * max(ndl, 0.0)) + 0.01, a);
}`;

const ATMO_FRAG = /* glsl */ `
uniform vec3 uSun; uniform vec3 uColor;
varying vec3 vN; varying vec3 vW; varying vec2 vUv;
void main() {
  vec3 n = normalize(vN);
  vec3 v = normalize(cameraPosition - vW);
  // Back faces: the rim is where the view grazes the shell.
  float rim = pow(clamp(1.0 - abs(dot(n, v)), 0.0, 1.0), 3.0);
  float ndl = dot(n, uSun);
  float day = smoothstep(-0.25, 0.35, ndl);
  vec3 c = mix(vec3(1.0, 0.45, 0.2), uColor, smoothstep(-0.05, 0.4, ndl));
  gl_FragColor = vec4(c * rim * day * 1.6, 1.0);
}`;

export function planet(o: PlanetOptions): Planet {
  const group = new THREE.Group();
  group.name = 'kinema-planet';
  group.position.copy(o.center ?? new THREE.Vector3());
  const seg = o.segments ?? 128;
  const sun = { value: o.sunDir.clone().normalize() };
  const sunColor = { value: new THREE.Color(o.sunColor ?? 0xffffff) };
  const blank = new THREE.DataTexture(new Uint8Array([0, 0, 0, 255]), 1, 1);
  blank.needsUpdate = true;
  const surface = new THREE.Mesh(
    new THREE.SphereGeometry(o.radius, seg, seg / 2),
    new THREE.ShaderMaterial({
      vertexShader: VERT,
      fragmentShader: SURFACE_FRAG,
      uniforms: {
        uDay: { value: o.day }, uNight: { value: o.night ?? blank }, uClouds: { value: o.clouds ?? blank }, uOcean: { value: o.ocean ?? blank },
        uHasNight: { value: !!o.night }, uHasClouds: { value: !!o.clouds }, uHasOcean: { value: !!o.ocean },
        uSun: sun, uSunColor: sunColor, uNightStrength: { value: o.nightStrength ?? 1.6 }, uCloudShift: { value: 0 },
      },
    }),
  );
  surface.name = 'planet-surface';
  group.add(surface);
  const shells: Array<{ mesh: THREE.Mesh; speed: number }> = [];
  if (o.clouds) {
    const speeds = o.cloudSpeed ?? [0.004, 0.007];
    [[1.006, 0.95, speeds[0]], [1.013, 0.35, speeds[1]]].forEach(([h, op, sp]) => {
      const m = new THREE.Mesh(
        new THREE.SphereGeometry(o.radius * h!, seg, seg / 2),
        new THREE.ShaderMaterial({ vertexShader: VERT, fragmentShader: CLOUD_FRAG, transparent: true, depthWrite: false, uniforms: { uClouds: { value: o.clouds }, uSun: sun, uSunColor: sunColor, uShift: { value: 0 }, uOpacity: { value: op } } }),
      );
      m.name = 'planet-clouds';
      shells.push({ mesh: m, speed: sp! });
      group.add(m);
    });
  }
  const atmo = new THREE.Mesh(
    new THREE.SphereGeometry(o.radius * 1.03, seg, seg / 2),
    new THREE.ShaderMaterial({ vertexShader: VERT, fragmentShader: ATMO_FRAG, side: THREE.BackSide, blending: THREE.AdditiveBlending, transparent: true, depthWrite: false, uniforms: { uSun: sun, uColor: { value: new THREE.Color(o.atmosphere ?? 0x5fa8ff) } } }),
  );
  atmo.name = 'planet-atmosphere';
  group.add(atmo);
  return {
    group,
    setSun(dir) {
      sun.value.copy(dir).normalize();
    },
    update(t) {
      surface.rotation.y = (o.spin ?? 0) * t;
      for (const s of shells) {
        s.mesh.rotation.y = surface.rotation.y;
        (s.mesh.material as THREE.ShaderMaterial).uniforms.uShift!.value = (s.speed * t) / (Math.PI * 2);
      }
      (surface.material as THREE.ShaderMaterial).uniforms.uCloudShift!.value = shells[0] ? (shells[0].speed * t) / (Math.PI * 2) : 0;
    },
  };
}
