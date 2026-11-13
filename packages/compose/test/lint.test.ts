import { describe, expect, test } from 'bun:test';
import * as path from 'node:path';
import { blankCommentsAndStrings, lintFiles, lintSource } from '../src/lint/purity.ts';
import { main } from '../src/cli/main.ts';

const IMPURE = path.resolve(import.meta.dir, 'fixtures', 'impure.tsx');
const PURE = path.resolve(import.meta.dir, 'fixtures', 'pure.tsx');

describe('purity lint', () => {
  test('flags every impure API in the impure fixture, with file and line', async () => {
    const findings = await lintFiles([IMPURE]);
    const apis = findings.map((f) => f.api);
    expect(apis).toContain('Date.now');
    expect(apis).toContain('new Date');
    expect(apis).toContain('Math.random');
    expect(apis).toContain('performance.now');
    expect(apis).toContain('requestAnimationFrame');
    expect(apis).toContain('setTimeout/setInterval');
    expect(apis).toContain('fetch');
    for (const finding of findings) {
      expect(finding.code).toBe('IMPURE_API');
      expect(finding.file).toBe(IMPURE);
      expect(finding.line).toBeGreaterThan(0);
      expect(finding.hint.length).toBeGreaterThan(0);
    }
    const date = findings.find((f) => f.api === 'Date.now')!;
    expect(date.line).toBe(6);
  });

  test('stays silent on comments and string literals', async () => {
    expect(await lintFiles([PURE])).toEqual([]);
  });

  test('a fetch method on an object is not a network call', () => {
    expect(lintSource('x.ts', 'const v = cache.fetch(key);\n')).toEqual([]);
  });

  test('blanking keeps line count so reported lines stay true', () => {
    const src = 'a // Date.now()\n/* x\n y */ b\n"Math.random"\n';
    const cleaned = blankCommentsAndStrings(src);
    expect(cleaned.split('\n').length).toBe(src.split('\n').length);
    expect(cleaned).not.toContain('Date');
    expect(cleaned).not.toContain('Math');
  });

  test('CLI: nonzero exit on findings, zero on a clean file', async () => {
    const dirty = await main(['lint', IMPURE]);
    const clean = await main(['lint', PURE]);
    expect(dirty).toBe(1);
    expect(clean).toBe(0);
  });

  test('CLI: a missing file is BAD_ARGS (exit 2)', async () => {
    expect(await main(['lint', path.join(import.meta.dir, 'nope.tsx')])).toBe(2);
  });
});
