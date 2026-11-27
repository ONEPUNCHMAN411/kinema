/**
 * Figures (step 14: J, L3; the video teardown's skinned-playback and action-strip ideas). Kinema's own
 * code over three.js skinning.
 *
 * - `Figure`: a rigged glTF (any number of clones) whose clips are laid on the timeline as action
 *   strips (start, end, speed, loop, crossfades), sampled as a pure function of time, so any frame
 *   renders alone. Root motion is kept or removed (`rootMotion: 'in-place'`).
 * - `twoBoneIK`: places a chain end (a foot on its mark, a hand on a drum) with an analytic two-bone
 *   solve and a pole for the bend direction; used for posing over or instead of clips.
 * - Records for the motion manifest (`coverage[].figures`): foot and hip positions, the figure's own
 *   travel, and folded joints, for FOOT-SLIDE (planted feet that skate), ROOT-DOUBLE (root motion
 *   applied twice) and JOINT-LIMIT (a knee or elbow folded past what a body can do).
 */
import * as THREE from 'three';
import { clone as cloneSkinned } from 'three/examples/jsm/utils/SkeletonUtils.js';

export interface ActionStrip {
  clip: string;
  /** Timeline seconds the strip starts and ends (default: the clip's length, or forever when looping). */
  start: number;
  end?: number;
  /** Seconds into the clip at the strip's start, and playback rate. */
  offset?: number;
  speed?: number;
  loop?: boolean;
  /** Crossfade in and out, seconds (a fade-in overlaps the previous strip's fade-out). */
  fadeIn?: number;
  fadeOut?: number;
  /** Mix weight (several strips may play at once, as layers). */
  weight?: number;
}

export interface FigureOptions {
  name?: string;
  /** 'keep' plays the clips' own travel; 'in-place' pins the hips over their rest spot (horizontally). */
  rootMotion?: 'keep' | 'in-place';
  /** Bone names (regexes) for the hips and the feet; found by name when not given. */
  hips?: RegExp;
  feet?: RegExp;
  /** Bones never reported by JOINT-LIMIT (extra arms on a deity, tails, props). */
  exempt?: RegExp;
  /** Metres per scene unit, for the checks' thresholds. Default 1. */
  metresPerUnit?: number;
}

/** A rigged figure driven by action strips. Add `figure.root` to the scene; call `pose(t)` each frame. */
export class Figure {
  readonly root: THREE.Object3D;
  readonly opts: FigureOptions;
  readonly clips = new Map<string, THREE.AnimationClip>();
  readonly mixer: THREE.AnimationMixer;
  readonly bones: THREE.Bone[] = [];
  private actions = new Map<string, THREE.AnimationAction>();
  private strips: ActionStrip[] = [];
  private hips?: THREE.Bone;
  private hipsRest = new THREE.Vector3();
  private feet: THREE.Bone[] = [];
  private startObject = new THREE.Vector3();
  private startHips: THREE.Vector3 | null = null;

  constructor(gltf: { scene: THREE.Object3D; animations: THREE.AnimationClip[] }, opts: FigureOptions = {}) {
    this.opts = opts;
    this.root = cloneSkinned(gltf.scene);
    this.root.name = opts.name ?? 'figure';
    for (const c of gltf.animations) this.clips.set(c.name, c);
    this.mixer = new THREE.AnimationMixer(this.root);
    this.root.traverse((o) => {
      if ((o as THREE.Bone).isBone) this.bones.push(o as THREE.Bone);
    });
    const hipsRe = opts.hips ?? /^(hips|pelvis|mixamorig:?hips)$/i;
    this.hips = this.bones.find((b) => hipsRe.test(b.name)) ?? this.bones.find((b) => /hip|pelvis/i.test(b.name));
    if (this.hips) this.hipsRest.copy(this.hips.position);
    const feetRe = opts.feet ?? /(foot|ankle)/i;
    // Feet are bones named like feet that sit under the legs (not IK handles at the root).
    this.feet = this.bones.filter((b) => feetRe.test(b.name) && b.parent && (b.parent as THREE.Bone).isBone && /leg|shin|calf|knee/i.test(b.parent.name));
    if (this.feet.length === 0) this.feet = this.bones.filter((b) => feetRe.test(b.name));
    this.root.userData.kinemaFigureObj = this;
  }

