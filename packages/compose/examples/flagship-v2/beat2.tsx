/**
 * Beat 2, 3.2 to 7.0 s in the film (a 3.8 s comp), "Code to cards" (ink). Comp id `v2-beat2`.
 *
 * Left: a flat code window enters from below with a few degrees of tilt that settles, and types
 * six kin ops in syntax colours at 34 characters a second with a blinking cursor. Each line
 * commits with a highlight sweep; a cobalt connector draws from it to an object on the stage
 * card. The objects assemble a play-button tile: a rounded square, a circle, a ring that draws
 * on, a rounded triangle, then a mint status dot and a progress bar. The connectors fade once
 * their object has landed. Secondary: both panels float 6 px out of phase; the stage grid pans.
 */

import { Composition, useFrame, useTimeline } from '../../src/index.ts';
import { BrandFonts } from './fonts.ts';
import {
  Card,
  CodeWindow,
  Connector,
  DotGrid,
  DrawPath,
  FrameSvg,
  Stage,
  codeLayout,
  codeSchedule,
  float,
  ramp,
  springIn,
} from './components/index.ts';
import { COLOR, EASE, FPS, HEIGHT, RADIUS, SPRING, TYPE, WIDTH, sec } from './tokens.ts';
import { Ticker } from './extras.tsx';

const DURATION = sec(3.8); // 228 frames

const LINES = [
  'kin new demo',
  'kin compose bake shot',
  'kin apply --ops a.json',
  'kin check --fix',
  'kin render -o film.mp4',
  'kin verify --render',
];
const TYPE_START = 20;
const CPS = 34;
const SCHED = codeSchedule(LINES, TYPE_START, CPS);
const LAYOUT = codeLayout(TYPE.code);

const WIN = { left: 110, top: 230, width: 900, height: 600 };
const CARD = { left: 1100, top: 230, width: 720, height: 600 };
/** Connectors start just right of the code window, at the centre of each committed line. */
const CONN_X = WIN.left + WIN.width + 16;
const CX = CARD.left + CARD.width / 2; // 1460
const CY = CARD.top + CARD.height / 2; // 530
const SQUARE = 300;
const CIRCLE_R = 104;
const RING_R = 128;
const MINT_AT: [number, number] = [CARD.left + 48, CARD.top + 48];
const BAR = { x: CARD.left + 48, y: CARD.top + 522, w: CARD.width - 96, h: 8 };

/** Y of line i's centre, in comp px. */
function lineCentre(i: number): number {
  return WIN.top + LAYOUT.firstLineY + i * LAYOUT.lineH + TYPE.code / 2;
}

/** Frame when object i starts to appear: one 10-frame draw-on after its line commits. */
function landFrame(i: number): number {
  return SCHED.commit[i]! + 10;
}

/** Scale about the tile centre, for the spring-in of each object. */
function scaleAboutCentre(s: number): string {
  return `translate(${CX} ${CY}) scale(${s}) translate(${-CX} ${-CY})`;
}

/** The code window, entering from below with a tilt that settles, floating 6 px. */
function Code() {
  const frame = useFrame();
  const enterY = (1 - ramp(frame, 0, sec(0.6), EASE.out)) * 260;
  const tilt = 8 * (1 - ramp(frame, 0, sec(1.2), EASE.out));
  return (
    <div style={{ position: 'absolute', inset: 0, perspective: 2200 }}>
      <div
        style={{
          position: 'absolute',
          inset: 0,
          transformOrigin: '50% 100%',
          transform: `translateY(${enterY + float(frame, 6, 240, 0)}px) rotateX(${tilt}deg)`,
        }}
      >
        <CodeWindow lines={LINES} start={TYPE_START} cps={CPS} left={WIN.left} top={WIN.top} width={WIN.width} height={WIN.height} fontSize={TYPE.code} title="ops.json" />
      </div>
    </div>
  );
}

