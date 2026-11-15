/**
 * Beat 7, 22.0 to 24.5 s in the film (a 2.5 s comp), "Resolve". Comp id `v2-beat7`.
 *
 * The payoff. Tiles, a ring, a numeral "19" echo and a mint pill from the hits converge and shrink
 * into one point, a cobalt disk floods the frame from it, a paper ring resolves out of the flood and
 * shrinks to a rounded play triangle that springs in and settles, a paper disk floods back from the
 * centre so the triangle turns solid cobalt on paper, and the wordmark "Kinema" (Lato 700) and the
 * line "Motion for agents." (Lato regular, dim) reveal by a bottom-up mask. Everything has landed by
 * 1.3 s; the last 1.2 s is a hold with a barely perceptible push-in (the Stage push).
 *
 * Background path: ink (the last hit's colour, so the cut from B6 is continuous), cobalt (the flood),
 * paper (the resolve). The storyboard's "cobalt to paper" is kept; the ink start is the one change.
 */

import { Composition, useFrame, useTimeline } from '../../src/index.ts';
import { BrandFonts } from './fonts.ts';
import { DrawPath, FrameSvg, Stage, ramp, springIn, wipeClip } from './components/index.ts';
import { COLOR, EASE, FONT, FPS, HEIGHT, SPRING, WEIGHT, WIDTH, sec } from './tokens.ts';

const DURATION = sec(2.5); // 150 frames
const CX = WIDTH / 2; // 960
const FOCUS_Y = 360; // the collapse point, the flood centre and the triangle share one centre
const FLOOD_R = 1250; // covers the frame corners from the focus point (about 1200 px)

const DISK_AT = 12; // the cobalt disk starts to grow as the objects reach the centre
const DISK_DUR = 24;
const RING_AT = 30;
const RING_DUR = 16;
const TRI_AT = 44;
const PAPER_AT = 54;
const PAPER_DUR = 14;
const WORD_AT = 62;
const TAG_AT = 68;
const TRI_CX = CX;
const TRI_CY = FOCUS_Y;

/** The objects that collapse: tiles and a ring from the hits, a numeral "19" echo and a mint pill. */
type Obj =
  | { kind: 'tile'; x: number; y: number; s: number; fill: string; delay: number }
  | { kind: 'ring'; x: number; y: number; r: number; delay: number }
  | { kind: 'num'; x: number; y: number; delay: number }
  | { kind: 'pill'; x: number; y: number; delay: number };

const OBJECTS: Obj[] = [
  { kind: 'tile', x: 260, y: 230, s: 150, fill: COLOR.paper, delay: 0 },
  { kind: 'tile', x: 1560, y: 210, s: 150, fill: COLOR.cobalt, delay: 2 },
  { kind: 'tile', x: 200, y: 760, s: 150, fill: COLOR.cobalt, delay: 1 },
  { kind: 'tile', x: 1600, y: 760, s: 150, fill: COLOR.paper, delay: 3 },
  { kind: 'ring', x: 1300, y: 470, r: 110, delay: 1 },
  { kind: 'ring', x: 520, y: 400, r: 70, delay: 4 },
  { kind: 'num', x: 560, y: 760, delay: 2 },
  { kind: 'pill', x: 1330, y: 880, delay: 0 },
];

/** Pure position and scale of a collapsing object: travels to the centre, shrinks, then is gone. */
function place(o: Obj, f: number): { x: number; y: number; k: number } {
  const p = ramp(f, o.delay, 18, EASE.in);
  return { x: o.x + (CX - o.x) * p, y: o.y + (FOCUS_Y - o.y) * p, k: 1 - 0.85 * p };
}

function Collapse() {
  const frame = useFrame();
  if (frame >= 20) return null;
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      {OBJECTS.map((o, i) => {
        const { x, y, k } = place(o, frame);
        const spin = (frame * 6 * (i % 2 === 0 ? 1 : -1)) * (Math.PI / 180);
        if (o.kind === 'tile') {
          const h = o.s * k;
          return (
            <rect
              key={i}
              x={x - h / 2}
              y={y - h / 2}
              width={h}
              height={h}
              rx={20 * k}
              fill={o.fill}
              transform={`rotate(${(spin * 180) / Math.PI} ${x} ${y})`}
            />
          );
        }
        if (o.kind === 'ring') {
          return <circle key={i} cx={x} cy={y} r={o.r * k} fill="none" stroke={COLOR.paper} strokeWidth={Math.max(2, 16 * k)} />;
        }
        if (o.kind === 'pill') {
          const w = 260 * k;
          const h = 90 * k;
          return <rect key={i} x={x - w / 2} y={y - h / 2} width={w} height={h} rx={h / 2} fill={COLOR.mint} />;
        }
        return (
          <text
            key={i}
            x={x}
            y={y}
            textAnchor="middle"
            dominantBaseline="central"
            fontFamily={FONT.mono}
            fontWeight={WEIGHT.bold}
            fontSize={Math.max(1, 300 * k)}
            fill={COLOR.paper}
          >
            19
          </text>
        );
      })}
    </FrameSvg>
  );
}

