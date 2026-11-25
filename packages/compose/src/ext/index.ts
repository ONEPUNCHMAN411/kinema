/**
 * Kinema extensions, compose side (Workstream R1, API version 1).
 *
 * An extension adds one capability Kinema lacks (a material, a deformer, a camera rig, a transition,
 * a finishing pass ...) without touching the core. It lives in its own folder with a
 * `kinema-ext.json` manifest (checked and trusted by `kin ext`), an entry module that calls
 * `defineExtension`, its tests, a look test and a skill that teaches agents to use it.
 *
 * The contract every kind shares: a **pure function of its parameters, the frame context and a seed**.
 * No clocks, no Math.random, no network: the same inputs give the same output on every machine, so
 * bakes stay content-addressed and `kin ext test` can prove determinism by running things twice.
 *
 * Films use an extension by importing its entry module (which registers it) and asking the registry
 * for it by id, so an agent can write a new tool and use it in the same session.
 */
import type * as THREE from 'three';
import { KinemaComposeError } from '../errors.ts';

export const EXT_API_VERSION = 1;

/** Per-call context handed to time-dependent contributions. */
export interface ExtContext {
  /** Seconds since the start of the composition. */
  t: number;
  frame: number;
  fps: number;
  /** A seed for any variation; derive randomness from it (see `hashRandom`), never from Math.random. */
  seed: number;
}

/** A parameter declaration, mirrored in the manifest so agents and `kin ext` can read it without running code. */
export type ParamSpec =
  | { type: 'number'; default: number; min?: number; max?: number; description?: string }
  | { type: 'boolean'; default: boolean; description?: string }
  | { type: 'color'; default: string; description?: string }
  | { type: 'string'; default: string; options?: string[]; description?: string }
  | { type: 'vec3'; default: [number, number, number]; description?: string };

export type Params = Record<string, unknown>;

export interface CameraPose {
  position: [number, number, number];
  target: [number, number, number];
  up?: [number, number, number];
  /** Vertical field of view in degrees. */
  fov?: number;
  /** Roll around the view axis in degrees. */
  roll?: number;
}

export interface FinishPass {
  /** GLSL body of `vec4 finish(vec4 color, vec2 uv)`; `color` is linear HDR. */
  glsl: string;
  /** Uniform values (numbers, vec arrays) the GLSL reads by name. */
  uniforms: Record<string, number | number[]>;
}

export interface TransitionState {
  /** Opacity of the outgoing shot, 0-1. */
  outgoing: number;
  /** Opacity of the incoming shot, 0-1. */
  incoming: number;
  /** Optional screen-space offset of the incoming shot in frame widths/heights. */
  offset?: [number, number];
  /** Optional blur strength 0-1 applied during the join. */
  blur?: number;
}

/** What each kind of extension provides. One extension provides exactly one kind. */
export interface Contracts {
  material: (params: Params) => THREE.Material;
  geometry: (params: Params) => THREE.BufferGeometry;
  /** Deform positions (xyz triples) in place. */
  deformer: (positions: Float32Array, params: Params, ctx: ExtContext) => void;
  /** A scalar field in [0, 1] at a world position. */
  field: (p: [number, number, number], params: Params, ctx: ExtContext) => number;
  /** Change one copy of a cloner: position, rotation (radians), scale, colour, visibility, time offset. */
  effect: (copy: CopyState, params: Params, ctx: ExtContext) => CopyState;
  /** Update one particle in place over `dt` seconds. */
  'particle-behaviour': (p: ParticleState, params: Params, ctx: ExtContext, dt: number) => void;
  'finish-pass': (params: Params, ctx: ExtContext) => FinishPass;
  'camera-rig': (params: Params, ctx: ExtContext) => CameraPose;
  /** Animate a value: return the animated value given the keyed base value. */
  animator: (base: number, params: Params, ctx: ExtContext) => number;
  /** A transition at `progress` 0-1 through the join. */
  transition: (progress: number, params: Params, ctx: ExtContext) => TransitionState;
  /** Process mono samples; return a new buffer of the same length. */
  audio: (samples: Float32Array, sampleRate: number, params: Params) => Float32Array;
}

export type ComposeKind = keyof Contracts;

/** Kinds that run outside the browser; declared in the manifest only, run by `kin`. */
export const EXTERNAL_KINDS = ['check', 'verb', 'blender-op', 'skill-pack'] as const;
export type ExternalKind = (typeof EXTERNAL_KINDS)[number];
export type ExtensionKind = ComposeKind | ExternalKind;

export const COMPOSE_KINDS: readonly ComposeKind[] = [
  'material',
  'geometry',
  'deformer',
  'field',
  'effect',
  'particle-behaviour',
  'finish-pass',
  'camera-rig',
  'animator',
  'transition',
  'audio',
];

export interface CopyState {
  index: number;
  position: [number, number, number];
  rotation: [number, number, number];
  scale: [number, number, number];
  color: [number, number, number];
  visible: boolean;
  /** Seconds added to this copy's local time. */
  timeOffset: number;
}

export interface ParticleState {
  id: number;
  age: number;
  life: number;
  position: [number, number, number];
  velocity: [number, number, number];
  size: number;
  color: [number, number, number];
  alive: boolean;
}

