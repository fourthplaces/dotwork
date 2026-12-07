import { ActivityRow } from '../../studio-ui.dotproj/pc/inspector-board.pc.tsx';
import { BadgePill, Panel } from '../../studio-ui.dotproj/pc/primitives.pc.tsx';

export type ActivityRowItem = {
  id: string;
  time: string | null;
  who: 'designer' | 'claude' | null;
  canvasTitle: string | null;
  kind: string;
  summary: string;
  canRevert: boolean;
  reverted: boolean;
};

export type LogRowItem = {
  key: string;
  time: string | null;
  level: string;
  text: string;
  canvasTitle: string | null;
};

export type ActivityDrawerProps = {
  open: boolean;
  tab: 'activity' | 'log';
  activity: ActivityRowItem[];
  logs: LogRowItem[];
  logScope: string | null;
  live: boolean;
  onTab: (tab: 'activity' | 'log') => void;
  onClose: () => void;
  onRevert: (entryId: string) => void;
};

/** `1733300000` (seconds), `1733300000000` (ms) or an ISO time, as a clock time. */
export function formatClock(time: string | null): string {
  if (!time) return '';
  const n = Number(time);
  const ms = Number.isFinite(n) ? (n > 1e12 ? n : n * 1000) : Date.parse(time);
  if (!Number.isFinite(ms)) return time;
  return new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
}

const WHO = { designer: 'You', claude: 'Claude' } as const;

export function ActivityDrawer(props: ActivityDrawerProps) {
  if (!props.open) return null;
  const newestFirst = [...props.activity].reverse();
  return (
    <Panel
      placement="drawer"
      className="dw-lt-drawer"
      root={{
        as: 'section',
        'data-board-chrome': '',
        'data-testid': 'activity-drawer',
        'aria-label': 'Activity and log',
      }}
    >
      <header className="dw-lt-drawer-head">
        <div className="dw-seg" role="tablist" aria-label="Drawer">
          <button
            type="button"
            role="tab"
            aria-selected={props.tab === 'activity'}
            className={`dw-seg-btn${props.tab === 'activity' ? ' dw-seg-btn--active' : ''}`}
            title="Activity (⌥⌘A)"
            data-testid="drawer-tab-activity"
            onClick={() => props.onTab('activity')}
          >
            Activity
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={props.tab === 'log'}
            className={`dw-seg-btn${props.tab === 'log' ? ' dw-seg-btn--active' : ''}`}
            title="Log (⌥⌘L)"
            data-testid="drawer-tab-log"
            onClick={() => props.onTab('log')}
          >
            Log
          </button>
        </div>
        {props.tab === 'log' && props.logScope ? <span className="dw-lt-drawer-scope">{props.logScope}</span> : null}
        <button type="button" className="dw-panel-collapse" title="Close (⇧⌘Y)" onClick={props.onClose}>
          ×
        </button>
      </header>
      <div className="dw-lt-drawer-body" data-wheel-scroll="">
        {props.tab === 'activity' ? (
          newestFirst.length === 0 ? (
            <div className="dw-lt-empty">
              {props.live ? 'Nothing has changed on this board yet.' : 'Activity is kept for boards.'}
            </div>
          ) : (
            <ol className="dw-lt-rows" data-testid="activity-list">
              {newestFirst.map((e) => (
                <li
                  key={e.id}
                  className={`dw-lt-row${e.reverted ? ' dw-lt-row--reverted' : ''}`}
                  data-testid={`activity-${e.id}`}
                  data-who={e.who ?? 'system'}
                  style={{ listStyle: 'none', padding: 0 }}
                >
                  <ActivityRow
                    agent={e.who === 'claude'}
                    actor={
                      <BadgePill tone={e.who === 'claude' ? 'active' : 'neutral'}>
                        {e.who ? WHO[e.who] : 'File'}
                      </BadgePill>
                    }
                    time={
                      <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                        <span>{formatClock(e.time)}</span>
                        {e.canRevert && props.live ? (
                          <button
                            type="button"
                            className="dw-wb-mini"
                            disabled={e.reverted}
                            data-testid={`revert-${e.id}`}
                            onClick={() => props.onRevert(e.id)}
                          >
                            {e.reverted ? 'Reverted' : 'Revert'}
                          </button>
                        ) : null}
                      </span>
                    }
                  >
                    {e.canvasTitle ? <strong>{e.canvasTitle}</strong> : null}
                    {e.canvasTitle ? ' · ' : null}
                    {e.summary}
                  </ActivityRow>
                </li>
              ))}
            </ol>
          )
        ) : props.logs.length === 0 ? (
          <div className="dw-lt-empty">No log lines.</div>
        ) : (
          <ol className="dw-lt-rows dw-lt-rows--mono" data-testid="log-list">
            {props.logs.map((l) => (
              <li key={l.key} className={`dw-lt-row dw-lt-row--${l.level}`}>
                <span className="dw-lt-time">{formatClock(l.time)}</span>
                <span className={`dw-lt-level dw-lt-level--${l.level}`}>{l.level}</span>
                <span className="dw-lt-row-text">
                  {l.canvasTitle ? <strong>{l.canvasTitle}</strong> : null}
                  {l.canvasTitle ? ' · ' : null}
                  {l.text}
                </span>
              </li>
            ))}
          </ol>
        )}
      </div>
    </Panel>
  );
}
