/**
 * VFX layers (UPGRADE-PLAN E6): what an effect is made of, so `kin check` can tell a full,
 * film-like explosion from a lone fireball. An explosion needs at least five layers (a hot core or
 * fireball, smoke, embers or sparks, debris, and a shockwave or flash), and fire needs a light
 * that moves with it, or nothing around it reacts (VFX-LAYERS, VFX-NOLIGHT).
 *
 * The vfx, beam and particle builders tag what they make; tag your own pieces with `tagVfx`.
 * Canvases record the inventory on bake sample frames (motion manifest `coverage[].vfx`).
 */

import * as THREE from 'three';

export type VfxLayer = 'core' | 'fireball' | 'smoke' | 'embers' | 'sparks' | 'debris' | 'shockwave' | 'flash' | 'light' | 'beam' | 'glow' | 'flare' | 'distortion' | 'particles' | 'volume';

/** Tag `object` as one layer of an effect. Objects of one effect share a `group` (default 'vfx'). */
export function tagVfx<T extends THREE.Object3D>(object: T, layer: VfxLayer, group = 'vfx'): T {
  object.userData.kinemaVfx = { group, layer };
  return object;
}

/** Move every tagged object under `root` into the effect `group` (name one explosion or one beam). */
export function groupVfx(root: THREE.Object3D, group: string): void {
  root.traverse((o) => {
    if (o.userData.kinemaVfx) o.userData.kinemaVfx = { ...o.userData.kinemaVfx, group };
  });
}

export interface VfxGroup {
  group: string;
  layers: VfxLayer[];
}

/** The visible tagged layers per effect group on this frame (an invisible light or mesh is absent). */
export function vfxInventory(scene: THREE.Object3D): VfxGroup[] {
  const groups = new Map<string, Set<VfxLayer>>();
  const visit = (o: THREE.Object3D, shown: boolean) => {
    const vis = shown && o.visible;
    const tag = o.userData.kinemaVfx as { group: string; layer: VfxLayer } | undefined;
    if (tag && vis) {
      const light = o as THREE.Light;
      const lit = !light.isLight || light.intensity > 0;
      if (lit) (groups.get(tag.group) ?? groups.set(tag.group, new Set()).get(tag.group)!).add(tag.layer);
    }
    for (const c of o.children) visit(c, vis);
  };
  visit(scene, true);
  return [...groups].map(([group, layers]) => ({ group, layers: [...layers].sort() }));
}
