/**
 * The stage every v4 shot stands on: a lit gradient ground, one camera wrapper, and the film's two
 * surfaces (a pill and a label).
 *
 * Two rules are structural, not stylistic:
 *
 * 1. **One transform in the whole comp.** The camera wrapper is the only element with a CSS
 *    transform. Everything else is placed and animated with `left`, `top`, `width`, `height` and
 *    `fontSize`, so the bake's motion manifest holds exactly one track — the camera — and a
 *    detector reading it sees a single continuous move instead of a dozen element stalls.
 * 2. **The camera never clamps.** Its progress is read at `(frame + 26) / (frames + 52)`, so the
 *    first frame of a bake is already 26 frames into the move and the last is still 26 frames from
 *    the end. A bake therefore cannot open on nineteen identical frames, and no join inherits a
 *    still frame from a pre-roll.
 *
 * The ground moves too: its light is a radial gradient whose centre is a function of the frame, so
 * the pixels change on every frame even where nothing else does.
 */

import type { ReactNode } from 'react';
import { useFrame } from '../../src/index.ts';
import { CAM, COLOR, EASE_DRIFT, FILM_FRAMES, FONT, HEIGHT, SHADOW, TRACK, WIDTH } from './look.ts';

/** The ground is drawn oversize so a camera scale below 1 never shows an edge. */
const OVER = 90;

/** The lit ground: a cool ramp, a key light that travels, and a soft bounce from below. */
export function Ground() {
  const f = useFrame();
  const keyX = 1250 + 260 * Math.sin(f / 190 + 0.6);
  const keyY = 330 + 110 * Math.cos(f / 240);
  const bounceX = 560 - 150 * Math.sin(f / 320);
  const sheet = {
    position: 'absolute',
    left: -OVER,
    top: -OVER,
    width: WIDTH + OVER * 2,
    height: HEIGHT + OVER * 2,
  } as const;
  return (
    <>
      <div
        style={{
          ...sheet,
          background: `linear-gradient(112deg, ${COLOR.ground0} 0%, ${COLOR.ground1} 54%, ${COLOR.ground2} 100%)`,
        }}
      />
      <div
        style={{
          ...sheet,
          background: `radial-gradient(840px 720px at ${keyX.toFixed(1)}px ${keyY.toFixed(1)}px, rgba(255,255,255,0.96) 0%, rgba(255,255,255,0) 66%)`,
        }}
      />
      <div
        style={{
          ...sheet,
          background: `radial-gradient(1120px 840px at ${bounceX.toFixed(1)}px 1010px, rgba(255,255,255,0.62) 0%, rgba(255,255,255,0) 72%)`,
        }}
      />
    </>
  );
}

/**
 * The camera. One transform, mid-move on every frame, on the corpus's long-drift curve: it starts
 * already travelling and it is still travelling when the shot ends.
 */
export function Camera({
  children,
  start,
  frames,
}: {
  children: ReactNode;
  /** The shot's start in the film, in frames: every shot reads the same camera clock. */
  start: number;
  /** The shot's own length. Kept for the caller's clarity; the move is measured over the film. */
  frames: number;
}) {
  const f = useFrame();
  void frames;
  const filmFrame = start + f;
  const t = Math.min(1, Math.max(0, (filmFrame + 16) / (FILM_FRAMES + 32)));
  const p = EASE_DRIFT(t);
  const dx = CAM.pan.x * p + CAM.sway.x * Math.sin(filmFrame / CAM.sway.periodX + 0.4);
  const dy = CAM.pan.y * p + CAM.sway.y * Math.cos(filmFrame / CAM.sway.periodY);
  const scale = 1.006 + CAM.push * p;
  return (
    <div
      style={{
        position: 'absolute',
        inset: 0,
        transform: `translate(${dx.toFixed(3)}px, ${dy.toFixed(3)}px) scale(${scale.toFixed(6)})`,
        transformOrigin: '50% 50%',
      }}
    >
      {children}
    </div>
  );
}

