import type { ComponentType, CSSProperties } from 'react';
import { KinemaComposeError } from '../errors.ts';
import {
  FrameContext,
  SequenceContext,
  VideoConfigContext,
  type VideoConfig,
} from '../context.ts';
import { store } from '../runtime/store.ts';

export interface CompositionProps<P extends object> {
  /** Unique id; `kc render --comp <id>` selects by this. */
  id: string;
  width: number;
  height: number;
  fps: number;
  durationInFrames: number;
  /** The root component for this composition. Receives `defaultProps` merged with CLI props. */
  component: ComponentType<P>;
  defaultProps?: P;
}

function validate(props: CompositionProps<object>): VideoConfig {
  const { id, width, height, fps, durationInFrames } = props;
  if (typeof id !== 'string' || id.length === 0) {
    throw new KinemaComposeError('BAD_ARGS', 'Composition id must be a non-empty string', {
      hint: 'give every composition a stable id, for example id="apple-insert"',
    });
  }
  if (!Number.isInteger(width) || width <= 0 || !Number.isInteger(height) || height <= 0) {
    throw new KinemaComposeError('BAD_ARGS', `Composition "${id}" needs integer width and height > 0`, {
      hint: 'pass pixel dimensions, for example width={1920} height={1080}',
    });
  }
  if (!Number.isFinite(fps) || fps <= 0) {
    throw new KinemaComposeError('BAD_ARGS', `Composition "${id}" needs fps > 0, got ${fps}`, {
      hint: 'pass a frame rate, for example fps={30}',
    });
  }
  if (!Number.isInteger(durationInFrames) || durationInFrames <= 0) {
    throw new KinemaComposeError(
      'BAD_ARGS',
      `Composition "${id}" needs an integer durationInFrames > 0, got ${durationInFrames}`,
      { hint: 'pass the length in frames, for example durationInFrames={90}' },
    );
  }
  return { id, width, height, fps, durationInFrames };
}

/**
 * Declares a composition. Rendering it always registers its config (so `kc list` can read
 * the entry without a browser). Its content is only mounted when the renderer selects it.
 */
export function Composition<P extends object>(props: CompositionProps<P>) {
  const config = validate(props as CompositionProps<object>);
  const existing = store.compositions.get(config.id);
  if (existing !== undefined && JSON.stringify(existing) !== JSON.stringify(config)) {
    throw new KinemaComposeError('BAD_ARGS', `duplicate composition id "${config.id}" with a different config`, {
      hint: 'give each <Composition> a unique id, or make the duplicate identical',
    });
  }
  store.compositions.set(config.id, config);

  if (store.activeId !== config.id) {
    return null;
  }

  const Content = props.component;
  const merged = { ...(props.defaultProps ?? {}), ...store.props } as P;
  return (
    <div
      data-kinema-composition={config.id}
      style={{ position: 'relative', width: config.width, height: config.height, overflow: 'hidden' }}
    >
      <VideoConfigContext.Provider value={config}>
        <SequenceContext.Provider value={{ offset: 0, end: config.durationInFrames }}>
          <FrameContext.Provider value={store.frame}>
            <Content {...merged} />
          </FrameContext.Provider>
        </SequenceContext.Provider>
      </VideoConfigContext.Provider>
    </div>
  );
}
