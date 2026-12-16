import React from 'react';
import { DesktopActionBtn, ExportFormatChip, ExportPopoverCard } from '@dotwork/ui';
import { useDesktop, useDesktopMachine } from '../machine/hooks';
import { selectActiveTab, selectExportRunning } from '../machine/state';
import { EXPORT_FORMATS } from '../machine/types';

export function ExportPopover(): React.ReactElement | null {
  const { desktop } = useDesktopMachine();
  const exportOpen = useDesktop((s) => s.exportOpen);
  const activeTab = useDesktop(selectActiveTab);
  const form = useDesktop((s) => s.exportForm);
  const exportRunning = useDesktop(selectExportRunning);

  if (!exportOpen || !activeTab) return null;

  return (
    <div
      className="desk-export-backdrop"
      onClick={() => desktop.in.exportPopoverToggled({ open: false })}
    >
      <ExportPopoverCard
        root={{
          className: 'desk-export-popover',
          onClick: (e) => e.stopPropagation(),
          role: 'dialog',
          'aria-label': 'Export',
        }}
      >
        <div className="desk-export-head">
          <span className="desk-export-title">Export</span>
          <span className="desk-export-sub">{activeTab.title}</span>
        </div>

        {(['Portable', 'Motion', 'Still'] as const).map((group) => (
          <div key={group} className="desk-export-group">
            <div className="desk-export-group-label">{group}</div>
            <div className="desk-export-grid">
              {EXPORT_FORMATS.filter((f) => f.group === group).map((fmt) => (
                <ExportFormatChip
                  key={fmt.id}
                  active={form.format === fmt.id}
                  root={{
                    className: `desk-export-fmt ${form.format === fmt.id ? 'active' : ''}`,
                    onClick: () =>
                      desktop.in.exportFormUpdated({ patch: { ...form, format: fmt.id } }),
                    title: fmt.hint,
                  }}
                >
                  {fmt.label}
                </ExportFormatChip>
              ))}
            </div>
          </div>
        ))}

        <div className="desk-export-hint">
          {EXPORT_FORMATS.find((f) => f.id === form.format)?.hint}
        </div>

        {form.format === 'mov' ||
        form.format === 'mp4' ||
        form.format === 'gif' ||
        form.format === 'sprite-sheet' ? (
          <div className="desk-export-opts">
            <div className="desk-export-row">
              <span>Duration</span>
              <div className="desk-export-pills">
                {[2, 3, 4, 6].map((sec) => (
                  <button
                    key={sec}
                    type="button"
                    className={`desk-mini-pill ${form.duration === sec ? 'active' : ''}`}
                    onClick={() =>
                      desktop.in.exportFormUpdated({ patch: { ...form, duration: sec } })
                    }
                  >
                    {sec}s
                  </button>
                ))}
              </div>
            </div>
            <div className="desk-export-row">
              <span>FPS</span>
              <div className="desk-export-pills">
                {[15, 24, 30, 60].map((fps) => (
                  <button
                    key={fps}
                    type="button"
                    className={`desk-mini-pill ${form.fps === fps ? 'active' : ''}`}
                    onClick={() =>
                      desktop.in.exportFormUpdated({ patch: { ...form, fps } })
                    }
                  >
                    {fps}
                  </button>
                ))}
              </div>
            </div>
            <div className="desk-export-row">
              <span>Loop</span>
              <button
                type="button"
                className={`desk-toggle ${form.loopEnabled ? 'on' : ''}`}
                role="switch"
                aria-checked={form.loopEnabled}
                onClick={() =>
                  desktop.in.exportFormUpdated({
                    patch: { ...form, loopEnabled: !form.loopEnabled },
                  })
                }
              >
                <span className="desk-toggle-thumb" />
              </button>
            </div>
            {form.loopEnabled ? (
              <div className="desk-export-row">
                <span>Loop Style</span>
                <div className="desk-export-pills">
                  {(
                    [
                      ['crossfade', 'Seamless'],
                      ['ping-pong', 'Ping-Pong'],
                      ['native', 'Native'],
                    ] as const
                  ).map(([id, lbl]) => (
                    <button
                      key={id}
                      type="button"
                      className={`desk-mini-pill ${form.loopKind === id ? 'active' : ''}`}
                      onClick={() =>
                        desktop.in.exportFormUpdated({ patch: { ...form, loopKind: id } })
                      }
                    >
                      {lbl}
                    </button>
                  ))}
                </div>
              </div>
            ) : null}
          </div>
        ) : null}

        {form.format === 'portable-html' ? (
          <div className="desk-export-opts">
            <div className="desk-export-row">
              <span>Playback controls</span>
              <button
                type="button"
                className={`desk-toggle ${form.includeControls ? 'on' : ''}`}
                role="switch"
                aria-checked={form.includeControls}
                onClick={() =>
                  desktop.in.exportFormUpdated({
                    patch: { ...form, includeControls: !form.includeControls },
                  })
                }
              >
                <span className="desk-toggle-thumb" />
              </button>
            </div>
          </div>
        ) : null}

        {form.format === 'svg-glyph' ? (
          <div className="desk-export-opts">
            <div className="desk-export-row">
              <span>Threshold</span>
              <input
                type="range"
                min={0.15}
                max={0.85}
                step={0.05}
                value={form.glyphThreshold}
                onChange={(e) =>
                  desktop.in.exportFormUpdated({
                    patch: { ...form, glyphThreshold: Number(e.target.value) },
                  })
                }
                className="desk-export-slider"
              />
            </div>
          </div>
        ) : null}

        <DesktopActionBtn
          primary
          root={{
            className: 'desk-export-go',
            disabled: exportRunning,
            onClick: () => desktop.in.exportRunRequested(),
          }}
        >
          {exportRunning
            ? 'Export in progress…'
            : `Export ${EXPORT_FORMATS.find((f) => f.id === form.format)?.label ?? ''}`}
        </DesktopActionBtn>
      </ExportPopoverCard>
    </div>
  );
}
