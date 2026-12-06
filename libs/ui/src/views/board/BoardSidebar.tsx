import { FloatingPanel } from '../../primitives/FloatingPanel.tsx';
import { IconButton } from '../../primitives/IconButton.tsx';
import { IconHome, IconPanelLeft } from '../../primitives/Icons.tsx';
import { LayerRow } from '../../studio-ui.dotproj/pc/left-sidebar.pc.tsx';
import { BadgePill } from '../../studio-ui.dotproj/pc/primitives.pc.tsx';

export type BoardPageItem = { id: string; name: string; count: number; active: boolean };

export type BoardCanvasRowItem = {
  id: string;
  title: string;
  subtitle: string | null;
  thumbnailUrl: string | null;
  status: 'loading' | 'ready' | 'failed';
  error: string | null;
  isNew: boolean;
  selected: boolean;
};

export type BoardSidebarProps = {
  open: boolean;
  title: string;
  kindLabel: string;
  pages: BoardPageItem[];
  canvases: BoardCanvasRowItem[];
  loading?: boolean;
  onSelectPage: (pageId: string) => void;
  onSelectCanvas: (canvasId: string) => void;
  onToggleOpen: () => void;
  onBackHome: () => void;
};

const STATUS_TEXT = { loading: 'Loading', ready: 'Ready', failed: 'Failed' } as const;

export function BoardSidebar(props: BoardSidebarProps) {
  if (!props.open) {
    return (
      <div className="dw-panel-reveal dw-panel-reveal--left">
        <IconButton title="Home" onClick={props.onBackHome}>
          <IconHome />
        </IconButton>
        <IconButton title="Show pages and canvases (⌘[)" onClick={props.onToggleOpen}>
          <IconPanelLeft />
        </IconButton>
      </div>
    );
  }

  return (
    <FloatingPanel side="left" ariaLabel="Pages and canvases">
      <div className="dw-panel-head">
        <button
          type="button"
          className="dw-panel-collapse"
          title="Home"
          aria-label="Home"
          data-testid="home-btn"
          onClick={props.onBackHome}
        >
          <IconHome />
        </button>
        <span className="dw-panel-title" title={props.title}>
          {props.title}
        </span>
        <span className="dw-lt-kind">{props.kindLabel}</span>
        <button
          type="button"
          className="dw-panel-collapse"
          title="Hide pages and canvases (⌘[)"
          data-testid="toggle-left-panel"
          onClick={props.onToggleOpen}
        >
          <IconPanelLeft />
        </button>
      </div>

      <div className="dw-lt-sidebar-scroll" data-wheel-scroll="">
        {props.pages.length > 0 ? (
          <>
            <div className="dw-section-label">Pages</div>
            <div className="dw-entity-list" data-testid="board-pages">
              {props.pages.map((p) => (
                <LayerRow
                  key={p.id}
                  kind="canvas"
                  selected={p.active}
                  root={{
                    as: 'button',
                    className: `dw-entity-row dw-lt-page-row${p.active ? ' dw-entity-row--selected' : ''}`,
                    'aria-pressed': p.active,
                    'data-testid': `board-page-${p.id}`,
                    onClick: () => props.onSelectPage(p.id),
                  }}
                  icon={<span className="dw-lt-page-glyph" aria-hidden="true" />}
                  badge={<BadgePill>{p.count}</BadgePill>}
                >
                  {p.name}
                </LayerRow>
              ))}
            </div>
          </>
        ) : null}

        <div className="dw-section-label">Canvases</div>
        <div className="dw-entity-list" data-testid="board-canvas-list">
          {props.canvases.length === 0 ? (
            <div className="dw-lt-empty">{props.loading ? 'Opening…' : 'No canvases on this page.'}</div>
          ) : (
            props.canvases.map((c) => (
              <button
                key={c.id}
                type="button"
                className={`dw-entity-row dw-lt-canvas-row${c.selected ? ' dw-entity-row--selected' : ''}`}
                aria-pressed={c.selected}
                data-testid={`board-canvas-row-${c.id}`}
                title={c.error ?? c.subtitle ?? c.title}
                onClick={() => props.onSelectCanvas(c.id)}
              >
                <span className="dw-lt-thumb" aria-hidden="true">
                  {c.thumbnailUrl ? <img src={c.thumbnailUrl} alt="" /> : null}
                </span>
                <span className="dw-lt-canvas-text">
                  <span className="dw-entity-name">{c.title}</span>
                  {c.subtitle ? <span className="dw-lt-canvas-sub">{c.subtitle}</span> : null}
                </span>
                {c.isNew ? (
                  <span className="dw-lt-badge dw-lt-badge--new" title="Spawned by Claude">
                    New by Claude
                  </span>
                ) : (
                  <span
                    className={`dw-lt-status dw-lt-status--${c.status}`}
                    title={STATUS_TEXT[c.status]}
                    aria-label={STATUS_TEXT[c.status]}
                  />
                )}
              </button>
            ))
          )}
        </div>
      </div>
    </FloatingPanel>
  );
}
