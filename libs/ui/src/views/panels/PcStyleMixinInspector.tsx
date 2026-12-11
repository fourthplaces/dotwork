import { useReducer } from 'react';
import { RowIconAction } from '../../studio-ui.dotproj/pc/left-sidebar.pc.tsx';
import { BadgePill, SidebarSectionPanel } from '../../studio-ui.dotproj/pc/primitives.pc.tsx';
import {
  PcPropertiesPanel,
  type PcInspectorGlobalStyleGroup,
  type PcInspectorPseudoStyleGroup,
  type PcInspectorStyleItem,
} from './PcPropertiesPanel.tsx';

export type PcStyleMixinInspectorProps = {
  name: string;
  sourceFile: string;
  isPublic: boolean;
  target?: string;
  reuseCount?: number;
  extendsList?: string[];
  activeVariant: string | null;
  nestedVariants: string[][];
  availableStateOptions: string[];
  styles: PcInspectorStyleItem[];
  pseudoStyles: PcInspectorPseudoStyleGroup[];
  globalStyles: PcInspectorGlobalStyleGroup[];
  globalTargetSuggestions: string[];
  tokenSuggestions: string[];
  previewCss: React.CSSProperties;
  isReadOnly?: boolean;
  onSelectVariant: (variant: string | null) => void;
  onClose: () => void;
  onSetDecl?: (property: string, rawValue: string) => void;
  onRemoveDecl?: (property: string) => void;
  onSetPseudoDecl?: (pseudo: string, property: string, rawValue: string) => void;
  onRemovePseudoDecl?: (pseudo: string, property: string) => void;
  onSetGlobalDecl?: (globalTarget: string, property: string, rawValue: string) => void;
  onRemoveGlobalDecl?: (globalTarget: string, property: string) => void;
};

type StatePickerAction =
  | { type: 'toggle' }
  | { type: 'close' };

function statePickerReducer(open: boolean, action: StatePickerAction): boolean {
  switch (action.type) {
    case 'toggle':
      return !open;
    case 'close':
      return false;
  }
}

const PILL_BASE: React.CSSProperties = {
  height: 22,
  padding: '0 8px',
  borderRadius: 6,
  border: '1px solid var(--dw-border, rgba(255,255,255,0.12))',
  background: 'transparent',
  color: 'inherit',
  fontSize: 'var(--dw-textSmall, 12px)',
  fontWeight: 500,
  cursor: 'pointer',
  display: 'inline-flex',
  alignItems: 'center',
  gap: 4,
};

const PILL_ACTIVE: React.CSSProperties = {
  ...PILL_BASE,
  background: 'var(--dw-accent-soft, rgba(59,130,246,0.18))',
  borderColor: 'var(--dw-accent, #3b82f6)',
  color: 'var(--dw-accent-ink, #93c5fd)',
};

