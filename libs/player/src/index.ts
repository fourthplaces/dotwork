// @dotwork/player root entry: the core player, types, layout helpers and container reading.
// Engines are NOT imported here; they load lazily through dynamic `import()` in the player.

export { createPlayer, type DotworkPlayer, type PlayerOptions } from './player.ts';

export {
  type DotworkConfigShape, type AnyDotworkConfig, type DotworkBundleRef, type ConfigOf,
  type PartId, type SceneId, type CueId, type DriverId, type BuiltInDriver,
  type ParamInput, type SlotInput,
  type TypedParams, type TypedRoles, type TypedSlots, type TypedStates, type TypedDrivers,
  type DriverSubscribable, type DriverInput, type TransitionInput,
  type RollMode, type Fit, type CalmSetting, type PreloadPolicy, type ScriptTrustPolicy,
  type RuntimeClass, type Capability, type CueSource, type CueEvent, type PlayerStateEvent,
  DotworkError, type DotworkErrorCode,
  type InterfaceParam, type InterfaceSlot, type InterfaceLayer, type PlayerInterface,
  type RollResult, type PlayerSnapshot, type RenderedFrame, type CaptureOptions,
  type DotworkBundleJson, type LoadedDotwork, type PublishedBundle, type RenderDocument, type RenderPlan,
} from './types.ts';

export {
  openBytes, openSync, openDotwork, posterOf,
  loadingPlan, keysFor,
  type LoadingPlan, type OpenOptions, type PosterInfo,
} from './container.ts';

export {
  engineKind, requiredCapabilities, bundleProblems, resolveInterface,
  toPublished, fromPublished, slotAssets, normalizeColor, guardValue,
} from './bundle.ts';

export { parseAspect, containerStyle, posterStyle, fitBox, backingSize, mmPerPx, applyStyle } from './layout.ts';

export { Timeline, crossedCues, MAX_STEP_SECS } from './clock.ts';

export {
  ScrollSpring, resolveCssColor, isCssVarColor, measureScrollProgress, bindScrollDriver,
  type ScrollBindOptions, type ScrollDriverSink,
} from './scroll.ts';
