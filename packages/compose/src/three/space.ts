/**
 * Space kit: star skies, gas giants, ring systems, nebulae, asteroid fields and black holes. Everything
 * is procedural and seeded, holds up in close shots, and is lit by one sun direction.
 *
 *   scene.add(starSky().mesh, giant.mesh, rings.mesh)
 *
 * Brightness is scene light: a sunlit white surface is about 1. Each piece has `update(...)` where it
 * moves; all are pure functions of the time passed in, so any frame renders alone.
 */
import * as THREE from 'three';

const NOISE = /* glsl */ `
float h13(vec3 p) { p = fract(p * 0.1031); p += dot(p, p.zyx + 31.32); return fract((p.x + p.y) * p.z); }
vec3 h33(vec3 p) { p = fract(p * vec3(0.1031, 0.1030, 0.0973)); p += dot(p, p.yxz + 33.33); return fract((p.xxy + p.yxx) * p.zyx); }
float vnoise(vec3 p) {
  vec3 i = floor(p), f = fract(p); f = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  return mix(mix(mix(h13(i), h13(i + vec3(1, 0, 0)), f.x), mix(h13(i + vec3(0, 1, 0)), h13(i + vec3(1, 1, 0)), f.x), f.y),
             mix(mix(h13(i + vec3(0, 0, 1)), h13(i + vec3(1, 0, 1)), f.x), mix(h13(i + vec3(0, 1, 1)), h13(i + vec3(1, 1, 1)), f.x), f.y), f.z);
}
float fbm(vec3 p, int n) {
  float s = 0.0, a = 0.5;
  for (int i = 0; i < 9; i++) { if (i >= n) break; s += a * vnoise(p); p = mat3(0.0, 0.8, 0.6, -0.8, 0.36, -0.48, -0.6, -0.48, 0.64) * p * 2.03; a *= 0.5; }
  return s;
}
float ridge(vec3 p, int n) {
  float s = 0.0, a = 0.5, w = 1.0;
  for (int i = 0; i < 9; i++) { if (i >= n) break; float v = 1.0 - abs(2.0 * vnoise(p) - 1.0); v *= v * w; w = clamp(v * 1.6, 0.0, 1.0); s += a * v; p = mat3(0.0, 0.8, 0.6, -0.8, 0.36, -0.48, -0.6, -0.48, 0.64) * p * 2.07; a *= 0.5; }
  return s;
}
/** Colour of a glowing body at t kelvin, brightest channel about 1 (fit to the CIE 1931 daylight and Planck loci). */
vec3 glow(float t) {
  t = clamp(t, 1000.0, 40000.0) / 100.0;
  vec3 c;
  c.r = t <= 66.0 ? 1.0 : 1.2929 * pow(t - 60.0, -0.1332);
  c.g = t <= 66.0 ? 0.39008 * log(t) - 0.63184 : 1.1299 * pow(t - 60.0, -0.0755);
  c.b = t >= 66.0 ? 1.0 : t <= 19.0 ? 0.0 : 0.54321 * log(t - 10.0) - 1.19625;
  return pow(clamp(c, 0.0, 1.0), vec3(2.2));
}`;

/** Stars by direction. uStar: density, brightness, angular size (radians), Milky Way strength. */
const STARS = /* glsl */ `
uniform vec4 uStar; uniform vec3 uPole; uniform float uStarSeed;
vec3 starLayer(vec3 d, float cells, float bright) {
  // A grid on the dominant cube face; each cell may hold one star, drawn as a disc no smaller than a pixel.
  vec3 a = abs(d); vec2 uv; float face;
  if (a.x > a.y && a.x > a.z) { uv = d.yz / a.x; face = d.x > 0.0 ? 1.0 : 2.0; }
  else if (a.y > a.z) { uv = d.xz / a.y; face = d.y > 0.0 ? 3.0 : 4.0; }
  else { uv = d.xy / a.z; face = d.z > 0.0 ? 5.0 : 6.0; }
  float m = max(a.x, max(a.y, a.z));
  vec2 g = uv * cells, id = floor(g); vec3 sum = vec3(0.0);
  for (int j = -1; j <= 1; j++) for (int i = -1; i <= 1; i++) {
    vec2 c = id + vec2(i, j); vec3 r = h33(vec3(c, face * 17.0 + cells + uStarSeed * 7.7));
    if (r.z > uStar.x) continue;
    vec2 at = c + 0.15 + 0.7 * r.xy;
    float dist = length(at - g) / cells * m; // about radians
    vec3 q = h33(vec3(c.yx, face + cells * 3.1 + uStarSeed));
    // Real skies: each magnitude fainter has about 2.5 times more stars.
    float mag = 0.035 * pow(1.0 - q.x * 0.9985, -0.8);
    float size = uStar.z * (1.0 + 0.35 * min(mag, 3.0));
    float disc = exp(-dist * dist / (size * size) * 2.2);
    // Most visible stars are white to blue-white; about one in five is orange.
    float t = q.y < 0.2 ? mix(3300.0, 5000.0, q.z) : mix(5800.0, 14000.0, q.z * q.z);
    sum += mix(glow(t), vec3(0.95), 0.5) * disc * mag;
  }
  return sum * bright;
}
vec3 starsAt(vec3 d) {
  vec3 c = starLayer(d, 17.0, 4.0) + starLayer(d, 47.0, 1.6) + starLayer(d, 121.0, 0.8);
  if (uStar.w > 0.0) {
    // The galaxy's disc from inside: old yellow stars towards the bulge, blue arms, dust lanes in front.
    float lat = dot(d, uPole); vec3 e = normalize(cross(uPole, vec3(0.31, 0.2, 0.93))); float lon = dot(normalize(d - uPole * lat + 1e-5), e);
    float bulge = exp(-pow(1.0 - lon, 2.0) * 9.0);
    vec3 w = vec3(fbm(d * 4.0 + 4.0, 4), fbm(d * 4.0 + 11.0, 4), fbm(d * 4.0 + 19.0, 4)) - 0.5;
    float wob = w.x; float l2 = lat + wob * 0.09;
    float band = 0.55 * exp(-pow(l2 / (0.07 + 0.16 * bulge), 2.0)) + 0.45 * exp(-pow(l2 / (0.2 + 0.12 * bulge), 2.0)) * (0.4 + 1.2 * fbm(d * 5.0 + 31.0, 5));
    float clouds = 0.15 + 2.6 * pow(fbm(d * 9.0 + w * 2.0 + 9.0, 7), 1.6);
    float dust = smoothstep(0.5, 0.68, fbm(d * vec3(6.5) + w * 3.4 + 3.0, 7) + 0.17 * exp(-pow((lat + w.y * 0.1) / 0.045, 2.0)) + 0.1 * (ridge(d * 9.0 + w * 2.0, 6) - 0.4)) * exp(-pow(lat / 0.17, 2.0));
    vec3 tint = mix(vec3(0.55, 0.68, 1.0), vec3(1.0, 0.8, 0.56), bulge * 0.85 + 0.12);
    c += tint * band * clouds * (0.45 + 1.6 * bulge) * (1.0 - 0.93 * dust) * uStar.w * 0.16;
    c += starLayer(d, 260.0, 0.9) * band * (1.0 - 0.85 * dust) * uStar.w;
    // Glowing hydrogen along the arms.
    c += vec3(1.0, 0.18, 0.28) * smoothstep(0.7, 0.9, fbm(d * 13.0 + 21.0, 4)) * band * 0.03 * uStar.w;
  }
  return c * uStar.y;
}`;

