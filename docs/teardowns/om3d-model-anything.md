# Teardown evidence: "How to 3D Model Anything in 5 Minutes" (On Mars 3D)

- Source: https://www.youtube.com/watch?v=p5N5oikFWE8 (340 s, 1920x1080 at 60 fps). Fetched 2026-11-26 on the
  X99 server into `~/teardown/om3d/` (video, auto-captions, info JSON). Nothing kept on the PC.
- Method: English auto-captions collapsed to 155 timestamped lines; contact sheets at 1 frame per 4 s over the
  whole video; a second pass at 1 frame per second over 2:08-3:38 (the demos); native-resolution crops of the
  tool panels at 2:39, 2:40, 2:46. Skills: `crates/kinema-taste/assets/skills/video-teardown-3.json`.
- What the video is: a narrated workflow overview, not a step-by-step tutorial. The demo is a long-barrel
  revolver in Blender (low-poly game asset), plus a car shown at the polish step. The numbers below are the
  ones readable on screen; the narration gives order and reasons, not values.
- 4:00-5:40 is course promotion and student work; nothing there is used.

## Narration (order and reasons)

| Time | Said (paraphrase) |
| --- | --- |
| 0:23-0:35 | Beginners jump into details early (edge loops, bevels, making it look good), then the model falls apart and is reworked. It is a workflow problem. |
| 0:37-0:48 | The order: reference, context, primary/secondary/tertiary forms, blockout, refine, detail, polish. |
| 0:52-1:10 | Reference need not be blueprints but must be grounded in reality, even for sci-fi or stylised. Study how things are built, how materials break up, where edges are sharp versus soft. |
| 1:10-1:46 | Context: real-time game, cinematic render, animation or 3D print. It decides how clean the topology must be, how dense the mesh is, and which tools to use. "How does my topology look?" has no answer without it. |
| 1:46-2:08 | Primary = big shapes, secondary supports them, tertiary = small details. Jumping to small details means adjusting and breaking things over and over. |
| 2:08-2:35 | Blockout is the most important step, the 3D blueprint. Primary forms only: no bevels, no small details, only proportions and silhouette. Wrong proportions here cannot be fixed by detail later. Any tool that gets there fastest: poly, curves/NURBS, sculpt, CAD. |
| 2:35-2:52 | Refine: secondary forms, cut in larger features, adjust transitions. Start thinking about topology, set things up so you are not fighting them later; still focused on form. |
| 2:52-3:19 | Detail: bevels, support edges, smaller features. Separate form from topology: form first, then topology, because topology drives shading and how clean it looks. |
| 3:19-3:45 | Polish and look development: validate in context, the way it will be used. Check shading, test materials, quick render and viewport passes, look for artifacts or pinching, before it moves down the pipeline. |

## Frames

| Time | Seen |
| --- | --- |
| 1:00 | Card: "Don't just study the shape. Study materials, edges, and how things are built. Look at where surfaces break, soften, and connect." Revolver and helmet with three photo references each. |
| 1:36 | Card "Topology: how clean?"; then a sculpted mask beside its retopologised versions. |
| 1:48 | "Primary forms: main body and major shapes, anything that defines the overall silhouette" over a grey car body with no panel lines. |
| 1:52 | "Secondary forms: refine proportions, transitions, and supporting shapes"; inset "Before" shows the wheel arch without the flare. |
| 1:56 | "Tertiary forms: surface information that adds realism and finish": badge, lamp and vent details called out. |
| 2:04 | "Plan the model before you build it": helmet blockout, refined, wireframe; revolver blockout to detail; blockout sculpt to refined sculpt. |
| 2:13-2:16 | Blender, side reference image on a plane behind the model. The grip is a flat strip: Extrude Region and Move along the reference outline. |
| 2:17-2:22 | Grip strip extruded edge by edge (Extrude panel), then Loop Cut and Slide (1 cut, smoothness 0) to add a bend. Outliner: many separate objects (Cube, Cube.001, Cylinder, Plane.001...). Flat grey solid shading, no bevels anywhere. |
| 2:23-2:26 | Barrel as a box: faces extruded through the frame; Resize with Mirror Editing on (scale X 0.654) in back orthographic over the front reference. |
| 2:29-2:34 | The same stage in other tools: Blender, a CAD package, a sculpting package, a gear on a CAD canvas. |
| 2:39 | Refine. Cylinder (object "Cylinder.36seg") with an Array modifier: Fit Type Fixed Count, Count 6, Relative Offset off, Object Offset on, Object "Empty.005" (a rotated empty, so the six copies go round). |
| 2:40 | Boolean modifier ("BTool_Cylinder..."): Difference, Operand Type Object, Object "Cylinder.36...", Solver Exact. Result: six chambers cut in the drum. Outliner also has "Cylinder.72", "cylinder_hole" objects. |
| 2:41-2:44 | Inset Faces on the barrel side: Boundary on, Offset Even on, Thickness 0.25 cm, then 0.35 cm on a second panel; the inset faces are pushed in as a recess. |
| 2:46-2:48 | Bevel (edges): Width Type Offset, Width 0.11053 cm, Segments 1, Shape 0.500, Material Index -1, Harden Normals off, Clamp Overlap off, Loop Slide on, Miter Outer Sharp, Inner Sharp, Intersection Type Grid Fill, Face Strength None, Profile Superellipse. Applied to the long barrel edges. |
| 2:49 | Edge menu open (Bevel Edges, Bridge Edge Loops, Subdivide, Edge Slide, Mark Sharp...). |
| 2:55-2:58 | Detail card: "Like the screws or rifling here" with arrows to screw heads on the barrel and rifling at the muzzle. Side-by-side: blocked/refined revolver versus detailed. |
| 3:03-3:07 | Card "Important note: the revolver was made as a low poly model with tris, not a sub-d model". Edge Slide (factor 0.154, Clamp and Correct UVs on) moving a vertex where the round drum meets the flat frame; triangles fan into the curve. |
| 3:07-3:10 | Vertex Slide on a cut-out on a curved part (the chamber webs): the loop is slid to meet the hole boundary, leaving tris, not a quad grid. |
| 3:11-3:18 | The finished low-poly revolver in a glossy red viewport material, turned and orbited: the highlight runs along every chamfer. |
| 3:24-3:27 | Car: matte grey solid shading, then the same view switched to a glossy red; the panel gaps and vents show in the reflections. |
| 3:29-3:30 | Close-up of the red car bonnet: the highlight bends over the vent and panel lines. |
| 3:31-3:36 | Revolver in material preview under a blurred outdoor HDRI with chrome and diffuse spheres; the node editor builds the material from texture maps. |
| 3:37-3:40 | A camera, one area light (seen as a triangle) and a curved backdrop around the revolver; then the final render on a red backdrop. |

## Not readable or not shown

- No polygon counts for the final revolver. The 1080p frames do not show the statistics overlay clearly enough.
- The segment counts are known only from object names (36seg, 72seg), not from the add-cylinder panel.
- The glossy red viewport colour, roughness and the HDRI used are not shown in any panel.
