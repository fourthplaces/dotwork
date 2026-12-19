import type { VariantItem } from '@dotwork/stage-protocol';
import { defineStatesSectionPure } from './statesSection.gen.ts';

function partitionVariants(variants: readonly VariantItem[]) {
  const permanent = variants.filter((v) => v.lifecycle !== 'ephemeral');
  const checkable = permanent.filter((v) => v.kind === 'flag' || (v.lifecycle === 'saved' && !v.group));
  const grouped = new Map<string, VariantItem[]>();
  for (const v of permanent) {
    if (v.kind !== 'flag' && v.group) {
      const list = grouped.get(v.group) ?? [];
      list.push(v);
      grouped.set(v.group, list);
    }
  }
  const activeGroupIds: string[] = [];
  const activeLabels: string[] = [];
  for (const [, items] of grouped) {
    const activeInGroup = items.find((i) => i.active);
    if (activeInGroup && activeInGroup.id !== items[0]?.id) {
      activeGroupIds.push(activeInGroup.id);
      activeLabels.push(activeInGroup.label);
    }
  }
  const activeChecked = checkable.filter((v) => v.active);
  for (const f of activeChecked) activeLabels.push(f.label);
  return { permanent, checkable, grouped, activeGroupIds, activeChecked, activeLabels };
}

