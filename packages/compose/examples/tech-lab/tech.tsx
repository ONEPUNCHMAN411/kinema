/**
 * Tech looks (step 13, P13 and P22): a plexus web that swells on a beat, with one glitch burst at
 * 2 s (the taste rule allows one glitch moment a minute).
 */
import * as THREE from 'three';
import { useRef } from 'react';
import { Composition } from '../../src/index.ts';
import { CineCanvas, Plexus, glitchBurst } from '../../src/three/index.ts';

// A beat every 0.5 s: a sharp attack and a quick decay.
const beat = (t: number) => Math.exp(-((t % 0.5) / 0.09));

function Web() {
  const S = useRef<{ web?: Plexus }>({}).current;
  return (
    <CineCanvas
      samples={6}
      background="#04070d"
      setup={(scene, _r, camera) => {
        S.web = new Plexus({ count: 220, size: [5, 2.8, 1.6], reach: 0.55, drift: 0.3, speed: 0.06, color: 0x6fd0ff, level: beat, seed: 7 });
        scene.add(S.web);
        camera.position.set(0, 0, 4.2);
        camera.lookAt(0, 0, 0);
      }}
      update={({ frame, fps }) => {
        S.web!.rotation.y = 0.08 * (frame / fps);
        S.web!.update(frame / fps);
      }}
      post={(frame) => ({ bloomStrength: 0.35, vignette: 0.3, glitch: glitchBurst(frame / 30, 2.0, 0.85) })}
    />
  );
}

export default function Root() {
  return <Composition id="plexus" width={960} height={540} fps={30} durationInFrames={120} component={Web} defaultProps={{}} />;
}
