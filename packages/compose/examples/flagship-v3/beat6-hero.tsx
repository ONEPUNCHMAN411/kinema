/**
 * Flagship v3, beat 6: a hero shot of a real camera (Poly Haven "Camera_01", CC0) on a studio HDRI
 * ("studio_small_09", CC0), at 4.0 s, comp id `v3-beat6-hero` (the skyline beat 6 is beat6.tsx).
 *
 * The model lies on a shadow catcher over a paper ground, lit only by the HDRI and one soft key
 * light (src/three/studio.ts). One camera move runs on the camera rig (src/three/rig.ts): a 3.4 s
 * push that bends in from the right to the front-left of the body, with a minimum-jerk time profile,
 * no roll, and a damped look-at, then holds for the last 0.6 s. The shutter is 180 degrees and the
 * lens is shallow: `aperture` sets the lens radius and `focus` follows the rig's distance to the
 * camera body, so the body stays sharp while the lens front and the back of the body soften.
 *
 * Headline: "Sharp where it counts." in Lato bold, ink on paper (about 17 to 1), set top left and
 * clear of the model. One cobalt bar under the headline draws in once the title has settled.
 *
 * Determinism: every value is a pure function of the frame. The rig, the lens offsets and the
 * shadow map depend only on inputs; nothing reads a clock or Math.random.
 */

import { Composition, useFrame } from '../../src/index.ts';
import {
  normaliseModel,
  rigAt,
  shadowCatcher,
  studioLighting,
  ThreeCanvas,
  useGltf,
  useHdr,
  type RigConfig,
  type ThreeFrameContext,
  type Vec3,
} from '../../src/three/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { DrawPath, FrameSvg, MaskText, Stage, ramp } from '../flagship-v2/components/index.ts';
import { COLOR, EASE, FPS, HEIGHT, TYPE, WIDTH, sec } from '../flagship-v2/tokens.ts';

const DURATION = sec(4.0); // 240 frames
const MOVE_FRAMES = sec(3.4); // 204 frames of push, then a hold
const TITLE_AT = sec(2.4); // 144: the headline starts once the camera has nearly stopped
const TITLE_LINES = ['Sharp where', 'it counts.'];

const MODEL_SRC = 'assets/Camera_01/Camera_01.gltf';
const HDR_SRC = 'assets/studio_small_09_2k.hdr';
/**
 * Longest side of the whole asset after normalising, in world units. The strap loop is the longest
 * part, so the body itself is a little under half of this.
 */
const MODEL_SIZE = 3.0;
/** Turn about the vertical axis, so the camera is seen three-quarter and not end on. */
const MODEL_YAW = -0.9;
/** The camera body's centre after normalising (the glTF bounds, scaled): the focus target. */
const BODY: Vec3 = [0, 0.45, 0];
/** Lens radius in world units. Shallow: about 10 pixels of circle of confusion for half a unit off focus. */
const APERTURE = 0.18;

/** The camera path. It starts wide and to the right, bends in, and ends straight in front of the body. */
const PATH: Vec3[] = [
  [0.6, 1.0, 10.0],
  [0.0, 0.95, 7.0],
  [-0.2, 0.9, 4.4],
];

/** The camera rig for beat 6: one push, a 28 degree lens, no roll, and a damped look-at. */
const RIG: RigConfig = {
  path: PATH,
  fps: FPS,
  start: 0,
  moveFrames: MOVE_FRAMES,
  skew: 0.1,
  lookAhead: 4.4,
  // A small downward aim: the model sits in the lower middle, clear of the headline and its bar.
  aimOffset: [0, -0.3, 0],
  lookHalfLife: 0.25,
  fov: 28,
  maxSpeed: 5,
  maxAccel: 5,
};

/** Focus distance: from the camera to the body centre, so the body is sharp at every frame. */
function focusAt(frame: number): number {
  const p = rigAt(frame, RIG).position;
  return Math.hypot(p[0] - BODY[0], p[1] - BODY[1], p[2] - BODY[2]);
}

function updateCamera({ camera, frame }: ThreeFrameContext): void {
  const pose = rigAt(frame, RIG);
  camera.fov = pose.fov;
  camera.position.set(...pose.position);
  camera.up.set(...pose.up);
  camera.lookAt(...pose.target);
  camera.updateProjectionMatrix();
}

function Beat6() {
  const frame = useFrame();
  const gltf = useGltf(MODEL_SRC);
  const hdr = useHdr(HDR_SRC);
  // The bar under the headline draws in after the title has settled: the emphasis is the bar.
  const bar = ramp(frame, TITLE_AT + 24, 30, EASE.inOut);
  const ready = gltf !== undefined && hdr !== undefined;
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.paper}>
        {ready ? (
          <ThreeCanvas
            camera={{ fov: RIG.fov, near: 0.05, far: 60 }}
            setup={(scene, renderer) => {
              studioLighting(scene, renderer, hdr, { exposure: 1, keyIntensity: 2.2, keyPosition: [3, 6, 4] });
              const model = normaliseModel(gltf, MODEL_SIZE);
              model.rotation.y = MODEL_YAW;
              scene.add(model);
              shadowCatcher(scene, 0, 12, 0.3);
            }}
            update={updateCamera}
            shutter={180}
            samples={16}
            aperture={APERTURE}
            focus={focusAt}
          />
        ) : null}
        <div data-block="title" style={{ display: 'contents' }}>
          <MaskText
            lines={TITLE_LINES}
            start={TITLE_AT}
            stagger={2}
            duration={18}
            size={TYPE.title}
            color={COLOR.ink}
            left={120}
            top={120}
          />
        </div>
        <FrameSvg width={WIDTH} height={HEIGHT}>
          <DrawPath d="M 116 440 C 300 432, 520 446, 760 438" progress={bar} stroke={COLOR.cobalt} width={10} />
        </FrameSvg>
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v3-beat6-hero" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat6} />;
}
