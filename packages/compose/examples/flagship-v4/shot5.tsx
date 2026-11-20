/**
 * Shot 5 — every frame (216 frames, 3.6 s)
 *
 * Shot 4's pill and its `0 errors` label are here on frame 0. The pill stays exactly where it is
 * while its label counts the film's own length (`1632 frames`) and then becomes the phrase the shot
 * is about (`every frame`): one container, three states, no entrance. A second line lands under it
 * at 88: `0 overlaps`.
 *
 * Then it leaves, and it leaves fast. From 150 the label and the pill are pushed 140 px to the
 * right, shrunk and blurred to 18 px, so the last frame of the shot is a smear travelling out. Shot
 * 6 opens with a word arriving out of a 22 px smear on the same frame edge. Both sides are live and
 * both sides are blurred: that is the speed-blur join, and there is nothing to see at the cut.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { Camera, Ground, Label, Lines, Pill, Stream } from './stage.tsx';
import { COLOR, FIELD, FPS, HEIGHT, HERO, TYPE, WIDTH, mix, progress } from './look.ts';

const DURATION = 216;
const LINE = 'a 30-second film about light';
const FRAMES_IN_FILM = 1632;

function labelFor(frame: number): string {
  if (frame < 40) return '0 errors';
  if (frame < 88) return `${FRAMES_IN_FILM} frames`;
  return 'every frame';
}

function Shot5() {
  const frame = useFrame();
  const leave = progress(frame, 150, 66);
  const blur = 18 * leave;
  const dx = 140 * leave;
  const size = mix(HERO.size, 70, leave);
  // Continues the climb shot 4 started: its last frame has the pill at -20, this one opens there.
  const lift = -20 - 20 * progress(frame, 0, DURATION);
  return (
    <>
      <BrandFonts />
      <div style={{ position: 'absolute', inset: 0, background: COLOR.ground1 }}>
        <Ground />
        <Camera start={936} frames={DURATION}>
          <Stream start={936} />
          {/* Every frame of the film, counted: the shot is about 1632 of them, so they go past. */}
          <Lines
            start={936}
            top={96}
            bottom={560}
            speed={5.65}
            rows={[
              'frame 0001 / 1632, the line settles',
              'frame 0272 / 1632, the field types itself',
              'frame 0544 / 1632, the row becomes a pill',
              'frame 0816 / 1632, the check answers',
              'frame 1088 / 1632, the film counts itself',
              'frame 1632 / 1632, nothing in it rests',
            ]}
          />
          <Pill x={FIELD.x} y={FIELD.y} w={FIELD.w} h={FIELD.h} r={FIELD.r} />
          <Label x={FIELD.tx} y={FIELD.y + 32} size={FIELD.size} weight={400} tracking="0">
            {LINE}
          </Label>
          <div
            style={{
              position: 'absolute',
              left: HERO.x + dx * 0.4,
              top: HERO.y + lift,
              width: HERO.w - 120 * leave,
              height: HERO.h,
              borderRadius: HERO.r,
              background: COLOR.surface,
              border: `1.5px solid ${COLOR.edge}`,
              boxShadow: '0 28px 64px rgba(20,40,84,0.13)',
              filter: blur <= 0.01 ? 'none' : `blur(${(blur * 0.7).toFixed(2)}px)`,
            }}
          />
          <Label
            x={HERO.tx + dx}
            y={mix(HERO.ty + lift, HERO.ty + 8 + lift, leave)}
            size={size}
            weight={700}
            blur={blur}
          >
            {labelFor(frame)}
          </Label>
          {frame >= 88 && leave < 0.02 ? (
            <Label x={HERO.tx} y={920 + lift} size={TYPE.data} weight={400} tracking="0" color={COLOR.muted}>
              0 overlaps
            </Label>
          ) : null}
        </Camera>
      </div>
    </>
  );
}

export default function Root() {
  return (
    <Composition
      id="v4-shot5"
      width={WIDTH}
      height={HEIGHT}
      fps={FPS}
      durationInFrames={DURATION}
      component={Shot5}
    />
  );
}
