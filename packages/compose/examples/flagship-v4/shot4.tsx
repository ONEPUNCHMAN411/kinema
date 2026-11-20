/**
 * Shot 4 — the check answers (216 frames, 3.6 s)
 *
 * Shot 3's hero pill is here on frame 0 with its label still reading `check main`, so the cut is a
 * carry-over, not a cut. Then the container does the acting: at 56 the label becomes `0 errors`
 * inside the same pill, and at 96 an accent bar sweeps the width of the pill and fills.
 *
 * No new object arrives; the pill that was already on screen changes what it says. That is the
 * container morph, and it is why this shot needs no entrance.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { Camera, Ground, Label, Lines, Pill, Stream } from './stage.tsx';
import { COLOR, FIELD, FPS, HEIGHT, HERO, WIDTH, progress } from './look.ts';

const DURATION = 216;
const LINE = 'a 30-second film about light';
const SWAP_AT = 56;

function Shot4() {
  const frame = useFrame();
  const bench = progress(frame, 60, 110);
  const barWidth = 480 * bench;
  // The pill climbs 20 px through the shot: the join is at the start, the movement is the shot.
  const lift = -20 * progress(frame, 0, DURATION);
  return (
    <>
      <BrandFonts />
      <div style={{ position: 'absolute', inset: 0, background: COLOR.ground1 }}>
        <Ground />
        <Camera start={720} frames={DURATION}>
          <Stream start={720} />
          {/* The check's own output, which is what this shot is about: the rules go past, and the
              one line that matters comes to rest in the pill underneath. */}
          <Lines
            start={720}
            top={96}
            bottom={560}
            speed={8.47}
            rows={[
              'PALETTE: one accent, four neutrals, no cobalt',
              'TYPE-SCALE: 40 px floor, Lato 400 and 700',
              'LAYOUT-SAFE: every line inside the 96 px box',
              'LAYOUT-OVERLAP: no line printed on another',
              'CAMERA: mid-move on every frame of the film',
              'CUE-ALIGN: a sound on each of the six cuts',
            ]}
          />
          <Pill x={FIELD.x} y={FIELD.y} w={FIELD.w} h={FIELD.h} r={FIELD.r} />
          <Label x={FIELD.tx} y={FIELD.y + 32} size={FIELD.size} weight={400} tracking="0">
            {LINE}
          </Label>
          <Pill x={HERO.x} y={HERO.y + lift} w={HERO.w} h={HERO.h} r={HERO.r} />
          <Label x={HERO.tx} y={HERO.ty + lift} size={HERO.size} weight={700}>
            {frame < SWAP_AT ? 'check main' : '0 errors'}
          </Label>
          {barWidth > 0 ? (
            <div
              style={{
                position: 'absolute',
                left: HERO.x + 60,
                top: HERO.y + HERO.h - 48 + lift,
                width: barWidth,
                height: 8,
                borderRadius: 4,
                background: COLOR.accent,
              }}
            />
          ) : null}
        </Camera>
      </div>
    </>
  );
}

export default function Root() {
  return (
    <Composition
      id="v4-shot4"
      width={WIDTH}
      height={HEIGHT}
      fps={FPS}
      durationInFrames={DURATION}
      component={Shot4}
    />
  );
}
