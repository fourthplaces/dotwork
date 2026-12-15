import { memo, useReducer } from 'react';
import type {
  InspectorControlDiagnostic,
  InspectorControlProvenance,
  PcAvailableModeOption,
} from '@dotwork/stage-protocol';
import { IconChevron, IconPlus } from '../../primitives/Icons.tsx';
import { InspectorInlineDiagnostic } from '../../studio-ui.dotproj/pc/inspector-controls.pc.tsx';
import { RowIconAction } from '../../studio-ui.dotproj/pc/left-sidebar.pc.tsx';
import { BadgePill, SidebarSectionPanel } from '../../studio-ui.dotproj/pc/primitives.pc.tsx';
import {
  DeclOriginCard,
  DeclProvenancePill,
  InspectorNoticeActionBtn,
  InspectorNoticeCard,
  PseudoStateHeader,
  UsedByRow,
} from '../../studio-ui.dotproj/pc/right-panel.pc.tsx';
import {
  ProvenanceIndicators,
  ProvenanceStackBody,
} from './inspector/ProvenancePopover.tsx';

export type PcInspectorStyleItem = {
  property: string;
  displayValue: string;
  originKind: 'local' | 'inherited' | 'overridden' | 'token';
  originSummary: string;
  removable: boolean;
  diagnostic?: InspectorControlDiagnostic | null;
  /** Full multi-hop override & dormant-state provenance stack rendered when expanded. */
  provenanceDetail?: InspectorControlProvenance | null;
};

export type PcInspectorAttrItem = {
  name: string;
  displayValue: string;
  originSummary: string;
  diagnostic?: InspectorControlDiagnostic | null;
};

export type PcInspectorUsedByItem = {
  file: string;
  component?: string | null;
  nodeId?: string | null;
};

export type PcInspectorFrameBounds = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type PcInspectorSlotInfo = {
  slotName: string;
  state: 'filled' | 'fallback' | 'empty' | 'unrendered';
  ownerComponentName: string;
  ownerInstanceSourceId: string;
  explicitInsertId?: string | null;
  canOverrideInInstance: boolean;
  canClearSlot: boolean;
};

export type PcInspectorWarningItem = {
  kind: string;
  message: string;
};

export type PcInspectorDiagnosticItem = {
  severity: 'error' | 'warning' | 'info';
  code: string;
  message: string;
  hint?: string | null;
  line?: number;
};

export type PcInspectorPseudoStyleGroup = {
  pseudo: string;
  styles: PcInspectorStyleItem[];
};

export type PcInspectorGlobalStyleGroup = {
  target: string;
  styles: PcInspectorStyleItem[];
};

export type PcPropertiesPanelMode = 'all' | 'design' | 'properties';

export type PcTargetSibling = {
  target: string;
  label: string;
  file: string;
  componentName: string;
  active: boolean;
  errorCount?: number;
};

export type PcPropertiesPanelProps = {
  /** Which slice of Paperclip node metadata to render (`'design'` = frame/styles/pseudo, `'properties'` = identity/text/attrs/slots/usedBy). */
  mode?: PcPropertiesPanelMode;
  nodeId: string | null;
  nodeName: string;
  nodeTag: string | null;
  activeVariantCombo?: string[];
  /** Shared `public type ...Props` interface implemented by this component (e.g. `api.FeedStoryCardProps`). */
  implementsContract?: string | null;
  /** Peer target implementations (`Web`, `iOS`, `Android`) implementing the same shared contract. */
  targetSiblings?: PcTargetSibling[];
  /** Active Figma-style Frame Modes (`mode: t.block` / `mode: [t.dark, t.block]`). */
  modes?: string[];
  /** Available token-backed `public variant` modes reachable from this file. */
  availableModes?: PcAvailableModeOption[];
  frameBounds?: PcInspectorFrameBounds | null;
  styles: PcInspectorStyleItem[];
  /** Non-local inherited, platform-baseline, or dormant-only (`variant`/`select(...)`) stacks. */
  inheritedAndInactiveStyles?: PcInspectorStyleItem[];
  pseudoStyles?: PcInspectorPseudoStyleGroup[];
  globalStyles?: PcInspectorGlobalStyleGroup[];
  globalTargetSuggestions?: string[];
  attributes: PcInspectorAttrItem[];
  usedBy: PcInspectorUsedByItem[];
  tokenSuggestions?: string[];
  isReadOnly?: boolean;
  isFallbackPreview?: boolean;
  /** Present when this node is backed by an external declaration-only component (e.g. `@fourthplaces/prism-ui`). */
  externalInfo?: {
    source: string;
    editableStyleGroups?: string[];
  } | null;
  slotInfo?: PcInspectorSlotInfo | null;
  textValue?: string | null;
  warnings?: PcInspectorWarningItem[];
  diagnostics?: PcInspectorDiagnosticItem[];
  /** Suppress duplicate node-diagnostics notice card when top-of-inspector DiagnosticsBar already renders them. */
  suppressDiagnosticsCard?: boolean;
  styleSectionTitle?: string;
  defaultStyleCollapsed?: boolean;
  onRenameNode?: (nodeId: string, nextName: string) => void;
  onSetModes?: (nodeId: string, nextModes: string[]) => void;
  onSwitchTarget?: (file: string, componentName: string) => void;
  onSetFrameBounds?: (nodeId: string, bounds: PcInspectorFrameBounds) => void;
  onSetStyleDecl?: (nodeId: string, property: string, rawValue: string) => void;
  onRemoveStyleDecl?: (nodeId: string, property: string) => void;
  onSetPseudoStyleDecl?: (nodeId: string, pseudo: string, property: string, rawValue: string) => void;
  onRemovePseudoStyleDecl?: (nodeId: string, pseudo: string, property: string) => void;
  onSetGlobalStyleDecl?: (nodeId: string, globalTarget: string, property: string, rawValue: string) => void;
  onRemoveGlobalStyleDecl?: (nodeId: string, globalTarget: string, property: string) => void;
  onSetAttr?: (nodeId: string, attrName: string, rawValue: string) => void;
  onRemoveAttr?: (nodeId: string, attrName: string) => void;
  onSetTextValue?: (nodeId: string, nextText: string) => void;
  onOverrideSlot?: (instanceId: string, slotName: string) => void;
  onResetSlot?: (insertId: string, slotName: string) => void;
  onJumpToUsage?: (file: string, component?: string | null, nodeId?: string | null) => void;
  onActivateVariant?: (variantNames: string[]) => void;
  onJumpToSource?: (file: string, component?: string | null) => void;
};

const PROP_NAME_COL_WIDTH = 96;

const PROP_NAME_TEXT_STYLE: React.CSSProperties = {
  overflow: 'hidden',
  textOverflow: 'ellipsis',
  whiteSpace: 'nowrap',
  minWidth: 0,
};

const INPUT_STYLE: React.CSSProperties = {
  flex: '1 1 0',
  minWidth: 0,
  width: '100%',
  boxSizing: 'border-box',
  height: 24,
  padding: '0 7px',
  borderRadius: 6,
  border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
  background: 'var(--dw-bgWell, rgba(255,255,255,0.045))',
  color: 'var(--dw-inkPrimary, inherit)',
  fontFamily: 'var(--dw-fontMono, ui-monospace, SFMono-Regular, monospace)',
  fontSize: 11,
  outline: 'none',
};

type InlineDraftAction =
  | { type: 'edit'; value: string }
  | { type: 'clear' };

function inlineDraftReducer(_state: string | null, action: InlineDraftAction): string | null {
  return action.type === 'edit' ? action.value : null;
}

