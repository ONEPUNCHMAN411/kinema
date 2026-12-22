/** Versions, notes and decisions of a review; the phone's certificate, code and movement. */
import { afterAll, describe, expect, test } from 'bun:test';
import { X509Certificate } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import * as THREE from 'three';
import { Track } from '../src/anim/track.ts';
import { ownCertificate } from '../src/preview/cert.ts';
import { Follower, shotKeys, type PhonePose, type Shot } from '../src/preview/phoneCamera.ts';
import { qr } from '../src/preview/qr.ts';
import { addVersion, answer, decide, openReview, readReview, told } from '../src/preview/review.ts';

const dir = mkdtempSync(path.join(tmpdir(), 'review-')); afterAll(() => rmSync(dir, { recursive: true, force: true })); const frames = path.join(dir, 'in'); mkdirSync(frames); const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64'); for (let i = 0; i < 5; i++) writeFileSync(path.join(frames, `frame-00000${i}.png`), PNG);

describe('kc review', () => {
  const r = path.join(dir, 'r');
  test('versions are kept, noted on and decided', async () => {
    expect(addVersion(r, frames, { name: 'one', fps: 25 })).toMatchObject({ id: 'v1', frames: 5, fps: 25, state: 'open' }); addVersion(r, frames, { name: 'two' }); expect(() => decide(r, 'v9', 'approved')).toThrow('no version v9');
    const s = await openReview(r); try {
      const post = (u: string, b: unknown) => fetch(new URL(u, s.url), { method: 'POST', body: JSON.stringify(b) }); const n = await (await post('/note', { version: 'v2', from: 4, to: 2, text: 'darker', strokes: [{ kind: 'box', points: [[0.1, 0.1], [0.4, 0.5]], colour: '#fff' }], picture: `data:image/png;base64,${PNG.toString('base64')}`, by: 'A' })).json(); expect(n).toMatchObject({ id: 'n1', from: 2, to: 4 }); expect((await post('/note', { version: 'v2', text: ' ', strokes: [] })).status).toBe(400); expect((await fetch(new URL('/file/..%2Fin%2Fframe-000000.png', s.url))).status).toBe(404); expect((await fetch(new URL('/file/v1/frame-000004.png', s.url))).status).toBe(200); const part = await fetch(new URL('/file/v1/frame-000004.png', s.url), { headers: { range: 'bytes=0-7' } }); expect([part.status, (await part.arrayBuffer()).byteLength]).toEqual([206, 8]);
    } finally { s.stop(); }
    const t = told(r) as { open: Array<{ look_at: string; drawn: unknown[]; seconds: number[] }> }; expect(t.open).toHaveLength(1); expect(readFileSync(t.open[0]!.look_at).equals(PNG)).toBe(true); expect(t.open[0]!.seconds).toEqual([0.08, 0.17]); answer(r, 'n1', 'done in v3', true); expect((told(r) as { open: unknown[] }).open).toHaveLength(0); expect(decide(r, 'two', 'approved', { by: 'A' }).state).toBe('approved'); expect(readReview(r).notes[0]!.answer).toBe('done in v3');
  });
});
describe('a phone as the camera', () => {
  test('the certificate is sound and names this computer', () => { const c = new X509Certificate(ownCertificate(['192.168.1.5']).cert); expect(c.verify(c.publicKey)).toBe(true); expect(c.checkIP('192.168.1.5')).toBe('192.168.1.5'); expect(new Date(c.validTo).getTime()).toBeGreaterThan(Date.now()); });
  test('the code has the marks every reader looks for', () => { for (const n of [5, 60, 150, 220]) { const m = qr('x'.repeat(n)); expect((m.length - 17) % 4).toBe(0); expect(m[0]!.slice(0, 7).every(Boolean)).toBe(true); expect(m[8]!.length).toBe(m.length); expect(m[m.length - 8]![8]).toBe(true); } expect(() => qr('x'.repeat(400))).toThrow(); });
  const pose = (yaw: number, pitch = 0, more: Partial<PhonePose> = {}): PhonePose => ({ q: new THREE.Quaternion().setFromEuler(new THREE.Euler(pitch, yaw, 0, 'YXZ')).toArray() as PhonePose['q'], p: [0, 0, 0], walk: [0, 0, 0], zoom: 1, xr: false, ...more });
  test('it starts where the scene looked, follows, and smooths a trembling hand', () => {
    const q = new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 1, 0), 0.5); const f = new Follower(new THREE.Vector3(1, 2, 3), q, 40); f.take(pose(2), 0); expect(Follower.yaw(f.q)).toBeCloseTo(0.5); for (let i = 1; i < 120; i++) f.take(pose(2.3), i / 60); expect(Follower.yaw(f.q)).toBeCloseTo(0.8, 2); let [lo, hi] = [9, -9]; for (let i = 120; i < 360; i++) { f.take(pose(2.3 + 0.01 * Math.sin(i * 1.1)), i / 60); const y = Follower.yaw(f.q); if (i > 180) { lo = Math.min(lo, y); hi = Math.max(hi, y); } } expect(hi - lo).toBeLessThan(0.02 * 0.35);
    const g = new Follower(new THREE.Vector3(), new THREE.Quaternion(), 40); for (let i = 0; i <= 60; i++) g.take(pose(0, 0, { walk: [0, 0, -1] }), i / 60); expect(g.p.z).toBeLessThan(-1); expect(Math.abs(g.p.x)).toBeLessThan(1e-6);
  });
  test('a take is kept in few keys that follow the movement', () => { const shots: Shot[] = Array.from({ length: 120 }, (_, i) => ({ t: i / 24, p: new THREE.Vector3(Math.sin(i / 20), 1, i * 0.02), q: new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 1, 0), 3 + i * 0.02), fov: 40 })); const k = shotKeys(shots, { tracks: { 'box.position.x': { keys: [{ t: 0, v: 1 }] }, 'camera.look.x': { keys: [{ t: 0, v: 1 }] } } }); expect(Object.keys(k.tracks)).toContain('box.position.x'); expect(Object.keys(k.tracks)).not.toContain('camera.look.x'); const x = (k.tracks['camera.position.x'] as { keys: Array<{ t: number; v: number }> }).keys; expect(x.length).toBeLessThan(60); const t = new Track(x); for (let i = 6; i < 114; i++) expect(Math.abs(t.value(i / 24) - Math.sin(i / 20))).toBeLessThan(0.03); const r = new Track((k.tracks['camera.rotation.y'] as { keys: Array<{ t: number; v: number }> }).keys); for (let i = 1; i < 119; i++) expect(Math.abs(r.value(i / 24) - r.value((i - 1) / 24))).toBeLessThan(6); });
});
