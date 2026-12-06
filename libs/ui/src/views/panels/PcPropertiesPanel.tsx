import { useEffect, useState } from 'react';
import { IconChevron, IconPlus } from '../../primitives/Icons.tsx';
import { RowIconAction } from '../../studio-ui.dotproj/pc/left-sidebar.pc.tsx';
import { BadgePill, SidebarSectionPanel } from '../../studio-ui.dotproj/pc/primitives.pc.tsx';
import {
  DeclOriginCard,
  DeclProvenancePill,
  UsedByRow,
} from '../../studio-ui.dotproj/pc/right-panel.pc.tsx';

export type PcInspectorStyleItem = {
  property: string;
  displayValue: string;
  originKind: 'local' | 'inherited' | 'overridden' | 'token';
  originSummary: string;
  removable: boolean;
};

export type PcInspectorAttrItem = {
  name: string;
  displayValue: string;
  originSummary: string;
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

export type PcPropertiesPanelProps = {
  nodeId: string | null;
  nodeName: string;
  nodeTag: string | null;
  activeVariantCombo?: string[];
  frameBounds?: PcInspectorFrameBounds | null;
  styles: PcInspectorStyleItem[];
  attributes: PcInspectorAttrItem[];
  usedBy: PcInspectorUsedByItem[];
  tokenSuggestions?: string[];
  onRenameNode?: (nodeId: string, nextName: string) => void;
  onSetFrameBounds?: (nodeId: string, bounds: PcInspectorFrameBounds) => void;
  onSetStyleDecl?: (nodeId: string, property: string, rawValue: string) => void;
  onRemoveStyleDecl?: (nodeId: string, property: string) => void;
  onSetAttr?: (nodeId: string, attrName: string, rawValue: string) => void;
  onRemoveAttr?: (nodeId: string, attrName: string) => void;
  onJumpToUsage?: (file: string, component?: string | null, nodeId?: string | null) => void;
};

const INPUT_STYLE: React.CSSProperties = {
  flex: 1,
  minWidth: 0,
  height: 24,
  padding: '0 7px',
  borderRadius: 6,
  border: '1px solid var(--dw-border, rgba(255,255,255,0.1))',
  background: 'rgba(0, 0, 0, 0.22)',
  color: 'inherit',
  fontFamily: 'ui-monospace, SFMono-Regular, monospace',
  fontSize: 11,
  outline: 'none',
};

function InlineValueInput(props: {
  value: string;
  placeholder?: string;
  listId?: string;
  testId?: string;
  onCommit: (next: string) => void;
}) {
  const [draft, setDraft] = useState(props.value);
  useEffect(() => {
    setDraft(props.value);
  }, [props.value]);

  const commit = () => {
    const trimmed = draft.trim();
    if (trimmed && trimmed !== props.value) {
      props.onCommit(trimmed);
    } else {
      setDraft(props.value);
    }
  };

  return (
    <input
      type="text"
      list={props.listId}
      value={draft}
      placeholder={props.placeholder}
      data-testid={props.testId}
      style={INPUT_STYLE}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === 'Enter') {
          e.currentTarget.blur();
        } else if (e.key === 'Escape') {
          setDraft(props.value);
          e.currentTarget.blur();
        }
      }}
    />
  );
}

