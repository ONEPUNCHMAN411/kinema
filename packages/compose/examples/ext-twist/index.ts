/**
 * Sample extension (and the template `kin ext new deformer` copies): twist geometry around the Y
 * axis by an angle proportional to height, optionally animated. Clean-room: a twist deformer is a
 * textbook operation (rotate each vertex about the axis by k * y).
 */
import { EXT_API_VERSION, defineExtension } from '../../src/ext/index.ts';

export default defineExtension({
  id: 'kinema.twist',
  version: '0.1.0',
  api: EXT_API_VERSION,
  kind: 'deformer',
  name: 'Twist',
  params: {
    degreesPerUnit: { type: 'number', default: 45, min: -720, max: 720, description: 'twist angle per world unit of height' },
    spinPerSecond: { type: 'number', default: 0, min: -360, max: 360, description: 'extra twist per unit of height added each second, for animation' },
    pivotY: { type: 'number', default: 0, description: 'height with no twist' },
  },
  run(positions, p, ctx) {
    const k = ((p.degreesPerUnit as number) * Math.PI) / 180;
    const spin = (((p.spinPerSecond as number) * Math.PI) / 180) * ctx.t;
    const pivot = p.pivotY as number;
    for (let i = 0; i < positions.length; i += 3) {
      const x = positions[i]!;
      const y = positions[i + 1]!;
      const z = positions[i + 2]!;
      // The spin grows with height too, so the pivot plane stays still.
      const a = (k + spin) * (y - pivot);
      const c = Math.cos(a);
      const s = Math.sin(a);
      positions[i] = x * c + z * s;
      positions[i + 2] = -x * s + z * c;
    }
  },
});
