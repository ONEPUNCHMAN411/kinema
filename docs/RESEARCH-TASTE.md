# Why agents get motion and taste wrong

Research notes behind the `depth` skill pack. This is a review of published studies, design-system
guidance and practitioner analysis, not a controlled trial of Kinema output. The aim is narrower
than "what is good taste": it is to name the failure mechanisms an agent can actually act on, and
to keep the new skills from restating the first eighteen.

The short version:

- Motion failures are mostly **missing constraints**: weight, contact, one motivated move, a hold,
  and continuity between shots. Models approximate motion statistically and have no body, so the
  average is smooth, weightless and always moving.
- Taste failures are mostly **missing judgement**: a standard, stakes, negative references and
  consequences. Models reproduce the centre of their training distribution, which is polished
  commercial imagery, and cannot see the result as a viewer does.
- Colour, 3D motion and 3D assets fail for **pipeline and craft** reasons that are separable from
  palette and staging: transform order, scale, contact, texel density, norms.
- Asset collection fails for **rights and quota** reasons as much as fitness: editorial versus
  commercial use, releases, and a shared request budget.

## 1. Why motion reads as generated

The strongest evidence is perceptual rather than technical. A 2026 CHI study disentangled
appearance from motion in AI video and found that participants reported motion artifacts most
often — 69 mentions, especially facial expression, gaze and "robotic or smooth motion" — even
though generated appearance also reduced realism. Videos that kept real motion and replaced only
appearance were often convincing. Motion is where suspicion concentrates ([CHI 2026](https://dl.acm.org/doi/full/10.1145/3772363.3799321)).

The recurring mechanical causes:

1. **No weight.** Models approximate physics statistically, so contact, momentum, fabric lag and
   ground reaction are under-specified. A walk can have the right limb cycle and still slide
   because nothing lands ([Picasso IA](https://blog.picassoia.com/4-reasons-your-ai-video-looks-fake)).
2. **Too much motion in one shot.** Stacked actions and camera moves give the model an unstable
   target; jitter and morphing follow. One dominant motion per shot, with a named anchor, is more
   stable ([Morphic](https://morphic.com/resources/how-to/ai-video-troubleshooting),
   [Creatide](https://creatide.ai/blog/why-ai-video-motion-looks-unnatural-and-how-to-fix-it)).
3. **Unmotivated camera drift.** A slow push on every shot is now a recognizable tell. The test is
   not "does it move?" but "what does the move reveal?" ([Gain](https://gain.video/blog/why-ai-generated-video-looks-like-ai),
   [Overseeros](https://www.overseeros.com/blog/why-ai-videos-look-fake)).
4. **Linear easing and no holds.** Constant-speed spatial movement is the most common generated
   motion failure; physical objects accelerate and settle. Constant motion also prevents the eye
   from landing ([TapVid](https://tapvid.ai/blog/motion-design-principles-ai)).
5. **Continuity drift.** Identity, light direction, style and camera behaviour change between
   shots made independently. The fix is a look and a shot ladder, not a better single clip
   ([Gain](https://gain.video/blog/why-ai-generated-video-looks-like-ai)).

What follows for Kinema: the detectors already catch linear easing, strobing, missing holds and
stagger collapse. `agent-tells` adds the things no detector measures — motivation, contact,
continuity and specificity — and makes each one a question with a frame as evidence.

## 2. Why taste reads as generated

Three separate literatures converge:

- **Aesthetic bias.** A 2026 philosophy paper argues that models encode culturally saturated
  ideals of beauty, polish and symmetry, not a statistical midpoint of reality. Minimal prompting
  tends to produce "algorithmic kitsch" or AI slop, and the bias threatens to homogenize
  production and taste ([Oxford JAAC](https://academic.oup.com/jaac/article/84/2/218/8661496)).
- **Convergence.** Autonomous image-text loops across models and temperatures converge on a small
  set of conventional motifs — lighthouses, cathedrals, palatial interiors — which the authors
  call "visual elevator music" ([ScienceDirect 2026](https://www.sciencedirect.com/science/article/pii/S2666389925002995)).
  A 2026 meta-analysis of 19 studies finds a small but significant homogenization effect in
  human-AI co-creation: individual outputs can improve while collective breadth narrows
  ([ACM 2026](https://dl.acm.org/doi/10.1145/3822301.3822304)).
- **Judgement.** NN/g argues the core design skill in the AI era is critique: defining what good
  looks like, evaluating against evidence, and updating the criteria as failures appear
  ([NN/g](https://www.nngroup.com/articles/ai-era-critique)). The Atlantic puts the same point
  more bluntly: models can mimic style but cannot originate it with intentionality
  ([The Atlantic](https://www.theatlantic.com/technology/archive/2025/06/good-taste-ai/683101)).
  A 2026 benchmark of professional creative judgement finds technical correctness converges
  across models while taste-driven dimensions diverge, and disagreement there is legitimate
  ([HCB](https://arxiv.org/html/2606.30561v1)).

The mechanisms an agent can counter:

| Mechanism | What it produces | Countermeasure |
| --- | --- | --- |
| Distributional average | polished, familiar, interchangeable | a specific reference with an extraction and a reject |
| No stakes | decoration with nothing at risk | name what the viewer loses by looking away |
| No consequence | taste never tested | predict the reaction, compare after delivery |
| Effort bias | more detail instead of one decision | subtract; finish one thing |
| No corrective feedback | the model cannot see the frame as a viewer | freeze frames, blind pairs, evidence |
| Kitsch bias | gloss, saturation, symmetry | allow one rough, quiet or asymmetric thing |

This is why the new `taste-calibration` skill is not another critique rubric. `critique` scores a
finished piece. `taste-calibration` builds the standard before work: five to seven references with
what to take and what to reject, three anti-references, five binary tests, one risk, one restraint,
and a decision log with a prediction.

## 3. Colour design and the colour pipeline

There are two different problems, and the first layer only covered one.

**Design-side colour** is relational. Simultaneous contrast means an identical swatch changes
appearance on different grounds; the effect was described by Chevreul and demonstrated by Albers
([Cooper Hewitt](https://www.cooperhewitt.org/2012/10/22/dots-dots-dots),
[DePaul](http://facweb.cs.depaul.edu/sgrais/color_context.htm)). A palette must be judged in
place, at the final proportion. The 60-30-10 rule — 60% dominant, 30% secondary, 10% accent — is a
working default for balance, and NN/g recommends limiting a palette to about three colours
([NN/g](https://www.nngroup.com/articles/color-enhance-design)). Cultural meaning varies; one
cross-cultural study found warm/cool, heavy/light and active/passive responses consistent while
specific associations differed, so do not universalise a colour's meaning
([colour emotion study](https://ri.conicet.gov.ar/bitstream/handle/11336/15881/CONICET_Digital_Nro.19450.pdf?sequence=1)).

**Pipeline colour** is transform order. sRGB and Rec.709 share primaries but not transfer
functions; scene-linear Rec.709 is a third thing and looks dark without a view transform
([Maxon OCIO/ACES](https://help.maxon.net/r3d/cinema/en-us/Content/html/Color%2BManagement%2B-%2BOCIO%2BACES.html)).
ACEScg is the linear AP1 working space for CG; ACES2065-1 is interchange. Rec.709 delivery is
legal range 16-235, not 0-255. Grades should be checked on scopes, not only a monitor, and the
vectorscope's skin-tone line is a reference, not a target
([Frame.io](https://blog.frame.io/2023/09/18/when-to-use-color-scopes-and-when-not-to)).
Gamut reduction should preserve hue by reducing chroma in OKLCH; channel clipping shifts hue
([W3C](https://www.w3.org/Graphics/Color/Workshop/slides/talk/lilley)). Graphics are usually
converted display-light and last, because a film transform will change brand colours and small
type ([BBC R&D](https://downloads.bbc.co.uk/rd/pubs/papers/HDR/BBC_HDRTV_HLG_LUT_Production_Guide.pdf)).

Hence `colour-pipeline` is new and `colour-system` stays the palette skill. A palette that passes
contrast can still be destroyed by a double gamma or a LUT applied before the input transform.

## 4. 3D motion: camera, scale and contact

Camera language is mostly a vocabulary of consequences:

- **Rotation versus translation.** A pan or tilt turns the head; a dolly, truck or crane moves it
  through space. Translation creates parallax; a zoom only magnifies and has none
  ([webiano](https://webiano.digital/knowledge-base/video/cinematography/camera-movement)).
- **Motivation.** If the move does not reveal, follow, connect or destabilise, lock off
  ([WONDA](https://wonda.au/resources/camera-movements-and-when-to-use-them)).
- **Speed.** SIGGRAPH's traditional guidance gives about 22 frames for a quick 45-degree pan and
  66 for a casual one at 30 fps — roughly 60 and 20 degrees per second. Faster pans strobe, and
  scene motion blur is the mitigation, not a faster frame rate
  ([SIGGRAPH](https://education.siggraph.org/static/HyperGraph/animation/cameras/traditional_film_camera_techniqu.htm)).
- **Lens.** Wide lenses exaggerate parallax and edge distortion; long lenses compress layers and
  flatter faces. The lens is a directorial choice, not a default.
- **Comfort.** Avoid roll, fast orbits and unmotivated shake. A dolly zoom is a rupture, not a
  transition.

Why 3D renders look cheap is a separate list, and it is rarely polygon count:

- Missing **contact shadows** and implausible shadow penumbra are gatekeeper cues for realism
  ([MDPI review](https://www.mdpi.com/2313-433X/12/3/113)).
- **Scale cues** — texture detail at the wrong size, furniture slightly too large, a doorway too
  narrow — register as uncanny without being identifiable
  ([Kalex](https://www.kalex.studio/blog/why-3d-renders-look-fake-photorealism-fixes)).
- **Perfect cleanliness** and uniform roughness read as CG; micro-variation matters more than
  resolution ([texture notes](https://texture-tiling-notes.neocities.org/blog/why-clean-textures-often-look-fake-in-3d-renders)).
- Even lighting with no deliberate shadow removes weight and depth.

`camera-language` covers direction. `3d-asset-craft` covers the asset side. `3d-stage` remains the
skill for depth with Kinema's layer planes, and is explicit that there is no 3D renderer yet.

## 5. 3D asset creation

The Khronos real-time asset guidelines are the most concrete contract available:

- One unit is one metre; glTF is right-handed, +Y up, front facing +Z; rotations are
  counter-clockwise. Blender is Z-up and must be converted on export.
- Materials are metallic-roughness PBR.
- UVs need contiguous shells, minimal stretching and real-world texel density; tiled UVs need a
  second atlas for AO.
- glTF stores triangles only, and vertices split when normals or UVs differ at a corner
  ([Khronos PDF](https://registry.khronos.org/3DCommerce/AssetCreation/specs/1.0/AssetCreationGuidelines.pdf),
  [guidelines source](https://github.com/KhronosGroup/3DC-Asset-Creation/blob/main/asset-creation-guidelines/RealtimeAssetCreationGuidelines.md)).

Production validation adds gates that are easy to measure: manifold where required, consistent
winding, no duplicate vertices or zero-area faces, no unintended UV overlap, texel-density variance
within tolerance, LODs that preserve silhouette, a functional pivot, applied transforms, and a
re-import test ([GeometryOS](https://geometryos.com/blog/what-production-ready-actually-means-for-3d-assets),
[StraySpark](https://www.strayspark.studio/blog/game-ready-asset-checklist-blender-2026)).
GeometryOS gives one example gate set: fail above 0.5% unintended UV overlap, warn above 12%
texel-density variance, warn above 10 degenerate triangles. Those are thresholds to agree on, not
universal law.

The asset skill's rule is therefore: write the contract before modelling, and prove the file by
re-importing it. An AI multi-view sheet is a concept reference, not geometry truth.

## 6. Asset collection: quota and rights

The quota half was already researched for `asset-collection`: Pexels documents 200 requests/hour
and 20,000/month, Unsplash 50/hour in demo and 1,000/hour in production, and the shared
`kinema-net` governor holds a working budget at 80% with burst 1 ([Pexels](https://www.pexels.com/api/documentation),
[Unsplash](https://unsplash.com/documentation)). The failure mode is not one agent exceeding a
limit; it is several agents each believing they have the whole quota.

The rights half is separate and cannot be averaged away:

- **Editorial versus commercial.** Commercial use needs releases for recognizable people and
  private property; editorial use does not, and editorial assets may not be used in advertising
  or promotion even with an enhanced licence ([Adobe Stock](https://helpx.adobe.com/stock/web/common-questions/usage-licensing.html)).
- **Monetised content is commercial.** A monetised YouTube video needs releases; "editorial" is
  not a synonym for "not an ad" ([Storyblocks](https://www.storyblocks.com/resources/blog/model-and-property-releases-explained)).
- **CC0 is not a rights clearance.** It waives copyright, not publicity, privacy or trademark
  rights; a CC0 clip of an identifiable person still needs a release for an ad
  ([MediaScaleUp](https://mediascaleup.com/post/a-practical-guide-to-stock-footage-and-licensing-video)).
- **AI provenance is a claim, not proof.** Disclosure obligations are real and platform terms
  differ; some libraries refuse AI-generated contributions
  ([AdCP](https://docs.adcontextprotocol.org/docs/creative/provenance),
  [Pond5](https://contributor.pond5.com/getting-started/legal-guidelines/)).

So the collection layer now has two passes: `asset-collection` decides fitness, budget and
provenance; `asset-legal` clears the use, releases and licence evidence. Neither replaces
`asset-direction`, which decides whether an asset belongs in the composition at all.

## 7. What was added, and what it is not

| Existing skill | New skill | Boundary |
| --- | --- | --- |
| `colour-system` | `colour-pipeline` | palette and contrast vs transforms, gamut and delivery |
| `3d-stage` | `camera-language` | depth with layer planes vs directing a camera move |
| `3d-stage` | `3d-asset-craft` | staging a shot vs building and validating a mesh |
| `motion-principles` | `agent-tells` | how motion should work vs why finished work reads generated |
| `critique` | `taste-calibration` | scoring a finished piece vs defining the standard before work |
| `asset-collection` | `asset-legal` | quota, fitness and provenance vs rights, releases and evidence |

Six skills, all in the `depth` pack: `agent-tells`, `taste-calibration`, `colour-pipeline`,
`camera-language`, `3d-asset-craft`, `asset-legal`. Total 24 skills in six packs.

## 8. Limits of this research

- The evidence is mixed: peer-reviewed perception studies, a philosophy paper, a meta-analysis,
  design-system guidance and practitioner posts. It is enough to justify constraints, not to
  claim a universal "AI look".
- The homogenization effect is small in the meta-analysis; the convergence studies use
  image-text loops, not motion design specifically.
- Camera-speed figures are traditional film guidance, not measurements of Kinema output.
- Legal notes are production hygiene, not legal advice; jurisdiction and contract decide.
- Kinema has no 3D renderer or camera object yet. `camera-language` and `3d-asset-craft` are
  written as direction and validation for the layer rig and the future Blender bridge, not as
  claims that those features exist.

## Sources

- [Appearance and Motion Realism in AI Video Generation and Editing (CHI 2026)](https://dl.acm.org/doi/full/10.1145/3772363.3799321)
- [AI and Aesthetic Bias (Journal of Aesthetics and Art Criticism, 2026)](https://academic.oup.com/jaac/article/84/2/218/8661496)
- [Autonomous language-image generation loops converge to generic visual motifs (2026)](https://www.sciencedirect.com/science/article/pii/S2666389925002995)
- [Generative AI Makes Creative Output More Homogeneous (ACM, 2026)](https://dl.acm.org/doi/10.1145/3822301.3822304)
- [NN/g: The Core Skill of Design in the AI Era: Critique](https://www.nngroup.com/articles/ai-era-critique)
- [The Atlantic: The Importance of Taste in the AI Era](https://www.theatlantic.com/technology/archive/2025/06/good-taste-ai/683101)
- [The Human Creativity Benchmark](https://arxiv.org/html/2606.30561v1)
- [Logan Lincoln: Product Taste](https://loganlincoln.com/handbook/taste)
- [Frame.io: Grading by Numbers](https://blog.frame.io/2023/09/18/when-to-use-color-scopes-and-when-not-to)
- [Maxon: OCIO and ACES](https://help.maxon.net/r3d/cinema/en-us/Content/html/Color%2BManagement%2B-%2BOCIO%2BACES.html)
- [W3C: Gamut reduction in OKLab/OKLCH](https://www.w3.org/Graphics/Color/Workshop/slides/talk/lilley)
- [BBC R&D: HLG format conversion](https://downloads.bbc.co.uk/rd/pubs/papers/HDR/BBC_HDRTV_HLG_LUT_Production_Guide.pdf)
- [NN/g: Using Color to Enhance Your Design](https://www.nngroup.com/articles/color-enhance-design)
- [SIGGRAPH: Traditional Film Camera Techniques](https://education.siggraph.org/static/HyperGraph/animation/cameras/traditional_film_camera_techniqu.htm)
- [webiano: Camera movement](https://webiano.digital/knowledge-base/video/cinematography/camera-movement)
- [WONDA: Camera movements and when to use them](https://wonda.au/resources/camera-movements-and-when-to-use-them)
- [MDPI: Perceptual cues underlying photorealism](https://www.mdpi.com/2313-433X/12/3/113)
- [Khronos: Real-time Asset Creation Guidelines](https://registry.khronos.org/3DCommerce/AssetCreation/specs/1.0/AssetCreationGuidelines.pdf)
- [GeometryOS: What production-ready means for 3D assets](https://geometryos.com/blog/what-production-ready-actually-means-for-3d-assets)
- [Adobe Stock: Usage and licensing](https://helpx.adobe.com/stock/web/common-questions/usage-licensing.html)
- [Storyblocks: Model and property releases](https://www.storyblocks.com/resources/blog/model-and-property-releases-explained)
- [Pond5: Legal guidelines](https://contributor.pond5.com/getting-started/legal-guidelines/)
- [Creative Commons: Public domain](https://creativecommons.org/public-domain)
- [Ad Context Protocol: AI provenance and disclosure](https://docs.adcontextprotocol.org/docs/creative/provenance)