export interface StarOptions {
  /** 0 to 1. Default 0.5. */
  density?: number;
  brightness?: number;
  /** Angular size of a faint star, radians. Default 0.0007: about one pixel at 1080p and 50 degrees. */
  size?: number;
  /** Glow of the galaxy's band, 0 to hide it. */
  milkyWay?: number;
  /** Direction square to the galaxy's plane. */
  pole?: THREE.Vector3;
  seed?: number;
}

const starUniforms = (o: StarOptions = {}) => ({
  uStar: { value: new THREE.Vector4(o.density ?? 0.5, o.brightness ?? 1, o.size ?? 0.0007, o.milkyWay ?? 1) },
  uPole: { value: (o.pole ?? new THREE.Vector3(0.35, 0.8, 0.3)).clone().normalize() },
  uStarSeed: { value: o.seed ?? 1 },
});

/** The whole star sky, drawn behind everything at infinity. */
export function starSky(o: StarOptions = {}): { mesh: THREE.Mesh } {
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), new THREE.ShaderMaterial({
    depthTest: true, depthWrite: false, uniforms: { ...starUniforms(o) },
    vertexShader: /* glsl */ `varying vec3 vDir; void main() {
      vec4 v = inverse(projectionMatrix) * vec4(position.xy, 1.0, 1.0);
      vDir = transpose(mat3(viewMatrix)) * (v.xyz / v.w); gl_Position = vec4(position.xy, 1.0, 1.0); }`,
    fragmentShader: `precision highp float; varying vec3 vDir; ${NOISE} ${STARS} void main() { gl_FragColor = vec4(starsAt(normalize(vDir)), 0.0); }`, // alpha 0: stars never cover a daytime sky
  }));
  mesh.name = 'stars'; mesh.frustumCulled = false; mesh.renderOrder = -1000;
  return { mesh };
}

// ----------------------------------------------------------------------------------- giants and rings

export interface GiantOptions {
  radius: number;
  /** Direction towards the sun. */
  sun: THREE.Vector3;
  sunColor?: THREE.ColorRepresentation;
  /** 2 to 5 band colours, dark to light. */
  palette?: THREE.ColorRepresentation[];
  /** Pairs of bands from pole to pole. Default 9. */
  bands?: number;
  /** How torn the band edges are, 0 (Uranus) to 1 (Jupiter). */
  turbulence?: number;
  /** Large oval storms: latitude (degrees), longitude (degrees), size (radii), colour. */
  storms?: Array<{ lat: number; lon: number; size: number; color?: THREE.ColorRepresentation }>;
  /** Colour of the thin haze at the edge. */
  haze?: THREE.ColorRepresentation;
  seed?: number;
}

export const GIANT_PALETTES = {
  jupiter: [0x6b4a35, 0xa8744c, 0xd2ab82, 0xeadfce, 0xf6efe4], saturn: [0xa08a5c, 0xc9b080, 0xe2cf9f, 0xf0e4c0],
  neptune: [0x1c3f9e, 0x2f63c9, 0x5b8fe6, 0xa9cbf7], ember: [0x1a0a0c, 0x4a1512, 0x9c3a17, 0xe08a3a], jade: [0x12403c, 0x2a7a68, 0x7fc4a4, 0xe0f2dc],
} as const;

