import { Composition, Fill, Sequence, interpolate, useFrame } from '../../src/index.ts';

function Dot({ tint }: { tint: string }) {
  const frame = useFrame();
  const size = interpolate(frame, [0, 30], [40, 200], {
    easing: 'easeOutCubic',
    extrapolateRight: 'clamp',
  });
  return (
    <div style={{ width: size, height: size, borderRadius: size / 4, background: tint }} />
  );
}

function Scene({ tint }: { tint: string }) {
  return (
    <Fill style={{ background: '#ffffff' }}>
      <Dot tint={tint} />
      <Sequence from={40} durationInFrames={20}>
        <Dot tint="#111111" />
      </Sequence>
    </Fill>
  );
}

export default function Root() {
  return (
    <>
      <Composition
        id="basic"
        width={320}
        height={180}
        fps={30}
        durationInFrames={60}
        component={Scene}
        defaultProps={{ tint: '#2f80ff' }}
      />
    </>
  );
}
