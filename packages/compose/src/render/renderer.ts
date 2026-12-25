/**
 * Headless frame renderer: bundles the entry, loads it in Chrome through puppeteer-core,
 * seeks frame by frame and screenshots each one. Output is a PNG per frame plus a manifest.
 *
 * Determinism: frames are a pure function of (entry, composition, props, frame, GL). The page
 * is a fresh profile, the viewport is exactly the composition size at device scale 1, and
 * the manifest holds no wall-clock values. The same request on the same renderer yields the same
 * bytes, and the manifest records which renderer that was (KINEMA_GL; unset means auto).
 */

import { AP1_CHROMATICITIES, encodeDeepExr, encodeExr } from './exr.ts';
import type { FloatFrame } from '../three/passes.ts';
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { mkdtemp, mkdir, readFile, rename, rm, writeFile } from 'node:fs/promises';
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
import type { CameraSample, CoverageSample, Ink3DSample, MotionSample } from '../runtime/motion.ts';
import {
  isTextSampleFrame,
  mergeTextSamples,
  TEXT_MANIFEST_FILE,
  TEXT_MANIFEST_SCHEMA,
  TEXT_SAMPLE_STRIDE,
  textManifestJSON,
  type TextManifest,
} from './textManifest.ts';
import {
  isMotionSampleFrame,
  mergeCameraSamples,
  mergeMotionSamples,
  MOTION_MANIFEST_FILE,
  MOTION_MANIFEST_SCHEMA,
  MOTION_SAMPLE_STRIDE,
  motionManifestJSON,
  type MotionManifest,
} from './motionManifest.ts';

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
  /**
   * The GL that made these pixels: what was asked for, what was used, and the renderer string the
   * page reported (for example "ANGLE (NVIDIA, NVIDIA GeForce RTX 4060 Direct3D11, D3D11)"). Two
   * bakes on different renderers are not pixel-identical, so the bake says which one it is.
   */
  gl: { requested: GlMode; mode: ResolvedGlMode; renderer: string };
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
  /** Render passes to write next to the frames (`aov-<name>/frame-N.png`): depth, normal, id, albedo. */
  aovs?: string[];
  /** Float passes for one `exr/frame-N.exr` per frame, scene-linear ACEScg (see three/passes.ts). */
  exr?: string[];
  /** Draw with the savings of a tune (three/tune.ts). */
  tune?: import('../three/tune.ts').Tune;
  /** Which take of the keys set by hand (edit/hands.ts); left out, the plain one. */
  take?: string;
  /** Film pictures traced by `kin film trace` from what `packFrames` wrote into this folder. */
  traced?: string;
  /** Keep frames a stopped render already finished, when the source, props and settings are the same. */
  resume?: boolean;
  /** Browsers drawing at once. Default 1. */
  workers?: number;
  /** `problems` holds what the pages complained about: a failed shader here means objects are missing from the frames. */
  onProgress?: (p: { reused: number; restarts: number; problems: string[] }) => void;
}

/**
 * The composition frame a file index shows. With handles N, file k shows composition frame k - N,
 * clamped to [0, durationInFrames - 1], so pre-roll holds the first frame and post-roll the last.
 */
export function compositionFrameFor(file: number, handles: number, durationInFrames: number): number {
  return Math.min(durationInFrames - 1, Math.max(0, file - handles));
}

/** Passes `--exr` takes (the list in three/passes.ts, repeated so the CLI does not load three). */
export const EXR_PASS_NAMES = ['beauty', 'diffuse', 'specular', 'emission', 'groups', 'crypto', 'depth', 'normal', 'position', 'albedo', 'motion', 'deep', 'noise'] as const;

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
  /** Page errors and console errors seen so far (reported with every still and render). */
  problems?: string[];
  /** What the film renderer said about each frame: samples, times, things it left out. */
  film?: string[];
  transparent: boolean;
  digests: { source: string; props: string };
  gl: { requested: GlMode; mode: ResolvedGlMode; renderer: string };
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
 * Which GL the bake page renders with. software: SwiftShader on the CPU. gpu: ANGLE on D3D11, the
 * machine's GPU. auto: the GPU when a page on this machine reports a hardware renderer, software
 * when it does not. Unset means auto, so a bake uses the GPU when the machine has one; the golden
 * and pixel tests pin software (see bunfig.toml).
 */
export type GlMode = 'software' | 'gpu' | 'auto';

/** A mode with auto settled: the one a browser was actually launched with. */
export type ResolvedGlMode = Exclude<GlMode, 'auto'>;

