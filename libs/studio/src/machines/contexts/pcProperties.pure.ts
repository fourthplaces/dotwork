// Pure state transitions and UI projection for `pcProperties.machine`.

import type {
  PcInspectorStyleItem,
  PcPropertiesPanelData,
  PcStyleMixinInspectorData,
} from '@dotwork/ui/metal';
import {
  definePcPropertiesPure,
  type PcPropertiesFlowData,
  type PcpActiveModeChipView,
  type PcpArtboardRowView,
  type PcpAttrRowView,
  type PcpDeclListRowView,
  type PcpGroupListRowView,
  type PcpMixinStateBtnView,
  type PcpModeOptView,
  type PcpSwatchDotView,
  type PcpTargetSiblingView,
  type PcpTokenOptView,
  type PcpUiView,
  type PcpUsedByRowView,
} from './pcProperties.gen.ts';

function hashStr(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h | 0;
}

function getEffectiveEditorData(data: PcPropertiesFlowData): {
  panel: PcPropertiesPanelData | null;
  isMixin: boolean;
} {
  if (data.slotKind === 'design' && data.styleMixin) {
    const mixin = data.styleMixin;
    return {
      isMixin: true,
      panel: {
        mode: 'design',
        nodeId: `style:${mixin.name}`,
        nodeName: mixin.name,
        nodeTag: 'style',
        activeVariantCombo: mixin.activeVariant ? [mixin.activeVariant] : [],
        styles: mixin.styles,
        pseudoStyles: mixin.pseudoStyles,
        globalStyles: mixin.globalStyles,
        globalTargetSuggestions: mixin.globalTargetSuggestions,
        attributes: [],
        usedBy: [],
        tokenSuggestions: mixin.tokenSuggestions,
        isReadOnly: mixin.isReadOnly,
        suppressDiagnosticsCard: true,
        styleSectionTitle: mixin.activeVariant ? `State: ${mixin.activeVariant}` : 'Declarations',
        defaultStyleCollapsed: false,
      },
    };
  }
  return { isMixin: false, panel: data.pcData };
}

function getCssProp(
  css: Record<string, string | number> | undefined,
  keys: string[],
  fallback: string,
): string {
  if (!css) return fallback;
  for (const k of keys) {
    const v = css[k];
    if (v !== undefined && v !== null && String(v).trim() !== '') return String(v);
  }
  return fallback;
}

function clearEmits(d: PcPropertiesFlowData): void {
  d.emitOwnerId = '';
  d.emitSlotName = '';
  d.emitInsertId = '';
  d.emitFile = '';
  d.emitComponent = '';
  d.emitOptComponent = null;
  d.emitUsedNodeId = null;
  d.emitNodeId = '';
  d.emitModes = [];
  d.emitValue = '';
  d.emitProp = '';
  d.emitPseudo = '';
  d.emitTarget = '';
  d.emitName = '';
  d.emitSourcePath = '';
  d.emitSourceComponent = null;
  d.emitVariantNames = [];
  d.emitVariant = null;
  d.emitArtboardId = '';
  d.canEmit = false;
  d.emitIsMixin = Boolean(d.slotKind === 'design' && d.styleMixin);
}

