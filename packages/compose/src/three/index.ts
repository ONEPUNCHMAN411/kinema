/** Subpath `@kinema/compose/three`: the three.js track. */

export { ThreeCanvas, type ThreeCanvasProps, type ThreeCameraSpec, type ThreeFrameContext } from './ThreeCanvas.tsx';
export { addLitCube, LIT_CUBE_CAMERA } from './testScene.ts';
export {
  cameraPath,
  kinematics,
  progressAt,
  rigAt,
  validateRig,
  type CameraPath,
  type Kinematics,
  type RigConfig,
  type RigPose,
  type TimeProfile,
  type Vec3,
} from './rig.ts';
export { accumulateSubframe, apertureOffsets, resolveAverage, subframeTimes } from './shutter.ts';
export {
  assetUrl,
  createAssetCache,
  loadGltf,
  loadHdr,
  normaliseModel,
  shadowCatcher,
  studioLighting,
  useGltf,
  useHdr,
  type AssetCache,
  type StudioLighting,
  type StudioLightingOptions,
} from './studio.ts';
