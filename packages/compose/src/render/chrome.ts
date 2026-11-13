/**
 * Finds a Chrome or Edge binary that is already installed. Kinema never downloads a browser.
 */

import { existsSync } from 'node:fs';
import { KinemaComposeError } from '../errors.ts';

export interface ChromeLocation {
  path: string;
  source: 'KINEMA_CHROME' | 'probe';
}

export function chromeCandidates(env: NodeJS.ProcessEnv = process.env, platform: NodeJS.Platform = process.platform): string[] {
  if (platform === 'win32') {
    const programFiles = env.ProgramFiles ?? 'C:\\Program Files';
    const programFilesX86 = env['ProgramFiles(x86)'] ?? 'C:\\Program Files (x86)';
    const localAppData = env.LOCALAPPDATA;
    const list = [
      `${programFiles}\\Google\\Chrome\\Application\\chrome.exe`,
      `${programFilesX86}\\Google\\Chrome\\Application\\chrome.exe`,
      `${programFilesX86}\\Microsoft\\Edge\\Application\\msedge.exe`,
      `${programFiles}\\Microsoft\\Edge\\Application\\msedge.exe`,
    ];
    if (localAppData !== undefined) {
      list.splice(1, 0, `${localAppData}\\Google\\Chrome\\Application\\chrome.exe`);
    }
    return list;
  }
  if (platform === 'darwin') {
    return [
      '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
      '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
      '/Applications/Chromium.app/Contents/MacOS/Chromium',
    ];
  }
  return [
    '/usr/bin/google-chrome',
    '/usr/bin/google-chrome-stable',
    '/usr/bin/chromium',
    '/usr/bin/chromium-browser',
    '/usr/bin/microsoft-edge',
  ];
}

/**
 * KINEMA_CHROME wins when set (and must exist). Otherwise the first standard install path
 * that exists is used. If nothing is found, throws NO_CHROME listing what was probed.
 */
export function findChrome(env: NodeJS.ProcessEnv = process.env, platform: NodeJS.Platform = process.platform): ChromeLocation {
  const override = env.KINEMA_CHROME;
  if (override !== undefined && override.length > 0) {
    if (existsSync(override)) {
      return { path: override, source: 'KINEMA_CHROME' };
    }
    throw new KinemaComposeError('NO_CHROME', `KINEMA_CHROME points to a missing file: ${override}`, {
      details: { probed: [override] },
    });
  }
  const probed = chromeCandidates(env, platform);
  for (const candidate of probed) {
    if (existsSync(candidate)) {
      return { path: candidate, source: 'probe' };
    }
  }
  throw new KinemaComposeError('NO_CHROME', 'no Chrome or Edge binary found', {
    details: { probed },
  });
}
