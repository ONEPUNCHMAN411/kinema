/** A cloud light travels through, from the side, from inside and from above. */
import * as THREE from 'three';
import { Composition, useLoaded } from '../../src/index.ts';
import { FilmCanvas } from '../../src/three/index.ts';
import { cloud } from '../../src/three/cloud.ts';
const VIEWS: Record<string, [number[], number[], number]> = { side: [[-700, 500, 3600], [0, 640, 0], 38], low: [[1500, 60, 2100], [0, 760, 0], 50], near: [[700, 900, 1500], [60, 760, 0], 50], top: [[1500, 2600, 2100], [0, 600, 0], 42] };
function Lab({ samples = 32, view = 'side', elevation = 35, azimuth = 120, seed = 3, cells = 256, thick = 0.12, clean = 0 as number | false }) {
  const c = useLoaded(`cloud${seed}${cells}${thick}`, async () => cloud({ seed, cells, thick })); if (!c) return null;
  return <FilmCanvas samples={samples} clean={clean} sky={() => ({ sun: { elevation, azimuth }, observer: 1200 } as never)} meter={1.7} setup={(scene) => { scene.add(c); }} update={({ camera }) => { const [a, b, f] = VIEWS[view]!; camera.fov = f; camera.position.set(a[0]!, a[1]!, a[2]!); camera.lookAt(b[0]!, b[1]!, b[2]!); }} />;
}
export default function Root() { return <Composition id="cloud" component={Lab} width={1280} height={720} fps={24} durationInFrames={2} defaultProps={{}} />; }
