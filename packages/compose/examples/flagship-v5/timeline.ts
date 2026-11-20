/**
 * The film's clock, in seconds, fitted to the score (score.py, score-sheet.json).
 *
 * The music is 143.75 BPM, so a bar is 1.6696 s, and its hit is pinned at 24.8 s. Every change of
 * idea lands on a bar line counted back from the hit; the breath and the swell are the music's own
 * (the cue drops to -45 dB for 0.75 s and swells for 0.78 s into the downbeat).
 */
const BAR = (4 * 60) / 143.75;
const HIT = 24.8;
const bar = (n: number) => HIT - n * BAR;

export const TL = {
  bar: BAR,
  typeStart: 0.45,
  typeEnd: 2.95,
  unfold: bar(13), // 3.10
  docTitle: bar(11), // 6.43
  check: bar(8), // 11.44
  checkEnd: bar(5), // 16.45
  rise: bar(5), // 16.45
  breath: 23.27,
  swell: 24.02,
  hit: HIT,
  tagline: HIT + BAR, // 26.47
  credit: 27.0,
  end: 30.0,
};
