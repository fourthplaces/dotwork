export {
  loadCodeModule,
  mountGuardedBackingComponent,
  renderCodeErrorCard,
  type GuardedBackingHandle,
  type GuardedBackingMountOptions,
} from './backing.ts';
export { createBehaviorRunner } from './behavior.ts';
export {
  guardEnginePlugin,
  loadCustomEnginePlugin,
  type GuardEnginePluginOptions,
} from './engineLoader.ts';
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
