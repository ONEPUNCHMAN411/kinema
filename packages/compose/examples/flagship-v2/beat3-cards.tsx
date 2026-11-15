/**
 * Beat 3 helper: the notification stack. Five cards spring in from the lower right with an
 * 8-frame stagger. Each new card lands at the front and pushes the older ones back in depth
 * (scale 1 - 0.04 k, 64 px of vertical offset per step), so the stack breathes as it grows.
 * The oldest card ("Render queued") leaves to the upper left at EXIT_AT. Every value is a pure
 * function of the frame, so the same frame always draws the same pixels.
 */

import { useFrame, useTimeline } from '../../src/index.ts';
import { Card, ramp, springIn } from './components/index.ts';
import { COLOR, EASE, FONT, RADIUS, SPRING, STAGGER, TYPE } from './tokens.ts';

export const CARD_W = 700;
export const CARD_H = 150;
/** Centre x of the stack (right edge at 1824, the safe box). */
export const STACK_CX = 1474;
/** Centre y of the front card. */
export const STACK_FRONT_CY = 760;
/** Vertical offset per depth step. The visible strip of each card behind the front is 64 px. */
export const STEP_Y = 64;

export const CARDS = [
  { text: 'Render queued', dot: COLOR.cobalt },
  { text: '19 of 19 checks passed', dot: COLOR.mint },
  { text: 'Frame 412 verified', dot: COLOR.dim },
  { text: 'Audio at -14 LUFS', dot: COLOR.dim },
  { text: 'Shipped', dot: COLOR.mint },
] as const;

/** Frame where each card starts its spring-in: 8-frame stagger. */
export const ARRIVE: readonly number[] = CARDS.map((_, i) => 20 + i * STAGGER.cards);

/** Frame where the oldest card starts to leave. */
export const EXIT_AT = 150;
const EXIT_FRAMES = 36;
const PUSH_FRAMES = 16;

/** Scale for depth k: 1, 0.96, 0.92, 0.88, 0.84 (the brief's 1 / 0.96 / 0.92 behind, then on). */
export function depthScale(k: number): number {
  return 1 - 0.04 * k;
}

/**
 * Depth of card i: the number of newer cards that have landed, each counted as its push-back
 * ramps in. Fractional while a newer card is moving, so the stack never jumps.
 */
export function depthOf(frame: number, i: number): number {
  let k = 0;
  for (let j = i + 1; j < CARDS.length; j += 1) {
    k += ramp(frame, ARRIVE[j]!, PUSH_FRAMES, EASE.inOut);
  }
  return k;
}

/**
 * Fill of card i's meter, 0 to 1. Only "Render queued" is still moving: its job runs from 35%
 * to 85% over the second half of the beat. The rest are complete (the last one at 80%).
 */
export function meterFill(frame: number, i: number): number {
  if (i === 0) return 0.35 + 0.5 * ramp(frame, 60, 120);
  if (i === 3) return 0.8;
  return 1;
}

export function NotifyStack() {
  const frame = useFrame();
  const { fps } = useTimeline();
  return (
    <>
      {CARDS.map((card, i) => {
        const arrive = ARRIVE[i]!;
        if (frame < arrive) return null;
        const exit = i === 0 ? ramp(frame, EXIT_AT, EXIT_FRAMES, EASE.in) : 0;
        if (exit >= 1) return null;
        const p = springIn(frame, arrive, fps, SPRING.settle);
        const k = depthOf(frame, i);
        // Enter from the lower right (520 px left, 420 px up at p = 0), growing from 90%.
        const cx = STACK_CX + (1 - p) * 520 - exit * 900;
        const cy = STACK_FRONT_CY - k * STEP_Y + (1 - p) * 420 - exit * 160;
        const s = depthScale(k) * (1 - 0.1 * (1 - p));
        return (
          <Card
            key={card.text}
            left={cx - CARD_W / 2}
            top={cy - CARD_H / 2}
            width={CARD_W}
            height={CARD_H}
            fill={COLOR.paper}
            radius={RADIUS.card}
            style={{ transform: `scale(${s})`, transformOrigin: '50% 50%', opacity: 1 - exit }}
          >
            <div
              style={{
                position: 'absolute',
                left: 36,
                top: 16,
                display: 'flex',
                alignItems: 'center',
                gap: 24,
                fontFamily: FONT.sans,
                fontWeight: 700,
                fontSize: TYPE.label,
                lineHeight: 1.1,
                color: COLOR.ink,
                whiteSpace: 'pre',
              }}
            >
              <span style={{ width: 22, height: 22, borderRadius: 11, background: card.dot, flex: 'none' }} />
              <span>{card.text}</span>
            </div>
            <div style={{ position: 'absolute', left: 36, right: 36, top: 100, height: 8, borderRadius: 4, background: COLOR.dim, opacity: 0.25 }} />
            <div
              style={{
                position: 'absolute',
                left: 36,
                top: 100,
                height: 8,
                borderRadius: 4,
                width: `${(CARD_W - 72) * meterFill(frame, i)}px`,
                background: card.dot,
              }}
            />
          </Card>
        );
      })}
    </>
  );
}
