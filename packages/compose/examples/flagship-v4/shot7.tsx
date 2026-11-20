/**
 * Shot 7 — resolve (240 frames, 4.0 s)
 *
 * Frame 0 is the same six-pixel pinhole shot 6 ended on, on the same black, so the act break is one
 * continuous image across two comps. The iris then opens in 44 frames and the film's last card is
 * already there: the wordmark, the chip that opened the film, and one line under it.
 *
 * The chip is the same rect shot 1 closed on and shot 2 opened on: the film ends on the object it
 * started with, which is the only ornament this cut allows itself.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { Camera, Ground, Label, Lines, Pill, Stream } from './stage.tsx';
import { CHIP, COLOR, EASE_OUT, FPS, HEIGHT, TYPE, WIDTH, mix, progress } from './look.ts';

const DURATION = 240;
const NIGHT = '#05070B';

function Shot7() {
  const frame = useFrame();
  // EASE_OUT: the hole is six pixels on frame 0, exactly where shot 6 left it, and is already
  // opening on frame 1 — the act break has no rest on either side of the cut.
  const open = progress(frame, 0, 44, EASE_OUT);
  const iris = mix(6, 1500, open);
  const rise = progress(frame, 26, 34);
  // After it lands, the card keeps climbing for the rest of the shot: nothing in this film rests.
  const climb = 46 * progress(frame, 60, 180);
  const markY = mix(300, 260, rise) - climb;
  const markBlur = 12 * (1 - rise);
  const chipY = CHIP.y - climb;
  const capY = 660 - climb;
  return (
    <>
      <BrandFonts />
      <div style={{ position: 'absolute', inset: 0, background: COLOR.ground1 }}>
        <Ground />
        <Camera start={1392} frames={DURATION}>
          <Stream start={1392} />
          {/* The card's own credits, running under it: what the film is made of, going past. */}
          <Lines
            start={1392}
            top={700}
            bottom={980}
            speed={4.73}
            rows={[
              'type: Lato, 400 and 700, tracking -0.02',
              'sound: CC0 library, mastered to -14 LUFS',
              'joins: six, carried, 0 px on the ink box',
            ]}
          />
          {frame >= 24 ? (
            <Label x={160} y={markY} size={TYPE.display} weight={700} blur={markBlur}>
              kinema
            </Label>
          ) : null}
          {frame >= 34 ? (
            <>
              <Pill x={CHIP.x} y={chipY} w={CHIP.w} h={CHIP.h} r={CHIP.r} />
              <Label x={CHIP.tx} y={CHIP.ty - climb} size={CHIP.size} weight={700}>
                Make a film.
              </Label>
            </>
          ) : null}
          {frame >= 52 ? (
            <Label x={160} y={capY} size={TYPE.sub} weight={400} tracking="0" color={COLOR.muted}>
              type one line
            </Label>
          ) : null}
        </Camera>
        {iris < 1490 ? (
          <div
            style={{
              position: 'absolute',
              inset: 0,
              background: `radial-gradient(circle at 960px 540px, rgba(5,7,11,0) ${iris.toFixed(1)}px, ${NIGHT} ${(iris + 2).toFixed(1)}px)`,
            }}
          />
        ) : null}
      </div>
    </>
  );
}

export default function Root() {
  return (
    <Composition
      id="v4-shot7"
      width={WIDTH}
      height={HEIGHT}
      fps={FPS}
      durationInFrames={DURATION}
      component={Shot7}
    />
  );
}
