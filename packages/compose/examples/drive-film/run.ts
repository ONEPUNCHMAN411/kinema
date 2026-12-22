/** The drive: across a dirt lot, over a rise, then a slide with the handbrake. Shared by the scene and `spec.ts`. */
import { drive } from '../../src/three/vehicle.ts';

export const ground = (x: number, z: number): number => 0.55 * Math.exp(-(((z - 13) / 4.2) ** 2)) + 0.028 * Math.sin(x * 1.7 + z * 0.9) + 0.02 * Math.sin(z * 2.9 - x * 1.1) + 0.012 * Math.sin(z * 6.3 + x * 4.1);
export const run = drive({ path: [[0, -8], [0, 4], [0, 16], [1.5, 25], [7, 32], [16, 35], [26, 34]], speed: [[0, 15], [0.38, 13.5], [0.5, 10], [0.7, 10], [1, 14]], from: 15, seconds: 4, ground, handbrake: [[2.25, 2.55]], car: { mass: 780, base: 2.4, track: 1.62, wheel: 0.38, high: 0.62, size: [1.5, 1.2, 3.2], spring: 1.7, damping: 0.4, travel: 0.26, grip: 0.85, rearGrip: 0.68, power: 0.5, drive: 'rear' } });
