/**
 * The page side of the motion manifest. `readMotion` walks the rendered DOM of the composition
 * root and reports the elements that are *moving* — anything with a computed transform or a
 * non-1 opacity — with the matrix Chrome resolved for it.
 *
 * Why a DOM read exists at all: a beat is authored as TSX and baked to pixels, so the document
 * holds no keyframes for it and every motion detector in `kin check` (EASE-FLAT, STAGGER,
 * CAMERA-SPEED) is blind to it. Reading the transform each sampled frame is what makes the
 * authored motion measurable again.
 *
 * What it reports is a transform, not an intent. The checker derives speed, acceleration and roll
 * from a track; it cannot know which ease was written, so a curve is judged by the motion it
 * produces rather than by its name.
 *
 * Identity: an element is named by `data-motion="<id>"` when the author sets one, then by
 * `data-layer="<id>"`, then by a structural path. The path is stable across frames as long as the
 * tree is, which is the same assumption the text manifest makes.
 */

export interface MotionSample {
  /** Stable across frames: data-motion, then data-layer, then a structural path. */
  id: string;
  /** Which attribute named it: "motion", "layer" or "path". */
  named: string;
  /** The computed 2D matrix [a, b, c, d, e, f] (x' = a x + c y + e, y' = b x + d y + f). */
  matrix: [number, number, number, number, number, number];
  /** Computed opacity, 0..1. */
  opacity: number;
  /** The element's border box at this frame, in composition pixels. */
  box: { x: number; y: number; w: number; h: number };
}

/** A moving element smaller than this in either direction is an icon, not a shot. */
const MIN_BOX = 8;
/** A frame sample stops at this many tracks; a film has a handful of moving planes. */
export const MAX_TRACKS = 64;

const IDENTITY: [number, number, number, number, number, number] = [1, 0, 0, 1, 0, 0];

/** Read the moving elements under `#kc-root` as the page draws them right now. */
export function readMotion(): MotionSample[] {
  const root = document.getElementById('kc-root');
  if (root === null) return [];
  const out: MotionSample[] = [];
  for (const el of Array.from(root.querySelectorAll('*'))) {
    const cs = getComputedStyle(el);
    if (cs.display === 'none' || cs.visibility === 'hidden') continue;
    const rect = el.getBoundingClientRect();
    if (rect.width < MIN_BOX || rect.height < MIN_BOX) continue;
    const opacity = Number(cs.opacity);
    const matrix = parseMatrix(cs.transform);
    const moving = !sameMatrix(matrix, IDENTITY) || (Number.isFinite(opacity) && opacity < 0.999);
    const tagged = el.getAttribute('data-motion');
    const layer = el.getAttribute('data-layer');
    if (!moving && tagged === null && layer === null) continue;
    const id = tagged ?? layer ?? structuralPath(el, root);
    out.push({
      id,
      named: tagged !== null ? 'motion' : layer !== null ? 'layer' : 'path',
      matrix,
      opacity: Number.isFinite(opacity) ? opacity : 1,
      box: { x: rect.x, y: rect.y, w: rect.width, h: rect.height },
    });
    if (out.length >= MAX_TRACKS) break;
  }
  return out;
}

/** `none` is the identity; `matrix(...)` is 2D; `matrix3d(...)` is flattened to its 2D part. */
export function parseMatrix(transform: string): [number, number, number, number, number, number] {
  if (transform === '' || transform === 'none') return [...IDENTITY];
  const m2 = /^matrix\(([^)]+)\)$/.exec(transform);
  if (m2 !== null) {
    const n = m2[1].split(',').map((v) => Number(v.trim()));
    if (n.length === 6 && n.every(Number.isFinite)) {
      return [n[0], n[1], n[2], n[3], n[4], n[5]];
    }
    return [...IDENTITY];
  }
  const m3 = /^matrix3d\(([^)]+)\)$/.exec(transform);
  if (m3 !== null) {
    const n = m3[1].split(',').map((v) => Number(v.trim()));
    // Column-major: a=m11, b=m12, c=m21, d=m22, e=m41, f=m42.
    if (n.length === 16 && n.every(Number.isFinite)) {
      return [n[0], n[1], n[4], n[5], n[12], n[13]];
    }
  }
  return [...IDENTITY];
}

export function sameMatrix(
  a: readonly number[],
  b: readonly number[],
  tolerance = 1e-6,
): boolean {
  return a.every((v, i) => Math.abs(v - (b[i] ?? 0)) <= tolerance);
}

/** A path that identifies an element across frames: tag, and its index among same-tag siblings. */
function structuralPath(el: Element, root: Element): string {
  const parts: string[] = [];
  let node: Element | null = el;
  while (node !== null && node !== root) {
    const parent: Element | null = node.parentElement;
    if (parent === null) break;
    const tag = node.tagName.toLowerCase();
    const siblings = Array.from(parent.children).filter((c) => c.tagName === node!.tagName);
    parts.unshift(`${tag}[${siblings.indexOf(node)}]`);
    node = parent;
  }
  return `path:${parts.join('/')}`;
}
