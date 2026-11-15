/**
 * Flagship v3, beat 6: "Cameras follow smooth, checkable paths." A 3.5 s fly-through (comp id
 * `v3-beat6`, 210 frames at 60 fps) over a street of real CC0 building modules (beat6-scene.ts, assets
 * fetched by assets/fetch.py) on the beat 6 rig (beat6-rig.ts): a 180 frame push with a minimum-jerk
 * time profile, no roll, then a 30 frame hold. The models load through studio.ts; the frame holds
 * until they have arrived.
 *
 * No headline over the scene. A small inset (560 by 260 px, bottom right, 48 px from the edges) is
 * a paper panel that plots the real per-frame camera speed from data/06-rig-kinematics.json, the
 * file rig-kinematics.ts writes from the same rig. The cobalt line draws on in step with the camera
 * move, a dim line marks the speed limit, and a cobalt dot rides the line's head. The text is read
 * from that file too: the peak speed, the speed limit and the number of rig problems (mint square
 * when there are none).
 *
 * Three layers move on their own clocks: the camera (the rig), the inset line (linear in frames,
 * so the x axis is time), and a secondary drift (the key light's slow azimuth sway, which keeps the
 * frame moving through the final hold).
 *
 * Determinism: every value is a pure function of the frame and of the captured JSON.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { ThreeCanvas, useGltf, useHdr } from '../../src/three/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { DrawPath, FrameSvg, Stage } from '../flagship-v2/components/index.ts';
import { COLOR, FONT, FPS, HEIGHT, TYPE, WIDTH } from '../flagship-v2/tokens.ts';
import { BEAT6_DURATION, BEAT6_MOVE_FRAMES, BEAT6_RIG } from './beat6-rig.ts';
import { HAZE, setupScene, updateScene } from './beat6-scene.ts';
import rigData from './data/06-rig-kinematics.json';

/** CC0 assets from Poly Haven, fetched by assets/fetch.py (see assets/CREDITS.json). */
const CITY = {
  apartment: 'assets/city/modular_urban_apartments_facade/modular_urban_apartments_facade.gltf',
  factory: 'assets/city/modular_factory_facade/modular_factory_facade.gltf',
  lamp: 'assets/city/street_lamp_01/street_lamp_01.gltf',
  hdr: 'assets/city/shanghai_riverside_2k.hdr',
} as const;

/** The inset: a paper panel at the bottom right, 48 px in from the frame edges. */
const INSET = { x: WIDTH - 48 - 560, y: HEIGHT - 48 - 260, w: 560, h: 260 } as const;
/** The plot inside the inset: x from the left margin across, y from the limit line down to zero. */
const PLOT = {
  left: INSET.x + 28,
  width: 504,
  zeroY: INSET.y + 236,
  /** Pixels per world unit per second: the limit line sits at PLOT.height above zero. */
  scale: 124 / BEAT6_RIG.maxSpeed,
} as const;
const LIMIT_Y = PLOT.zeroY - BEAT6_RIG.maxSpeed * PLOT.scale;

const SPEED: readonly number[] = rigData.speed;
const PEAK = rigData.peak_speed.toFixed(2);
const PROBLEMS = rigData.problems.length;

/** Plot x for a frame: the move's frames span the plot width, so the line ends where the push ends. */
function plotX(frame: number): number {
  return PLOT.left + (Math.min(frame, BEAT6_MOVE_FRAMES) / BEAT6_MOVE_FRAMES) * PLOT.width;
}

/** Plot y for the captured speed at a frame (speed[i] is the step from frame i to i + 1). */
function plotY(frame: number): number {
  const v = SPEED[Math.min(frame, SPEED.length - 1)] ?? 0;
  return PLOT.zeroY - v * PLOT.scale;
}

/** The whole speed line as an SVG path, from frame 0 to the end of the push. */
function speedPath(): string {
  const parts: string[] = [];
  for (let i = 0; i <= BEAT6_MOVE_FRAMES; i += 1) {
    parts.push(`${i === 0 ? 'M' : 'L'} ${plotX(i).toFixed(2)} ${plotY(i).toFixed(2)}`);
  }
  return parts.join(' ');
}

const SPEED_PATH = speedPath();

const TEXT_BOX = { position: 'absolute', fontFamily: FONT.mono, fontSize: TYPE.code, lineHeight: 1, color: COLOR.ink, whiteSpace: 'nowrap' } as const;

function Beat6() {
  const frame = useFrame();
  // The line draws in step with the push: its length is the frame's share of the move.
  const draw = Math.min(1, Math.max(0, frame / BEAT6_MOVE_FRAMES));
  const headX = plotX(frame);
  const headY = plotY(frame);
  const apartment = useGltf(CITY.apartment);
  const factory = useGltf(CITY.factory);
  const lamp = useGltf(CITY.lamp);
  const hdr = useHdr(CITY.hdr);
  const ready = apartment !== undefined && factory !== undefined && lamp !== undefined && hdr !== undefined;
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.ink}>
        {ready ? (
          <ThreeCanvas
            camera={{ fov: BEAT6_RIG.fov, near: 0.05, far: 130 }}
            background={HAZE}
            setup={(scene, renderer) =>
              setupScene(scene, renderer, { apartment: apartment.scene, factory: factory.scene, lamp: lamp.scene, hdr })
            }
            update={updateScene}
            shutter={180}
            samples={2}
          />
        ) : null}
        <FrameSvg width={WIDTH} height={HEIGHT}>
          <rect x={INSET.x} y={INSET.y} width={INSET.w} height={INSET.h} fill={COLOR.paper} />
          <line x1={PLOT.left} y1={PLOT.zeroY} x2={PLOT.left + PLOT.width} y2={PLOT.zeroY} stroke={COLOR.ink} strokeWidth={2} />
          <line
            x1={PLOT.left}
            y1={LIMIT_Y}
            x2={PLOT.left + PLOT.width}
            y2={LIMIT_Y}
            stroke={COLOR.dim}
            strokeWidth={3}
            strokeDasharray="12 10"
          />
          <DrawPath d={SPEED_PATH} progress={draw} stroke={COLOR.cobalt} width={6} />
          <circle cx={headX} cy={headY} r={9} fill={COLOR.cobalt} />
          <rect x={PLOT.left + PLOT.width - 278} y={INSET.y + 22} width={16} height={16} fill={PROBLEMS === 0 ? COLOR.mint : COLOR.coral} />
        </FrameSvg>
        <div style={{ ...TEXT_BOX, left: PLOT.left, top: INSET.y + 18, fontWeight: 700 }}>{`peak ${PEAK}`}</div>
        <div style={{ ...TEXT_BOX, left: PLOT.left + PLOT.width - 244, top: INSET.y + 18 }}>
          {`${PROBLEMS} problem${PROBLEMS === 1 ? '' : 's'}`}
        </div>
        <div style={{ ...TEXT_BOX, left: PLOT.left, width: PLOT.width, textAlign: 'right', top: INSET.y + 66 }}>
          {`limit ${BEAT6_RIG.maxSpeed.toFixed(1)}`}
        </div>
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v3-beat6" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={BEAT6_DURATION} component={Beat6} />;
}
