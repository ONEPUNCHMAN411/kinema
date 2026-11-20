/**
 * Flagship v3, beat 7: "Motion for agents." 3.0 s (comp `v3-beat7`, 180 frames).
 *
 * A cobalt field, the wordmark, the line, and the one command. The wordmark and the line reveal
 * by a bottom-up mask; the command types itself once, then everything holds for 1.0 s with a
 * barely perceptible push-in. Three clocks: the two masks, the typing, and the push.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { Stage, pushScale, ramp, wipeClip } from '../flagship-v2/components/index.ts';
import { COLOR, FONT, FPS, HEIGHT, TYPE, WEIGHT, WIDTH, sec } from '../flagship-v2/tokens.ts';
import { Camera } from './camera.tsx';

const DURATION = sec(3.0); // 180 frames
const WORD_AT = 6;
const TAG_AT = 20;
const CMD_AT = 34;
const COMMAND = 'kin new film';
const EACH = 3;

function Beat7() {
  const frame = useFrame();
  const word = ramp(frame, WORD_AT, 14);
  const tag = ramp(frame, TAG_AT, 12);
  const typed = Math.min(COMMAND.length, Math.max(0, Math.floor((frame - CMD_AT) / EACH)));
  const progress = Math.min(1, frame / DURATION);
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.cobalt}>
        <Camera frames={DURATION} zoom={0.24} pan={{ x: 70, y: -22 }}>
        <div style={{ position: 'absolute', left: 0, top: 0, width: WIDTH, height: HEIGHT, transform: `scale(${pushScale(progress).toFixed(4)})` }}>
          <div
            data-block="wordmark"
            style={{
              position: 'absolute',
              left: 0,
              top: 330,
              width: WIDTH,
              textAlign: 'center',
              fontFamily: FONT.sans,
              fontWeight: WEIGHT.bold,
              fontSize: 240,
              lineHeight: 1,
              color: COLOR.paper,
              clipPath: wipeClip(word, 'down'),
            }}
          >
            Kinema
          </div>
          <div
            data-block="tagline"
            style={{
              position: 'absolute',
              left: 0,
              top: 570,
              width: WIDTH,
              textAlign: 'center',
              fontFamily: FONT.sans,
              fontWeight: WEIGHT.regular,
              fontSize: 96,
              lineHeight: 1.25,
              color: COLOR.paper,
              opacity: 0.85,
              clipPath: wipeClip(tag, 'down'),
            }}
          >
            Motion for agents.
          </div>
          <div
            style={{
              position: 'absolute',
              left: 0,
              top: 760,
              width: WIDTH,
              textAlign: 'center',
              fontFamily: FONT.mono,
              fontSize: TYPE.code,
              color: COLOR.paper,
              whiteSpace: 'nowrap',
            }}
          >
            <span style={{ opacity: 0.6 }}>$ </span>
            {COMMAND.slice(0, typed)}
          </div>
          {/* the resolve: one rule drawing across the field until the last frame */}
          <div
            style={{
              position: 'absolute',
              left: 360,
              top: 880,
              width: 1200 * Math.min(1, Math.max(0, (frame - 26) / (DURATION - 26))),
              height: 3,
              background: COLOR.paper,
              opacity: 0.55,
            }}
          />
        </div>
        </Camera>
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v3-beat7" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat7} />;
}