function looksLikeCssColor(val: string): boolean {
  const s = val.trim();
  return /^#(?:[0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(s) ||
    /^(?:rgb|rgba|hsl|hsla|oklch)\s*\(/i.test(s);
}

function buildDeclRows(
  items: readonly PcInspectorStyleItem[],
  prefix: 'decl' | 'inherited',
  expandedDecl: string | null,
  tokenListId: string,
  readOnly: boolean,
  canEdit: boolean,
  canRemoveDecl: boolean,
  canJumpToSource: boolean,
  canActivateVariant: boolean,
): PcpDeclListRowView[] {
  const out: PcpDeclListRowView[] = [];
  for (const item of items) {
    const expandKey = `${prefix}:${item.property}`;
    out.push({
      id: `${prefix}:row:${item.property}`,
      rowKind: { kind: 'decl' },
      property: item.property,
      displayValue: item.displayValue,
      originSummary: item.originSummary,
      pillTestId: `pc-${prefix}-pill-${item.property}`,
      removeTestId: `pc-decl-remove-${item.property}`,
      removeTitle: `Remove ${item.property}`,
      wrapTestId: item.diagnostic
        ? `pc-decl-diag-${item.property}`
        : prefix === 'inherited'
          ? `pc-inherited-row-${item.property}`
          : '',
      diagTestId: `pc-decl-inline-diag-${item.property}`,
      diagMessage: item.diagnostic?.message ?? '',
      listId: tokenListId,
      // P0 FIX: Inherited & inactive rows are strictly read-only!
      inputDisabled: prefix === 'inherited' || readOnly || !canEdit,
      isOverridden: item.originKind === 'overridden',
      isToken: item.originKind === 'token',
      canRemove: !readOnly && prefix === 'decl' && Boolean(item.removable) && canRemoveDecl,
      hasDiag: Boolean(item.diagnostic),
      diagError: item.diagnostic?.severity === 'error',
      expandKey,
      provTestId: '',
      heading: '',
      renderedText: '',
      clampedText: '',
      ineffectiveText: '',
      summaryText: '',
      hasHeading: false,
      hasRendered: false,
      hasClamped: false,
      hasIneffective: false,
      hasSummary: false,
      label: '',
      jumpLabel: '',
      swatchColor: 'transparent',
      hasSwatch: false,
      active: false,
      overridden: false,
      canJump: false,
      sourcePath: '',
      sourceComponent: null,
      canActivate: false,
      variantNames: [],
    });

    if (expandedDecl === expandKey) {
      const prov = item.provenanceDetail;
      if (prov) {
        out.push({
          id: `${prefix}:prov:${item.property}:head`,
          rowKind: { kind: 'provHeader' },
          property: item.property,
          displayValue: '',
          originSummary: '',
          pillTestId: '',
          removeTestId: '',
          removeTitle: '',
          wrapTestId: '',
          diagTestId: '',
          diagMessage: '',
          listId: '',
          inputDisabled: true,
          isOverridden: false,
          isToken: false,
          canRemove: false,
          hasDiag: false,
          diagError: false,
          expandKey,
          provTestId: `pc-${prefix}-origin-${item.property}`,
          heading: prov.label || prov.kind,
          renderedText: prov.renderedValue ? `Rendered: ${prov.renderedValue}` : '',
          clampedText: prov.clamped
            ? `Clamped by ${prov.clamped.byProp}: ${prov.clamped.authored} → ${prov.clamped.rendered}`
            : '',
          ineffectiveText: prov.ineffective ? prov.ineffective.message : '',
          summaryText: '',
          hasHeading: true,
          hasRendered: Boolean(prov.renderedValue),
          hasClamped: Boolean(prov.clamped),
          hasIneffective: Boolean(prov.ineffective),
          hasSummary: false,
          label: '',
          jumpLabel: '',
          swatchColor: 'transparent',
          hasSwatch: false,
          active: false,
          overridden: false,
          canJump: false,
          sourcePath: '',
          sourceComponent: null,
          canActivate: false,
          variantNames: [],
        });

        // P0 FIX: Reverse stack so winning override sits at the TOP!
        const layers = [...(prov.layers ?? [])].reverse();
        for (let i = 0; i < layers.length; i++) {
          const layer = layers[i]!;
          const isColor = looksLikeCssColor(layer.value);
          out.push({
            id: `${prefix}:prov:${item.property}:layer:${i}`,
            rowKind: { kind: 'provLayer' },
            property: item.property,
            displayValue: '',
            originSummary: '',
            pillTestId: '',
            removeTestId: '',
            removeTitle: '',
            wrapTestId: '',
            diagTestId: '',
            diagMessage: '',
            listId: '',
            inputDisabled: true,
            isOverridden: false,
            isToken: false,
            canRemove: false,
            hasDiag: false,
            diagError: false,
            expandKey,
            provTestId: '',
            heading: '',
            renderedText: '',
            clampedText: '',
            ineffectiveText: '',
            summaryText: '',
            hasHeading: false,
            hasRendered: false,
            hasClamped: false,
            hasIneffective: false,
            hasSummary: false,
            label: `${layer.originLabel}: ${layer.value}`,
            jumpLabel: layer.sourcePath ? `${layer.sourceFile ?? layer.sourcePath}` : '',
            swatchColor: isColor ? layer.value : 'transparent',
            hasSwatch: isColor,
            active: layer.status === 'active',
            overridden: layer.status !== 'active',
            canJump: Boolean(layer.sourcePath && canJumpToSource),
            sourcePath: layer.sourcePath ?? '',
            sourceComponent: layer.sourceComponent ?? null,
            canActivate: false,
            variantNames: [],
          });
        }

        const inacts = prov.inactive ?? [];
        for (let i = 0; i < inacts.length; i++) {
          const inact = inacts[i]!;
          out.push({
            id: `${prefix}:prov:${item.property}:inact:${i}`,
            rowKind: { kind: 'provInactive' },
            property: item.property,
            displayValue: '',
            originSummary: '',
            pillTestId: '',
            removeTestId: '',
            removeTitle: '',
            wrapTestId: '',
            diagTestId: '',
            diagMessage: '',
            listId: '',
            inputDisabled: true,
            isOverridden: false,
            isToken: false,
            canRemove: false,
            hasDiag: false,
            diagError: false,
            expandKey,
            provTestId: '',
            heading: '',
            renderedText: '',
            clampedText: '',
            ineffectiveText: '',
            summaryText: '',
            hasHeading: false,
            hasRendered: false,
            hasClamped: false,
            hasIneffective: false,
            hasSummary: false,
            label: `${inact.conditionLabel}: ${inact.value}`,
            jumpLabel: '',
            swatchColor: 'transparent',
            hasSwatch: false,
            active: false,
            overridden: false,
            canJump: false,
            sourcePath: '',
            sourceComponent: null,
            canActivate: Boolean(inact.variantNames?.length && canActivateVariant),
            variantNames: inact.variantNames ? [...inact.variantNames] : [],
          });
        }
      } else {
        out.push({
          id: `${prefix}:prov:${item.property}:summary`,
          rowKind: { kind: 'provHeader' },
          property: item.property,
          displayValue: '',
          originSummary: '',
          pillTestId: '',
          removeTestId: '',
          removeTitle: '',
          wrapTestId: '',
          diagTestId: '',
          diagMessage: '',
          listId: '',
          inputDisabled: true,
          isOverridden: false,
          isToken: false,
          canRemove: false,
          hasDiag: false,
          diagError: false,
          expandKey,
          provTestId: `pc-${prefix}-origin-${item.property}`,
          heading: '',
          renderedText: '',
          clampedText: '',
          ineffectiveText: '',
          summaryText: item.originSummary,
          hasHeading: false,
          hasRendered: false,
          hasClamped: false,
          hasIneffective: false,
          hasSummary: true,
          label: '',
          jumpLabel: '',
          swatchColor: 'transparent',
          hasSwatch: false,
          active: false,
          overridden: false,
          canJump: false,
          sourcePath: '',
          sourceComponent: null,
          canActivate: false,
          variantNames: [],
        });
      }
    }
  }
  return out;
}

export const pcPropertiesPure = definePcPropertiesPure({
  flow: {
    ready: {
      synced(_st, p, d) {
        d.slotKind = p.slotKind;
        d.pcData = p.pcData;
        d.styleMixin = p.styleMixin;
        d.pageOverview = p.pageOverview;
        d.canOverrideSlot = p.canOverrideSlot;
        d.canResetSlot = p.canResetSlot;
        d.canRenameNode = p.canRenameNode;
        d.canSetModes = p.canSetModes;
        d.canSetFrameBounds = p.canSetFrameBounds;
        d.canSetTextValue = p.canSetTextValue;
        d.canSetStyleDecl = p.canSetStyleDecl;
        d.canRemoveStyleDecl = p.canRemoveStyleDecl;
        d.canSetPseudoStyleDecl = p.canSetPseudoStyleDecl;
        d.canRemovePseudoStyleDecl = p.canRemovePseudoStyleDecl;
        d.canSetGlobalStyleDecl = p.canSetGlobalStyleDecl;
        d.canRemoveGlobalStyleDecl = p.canRemoveGlobalStyleDecl;
        d.canSetAttr = p.canSetAttr;
        d.canRemoveAttr = p.canRemoveAttr;
        d.canJumpToSource = p.canJumpToSource;
        d.canActivateVariant = p.canActivateVariant;
      },

      nodeNameCommitted(_st, p, next, d) {
        clearEmits(d);
        const nodeId = d.pcData?.nodeId;
        const clean = p.value.trim();
        if (nodeId && clean && !d.pcData?.isReadOnly && d.canRenameNode) {
          d.emitNodeId = nodeId;
          d.emitName = clean;
          d.canEmit = true;
        }
        return next.stay();
      },

      overrideSlotClicked(_st, _ev, next, d) {
        clearEmits(d);
        const si = d.pcData?.slotInfo;
        if (si) {
          d.emitOwnerId = si.ownerInstanceSourceId;
          d.emitSlotName = si.slotName;
          d.canEmit = true;
        }
        return next.stay();
      },

      resetSlotClicked(_st, _ev, next, d) {
        clearEmits(d);
        const si = d.pcData?.slotInfo;
        if (si?.explicitInsertId) {
          d.emitInsertId = si.explicitInsertId;
          d.emitSlotName = si.slotName;
          d.canEmit = true;
        }
        return next.stay();
      },

      targetSiblingClicked(_st, p, next, d) {
        clearEmits(d);
        d.emitFile = p.file;
        d.emitComponent = p.componentName;
        d.canEmit = true;
        return next.stay();
      },

      activeModeRemoved(_st, p, next, d) {
        clearEmits(d);
        const nodeId = d.pcData?.nodeId;
        if (nodeId && !d.pcData?.isReadOnly && d.canSetModes) {
          d.emitNodeId = nodeId;
          d.emitModes = (d.pcData?.modes ?? []).filter((m) => m !== p.mode);
          d.canEmit = true;
        }
        return next.stay();
      },

      resetModesClicked(_st, _ev, next, d) {
        clearEmits(d);
        const nodeId = d.pcData?.nodeId;
        if (nodeId && !d.pcData?.isReadOnly && d.canSetModes) {
          d.emitNodeId = nodeId;
          d.emitModes = [];
          d.canEmit = true;
        }
        return next.stay();
      },

      frameModeAdded(_st, p, next, d) {
        clearEmits(d);
        const nodeId = d.pcData?.nodeId;
        const mode = p.value.trim();
        if (nodeId && mode && !d.pcData?.isReadOnly && d.canSetModes) {
          const cur = d.pcData?.modes ?? [];
          d.emitNodeId = nodeId;
          d.emitModes = cur.includes(mode) ? [...cur] : [...cur, mode];
          d.canEmit = true;
        }
        return next.stay();
      },

      frameBoundsToggleClicked(_st, _ev, d) {
        d.collapsedFrameBounds = !d.collapsedFrameBounds;
      },

      cancelAddingClicked(_st, _ev, d) {
        d.addingKind = { kind: 'none' };
      },

      frameXChanged(_st, p, next, d) {
        clearEmits(d);
        const nodeId = d.pcData?.nodeId;
        const fb = d.pcData?.frameBounds;
        const n = Number(p.value);
        if (nodeId && fb && Number.isFinite(n)) {
          d.emitNodeId = nodeId;
          d.emitX = n;
          d.emitY = fb.y;
          d.emitW = fb.width;
          d.emitH = fb.height;
          d.canEmit = true;
        }
        return next.stay();
      },

      frameYChanged(_st, p, next, d) {
        clearEmits(d);
        const nodeId = d.pcData?.nodeId;
        const fb = d.pcData?.frameBounds;
        const n = Number(p.value);
        if (nodeId && fb && Number.isFinite(n)) {
          d.emitNodeId = nodeId;
          d.emitX = fb.x;
          d.emitY = n;
          d.emitW = fb.width;
          d.emitH = fb.height;
          d.canEmit = true;
        }
        return next.stay();
      },

      frameWChanged(_st, p, next, d) {
        clearEmits(d);
        const nodeId = d.pcData?.nodeId;
        const fb = d.pcData?.frameBounds;
        const n = Number(p.value);
        if (nodeId && fb && Number.isFinite(n)) {
          d.emitNodeId = nodeId;
          d.emitX = fb.x;
          d.emitY = fb.y;
          d.emitW = n;
          d.emitH = fb.height;
          d.canEmit = true;
        }
        return next.stay();
      },

      frameHChanged(_st, p, next, d) {
        clearEmits(d);
        const nodeId = d.pcData?.nodeId;
        const fb = d.pcData?.frameBounds;
        const n = Number(p.value);
        if (nodeId && fb && Number.isFinite(n)) {
          d.emitNodeId = nodeId;
          d.emitX = fb.x;
          d.emitY = fb.y;
          d.emitW = fb.width;
          d.emitH = n;
          d.canEmit = true;
        }
        return next.stay();
      },

      textValueChanged(_st, p, next, d) {
        clearEmits(d);
        const nodeId = d.pcData?.nodeId;
        if (nodeId) {
          d.emitNodeId = nodeId;
          d.emitValue = p.value;
          d.canEmit = true;
        }
        return next.stay();
      },

      stylesToggleClicked(_st, _ev, d) {
        const { panel } = getEffectiveEditorData(d);
        const curCollapsed = d.collapsedStyles ?? Boolean(panel?.defaultStyleCollapsed);
        d.collapsedStyles = !curCollapsed;
      },

      stylesAddToggleClicked(_st, _ev, d) {
        d.collapsedStyles = false;
        d.addingKind = d.addingKind.kind === 'style' ? { kind: 'none' } : { kind: 'style' };
      },

      addStylePropInput(_st, p, d) {
        d.addStyleProp = p.value;
      },

      addStyleValInput(_st, p, d) {
        d.addStyleVal = p.value;
      },

      addStyleSubmitted(_st, _ev, next, d) {
        clearEmits(d);
        const { panel, isMixin } = getEffectiveEditorData(d);
        const nodeId = panel?.nodeId ?? '';
        const prop = d.addStyleProp.trim();
        const val = d.addStyleVal.trim();
        if (nodeId && prop && val) {
          d.addingKind = { kind: 'none' };
          d.addStyleProp = '';
          d.addStyleVal = '';
          d.emitIsMixin = isMixin;
          d.emitNodeId = nodeId;
          d.emitProp = prop;
          d.emitValue = val;
          d.canEmit = true;
        }
        return next.stay();
      },

      declPillClicked(_st, p, d) {
        d.expandedDecl = d.expandedDecl === p.expandKey ? null : p.expandKey;
      },

      styleDeclCommitted(_st, p, next, d) {
        clearEmits(d);
        const { panel, isMixin } = getEffectiveEditorData(d);
        const nodeId = panel?.nodeId ?? '';
        if (nodeId) {
          d.emitIsMixin = isMixin;
          d.emitNodeId = nodeId;
          d.emitProp = p.property;
          d.emitValue = p.value;
          d.canEmit = true;
        }
        return next.stay();
      },

      styleDeclRemoved(_st, p, next, d) {
        clearEmits(d);
        const { panel, isMixin } = getEffectiveEditorData(d);
        const nodeId = panel?.nodeId ?? '';
        if (nodeId) {
          d.emitIsMixin = isMixin;
          d.emitNodeId = nodeId;
          d.emitProp = p.property;
          d.canEmit = true;
        }
        return next.stay();
      },

      inheritedToggleClicked(_st, _ev, d) {
        d.showInherited = !d.showInherited;
      },

      inheritedDeclCommitted(_st, p, next, d) {
        clearEmits(d);
        const { panel, isMixin } = getEffectiveEditorData(d);
        const nodeId = panel?.nodeId ?? '';
        if (nodeId) {
          d.emitIsMixin = isMixin;
          d.emitNodeId = nodeId;
          d.emitProp = p.property;
          d.emitValue = p.value;
          d.canEmit = true;
        }
        return next.stay();
      },

      provJumpClicked(_st, p, next, d) {
        clearEmits(d);
        d.emitSourcePath = p.sourcePath;
        d.emitSourceComponent = p.sourceComponent;
        d.canEmit = Boolean(p.sourcePath);
        return next.stay();
      },

      provActivateClicked(_st, p, next, d) {
        clearEmits(d);
        d.emitVariantNames = p.variantNames;
        d.canEmit = p.variantNames.length > 0;
        return next.stay();
      },

      pseudoToggleClicked(_st, _ev, d) {
        const { panel } = getEffectiveEditorData(d);
        const curCollapsed = d.collapsedPseudo ?? (panel?.pseudoStyles?.length ?? 0) === 0;
        d.collapsedPseudo = !curCollapsed;
      },

      pseudoAddToggleClicked(_st, _ev, d) {
        d.collapsedPseudo = false;
        d.addingKind = d.addingKind.kind === 'pseudo' ? { kind: 'none' } : { kind: 'pseudo' };
      },

      addPseudoSelChanged(_st, p, d) {
        d.addPseudoSel = p.value || ':hover';
      },

      addPseudoPropInput(_st, p, d) {
        d.addPseudoProp = p.value;
      },

      addPseudoValInput(_st, p, d) {
        d.addPseudoVal = p.value;
      },

      addPseudoSubmitted(_st, _ev, next, d) {
        clearEmits(d);
        const { panel, isMixin } = getEffectiveEditorData(d);
        const nodeId = panel?.nodeId ?? '';
        const pseudo = d.addPseudoSel.trim() || ':hover';
        const prop = d.addPseudoProp.trim();
        const val = d.addPseudoVal.trim();
        if (nodeId && prop && val) {
          d.addingKind = { kind: 'none' };
          d.addPseudoProp = '';
          d.addPseudoVal = '';
          d.emitIsMixin = isMixin;
          d.emitNodeId = nodeId;
          d.emitPseudo = pseudo;
          d.emitProp = prop;
          d.emitValue = val;
          d.canEmit = true;
        }
        return next.stay();
      },

      pseudoDeclCommitted(_st, p, next, d) {
        clearEmits(d);
        const { panel, isMixin } = getEffectiveEditorData(d);
        const nodeId = panel?.nodeId ?? '';
        if (nodeId) {
          d.emitIsMixin = isMixin;
          d.emitNodeId = nodeId;
          d.emitPseudo = p.pseudo;
          d.emitProp = p.property;
          d.emitValue = p.value;
          d.canEmit = true;
        }
        return next.stay();
      },

      pseudoDeclRemoved(_st, p, next, d) {
        clearEmits(d);
        const { panel, isMixin } = getEffectiveEditorData(d);
        const nodeId = panel?.nodeId ?? '';
        if (nodeId) {
          d.emitIsMixin = isMixin;
          d.emitNodeId = nodeId;
          d.emitPseudo = p.pseudo;
          d.emitProp = p.property;
          d.canEmit = true;
        }
        return next.stay();
      },

      globalToggleClicked(_st, _ev, d) {
        const { panel } = getEffectiveEditorData(d);
        const curCollapsed = d.collapsedGlobal ?? (panel?.globalStyles?.length ?? 0) === 0;
        d.collapsedGlobal = !curCollapsed;
      },

      globalAddToggleClicked(_st, _ev, d) {
        d.collapsedGlobal = false;
        d.addingKind = d.addingKind.kind === 'global' ? { kind: 'none' } : { kind: 'global' };
      },

      addGlobalTargetInput(_st, p, d) {
        d.addGlobalTarget = p.value;
      },

      addGlobalPropInput(_st, p, d) {
        d.addGlobalProp = p.value;
      },

      addGlobalValInput(_st, p, d) {
        d.addGlobalVal = p.value;
      },

      addGlobalSubmitted(_st, _ev, next, d) {
        clearEmits(d);
        const { panel, isMixin } = getEffectiveEditorData(d);
        const nodeId = panel?.nodeId ?? '';
        const target = d.addGlobalTarget.trim();
        const prop = d.addGlobalProp.trim();
        const val = d.addGlobalVal.trim();
        if (nodeId && target && prop && val) {
          d.addingKind = { kind: 'none' };
          d.addGlobalTarget = '';
          d.addGlobalProp = '';
          d.addGlobalVal = '';
          d.emitIsMixin = isMixin;
          d.emitNodeId = nodeId;
          d.emitTarget = target;
          d.emitProp = prop;
          d.emitValue = val;
          d.canEmit = true;
        }
        return next.stay();
      },

      globalDeclCommitted(_st, p, next, d) {
        clearEmits(d);
        const { panel, isMixin } = getEffectiveEditorData(d);
        const nodeId = panel?.nodeId ?? '';
        if (nodeId) {
          d.emitIsMixin = isMixin;
          d.emitNodeId = nodeId;
          d.emitTarget = p.target;
          d.emitProp = p.property;
          d.emitValue = p.value;
          d.canEmit = true;
        }
        return next.stay();
      },

      globalDeclRemoved(_st, p, next, d) {
        clearEmits(d);
        const { panel, isMixin } = getEffectiveEditorData(d);
        const nodeId = panel?.nodeId ?? '';
        if (nodeId) {
          d.emitIsMixin = isMixin;
          d.emitNodeId = nodeId;
          d.emitTarget = p.target;
          d.emitProp = p.property;
          d.canEmit = true;
        }
        return next.stay();
      },

      attrsToggleClicked(_st, _ev, d) {
        const curCollapsed = d.collapsedAttrs ?? false;
        d.collapsedAttrs = !curCollapsed;
      },

      attrsAddToggleClicked(_st, _ev, d) {
        d.collapsedAttrs = false;
        d.addingKind = d.addingKind.kind === 'attr' ? { kind: 'none' } : { kind: 'attr' };
      },

      addAttrNameInput(_st, p, d) {
        d.addAttrName = p.value;
      },

      addAttrValInput(_st, p, d) {
        d.addAttrVal = p.value;
      },

      addAttrSubmitted(_st, _ev, next, d) {
        clearEmits(d);
        const nodeId = d.pcData?.nodeId ?? '';
        const name = d.addAttrName.trim();
        const val = d.addAttrVal.trim();
        if (nodeId && name) {
          d.addingKind = { kind: 'none' };
          d.addAttrName = '';
          d.addAttrVal = '';
          d.emitNodeId = nodeId;
          d.emitName = name;
          d.emitValue = val;
          d.canEmit = true;
        }
        return next.stay();
      },

      attrCommitted(_st, p, next, d) {
        clearEmits(d);
        const nodeId = d.pcData?.nodeId ?? '';
        if (nodeId) {
          d.emitNodeId = nodeId;
          d.emitName = p.name;
          d.emitValue = p.value;
          d.canEmit = true;
        }
        return next.stay();
      },

      attrRemoved(_st, p, next, d) {
        clearEmits(d);
        const nodeId = d.pcData?.nodeId ?? '';
        if (nodeId) {
          d.emitNodeId = nodeId;
          d.emitName = p.name;
          d.canEmit = true;
        }
        return next.stay();
      },

      usedByToggleClicked(_st, _ev, d) {
        const curCollapsed = d.collapsedUsedBy ?? false;
        d.collapsedUsedBy = !curCollapsed;
      },

      usedByClicked(_st, p, next, d) {
        clearEmits(d);
        d.emitFile = p.file;
        d.emitOptComponent = p.component;
        d.emitUsedNodeId = p.usedNodeId;
        d.canEmit = true;
        return next.stay();
      },

      mixinCloseClicked(_st, _ev, next, d) {
        clearEmits(d);
        d.mixinPickerOpen = false;
        d.canEmit = true;
        return next.stay();
      },

      mixinDefaultClicked(_st, _ev, next, d) {
        clearEmits(d);
        d.mixinPickerOpen = false;
        d.emitVariant = null;
        d.canEmit = true;
        return next.stay();
      },

      mixinStateClicked(_st, p, next, d) {
        clearEmits(d);
        d.mixinPickerOpen = false;
        d.emitVariant = p.variantName;
        d.canEmit = true;
        return next.stay();
      },

      mixinAddStateToggleClicked(_st, _ev, d) {
        d.mixinPickerOpen = !d.mixinPickerOpen;
      },

      mixinPickClicked(_st, p, next, d) {
        clearEmits(d);
        d.mixinPickerOpen = false;
        d.emitVariant = p.variantName;
        d.canEmit = true;
        return next.stay();
      },

      fitAllClicked(_st, _ev, next, d) {
        clearEmits(d);
        d.canEmit = true;
        return next.stay();
      },

      artboardClicked(_st, p, next, d) {
        clearEmits(d);
        d.emitArtboardId = p.id;
        d.canEmit = true;
        return next.stay();
      },

      nodeLockToggled(_st, _ev, next, d) {
        clearEmits(d);
        d.emitLockPath = d.pcData?.lockPath ?? '';
        d.emitLockLabel = d.pcData?.nodeName || 'Layer';
        d.emitNextLocked = !Boolean(d.pcData?.locked);
        d.canEmit = Boolean(d.emitLockPath);
        return next.stay();
      },

      swatchLockClicked(_st, p, next, d) {
        clearEmits(d);
        d.emitLockPath = p.lockPath;
        d.emitLockLabel = p.name;
        d.emitNextLocked = !p.locked;
        d.canEmit = Boolean(p.lockPath);
        return next.stay();
      },
    },
  },

  views: {
    ui(_st, d): PcpUiView {
      const isDesignSlot = d.slotKind === 'design';
      const mixin: PcStyleMixinInspectorData | null = isDesignSlot ? d.styleMixin : null;
      const { panel } = getEffectiveEditorData(d);
      const ov = isDesignSlot && !mixin && !panel ? d.pageOverview : null;

      const showMixin = Boolean(mixin);
      const showEditor = Boolean(panel);
      const showOverview = Boolean(ov);

      const mode = panel?.mode ?? 'all';
      const showDesign = showEditor && (mode === 'all' || mode === 'design');
      const showProps = showEditor && (mode === 'all' || mode === 'properties');
      const readOnly = Boolean(panel?.isReadOnly);
      const nodeId = panel?.nodeId ?? null;

      const tokenListId = panel
        ? `dw-tok-sug-${Math.abs(hashStr(nodeId ?? panel.nodeName))}`
        : '';
      const tokenOpts: PcpTokenOptView[] = (panel?.tokenSuggestions ?? [])
        .slice(0, 120)
        .map((v, i) => ({ id: `tok:${i}:${v}`, value: v }));

      // P0 FIX: Implements switcher belongs on Design tab + includes errorCount badge!
      const targetSiblings: PcpTargetSiblingView[] =
        showDesign && panel?.implementsContract && panel.targetSiblings
          ? panel.targetSiblings.map((sib) => ({
              id: `sib:${sib.target}:${sib.file}`,
              label: sib.label,
              errorText: sib.errorCount ? String(sib.errorCount) : '',
              testId: `pc-target-switch-${sib.target}`,
              file: sib.file,
              componentName: sib.componentName,
              active: Boolean(sib.active),
              hasErrors: Boolean(sib.errorCount && sib.errorCount > 0),
            }))
          : [];

      const activeModeList = showDesign && nodeId ? (panel?.modes ?? []) : [];
      const activeModes: PcpActiveModeChipView[] = activeModeList.map((m) => ({
        id: `mode:${m}`,
        mode: m,
        label: `${m} ×`,
        testId: `pc-active-mode-${m}`,
        disabled: readOnly || !d.canSetModes,
      }));
      const canAddFrameMode = Boolean(
        showDesign && nodeId && !readOnly && d.canSetModes && (panel?.availableModes?.length ?? 0) > 0,
      );
      const availableModes: PcpModeOptView[] = canAddFrameMode
        ? [
            { id: 'modeopt:__placeholder', value: '', label: '+ Add frame mode…' },
            ...(panel?.availableModes ?? [])
              .filter((o) => !activeModeList.includes(o.refPath))
              .map((o) => ({
                id: `modeopt:${o.refPath}`,
                value: o.refPath,
                label: o.label || o.refPath,
              })),
          ]
        : [];

      const fb = showDesign ? panel?.frameBounds ?? null : null;

      const stylesCollapsed = d.collapsedStyles ?? Boolean(panel?.defaultStyleCollapsed);
      const stylesTitle = panel?.styleSectionTitle || 'Style';
      const styleRows =
        showDesign && !stylesCollapsed && panel
          ? buildDeclRows(
              panel.styles,
              'decl',
              d.expandedDecl,
              tokenOpts.length > 0 ? tokenListId : '',
              readOnly,
              Boolean(nodeId && d.canSetStyleDecl),
              Boolean(nodeId && d.canRemoveStyleDecl),
              d.canJumpToSource,
              d.canActivateVariant,
            )
          : [];

      const inheritedItems = showDesign && panel ? (panel.inheritedAndInactiveStyles ?? []) : [];
      const inheritedRows =
        showDesign && !stylesCollapsed && d.showInherited && inheritedItems.length > 0
          ? buildDeclRows(
              inheritedItems,
              'inherited',
              d.expandedDecl,
              tokenOpts.length > 0 ? tokenListId : '',
              readOnly,
              Boolean(nodeId && d.canSetStyleDecl),
              false,
              d.canJumpToSource,
              d.canActivateVariant,
            )
          : [];

      const pseudos = showDesign && panel ? (panel.pseudoStyles ?? []) : [];
      const showPseudoSection = Boolean(
        showDesign && (pseudos.length > 0 || (!readOnly && d.canSetPseudoStyleDecl)),
      );
      const pseudoCollapsed = d.collapsedPseudo ?? pseudos.length === 0;
      const pseudoRows: PcpGroupListRowView[] = [];
      if (showPseudoSection && !pseudoCollapsed) {
        for (const grp of pseudos) {
          pseudoRows.push({
            id: `pseudo:hdr:${grp.pseudo}`,
            rowKind: { kind: 'groupHeader' },
            label: grp.pseudo,
            testId: `pc-pseudo-group-${grp.pseudo}`,
            warn: false,
            groupKey: grp.pseudo,
            name: '',
            nameTitle: '',
            displayValue: '',
            removeTestId: '',
            inputDisabled: true,
            canRemove: false,
          });
          for (const st of grp.styles) {
            pseudoRows.push({
              id: `pseudo:row:${grp.pseudo}:${st.property}`,
              rowKind: { kind: 'entry' },
              label: '',
              testId: '',
              warn: false,
              groupKey: grp.pseudo,
              name: st.property,
              nameTitle: st.originSummary,
              displayValue: st.displayValue,
              removeTestId: `pc-pseudo-del-${grp.pseudo}-${st.property}`,
              inputDisabled: readOnly || !d.canSetPseudoStyleDecl || !nodeId,
              canRemove: Boolean(!readOnly && d.canRemovePseudoStyleDecl && nodeId),
            });
          }
        }
      }

      const globals = showDesign && panel ? (panel.globalStyles ?? []) : [];
      const isSlotNode = panel?.nodeTag === 'slot';
      const showGlobalSection = Boolean(
        showDesign && (globals.length > 0 || (isSlotNode && !readOnly && d.canSetGlobalStyleDecl)),
      );
      const globalCollapsed = d.collapsedGlobal ?? globals.length === 0;
      const globalRows: PcpGroupListRowView[] = [];
      if (showGlobalSection && !globalCollapsed) {
        for (const grp of globals) {
          globalRows.push({
            id: `global:hdr:${grp.target}`,
            rowKind: { kind: 'groupHeader' },
            label: `global "${grp.target}"`,
            testId: `pc-global-group-${grp.target}`,
            warn: true,
            groupKey: grp.target,
            name: '',
            nameTitle: '',
            displayValue: '',
            removeTestId: '',
            inputDisabled: true,
            canRemove: false,
          });
          for (const st of grp.styles) {
            globalRows.push({
              id: `global:row:${grp.target}:${st.property}`,
              rowKind: { kind: 'entry' },
              label: '',
              testId: '',
              warn: false,
              groupKey: grp.target,
              name: st.property,
              nameTitle: st.originSummary,
              displayValue: st.displayValue,
              removeTestId: `pc-global-del-${grp.target}-${st.property}`,
              inputDisabled: readOnly || !d.canSetGlobalStyleDecl || !nodeId,
              canRemove: Boolean(!readOnly && d.canRemoveGlobalStyleDecl && nodeId),
            });
          }
        }
      }

      const attrs = showProps && panel ? panel.attributes : [];
      const showAttrsSection = Boolean(showProps && (attrs.length > 0 || (!readOnly && d.canSetAttr)));
      const attrsCollapsed = d.collapsedAttrs ?? false;
      const attrRows: PcpAttrRowView[] =
        showAttrsSection && !attrsCollapsed
          ? attrs.map((a) => ({
              id: `attr:${a.name}`,
              name: a.name,
              nameTitle: a.originSummary,
              displayValue: a.displayValue,
              removeTestId: `pc-attr-del-${a.name}`,
              inputDisabled: readOnly || !d.canSetAttr || !nodeId,
              canRemove: Boolean(!readOnly && d.canRemoveAttr && nodeId),
            }))
          : [];

      const usedBy = showProps && panel ? panel.usedBy : [];
      const showUsedBySection = Boolean(showProps && usedBy.length > 0);
      const usedByCollapsed = d.collapsedUsedBy ?? false;
      const usedByRows: PcpUsedByRowView[] =
        showUsedBySection && !usedByCollapsed
          ? usedBy.map((u, i) => ({
              id: `used:${i}:${u.file}:${u.component ?? ''}`,
              label: u.component ? `${u.component} · ${u.file}` : u.file,
              file: u.file,
              component: u.component ?? null,
              usedNodeId: u.nodeId ?? null,
            }))
          : [];

      const mixinStates: PcpMixinStateBtnView[] = [];
      const mixinPickStates: PcpMixinStateBtnView[] = [];
      if (mixin) {
        const seen = new Set<string>();
        for (const combo of mixin.nestedVariants) {
          const lbl = combo.join('+');
          if (lbl && !seen.has(lbl)) {
            seen.add(lbl);
            mixinStates.push({
              id: `mst:${lbl}`,
              variantName: lbl,
              label: lbl,
              testId: `pc-style-mixin-state-${lbl}`,
              active: mixin.activeVariant === lbl,
            });
          }
        }
        if (mixin.activeVariant && !seen.has(mixin.activeVariant)) {
          seen.add(mixin.activeVariant);
          mixinStates.push({
            id: `mst:${mixin.activeVariant}`,
            variantName: mixin.activeVariant,
            label: mixin.activeVariant,
            testId: `pc-style-mixin-state-${mixin.activeVariant}`,
            active: true,
          });
        }
        for (const opt of mixin.availableStateOptions) {
          if (!seen.has(opt)) {
            mixinPickStates.push({
              id: `mpick:${opt}`,
              variantName: opt,
              label: opt,
              testId: `pc-style-mixin-pick-${opt}`,
              active: false,
            });
          }
        }
      }
      const pcss = mixin?.previewCss as Record<string, string | number> | undefined;
      const rc = mixin?.reuseCount ?? 0;

      const artboardRows: PcpArtboardRowView[] = ov
        ? ov.artboards.map((a) => ({
            id: a.id,
            name: a.name,
            dimsText: a.width && a.height ? `${a.width} × ${a.height}` : '',
            hasDims: Boolean(a.width && a.height),
          }))
        : [];
      const swatchRows: PcpSwatchDotView[] = ov
        ? ov.swatches.map((s, i) => {
            const lockPath = s.lockPath ?? '';
            const locked = Boolean(s.locked);
            const lockable = lockPath.length > 0;
            return {
              id: `sw:${i}:${s.name}`,
              name: s.name,
              swatchColor: s.value,
              title: lockable
                ? `${s.name}: ${s.value} · ${locked ? 'Locked against AI edits (click to unlock)' : 'Click to lock token against AI edits'}`
                : `${s.name}: ${s.value}`,
              testId: `pc-token-swatch-${s.name}`,
              lockPath,
              locked,
              lockable,
            };
          })
        : [];

      const si = showProps ? panel?.slotInfo ?? null : null;
      const activeVariantLabel = (panel?.activeVariantCombo ?? []).join(' + ');
      const mixinExtends = mixin?.extendsList ?? [];
      const canLockNode = Boolean(panel?.lockPath);
      const nodeLocked = Boolean(panel?.locked);

      return {
        tokenListId,
        nodeName: panel?.nodeName ?? '',
        nodeTag: panel?.nodeTag ?? '',
        nodeLockTitle: nodeLocked
          ? `Unlock ${panel?.nodeName || 'layer'} (currently protected from AI edits)`
          : `Lock ${panel?.nodeName || 'layer'} against AI edits`,
        identityDisabled: readOnly || !nodeId || !d.canRenameNode,
        externalText: panel?.externalInfo ? `External component (${panel.externalInfo.source})` : '',
        slotTitle: si ? `slot ${si.slotName} · ${si.state}` : '',
        implementsContract: panel?.implementsContract ?? '',

        frameX: fb ? String(Math.round(fb.x)) : '0',
        frameY: fb ? String(Math.round(fb.y)) : '0',
        frameW: fb ? String(Math.round(fb.width)) : '0',
        frameH: fb ? String(Math.round(fb.height)) : '0',
        frameBoundsDisabled: readOnly || !nodeId || !d.canSetFrameBounds,

        textValue: panel?.textValue ?? '',
        textDisabled: readOnly || !d.canSetTextValue || !nodeId,

        stylesHeading: stylesTitle,
        stylesCountText: String(panel?.styles.length ?? 0),
        activeVariantLabel,
        inheritedToggleLabel: `Inherited & inactive (${inheritedItems.length})`,
        pseudoHeading: 'Pseudo States',
        pseudoCountText: String(pseudos.reduce((acc, g) => acc + g.styles.length, 0)),
        globalHeading: 'Global Targets',
        globalCountText: String(globals.reduce((acc, g) => acc + g.styles.length, 0)),
        attrsHeading: 'Attributes',
        attrsCountText: String(attrs.length),
        usedByHeading: `Used By (${usedBy.length})`,

        addStyleProp: d.addStyleProp,
        addStyleVal: d.addStyleVal,
        addPseudoSel: d.addPseudoSel,
        addPseudoProp: d.addPseudoProp,
        addPseudoVal: d.addPseudoVal,
        addGlobalTarget: d.addGlobalTarget,
        addGlobalTargetPlaceholder: panel?.globalTargetSuggestions?.[0] ?? 'a, h1',
        addGlobalProp: d.addGlobalProp,
        addGlobalVal: d.addGlobalVal,
        addAttrName: d.addAttrName,
        addAttrVal: d.addAttrVal,

        mixinName: mixin?.name ?? '',
        mixinBadge: mixin?.isPublic ? 'public style' : 'style',
        mixinTarget: mixin?.target ?? '',
        mixinExtendsText: mixinExtends.length > 0 ? `extends ${mixinExtends.join(', ')}` : '',
        mixinFileLabel: mixin ? (mixin.sourceFile.split('/').pop() ?? mixin.sourceFile) : '',
        mixinReuseText: mixin ? `Used by ${rc} ${rc === 1 ? 'element' : 'elements'}` : '',
        mixinSwatchText: mixin
          ? mixin.activeVariant
            ? `${mixin.name} · ${mixin.activeVariant}`
            : mixin.name
          : '',
        swatchBg: getCssProp(pcss, ['background', 'backgroundColor', 'background-color'], 'transparent'),
        swatchColor: getCssProp(pcss, ['color'], 'inherit'),
        swatchBorder: getCssProp(pcss, ['border'], 'none'),
        swatchBorderColor: getCssProp(pcss, ['borderColor', 'border-color'], 'transparent'),
        swatchBorderWidth: getCssProp(pcss, ['borderWidth', 'border-width'], '0px'),
        swatchBorderStyle: getCssProp(pcss, ['borderStyle'], 'none'),
        swatchRadius: getCssProp(pcss, ['borderRadius', 'border-radius'], '8px'),
        swatchShadow: getCssProp(pcss, ['boxShadow', 'box-shadow'], 'none'),
        swatchFontSize: getCssProp(pcss, ['fontSize', 'font-size'], '13px'),
        swatchFontWeight: getCssProp(pcss, ['fontWeight', 'font-weight'], '400'),
        swatchLetterSpacing: getCssProp(pcss, ['letterSpacing'], 'normal'),
        swatchLineHeight: getCssProp(pcss, ['lineHeight'], '1.4'),
        swatchOpacity: getCssProp(pcss, ['opacity'], '1'),
        swatchPadding: getCssProp(pcss, ['padding'], '8px 14px'),

        overviewFileLabel: ov?.fileLabel ?? '',
        overviewArtboardsLabel: ov ? `Artboards (${ov.artboards.length})` : '',
        overviewSwatchesLabel: ov ? `Palette Tokens (${ov.swatches.length})` : '',

        showMixin,
        showEditor,
        showOverview,
        showIdentity: Boolean(showProps && !showMixin && nodeId),
        hasNodeTag: Boolean(panel?.nodeTag),
        hasExternal: Boolean(showEditor && panel?.externalInfo),
        hasSlotBanner: Boolean(si),
        canOverrideSlot: Boolean(si?.canOverrideInInstance && d.canOverrideSlot),
        canResetSlot: Boolean(si?.canClearSlot && si?.explicitInsertId && d.canResetSlot),
        hasImplements: Boolean(showDesign && panel?.implementsContract && targetSiblings.length > 0),
        hasFrameModes: Boolean(
          showDesign && nodeId && ((panel?.availableModes?.length ?? 0) > 0 || activeModeList.length > 0),
        ),
        hasActiveModes: activeModes.length > 0,
        canResetModes: Boolean(activeModes.length > 0 && !readOnly && d.canSetModes),
        canAddFrameMode,
        hasFrameBounds: Boolean(fb),
        frameBoundsOpen: !d.collapsedFrameBounds,
        hasTextEditor: Boolean(
          showProps && panel?.textValue !== null && panel?.textValue !== undefined && nodeId,
        ),

        showStylesSection: showDesign,
        canAddStyle: Boolean(showDesign && !readOnly && d.canSetStyleDecl && nodeId),
        stylesOpen: !stylesCollapsed,
        addingStyle: Boolean(d.addingKind.kind === 'style' && nodeId && d.canSetStyleDecl && !readOnly),
        hasActiveVariantBadge: activeVariantLabel.length > 0,
        hasInherited: inheritedItems.length > 0,
        showInherited: d.showInherited,

        showPseudoSection,
        canAddPseudo: Boolean(showPseudoSection && !readOnly && d.canSetPseudoStyleDecl && nodeId),
        pseudoOpen: !pseudoCollapsed,
        addingPseudo: Boolean(
          d.addingKind.kind === 'pseudo' && nodeId && d.canSetPseudoStyleDecl && !readOnly,
        ),

        showGlobalSection,
        canAddGlobal: Boolean(showGlobalSection && !readOnly && d.canSetGlobalStyleDecl && nodeId),
        globalOpen: !globalCollapsed,
        addingGlobal: Boolean(
          d.addingKind.kind === 'global' && nodeId && d.canSetGlobalStyleDecl && !readOnly,
        ),

        showAttrsSection,
        canAddAttr: Boolean(showAttrsSection && !readOnly && d.canSetAttr && nodeId),
        attrsOpen: !attrsCollapsed,
        addingAttr: Boolean(d.addingKind.kind === 'attr' && nodeId && d.canSetAttr && !readOnly),

        showUsedBySection,
        usedByOpen: !usedByCollapsed,

        mixinDefaultActive: Boolean(mixin && mixin.activeVariant === null),
        hasMixinTarget: Boolean(mixin?.target),
        hasMixinExtends: mixinExtends.length > 0,
        mixinReuseWarn: rc > 1,
        canAddMixinState: Boolean(mixin && !mixin.isReadOnly && mixinPickStates.length > 0),
        mixinPickerOpen: Boolean(
          mixin && !mixin.isReadOnly && mixinPickStates.length > 0 && d.mixinPickerOpen,
        ),

        hasOverviewArtboards: artboardRows.length > 0,
        hasOverviewSwatches: swatchRows.length > 0,
        canLockNode,
        nodeLocked,

        tokenOpts,
        targetSiblings,
        activeModes,
        availableModes,
        styleRows,
        inheritedRows,
        pseudoRows,
        globalRows,
        attrRows,
        usedByRows,
        mixinStates,
        mixinPickStates,
        artboardRows,
        swatchRows,
      };
    },
  },
});
