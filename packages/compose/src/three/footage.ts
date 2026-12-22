/**
 * The camera of a real shot, for a scene that is drawn into it.
 *
 *   const cam = await footageCamera('camera.json');          // from `kin footage camera shot.mp4 -o camera.json`
 *   update={({ camera, frame }) => cam.set(camera, frame)}   // stands where the real one stood, with its lens
 *
 * The floor of the place is at y = 0, one unit is one metre, and the first frame looks along -z. A lens that
 * bends straight lines is in `k1`: take it out of the footage first (`kin comp` node lens, undo) or put it on
 * what is drawn.
 */
import * as THREE from 'three';
import { assetUrl } from './studio.ts';

export interface FootageCamera {
  width: number; height: number; fps: number; frames: number; k1: number; floor: boolean;
  /** Frame of the shot, may lie between two. */
  set(camera: THREE.PerspectiveCamera, frame: number): void;
  /** The solved points of the place, to see where things are. */
  points(size?: number): THREE.Points;
}
interface File_ { schema: string; width: number; height: number; fps: number; fov: number; k1: number; floor: boolean; frames: Array<[number, [number, number, number], [number, number, number, number]]>; points: Array<[number, number, number]> }

export function readFootageCamera(j: unknown): FootageCamera {
  const f = j as File_; if (f?.schema !== 'kinema.camera/1' || !f.frames?.length) throw new Error('this is not a camera from `kin footage camera`');
  const rows = f.frames; const [p, q, a, b] = [new THREE.Vector3(), new THREE.Vector3(), new THREE.Quaternion(), new THREE.Quaternion()];
  return {
    width: f.width, height: f.height, fps: f.fps, frames: rows[rows.length - 1]![0] + 1, k1: f.k1, floor: f.floor,
    set(camera, frame) {
      let i = rows.findIndex((r) => r[0] > frame); i = i < 0 ? rows.length - 1 : Math.max(0, i - 1); const r = rows[i]!; const s = rows[Math.min(rows.length - 1, i + 1)]!; const t = s[0] > r[0] ? Math.min(1, Math.max(0, (frame - r[0]) / (s[0] - r[0]))) : 0;
      camera.position.lerpVectors(p.fromArray(r[1]), q.fromArray(s[1]), t); camera.quaternion.slerpQuaternions(a.fromArray(r[2]), b.fromArray(s[2]), t); camera.fov = f.fov; camera.aspect = f.width / f.height; camera.updateProjectionMatrix(); camera.updateMatrixWorld(true);
    },
    points(size = 0.03) { const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(f.points.flat(), 3)); return new THREE.Points(g, new THREE.PointsMaterial({ size, color: 0xff3355 })); },
  };
}
export async function footageCamera(file: string): Promise<FootageCamera> { const u = /^[a-z]+:/i.test(file) ? file : assetUrl(file); const r = await fetch(u); if (!r.ok) throw new Error(`${file} is not there: kin footage camera <shot> -o ${file}`); return readFootageCamera(await r.json()); }
