/**
 * Beat 3, 7.0 to 10.5 s in the film (a 3.5 s comp), "Stack" (paper). Comp id `v2-beat3`.
 *
 * Right: five notification cards spring in from the lower right with an 8-frame stagger and
 * stack with depth (beat3-cards.tsx). Left: two huge tabular numerals count with ease-out, "60"
 * over "fps" and "0" over "pixels differ" (the second counts down from 37, so its result settles
 * onto 0), each with a cobalt underline that sweeps in. Secondary life: a ruler scrolls along the
 * top edge, a dot grid drifts, a dim ring drifts behind the stack, and a cobalt tile enters from
 * below as a third moving layer. Numerals and cards drift in opposite directions (8 px).
 */

import { Composition, useFrame, useTimeline } from '../../src/index.ts';
import { BrandFonts } from './fonts.ts';
import type { ReactNode } from 'react';
import { CountUp, DotGrid, FrameSvg, Stage, drift, float, ramp } from './components/index.ts';
import { NotifyStack } from './beat3-cards.tsx';
import { COLOR, DRIFT, EASE, FONT, FPS, HEIGHT, TYPE, WIDTH, sec } from './tokens.ts';
import { Ticker } from './extras.tsx';

const DURATION = sec(3.5); // 210 frames
/** Numeral size in px: display scale for the left column (above TYPE.numeral so the pair fills it). */
const NUM = 340;

/** Progress through the beat, 0 to 1. */
function beatT(frame: number): number {
  return Math.min(Math.max(frame / DURATION, 0), 1);
}

/** Background ruler: 20 px minor ticks, every fifth tick major, scrolling left at 40 px/s. */
function Ruler() {
  const frame = useFrame();
  const off = (((-frame * 40) / FPS) % 20 + 20) % 20;
  const ticks: ReactNode[] = [];
  for (let k = 0, x = off; x < WIDTH; k += 1, x += 20) {
    const major = k % 5 === 0;
    ticks.push(
      <rect key={k} x={x - 1} y={24} width={2} height={major ? 24 : 12} fill={COLOR.dim} opacity={major ? 0.9 : 0.5} />,
    );
  }
  return <FrameSvg width={WIDTH} height={HEIGHT}>{ticks}</FrameSvg>;
}

/** Midground rings: a small one above the stack drifting right, a large one behind the centre drifting left. */
function Ring() {
  const frame = useFrame();
  const cx = 1560 + drift(frame, 30);
  const cy = 250 + float(frame, 10, 300);
  const bx = 1010 - drift(frame, 22);
  const by = 560 + float(frame, 12, 360, 90);
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      <circle cx={bx} cy={by} r={400} fill="none" stroke={COLOR.dim} strokeWidth={2} opacity={0.3} />
      <circle cx={cx} cy={cy} r={190} fill="none" stroke={COLOR.dim} strokeWidth={3} opacity={0.45} />
    </FrameSvg>
  );
}

/**
 * Incoming third layer: a cobalt tile rises from below the frame and settles under the stack
 * (frames 96 to 136), then traverses left along the bottom (150 to 192) so the back half of the
 * beat keeps a filled moving shape, and bobs once it stops.
 */
function IncomingTile() {
  const frame = useFrame();
  const p = ramp(frame, 96, sec(0.67), EASE.out);
  const t = ramp(frame, 150, 42, EASE.inOut);
  // Leaves to the right from 176 (ease-in), so the last half second moves too.
  const e = ramp(frame, 176, 34, EASE.in);
  const x = 1800 + (1600 - 1800) * p + (1220 - 1600) * t + 900 * e;
  const y = 1180 + (930 - 1180) * p + 10 * t;
  const rot = 24 * (1 - p) + 14 * t;
  const bob = t >= 1 && e === 0 ? float(frame, 6, 240, 0) : 0;
  const size = 180;
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      <rect
        x={x - size / 2}
        y={y - size / 2 + bob}
        width={size}
        height={size}
        rx={40}
        fill={COLOR.cobalt}
        transform={`rotate(${rot} ${x} ${y + bob})`}
      />
    </FrameSvg>
  );
}

/** Left column: two numerals, their underlines and labels, drifting against the stack. */
function Numerals() {
  const frame = useFrame();
  const shift = -DRIFT.parallaxPx + 2 * DRIFT.parallaxPx * beatT(frame);
  const labelA = ramp(frame, 46, sec(0.3), EASE.out);
  const labelB = ramp(frame, 104, sec(0.3), EASE.out);
  const underA = ramp(frame, 70, 24, EASE.out);
  const underB = ramp(frame, 100, 24, EASE.out);
  return (
    <div style={{ position: 'absolute', inset: 0, transform: `translateX(${shift}px)` }}>
      <CountUp from={0} to={60} start={10} duration={64} fontSize={NUM} left={120} top={150} color={COLOR.ink} />
      <CountUp from={37} to={0} start={30} duration={60} fontSize={NUM} left={120} top={580} color={COLOR.ink} />
      <FrameSvg width={WIDTH} height={HEIGHT}>
        <rect x={124} y={470} width={420 * underA} height={12} rx={6} fill={COLOR.cobalt} />
        <rect x={124} y={900} width={210 * underB} height={12} rx={6} fill={COLOR.cobalt} />
      </FrameSvg>
      <div
        style={{
          position: 'absolute',
          left: 128,
          top: 512,
          fontFamily: FONT.mono,
          fontSize: TYPE.label,
          color: COLOR.ink,
          opacity: labelA,
          transform: `translateY(${(1 - labelA) * 24}px)`,
        }}
      >
        fps
      </div>
      <div
        style={{
          position: 'absolute',
          left: 128,
          top: 944,
          fontFamily: FONT.mono,
          fontSize: TYPE.label,
          color: COLOR.ink,
          opacity: labelB,
          transform: `translateY(${(1 - labelB) * 24}px)`,
        }}
      >
        pixels differ
      </div>
    </div>
  );
}

/** The card stack drifts opposite to the numerals: +8 px to -8 px across the beat. */
function CardsDrift() {
  const frame = useFrame();
  const shift = DRIFT.parallaxPx - 2 * DRIFT.parallaxPx * beatT(frame);
  return (
    <div style={{ position: 'absolute', inset: 0, transform: `translateX(${shift}px)` }}>
      <NotifyStack />
    </div>
  );
}

function Beat3() {
  const frame = useFrame();
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.paper}>
        <DotGrid id="b3-grid" width={WIDTH} height={HEIGHT} color={COLOR.dim} opacity={0.16} frame={frame} pxPerSec={20} />
        <Ruler />
        <Ticker frame={frame} y={112} color={COLOR.dim} v={-6} opacity={0.5} />
        <Ring />
        <IncomingTile />
        <Numerals />
        <CardsDrift />

      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v2-beat3" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat3} />;
}
