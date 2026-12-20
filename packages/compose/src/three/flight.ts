/**
 * Vehicle Flight Dynamics (UPGRADE-PLAN Step 17: N2 + FLIGHT-TOY).
 *
 * Ships fly along an arc-length path with physical banking from lateral acceleration
 * (`bank = atan(v^2 / (r * g_eff))`), size-scaled agility limits (fighter vs corvette vs capital),
 * damped overshoot/settle, subtle cruising bob, and delayed formation offsets.
 */
import * as THREE from 'three';

export type ShipClass = 'fighter' | 'corvette' | 'capital';

export interface ShipHandling {
  /** Effective gravity scale for banking (smaller = steeper banks). */
  gEff: number;
  /** Maximum bank angle in radians. */
  maxBankRad: number;
  /** Bank response damping frequency (rad/s; lower = heavier/slower roll). */
  bankFreq: number;
  /** Damping ratio (<1 = subtle overshoot and settle). */
  bankDamping: number;
  /** Subtle cruising bob amplitude (m). */
  bobAmpM: number;
  /** Cruising bob frequency (Hz). */
  bobHz: number;
}

export const SHIP_HANDLING: Record<ShipClass, ShipHandling> = {
  fighter: { gEff: 14, maxBankRad: 1.15, bankFreq: 5.5, bankDamping: 0.72, bobAmpM: 0.08, bobHz: 0.65 },
  corvette: { gEff: 28, maxBankRad: 0.65, bankFreq: 3.0, bankDamping: 0.82, bobAmpM: 0.14, bobHz: 0.35 },
  capital: { gEff: 85, maxBankRad: 0.22, bankFreq: 1.1, bankDamping: 0.92, bobAmpM: 0.22, bobHz: 0.14 },
};

export interface FlightPose {
  t: number;
  position: THREE.Vector3;
  forward: THREE.Vector3;
  quaternion: THREE.Quaternion;
  speed: number;
  lateralAccel: number;
  bankRad: number;
}

export interface FlightPathOptions {
  waypoints: [number, number, number][];
  durationSec: number;
  fps?: number;
  shipClass?: ShipClass;
  handling?: Partial<ShipHandling>;
}

/** Bake a deterministic physical flight trajectory along `waypoints` (N2). */
export function bakeFlightPath(opts: FlightPathOptions): FlightPose[] {
  const fps = opts.fps ?? 30;
  const frames = Math.max(2, Math.round(opts.durationSec * fps));
  const dt = 1 / fps;
  const h: ShipHandling = { ...SHIP_HANDLING[opts.shipClass ?? 'fighter'], ...(opts.handling ?? {}) };
  const curve = new THREE.CatmullRomCurve3(
    opts.waypoints.map(([x, y, z]) => new THREE.Vector3(x, y, z)),
    false,
    'centripetal',
  );
  const totalLen = curve.getLength();
  const poses: FlightPose[] = [];
  const up = new THREE.Vector3(0, 1, 0);

  let bank = 0;
  let bankVel = 0;

  for (let i = 0; i <= frames; i++) {
    const u = i / frames;
    const t = i * dt;
    const p = curve.getPointAt(u);
    const fwd = curve.getTangentAt(u).normalize();
    // Estimate lateral acceleration from tangent change across +/- 1 step
    const du = Math.min(0.02, 1 / frames);
    const fPrev = curve.getTangentAt(Math.max(0, u - du)).normalize();
    const fNext = curve.getTangentAt(Math.min(1, u + du)).normalize();
    const spanT = Math.max(1e-4, (Math.min(1, u + du) - Math.max(0, u - du)) * opts.durationSec);
    const speed = totalLen / Math.max(1e-4, opts.durationSec);
    const right = new THREE.Vector3().crossVectors(fwd, up).normalize();
    const dFwd = fNext.clone().sub(fPrev).divideScalar(spanT);
    const lateralAccel = dFwd.dot(right) * speed;

    // Target bank from lateral acceleration: tan(theta) = a_lat / g_eff
    const targetBank = Math.max(-h.maxBankRad, Math.min(h.maxBankRad, Math.atan(lateralAccel / h.gEff)));
    // Second-order damped spring for natural roll inertia & subtle settle
    const acc = h.bankFreq * h.bankFreq * (targetBank - bank) - 2 * h.bankDamping * h.bankFreq * bankVel;
    bankVel += acc * dt;
    bank += bankVel * dt;

    // Subtle cruising bob
    const pos = p.clone();
    pos.y += Math.sin(t * h.bobHz * Math.PI * 2) * h.bobAmpM;

    const basis = new THREE.Matrix4().lookAt(pos, pos.clone().add(fwd), up);
    const q = new THREE.Quaternion().setFromRotationMatrix(basis);
    const qBank = new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 0, 1), bank);
    q.multiply(qBank);

    poses.push({ t, position: pos, forward: fwd, quaternion: q, speed, lateralAccel, bankRad: bank });
  }
  return poses;
}

/** Generate formation poses with local [right, up, back] offset and reaction delay per wingman (N2). */
export function formationMember(
  leader: FlightPose[],
  localOffset: [number, number, number],
  delayFrames: number,
): FlightPose[] {
  const off = new THREE.Vector3(...localOffset);
  return leader.map((_, i) => {
    const src = leader[Math.max(0, i - Math.max(0, Math.round(delayFrames)))]!;
    const worldOff = off.clone().applyQuaternion(src.quaternion);
    return {
      ...src,
      t: leader[i]!.t,
      position: src.position.clone().add(worldOff),
      forward: src.forward.clone(),
      quaternion: src.quaternion.clone(),
    };
  });
}

export interface FlightFinding {
  code: 'FLIGHT-TOY';
  frame: number;
  message: string;
}

/**
 * FLIGHT-TOY check (N2): flags a ship that banks the wrong way into a sustained turn or whose
 * acceleration jumps discontinuously.
 */
export function checkFlightToy(poses: FlightPose[], maxAccelJump = 80, inertiaFrames = 14): FlightFinding[] {
  const findings: FlightFinding[] = [];
  let steadySign = 0;
  let steadyCount = 0;
  for (let i = 2; i < poses.length; i++) {
    const prev = poses[i - 1]!;
    const curr = poses[i]!;
    const sgn = Math.abs(curr.lateralAccel) > 4.0 ? Math.sign(curr.lateralAccel) : 0;
    if (sgn !== 0 && sgn === steadySign) {
      steadyCount++;
    } else {
      steadySign = sgn;
      steadyCount = sgn !== 0 ? 1 : 0;
    }
    // Only flag wrong-way bank once the turn has been sustained past natural roll-inertia lag.
    if (steadyCount > inertiaFrames && Math.abs(curr.bankRad) > 0.08 && Math.sign(curr.bankRad) !== steadySign) {
      findings.push({
        code: 'FLIGHT-TOY',
        frame: i,
        message: `Bank (${curr.bankRad.toFixed(2)} rad) opposes sustained lateral turn (${curr.lateralAccel.toFixed(1)} m/s^2)`,
      });
    }
    const dAcc = Math.abs(curr.lateralAccel - prev.lateralAccel);
    if (dAcc > maxAccelJump) {
      findings.push({
        code: 'FLIGHT-TOY',
        frame: i,
        message: `Discontinuous acceleration jump (${dAcc.toFixed(1)} m/s^2 in 1 frame)`,
      });
    }
  }
  return findings;
}
