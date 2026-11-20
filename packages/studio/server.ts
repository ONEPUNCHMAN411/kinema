// The studio's server: a loopback client of the engine.
//
// Every read and write goes through `kin`; this file holds no second implementation of the
// engine, no document model, and no opinion about what a comp is beyond what `doc.json` says.
// It reads the document to list comps and to draw the timeline, shells out for anything that
// measures, renders, applies or answers, and serves the hand-written UI beside it.

import { appendFileSync, existsSync, mkdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

type Args = {
  project: string;
  port: number;
  kin: string;
  window: boolean;
  portFile: string;
  logFile: string;
};

function parseArgs(argv: string[]): Args {
  const get = (flag: string): string | undefined => {
    const i = argv.indexOf(flag);
    return i >= 0 ? argv[i + 1] : undefined;
  };
  const project = resolve(get("--project") ?? ".");
  const port = Number(get("--port") ?? "7331");
  const kin = get("--kin") ?? findKin();
  const portFile = get("--port-file") ?? "";
  const logFile = get("--log") ?? "";
  return { project, port, kin, window: argv.includes("--window"), portFile, logFile };
}

/// The engine binary: `--kin`, then $KIN_BIN, then the repo's release build walking up from
/// here, then whatever is on PATH.
function findKin(): string {
  if (process.env.KIN_BIN) return process.env.KIN_BIN;
  let dir = resolve(import.meta.dir);
  for (let i = 0; i < 6; i++) {
    for (const name of ["target/release/kin.exe", "target/release/kin", "target/debug/kin.exe", "target/debug/kin"]) {
      const candidate = join(dir, name);
      if (existsSync(candidate)) return candidate;
    }
    dir = dirname(dir);
  }
  return "kin";
}

const args = parseArgs(Bun.argv.slice(2));

/// Every request, once: method, path, status, how long it took and who asked. A window that shows
/// nothing and a window that works look identical from the outside unless the server says who
/// loaded what, so this line is the proof — it is kept, not printed only while debugging.
async function note(request: Request, status: number, ms: number): Promise<void> {
  const url = new URL(request.url);
  const line = `${new Date().toISOString()} ${request.method} ${url.pathname}${url.search} ${status} ${ms.toFixed(0)}ms ua="${request.headers.get("user-agent") ?? ""}"`;
  console.log(line);
  if (args.logFile) {
    try {
      appendFileSync(args.logFile, `${line}
`);
    } catch {
      /* a log that cannot be written must not fail the request it describes */
    }
  }
}

async function kin(argv: string[]): Promise<any> {
  const full = [args.kin, ...argv, "--project", args.project];
  const proc = Bun.spawn(full, { stdout: "pipe", stderr: "pipe" });
  const [out, err, code] = await Promise.all([
    new Response(proc.stdout).text(),
    new Response(proc.stderr).text(),
    proc.exited,
  ]);
  const text = out.trim() || err.trim();
  let parsed: any = null;
  try {
    parsed = JSON.parse(text);
  } catch {
    parsed = null;
  }
  if (code !== 0) {
    const message =
      parsed?.error?.message ?? (err.trim() || out.trim() || `kin ${argv[0]} exited ${code}`).slice(0, 800);
    const error = new Error(message) as Error & { code?: string; payload?: any };
    error.code = parsed?.error?.code;
    error.payload = parsed;
    throw error;
  }
  return parsed ?? { ok: true, text };
}

/// A document hash, so a cached frame can never be shown against a document it does not belong to.
async function docHash(): Promise<string> {
  const probe = await kin(["probe", "--comp", "main"]);
  return String(probe.doc_hash ?? "");
}

function docPath(): string {
  return join(args.project, "doc.json");
}

async function readDoc(): Promise<any> {
  const file = Bun.file(docPath());
  if (!(await file.exists())) throw new Error(`no doc.json in ${args.project}`);
  return await file.json();
}

/// Frames are cached by everything that can change them: the document, the comp, the frame,
/// and the ops (a proposal) when there are any.
function frameCachePath(hash: string, comp: string, frame: number, opsKey: string): string {
  const dir = join(args.project, ".kinema", "cache", "studio");
  mkdirSync(dir, { recursive: true });
  const key = `${hash}-${comp}-${frame}-${opsKey || "none"}`.replace(/[^A-Za-z0-9._-]/g, "_");
  return join(dir, `${key}.png`);
}

async function opsFileFor(requestId: string, tmpdir: string): Promise<string> {
  const shown = await kin(["requests", "show", requestId]);
  const ops = shown?.body?.proposal?.ops;
  if (!Array.isArray(ops) || ops.length === 0) {
    throw new Error(`request ${requestId} has no proposed ops to preview`);
  }
  const path = join(tmpdir, `${requestId}.json`);
  await Bun.write(path, JSON.stringify(ops));
  return path;
}

/// The one place a render happens. Returns PNG bytes.
async function frameBytes(comp: string, frame: number, opsKey: string): Promise<Uint8Array> {
  const hash = await docHash();
  const out = frameCachePath(hash, comp, frame, opsKey);
  const file = Bun.file(out);
  if (await file.exists()) return new Uint8Array(await file.arrayBuffer());
  const render = ["render", "--comp", comp, "--frame", String(frame), "-o", out, "--scale", "0.6"];
  if (opsKey) {
    const tmpdir = join(args.project, ".kinema", "cache", "studio");
    mkdirSync(tmpdir, { recursive: true });
    const ops = await opsFileFor(opsKey, tmpdir);
    render.push("--ops", ops);
  }
  await kin(render);
  return new Uint8Array(await Bun.file(out).arrayBuffer());
}

const checkCache = new Map<string, { at: number; body: any }>();
async function check(comp: string): Promise<any> {
  const hash = await docHash();
  const key = `${hash}:${comp}`;
  const hit = checkCache.get(key);
  if (hit && Date.now() - hit.at < 4000) return hit.body;
  const body = await kin(["check", ...(comp === "all" ? [] : ["--comp", comp])]);
  checkCache.set(key, { at: Date.now(), body });
  return body;
}

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" },
  });
}

