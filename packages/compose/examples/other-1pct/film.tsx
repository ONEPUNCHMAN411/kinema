/**
 * "The Other 1%": a narrated explainer about CTFKit. Compositions:
 *   ui-pNN     the CTFKit window demonstration for Part NN (2D, 30 fps)
 *   vault-pNN  the 3D opener for Part NN (CineCanvas), ending on a plane lock into ui-pNN's first frame
 * Each is rendered on its own and the Parts are joined by stream copy (see build.sh).
 */

import { Composition, useFrame } from '../../src/index.ts';
import { LIST, TOOLS } from './data.ts';
import { FPS, H, W, useFonts } from './look.ts';
import { PART, PARTS } from './parts.ts';
import { CtfkitWindow } from './ui.tsx';
import { OPEN_LEN, Vault } from './vault.tsx';

function UiPart({ part }: { part: string }) {
  const frame = useFrame();
  const fonts = useFonts();
  const p = PART[part];
  const now = frame / FPS;
  if (!fonts) return null;
  const s = p.b.stateAt(now);
  return <CtfkitWindow state={s} tools={TOOLS} list={LIST} now={now} />;
}

export default function Root() {
  return (
    <>
      {PARTS.map((p) => (
        <Composition key={p.id} id={`ui-${p.id}`} width={W} height={H} fps={FPS}
          durationInFrames={Math.ceil(p.length * FPS)} component={UiPart} defaultProps={{ part: p.id }} />
      ))}
      {PARTS.map((p) => (
        <Composition key={`v-${p.id}`} id={`vault-${p.id}`} width={W} height={H} fps={FPS}
          durationInFrames={Math.round(OPEN_LEN[p.id] * FPS)} component={Vault} defaultProps={{ part: p.id }} />
      ))}
    </>
  );
}
