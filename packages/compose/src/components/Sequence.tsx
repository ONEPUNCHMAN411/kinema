import { Children, isValidElement, type ReactElement, type ReactNode } from 'react';
import { FrameContext, SequenceContext, useFrame, useSequenceScope } from '../context.ts';
import { KinemaComposeError } from '../errors.ts';

export interface SequenceProps {
  /** Frame (relative to the enclosing timeline) where the children start. */
  from?: number;
  /** How many frames the children stay mounted. Omit to run to the end of the parent. */
  durationInFrames?: number;
  children?: ReactNode;
}

/**
 * Mounts its children only inside `[from, from + durationInFrames)`. Inside, `useFrame()`
 * counts from zero at `from`. Outside the range nothing is rendered at all.
 */
export function Sequence({ from = 0, durationInFrames, children }: SequenceProps) {
  if (!Number.isFinite(from)) {
    throw new KinemaComposeError('BAD_ARGS', `Sequence from must be finite, got ${from}`, {
      hint: 'pass an integer frame, for example from={30}',
    });
  }
  if (durationInFrames !== undefined && (!Number.isFinite(durationInFrames) || durationInFrames <= 0)) {
    throw new KinemaComposeError('BAD_ARGS', `Sequence durationInFrames must be > 0, got ${durationInFrames}`, {
      hint: 'omit durationInFrames to run to the end of the parent',
    });
  }
  const parentFrame = useFrame();
  const scope = useSequenceScope();
  const start = scope.offset + from;
  const length = durationInFrames ?? Math.max(0, scope.end - start);
  const local = parentFrame - from;
  if (local < 0 || local >= length) {
    return null;
  }
  const childScope = {
    offset: start,
    end: Math.min(scope.end, start + length),
  };
  return (
    <SequenceContext.Provider value={childScope}>
      <FrameContext.Provider value={local}>{children}</FrameContext.Provider>
    </SequenceContext.Provider>
  );
}

export interface SeriesSequenceProps {
  durationInFrames: number;
  /** Shift this segment's start relative to the end of the previous one. Negative overlaps. */
  offset?: number;
  children?: ReactNode;
}

/** A segment of a `<Series>`. Only read by Series; it renders nothing on its own. */
function SeriesSequence(_props: SeriesSequenceProps) {
  return null;
}

/**
 * Lays its `<Series.Sequence>` children back to back. Each segment starts where the previous
 * one ended, plus its own optional `offset`.
 */
export function Series({ children }: { children?: ReactNode }) {
  let cursor = 0;
  const segments: ReactNode[] = [];
  Children.forEach(children, (child, index) => {
    if (!isValidElement(child) || child.type !== SeriesSequence) {
      throw new KinemaComposeError('BAD_ARGS', 'Series children must be <Series.Sequence> elements', {
        hint: 'wrap each segment as <Series.Sequence durationInFrames={n}>...</Series.Sequence>',
      });
    }
    const props = (child as ReactElement<SeriesSequenceProps>).props;
    const from = cursor + (props.offset ?? 0);
    cursor = from + props.durationInFrames;
    segments.push(
      <Sequence key={index} from={from} durationInFrames={props.durationInFrames}>
        {props.children}
      </Sequence>,
    );
  });
  return <>{segments}</>;
}

Series.Sequence = SeriesSequence;
