/**
 * Shot 1 — "Make a film." (216 frames, 3.6 s)
 *
 * One proposition, on screen from frame 0: a film begins as one line of language. The line is set
 * at display size on the lit ground and the camera is already moving when the shot starts.
 *
 * The shot's whole job is the join: at 96–172 the line settles from 116 px into the 46 px label of
 * a white chip, and the chip is exactly where shot 2's chip is. Cut on the settle, and the join has
 * nothing to hide: the same string, the same family, the same position on both sides.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { Camera, Ground, Label, Lines, Pill, Stream } from './stage.tsx';
import { CHIP, COLOR, FPS, HEIGHT, TYPE, WIDTH, mix, progress } from './look.ts';

const DURATION = 216;
const LINE = 'Make a film.';

function Shot1() {
  const frame = useFrame();
  // The settle: 76 frames, the corpus bell. The pill grows first, so the line has somewhere to land.
  const settle = progress(frame, 96, 76);
  const grow = progress(frame, 88, 84);
  const size = mix(TYPE.display, CHIP.size, settle);
  const x = mix(160, CHIP.tx, settle);
  // The line drifts up 26 px before it settles, so the shot is moving from frame 0 and the chip
  // still lands exactly where shot 2 has it.
  const rise = 26 * progress(frame, 0, 96);
  const y = mix(430 - rise, CHIP.ty, settle);
  const h = CHIP.h * grow;
  return (
    <>
      <BrandFonts />
      <div style={{ position: 'absolute', inset: 0, background: COLOR.ground1 }}>
        <Ground />
        <Camera start={0} frames={DURATION}>
          <Stream start={0} />
          {/* The film's script, running before the first line is chosen: one line of language becomes
              the whole film, so the shot shows the whole script and then pulls one line out of it. */}
          <Lines
            start={0}
            top={96}
            bottom={400}
            speed={5.8}
            rows={[
              'Make a film. One line of language, nothing else',
              'a 30-second film about light, typed in one go',
              'check main: 0 errors, six joins, 0 px drift',
              'kinema: the film that checks itself, frame by frame',
            ]}
          />
          {grow > 0 ? (
            <Pill
              x={CHIP.x}
              y={CHIP.y + (CHIP.h - h) / 2}
              w={CHIP.w * grow}
              h={h}
              r={Math.min(CHIP.r, h / 2)}
            />
          ) : null}
          <Label x={x} y={y} size={size} weight={700}>
            {LINE}
          </Label>
        </Camera>
      </div>
    </>
  );
}

export default function Root() {
  return (
    <Composition
      id="v4-shot1"
      width={WIDTH}
      height={HEIGHT}
      fps={FPS}
      durationInFrames={DURATION}
      component={Shot1}
    />
  );
}
