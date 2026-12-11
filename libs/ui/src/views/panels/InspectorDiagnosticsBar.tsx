import { useReducer } from 'react';
import {
  InspectorDiagItemRow,
  InspectorDiagnosticsBanner,
  InspectorDiagStepBtn,
} from '../../studio-ui.dotproj/pc/inspector-controls.pc.tsx';

export type InspectorDiagnosticEntry = {
  id: string;
  severity: 'error' | 'warning' | 'info';
  /** Display-normalized file path (e.g. `page.pc`). */
  file: string;
  /** Raw workspace path preserved for page navigation (e.g. `pc/page.pc`). */
  rawFile?: string;
  line: number;
  col?: number;
  code: string;
  message: string;
  hint?: string | null;
  /** True when this diagnostic directly affects the currently selected node. */
  isNodeScoped?: boolean;
  /** Optional target property / control hint for highlighting. */
  property?: string | null;
};

export type InspectorDiagnosticsBarProps = {
  diagnostics: InspectorDiagnosticEntry[];
  onJumpToDiagnostic?: (item: InspectorDiagnosticEntry) => void;
};

type DiagBarState = {
  expanded: boolean;
  cursorId: string | null;
  lastIndex: number;
};

type DiagBarAction =
  | { type: 'toggleExpanded' }
  | { type: 'setCursorId'; id: string; index: number; expand?: boolean };

function diagBarReducer(state: DiagBarState, action: DiagBarAction): DiagBarState {
  switch (action.type) {
    case 'toggleExpanded':
      return { ...state, expanded: !state.expanded };
    case 'setCursorId':
      return {
        expanded: action.expand ? true : state.expanded,
        cursorId: action.id,
        lastIndex: Math.max(0, action.index),
      };
  }
}

/**
 * Webflow-style top-of-inspector Diagnostics Banner:
 * surfaces live Paperclip errors/warnings affecting the active file or selected node with
 * prev/next step-through controls and click-to-jump navigation, clearing automatically as issues
 * are resolved.
 */
export function InspectorDiagnosticsBar(props: InspectorDiagnosticsBarProps) {
  const { diagnostics, onJumpToDiagnostic } = props;
  const [state, dispatch] = useReducer(diagBarReducer, {
    expanded: false,
    cursorId: null,
    lastIndex: 0,
  });

  if (diagnostics.length === 0) return null;

  const errCount = diagnostics.filter((d) => d.severity === 'error').length;
  const warnCount = diagnostics.filter((d) => d.severity === 'warning').length;
  const tone: 'error' | 'warning' = errCount > 0 ? 'error' : 'warning';
  const foundIdx = state.cursorId
    ? diagnostics.findIndex((d) => d.id === state.cursorId)
    : -1;
  const safeCursor =
    foundIdx >= 0 ? foundIdx : Math.min(state.lastIndex, diagnostics.length - 1);
  const activeItem = diagnostics[safeCursor]!;

  const summaryParts: string[] = [];
  if (errCount > 0) summaryParts.push(`${errCount} ${errCount === 1 ? 'error' : 'errors'}`);
  if (warnCount > 0) summaryParts.push(`${warnCount} ${warnCount === 1 ? 'warning' : 'warnings'}`);
  const summaryLabel = summaryParts.join(' · ') || `${diagnostics.length} issues`;

  const handleStep = (delta: number) => {
    // Pin by stable diagnostic ID + fallback lastIndex so fixing an item stays on its neighbor.
    const nextIdx = (safeCursor + delta + diagnostics.length) % diagnostics.length;
    const nextItem = diagnostics[nextIdx];
    if (!nextItem) return;
    dispatch({ type: 'setCursorId', id: nextItem.id, index: nextIdx, expand: true });
    onJumpToDiagnostic?.(nextItem);
  };

  return (
    <InspectorDiagnosticsBanner
      tone={tone}
      root={{ 'data-testid': 'inspector-diagnostics-banner' }}
      summary={
        <button
          type="button"
          data-testid="inspector-diagnostics-toggle"
          aria-expanded={state.expanded}
          onClick={() => dispatch({ type: 'toggleExpanded' })}
          style={{
            background: 'none',
            border: 0,
            padding: 0,
            color: 'inherit',
            font: 'inherit',
            cursor: 'pointer',
            display: 'inline-flex',
            alignItems: 'center',
            gap: 6,
            minWidth: 0,
            textAlign: 'left',
          }}
        >
          <span>{summaryLabel}</span>
          <span style={{ opacity: 0.7, fontSize: 'var(--dw-textMicro, 11px)' }}>
            {state.expanded ? '▾' : '▸'}
          </span>
        </button>
      }
      controls={
        <>
          <span
            data-testid="inspector-diagnostics-counter"
            style={{ fontSize: 'var(--dw-textMicro, 11px)', opacity: 0.72, fontVariantNumeric: 'tabular-nums', marginRight: 2 }}
          >
            {safeCursor + 1}/{diagnostics.length}
          </span>
          <InspectorDiagStepBtn
            root={{
              title: 'Previous diagnostic',
              'aria-label': 'Previous diagnostic',
              'data-testid': 'inspector-diagnostics-prev',
              onClick: () => handleStep(-1),
            }}
          >
            ‹
          </InspectorDiagStepBtn>
          <InspectorDiagStepBtn
            root={{
              title: 'Next diagnostic',
              'aria-label': 'Next diagnostic',
              'data-testid': 'inspector-diagnostics-next',
              onClick: () => handleStep(1),
            }}
          >
            ›
          </InspectorDiagStepBtn>
        </>
      }
    >
      {state.expanded ? (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 4, maxHeight: 220, overflowY: 'auto' }}>
          {diagnostics.map((item, idx) => (
            <InspectorDiagItemRow
              key={item.id}
              tone={item.severity === 'error' ? 'error' : 'warning'}
              active={idx === safeCursor}
              root={{
                'data-testid': `inspector-diag-item-${idx}`,
                onClick: () => {
                  dispatch({ type: 'setCursorId', id: item.id, index: idx });
                  onJumpToDiagnostic?.(item);
                },
              }}
              meta={
                <>
                  <span>
                    {item.file}:{item.line} · {item.code}
                  </span>
                  {item.isNodeScoped ? <span style={{ opacity: 0.85 }}>Selected</span> : null}
                </>
              }
              hint={item.hint ?? undefined}
            >
              {item.message}
            </InspectorDiagItemRow>
          ))}
        </div>
      ) : (
        <InspectorDiagItemRow
          tone={activeItem.severity === 'error' ? 'error' : 'warning'}
          active
          root={{
            'data-testid': 'inspector-diag-active-preview',
            onClick: () => {
              dispatch({ type: 'toggleExpanded' });
              onJumpToDiagnostic?.(activeItem);
            },
          }}
          meta={
            <>
              <span>
                {activeItem.file}:{activeItem.line} · {activeItem.code}
              </span>
              {activeItem.isNodeScoped ? <span style={{ opacity: 0.85 }}>Selected</span> : null}
            </>
          }
          hint={activeItem.hint ?? undefined}
        >
          {activeItem.message}
        </InspectorDiagItemRow>
      )}
    </InspectorDiagnosticsBanner>
  );
}
