/**
 * Headless frame renderer: bundles the entry, loads it in Chrome through puppeteer-core,
 * seeks frame by frame and screenshots each one. Output is a PNG per frame plus a manifest.
 *
 * Determinism: frames are a pure function of (entry, composition, props, frame). The page
 * is a fresh profile, the viewport is exactly the composition size at device scale 1, and
 * the manifest holds no wall-clock values. The same request yields the same bytes.
 */

import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { mkdtemp, mkdir, rm, writeFile } from 'node:fs/promises';
import * as os from 'node:os';
import * as path from 'node:path';
import { pathToFileURL } from 'node:url';
import puppeteer, { type Browser, type Page } from 'puppeteer-core';
import type { VideoConfig } from '../context.ts';
import { KinemaComposeError, toErrorJSON, type KinemaErrorJSON } from '../errors.ts';
import { VERSION, TOOL_NAME } from '../version.ts';
import { findChrome } from './chrome.ts';
import { propsDigest, sourceDigest } from './digest.ts';
import { bundleRuntime } from './bundle.ts';
import { serveDirectory, type AssetServer } from './assetServer.ts';
import { loadEntry } from './entry.ts';
import type { AudioSamples, CollectResult, SeekResult } from '../runtime/browser.tsx';
import type { TextSample } from '../runtime/text.ts';
import {
  isTextSampleFrame,
  mergeTextSamples,
  TEXT_MANIFEST_FILE,
  TEXT_MANIFEST_SCHEMA,
  TEXT_SAMPLE_STRIDE,
  textManifestJSON,
  type TextManifest,
} from './textManifest.ts';

export const MANIFEST_SCHEMA = 'kinema.compose.manifest/1';

export interface FrameRecord {
  frame: number;
  file: string;
  sha256: string;
  bytes: number;
}

export interface Manifest {
  schema: typeof MANIFEST_SCHEMA;
  tool: { name: string; version: string };
  chrome: { version: string };
  entry: string;
  composition: VideoConfig;
  props: Record<string, unknown>;
  frames: FrameRecord[];
  audio: AudioSamples[];
  transparent: boolean;
  digests: { source: string; props: string };
  /** Handles per side: the frames hold duration + 2 * handles files, file 0 is composition frame -handles. */
  handles: number;
}

export interface RenderOptions {
  /** Transparent background: the page is not painted and PNGs keep alpha. */
  transparent?: boolean;
  entry: string;
  compositionId: string;
  frames: number[];
  outDir: string;
  props?: Record<string, unknown>;
  /** Per-frame deadline for delayRender handles. */
  timeoutMs?: number;
  /** Also write text-manifest.json: the text drawn on the sampled frames (see textManifest.ts). */
  textManifest?: boolean;
  /**
   * Handles: N extra frames before the first composition frame and N after the last. Then `frames`
   * are FILE indices in [0, durationInFrames + 2N), file k shows composition frame clamp(k - N, 0, duration - 1):
   * a beat holds its first frame as the incoming shot and its last frame as the outgoing shot. Default 0.
   */
  handles?: number;
}

/**
 * The composition frame a file index shows. With handles N, file k shows composition frame k - N,
 * clamped to [0, durationInFrames - 1], so pre-roll holds the first frame and post-roll the last.
 */
export function compositionFrameFor(file: number, handles: number, durationInFrames: number): number {
  return Math.min(durationInFrames - 1, Math.max(0, file - handles));
}

export interface StillOptions {
  transparent?: boolean;
  entry: string;
  compositionId: string;
  frame: number;
  outFile: string;
  props?: Record<string, unknown>;
  timeoutMs?: number;
}

interface Session {
  browser: Browser;
  /** Read-only HTTP view of the entry folder; closed with the session. */
  assets?: AssetServer;
  page: Page;
  config: VideoConfig;
  chromeVersion: string;
  scratch: string;
  entryAbsolute: string;
  entryBasename: string;
  props: Record<string, unknown>;
  timeoutMs: number | undefined;
  transparent: boolean;
  digests: { source: string; props: string };
}

