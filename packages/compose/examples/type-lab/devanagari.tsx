/**
 * Complex-script type look test (A5, S20): "ॐ नमः शिवाय" shaped by `kin shape-text` (rustybuzz) and
 * extruded in gold. Make om.json first:
 *   kin shape-text --font <a Devanagari font> --text "ॐ नमः शिवाय" --out examples/type-lab/om.json
 * (Use an OFL font such as Noto Sans Devanagari for anything that ships; a system font only for tests.)
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, extrudedText, useTypeface } from '../../src/three/index.ts';

function Lab() {
  const font = useTypeface('om.json');
  if (font === undefined) return null;
  return (
    <CineCanvas
      samples={12}
      background="#0a0806"
      setup={(scene, _r, camera) => {
        const gold = new THREE.MeshStandardMaterial({ color: 0xd4a24a, metalness: 0.9, roughness: 0.28 });
        const word = extrudedText(font, font.shaped?.text ?? '', gold, { height: 0.8, align: 'center', depth: 0.25 });
        scene.add(word);
        const key = new THREE.DirectionalLight(0xffe2b8, 2.6);
        key.position.set(2, 3, 5);
        const rim = new THREE.DirectionalLight(0xff8a3c, 2.0);
        rim.position.set(-4, 2, -3);
        scene.add(key, rim, new THREE.HemisphereLight(0x553a22, 0x0a0604, 0.6));
        camera.position.set(0, 0.3, 6);
        camera.lookAt(0, 0.3, 0);
      }}
      update={() => {}}
      post={() => ({ bloomStrength: 0.18, glowFalloff: 0.75, toneCurve: 'filmic', vignette: 0.3 })}
    />
  );
}

export default function Root() {
  return <Composition id="om" width={1280} height={720} fps={30} durationInFrames={1} component={Lab} defaultProps={{}} />;
}
