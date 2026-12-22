/**
 * delayRender / continueRender: hold the renderer on the current frame until async work
 * (fonts, images, decoded media) has finished. A handle that is never continued, or that
 * fails, makes the frame fail with a typed error that names the label.
 *
 * These timers belong to the renderer, not to composition code: composition code must not
 * use timers (see `kc lint`). The renderer's deadline is wall-clock on purpose, because it
 * only decides whether the frame is ready, never what the frame looks like.
 */

import { KinemaComposeError } from '../errors.ts';

export const DEFAULT_DELAY_TIMEOUT_MS = 30_000;

export interface DelayRenderOptions {
  /** How long the handle may stay open before the frame fails with RENDER_TIMEOUT. */
  timeoutInMilliseconds?: number;
}

export interface DelayHandle {
  readonly id: number;
  readonly label: string;
}

interface PendingDelay {
  label: string;
  timer: ReturnType<typeof setTimeout> | undefined;
  timedOut: boolean;
  error: KinemaComposeError | undefined;
  /** How long this handle asked for, ms. */
  limit: number;
}

const pending = new Map<number, PendingDelay>();
let nextId = 1;

/** Hold the frame until `continueRender(handle)`. The label appears in any error. */
export function delayRender(label: string, options: DelayRenderOptions = {}): DelayHandle {
  if (typeof label !== 'string' || label.length === 0) {
    throw new KinemaComposeError('BAD_ARGS', 'delayRender needs a non-empty label', {
      hint: 'label the wait, for example delayRender("font Inter")',
    });
  }
  const timeout = options.timeoutInMilliseconds ?? DEFAULT_DELAY_TIMEOUT_MS;
  if (!Number.isFinite(timeout) || timeout <= 0) {
    throw new KinemaComposeError('BAD_ARGS', `delayRender timeout must be > 0, got ${timeout}`, {
      hint: 'omit timeoutInMilliseconds to use the default',
    });
  }
  const id = nextId++;
  const entry: PendingDelay = { label, timer: undefined, timedOut: false, error: undefined, limit: timeout };
  entry.timer = setTimeout(() => {
    entry.timedOut = true;
  }, timeout);
  pending.set(id, entry);
  return { id, label };
}

/** Release a handle obtained from delayRender. */
export function continueRender(handle: DelayHandle): void {
  const entry = pending.get(handle.id);
  if (entry === undefined) {
    throw new KinemaComposeError('BAD_ARGS', `continueRender: handle for "${handle.label}" is unknown or already continued`, {
      hint: 'call continueRender exactly once per delayRender handle',
    });
  }
  if (entry.timer !== undefined) clearTimeout(entry.timer);
  pending.delete(handle.id);
}

/** Internal: mark a handle as failed so the current frame reports `error`. */
export function failRender(handle: DelayHandle, error: KinemaComposeError): void {
  const entry = pending.get(handle.id);
  if (entry !== undefined) {
    entry.error = error;
  }
}

/** Anything thrown while loading, as the typed error `failRender` takes. */
export const asFailure = (e: unknown): KinemaComposeError => (e instanceof KinemaComposeError ? e : new KinemaComposeError('ASSET_NOT_FOUND', e instanceof Error ? e.message : String(e)));

/** Internal: drop every open handle (called before each frame). */
export function clearDelays(): void {
  for (const entry of pending.values()) {
    if (entry.timer !== undefined) clearTimeout(entry.timer);
  }
  pending.clear();
}

export function openDelayLabels(): string[] {
  return [...pending.values()].map((entry) => entry.label);
}

/**
 * Resolve once every open handle has been continued. Rejects with the handle's own error
 * if it failed, or with RENDER_TIMEOUT naming the labels still open.
 */
/** `deadlineMs` left out: 30 s, or longer when an open handle asked for longer (a traced frame may take minutes). */
export async function waitForDelays(deadlineMs?: number): Promise<void> {
  const started = performance.now();
  for (;;) {
    for (const entry of pending.values()) {
      if (entry.error !== undefined) throw entry.error;
    }
    const open = [...pending.values()];
    const timedOut = open.filter((entry) => entry.timedOut).map((entry) => entry.label);
    if (timedOut.length > 0) {
      throw timeoutError(timedOut);
    }
    if (open.length === 0) return;
    if (performance.now() - started > (deadlineMs ?? Math.max(DEFAULT_DELAY_TIMEOUT_MS, ...open.map((e) => e.limit)))) {
      throw timeoutError(open.map((entry) => entry.label));
    }
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
}

function timeoutError(labels: string[]): KinemaComposeError {
  return new KinemaComposeError('RENDER_TIMEOUT', `frame waited too long for: ${labels.join(', ')}`, {
    details: { labels },
  });
}