const COMMON_LAUNCH_ARGS = [
  '--no-first-run',
  '--no-default-browser-check',
  '--disable-extensions',
  '--disable-sync',
  '--hide-scrollbars',
  '--font-render-hinting=none',
  '--force-device-scale-factor=1',
  '--force-color-profile=srgb',
  '--ignore-gpu-blocklist',
];

/**
 * Which GL the bake page renders with. software: SwiftShader on the CPU (the deterministic default for
 * the golden tests). gpu: ANGLE on D3D11, the machine's GPU. auto: gpu when KINEMA_GL is set to auto,
 * otherwise software until a GPU bake has been verified on this machine.
 */
export type GlMode = 'software' | 'gpu' | 'auto';

/** The GL mode from KINEMA_GL (software, gpu or auto). Unset means auto, which resolves to software. */
export function glModeFromEnv(env: NodeJS.ProcessEnv): GlMode {
  const raw = env.KINEMA_GL;
  if (raw === undefined || raw === '' || raw === 'auto') return 'software';
  if (raw === 'software' || raw === 'gpu') return raw;
  throw new KinemaComposeError('BAD_ARGS', `KINEMA_GL must be software, gpu or auto, got "${raw}"`);
}

/** Chrome launch arguments for a GL mode. */
export function glLaunchArgs(mode: Exclude<GlMode, 'auto'>): string[] {
  return mode === 'software'
    ? [...COMMON_LAUNCH_ARGS, '--use-angle=swiftshader', '--enable-unsafe-swiftshader']
    : [...COMMON_LAUNCH_ARGS, '--use-angle=d3d11', '--enable-gpu-rasterization'];
}

const BOOT_TIMEOUT_MS = 60_000;
/** Default per-call protocol timeout. Heavy asset loads can exceed it; KINEMA_PROTOCOL_TIMEOUT_MS overrides it. */
const DEFAULT_PROTOCOL_TIMEOUT_MS = 120_000;

/** The protocol timeout for one page call, from KINEMA_PROTOCOL_TIMEOUT_MS (milliseconds) or the default. */
export function protocolTimeoutMs(env: NodeJS.ProcessEnv): number {
  const raw = env.KINEMA_PROTOCOL_TIMEOUT_MS;
  if (raw === undefined || raw === '') return DEFAULT_PROTOCOL_TIMEOUT_MS;
  const value = Number(raw);
  if (!Number.isInteger(value) || value <= 0) {
    throw new KinemaComposeError('BAD_ARGS', `KINEMA_PROTOCOL_TIMEOUT_MS must be a positive integer of milliseconds, got "${raw}"`);
  }
  return value;
}

export function sha256Hex(bytes: Uint8Array): string {
  return createHash('sha256').update(bytes).digest('hex');
}

export function frameFileName(frame: number): string {
  return `frame-${String(frame).padStart(6, '0')}.png`;
}

function toError(json: KinemaErrorJSON): KinemaComposeError {
  return new KinemaComposeError(json.code, json.message, { hint: json.hint });
}