function InlineValueInput(props: {
  value: string;
  placeholder?: string;
  listId?: string;
  testId?: string;
  onCommit: (next: string) => void;
}) {
  // Pure `null`-when-idle draft: renders `props.value` directly with ZERO useEffect sync!
  const [draft, dispatch] = useReducer(inlineDraftReducer, null);
  const shown = draft ?? props.value;

  const commit = () => {
    const trimmed = shown.trim();
    dispatch({ type: 'clear' });
    if (trimmed && trimmed !== props.value) {
      props.onCommit(trimmed);
    }
  };

  return (
    <input
      type="text"
      list={props.listId}
      value={shown}
      placeholder={props.placeholder}
      data-testid={props.testId}
      style={INPUT_STYLE}
      onChange={(e) => dispatch({ type: 'edit', value: e.target.value })}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === 'Enter') {
          e.currentTarget.blur();
        } else if (e.key === 'Escape') {
          dispatch({ type: 'clear' });
          e.currentTarget.blur();
        }
      }}
    />
  );
}

type PcPropsUiState = {
  forNodeId: string | null;
  expandedDecl: string | null;
  collapsedSections: Record<string, boolean>;
  adding: 'style' | 'pseudo' | 'global' | 'attr' | null;
  newPropName: string;
  newPropVal: string;
  newPseudoSelector: string;
  newPseudoProp: string;
  newPseudoVal: string;
  newGlobalTarget: string;
  newGlobalProp: string;
  newGlobalVal: string;
  newAttrName: string;
  newAttrVal: string;
};

type PcPropsUiAction =
  | { type: 'toggleSection'; key: string; current?: boolean }
  | { type: 'toggleDecl'; nodeId: string | null; property: string }
  | { type: 'toggleAdd'; nodeId: string | null; kind: 'style' | 'pseudo' | 'global' | 'attr' }
  | { type: 'closeAdd' }
  | { type: 'setNewPropName'; value: string }
  | { type: 'setNewPropVal'; value: string }
  | { type: 'resetNewStyle' }
  | { type: 'setNewPseudoSelector'; value: string }
  | { type: 'setNewPseudoProp'; value: string }
  | { type: 'setNewPseudoVal'; value: string }
  | { type: 'resetNewPseudo' }
  | { type: 'setNewGlobalTarget'; value: string }
  | { type: 'setNewGlobalProp'; value: string }
  | { type: 'setNewGlobalVal'; value: string }
  | { type: 'resetNewGlobal' }
  | { type: 'setNewAttrName'; value: string }
  | { type: 'setNewAttrVal'; value: string }
  | { type: 'resetNewAttr' };

const INITIAL_PC_PROPS_UI: PcPropsUiState = {
  forNodeId: null,
  expandedDecl: null,
  collapsedSections: {},
  adding: null,
  newPropName: '',
  newPropVal: '',
  newPseudoSelector: ':hover',
  newPseudoProp: '',
  newPseudoVal: '',
  newGlobalTarget: '',
  newGlobalProp: '',
  newGlobalVal: '',
  newAttrName: '',
  newAttrVal: '',
};

const COMMON_PSEUDO_SELECTORS = [
  ':hover',
  ':focus-visible',
  ':focus',
  ':active',
  ':disabled',
  '::placeholder',
  '::before',
  '::after',
] as const;

function pcPropsUiReducer(state: PcPropsUiState, action: PcPropsUiAction): PcPropsUiState {
  switch (action.type) {
    case 'toggleSection': {
      const prev =
        state.collapsedSections[action.key] !== undefined
          ? state.collapsedSections[action.key]
          : Boolean(action.current);
      return {
        ...state,
        collapsedSections: {
          ...state.collapsedSections,
          [action.key]: !prev,
        },
      };
    }
    case 'toggleDecl': {
      const sameNode = state.forNodeId === action.nodeId;
      const cur = sameNode ? state.expandedDecl : null;
      return {
        ...state,
        forNodeId: action.nodeId,
        expandedDecl: cur === action.property ? null : action.property,
      };
    }
    case 'toggleAdd': {
      const sameNode = state.forNodeId === action.nodeId;
      const curAdding = sameNode ? state.adding : null;
      const sectionKey =
        action.kind === 'style'
          ? 'style'
          : action.kind === 'pseudo'
            ? 'pseudoStyles'
            : action.kind === 'global'
              ? 'globalStyles'
              : 'attrs';
      return {
        ...state,
        forNodeId: action.nodeId,
        collapsedSections: { ...state.collapsedSections, [sectionKey]: false },
        adding: curAdding === action.kind ? null : action.kind,
      };
    }
    case 'closeAdd':
      return { ...state, adding: null };
    case 'setNewPropName':
      return { ...state, newPropName: action.value };
    case 'setNewPropVal':
      return { ...state, newPropVal: action.value };
    case 'resetNewStyle':
      return { ...state, adding: null, newPropName: '', newPropVal: '' };
    case 'setNewPseudoSelector':
      return { ...state, newPseudoSelector: action.value };
    case 'setNewPseudoProp':
      return { ...state, newPseudoProp: action.value };
    case 'setNewPseudoVal':
      return { ...state, newPseudoVal: action.value };
    case 'resetNewPseudo':
      return { ...state, adding: null, newPseudoProp: '', newPseudoVal: '' };
    case 'setNewGlobalTarget':
      return { ...state, newGlobalTarget: action.value };
    case 'setNewGlobalProp':
      return { ...state, newGlobalProp: action.value };
    case 'setNewGlobalVal':
      return { ...state, newGlobalVal: action.value };
    case 'resetNewGlobal':
      return { ...state, adding: null, newGlobalProp: '', newGlobalVal: '' };
    case 'setNewAttrName':
      return { ...state, newAttrName: action.value };
    case 'setNewAttrVal':
      return { ...state, newAttrVal: action.value };
    case 'resetNewAttr':
      return { ...state, adding: null, newAttrName: '', newAttrVal: '' };
  }
}

