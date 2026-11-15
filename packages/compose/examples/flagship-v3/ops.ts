/**
 * Small JSON helpers for capture.sh and story.sh (this machine has no jq).
 *
 *   bun ops.ts keep <ops.json> <out.json> <needle>   keep ops whose path contains needle
 *   bun ops.ts drop <ops.json> <out.json> <needle>   drop ops whose path contains needle
 *   bun ops.ts inverse <apply-output.json> <out.json> the inverses of a `kin apply` result, last first
 *   bun ops.ts scrub <in.json> <out.json>            drop wall-clock keys (ms, time, runtime)
 *
 * Nothing here decides what a film says; it only moves real kin output from one file to another.
 */

import { readFileSync, writeFileSync } from "node:fs";

const VOLATILE = new Set(["ms", "time", "runtime"]);

function read(path: string): any {
  return JSON.parse(readFileSync(path, "utf8"));
}

function write(path: string, value: unknown): void {
  writeFileSync(path, JSON.stringify(value, null, 2) + "\n");
}

/** The capture's temp directory, as kin prints it (forward slashes, then backslashes), replaced by a token. */
function workPrefixes(): string[] {
  const work = process.env.CAPTURE_WORK ?? "";
  if (work === "") return [];
  return [work, work.replace(/\//g, "\\")];
}

function scrubString(s: string): string {
  let out = s;
  for (const p of workPrefixes()) out = out.split(p).join("<work>");
  return out;
}

function scrub(value: any): any {
  if (typeof value === "string") return scrubString(value);
  if (Array.isArray(value)) return value.map(scrub);
  if (value !== null && typeof value === "object") {
    const out: Record<string, unknown> = {};
    for (const [key, v] of Object.entries(value)) {
      if (VOLATILE.has(key)) continue;
      out[key] = scrub(v);
    }
    return out;
  }
  return value;
}

const [cmd, a, b, c] = process.argv.slice(2);

switch (cmd) {
  case "keep":
  case "drop": {
    if (!a || !b || c === undefined) throw new Error(`usage: ops.ts ${cmd} <ops.json> <out.json> <needle>`);
    const ops: Array<{ path?: string }> = read(a);
    const kept = ops.filter((op) => {
      const hit = (op.path ?? "").includes(c);
      return cmd === "keep" ? hit : !hit;
    });
    write(b, kept);
    console.log(`${ops.length} -> ${kept.length} ops`);
    break;
  }
  case "inverse": {
    if (!a || !b) throw new Error("usage: ops.ts inverse <apply-output.json> <out.json>");
    const result = read(a);
    const applied: Array<{ inverse?: unknown }> = result.applied ?? [];
    const inverses = applied.map((x) => x.inverse).filter((x) => x !== undefined).reverse();
    write(b, inverses);
    console.log(`${inverses.length} inverse op(s)`);
    break;
  }
  case "scrub": {
    if (!a || !b) throw new Error("usage: ops.ts scrub <in.json> <out.json>");
    write(b, scrub(read(a)));
    break;
  }
  default:
    throw new Error("usage: ops.ts keep|drop|inverse|scrub ...");
}