  /** Lay clips on the timeline. Unknown clip names throw, listing the clips there are. */
  setStrips(strips: ActionStrip[]): this {
    for (const s of strips) {
      if (!this.clips.has(s.clip)) throw new Error(`figure ${this.root.name}: no clip "${s.clip}" (has ${[...this.clips.keys()].join(', ')})`);
    }
    this.strips = strips.slice().sort((a, b) => a.start - b.start);
    for (const s of this.strips) {
      if (!this.actions.has(s.clip)) {
        const a = this.mixer.clipAction(this.clips.get(s.clip)!);
        a.play();
        a.setEffectiveWeight(0);
        this.actions.set(s.clip, a);
      }
    }
    return this;
  }

  /** The weight and clip time each strip has at `t` (for tests and agents). */
  stripState(t: number): { clip: string; weight: number; time: number }[] {
    return this.strips.map((s) => {
      const clip = this.clips.get(s.clip)!;
      const end = s.end ?? (s.loop ? Infinity : s.start + clip.duration / (s.speed ?? 1));
      let w = 0;
      if (t >= s.start && t <= end) {
        w = s.weight ?? 1;
        if (s.fadeIn && t < s.start + s.fadeIn) w *= (t - s.start) / s.fadeIn;
        if (s.fadeOut && Number.isFinite(end) && t > end - s.fadeOut) w *= (end - t) / s.fadeOut;
      }
      let local = (s.offset ?? 0) + (t - s.start) * (s.speed ?? 1);
      local = s.loop ? ((local % clip.duration) + clip.duration) % clip.duration : Math.min(Math.max(local, 0), clip.duration);
      return { clip: s.clip, weight: Math.max(0, w), time: local };
    });
  }

  /** Pose the figure at timeline seconds `t` (deterministic: no mixer clock). */
  pose(t: number): void {
    const totals = new Map<string, { w: number; time: number }>();
    for (const st of this.stripState(t)) {
      const prev = totals.get(st.clip);
      // The same clip on two strips: the heavier strip sets its time.
      if (!prev || st.weight > prev.w) totals.set(st.clip, { w: (prev?.w ?? 0) + st.weight, time: st.time });
      else prev.w += st.weight;
    }
    for (const [name, a] of this.actions) {
      const s = totals.get(name);
      a.enabled = !!s && s.w > 0;
      a.setEffectiveWeight(s ? s.w : 0);
      if (s) a.time = s.time;
    }
    this.mixer.update(0);
    if (this.hips && (this.opts.rootMotion ?? 'keep') === 'in-place') {
      this.hips.position.x = this.hipsRest.x;
      this.hips.position.z = this.hipsRest.z;
    }
    this.root.updateMatrixWorld(true);
  }

  /** World positions of the feet and hips, and the folded joints, for the manifest. */
  record(): FigureRecord {
    this.root.updateMatrixWorld(true);
    const v = new THREE.Vector3();
    const r3 = (p: THREE.Vector3) => [round(p.x), round(p.y), round(p.z)] as [number, number, number];
    const object = this.root.getWorldPosition(new THREE.Vector3());
    const hipsW = this.hips ? this.hips.getWorldPosition(new THREE.Vector3()) : object.clone();
    const hipsLocal = this.root.worldToLocal(hipsW.clone());
    if (!this.startHips) {
      this.startHips = hipsLocal.clone();
      this.startObject.copy(object);
    }
    const folds: { joint: string; angle: number }[] = [];
    for (const [name, angle] of Object.entries(jointFolds(this.root))) {
      if (this.opts.exempt?.test(name)) continue;
      if (angle > 150) folds.push({ joint: name, angle: round(angle) });
    }
    return {
      name: this.root.name,
      metresPerUnit: this.opts.metresPerUnit ?? 1,
      rootMotion: this.opts.rootMotion ?? 'keep',
      feet: this.feet.map((f) => ({ bone: f.name, p: r3(f.getWorldPosition(v)) })),
      hips: r3(hipsW),
      // Travel since the first record: the clip's own (hips in the figure's space) and the object's.
      clipTravel: r3(hipsLocal.clone().sub(this.startHips).setY(0).applyQuaternion(this.root.getWorldQuaternion(new THREE.Quaternion()))),
      objectTravel: r3(object.clone().sub(this.startObject).setY(0)),
      folds,
    };
  }
}

export interface FigureRecord {
  name: string;
  metresPerUnit: number;
  rootMotion: 'keep' | 'in-place';
  feet: { bone: string; p: [number, number, number] }[];
  hips: [number, number, number];
  clipTravel: [number, number, number];
  objectTravel: [number, number, number];
  folds: { joint: string; angle: number }[];
}

