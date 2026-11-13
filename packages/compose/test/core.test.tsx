import { describe, expect, test, beforeEach } from 'bun:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { createElement, type ReactNode } from 'react';
import { Composition } from '../src/components/Composition.tsx';
import { Sequence, Series } from '../src/components/Sequence.tsx';
import { Fill, Stack } from '../src/components/layout.tsx';
import { useFrame, useVideoConfig } from '../src/context.ts';
import { store, resetActive } from '../src/runtime/store.ts';
import { KinemaComposeError } from '../src/errors.ts';

function Label({ tag = '' }: { tag?: string }) {
  const frame = useFrame();
  return <span data-tag={tag}>{frame}</span>;
}

function Root({ children }: { children?: ReactNode }) {
  return <>{children}</>;
}

function activate(id: string, frame: number, props: Record<string, unknown> = {}) {
  store.activeId = id;
  store.frame = frame;
  store.props = props;
}

beforeEach(() => resetActive());

describe('Composition', () => {
  test('registers its config without rendering content when not active', () => {
    const html = renderToStaticMarkup(
      createElement(Root, null,
        createElement(Composition, { id: 'reg-a', width: 1280, height: 720, fps: 30, durationInFrames: 90, component: Label, defaultProps: { tag: 'x' } }),
      ),
    );
    expect(html).toBe('');
    expect(store.compositions.get('reg-a')).toEqual({ id: 'reg-a', width: 1280, height: 720, fps: 30, durationInFrames: 90 });
  });

  test('renders the selected composition with merged props and frame', () => {
    const html = renderToStaticMarkup(
      createElement(Composition, {
        id: 'act-a', width: 640, height: 360, fps: 24, durationInFrames: 10,
        component: Label, defaultProps: { tag: 'default' },
      }),
    );
    activate('act-a', 4, { tag: 'override' });
    const shown = renderToStaticMarkup(
      createElement(Composition, {
        id: 'act-a', width: 640, height: 360, fps: 24, durationInFrames: 10,
        component: Label, defaultProps: { tag: 'default' },
      }),
    );
    expect(html).toBe('');
    expect(shown).toContain('data-kinema-composition="act-a"');
    expect(shown).toContain('data-tag="override"');
    expect(shown).toContain('>4<');
  });

  test('rejects invalid dimensions with BAD_ARGS', () => {
    expect(() =>
      renderToStaticMarkup(
        createElement(Composition, { id: 'bad-dim', width: 0, height: 10, fps: 30, durationInFrames: 5, component: Label }),
      ),
    ).toThrow(KinemaComposeError);
  });

  test('a different config under the same id is rejected', () => {
    renderToStaticMarkup(createElement(Composition, { id: 'dup', width: 10, height: 10, fps: 30, durationInFrames: 5, component: Label }));
    expect(() =>
      renderToStaticMarkup(createElement(Composition, { id: 'dup', width: 20, height: 10, fps: 30, durationInFrames: 5, component: Label })),
    ).toThrow(KinemaComposeError);
  });
});

describe('hooks outside a composition', () => {
  test('useFrame throws a typed error', () => {
    expect(() => renderToStaticMarkup(createElement(Label, { tag: 'x' }))).toThrow(KinemaComposeError);
  });
  test('useVideoConfig reads fps and length from the composition', () => {
    function Probe() {
      const cfg = useVideoConfig();
      return <i>{`${cfg.fps}/${cfg.durationInFrames}`}</i>;
    }
    activate('vc-a', 0);
    const html = renderToStaticMarkup(
      createElement(Composition, { id: 'vc-a', width: 8, height: 8, fps: 25, durationInFrames: 40, component: Probe }),
    );
    expect(html).toContain('25/40');
  });
});

describe('Sequence', () => {
  test('children see the frame relative to from, and nothing outside the range', () => {
    const seqOf = (frame: number) => {
      activate('seq-a', frame);
      return renderToStaticMarkup(
        createElement(Composition, {
          id: 'seq-a', width: 8, height: 8, fps: 30, durationInFrames: 100,
          component: () => createElement(Sequence, { from: 10, durationInFrames: 5 }, createElement(Label, { tag: 's' })),
        }),
      );
    };
    expect(seqOf(9)).not.toContain('data-tag');
    expect(seqOf(10)).toContain('>0<');
    expect(seqOf(14)).toContain('>4<');
    expect(seqOf(15)).not.toContain('data-tag');
  });
});

describe('Series', () => {
  test('segments start where the previous one ended, with offsets', () => {
    const at = (frame: number) => {
      activate('series-a', frame);
      return renderToStaticMarkup(
        createElement(Composition, {
          id: 'series-a', width: 8, height: 8, fps: 30, durationInFrames: 100,
          component: () =>
            createElement(
              Series,
              null,
              createElement(Series.Sequence, { durationInFrames: 10 }, createElement(Label, { tag: 'one' })),
              createElement(Series.Sequence, { durationInFrames: 20, offset: -5 }, createElement(Label, { tag: 'two' })),
            ),
        }),
      );
    };
    // the second segment starts at 10 - 5 = 5: frame 4 is still only the first segment
    expect(at(4)).toContain('data-tag="one"');
    expect(at(4)).not.toContain('data-tag="two"');
    // at frame 5 the second segment begins (local frame 0); the first overlaps until frame 9
    expect(at(5)).toContain('data-tag="two"');
    expect(at(5)).toContain('>0<');
    expect(at(9)).toContain('data-tag="one"');
    expect(at(9)).toContain('data-tag="two"');
  });
});

describe('layout primitives', () => {
  test('Fill covers the composition', () => {
    const html = renderToStaticMarkup(createElement(Fill, null, 'hi'));
    expect(html).toContain('position:absolute');
    expect(html).toContain('inset:0');
    expect(html).toContain('>hi<');
  });
  test('Stack sets direction and gap', () => {
    const html = renderToStaticMarkup(createElement(Stack, { direction: 'row', gap: 12 }, 'a'));
    expect(html).toContain('flex-direction:row');
    expect(html).toContain('gap:12px');
  });
});
