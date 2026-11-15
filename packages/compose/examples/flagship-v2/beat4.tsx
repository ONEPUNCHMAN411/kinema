/**
 * Beat 4, 10.5 to 15.0 s in the film (a 4.5 s comp), "Depth" (ink, real three.js). Comp id `v2-beat4`.
 *
 * A real three.js scene (beat4-scene.ts) fills the frame: about 40 flat-shaded rounded slabs in
 * three depth bands. The camera dollies forward on an S-curve with a 3.5 degree roll while the
 * slabs rise in a stagger wave, and it settles at local 3.3 s. Then the headline reveals through
 * mask lines: "Depth, not" over "decoration." (PT Serif italic, cobalt tint on ink).
 */

import { Composition } from '../../src/index.ts';
import { ThreeCanvas } from '../../src/three/index.ts';
import { BrandFonts } from './fonts.ts';
import { MaskText, Stage } from './components/index.ts';
import { setupScene, SETTLE_FRAME, updateScene } from './beat4-scene.ts';
import { COLOR, FPS, HEIGHT, INK_TEXT, TYPE, WIDTH, sec } from './tokens.ts';

const DURATION = sec(4.5); // 270 frames
const TITLE_LINES = [
  'Depth, not',
  [{ text: 'decoration', serif: true, color: INK_TEXT.cobaltTint }, { text: '.' }],
];

function Beat4() {
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.ink}>
        <ThreeCanvas
          camera={{ fov: 38, near: 0.1, far: 400 }}
          setup={setupScene}
          update={updateScene}
        />
        <MaskText
          lines={TITLE_LINES}
          start={SETTLE_FRAME}
          stagger={2}
          duration={18}
          size={TYPE.title}
          color={COLOR.paper}
          left={120}
          top={120}
        />
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v2-beat4" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat4} />;
}
