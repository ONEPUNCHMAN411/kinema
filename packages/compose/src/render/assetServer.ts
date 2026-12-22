/**
 * A read-only static server for the entry's own folder, so a composition can fetch binary assets
 * (glTF, .bin, .hdr, textures) with XHR or fetch. The renderer page is a file:// document, and
 * Chrome refuses those requests from a file origin; <img> and FontFace do not need this server.
 *
 * Scope: GET and HEAD only, bound to 127.0.0.1 on an ephemeral port, serving files under one
 * root directory (the folder of the entry file). Any path that resolves outside the root is
 * refused with 403. Responses carry Access-Control-Allow-Origin: * so the file:// page may read
 * them. The server lives for one render session and is closed with it.
 */

import { createServer, type Server } from 'node:http';
import { createWriteStream, createReadStream } from 'node:fs';
import { mkdir, readFile, rename, stat } from 'node:fs/promises';
import * as path from 'node:path';
import { VideoFrames } from './video.ts';

let frames: VideoFrames | null = null;
/** A frame of a video under `root`: `src`, `t` seconds, `small` for the light copy. Answers with a file, or with what is wrong. */
export async function videoFrame(root: string, query: URLSearchParams): Promise<{ file: string } | { status: number; message: string }> {
  const src = query.get('src') ?? ''; const t = Number(query.get('t') ?? 0); const rootAbs = path.resolve(root); const target = path.resolve(rootAbs, src);
  if (target !== rootAbs && !target.startsWith(rootAbs + path.sep)) return { status: 403, message: `${src} is outside the entry's folder; link it into the folder` };
  if (!Number.isFinite(t)) return { status: 400, message: 't is a number of seconds' };
  try { return { file: await (frames ??= new VideoFrames()).at(target, t, query.get('small') === '1') }; } catch (e) { return { status: 404, message: e instanceof Error ? e.message : String(e) }; }
}

export interface AssetServer {
  /** Base URL with a trailing slash, for example http://127.0.0.1:50123/ */
  readonly base: string;
  /** A folder pages may write to and read from under `__keep/`, for scenes on their way to `kin film trace`. */
  keep: string | null;
  close(): Promise<void>;
}

const TYPES: Record<string, string> = {
  '.gltf': 'model/gltf+json',
  '.glb': 'model/gltf-binary',
  '.bin': 'application/octet-stream',
  '.hdr': 'application/octet-stream',
  '.json': 'application/json',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.png': 'image/png',
  '.webp': 'image/webp',
  '.svg': 'image/svg+xml',
  '.ttf': 'font/ttf',
  '.otf': 'font/otf',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
};

/** Serve `root` read-only on 127.0.0.1. Resolves once the socket is listening. */
export async function serveDirectory(root: string): Promise<AssetServer> {
  const rootAbs = path.resolve(root);
  const shared: { keep: string | null } = { keep: null };
  const server: Server = createServer((request, response) => {
    const kept = /^\/__keep\/([\w.-]+)$/.exec((request.url ?? '').split('?')[0]!);
    if (kept) {
      const cors = { 'Access-Control-Allow-Origin': '*' }; if (shared.keep === null || kept[1]!.startsWith('.')) { response.writeHead(404, cors).end(); return; } const file = path.join(shared.keep, kept[1]!); const fail = (e: unknown) => { response.writeHead(500, cors).end(e instanceof Error ? e.message : String(e)); };
      if (request.method === 'POST') { const tmp = `${file}.${process.pid}.${Math.random().toString(36).slice(2)}.tmp`; mkdir(shared.keep, { recursive: true }).then(() => { const w = createWriteStream(tmp); request.pipe(w); w.on('error', fail); w.on('finish', () => { rename(tmp, file).then(() => response.writeHead(200, cors).end(), fail); }); }, fail); return; }
      stat(file).then((s) => { response.writeHead(200, { ...cors, 'Content-Length': s.size, 'Content-Type': 'application/octet-stream' }); if (request.method === 'HEAD') response.end(); else createReadStream(file).pipe(response); }, () => response.writeHead(404, cors).end()); return;
    }
    if (request.method !== 'GET' && request.method !== 'HEAD') {
      response.writeHead(405, { Allow: 'GET, HEAD' }).end();
      return;
    }
    let decoded: string;
    try {
      decoded = decodeURIComponent((request.url ?? '/').split('?')[0] ?? '/');
    } catch {
      response.writeHead(400).end();
      return;
    }
    if (decoded === '/__frame') {
      void videoFrame(rootAbs, new URL(request.url ?? '/', 'http://x').searchParams).then(async (r) => {
        if ('message' in r) { console.error(`video: ${r.message}`); response.writeHead(r.status, { 'Access-Control-Allow-Origin': '*' }).end(r.message); return; }
        const body = await readFile(r.file); response.writeHead(200, { 'Content-Type': TYPES[path.extname(r.file)]!, 'Content-Length': body.byteLength, 'Access-Control-Allow-Origin': '*', 'Cache-Control': 'no-store' }); response.end(body);
      }).catch(() => response.writeHead(500).end());
      return;
    }
    // Normalising against a leading slash clamps any ".." at the root, then the prefix check is a backstop.
    const target = path.resolve(rootAbs, '.' + path.posix.normalize('/' + decoded));
    if (target !== rootAbs && !target.startsWith(rootAbs + path.sep)) {
      response.writeHead(403).end();
      return;
    }
    readFile(target).then(
      (body) => {
        response.writeHead(200, {
          'Content-Type': TYPES[path.extname(target).toLowerCase()] ?? 'application/octet-stream',
          'Content-Length': body.byteLength,
          'Access-Control-Allow-Origin': '*',
          'Cache-Control': 'no-store',
        });
        response.end(request.method === 'HEAD' ? undefined : body);
      },
      () => {
        response.writeHead(404).end();
      },
    );
  });
  await new Promise<void>((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => {
      server.off('error', reject);
      resolve();
    });
  });
  const address = server.address();
  if (address === null || typeof address === 'string') {
    server.close();
    throw new Error('asset server did not bind a TCP port');
  }
  return {
    get keep() { return shared.keep; }, set keep(v) { shared.keep = v; },
    base: `http://127.0.0.1:${address.port}/`,
    close: () =>
      new Promise<void>((resolve) => {
        server.close(() => resolve());
        server.closeAllConnections();
      }),
  };
}
