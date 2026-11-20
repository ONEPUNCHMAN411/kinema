/**
 * Flagship v3, beat 2: "Every change is a typed, reversible op." 5.0 s (comp `v3-beat2`, 300 frames).
 *
 * The op lines are the real `kin apply` results in data/02-apply-*.json: each line reveals, its
 * object appears on the stage card, and a connector draws from the line to the object. At 4 s one
 * op is undone by its inverse (data/02-undo-apply.json) and the ring leaves.
 *
 * Three clocks: the lines revealing, the objects landing (with a small overshoot), and the
 * connector strokes drawing.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { DrawPath, FrameSvg, Stage, ramp } from '../flagship-v2/components/index.ts';
import { COLOR, FONT, FPS, HEIGHT, TYPE, WEIGHT, WIDTH, sec } from '../flagship-v2/tokens.ts';
import { Camera } from './camera.tsx';
import stageCard from './data/02-apply-1-stage.json';
import square from './data/02-apply-2-square.json';
import circle from './data/02-apply-3-circle.json';
import ring from './data/02-apply-4-ring.json';
import tile from './data/02-apply-5-tile.json';
import undo from './data/02-undo-apply.json';

const DURATION = sec(5.0); // 300 frames
const CARD = { x: 1010, y: 150, w: 800, h: 620 } as const;
const LINE_AT = 24;
const LINE_EACH = 44;
const UNDO_AT = 246;

type Kind = 'square' | 'circle' | 'ring' | 'tile';

interface Step {
  json: { applied: { op: string; reason: string }[] };
  kind: Kind;
  x: number;
  y: number;
}

const STEPS: Step[] = [
  { json: stageCard, kind: 'square', x: CARD.x + 190, y: CARD.y + 210 },
  { json: square, kind: 'square', x: CARD.x + 400, y: CARD.y + 300 },
  { json: circle, kind: 'circle', x: CARD.x + 580, y: CARD.y + 200 },
  { json: ring, kind: 'ring', x: CARD.x + 300, y: CARD.y + 440 },
  { json: tile, kind: 'tile', x: CARD.x + 570, y: CARD.y + 450 },
];

/** The op line as the CLI prints it, from the captured result. */
function line(step: Step): string {
  const a = step.json.applied[0];
  return `{"op": "${a.op}", "kind": "${step.kind}"}`;
}

function Shape({ kind, x, y, s, gone }: { kind: Kind; x: number; y: number; s: number; gone: boolean }) {
  if (gone || s <= 0) return null;
  if (kind === 'circle') return <circle cx={x} cy={y} r={62 * s} fill={COLOR.paper} />;
  if (kind === 'ring') return <circle cx={x} cy={y} r={70 * s} fill="none" stroke={COLOR.cobalt} strokeWidth={14 * s} />;
  if (kind === 'tile') return <rect x={x - 74 * s} y={y - 74 * s} width={148 * s} height={148 * s} rx={26 * s} fill={COLOR.mint} />;
  return <rect x={x - 62 * s} y={y - 62 * s} width={124 * s} height={124 * s} rx={16 * s} fill={COLOR.cobalt} />;
}

function Beat2() {
  const frame = useFrame();
  const undone = frame >= UNDO_AT;
  const leave = ramp(frame, UNDO_AT, 12);
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.ink}>
        <Camera frames={DURATION}>
        {/* the code side */}
        {STEPS.map((step, i) => {
          const at = LINE_AT + i * LINE_EACH;
          if (frame < at) return null;
          return (
            <div
              key={i}
              style={{
                position: 'absolute',
                left: 110,
                top: 168 + i * 128,
                fontFamily: FONT.mono,
                fontSize: TYPE.code,
                lineHeight: 1.3,
                color: COLOR.mint,
                whiteSpace: 'nowrap',
              }}
            >
              {line(step)}
              <div style={{ color: COLOR.dim, fontSize: TYPE.min, marginTop: 10 }}>
                {step.json.applied[0].reason}
              </div>
            </div>
          );
        })}
        {undone ? (
          <div
            style={{
              position: 'absolute',
              left: 110,
              top: 168 + STEPS.length * 128,
              fontFamily: FONT.mono,
              fontSize: TYPE.code,
              color: COLOR.coral,
              whiteSpace: 'nowrap',
            }}
          >
            {`{"op": "${undo.applied[0].op}"}`}
            <div style={{ color: COLOR.dim, fontSize: TYPE.min, marginTop: 10 }}>{undo.applied[0].reason}</div>
          </div>
        ) : null}

        {/* the stage card */}
        <div
          style={{
            position: 'absolute',
            left: CARD.x,
            top: CARD.y,
            width: CARD.w,
            height: CARD.h,
            background: COLOR.ink2,
            border: `2px solid ${COLOR.dim}`,
            borderRadius: 24,
          }}
        />
        <FrameSvg width={WIDTH} height={HEIGHT}>
          {STEPS.map((step, i) => {
            const at = LINE_AT + i * LINE_EACH + 6;
            const s = ramp(frame, at, 14);
            const isRing = step.kind === 'ring';
            const gone = isRing && undone;
            const draw = ramp(frame, at, 16);
            return (
              <g key={i}>
                <DrawPath
                  d={`M ${120} ${188 + i * 128} Q ${(CARD.x + 120) / 2} ${300 + i * 40} ${step.x - 60} ${step.y}`}
                  progress={draw}
                  stroke={COLOR.cobalt}
                  width={2}
                />
                {/* the objects drift up as the list grows: the stage has depth */}
                <Shape
                  kind={step.kind}
                  x={step.x}
                  y={step.y - 12 * Math.min(1, Math.max(0, frame / (DURATION - 1)))}
                  s={s * (1 - 0.9 * (gone ? leave : 0))}
                  gone={gone && leave >= 1}
                />
              </g>
            );
          })}
        </FrameSvg>
        <div
          style={{
            position: 'absolute',
            left: CARD.x + 24,
            top: CARD.y + 24,
            fontFamily: FONT.mono,
            fontSize: TYPE.min,
            color: COLOR.dim,
          }}
        >
          comp: main
        </div>
        </Camera>
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v3-beat2" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat2} />;
}