async function openSession(
  entry: string,
  compositionId: string,
  props: Record<string, unknown> | undefined,
  timeoutMs: number | undefined,
  transparent: boolean,
): Promise<Session> {
  const loaded = await loadEntry(entry);
  const config = loaded.compositions.find((c) => c.id === compositionId);
  if (config === undefined) {
    throw new KinemaComposeError('COMPOSITION_NOT_FOUND', `no composition with id "${compositionId}" in ${entry}`, {
      details: { available: loaded.compositions.map((c) => c.id) },
    });
  }
  const chrome = findChrome();
  const script = await bundleRuntime(loaded.absolutePath);

  const scratch = await mkdtemp(path.join(os.tmpdir(), 'kinema-compose-'));
  const profile = path.join(scratch, 'profile');
  await mkdir(profile);
  await writeFile(path.join(scratch, 'bundle.js'), script);
  await writeFile(
    path.join(scratch, 'index.html'),
    '<!doctype html><html><head><meta charset="utf-8"><style>' +
      `html,body{margin:0;padding:0;background:${transparent ? 'transparent' : '#ffffff'};overflow:hidden}` +
      '</style></head><body><div id="kc-root"></div><script src="bundle.js"></script></body></html>',
  );

  let browser: Browser;
  try {
    browser = await puppeteer.launch({
      executablePath: chrome.path,
      headless: true,
      userDataDir: profile,
      args: glLaunchArgs(glModeFromEnv(process.env) === 'gpu' ? 'gpu' : 'software'),
      protocolTimeout: protocolTimeoutMs(process.env),
    });
  } catch (cause) {
    await rm(scratch, { recursive: true, force: true });
    throw new KinemaComposeError('LAUNCH_FAILED', `Chrome at ${chrome.path} did not start: ${(cause as Error).message}`, { cause });
  }

  const digests = { source: await sourceDigest(loaded.absolutePath), props: propsDigest(props ?? {}) };
  const session: Session = {
    browser,
    page: undefined as unknown as Page,
    config,
    chromeVersion: await browser.version(),
    scratch,
    entryAbsolute: loaded.absolutePath,
    entryBasename: path.basename(loaded.absolutePath),
    props: props ?? {},
    timeoutMs,
    transparent,
    digests,
  };
  try {
    const page = await browser.newPage();
    session.page = page;
    await page.setViewport({ width: config.width, height: config.height, deviceScaleFactor: 1 });
    const problems: string[] = [];
    page.on('pageerror', (error) => problems.push(String((error as Error).message ?? error)));
    page.on('console', (message) => {
      if (message.type() === 'error') problems.push(message.text());
    });
    await page.goto(pathToFileURL(path.join(scratch, 'index.html')).href, { waitUntil: 'load', timeout: BOOT_TIMEOUT_MS });
    try {
      await page.waitForFunction(() => typeof window.__kinema === 'object', { timeout: BOOT_TIMEOUT_MS });
    } catch (cause) {
      throw new KinemaComposeError('RUNTIME_BOOT_FAILED', 'the page did not expose the runtime', {
        details: { problems },
        cause,
      });
    }
    const assetBase = pathToFileURL(path.dirname(loaded.absolutePath) + path.sep).href;
    session.assets = await serveDirectory(path.dirname(loaded.absolutePath));
    const assetServer = session.assets.base;
    await page.evaluate(
      (urls: { base: string; server: string }) => window.__kinema!.configure({ assetBase: urls.base, assetServer: urls.server }),
      { base: assetBase, server: assetServer },
    );
    return session;
  } catch (error) {
    await closeSession(session);
    throw error;
  }
}

async function closeSession(session: Session): Promise<void> {
  try {
    await session.browser.close();
  } catch {
    // the browser may already be gone; the scratch directory is removed regardless
  }
  await session.assets?.close().catch(() => undefined);
  await rm(session.scratch, { recursive: true, force: true });
}

async function seek(session: Session, frame: number): Promise<void> {
  const result = (await session.page.evaluate(
    (request: { compositionId: string; frame: number; props: Record<string, unknown>; timeoutMs?: number }) =>
      window.__kinema!.seek(request),
    {
      compositionId: session.config.id,
      frame,
      props: session.props,
      ...(session.timeoutMs !== undefined ? { timeoutMs: session.timeoutMs } : {}),
    },
  )) as SeekResult;
  if (!result.ok) {
    throw toError(result.error);
  }
}

async function capture(session: Session): Promise<Uint8Array> {
  const { width, height } = session.config;
  const png = await session.page.screenshot({
    type: 'png',
    clip: { x: 0, y: 0, width, height },
    captureBeyondViewport: false,
    omitBackground: session.transparent,
  });
  return new Uint8Array(png);
}

async function readTextSamples(session: Session): Promise<TextSample[]> {
  return (await session.page.evaluate(() => window.__kinema!.readText())) as TextSample[];
}

async function collectAudio(session: Session): Promise<AudioSamples[]> {
  const result = (await session.page.evaluate(
    (compositionId: string) => window.__kinema!.collectAudio(compositionId),
    session.config.id,
  )) as CollectResult;
  if (!result.ok) throw toError(result.error);
  return result.audio;
}

