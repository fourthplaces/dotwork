import { useCallback, useRef } from 'react';
import {
  createInspectorEngineExtern,
  MetalMount,
  mountDesignPopoverView,
  mountMultiSelectionView,
  mountStatesSectionView,
  mountTransitionSectionView,
  mountTriggersPlaybackView,
  type EntityStatesScope,
  type MultiSelectionItem,
  type PlaybackCueItem,
  type PlaybackDriverItem,
  type PreviewEnvProps,
} from '@dotwork/ui';
import type {
  InspectorControlValue,
  InspectorSection,
  PlaytestStateSnapshot,
  RollMode,
  VariantComboItem,
  VariantItem,
} from '@dotwork/stage-protocol';
import { createMachineGroup, type MachineGroup } from '../machines/runtime.ts';
import {
  createMultiSelectionContext,
  type MultiSelectionContextHandle,
} from '../machines/contexts/multiSelection.gen.ts';
import { multiSelectionPure } from '../machines/contexts/multiSelection.pure.ts';
import {
  createTransitionSectionContext,
  type TransitionSectionContextHandle,
} from '../machines/contexts/transitionSection.gen.ts';
import { transitionSectionPure } from '../machines/contexts/transitionSection.pure.ts';
import {
  createTriggersPlaybackContext,
  type TriggersPlaybackContextHandle,
} from '../machines/contexts/triggersPlayback.gen.ts';
import { triggersPlaybackPure } from '../machines/contexts/triggersPlayback.pure.ts';
import {
  createDesignPopoverContext,
  type DesignPopoverContextHandle,
} from '../machines/contexts/designPopover.gen.ts';
import { designPopoverPure } from '../machines/contexts/designPopover.pure.ts';
import {
  createStatesSectionContext,
  type StatesSectionContextHandle,
} from '../machines/contexts/statesSection.gen.ts';
import { statesSectionPure } from '../machines/contexts/statesSection.pure.ts';

type OnInspectorChange = (
  targetId: string | null,
  controlId: string,
  value: InspectorControlValue,
  coalesceKey?: string,
) => void;

export function MultiSelectionHost(props: {
  items: MultiSelectionItem[];
  hideChat?: boolean;
  duplicateCount: number;
  deleteCount: number;
  skippedCount: number;
  onClear: () => void;
  onSoloSelect: (id: string) => void;
  onRemoveItem: (id: string) => void;
  onAskAi: () => void;
  onDuplicate?: () => void;
  onDelete?: () => void;
}) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const groupRef = useRef<MachineGroup | null>(null);
  const ctxRef = useRef<MultiSelectionContextHandle | null>(null);

  if (!ctxRef.current) {
    const group = createMachineGroup();
    const ctx = createMultiSelectionContext({ pure: multiSelectionPure, group });
    group.bus.subscribe((fact, payload) => {
      const p = propsRef.current;
      const d = (payload ?? {}) as Record<string, unknown>;
      switch (fact) {
        case 'multiSelection/msClearRequested':
          p.onClear();
          break;
        case 'multiSelection/msSoloRequested':
          p.onSoloSelect(String(d.emitId ?? ''));
          break;
        case 'multiSelection/msRemoveRequested':
          p.onRemoveItem(String(d.emitId ?? ''));
          break;
        case 'multiSelection/msAskAiRequested':
          p.onAskAi();
          break;
        case 'multiSelection/msDuplicateRequested':
          p.onDuplicate?.();
          break;
        case 'multiSelection/msDeleteRequested':
          p.onDelete?.();
          break;
      }
    });
    groupRef.current = group;
    ctxRef.current = ctx;
  }

  const sync = useCallback((ctx: MultiSelectionContextHandle) => {
    const p = propsRef.current;
    ctx.in.synced({
      items: p.items,
      hideChat: Boolean(p.hideChat),
      duplicateCount: p.duplicateCount,
      deleteCount: p.deleteCount,
      skippedCount: p.skippedCount,
      canDuplicate: Boolean(p.onDuplicate),
      canDelete: Boolean(p.onDelete),
    });
  }, []);

  const mountFn = useCallback(
    (rootEl: Element, ctx: MultiSelectionContextHandle) => mountMultiSelectionView(rootEl, ctx),
    [],
  );

  return <MetalMount ctx={ctxRef.current} mount={mountFn} onSync={sync} />;
}

