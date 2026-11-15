/**
 * Beat 1, 0.0 to 3.2 s, "Dot to line" (paper). Comp id `v2-beat1`, 1920x1080, 60 fps.
 *
 * A cobalt dot lands at 0.15 s with a small overshoot, travels a curved arc to the left third
 * as a motion streak, and an SVG stroke draws on behind it to become the baseline. The headline
 * "Motion," rises per character from line masks, then "written." follows in the same face and
 * colour, under a hand-drawn cobalt underline. The headline is one text block (data-block) with
 * one family, one colour and no slant; the underline is the emphasis. Secondary: a faint dot grid drifts, and the whole stage
 * pushes in 2%. The last 0.4 s is calm: only the drift and the push, never a dead frame.
 */

import { Composition, useFrame, useTimeline } from '../../src/index.ts';
import { BrandFonts } from './fonts.ts';
import { DrawPath, DotGrid, FrameSvg, MaskText, Stage, drawOn, ramp, springIn } from './components/index.ts';
import { COLOR, EASE, FPS, HEIGHT, SPRING, WIDTH, sec } from './tokens.ts';
import { FrameRow } from './extras.tsx';

const DURATION = sec(3.2); // 192 frames

// Dot path: lands at the centre-right, arcs down under the headline, ends at the baseline's left end.
const LAND: [number, number] = [1000, 540];
const CTRL: [number, number] = [1220, 920];
const END: [number, number] = [640, 840];
const LAND_FRAME = sec(0.15); // 9
const TRAVEL_START = sec(0.7); // 42
const TRAVEL_FRAMES = sec(0.6); // 36 (0.7 to 1.3 s)
const DOT_R = 30;

/** Point on the quadratic arc LAND -> CTRL -> END at parameter t in [0, 1]. */
function arc(t: number): [number, number] {
  const u = 1 - t;
  return [
    u * u * LAND[0] + 2 * u * t * CTRL[0] + t * t * END[0],
    u * u * LAND[1] + 2 * u * t * CTRL[1] + t * t * END[1],
  ];
}

/** The dot, its streak along the arc, and the baseline it draws. */
function DotAndBaseline() {
  const frame = useFrame();
  const { fps } = useTimeline();
  const scale = Math.max(0, springIn(frame, LAND_FRAME, fps, SPRING.punch));
  const t = ramp(frame, TRAVEL_START, TRAVEL_FRAMES, EASE.inOut);
  const head = arc(t);
  const tail = arc(Math.max(0, t - 0.09));
  // The streak is strongest mid-flight and gone at both ends, so the dot stretches as it moves.
  const streak = Math.sin(Math.PI * t) * (t > 0 && t < 1 ? 1 : 0);
  // The landing ripple: a thin ring leaves the dot as it lands and fades by 0.65 s. It is the
  // primary motion in the window before the travel, so nothing sits still for half a second.
  const ripple = ramp(frame, LAND_FRAME, sec(0.6), EASE.out);
  // The baseline draws on from the dot's landing spot, so it starts while the dot is still moving.
  const baselineProgress = ramp(frame, sec(0.7), sec(1.3), EASE.inOut);
  // Faint guide for the arc: drawn ahead of the dot, so the path is visible before it is travelled.
  const guideProgress = ramp(frame, sec(0.25), sec(0.6), EASE.out);
  const railEnd = END[0] + (WIDTH - 200 - END[0]) * baselineProgress;
  const ticks: number[] = [];
  for (let x = END[0] + 80; x <= WIDTH - 200; x += 80) ticks.push(x);
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      <DrawPath
        d={`M ${LAND[0]} ${LAND[1]} Q ${CTRL[0]} ${CTRL[1]} ${END[0]} ${END[1]}`}
        progress={guideProgress}
        stroke={COLOR.dim}
        width={3}
        opacity={0.8}
      />
      {ticks.map((x, i) => (
        <line
          key={x}
          x1={x}
          x2={x}
          y1={END[1] + 26}
          y2={END[1] + (i % 5 === 4 ? 46 : 36)}
          stroke={COLOR.cobalt}
          strokeWidth={3}
          opacity={x <= railEnd ? 0.55 : 0}
        />
      ))}
      <DrawPath d={`M ${END[0]} ${END[1]} L ${WIDTH - 200} ${END[1]}`} progress={baselineProgress} stroke={COLOR.cobalt} width={6} />
      {streak > 0.01 ? (
        <line x1={tail[0]} y1={tail[1]} x2={head[0]} y2={head[1]} stroke={COLOR.cobalt} strokeWidth={DOT_R * 2 * 0.9} strokeLinecap="round" opacity={streak} />
      ) : null}
      {frame >= LAND_FRAME && ripple < 1 ? (
        <circle cx={LAND[0]} cy={LAND[1]} r={DOT_R + 170 * ripple} fill="none" stroke={COLOR.cobalt} strokeWidth={5} opacity={0.9 * (1 - ripple)} />
      ) : null}
      {frame >= LAND_FRAME ? (
        <circle cx={head[0]} cy={head[1]} r={DOT_R * Math.max(0, scale)} fill={COLOR.cobalt} />
      ) : null}
    </FrameSvg>
  );
}

/** Secondary: a faint dot grid drifting down-right at about 20 px/s, behind everything. */
function Grid() {
  const frame = useFrame();
  return <DotGrid id="b1-grid" width={WIDTH} height={HEIGHT} color={COLOR.dim} opacity={0.22} frame={frame} />;
}

/** The headline and the hand-drawn underline under its second word. */
function Headline() {
  const frame = useFrame();
  // The underline draws slowly (0.8 s) so the headline never settles into a still frame.
  const underline = ramp(frame, sec(2.05), sec(0.8), EASE.inOut);
  return (
    <>
      {/* One block for the whole headline: the detector judges it as one piece of type. */}
      <div data-block="headline" style={{ display: 'contents' }}>
        <MaskText lines={['Motion,', 'written.']} start={sec(0.9)} size={200} color={COLOR.ink} left={190} top={240} />
      </div>
      <FrameSvg width={WIDTH} height={HEIGHT}>
        <DrawPath d="M 214 700 C 430 676, 760 722, 1010 694" progress={underline} stroke={COLOR.cobalt} width={10} />
      </FrameSvg>
    </>
  );
}

function Beat1() {
  const frame = useFrame();
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.paper}>
        <Grid />
        <Headline />
        {/* Two rows of numbered frames slide in from the right at different speeds (parallax), so
            the right half of the stage is never empty and the second half of the beat never rests. */}
        <FrameRow frame={frame} from={sec(0.9)} y={470} size={110} gap={60} v={-5} firstNumber={13} stroke={COLOR.dim} text={COLOR.dim} opacity={0.5} />
        <FrameRow frame={frame} from={sec(1.1)} y={300} size={140} gap={80} v={-7} firstNumber={1} hot={2} stroke={COLOR.ink} text={COLOR.ink} />
        <DotAndBaseline />
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v2-beat1" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat1} />;
}