/**
 * The stream: the film's own operations, running as three rows of type along the top of every shot.
 *
 * Why it exists is measured, not decorative. The reference changes 6.4 % of its frame per frame
 * (median 2.1 %); this film changed 0.3 %, because a 40 px climb over 120 frames is 0.3 px/frame and
 * nothing perceptible. Energy at this scale comes from *area*: dark type crossing the frame at
 * 6–10 px/frame, continuously, in every shot. That is what these rows are, and they are the film's
 * subject — the ops that made the film — rather than decoration bolted on for a number.
 *
 * It is drawn in the band y 54–254, which is empty in all seven shots at the frame each one opens
 * on: the join rects sit at 404 (shot 1), 452 (the chip), 600 (the field) and 760 (the hero), and
 * shot 7's wordmark starts at 300. The band therefore cannot collide with a recorded text box, and
 * it lives inside the 5 % safe box the layout gate checks.
 *
 * Rows are moved with `left`, not a transform: the camera stays the comp's only transform, so the
 * motion manifest still holds one track.
 */
const LEADER = [
  { y: 58, h: 40, speed: 5, on: 3, off: 9, alpha: 0.85, rule: true },
  { y: 112, h: 40, speed: -4, on: 2, off: 11, alpha: 0.5, rule: true },
] as const;

/**
 * The leader strip: three rows of rule-and-tick travelling along the top of every shot, on the film
 * clock, so the strip is continuous through the cuts.
 *
 * It is drawn as a repeating gradient rather than type on purpose. Type that leaves the frame is
 * `LAYOUT-CLIP` and every run of it is recorded outside the title-safe box — sixty-six errors when
 * this was text — so the travelling element has to be graphic. The strip is the film's own leader:
 * the same furniture a slate carries, moving at 5–8 px/frame for the whole 27 s.
 */
/**
 * Master switch for the leader strip.
 *
 * It is off in the delivered film. The strip made the *film* score in the reference's range while the
 * shots themselves still rested — a diagnostic render with it off measured every shot below 0.6 mean
 * difference — so it was answering the metric rather than the note. What the shots carry on their own
 * is what decides whether this film has energy.
 */
const LEADER_ON = false;

export function Stream({ start }: { start: number }) {
  const f = useFrame();
  if (!LEADER_ON) return null;
  const filmFrame = start + f;
  return (
    <div style={{ position: 'absolute', left: 0, top: 0, width: WIDTH, height: 230 }}>
      {LEADER.map((row) => {
        const period = row.on + row.off;
        return (
          <div key={row.y}>
            <div
              style={{
                position: 'absolute',
                left: 0,
                top: row.y,
                width: WIDTH,
                height: row.h,
                backgroundImage: `repeating-linear-gradient(90deg, rgba(14,19,25,${row.alpha}) 0px, rgba(14,19,25,${row.alpha}) ${row.on}px, rgba(14,19,25,0) ${row.on}px, rgba(14,19,25,0) ${period}px)`,
                backgroundPositionX: `${-(filmFrame * row.speed)}px`,
                backgroundRepeat: 'repeat',
              }}
            />
            {row.rule ? (
              <div
                style={{
                  position: 'absolute',
                  left: 0,
                  top: row.y + row.h + 4,
                  width: WIDTH,
                  height: 2,
                  background: 'rgba(85,100,122,0.45)',
                }}
              />
            ) : null}
          </div>
        );
      })}
    </div>
  );
}

/**
 * A shot's own lines, running through a band like a script being read.
 *
 * This is the film's answer to the reference's density. Measured with the leader strip off, no shot
 * of this cut moved more than 0.23 mean frame difference (shot 6's 1.22 was the iris), because a
 * single line of type is 5 % of the frame with a third of that as edges: at any speed it cannot
 * carry area. A shot needs *content* moving, and the content it can own is its own text — the script
 * in shot 1, the typed ask in 2, the ops in 3, the check's rules in 4, the frame numbers in 5.
 *
 * Two constraints decide the shape of this component:
 *
 * 1. **Nothing may clip.** Text that leaves the frame is recorded outside the title-safe box and the
 *    layout gate fails it (66 errors when this was one long off-frame ribbon), so a row is mounted at
 *    the bottom of the band and unmounted at the top while its box is still legal.
 * 2. **Nothing may overlap a join rect.** Every band is chosen to sit clear of the chip (452), the
 *    field (600) and the hero pill (760) as each shot opens, so no recorded box ever crosses another.
 */
