/**
 * Beat 5, 15.0 to 19.0 s in the film (a 4.0 s comp), "Time is a keyframe" (paper). Comp id `v2-beat5`.
 *
 * A row of 24 numbered frames scrolls past a cobalt playhead, with a parallax ruler underneath.
 * Playback eases from slow to fast and back (the speed curve is v(t) = A + B (1 - cos(2 pi t / T)) / 2),
 * and the strip's position is the integral of that curve, so the strip, the ruler and the ball all
 * share one clock. Fast frames leave echo copies at fixed frame offsets. The speed curve draws on
 * below, a cobalt ball crosses on the same ramp leaving a frame-echo trail, and a timecode counts.
 * Headline: "Time is a keyframe." in one face and one colour, with a cobalt underline under "keyframe".
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from './fonts.ts';
import { DrawPath, FrameSvg, MaskText, Stage, ramp, timecode, whipOffset } from './components/index.ts';
import { COLOR, EASE, FONT, FPS, HEIGHT, WEIGHT, WIDTH, sec } from './tokens.ts';

const DURATION = sec(4.0); // 240 frames
const T = 4; // seconds of the speed cycle (the whole beat)
const A = 1; // slowest speed, frames per second
const B = 9.5; // extra speed at the peak (t = 2 s)
const SPAN = 23; // the strip moves exactly 23 frames over the beat: 0 to 23
const N = 24; // frames in the strip
const PITCH = 128; // centre to centre, px
const SQ = 112; // square size, px
const STRIP_Y = 560;
const PLAY_X = 960;
const RULER_Y = 712;
const GRAPH = { x0: 96, x1: 1824, base: 900, scale: 15 };
const BALL_Y = 990;
const BALL_X0 = 120;
const BALL_X1 = 1800;
const LINEAR = (t: number) => t;

/** Playhead position in frames at time t seconds: the integral of the speed curve. */
function playhead(t: number): number {
  const tt = Math.min(Math.max(t, 0), T);
  return A * tt + B * (tt / 2 - (T / (4 * Math.PI)) * Math.sin((2 * Math.PI * tt) / T));
}

/** Speed in frames per second at time t: slow at the ends, fast in the middle. */
function speed(t: number): number {
  const tt = Math.min(Math.max(t, 0), T);
  return A + (B * (1 - Math.cos((2 * Math.PI * tt) / T))) / 2;
}

/** Playhead x for the ball lane, in px. */
function ballX(p: number): number {
  return BALL_X0 + (p / SPAN) * (BALL_X1 - BALL_X0);
}

/** The speed curve as an SVG path, sampled every 4 frames. Pure, computed once. */
const SPEED_D = (() => {
  let d = '';
  for (let f = 0; f <= DURATION; f += 4) {
    const x = GRAPH.x0 + (f / DURATION) * (GRAPH.x1 - GRAPH.x0);
    const y = GRAPH.base - speed(f / FPS) * GRAPH.scale;
    d += `${f === 0 ? 'M' : 'L'} ${x.toFixed(1)} ${y.toFixed(1)} `;
  }
  return d;
})();

/**
 * The numbered frame strip: 24 squares at the playhead position p, shifted by x0. An echo
 * (`echo`) is drawn as an outline only, so the copies read as motion, not as a grey band.
 */
function Strip({ p, x0, opacity, echo = false }: { p: number; x0: number; opacity: number; echo?: boolean }) {
  const cells = [];
  for (let i = 0; i < N; i++) {
    const x = PLAY_X + (i - p) * PITCH - SQ / 2 + x0;
    const near = Math.abs(i - p) < 0.5;
    cells.push(
      <g key={i} transform={`translate(${x.toFixed(1)} ${STRIP_Y})`}>
        {echo ? (
          <rect x={2} y={2} width={SQ - 4} height={SQ - 4} rx={14} fill="none" stroke={COLOR.ink} strokeWidth={5} />
        ) : (
          <>
            <rect width={SQ} height={SQ} rx={14} fill={near ? COLOR.cobalt : COLOR.ink} />
            <text
              x={SQ / 2}
              y={SQ / 2}
              textAnchor="middle"
              dominantBaseline="central"
              fontFamily={FONT.mono}
              fontSize={44}
              fontWeight={WEIGHT.bold}
              fill={COLOR.paper}
            >
              {String(i).padStart(2, '0')}
            </text>
          </>
        )}
      </g>,
    );
  }
  return <g opacity={opacity}>{cells}</g>;
}

/** The strip with its playback echoes: the same strip at fixed frame offsets, fading with speed. */
function StripLayer() {
  const frame = useFrame();
  const t = frame / FPS;
  const p = playhead(t);
  const n = Math.min(Math.max((speed(t) - A) / B, 0), 1);
  const whip = whipOffset(frame, 0, sec(0.4), 1400, EASE.out);
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      <Strip p={p - 0.7} x0={whip} opacity={0.45 * n} echo />
      <Strip p={p - 0.35} x0={whip} opacity={0.7 * n} echo />
      <Strip p={p} x0={whip} opacity={1} />
      <rect x={PLAY_X - 3} y={STRIP_Y - 60} width={6} height={SQ + 120} fill={COLOR.cobalt} />
      <path d={`M ${PLAY_X - 18} ${STRIP_Y - 66} L ${PLAY_X + 18} ${STRIP_Y - 66} L ${PLAY_X} ${STRIP_Y - 40} Z`} fill={COLOR.cobalt} />
    </FrameSvg>
  );
}

