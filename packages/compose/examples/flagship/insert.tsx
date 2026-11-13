/**
 * Flagship act A, the part that is text and spring physics: a white field with a black pill
 * that springs up, then an accent chat bubble whose words arrive one by one, then both leave.
 * The circle, ring and play button that follow are native kin shapes in flagship.ops.json.
 *
 * Every value is a pure function of the frame (determinism contract, see packages/compose).
 * Baked by build.sh through `kin compose bake`; the baked frames have a transparent background.
 */

import {
  Composition,
  Fill,
  Sequence,
  interpolate,
  spring,
  stagger,
  useFrame,
  useVideoConfig,
} from '../../src/index.ts';

const ACCENT = '#0a84ff';
const INK = '#111418';
const LINE = 'Ship the cut before lunch'.split(' ');
const LINE_STEP = stagger(LINE.length, { each: 6 });
const CLAMP = { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' } as const;
const SHADOW = '0 28px 60px rgba(17, 20, 24, 0.22), 0 4px 14px rgba(17, 20, 24, 0.12)';

/** The black pill: springs up out of the field, then sinks away before the bubble leaves. */
function Pill() {
  const frame = useFrame();
  const { fps } = useVideoConfig();
  const enter = spring({ frame: frame - 6, fps, config: { damping: 17, stiffness: 150, mass: 1 } });
  const leave = interpolate(frame, [150, 176], [1, 0], { ...CLAMP, easing: 'easeInCubic' });
  return (
    <div
      style={{
        position: 'absolute',
        left: 760,
        top: 300,
        width: 400,
        height: 104,
        borderRadius: 52,
        background: INK,
        boxShadow: SHADOW,
        transform: `translateY(${(1 - enter) * 140}px)`,
        opacity: Math.min(Math.max(enter, 0), 1) * leave,
      }}
    />
  );
}

/** The bubble: pops from 0.86, words stagger in with a small lift, then fades. */
function Bubble() {
  const frame = useFrame();
  const { fps } = useVideoConfig();
  const pop = spring({ frame: frame - 36, fps, from: 0.86, to: 1, config: { damping: 15, stiffness: 190, mass: 1 } });
  const fade = interpolate(frame, [118, 136], [1, 0], { ...CLAMP, easing: 'easeInCubic' });
  return (
    <div
      style={{
        position: 'absolute',
        left: 700,
        top: 470,
        background: ACCENT,
        color: '#ffffff',
        borderRadius: 40,
        padding: '28px 44px',
        fontFamily: 'Lato, Helvetica, Arial, sans-serif',
        fontSize: 58,
        fontWeight: 600,
        letterSpacing: -0.6,
        whiteSpace: 'nowrap',
        display: 'flex',
        gap: 16,
        boxShadow: SHADOW,
        transform: `scale(${pop})`,
        transformOrigin: 'left center',
        opacity: Math.min(Math.max(pop, 0), 1) * fade,
      }}
    >
      {LINE.map((word, index) => {
        const local = frame - 50 - LINE_STEP[index]!;
        const reveal = interpolate(local, [0, 14], [0, 1], { ...CLAMP, easing: 'easeOutCubic' });
        return (
          <span key={word} style={{ display: 'inline-block', opacity: reveal, transform: `translateY(${(1 - reveal) * 22}px)` }}>
            {word}
          </span>
        );
      })}
    </div>
  );
}

function ActAInsert() {
  return (
    <Fill>
      <Pill />
      <Sequence from={0} durationInFrames={270}>
        <Bubble />
      </Sequence>
    </Fill>
  );
}

export default function Root() {
  return (
    <Composition id="flagship-insert" width={1920} height={1080} fps={60} durationInFrames={270} component={ActAInsert} />
  );
}
