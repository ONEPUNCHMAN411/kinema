/**
 * Flagship v3, beat 1: "A film starts as one command." 3.5 s (comp `v3-beat1`, 210 frames at 60 fps).
 *
 * A terminal types `kin new film`; when the line commits, the real result from
 * data/01-kin-new.json prints line by line (ok, project, version, doc_hash). Beside it a blank
 * 1080p frame carries a running timecode, and the timeline under it gets its first layer bar.
 *
 * Three things move on their own clocks: the caret and the typing, the JSON lines revealing
 * downward, and the timeline bar growing from 0 to one second of film.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { Stage } from '../flagship-v2/components/index.ts';
import { Camera, creep } from './camera.tsx';
import { COLOR, FONT, FPS, HEIGHT, TYPE, WEIGHT, WIDTH, sec } from '../flagship-v2/tokens.ts';
import { ramp } from '../flagship-v2/components/index.ts';
import kinNew from './data/01-kin-new.json';

const DURATION = sec(3.5); // 210 frames

const COMMAND = 'kin new film';
const TYPE_FROM = 8;
const TYPE_EACH = 4; // frames per character
const PRESS_AT = TYPE_FROM + COMMAND.length * TYPE_EACH + 4;

const HASH = String(kinNew.doc_hash);
const LINES = [
  `{ "ok": ${kinNew.ok},`,
  `  "project": "${kinNew.project}",`,
  `  "version": ${kinNew.version},`,
  `  "doc_hash": "${HASH.slice(0, 16)}…" }`,
];
const LINE_AT = PRESS_AT + 14;
const LINE_EACH = 9;

/** The frame plate: 16:9 inside a 1 px border, with the timecode under it. */
const PLATE = { x: 1010, y: 190, w: 760, h: 428 } as const;
const BAR_AT = LINE_AT + LINES.length * LINE_EACH + 6;

const mono = (size: number, color: string, weight = WEIGHT.regular) =>
  ({ position: 'absolute', fontFamily: FONT.mono, fontSize: size, lineHeight: 1.25, color, fontWeight: weight, whiteSpace: 'nowrap' }) as const;

function timecode(frame: number): string {
  const f = frame % FPS;
  const s = Math.floor(frame / FPS);
  return `00:00:${String(s).padStart(2, '0')}:${String(f).padStart(2, '0')}`;
}

function Beat1() {
  const frame = useFrame();
  const typed = Math.min(COMMAND.length, Math.max(0, Math.floor((frame - TYPE_FROM) / TYPE_EACH)));
  const caretOn = frame < PRESS_AT || Math.floor(frame / 15) % 2 === 0;
  const entered = frame >= PRESS_AT;
  const bar = ramp(frame, BAR_AT, 36);
  // The plate appears as the command is being typed: you watch the frame you are making arrive.
  const plate = ramp(frame, 4, 20);
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.ink}>
        <Camera frames={DURATION}>
        {/* terminal */}
        <div style={{ ...mono(TYPE.code, COLOR.paper), left: 120, top: 150, fontWeight: WEIGHT.bold }}>
          kin
        </div>
        <div style={{ ...mono(TYPE.code, COLOR.paper), left: 120, top: 220 }}>
          <span style={{ color: COLOR.mint }}>$ </span>
          {COMMAND.slice(0, typed)}
          <span style={{ opacity: caretOn ? 1 : 0, color: COLOR.cobalt }}>▌</span>
        </div>
        {LINES.map((line, i) => {
          const at = LINE_AT + i * LINE_EACH;
          if (frame < at) return null;
          return (
            <div key={i} style={{ ...mono(TYPE.code, i === 0 ? COLOR.mint : COLOR.dim), left: 120, top: 290 + i * 54 }}>
              {line}
            </div>
          );
        })}

        {/* the blank frame the command made, and its timecode */}
        <div
          style={{
            position: 'absolute',
            left: PLATE.x,
            top: PLATE.y,
            width: PLATE.w,
            height: PLATE.h,
            border: `2px solid ${COLOR.dim}`,
            background: COLOR.paper,
            opacity: plate,
            transform: `scale(${(0.97 + 0.03 * plate).toFixed(4)})`,
          }}
        />
        <div style={{ ...mono(TYPE.code, COLOR.dim), left: PLATE.x, top: PLATE.y + PLATE.h + 22 }}>
          {timecode(frame)}
        </div>
        <div style={{ ...mono(TYPE.label, COLOR.paper), left: PLATE.x + PLATE.w - 150, top: PLATE.y + PLATE.h + 20 }}>
          1920×1080
        </div>

        {/* the timeline, and its first layer */}
        <div style={{ position: 'absolute', left: PLATE.x, top: 760, width: PLATE.w, height: 4, background: COLOR.ink2 }} />
        {bar > 0 ? (
          <div
            style={{
              position: 'absolute',
              left: PLATE.x,
              top: 736,
              width: 120 * bar,
              height: 52,
              background: COLOR.cobalt,
              borderRadius: 8,
            }}
          />
        ) : null}
        {entered ? (
          <div style={{ ...mono(TYPE.min, COLOR.dim), left: PLATE.x + 140, top: 744 }}>first layer</div>
        ) : null}
        {/* the playhead keeps sweeping the one second the film has so far */}
        <div
          style={{
            position: 'absolute',
            left: PLATE.x + creep(frame, BAR_AT + 36, 96),
            top: 726,
            width: 2,
            height: 62,
            background: COLOR.mint,
            opacity: bar,
          }}
        />
        </Camera>
      </Stage>
    </>
  );
}

export default function Root() {
  // WIDTH and HEIGHT are the film's frame; referenced so the file states its own size.
  void WIDTH;
  void HEIGHT;
  return <Composition id="v3-beat1" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat1} />;
}