/** The GL mode from KINEMA_GL (software, gpu or auto). Unset or empty means auto: probe for a GPU. */
export function glModeFromEnv(env: NodeJS.ProcessEnv): GlMode {
  const raw = env.KINEMA_GL;
  if (raw === undefined || raw === '' || raw === 'auto') return 'auto';
  if (raw === 'software' || raw === 'gpu') return raw;
  throw new KinemaComposeError('BAD_ARGS', `KINEMA_GL must be software, gpu or auto, got "${raw}"`);
}

/**
 * True when a WebGL renderer string names a CPU rasteriser: SwiftShader (the software GL Chrome
 * bundles), llvmpipe or Mesa's softpipe, or the Windows basic display adapter. No WebGL at all (an
 * empty string) is not a usable GPU either.
 */
export function isSoftwareRenderer(name: string): boolean {
  const trimmed = name.trim();
  if (trimmed === '') return true;
  return /swiftshader|llvmpipe|softpipe|software rasterizer|basic render|microsoft basic/i.test(trimmed);
}

/**
 * The ANGLE backend that reaches the GPU on this platform: D3D11 on Windows, Metal on macOS, and
 * OpenGL ES through EGL on Linux (verified on Tesla P100s: hardware WebGL2, where D3D11 does not exist).
 * KINEMA_ANGLE overrides it (for example vulkan, gl-egl, metal, d3d11).
 */
export function gpuAngleBackend(platform: NodeJS.Platform = process.platform, env: NodeJS.ProcessEnv = process.env): string {
  const override = env.KINEMA_ANGLE;
  if (override !== undefined && override !== '') {
    if (!/^(d3d11|d3d9|metal|vulkan|gl|gl-egl|gles|gles-egl)$/.test(override)) {
      throw new KinemaComposeError('BAD_ARGS', `KINEMA_ANGLE must be an ANGLE backend (d3d11, metal, vulkan, gl-egl, ...), got "${override}"`);
    }
    return override;
  }
  if (platform === 'win32') return 'd3d11';
  if (platform === 'darwin') return 'metal';
  return 'gl-egl';
}

/** Chrome launch arguments for a GL mode. */
export function glLaunchArgs(mode: ResolvedGlMode, platform: NodeJS.Platform = process.platform, env: NodeJS.ProcessEnv = process.env): string[] {
  if (mode === 'software') return [...COMMON_LAUNCH_ARGS, '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--enable-unsafe-webgpu', '--use-webgpu-adapter=swiftshader', '--enable-features=Vulkan', '--disable-vulkan-surface'];
  const angle = gpuAngleBackend(platform, env);
  const extra = angle === 'vulkan' ? ['--enable-features=Vulkan', '--disable-vulkan-surface'] : [];
  // The film renderer computes on the card through WebGPU; Linux only offers it with Vulkan.
  const compute = angle === 'vulkan' || platform === 'linux' ? ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--disable-vulkan-surface'] : ['--enable-unsafe-webgpu'];
  return [...COMMON_LAUNCH_ARGS, '--use-gl=angle', `--use-angle=${angle}`, ...extra, ...compute, '--enable-gpu-rasterization'];
}

const BOOT_TIMEOUT_MS = 60_000;
/** Per-call protocol timeout: a last resort, long enough for a traced frame. The page's own deadlines are shorter and name what is late; KINEMA_PROTOCOL_TIMEOUT_MS overrides it. */
const DEFAULT_PROTOCOL_TIMEOUT_MS = 1_800_000;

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

/** A browser that started, with the GL it settled on. */
interface OpenedBrowser {
  browser: Browser;
  mode: ResolvedGlMode;
  renderer: string;
}

/** The unmasked WebGL renderer string, or '' when the page has no WebGL at all. */
async function probeRenderer(browser: Browser): Promise<string> {
  const page = await browser.newPage();
  try {
    return (await page.evaluate(() => {
      const canvas = document.createElement('canvas');
      const gl = canvas.getContext('webgl2') ?? canvas.getContext('webgl');
      if (gl === null) return '';
      const info = gl.getExtension('WEBGL_debug_renderer_info');
      const name: unknown = info === null ? gl.getParameter(gl.RENDERER) : gl.getParameter(info.UNMASKED_RENDERER_WEBGL);
      return typeof name === 'string' ? name : String(name);
    })) as string;
  } finally {
    await page.close().catch(() => undefined);
  }
}

