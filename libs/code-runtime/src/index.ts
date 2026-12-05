export {
  loadCodeModule,
  mountGuardedBackingComponent,
  renderCodeErrorCard,
  type GuardedBackingHandle,
  type GuardedBackingMountOptions,
} from './backing.ts';
export { createBehaviorRunner } from './behavior.ts';
export type {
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
