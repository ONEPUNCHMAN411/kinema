/**
 * A flat code window that types its lines in syntax colours, with a blinking cursor and a
 * highlight sweep when each line commits. Typing speed is in characters per second, and every
 * character's frame is computed from the schedule, so the same frame always shows the same text.
 */

import { useFrame } from '../../../src/index.ts';
import { CARD_SHADOW, COLOR, FONT, FPS, RADIUS, SYNTAX } from '../tokens.ts';
import { ramp } from './motion.ts';

export interface Token {
  text: string;
  color: string;
  /** Character offset of this token inside its line. */
  start: number;
}

/**
 * Splits one line of kin ops into coloured tokens. Rules, in order: the first word is a keyword
 * (the verb "kin"); quoted text is a string; flags (--x, -x) are dim; numbers are coral; the rest
 * is plain. It is a display tokenizer, not a parser.
 */
export function tokenize(line: string): Token[] {
  const tokens: Token[] = [];
  const re = /"[^"]*"|'[^']*'|--?[A-Za-z][\w-]*|\d+(?:\.\d+)?|\S+|\s+/g;
  let match: RegExpExecArray | null;
  let first = true;
  while ((match = re.exec(line)) !== null) {
    const text = match[0];
    let color: string = SYNTAX.plain;
    if (/^\s+$/.test(text)) {
      color = SYNTAX.plain;
    } else if (first) {
      color = SYNTAX.keyword;
      first = false;
    } else if (text.startsWith('"') || text.startsWith("'")) {
      color = SYNTAX.string;
    } else if (text.startsWith('-')) {
      color = SYNTAX.flag;
    } else if (/^\d/.test(text)) {
      color = SYNTAX.number;
    }
    tokens.push({ text, color, start: match.index });
  }
  return tokens;
}

export interface CodeSchedule {
  /** Frame at which line i starts typing. */
  typeStart: number[];
  /** Frame at which line i has finished typing and "commits" (the highlight sweep starts). */
  commit: number[];
  /** Frame at which the last character of the whole block is typed. */
  end: number;
}

/**
 * The typing schedule. Characters are typed one after another at `cps` per second, and a line
 * commits as its last character lands. A newline costs no time; the next line starts at once.
 */
export function codeSchedule(lines: string[], startFrame: number, cps: number, fps: number = FPS): CodeSchedule {
  const typeStart: number[] = [];
  const commit: number[] = [];
  let chars = 0;
  for (const line of lines) {
    const len = Array.from(line).length;
    typeStart.push(startFrame + Math.round((chars * fps) / cps));
    chars += len;
    commit.push(startFrame + Math.round((chars * fps) / cps));
  }
  return { typeStart, commit, end: commit[commit.length - 1] ?? startFrame };
}

export interface CodeWindowProps {
  lines: string[];
  /** Frame where the first character is typed. */
  start: number;
  /** Characters per second. The brief asks for about 30. */
  cps: number;
  left: number;
  top: number;
  width: number;
  height: number;
  fontSize?: number;
  /** Header label shown in the title bar, in Space Mono. */
  title?: string;
  /** Frames for the commit highlight sweep. */
  sweep?: number;
}

/** Layout of the header and lines, in px from the window's top-left. Connectors read it too. */
export function codeLayout(fontSize: number): { headerH: number; padX: number; firstLineY: number; lineH: number } {
  const headerH = Math.round(fontSize * 2);
  return { headerH, padX: 40, firstLineY: headerH + 24, lineH: Math.round(fontSize * 1.9) };
}

export function CodeWindow({ lines, start, cps, left, top, width, height, fontSize = 40, title = 'ops.json', sweep = 10 }: CodeWindowProps) {
  const frame = useFrame();
  const sched = codeSchedule(lines, start, cps);
  const { headerH, padX, lineH, firstLineY } = codeLayout(fontSize);
  const total = lines.reduce((n, l) => n + Array.from(l).length, 0);
  const typedAll = Math.min(total, Math.max(0, ((frame - start) * cps) / FPS));
  // The active line is the one being typed now, or the last one once everything is typed.
  let active = lines.length - 1;
  for (let i = 0; i < lines.length; i++) {
    if (frame < sched.commit[i]!) {
      active = i;
      break;
    }
  }
  const cursorOn = frame >= start && frame % 30 < 18;
  const cursorVisible = frame >= start && (typedAll < total || cursorOn);

  let offset = 0;
  return (
    <div
      style={{
        position: 'absolute',
        left,
        top,
        width,
        height,
        background: COLOR.ink2,
        borderRadius: RADIUS.panel,
        boxShadow: CARD_SHADOW,
        overflow: 'hidden',
        fontFamily: FONT.mono,
        fontSize,
      }}
    >
      <div
        style={{
          height: headerH,
          display: 'flex',
          alignItems: 'center',
          paddingLeft: padX,
          fontSize,
          color: SYNTAX.comment,
          borderBottom: `2px solid ${COLOR.ink}`,
        }}
      >
        {title}
      </div>
      {lines.map((line, i) => {
        const len = Array.from(line).length;
        const typed = Math.max(0, Math.min(len, typedAll - offset));
        offset += len;
        const tokens = tokenize(line);
        const y = firstLineY + i * lineH;
        const sweepP = ramp(frame, sched.commit[i]!, sweep, (t) => t);
        const sweepVisible = frame >= sched.commit[i]! && frame < sched.commit[i]! + sweep;
        return (
          <div key={i}>
            {sweepVisible ? (
              <div
                style={{
                  position: 'absolute',
                  left: 0,
                  top: y - 4,
                  width,
                  height: lineH,
                  background: COLOR.cobalt,
                  opacity: 0.22,
                  transform: `scaleX(${sweepP})`,
                  transformOrigin: 'left center',
                }}
              />
            ) : null}
            <div
              style={{
                position: 'absolute',
                left: padX,
                top: y,
                whiteSpace: 'pre',
                lineHeight: 1,
                color: SYNTAX.plain,
              }}
            >
              {tokens.map((tok, t) => {
                const visible = Math.max(0, Math.min(tok.text.length, typed - tok.start));
                if (visible === 0) return null;
                return (
                  <span key={t} style={{ color: tok.color }}>
                    {tok.text.slice(0, visible)}
                  </span>
                );
              })}
              {cursorVisible && i === active ? (
                <span style={{ display: 'inline-block', width: fontSize * 0.6, height: fontSize, background: COLOR.paper, verticalAlign: 'top', marginLeft: 2 }} />
              ) : null}
            </div>
          </div>
        );
      })}
    </div>
  );
}
