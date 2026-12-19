import { defineWorkshopBarPure, type WorkshopBarFlowData } from './workshopBar.gen.ts';

function applySynced(
  ev: {
    readonly inline: boolean;
    readonly rootLabel: string;
    readonly componentName: string;
    readonly usageCount: number;
    readonly readOnly: boolean;
    readonly exclusiveGroups: ReadonlyArray<{ readonly group: string; readonly states: readonly string[]; readonly derived?: boolean }>;
    readonly flags: ReadonlyArray<{ readonly name: string; readonly derived?: boolean; readonly triggers?: readonly string[] }>;
    readonly activeVariants: readonly string[];
    readonly viewMode: 'context' | 'isolated';
    readonly supportsViewToggle: boolean;
    readonly canAddVariant: boolean;
  },
  data: WorkshopBarFlowData,
): void {
  data.inline = ev.inline;
  data.rootLabel = ev.rootLabel;
  data.componentName = ev.componentName;
  data.usageCount = ev.usageCount;
  data.readOnly = ev.readOnly;
  data.exclusiveGroups = ev.exclusiveGroups.map((g) => ({ ...g, states: [...g.states] }));
  data.flags = ev.flags.map((f) => ({ ...f, triggers: f.triggers ? [...f.triggers] : undefined }));
  data.activeVariants = ev.activeVariants;
  data.viewMode = ev.viewMode;
  data.supportsViewToggle = ev.supportsViewToggle;
  data.canAddVariant = ev.canAddVariant;
}

function resolveExcl(data: WorkshopBarFlowData, id: string): { name: string; states: string[] } | null {
  for (const grp of data.exclusiveGroups) {
    if (grp.derived) continue;
    for (const st of grp.states) {
      if (`${grp.group}::${st}` === id || st === id) {
        return { name: st, states: [...grp.states] };
      }
    }
  }
  return null;
}

function resolveFlag(data: WorkshopBarFlowData, id: string): string | null {
  const found = data.flags.find((f) => !f.derived && f.name === id);
  return found ? found.name : null;
}

export const workshopBarPure = defineWorkshopBarPure({
  flow: {
    browsing: {
      synced(_st, ev, data) {
        applySynced(ev, data);
      },
      backClicked(_st, _ev, next) {
        return next.stay();
      },
      resetVariantsClicked(_st, _ev, next) {
        return next.stay();
      },
      exclStateClicked(_st, ev, next, data) {
        const hit = resolveExcl(data, ev.id);
        data.emitName = hit ? hit.name : '';
        data.emitExclusiveStates = hit ? hit.states : null;
        data.emitStack = false;
        return next.stay();
      },
      flagClicked(_st, ev, next, data) {
        data.emitName = resolveFlag(data, ev.id) ?? '';
        data.emitExclusiveStates = null;
        data.emitStack = Boolean(ev.stack);
        return next.stay();
      },
      openAddVariant(_st, _ev, next, data) {
        if (!data.canAddVariant || data.readOnly) return next.stay();
        data.variantDraft = '';
        return next.addingVariant();
      },
      contextModeSelected(_st, _ev, next, data) {
        data.emitViewMode = 'context';
        return next.stay();
      },
      isolateModeSelected(_st, _ev, next, data) {
        data.emitViewMode = 'isolated';
        return next.stay();
      },
    },
    addingVariant: {
      synced(_st, ev, next, data) {
        const switched = ev.componentName !== data.componentName;
        applySynced(ev, data);
        if (switched || !ev.canAddVariant || ev.readOnly) {
          data.variantDraft = '';
          return next.browsing();
        }
        return next.addingVariant();
      },
      backClicked(_st, _ev, next, data) {
        data.variantDraft = '';
        return next.browsing();
      },
      resetVariantsClicked(_st, _ev, next, data) {
        data.variantDraft = '';
        return next.browsing();
      },
      exclStateClicked(_st, ev, next, data) {
        data.variantDraft = '';
        const hit = resolveExcl(data, ev.id);
        data.emitName = hit ? hit.name : '';
        data.emitExclusiveStates = hit ? hit.states : null;
        data.emitStack = false;
        return next.browsing();
      },
      flagClicked(_st, ev, next, data) {
        data.variantDraft = '';
        data.emitName = resolveFlag(data, ev.id) ?? '';
        data.emitExclusiveStates = null;
        data.emitStack = Boolean(ev.stack);
        return next.browsing();
      },
      variantDraftChanged(_st, ev, data) {
        data.variantDraft = ev.value;
      },
      variantSubmitted(_st, ev, next, data) {
        const trimmed = (ev.value || data.variantDraft).trim();
        if (!trimmed) return next.stay();
        data.variantDraft = '';
        data.emitLabel = trimmed;
        return next.browsing();
      },
      variantConfirmClicked(_st, _ev, next, data) {
        const trimmed = data.variantDraft.trim();
        if (!trimmed) return next.stay();
        data.variantDraft = '';
        data.emitLabel = trimmed;
        return next.browsing();
      },
      variantCancelled(_st, _ev, next, data) {
        data.variantDraft = '';
        return next.browsing();
      },
      contextModeSelected(_st, _ev, next, data) {
        data.variantDraft = '';
        data.emitViewMode = 'context';
        return next.browsing();
      },
      isolateModeSelected(_st, _ev, next, data) {
        data.variantDraft = '';
        data.emitViewMode = 'isolated';
        return next.browsing();
      },
    },
  },
  views: {
    ui(st, data) {
      const activeSet = new Set(data.activeVariants);
      const isIsolated = data.viewMode === 'isolated';
      const canAdd = data.canAddVariant && !data.readOnly;
      return {
        rootLabel: data.rootLabel,
        componentName: data.componentName,
        usageBadge: data.usageCount > 0 ? `${data.usageCount}×` : '',
        variantDraft: data.variantDraft,
        inline: data.inline,
        hasUsage: data.usageCount > 0,
        baseActive: data.activeVariants.length === 0,
        canAddVariant: canAdd,
        addingVariant: st.state === 'addingVariant' && canAdd,
        supportsViewToggle: data.supportsViewToggle,
        contextActive: !isIsolated,
        isolatedActive: isIsolated,
        exclusiveGroups: data.exclusiveGroups.map((grp) => ({
          id: `grp:${grp.group}`,
          testId: `workshop-variant-group-${grp.group}`,
          states: grp.states.map((stateName) => ({
            id: `${grp.group}::${stateName}`,
            label: stateName,
            titleText: grp.derived
              ? `${stateName} (computed automatically from props)`
              : `Switch ${grp.group} to ${stateName}`,
            testId: `workshop-variant-${stateName}`,
            active: activeSet.has(stateName),
            derived: Boolean(grp.derived),
          })),
        })),
        flags: data.flags.map((f) => ({
          id: f.name,
          label: f.name,
          titleText: f.derived
            ? `${f.name} (computed automatically from props)`
            : `Click to preview ${data.componentName} · ${f.name}`,
          testId: `workshop-variant-${f.name}`,
          active: activeSet.has(f.name),
          derived: Boolean(f.derived),
        })),
      };
    },
  },
});
