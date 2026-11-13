// Deliberately impure: kc lint must flag every call below.
import { Composition, useFrame } from '../../src/index.ts';

export function Clocky() {
  const frame = useFrame();
  const started = Date.now();
  const stamp = new Date();
  const jitter = Math.random();
  const t = performance.now();
  requestAnimationFrame(() => frame);
  setTimeout(() => frame, 10);
  void fetch('https://example.com/data.json');
  return <i>{started + stamp.getTime() + jitter + t}</i>;
}

export const Root = () => <Composition id="bad" width={8} height={8} fps={30} durationInFrames={3} component={Clocky} />;