export function TransitionSectionHost(props: {
  title?: string;
  summary?: string | null;
  sections: InspectorSection[];
  defaultOpen?: boolean;
  onChange: OnInspectorChange;
}) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const ctxRef = useRef<TransitionSectionContextHandle | null>(null);

  if (!ctxRef.current) {
    ctxRef.current = createTransitionSectionContext({ pure: transitionSectionPure });
  }

  const sync = useCallback((ctx: TransitionSectionContextHandle) => {
    const p = propsRef.current;
    ctx.in.synced({
      title: p.title || 'Transition',
      summary: p.summary ?? null,
      sections: p.sections,
      defaultOpen: Boolean(p.defaultOpen),
    });
  }, []);

  const mountFn = useCallback(
    (rootEl: Element, ctx: TransitionSectionContextHandle) =>
      mountTransitionSectionView(rootEl, ctx, {
        externs: {
          '@dotwork/ui/InspectorEngine': createInspectorEngineExtern(() => ({
            onChange: (...args) => propsRef.current.onChange(...args),
          })),
        },
      }),
    [],
  );

  return <MetalMount ctx={ctxRef.current} mount={mountFn} onSync={sync} />;
}

export function TriggersPlaybackHost(props: {
  stateSections: InspectorSection[];
  drivers: PlaybackDriverItem[];
  cues: PlaybackCueItem[];
  crossingFlash?: boolean;
  flashedCueId?: string | null;
  defaultOpen?: boolean;
  onInspectorChange: OnInspectorChange;
  onDriverChange: (driverId: string, value: number) => void;
  onFireCue: (cueId: string) => void;
}) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const groupRef = useRef<MachineGroup | null>(null);
  const ctxRef = useRef<TriggersPlaybackContextHandle | null>(null);

  if (!ctxRef.current) {
    const group = createMachineGroup();
    const ctx = createTriggersPlaybackContext({ pure: triggersPlaybackPure, group });
    group.bus.subscribe((fact, payload) => {
      const p = propsRef.current;
      const d = (payload ?? {}) as Record<string, unknown>;
      if (fact === 'triggersPlayback/tpDriverChanged') {
        p.onDriverChange(String(d.emitDriverId ?? ''), Number(d.emitDriverValue ?? 0));
      } else if (fact === 'triggersPlayback/tpCueFired') {
        p.onFireCue(String(d.emitCueId ?? ''));
      }
    });
    groupRef.current = group;
    ctxRef.current = ctx;
  }

  const sync = useCallback((ctx: TriggersPlaybackContextHandle) => {
    const p = propsRef.current;
    ctx.in.synced({
      stateSections: p.stateSections,
      drivers: p.drivers,
      cues: p.cues,
      crossingFlash: Boolean(p.crossingFlash),
      flashedCueId: p.flashedCueId ?? null,
      defaultOpen: p.defaultOpen ?? true,
    });
  }, []);

  const mountFn = useCallback(
    (rootEl: Element, ctx: TriggersPlaybackContextHandle) =>
      mountTriggersPlaybackView(rootEl, ctx, {
        externs: {
          '@dotwork/ui/InspectorEngine': createInspectorEngineExtern(() => ({
            onChange: (...args) => propsRef.current.onInspectorChange(...args),
          })),
        },
      }),
    [],
  );

  return <MetalMount ctx={ctxRef.current} mount={mountFn} onSync={sync} />;
}

