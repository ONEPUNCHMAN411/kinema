/**
 * The film's timeline as data, from the same Part scripts the picture uses:
 * for each Part, the opener length, the UI comp length (whole frames), the narration pieces
 * [srcStart, srcEnd, uiStart] and the sound cues (clicks, keystroke runs) in UI-comp seconds.
 * Run: bun examples/other-1pct/cues.ts > ../../target/other-1pct/timeline.json
 */
import { PARTS } from './parts.ts';
import { LOCK_AT, OPEN_LEN } from './vault.tsx';
import { FPS } from './look.ts';

const out = PARTS.map((p) => ({
  id: p.id,
  open: OPEN_LEN[p.id],
  lockAt: p.id === 'p10' ? null : LOCK_AT,
  uiFrames: Math.ceil(p.length * FPS),
  pieces: p.narr.pieces(),
  cues: p.b.cues.filter((c) => c.t >= 0 && c.t < p.length).sort((a, b) => a.t - b.t),
}));
console.log(JSON.stringify({ fps: FPS, parts: out }));
