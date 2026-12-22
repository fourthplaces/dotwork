/**
 * @dotwork/pc-dom — Zero-React, zero-dependency Direct-DOM runtime for Paperclip (`pc-dom` v0.2).
 *
 * Provides:
 * - SVG-namespace-safe `<template>` caching (`tpl`) + O(1) `first()`/`next()` tree walks
 * - Comment-anchor `SlotHandle` with automatic `.pc` default fallback restoration
 * - `safeUrl` sink sanitizer + `faultBoundary` + `MountedTarget` registry
 * - Top-down coalesced mount-tree flush scheduler (eliminates mid-drain tearing & zombie children)
 * - Keyed LIS reconciler (`reconcileKeyed`) with 1 Shadow-DOM-safe delegated listener per list
 * - Pooled virtual list (`reconcileVirtual`) for 10k+ flattened rows
 * - 4 UX Craft Primitives: exit-animation-aware unmount, IME-safe `bindInput` (`commit`/`cancel` +
 *   `autofocus` + `<select>` post-flush sync), global top-layer dismiss & focus stack, and
 *   viewport-safe popover clamp + `scrollIntoViewNearest`.
 */

export {
  adaptBackingComponent,
  createLiveSlotProjector,
  createSlotProjector,
  createTargetRegistry,
  mountTarget,
  registerTargetAdapter,
  setControlDisabled,
  type LiveSlotChild,
  type LiveSlotFactory,
  type LiveSlotProjector,
  type MountedTargetHandle,
  type MountedTargetSpec,
  type PcDomCreateOptions,
  type PcDomHandle,
  type RenderMode,
  type SlotHandle,
  type SurfaceCue,
  type SurfaceDriverHandle,
  type TargetAdapterFamily,
  type TargetAdapterFn,
  type TargetMountDiagnostic,
  type TargetMountStatus,
  type TargetRegistry,
  type TargetTokenBinding,
  type UiAdapterHandle,
} from "./targets.ts";

export {
  createSlot,
  faultBoundary,
  first,
  next,
  safeUrl,
  tpl,
  tplFrag,
  type UrlDestination,
} from "./slots.ts";

export {
  createScheduler,
  type FlushScheduler,
  type MountTask,
  type PostFlushHook,
} from "./scheduler.ts";

export {
  reconcileKeyed,
  type DelegateSpec,
  type KeyedListHandle,
  type KeyedListOptions,
  type RowSignalSpec,
} from "./keyedList.ts";

export {
  pcmCreateVirtualList,
  reconcileVirtual,
  type PcmDomVirtualChild,
  type PcmDomVirtualList,
  type PcmDomVirtualListOptions,
  type VirtualListHandle,
  type VirtualListOptions,
  type VirtualWindowSource,
} from "./virtualList.ts";

export {
  createWasmContextBridge,
  type WasmContextBridge,
  type WasmCoreLike,
  type WasmDirtySignal,
  type WasmStepResult,
  type WasmViewSpec,
} from "./wasmBridge.ts";

export {
  bindInput,
  focusAutofocus,
  positionPopover,
  pushTopLayer,
  scrollIntoViewNearest,
  unmountWithExit,
  type BindInputOptions,
  type BoundInputHandle,
} from "./interaction.ts";

export {
  createPcmDomRuntime,
  mountPcmPanel,
  pcmApplyTransforms,
  pcmAsCollection,
  pcmCheckedKey,
  pcmClearSlot,
  pcmCommitSlot,
  pcmCommitSlotList,
  pcmCreateDomComp,
  pcmCreateDomExtern,
  pcmDiscriminant,
  pcmFocusAutofocus,
  pcmGetPath,
  pcmIsSelected,
  pcmReadPayloadField,
  pcmSafeUrl,
  pcmScrollNearest,
  type PcmDomComponentFactory,
  type PcmDomExternFactory,
  type PcmDomExternHandle,
  type PcmDomExternHandleLike,
  type PcmDomFlushTask,
  type PcmDomHandle,
  type PcmDomPostHook,
  type PcmDomRuntime,
  type PcmDomRuntimeLike,
  type PcmDomScheduler,
  type PcmDomSlot,
  type PcmMachineCtxLike,
  type PcmPanelMountOptions,
  type PcmTransformFn,
  type PcmTransformRegistry,
} from "./pcmRuntime.ts";

export {
  pcmCreateScrollport,
  type PcmDomScrollport,
  type PcmDomScrollportOptions,
  type PcmDomScrollportSyncInput,
} from "./scrollport.ts";