export function PcStyleMixinInspector(props: PcStyleMixinInspectorProps) {
  const [pickerOpen, dispatchPicker] = useReducer(statePickerReducer, false);
  const fileBase = props.sourceFile.split('/').pop() ?? props.sourceFile;

  // Deduplicated flat list of 1-level nested variant pills (preserving declaration order + active pill)
  const existingStates: string[] = [];
  const seen = new Set<string>();
  for (const combo of props.nestedVariants) {
    const label = combo.join('+');
    if (label && !seen.has(label)) {
      seen.add(label);
      existingStates.push(label);
    }
  }
  if (props.activeVariant && !seen.has(props.activeVariant)) {
    seen.add(props.activeVariant);
    existingStates.push(props.activeVariant);
  }

  const addableStates = props.availableStateOptions.filter((opt) => !seen.has(opt));
  const reuseCount = props.reuseCount ?? 0;

  return (
    <div data-testid="pc-style-mixin-inspector">
      <SidebarSectionPanel
        collapsed={false}
        title={props.name}
        actions={
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
            <BadgePill>{props.isPublic ? 'public style' : 'style'}</BadgePill>
            <RowIconAction
              root={{
                title: 'Close style inspector',
                'aria-label': 'Close style inspector',
                'data-testid': 'pc-style-mixin-close',
                onClick: props.onClose,
              }}
            >
              ×
            </RowIconAction>
          </span>
        }
      >

        <div
          style={{
            display: 'flex',
            flexWrap: 'wrap',
            alignItems: 'center',
            gap: 6,
            padding: '2px 0 8px',
            fontSize: 'var(--dw-textSmall, 12px)',
            opacity: 0.78,
          }}
        >
          <span>{fileBase}</span>
          {props.target && props.target !== 'any' ? <BadgePill>{props.target}</BadgePill> : null}
          <span
            data-testid="pc-style-mixin-reuse-chip"
            style={{
              padding: '1px 6px',
              borderRadius: 999,
              fontSize: 'var(--dw-textMicro, 11px)',
              fontWeight: 500,
              background:
                reuseCount > 0
                  ? 'rgba(251, 191, 36, 0.14)'
                  : 'var(--dw-surface-subtle, rgba(255,255,255,0.06))',
              color:
                reuseCount > 0
                  ? 'var(--dw-warn-ink, #fbbf24)'
                  : 'inherit',
            }}
          >
            Used by {reuseCount} {reuseCount === 1 ? 'element' : 'elements'}
          </span>
        </div>

        {/* Live Interactive Preview Swatch */}
        <div
          data-testid="pc-style-mixin-preview-stage"
          style={{
            padding: 14,
            borderRadius: 8,
            border: '1px solid var(--dw-border, rgba(255,255,255,0.1))',
            background:
              'repeating-conic-gradient(rgba(128,128,128,0.08) 0% 25%, transparent 0% 50%) 50% / 12px 12px',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            minHeight: 72,
            marginBottom: 10,
          }}
        >
          <div
            data-testid="pc-style-mixin-preview-swatch"
            style={{
              minWidth: 96,
              minHeight: 34,
              padding: '8px 14px',
              borderRadius: 8,
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'center',
              fontSize: 'var(--dw-textCaption, 13px)',
              transition: 'all 140ms ease',
              ...props.previewCss,
            }}
          >
            {props.activeVariant ? `${props.name} · ${props.activeVariant}` : props.name}
          </div>
        </div>

        {/* Flat 1-Level State Bar: [ Default ] [ hover ] [ highContrast ] [ + State ] */}
        <div
          data-testid="pc-style-mixin-state-bar"
          style={{ display: 'flex', flexWrap: 'wrap', gap: 4, alignItems: 'center' }}
        >
          <button
            type="button"
            data-testid="pc-style-mixin-state-default"
            style={props.activeVariant === null ? PILL_ACTIVE : PILL_BASE}
            onClick={() => {
              dispatchPicker({ type: 'close' });
              props.onSelectVariant(null);
            }}
          >
            Default
          </button>

          {existingStates.map((st) => (
            <button
              key={st}
              type="button"
              data-testid={`pc-style-mixin-state-${st}`}
              style={props.activeVariant === st ? PILL_ACTIVE : PILL_BASE}
              onClick={() => {
                dispatchPicker({ type: 'close' });
                props.onSelectVariant(st);
              }}
            >
              {st}
            </button>
          ))}

          {!props.isReadOnly && addableStates.length > 0 ? (
            <div style={{ position: 'relative' }}>
              <button
                type="button"
                data-testid="pc-style-mixin-add-state-btn"
                style={PILL_BASE}
                onClick={() => dispatchPicker({ type: 'toggle' })}
              >
                + State
              </button>
              {pickerOpen ? (
                <div
                  data-testid="pc-style-mixin-state-menu"
                  style={{
                    position: 'absolute',
                    top: 26,
                    left: 0,
                    zIndex: 40,
                    minWidth: 156,
                    maxHeight: 200,
                    overflowY: 'auto',
                    padding: 4,
                    borderRadius: 8,
                    border: '1px solid var(--dw-border, rgba(255,255,255,0.14))',
                    background: 'var(--dw-surface-raised, #181a22)',
                    boxShadow: '0 8px 24px rgba(0,0,0,0.35)',
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 2,
                  }}
                >
                  {addableStates.map((opt) => (
                    <button
                      key={opt}
                      type="button"
                      data-testid={`pc-style-mixin-pick-${opt}`}
                      style={{
                        textAlign: 'left',
                        padding: '4px 8px',
                        borderRadius: 5,
                        border: 'none',
                        background: 'transparent',
                        color: 'inherit',
                        fontSize: 'var(--dw-textSmall, 12px)',
                        cursor: 'pointer',
                      }}
                      onClick={() => {
                        dispatchPicker({ type: 'close' });
                        props.onSelectVariant(opt);
                      }}
                    >
                      {opt}
                    </button>
                  ))}
                </div>
              ) : null}
            </div>
          ) : null}
        </div>

        {props.extendsList && props.extendsList.length > 0 ? (
          <div style={{ marginTop: 8, fontSize: 'var(--dw-textSmall, 12px)', opacity: 0.7 }}>
            extends: <code>{props.extendsList.join(', ')}</code>
          </div>
        ) : null}
      </SidebarSectionPanel>

      {/* Reuse the exact unified PcPropertiesPanel declarations, ::pseudo, and amber Global Targets editors */}
      <PcPropertiesPanel
        mode="design"
        nodeId={`style:${props.name}`}
        nodeName={props.name}
        nodeTag="style"
        activeVariantCombo={props.activeVariant ? [props.activeVariant] : []}
        styles={props.styles}
        pseudoStyles={props.pseudoStyles}
        globalStyles={props.globalStyles}
        globalTargetSuggestions={props.globalTargetSuggestions}
        attributes={[]}
        usedBy={[]}
        tokenSuggestions={props.tokenSuggestions}
        isReadOnly={props.isReadOnly}
        suppressDiagnosticsCard
        styleSectionTitle={props.activeVariant ? `State: ${props.activeVariant}` : 'Declarations'}
        defaultStyleCollapsed={false}
        onSetStyleDecl={
          props.onSetDecl ? (_id, property, rawValue) => props.onSetDecl!(property, rawValue) : undefined
        }
        onRemoveStyleDecl={
          props.onRemoveDecl ? (_id, property) => props.onRemoveDecl!(property) : undefined
        }
        onSetPseudoStyleDecl={
          props.onSetPseudoDecl
            ? (_id, pseudo, property, rawValue) => props.onSetPseudoDecl!(pseudo, property, rawValue)
            : undefined
        }
        onRemovePseudoStyleDecl={
          props.onRemovePseudoDecl
            ? (_id, pseudo, property) => props.onRemovePseudoDecl!(pseudo, property)
            : undefined
        }
        onSetGlobalStyleDecl={
          props.onSetGlobalDecl
            ? (_id, target, property, rawValue) => props.onSetGlobalDecl!(target, property, rawValue)
            : undefined
        }
        onRemoveGlobalStyleDecl={
          props.onRemoveGlobalDecl
            ? (_id, target, property) => props.onRemoveGlobalDecl!(target, property)
            : undefined
        }
      />
    </div>
  );
}
