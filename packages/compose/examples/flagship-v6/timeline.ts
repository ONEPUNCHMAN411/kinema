/**
 * The v6 film's clock, in seconds, fitted to the score (score.py, score-sheet.json).
 *
 * Act I is v5's: 143.75 BPM, so a bar is 1.6696 s, the hit pinned at 24.8 s, every idea on a bar
 * counted back from it. After the hit the orchestra plays a touch faster: its strong 8-bar downbeats
 * measure 13.27 s and 26.50 s after the hit (track 41.445 and 54.675, film 38.07 and 51.30), not the
 * 13.36 s the nominal tempo predicts. Act II's four worlds are laid on those measured downbeats, one
 * per 4-bar phrase, and the finale lands on the spliced final chord (track 110.94, the composer's last
 * loud G major, cut in attack-to-attack at film 51.30).
 */
const BAR = (4 * 60) / 143.75;
const HIT = 24.8;
const bar = (n: number) => HIT - n * BAR;
/** Measured length of 8 bars after the hit. */
const LOOP = 13.27;
const FIN = HIT + 26.5;

export const TL = {
  bar: BAR,
  // Act I: the document (v5's take, re-timed only where the second act needs it).
  typeStart: 0.7,
  typeEnd: 2.05,
  unfold: bar(13), // 3.10
  docTitle: bar(11), // 6.43
  check: bar(8), // 11.44
  checkEnd: bar(5), // 16.45
  rise: bar(5), // 16.45
  breath: 23.27,
  swell: 24.02,
  hit: HIT,
  // Act II: the films it makes, one world per 4-bar phrase on the Moon.
  p1: HIT, // the dive, then the sculpture (a product film)
  p2: HIT + LOOP / 2, // 31.44 the words (a type film)
  p3: HIT + LOOP, // 38.07 the canyon (a landscape film)
  p4: HIT + 1.5 * LOOP, // 44.71 the amphitheatre of screens
  // Finale: the final chord and its ring-out.
  fin: FIN, // 51.30
  tagline: FIN + 1.66,
  credit: FIN + 2.5,
  end: 60.0,
};