const round = (x: number) => Math.round(x * 1e4) / 1e4;

/**
 * How far each hinge joint is folded, in degrees (0 = straight, 180 = folded back on itself):
 * knees and elbows found by name (lower leg / forearm style bones with a parent and a child bone).
 */
export function jointFolds(root: THREE.Object3D): Record<string, number> {
  const out: Record<string, number> = {};
  const a = new THREE.Vector3(), b = new THREE.Vector3(), c = new THREE.Vector3();
  root.traverse((o) => {
    const bone = o as THREE.Bone;
    if (!bone.isBone || !/(lower|fore|shin|calf|knee|elbow)/i.test(bone.name)) return;
    const parent = bone.parent as THREE.Bone;
    const child = bone.children.find((ch) => (ch as THREE.Bone).isBone) as THREE.Bone | undefined;
    if (!parent?.isBone || !child) return;
    parent.getWorldPosition(a);
    bone.getWorldPosition(b);
    child.getWorldPosition(c);
    const u = b.clone().sub(a), w = c.clone().sub(b);
    if (u.lengthSq() < 1e-12 || w.lengthSq() < 1e-12) return;
    out[bone.name] = THREE.MathUtils.radToDeg(u.angleTo(w));
  });
  return out;
}

/**
 * Two-bone IK: rotate `upper` and `lower` so that `end` reaches `target` (world), bending towards
 * `pole` (world; default: keep the current bend side). Unreachable targets stretch the chain straight
 * towards them. Bone lengths never change.
 */
export function twoBoneIK(upper: THREE.Bone, lower: THREE.Bone, end: THREE.Object3D, target: THREE.Vector3, pole?: THREE.Vector3): void {
  const rotateWorld = (bone: THREE.Object3D, from: THREE.Vector3, to: THREE.Vector3) => {
    if (from.lengthSq() < 1e-12 || to.lengthSq() < 1e-12) return;
    const q = new THREE.Quaternion().setFromUnitVectors(from.clone().normalize(), to.clone().normalize());
    const world = bone.getWorldQuaternion(new THREE.Quaternion());
    const parentWorld = bone.parent ? bone.parent.getWorldQuaternion(new THREE.Quaternion()) : new THREE.Quaternion();
    bone.quaternion.copy(parentWorld.invert().multiply(q.multiply(world)));
    bone.updateMatrixWorld(true);
  };
  upper.updateMatrixWorld(true);
  const a = upper.getWorldPosition(new THREE.Vector3());
  const b = lower.getWorldPosition(new THREE.Vector3());
  const c = end.getWorldPosition(new THREE.Vector3());
  const l1 = a.distanceTo(b), l2 = b.distanceTo(c);
  const toT = target.clone().sub(a);
  const d = THREE.MathUtils.clamp(toT.length(), Math.abs(l1 - l2) + 1e-6, l1 + l2 - 1e-6);
  const dir = toT.normalize();
  const poleDir = (pole ? pole.clone() : b.clone()).sub(a);
  poleDir.addScaledVector(dir, -poleDir.dot(dir));
  if (poleDir.lengthSq() < 1e-12) poleDir.set(0, 0, 1).addScaledVector(dir, -dir.z);
  poleDir.normalize();
  const cosA = THREE.MathUtils.clamp((l1 * l1 + d * d - l2 * l2) / (2 * l1 * d), -1, 1);
  const bNew = a.clone().addScaledVector(dir, l1 * cosA).addScaledVector(poleDir, l1 * Math.sqrt(1 - cosA * cosA));
  rotateWorld(upper, b.clone().sub(a), bNew.clone().sub(a));
  const b2 = lower.getWorldPosition(new THREE.Vector3());
  const c2 = end.getWorldPosition(new THREE.Vector3());
  const tEnd = a.clone().addScaledVector(dir, d);
  rotateWorld(lower, c2.clone().sub(b2), tEnd.sub(b2));
}

/** Every figure's record, for the motion manifest (`coverage[].figures`). */
export function figureInventory(scene: THREE.Object3D): FigureRecord[] {
  const out: FigureRecord[] = [];
  scene.traverse((o) => {
    const f = o.userData.kinemaFigureObj as Figure | undefined;
    if (f && o.visible) out.push(f.record());
  });
  return out;
}
