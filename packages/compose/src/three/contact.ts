/**
 * What does a moving thing pass through? A film is believed until a ball rolls through a man. This looks at the real faces of a scene, at any time
 * you put it to, and says what a ball is inside of and how deep.
 *
 *   for (const c of contacts(scene, { at: ball.position, r: 1.05, skip: [ball] })) console.warn(`${c.name}: ${c.deep.toFixed(2)} m deep`);
 */
import * as THREE from 'three';

export interface Contact { object: THREE.Object3D; name: string; /** Which copy, for an instanced mesh. */ copy?: number; /** Metres the ball reaches past the nearest face. */ deep: number; at: THREE.Vector3 }
export interface ContactOptions {
  at: THREE.Vector3; r: number; /** Things that do not count, with all inside them: the ball itself, what it is meant to touch. */ skip?: THREE.Object3D[];
  /** Less than this is a touch, not a fault. Default 3 cm. */ slack?: number; /** Faces whose touching point is lower than this do not count: the floor it rolls on. */ above?: number;
}
const label = (o: THREE.Object3D): string => { for (let q: THREE.Object3D | null = o; q; q = q.parent) if (q.name) return q.name; return o.type; };

export function contacts(scene: THREE.Object3D, o: ContactOptions): Contact[] {
  const found: Contact[] = []; const skip = new Set(o.skip ?? []); const slack = o.slack ?? 0.03; const above = o.above ?? -Infinity; scene.updateMatrixWorld(true);
  const tri = new THREE.Triangle(); const near = new THREE.Vector3(); const ball = new THREE.Sphere(); const back = new THREE.Matrix4(); const m = new THREE.Matrix4(); const at = new THREE.Vector3(); const hit = new THREE.Vector3(); const size = new THREE.Vector3();
  const look = (mesh: THREE.Mesh, world: THREE.Matrix4, copy?: number): void => {
    const g = mesh.geometry; const p = g.attributes.position; if (!p) return; if (!g.boundingBox) g.computeBoundingBox(); size.setFromMatrixScale(world); const least = Math.min(size.x, size.y, size.z); if (!(least > 1e-6)) return;
    // In the thing's own space; one that is stretched is searched a little wider and measured outside.
    back.copy(world).invert(); ball.center.copy(o.at).applyMatrix4(back); ball.radius = o.r / least; const skinned = (mesh as THREE.SkinnedMesh).isSkinnedMesh; if (!skinned && !g.boundingBox!.intersectsSphere(ball)) return;
    const index = g.index; const n = (index ? index.count : p.count) / 3; let best = o.r - slack; let any = false;
    for (let i = 0; i < n; i++) { for (const [k, v] of [tri.a, tri.b, tri.c].entries()) { const j = index ? index.getX(i * 3 + k) : i * 3 + k; mesh.getVertexPosition(j, v); } tri.closestPointToPoint(ball.center, near); if (near.distanceTo(ball.center) > ball.radius) continue; near.applyMatrix4(world); const d = near.distanceTo(o.at); if (d < best && near.y > above) { best = d; hit.copy(near); any = true; } }
    if (any) found.push({ object: mesh, name: label(mesh), copy, deep: o.r - best, at: hit.clone() });
  };
  const walk = (q: THREE.Object3D): void => {
    if (!q.visible || skip.has(q)) return; const mesh = q as THREE.Mesh; if (mesh.isMesh) { const im = q as THREE.InstancedMesh; if (im.isInstancedMesh) for (let i = 0; i < im.count; i++) { im.getMatrixAt(i, m); look(mesh, at.setScalar(0) && m.premultiply(q.matrixWorld), i); } else look(mesh, q.matrixWorld); } for (const c of q.children) walk(c);
  }; walk(scene); return found.sort((a, b) => b.deep - a.deep);
}
