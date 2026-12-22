/** Keys set by hand: names, files, takes, and that a render follows them. */
import { afterAll, describe, expect, test } from 'bun:test';
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import * as THREE from 'three';
import { byHand, handLens, nameOf, objectOf, splitName, thinned } from '../src/edit/hands.ts';
import { keysText } from '../src/preview/server.ts';
import { keyFile, keyFiles, readKeys } from '../src/render/keys.ts';
import { sourceDigest } from '../src/render/digest.ts';
import { renderFrames } from '../src/render/renderer.ts';
import { store } from '../src/runtime/store.ts';

const lab = path.join(import.meta.dir, '../examples/film-lab'); const entry = path.join(lab, `hands-test-${process.pid}.tsx`); cpSync(path.join(lab, 'hands.tsx'), entry); const out = mkdtempSync(path.join(tmpdir(), 'hands-')); afterAll(() => { for (const k of keyFiles(entry)) rmSync(k.file); rmSync(entry); rmSync(out, { recursive: true, force: true }); });

describe('keys by hand', () => {
  test('names of things and of what is keyed', () => {
    expect(splitName('key light.color.r')).toEqual({ object: 'key light', what: 'color', part: 'r' }); expect(splitName('camera.fov')).toEqual({ object: 'camera', what: 'fov', part: '' }); expect(splitName('a.b.position.x')).toEqual({ object: 'a.b', what: 'position', part: 'x' }); expect(splitName('box.wobble')).toBeNull();
    const s = new THREE.Scene(); const c = new THREE.PerspectiveCamera(); const g = new THREE.Group(); const m = new THREE.Mesh(); m.name = 'box'; const n = new THREE.Mesh(); g.add(m, n); s.add(g); for (const o of [m, n, g]) expect(objectOf(s, c, nameOf(s, o))).toBe(o); expect(nameOf(s, n)).toBe('#0/1'); expect(nameOf(s, c)).toBe('camera');
  });
  test('things, lamps and the camera go where the keys say', () => {
    const s = new THREE.Scene(); const c = new THREE.PerspectiveCamera(40); const m = new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshStandardMaterial()); m.name = 'box'; const l = new THREE.SpotLight(0xffffff, 1); l.name = 'lamp'; s.add(m, l); const k = (...v: Array<[number, number]>) => ({ keys: v.map(([t, x]) => ({ t, v: x, interp: 'linear' as const })) });
    store.activeId = 'c'; store.keys = { c: { '': { tracks: { 'box.position.x': k([0, 0], [2, 4]), 'box.rotation.y': k([0, 90]), 'lamp.intensity': k([0, 7]), 'lamp.look.x': k([0, 3]), 'camera.fov': k([0, 25]), 'camera.look.x': k([0, 10]), 'camera.look.y': k([0, 0]), 'camera.look.z': k([0, 0]), 'camera.focus': k([0, 2], [1, 6]), 'gone.position.x': k([0, 1]) } } } }; byHand(s, c, 0.5); expect(m.position.x).toBeCloseTo(1); expect(m.rotation.y).toBeCloseTo(Math.PI / 2); expect(l.intensity).toBe(7); expect(l.target.position.x).toBe(3); expect(c.fov).toBe(25); expect(new THREE.Vector3(0, 0, -1).applyQuaternion(c.quaternion).x).toBeCloseTo(1); expect(handLens({ aperture: 0.1, focus: 9 }, 0.5)).toEqual({ aperture: 0.1, focus: 4 });
    store.keys = { c: { '': { tracks: { 'box.wobble': k([0, 1]) } } } }; expect(() => byHand(s, c, 0)).toThrow('box.wobble'); delete store.keys; store.activeId = null;
  });
  test('a long movement needs few keys', () => { const p = Array.from({ length: 200 }, (_, i) => [i / 24, i < 100 ? i * 0.01 : 1] as [number, number]); expect(thinned(p, 0.001).length).toBeLessThan(5); const w = Array.from({ length: 200 }, (_, i) => [i / 24, Math.sin(i / 12)] as [number, number]); const q = thinned(w, 0.02); expect(q.length).toBeLessThan(40); });
  test('a render follows the keys of its take, and knows when they change', async () => {
    const before = await sourceDigest(entry); const file = { schema: 'kinema.keys/1' as const, tracks: { 'ball.visible': { keys: [{ t: 0, v: 0 }] } } }; writeFileSync(keyFile(entry, 'table', 'bare'), keysText(file)); expect(readKeys(entry)).toEqual({ table: { bare: file } }); expect(await sourceDigest(entry)).not.toBe(before);
    const o = { entry, compositionId: 'table', frames: [0], props: {} }; await renderFrames({ ...o, outDir: path.join(out, 'a') }); await renderFrames({ ...o, outDir: path.join(out, 'b'), take: 'bare' }); await renderFrames({ ...o, outDir: path.join(out, 'c') }); const [a, b, c] = ['a', 'b', 'c'].map((d) => readFileSync(path.join(out, d, 'frame-000000.png'))) as [Buffer, Buffer, Buffer]; expect(a.equals(c)).toBe(true); expect(a.equals(b)).toBe(false);
    writeFileSync(keyFile(entry, 'table'), '{'); expect(() => readKeys(entry)).toThrow('is not JSON');
  }, 90_000);
});
