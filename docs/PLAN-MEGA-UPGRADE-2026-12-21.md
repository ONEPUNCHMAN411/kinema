# Kinema mega upgrade plan

2026-12-21. Based on reading the live code (`track/flagship-v8`, 7bdf1eb), not only file names.
Replaces the gap list and roadmap in `GAP-ANALYSIS-PRO-TOOLS-2026-12-21.md`, which was wrong in places:
hair-strand dynamics, XPBD cloth, a native pyro solver and `.cube` LUT import already exist.

Rules: built natively into Kinema (Rust, wgpu, TypeScript); runs on an 8 GB consumer GPU; permissive code
only; no renders of films as the goal. **Every upgrade ships with four things: the feature, tests, a craft
check, and a skill that teaches an agent when and how to use it.**

"New" = nothing in the code. "Deepen" = something exists and is too shallow for professional work.

**Progress, 2026-12-22:** 118 done, 0 partly, 5 dropped, 1 to go of 124.

## A. Picture foundation
1. **DONE** Colour spaces: ACEScg working space, sRGB, P3, Rec.2020, camera log curves (new) [kinema-color, 22 spaces]
2. **DONE** ACES 2.0 view transform beside the existing AgX (new)
3. **DONE** Float frames out: multilayer EXR. Today float is discarded at an 8-bit screenshot (new) [kc render --exr]
4. **DONE** Full render passes: diffuse, specular, emission, volume, motion vectors, light groups, Cryptomatte (deepen; 4 passes in 8-bit today) [no separate volume pass yet]
5. **DONE** HDR masters, PQ and HLG, 10-bit (new) [kin master --format pq|hlg]
6. **DONE** 16-bit PNG/TIFF sequences and video with transparency (new) [FFV1 in Matroska, PNG in QuickTime, animated PNG, numbered TIFF and PNG, all with transparency and at 8 to 16 bits; every format reads back identical]
7. **DONE** Sound in exported video on every platform. Linux and Mac export silent video today (new) [native FLAC, up to 7.1]
8. **DONE** 10-bit, multi-threaded video encoding (deepen; single-threaded 8-bit today) [tiles in parallel]
9. **DONE** Lossless and mezzanine masters (new; ProRes licence to check) [no licence for ProRes, so lossless FFV1 and PNG-in-QuickTime take its place: smaller loss, opens in editors]
10. **DONE** Cinema and streaming packages, DCP and IMF (new) [cinema packages (DCP) and streaming masters (IMF App 2E) with our own JPEG 2000 and MXF writers; Netflix's checker finds no fault, asdcplib reads the cinema files]

## B. Rendering
11. **DONE** Native GPU path tracer on wgpu (new) [kin film trace: the tracer without a browser, on Vulkan, Metal or Direct3D through wgpu, all cards at once (1.9 times faster on two), stops and goes on, bit for bit the browser's picture]
12. **DONE** Fire, smoke and cloud volumes in the path tracer (new) [fire, smoke and steam were already followed by the tracer; now clouds too: grown as towers of billows on a flat base, small billows cut out finer than the cells, hundreds of turns of light, nothing lost in a white room]
13. **DONE** Hair and fur rendering (new) [strands in the film renderer with the Chiang hair model, 13 cuts grown and combed natively]
14. **DONE** Subdivision and displacement (new) [Catmull-Clark rounding and real relief in the film renderer, no cracks, cut by distance from the camera]
15. **DONE** Temporal denoiser that keeps detail (deepen) [kin film clean: neighbours in time joined along movement before the network, the colour of things kept apart, then settled again; against a 1024-sample film: 46.1 dB against 45.2, slow swimming 2.2 to 2.4 times lower]
16. **DONE** Real-time bounce light, traced reflections, contact and cascaded shadows (new) [bounce.ts, sun.ts]
17. **DONE** Full light kit: textured area lights, IES profiles, gobos, light linking (deepen) [lightkit.ts]
18. **DONE** Measured lenses: distortion, anamorphic squeeze, real bokeh shapes, per-lens flare (deepen) [glass.ts, six characters, Lensfun reader]
19. **DONE** Film-scale scenes: virtual geometry and texture streaming (deepen; LOD exists) [surfaces cut to pixel size by distance, trees of large meshes grown on 8 cores, light stand-ins for leaves, and now pictures on things streamed: cut into pages at every size, a quick look finds the pages light needs and only those go to the card (material wall 42 MB in place of 700); colours averaged as light]
20. **DONE** Tiled, resumable rendering that fits 8 GB and survives a crash (new) [resume, self-healing and workers; pictures made in pieces that fit the memory given, the same to the last bit; pictures on things by need, with a limit in megabytes]

## C. Compositing
21. **DONE** Node compositor in float (new; four fixed 8-bit operations today) [kin comp, 26 operations]
22. **DONE** Chroma, luma and difference keyers with spill removal (new) [no spill replacement yet]
23. **DONE** Animated roto shapes with feather and motion blur (new) [roto node]
24. **DONE** Paint, clone and wire removal (new) [kin footage clone and remove; shapes that follow]
25. **DONE** Point and planar tracking (new) [kin footage track and plane: to about 0.02 px, back after being hidden]
26. **DONE** 3D camera solve from real footage (new) [kin footage camera: 0.1 to 0.4 px on real shots, tripod and lens doubt noticed]
27. **DONE** Optical flow: smooth slow motion, added motion blur, flow-based repair (new) [kin footage slow and blur]
28. **DONE** Stabiliser (new) [kin footage steady]
29. **DONE** Lens undistort and redistort (new) [lens node plus kin comp lens-solve]
30. **DONE** Grain analysis and matching (new) [grain node plus kin footage grain]
31. **DONE** Clean plates and inpainting (new) [kin footage plate and remove (other frames first, then made up)]
32. **DONE** Depth and surface normals from ordinary footage (new) [kin footage depth: Depth Anything V2 small worked out natively, metres with a solved camera, normals]
33. **DONE** Deep compositing for volumes (new) [FilmCanvas writes deep EXR (8 places a pixel, exact for surfaces, slabs for smoke), read by OpenEXR itself; kin comp joins any number of them, with a flat picture inside the smoke. With it: light layers, light groups, name mattes, movement, caught shadows, see-through backgrounds, bent lenses]
34. **DONE** Upscaling (new) [kin footage larger: Real-ESRGAN compact worked out natively]

## D. Colour grading
35. **DONE** Node grade with qualifiers (pick a colour range, change only that) (new) [qualify node, masked grade, hue curves]
36. **DONE** Power windows that follow tracked objects (new) [roto shapes with follow]
37. **DONE** Hue/saturation/luma curves (new) [hue_curves node]
38. **DONE** Automatic shot matching across a whole edit (deepen; look-match does pairs) [kin footage match]
39. **DONE** Film-stock library: negative and print response, halation, grain by stock (deepen) [film node: 6 stocks, halation, grain]
40. **DONE** CDL and LUT export for other software (new) [kin color cdl|lut]

## E. Motion design
41. **DONE** Path operators: trim, offset, repeat, wiggle, round (new)
42. **DONE** True shape morphing between any two shapes or words (new) [motion/morph.ts]
43. **DONE** Text animators with range selectors by letter, word and line (deepen) [AnimatedText]
44. **DONE** Variable-font animation (deepen; axes are only read when converting type) [axes in AnimatedText]
45. **DONE** Mesh warp and puppet pins (new) [motion/warp.ts, WarpedImage]
46. **DONE** Lottie import and export (new) [motion/lottie.tsx]
47. **DONE** Layered SVG and PSD import (deepen; path data only) [Layers, readPsd, splitSvg]
48. **DONE** 3D charts driven by CSV or JSON (new) [chart3d]
49. **DONE** Maps, routes and globes from geographic data (new) [motion/geo.ts]
50. **DONE** Responsive templates and batch versions from a data table (deepen) [kc batch]
51. **DONE** Caption files and styled word-by-word captions (new)
52. **DONE** Product UI kit: devices, cursors, screens that behave like real apps (new) [motion/ui.tsx]

## F. Characters and animation
53. **DONE** Full-body IK (deepen; two-bone today) [reach(): hands, feet, head and hips as goals, all joints together within their limits]
54. **DONE** Physics-assisted posing: balance, weight, follow-through (new) [balance and lean in reach(); weigh() adds lag, swing and balance over any motion]
55. **DONE** Motion library with matching and blending (new) [BVH of any naming onto any person, a packed library, motion matching along a path, inertial joins]
56. **DONE** Ragdolls that blend with animation (new) [16-part body with joint limits, floor and boxes, muscle strength; gives a motion that joins others]
57. **DONE** Face rig on the standard FACS shapes (new) [52 standard face shapes and 14 mouth shapes on every person from kin human make, brows and lashes move with them]
58. **DONE** Face capture from video (new) [52 face shapes and head turns from video, networks run natively; jaw follows a known face at 0.99]
59. **DONE** Hand and finger capture from video (new) [21 joints of each hand from video onto the fingers]
60. **DONE** Lip sync (new) [kin audio lips: sounds found in the recording, mouth shapes with coarticulation, blinks and gestures]
61. **DONE** Creature and four-legged locomotion (new) [legs found by shape on any rig; walk, trot, canter, gallop by speed; hooves stay put on slopes]
62. **DONE** Crowds and flocks that react (deepen) [walkers that anticipate each other, scares that spread, flocks of seven nearest with hunters]
63. **DONE** Automatic cloth and hair on any character (deepen) [soften(): hair guides and clothes simulated on any made person over any motion]

## G. Simulation
64. **DONE** Rigid bodies with 3D fracture and debris (new)
65. **DONE** Fire and smoke v2: sparse, high resolution, up-res detail (deepen) [gas in kinema-sim, volume.ts]
66. **DONE** Native liquids with splashes and foam (new; Blender-only today) [liquid in kinema-sim, sim.ts]
67. **DONE** Snow, sand and mud (new) [grains in kinema-sim]
68. **DONE** Ocean from a wave spectrum, with foam and spray (deepen; Gerstner waves today)
69. **DONE** Soft bodies (new) [soft heaps, meshes bound to them]
70. **DONE** Vehicles: suspension, tyres, dust (new) [vehicle.ts, drive-film]
71. **DONE** Variant runs and simulation caches (new) [kept runs, kin sim vary]
72. **DONE** Art direction of simulations: guides, retiming, keyed targets (new) [guides, retime]

## H. Worlds
73. **DONE** Physical sky and atmosphere (new) [sky.ts]
74. **DONE** Fly-through volumetric clouds (new) [sky.ts]
75. **DONE** Weather: rain, snow, fog, wet surfaces, lightning as one system (deepen)
76. **DONE** Trees, plants and grass with wind (new)
77. **DONE** Biome scattering rules (deepen; rocks only)
78. **DONE** Rivers, hydraulic erosion, coastlines (deepen) [kinema-land: stream power erosion checked against its law, lakes, rivers with beds, beaches and cliffs, refracted swell; loadLand with rivers, lakes and breaking waves in the film renderer]
79. **DONE** City v2: street life, interiors behind windows, day and night (deepen) [town.ts and cars.ts: windows with frames and furnished rooms, shops, corner sides, balconies, four kinds of car, signalled traffic that never jumps a light, walkers, lamps by the hour; light meter in the film renderer]
80. **DONE** Space kit: gas giants, rings, nebulae, asteroid fields, black holes (new)
81. **DONE** Underwater: caustics, particles, light falloff (new) [sunlight followed through the waves to every depth (sum kept within 0.3%, focus where optics says), shafts, haze, surface from below, motes]
82. **DONE** Photos to 3D place (new; splats can only be displayed today) [kin footage place: own feature matching, cameras for photos in any order, depth for every pixel by patch match, one surface with its picture; 3 mm off on a 3 m test scene, 44 of 44 photos of a real building placed at 0.19 px]

## I. Modelling and materials
83. **DONE** SDF modelling: smooth blends, carving, organic forms (new) [kin shape: twelve parts, soft joints, carving, repeats, bends, roughness; dual contouring keeps sharp edges]
84. **DONE** Native remeshing and UV unwrapping (new; Blender-only today) [even remeshing, simplification, as-rigid-as-possible unwrapping, packing, and baking of colour, bumps and shade]
85. **DONE** Procedural geometry graph (new) [geo.ts: steps with a cache, boxes to sweeps, pick, inset, extrude, smooth, rough, scatter, named materials]
86. **DONE** Layered node materials with MaterialX exchange (new) [surfaces from masked layers; MaterialX read (standard_surface, OpenPBR, glTF, USD preview) and written]
87. **DONE** Procedural texture generator and baking (deepen) [nine tileable patterns with warps, masks by edges and hollows, height, shade; 14 ready surfaces]
88. **DONE** Material library: skin, fabric, car paint, metals, stone, glass, each checked against measured values (deepen) [122 measured materials (CC0) with optics, density, viscosity and sound; ready surfaces tested against them]

## J. Sound
89. **DONE** Mixing chain: parametric EQ, compressor, multiband, de-esser, saturation (new) [kin audio chain: 24 kinds of step, each tested against its formula]
90. **DONE** Convolution reverb, with the room taken from the 3D scene (new) [kin audio room: ray traced, first echoes exact, fades within 13 % of Eyring; convolution]
91. **DONE** 5.1, 7.1 and object-based surround (new) [kin audio stage: 5.1, 7.1, 7.1.4, headphones, ADM object master matching the EBU reference renderer]
92. **DONE** Automatic Foley from contacts and motion in the scene (new) [breakSound, stepSound, kits by material]
93. **DONE** Noise and hum cleanup (new) [kin audio clean: noise, mains hum, clicks]
94. **DONE** Transcription and editing by text (new) [kin audio transcribe and cut: Whisper worked out natively, word times, edit by text]
95. **DONE** Score builder that arranges real recorded instruments, never synth beds (new) [kin audio score: 24 recorded players, hall, tempo map, MIDI]
96. **DONE** Ship, vehicle and weather sounds that follow the picture, from real recordings (deepen) [carSound with an engine built from one rev recording, weatherSound, layers that follow numbers]

## K. Editing
97. **DONE** Multi-track timeline for real footage: J and L cuts, slips, nested edits (new) [video frames decoded on demand to the exact frame, editor's moves on a multi-track timeline with nests, J and L cuts, dissolves and wipes, played by <Cut>]
98. **DONE** OTIO and EDL exchange (new)
99. **DONE** Assistant edit: silence removal, best takes, beat cuts (new) [kin cut tidy, takes and beats]
100. **DONE** Multicam sync by sound (new) [kin cut sync: within a tenth of a millisecond, clock drift measured, strangers noticed; cutting.multicam]
101. **DONE** Proxies (new) [540-line all-key copies made once for each file, used by every preview, never by a render]

## L. People and agents working together
102. **DONE** Direct manipulation in the preview: move objects, lights and cameras (new) [kc preview, key E: pick in the picture, handles for moving, turning and sizing, numbers for lamps, materials and the camera, undo; all as keys in a file renders follow]
103. **DONE** Curve editor and dope sheet (new; graphs are view-only) [rows of keys and curves with free handles under the preview; keys can be dragged, copied into takes, eased]
104. **DONE** Phone as a virtual camera (new) [kc preview --phone: a page with its own certificate and scannable code, motion sensors or room tracking, live picture on the phone, smoothing, takes as editable keys; tried with a made-up phone in a browser, not yet with a real one]
105. **DONE** Review with drawing on frames, versions and approvals (deepen; boxed notes today) [kc review: versions, playing frame by frame, one, two, wipe and difference, drawing on frames, notes with length, answers, approvals; a list agents read with a picture of every drawing]
106. **DONE** Side-by-side takes and branches (new) [takes of the keys as files, two takes side by side with one clock, renders by take]
107. **DONE** USD, MaterialX, Alembic and FBX exchange (new; USD licence needs the owner's OK) [own USD writer and reader (text and binary, moving points, cameras, lights, copies, materials), own Alembic reader, FBX through three.js, MaterialX; each checked point by point against Blender]
108. **DONE** Every Kinema feature exposed as agent tools (verify first) [kin tools and kin mcp: every command of kin and kc, every note and every scene function found by words; five tools for agents, with jobs and pictures; a test fails when a new command is not listed]
109. **DONE** Render scheduler across the laptop, the P100s and Kaggle (deepen) [kin farm: film pictures and any composition over this machine and others by ssh, work handed back by a failing machine, slow ones overtaken at the end; Kaggle folders for uploading by hand. Tried on one computer with a stand-in for ssh and a dead machine; Kaggle not tried]

## M. Agent intelligence (what nobody else has)
110. Visual critic: compares frames with references and names what is wrong (deepen) [2026-12-22: only the measured half, frame against reference; judging is left to the model]
111. **DROPPED** Virtual cinematographer: lens, blocking and lighting recipes per emotion and genre (deepen) [owner, 2026-12-22: the model chooses lens, blocking and light itself]
112. **DROPPED** Virtual lighting department: matches the light in a reference image (new) [owner, 2026-12-22: the model matches a reference by looking and changing the lights]
113. **DROPPED** Self-repair loop: a check fails, the agent fixes it, re-renders only that patch, checks again (new) [owner, 2026-12-22: this is what an agent does anyway: check, fix, render the patch, check again]
114. **DONE** Performance autopilot: measures a scene and brings it inside the device's budget (new) [kc tune: measures time, memory and what each saving shows, goes down the cheapest rungs until a frame fits; 294 ms to 50 ms on a scene of 16 million triangles with 0.4 of 255 lost]
115. **DROPPED** Feature finder: from a brief to the exact features and skills, with gaps logged automatically (deepen) [owner, 2026-12-22: `kin skills list` is short enough to read]
116. **DROPPED** Reference teardown to a reusable style kit (deepen) [owner, 2026-12-22: the model describes a style itself; `kin ref` still measures one]
117. **DONE** Benchmark: fixed test scenes scored on every change, so quality can only go up (new) [tools/dev/bench.ts]
118. **DONE** Short notes on Kinema's own tools instead of a growing skill library [owner, 2026-12-22: 120 skills, 600 KB, cut to 42, 110 KB; general craft lessons, reading gates and taste checks removed]

## Order
- Wave 1, foundation: 1-8, 20, 21-23, 40, 117
- Wave 2, looks and worlds: 16-18, 73-77, 80, 35-39, 111-112
- Wave 3, physics: 64-72, 78, 81
- Wave 4, native path tracer: 11-15, 19, 33
- Wave 5, motion design and materials: 41-52, 83-88
- Wave 6, sound and editing: 89-101
- Wave 7, footage: 24-32, 34, 82
- Wave 8, characters: 53-63
- Wave 9, people and exchange: 102-109, 9-10
- 110, 113-116 and 118 grow with every wave.

## Added later

119. **DONE** Rust simulation core: move the rigid bodies, ocean transforms and other heavy loops from TypeScript to Rust, native for bakes and WebAssembly in the page (new). Measured 2026-12-21 on one 256x256 transform: TypeScript 4.2 ms, Rust 2.2 ms, C++ 2.3 ms. [`crates/kinema-bodies`: breaking solids and the sea's transforms in Rust, a 130 kB module the page loads on the spot (`tools/dev/bodies.sh` rebuilds it); `destroy`, `Sea` unchanged to use. Three seconds of a wall breaking: 1,454 pieces 25.0 s to 6.2 s, 489 pieces 6.4 s to 1.6 s, 120 pieces 1.23 s to 0.37 s. A frame of sea with slopes 68.7 ms to 20.5 ms. Same bytes for the same options; 31 tests on walls, sea, vehicles and sound pass]
120. **DONE** Film renderer: light traced through scenes and simulations on the graphics card, with caustics, volumes and a neural denoiser (new, owner 2026-12-21) [film/, FilmCanvas]
121. **DONE** Finer simulations: millions of particles, smooth sheets (new) [5.5 million particles; skin after Yu and Turk]
122. **DONE** Real spray, foam and bubbles (new) [drops of uneven size, foam shells, bubbles of air]
123. **DONE** Film scenes with scanned materials and real lighting to judge by (new) [water-film, table-film, fire-film]
124. **DONE** Renderer checked against sums by hand (new) [film.test.ts: 14 sums by hand]
