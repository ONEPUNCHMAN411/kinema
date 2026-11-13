// Pure: the words below appear only in comments and strings, so kc lint must stay silent.
// Do not call Date.now() or Math.random() here; use useFrame() and random(seed).
import { Composition, random, useFrame } from '../../src/index.ts';

/* A block comment: setTimeout(() => {}, 5) and performance.now() are notes, not calls. */
export function Stable() {
  const frame = useFrame();
  const label = 'Date.now() and fetch(url) are only words in this string';
  return <i data-note={label}>{frame + random('stable')}</i>;
}

export const Root = () => <Composition id="ok" width={8} height={8} fps={30} durationInFrames={3} component={Stable} />;
