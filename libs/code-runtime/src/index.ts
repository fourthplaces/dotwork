export {
  loadCodeModule,
  mountGuardedBackingComponent,
  parseErrorLocation,
  renderCodeErrorCard,
  type GuardedBackingHandle,
  type GuardedBackingMountOptions,
} from './backing.ts';
export { createBehaviorRunner } from './behavior.ts';
export {
  buildWebEngineScene,
  defineWebEngine,
  type SnapshotCapableHost,
  type WebEngineFrameContext,
  type WebEngineNode,
  type WebEnginePointerEvent,
  type WebEngineScene,
  type WebEngineSpec,
} from './defineWebEngine.ts';
export {
  captureEngineSnapshot,
  guardEnginePlugin,
  installGlobalEngineKit,
  loadCustomEnginePlugin,
  restoreEngineSnapshot,
  type GuardEnginePluginOptions,
} from './engineLoader.ts';
export {
  compileSchemaToControls,
  createSchemaPcStyleSchema,
  generateEngineDts,
  getElementTag,
  getSchemaTargetId,
  synthesizeAiManifest,
  type EngineArgSpec,
  type EngineElementSchema,
  type EngineTargetSchema,
  type EngineTriggerSchema,
} from './schemaKit.ts';
export type {
  ActorHitRect,
  ActorTransform,
  BackingComponentContext,
  BackingComponentInstance,
  BackingComponentModule,
  BehaviorCommand,
  BehaviorInput,
  BehaviorRunner,
  BehaviorWorld,
  CodeBoxRect,
  CodeRuntimeError,
  RenderMode,
} from './types.ts';