function fail(e: unknown, status = 400): Response {
  const err = e as Error & { code?: string };
  return json({ ok: false, error: { code: err.code ?? "studio", message: err.message } }, status);
}

function sameOrigin(request: Request, port: number): boolean {
  const origin = request.headers.get("origin");
  if (!origin) return true; // a local tool calling itself, or a non-browser client
  return origin === `http://127.0.0.1:${port}` || origin === `http://localhost:${port}`;
}

async function body(request: Request): Promise<any> {
  try {
    return await request.json();
  } catch {
    return {};
  }
}

/// The route table. Every response it returns is logged once by the wrapper around it.
async function serve(request: Request): Promise<Response> {
  const url = new URL(request.url);
  const path = url.pathname;
  try {
    if (path === "/") return new Response(Bun.file(join(publicDir, "index.html")));
    if (path === "/app.js") return new Response(Bun.file(join(publicDir, "app.js")));
    if (path === "/style.css") return new Response(Bun.file(join(publicDir, "style.css")));
    // The window asks for this whether or not the page does; answering it with the pin icon
    // keeps the request log free of an error that means nothing.
    if (path === "/favicon.ico") {
      return new Response(Bun.file(join(import.meta.dir, "src-tauri", "icons", "icon.ico")));
    }

    if (path === "/api/state") {
      const [probe, checks, requests, log] = await Promise.all([
        kin(["probe", "--comp", url.searchParams.get("comp") ?? "main"]),
        check("all"),
        kin(["requests", "list"]).catch(() => ({ requests: [] })),
        kin(["log", "--limit", "12"]).catch(() => ({ log: [] })),
      ]);
      return json({ ok: true, doc, probe, check: checks, requests, log });
    }
    if (path === "/api/check") {
      return json(await check(url.searchParams.get("comp") ?? "all"));
    }
    if (path === "/api/frame") {
      const comp = url.searchParams.get("comp") ?? "main";
      const frame = Number(url.searchParams.get("f") ?? "0");
      const ops = url.searchParams.get("ops") ?? "";
      const png = await frameBytes(comp, frame, ops);
      return new Response(png, {
        headers: { "content-type": "image/png", "cache-control": "no-store" },
      });
    }
    if (path === "/api/schema") return json(await kin(["schema"]));

    if (request.method !== "POST") {
      if (path === "/api/log") return json(await kin(["log", "--limit", url.searchParams.get("limit") ?? "40"]));
      if (path === "/api/requests") return json(await kin(["requests", "list"]));
      return json({ ok: false, error: { message: `no route ${path}` } }, 404);
    }

    if (!sameOrigin(request, port)) {
      return json({ ok: false, error: { code: "foreign-origin", message: "POST from another origin is refused" } }, 403);
    }

    if (path === "/api/apply") {
      const b = await body(request);
      if (!Array.isArray(b.ops) || b.ops.length === 0) throw new Error("apply needs ops");
      const tmp = join(args.project, ".kinema", "cache", "studio", `apply-${Date.now()}.json`);
      mkdirSync(dirname(tmp), { recursive: true });
      await Bun.write(tmp, JSON.stringify(b.ops));
      const out = await kin([
        "apply",
        "--ops",
        tmp,
        ...(typeof b.expect_version === "number" ? ["--expect-version", String(b.expect_version)] : []),
      ]);
      checkCache.clear();
      return json(out);
    }
    if (path === "/api/undo") {
      const out = await kin(["undo"]);
      checkCache.clear();
      return json(out);
    }
    if (path === "/api/requests") {
      const b = await body(request);
      const argv = ["requests", "new", "--note", String(b.note ?? "")];
      if (b.comp) argv.push("--comp", String(b.comp));
      if (typeof b.frame === "number") argv.push("--frame", String(b.frame));
      if (typeof b.from === "number" && typeof b.to === "number") {
        argv.push("--from", String(b.from), "--to", String(b.to));
      }
      for (const layer of b.layers ?? []) argv.push("--layer", String(layer));
      if (b.box) argv.push("--box", `${b.box.x},${b.box.y},${b.box.w},${b.box.h}`);
      if (b.crop) argv.push("--crop", String(b.crop));
      for (const code of b.checks ?? []) argv.push("--check", String(code));
      return json(await kin(argv));
    }
    if (path === "/api/requests/propose") {
      const b = await body(request);
      if (!b.id) throw new Error("propose needs an id");
      const tmp = join(args.project, ".kinema", "cache", "studio", `${b.id}-ops.json`);
      mkdirSync(dirname(tmp), { recursive: true });
      await Bun.write(tmp, JSON.stringify(b.ops ?? []));
      const out = await kin(["requests", "propose", String(b.id), "--ops", tmp, ...(b.note ? ["--note", String(b.note)] : [])]);
      return json(out);
    }
    if (path === "/api/requests/resolve") {
      const b = await body(request);
      if (!b.id) throw new Error("resolve needs an id");
      const argv = ["requests", "resolve", String(b.id), b.accept ? "--accept" : "--reject"];
      if (b.reason) argv.push("--reason", String(b.reason));
      const out = await kin(argv);
      checkCache.clear();
      return json(out);
    }
    return json({ ok: false, error: { message: `no route ${path}` } }, 404);
  } catch (e) {
    return fail(e);
  }
}

