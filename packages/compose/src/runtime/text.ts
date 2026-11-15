/**
 * The page side of the text manifest. `readText` walks the rendered DOM of the composition root
 * and reports every piece of text that is visible on screen, with the style Chrome computed for
 * it. It only reads: it never changes the page, and it runs after a frame has been seeked.
 *
 * A "leaf" is an element that holds text in its own child text nodes. Per-character spans (the
 * mask text in the flagship film) are leaves too, so consecutive leaves that share a style and a
 * block are joined into one piece before they leave the page. A piece is what a reader sees as
 * one run of type: "Motion," is one piece even though it is seven spans.
 *
 * A block is the unit a headline is judged in. An author may name one with `data-block="..."` on
 * any ancestor; otherwise it is the nearest ancestor that is block-level or positioned.
 */

/** One visible piece of text on one frame, as the page sees it. */
export interface TextSample {
  text: string;
  /** Block key: `data:<value>` for an authored block, otherwise `at:<child-index path>`. */
  block: string;
  /** The `data-allow-mixed` reason on the block element, when the author set one. */
  allowMixed?: string;
  /** True when the text or an ancestor carries `data-small`. */
  small: boolean;
  /** First family in the computed font-family list, unquoted. */
  family: string;
  weight: number;
  /** Computed font-style: normal, italic or oblique. */
  style: string;
  /** Computed font-size in CSS px. */
  size: number;
  /** Computed colour as #rrggbb. */
  colour: string;
  bbox: { x: number; y: number; w: number; h: number };
}

export type TextReadResult = TextSample[];

const BLOCK_DISPLAYS = new Set(['block', 'flex', 'grid', 'list-item', 'table', 'table-cell', 'table-caption', 'flow-root']);
const POSITIONS = new Set(['absolute', 'relative', 'fixed', 'sticky']);

/** Read the visible text under `#kc-root` as it is drawn right now. */
export function readText(): TextReadResult {
  const root = document.getElementById('kc-root');
  if (root === null) return [];
  const pieces: Piece[] = [];
  // Text nodes in document order, so "A<b>B</b>C" reads A, B, C and not A C, B.
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  // A hidden leaf breaks the run: text on either side of it is not one piece.
  let hidden = false;
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    const own = node.nodeValue ?? '';
    const el = node.parentElement;
    if (own.length === 0 || el === null) continue;
    const leaf = describeLeaf(el, root, own);
    if (leaf === null) {
      hidden = true;
      continue;
    }
    const last = pieces[pieces.length - 1];
    // A blank leaf (the space between two styled spans) joins the piece before it in the same block.
    const joins = last !== undefined && !hidden && last.block === leaf.block && (sameStyle(last, leaf) || isBlank(own));
    hidden = false;
    if (joins) {
      last.text += own;
      last.bbox = unite(last.bbox, leaf.bbox);
    } else {
      pieces.push(leaf);
    }
  }
  const out: TextSample[] = [];
  for (const p of pieces) {
    const text = p.text.replace(/\s+/g, ' ').trim();
    if (text.length === 0) continue;
    out.push({
      text,
      block: p.block,
      ...(p.allowMixed !== undefined ? { allowMixed: p.allowMixed } : {}),
      small: p.small,
      family: p.family,
      weight: p.weight,
      style: p.style,
      size: p.size,
      colour: p.colour,
      bbox: p.bbox,
    });
  }
  return out;
}

type Piece = Omit<TextSample, 'text'> & { text: string };

function isBlank(s: string): boolean {
  return s.trim().length === 0;
}

/** Style and block identity: two leaves with the same signature are one piece of type. */
function sameStyle(a: Omit<TextSample, 'text' | 'bbox'>, b: Omit<TextSample, 'text' | 'bbox'>): boolean {
  return (
    a.family === b.family &&
    a.weight === b.weight &&
    a.style === b.style &&
    a.size === b.size &&
    a.colour === b.colour &&
    a.small === b.small &&
    a.allowMixed === b.allowMixed
  );
}

function describeLeaf(el: Element, root: HTMLElement, text: string): Piece | null {
  const cs = getComputedStyle(el);
  if (cs.display === 'none' || cs.visibility === 'hidden' || cs.visibility === 'collapse') return null;
  if (effectiveOpacity(el, root) === 0) return null;
  const rect = el.getBoundingClientRect();
  if (rect.width === 0 && rect.height === 0) return null;
  const isSvgText = el.namespaceURI === 'http://www.w3.org/2000/svg';
  const paint = isSvgText && cs.fill !== 'none' && !cs.fill.startsWith('url(') ? cs.fill : cs.color;
  const rgba = toRgba(paint);
  if (rgba === null || rgba.alpha === 0) return null;
  const block = resolveBlock(el, root);
  return {
    text,
    block: block.key,
    ...(block.allowMixed !== undefined ? { allowMixed: block.allowMixed } : {}),
    small: el.closest('[data-small]') !== null,
    family: brandFamily(cs.fontFamily),
    weight: weightOf(cs.fontWeight),
    style: cs.fontStyle,
    size: parseFloat(cs.fontSize),
    colour: rgbaHex(rgba),
    bbox: { x: round1(rect.left), y: round1(rect.top), w: round1(rect.width), h: round1(rect.height) },
  };
}

