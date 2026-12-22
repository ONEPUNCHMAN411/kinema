/** Subpath `@kinema/compose/three`: the three.js track. */

export {
  applySceneSpec,
  parseSceneSpec,
  sceneSpecProblems,
  skyColor,
  sunPosition,
  EXPOSURE_RANGE,
  MIN_KEY_INTENSITY,
  MIN_SUN_ELEVATION_DEG,
  type AppliedScene,
  type SceneCamera,
  type SceneFill,
  type SceneSky,
  type SceneSpec,
  type SceneSun,
} from './sceneSpec.ts';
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
  useTypeface,
  loadTypeface,
  useTexture,
  loadTexture,
  fitTextureSize,
  TEXTURE_SIDE_CAP,
  type TextureKind,
  type TextureOptions,
  type AssetCache,
  type StudioLighting,
  type StudioLightingOptions,
} from './studio.ts';
export {
  CineCanvas,
  type CineCanvasProps,
  type CineContext,
  type CineLens,
  type CinePost,
} from './CineCanvas.tsx';
export { dampedTrack, type DampOptions } from './damp.ts';
export { droneRig, monotoneCubic, type DronePose, type DroneKey, type DroneSpec } from './drone.ts';
export {
  extrudedText,
  glyphShapes,
  layoutText,
  type ExtrudedText,
  type ExtrudedTextOptions,
  type LaidGlyph,
  type TextLayout,
  type TextLayoutOptions,
  type TypefaceData,
  type TypefaceGlyph,
} from './text3d.ts';
export { buildCity, NEON_NIGHT, type City, type CityOptions, type CityPalette, type Tower } from './city.ts';
export { fireball, embers, shockwave, blastLight, type Fireball, type FireballOptions, type Embers, type EmberOptions, type Shockwave, type ShockwaveOptions } from './vfx.ts';
export { PathCanvas, type PathCanvasProps, type PathContext, type PathPost } from './PathCanvas.tsx';
export { buildCityPathTraced, type PathCity, type PathCityOptions } from './cityPath.ts';
export { cityLayout } from './city.ts';
export {
  Finisher,
  FINISH_DEFAULTS,
  FINISH_PRESETS,
  resolveFinish,
  kelvinToRgb,
  agxTone,
  glitchBurst,
  tileUv,
  warpUv,
  vignetteStopsFactor,
  kneeCompress,
  letterboxRect,
  whiteBalanceGains,
  gateWeaveOffset,
  breathFactor,
  beatsFromHear,
  beatEnvelope,
  beatShake,
  lightOnScreen,
  parseCubeLut,
  identityLut,
  sampleLut,
  type CubeLut,
  type FinishLight,
  type FinishSettings,
} from './finish.ts';
export {
  fovFromFocal,
  focalFromFov,
  usedSensorHeight,
  applyPhysicalCamera,
  lensFromPhysical,
  ev100,
  exposureFromPhysical,
  blenderCamera,
  applyToPathCamera,
  type PhysicalCameraSpec,
} from './physicalCamera.ts';
export { applyWear, bakeSurfaceMasks, edgeMask, aoMask, creaseEdges, hemisphereDirections, type WearOptions } from './surface.ts';
export { setTier, measureCoverage, countTriangles, tierBudgetProblems, TIER_BUDGETS, BACKGROUND_MAX_SHARE, type AssetTier, type CoverageObject } from './tier.ts';
export { applyDamage, damageAt, makeDebris, makeDebrisGroup, scorchDecalTexture, DAMAGE_RANK, type DamageState, type DamageOptions, type DamageLedger, type LedgerEntry, type Impact } from './damage.ts';
export { motionTrail, trailPoints, ghosts, removeGuides, type TrailOptions, type GhostOptions } from './trail.ts';
export { ParticleSystem, particlePoints, softSprite, volumeLight, curlNoise, noise3, pointsFromImage, formGrid, type ParticleSpec, type ParticleState, type EmitterShape, type PointsLook, type VolumeLightOptions } from './particles.ts';
export { vatFromBuffer, loadVat, type Vat, type VatMeta } from './vat.ts';
export { tagVfx, groupVfx, vfxInventory, type VfxLayer, type VfxGroup } from './vfxLayers.ts';
export { beam, type BeamOptions, type Beam } from './beam.ts';
export { planet, type PlanetOptions, type Planet } from './planet.ts';
export { PyroSim, pyroVolume, type PyroSpec, type PyroSource, type PyroLook } from './pyro.ts';
export { depthPlate, plateDepth, type Plate, type PlateDepth } from './plate.ts';
export { ringAlpha, ringMaskCss, ringMatte, lightLeak, voronoiCells, polygonArea, shatter, goboTexture, applyGobo, parseIes, iesAt, iesTexture, applyIes, type RingOptions, type LeakOptions, type ShatterOptions, type GoboPattern, type IesProfile } from './skillTools.ts';
export { greeble, type GreebleOptions } from './greeble.ts';
export { navLights, type NavLights, type NavLightOptions } from './navLights.ts';
export { decals, decalAtlas, type DecalKind, type DecalOptions } from './decals.ts';
export { lodReady, simplifyGeometry, buildLod, triangles, type LodOptions } from './lod.ts';
export { csg, cutHatches, type CsgOp, type HatchOptions } from './booleans.ts';
export { recordedShake, applyShake, shakeNames, shakeEnvelope, type ShakeName, type ShakeOptions } from './cameraShake.ts';
export { applySculpture, rakingLight, rakingDirection, sculptureMasks, SCULPTURE_PRESETS, type SculptureLook, type SculpturePreset, type SculptureOptions, type RakingLight, type RakingLightOptions } from './sculpture.ts';
export { bakeDrape, applyDrape, refineMesh, balloonGeometry, bakeStrands, strandMesh, applyStrands, weldGeometry, framePositions, simInventory, bakeHash, FABRICS, type Fabric, type FabricName, type Collider, type WindOptions, type SimOptions, type DrapeOptions, type StrandOptions, type SimBake, type SimRecord, type DrapeMesh } from './drape.ts';
export { lightningBolt, strikeIntensity, strikeIndex, seededRandom, Lightning, EnergyPath, glyphOutlines, ringPath, type BoltOptions, type BoltChannel, type StrikeOptions, type LightningOptions, type EnergyOptions } from './energy.ts';
export { Plexus, type PlexusOptions } from './plexus.ts';
export { applyToon, addOutlines, toonGradient } from './toon.ts';
export { Figure, twoBoneIK, jointFolds, figureInventory, type ActionStrip, type FigureOptions, type FigureRecord } from './figure.ts';
export { material, materialNames, measuredOf, loadSurface, loadMaterialX, readMaterialX, fromMaterialX, toMaterialX, type MaterialOptions, type SurfaceOptions } from './materials.ts';
export { FourLegs, type Gait, type FourLegsOptions, type AlongOptions } from './fourlegs.ts';
export { soften, type Soft, type SoftOptions } from './soft.ts';
export { herd, flock, type Walker, type Scare, type Herd, type Flock } from './herd.ts';
export { fall, weigh, floorAt, boxAt, type Solid as FallSolid, type FallOptions } from './ragdoll.ts';
export { readMotions, packMotions, follow, route, type Path, type FollowOptions } from './library.ts';
export { Motion, readBvh, fromFootage, readFilmed, filmedFace, filmedEyes, joined, layer, put, legOf, handTurns, bodyTurns, boneName, type Filmed, type Piece, type Moment } from './motion.ts';
export { readLips, lipsAt, addFaces, blinks, gestures, type Lips } from './talk.ts';
export { reach, limit, hingeOf, centreOfMass, type Goal, type ReachOptions } from './reach.ts';
export { Human, readHuman, twistOf, type FaceShapes, type HairSet } from './human.ts';
export { bakeCrowd, walkSpeedOf, CrowdView, type CrowdGraph, type CrowdOptions, type CrowdBake, type CrowdViewOptions } from './crowd.ts';
export { softShadow } from './CineCanvas.tsx';
export {
  candelaFromLumens,
  spotCandelaFromLumens,
  lightColorFromKelvin,
  physicalPointLight,
  physicalSpotLight,
  physicalDirectionalLight,
  emissiveNits,
  blenderLight,
  type PhysicalLightOptions,
  type PhysicalSpotOptions,
  type BlenderLightSpec,
} from './lights.ts';
export {
  transmissionGlass,
  applySpecularAA,
  reflectiveFloor,
  causticSample,
  causticsTexture,
  contactShadowPlane,
  countFireflies,
  applyLookSuggestion,
  type TransmissionGlassOptions,
  type SpecularAAOptions,
  type ReflectiveFloorOptions,
  type ReflectiveFloor,
  type FireflyReport,
  type LookMatchSuggestion,
} from './realism.ts';
export {
  mographRng,
  cloneLayout,
  buildInstancedClones,
  checkCloneBudget,
  evalField,
  applyField,
  plainEffector,
  randomEffector,
  pushApartEffector,
  inheritanceEffector,
  deformGeometry,
  signals,
  motionPreset,
  type CloneTransform,
  type ClonerSpec,
  type FieldBlend,
  type FieldSpec,
} from './mograph.ts';
export {
  valueNoise2,
  fbm2,
  ridged2,
  generateTerrain,
  thermalErode,
  addMoonCraters,
  slopeMask,
  scatterRocks,
  terrainMesh,
  gerstnerSample,
  catenaryPoints,
  solarPosition,
  sharedWind,
  type Heightfield,
  type GerstnerWave,
} from './world.ts';
export {
  focusPull,
  checkScreenDirection,
  computeScopes,
  type FocusPullSpec,
  type ScreenDirectionShot,
  type ScreenDirectionFinding,
  type ScopeReport,
} from './cinema.ts';
export {
  SHIP_HANDLING,
  bakeFlightPath,
  formationMember,
  checkFlightToy,
  type ShipClass,
  type ShipHandling,
  type FlightPose,
  type FlightPathOptions,
  type FlightFinding,
} from './flight.ts';
export {
  SPLAT_EXTENSIONS,
  isSplatPath,
  checkSplatLicence,
  createSplatMesh,
  attachSparkRenderer,
  SparkRenderer,
  SplatMesh,
  getSplatFileType,
  type SplatScope,
  type SplatAssetRecord,
  type SplatPlacementOptions,
} from './splats.ts';

