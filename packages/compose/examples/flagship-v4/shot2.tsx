/**
 * Shot 2 — the ask (240 frames, 4.0 s)
 *
 * Shot 1's chip is already here on frame 0, so the cut is a match. Under it a field opens and a line
 * types itself one character every 8 frames: `a 30-second film about light`. The shot ends
 * mid-word, with the caret still on: that is the join. Shot 3 opens with the same field, the same
 * position, the same size, and the word finished.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { Camera, Ground, Label, Lines, Pill, Stream } from './stage.tsx';
import { CHIP, COLOR, FPS, FIELD, HEIGHT, WIDTH, mix, progress } from './look.ts';

const DURATION = 240;
const LINE = 'a 30-second film about light';
const TYPE_FROM = 24;
const PER_CHAR = 8;

/** The caret is a pipe glyph in the same run, so it sits exactly at the end of the line. */
function caretOn(frame: number): boolean {
  return Math.floor(frame / 16) % 2 === 0;
}

function Shot2() {
  const frame = useFrame();
  const typed = Math.min(LINE.length, Math.max(0, Math.floor((frame - TYPE_FROM) / PER_CHAR)));
  const line = LINE.slice(0, typed) + (caretOn(frame) ? '|' : '');
  const fieldIn = progress(frame, 8, 44);
  const fieldY = FIELD.y + mix(56, 0, fieldIn);
  // The chip leaves before the cut rather than at it: an object that vanishes exactly on a join is
  // the one thing the join cannot hide. A fade out to nothing, then the element goes.
  const chip = 1 - progress(frame, 204, 30);
  return (
    <>
      <BrandFonts />
      <div style={{ position: 'absolute', inset: 0, background: COLOR.ground1 }}>
        <Ground />
        <Camera start={216} frames={DURATION}>
          <Stream start={216} />
          {/* What is being asked, and the shots it is asked for. */}
          <Lines
            start={216}
            top={96}
            bottom={400}
            speed={6.55}
            rows={[
              'type one line, say what it is about',
              'the ask, typed: a 30-second film about light',
              'no menus, no timeline, no transition to pick',
              'the film writes itself, one proposition per shot',
            ]}
          />
          {chip > 0 ? (
            <div style={{ position: 'absolute', left: 0, top: 0, opacity: chip }}>
              <Pill x={CHIP.x} y={CHIP.y} w={CHIP.w} h={CHIP.h} r={CHIP.r} />
              <Label x={CHIP.tx} y={CHIP.ty} size={CHIP.size} weight={700}>
                Make a film.
              </Label>
            </div>
          ) : null}
          {fieldIn > 0 ? (
            <>
              <Pill x={FIELD.x} y={fieldY} w={FIELD.w} h={FIELD.h} r={FIELD.r} />
              <Label x={FIELD.tx} y={fieldY + 32} size={FIELD.size} weight={400} tracking="0">
                {line}
              </Label>
            </>
          ) : null}
        </Camera>
      </div>
    </>
  );
}

export default function Root() {
  return (
    <Composition
      id="v4-shot2"
      width={WIDTH}
      height={HEIGHT}
      fps={FPS}
      durationInFrames={DURATION}
      component={Shot2}
    />
  );
}
