/**
 * `kc lint`: flags wall-clock, unseeded randomness, timers and network calls in composition
 * code. Comments and string literals are blanked before matching, so a note that says
 * "do not call Date.now" does not trip the rule. Line numbers are preserved.
 *
 * Known limit: text inside `${...}` template placeholders is treated as string text and is
 * not scanned. Keep impure calls out of templates.
 */

import { readFile } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { KinemaComposeError } from '../errors.ts';

export interface LintFinding {
  code: 'IMPURE_API';
  file: string;
  line: number;
  column: number;
  api: string;
  message: string;
  hint: string;
}

interface Rule {
  api: string;
  pattern: RegExp;
  hint: string;
}

const RULES: Rule[] = [
  { api: 'Date.now', pattern: /\bDate\.now\b/g, hint: 'use useFrame() and useVideoConfig() for time; a frame is the only clock' },
  { api: 'new Date', pattern: /\bnew\s+Date\b/g, hint: 'derive dates from props or the frame; a Date reads the wall clock' },
  { api: 'performance.now', pattern: /\bperformance\.now\b/g, hint: 'use useFrame(); performance.now is the wall clock' },
  { api: 'Math.random', pattern: /\bMath\.random\b/g, hint: 'use random(seed) or createRandom(seed) for seeded, repeatable randomness' },
  { api: 'crypto randomness', pattern: /\b(?:randomUUID|getRandomValues)\b/g, hint: 'use random(seed) for repeatable values' },
  { api: 'requestAnimationFrame', pattern: /\brequestAnimationFrame\b/g, hint: 'draw from the frame: useFrame() gives the frame, nothing animates by itself' },
  { api: 'setTimeout/setInterval', pattern: /\b(?:setTimeout|setInterval|setImmediate)\s*\(/g, hint: 'express timing as a function of the frame, or use Sequence and interpolate()' },
  { api: 'fetch', pattern: /(?<![.\w$])fetch\s*\(/g, hint: 'load assets through <Img>/<Audio> with a local path; network reads make frames non-repeatable' },
];

/** Replace comments and string contents with spaces, keeping every newline. */
export function blankCommentsAndStrings(source: string): string {
  const out: string[] = [];
  let i = 0;
  const n = source.length;
  const blank = (ch: string) => (ch === '\n' ? '\n' : ' ');
  while (i < n) {
    const ch = source[i]!;
    const next = source[i + 1];
    if (ch === '/' && next === '/') {
      while (i < n && source[i] !== '\n') {
        out.push(' ');
        i++;
      }
      continue;
    }
    if (ch === '/' && next === '*') {
      out.push('  ');
      i += 2;
      while (i < n && !(source[i] === '*' && source[i + 1] === '/')) {
        out.push(blank(source[i]!));
        i++;
      }
      if (i < n) {
        out.push('  ');
        i += 2;
      }
      continue;
    }
    if (ch === '"' || ch === "'" || ch === '`') {
      const quote = ch;
      out.push(quote);
      i++;
      while (i < n && source[i] !== quote) {
        if (source[i] === '\\' && i + 1 < n) {
          out.push(' ', blank(source[i + 1]!));
          i += 2;
          continue;
        }
        out.push(blank(source[i]!));
        i++;
      }
      if (i < n) {
        out.push(quote);
        i++;
      }
      continue;
    }
    out.push(ch);
    i++;
  }
  return out.join('');
}

export function lintSource(file: string, source: string): LintFinding[] {
  const cleaned = blankCommentsAndStrings(source);
  const findings: LintFinding[] = [];
  for (const rule of RULES) {
    rule.pattern.lastIndex = 0;
    let match: RegExpExecArray | null;
    while ((match = rule.pattern.exec(cleaned)) !== null) {
      const before = cleaned.slice(0, match.index);
      const line = before.split('\n').length;
      const column = match.index - before.lastIndexOf('\n');
      findings.push({
        code: 'IMPURE_API',
        file,
        line,
        column,
        api: rule.api,
        message: `${rule.api} is not allowed in composition code`,
        hint: rule.hint,
      });
    }
  }
  return findings.sort((a, b) => a.line - b.line || a.column - b.column);
}

export async function lintFiles(files: string[]): Promise<LintFinding[]> {
  const all: LintFinding[] = [];
  for (const file of files) {
    if (!existsSync(file)) {
      throw new KinemaComposeError('BAD_ARGS', `lint input not found: ${file}`, {
        hint: 'pass paths to composition source files',
      });
    }
    const source = await readFile(file, 'utf8');
    all.push(...lintSource(file, source));
  }
  return all;
}