export function gasGiant(o: GiantOptions): { mesh: THREE.Mesh; update(t: number): void; castOn(rings: Rings): void } {
  const colors = (o.palette ?? GIANT_PALETTES.jupiter).slice(0, 5).map((c) => new THREE.Color(c));
  while (colors.length < 5) colors.push(colors[colors.length - 1]!.clone());
  const storms = Array.from({ length: 4 }, (_, i) => o.storms?.[i]);
  const mat = new THREE.ShaderMaterial({
    uniforms: {
      uSun: { value: o.sun.clone().normalize() }, uSunColor: { value: new THREE.Color(o.sunColor ?? 0xffffff) }, uPal: { value: colors }, uBands: { value: o.bands ?? 9 }, uTurb: { value: o.turbulence ?? 0.7 },
      uHaze: { value: new THREE.Color(o.haze ?? 0xbfd4ff) }, uTime: { value: 0 }, uSeed: { value: o.seed ?? 1 },
      uStorm: { value: storms.map((s) => { const a = THREE.MathUtils.degToRad(s?.lat ?? 0); const b = THREE.MathUtils.degToRad(s?.lon ?? 0); return new THREE.Vector4(Math.cos(a) * Math.cos(b), Math.sin(a), Math.cos(a) * Math.sin(b), s?.size ?? 0); }) },
      uStormColor: { value: storms.map((s) => new THREE.Color(s?.color ?? 0xb5563a)) },
      uRing: { value: new THREE.Vector4(0, 0, 0, 0) }, uRingN: { value: new THREE.Vector3(0, 1, 0) }, uRingSeed: { value: 1 }, uCentre: { value: new THREE.Vector3() }, uRadius: { value: o.radius },
    },
    vertexShader: /* glsl */ `varying vec3 vP; varying vec3 vW; varying vec3 vN; void main() { vP = normalize(position); vec4 w = modelMatrix * vec4(position, 1.0); vW = w.xyz; vN = normalize(mat3(modelMatrix) * normal); gl_Position = projectionMatrix * viewMatrix * w; }`,
    fragmentShader: `precision highp float; ${NOISE} ${/* glsl */ `
uniform vec3 uSun, uSunColor, uHaze, uPal[5], uStormColor[4], uRingN, uCentre; uniform vec4 uStorm[4], uRing; uniform float uBands, uTurb, uTime, uSeed, uRadius, uRingSeed;
varying vec3 vP, vW, vN;
${RING_PROFILE()}
vec3 palette(float v) { v = clamp(v, 0.0, 1.0) * 4.0; int i = int(min(v, 3.999)); vec3 a = i == 0 ? uPal[0] : i == 1 ? uPal[1] : i == 2 ? uPal[2] : uPal[3]; vec3 b = i == 0 ? uPal[1] : i == 1 ? uPal[2] : i == 2 ? uPal[3] : uPal[4]; return mix(a, b, smoothstep(0.0, 1.0, fract(min(v, 3.999)))); }
vec3 spin(vec3 p, float a) { float c = cos(a), s = sin(a); return vec3(c * p.x + s * p.z, p.y, -s * p.x + c * p.z); }
void main() {
  vec3 p = vP; float lat = asin(clamp(p.y, -1.0, 1.0));
  // Storms turn the flow around them: rotate the lookup inside each oval, most at its rim.
  float eye = 0.0; vec3 eyeC = vec3(0.0); float rim = 0.0;
  for (int i = 0; i < 4; i++) {
    if (uStorm[i].w <= 0.0) continue;
    vec3 c = uStorm[i].xyz; vec3 d = p - c; vec3 e = normalize(cross(vec3(0.0, 1.0, 0.0), c)); vec3 n = cross(c, e);
    vec2 q = vec2(dot(d, e) * 0.55, dot(d, n)) / uStorm[i].w; float r = length(q);
    float w = exp(-r * r * 1.1);
    float a = 5.5 * w + uTime * 0.12 * w; vec2 q2 = mat2(cos(a), -sin(a), sin(a), cos(a)) * q;
    p = normalize(p + (e * (q2.x - q.x) / 0.55 + n * (q2.y - q.y)) * uStorm[i].w * smoothstep(2.6, 0.6, r));
    float k = smoothstep(1.05, 0.55, r); eye = max(eye, k); if (k > 0.0) eyeC = uStormColor[i];
    rim = max(rim, smoothstep(0.5, 0.95, r) * smoothstep(1.5, 1.0, r));
  }
  float la = p.y;
  // Zonal winds: neighbouring bands slide past each other, and shear tears their edges into curls.
  float wind = sin(la * uBands * 3.14159 + uSeed) * 0.5 + 0.35 * sin(la * uBands * 7.7 + uSeed * 2.0);
  vec3 q = spin(p, wind * 0.6 * uTurb + uTime * (0.02 + 0.012 * wind));
  vec3 s = vec3(q.x, q.y * 4.2, q.z);
  float w1 = fbm(s * 2.6 + uSeed * 3.1, 5) - 0.5;
  float w2 = fbm(s * 6.5 + vec3(w1 * 2.8, uTime * 0.01, uSeed), 6) - 0.5;
  float fine = fbm(vec3(q.x, q.y * 7.0, q.z) * 15.0 + vec3(w2 * 4.5, 0.0, w1 * 3.0), 6) - 0.5;
  float edge = 0.35 + 0.65 * pow(abs(cos(la * uBands * 3.14159 + uSeed)), 2.0);
  float y = la + (w1 * 0.05 + w2 * 0.035 * edge) * uTurb;
  float band = 0.5 + 0.5 * sin(y * uBands * 3.14159 * 1.0 + uSeed);
  band = mix(band, vnoise(vec3(y * uBands * 1.7, uSeed * 5.0, 0.5)), 0.55);
  float tone = band + (w2 * 0.42 + fine * 0.34) * uTurb;
  // Poles are darker and lose their bands to small vortices.
  float polar = smoothstep(0.72, 0.97, abs(la)); tone = mix(tone, 0.32 + (w2 + fine) * 0.7 * uTurb + 0.0, polar);
  vec3 c = palette(tone);
  c *= 0.93 + 0.28 * fine * uTurb + 0.07;
  c = mix(c, eyeC * (0.85 + 0.9 * (w2 + fine) + 0.15), eye * 0.86); c = mix(c, uPal[4], rim * 0.45);
  vec3 n = normalize(vN), v = normalize(cameraPosition - vW);
  float mu0 = dot(n, uSun), mu = max(dot(n, v), 0.0);
  // Deep haze: bright past the edge of day, and darker towards the limb (Minnaert, k = 0.85).
  float lit = pow(max(mu0 + 0.06, 0.0) / 1.06, 0.85) * pow(max(mu, 0.02), 0.85 - 1.0 + 0.32);
  vec3 col = c * uSunColor * lit;
  col *= mix(vec3(1.0), vec3(1.0, 0.72, 0.5), smoothstep(0.25, -0.02, mu0) * 0.6);
  if (uRing.w > 0.0 && mu0 > -0.05) {
    // The rings' shadow: where the ray to the sun crosses their plane.
    float dn = dot(uSun, uRingN); float t = dot(uCentre - vW, uRingN) / (abs(dn) < 1e-4 ? 1e-4 : dn);
    if (t > 0.0) { float r = length(vW + uSun * t - uCentre); col *= 1.0 - 0.92 * (1.0 - exp(-ringDepth(r, uRing.x, uRing.y, uRingSeed) * uRing.z / max(abs(dn), 0.05))); }
  }
  float air = pow(1.0 - mu, 4.0) * smoothstep(-0.12, 0.3, mu0);
  float behind = pow(max(dot(-v, uSun), 0.0), 3.0) * pow(1.0 - mu, 9.0) * smoothstep(-0.35, 0.02, mu0);
  gl_FragColor = vec4(col + uHaze * uSunColor * (air * 0.35 + behind * 5.0), 1.0);
}`}`,
  });
  const mesh = new THREE.Mesh(new THREE.SphereGeometry(o.radius, 192, 96), mat);
  mesh.name = 'giant'; mesh.scale.y = 0.95; // fast spin flattens giants
  return {
    mesh,
    update(t) { mat.uniforms.uTime!.value = t; mesh.getWorldPosition(mat.uniforms.uCentre!.value); },
    castOn(rings) {
      rings.shade(mesh, o.radius);
      const r = rings.options; mat.uniforms.uRing!.value.set(r.inner, r.outer, r.density ?? 1.6, 1); mat.uniforms.uRingSeed!.value = r.seed ?? 1;
      rings.mesh.updateWorldMatrix(true, false); mat.uniforms.uRingN!.value.set(0, 1, 0).transformDirection(rings.mesh.matrixWorld);
    },
  };
}

