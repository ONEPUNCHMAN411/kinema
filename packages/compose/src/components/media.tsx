import { useLayoutEffect, useRef, type CSSProperties } from 'react';
import { useFrame, useVideoConfig } from '../context.ts';
import { KinemaComposeError } from '../errors.ts';
import { continueRender, delayRender, failRender } from '../async/delay.ts';
import { store } from '../runtime/store.ts';

export interface ImgProps {
  /** A local file path (absolute, or relative to the entry file). Remote URLs are refused. */
  src: string;
  alt?: string;
  style?: CSSProperties;
}

/** Turn a src into a URL the renderer page can load. Remote URLs are refused on purpose. */
export function resolveAssetUrl(src: string, base: string | undefined): string {
  if (/^(https?|ftp|ws|wss):/i.test(src)) {
    throw new KinemaComposeError('ASSET_NOT_FOUND', `remote asset "${src}" is not allowed`, {
      hint: 'download the file to a local path first; remote fetches make frames depend on the network',
    });
  }
  if (/^(file|data|blob):/i.test(src)) {
    return src;
  }
  if (/^[A-Za-z]:[\\/]/.test(src) || src.startsWith('/')) {
    const normal = src.replace(/\\/g, '/').replace(/^\/+/, '');
    return `file:///${encodeURI(normal)}`;
  }
  if (base === undefined) {
    throw new KinemaComposeError('ASSET_NOT_FOUND', `relative asset "${src}" has no base directory`, {
      hint: 'run through `kc render`, or pass an absolute path',
    });
  }
  return new URL(src, base).href;
}

/**
 * A local image. The frame waits (delayRender) until the browser has decoded it, so the
 * screenshot never catches a half-loaded picture. A missing file fails the frame with
 * ASSET_NOT_FOUND.
 */
export function Img({ src, alt = '', style }: ImgProps) {
  const url = resolveAssetUrl(src, store.assetBase);
  const ref = useRef<HTMLImageElement>(null);

  useLayoutEffect(() => {
    const img = ref.current;
    if (img === null) return;
    if (img.complete && img.naturalWidth > 0) return;
    const handle = delayRender(`image ${src}`);
    const missing = () =>
      failRender(
        handle,
        new KinemaComposeError('ASSET_NOT_FOUND', `could not load image "${src}"`, {
          hint: 'check the path exists and is a PNG, JPEG, WebP or GIF',
          details: { src: url },
        }),
      );
    if (img.complete) {
      missing();
      return;
    }
    const onLoad = () => continueRender(handle);
    img.addEventListener('load', onLoad, { once: true });
    img.addEventListener('error', missing, { once: true });
    return () => {
      img.removeEventListener('load', onLoad);
      img.removeEventListener('error', missing);
    };
  }, [url, src]);

  return <img ref={ref} src={url} alt={alt} draggable={false} style={{ display: 'block', ...style }} />;
}

/** Synchronous frame source for <Video>: returns a local image path for (src, frame, fps). */
export type VideoFrameExtractor = (src: string, frame: number, fps: number) => string;

let extractor: VideoFrameExtractor | null = null;

/** Install (or clear with null) the function that maps a video frame to a local image. */
export function setVideoFrameExtractor(next: VideoFrameExtractor | null): void {
  extractor = next;
}

export interface VideoProps {
  src: string;
  alt?: string;
  style?: CSSProperties;
}

/**
 * Frame-exact video. Decoding video is not part of v0: this renders through an extractor
 * you install with setVideoFrameExtractor(), which must hand back a local image for each
 * frame. Without one it fails with VIDEO_EXTRACTOR_MISSING.
 */
export function Video({ src, alt, style }: VideoProps) {
  const frame = useFrame();
  const { fps } = useVideoConfig();
  if (extractor === null) {
    throw new KinemaComposeError('VIDEO_EXTRACTOR_MISSING', `<Video src="${src}"> has no frame extractor`, {
      hint: 'install a video frame extractor with setVideoFrameExtractor() or replace <Video> with <Img>',
    });
  }
  return <Img src={extractor(src, frame, fps)} alt={alt} style={style} />;
}
