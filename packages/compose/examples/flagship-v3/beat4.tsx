/**
 * Flagship v3, beat 4: "Same input, same pixels." 4.0 s (comp `v3-beat4`, 240 frames).
 *
 * Two renders of frame 120 of the same project, and their hashes typed out side by side. The
 * hashes come from data/04-render-a.json and data/04-render-b.json, which the capture script
 * produced by rendering the frame twice; the film asserts nothing the files do not say.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { FrameSvg, Stage, ramp } from '../flagship-v2/components/index.ts';
import { COLOR, FONT, FPS, HEIGHT, TYPE, WEIGHT, WIDTH, sec } from '../flagship-v2/tokens.ts';
import { Camera, creep } from './camera.tsx';
import a from './data/04-render-a.json';
import b from './data/04-render-b.json';

const DURATION = sec(4.0); // 240 frames
const HASH_A = String(a.frame_hash);
const HASH_B = String(b.frame_hash);
const SAME = HASH_A === HASH_B;
const TYPE_AT = 40;
const EACH = 2; // frames per character, two columns at once
const SHOWN = 32; // characters of each hash that fit at 40 px

const PLATE = { y: 180, w: 560, h: 315 } as const;

/** A frame thumbnail: the two plates are drawn by the same function, which is the point. */
function Plate({ x, label }: { x: number; label: string }) {
  return (
    <>
      <div
        style={{
          position: 'absolute',
          left: x,
          top: PLATE.y,
          width: PLATE.w,
          height: PLATE.h,
          background: COLOR.paper,
          border: `2px solid ${COLOR.dim}`,
        }}
      />
      <div
        style={{
          position: 'absolute',
          left: x,
          top: PLATE.y + PLATE.h + 18,
          fontFamily: FONT.mono,
          fontSize: TYPE.min,
          color: COLOR.dim,
        }}
      >
        {label}
      </div>
    </>
  );
}

function Beat4() {
  const frame = useFrame();
  const live = frame >= TYPE_AT;
  const chars = live ? Math.min(SHOWN, Math.floor((frame - TYPE_AT) / EACH)) : 0;
  const done = chars >= SHOWN;
  const check = ramp(frame, TYPE_AT + SHOWN * EACH + 8, 16);
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.ink}>
        <Camera frames={DURATION}>
        <div
          style={{
            position: 'absolute',
            left: 120,
            top: 90,
            fontFamily: FONT.mono,
            fontSize: TYPE.label,
            color: COLOR.paper,
          }}
        >
          kin render --frame 120 · twice
        </div>
        <Plate x={120} label="frame-a.png" />
        <Plate x={1240} label="frame-b.png" />

        {/* the two plates show the same picture twice, at the same offsets */}
        <FrameSvg width={WIDTH} height={HEIGHT}>
          {[120, 1240].map((x, i) => (
            <g key={i}>
              <rect x={x + 180} y={PLATE.y + 96} width={120} height={120} rx={14} fill={COLOR.cobalt} />
              <circle cx={x + 400} cy={PLATE.y + 156} r={54} fill={COLOR.mint} />
              <rect x={x + 40} y={PLATE.y + 250} width={480} height={6} fill={COLOR.ink} />
            </g>
          ))}
        </FrameSvg>

        <div style={{ position: 'absolute', left: 120, top: 620, fontFamily: FONT.mono, fontSize: TYPE.code, color: COLOR.paper, whiteSpace: 'nowrap' }}>
          {HASH_A.slice(0, chars)}
        </div>
        <div style={{ position: 'absolute', left: 1240, top: 620, fontFamily: FONT.mono, fontSize: TYPE.code, color: COLOR.paper, whiteSpace: 'nowrap' }}>
          {HASH_B.slice(0, chars)}
        </div>
        {done ? (
          <div
            style={{
              position: 'absolute',
              left: 120,
              top: 800,
              opacity: check,
              fontFamily: FONT.sans,
              fontWeight: WEIGHT.bold,
              fontSize: TYPE.title,
              color: SAME ? COLOR.mint : COLOR.coral,
            }}
          >
            {SAME ? 'identical' : 'different'}
          </div>
        ) : null}
        {done ? (
          <div style={{ position: 'absolute', left: 120, top: 980, opacity: check, fontFamily: FONT.mono, fontSize: TYPE.min, color: COLOR.dim }}>
            frame_hash · deterministic tier, cached by content
          </div>
        ) : null}
        {/* the comparison being read: a rule that sweeps both hashes once they are complete */}
        {done ? (
          <div
            style={{
              position: 'absolute',
              left: 120 + creep(frame, TYPE_AT + SHOWN * EACH + 8, 840),
              top: 596,
              width: 40,
              height: 3,
              background: COLOR.mint,
              opacity: check,
            }}
          />
        ) : null}
        </Camera>
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v3-beat4" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat4} />;
}