function PcPropertiesPanelInner(props: PcPropertiesPanelProps) {
  const {
    mode = 'all',
    nodeId,
    nodeName,
    nodeTag,
    activeVariantCombo = [],
    implementsContract = null,
    targetSiblings = [],
    modes = [],
    availableModes = [],
    frameBounds,
    styles,
    inheritedAndInactiveStyles = [],
    pseudoStyles = [],
    globalStyles = [],
    globalTargetSuggestions = [],
    attributes,
    usedBy,
    tokenSuggestions = [],
    isReadOnly = false,
    isFallbackPreview = false,
    externalInfo = null,
    slotInfo = null,
    textValue = null,
    warnings = [],
    diagnostics = [],
    suppressDiagnosticsCard = false,
    styleSectionTitle = 'Style',
    defaultStyleCollapsed = false,
    onRenameNode: rawOnRenameNode,
    onSetModes: rawOnSetModes,
    onSwitchTarget,
    onSetFrameBounds: rawOnSetFrameBounds,
    onSetStyleDecl: rawOnSetStyleDecl,
    onRemoveStyleDecl: rawOnRemoveStyleDecl,
    onSetPseudoStyleDecl: rawOnSetPseudoStyleDecl,
    onRemovePseudoStyleDecl: rawOnRemovePseudoStyleDecl,
    onSetGlobalStyleDecl: rawOnSetGlobalStyleDecl,
    onRemoveGlobalStyleDecl: rawOnRemoveGlobalStyleDecl,
    onSetAttr: rawOnSetAttr,
    onRemoveAttr: rawOnRemoveAttr,
    onSetTextValue: rawOnSetTextValue,
    onOverrideSlot,
    onResetSlot,
    onJumpToUsage,
    onActivateVariant,
    onJumpToSource,
  } = props;
  const resolvedJumpToSource =
    onJumpToSource ?? (onJumpToUsage ? (file: string, comp?: string | null) => onJumpToUsage(file, comp) : undefined);

  // Enforce strict read-only boundary on fallback preview / shadow descendants (Copy-on-Write only)
  const onRenameNode = isReadOnly ? undefined : rawOnRenameNode;
  const onSetModes = isReadOnly ? undefined : rawOnSetModes;
  const onSetFrameBounds = isReadOnly ? undefined : rawOnSetFrameBounds;
  const onSetStyleDecl = isReadOnly ? undefined : rawOnSetStyleDecl;
  const onRemoveStyleDecl = isReadOnly ? undefined : rawOnRemoveStyleDecl;
  const onSetPseudoStyleDecl = isReadOnly ? undefined : rawOnSetPseudoStyleDecl;
  const onRemovePseudoStyleDecl = isReadOnly ? undefined : rawOnRemovePseudoStyleDecl;
  const onSetGlobalStyleDecl = isReadOnly ? undefined : rawOnSetGlobalStyleDecl;
  const onRemoveGlobalStyleDecl = isReadOnly ? undefined : rawOnRemoveGlobalStyleDecl;
  const onSetAttr = isReadOnly ? undefined : rawOnSetAttr;
  const onRemoveAttr = isReadOnly ? undefined : rawOnRemoveAttr;
  const onSetTextValue = isReadOnly ? undefined : rawOnSetTextValue;

  const [ui, dispatch] = useReducer(pcPropsUiReducer, INITIAL_PC_PROPS_UI);
  const sameNode = ui.forNodeId === nodeId;
  const expandedDecl = sameNode ? ui.expandedDecl : null;
  const addingStyle = sameNode && ui.adding === 'style';
  const addingPseudo = sameNode && ui.adding === 'pseudo';
  const addingGlobal = sameNode && ui.adding === 'global';
  const addingAttr = sameNode && ui.adding === 'attr';
  const collapsedSections = ui.collapsedSections;
  const isStyleCollapsed = collapsedSections.style ?? Boolean(defaultStyleCollapsed);
  const isPseudoCollapsed =
    collapsedSections.pseudoStyles ?? (mode === 'design' && pseudoStyles.length === 0);
  const isGlobalCollapsed =
    collapsedSections.globalStyles ?? (mode === 'design' && globalStyles.length === 0);
  const toggleSection = (key: string, current?: boolean) =>
    dispatch({ type: 'toggleSection', key, current });

  const showDesign = mode === 'all' || mode === 'design';
  const showProperties = mode === 'all' || mode === 'properties';

  if (!nodeId && !slotInfo && usedBy.length === 0) return null;
  if (
    mode === 'design' &&
    !nodeId &&
    styles.length === 0 &&
    pseudoStyles.length === 0 &&
    globalStyles.length === 0 &&
    !frameBounds
  ) {
    return null;
  }

  const tokenListId = 'dw-pc-token-suggestions';
  const globalTargetListId = 'dw-pc-global-target-suggestions';

  const commitNewStyle = () => {
    if (!nodeId || !onSetStyleDecl) return;
    const p = ui.newPropName.trim();
    const v = ui.newPropVal.trim();
    if (p && v) {
      onSetStyleDecl(nodeId, p, v);
      dispatch({ type: 'resetNewStyle' });
    }
  };

  const commitNewPseudo = () => {
    if (!nodeId || !onSetPseudoStyleDecl) return;
    const sel = ui.newPseudoSelector.trim();
    const p = ui.newPseudoProp.trim();
    const v = ui.newPseudoVal.trim();
    if (sel && p && v) {
      onSetPseudoStyleDecl(nodeId, sel, p, v);
      dispatch({ type: 'resetNewPseudo' });
    }
  };

  const commitNewGlobal = () => {
    if (!nodeId || !onSetGlobalStyleDecl) return;
    const target = ui.newGlobalTarget.trim();
    const p = ui.newGlobalProp.trim();
    const v = ui.newGlobalVal.trim();
    if (target && p && v) {
      onSetGlobalStyleDecl(nodeId, target, p, v);
      dispatch({ type: 'resetNewGlobal' });
    }
  };

  const commitNewAttr = () => {
    if (!nodeId || !onSetAttr) return;
    const k = ui.newAttrName.trim();
    const v = ui.newAttrVal.trim();
    if (k && v) {
      onSetAttr(nodeId, k, v);
      dispatch({ type: 'resetNewAttr' });
    }
  };

  const updateFrameField = (field: keyof PcInspectorFrameBounds, raw: string) => {
    if (!nodeId || !frameBounds || !onSetFrameBounds) return;
    const n = Number(raw);
    if (!Number.isFinite(n)) return;
    onSetFrameBounds(nodeId, { ...frameBounds, [field]: Math.round(n) });
  };

  return (
    <div data-testid="pc-properties-panel">
      {tokenSuggestions.length > 0 ? (
        <datalist id={tokenListId}>
          {tokenSuggestions.map((tok) => (
            <option key={tok} value={tok} />
          ))}
        </datalist>
      ) : null}

      {/* External Library Component Editability Notice (self-hosted in right-panel.pc) */}
      {externalInfo ? (
        <InspectorNoticeCard
          tone="neutral"
          root={{ 'data-testid': 'pc-external-banner' }}
          title={externalInfo.source}
          badge={<BadgePill>External</BadgePill>}
          body={
            showDesign && !showProperties ? (
              <div>
                {externalInfo.editableStyleGroups && externalInfo.editableStyleGroups.length > 0
                  ? `Editable wrapper styles: ${externalInfo.editableStyleGroups.join(', ')}. Visual styles, pseudo-states, and component internals are managed by ${externalInfo.source} (non-editable).`
                  : `Component internals are managed by ${externalInfo.source} (non-editable).`}
              </div>
            ) : (
              <div>
                {isReadOnly
                  ? `Declaration stub for ${externalInfo.source}. Internals are managed by the library and cannot be edited here.`
                  : `Props, slots, rename, and delete are editable. Visual internals are managed by ${externalInfo.source} (non-editable).`}
              </div>
            )
          }
        />
      ) : null}

      {/* Slot Context & Copy-on-Write Fallback Banner (self-hosted in right-panel.pc) */}
      {showProperties && (slotInfo || isReadOnly) ? (
        <InspectorNoticeCard
          tone={isFallbackPreview || slotInfo?.canOverrideInInstance ? 'slot' : 'neutral'}
          root={{ 'data-testid': 'pc-slot-banner' }}
          title={
            slotInfo
              ? `${slotInfo.ownerComponentName}.${slotInfo.slotName}`
              : 'Read-only Instance Shadow'
          }
          badge={
            slotInfo ? (
              <BadgePill tone="slot">
                {slotInfo.state === 'fallback'
                  ? 'Default'
                  : slotInfo.state === 'filled'
                    ? 'Filled'
                    : slotInfo.state === 'empty'
                      ? 'Empty'
                      : 'Unrendered'}
              </BadgePill>
            ) : (
              <BadgePill>Read-only</BadgePill>
            )
          }
          body={
            isReadOnly ? (
              <div>
                {isFallbackPreview
                  ? 'Showing default slot content from the Main Component. Override in this instance to edit safely.'
                  : slotInfo
                    ? 'Unfilled slot preview. Override in this instance to customize its content.'
                    : 'This element belongs to the Main Component definition and is read-only here.'}
              </div>
            ) : null
          }
          action={
            slotInfo?.canOverrideInInstance && onOverrideSlot ? (
              <InspectorNoticeActionBtn
                primary
                root={{
                  'data-testid': 'pc-override-slot-btn',
                  onClick: () => onOverrideSlot(slotInfo.ownerInstanceSourceId, slotInfo.slotName),
                }}
              >
                Override in this instance
              </InspectorNoticeActionBtn>
            ) : slotInfo?.canClearSlot && slotInfo.explicitInsertId && onResetSlot ? (
              <InspectorNoticeActionBtn
                root={{
                  'data-testid': 'pc-reset-slot-btn',
                  onClick: () => onResetSlot(slotInfo.explicitInsertId!, slotInfo.slotName),
                }}
              >
                Reset to default
              </InspectorNoticeActionBtn>
            ) : null
          }
        />
      ) : null}

      {/* Node-scoped Slot Warnings & AST Diagnostics (self-hosted in right-panel.pc) */}
      {showProperties && warnings.length > 0 ? (
        <InspectorNoticeCard
          tone="warning"
          root={{ 'data-testid': 'pc-node-warnings' }}
          title="Slot Warning"
          badge={<BadgePill>{warnings.length}</BadgePill>}
          body={warnings.map((w, idx) => (
            <div key={`${w.kind}-${idx}`}>{w.message}</div>
          ))}
        />
      ) : null}

      {showProperties && !suppressDiagnosticsCard && diagnostics.length > 0 ? (
        <InspectorNoticeCard
          tone={diagnostics.some((d) => d.severity === 'error') ? 'error' : 'warning'}
          root={{ 'data-testid': 'pc-node-diagnostics' }}
          title={diagnostics.some((d) => d.severity === 'error') ? 'Node Error' : 'Node Diagnostic'}
          badge={<BadgePill>{diagnostics.length}</BadgePill>}
          body={diagnostics.map((d, idx) => (
            <div key={`${d.code}-${idx}`}>
              <span>{d.message}</span>
              {d.hint ? <div style={{ opacity: 0.72, marginTop: 2 }}>{d.hint}</div> : null}
            </div>
          ))}
        />
      ) : null}

      {/* Multi-Target Shared Interface Switcher (`implements api.*Props` -> Web | iOS | Android) */}
      {showDesign && implementsContract ? (
        <div
          data-testid="pc-implements-switcher"
          style={{
            display: 'flex',
            flexDirection: 'column',
            gap: 6,
            padding: '8px 10px',
            borderBottom: '1px solid var(--dw-border, rgba(255,255,255,0.08))',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
            <span style={{ fontSize: 10, textTransform: 'uppercase', letterSpacing: '0.04em', opacity: 0.6 }}>
              Implements
            </span>
            <BadgePill>{implementsContract}</BadgePill>
          </div>
          {targetSiblings.length > 0 ? (
            <div
              role="tablist"
              aria-label={`Target implementations for ${implementsContract}`}
              style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}
            >
              {targetSiblings.map((sib) => (
                <button
                  key={`${sib.target}:${sib.file}:${sib.componentName}`}
                  type="button"
                  role="tab"
                  aria-selected={sib.active}
                  data-testid={`pc-target-switch-${sib.target}`}
                  onClick={() => {
                    if (!sib.active) onSwitchTarget?.(sib.file, sib.componentName);
                  }}
                  style={{
                    flex: 1,
                    minWidth: 54,
                    height: 24,
                    padding: '0 8px',
                    borderRadius: 6,
                    border: sib.active
                      ? '1px solid var(--dw-accent, #7c9bff)'
                      : '1px solid var(--dw-border, rgba(255,255,255,0.12))',
                    background: sib.active ? 'var(--dw-accentSoft, rgba(124,155,255,0.16))' : 'transparent',
                    color: 'inherit',
                    fontSize: 11,
                    fontWeight: sib.active ? 600 : 500,
                    cursor: sib.active ? 'default' : 'pointer',
                    display: 'inline-flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    gap: 4,
                  }}
                >
                  <span>{sib.label}</span>
                  {sib.errorCount && sib.errorCount > 0 ? (
                    <span
                      style={{
                        fontSize: 9.5,
                        padding: '0 4px',
                        borderRadius: 999,
                        background: 'rgba(239,68,68,0.22)',
                        color: 'var(--dw-danger, #f87171)',
                      }}
                    >
                      {sib.errorCount}
                    </span>
                  ) : null}
                </button>
              ))}
            </div>
          ) : null}
        </div>
      ) : null}

      {/* Figma-style Frame Mode Multi-Select (`mode: t.block` / `mode: [t.dark, t.block]`) */}
      {showDesign && nodeId && (availableModes.length > 0 || modes.length > 0) ? (
        <SidebarSectionPanel
          collapsed={Boolean(collapsedSections.frameModes)}
          toggleBtn={{ onClick: () => toggleSection('frameModes') }}
          chevron={<IconChevron open={!collapsedSections.frameModes} />}
          title="Mode"
          actions={
            modes.length > 0 ? (
              <BadgePill>{modes.length === 1 ? modes[0] : `${modes.length} active`}</BadgePill>
            ) : (
              <span style={{ fontSize: 10.5, opacity: 0.55 }}>Auto</span>
            )
          }
          body={{ style: { gap: '6px', padding: '4px 10px 10px' } }}
        >
          <div data-testid="pc-frame-modes" style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
            {modes.length > 0 ? (
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
                {modes.map((m) => (
                  <span
                    key={m}
                    data-testid={`pc-active-mode-${m}`}
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 4,
                      padding: '2px 7px',
                      borderRadius: 999,
                      fontSize: 10.5,
                      fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                      background: 'var(--dw-accentSoft, rgba(124,155,255,0.16))',
                      border: '1px solid var(--dw-accent, #7c9bff)',
                    }}
                  >
                    <span>{m}</span>
                    {onSetModes ? (
                      <button
                        type="button"
                        aria-label={`Remove mode ${m}`}
                        onClick={() => onSetModes(nodeId, modes.filter((x) => x !== m))}
                        style={{
                          border: 'none',
                          background: 'transparent',
                          color: 'inherit',
                          cursor: 'pointer',
                          padding: 0,
                          fontSize: 11,
                          lineHeight: 1,
                          opacity: 0.8,
                        }}
                      >
                        ×
                      </button>
                    ) : null}
                  </span>
                ))}
              </div>
            ) : null}
            {onSetModes && availableModes.length > 0 ? (
              <select
                aria-label="Add frame mode"
                data-testid="pc-frame-mode-select"
                value=""
                onChange={(e) => {
                  const chosen = e.target.value;
                  if (!chosen) return;
                  if (chosen === '__clear__') {
                    onSetModes(nodeId, []);
                    return;
                  }
                  const next = modes.includes(chosen)
                    ? modes.filter((x) => x !== chosen)
                    : [...modes, chosen];
                  onSetModes(nodeId, next);
                }}
                style={{
                  ...INPUT_STYLE,
                  width: '100%',
                  cursor: 'pointer',
                  fontFamily: 'inherit',
                }}
              >
                <option value="">
                  {modes.length > 0 ? '+ Add or toggle mode…' : 'Inherit parent mode (Auto)…'}
                </option>
                {availableModes.map((opt) => {
                  const active = modes.includes(opt.refPath);
                  return (
                    <option key={opt.refPath} value={opt.refPath}>
                      {active ? `✓ ${opt.label} (${opt.refPath})` : `${opt.label} (${opt.refPath})`}
                    </option>
                  );
                })}
                {modes.length > 0 ? <option value="__clear__">Reset to Auto (clear modes)</option> : null}
              </select>
            ) : null}
          </div>
        </SidebarSectionPanel>
      ) : null}

      {/* Frame Bounds in Design mode */}
      {mode === 'design' && nodeId && frameBounds && onSetFrameBounds ? (
        <SidebarSectionPanel
          collapsed={Boolean(collapsedSections.frame)}
          toggleBtn={{ onClick: () => toggleSection('frame') }}
          chevron={<IconChevron open={!collapsedSections.frame} />}
          title="Frame"
          body={{ style: { gap: '6px', padding: '4px 10px 10px' } }}
        >
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(2, minmax(0, 1fr))',
              gap: 6,
            }}
            data-testid="pc-prop-frame-bounds"
          >
            {(['x', 'y', 'width', 'height'] as const).map((field) => (
              <div key={field} style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                <span
                  style={{
                    width: 14,
                    fontSize: 10,
                    textTransform: 'uppercase',
                    opacity: 0.55,
                    flexShrink: 0,
                  }}
                >
                  {field === 'width' ? 'W' : field === 'height' ? 'H' : field.toUpperCase()}
                </span>
                <InlineValueInput
                  value={String(Math.round(frameBounds[field]))}
                  testId={`pc-frame-${field}`}
                  onCommit={(val) => updateFrameField(field, val)}
                />
              </div>
            ))}
          </div>
        </SidebarSectionPanel>
      ) : null}

      {/* Node Identity, Text & Frame Bounds (in Properties / All mode) */}
      {showProperties && nodeId ? (
        <SidebarSectionPanel
          collapsed={Boolean(collapsedSections.props)}
          toggleBtn={{ onClick: () => toggleSection('props') }}
          chevron={<IconChevron open={!collapsedSections.props} />}
          title={mode === 'properties' ? 'Node' : 'Properties'}
          actions={nodeTag ? <BadgePill>{nodeTag}</BadgePill> : null}
          body={{ style: { gap: '6px', padding: '4px 10px 10px' } }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span style={{ width: 52, fontSize: 11, opacity: 0.65, flexShrink: 0 }}>Id</span>
            {onRenameNode ? (
              <InlineValueInput
                value={nodeName}
                placeholder="Unnamed"
                testId="pc-prop-id-input"
                onCommit={(next) => onRenameNode(nodeId, next)}
              />
            ) : (
              <span style={{ fontSize: 11, fontFamily: 'ui-monospace, monospace' }}>
                {nodeName || 'Unnamed'}
              </span>
            )}
          </div>

          {textValue !== null ? (
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span style={{ width: 52, fontSize: 11, opacity: 0.65, flexShrink: 0 }}>Text</span>
              {onSetTextValue ? (
                <InlineValueInput
                  value={textValue}
                  placeholder="Text content"
                  testId="pc-prop-text-input"
                  onCommit={(next) => onSetTextValue(nodeId, next)}
                />
              ) : (
                <span style={{ fontSize: 11, opacity: 0.85, wordBreak: 'break-word' }}>
                  {textValue}
                </span>
              )}
            </div>
          ) : null}

          {mode === 'all' && frameBounds && onSetFrameBounds ? (
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: 'repeat(2, minmax(0, 1fr))',
                gap: 6,
                marginTop: 4,
              }}
              data-testid="pc-prop-frame-bounds"
            >
              {(['x', 'y', 'width', 'height'] as const).map((field) => (
                <div key={field} style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                  <span
                    style={{
                      width: 14,
                      fontSize: 10,
                      textTransform: 'uppercase',
                      opacity: 0.55,
                      flexShrink: 0,
                    }}
                  >
                    {field === 'width' ? 'W' : field === 'height' ? 'H' : field.toUpperCase()}
                  </span>
                  <InlineValueInput
                    value={String(Math.round(frameBounds[field]))}
                    testId={`pc-frame-${field}`}
                    onCommit={(val) => updateFrameField(field, val)}
                  />
                </div>
              ))}
            </div>
          ) : null}
        </SidebarSectionPanel>
      ) : null}

      {/* Style Declarations with Inherited / Overridden / Token Provenance */}
      {showDesign && nodeId && (styles.length > 0 || onSetStyleDecl) ? (
        <SidebarSectionPanel
          collapsed={isStyleCollapsed}
          toggleBtn={{ onClick: () => toggleSection('style', isStyleCollapsed) }}
          chevron={<IconChevron open={!isStyleCollapsed} />}
          title={styleSectionTitle}
          count={styles.length > 0 ? <BadgePill>{styles.length}</BadgePill> : null}
          body={{ style: { gap: '6px', padding: '4px 10px 10px' } }}
          actions={
            <>
              {activeVariantCombo.length > 0 ? (
                <BadgePill tone="active">{activeVariantCombo.join(' + ')}</BadgePill>
              ) : null}
              {onSetStyleDecl ? (
                <RowIconAction
                  root={{
                    title: 'Add style declaration',
                    'aria-label': 'Add style declaration',
                    'data-testid': 'pc-style-add-btn',
                    onClick: (e) => {
                      e.stopPropagation();
                      dispatch({ type: 'toggleAdd', nodeId, kind: 'style' });
                    },
                  }}
                >
                  <IconPlus />
                </RowIconAction>
              ) : null}
            </>
          }
        >
          {styles.map((item) => {
            const isExpanded = expandedDecl === item.property;
            const diag = item.diagnostic ?? null;
            const hasAnyRemovable = Boolean(onRemoveStyleDecl && styles.some((s) => s.removable));
            return (
              <div
                key={item.property}
                data-testid={diag ? `pc-decl-diag-${item.property}` : undefined}
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 4,
                  ...(diag
                    ? {
                        padding: 5,
                        borderRadius: 6,
                        background:
                          diag.severity === 'error'
                            ? 'rgba(244, 63, 94, 0.1)'
                            : 'rgba(245, 158, 11, 0.09)',
                        border:
                          diag.severity === 'error'
                            ? '1px solid rgba(244, 63, 94, 0.42)'
                            : '1px solid rgba(245, 158, 11, 0.38)',
                      }
                    : null),
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                  <DeclProvenancePill
                    origin={item.originKind}
                    root={{
                      title: `${item.property} · ${item.originSummary} (click for provenance)`,
                      'data-testid': `pc-decl-pill-${item.property}`,
                      onClick: () =>
                        dispatch({ type: 'toggleDecl', nodeId, property: item.property }),
                    }}
                  >
                    <span style={PROP_NAME_TEXT_STYLE}>{item.property}</span>
                    <ProvenanceIndicators provenance={item.provenanceDetail} />
                  </DeclProvenancePill>

                  {onSetStyleDecl ? (
                    <InlineValueInput
                      value={item.displayValue}
                      listId={tokenSuggestions.length > 0 ? tokenListId : undefined}
                      testId={`pc-decl-val-${item.property}`}
                      onCommit={(val) => onSetStyleDecl(nodeId, item.property, val)}
                    />
                  ) : (
                    <span
                      style={{
                        flex: '1 1 0',
                        minWidth: 0,
                        fontSize: 11,
                        fontFamily: 'ui-monospace, monospace',
                        opacity: 0.85,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {item.displayValue}
                    </span>
                  )}

                  {item.removable && onRemoveStyleDecl ? (
                    <RowIconAction
                      tone="danger"
                      root={{
                        title: `Remove ${item.property}`,
                        'aria-label': `Remove ${item.property}`,
                        'data-testid': `pc-decl-remove-${item.property}`,
                        onClick: () => onRemoveStyleDecl(nodeId, item.property),
                      }}
                    >
                      ×
                    </RowIconAction>
                  ) : hasAnyRemovable ? (
                    <span aria-hidden="true" style={{ width: 20, flexShrink: 0 }} />
                  ) : null}
                </div>

                {diag ? (
                  <InspectorInlineDiagnostic
                    tone={diag.severity}
                    root={{ 'data-testid': `pc-decl-inline-diag-${item.property}` }}
                    hint={diag.hint ?? undefined}
                  >
                    {diag.message}
                  </InspectorInlineDiagnostic>
                ) : null}

                {isExpanded ? (
                  item.provenanceDetail ? (
                    <div
                      data-testid={`pc-decl-origin-${item.property}`}
                      style={{
                        padding: '7px 8px',
                        borderRadius: 7,
                        background: 'var(--dw-surface-2, rgba(255, 255, 255, 0.035))',
                        border: '1px solid var(--dw-border, rgba(255, 255, 255, 0.08))',
                      }}
                    >
                      <ProvenanceStackBody
                        label={item.property}
                        provenance={item.provenanceDetail}
                        compact
                        onReset={
                          item.removable && onRemoveStyleDecl
                            ? () => onRemoveStyleDecl(nodeId, item.property)
                            : undefined
                        }
                        onActivateVariant={onActivateVariant}
                        onJumpToSource={resolvedJumpToSource}
                      />
                    </div>
                  ) : (
                    <DeclOriginCard root={{ 'data-testid': `pc-decl-origin-${item.property}` }}>
                      <span>{item.originSummary}</span>
                      <BadgePill>{item.originKind}</BadgePill>
                    </DeclOriginCard>
                  )
                ) : null}
              </div>
            );
          })}

          {addingStyle && onSetStyleDecl ? (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                commitNewStyle();
              }}
              style={{ display: 'flex', alignItems: 'center', gap: 5, marginTop: 2 }}
            >
              <input
                type="text"
                autoFocus
                placeholder="property"
                value={ui.newPropName}
                data-testid="pc-style-new-prop"
                style={{ ...INPUT_STYLE, flex: `0 0 ${PROP_NAME_COL_WIDTH}px`, width: PROP_NAME_COL_WIDTH }}
                onChange={(e) => dispatch({ type: 'setNewPropName', value: e.target.value })}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') dispatch({ type: 'closeAdd' });
                }}
              />
              <input
                type="text"
                list={tokenSuggestions.length > 0 ? tokenListId : undefined}
                placeholder="value / theme.*"
                value={ui.newPropVal}
                data-testid="pc-style-new-val"
                style={INPUT_STYLE}
                onChange={(e) => dispatch({ type: 'setNewPropVal', value: e.target.value })}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') dispatch({ type: 'closeAdd' });
                }}
              />
              <button
                type="submit"
                data-testid="pc-style-new-submit"
                style={{
                  height: 24,
                  padding: '0 7px',
                  borderRadius: 6,
                  border: '1px solid var(--dw-border, rgba(255,255,255,0.14))',
                  background: 'transparent',
                  color: 'inherit',
                  fontSize: 10.5,
                  cursor: 'pointer',
                }}
              >
                Add
              </button>
            </form>
          ) : null}

          {styles.length === 0 && !addingStyle ? (
            <div style={{ fontSize: 11, opacity: 0.5 }}>No authored styles on this node</div>
          ) : null}

          {inheritedAndInactiveStyles.length > 0 ? (() => {
            const isInheritedCollapsed = collapsedSections.inheritedStyles ?? true;
            return (
              <div
                data-testid="pc-inherited-inactive-section"
                style={{
                  marginTop: 6,
                  paddingTop: 6,
                  borderTop: '1px solid var(--dw-border, rgba(255,255,255,0.08))',
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 4,
                }}
              >
                <button
                  type="button"
                  data-testid="pc-inherited-inactive-toggle"
                  onClick={() => toggleSection('inheritedStyles', isInheritedCollapsed)}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 6,
                    padding: '4px 2px',
                    border: 'none',
                    background: 'transparent',
                    color: 'var(--dw-inkMuted, rgba(255,255,255,0.58))',
                    fontSize: 10.5,
                    fontWeight: 550,
                    cursor: 'pointer',
                    textAlign: 'left',
                    width: '100%',
                  }}
                >
                  <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
                    <IconChevron open={!isInheritedCollapsed} />
                    <span>Inherited</span>
                  </span>
                  <BadgePill>{inheritedAndInactiveStyles.length}</BadgePill>
                </button>
                {!isInheritedCollapsed
                  ? inheritedAndInactiveStyles.map((item) => {
                      const rowKey = `inherited:${item.property}`;
                      const isExpanded = expandedDecl === rowKey;
                      return (
                        <div
                          key={rowKey}
                          data-testid={`pc-inherited-row-${item.property}`}
                          style={{ display: 'flex', flexDirection: 'column', gap: 4 }}
                        >
                          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                            <DeclProvenancePill
                              origin={item.originKind}
                              root={{
                                title: `${item.property} · ${item.originSummary} (click for provenance)`,
                                'data-testid': `pc-inherited-pill-${item.property}`,
                                onClick: () =>
                                  dispatch({ type: 'toggleDecl', nodeId, property: rowKey }),
                              }}
                            >
                              <span style={PROP_NAME_TEXT_STYLE}>{item.property}</span>
                              <ProvenanceIndicators provenance={item.provenanceDetail} />
                            </DeclProvenancePill>
                            <span
                              style={{
                                flex: 1,
                                fontSize: 11,
                                fontFamily: 'ui-monospace, monospace',
                                opacity: 0.72,
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                                whiteSpace: 'nowrap',
                              }}
                            >
                              {item.displayValue}
                            </span>
                          </div>
                          {isExpanded && item.provenanceDetail ? (
                            <div
                              data-testid={`pc-inherited-origin-${item.property}`}
                              style={{
                                padding: '7px 8px',
                                borderRadius: 7,
                                background: 'var(--dw-surface-2, rgba(255, 255, 255, 0.035))',
                                border: '1px solid var(--dw-border, rgba(255, 255, 255, 0.08))',
                              }}
                            >
                              <ProvenanceStackBody
                                label={item.property}
                                provenance={item.provenanceDetail}
                                compact
                                onActivateVariant={onActivateVariant}
                                onJumpToSource={resolvedJumpToSource}
                              />
                            </div>
                          ) : null}
                        </div>
                      );
                    })
                  : null}
              </div>
            );
          })() : null}
        </SidebarSectionPanel>
      ) : null}

      {/* Pseudo-element & Pseudo-class Styles (:hover, ::placeholder, :focus-visible, etc.) */}
      {showDesign && (pseudoStyles.length > 0 || (nodeId && onSetPseudoStyleDecl)) ? (
        <SidebarSectionPanel
          collapsed={isPseudoCollapsed}
          toggleBtn={{ onClick: () => toggleSection('pseudoStyles', isPseudoCollapsed) }}
          chevron={<IconChevron open={!isPseudoCollapsed} />}
          title="Pseudo States"
          count={pseudoStyles.length > 0 ? <BadgePill>{pseudoStyles.length}</BadgePill> : null}
          body={{ style: { gap: '8px', padding: '4px 10px 10px' } }}
          actions={
            nodeId && onSetPseudoStyleDecl ? (
              <RowIconAction
                root={{
                  title: 'Add pseudo-state style',
                  'aria-label': 'Add pseudo-state style',
                  'data-testid': 'pc-pseudo-add-btn',
                  onClick: (e) => {
                    e.stopPropagation();
                    dispatch({ type: 'toggleAdd', nodeId, kind: 'pseudo' });
                  },
                }}
              >
                <IconPlus />
              </RowIconAction>
            ) : null
          }
        >
          {pseudoStyles.map((group) => (
            <div
              key={group.pseudo}
              data-testid={`pc-pseudo-group-${group.pseudo}`}
              style={{ display: 'flex', flexDirection: 'column', gap: 4 }}
            >
              <PseudoStateHeader
                selector={group.pseudo}
                count={<BadgePill>{group.styles.length}</BadgePill>}
              />
              {group.styles.map((st) => (
                <div
                  key={`${group.pseudo}:${st.property}`}
                  style={{ display: 'flex', alignItems: 'center', gap: 6 }}
                >
                  <DeclProvenancePill
                    origin={st.originKind}
                    root={{ title: st.originSummary }}
                  >
                    <span style={PROP_NAME_TEXT_STYLE}>{st.property}</span>
                  </DeclProvenancePill>
                  {nodeId && onSetPseudoStyleDecl ? (
                    <InlineValueInput
                      value={st.displayValue}
                      listId={tokenSuggestions.length > 0 ? tokenListId : undefined}
                      testId={`pc-pseudo-val-${group.pseudo}-${st.property}`}
                      onCommit={(val) => onSetPseudoStyleDecl(nodeId, group.pseudo, st.property, val)}
                    />
                  ) : (
                    <span
                      style={{
                        flex: 1,
                        textAlign: 'right',
                        fontSize: 11,
                        fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                        opacity: 0.85,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {st.displayValue}
                    </span>
                  )}
                  {nodeId && st.removable && onRemovePseudoStyleDecl ? (
                    <RowIconAction
                      tone="danger"
                      root={{
                        title: `Remove ${group.pseudo} ${st.property}`,
                        'data-testid': `pc-pseudo-del-${group.pseudo}-${st.property}`,
                        onClick: () => onRemovePseudoStyleDecl(nodeId, group.pseudo, st.property),
                      }}
                    >
                      ×
                    </RowIconAction>
                  ) : null}
                </div>
              ))}
            </div>
          ))}

          {addingPseudo && nodeId && onSetPseudoStyleDecl ? (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                commitNewPseudo();
              }}
              style={{ display: 'flex', flexDirection: 'column', gap: 5, marginTop: 2 }}
            >
              <select
                value={ui.newPseudoSelector}
                data-testid="pc-pseudo-new-selector"
                style={INPUT_STYLE}
                onChange={(e) => dispatch({ type: 'setNewPseudoSelector', value: e.target.value })}
              >
                {COMMON_PSEUDO_SELECTORS.map((sel) => (
                  <option key={sel} value={sel}>
                    {sel}
                  </option>
                ))}
              </select>
              <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                <input
                  type="text"
                  autoFocus
                  placeholder="property"
                  value={ui.newPseudoProp}
                  data-testid="pc-pseudo-new-prop"
                  style={{ ...INPUT_STYLE, maxWidth: 92 }}
                  onChange={(e) => dispatch({ type: 'setNewPseudoProp', value: e.target.value })}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') dispatch({ type: 'closeAdd' });
                  }}
                />
                <input
                  type="text"
                  list={tokenSuggestions.length > 0 ? tokenListId : undefined}
                  placeholder="value"
                  value={ui.newPseudoVal}
                  data-testid="pc-pseudo-new-val"
                  style={INPUT_STYLE}
                  onChange={(e) => dispatch({ type: 'setNewPseudoVal', value: e.target.value })}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') dispatch({ type: 'closeAdd' });
                  }}
                />
                <button
                  type="submit"
                  data-testid="pc-pseudo-new-submit"
                  style={{
                    height: 24,
                    padding: '0 7px',
                    borderRadius: 6,
                    border: '1px solid var(--dw-border, rgba(255,255,255,0.14))',
                    background: 'transparent',
                    color: 'inherit',
                    fontSize: 10.5,
                    cursor: 'pointer',
                  }}
                >
                  Add
                </button>
              </div>
            </form>
          ) : null}
        </SidebarSectionPanel>
      ) : null}

      {/* Explicit `style global "<target>"` Descendant Escapes (amber-badged, target-validated) */}
      {showDesign &&
      (globalStyles.length > 0 || (nodeId && nodeTag === 'slot' && onSetGlobalStyleDecl)) ? (
        <SidebarSectionPanel
          collapsed={isGlobalCollapsed}
          toggleBtn={{ onClick: () => toggleSection('globalStyles', isGlobalCollapsed) }}
          chevron={<IconChevron open={!isGlobalCollapsed} />}
          title="Global Targets"
          count={globalStyles.length > 0 ? <BadgePill>{globalStyles.length}</BadgePill> : null}
          body={{ style: { gap: '8px', padding: '4px 10px 10px' } }}
          actions={
            nodeId && onSetGlobalStyleDecl ? (
              <RowIconAction
                root={{
                  title: 'Add style global target (pierces encapsulation)',
                  'aria-label': 'Add style global target',
                  'data-testid': 'pc-global-add-btn',
                  onClick: (e) => {
                    e.stopPropagation();
                    dispatch({ type: 'toggleAdd', nodeId, kind: 'global' });
                  },
                }}
              >
                <IconPlus />
              </RowIconAction>
            ) : null
          }
        >
          {globalTargetSuggestions.length > 0 ? (
            <datalist id={globalTargetListId}>
              {globalTargetSuggestions.map((t) => (
                <option key={t} value={t} />
              ))}
            </datalist>
          ) : null}
          {globalStyles.map((group) => (
            <div
              key={group.target}
              data-testid={`pc-global-group-${group.target}`}
              style={{ display: 'flex', flexDirection: 'column', gap: 4 }}
            >
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 6,
                  padding: '2px 6px',
                  borderRadius: 5,
                  background: 'rgba(245, 158, 11, 0.14)',
                  border: '1px solid rgba(245, 158, 11, 0.32)',
                  color: 'var(--dw-warn-ink, #fbbf24)',
                  fontSize: 10.5,
                  fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                }}
                title="Explicit style global escape (audited by style-global-escape)"
              >
                <span>⚠ global &quot;{group.target}&quot;</span>
                <BadgePill>{group.styles.length}</BadgePill>
              </div>
              {group.styles.map((st) => (
                <div
                  key={`${group.target}:${st.property}`}
                  style={{ display: 'flex', alignItems: 'center', gap: 6 }}
                >
                  <DeclProvenancePill
                    origin={st.originKind}
                    root={{ title: st.originSummary }}
                  >
                    <span style={PROP_NAME_TEXT_STYLE}>{st.property}</span>
                  </DeclProvenancePill>
                  {nodeId && onSetGlobalStyleDecl ? (
                    <InlineValueInput
                      value={st.displayValue}
                      listId={tokenSuggestions.length > 0 ? tokenListId : undefined}
                      testId={`pc-global-val-${group.target}-${st.property}`}
                      onCommit={(val) => onSetGlobalStyleDecl(nodeId, group.target, st.property, val)}
                    />
                  ) : (
                    <span
                      style={{
                        flex: 1,
                        textAlign: 'right',
                        fontSize: 11,
                        fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                        opacity: 0.85,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {st.displayValue}
                    </span>
                  )}
                  {nodeId && st.removable && onRemoveGlobalStyleDecl ? (
                    <RowIconAction
                      tone="danger"
                      root={{
                        title: `Remove global "${group.target}" ${st.property}`,
                        'data-testid': `pc-global-del-${group.target}-${st.property}`,
                        onClick: () => onRemoveGlobalStyleDecl(nodeId, group.target, st.property),
                      }}
                    >
                      ×
                    </RowIconAction>
                  ) : null}
                </div>
              ))}
            </div>
          ))}

          {addingGlobal && nodeId && onSetGlobalStyleDecl ? (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                commitNewGlobal();
              }}
              style={{ display: 'flex', flexDirection: 'column', gap: 5, marginTop: 2 }}
            >
              <input
                type="text"
                autoFocus
                list={globalTargetSuggestions.length > 0 ? globalTargetListId : undefined}
                placeholder='target (e.g. "h1, h2" or "Button")'
                value={ui.newGlobalTarget}
                data-testid="pc-global-new-target"
                style={INPUT_STYLE}
                onChange={(e) => dispatch({ type: 'setNewGlobalTarget', value: e.target.value })}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') dispatch({ type: 'closeAdd' });
                }}
              />
              <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                <input
                  type="text"
                  placeholder="property"
                  value={ui.newGlobalProp}
                  data-testid="pc-global-new-prop"
                  style={{ ...INPUT_STYLE, maxWidth: 92 }}
                  onChange={(e) => dispatch({ type: 'setNewGlobalProp', value: e.target.value })}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') dispatch({ type: 'closeAdd' });
                  }}
                />
                <input
                  type="text"
                  list={tokenSuggestions.length > 0 ? tokenListId : undefined}
                  placeholder="value"
                  value={ui.newGlobalVal}
                  data-testid="pc-global-new-val"
                  style={INPUT_STYLE}
                  onChange={(e) => dispatch({ type: 'setNewGlobalVal', value: e.target.value })}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') dispatch({ type: 'closeAdd' });
                  }}
                />
                <button
                  type="submit"
                  data-testid="pc-global-new-submit"
                  style={{
                    height: 24,
                    padding: '0 7px',
                    borderRadius: 6,
                    border: '1px solid rgba(245, 158, 11, 0.35)',
                    background: 'rgba(245, 158, 11, 0.12)',
                    color: 'var(--dw-warn-ink, #fbbf24)',
                    fontSize: 10.5,
                    cursor: 'pointer',
                  }}
                >
                  Add
                </button>
              </div>
            </form>
          ) : null}
        </SidebarSectionPanel>
      ) : null}

      {/* Node Attributes / Args */}
      {showProperties && nodeId && (attributes.length > 0 || onSetAttr) ? (
        <SidebarSectionPanel
          collapsed={Boolean(collapsedSections.attrs)}
          toggleBtn={{ onClick: () => toggleSection('attrs') }}
          chevron={<IconChevron open={!collapsedSections.attrs} />}
          title="Attributes"
          count={attributes.length > 0 ? <BadgePill>{attributes.length}</BadgePill> : null}
          body={{ style: { gap: '6px', padding: '4px 10px 10px' } }}
          actions={
            onSetAttr ? (
              <RowIconAction
                root={{
                  title: 'Add attribute',
                  'aria-label': 'Add attribute',
                  'data-testid': 'pc-attr-add-btn',
                  onClick: (e) => {
                    e.stopPropagation();
                    dispatch({ type: 'toggleAdd', nodeId, kind: 'attr' });
                  },
                }}
              >
                <IconPlus />
              </RowIconAction>
            ) : null
          }
        >
          {attributes.map((attr) => {
            const diag = attr.diagnostic ?? null;
            return (
              <div
                key={attr.name}
                data-testid={diag ? `pc-attr-diag-${attr.name}` : undefined}
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 4,
                  ...(diag
                    ? {
                        padding: 5,
                        borderRadius: 6,
                        background:
                          diag.severity === 'error'
                            ? 'rgba(244, 63, 94, 0.1)'
                            : 'rgba(245, 158, 11, 0.09)',
                        border:
                          diag.severity === 'error'
                            ? '1px solid rgba(244, 63, 94, 0.42)'
                            : '1px solid rgba(245, 158, 11, 0.38)',
                      }
                    : null),
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                  <span
                    style={{
                      width: PROP_NAME_COL_WIDTH,
                      minWidth: PROP_NAME_COL_WIDTH,
                      maxWidth: PROP_NAME_COL_WIDTH,
                      boxSizing: 'border-box',
                      padding: '0 6px',
                      fontSize: 10.5,
                      fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                      opacity: 0.72,
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                      flexShrink: 0,
                    }}
                    title={attr.originSummary}
                  >
                    {attr.name}
                  </span>
                  {onSetAttr ? (
                    <InlineValueInput
                      value={attr.displayValue}
                      testId={`pc-attr-val-${attr.name}`}
                      onCommit={(val) => onSetAttr(nodeId, attr.name, val)}
                    />
                  ) : (
                    <span style={{ fontSize: 11 }}>{attr.displayValue}</span>
                  )}
                  {onRemoveAttr ? (
                    <RowIconAction
                      tone="danger"
                      root={{
                        title: `Remove ${attr.name}`,
                        onClick: () => onRemoveAttr(nodeId, attr.name),
                      }}
                    >
                      ×
                    </RowIconAction>
                  ) : null}
                </div>
                {diag ? (
                  <InspectorInlineDiagnostic
                    tone={diag.severity}
                    root={{ 'data-testid': `pc-attr-inline-diag-${attr.name}` }}
                    hint={diag.hint ?? undefined}
                  >
                    {diag.message}
                  </InspectorInlineDiagnostic>
                ) : null}
              </div>
            );
          })}

          {addingAttr && onSetAttr ? (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                commitNewAttr();
              }}
              style={{ display: 'flex', alignItems: 'center', gap: 5, marginTop: 2 }}
            >
              <input
                type="text"
                autoFocus
                placeholder="name"
                value={ui.newAttrName}
                style={{ ...INPUT_STYLE, maxWidth: 84 }}
                onChange={(e) => dispatch({ type: 'setNewAttrName', value: e.target.value })}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') dispatch({ type: 'closeAdd' });
                }}
              />
              <input
                type="text"
                placeholder="value"
                value={ui.newAttrVal}
                style={INPUT_STYLE}
                onChange={(e) => dispatch({ type: 'setNewAttrVal', value: e.target.value })}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') dispatch({ type: 'closeAdd' });
                }}
              />
              <button
                type="submit"
                style={{
                  height: 24,
                  padding: '0 7px',
                  borderRadius: 6,
                  border: '1px solid var(--dw-border, rgba(255,255,255,0.14))',
                  background: 'transparent',
                  color: 'inherit',
                  fontSize: 10.5,
                  cursor: 'pointer',
                }}
              >
                Add
              </button>
            </form>
          ) : null}
        </SidebarSectionPanel>
      ) : null}

      {/* Used by (cross-file importers & component callers) */}
      {showProperties && usedBy.length > 0 ? (
        <SidebarSectionPanel
          collapsed={Boolean(collapsedSections.usedBy)}
          toggleBtn={{ onClick: () => toggleSection('usedBy') }}
          chevron={<IconChevron open={!collapsedSections.usedBy} />}
          title="Used by"
          count={<BadgePill>{usedBy.length}</BadgePill>}
        >
          {usedBy.map((u, i) => {
            const base = u.file.split('/').pop() ?? u.file;
            const rightLabel = u.component ? u.component : u.file;
            return (
              <UsedByRow
                key={`${u.file}:${u.component ?? ''}:${i}`}
                left={base}
                right={rightLabel}
                root={{
                  'data-testid': `pc-used-by-${base}`,
                  title: `Open ${u.file}${u.component ? ` (${u.component})` : ''}`,
                  onClick: () => onJumpToUsage?.(u.file, u.component, u.nodeId),
                }}
              />
            );
          })}
        </SidebarSectionPanel>
      ) : null}
    </div>
  );
}

export const PcPropertiesPanel = memo(PcPropertiesPanelInner);