/** Render the given frames of one composition into `outDir`, and write manifest.json. */
export async function renderFrames(options: RenderOptions): Promise<Manifest> {
  const session = await openSession(options.entry, options.compositionId, options.props, options.timeoutMs, options.transparent ?? false);
  try {
    const handles = options.handles ?? 0;
    if (!Number.isInteger(handles) || handles < 0) {
      throw new KinemaComposeError('BAD_ARGS', `handles must be a whole number of frames, got ${handles}`);
    }
    const fileCount = session.config.durationInFrames + 2 * handles;
    for (const frame of options.frames) {
      if (!Number.isInteger(frame) || frame < 0 || frame >= fileCount) {
        throw new KinemaComposeError('FRAME_OUT_OF_RANGE', `frame ${frame} is outside [0, ${fileCount})`, {
          details: { frame, durationInFrames: session.config.durationInFrames, handles },
        });
      }
    }
    const audio = await collectAudio(session);
    const entryDir = path.dirname(session.entryAbsolute);
    for (const placement of audio) {
      const resolved = /^[A-Za-z]:[\\/]/.test(placement.src) || path.isAbsolute(placement.src)
        ? placement.src
        : path.resolve(entryDir, placement.src);
      if (!existsSync(resolved)) {
        throw new KinemaComposeError('ASSET_NOT_FOUND', `audio file not found: ${placement.src}`, {
          hint: 'pass an absolute path or a path relative to the entry file',
          details: { src: placement.src, resolved },
        });
      }
    }
    await mkdir(options.outDir, { recursive: true });
    const frames: FrameRecord[] = [];
    const text: Array<{ frame: number; samples: TextSample[] }> = [];
    const duration = session.config.durationInFrames;
    for (const index of options.frames) {
      const frame = compositionFrameFor(index, handles, duration);
      await seek(session, frame);
      // Text is sampled on real composition frames only, never on a clamped handle.
      const real = index - handles === frame;
      if (options.textManifest && real && isTextSampleFrame(frame, duration)) {
        text.push({ frame, samples: await readTextSamples(session) });
      }
      const bytes = await capture(session);
      const file = frameFileName(index);
      await writeFile(path.join(options.outDir, file), bytes);
      frames.push({ frame: index, file, sha256: sha256Hex(bytes), bytes: bytes.byteLength });
    }
    if (options.textManifest) {
      const textManifest: TextManifest = {
        schema: TEXT_MANIFEST_SCHEMA,
        tool: { name: TOOL_NAME, version: VERSION },
        composition: session.config.id,
        width: session.config.width,
        height: session.config.height,
        stride: TEXT_SAMPLE_STRIDE,
        sampled_frames: text.map((t) => t.frame),
        runs: mergeTextSamples(text),
      };
      await writeFile(path.join(options.outDir, TEXT_MANIFEST_FILE), textManifestJSON(textManifest));
    }
    const manifest: Manifest = {
      schema: MANIFEST_SCHEMA,
      tool: { name: TOOL_NAME, version: VERSION },
      chrome: { version: session.chromeVersion },
      entry: session.entryBasename,
      composition: session.config,
      props: session.props,
      transparent: session.transparent,
      digests: session.digests,
      handles,
      frames,
      audio,
    };
    await writeFile(path.join(options.outDir, 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`);
    return manifest;
  } finally {
    await closeSession(session);
  }
}

/** Render one frame to a PNG file. */
export async function renderStill(options: StillOptions): Promise<{ file: string; bytes: number; sha256: string }> {
  const session = await openSession(options.entry, options.compositionId, options.props, options.timeoutMs, options.transparent ?? false);
  try {
    if (!Number.isInteger(options.frame) || options.frame < 0 || options.frame >= session.config.durationInFrames) {
      throw new KinemaComposeError('FRAME_OUT_OF_RANGE', `frame ${options.frame} is outside [0, ${session.config.durationInFrames})`, {
        details: { frame: options.frame, durationInFrames: session.config.durationInFrames },
      });
    }
    await seek(session, options.frame);
    const bytes = await capture(session);
    await mkdir(path.dirname(path.resolve(options.outFile)), { recursive: true });
    await writeFile(options.outFile, bytes);
    return { file: path.resolve(options.outFile), bytes: bytes.byteLength, sha256: sha256Hex(bytes) };
  } finally {
    await closeSession(session);
  }
}
