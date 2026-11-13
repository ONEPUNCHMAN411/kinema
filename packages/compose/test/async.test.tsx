import { describe, expect, test, beforeEach } from 'bun:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { createElement } from 'react';
import { continueRender, delayRender, clearDelays, waitForDelays, failRender } from '../src/async/delay.ts';
import { resolveAssetUrl, Video, setVideoFrameExtractor, Img } from '../src/components/media.tsx';
import { Audio } from '../src/components/Audio.tsx';
import { Composition } from '../src/components/Composition.tsx';
import { Sequence } from '../src/components/Sequence.tsx';
import { store, resetActive, type AudioPlacement } from '../src/runtime/store.ts';
import { KinemaComposeError } from '../src/errors.ts';

beforeEach(() => {
  clearDelays();
  resetActive();
  store.audio = null;
  store.assetBase = undefined;
  setVideoFrameExtractor(null);
});

describe('delayRender / continueRender', () => {
  test('waits until the handle is continued', async () => {
    const handle = delayRender('font Inter');
    setTimeout(() => continueRender(handle), 15);
    await waitForDelays(2000);
  });

  test('continuing an unknown handle is a typed BAD_ARGS error', () => {
    const handle = delayRender('once');
    continueRender(handle);
    try {
      continueRender(handle);
      throw new Error('expected throw');
    } catch (e) {
      expect((e as KinemaComposeError).code).toBe('BAD_ARGS');
      expect((e as KinemaComposeError).message).toContain('once');
    }
  });

  test('a handle that is never continued times out and names the label', async () => {
    delayRender('slow asset', { timeoutInMilliseconds: 10 });
    try {
      await waitForDelays(2000);
      throw new Error('expected throw');
    } catch (e) {
      expect((e as KinemaComposeError).code).toBe('RENDER_TIMEOUT');
      expect((e as KinemaComposeError).message).toContain('slow asset');
    }
  });

  test('the overall frame deadline also reports RENDER_TIMEOUT', async () => {
    delayRender('forever', { timeoutInMilliseconds: 60_000 });
    try {
      await waitForDelays(20);
      throw new Error('expected throw');
    } catch (e) {
      expect((e as KinemaComposeError).code).toBe('RENDER_TIMEOUT');
      expect((e as KinemaComposeError).message).toContain('forever');
    }
  });

  test('a failed handle rejects with its own error', async () => {
    const handle = delayRender('image x.png');
    failRender(handle, new KinemaComposeError('ASSET_NOT_FOUND', 'missing'));
    try {
      await waitForDelays(2000);
      throw new Error('expected throw');
    } catch (e) {
      expect((e as KinemaComposeError).code).toBe('ASSET_NOT_FOUND');
    }
  });

  test('an empty label is rejected', () => {
    expect(() => delayRender('')).toThrow(KinemaComposeError);
  });
});

describe('resolveAssetUrl', () => {
  test('windows and posix absolute paths become file URLs', () => {
    expect(resolveAssetUrl('C:\\media\\a b.png', undefined)).toBe('file:///C:/media/a%20b.png');
    expect(resolveAssetUrl('/srv/x.png', undefined)).toBe('file:///srv/x.png');
  });
  test('relative paths resolve against the base', () => {
    expect(resolveAssetUrl('img/a.png', 'file:///repo/examples/')).toBe('file:///repo/examples/img/a.png');
  });
  test('remote urls are refused', () => {
    expect(() => resolveAssetUrl('https://example.com/a.png', undefined)).toThrow(KinemaComposeError);
  });
  test('relative paths without a base are refused', () => {
    expect(() => resolveAssetUrl('a.png', undefined)).toThrow(KinemaComposeError);
  });
});

describe('Img', () => {
  test('renders an img with the resolved url', () => {
    store.assetBase = 'file:///repo/examples/';
    const html = renderToStaticMarkup(createElement(Img, { src: 'a.png', alt: 'a' }));
    expect(html).toContain('src="file:///repo/examples/a.png"');
  });
});

describe('Video', () => {
  test('without an extractor it fails with VIDEO_EXTRACTOR_MISSING', () => {
    store.activeId = 'vid-a';
    try {
      renderToStaticMarkup(createElement(Composition, {
        id: 'vid-a', width: 8, height: 8, fps: 30, durationInFrames: 5,
        component: () => createElement(Video, { src: 'clip.mp4' }),
      }));
      throw new Error('expected throw');
    } catch (e) {
      expect((e as KinemaComposeError).code).toBe('VIDEO_EXTRACTOR_MISSING');
    }
  });

  test('with an extractor it renders the extracted frame', () => {
    setVideoFrameExtractor((src, frame) => `/frames/${src}-${frame}.png`);
    store.activeId = 'vid-b';
    store.frame = 3;
    const html = renderToStaticMarkup(createElement(Composition, {
      id: 'vid-b', width: 8, height: 8, fps: 30, durationInFrames: 5,
      component: () => createElement(Video, { src: 'clip.mp4' }),
    }));
    expect(html).toContain('file:///frames/clip.mp4-3.png');
  });
});

describe('Audio', () => {
  test('registers placements on the absolute timeline with the sequence offset', () => {
    const placements = new Map<string, AudioPlacement>();
    store.audio = placements;
    store.activeId = 'aud-a';
    store.frame = 25; // inside the Sequence, so its Audio mounts on this frame
    renderToStaticMarkup(createElement(Composition, {
      id: 'aud-a', width: 8, height: 8, fps: 30, durationInFrames: 100,
      component: () =>
        createElement(
          'div',
          null,
          createElement(Audio, { src: 'bg.wav', volume: 0.5 }),
          createElement(
            Sequence,
            { from: 20, durationInFrames: 30 },
            createElement(Audio, { src: 'hit.wav', startFrom: 4, durationInFrames: 10, volume: (f: number) => 1 - f / 10 }),
          ),
        ),
    }));
    const all = [...placements.values()];
    const bg = all.find((p) => p.src === 'bg.wav');
    const hit = all.find((p) => p.src === 'hit.wav');
    expect(bg).toMatchObject({ startFrame: 0, endFrame: 100, volume: 0.5 });
    expect(hit).toMatchObject({ startFrame: 24, endFrame: 34 });
  });
});
