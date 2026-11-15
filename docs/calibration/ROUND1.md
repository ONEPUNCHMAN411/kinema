# Calibration round 1 (2026-11-15): the user's ratings

Raw: `round1-results.json` (56 items: 26 audio clips, 6 audio A/B, 24 visual A/B; old = pre-fix v2 film, new = rebuild4). Static rating site: `Downloads/kinema-rate`. Caveats: join pairs were 5-frame strips at 256 px (motion not visible), a few pairs were near-identical, side order randomised.

## Audio
- Clips: 23 "AI-made / synthetic", 3 "slightly off" (impact, short whoosh), 0 "fine". Take 1, take 2 and the masters were all rated alike, so take 2's work changed nothing the user could hear.
- A/B: 5 of 6 "both bad"; one pick for take 1 whoosh over take 2.
- Recurring reasons (their words, paraphrased): too sharp (harsh noisy highs), ticks and hits too short and quiet to mean anything, risers too long and sharp, whoosh sounds like a wave not a whoosh, bed is a flat synthwave hum with no depth, sounds do not compose together or relate to the picture, "heard it in a lot of AI videos".
- Implication: the procedural synth is the problem, not its mixing. Use recorded library sounds (BYO-key sources, see session 5 handoff). Measurable targets to test next: high-frequency energy and noise sharpness, duration of ticks/hits/risers, tail length and reverb depth, and sound-to-picture meaning. This round has no "fine" examples, so no metric can yet be fitted: round 2 must include real library clips as the positive class.

## Visual
Tally: new 6, old 7, both good 8, both bad 3. The pipeline fixes are not an obvious win in the user's eyes.
- Meaning beats polish. Repeated notes: "not sure what the thing on the right is", "cubes with no real meaning", "not sure what the point is". This supports the story-first v3 (real data, claim and proof) over visual events.
- Joins: old won 3 of 4 decisive pairs (new 1; one both-good, one both-bad). Notes: pacing, and "you are using the same transition for everything, varied and creative would be better". The v2 rebuild repeats push-left and whip-left; v3 joins must vary.
- 3D: old beat 4 won twice (one note: "feels like I'm in the frame"), new once, one both-bad. Immersion matters: being inside the scene beat looking at it from outside. Cubes without a recognisable meaning read as empty.
- Typography: new won beat 1 (settled, in-motion headline, v23); the end card wordmark favoured old.
- One note asked for "a nice glow" on the checked element: this conflicts with the no-glow rule in the skills. Treat as a data point, test a restrained version in v3 and rate it.
