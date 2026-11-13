import { describe, expect, test } from 'bun:test';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { FrameContext, VideoConfigContext, useTimeline, type TimelineInfo } from '../src/context.ts';

function probe(frame: number, durationInFrames: number): TimelineInfo {
  let seen: TimelineInfo | undefined;
  function Probe() {
    seen = useTimeline();
    return null;
  }
  renderToStaticMarkup(
    createElement(
      VideoConfigContext.Provider,
      { value: { id: 't', width: 10, height: 10, fps: 30, durationInFrames } },
      createElement(FrameContext.Provider, { value: frame }, createElement(Probe)),
    ),
  );
  return seen!;
}

describe('useTimeline', () => {
  test('frame, fps, length, progress and seconds come from the timeline', () => {
    expect(probe(15, 61)).toEqual({ frame: 15, fps: 30, durationInFrames: 61, progress: 0.25, seconds: 0.5 });
  });

  test('progress runs 0 to 1 over the frames, and a one-frame composition is 0', () => {
    expect(probe(0, 61).progress).toBe(0);
    expect(probe(60, 61).progress).toBe(1);
    expect(probe(0, 1).progress).toBe(0);
  });
});
