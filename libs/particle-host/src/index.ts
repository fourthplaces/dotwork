// Main entrypoint for @dotwork/particle-host.
// Exposes the pure protocol + geometry + encapsulated production renderer host.

export * from './protocol-entry.ts';
export { createMainStageHost, type MainStageHostOptions } from './mainHost.ts';
export {
  buildPreviewPatchForControl,
  createPortableBrushworkRenderer,
  evaluateBrushworkNativeEligibility,
  formatNativeGapSummary,
  getBrushworkPortableGpuPasses,
  getBrushworkPortableGpuRunnerFactory,
  registerBrushworkPortableGpuRunnerFactory,
  setBrushworkPortableGpuSpec,
  subscribeBrushworkPortableGpuConfig,
  type BrushworkNativeEligibility,
  type BrushworkPortableGpuDrawInput,
  type BrushworkPortableGpuRunnerFactory,
  type BrushworkPortableGpuSession,
  type CreatePortableBrushworkRendererOptions,
  type PortableBrushworkDrawFrameArgs,
  type PortableBrushworkRenderer,
} from './portableStageHost.ts';
export { computeEntityNormRect } from './rectMeasure.ts';
export {
  createParticleBehaviorBridge,
  type BehaviorBridgeCallbacks,
  type BridgeActorHitRect,
  type BridgeActorTransform,
  type BridgeBehaviorCommand,
  type BridgeBehaviorInput,
  type BridgeBehaviorRunner,
  type ParticleBehaviorBridge,
} from './behaviorBridge.ts';
export {
  particleInspectorAdapter,
  inspectSceneSections,
  PARTICLE_TRANSITION_REGISTRY,
  buildParticleTransitionSection,
  buildParticleTransitionManner,
  buildEntityTransitionSection,
  compileBookEntityTransitions,
  resolveNodeTransition,
  translateEntityTransitionChange,
  DEFAULT_PARTICLE_TRANSITION,
  WIND_MODE_OPTIONS,
  RIVER_OPTIONS,
  createParticleTransitionConfig,
  type ParticleTransitionConfig,
  type ParticleTransitionKind,
  type ParticleWindMode,
  type ResolvedNodeTransition,
  type ResolvedPhaseTransition,
} from './inspector.ts';
export {
  describeBookInterface,
  resolveEntityByReference,
  evaluateDriverBindings,
  mergeDriverSpecs,
  resolveCueTransition,
  type DriverBindingMap,
  type EvaluatedDrivers,
  type ResolvedCueTransition,
  type ResolvedEntityMatch,
} from './affordances.ts';
export {
  BRUSHWORK_ENGINE_CAPABILITIES,
  createBrushworkEnginePlugin,
  brushworkEnginePlugin,
} from './enginePlugin.ts';
export {
  buildStoryboardTimeline,
  storyboardTickForProgress,
  STORYBOARD_HOLD_TICKS,
  STORYBOARD_SEGMENT_TICKS,
  STORYBOARD_TRANSITION_SECS,
  type StoryboardTimeline,
} from './storyboard.ts';
export {
  BRUSHWORK_TRANSFORM_COMMAND,
  holdTransformKey,
  asBackplateSize,
  findUniqueBackplate,
  findUniqueVisibleBackplate,
  backplateChildIds,
  asHoldTransform,
  findBookHold,
  mergeHoldTransform,
  applyHoldTransformPreviews,
  buildBrushworkTransformParams,
  createHoldTransformCommitter,
  type BackplateTransform,
  type HoldTransform,
  type SceneOpTransform,
  type TransformTarget,
  type PendingHoldTransform,
  type BrushworkTransformParams,
  type HoldTransformCommit,
} from './transforms.ts';
