import { Composition } from '../../src/index.ts';

// Two runs in one block: a bold ink word and a cobalt italic word, plus a sibling block that is
// one plain run. Frame 0 and the frames after it draw the same text, so the runs merge.
function Scene() {
  return (
    <>
    <div data-block="headline" style={{ position: 'absolute', left: 20, top: 20, fontSize: 64, lineHeight: 1.2, color: '#111214' }}>
      <span style={{ fontFamily: 'Lato', fontWeight: 700, color: '#111214' }}>Motion, </span>
      <span style={{ fontFamily: 'PT Serif', fontStyle: 'italic', fontWeight: 400, color: '#2b50ff' }}>written.</span>
    </div>
    <div style={{ position: 'absolute', left: 20, top: 200, fontFamily: 'Lato', fontSize: 40, color: '#8b8f98' }}>Plain line</div>
    </>
  );
}

export default function Root() {
  return <Composition id="two-runs" width={640} height={360} fps={30} durationInFrames={8} component={Scene} />;
}
