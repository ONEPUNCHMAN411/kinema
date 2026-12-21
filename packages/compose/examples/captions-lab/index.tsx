/** Captions test scene: spoken lines over a plain dark gradient, in the variant given by the variant prop. */
import { Composition } from '../../src/index.ts';
import { Captions, type CaptionsProps } from '../../src/captions/Captions.tsx';
import type { Cue } from '../../src/captions/captions.ts';

const CUES: Cue[] = [
  { start: 0.5, end: 3.5, text: 'The quick brown fox jumps over the lazy dog.' },
  { start: 3.5, end: 6.5, text: 'Captions follow the words as they are said.' },
];

type Variant = NonNullable<CaptionsProps['variant']>;

function Lab({ variant = 'plain' }: { variant?: Variant }) {
  return (
    <div style={{ position: 'absolute', inset: 0, background: 'linear-gradient(160deg, #0b0f1a, #1c1830)' }}>
      <Captions cues={CUES} variant={variant} />
    </div>
  );
}

export default function Root() {
  return <Composition id="captions-lab" component={Lab} width={960} height={540} fps={24} durationInFrames={96} defaultProps={{ variant: 'plain' as Variant }} />;
}
