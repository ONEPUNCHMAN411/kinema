/**
 * @kinema/compose: a clean-room React composition runtime with a deterministic renderer.
 *
 * Determinism contract: a composition is a pure function of (props, frame). Time comes only
 * from useFrame()/useVideoConfig(); randomness only from random(seed). See README.md.
 */

export { Composition, type CompositionProps } from './components/Composition.tsx';
export { Sequence, Series, type SequenceProps, type SeriesSequenceProps } from './components/Sequence.tsx';
export { TimeRemap, SpeedContext, useSpeed, speedAt, remapTime, type SpeedKey, type TimeRemapProps } from './components/TimeRemap.tsx';
export { Fill, Stack, type FillProps, type StackProps } from './components/layout.tsx';
export { Audio, type AudioProps } from './components/Audio.tsx';
export { Img, Video, setVideoFrameExtractor, type ImgProps, type VideoProps, type VideoFrameExtractor } from './components/media.tsx';
export { useLoaded } from './async/useLoaded.ts';
export { asFailure, delayRender, continueRender, failRender, type DelayHandle, type DelayRenderOptions } from './async/delay.ts';
export { useFrame, useVideoConfig, useTimeline, type VideoConfig, type TimelineInfo } from './context.ts';
export { interpolate, interpolateRound, progress, type InterpolateOptions, type ExtrapolateType } from './math/interpolate.ts';
export { spring, measureSpring, resolveSpringConfig, type SpringConfig, type SpringOptions } from './math/spring.ts';
export { stagger, type StaggerOptions, type StaggerFrom } from './math/stagger.ts';
export { random, randomBetween, randomInt, randomPick, createRandom } from './math/random.ts';
export { Easing, cubicBezier, bezier, type EasingFunction, type EasingName } from './math/easing.ts';
export {
  KinemaComposeError,
  isKinemaComposeError,
  toErrorJSON,
  type KinemaComposeErrorCode,
  type KinemaErrorJSON,
} from './errors.ts';
export { declareCuts, type DeclaredCut } from './runtime/motion.ts';
export { VERSION, TOOL_NAME } from './version.ts';
export { Track, track, type Key, type Interp, type Extrap, type TrackOptions } from './anim/track.ts';
export { QuatTrack, unwrapEuler, maxEulerStep, type QuatKey } from './anim/rotation.ts';
export * from './anim/modifiers.ts';
export { reduceKeys, checkMotion, keysOf, type MotionFinding, type MotionCheckOptions } from './anim/analyze.ts';
export { motionPath, layered, placeClip, type PathKey, type MotionPath, type Layer, type ClipPlacement } from './anim/path.ts';
export { sampleCurve, curveSummary, curveTable, curveGraphSvg, showCurves, tracksFromKeyFile, type CurveSamples, type KeyFile, type TrackSpec, type GraphOptions } from './anim/graph.ts';
export { FEELS, feelKeys, feelTrack, type Feel, type FeelSpec } from './anim/feel.ts';
export { driver, aimAt, followPath, parentTo, limitDistance, inertialBounce } from './anim/constraints.ts';
export * from './path/ops.ts';
export * from './captions/captions.ts';
export { Captions } from './captions/Captions.tsx';
export * from './edit/index.ts';
export { morph, textPath, type MorphOptions } from './motion/morph.ts';
export { bend, gridWarp, puppet, warpPath, type Pin, type Warp } from './motion/warp.ts';
export { WarpedImage } from './motion/WarpedImage.tsx';
export { AnimatedText, chosen, type AnimatedTextProps, type TextAnimator, type TextRange, type TextUnit } from './motion/AnimatedText.tsx';
export { Lottie, lottieGaps, lottieValue, toLottie, type LottieLayer } from './motion/lottie.tsx';
export { Layers, type LayerPose, type LayersProps } from './motion/Layers.tsx';
export { readPsd, splitSvg, type ArtLayer, type Psd } from './motion/psd.ts';
export { readTable, type Row } from './motion/table.ts';
export * from './motion/ui.tsx';
