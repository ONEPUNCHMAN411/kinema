/**
 * Beat 4, 10.5 to 15.0 s in the film (a 4.5 s comp), "Depth" (ink, real three.js). Comp id `v2-beat4`.
 *
 * A real three.js scene (beat4-scene.ts) fills the frame: a skyline of rounded slabs over an ink2
 * ground, lit by a hemisphere and one key light. One motivated camera push runs on the camera rig
 * (src/three/rig.ts) over 3.3 s, with no roll, a 35 degree lens and speed limits, then holds for 1.2 s
 * while the headline reveals through mask lines: "Depth, not" over "decoration." in one face and one
 * colour (paper on ink), with a cobalt bar under the second line. The 3D layer uses a 180 degree shutter.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { ThreeCanvas } from '../../src/three/index.ts';
import { BrandFonts } from './fonts.ts';
import { DrawPath, FrameSvg, MaskText, Stage, ramp } from './components/index.ts';
import { setupScene, SETTLE_FRAME, updateScene } from './beat4-scene.ts';
import { COLOR, EASE, FPS, HEIGHT, TYPE, WIDTH, sec } from './tokens.ts';

const DURATION = sec(4.5); // 270 frames
const TITLE_LINES = ['Depth, not', 'decoration.'];

function Beat4() {
  const frame = useFrame();
  // The bar under "decoration." draws in once the title has settled: the emphasis is the bar.
  const bar = ramp(frame, SETTLE_FRAME + 24, 30, EASE.inOut);
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.ink}>
        <ThreeCanvas
          camera={{ fov: 35, near: 0.1, far: 400 }}
          setup={setupScene}
          update={updateScene}
          shutter={180}
          samples={8}
        />
        <div data-block="title" style={{ display: 'contents' }}>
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
        </div>
        <FrameSvg width={WIDTH} height={HEIGHT}>
          <DrawPath d="M 116 444 C 360 434, 640 452, 868 440" progress={bar} stroke={COLOR.cobalt} width={10} />
        </FrameSvg>
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v2-beat4" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat4} />;
}