export function DesignPopoverHost(props: {
  kind: 'explore' | 'transition';
  playtest: PlaytestStateSnapshot | null;
  rollMode: RollMode;
  morphAlpha: number;
  transitionSections: InspectorSection[];
  transitionTitle?: string;
  onClose: () => void;
  onChangeRollMode: (mode: RollMode) => void;
  onRoll: () => void;
  onSweep: (count: number, explore: boolean) => void;
  onPreviewCandidate: (candidateId: string | null) => void;
  onApplyCandidate: (candidateId: string, subset?: string[]) => void;
  onPromoteCandidate: (candidateId: string, label?: string) => void;
  onMorphCandidates: (fromId: string, toId: string, t: number) => void;
  onSaveCurrentVariant: (label?: string) => void;
  onInspectorChange: OnInspectorChange;
}) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const groupRef = useRef<MachineGroup | null>(null);
  const ctxRef = useRef<DesignPopoverContextHandle | null>(null);

  if (!ctxRef.current) {
    const group = createMachineGroup();
    const ctx = createDesignPopoverContext({ pure: designPopoverPure, group });
    group.bus.subscribe((fact, payload) => {
      const p = propsRef.current;
      const d = (payload ?? {}) as Record<string, unknown>;
      switch (fact) {
        case 'designPopover/dpCloseRequested':
          p.onClose();
          break;
        case 'designPopover/dpRollModeRequested':
          if (d.emitRollMode) p.onChangeRollMode(d.emitRollMode as RollMode);
          break;
        case 'designPopover/dpRollRequested':
          p.onRoll();
          break;
        case 'designPopover/dpSweepRequested':
          p.onSweep(Number(d.emitSweepCount ?? 4), Boolean(d.emitSweepExplore));
          break;
        case 'designPopover/dpPreviewCandidateRequested':
          p.onPreviewCandidate((d.emitCandidateId as string | null) ?? null);
          break;
        case 'designPopover/dpApplyCandidateRequested':
          p.onApplyCandidate(
            String(d.emitApplyId ?? ''),
            Array.isArray(d.emitSubset) ? (d.emitSubset as string[]) : undefined,
          );
          break;
        case 'designPopover/dpPromoteCandidateRequested':
          p.onPromoteCandidate(String(d.emitPromoteId ?? ''));
          break;
        case 'designPopover/dpMorphCandidatesRequested': {
          const fromId = String(d.emitFromId ?? '');
          const toId = String(d.emitToId ?? '');
          if (fromId && toId) p.onMorphCandidates(fromId, toId, Number(d.emitMorphT ?? 0));
          break;
        }
        case 'designPopover/dpSaveCurrentVariantRequested':
          p.onSaveCurrentVariant();
          break;
      }
    });
    groupRef.current = group;
    ctxRef.current = ctx;
  }

  const sync = useCallback((ctx: DesignPopoverContextHandle) => {
    const p = propsRef.current;
    ctx.in.synced({
      kind: p.kind,
      playtest: p.playtest,
      rollMode: p.rollMode,
      morphAlpha: p.morphAlpha,
      transitionSections: p.transitionSections,
      transitionTitle: p.transitionTitle ?? null,
    });
  }, []);

  const mountFn = useCallback(
    (rootEl: Element, ctx: DesignPopoverContextHandle) =>
      mountDesignPopoverView(rootEl, ctx, {
        externs: {
          '@dotwork/ui/InspectorEngine': createInspectorEngineExtern(() => ({
            onChange: (...args) => propsRef.current.onInspectorChange(...args),
          })),
        },
      }),
    [],
  );

  return <MetalMount ctx={ctxRef.current} mount={mountFn} onSync={sync} />;
}