/** Ring material along the radius: broad regions, thousands of ringlets, and clean gaps. */
function RING_PROFILE(): string {
  return /* glsl */ `
float ringDepth(float r, float a, float b, float seed) {
  float x = (r - a) / (b - a); if (x <= 0.0 || x >= 1.0) return 0.0;
  float broad = mix(0.12, 1.0, smoothstep(0.16, 0.3, x)) * (1.0 - 0.45 * smoothstep(0.66, 0.72, x));
  float lets = 0.55 + 0.9 * vnoise(vec3(x * 34.0, seed * 3.0, 0.0)) * vnoise(vec3(x * 150.0, 7.0, seed)) + 0.55 * (vnoise(vec3(x * 620.0, seed, 2.0)) - 0.5);
  float gap = 1.0;
  gap *= 1.0 - 0.97 * smoothstep(0.022, 0.015, abs(x - 0.68)); gap *= 1.0 - 0.95 * smoothstep(0.005, 0.0025, abs(x - 0.9));
  gap *= 1.0 - 0.8 * smoothstep(0.006, 0.002, abs(x - 0.27));
  return max(0.0, broad * lets * gap) * smoothstep(0.0, 0.03, x) * smoothstep(1.0, 0.992, x);
}`;
}

export interface RingOptions3D { inner: number; outer: number; sun: THREE.Vector3; color?: THREE.ColorRepresentation; density?: number; sunColor?: THREE.ColorRepresentation; seed?: number }
export interface Rings { mesh: THREE.Mesh; options: RingOptions3D; shade(planet: THREE.Object3D, radius: number): void; update(t: number): void }

/** A ring system in its own XZ plane. Tilt the mesh, then call `giant.castOn(rings)` for both shadows. */
export function ringSystem(o: RingOptions3D): Rings {
  const mat = new THREE.ShaderMaterial({
    transparent: true, side: THREE.DoubleSide, depthWrite: false,
    uniforms: { uSun: { value: o.sun.clone().normalize() }, uSunColor: { value: new THREE.Color(o.sunColor ?? 0xffffff) }, uColor: { value: new THREE.Color(o.color ?? 0xd9c7a3) }, uA: { value: new THREE.Vector4(o.inner, o.outer, o.density ?? 1.6, o.seed ?? 1) }, uPlanet: { value: new THREE.Vector4(0, 0, 0, 0) } },
    vertexShader: /* glsl */ `varying vec3 vL; varying vec3 vW; varying vec3 vN; void main() { vL = position; vec4 w = modelMatrix * vec4(position, 1.0); vW = w.xyz; vN = normalize(mat3(modelMatrix) * vec3(0.0, 1.0, 0.0)); gl_Position = projectionMatrix * viewMatrix * w; }`,
    fragmentShader: `precision highp float; ${NOISE} ${RING_PROFILE()} ${/* glsl */ `
uniform vec3 uSun, uSunColor, uColor; uniform vec4 uA, uPlanet; varying vec3 vL, vW, vN;
void main() {
  float r = length(vL.xz); vec3 v = normalize(cameraPosition - vW); vec3 n = normalize(vN);
  // Average the profile over the pixel, or thin ringlets crawl.
  float w = fwidth(r) * 0.5, d = 0.0; for (int i = 0; i < 5; i++) d += ringDepth(r + w * (float(i) - 2.0) * 0.5, uA.x, uA.y, uA.w) / 5.0;
  if (d <= 0.0) discard;
  float tau = d * uA.z, mu = max(abs(dot(n, v)), 0.03), mu0 = max(abs(dot(n, uSun)), 0.03);
  float alpha = 1.0 - exp(-tau / mu);
  bool sameSide = dot(n, v) * dot(n, uSun) > 0.0;
  float ph = dot(v, uSun); // 1 when looking away from the sun
  // Lit side: light bounced back. Far side: light that got through, brightest where the ring is thin.
  float back = mu0 / (mu + mu0) * (1.0 - exp(-tau * (1.0 / mu + 1.0 / mu0)));
  float thru = abs(mu - mu0) < 1e-3 ? tau / mu * exp(-tau / mu) : mu0 / (mu0 - mu) * (exp(-tau / mu0) - exp(-tau / mu));
  float x = (r - uA.x) / (uA.y - uA.x);
  vec3 tint = mix(uColor * vec3(0.62, 0.55, 0.5), uColor, smoothstep(0.1, 0.4, x)) * (0.82 + 0.36 * vnoise(vec3(x * 60.0, uA.w, 1.0)));
  float dustG = pow(max(-ph, 0.0), 8.0) * 3.0; // fine dust flares when the sun is behind it
  vec3 c = tint * uSunColor * (sameSide ? back * (0.9 + 0.5 * pow(max(ph, 0.0), 24.0)) : max(thru, 0.0) * 0.75) * 1.5 + uSunColor * dustG * 0.12 * alpha;
  if (uPlanet.w > 0.0) {
    vec3 q = vW - uPlanet.xyz; float along = dot(q, uSun); float miss = length(q - uSun * along);
    if (along < 0.0) c *= smoothstep(0.985, 1.015, miss / uPlanet.w) * 0.985 + 0.015;
  }
  gl_FragColor = vec4(c / max(alpha, 1e-3) * alpha, alpha);
  gl_FragColor.rgb /= max(alpha, 1e-3);
}`}`,
  });
  const g = new THREE.RingGeometry(o.inner, o.outer, 256, 1); g.rotateX(-Math.PI / 2);
  const mesh = new THREE.Mesh(g, mat); mesh.name = 'rings'; mesh.renderOrder = 5;
  let planet: THREE.Object3D | null = null; const at = new THREE.Vector3();
  const self: Rings = { mesh, options: o, shade(p, radius) { planet = p; p.getWorldPosition(at); mat.uniforms.uPlanet!.value.set(at.x, at.y, at.z, radius); }, update() { if (planet) { planet.getWorldPosition(at); const u = mat.uniforms.uPlanet!.value as THREE.Vector4; u.set(at.x, at.y, at.z, u.w); } } };
  return self;
}

