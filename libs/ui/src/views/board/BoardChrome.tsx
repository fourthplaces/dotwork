import { IconMinus, IconPlus } from '../../primitives/Icons.tsx';
import {
  StageToolbarPill,
  StageToolBtn,
  StageToolSep,
} from '../../studio-ui.dotproj/pc/stage-chrome.pc.tsx';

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
      <StageToolbarPill root={{ role: 'toolbar', 'aria-label': 'Board tools', 'data-testid': 'board-toolbar' }}>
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
        <StageToolSep root={{ 'aria-hidden': true }} />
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
            <StageToolSep root={{ 'aria-hidden': true }} />
          </>
        ) : null}
        <StageToolBtn
          active={props.drawerOpen}
          className="dw-lt-text-btn"
          root={{
            title: 'Activity and log (⇧⌘Y)',
            'aria-pressed': props.drawerOpen,
            'data-testid': 'drawer-toggle',
            onClick: props.onToggleDrawer,
          }}
        >
          Activity
        </StageToolBtn>
        <StageToolSep root={{ 'aria-hidden': true }} />
        <StageToolBtn
          className="dw-lt-text-btn"
          root={{
            title: 'Reload from disk',
            'data-testid': 'board-reload',
            onClick: props.onReload,
          }}
        >
          Reload
        </StageToolBtn>
        {props.live ? (
          <StageToolBtn
            active={props.dirty}
            disabled={props.saving}
            className="dw-lt-text-btn"
            root={{
              title: 'Save the board (⌘S)',
              'data-testid': 'board-save',
              disabled: props.saving,
              onClick: props.onSave,
            }}
          >
            {props.saving ? 'Saving…' : props.dirty ? 'Save' : 'Saved'}
          </StageToolBtn>
        ) : null}
      </StageToolbarPill>
    </div>
  );
}
