import type { InspectorSection } from '@dotwork/stage-protocol';
import { FloatingPanel } from '../../primitives/FloatingPanel.tsx';
import { IconButton } from '../../primitives/IconButton.tsx';
import { IconPanelRight } from '../../primitives/Icons.tsx';
import { PillButton } from '../../studio-ui.dotproj/pc/modals.pc.tsx';
import { InspectorView, type InspectorViewProps } from '../panels/InspectorView.tsx';

export type BoardSummaryRow = { label: string; value: string };

export type BoardDialsPanelProps = {
  open: boolean;
  title: string;
  subtitle: string | null;
  status: 'loading' | 'ready' | 'failed' | null;
  error: string | null;
  warnings: string[];
  problems: string[];
  sections: InspectorSection[];
  triggers: Array<{ id: string; label: string }>;
  canRoll: boolean;
  /** False for a look opened on its own: dials try things out here and aren't saved. */
  live: boolean;
  summary: BoardSummaryRow[];
  emptyText: string | null;
  onRoll: () => void;
  onReset: () => void;
  onReload?: () => void;
  onTrigger: (inputId: string) => void;
  onChange: InspectorViewProps['onChange'];
  onToggleLock?: InspectorViewProps['onToggleLock'];
  onToggleOpen: () => void;
};

export function BoardDialsPanel(props: BoardDialsPanelProps) {
  if (!props.open) {
    return (
      <div className="dw-panel-reveal dw-panel-reveal--right">
        <IconButton title="Show dials (⌘])" onClick={props.onToggleOpen}>
          <IconPanelRight />
        </IconButton>
      </div>
    );
  }

  const hasDials = props.sections.some((s) => s.controls.length > 0);

  return (
    <FloatingPanel side="right" ariaLabel="Dials">
      <div className="dw-panel-head">
        <span className="dw-panel-title" title={props.title}>
          {props.title}
        </span>
        {props.status ? (
          <span
            className={`dw-lt-status dw-lt-status--${props.status}`}
            title={props.status}
            data-testid="dials-status"
          />
        ) : null}
        <button
          type="button"
          className="dw-panel-collapse"
          title="Hide dials (⌘])"
          data-testid="toggle-right-panel"
          onClick={props.onToggleOpen}
        >
          <IconPanelRight />
        </button>
      </div>

      <div className="dw-lt-dials-scroll" data-wheel-scroll="">
        {props.subtitle ? <div className="dw-lt-subtitle">{props.subtitle}</div> : null}
        {props.error ? (
          <div className="dw-lt-alert dw-lt-alert--error" role="alert">
            {props.error}
          </div>
        ) : null}
        {[...props.problems, ...props.warnings].map((w) => (
          <div key={w} className="dw-lt-alert">
            {w}
          </div>
        ))}
        {!props.live && hasDials ? (
          <div className="dw-lt-note">Trying dials on this look. Open it on a board to keep them.</div>
        ) : null}

        {hasDials || props.triggers.length > 0 || props.onReload ? (
          <div className="dw-design-workbench">
            <div className="dw-wb-btn-row">
              {hasDials ? (
                <>
                  <PillButton
                    tone="primary"
                    disabled={!props.canRoll}
                    root={{
                      className: 'dw-wb-btn dw-wb-btn--accent',
                      'data-testid': 'dials-roll',
                      disabled: !props.canRoll,
                      title: 'Randomize dials within their sweet spots',
                      onClick: props.onRoll,
                    }}
                  >
                    Roll
                  </PillButton>
                  <button
                    type="button"
                    className="dw-wb-btn"
                    data-testid="dials-reset"
                    title="Back to the look's defaults (locked dials stay)"
                    onClick={props.onReset}
                  >
                    Reset
                  </button>
                </>
              ) : null}
              {props.onReload ? (
                <button
                  type="button"
                  className="dw-wb-btn"
                  data-testid="canvas-reload"
                  title="Reload the canvas from disk"
                  onClick={props.onReload}
                >
                  Reload
                </button>
              ) : null}
            </div>
            {props.triggers.length > 0 ? (
              <div className="dw-wb-btn-row">
                {props.triggers.map((t) => (
                  <button
                    key={t.id}
                    type="button"
                    className="dw-wb-btn"
                    data-testid={`trigger-${t.id}`}
                    onClick={() => props.onTrigger(t.id)}
                  >
                    {t.label}
                  </button>
                ))}
              </div>
            ) : null}
          </div>
        ) : null}

        {hasDials ? (
          <InspectorView sections={props.sections} onChange={props.onChange} onToggleLock={props.onToggleLock} />
        ) : props.summary.length > 0 ? (
          <dl className="dw-lt-summary" data-testid="project-summary">
            {props.summary.map((row) => (
              <div key={row.label} className="dw-lt-summary-row">
                <dt>{row.label}</dt>
                <dd>{row.value}</dd>
              </div>
            ))}
          </dl>
        ) : props.emptyText ? (
          <div className="dw-insp-empty">{props.emptyText}</div>
        ) : null}
      </div>
    </FloatingPanel>
  );
}