export const statesSectionPure = defineStatesSectionPure({
  flow: {
    active: {
          synced: (_st, ev, data) => {
            data.isEntityScope = ev.isEntityScope;
            data.scopeLabel = ev.scopeLabel ?? null;
            data.instanceCompName = ev.instanceCompName ?? null;
            data.instanceCompFile = ev.instanceCompFile ?? null;
            data.instanceCompPropCount = ev.instanceCompPropCount;
            data.instanceCompVariantCount = ev.instanceCompVariantCount;
            data.entityStates = ev.entityStates ?? null;
            data.previewEnv = ev.previewEnv ?? null;
            data.variants = ev.variants;
            data.variantCombos = ev.variantCombos;
            data.supportsExplore = ev.supportsExplore;
            data.supportsSave = ev.supportsSave;
            data.supportsMultiSurface = ev.supportsMultiSurface;
            data.canRenameVariant = ev.canRenameVariant;
            data.canResetVariants = ev.canResetVariants;
            data.canRemoveCombo = ev.canRemoveCombo;
            data.activePopover = ev.activePopover ?? null;
            if (data.renamingId && !ev.variants.some((v) => v.id === data.renamingId)) {
              data.renamingId = null;
              data.renameDraft = '';
            }
          },
          goToComponentClicked: (_st, _ev, next) => next.stay(),
          entityMenuToggled: (_st, _ev, data) => {
            data.menuOpen = !data.menuOpen;
          },
          entityOptionClicked: (_st, ev, next, data) => {
            data.menuOpen = false;
            data.emitEntityValue = ev.id;
            return next.stay();
          },
          closeMenusClicked: (_st, _ev, data) => {
            data.menuOpen = false;
          },
          variantMenuToggled: (_st, _ev, data) => {
            data.menuOpen = !data.menuOpen;
          },
          resetVariantsClicked: (_st, _ev, next, data) => {
            data.menuOpen = false;
            return next.stay();
          },
          variantQueryChanged: (_st, ev, data) => {
            data.variantQuery = ev.value;
          },
          baseRowClicked: (_st, _ev, next, data) => {
            data.menuOpen = false;
            return next.stay();
          },
          groupOptionClicked: (_st, ev, next, data) => {
            data.emitVariantId = ev.id;
            data.emitVariantActive = true;
            data.emitVariantGroup = ev.groupName;
            return next.stay();
          },
          variantRowClicked: (_st, ev, next, data) => {
            const { checkable, activeGroupIds, activeChecked } = partitionVariants(data.variants);
            const variant = checkable.find((v) => v.id === ev.id);
            const active = Boolean(variant?.active);
            if (ev.stack) {
              data.emitRowActionKind = 'toggle';
              data.emitVariantId = ev.id;
              data.emitVariantActive = !active;
              data.emitComboIds = [];
              return next.stay();
            }
            data.menuOpen = false;
            if (active && activeChecked.length === 1) {
              data.emitRowActionKind = 'reset';
              data.emitVariantId = ev.id;
              data.emitVariantActive = false;
              data.emitComboIds = [];
              return next.stay();
            }
            data.emitRowActionKind = 'combo';
            data.emitVariantId = ev.id;
            data.emitVariantActive = !active;
            data.emitComboIds = [...activeGroupIds, ev.id];
            return next.stay();
          },
          variantRowDblClicked: (_st, ev, data) => {
            if (!data.canRenameVariant) return;
            const hit = data.variants.find((v) => v.id === ev.id && v.lifecycle === 'saved');
            if (!hit) return;
            data.renamingId = hit.id;
            data.renameDraft = hit.label;
          },
          variantRenameChanged: (_st, ev, data) => {
            data.renameDraft = ev.value;
          },
          variantRenameCommitted: (_st, ev, next, data) => {
            const clean = data.renameDraft.trim();
            data.renamingId = null;
            data.renameDraft = '';
            data.emitRenameId = ev.id;
            data.emitRenameLabel = clean;
            return next.stay();
          },
          variantRenameCancelled: (_st, _ev, data) => {
            data.renamingId = null;
            data.renameDraft = '';
          },
          variantTriggerClicked: (_st, ev, data) => {
            data.inspectTriggerId = data.inspectTriggerId === ev.id ? null : ev.id;
          },
          variantStackClicked: (_st, ev, next, data) => {
            const hit = data.variants.find((v) => v.id === ev.id);
            data.emitVariantId = ev.id;
            data.emitVariantActive = !Boolean(hit?.active);
            data.emitVariantGroup = null;
            return next.stay();
          },
          variantSpawnClicked: (_st, ev, next, data) => {
            data.menuOpen = false;
            data.emitVariantId = ev.id;
            return next.stay();
          },
          variantRemoveClicked: (_st, ev, next, data) => {
            data.emitVariantId = ev.id;
            return next.stay();
          },
          comboSelectClicked: (_st, ev, next, data) => {
            const combo = data.variantCombos.find((c) => c.id === ev.id);
            data.menuOpen = false;
            data.emitComboIds = combo ? [...combo.variantIds] : [];
            return next.stay();
          },
          comboRemoveClicked: (_st, ev, next, data) => {
            data.emitComboId = ev.id;
            return next.stay();
          },
          toggleAddingClicked: (_st, _ev, data) => {
            data.adding = !data.adding;
            data.draftName = '';
          },
          addDraftChanged: (_st, ev, data) => {
            data.draftName = ev.value;
          },
          addVariantSubmitted: (_st, _ev, next, data) => {
            const clean = data.draftName.trim();
            data.adding = false;
            data.draftName = '';
            data.emitSaveLabel = clean || null;
            return next.stay();
          },
          addVariantCancelled: (_st, _ev, data) => {
            data.adding = false;
            data.draftName = '';
          },
          exploreToggled: (_st, _ev, next) => next.stay(),
          lightModeClicked: (_st, _ev, next, data) => {
            const isDark = Boolean(data.previewEnv?.activeDocVariants.includes('dark'));
            data.emitDocVariant = isDark ? 'dark' : '';
            data.emitExclusivePeers = null;
            return next.stay();
          },
          darkModeClicked: (_st, _ev, next, data) => {
            const isDark = Boolean(data.previewEnv?.activeDocVariants.includes('dark'));
            data.emitDocVariant = isDark ? '' : 'dark';
            data.emitExclusivePeers = null;
            return next.stay();
          },
          pageEnvChanged: (_st, ev, next, data) => {
            const peers = (data.previewEnv?.pageVariants ?? []).map((p) => p.id);
            const active = Boolean(data.previewEnv?.activeDocVariants.includes(ev.value));
            data.emitDocVariant = ev.value && !active ? ev.value : '';
            data.emitExclusivePeers = peers;
            return next.stay();
          },
          accentEnvChanged: (_st, ev, next, data) => {
            const peers = (data.previewEnv?.accentVariants ?? []).map((a) => a.id);
            const active = Boolean(data.previewEnv?.activeDocVariants.includes(ev.value));
            data.emitDocVariant = ev.value && !active ? ev.value : '';
            data.emitExclusivePeers = peers;
            return next.stay();
          },
    },
  },
  views: {
    ui: (_st, d) => {
      const entityStates = d.entityStates;
      const hasEntityForms = Boolean(entityStates && entityStates.options.length > 0);
      const isEntityMode = d.isEntityScope || hasEntityForms;
      const showEntityOnlyInstance = isEntityMode && !hasEntityForms && Boolean(d.instanceCompName);
      const showEntityForms = isEntityMode && hasEntityForms;

      const entityOptions = (entityStates?.options ?? []).map((o) => ({
        id: o.value,
        label: o.label,
        testId: `entity-state-${o.value}`,
        active: o.value === entityStates?.activeValue,
      }));
      const currentEntity =
        entityStates?.options.find((o) => o.value === entityStates.activeValue) ??
        entityStates?.options[0];

      const { permanent, checkable, grouped, activeLabels } = partitionVariants(d.variants);
      const hasVariantBar =
        !isEntityMode &&
        (checkable.length > 0 || grouped.size > 0 || d.supportsSave || d.supportsExplore);

      const metaParts: string[] = [];
      if (d.instanceCompFile) {
        metaParts.push(d.instanceCompFile.split('/').pop() ?? d.instanceCompFile);
      }
      if (d.instanceCompPropCount > 0) {
        metaParts.push(
          `${d.instanceCompPropCount} ${d.instanceCompPropCount === 1 ? 'prop' : 'props'}`,
        );
      }
      if (d.instanceCompVariantCount > 0) {
        metaParts.push(
          `${d.instanceCompVariantCount} ${d.instanceCompVariantCount === 1 ? 'variant' : 'variants'}`,
        );
      }
      const instanceCompMeta = metaParts.length > 0 ? metaParts.join(' · ') : 'Component instance';

      const isBaseActive = activeLabels.length === 0;
      const isComboActive = activeLabels.length >= 2;
      const activeComboRecord = d.variantCombos.find((c) => c.active) ?? null;
      const triggerLabel = isBaseActive ? 'Base' : activeLabels.join(' + ');
      const q = d.variantQuery.trim().toLowerCase();

      const filteredVariants = checkable.filter((v) => {
        if (!q) return true;
        return (
          v.label.toLowerCase().includes(q) ||
          v.id.toLowerCase().includes(q) ||
          (v.triggers ?? []).some((t) => t.toLowerCase().includes(q))
        );
      });

      const env = d.previewEnv;
      const activeDocSet = new Set(env?.activeDocVariants ?? []);
      const pageVars = env?.pageVariants ?? [];
      const accentVars = env?.accentVariants ?? [];
      const hasEnvControls =
        Boolean(env?.hasDarkVariant) || pageVars.length > 0 || accentVars.length > 0;
      const isDark = activeDocSet.has('dark');
      const activePageId =
        pageVars.find((p) => activeDocSet.has(p.id))?.id ?? pageVars[0]?.id ?? '';
      const activeAccentId =
        accentVars.find((a) => activeDocSet.has(a.id))?.id ?? accentVars[0]?.id ?? '';

      const entityUsePills = entityOptions.length <= 3;
      const entityUseDropdown = entityOptions.length > 3;
      const showInstanceCard = !isEntityMode && Boolean(d.instanceCompName);
      const entityHasInstanceBtn = Boolean(d.instanceCompName);

      return {
        entityOnlySecTestId: showEntityOnlyInstance ? 'states-section' : '',
        entityFormsSecTestId: showEntityForms ? 'states-section' : '',
        variantBarSecTestId: hasVariantBar ? 'states-section' : '',
        entityOnlyGoBtnTestId: showEntityOnlyInstance ? 'instance-go-to-component-btn' : '',
        entityFormsGoBtnTestId:
          showEntityForms && entityHasInstanceBtn ? 'instance-go-to-component-btn' : '',
        instCardGoBtnTestId: showInstanceCard ? 'instance-go-to-component-btn' : '',
        entityPillsTestId: showEntityForms && entityUsePills ? 'entity-states-list' : '',
        entityMenuTestId: showEntityForms && entityUseDropdown ? 'entity-states-list' : '',

        entityTitle: entityStates?.title || 'State',
        entityScopeLabel: entityStates?.scopeLabel ?? '',
        entityCurrentLabel: currentEntity?.label ?? 'Default',
        instanceCompName: d.instanceCompName ?? '',
        instanceCompBtnLabel: d.instanceCompName ? `${d.instanceCompName} ↗` : '',
        instanceCompMeta,
        scopeTitleAttr: d.scopeLabel ? `Variant scope: ${d.scopeLabel}` : 'Variant',
        triggerTitleAttr: isBaseActive
          ? 'Switch or combine variants'
          : `Editing variant: ${triggerLabel} · Click to switch or reset`,
        comboOverrideSuffix: activeComboRecord ? `· ${activeComboRecord.overrideCount}` : '',
        comboBadgeText: triggerLabel,
        variantQuery: d.variantQuery,
        addDraftName: d.draftName,
        activePageId,
        activeAccentId,

        showEntityOnlyInstance,
        showEntityForms,
        entityHasInstanceBtn: Boolean(d.instanceCompName),
        entityUsePills: entityOptions.length <= 3,
        entityUseDropdown: entityOptions.length > 3,
        entityMenuOpen: showEntityForms && d.menuOpen,

        showInstanceCard: !isEntityMode && Boolean(d.instanceCompName),
        showVariantBar: hasVariantBar,
        isBaseActive,
        isNotBase: !isBaseActive,
        isComboActive,
        hasComboOverrideCount: Boolean(activeComboRecord),
        variantMenuOpen: hasVariantBar && d.menuOpen,
        showResetBtn: !isBaseActive && d.canResetVariants,
        showVariantFilter: permanent.length >= 4,
        hasVariantGroups: grouped.size > 0,
        hasVariantCombos: d.variantCombos.length > 0,
        supportsSave: d.supportsSave,
        addingVariant: d.adding,
        notAddingVariant: !d.adding,
        supportsExplore: d.supportsExplore,
        exploreActive: d.activePopover === 'explore',

        showPreviewEnv: hasVariantBar && hasEnvControls,
        envHasDark: Boolean(env?.hasDarkVariant),
        envIsLight: !isDark,
        envIsDark: isDark,
        envHasPages: pageVars.length > 0,
        envHasAccents: accentVars.length > 0,

        entityOptions,
        activePills: activeLabels.map((lbl, idx) => ({ id: `${idx}:${lbl}`, label: lbl })),
        variantGroups: Array.from(grouped.entries()).map(([groupName, items]) => ({
          id: groupName,
          groupName,
          testId: `variant-group-${groupName}`,
          options: items.map((item) => ({
            id: item.id,
            groupName,
            label: item.label,
            testId: `variant-group-option-${item.id}`,
            active: Boolean(item.active),
          })),
        })),
        variantRows: filteredVariants.map((v) => {
          const active = Boolean(v.active);
          const isSaved = v.lifecycle === 'saved';
          const trigList = v.triggers ?? [];
          const hasTriggers = trigList.length > 0;
          const showStackBtn = checkable.length > 1;
          return {
            id: v.id,
            label: v.label,
            titleText: isSaved
              ? `${v.label} · Click to edit · Double-click to rename`
              : `${v.label} · Click to edit`,
            rowTestId: `variant-row-${v.id}`,
            flagTestId: `variant-flag-${v.id}`,
            renameTestId: `variant-rename-input-${v.id}`,
            triggerTestId: `variant-trigger-${v.id}`,
            triggerDetailTestId: `variant-trigger-detail-${v.id}`,
            stackTestId: `variant-stack-${v.id}`,
            spawnTestId: `variant-spawn-${v.id}`,
            removeTestId: `variant-remove-${v.id}`,
            renameDraft: d.renamingId === v.id ? d.renameDraft : v.label,
            triggerTitle: hasTriggers
              ? `Trigger: ${trigList.join(' OR ')}`
              : `Inspect trigger for ${v.label}`,
            triggerSummary: hasTriggers
              ? trigList.join(' OR ')
              : 'Manual toggle (no automatic trigger)',
            stackTitle: active ? `Unstack ${v.label}` : `Combine with ${v.label}`,
            stackGlyph: active ? '✓' : '+',
            checkMark: active ? '✓' : '',
            active,
            modified: Boolean(v.modified),
            isRenaming: d.renamingId === v.id,
            hasTriggers,
            showingTrigger: d.inspectTriggerId === v.id,
            showStackBtn,
            showSoloCheck: !showStackBtn && active,
            canSpawn: d.supportsMultiSurface,
            canRemove: isSaved,
          };
        }),
        variantCombos: d.variantCombos.map((c) => ({
          id: c.id,
          label: c.label,
          countText: String(c.overrideCount),
          pillTestId: `variant-combo-${c.id}`,
          removeTestId: `variant-combo-remove-${c.id}`,
          active: Boolean(c.active),
          canRemove: d.canRemoveCombo,
        })),
        pageOptions: pageVars.map((p) => ({
          id: p.id,
          value: p.id,
          label: `Page: ${p.label}`,
        })),
        accentOptions: accentVars.map((a) => ({
          id: a.id,
          value: a.id,
          label: `Accent: ${a.label}`,
        })),
      };
    },
  },
});
