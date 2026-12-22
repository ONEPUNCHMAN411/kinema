import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { drive } from '../src/three/vehicle.ts';
import { breakSound, cameraEar, carSound, engineOf, roomFrom, sampled, stage, stepSound, weatherSound } from '../src/sound/index.ts';

const run = drive({ path: [[0, 0], [0, 60], [0, 160]], speed: [[0, 2], [0.5, 24], [1, 30]], from: 2, seconds: 8 });

describe('sound from the scene', () => {
  test('rows only where a straight line would miss', () => {
    expect(sampled((t) => [2 * t, 1], 4).length).toBe(2); const r = sampled((t) => [Math.sin(t)], 6, 0.01); expect(r.length).toBeLessThan(40);
    for (let t = 0; t < 6; t += 0.11) { const k = r.findIndex((q) => q[0]! > t); const [a, b] = [r[k - 1]!, r[k]!]; expect(Math.abs(a[1]! + ((b[1]! - a[1]!) * (t - a[0]!)) / (b[0]! - a[0]!) - Math.sin(t))).toBeLessThan(0.02); }
  });
  test('an engine goes through its gears', () => {
    const e = engineOf(run); const g = Array.from({ length: 80 }, (_, i) => e.gear(i / 10)); expect(g[0]).toBe(1); expect(Math.max(...g)).toBeGreaterThanOrEqual(2);
    // Speed of the engine drops at a shift and stays in its range.
    const rpm = Array.from({ length: 480 }, (_, i) => e.rpm(i / 60)); expect(Math.min(...rpm)).toBeGreaterThan(700); expect(Math.max(...rpm)).toBeLessThan(6200); const k = g.findIndex((v, i) => i > 0 && v > g[i - 1]!); expect(e.rpm(k / 10 + 0.4)).toBeLessThan(e.rpm(k / 10 - 0.05) * 0.85);
    const s = carSound(run, { engine: { file: 'v8.wav', cylinders: 8 }, skid: 'skid.wav' }); expect(s.layers![0]!.beats).toBe(4); expect(s.layers!.every((l) => s.by![l.follow])).toBe(true); expect(carSound(run, { engine: [{ file: 'a', rpm: 900 }, { file: 'b', rpm: 3000 }] }).layers![1]!.pitch_at).toBe(3000);
  });
  test('feet sound when they come down', () => {
    // Two steps a second; each foot lifts 12 cm and stands half of the time.
    const foot = (off: number) => (t: number) => { const p = (t + off) % 1; const up = Math.max(0, Math.sin(p * 2 * Math.PI)); return { x: 0, y: 0.08 + 0.12 * up, z: t }; };
    const s = stepSound([foot(0), foot(0.5)], { seconds: 4, kit: {}, what: 'wood' }); expect(s.hits!.length).toBe(8); expect(Math.abs(s.hits![1]!.t - s.hits![0]!.t - 0.5)).toBeLessThan(0.03); expect(s.hits![0]!.at![1]).toBeCloseTo(0, 1); expect(s.hits![0]!.speed).toBeGreaterThan(0.35);
  });
  test('breaks and hits become blows with speed and mass', () => {
    const s = breakSound({ events: [{ t: 0.5, kind: 'hit', at: [1, 0, 0], velocity: [0, -4, 0], size: 8 }, { t: 0.2, kind: 'break', at: [0, 1, 0], velocity: [0, 0, 0], size: 0.05 }, { t: 1, kind: 'hit', at: [0, 0, 0], velocity: [0, -0.1, 0], size: 0.0001 }] }, { kit: 'k.json', what: 'stone' });
    expect(s.hits!.length).toBe(2); expect(s.hits![0]).toMatchObject({ speed: 4, mass: 2, what: 'stone' });
  });
  test('a room is read from the scene', () => {
    const s = new THREE.Scene(); const wall = new THREE.Mesh(new THREE.BoxGeometry(6, 3, 5), new THREE.MeshStandardMaterial({ name: 'old brick' })); const rug = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), new THREE.MeshStandardMaterial()); rug.userData.sounds = 'carpet'; const cup = new THREE.Mesh(new THREE.SphereGeometry(0.05)); const off = new THREE.Mesh(new THREE.BoxGeometry(9, 9, 9)); off.userData.sounds = false; s.add(wall, rug, cup, off);
    const m = roomFrom(s).mesh; expect(m.made_of).toEqual(['brick', 'carpet']); expect(m.stuff.length).toBe(14); expect(m.faces.length).toBe(42); expect(() => roomFrom(new THREE.Scene())).toThrow('nothing');
  });
  test('the ear looks where the camera looks', () => {
    const e = cameraEar((t) => ({ position: new THREE.Vector3(0, 1, t), look: new THREE.Vector3(5, 1, t) }), 2); expect(e[0]).toEqual([0, 0, 1, 0, 1, 0, 0]); expect(() => stage({ seconds: 1, things: [{ name: 'a' }, { name: 'a' }] })).toThrow('two things'); expect(weatherSound({ rain: 'r.wav', thunder: ['t.wav'] }, { seconds: 3, flashes: [{ t: 1, at: [0, 900, -2000] }] }).things.length).toBe(4);
  });
});
