/**
 * Flagship v3, beat 3: "The engine checks its own work." 4.5 s (comp `v3-beat3`, 270 frames).
 *
 * The findings are the real ones in data/03-check-before.json — a comp with a shutter of 0, an
 * exit-only join and three strobing whips — and the fix is the real run in
 * data/03-check-after.json, which reports no findings at all. The codes, the counts and the
 * doc hash on screen are read from those files.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { Stage, ramp } from '../flagship-v2/components/index.ts';
import { COLOR, FONT, FPS, HEIGHT, TYPE, WEIGHT, WIDTH, sec } from '../flagship-v2/tokens.ts';
import { Camera, creep } from './camera.tsx';
import before from './data/03-check-before.json';
import after from './data/03-check-after.json';

const DURATION = sec(4.5); // 270 frames
const FIX_AT = 150;
const COUNTS = Object.entries(before.counts as Record<string, number>);
const TOTAL = COUNTS.reduce((n, [, c]) => n + c, 0);
const HASH = String(after.doc_hash).slice(0, 16);

const mono = (size: number, color: string, weight: number = WEIGHT.regular) =>
  ({ position: 'absolute', fontFamily: FONT.mono, fontSize: size, lineHeight: 1.2, color, fontWeight: weight, whiteSpace: 'nowrap' }) as const;

function Beat3() {
  const frame = useFrame();
  const fixed = frame >= FIX_AT;
  const out = ramp(frame, FIX_AT, 14);
  const stamp = ramp(frame, FIX_AT + 8, 16);
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.paper}>
        <Camera frames={DURATION}>
        <div style={{ ...mono(TYPE.label, COLOR.ink, WEIGHT.bold), left: 110, top: 96 }}>
          kin check --comp main
        </div>

        {/* the findings, one bar each, sized by count; the list creeps up toward the fix */}
        <div style={{ position: 'absolute', inset: 0, transform: `translateY(${-creep(frame, 40, 9).toFixed(2)}px)` }}>
        {COUNTS.map(([code, count], i) => {
          const at = 24 + i * 14;
          if (frame < at) return null;
          const grow = ramp(frame, at, 16);
          // The findings stay on screen after the fix: the colour is what changes, because the page
          // has to keep saying what was wrong while the proof lands under it.
          const tone = fixed ? COLOR.mint : COLOR.coral;
          return (
            <div key={code}>
              <div style={{ ...mono(TYPE.code, tone), left: 110, top: 210 + i * 92, opacity: fixed ? 0.55 + 0.45 * out : 1 }}>{code}</div>
              <div
                style={{
                  position: 'absolute',
                  left: 560,
                  top: 210 + i * 92,
                  width: (count / TOTAL) * 620 * grow,
                  height: 40,
                  background: tone,
                  borderRadius: 6,
                  opacity: fixed ? 0.35 : 1,
                }}
              />
              <div style={{ ...mono(TYPE.min, COLOR.ink), left: 560 + (count / TOTAL) * 620 * grow + 16, top: 214 + i * 92 }}>
                {count}
              </div>
            </div>
          );
        })}
        </div>

        {/* the layer that is wrong, pulsing while the findings stand */}
        <div
          style={{
            position: 'absolute',
            left: 1290,
            top: 210,
            width: 520,
            height: 96,
            borderRadius: 12,
            background: COLOR.cobalt,
            opacity: fixed ? 0.25 : 0.4 + 0.6 * Math.abs(Math.sin((frame / 30) * Math.PI)),
          }}
        />
        <div style={{ ...mono(TYPE.min, COLOR.paper), left: 1310, top: 246 }}>shot-b · whip</div>

        {/* the fix, and the clean result */}
        {fixed ? (
          <>
            <div style={{ ...mono(TYPE.code, COLOR.ink), left: 110, top: 210 + COUNTS.length * 92 + 30, opacity: out }}>
              apply --fix · {TOTAL} findings → 0
            </div>
            <div style={{ ...mono(TYPE.title, COLOR.mint, WEIGHT.bold), left: 110, top: 470, opacity: stamp }}>
              ok: true
            </div>
            <div style={{ ...mono(TYPE.label, COLOR.ink), left: 110, top: 640, opacity: stamp }}>
              0 errors · 0 warnings
            </div>
            <div style={{ ...mono(TYPE.min, COLOR.dim), left: 110, top: 706, opacity: stamp }}>
              doc_hash {HASH}…
            </div>
          </>
        ) : null}
        </Camera>
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v3-beat3" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat3} />;
}