/** The ruler: ticks slide at 0.4 of the strip's speed (parallax), its baseline draws on first. */
function Ruler() {
  const frame = useFrame();
  const p = playhead(frame / FPS);
  const shift = (((-p * PITCH * 0.4) % 32) + 32) % 32;
  let ticks = '';
  for (let k = -2; k < 64; k++) {
    const x = GRAPH.x0 + k * 32 + shift;
    if (x < GRAPH.x0 || x > GRAPH.x1) continue;
    const len = k % 4 === 0 ? 26 : 14;
    ticks += `M ${x.toFixed(1)} ${RULER_Y} L ${x.toFixed(1)} ${RULER_Y + len} `;
  }
  const draw = ramp(frame, sec(0.2), sec(0.6), EASE.out);
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      <DrawPath d={`M ${GRAPH.x0} ${RULER_Y} L ${GRAPH.x1} ${RULER_Y}`} progress={draw} stroke={COLOR.ink} width={3} />
      <path d={ticks} stroke={COLOR.ink} strokeWidth={3} fill="none" opacity={draw} />
    </FrameSvg>
  );
}

/** The speed curve draws on across the beat; a dot rides its current point with a timeline cursor. */
function SpeedGraph() {
  const frame = useFrame();
  const draw = ramp(frame, sec(0.2), DURATION - sec(0.2), LINEAR);
  const x = GRAPH.x0 + (frame / DURATION) * (GRAPH.x1 - GRAPH.x0);
  const y = GRAPH.base - speed(frame / FPS) * GRAPH.scale;
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      <line x1={GRAPH.x0} y1={GRAPH.base} x2={GRAPH.x1} y2={GRAPH.base} stroke={COLOR.dim} strokeWidth={3} opacity={0.5} />
      <DrawPath d={SPEED_D} progress={draw} stroke={COLOR.cobalt} width={8} />
      <line x1={x} y1={GRAPH.base - 150} x2={x} y2={GRAPH.base} stroke={COLOR.ink} strokeWidth={3} />
      <circle cx={x} cy={y} r={12} fill={COLOR.cobalt} />
    </FrameSvg>
  );
}

/** The ball on its lane: crosses on the same ramp as the strip, with a fading frame-echo trail. */
function BallLane() {
  const frame = useFrame();
  const t = frame / FPS;
  const trail = [
    { d: 3, o: 0.4 },
    { d: 6, o: 0.22 },
    { d: 9, o: 0.1 },
  ];
  const ticks = [];
  for (let i = 0; i < N; i++) {
    const x = BALL_X0 + (i / SPAN) * (BALL_X1 - BALL_X0);
    ticks.push(<line key={i} x1={x} y1={BALL_Y - 40} x2={x} y2={BALL_Y - 26} stroke={COLOR.dim} strokeWidth={3} />);
  }
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      <line x1={BALL_X0} y1={BALL_Y} x2={BALL_X1} y2={BALL_Y} stroke={COLOR.dim} strokeWidth={3} opacity={0.5} />
      {ticks}
      {trail.map((s) => (
        <circle key={s.d} cx={ballX(playhead(t - s.d / FPS))} cy={BALL_Y} r={26} fill={COLOR.cobalt} opacity={s.o} />
      ))}
      <circle cx={ballX(playhead(t))} cy={BALL_Y} r={26} fill={COLOR.cobalt} />
    </FrameSvg>
  );
}

function Beat5() {
  const frame = useFrame();
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.paper}>
        <StripLayer />
        <Ruler />
        <SpeedGraph />
        <BallLane />
        <div data-block="headline" style={{ display: 'contents' }}>
          <MaskText lines={['Time is a', 'keyframe.']} start={6} size={190} left={96} top={80} stagger={4} duration={18} />
        </div>
        <FrameSvg width={WIDTH} height={HEIGHT}>
          <DrawPath d="M 100 494 C 300 486, 600 500, 922 490" progress={ramp(frame, sec(0.9), 30, EASE.inOut)} stroke={COLOR.cobalt} width={9} />
        </FrameSvg>
        <div
          style={{
            position: 'absolute',
            left: 1380,
            top: 64,
            fontFamily: FONT.mono,
            fontWeight: WEIGHT.bold,
            fontSize: 44,
            lineHeight: 1,
            color: COLOR.ink,
            fontVariantNumeric: 'tabular-nums',
            whiteSpace: 'pre',
          }}
        >
          {timecode(sec(15) + frame)}
        </div>
        <div
          style={{
            position: 'absolute',
            left: 1380,
            top: 150,
            fontFamily: FONT.mono,
            fontWeight: WEIGHT.bold,
            fontSize: 280,
            lineHeight: 1,
            color: COLOR.cobalt,
            fontVariantNumeric: 'tabular-nums',
            whiteSpace: 'pre',
          }}
        >
          {String(Math.min(N - 1, Math.floor(playhead(frame / FPS) + 0.02))).padStart(2, '0')}
        </div>
        <div
          style={{
            position: 'absolute',
            left: GRAPH.x0,
            top: 746,
            fontFamily: FONT.mono,
            fontWeight: WEIGHT.regular,
            fontSize: 40,
            lineHeight: 1,
            color: COLOR.ink,
          }}
        >
          speed
        </div>
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v2-beat5" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat5} />;
}