export { airTransmittance, skyLight, sunDirection, type CloudState, type SkyLight, type SkyQuality, type SkyState } from './sky.ts';
export { asteroidField, asteroidGeometry, blackHole, gasGiant, GIANT_PALETTES, nebula, ringSystem, starSky, type AsteroidOptions, type BlackHoleOptions, type GiantOptions, type NebulaOptions, type RingOptions3D, type Rings, type StarOptions } from './space.ts';
export { BIOMES, forest, grassField, groundPlant, scatter, tree, undergrowth, type ForestOptions, type GrassOptions, type Plant, type ScatterOptions, type ScatterRule, type Season, type Species, type Spot, type TreeOptions, type PlantWind } from './plants.ts';
export { brokenMesh, chips, destroy, dust, fracture, SOLIDS, type Blast, type BrokenLook, type DestroyBake, type DestroyOptions, type Fracture, type FractureOptions, type Mover, type SimEvent, type Solid, type SolidMaterial } from './destruct.ts';
export { inverseFft, jonswap, ocean, Sea, skyEnvironment, type Ocean, type OceanOptions, type SeaState, type SkyEnvironment } from './ocean.ts';
export { dimming, dropsLarger, fallSpeed, weather, wetMaterial, type Weather, type WeatherKind, type WeatherOptions } from './weather.ts';
export { bounceLight, type BounceLight, type BounceOptions } from './bounce.ts';
export { sunLight, sunZones, type SunOptions } from './sun.ts';
export { gobo, goboImage, lamp, linkLights, panelLight, readIes, type Gobo, type GoboName, type LampProfile, type LampOptions, type LightLink, type PanelOptions } from './lightkit.ts';
export { apertureAt, bend, breathing, fromLensfun, LENSES, overscan, unbend, type Glass, type LensLook, type LensName } from './glass.ts';
export { grains, liquid, meshForm, readSimFrame, simCache, simCore, simLive, softBody, thinGlass, type GrainLook, type GrainObject, type SoftObject, type LiquidLook, type LiquidObject, type SimFrame, type SimSource } from './sim.ts';
export { gas, glowing, type GasLook, type GasObject, type VolumeLayer } from './volume.ts';
export { FilmCanvas, type FilmCanvasProps } from './film/FilmCanvas.tsx';
export { FilmTracer, type FilmHint, type FilmPicture } from './film/film.ts';
export { attachCar, drive, dustSpec, tyreMarks, type CarPose, type CarSpec, type DriveRun, type DriveSpec } from './vehicle.ts';
export { between, country, distance, fit, geoPath, globeLand, globeRoute, graticule, greatCircle, onGlobe, projection, readGeo, world, type Lon, type Projection, type ProjectionName, type Shape as GeoShape } from '../motion/geo.ts';
export * from './land.ts';
export { chart3d, label3d, niceTicks, shortNumber, type Chart3D, type ChartSpec } from '../motion/chart3d.ts';
export { footageCamera, readFootageCamera, type FootageCamera } from './footage.ts';
export { UsdStage, loadModel, type StageOptions } from './usd.ts';
export { loadAlembic, readAlembic, type AlembicCache } from './alembic.ts';
export { loadUsd, readUsd, type UsdScene } from './usdread.ts';
export * from './town.ts';
export { car, type CarKind, type CarParts } from './cars.ts';
export { cloud, cloudData, type CloudShape } from './cloud.ts';
