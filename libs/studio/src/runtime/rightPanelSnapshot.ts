// Pure Studio state -> RightPanelSnapshot projection (Chat + Design/Properties Inspector).

import type {
  InspectorControlValue,
  VariantItem,
} from '@dotwork/stage-protocol';
import type {
  EntityStatesScope,
  PageOverviewData,
  PcInspectorAttrItem,
  PcInspectorGlobalStyleGroup,
  PcInspectorPseudoStyleGroup,
  PcInspectorStyleItem,
  PcInspectorUsedByItem,
  PcPropertiesPanelCallbacks,
  PcPropertiesPanelData,
  PcStyleMixinInspectorCallbacks,
  PcStyleMixinInspectorData,
  PcTargetSibling,
  PreviewEnvProps,
} from '@dotwork/ui/metal';
import { enterComponentWorkshop, toVariantIdentifier } from '../app/componentWorkshop.ts';
import { getEngineCapabilities } from '../app/inspector.ts';
import {
  buildPcTokenLockPath,
  resolveCanonicalLayerLockPath,
  resolveFieldLockStatus,
} from '../domains/session/fieldLocks.ts';
import {
  selectActiveProject,
  selectActiveScope,
  selectActiveVariantCombo,
  selectEntityRows,
  selectInspectorSections,
  selectMultiSelectedItems,
  selectNodeDisplayLabel,
} from '../app/selectors.ts';
import {
  classifyPcOrigin,
  formatPcValue,
  parseRawToPcExpr,
} from '../domains/inspector/pcExprFormat.ts';
import {
  buildControlProvenanceFromReconciled,
  reconcileProperty,
} from '../domains/stage/propResolution.ts';
import type { RightPanelTab } from '../domains/workspace/state.ts';
import { resolveEditableBatchPcTargets } from '../session/pcActions.ts';
import { resolveCanonicalColorTokenTarget } from '../session/pcColorTokens.ts';
import { extractColorTokenSwatches } from '../session/pcExpr.ts';
import { bareComponentName, resolvePcNodeByRuntimeId } from '../session/pcLayerTree.ts';
import type { PcEvaluatedValue, PcExpr } from '../session/types.ts';
import { buildRightPanelChatSnapshot } from './rightPanelChatSnapshot.ts';
import {
  EMPTY_ATTACHMENTS,
  EMPTY_INSPECTOR_SECTIONS,
  EMPTY_MESSAGES,
  type RightPanelMultiSelectConfig,
  type RightPanelPopoverConfig,
  type RightPanelSnapshot,
  type RightPanelStatesConfig,
  type RightPanelTransitionConfig,
  type RightPanelTriggersConfig,
} from './rightPanelTypes.ts';
import type { StudioMountEnv } from './studioBindingsTypes.ts';

