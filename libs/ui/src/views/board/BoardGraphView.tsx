import { useCallback, useLayoutEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import type { InspectorSection } from '@dotwork/stage-protocol';
import { BoardNodeCard } from '../../studio-ui.dotproj/pc/inspector-board.pc.tsx';
import { InspectorView, type InspectorViewProps } from '../panels/InspectorView.tsx';

/** One node of a look's graph, with its dials as an editable inspector section. */
export type GraphNodeCard = {
  id: string;
  title: string;
  note: string | null;
  section: InspectorSection | null;
  /** The node that shows the canvas itself (the graph's sink). */
  isOutput: boolean;
};

export type GraphWireItem = { from: string; to: string; label: string | null };

export type BoardGraphViewProps = {
  canvasTitle: string;
  source: 'graph.json' | 'fallback';
  columns: GraphNodeCard[][];
  wires: GraphWireItem[];
  leftPanelOpen: boolean;
  rightPanelOpen: boolean;
  /** The canvas drawn live inside the output node, or null for a placeholder. */
  previewCanvasId: string | null;
  previewAspect: number;
  empty?: ReactNode;
  chrome?: ReactNode;
  drawer?: ReactNode;
  onStageElement?: (el: HTMLDivElement | null) => void;
  onCanvasElement: (canvasId: string, el: HTMLCanvasElement | null) => void;
  onChange: InspectorViewProps['onChange'];
  onToggleLock?: InspectorViewProps['onToggleLock'];
};

type WirePath = { key: string; d: string; label: string | null; lx: number; ly: number };

export function BoardGraphView(props: BoardGraphViewProps) {
  const bodyRef = useRef<HTMLDivElement | null>(null);
  const nodeEls = useRef(new Map<string, HTMLElement>());
  const [paths, setPaths] = useState<WirePath[]>([]);
  const [size, setSize] = useState({ width: 0, height: 0 });
  const onStageElementRef = useRef(props.onStageElement);
  onStageElementRef.current = props.onStageElement;
  const onCanvasRef = useRef(props.onCanvasElement);
  onCanvasRef.current = props.onCanvasElement;
  const previewId = props.previewCanvasId;

  const shellRef = useCallback((el: HTMLDivElement | null) => onStageElementRef.current?.(el), []);
  const previewRef = useCallback(
    (el: HTMLCanvasElement | null) => {
      if (previewId) onCanvasRef.current(previewId, el);
    },
    [previewId],
  );

  const measure = useCallback(() => {
    const body = bodyRef.current;
    if (!body) return;
    const box = body.getBoundingClientRect();
    const at = (id: string) => {
      const el = nodeEls.current.get(id);
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return {
        left: r.left - box.left + body.scrollLeft,
        right: r.right - box.left + body.scrollLeft,
        top: r.top - box.top + body.scrollTop,
      };
    };
    const next: WirePath[] = [];
    for (const w of props.wires) {
      const a = at(w.from);
      const b = at(w.to);
      if (!a || !b) continue;
      const x1 = a.right;
      const y1 = a.top + 22;
      const x2 = b.left;
      const y2 = b.top + 22;
      const bend = Math.max(36, Math.abs(x2 - x1) / 2);
      next.push({
        key: `${w.from}->${w.to}`,
        d: `M ${x1} ${y1} C ${x1 + bend} ${y1}, ${x2 - bend} ${y2}, ${x2} ${y2}`,
        label: w.label,
        lx: (x1 + x2) / 2,
        ly: (y1 + y2) / 2 - 6,
      });
    }
    setPaths(next);
    setSize({ width: body.scrollWidth, height: body.scrollHeight });
  }, [props.wires]);

  useLayoutEffect(() => {
    measure();
    const body = bodyRef.current;
    if (!body || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => measure());
    ro.observe(body);
    for (const el of nodeEls.current.values()) ro.observe(el);
    return () => ro.disconnect();
  }, [measure, props.columns]);

  const nodeRef = (id: string) => (el: HTMLElement | null) => {
    if (el) nodeEls.current.set(id, el);
    else nodeEls.current.delete(id);
  };

  return (
    <div
      ref={shellRef}
      className="dw-stage-shell dw-graph-shell"
      data-testid="graph-view"
      data-left-open={props.leftPanelOpen ? 'true' : 'false'}
      data-right-open={props.rightPanelOpen ? 'true' : 'false'}
    >
      <div className="dw-graph-head">
        <span className="dw-graph-title">{props.canvasTitle}</span>
        <span className="dw-graph-source">{props.source === 'graph.json' ? 'graph.json' : 'Dial groups'}</span>
      </div>
      <div className="dw-graph-body" ref={bodyRef} data-wheel-scroll="">
        {props.columns.length === 0 ? (
          <div className="dw-lt-stage-note">{props.empty ?? 'This canvas has no dials.'}</div>
        ) : (
          <>
            <svg
              className="dw-graph-wires"
              width={size.width}
              height={size.height}
              aria-hidden="true"
            >
              {paths.map((p) => (
                <g key={p.key}>
                  <path d={p.d} />
                  {p.label ? (
                    <text x={p.lx} y={p.ly} textAnchor="middle">
                      {p.label}
                    </text>
                  ) : null}
                </g>
              ))}
            </svg>
            <div className="dw-graph-columns">
              {props.columns.map((col, i) => (
                <div className="dw-graph-col" key={i}>
                  {col.map((node) => (
                    <BoardNodeCard
                      key={node.id}
                      ref={nodeRef(node.id)}
                      active={node.isOutput}
                      root={{
                        as: 'section',
                        className: `dw-graph-node${node.isOutput ? ' dw-graph-node--output' : ''}`,
                        'data-testid': `graph-node-${node.id}`,
                      }}
                      head={{ as: 'header', className: 'dw-graph-node-head' }}
                      title={<span className="dw-graph-node-title">{node.title}</span>}
                      subtitle={node.note ? <p className="dw-graph-node-note">{node.note}</p> : null}
                      footer={
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 8, width: '100%' }}>
                          {node.isOutput ? (
                            <div
                              className="dw-graph-preview"
                              style={{ aspectRatio: `${Math.max(0.2, Math.min(5, props.previewAspect))}` }}
                            >
                              {previewId ? (
                                <canvas ref={previewRef} data-testid="graph-preview" />
                              ) : (
                                <span className="dw-lt-placeholder-sub">No web renderer for this look yet.</span>
                              )}
                            </div>
                          ) : null}
                          {node.section && node.section.controls.length > 0 ? (
                            <InspectorView
                              sections={[node.section]}
                              onChange={props.onChange}
                              onToggleLock={props.onToggleLock}
                            />
                          ) : null}
                        </div>
                      }
                    />
                  ))}
                </div>
              ))}
            </div>
          </>
        )}
      </div>
      {props.drawer}
      {props.chrome}
    </div>
  );
}