/// The document as read at boot, shared with the route table. It is the only state the server
/// keeps besides the check cache, and nothing writes it.
let doc: any = null;

const publicDir = join(import.meta.dir, "public");
const srcDir = join(import.meta.dir, "src");

/// Build the client from `src/app.ts` into `public/app.js` on every boot, so the served code
/// is the written code and there is no build step to forget.
async function buildClient(): Promise<void> {
  const built = await Bun.build({ entrypoints: [join(srcDir, "app.ts")], target: "browser" });
  if (!built.success) {
    for (const log of built.logs) console.error(String(log));
    throw new Error("the studio client did not build");
  }
  await Bun.write(join(publicDir, "app.js"), await built.outputs[0].text());
}

function openWindow(url: string): void {
  const browsers = [
    "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
    "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
    "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
    "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
  ];
  const found = browsers.find((b) => existsSync(b));
  if (found) {
    Bun.spawn([found, `--app=${url}`, "--window-size=1500,940"], {
      stdout: "ignore",
      stderr: "ignore",
      stdin: "ignore",
    });
    return;
  }
  const opener =
    process.platform === "win32"
      ? ["cmd", "/c", "start", "", url]
      : process.platform === "darwin"
        ? ["open", url]
        : ["xdg-open", url];
  Bun.spawn(opener, { stdout: "ignore", stderr: "ignore", stdin: "ignore" });
}

async function main(): Promise<void> {
  await buildClient();
  doc = await readDoc().catch((e) => {
    console.error(String(e));
    process.exit(1);
  });
  const comps: string[] = Object.keys(doc.comps ?? {});

  let port = args.port;
  let server: ReturnType<typeof Bun.serve> | null = null;
  for (let attempt = 0; attempt < 20 && !server; attempt++) {
    try {
      server = Bun.serve({
        hostname: "127.0.0.1",
        port,
        fetch: async (request) => {
          const started = performance.now();
          const res = await serve(request);
          await note(request, res.status, performance.now() - started);
          return res;
        },
      });
    } catch (e) {
      port += 1;
      if (attempt === 19) {
        console.error(`could not bind 127.0.0.1: ${String(e)}`);
        process.exit(1);
      }
    }
  }

  const url = `http://127.0.0.1:${port}/`;
  // A shell that has to load this page needs the port that was actually bound, not the one it
  // asked for, because a busy port moves to the next one.
  if (args.portFile) {
    await Bun.write(args.portFile, String(port));
  }
  console.log(`kin studio  ${url}`);
  console.log(`  project  ${args.project}`);
  console.log(`  engine   ${args.kin}`);
  console.log(`  comps    ${comps.join(", ")}`);
  if (args.window) openWindow(url);
}

main().catch((e) => {
  console.error(String(e));
  process.exit(1);
});
