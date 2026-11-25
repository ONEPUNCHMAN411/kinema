/**
 * The v7 film's clock, in seconds, fitted to two recorded cues (score.py, score-sheet.json).
 *
 * Cue A, "Arctic Orchestral Cue" (graham_makes, CC BY 3.0), runs film 0-44.71 exactly as in v6:
 * 143.75 BPM, the hit at 24.8, and after it the 8-bar downbeats measured at +13.27 s (the orchestra
 * runs a touch fast). Cue B, "Epic Orchestral Battle/Film Score" (Leonard.B.Blaesing, CC BY 4.0),
 * takes over at film 44.71 (its track 35.695, a quiet C-minor build entering on Cue A's C major) with
 * film = track + 9.015, so its breath (track 58-61), the battle's entry (track 62.145) and its strongest
 * attack after it (track 65.985) land on the charge, the beam and Earth's explosion. The title cuts in
 * on Cue B's attack at track 71.425 with Cue A's own final G major spliced over it (track 110.94), and
 * the composer's ring-out carries the end slate to 90 s.
 */
const BAR = (4 * 60) / 143.75;
const HIT = 24.8;
const bar = (n: number) => HIT - n * BAR;
const LOOP = 13.27;
/** Cue B: film time of a track time. */
export const B_OFFSET = 9.015;
const b = (track: number) => track + B_OFFSET;

export const TL = {
  bar: BAR,
  // Act I: the document.
  typeStart: 0.7,
  typeEnd: 2.05,
  unfold: bar(13), // 3.10
  docTitle: bar(11), // 6.43
  check: bar(8), // 11.44
  /** 2D piece 1: the drone is locked on the check card from lock1In to lock1Out (3.2 s). */
  lock1In: 12.95,
  lock1Out: 16.15,
  checkEnd: bar(5), // 16.45
  rise: bar(5), // 16.45
  breath: 23.27,
  swell: 24.02,
  hit: HIT,
  // Act II: the films it makes, on the Moon.
  p1: HIT,
  p2: HIT + LOOP / 2, // 31.44
  p3: HIT + LOOP, // 38.07
  p4: HIT + 1.5 * LOOP, // 44.71 (cue B enters)
  /** 2D piece 2: locked on the amphitheatre's centre screen (4.0 s); its last second is the alert. */
  lock2In: 51.4,
  lock2Out: 55.4,
  // Act III: the attack.
  liftoff: 55.4,
  earthrise: 57.4,
  mothership: 59.0,
  fighters: 64.6,
  charge: b(58.0), // 67.0, the cue's breath
  beam: b(62.145), // 71.16, the battle enters
  explode: b(65.985), // 75.0
  /** The title: cut on cue B's attack at track 71.425, cue A's final chord spliced over it. */
  fin: b(71.425), // 80.44
  tagline: b(71.425) + 1.5,
  credit: b(71.425) + 2.4,
  end: 90.0,
};
