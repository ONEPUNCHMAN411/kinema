/**
 * Demo: a white-ground graphic insert. A black pill springs in, a blue chat bubble pops up
 * with its words staggered in, the bubble leaves, and a blue dot grows, becomes a ring and
 * then a play triangle. Every value is a pure function of the frame.
 *
 * Render: bun bin/kc.ts render examples/apple-insert.tsx --comp apple-insert --frames all --out out/apple
 */

import { Composition, Fill, Sequence, interpolate, spring, stagger, useFrame, useVideoConfig } from '../src/index.ts';

const BLUE = '#0a84ff';
const WORDS = 'Can you ship it today?'.split(' ');
const WORD_DELAY = stagger(WORDS.length, { each: 4 });

const CLAMP = { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' } as const;

/** The black pill: springs up from below, then fades out before the bubble leaves. */
function Pill() {
  const frame = useFrame();
  const { fps } = useVideoConfig();
  const enter = spring({ frame, fps, config: { damping: 18, stiffness: 140, mass: 1 } });
  const exit = interpolate(frame, [58, 70], [1, 0], CLAMP);
  return (
    <div
      style={{
        width: 360,
        height: 96,
        borderRadius: 48,
        background: '#000000',
        transform: `translateY(${(1 - enter) * 90}px)`,
        opacity: Math.min(enter, 1) * exit,
      }}
    />
  );
}

/** The chat bubble: pops in, its words stagger in one after another, then it fades. */
function Bubble() {
  const frame = useFrame();
  const { fps } = useVideoConfig();
  const pop = spring({ frame, fps, from: 0.8, to: 1, config: { damping: 14, stiffness: 180, mass: 1 } });
  const fade = interpolate(frame, [36, 46], [1, 0], CLAMP);
  return (
    <div
      style={{
        background: BLUE,
        color: '#ffffff',
        borderRadius: 36,
        padding: '26px 40px',
        fontFamily: 'Helvetica, Arial, sans-serif',
        fontSize: 44,
        fontWeight: 600,
        display: 'flex',
        gap: 12,
        transform: `scale(${pop})`,
        opacity: fade,
      }}
    >
      {WORDS.map((word, index) => {
        const local = frame - 12 - WORD_DELAY[index]!;
        const reveal = interpolate(local, [0, 8], [0, 1], CLAMP);
        return (
          <span key={word} style={{ opacity: reveal, transform: `translateY(${(1 - reveal) * 14}px)`, display: 'inline-block' }}>
            {word}
          </span>
        );
      })}
    </div>
  );
}

/** The badge: a dot grows, turns into a ring, then the ring hands over to a play triangle. */
function Badge() {
  const frame = useFrame();
  const { fps } = useVideoConfig();
  const grow = spring({ frame, fps, from: 0, to: 1, config: { damping: 20, stiffness: 120, mass: 1 } });
  const toRing = interpolate(frame, [22, 40], [0, 1], { ...CLAMP, easing: 'easeInOutCubic' });
  const ringFade = interpolate(frame, [42, 52], [1, 0], CLAMP);
  const triangle = spring({ frame: frame - 42, fps, from: 0, to: 1, config: { damping: 16, stiffness: 170, mass: 1 } });
  const diameter = 220;
  const ringWidth = toRing * 34;
  return (
    <>
      <div
        style={{
          position: 'absolute',
          width: diameter,
          height: diameter,
          borderRadius: diameter / 2,
          boxSizing: 'border-box',
          background: `rgba(10, 132, 255, ${1 - toRing})`,
          border: `${ringWidth}px solid ${BLUE}`,
          transform: `scale(${grow})`,
          opacity: ringFade,
        }}
      />
      <svg
        width={130}
        height={140}
        viewBox="0 0 130 140"
        style={{ position: 'absolute', transform: `scale(${Math.max(triangle, 0)})`, opacity: Math.min(1, triangle) }}
      >
        <polygon points="0,0 130,70 0,140" fill={BLUE} />
      </svg>
    </>
  );
}

function AppleInsert() {
  return (
    <Fill style={{ background: '#ffffff' }}>
      <Pill />
      <Sequence from={24} durationInFrames={46}>
        <Bubble />
      </Sequence>
      <Sequence from={92} durationInFrames={58}>
        <Badge />
      </Sequence>
    </Fill>
  );
}

export default function Root() {
  return (
    <>
      <Composition
        id="apple-insert"
        width={1280}
        height={720}
        fps={30}
        durationInFrames={150}
        component={AppleInsert}
      />
    </>
  );
}
