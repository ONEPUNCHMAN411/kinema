/**
 * Professional Finishing, Editorial & Review Tools
 * (UPGRADE-PLAN Step 12: N3 focusPull + lens breathing, N4 SCREEN-DIRECTION, M6 COLOR-SCRIPT, S46 scopes).
 */

export interface FocusPullSpec {
  fromM: number;
  toM: number;
  startSec: number;
  durationSec: number;
  /** Subtle focal-length breathing factor (e.g. 0.015 = 1.5% scale shift across pull). Default 0.012. */
  breathing?: number;
}

/** Smooth eased focus pull with physical lens breathing (N3). */
export function focusPull(t: number, spec: FocusPullSpec): { focusM: number; fovScale: number } {
  const dur = Math.max(1e-4, spec.durationSec);
  const u = Math.max(0, Math.min(1, (t - spec.startSec) / dur));
  const ease = u * u * (3 - 2 * u);
  const focusM = spec.fromM + (spec.toM - spec.fromM) * ease;
  const breath = spec.breathing ?? 0.012;
  const closer = spec.toM < spec.fromM ? 1 : -1;
  const fovScale = 1 - closer * breath * ease;
  return { focusM, fovScale };
}

export interface ScreenDirectionShot {
  id: string;
  /** Horizontal screen travel direction: +1 (left-to-right), -1 (right-to-left), 0 (neutral/head-on). */
  direction: -1 | 0 | 1;
  /** True if a line cross or visible turn justifies reversing direction on this cut. */
  declaredCross?: boolean;
}

export interface ScreenDirectionFinding {
  code: 'SCREEN-DIRECTION';
  fromShot: string;
  toShot: string;
  message: string;
}

/** Check consecutive shots for undeclared 180-degree screen-direction reversals (N4). */
export function checkScreenDirection(shots: ScreenDirectionShot[]): ScreenDirectionFinding[] {
  const findings: ScreenDirectionFinding[] = [];
  for (let i = 1; i < shots.length; i++) {
    const prev = shots[i - 1]!;
    const curr = shots[i]!;
    if (prev.direction !== 0 && curr.direction !== 0 && prev.direction !== curr.direction && !curr.declaredCross) {
      findings.push({
        code: 'SCREEN-DIRECTION',
        fromShot: prev.id,
        toShot: curr.id,
        message: `Subject reversed screen direction (${prev.direction > 0 ? 'L->R' : 'R->L'} to ${curr.direction > 0 ? 'L->R' : 'R->L'}) without declaredCross`,
      });
    }
  }
  return findings;
}

export interface ColorScriptShot {
  id: string;
  sequence: string;
  /** Mean luminance 0..1. */
  meanLuma: number;
  /** Dominant hue in degrees 0..360. */
  hueDeg: number;
  declaredShift?: boolean;
}

export interface ColorScriptFinding {
  code: 'COLOR-SCRIPT';
  shot: string;
  message: string;
}

/** Flag neighbouring sequences with no tonal/hue contrast or an undeclared mid-sequence palette break (M6). */
export function checkColorScript(shots: ColorScriptShot[]): ColorScriptFinding[] {
  const findings: ColorScriptFinding[] = [];
  const hueDiff = (a: number, b: number): number => {
    const d = Math.abs((((a - b) % 360) + 540) % 360 - 180);
    return d;
  };
  for (let i = 1; i < shots.length; i++) {
    const prev = shots[i - 1]!;
    const curr = shots[i]!;
    const dl = Math.abs(curr.meanLuma - prev.meanLuma);
    const dh = hueDiff(curr.hueDeg, prev.hueDeg);
    if (prev.sequence === curr.sequence && !curr.declaredShift && (dh > 75 || dl > 0.35)) {
      findings.push({
        code: 'COLOR-SCRIPT',
        shot: curr.id,
        message: `Shot ${curr.id} breaks sequence ${curr.sequence} palette (dHue=${dh.toFixed(0)}, dLuma=${dl.toFixed(2)})`,
      });
    } else if (prev.sequence !== curr.sequence && dh < 12 && dl < 0.04) {
      findings.push({
        code: 'COLOR-SCRIPT',
        shot: curr.id,
        message: `Sequence ${curr.sequence} has no colour/brightness contrast against ${prev.sequence}`,
      });
    }
  }
  return findings;
}

export interface ScopeReport {
  histogram64: number[];
  underexposedShare: number;
  midtoneShare: number;
  highlightShare: number;
  clippedShare: number;
  meanLuma: number;
}

/** Compute luminance histogram and false-colour exposure zones from an RGBA8 frame (S46). */
export function computeScopes(rgba: Uint8Array | Uint8ClampedArray, width: number, height: number): ScopeReport {
  const hist = new Array<number>(64).fill(0);
  const total = Math.max(1, width * height);
  let under = 0, mid = 0, hi = 0, clip = 0, sum = 0;
  for (let i = 0; i < width * height; i++) {
    const o = i * 4;
    const y = (0.2126 * rgba[o]! + 0.7152 * rgba[o + 1]! + 0.0722 * rgba[o + 2]!) / 255;
    sum += y;
    const bin = Math.min(63, Math.max(0, Math.floor(y * 64)));
    hist[bin] = hist[bin]! + 1;
    if (y < 0.05) under++;
    else if (y > 0.98) clip++;
    else if (y > 0.75) hi++;
    else mid++;
  }
  return {
    histogram64: hist.map((c) => c / total),
    underexposedShare: under / total,
    midtoneShare: mid / total,
    highlightShare: hi / total,
    clippedShare: clip / total,
    meanLuma: sum / total,
  };
}
