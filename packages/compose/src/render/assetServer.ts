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
import { readFile } from 'node:fs/promises';
import * as path from 'node:path';

export interface AssetServer {
  /** Base URL with a trailing slash, for example http://127.0.0.1:50123/ */
  readonly base: string;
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
  const server: Server = createServer((request, response) => {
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
    base: `http://127.0.0.1:${address.port}/`,
    close: () =>
      new Promise<void>((resolve) => {
        server.close(() => resolve());
        server.closeAllConnections();
      }),
  };
}