/** The first family in a computed list, unquoted. The `Kinema ` prefix is the brand alias. */
export function brandFamily(computed: string): string {
  const first = computed.split(',')[0] ?? '';
  const unquoted = first.trim().replace(/^["']|["']$/g, '').trim();
  return unquoted.replace(/^Kinema\s+/, '');
}

function weightOf(raw: string): number {
  if (raw === 'normal') return 400;
  if (raw === 'bold') return 700;
  const n = parseInt(raw, 10);
  return Number.isFinite(n) ? n : 400;
}

function effectiveOpacity(el: Element, root: HTMLElement): number {
  let alpha = 1;
  for (let node: Element | null = el; node !== null && node !== root; node = node.parentElement) {
    alpha *= parseFloat(getComputedStyle(node).opacity);
  }
  return Number.isFinite(alpha) ? alpha : 1;
}

function resolveBlock(el: Element, root: HTMLElement): { key: string; allowMixed?: string } {
  // An authored block wins over the structural one, wherever it sits above the text.
  for (let node: Element | null = el; node !== null && node !== root; node = node.parentElement) {
    if (node.hasAttribute('data-block')) {
      const allowed = node.getAttribute('data-allow-mixed');
      return {
        key: `data:${node.getAttribute('data-block') ?? ''}`,
        ...(allowed !== null && allowed.trim().length > 0 ? { allowMixed: allowed.trim() } : {}),
      };
    }
  }
  for (let node: Element | null = el; node !== null && node !== root; node = node.parentElement) {
    if (isStructural(node)) {
      const allowed = node.getAttribute('data-allow-mixed');
      return {
        key: `at:${indexPath(node, root)}`,
        ...(allowed !== null && allowed.trim().length > 0 ? { allowMixed: allowed.trim() } : {}),
      };
    }
  }
  return { key: `at:${indexPath(root, root)}` };
}

function isStructural(el: Element): boolean {
  if (el.namespaceURI === 'http://www.w3.org/2000/svg') return el.tagName.toLowerCase() === 'svg';
  const cs = getComputedStyle(el);
  return BLOCK_DISPLAYS.has(cs.display) || POSITIONS.has(cs.position);
}

/** Child indices from the root down to `el`, so the same element gets the same key on every frame. */
function indexPath(el: Element, root: HTMLElement): string {
  const parts: number[] = [];
  for (let node: Element | null = el; node !== null && node !== root; node = node.parentElement) {
    const parent = node.parentElement;
    if (parent === null) break;
    parts.unshift(Array.prototype.indexOf.call(parent.children, node));
  }
  return parts.join('.');
}

interface Rgba {
  r: number;
  g: number;
  b: number;
  alpha: number;
}

const RGB_RE = /rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:[\s,/]+([\d.]+)(%?))?\s*\)/;

/** Parse any computed colour. Chrome reports rgb()/rgba() for most values; anything else goes through a canvas. */
export function toRgba(value: string): Rgba | null {
  const m = RGB_RE.exec(value);
  if (m !== null) {
    const alpha = m[4] === undefined ? 1 : m[5] === '%' ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
    return { r: parseFloat(m[1]!), g: parseFloat(m[2]!), b: parseFloat(m[3]!), alpha };
  }
  const ctx = document.createElement('canvas').getContext('2d');
  if (ctx === null) return null;
  ctx.fillStyle = '#000000';
  ctx.fillStyle = value;
  const normal = String(ctx.fillStyle);
  if (normal.startsWith('#')) {
    const n = parseInt(normal.slice(1), 16);
    return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255, alpha: 1 };
  }
  return toRgba(normal);
}

function rgbaHex(c: Rgba): string {
  const h = (v: number) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0');
  return `#${h(c.r)}${h(c.g)}${h(c.b)}`;
}

function unite(a: TextSample['bbox'], b: TextSample['bbox']): TextSample['bbox'] {
  const x = Math.min(a.x, b.x);
  const y = Math.min(a.y, b.y);
  const right = Math.max(a.x + a.w, b.x + b.w);
  const bottom = Math.max(a.y + a.h, b.y + b.h);
  return { x: round1(x), y: round1(y), w: round1(right - x), h: round1(bottom - y) };
}

function round1(n: number): number {
  return Math.round(n * 10) / 10;
}