export function PcPropertiesPanel(props: PcPropertiesPanelProps) {
  const {
    nodeId,
    nodeName,
    nodeTag,
    activeVariantCombo = [],
    frameBounds,
    styles,
    attributes,
    usedBy,
    tokenSuggestions = [],
    onRenameNode,
    onSetFrameBounds,
    onSetStyleDecl,
    onRemoveStyleDecl,
    onSetAttr,
    onRemoveAttr,
    onJumpToUsage,
  } = props;

  const [expandedDecl, setExpandedDecl] = useState<string | null>(null);
  const [collapsedSections, setCollapsedSections] = useState<Record<string, boolean>>({});
  const toggleSection = (key: string) =>
    setCollapsedSections((prev) => ({ ...prev, [key]: !prev[key] }));
  const [addingStyle, setAddingStyle] = useState(false);
  const [newPropName, setNewPropName] = useState('');
  const [newPropVal, setNewPropVal] = useState('');
  const [addingAttr, setAddingAttr] = useState(false);
  const [newAttrName, setNewAttrName] = useState('');
  const [newAttrVal, setNewAttrVal] = useState('');

  useEffect(() => {
    setExpandedDecl(null);
    setAddingStyle(false);
    setAddingAttr(false);
  }, [nodeId]);

  if (!nodeId && usedBy.length === 0) return null;

  const tokenListId = 'dw-pc-token-suggestions';

  const commitNewStyle = () => {
    if (!nodeId || !onSetStyleDecl) return;
    const p = newPropName.trim();
    const v = newPropVal.trim();
    if (p && v) {
      onSetStyleDecl(nodeId, p, v);
      setNewPropName('');
      setNewPropVal('');
      setAddingStyle(false);
    }
  };

  const commitNewAttr = () => {
    if (!nodeId || !onSetAttr) return;
    const k = newAttrName.trim();
    const v = newAttrVal.trim();
    if (k && v) {
      onSetAttr(nodeId, k, v);
      setNewAttrName('');
      setNewAttrVal('');
      setAddingAttr(false);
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

      {/* Node Identity & Frame Bounds */}
      {nodeId ? (
        <SidebarSectionPanel
          collapsed={Boolean(collapsedSections.props)}
          toggleBtn={{ onClick: () => toggleSection('props') }}
          chevron={<IconChevron open={!collapsedSections.props} />}
          title="Properties"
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

          {frameBounds && onSetFrameBounds ? (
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
      {nodeId && (styles.length > 0 || onSetStyleDecl) ? (
        <SidebarSectionPanel
          collapsed={Boolean(collapsedSections.style)}
          toggleBtn={{ onClick: () => toggleSection('style') }}
          chevron={<IconChevron open={!collapsedSections.style} />}
          title="Style"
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
                      setCollapsedSections((p) => ({ ...p, style: false }));
                      setAddingStyle((v) => !v);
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
            return (
              <div
                key={item.property}
                style={{ display: 'flex', flexDirection: 'column', gap: 4 }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <DeclProvenancePill
                    origin={item.originKind}
                    root={{
                      title: `${item.property} · ${item.originSummary} (click for provenance)`,
                      'data-testid': `pc-decl-pill-${item.property}`,
                      onClick: () =>
                        setExpandedDecl((prev) => (prev === item.property ? null : item.property)),
                    }}
                  >
                    {item.property}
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
                        flex: 1,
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
                  ) : null}
                </div>

                {isExpanded ? (
                  <DeclOriginCard root={{ 'data-testid': `pc-decl-origin-${item.property}` }}>
                    <span>{item.originSummary}</span>
                    <BadgePill>{item.originKind}</BadgePill>
                  </DeclOriginCard>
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
                value={newPropName}
                data-testid="pc-style-new-prop"
                style={{ ...INPUT_STYLE, maxWidth: 94 }}
                onChange={(e) => setNewPropName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') setAddingStyle(false);
                }}
              />
              <input
                type="text"
                list={tokenSuggestions.length > 0 ? tokenListId : undefined}
                placeholder="value / theme.*"
                value={newPropVal}
                data-testid="pc-style-new-val"
                style={INPUT_STYLE}
                onChange={(e) => setNewPropVal(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') setAddingStyle(false);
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
        </SidebarSectionPanel>
      ) : null}

      {/* Node Attributes / Args */}
      {nodeId && (attributes.length > 0 || onSetAttr) ? (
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
                    setCollapsedSections((p) => ({ ...p, attrs: false }));
                    setAddingAttr((v) => !v);
                  },
                }}
              >
                <IconPlus />
              </RowIconAction>
            ) : null
          }
        >
          {attributes.map((attr) => (
            <div key={attr.name} style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <span
                style={{
                  width: 82,
                  fontSize: 11,
                  fontFamily: 'ui-monospace, monospace',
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
          ))}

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
                value={newAttrName}
                style={{ ...INPUT_STYLE, maxWidth: 84 }}
                onChange={(e) => setNewAttrName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') setAddingAttr(false);
                }}
              />
              <input
                type="text"
                placeholder="value"
                value={newAttrVal}
                style={INPUT_STYLE}
                onChange={(e) => setNewAttrVal(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') setAddingAttr(false);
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
      {usedBy.length > 0 ? (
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