export function StatesSectionHost(props: {
  isEntityScope?: boolean;
  scopeLabel?: string | null;
  instanceComponent?: {
    name: string;
    file?: string | null;
    propCount?: number;
    variantCount?: number;
    onGoToComponent: () => void;
  } | null;
  entityStates?: EntityStatesScope | null;
  previewEnv?: PreviewEnvProps | null;
  variants: VariantItem[];
  variantCombos?: VariantComboItem[];
  supportsExplore?: boolean;
  supportsSave?: boolean;
  supportsMultiSurface?: boolean;
  activePopover: 'explore' | 'transition' | null;
  onTogglePopover: (popover: 'explore' | 'transition') => void;
  onSelectVariant: (variantIndex: number, variantId: string) => void;
  onToggleVariant?: (variantId: string, active: boolean, group?: string | null) => void;
  onSelectVariantCombo?: (variantIds: string[]) => void;
  onRemoveVariantCombo?: (comboId: string) => void;
  onResetVariants?: () => void;
  onSaveCurrentVariant: (label?: string) => void;
  onRenameVariant?: (variantId: string, label: string) => void;
  onRemoveVariant: (variantId: string) => void;
  onOpenVariantAsCanvas: (variantId: string) => void;
}) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const groupRef = useRef<MachineGroup | null>(null);
  const ctxRef = useRef<StatesSectionContextHandle | null>(null);

  if (!ctxRef.current) {
    const group = createMachineGroup();
    const ctx = createStatesSectionContext({ pure: statesSectionPure, group });
    group.bus.subscribe((fact, payload) => {
      const p = propsRef.current;
      const d = (payload ?? {}) as Record<string, unknown>;
      switch (fact) {
        case 'statesSection/ssGoToComponentRequested':
          p.instanceComponent?.onGoToComponent();
          break;
        case 'statesSection/ssEntityStateSelected':
          p.entityStates?.onSelect(String(d.emitEntityValue ?? ''));
          break;
        case 'statesSection/ssExplorePopoverToggled':
          p.onTogglePopover('explore');
          break;
        case 'statesSection/ssVariantRowActionRequested': {
          const kind = String(d.emitRowActionKind ?? '');
          const vid = String(d.emitVariantId ?? '');
          const active = Boolean(d.emitVariantActive);
          const comboIds = Array.isArray(d.emitComboIds) ? (d.emitComboIds as string[]) : [];
          if (kind === 'reset') {
            p.onResetVariants?.();
          } else if (kind === 'combo' && p.onSelectVariantCombo) {
            p.onSelectVariantCombo(comboIds);
          } else {
            p.onToggleVariant?.(vid, active, null);
          }
          break;
        }
        case 'statesSection/ssVariantToggled':
          p.onToggleVariant?.(
            String(d.emitVariantId ?? ''),
            Boolean(d.emitVariantActive),
            (d.emitVariantGroup as string | null) ?? null,
          );
          break;
        case 'statesSection/ssVariantComboSelected': {
          const ids = Array.isArray(d.emitComboIds) ? (d.emitComboIds as string[]) : [];
          if (ids.length > 0) p.onSelectVariantCombo?.(ids);
          break;
        }
        case 'statesSection/ssVariantComboRemoved':
          p.onRemoveVariantCombo?.(String(d.emitComboId ?? ''));
          break;
        case 'statesSection/ssVariantsResetRequested':
          p.onResetVariants?.();
          break;
        case 'statesSection/ssVariantSaved':
          p.onSaveCurrentVariant((d.emitSaveLabel as string | null) ?? undefined);
          break;
        case 'statesSection/ssVariantRenamed': {
          const clean = String(d.emitRenameLabel ?? '').trim();
          if (clean) p.onRenameVariant?.(String(d.emitRenameId ?? ''), clean);
          break;
        }
        case 'statesSection/ssVariantRemoved':
          p.onRemoveVariant(String(d.emitVariantId ?? ''));
          break;
        case 'statesSection/ssVariantOpenedAsCanvas':
          p.onOpenVariantAsCanvas(String(d.emitVariantId ?? ''));
          break;
        case 'statesSection/ssDocVariantToggled': {
          const name = String(d.emitDocVariant ?? '');
          if (name) {
            const peers = Array.isArray(d.emitExclusivePeers)
              ? (d.emitExclusivePeers as string[])
              : undefined;
            p.previewEnv?.onToggleDocVariant(name, peers);
          }
          break;
        }
      }
    });
    groupRef.current = group;
    ctxRef.current = ctx;
  }

  const sync = useCallback((ctx: StatesSectionContextHandle) => {
    const p = propsRef.current;
    ctx.in.synced({
      isEntityScope: Boolean(p.isEntityScope),
      scopeLabel: p.scopeLabel ?? null,
      instanceCompName: p.instanceComponent?.name ?? null,
      instanceCompFile: p.instanceComponent?.file ?? null,
      instanceCompPropCount: p.instanceComponent?.propCount ?? 0,
      instanceCompVariantCount: p.instanceComponent?.variantCount ?? 0,
      entityStates: p.entityStates
        ? {
            title: p.entityStates.title,
            scopeLabel: p.entityStates.scopeLabel,
            activeValue: p.entityStates.activeValue,
            options: p.entityStates.options,
          }
        : null,
      previewEnv: p.previewEnv
        ? {
            activeDocVariants: p.previewEnv.activeDocVariants,
            hasDarkVariant: p.previewEnv.hasDarkVariant,
            pageVariants: p.previewEnv.pageVariants,
            accentVariants: p.previewEnv.accentVariants,
            previewViewportWidth: p.previewEnv.previewViewportWidth,
          }
        : null,
      variants: p.variants,
      variantCombos: p.variantCombos ?? [],
      supportsExplore: Boolean(p.supportsExplore),
      supportsSave: Boolean(p.supportsSave),
      supportsMultiSurface: Boolean(p.supportsMultiSurface),
      canRenameVariant: Boolean(p.onRenameVariant),
      canResetVariants: Boolean(p.onResetVariants),
      canRemoveCombo: Boolean(p.onRemoveVariantCombo),
      activePopover: p.activePopover,
    });
  }, []);

  const mountFn = useCallback(
    (rootEl: Element, ctx: StatesSectionContextHandle) => mountStatesSectionView(rootEl, ctx),
    [],
  );

  return <MetalMount ctx={ctxRef.current} mount={mountFn} onSync={sync} />;
}