// ------------------------------------------------------------------------------------------ asteroids

export interface AsteroidOptions {
  count: number;
  /** Where rocks may be: a belt around y, or a box (half sizes). */
  belt?: { inner: number; outer: number; height: number };
  box?: [number, number, number];
  /** Smallest and largest radius. Small ones are far more common, as in nature. */
  size?: [number, number];
  color?: THREE.ColorRepresentation;
  /** Turns per second of the slowest and fastest. */
  tumble?: [number, number];
  /** Keep clear of a path: points and a radius nothing may enter. */
  clear?: { points: THREE.Vector3[]; radius: number };
  /** Shapes to choose from. Default 7. */
  shapes?: number;
  detail?: number;
  seed?: number;
}

function mulberry(seed: number): () => number {
  let a = seed >>> 0;
  return () => { a = (a + 0x6d2b79f5) >>> 0; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}

/** Smooth 3D noise in 0..1, the CPU twin of the shader's. */
function noise3(x: number, y: number, z: number, seed: number): number {
  const [i, j, k] = [Math.floor(x), Math.floor(y), Math.floor(z)]; const f = (t: number) => t * t * t * (t * (t * 6 - 15) + 10); const [u, v, w] = [f(x - i), f(y - j), f(z - k)];
  const h = (a: number, b: number, c: number) => { let n = Math.imul(i + a, 374761393) ^ Math.imul(j + b, 668265263) ^ Math.imul(k + c, 1274126177) ^ Math.imul(seed, 1442695040); n = Math.imul(n ^ (n >>> 13), 1103515245); return ((n ^ (n >>> 16)) >>> 0) / 4294967296; };
  const mix = (a: number, b: number, t: number) => a + (b - a) * t;
  return mix(mix(mix(h(0, 0, 0), h(1, 0, 0), u), mix(h(0, 1, 0), h(1, 1, 0), u), v), mix(mix(h(0, 0, 1), h(1, 0, 1), u), mix(h(0, 1, 1), h(1, 1, 1), u), v), w);
}

/** One rock: a lumpy body cut by a few flat breaks, then craters with raised rims. Radius about 1. */
export function asteroidGeometry(seed = 1, detail = 5): THREE.BufferGeometry {
  const rnd = mulberry(seed * 7919 + 13);
  const dir = () => { const z = rnd() * 2 - 1; const a = rnd() * Math.PI * 2; const s = Math.sqrt(1 - z * z); return new THREE.Vector3(s * Math.cos(a), z, s * Math.sin(a)); };
  const lumps = Array.from({ length: 9 }, (_, i) => ({ d: dir(), k: (rnd() - 0.42) * (i < 4 ? 0.5 : 0.22), w: i < 4 ? 1.6 : 5 }));
  const cuts = Array.from({ length: 5 }, () => ({ d: dir(), at: 0.72 + rnd() * 0.25 }));
  const pits = Array.from({ length: 34 }, (_, i) => ({ d: dir(), r: 0.6 * (i + 1.5) ** -0.62 * (0.7 + rnd() * 0.6) }));
  const stretch = new THREE.Vector3(1.25 + rnd() * 0.4, 0.75 + rnd() * 0.25, 0.8 + rnd() * 0.3);
  const g = new THREE.IcosahedronGeometry(1, 2 ** detail - 1); const p = g.getAttribute('position') as THREE.BufferAttribute; const v = new THREE.Vector3();
  for (let i = 0; i < p.count; i++) {
    v.fromBufferAttribute(p, i).normalize(); let r = 1;
    for (const l of lumps) r += l.k * Math.exp((v.dot(l.d) - 1) * l.w);
    for (const c of cuts) { const h = v.dot(c.d) * r; if (h > c.at) r -= (h - c.at) * 0.85; }
    let pit = 0; let rim = 0;
    for (const c of pits) {
      const x = Math.acos(Math.min(1, v.dot(c.d))) / c.r;
      if (x < 1) pit = Math.min(pit, -0.34 * c.r * (1 - x * x)); if (x < 1.6) rim = Math.max(rim, c.r * 0.07 * (x < 1 ? x ** 6 : ((1.6 - x) / 0.6) ** 2));
    }
    r += pit + rim;
    // Broken rock: soft lumps, then creases that get finer and shallower.
    r += 0.34 * (noise3(v.x * 1.7, v.y * 1.7, v.z * 1.7, seed) - 0.5);
    for (let o = 0, q = 3.1, h = 0.085; o < 5; o++, q *= 2.1, h *= 0.47) r -= h * Math.abs(2 * noise3(v.x * q + o * 9, v.y * q, v.z * q, seed + o) - 1);
    p.setXYZ(i, v.x * r * stretch.x, v.y * r * stretch.y, v.z * r * stretch.z);
  }
  // Shared corners get one normal, so the surface shades smoothly.
  const n = g.getAttribute('normal') as THREE.BufferAttribute; g.computeVertexNormals();
  const sum = new Map<string, THREE.Vector3>(); const key = (i: number) => `${p.getX(i).toFixed(4)},${p.getY(i).toFixed(4)},${p.getZ(i).toFixed(4)}`;
  for (let i = 0; i < p.count; i++) { const k = key(i); (sum.get(k) ?? sum.set(k, new THREE.Vector3()).get(k)!).add(v.fromBufferAttribute(n, i)); }
  for (let i = 0; i < p.count; i++) { v.copy(sum.get(key(i))!).normalize(); n.setXYZ(i, v.x, v.y, v.z); }
  return g;
}

/** A field of tumbling rocks in a handful of draw calls. */
export function asteroidField(o: AsteroidOptions): { group: THREE.Group; material: THREE.MeshStandardMaterial; update(t: number): void; rocks: Array<{ position: THREE.Vector3; radius: number }> } {
  const rnd = mulberry(o.seed ?? 1); const shapes = o.shapes ?? 7; const [lo, hi] = o.size ?? [0.2, 4]; const [slow, fast] = o.tumble ?? [0.004, 0.05];
  const group = new THREE.Group(); group.name = 'asteroids';
  type Rock = { position: THREE.Vector3; radius: number; axis: THREE.Vector3; turn: number; from: THREE.Quaternion; tone: number };
  const sets: Rock[][] = Array.from({ length: shapes }, () => []); const all: Rock[] = [];
  const REACH = 1.7; const cell = hi * 2 * REACH; const grid = new Map<string, Rock[]>();
  const close = (p: THREE.Vector3, r: number) => { const c = o.clear; if (!c) return false; for (let i = 0; i < c.points.length - 1; i++) { if (new THREE.Line3(c.points[i]!, c.points[i + 1]!).closestPointToPoint(p, true, new THREE.Vector3()).distanceTo(p) < c.radius + r * REACH) return true; } return false; };
  for (let i = 0, tries = 0; i < o.count && tries < o.count * 20; tries++) {
    // Collisions grind rocks into a power law: numbers fall with the 2.5th power of size.
    const u = rnd(); const radius = (lo ** -2.5 + u * (hi ** -2.5 - lo ** -2.5)) ** (-1 / 2.5);
    const p = new THREE.Vector3();
    if (o.belt) { const a = rnd() * Math.PI * 2; const r = Math.sqrt(o.belt.inner ** 2 + rnd() * (o.belt.outer ** 2 - o.belt.inner ** 2)); p.set(Math.cos(a) * r, (rnd() + rnd() - 1) * o.belt.height, Math.sin(a) * r); }
    else { const b = o.box ?? [100, 40, 100]; p.set((rnd() * 2 - 1) * b[0], (rnd() * 2 - 1) * b[1], (rnd() * 2 - 1) * b[2]); }
    if (close(p, radius)) continue;
    const at = [p.x, p.y, p.z].map((c) => Math.floor(c / cell)) as [number, number, number]; let hit = false;
    for (let x = -1; x <= 1 && !hit; x++) for (let y = -1; y <= 1 && !hit; y++) for (let z = -1; z <= 1 && !hit; z++) hit = (grid.get(`${at[0] + x},${at[1] + y},${at[2] + z}`) ?? []).some((r) => r.position.distanceTo(p) < (r.radius + radius) * REACH);
    if (hit) continue;
    const z = rnd() * 2 - 1; const a = rnd() * Math.PI * 2; const s = Math.sqrt(1 - z * z);
    const rock: Rock = { position: p, radius, axis: new THREE.Vector3(s * Math.cos(a), z, s * Math.sin(a)), turn: (slow + (fast - slow) * rnd()) * Math.min(1, 1.5 * (lo / radius) ** 0.3) * Math.PI * 2, from: new THREE.Quaternion().setFromEuler(new THREE.Euler(rnd() * 6.3, rnd() * 6.3, rnd() * 6.3)), tone: 0.7 + rnd() * 0.6 };
    sets[Math.floor(rnd() * shapes)]!.push(rock); all.push(rock); i++;
    const k = at.join(','); (grid.get(k) ?? grid.set(k, []).get(k)!).push(rock);
  }
  const mat = new THREE.MeshStandardMaterial({ color: o.color ?? 0x7d746a, roughness: 0.95, metalness: 0 });
  // Fine surface grain in the shader, so rocks passing the lens do not look moulded.
  mat.onBeforeCompile = (s) => {
    s.vertexShader = s.vertexShader.replace('#include <common>', '#include <common>\nvarying vec3 vRock; varying mat3 vRockM;').replace('#include <begin_vertex>', '#include <begin_vertex>\nvRock = position; \n#ifdef USE_INSTANCING\nvRockM = normalMatrix * mat3(instanceMatrix);\n#else\nvRockM = normalMatrix;\n#endif\n');
    s.fragmentShader = s.fragmentShader.replace('#include <common>', `#include <common>\nvarying vec3 vRock; varying mat3 vRockM; ${NOISE}`)
      .replace('#include <color_fragment>', '#include <color_fragment>\n{ float g = fbm(vRock * 9.0, 7), b = fbm(vRock * 2.2 + 5.0, 4); diffuseColor.rgb *= (0.3 + 1.4 * g) * (0.55 + 0.9 * smoothstep(0.35, 0.65, b)) * mix(vec3(0.86, 0.9, 1.0), vec3(1.15, 1.0, 0.84), smoothstep(0.35, 0.65, fbm(vRock * 1.3 + 11.0, 3))); }')
      .replace('#include <normal_fragment_maps>', '#include <normal_fragment_maps>\n{ float e = 0.012; vec3 q = vRock * 26.0; float h = fbm(q, 5); vec3 d = vec3(fbm(q + vec3(e * 26.0, 0.0, 0.0), 5), fbm(q + vec3(0.0, e * 26.0, 0.0), 5), fbm(q + vec3(0.0, 0.0, e * 26.0), 5)) - h; vec3 dv = vRockM * d; dv /= max(length(vRockM[0]), 1e-6); normal = normalize(normal - 2.4 * (dv - normal * dot(dv, normal))); }');
  };
  const meshes = sets.map((rocks, i) => {
    const m = new THREE.InstancedMesh(asteroidGeometry((o.seed ?? 1) * 31 + i, o.detail ?? 5), mat, Math.max(1, rocks.length));
    m.count = rocks.length; m.name = `asteroids_${i}`; m.castShadow = m.receiveShadow = true; m.frustumCulled = false; rocks.forEach((r, k) => m.setColorAt(k, new THREE.Color(r.tone, r.tone, r.tone))); group.add(m); return m;
  });
  const q = new THREE.Quaternion(); const mtx = new THREE.Matrix4(); const sc = new THREE.Vector3();
  const update = (t: number) => meshes.forEach((m, i) => { sets[i]!.forEach((r, k) => { q.setFromAxisAngle(r.axis, r.turn * t).multiply(r.from); m.setMatrixAt(k, mtx.compose(r.position, q, sc.setScalar(r.radius))); }); m.instanceMatrix.needsUpdate = true; });
  update(0);
  return { group, material: mat, update, rocks: all };
}

// -------------------------------------------------------------------------------------------- nebula

export interface NebulaOptions {
  /** Half size of the cloud, scene units. */
  size: number;
  /** Glow of the thin hot gas and of the dense edges, and the dust's own colour. */
  hot?: THREE.ColorRepresentation; edge?: THREE.ColorRepresentation; dust?: THREE.ColorRepresentation;
  /** Young stars that light it, positions in -1..1 of the cloud. */
  stars?: Array<[number, number, number]>;
  density?: number; brightness?: number; steps?: number; seed?: number;
}

/** An emission nebula: glowing gas around young stars, carved into pillars and filaments by dust. */
export function nebula(o: NebulaOptions): { mesh: THREE.Mesh; update(t: number, sample?: number): void } {
  const stars = (o.stars ?? [[0.05, 0.12, 0], [-0.25, -0.05, 0.2]]).slice(0, 4); while (stars.length < 4) stars.push([9, 9, 9]);
  const mat = new THREE.ShaderMaterial({
    transparent: true, depthWrite: false, side: THREE.BackSide, blending: THREE.CustomBlending, blendSrc: THREE.OneFactor, blendDst: THREE.OneMinusSrcAlphaFactor,
    uniforms: { uEye: { value: new THREE.Vector3() }, uHot: { value: new THREE.Color(o.hot ?? 0x3fb8c8) }, uEdge: { value: new THREE.Color(o.edge ?? 0xff5a4a) }, uDust: { value: new THREE.Color(o.dust ?? 0x5a3524) }, uStars: { value: stars.map((s) => new THREE.Vector3(...s)) }, uD: { value: new THREE.Vector4(o.density ?? 1, o.brightness ?? 1, o.seed ?? 1, 0) }, uSteps: { value: o.steps ?? 88 }, uJ: { value: 0 } },
    vertexShader: /* glsl */ `varying vec3 vP; varying vec3 vEye; void main() { vP = position; vEye = (inverse(modelMatrix) * vec4(cameraPosition, 1.0)).xyz; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`,
    fragmentShader: `precision highp float; ${NOISE} ${/* glsl */ `
uniform vec3 uHot, uEdge, uDust, uStars[4]; uniform vec4 uD; uniform int uSteps; uniform float uJ; varying vec3 vP, vEye;
/** x: thin gas, y: dust. */
vec2 gas(vec3 p) {
  float r = length(p); if (r > 1.0) return vec2(0.0);
  vec3 q = p * 2.1 + uD.z * 5.3; vec3 w = vec3(fbm(q, 4), fbm(q + 7.1, 4), fbm(q + 13.7, 4)) - 0.5;
  float body = fbm(q * 1.3 + w * 2.6, 6) - 0.5; float fil = ridge(q * 1.15 + w * 2.2, 7);
  float edge = (1.0 - smoothstep(0.34, 0.84, r + body * 1.5 + w.x * 1.1)) * smoothstep(1.0, 0.7, r);
  if (edge <= 0.0) return vec2(0.0);
  // The stars have blown a cavity: gas piles up on its wall, and dust survives in pillars that point in.
  float cav = 9.0; for (int i = 0; i < 4; i++) cav = min(cav, length(p - uStars[i])); cav += body * 0.9;
  float wall = exp(-pow((cav - 0.42) / 0.2, 2.0));
  float dust = smoothstep(0.5, 0.74, fil * 0.85 + body * 1.5 + 0.2 * wall) * smoothstep(0.12, 0.36, cav) * edge;
  return vec2((0.06 + 1.5 * fil * fil + 0.9 * max(body + 0.12, 0.0)) * edge * (0.35 + 0.9 * wall), dust);
}
void main() {
  vec3 rd = normalize(vP - vEye); vec3 inv = 1.0 / rd; vec3 a = (-1.0 - vEye) * inv, b = (1.0 - vEye) * inv; vec3 lo = min(a, b), hi = max(a, b);
  float t0 = max(max(lo.x, lo.y), max(lo.z, 0.0)), t1 = min(hi.x, min(hi.y, hi.z)); if (t1 <= t0) discard;
  float n = float(uSteps), dt = (t1 - t0) / n; float t = t0 + dt * fract(h13(vec3(gl_FragCoord.xy, 3.0)) + uJ);
  vec3 sum = vec3(0.0), through = vec3(1.0);
  for (int i = 0; i < 160; i++) {
    if (i >= uSteps || through.g < 0.01) break;
    vec3 p = vEye + rd * t; vec2 g = gas(p);
    if (g.x + g.y > 0.003) {
      float ion = 0.0, shine = 0.0;
      for (int k = 0; k < 4; k++) {
        vec3 d = uStars[k] - p; float r2 = dot(d, d); if (r2 > 20.0) continue;
        // Two short looks towards the star: is there dust in the way?
        float block = gas(p + d * 0.1).y + gas(p + d * 0.32).y;
        float lit = exp(-block * 2.2 * uD.x); ion += lit / (1.0 + 11.0 * r2); shine += lit / (0.08 + r2);
      }
      // Oxygen glows blue-green near the stars, hydrogen red further out; the skin of a dust pillar facing a star burns brightest.
      vec3 glowC = mix(uEdge, uHot, smoothstep(0.22, 0.6, ion)) * g.x * (0.05 + ion) * 3.2;
      float skin = g.y * (1.0 - g.y) * 4.0;
      glowC += mix(uEdge, vec3(1.0, 0.62, 0.32), 0.55) * skin * shine * 0.22;
      glowC += uDust * g.y * shine * 0.12;
      vec3 ext = vec3(0.7, 1.0, 1.35) * (g.y * 16.0 + g.x * 0.3) * uD.x; vec3 s = exp(-ext * dt);
      sum += through * glowC * uD.y * dt * 2.2 * (0.4 + 0.6 * s); through *= s;
    }
    for (int k = 0; k < 4; k++) { float ts = dot(uStars[k] - vEye, rd); if (ts > t && ts <= t + dt) { float m = length(vEye + rd * ts - uStars[k]) / ts; sum += through * vec3(0.8, 0.9, 1.0) * uD.y * (9.0 * exp(-m * m * 9e5) + 0.00002 / (m * m + 2e-5)); } }
    t += dt;
  }
  gl_FragColor = vec4(sum, 1.0 - dot(through, vec3(0.33)));
}`}`,
  });
  const mesh = new THREE.Mesh(new THREE.BoxGeometry(2, 2, 2), mat); mesh.scale.setScalar(o.size); mesh.name = 'nebula'; mesh.renderOrder = -10;
  mesh.userData.kinemaVfx = { group: 'space', layer: 'volume' };
  return { mesh, update(_t, sample = 0) { mat.uniforms.uJ!.value = (Math.max(0, sample) * 0.6180339887498949) % 1; } };
}

// ---------------------------------------------------------------------------------------- black hole

export interface BlackHoleOptions {
  /** Radius of the event horizon, scene units. */
  radius: number;
  /** Bright ring of falling gas: inner and outer edge in horizon radii (3 is the closest stable orbit). */
  disc?: false | { inner?: number; outer?: number; kelvin?: number; brightness?: number };
  stars?: StarOptions;
  /** Slow the disc's turning for a grander scale. */
  speed?: number;
  steps?: number; seed?: number;
}

/**
 * A black hole that really bends light: every pixel's ray is followed through curved space (Schwarzschild
 * null geodesics), so the far side of the disc shows above and below the shadow, stars smear into arcs,
 * and the side of the disc coming towards the camera is brighter and bluer.
 */
export function blackHole(o: BlackHoleOptions): { mesh: THREE.Mesh; update(t: number): void } {
  const REACH = 26;
  const d = o.disc || {};
  const mat = new THREE.ShaderMaterial({
    side: THREE.BackSide, depthWrite: false, transparent: false,
    uniforms: { ...starUniforms(o.stars), uTurn: { value: new THREE.Matrix3() }, uEye: { value: new THREE.Vector3() }, uDisc: { value: o.disc === false ? new THREE.Vector4(1, 0, 1, 0) : new THREE.Vector4(d.inner ?? 3, d.outer ?? 13, d.kelvin ?? 6200, d.brightness ?? 1) }, uTime: { value: 0 }, uSeed: { value: o.seed ?? 1 }, uSteps: { value: o.steps ?? 320 } },
    vertexShader: /* glsl */ `varying vec3 vP; varying vec3 vEye; void main() { vP = position; vEye = (inverse(modelMatrix) * vec4(cameraPosition, 1.0)).xyz; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`,
    fragmentShader: `precision highp float; ${NOISE} ${STARS} ${/* glsl */ `
uniform mat3 uTurn; uniform vec4 uDisc; uniform float uTime, uSeed; uniform int uSteps; varying vec3 vP, vEye;
vec4 discAt(vec3 p, vec3 dir) {
  float r = length(p.xz); if (r < uDisc.x || r > uDisc.y) return vec4(0.0);
  float a = atan(p.z, p.x), om = pow(r, -1.5) * 0.7071;
  // Gas shears into streaks: inner orbits lap outer ones. Two copies cross-fade so it never winds up.
  float turb = 0.0;
  for (int k = 0; k < 2; k++) {
    float cyc = uTime / 60.0 + float(k) * 0.5, age = fract(cyc) * 60.0, w = 1.0 - abs(2.0 * fract(cyc) - 1.0);
    float b = a - om * age - float(k) * 1.7; vec3 q = vec3(cos(b), sin(b), 0.0) * (1.6 + r * 0.22);
    turb += w * (0.62 * fbm(vec3(q.xy * 1.3, r * 1.55 + uSeed), 6) + 0.38 * ridge(vec3(q.xy * 0.7, r * 3.4 + uSeed * 2.0), 5));
  }
  float x = uDisc.x / r;
  // Thin-disc temperature: zero at the inner edge, a peak just outside it, then falling away.
  float temp = uDisc.z * 1.9 * pow(x, 0.75) * pow(max(1.0 - sqrt(x), 0.0), 0.25);
  // Shift from orbital speed towards or away from us, and from climbing out of the well.
  float v = sqrt(0.5 / max(r - 1.0, 0.6)); vec3 along = normalize(vec3(-p.z, 0.0, p.x));
  float g = sqrt(max(1.0 - 1.0 / r, 0.0)) * sqrt(1.0 - v * v) / (1.0 + v * dot(along, dir));
  float gas = smoothstep(0.22, 0.75, turb) * smoothstep(uDisc.x, uDisc.x * 1.12, r) * smoothstep(uDisc.y, uDisc.y * 0.55, r);
  float bright = pow(temp / uDisc.z, 4.0) * pow(g, 3.4) * uDisc.w * 7.0;
  return vec4(glow(temp * g) * bright * (0.35 + 1.5 * gas), clamp(gas * 1.25 + 0.12 * smoothstep(uDisc.y, uDisc.x, r), 0.0, 0.96));
}
void main() {
  // Units: horizon radius 1, hole at the origin, disc in y = 0.
  vec3 p = vEye, d = normalize(vP - vEye);
  float b = dot(p, d), c = dot(p, p) - ${(REACH * REACH).toFixed(1)}; if (c > 0.0) { float q = b * b - c; if (q < 0.0) { gl_FragColor = vec4(starsAt(uTurn * d), 1.0); return; } p += d * max(0.0, -b - sqrt(q)); }
  vec3 h = cross(p, d); float h2 = dot(h, h); vec3 sum = vec3(0.0); float through = 1.0; bool lost = h2 == 0.0;
  for (int i = 0; i < 700; i++) {
    if (i >= uSteps) break;
    float r2 = dot(p, p), r = sqrt(r2); if (r < 1.0) { lost = true; break; } if (r > ${(REACH + 0.5).toFixed(1)} && dot(p, d) > 0.0) break;
    // Smaller steps where space bends hard, and near the disc's plane so its edge stays crisp.
    float dt = clamp(0.045 * r * smoothstep(0.7, 3.5, r) + 0.02, 0.02, 1.4); if (abs(p.y) < 0.6 && r < uDisc.y + 1.0) dt = min(dt, max(0.06, abs(p.y) * 0.7 + 0.05 * r));
    vec3 acc = -1.5 * h2 * p / (r2 * r2 * r); vec3 dm = d + acc * dt * 0.5; vec3 np = p + dm * dt; float nr = length(np); vec3 nd = dm - 1.5 * h2 * np / (nr * nr * nr * nr * nr) * dt * 0.5;
    if (p.y * np.y < 0.0) { float k = p.y / (p.y - np.y); vec4 s = discAt(mix(p, np, k), normalize(mix(d, nd, k))); sum += through * s.rgb * s.a; through *= 1.0 - s.a; if (through < 0.01) break; }
    p = np; d = nd;
  }
  if (!lost) sum += through * starsAt(uTurn * normalize(d));
  gl_FragColor = vec4(min(sum, vec3(200.0)), 1.0);
}`}`,
  });
  const mesh = new THREE.Mesh(new THREE.SphereGeometry(REACH + 1, 48, 24), mat); mesh.scale.setScalar(o.radius); mesh.name = 'black_hole'; mesh.renderOrder = -900; mesh.frustumCulled = false;
  return { mesh, update(t) { mat.uniforms.uTime!.value = t * (o.speed ?? 1); mesh.updateWorldMatrix(true, false); (mat.uniforms.uTurn!.value as THREE.Matrix3).setFromMatrix4(new THREE.Matrix4().extractRotation(mesh.matrixWorld)); } };
}