/** The cobalt disk that floods out of the collapse point, then the paper ring that resolves out of it. */
function Flood() {
  const frame = useFrame();
  const disk = FLOOD_R * ramp(frame, DISK_AT, DISK_DUR, EASE.in);
  const ringR = FLOOD_R + (200 - FLOOD_R) * ramp(frame, RING_AT, RING_DUR, EASE.out);
  const ringOpacity = 1 - ramp(frame, TRI_AT, 10, EASE.in);
  const paper = FLOOD_R * ramp(frame, PAPER_AT, PAPER_DUR, EASE.inOut);
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      {disk > 0 ? <circle cx={CX} cy={FOCUS_Y} r={disk} fill={COLOR.cobalt} /> : null}
      {frame >= RING_AT && frame < PAPER_AT + PAPER_DUR ? (
        <circle cx={CX} cy={FOCUS_Y} r={ringR} fill="none" stroke={COLOR.paper} strokeWidth={56} opacity={ringOpacity} />
      ) : null}
      {paper > 0 ? <circle cx={CX} cy={FOCUS_Y} r={paper} fill={COLOR.paper} /> : null}
    </FrameSvg>
  );
}

/** The play triangle: rounded, cobalt with a paper outline, springs in and settles. */
function Triangle() {
  const frame = useFrame();
  const { fps } = useTimeline();
  if (frame < TRI_AT) return null;
  const s = Math.max(0, springIn(frame, TRI_AT, fps, SPRING.punch));
  const d = 'M 870 250 L 870 470 L 1070 360 Z';
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      <g transform={`translate(${TRI_CX} ${TRI_CY}) scale(${s.toFixed(4)}) translate(${-TRI_CX} ${-TRI_CY})`}>
        {/* A paper halo (visible on cobalt, invisible on paper) and the cobalt triangle with rounded corners. */}
        <path d={d} fill={COLOR.paper} stroke={COLOR.paper} strokeWidth={60} strokeLinejoin="round" />
        <path d={d} fill={COLOR.cobalt} stroke={COLOR.cobalt} strokeWidth={36} strokeLinejoin="round" />
      </g>
    </FrameSvg>
  );
}

/** The wordmark and the line, each revealed by a bottom-up mask. */
function Wordmark() {
  const frame = useFrame();
  const word = ramp(frame, WORD_AT, 12, EASE.out);
  const tag = ramp(frame, TAG_AT, 10, EASE.out);
  return (
    <>
      <div
        data-block="wordmark"
        style={{
          position: 'absolute',
          left: 0,
          top: 560,
          width: WIDTH,
          textAlign: 'center',
          fontFamily: FONT.sans,
          fontWeight: WEIGHT.bold,
          fontSize: 240,
          lineHeight: 1,
          color: COLOR.ink,
          clipPath: wipeClip(word, 'down'),
        }}
      >
        Kinema
      </div>
      <div
        data-block="tagline"
        style={{
          position: 'absolute',
          left: 0,
          top: 772,
          width: WIDTH,
          textAlign: 'center',
          fontFamily: FONT.sans,
          fontStyle: 'normal',
          fontWeight: WEIGHT.regular,
          fontSize: 110,
          // A taller line box keeps the descender of "g" inside the wipe's clip.
          lineHeight: 1.25,
          color: COLOR.dim,
          clipPath: wipeClip(tag, 'down'),
        }}
      >
        Motion for agents.
      </div>
    </>
  );
}

function Beat7() {
  const frame = useFrame();
  // The collapse runs on ink; the flood and the resolve paint over it, so one layer order serves all.
  return (
    <>
      <BrandFonts />
      <Stage background={frame < PAPER_AT ? COLOR.ink : COLOR.paper}>
        <Flood />
        <Collapse />
        <Triangle />
        <Wordmark />
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v2-beat7" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat7} />;
}