/** Launch Chrome in one GL mode and read the renderer it got. Closes the browser if the probe fails. */
async function openBrowser(
  executablePath: string,
  profile: string,
  mode: ResolvedGlMode,
  timeout: number,
): Promise<OpenedBrowser> {
  const browser = await puppeteer.launch({
    executablePath,
    headless: true,
    userDataDir: profile,
    args: glLaunchArgs(mode),
    protocolTimeout: timeout,
  });
  try {
    return { browser, mode, renderer: await probeRenderer(browser) };
  } catch (cause) {
    await browser.close().catch(() => undefined);
    throw cause;
  }
}

/**
 * The browser for one session. An explicit mode is taken as given: if a machine asked for the GPU and
 * the GPU is broken, that is an error and not a silent slow bake. Auto asks the page which renderer
 * it got and keeps the GPU only if that is real hardware, otherwise launches again on software.
 */
async function launchForSession(executablePath: string, profile: string, timeout: number): Promise<OpenedBrowser> {
  const requested = glModeFromEnv(process.env);
  if (requested !== 'auto') return openBrowser(executablePath, profile, requested, timeout);
  try {
    const gpu = await openBrowser(executablePath, profile, 'gpu', timeout);
    if (!isSoftwareRenderer(gpu.renderer)) return gpu;
    await gpu.browser.close().catch(() => undefined);
  } catch {
    // no usable GPU here: the software launch below is the answer, not a failure
  }
  return openBrowser(executablePath, profile, 'software', timeout);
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

  const protocolTimeout = protocolTimeoutMs(process.env);
  let opened: OpenedBrowser;
  try {
    opened = await launchForSession(chrome.path, profile, protocolTimeout);
  } catch (cause) {
    await rm(scratch, { recursive: true, force: true });
    throw new KinemaComposeError('LAUNCH_FAILED', `Chrome at ${chrome.path} did not start: ${(cause as Error).message}`, { cause });
  }
  const browser = opened.browser;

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
    gl: { requested: glModeFromEnv(process.env), mode: opened.mode, renderer: opened.renderer },
  };
  try {
    const page = await browser.newPage();
    session.page = page;
    await page.setViewport({ width: config.width, height: config.height, deviceScaleFactor: 1 });
    const problems: string[] = [];
    session.problems = problems;
    page.on('pageerror', (error) => problems.push(String((error as Error).message ?? error)));
    page.on('console', (message) => {
      if (message.type() === 'info' && message.text().startsWith('film: ')) (session.film ??= []).push(message.text().slice(6));
      // The browser only warns when the graphics card refuses a draw, but then something is missing from the picture.
      const refused = /GL_INVALID|WebGL: INVALID|OUT_OF_MEMORY|CONTEXT_LOST/.test(message.text());
      if ((message.type() === 'error' || refused) && problems.length < 200) problems.push(message.text());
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

async function readCameraSample(session: Session): Promise<CameraSample | null> {
  return (await session.page.evaluate(() => window.__kinema!.readCamera())) as CameraSample | null;
}

async function readMotionSamples(session: Session): Promise<MotionSample[]> {
  return (await session.page.evaluate(() => window.__kinema!.readMotion())) as MotionSample[];
}

async function collectAudio(session: Session): Promise<AudioSamples[]> {
  const result = (await session.page.evaluate(
    (args: { compositionId: string; props: Record<string, unknown> }) => window.__kinema!.collectAudio(args.compositionId, args.props),
    { compositionId: session.config.id, props: session.props },
  )) as CollectResult;
  if (!result.ok) throw toError(result.error);
  return result.audio;
}

/** What one finished frame leaves behind: its file, and the samples the manifests are built from. */
interface FrameDone {
  index: number;
  frame: number;
  record: FrameRecord;
  text?: TextSample[];
  motion?: MotionSample[];
  camera?: CameraSample | null;
  ink?: Ink3DSample['words'];
  coverage?: CoverageSample;
  cuts?: Array<{ t: number; reason: string }>;
}

/** Write under a temporary name, then rename: a killed render never leaves half a file. */
async function writeWhole(file: string, bytes: Uint8Array): Promise<void> {
  await writeFile(`${file}.part`, bytes);
  await rename(`${file}.part`, file);
}

async function renderOne(session: Session, options: RenderOptions, index: number): Promise<FrameDone> {
  const handles = options.handles ?? 0;
  const frame = compositionFrameFor(index, handles, session.config.durationInFrames);
  const duration = session.config.durationInFrames;
  const out: FrameDone = { index, frame, record: null as unknown as FrameRecord };
    await seek(session, frame);
    // Text is sampled on real composition frames only, never on a clamped handle.
    const real = index - handles === frame;
    if (options.textManifest && real && isTextSampleFrame(frame, duration)) {
      out.text = await readTextSamples(session);
    }
    // Authored motion is sampled on the same frames as the text, so the two manifests describe
    // the same moments.
    if (real && isMotionSampleFrame(frame, duration)) {
      out.motion = await readMotionSamples(session);
      out.camera = await readCameraSample(session);
      const ink = (await session.page.evaluate(() => window.__kinema!.readInk3D?.() ?? null)) as Ink3DSample | null;
      if (ink !== null && ink.words.length > 0) out.ink = ink.words;
      const cov = (await session.page.evaluate(() => window.__kinema!.readCoverage?.() ?? null)) as CoverageSample | null;
      // Keep every field the canvas reported (sims, finish and figures feed checks too; dropping them
      // left SIM-* and the figure checks with no data in real bakes).
      const has = cov !== null && (cov.objects.length > 0 || (cov.vfx?.length ?? 0) > 0 || (cov.sims?.length ?? 0) > 0 || cov.finish !== undefined || (cov.figures?.length ?? 0) > 0);
      if (has) out.coverage = cov!;
    }
    const cuts = (await session.page.evaluate(() => window.__kinema!.readDeclaredCuts?.() ?? [])) as Array<{ t: number; reason: string }>;
    if (cuts.length > 0) out.cuts = cuts;
    const bytes = await capture(session);
    const file = frameFileName(index);
    await writeWhole(path.join(options.outDir, file), bytes);
    if (options.aovs !== undefined && options.aovs.length > 0) {
      const passes = (await session.page.evaluate(() => window.__kinema!.readAovs?.() ?? {})) as Record<string, string>;
      for (const [name, url] of Object.entries(passes)) {
        const dir = path.join(options.outDir, `aov-${name}`);
        await mkdir(dir, { recursive: true });
        await writeFile(path.join(dir, file), Buffer.from(url.slice(url.indexOf(',') + 1), 'base64'));
      }
    }
    if (options.exr !== undefined && options.exr.length > 0) {
      const f = (await session.page.evaluate(() => window.__kinema!.readExr?.() ?? null)) as FloatFrame | null;
      if (f === null) {
        throw new KinemaComposeError('NO_FLOAT_FRAME', `frame ${frame} has no 3D canvas to take float pixels from`, {
          hint: '--exr reads CineCanvas and FilmCanvas shots; flat graphics are 8-bit, so render those without --exr',
        });
      }
      const exr = await encodeExr({
        width: f.width, height: f.height, fps: session.config.fps, chromaticities: AP1_CHROMATICITIES!,
        layers: f.layers.map((l) => ({ channels: l.channels, type: l.type, data: Buffer.from(l.data, 'base64') })),
        strings: { ...f.strings, colorSpace: 'acescg', software: `${TOOL_NAME} ${VERSION}` },
      });
      await mkdir(path.join(options.outDir, 'exr'), { recursive: true });
      await writeWhole(path.join(options.outDir, 'exr', file.replace(/\.png$/, '.exr')), exr);
      if (f.deep) { await mkdir(path.join(options.outDir, 'deep'), { recursive: true }); const b = Buffer.from(f.deep.samples, 'base64'); await writeWhole(path.join(options.outDir, 'deep', file.replace(/\.png$/, '.exr')), await encodeDeepExr({ width: f.width, height: f.height, counts: Buffer.from(f.deep.counts, 'base64'), samples: new Float32Array(b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength)), chromaticities: AP1_CHROMATICITIES, strings: { colorSpace: 'acescg', software: `${TOOL_NAME} ${VERSION}` } })); }
    }
    out.record = { frame: index, file, sha256: sha256Hex(bytes), bytes: bytes.byteLength };
    return out;
}

/** Turn on the passes a render asked for, in a freshly opened page. */
async function configurePasses(session: Session, options: RenderOptions): Promise<void> {
  if (options.aovs?.length) await session.page.evaluate((aovs: string[]) => window.__kinema!.configure({ aovs }), options.aovs);
  if (options.exr?.length) await session.page.evaluate((exr: string[]) => window.__kinema!.configure({ exr }), options.exr);
  if (options.tune) await session.page.evaluate((tune) => window.__kinema!.configure({ tune }), options.tune);
  if (options.take) await session.page.evaluate((take: string) => window.__kinema!.configure({ take }), options.take);
  if (options.traced) { session.assets!.keep = path.resolve(options.traced); await session.page.evaluate(() => window.__kinema!.configure({ film: 'traced' })); }
}

/** A dead browser or page, as opposed to an error in the composition: worth a fresh start. */
/** Also a page that no longer answers at all: its frame is drawn again by a new one. */
function browserDied(error: unknown): boolean {
  return /callFunctionOn timed out|target closed|session closed|connection closed|detached|crash|protocol error|disconnected|socket hang up/i.test(String((error as Error)?.message ?? error));
}

/**
 * Draw every frame that is not already done. Workers each have their own browser and take the next
 * frame when free; a browser that dies is replaced and its frame drawn again, up to three times.
 * Each finished frame is noted in `.progress/`, keyed by everything that decides its pixels.
 */
async function renderAll(first: Session, options: RenderOptions): Promise<{ done: FrameDone[]; reused: number; restarts: number; problems: string[] }> {
  const dir = path.join(options.outDir, '.progress');
  const key = sha256Hex(Buffer.from(JSON.stringify([VERSION, first.digests, first.config, options.take ?? '', options.tune ?? null, options.handles ?? 0, options.transparent ?? false, options.aovs ?? [], options.exr ?? [], options.textManifest ?? false, first.gl.renderer])));
  const note = (i: number) => path.join(dir, `${frameFileName(i)}.json`);
  const done = new Map<number, FrameDone>();
  if (options.resume) {
    for (const index of options.frames) {
      try {
        const saved = JSON.parse(await readFile(note(index), 'utf8')) as { key: string; done: FrameDone };
        if (saved.key !== key) continue;
        if (sha256Hex(await readFile(path.join(options.outDir, saved.done.record.file))) !== saved.done.record.sha256) continue;
        if (options.exr?.length && !existsSync(path.join(options.outDir, 'exr', saved.done.record.file.replace(/\.png$/, '.exr')))) continue;
        done.set(index, saved.done);
      } catch {
        // not drawn yet, or not readable: draw it
      }
    }
  } else {
    await rm(dir, { recursive: true, force: true });
  }
  await mkdir(dir, { recursive: true });
  const reused = done.size;
  const queue = options.frames.filter((f) => !done.has(f));
  let restarts = 0;
  const everyProblem: Session[] = [first];
  let failure: unknown;
  // Told to stop: the browsers go down with the signal, and must not be mistaken for ones that died.
  const stop = (signal: string) => { failure ??= new Error(`stopped by ${signal}`); };
  process.on('SIGTERM', stop);
  process.on('SIGINT', stop);
  const open = async () => {
    const s = await openSession(options.entry, options.compositionId, options.props, options.timeoutMs, options.transparent ?? false);
    await configurePasses(s, options);
    everyProblem.push(s);
    return s;
  };
  const worker = async (mine: Session | null): Promise<void> => {
    let session = mine;
    try {
      for (let index = queue.shift(); index !== undefined && failure === undefined; index = queue.shift()) {
        for (let attempt = 1; ; attempt++) {
          try {
            session ??= await open();
            const one = await renderOne(session, options, index);
            await writeWhole(note(index), Buffer.from(JSON.stringify({ key, done: one })));
            done.set(index, one);
            break;
          } catch (error) {
            if (failure !== undefined || attempt >= 3 || !browserDied(error)) throw error;
            restarts++;
            if (session !== null && session !== first) await closeSession(session).catch(() => undefined);
            session = null;
          }
        }
      }
    } catch (error) {
      failure ??= error;
    } finally {
      if (session !== null && session !== first) await closeSession(session).catch(() => undefined);
    }
  };
  const extra = Math.max(0, Math.min(options.workers ?? 1, queue.length) - 1);
  await Promise.all([worker(first), ...Array.from({ length: extra }, () => worker(null))]);
  process.off('SIGTERM', stop);
  process.off('SIGINT', stop);
  if (failure !== undefined) throw failure;
  return { done: options.frames.map((f) => done.get(f)!), reused, restarts, problems: [...new Set(everyProblem.flatMap((s) => s.problems ?? []))].slice(0, 20) };
}

/** Writes the scenes of film frames for `kin film trace`: one list for each frame, and the parts they share. */
export async function packFrames(options: Pick<RenderOptions, 'entry' | 'compositionId' | 'frames' | 'props' | 'timeoutMs' | 'outDir' | 'exr'>): Promise<{ frames: number; said: string[] }> {
  const session = await openSession(options.entry, options.compositionId, options.props, options.timeoutMs, false);
  try { session.assets!.keep = path.resolve(options.outDir); await mkdir(options.outDir, { recursive: true }); await session.page.evaluate((exr: string[]) => window.__kinema!.configure({ film: 'pack', exr }), options.exr ?? []); for (const f of options.frames) await seek(session, f); return { frames: options.frames.length, said: session.film ?? [] }; } finally { await closeSession(session); }
}

/** A composition open in the browser, for work that is not pictures: `seek` puts it at a frame. */
export async function withPage<T>(entry: string, compositionId: string, props: Record<string, unknown>, work: (page: Page, seek: (frame: number) => Promise<void>) => Promise<T>): Promise<T> {
  const session = await openSession(entry, compositionId, props, undefined, false);
  try {
    return await work(session.page, (frame) => seek(session, frame));
  } finally {
    await closeSession(session);
  }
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
    if (options.aovs !== undefined && options.aovs.length > 0) {
      const bad = options.aovs.filter((a) => !['depth', 'normal', 'id', 'albedo'].includes(a));
      if (bad.length > 0) throw new KinemaComposeError('BAD_ARGS', `unknown render pass ${bad.join(', ')}`, { hint: 'use --aovs depth,normal,id,albedo' });
    }
    if (options.exr !== undefined && options.exr.length > 0) {
      const bad = options.exr.filter((a) => !(EXR_PASS_NAMES as readonly string[]).includes(a));
      if (bad.length > 0) throw new KinemaComposeError('BAD_ARGS', `unknown EXR pass ${bad.join(', ')}`, { hint: `use ${EXR_PASS_NAMES.join(', ')} or all` });
    }
    await configurePasses(session, options);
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
    const { done, reused, restarts, problems } = await renderAll(session, options);
    const duration = session.config.durationInFrames;
    const frames: FrameRecord[] = done.map((d) => d.record);
    const text = done.flatMap((d) => (d.text ? [{ frame: d.frame, samples: d.text }] : []));
    const motion = done.flatMap((d) => (d.motion ? [{ frame: d.frame, samples: d.motion }] : []));
    const cameras = done.flatMap((d) => (d.motion ? [{ frame: d.frame, camera: d.camera ?? null }] : []));
    const inks = done.flatMap((d) => (d.ink ? [{ frame: d.frame, words: d.ink }] : []));
    const coverage = done.flatMap((d) => (d.coverage ? [{ frame: d.frame, ...d.coverage }] : []));
    options.onProgress?.({ reused, restarts, problems });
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
    const motionManifest: MotionManifest = {
      schema: MOTION_MANIFEST_SCHEMA,
      tool: { name: TOOL_NAME, version: VERSION },
      composition: session.config.id,
      width: session.config.width,
      height: session.config.height,
      stride: MOTION_SAMPLE_STRIDE,
      sampled_frames: motion.map((m) => m.frame),
      tracks: mergeMotionSamples(motion),
    };
    const cameraTrack = mergeCameraSamples(cameras);
    if (cameraTrack !== undefined) motionManifest.camera = cameraTrack;
    if (inks.length > 0) motionManifest.ink3d = inks;
    if (coverage.length > 0) motionManifest.coverage = coverage;
    // Read with each frame, so cuts survive a resume, a replaced browser and parallel workers.
    const cuts = [...new Map(done.flatMap((d) => d.cuts ?? []).map((c) => [`${c.t} ${c.reason}`, c])).values()].sort((a, b) => a.t - b.t);
    if (cuts.length > 0) {
      const fps = session.config.fps;
      motionManifest.declared_cuts = cuts.map((c) => ({ frame: Math.round(c.t * fps), reason: c.reason }));
    }
    await writeFile(path.join(options.outDir, MOTION_MANIFEST_FILE), motionManifestJSON(motionManifest));
    const manifest: Manifest = {
      schema: MANIFEST_SCHEMA,
      tool: { name: TOOL_NAME, version: VERSION },
      chrome: { version: session.chromeVersion },
      gl: session.gl,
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
    // Errors in the page (a throw in setup leaves a blank frame) are reported, not swallowed.
    const pageErrors = session.problems?.length ? { page_errors: session.problems.slice(0, 20) } : {};
    return { file: path.resolve(options.outFile), bytes: bytes.byteLength, sha256: sha256Hex(bytes), ...(session.film ? { film: session.film } : {}), ...pageErrors };
  } finally {
    await closeSession(session);
  }
}
