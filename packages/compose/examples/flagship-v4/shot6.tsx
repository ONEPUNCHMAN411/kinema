/**
 * Shot 6 — cut into motion (240 frames, 4.0 s)
 *
 * The shot opens on the far side of shot 5's exit: `Cut into motion.` arrives 240 px to the right
 * of its resting place, blurred to 22 px, and the blur decays to nothing over 26 frames while the
 * word slides home. That decay is the join — shot 5 left in a smear, this one lands out of one.
 *
 * Then the act break: at 150 an iris starts closing over the frame. It never quite closes — it
 * stops at a six-pixel hole, because a black frame that holds for three frames is a render that
 * failed, and because the pinhole of light is the thing shot 7 opens.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { Camera, Ground, Label, Lines, Pill, Stream } from './stage.tsx';
import { COLOR, EASE_IN, FIELD, FPS, HEIGHT, TYPE, WIDTH, mix, progress } from './look.ts';

const DURATION = 240;
const LINE = 'Cut into motion.';
const HEAD = 'a 30-second film about light';
const NIGHT = '#05070B';

function Shot6() {
  const frame = useFrame();
  const land = progress(frame, 0, 26);
  const x = 160 + 240 * (1 - land);
  const blur = 22 * (1 - land);
  // Once it has landed the line keeps climbing, so the two seconds before the iris are not a hold.
  const climb = 40 * progress(frame, 26, 124);
  // EASE_IN, not the bell: the bell comes to rest as the ring reaches the pinhole, which left the
  // last 0.6 s of the act break with nothing changing. Accelerating into black keeps the ring moving
  // until the final frame.
  const close = progress(frame, 130, 86, EASE_IN);
  const iris = mix(1500, 6, close);
  return (
    <>
      <BrandFonts />
      <div style={{ position: 'absolute', inset: 0, background: COLOR.ground1 }}>
        <Ground />
        <Camera start={1152} frames={DURATION}>
          <Stream start={1152} />
          {/* The shot argues that a cut is motion, so the vocabulary of the argument goes past. */}
          <Lines
            start={1152}
            top={96}
            bottom={370}
            speed={12.9}
            rows={[
              'what arrives is already moving, and faster',
              'blur 22 px on both sides of the cut',
              'one gesture, two shots, no preset between',
            ]}
          />
          {/* The header shot 5 carried stays exactly where it was: the cut takes the pill and the
              word, not the field, so the one sharp thing on screen is continuous across the seam. */}
          <Pill x={FIELD.x} y={FIELD.y} w={FIELD.w} h={FIELD.h} r={FIELD.r} />
          <Label x={FIELD.tx} y={FIELD.y + 32} size={FIELD.size} weight={400} tracking="0">
            {HEAD}
          </Label>
          <Label x={x} y={430 - climb} size={TYPE.display} weight={700} blur={blur}>
            {LINE}
          </Label>
        </Camera>
        {close > 0 ? (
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
      id="v4-shot6"
      width={WIDTH}
      height={HEIGHT}
      fps={FPS}
      durationInFrames={DURATION}
      component={Shot6}
    />
  );
}
