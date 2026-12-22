/** An edit of three clips with a dissolve, a wipe, a nested stretch and sound cut apart from the picture. */
import { Composition, Cut, cutLength, cutting, type Timeline } from '../../src/index.ts';
const c = (name: string, inn: number, length: number) => ({ type: 'clip' as const, name, source: `clips/${name}.mp4`, in: inn, length });
const base: Timeline = { name: 'lab', rate: { num: 24, den: 1 }, drop: false, start: 0, tracks: [{ kind: 'video', name: 'V1', items: [c('a', 12, 36), c('b', 24, 36), c('c', 10, 36)] }, { kind: 'audio', name: 'A1', items: [c('a', 12, 36), c('b', 24, 36), c('c', 10, 36)] }] };
let t = cutting.splitEdit(base, 36, 6); const n = cutting.nest(t, 'end', 60, 108); t = cutting.transition(n.outer, 'V1', 1, 12); const lab: Timeline = t;
function Lab() { return <Cut timeline={lab} library={{ end: n.inner }} />; }
export default function Root() { return <Composition id="cutlab" component={Lab} width={640} height={360} fps={24} durationInFrames={cutLength(lab)} defaultProps={{}} />; }