export function buildRightPanelSnapshot(env: StudioMountEnv): RightPanelSnapshot | null {
  const { studio } = env;
  const st = studio.getState();
  const project = selectActiveProject(st);
  const scope = selectActiveScope(st);
  if (!project || !scope) return null;

  const hideChat = env.getHideChat();
  const rawTab = st.workspace.rightPanelTab;
  const activeTab: RightPanelTab = hideChat && rawTab === 'chat' ? 'design' : rawTab;
  const width = st.workspace.rightPanelWidth;
  const selectedEntityId = st.selection.entityId;
  const selectedEntityIds = st.selection.entityIds;
  const isMultiSelect = selectedEntityIds.length > 1;
  const selectedDisplayLabel = selectNodeDisplayLabel(st, selectedEntityId);
  const scopeTitle =
    scope.kind === 'pin'
      ? scope.entityName
        ? `Pin · ${scope.entityName}`
        : 'Pin'
      : scope.kind === 'focusedEntity' || scope.kind === 'selectedEntity'
        ? scope.entity.name
        : selectedDisplayLabel ?? scope.project.title;
  const targetEntityId =
    scope.kind === 'pin'
      ? scope.pin.entityId ?? null
      : scope.kind === 'focusedEntity' || scope.kind === 'selectedEntity'
        ? scope.entity.id
        : null;


  if (activeTab === 'chat') {
    return buildRightPanelChatSnapshot({
      env,
      st,
      project,
      scope,
      hideChat,
      width,
      selectedEntityIds,
      isMultiSelect,
      selectedDisplayLabel,
      scopeTitle,
      targetEntityId,
    });
  }

  // Design / Properties Inspector tab
  const designPopover = studio.contexts.studioShell.views.ui().designPopover;
  const inspectorSections = selectInspectorSections(st);
  const activeSceneIndex = st.stage.sceneIndex;
  const multiSelectedItems = selectMultiSelectedItems(st);
  const playtest = st.stage.playtest;
  const rollMode = st.stage.rollMode;
  const lastCueFlash = st.stage.lastCueFlash;
  const morphAlpha = st.stage.morphAlpha;
  const pcInspectedNode = st.stage.pcInspectedNode;
  const computedByVirtId = st.stage.computedByVirtId;
  const computedSelectionRev = st.stage.computedSelectionRev;
  const selectedStyleMixin = st.stage.selectedStyleMixin;
  const pcInspectedStyleMixin = st.stage.pcInspectedStyleMixin;
  const pcInterface = st.stage.pcInterface;
  const pcTree = st.session.pcTree;
  const pcPages = st.session.pcPages;
  const stageRects = st.stage.rects;
  const activeDocVariants = st.stage.activeDocVariants;
  const previewViewportWidth = st.stage.previewViewportWidth;
  const pcDiagnostics = st.stage.pcDiagnostics;
  const entityRows = selectEntityRows(st);
  const topScope =
    st.selection.scopeStack.length > 1
      ? st.selection.scopeStack[st.selection.scopeStack.length - 1]!
      : null;
  const activeCompScope = topScope && topScope.kind === 'component' ? topScope : null;
  const variantComboForEdit = selectActiveVariantCombo(st);

  const activePcNode = selectedEntityId ? pcInspectedNode : null;
  const pcIsReadOnly = Boolean(activePcNode?.isReadOnly);
  const pcIsFallbackPreview = Boolean(activePcNode?.isFallbackPreview);
  const canOverrideShadowChild = Boolean(
    activePcNode?.ownerInstanceSourceId && !pcIsFallbackPreview,
  );
  const pcStyleIsReadOnly = pcIsReadOnly && !canOverrideShadowChild;
  const inspectedComputed = activePcNode
    ? (computedByVirtId[activePcNode.virtId] ??
        (activePcNode.sourceId ? computedByVirtId[activePcNode.sourceId] : undefined) ??
        null)
    : null;

  const lookupStack = (prop: string) => {
    const stacks = activePcNode?.propertyStacks;
    if (!stacks) return null;
    if (stacks[prop]) return stacks[prop];
    const kebab = prop.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase();
    return stacks[kebab] ?? null;
  };

  const pcStyles: PcInspectorStyleItem[] = activePcNode
    ? Object.entries(activePcNode.styles ?? {}).map(([property, val]) => {
        const cls = classifyPcOrigin(val);
        const displayValue = formatPcValue(val, property);
        const stack = lookupStack(property);
        const provenanceDetail = stack
          ? buildControlProvenanceFromReconciled(
              reconcileProperty({
                propKey: property,
                tag: activePcNode.tag,
                stack,
                allStacks: activePcNode.propertyStacks,
                authored: val,
                computed: inspectedComputed,
                expectedNodeId: activePcNode.virtId,
                expectedRevision: activePcNode.revision,
                expectedSelectionRev: computedSelectionRev > 0 ? computedSelectionRev : undefined,
                editable: !pcStyleIsReadOnly,
              }),
            )
          : null;
        return {
          property,
          displayValue,
          originKind: cls.kind,
          originSummary: cls.summary,
          removable:
            !pcStyleIsReadOnly &&
            (val.origin.kind === 'baseStyle' ||
              val.origin.kind === 'variantStyle' ||
              (val.origin.kind === 'override' && Boolean(activePcNode.ownerInstanceSourceId))),
          provenanceDetail,
        };
      })
    : [];

  const authoredStyleKeySet = new Set(
    pcStyles.flatMap((s) => [
      s.property,
      s.property.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase(),
    ]),
  );

  const pcInheritedAndInactiveStyles: PcInspectorStyleItem[] = activePcNode?.propertyStacks
    ? Object.entries(activePcNode.propertyStacks)
        .filter(([propKey, stack]) => {
          if (authoredStyleKeySet.has(propKey)) return false;
          const hasInactive = Boolean(stack.inactive && stack.inactive.length > 0);
          const hasNonLocalLayer = (stack.layers ?? []).some(
            (l) =>
              l.origin.kind === 'ancestorInherited' ||
              l.origin.kind === 'slotAmbient' ||
              l.origin.kind === 'platformDefault' ||
              l.origin.kind === 'mixin' ||
              l.origin.kind === 'inheritedComponentStyle',
          );
          return hasInactive || hasNonLocalLayer;
        })
        .map(([propKey, stack]) => {
          const reconciled = reconcileProperty({
            propKey,
            tag: activePcNode.tag,
            stack,
            allStacks: activePcNode.propertyStacks,
            authored: null,
            computed: inspectedComputed,
            expectedNodeId: activePcNode.virtId,
            expectedRevision: activePcNode.revision,
            expectedSelectionRev: computedSelectionRev > 0 ? computedSelectionRev : undefined,
            editable: !pcStyleIsReadOnly,
          });
          const provenanceDetail = buildControlProvenanceFromReconciled(reconciled);
          const displayValue =
            reconciled.effectiveValue ??
            (reconciled.inactive.length > 0
              ? `inactive (${reconciled.inactive.length})`
              : '—');
          return {
            property: propKey,
            displayValue,
            originKind: 'inherited' as const,
            originSummary: provenanceDetail.label,
            removable: false,
            provenanceDetail,
          };
        })
    : [];

  const pcPseudoStyles: PcInspectorPseudoStyleGroup[] = activePcNode?.pseudoStyles
    ? Object.entries(activePcNode.pseudoStyles).map(([pseudo, decls]) => {
        const pseudoStacks = activePcNode.pseudoPropertyStacks?.[pseudo];
        return {
          pseudo,
          styles: Object.entries(decls).map(([property, val]) => {
            const cls = classifyPcOrigin(val);
            const displayValue = formatPcValue(val, property);
            const kebab = property.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase();
            const stack = pseudoStacks?.[property] ?? pseudoStacks?.[kebab] ?? null;
            const provenanceDetail = stack
              ? buildControlProvenanceFromReconciled(
                  reconcileProperty({
                    propKey: property,
                    tag: activePcNode.tag,
                    stack,
                    authored: val,
                    computed: null,
                    editable: !pcIsReadOnly,
                  }),
                )
              : null;
            return {
              property,
              displayValue,
              originKind: cls.kind,
              originSummary: cls.summary,
              removable:
                !pcIsReadOnly &&
                (val.origin.kind === 'baseStyle' || val.origin.kind === 'variantStyle'),
              provenanceDetail,
            };
          }),
        };
      })
    : [];

  const pcGlobalStyles: PcInspectorGlobalStyleGroup[] = activePcNode?.globalStyles
    ? Object.entries(activePcNode.globalStyles).map(([target, decls]) => ({
        target,
        styles: Object.entries(decls).map(([property, val]) => {
          const cls = classifyPcOrigin(val);
          return {
            property,
            displayValue: formatPcValue(val, property),
            originKind: cls.kind,
            originSummary: cls.summary,
            removable:
              !pcIsReadOnly &&
              (val.origin.kind === 'baseStyle' || val.origin.kind === 'variantStyle'),
          };
        }),
      }))
    : [];

  const pcAttrs: PcInspectorAttrItem[] = activePcNode
    ? Object.entries(activePcNode.args ?? {}).map(([name, val]) => {
        const cls = classifyPcOrigin(val);
        return { name, displayValue: formatPcValue(val), originSummary: cls.summary };
      })
    : [];

  const pcTokenSuggestions = (pcInterface?.tokens ?? []).map((t) => t.name);

  const handleInspectorChange = (
    targetId: string | null,
    controlId: string,
    value: InspectorControlValue,
    coalesceKey?: string,
  ) =>
    studio.actions.changeInspectorControl({
      targetId,
      controlId,
      value,
      ...(coalesceKey ? { coalesceKey } : {}),
    });

  const isEntityScope = scope.kind === 'focusedEntity' || scope.kind === 'selectedEntity';
  let entityStates: EntityStatesScope | null = null;
  let liftedControlId: string | null = null;
  if (isEntityScope) {
    for (const sec of inspectorSections) {
      const primaryCtrl = sec.controls.find(
        (c) => c.kind === 'select' && c.placement === 'primary',
      );
      if (primaryCtrl && primaryCtrl.kind === 'select' && primaryCtrl.options.length > 0) {
        liftedControlId = primaryCtrl.id;
        entityStates = {
          title: primaryCtrl.label,
          scopeLabel: scope.entity.name,
          activeValue: primaryCtrl.value,
          options: primaryCtrl.options,
          onSelect: (val) =>
            handleInspectorChange(sec.targetId ?? targetEntityId, primaryCtrl.id, val),
        };
        break;
      }
    }
  }

  const allControlSections = inspectorSections
    .filter((s) => !s.role || s.role === 'inputs' || s.role === 'dials')
    .map((sec) => {
      if (!liftedControlId) return sec;
      const remaining = sec.controls.filter((c) => c.id !== liftedControlId);
      return remaining.length === sec.controls.length ? sec : { ...sec, controls: remaining };
    })
    .filter((sec) => sec.controls.length > 0 || Boolean(sec.optional));

  const designSections = allControlSections.filter(
    (sec) =>
      sec.tab === 'design' || (!sec.tab && (Boolean(sec.replacesRawStyles) || sec.role === 'dials')),
  );
  const propertiesSections = allControlSections.filter(
    (sec) =>
      sec.tab === 'properties' || (!sec.tab && !sec.replacesRawStyles && sec.role !== 'dials'),
  );
  const hasStructuredStyleSections = designSections.some((s) => Boolean(s.replacesRawStyles));
  const transitionSections = inspectorSections.filter((s) => s.role === 'transition');
  const stateSections = inspectorSections.filter((s) => s.role === 'state');
  const transitionSummary =
    transitionSections.length === 0 ? null : (transitionSections[0]?.summary ?? 'Edit');
  const transitionTitle = isEntityScope ? `Transition · ${scope.entity.name}` : 'Transition';

  const crossingFlash = lastCueFlash?.source === 'crossing';
  const playbackDrivers = playtest?.drivers ?? [];
  const playbackCues = playtest?.cues ?? [];
  const hasPlaybackSection =
    stateSections.length > 0 || playbackDrivers.length > 0 || playbackCues.length > 0;

  const activeEntryFile =
    env.getActivePcPagePath() ?? st.session.activePcPath ?? pcTree?.entry ?? pcInterface?.entry ?? null;
  const selectedPcNode = selectedEntityId
    ? resolvePcNodeByRuntimeId(pcTree, selectedEntityId, activeSceneIndex)
    : null;
  const selectedComponentNode = (() => {
    if (!pcTree || !selectedPcNode) return null;
    const containsVirt = (node: typeof selectedPcNode, targetVirt: string): boolean => {
      if (node.virtId === targetVirt) return true;
      return (node.children ?? []).some((ch) => containsVirt(ch, targetVirt));
    };
    return (
      pcTree.nodes.find(
        (n) =>
          n.kind === 'component' &&
          !n.isDocumentRoot &&
          containsVirt(n, selectedPcNode.virtId),
      ) ?? null
    );
  })();
  const selectedComponentInterface =
    (activeCompScope?.componentName
      ? pcInterface?.components?.find((c) => c.name === activeCompScope.componentName) ?? null
      : null) ??
    (selectedComponentNode
      ? pcInterface?.components?.find((c) => c.name === selectedComponentNode.label) ?? null
      : null);
  const activeCompVariants =
    activeCompScope &&
    selectedComponentInterface &&
    activeCompScope.componentName === selectedComponentInterface.name
      ? (activeCompScope.activeVariants ?? [])
      : [];

  const ensureComponentWorkshopEntered = (
    compName: string,
    compSourceId?: string | null,
    returnEntityId?: string | null,
  ) => {
    if (activeCompScope?.componentName === compName) return;
    enterComponentWorkshop({
      componentName: compName,
      componentSourceId: compSourceId,
      returnEntityId,
      activePcPath: activeEntryFile,
      pcTree,
      pcInterface,
      entityRows,
      project,
      stageRects,
      studio,
    });
  };

  const instanceComponent = (() => {
    const extractShadowOwnerId = (): string | null => {
      if (pcInspectedNode?.ownerInstanceSourceId) return pcInspectedNode.ownerInstanceSourceId;
      if (!selectedEntityId) return null;
      const afterScope = selectedEntityId.includes('::')
        ? selectedEntityId.slice(selectedEntityId.indexOf('::') + 2)
        : selectedEntityId;
      if (afterScope.includes('/')) return afterScope.split('/')[0]!.replace(/@\d+$/, '');
      if (afterScope.includes('.')) return afterScope.split('.')[0]!.replace(/@\d+$/, '');
      return null;
    };
    const shadowOwnerId = extractShadowOwnerId();
    const ownerNode =
      selectedPcNode &&
      (selectedPcNode.kind === 'instance' || selectedPcNode.kind === 'component') &&
      selectedPcNode.componentRef
        ? selectedPcNode
        : shadowOwnerId
          ? resolvePcNodeByRuntimeId(pcTree, shadowOwnerId, activeSceneIndex)
          : null;
    if (
      !ownerNode ||
      (ownerNode.kind !== 'instance' && ownerNode.kind !== 'component') ||
      !ownerNode.componentRef
    ) {
      return null;
    }
    const compName = ownerNode.componentRef;
    const bareName = bareComponentName(compName);
    const compMeta = pcInterface?.components?.find(
      (c) => c.name === bareName || c.name === compName,
    );
    const inspectedMatches =
      pcInspectedNode &&
      (pcInspectedNode.virtId === ownerNode.virtId ||
        pcInspectedNode.ownerInstanceVirtId === ownerNode.virtId);
    const resolvedFile =
      (inspectedMatches ? pcInspectedNode.componentFile : null) ??
      compMeta?.file ??
      ownerNode.sourceFile ??
      activeEntryFile ??
      null;
    return {
      name: compName,
      file: resolvedFile,
      propCount: compMeta?.props?.length ?? 0,
      variantCount: compMeta?.variants?.length ?? 0,
      onGoToComponent: () => {
        enterComponentWorkshop({
          componentName: compName,
          componentSourceId: ownerNode.componentSourceId,
          componentFile:
            (inspectedMatches ? pcInspectedNode.componentFile : null) ?? ownerNode.sourceFile,
          returnEntityId: selectedEntityId,
          activeVariants:
            inspectedMatches && pcInspectedNode.activeVariants?.length
              ? pcInspectedNode.activeVariants
              : undefined,
          activePcPath: activeEntryFile,
          pcTree,
          pcInterface,
          entityRows,
          project,
          stageRects,
          studio,
          onSelectPcPage: env.onSelectPcPage,
          fallbackSelectEntity: true,
        });
      },
    };
  })();

  const docVariants = pcInterface?.docVariants ?? [];
  const baseVariants = playtest?.variants ?? [];
  const componentVariants: VariantItem[] = selectedComponentInterface
    ? (selectedComponentInterface.variants ?? []).flatMap((v): VariantItem[] => {
        if (v.kind === 'exclusive' && v.states && v.states.length > 0) {
          return v.states.map((stName): VariantItem => ({
            id: `compVariant:${stName}`,
            label: stName,
            group: v.group ?? v.name,
            lifecycle: selectedComponentInterface.readOnly ? 'builtIn' : 'saved',
            active: activeCompVariants.includes(stName),
          }));
        }
        return [
          {
            id: `compVariant:${v.name}`,
            label: v.name,
            lifecycle: selectedComponentInterface.readOnly ? 'builtIn' : 'saved',
            kind: 'flag',
            active: activeCompVariants.includes(v.name),
            triggers: v.triggers,
          },
        ];
      })
    : [];

  const mergedVariants = selectedComponentInterface
    ? [
        ...componentVariants,
        ...docVariants
          .filter((dv) => !componentVariants.some((cv) => cv.label === dv.name))
          .map((dv) => ({
            id: `docVariant:${dv.name}`,
            label: dv.name.charAt(0).toUpperCase() + dv.name.slice(1),
            lifecycle: 'builtIn' as const,
            kind: 'flag' as const,
            active: activeDocVariants.includes(dv.name),
          })),
      ]
    : [
        ...baseVariants,
        ...docVariants
          .filter(
            (dv) => !baseVariants.some((v) => v.id === dv.name || v.id === `docVariant:${dv.name}`),
          )
          .map((dv) => ({
            id: `docVariant:${dv.name}`,
            label: dv.name.charAt(0).toUpperCase() + dv.name.slice(1),
            lifecycle: 'builtIn' as const,
            kind: 'flag' as const,
            active: activeDocVariants.includes(dv.name),
          })),
      ];

  const stripPrefixLabel = (name: string, prefix: string): string => {
    const rest = name.startsWith(prefix) ? name.slice(prefix.length) : name;
    return rest ? rest.charAt(0).toUpperCase() + rest.slice(1) : name;
  };
  const isPaperclipTarget = Boolean(pcInterface || pcPages.length > 0);
  const previewEnv: PreviewEnvProps | null = isPaperclipTarget
    ? {
        activeDocVariants,
        hasDarkVariant: docVariants.some((dv) => dv.name === 'dark'),
        pageVariants: docVariants
          .filter((dv) => /^page[A-Z]/.test(dv.name) && dv.name !== 'pageWhite')
          .map((dv) => ({ id: dv.name, label: stripPrefixLabel(dv.name, 'page') })),
        accentVariants: docVariants
          .filter((dv) => /^accent[A-Z]/.test(dv.name) && dv.name !== 'accentWhite')
          .map((dv) => ({ id: dv.name, label: stripPrefixLabel(dv.name, 'accent') })),
        previewViewportWidth,
        onToggleDocVariant: (name, exclusivePeers) =>
          studio.contexts.stage.in.docVariantToggled({
            name,
            exclusivePeers: exclusivePeers ?? null,
          }),
        onSelectViewportWidth: (widthPx) =>
          studio.contexts.stage.in.previewViewportWidthSelected({ widthPx: widthPx ?? null }),
      }
    : null;

  const statesConfig: RightPanelStatesConfig = {
    isEntityScope: isEntityScope && !selectedComponentInterface,
    scopeLabel: selectedComponentInterface?.name ?? null,
    previewEnv,
    instanceComponent:
      instanceComponent &&
      !pcInspectedNode?.isExternal &&
      bareComponentName(instanceComponent.name) !== selectedComponentInterface?.name
        ? instanceComponent
        : null,
    entityStates: selectedComponentInterface ? null : entityStates,
    variants: mergedVariants,
    variantCombos: selectedComponentInterface ? [] : (playtest?.variantCombos ?? []),
    supportsExplore: selectedComponentInterface
      ? false
      : Boolean(playtest && (playtest.supportsRoll || playtest.supportsSweep)),
    supportsSave: selectedComponentInterface
      ? Boolean(env.onPcLayerMutate) && !selectedComponentInterface.readOnly
      : Boolean(playtest?.supportsSaveVariant),
    supportsMultiSurface: selectedComponentInterface
      ? false
      : Boolean(playtest?.supportsMultiSurface),
    activePopover: designPopover,
    onTogglePopover: (popover) =>
      studio.contexts.studioShell.in.designPopoverToggled({ popover }),
    onSelectVariant: (variantIndex) => studio.actions.tapScene(variantIndex),
    onToggleVariant: (variantId, active, grp) => {
      if (variantId.startsWith('compVariant:') && selectedComponentInterface) {
        const name = variantId.slice('compVariant:'.length);
        const groupDecl = grp
          ? (selectedComponentInterface.variants ?? []).find(
              (v) => v.kind === 'exclusive' && (v.group === grp || v.name === grp),
            )
          : undefined;
        ensureComponentWorkshopEntered(
          selectedComponentInterface.name,
          selectedComponentNode?.sourceId ?? null,
          selectedEntityId,
        );
        studio.contexts.selection.in.componentVariantToggled({
          name,
          exclusiveGroupStates: groupDecl?.states?.length ? groupDecl.states : null,
          stack: false,
        });
        return;
      }
      if (variantId.startsWith('docVariant:')) {
        studio.contexts.stage.in.docVariantToggled({
          name: variantId.slice('docVariant:'.length),
          exclusivePeers: null,
        });
        return;
      }
      studio.actions.toggleVariant(variantId, active, grp ?? undefined);
    },
    onSelectVariantCombo: (variantIds) => {
      const compNames = variantIds
        .filter((id) => id.startsWith('compVariant:'))
        .map((id) => id.slice('compVariant:'.length));
      const docNames = variantIds
        .filter((id) => id.startsWith('docVariant:'))
        .map((id) => id.slice('docVariant:'.length));
      if (compNames.length > 0 || docNames.length > 0 || selectedComponentInterface) {
        if (selectedComponentInterface) {
          ensureComponentWorkshopEntered(
            selectedComponentInterface.name,
            selectedComponentNode?.sourceId ?? null,
            selectedEntityId,
          );
          studio.contexts.selection.in.componentVariantsReset();
          for (const name of compNames) {
            studio.contexts.selection.in.componentVariantToggled({
              name,
              exclusiveGroupStates: null,
              stack: true,
            });
          }
        }
        if (docNames.length > 0) {
          studio.actions.resetVariants();
          for (const name of docNames) {
            studio.contexts.stage.in.docVariantToggled({ name, exclusivePeers: null });
          }
        }
        return;
      }
      studio.actions.selectVariantCombo(variantIds);
    },
    onRemoveVariantCombo: (comboId) => studio.actions.removeVariantCombo(comboId),
    onResetVariants: () => {
      if (activeCompScope) studio.contexts.selection.in.componentVariantsReset();
      studio.actions.resetVariants();
    },
    onSaveCurrentVariant: (label) => {
      if (selectedComponentInterface && env.onPcLayerMutate) {
        const name = toVariantIdentifier(
          label,
          selectedComponentInterface.variants?.length ?? 0,
        );
        env.onPcLayerMutate(
          { op: 'addVariant', component: selectedComponentInterface.name, name },
          `Add variant ${name}`,
        );
        ensureComponentWorkshopEntered(
          selectedComponentInterface.name,
          selectedComponentNode?.sourceId ?? null,
          selectedEntityId,
        );
        if (!activeCompVariants.includes(name)) {
          studio.contexts.selection.in.componentVariantToggled({
            name,
            exclusiveGroupStates: null,
            stack: false,
          });
        }
        return;
      }
      studio.actions.saveVariant(label);
    },
    onRenameVariant: selectedComponentInterface
      ? undefined
      : (variantId, label) => studio.actions.renameVariant(variantId, label),
    onRemoveVariant: (variantId) => {
      if (selectedComponentInterface && variantId.startsWith('compVariant:') && env.onPcLayerMutate) {
        const clicked = variantId.slice('compVariant:'.length);
        const ownerDecl = (selectedComponentInterface.variants ?? []).find(
          (v) =>
            v.name === clicked ||
            (v.kind === 'exclusive' && Array.isArray(v.states) && v.states.includes(clicked)),
        );
        const declName = ownerDecl?.name ?? clicked;
        env.onPcLayerMutate(
          { op: 'removeVariant', component: selectedComponentInterface.name, name: declName },
          `Remove variant ${declName}`,
        );
        const toDeactivate =
          ownerDecl?.kind === 'exclusive' && Array.isArray(ownerDecl.states)
            ? ownerDecl.states
            : [declName];
        for (const activeName of toDeactivate) {
          if (activeCompVariants.includes(activeName)) {
            studio.contexts.selection.in.componentVariantToggled({
              name: activeName,
              exclusiveGroupStates: null,
              stack: true,
            });
          }
        }
        return;
      }
      studio.actions.removeVariant(variantId);
    },
    onOpenVariantAsCanvas: (variantId) => studio.actions.openVariantAsCanvas(variantId),
  };

  const transitionConfig: RightPanelTransitionConfig | null =
    transitionSections.length > 0
      ? { title: transitionTitle, summary: transitionSummary, sections: transitionSections }
      : null;

  const triggersConfig: RightPanelTriggersConfig | null =
    playtest && hasPlaybackSection
      ? {
          stateSections,
          drivers: playbackDrivers,
          cues: playbackCues,
          crossingFlash,
          flashedCueId: lastCueFlash?.cueId ?? null,
          onDriverChange: (driver, value) => studio.actions.changeDriver(driver, value),
          onFireCue: (cueId) => studio.actions.fireCue(cueId),
        }
      : null;

  const popoverConfig: RightPanelPopoverConfig | null =
    designPopover && (designPopover === 'explore' || transitionSections.length > 0)
      ? {
          kind: designPopover,
          playtest,
          rollMode,
          morphAlpha,
          transitionSections,
          transitionTitle,
          onClose: () => studio.contexts.studioShell.in.designPopoverToggled({ popover: null }),
          onChangeRollMode: (m) => studio.contexts.stage.in.rollModeChanged({ mode: m }),
          onRoll: () => studio.actions.rollParams(rollMode),
          onSweep: (count, explore) => studio.actions.sweepCandidates(count, explore),
          onPreviewCandidate: (cid) => studio.actions.previewCandidate(cid),
          onApplyCandidate: (cid, subset) => studio.actions.applyCandidate(cid, subset),
          onPromoteCandidate: (cid, label) => studio.actions.promoteCandidate(cid, label),
          onMorphCandidates: (fromId, toId, t) => studio.actions.morphCandidates(fromId, toId, t),
          onSaveCurrentVariant: (label) => studio.actions.saveVariant(label),
        }
      : null;

  const canonicalColorTarget = resolveCanonicalColorTokenTarget(
    pcInterface,
    pcPages,
    activeEntryFile,
  );
  const colorTokenTargetLabel = canonicalColorTarget?.displayFile ?? null;
  const activePcSourceId = activePcNode?.sourceId ?? null;
  const pcSlotInfo = pcInspectedNode?.slotInfo ?? null;
  const pcTextValue =
    pcInspectedNode?.text !== undefined && pcInspectedNode?.text !== null
      ? formatPcValue(pcInspectedNode.text)
      : null;

  const handleActivateVariant = (variantNames: string[]) => {
    for (const rawName of variantNames) {
      const name = rawName.includes('.') ? rawName.split('.').pop()! : rawName;
      if (!name) continue;
      const isCompVariant = Boolean(
        selectedComponentInterface?.variants?.some(
          (v) => v.name === name || (v.states ?? []).includes(name),
        ),
      );
      if (isCompVariant) {
        if (!activeCompVariants.includes(name)) {
          studio.contexts.selection.in.componentVariantToggled({
            name,
            exclusiveGroupStates: null,
            stack: variantNames.length > 1,
          });
        }
      } else if (docVariants.some((dv) => dv.name === name) || !selectedComponentInterface) {
        if (!activeDocVariants.includes(name)) {
          studio.contexts.stage.in.docVariantToggled({ name, exclusivePeers: null });
        }
      } else if (!activeCompVariants.includes(name)) {
        studio.contexts.selection.in.componentVariantToggled({
          name,
          exclusiveGroupStates: null,
          stack: variantNames.length > 1,
        });
      }
    }
  };

  const pcGlobalTargetSuggestions: string[] =
    pcInterface?.target === 'swiftui'
      ? ['Button', 'TextField', 'Toggle', 'Label', 'Picker', 'List', 'ProgressView']
      : pcInterface?.target === 'compose'
        ? ['Text', 'Link']
        : ['a', 'h1, h2', 'blockquote', 'code', 'p', 'button'];

  const selectedFrameRect =
    targetEntityId && stageRects[targetEntityId] ? stageRects[targetEntityId] : null;
  const isRootFrameSelection = Boolean(targetEntityId && /^frame:\d+$/.test(targetEntityId));
  const effectivePcProjectIndex = env.getPcProjectIndex() ?? st.session.pcProjectIndex;

  const pcUsedBy: PcInspectorUsedByItem[] = (() => {
    const out: PcInspectorUsedByItem[] = [];
    if (!activeEntryFile) return out;
    const selectedCompName =
      pcTree?.nodes.find((n) => n.sourceId === activePcSourceId)?.label ??
      (activePcNode?.tag && /^[A-Z]/.test(activePcNode.tag) ? activePcNode.tag : null);
    if (selectedCompName && effectivePcProjectIndex?.componentUsedBy) {
      const hits =
        effectivePcProjectIndex.componentUsedBy[`${activeEntryFile}::${selectedCompName}`];
      for (const h of hits ?? []) {
        out.push({ file: h.file, component: h.component, nodeId: h.nodeId ?? null });
      }
    }
    if (out.length === 0 && effectivePcProjectIndex?.importersByFile) {
      for (const importer of effectivePcProjectIndex.importersByFile[activeEntryFile] ?? []) {
        out.push({ file: importer, component: null });
      }
    }
    return out;
  })();

  const activeImplementsContract =
    pcInspectedNode?.implementsContract ?? selectedComponentInterface?.implements ?? null;
  const activeComponentNameForSwitch =
    selectedComponentInterface?.name ?? pcInspectedNode?.componentRef ?? pcInspectedNode?.name ?? '';
  const TARGET_DISPLAY_LABELS: Record<string, string> = {
    html: 'Web',
    swiftui: 'iOS',
    compose: 'Android',
  };
  const pcTargetSiblings: PcTargetSibling[] = activeImplementsContract
    ? pcPages
        .filter((p) => Boolean(p.target) && p.target in TARGET_DISPLAY_LABELS)
        .map((p) => ({
          target: p.target,
          label: TARGET_DISPLAY_LABELS[p.target] ?? p.label ?? p.target,
          file: p.path,
          componentName: activeComponentNameForSwitch,
          active: p.active || p.path === activeEntryFile,
          errorCount: pcDiagnostics.filter(
            (d) =>
              d.severity === 'error' &&
              (d.file === p.path || d.file.endsWith(`/${p.path}`)),
          ).length,
        }))
    : [];

  const supportsComputed =
    env.engineRegistry.get(project.targetId ?? pcInterface?.target ?? '')?.capabilities
      .supportsComputedProps ??
    getEngineCapabilities(project.targetId ?? pcInterface?.target)?.supportsComputedProps ??
    true;

  const hasSessionClient = Boolean(env.getSessionClient());
  const selectedTreePcNode =
    selectedEntityId && pcTree
      ? resolvePcNodeByRuntimeId(pcTree, selectedEntityId, activeSceneIndex)
      : null;
  const activeNodeLockPath =
    env.onToggleFieldLock && hasSessionClient && (selectedTreePcNode || activePcSourceId)
      ? resolveCanonicalLayerLockPath({
          pcNode: selectedTreePcNode,
          fallbackSourceId: activePcSourceId,
          fallbackKind: activePcNode?.kind ?? null,
          fallbackName: activePcNode?.name || selectedDisplayLabel || null,
          fallbackFilePath:
            selectedTreePcNode?.sourceFile ??
            pcTree?.entry ??
            activePcNode?.sourceFile ??
            activeEntryFile ??
            project.pcPath ??
            null,
          designId: project.id || 'main',
          entityId: selectedEntityId,
        })
      : null;
  const activeNodeLocked = activeNodeLockPath
    ? resolveFieldLockStatus(st.session.fieldLocks, activeNodeLockPath).locked
    : false;

  const pcPanelDataBase = {
    nodeId: activePcSourceId,
    nodeName: activePcNode?.name || selectedTreePcNode?.label || selectedDisplayLabel || '',
    nodeTag: activePcNode?.tag ?? null,
    lockPath: activeNodeLockPath,
    locked: activeNodeLocked,
    activeVariantCombo: variantComboForEdit,
    implementsContract: activeImplementsContract,
    targetSiblings: pcTargetSiblings,
    modes: pcInspectedNode?.modes ?? [],
    availableModes: pcInspectedNode?.availableModes ?? [],
    frameBounds: isRootFrameSelection ? selectedFrameRect : null,
    styles: pcStyles,
    inheritedAndInactiveStyles: pcInheritedAndInactiveStyles,
    pseudoStyles: pcPseudoStyles,
    globalStyles: pcGlobalStyles,
    globalTargetSuggestions: pcGlobalTargetSuggestions,
    attributes: pcAttrs,
    usedBy: pcUsedBy,
    tokenSuggestions: pcTokenSuggestions,
    isReadOnly: pcStyleIsReadOnly,
    isFallbackPreview: pcIsFallbackPreview,
    externalInfo: activePcNode?.isExternal
      ? {
          source: activePcNode.externalSource || activePcNode.componentFile || 'External library',
          editableStyleGroups: activePcNode.editableStyleGroups ?? [],
        }
      : null,
    slotInfo: pcSlotInfo,
    textValue:
      pcInspectedNode?.kind === 'text' && hasStructuredStyleSections ? null : pcTextValue,
    warnings: [],
    diagnostics: [],
    suppressDiagnosticsCard: true,
    styleSectionTitle:
      activePcNode?.kind === 'slot'
        ? 'Ambient Style'
        : hasStructuredStyleSections
          ? 'All Declarations'
          : 'Style',
    defaultStyleCollapsed: activePcNode?.kind === 'slot' ? false : hasStructuredStyleSections,
  };

  const pcCallbacks: PcPropertiesPanelCallbacks = {
    onRenameNode:
      env.onPcLayerMutate && !pcIsReadOnly
        ? (nodeId, nextName) =>
            env.onPcLayerMutate!(
              { op: 'renameNode', nodeId, name: nextName },
              `Rename to ${nextName}`,
            )
        : undefined,
    onSwitchTarget: env.onSelectPcPage
      ? (file, compName) => env.onSelectPcPage!(file, compName || undefined)
      : undefined,
    onSetModes:
      env.onPcLayerMutate && !pcIsReadOnly
        ? (elementId, nextModes) => {
            if (nextModes.length === 0) {
              env.onPcLayerMutate!(
                { op: 'removeElementArg', elementId, arg: 'mode' },
                'Clear frame mode',
              );
              return;
            }
            const toModeExpr = (ref: string): PcExpr => ({
              kind: 'var',
              value: { segments: ref.split('.').filter(Boolean) },
            });
            const value: PcExpr =
              nextModes.length === 1
                ? toModeExpr(nextModes[0]!)
                : { kind: 'list', value: nextModes.map(toModeExpr) };
            env.onPcLayerMutate!(
              { op: 'setElementArg', elementId, arg: 'mode', value },
              `Set mode: ${nextModes.join(', ')}`,
            );
          }
        : undefined,
    onSetFrameBounds:
      env.onPcLayerMutate && !pcIsReadOnly
        ? (nodeId, bounds) =>
            env.onPcLayerMutate!(
              {
                op: 'setFrameBounds',
                targetId: nodeId,
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
              },
              'Resize frame',
            )
        : undefined,
    onOverrideSlot: env.onOverridePcSlot,
    onResetSlot: env.onPcLayerMutate
      ? (insertId, slotName) =>
          env.onPcLayerMutate!({ op: 'deleteNode', nodeId: insertId }, `Reset ${slotName} slot`)
      : undefined,
    onSetTextValue:
      env.onPcLayerMutate && pcInspectedNode?.kind === 'text'
        ? (textId, nextText) =>
            env.onPcLayerMutate!(
              { op: 'setTextValue', textId, value: { kind: 'str', value: nextText } },
              'Edit text',
            )
        : undefined,
    onSetStyleDecl: env.onPcLayerMutate
      ? (elementId, property, rawValue) => {
          const existingDecl = activePcNode?.styles?.[property];
          const ownerInstId = activePcNode?.ownerInstanceSourceId ?? null;
          const overridePath =
            existingDecl?.origin.kind === 'override'
              ? existingDecl.origin.path
              : ownerInstId && activePcNode?.name
                ? [activePcNode.name]
                : null;
          if (ownerInstId && overridePath && overridePath.length > 0) {
            env.onPcLayerMutate!(
              {
                op: 'setOverrideStyleDecl',
                instanceId: ownerInstId,
                path: overridePath,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                property,
                value: parseRawToPcExpr(rawValue),
              },
              `Override ${property}`,
            );
            return;
          }
          if (activePcNode?.kind === 'slot') {
            env.onPcLayerMutate!(
              {
                op: 'setSlotStyleDecl',
                slotId: elementId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                property,
                value: parseRawToPcExpr(rawValue),
              },
              `Set slot ${property}`,
            );
            return;
          }
          env.onPcLayerMutate!(
            {
              op: 'setElementStyleDecl',
              elementId,
              ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
              property,
              value: parseRawToPcExpr(rawValue),
            },
            `Set ${property}`,
          );
        }
      : undefined,
    onRemoveStyleDecl: env.onPcLayerMutate
      ? (elementId, property) => {
          const existingDecl = activePcNode?.styles?.[property];
          const ownerInstId = activePcNode?.ownerInstanceSourceId ?? null;
          if (ownerInstId && existingDecl?.origin.kind === 'override') {
            env.onPcLayerMutate!(
              {
                op: 'removeOverrideStyleDecl',
                instanceId: ownerInstId,
                path: existingDecl.origin.path,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                property,
              },
              `Reset override ${property}`,
            );
            return;
          }
          if (activePcNode?.kind === 'slot') {
            env.onPcLayerMutate!(
              {
                op: 'removeSlotStyleDecl',
                slotId: elementId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                property,
              },
              `Remove slot ${property}`,
            );
            return;
          }
          env.onPcLayerMutate!(
            {
              op: 'removeElementStyleDecl',
              elementId,
              ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
              property,
            },
            `Remove ${property}`,
          );
        }
      : undefined,
    onSetPseudoStyleDecl:
      env.onPcLayerMutate && !activePcNode?.isExternal && supportsComputed
        ? (elementId, pseudo, property, rawValue) =>
            env.onPcLayerMutate!(
              {
                op: 'setElementPseudoStyleDecl',
                elementId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                pseudo,
                property,
                value: parseRawToPcExpr(rawValue),
              },
              `Set ${pseudo} ${property}`,
            )
        : undefined,
    onRemovePseudoStyleDecl:
      env.onPcLayerMutate && !activePcNode?.isExternal && supportsComputed
        ? (elementId, pseudo, property) =>
            env.onPcLayerMutate!(
              {
                op: 'removeElementPseudoStyleDecl',
                elementId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                pseudo,
                property,
              },
              `Remove ${pseudo} ${property}`,
            )
        : undefined,
    onSetGlobalStyleDecl:
      env.onPcLayerMutate && !activePcNode?.isExternal
        ? (nodeId, globalTarget, property, rawValue) =>
            env.onPcLayerMutate!(
              {
                op: 'setNodeGlobalStyleDecl',
                nodeId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                globalTarget,
                property,
                value: parseRawToPcExpr(rawValue),
              },
              `Set global "${globalTarget}" ${property}`,
            )
        : undefined,
    onRemoveGlobalStyleDecl:
      env.onPcLayerMutate && !activePcNode?.isExternal
        ? (nodeId, globalTarget, property) =>
            env.onPcLayerMutate!(
              {
                op: 'removeNodeGlobalStyleDecl',
                nodeId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                globalTarget,
                property,
              },
              `Remove global "${globalTarget}" ${property}`,
            )
        : undefined,
    onSetAttr: env.onPcLayerMutate
      ? (elementId, arg, rawValue) =>
          env.onPcLayerMutate!(
            { op: 'setElementArg', elementId, arg, value: parseRawToPcExpr(rawValue) },
            `Set ${arg}`,
          )
      : undefined,
    onRemoveAttr: env.onPcLayerMutate
      ? (elementId, arg) =>
          env.onPcLayerMutate!({ op: 'removeElementArg', elementId, arg }, `Remove ${arg}`)
      : undefined,
    onJumpToUsedBy: env.onSelectPcPage
      ? (item) => env.onSelectPcPage!(item.file, item.component ?? undefined, item.nodeId ?? undefined)
      : undefined,
    onActivateVariant: handleActivateVariant,
    onJumpToSource: env.onSelectPcPage
      ? (file, comp) => env.onSelectPcPage!(file, comp ?? undefined)
      : undefined,
  };

  const pcDesignData: PcPropertiesPanelData | null = activePcNode
    ? { ...pcPanelDataBase, mode: 'design' }
    : null;
  const pcPropsData: PcPropertiesPanelData | null =
    activePcNode || pcUsedBy.length > 0 ? { ...pcPanelDataBase, mode: 'properties' } : null;

  const styleMixinBundle: {
    data: PcStyleMixinInspectorData;
    callbacks: PcStyleMixinInspectorCallbacks;
  } | null =
    selectedStyleMixin && pcInspectedStyleMixin
      ? (() => {
          const mixin = pcInspectedStyleMixin;
          const activeVar = selectedStyleMixin.activeVariant ?? null;
          const activeCombo = activeVar ? activeVar.split('+').filter(Boolean) : [];
          const mapDecls = (rec: Record<string, PcEvaluatedValue>): PcInspectorStyleItem[] =>
            Object.entries(rec).map(([property, val]) => {
              const cls = classifyPcOrigin(val);
              return {
                property,
                displayValue: formatPcValue(val),
                originKind: cls.kind,
                originSummary: cls.summary,
                removable: val.origin.kind === 'baseStyle' || val.origin.kind === 'variantStyle',
              };
            });
          const portableTriggers = [
            'hover', 'focus', 'active', 'focusVisible', 'focusWithin', 'disabled',
            'checked', 'open', 'dark', 'highContrast', 'reducedMotion', 'reducedTransparency', 'rtl',
          ];
          const availableStateOptions = Array.from(
            new Set([...portableTriggers, ...docVariants.map((v) => v.name)]),
          );
          const previewCss: Record<string, string | number> = {};
          const previewKeys: Record<string, string> = {
            background: 'background', backgroundColor: 'backgroundColor', 'background-color': 'backgroundColor',
            color: 'color', border: 'border', borderColor: 'borderColor', 'border-color': 'borderColor',
            borderWidth: 'borderWidth', 'border-width': 'borderWidth', borderStyle: 'borderStyle',
            borderRadius: 'borderRadius', 'border-radius': 'borderRadius', padding: 'padding',
            fontSize: 'fontSize', 'font-size': 'fontSize', fontWeight: 'fontWeight', 'font-weight': 'fontWeight',
            letterSpacing: 'letterSpacing', lineHeight: 'lineHeight', boxShadow: 'boxShadow',
            'box-shadow': 'boxShadow', opacity: 'opacity',
          };
          for (const [k, val] of Object.entries(mixin.styles ?? {})) {
            const cssKey = previewKeys[k];
            if (!cssKey) continue;
            const raw = val.value;
            if (typeof raw === 'string' && raw.trim()) previewCss[cssKey] = raw;
            else if (typeof raw === 'number' && Number.isFinite(raw)) previewCss[cssKey] = raw;
          }
          if (previewCss.borderColor && !previewCss.borderStyle) {
            previewCss.borderStyle = 'solid';
            if (!previewCss.borderWidth) previewCss.borderWidth = '1px';
          }
          return {
            data: {
              name: mixin.name,
              sourceFile: mixin.sourceFile,
              isPublic: mixin.isPublic,
              target: mixin.target,
              reuseCount: mixin.reuseCount,
              extendsList: mixin.extends,
              activeVariant: activeVar,
              nestedVariants: mixin.nestedVariants ?? [],
              availableStateOptions,
              styles: mapDecls(mixin.styles ?? {}),
              pseudoStyles: Object.entries(mixin.pseudoStyles ?? {}).map(([pseudo, decls]) => ({
                pseudo,
                styles: mapDecls(decls),
              })),
              globalStyles: Object.entries(mixin.globalStyles ?? {}).map(([target, decls]) => ({
                target,
                styles: mapDecls(decls),
              })),
              globalTargetSuggestions:
                mixin.target === 'swiftui'
                  ? ['Button', 'TextField', 'Toggle', 'Label', 'Picker', 'List', 'ProgressView']
                  : mixin.target === 'compose'
                    ? ['Text', 'Link']
                    : ['a', 'h1, h2', 'blockquote', 'code', 'p', 'button', '> li'],
              tokenSuggestions: pcTokenSuggestions,
              previewCss,
            },
            callbacks: {
              onSelectVariant: (nextVar) =>
                studio.contexts.stage.in.styleMixinSelected({
                  mixin: { ...selectedStyleMixin, activeVariant: nextVar },
                }),
              onClose: () => studio.contexts.stage.in.styleMixinSelected({ mixin: null }),
              onSetDecl: env.onPcLayerMutate
                ? (property, rawValue) =>
                    env.onPcLayerMutate!(
                      {
                        op: 'setStyleMixinNestedDecl',
                        mixinName: mixin.name,
                        ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                        property,
                        value: parseRawToPcExpr(rawValue),
                      },
                      `Set ${mixin.name}.${property}`,
                    )
                : undefined,
              onRemoveDecl: env.onPcLayerMutate
                ? (property) =>
                    env.onPcLayerMutate!(
                      {
                        op: 'removeStyleMixinNestedDecl',
                        mixinName: mixin.name,
                        ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                        property,
                      },
                      `Remove ${mixin.name}.${property}`,
                    )
                : undefined,
              onSetPseudoDecl: env.onPcLayerMutate
                ? (pseudo, property, rawValue) =>
                    env.onPcLayerMutate!(
                      {
                        op: 'setStyleMixinNestedDecl',
                        mixinName: mixin.name,
                        ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                        pseudo,
                        property,
                        value: parseRawToPcExpr(rawValue),
                      },
                      `Set ${mixin.name}${pseudo}.${property}`,
                    )
                : undefined,
              onRemovePseudoDecl: env.onPcLayerMutate
                ? (pseudo, property) =>
                    env.onPcLayerMutate!(
                      {
                        op: 'removeStyleMixinNestedDecl',
                        mixinName: mixin.name,
                        ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                        pseudo,
                        property,
                      },
                      `Remove ${mixin.name}${pseudo}.${property}`,
                    )
                : undefined,
              onSetGlobalDecl: env.onPcLayerMutate
                ? (globalTarget, property, rawValue) =>
                    env.onPcLayerMutate!(
                      {
                        op: 'setStyleMixinNestedDecl',
                        mixinName: mixin.name,
                        ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                        globalTarget,
                        property,
                        value: parseRawToPcExpr(rawValue),
                      },
                      `Set ${mixin.name} global "${globalTarget}".${property}`,
                    )
                : undefined,
              onRemoveGlobalDecl: env.onPcLayerMutate
                ? (globalTarget, property) =>
                    env.onPcLayerMutate!(
                      {
                        op: 'removeStyleMixinNestedDecl',
                        mixinName: mixin.name,
                        ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                        globalTarget,
                        property,
                      },
                      `Remove ${mixin.name} global "${globalTarget}".${property}`,
                    )
                : undefined,
            },
          };
        })()
      : null;

  const batchSummary = isMultiSelect
    ? resolveEditableBatchPcTargets(pcTree, selectedEntityIds, activeSceneIndex)
    : { targets: [], skippedCount: 0 };
  const nonPcDeletableIds =
    isMultiSelect && !pcTree
      ? selectedEntityIds.filter((id) => entityRows.some((e) => e.id === id))
      : [];
  const batchDeleteCount = batchSummary.targets.length || nonPcDeletableIds.length;
  const multiSelectConfig: RightPanelMultiSelectConfig | null = isMultiSelect
    ? {
        items: multiSelectedItems,
        hideChat,
        duplicateCount: env.onPcLayerMutate ? batchSummary.targets.length : 0,
        deleteCount: batchDeleteCount,
        skippedCount: batchSummary.skippedCount,
        onClear: () => studio.actions.selectEntity(null),
        onSoloSelect: (id) => studio.actions.selectEntity(id),
        onRemoveItem: (id) => studio.actions.removeEntitySelection(id),
        onAskAi: () => studio.contexts.studioShell.in.rightTabSelected({ tab: 'chat' }),
        onDuplicate:
          batchSummary.targets.length > 0 && env.onPcLayerMutate
            ? () => {
                env.onPcLayerMutate!(
                  batchSummary.targets.map((t) => ({ op: 'duplicateNode', nodeId: t.sourceId })),
                  `Duplicate ${batchSummary.targets.length} items`,
                );
              }
            : undefined,
        onDelete:
          batchDeleteCount > 0
            ? () => {
                if (batchSummary.targets.length > 0 && env.onPcLayerMutate) {
                  env.onPcLayerMutate(
                    batchSummary.targets.map((t) => ({ op: 'deleteNode', nodeId: t.sourceId })),
                    `Delete ${batchSummary.targets.length} items`,
                  );
                  studio.actions.selectEntity(null);
                } else {
                  for (const id of nonPcDeletableIds) studio.actions.deleteEntity(id);
                }
              }
            : undefined,
      }
    : null;

  const normPcPath = (p?: string | null) => (p ?? '').replace(/^\/+/, '').replace(/^pc\//, '');
  const activeNormEntry = normPcPath(activeEntryFile);
  const ifaceNormEntry = normPcPath(pcInterface?.entry);
  const treeRootComps =
    pcTree && (!activeNormEntry || normPcPath(pcTree.entry) === activeNormEntry)
      ? pcTree.nodes.filter((n) => n.kind === 'component')
      : [];
  const ifaceMatchesActive =
    !activeNormEntry || !ifaceNormEntry || ifaceNormEntry === activeNormEntry;
  const rawPageComps = ifaceMatchesActive
    ? (pcInterface?.components ?? [])
        .filter((c) => {
          if (!c.file) return true;
          const cf = normPcPath(c.file);
          return activeNormEntry ? cf === activeNormEntry : !ifaceNormEntry || cf === ifaceNormEntry;
        })
        .map((c) => c.name)
    : treeRootComps.map((n) => bareComponentName(n.label) ?? n.label);
  const pageCompNames =
    rawPageComps.length > 0
      ? rawPageComps
      : treeRootComps.map((n) => bareComponentName(n.label) ?? n.label);
  const pageArtboards = pageCompNames.map((name, idx) => {
    const frameId = `frame:${idx}`;
    const rect = stageRects[frameId] ?? null;
    return {
      id: frameId,
      name,
      width: rect ? Math.round(rect.width) : null,
      height: rect ? Math.round(rect.height) : null,
      rect,
    };
  });
  const pageColorTokens = extractColorTokenSwatches(pcInterface).slice(0, 18);
  // Resolve canonical declaring file + authored token name from the server's semantic graph (`R3-P1-05`).
  // Never guess `activeEntryFile` + CSS alias-prefixed display name (`t-accent`) — hide lock when unresolved.
  const tokenOriginByName = new Map<string, { file: string; declaredName: string }>();
  for (const tok of pcInterface?.tokens ?? []) {
    if (tok.name && tok.file && tok.declaredName) {
      tokenOriginByName.set(tok.name, { file: tok.file, declaredName: tok.declaredName });
    }
  }
  const pageOverview: PageOverviewData | null =
    !isMultiSelect &&
    !pcDesignData &&
    designSections.length === 0 &&
    (pageArtboards.length > 0 || pageColorTokens.length > 0)
      ? {
          fileLabel: (activeEntryFile ?? project.title).replace(/^pc\//, ''),
          artboards: pageArtboards.map((a) => ({
            id: a.id,
            name: a.name,
            width: a.width,
            height: a.height,
          })),
          swatches: pageColorTokens.map((t) => {
            const origin = tokenOriginByName.get(t.name);
            const lockPath =
              env.onToggleFieldLock && hasSessionClient && origin
                ? buildPcTokenLockPath(origin.file, origin.declaredName, { isPcRelative: true })
                : null;
            const locked = lockPath
              ? resolveFieldLockStatus(st.session.fieldLocks, lockPath).locked
              : false;
            return { name: t.name, value: t.value, lockPath, locked };
          }),
        }
      : null;

  const hideNormalInspector = isMultiSelect || Boolean(styleMixinBundle);

  return {
    width,
    onResize: (nextWidth) =>
      studio.contexts.studioShell.in.panelResized({ side: 'right', width: nextWidth }),
    activeTab,
    hideChat,
    scopeTitle: isMultiSelect
      ? `${selectedEntityIds.length} items selected`
      : selectedStyleMixin
        ? `style ${selectedStyleMixin.name}`
        : scopeTitle,
    canStepBack: isMultiSelect || Boolean(selectedStyleMixin) || scope.kind !== 'project',
    onSelectTab: (tab) => studio.contexts.studioShell.in.rightTabSelected({ tab }),
    onToggleOpen: () => studio.contexts.studioShell.in.panelToggled({ side: 'right' }),
    onStepBack: () => {
      if (selectedStyleMixin) studio.contexts.stage.in.styleMixinSelected({ mixin: null });
      else studio.contexts.selection.in.unwindRequested();
    },
    diagnostics: pcDiagnostics,
    designSections: hideNormalInspector ? EMPTY_INSPECTOR_SECTIONS : designSections,
    propertiesSections: hideNormalInspector ? EMPTY_INSPECTOR_SECTIONS : propertiesSections,
    inspectorCallbacks: {
      onChange: handleInspectorChange,
      onReset: (targetId, controlId) =>
        studio.actions.resetInspectorControl(targetId, controlId),
      onToggleLock: (_targetId, controlId, locked) =>
        studio.actions.toggleInspectorLock(controlId, locked),
      onActivateVariant: handleActivateVariant,
      onJumpToSource: env.onSelectPcPage
        ? (file, comp) => env.onSelectPcPage!(file, comp ?? undefined)
        : undefined,
      onControlDragStateChange: env.onControlDragStateChange,
      onSaveColorToken: env.onSaveColorToken,
      colorTokenTargetLabel,
    },
    statesConfig: hideNormalInspector ? null : statesConfig,
    multiSelectConfig,
    transitionConfig: hideNormalInspector ? null : transitionConfig,
    triggersConfig: isMultiSelect ? null : triggersConfig,
    popoverConfig: hideNormalInspector ? null : popoverConfig,
    pcDesignData: isMultiSelect ? null : pcDesignData,
    pcPropsData: isMultiSelect ? null : pcPropsData,
    pcCallbacks,
    styleMixinData: isMultiSelect ? null : (styleMixinBundle?.data ?? null),
    styleMixinCallbacks: styleMixinBundle?.callbacks,
    pageOverview,
    onFitAll: () => studio.actions.resetZoom(),
    onSelectArtboard: (id) => {
      studio.actions.selectEntity(id);
      const art = pageArtboards.find((a) => a.id === id);
      if (art?.rect) studio.actions.centerBox(art.rect, true);
    },
    messages: EMPTY_MESSAGES,
    pendingAttachments: EMPTY_ATTACHMENTS,
    workingPhase: null,
    onSendFeedback: env.onSendFeedback,
  };
}