/** The stage card: enters with a short settle, floats 6 px out of phase with the code window. */
function StageCard() {
  const frame = useFrame();
  const p = ramp(frame, sec(0.1), sec(0.6), EASE.out);
  return (
    <div
      style={{
        position: 'absolute',
        inset: 0,
        transform: `translateY(${(1 - p) * 120 + float(frame, 6, 240, 120)}px) scale(${0.96 + 0.04 * p})`,
        transformOrigin: '50% 50%',
      }}
    >
      <Card left={CARD.left} top={CARD.top} width={CARD.width} height={CARD.height} fill={COLOR.paper} radius={RADIUS.card}>
        <DotGrid id="b2-card-grid" width={CARD.width} height={CARD.height} color={COLOR.dim} opacity={0.2} frame={frame} pxPerSec={14} />
      </Card>
    </div>
  );
}

/** The four tile objects and the status pair, each landing on its line's commit. */
function Tile() {
  const frame = useFrame();
  const { fps } = useTimeline();
  const square = Math.max(0, springIn(frame, landFrame(0), fps, SPRING.punch));
  const circle = Math.max(0, springIn(frame, landFrame(1), fps, SPRING.punch));
  const ring = ramp(frame, landFrame(2), sec(0.27), EASE.inOut);
  const triangle = Math.max(0, springIn(frame, landFrame(3), fps, SPRING.punch));
  const mint = Math.max(0, springIn(frame, landFrame(4), fps, SPRING.punch));
  const bar = ramp(frame, landFrame(5), sec(0.25), EASE.out);
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      <g transform={scaleAboutCentre(square)}>
        <rect x={CX - SQUARE / 2} y={CY - SQUARE / 2} width={SQUARE} height={SQUARE} rx={56} fill={COLOR.cobalt} />
      </g>
      <g transform={scaleAboutCentre(circle)}>
        <circle cx={CX} cy={CY} r={CIRCLE_R} fill={COLOR.paper} />
      </g>
      <DrawPath
        d={`M ${CX - RING_R} ${CY} A ${RING_R} ${RING_R} 0 1 0 ${CX + RING_R} ${CY} A ${RING_R} ${RING_R} 0 1 0 ${CX - RING_R} ${CY}`}
        progress={ring}
        stroke={COLOR.paper}
        width={12}
      />
      <g transform={scaleAboutCentre(triangle)}>
        <path
          d={`M ${CX - 44} ${CY - 54} L ${CX - 44} ${CY + 54} L ${CX + 60} ${CY} Z`}
          fill={COLOR.cobalt}
          stroke={COLOR.cobalt}
          strokeWidth={18}
          strokeLinejoin="round"
        />
      </g>
      <circle cx={MINT_AT[0]} cy={MINT_AT[1]} r={12 * mint} fill={COLOR.mint} />
      <rect x={BAR.x} y={BAR.y} width={BAR.w} height={BAR.h} rx={4} fill={COLOR.dim} opacity={0.35} />
      <rect x={BAR.x} y={BAR.y} width={BAR.w * bar} height={BAR.h} rx={4} fill={COLOR.cobalt} />
    </FrameSvg>
  );
}

/** One cobalt connector per committed line, from the line to the object's anchor, then fading. */
function Connectors() {
  const frame = useFrame();
  const anchors: [number, number][] = [
    [CX - SQUARE / 2, CY],
    [CX - CIRCLE_R, CY],
    [CX - RING_R, CY],
    [CX - 44, CY],
    MINT_AT,
    [BAR.x, BAR.y + BAR.h / 2],
  ];
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      {anchors.map((anchor, i) => {
        const draw = ramp(frame, SCHED.commit[i]!, 10, EASE.out);
        const fade = 1 - ramp(frame, landFrame(i) + 14, sec(0.2), EASE.in);
        return (
          <g key={i} opacity={fade}>
            <Connector from={[CONN_X, lineCentre(i)]} to={anchor} progress={draw} color={COLOR.cobalt} width={3} />
          </g>
        );
      })}
    </FrameSvg>
  );
}

function Beat2() {
  const frame = useFrame();
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.ink}>
        <Ticker frame={frame} y={100} color={COLOR.dim} v={4} opacity={0.45} />
        <Ticker frame={frame} y={1010} color={COLOR.dim} v={-6} opacity={0.45} />
        <StageCard />
        <Code />
        <Connectors />
        <Tile />
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v2-beat2" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat2} />;
}
