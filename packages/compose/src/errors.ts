/**
 * Typed errors for the whole compose package.
 *
 * Every error serialises to exactly `{ code, message, hint }` so agents can branch on
 * `code` and act on `hint`. Codes are part of the public contract: never rename one
 * without a major version bump.
 */

export type KinemaComposeErrorCode =
  /** No Chrome/Edge binary found; we never download a browser. */
  | 'NO_CHROME'
  /** The page did not reach a rendered frame before the deadline. */
  | 'RENDER_TIMEOUT'
  /** Requested frame outside `[0, durationInFrames)`. */
  | 'FRAME_OUT_OF_RANGE'
  /** Composition code touched a wall-clock or other impure API. */
  | 'IMPURE_API'
  /** No composition with that id was registered by the entry module. */
  | 'COMPOSITION_NOT_FOUND'
  /** The entry module could not be bundled. */
  | 'ENTRY_BUNDLE_FAILED'
  /** Chrome launched but the page failed to boot the runtime. */
  | 'RUNTIME_BOOT_FAILED'
  /** Chrome could not be launched at all. */
  | 'LAUNCH_FAILED'
  /** A frame failed to render or capture. */
  | 'RENDER_FAILED'
  /** Bad CLI arguments or bad library arguments. */
  | 'BAD_ARGS'
  | 'NO_FLOAT_FRAME'
  /** A `<Video>` was used without a frame extractor installed. */
  | 'VIDEO_EXTRACTOR_MISSING'
  /** An audio/image source could not be read. */
  | 'ASSET_NOT_FOUND'
  /** A three.js scene spec fails the same rules the LIGHT-* gate applies. */
  | 'SCENE_SPEC_INVALID'
  /** An extension definition or use breaks the extension contract (Workstream R). */
  | 'EXTENSION_INVALID';

export interface KinemaErrorJSON {
  code: KinemaComposeErrorCode;
  message: string;
  hint: string;
}

export interface KinemaComposeErrorInit {
  hint?: string;
  details?: Record<string, unknown>;
  cause?: unknown;
}

export class KinemaComposeError extends Error {
  readonly code: KinemaComposeErrorCode;
  readonly hint: string;
  readonly details: Record<string, unknown>;

  constructor(code: KinemaComposeErrorCode, message: string, init: KinemaComposeErrorInit = {}) {
    super(message);
    this.name = 'KinemaComposeError';
    this.code = code;
    this.hint = init.hint ?? defaultHint(code);
    this.details = init.details ?? {};
    if (init.cause !== undefined) {
      (this as { cause?: unknown }).cause = init.cause;
    }
  }

  toJSON(): KinemaErrorJSON & { details?: Record<string, unknown> } {
    const base: KinemaErrorJSON & { details?: Record<string, unknown> } = {
      code: this.code,
      message: this.message,
      hint: this.hint,
    };
    if (Object.keys(this.details).length > 0) {
      base.details = this.details;
    }
    return base;
  }
}

function defaultHint(code: KinemaComposeErrorCode): string {
  switch (code) {
    case 'NO_CHROME':
      return 'set KINEMA_CHROME to a chrome.exe/msedge.exe path, or install Chrome or Edge; Kinema never downloads a browser';
    case 'RENDER_TIMEOUT':
      return 'a delayRender handle was never continued: check the label, and that every async asset resolves or times out';
    case 'FRAME_OUT_OF_RANGE':
      return 'render a frame inside [0, durationInFrames); read the composition via `kc list <entry>`';
    case 'IMPURE_API':
      return 'use useFrame()/useTimeline() for time, random(seed) for randomness; composition code must be a pure function of the frame';
    case 'COMPOSITION_NOT_FOUND':
      return 'run `kc list <entry>` to see the registered composition ids';
    case 'ENTRY_BUNDLE_FAILED':
      return 'run `bun build <entry>` to see the bundler error; the entry must export a default root component';
    case 'RUNTIME_BOOT_FAILED':
      return 'ensure react and react-dom are installed in the package that owns the entry, and that the entry imports @kinema/compose';
    case 'LAUNCH_FAILED':
      return 'check that the Chrome binary path is executable, then retry; set KINEMA_CHROME to override the probe';
    case 'RENDER_FAILED':
      return 're-run with --verbose to see the page console; a failing frame usually means a thrown error inside a component';
    case 'NO_FLOAT_FRAME':
      return 'float passes come from CineCanvas shots; render flat graphics without --exr';
    case 'BAD_ARGS':
      return 'run `kc --help` for the accepted arguments';
    case 'VIDEO_EXTRACTOR_MISSING':
      return 'install a video frame extractor with setVideoFrameExtractor() (for example a Kinema CLI hook that exports frames) or replace <Video> with <Img>';
    case 'ASSET_NOT_FOUND':
      return 'pass an absolute path or a path relative to the entry file, and check the file exists';
    case 'SCENE_SPEC_INVALID':
      return 'fix the scene spec under assets/scenes/; `kin check` reports the same rules as LIGHT-SUN, LIGHT-KEY, LIGHT-ENV and LIGHT-EXPOSURE';
    case 'EXTENSION_INVALID':
      return 'check the extension against its kinema-ext.json and run `kin ext test <dir>`';
  }
}

export function isKinemaComposeError(value: unknown): value is KinemaComposeError {
  return value instanceof KinemaComposeError;
}

/** Coerce anything thrown into the typed JSON error shape. */
export function toErrorJSON(value: unknown): KinemaErrorJSON {
  if (isKinemaComposeError(value)) {
    return value.toJSON();
  }
  const message = value instanceof Error ? value.message : String(value);
  return { code: 'RENDER_FAILED', message, hint: defaultHint('RENDER_FAILED') };
}
