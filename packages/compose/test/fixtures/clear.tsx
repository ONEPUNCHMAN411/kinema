import { Composition } from '../../src/index.ts';

// One red box in the top-left corner and nothing else: no Fill, no background.
function Scene() {
  return <div style={{ position: 'absolute', left: 10, top: 10, width: 40, height: 40, background: '#ff0000' }} />;
}

export default function Root() {
  return (
    <>
      <Composition id="clear" width={200} height={120} fps={30} durationInFrames={10} component={Scene} />
    </>
  );
}