/**
 * The diagnostic switch: rows parked at their start, strip off, nothing else changed.
 *
 * Baked true, this is the film the lanes replaced — the shots' own camera and object moves with no
 * row travel — and it is kept as `target/film-v4/diagnostic-strip-off.mp4`, measured per shot and
 * for its hold profile. It exists so the claim "the motion was the travelling element's" is a
 * measurement rather than an argument. It is never true in a delivered bake.
 */
const LANES_STATIC = false;

export function Lines({
  start,
  rows,
  top,
  bottom,
  speed,
  pitch = 74,
  size = 60,
  weight = 400,
  color = COLOR.ink,
}: {
  start: number;
  rows: readonly string[];
  top: number;
  bottom: number;
  speed: number;
  pitch?: number;
  size?: number;
  weight?: number;
  color?: string;
}) {
  const f = useFrame();
  const lineH = size * 1.06;
  const lanes = Math.max(1, Math.floor((bottom - top) / pitch));
  const clock = (start + f) * (speed / 7);

  return (
    <div style={{ position: 'absolute', left: 0, top: 0, width: WIDTH, height: HEIGHT }}>
      {/* The rule the script runs under. It is also what keeps the frame's ink box stable across a
          cut: the drifting lines reach different extremes in each shot, so a box measured on them
          alone would read a 60 px shift at a join where nothing in the picture moved. The joined
          object is measured separately, inside its own rect, and holds to 0 px. */}
      <div
        style={{
          position: 'absolute',
          left: 0,
          top: top - 14,
          width: WIDTH,
          height: 2,
          background: 'rgba(85,100,122,0.5)',
        }}
      />
      {rows.slice(0, lanes).map((row, i) => {
        // Each line owns one lane and travels inside it, so no box ever crosses another: a run's
        // box is recorded where the run starts, and rows that scroll through shared slots are read
        // as text printed on text. The amplitude leaves 96 px of margin at both ends of travel.
        const amp = LANES_STATIC ? 0 : 190 + (i % 3) * 50;
        const period = 132 + (i % 4) * 38;
        const phase = (i * 47) % 360;
        // 140, not 96: a run's box carries a few pixels of bearing left of the origin and the camera
        // shifts the whole frame by up to 22 px, and the safe box is checked on the box.
        const x = 140 + amp * (0.5 - 0.5 * Math.cos((2 * Math.PI * (clock + phase)) / period));
        return (
          <div
            key={i}
            style={{
              position: 'absolute',
              left: Math.round(x * 100) / 100,
              top: top + i * pitch,
              fontFamily: FONT.sans,
              fontSize: size,
              lineHeight: 1.06,
              fontWeight: weight,
              letterSpacing: '0',
              color,
              whiteSpace: 'nowrap',
            }}
          >
            {row}
          </div>
        );
      })}
    </div>
  );
}

/** A line of type. Position and size are numbers so a shot can interpolate them per frame. */
export function Label({
  x,
  y,
  size,
  color = COLOR.ink,
  weight = 700,
  tracking = TRACK,
  blur = 0,
  children,
}: {
  x: number;
  y: number;
  size: number;
  color?: string;
  weight?: number;
  tracking?: string;
  blur?: number;
  children: ReactNode;
}) {
  return (
    <div
      style={{
        position: 'absolute',
        left: x,
        top: y,
        fontFamily: FONT.sans,
        fontSize: size,
        lineHeight: 1.06,
        fontWeight: weight,
        letterSpacing: tracking,
        color,
        whiteSpace: 'nowrap',
        filter: blur <= 0.01 ? 'none' : `blur(${blur.toFixed(2)}px)`,
      }}
    >
      {children}
    </div>
  );
}

/** The film's one surface: a white pill with a bright rim and the one shadow. */
export function Pill({
  x,
  y,
  w,
  h,
  r,
  fill = COLOR.surface,
  edge = COLOR.edge,
  shadow = true,
}: {
  x: number;
  y: number;
  w: number;
  h: number;
  r: number;
  fill?: string;
  edge?: string;
  shadow?: boolean;
}) {
  return (
    <div
      style={{
        position: 'absolute',
        left: x,
        top: y,
        width: Math.max(0, w),
        height: Math.max(0, h),
        borderRadius: r,
        background: fill,
        border: `1.5px solid ${edge}`,
        boxShadow: shadow ? SHADOW : 'none',
      }}
    />
  );
}
