import { IconMinus, IconPlus } from '../../primitives/Icons.tsx';

export type BoardChromeProps = {
  view: 'board' | 'graph';
  zoomPct: number;
  drawerOpen: boolean;
  live: boolean;
  dirty: boolean;
  saving: boolean;
  canGraph: boolean;
  /** "Claude changed dials" style note for the latest outside change. */
  externalNote: string | null;
  onViewChange: (view: 'board' | 'graph') => void;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onFit: () => void;
  onToggleDrawer: () => void;
  onSave: () => void;
  onReload: () => void;
};

export function BoardChrome(props: BoardChromeProps) {
  return (
    <div className="dw-stage-bottom" data-board-chrome="">
      {props.externalNote ? (
        <div className="dw-lt-external" data-testid="board-external-note" role="status">
          {props.externalNote}
        </div>
      ) : null}
      <div className="dw-toolbar" role="toolbar" aria-label="Board tools" data-testid="board-toolbar">
        <div className="dw-seg dw-lt-seg" role="tablist" aria-label="View">
          <button
            type="button"
            role="tab"
            aria-selected={props.view === 'board'}
            className={`dw-seg-btn${props.view === 'board' ? ' dw-seg-btn--active' : ''}`}
            data-testid="view-board"
            onClick={() => props.onViewChange('board')}
          >
            Board
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={props.view === 'graph'}
            className={`dw-seg-btn${props.view === 'graph' ? ' dw-seg-btn--active' : ''}`}
            data-testid="view-graph"
            title="Node graph (⌥⌘G)"
            disabled={!props.canGraph}
            onClick={() => props.onViewChange('graph')}
          >
            Graph
          </button>
        </div>
        <span className="dw-tool-sep" aria-hidden="true" />
        {props.view === 'board' ? (
          <>
            <div className="dw-zoom-group">
              <button type="button" className="dw-zoom-step" title="Zoom out (⌘-)" onClick={props.onZoomOut}>
                <IconMinus />
              </button>
              <button
                type="button"
                className="dw-zoom-pct"
                title="Fit page (⌘0)"
                data-testid="board-fit"
                onClick={props.onFit}
              >
                {Math.round(props.zoomPct)}%
              </button>
              <button type="button" className="dw-zoom-step" title="Zoom in (⌘=)" onClick={props.onZoomIn}>
                <IconPlus />
              </button>
            </div>
            <span className="dw-tool-sep" aria-hidden="true" />
          </>
        ) : null}
        <button
          type="button"
          className={`dw-tool-btn dw-lt-text-btn${props.drawerOpen ? ' dw-tool-btn--active' : ''}`}
          title="Activity and log (⇧⌘Y)"
          aria-pressed={props.drawerOpen}
          data-testid="drawer-toggle"
          onClick={props.onToggleDrawer}
        >
          Activity
        </button>
        <span className="dw-tool-sep" aria-hidden="true" />
        <button
          type="button"
          className="dw-tool-btn dw-lt-text-btn"
          title="Reload from disk"
          data-testid="board-reload"
          onClick={props.onReload}
        >
          Reload
        </button>
        {props.live ? (
          <button
            type="button"
            className={`dw-tool-btn dw-lt-text-btn${props.dirty ? ' dw-tool-btn--active' : ''}`}
            title="Save the board (⌘S)"
            data-testid="board-save"
            disabled={props.saving}
            onClick={props.onSave}
          >
            {props.saving ? 'Saving…' : props.dirty ? 'Save' : 'Saved'}
          </button>
        ) : null}
      </div>
    </div>
  );
}