export interface ExtensionDefinition<K extends ComposeKind> {
  /** Reverse-domain id, lower case: `kinema.wobble`, `owner.neon-tube`. Must match the manifest. */
  id: string;
  version: string;
  api: typeof EXT_API_VERSION;
  kind: K;
  /** Short human name. Kinema's own words; never another product's name. */
  name: string;
  params: Record<string, ParamSpec>;
  run: Contracts[K];
}

export interface Extension<K extends ComposeKind = ComposeKind> extends ExtensionDefinition<K> {
  /** Fill missing params with their defaults and clamp numbers to [min, max]. */
  resolve(params?: Params): Params;
}

const ID = /^[a-z0-9]+(\.[a-z0-9][a-z0-9-]*)+$/;
const SEMVER = /^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/;

function bad(message: string, details: Record<string, unknown>): KinemaComposeError {
  return new KinemaComposeError('EXTENSION_INVALID', message, { details, hint: 'see docs/UPGRADE-PLAN.md Workstream R' });
}

/** Validate and wrap an extension. Throws EXTENSION_INVALID on a malformed definition. */
export function defineExtension<K extends ComposeKind>(def: ExtensionDefinition<K>): Extension<K> {
  if (!ID.test(def.id)) throw bad(`extension id "${def.id}" must be reverse-domain lower case, e.g. "owner.neon-tube"`, { id: def.id });
  if (!SEMVER.test(def.version)) throw bad(`extension ${def.id}: version "${def.version}" is not semver`, { id: def.id });
  if (def.api !== EXT_API_VERSION) throw bad(`extension ${def.id} targets API ${String(def.api)}, this Kinema speaks ${EXT_API_VERSION}`, { id: def.id });
  if (!COMPOSE_KINDS.includes(def.kind)) throw bad(`extension ${def.id}: unknown kind "${String(def.kind)}"`, { id: def.id, kinds: COMPOSE_KINDS });
  if (typeof def.run !== 'function') throw bad(`extension ${def.id}: run must be a function`, { id: def.id });
  for (const [name, spec] of Object.entries(def.params)) {
    if (spec.type === 'number' && spec.min !== undefined && spec.max !== undefined && spec.min > spec.max) {
      throw bad(`extension ${def.id}: param ${name} has min > max`, { id: def.id, param: name });
    }
  }
  const resolve = (params: Params = {}): Params => {
    const out: Params = {};
    for (const [name, spec] of Object.entries(def.params)) {
      let v = params[name] ?? spec.default;
      if (spec.type === 'number') {
        const n = Number(v);
        if (!Number.isFinite(n)) throw bad(`extension ${def.id}: param ${name} must be a number`, { id: def.id, param: name, value: v });
        v = Math.min(spec.max ?? Infinity, Math.max(spec.min ?? -Infinity, n));
      }
      out[name] = v;
    }
    for (const name of Object.keys(params)) {
      if (!(name in def.params)) throw bad(`extension ${def.id} has no param "${name}"`, { id: def.id, param: name, known: Object.keys(def.params) });
    }
    return out;
  };
  return { ...def, resolve };
}

// ---------------------------------------------------------------------------------------------
// Registry

const registry = new Map<string, Extension>();

/** Register an extension (its entry module does this on import). Re-registering the same id and version is a no-op. */
export function registerExtension<K extends ComposeKind>(ext: Extension<K>): Extension<K> {
  const prev = registry.get(ext.id);
  if (prev !== undefined && prev.version !== ext.version) {
    throw bad(`extension ${ext.id} is already registered at ${prev.version}; cannot also load ${ext.version}`, { id: ext.id });
  }
  registry.set(ext.id, ext as unknown as Extension);
  return ext;
}

/** The registered extension with this id, checked to be of `kind`. */
export function getExtension<K extends ComposeKind>(id: string, kind: K): Extension<K> {
  const ext = registry.get(id);
  if (ext === undefined) {
    throw bad(`no extension "${id}" is registered; import its entry module first`, { id, registered: [...registry.keys()] });
  }
  if (ext.kind !== kind) throw bad(`extension ${id} is a ${ext.kind}, not a ${kind}`, { id, kind: ext.kind, wanted: kind });
  return ext as unknown as Extension<K>;
}

export function listExtensions(): Array<{ id: string; version: string; kind: ComposeKind; name: string }> {
  return [...registry.values()].map((e) => ({ id: e.id, version: e.version, kind: e.kind, name: e.name }));
}

/** Test helper: forget every registration. */
export function clearExtensions(): void {
  registry.clear();
}

// ---------------------------------------------------------------------------------------------
// Determinism helpers for extension authors

/** A deterministic value in [0, 1) from integers (seed, index, channel). Mulberry-style integer hash. */
export function hashRandom(seed: number, index: number, channel = 0): number {
  let h = (Math.imul(seed | 0, 0x9e3779b1) ^ Math.imul(index | 0, 0x85ebca77) ^ Math.imul(channel | 0, 0xc2b2ae3d)) >>> 0;
  h = Math.imul(h ^ (h >>> 16), 0x7feb352d) >>> 0;
  h = Math.imul(h ^ (h >>> 15), 0x846ca68b) >>> 0;
  h = (h ^ (h >>> 16)) >>> 0;
  return h / 4294967296;
}
