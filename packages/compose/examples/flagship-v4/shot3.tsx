/**
 * Shot 3 — the op that makes the shot (264 frames, 4.4 s)
 *
 * Shot 2's field arrives unchanged on frame 0 with its line finished, and it does not move again:
 * it stays where the previous shot left it and reads as the film's header. A row scrolls up from
 * the bottom of the frame and lands as the op that makes this shot, `check main`. At 150 it grows
 * into the hero pill — the exact rect shot 4 opens on, so the carry-over scroll is the join.
 *
 * Nothing else moves. Every coordinate in this shot is either fixed or travels a short distance
 * into a place nothing else occupies, which is also what keeps every line inside the safe box.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { Camera, Ground, Label, Lines, Pill, Stream } from './stage.tsx';
import { COLOR, FIELD, FPS, HEIGHT, HERO, ROW, TYPE, WIDTH, mix, progress } from './look.ts';

const DURATION = 264;
const LINE = 'a 30-second film about light';
const OP = 'check main';

/** The row rests here before it becomes the hero: one row, low in the frame. */
const ROW_Y = 860;
/** Where the row first appears: inside the safe box, so no frame ever shows a clipped line. */
const ROW_FROM = 930;

function Shot3() {
  const frame = useFrame();
  // The row scrolls up into its slot, then grows into the hero rect.
  const scroll = progress(frame, 36, 64);
  // After it lands the row keeps climbing, so the shot never reads as a still.
  const creep = 22 * progress(frame, 100, 50);
  const rowY = mix(ROW_FROM, ROW_Y, scroll) - creep;
  const grow = progress(frame, 150, 66);
  const x = mix(ROW.x, HERO.x, grow);
  const y = mix(rowY, HERO.y, grow);
  const w = mix(ROW.w, HERO.w, grow);
  const h = mix(ROW.h, HERO.h, grow);
  const r = mix(ROW.r, HERO.r, grow);
  const size = mix(TYPE.data, HERO.size, grow);
  const tx = mix(FIELD.tx, HERO.tx, grow);
  const ty = mix(rowY + 38, HERO.ty, grow);
  return (
    <>
      <BrandFonts />
      <div style={{ position: 'absolute', inset: 0, background: COLOR.ground1 }}>
        <Ground />
        <Camera start={456} frames={DURATION}>
          <Stream start={456} />
          {/* The ops that make this shot, running as they are written. */}
          <Lines
            start={456}
            top={96}
            bottom={560}
            speed={3.15}
            rows={[
              'compose add shot3.tsx --comp v4-shot3',
              'apply add3.ops.json, two layers, one cut',
              'bake v4-shot3 --handles 0, 264 frames',
              'check --comp main: 0 errors, 5 warnings',
              'render --frames all, 1632 frames of light',
              'join three to four: the row becomes the pill, 0 px',
            ]}
          />
          <Pill x={FIELD.x} y={FIELD.y} w={FIELD.w} h={FIELD.h} r={FIELD.r} />
          <Label x={FIELD.tx} y={FIELD.y + 32} size={FIELD.size} weight={400} tracking="0">
            {LINE}
          </Label>
          <Pill x={x} y={y} w={w} h={h} r={r} />
          <Label x={tx} y={ty} size={size} weight={700}>
            {OP}
          </Label>
        </Camera>
      </div>
    </>
  );
}

export default function Root() {
  return (
    <Composition
      id="v4-shot3"
      width={WIDTH}
      height={HEIGHT}
      fps={FPS}
      durationInFrames={DURATION}
      component={Shot3}
    />
  );
}
