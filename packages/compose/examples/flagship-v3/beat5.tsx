/**
 * Flagship v3, beat 5: "Transitions are velocity-matched pairs." 4.5 s (comp `v3-beat5`, 270 frames).
 *
 * Two shots slide as one strip — the seam travels with them — while the real speed curve from
 * data/05-transitions-apply-push-left.json draws underneath. The numbers on screen (duration,
 * ease, peak px/s, speed_match_error, overlap frames) are that file's continuity block, not typed
 * by hand.
 */

import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from '../flagship-v2/fonts.ts';
import { DrawPath, FrameSvg, Stage, ramp } from '../flagship-v2/components/index.ts';
import { COLOR, FONT, FPS, HEIGHT, TYPE, WEIGHT, WIDTH, sec } from '../flagship-v2/tokens.ts';
import { Camera, creep } from './camera.tsx';
import apply from './data/05-transitions-apply-push-left.json';

const DURATION = sec(4.5); // 270 frames
const MOVE_FROM = 40;
const MOVE_FRAMES = 90; // 1.5 s of travel, then the seam keeps crawling
const SHOT_W = WIDTH;
/** The bell carries the seam to 86% of the frame; the crawl finishes the shot, so it never parks. */
const BELL_TRAVEL = 0.86;
const CRAWL_PX_S = 16;

const CONTINUITY = apply.continuity;
const PEAK = Number(CONTINUITY.out.peak_px_s);
const MATCH_ERROR = Number(CONTINUITY.speed_match_error);
const DURATION_S = Number(apply.duration);
const OVERLAP = Number(apply.overlap_frames);
const EASE = String(apply.ease);

const PLOT = { x: 120, y: 700, w: 1680, h: 220 } as const;

/** Minimum-jerk bell: what a velocity-matched pair looks like when both sides share the ease. */
function bell(t: number): number {
  const x = Math.min(1, Math.max(0, t));
  return x * x * x * (10 - 15 * x + 6 * x * x);
}

function curvePath(): string {
  const parts: string[] = [];
  for (let i = 0; i <= 120; i += 1) {
    const t = i / 120;
    const y = PLOT.y + PLOT.h - bell(t) * PLOT.h;
    parts.push(`${i === 0 ? 'M' : 'L'} ${(PLOT.x + t * PLOT.w).toFixed(2)} ${y.toFixed(2)}`);
  }
  return parts.join(' ');
}

const CURVE = curvePath();

const mono = (size: number, color: string, weight: number = WEIGHT.regular) =>
  ({ position: 'absolute', fontFamily: FONT.mono, fontSize: size, lineHeight: 1.2, color, fontWeight: weight, whiteSpace: 'nowrap' }) as const;

function Beat5() {
  const frame = useFrame();
  const p = ramp(frame, MOVE_FROM, MOVE_FRAMES, (t) => bell(t));
  const seam = SHOT_W * BELL_TRAVEL * p + creep(frame, MOVE_FROM + MOVE_FRAMES, CRAWL_PX_S);
  const draw = ramp(frame, MOVE_FROM + 6, MOVE_FRAMES - 10);
  return (
    <>
      <BrandFonts />
      <Stage background={COLOR.ink}>
        <Camera frames={DURATION}>
        {/* the strip: two live shots and the seam between them */}
        <div style={{ position: 'absolute', left: 0, top: 130, width: WIDTH, height: 420, overflow: 'hidden' }}>
          <div style={{ position: 'absolute', left: -seam, top: 0, width: SHOT_W, height: 420, background: COLOR.paper }}>
            <div style={{ ...mono(TYPE.code, COLOR.ink), left: 80, top: 60 }}>shot-a</div>
            <div style={{ ...mono(TYPE.min, COLOR.dim), left: 80, top: 120 }}>outgoing</div>
          </div>
          <div style={{ position: 'absolute', left: SHOT_W - seam, top: 0, width: SHOT_W, height: 420, background: COLOR.cobalt }}>
            <div style={{ ...mono(TYPE.code, COLOR.paper), left: 80, top: 60 }}>shot-b</div>
            <div style={{ ...mono(TYPE.min, COLOR.paper), left: 80, top: 120, opacity: 0.7 }}>incoming</div>
          </div>
        </div>
        <div style={{ position: 'absolute', left: SHOT_W - seam - 1, top: 130, width: 2, height: 420, background: COLOR.mint }} />

        {/* the speed curve underneath, drawn while the strip moves */}
        <FrameSvg width={WIDTH} height={HEIGHT}>
          <line x1={PLOT.x} y1={PLOT.y + PLOT.h} x2={PLOT.x + PLOT.w} y2={PLOT.y + PLOT.h} stroke={COLOR.dim} strokeWidth={2} />
          <DrawPath d={CURVE} progress={draw} stroke={COLOR.mint} width={6} />
          {/* the read head travels the curve as the strip travels the frame */}
          <circle
            cx={PLOT.x + Math.min(1, p) * PLOT.w}
            cy={PLOT.y + PLOT.h - bell(Math.min(1, p)) * PLOT.h}
            r={11}
            fill={COLOR.paper}
            opacity={draw > 0 ? 1 : 0}
          />
          <line
            x1={PLOT.x + (MOVE_FROM / DURATION) * 0}
            y1={PLOT.y + PLOT.h - bell(0.5) * PLOT.h}
            x2={PLOT.x + PLOT.w}
            y2={PLOT.y + PLOT.h - bell(0.5) * PLOT.h}
            stroke={COLOR.dim}
            strokeWidth={2}
            strokeDasharray="10 10"
          />
        </FrameSvg>

        <div style={{ ...mono(TYPE.label, COLOR.paper, WEIGHT.bold), left: PLOT.x, top: 600 }}>
          {`kin transitions apply ${String(apply.id)}`}
        </div>
        <div style={{ ...mono(TYPE.min, COLOR.dim), left: PLOT.x, top: 660 }}>
          {`duration ${DURATION_S.toFixed(2)} s · ease ${EASE} · overlap ${OVERLAP} frames`}
        </div>
        <div style={{ ...mono(TYPE.code, COLOR.mint), left: PLOT.x, top: 950 }}>
          {`peak ${PEAK.toFixed(1)} px/s · speed_match_error ${MATCH_ERROR}`}
        </div>
        <div style={{ ...mono(TYPE.min, COLOR.dim), left: PLOT.x + 980, top: 958 }}>
          both sides share one profile
        </div>
        </Camera>
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v3-beat5" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat5} />;
}
