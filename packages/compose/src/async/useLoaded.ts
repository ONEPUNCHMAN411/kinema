import { useEffect, useLayoutEffect, useMemo, useState } from 'react';
import { asFailure, continueRender, delayRender, failRender } from './delay.ts';

/**
 * Files a scene needs before it can be drawn: null while they load, and no frame is taken until the scene has
 * been drawn with them.
 *
 *   const kit = useLoaded('scene files', () => loadKit(shot), [shot]);
 *   if (!kit) return null;
 */
export function useLoaded<T>(label: string, load: () => Promise<T>, deps: readonly unknown[] = [], timeoutInMilliseconds = 600_000): T | null {
  const [value, setValue] = useState<{ of: object; v: T } | null>(null);
  const key = useMemo(() => ({ held: delayRender(label, { timeoutInMilliseconds }) }), deps);
  useEffect(() => { let on = true; load().then((v) => { if (on) setValue({ of: key, v }); }, (e: unknown) => { if (on) failRender(key.held, asFailure(e)); }); return () => { on = false; }; }, [key]);
  const ready = value !== null && value.of === key;
  // Children take their own holds first: this runs after them.
  useLayoutEffect(() => { if (ready) continueRender(key.held); }, [ready, key]);
  return ready ? value.v : null;
}
