/** Captions over a composition: the cue on screen at this frame, drawn plain, boxed, karaoke or pop. No state, no CSS animation. */
import { Fragment, type CSSProperties } from 'react';
import { useFrame, useVideoConfig } from '../context.ts';
import { captionAt, type CaptionWord, type Cue } from './captions.ts';

export interface CaptionsProps {
  cues: Cue[];
  variant?: 'plain' | 'box' | 'karaoke' | 'pop';
  /** Height of the bottom edge of the caption, 0..1 of the frame height (clamped to 0.05..0.95). */
  y?: number;
  /** Font size in px; default 4.6% of the frame height. */
  size?: number;
  font?: string;
  color?: string;
  /** Colour of spoken words (karaoke) and of the word being said (pop). */
  accent?: string;
}

// Pop shows three words at a time: the group that holds the spoken word, or the last one said.
function popGroup(ws: CaptionWord[]): CaptionWord[] {
  let i = ws.findIndex((w) => w.state === 'now');
  if (i < 0) i = ws.reduce((a, w, j) => (w.state === 'done' ? j : a), 0);
  const g = Math.floor(i / 3) * 3;
  return ws.slice(g, g + 3);
}

export function Captions({ cues, variant = 'plain', y = 0.86, size, font = 'Arial, Helvetica, sans-serif', color = '#fff', accent = '#ffd54a' }: CaptionsProps) {
  const frame = useFrame();
  const { fps, height } = useVideoConfig();
  const hit = captionAt(cues, frame / fps);
  if (!hit) return null;

  // Left and right at 5% keeps the text inside the safe margin; the bottom edge sits at y.
  const base: CSSProperties = {
    position: 'absolute', left: '5%', right: '5%', bottom: `${(1 - Math.min(0.95, Math.max(0.05, y))) * 100}%`,
    textAlign: 'center', fontFamily: font, fontSize: size ?? height * 0.046, fontWeight: 700, lineHeight: 1.25,
    color, textShadow: '0 0 0.25em #000, 0 0 0.08em #000', whiteSpace: 'pre-line',
  };
  const box: CSSProperties = { display: 'inline-block', background: 'rgba(0,0,0,0.6)', padding: '0.15em 0.45em', borderRadius: '0.2em', textShadow: 'none' };

  const timed = variant === 'pop' ? popGroup(hit.words) : hit.words;
  const wordStyle = (w: CaptionWord): CSSProperties =>
    variant === 'pop'
      ? { color: w.state === 'now' ? accent : color, fontSize: w.state === 'now' ? '1.2em' : undefined }
      : { color: w.state === 'next' ? color : accent };
  const content = variant === 'karaoke' || variant === 'pop'
    ? timed.map((w, i) => <Fragment key={i}>{i > 0 && ' '}<span style={wordStyle(w)}>{w.text}</span></Fragment>)
    : hit.cue.text;

  return <div style={base}>{variant === 'box' ? <span style={box}>{content}</span> : content}</div>;
}
