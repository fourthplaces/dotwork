import React from 'react';
import type { StudioSessionSnapshot } from '@dotwork/studio';
import { MenuDivider, MenuRow, PopoverSurface } from '@dotwork/ui';
import { MediaStylePickerModal, ProjectContextDrawer } from '../ProjectMediaPanels';
import { useDesktop, useDesktopSend } from '../machine/hooks';
import { buildRegistryForSession } from '../machine/registry';
import { selectActiveTab } from '../machine/state';

export function DesktopOverlays(): React.ReactElement {
  const send = useDesktopSend();
  const contextMenu = useDesktop((s) => s.contextMenu);
  const ingestingMedia = useDesktop((s) => s.ingestingMedia);
  const pendingMedia = useDesktop((s) => s.pendingMedia);
  const mediaBusy = useDesktop((s) => s.mediaBusy);
  const synthesisProgress = useDesktop((s) => s.synthesisProgress);
  const projectDrawerOpen = useDesktop((s) => s.projectDrawerOpen);
  const drawerRefreshToken = useDesktop((s) => s.drawerRefreshToken);
  const customPluginsBySession = useDesktop((s) => s.customPluginsBySession);
  const activeTab = useDesktop(selectActiveTab);
  const exportJob = useDesktop((s) => s.exportJob);
  const notice = useDesktop((s) => s.notice);
  const error = useDesktop((s) => s.error);

  return (
    <>
      {contextMenu ? (
        <>
          <div
            aria-hidden="true"
            style={{ position: 'fixed', inset: 0, zIndex: 119 }}
            onMouseDown={() => send({ type: 'ui/contextMenuClosed' })}
          />
          <PopoverSurface
            ref={(el) => {
              el?.focus();
            }}
            placement="fixed"
            style={{ left: contextMenu.x, top: contextMenu.y, outline: 'none' }}
            root={{
              className: 'desk-context-menu',
              role: 'menu',
              tabIndex: -1,
              onClick: (e) => e.stopPropagation(),
              onKeyDown: (e) => {
                if (e.key === 'Escape') {
                  e.stopPropagation();
                  send({ type: 'ui/contextMenuClosed' });
                }
              },
            }}
          >
          {contextMenu.project.isArchived ? (
            <>
              <MenuRow
                root={{
                  className: 'desk-context-item',
                  role: 'menuitem',
                  onClick: () =>
                    send({ type: 'ui/restoreProjectRequested', project: contextMenu.project }),
                }}
              >
                Restore to Projects
              </MenuRow>
              <MenuRow
                root={{
                  className: 'desk-context-item',
                  role: 'menuitem',
                  onClick: () => {
                    const p = contextMenu.project.path;
                    send({ type: 'ui/contextMenuClosed' });
                    send({ type: 'ui/revealInFinderRequested', path: p });
                  },
                }}
              >
                Reveal in Finder
              </MenuRow>
              <MenuDivider />
              <MenuRow
                danger
                root={{
                  className: 'desk-context-item danger',
                  role: 'menuitem',
                  onClick: () =>
                    send({
                      type: 'ui/deleteProjectPermanentRequested',
                      project: contextMenu.project,
                    }),
                }}
              >
                Delete Permanently
              </MenuRow>
            </>
          ) : (
            <>
              <MenuRow
                root={{
                  className: 'desk-context-item',
                  role: 'menuitem',
                  onClick: () => {
                    const p = contextMenu.project.path;
                    send({ type: 'ui/contextMenuClosed' });
                    send({ type: 'ui/projectOpenRequested', path: p });
                  },
                }}
              >
                Open
              </MenuRow>
              <MenuRow
                root={{
                  className: 'desk-context-item',
                  role: 'menuitem',
                  onClick: () => {
                    const p = contextMenu.project.path;
                    send({ type: 'ui/contextMenuClosed' });
                    send({ type: 'ui/revealInFinderRequested', path: p });
                  },
                }}
              >
                Reveal in Finder
              </MenuRow>
              <MenuDivider />
              <MenuRow
                root={{
                  className: 'desk-context-item',
                  role: 'menuitem',
                  onClick: () =>
                    send({ type: 'ui/archiveProjectRequested', project: contextMenu.project }),
                }}
              >
                Archive
              </MenuRow>
              <MenuRow
                danger
                root={{
                  className: 'desk-context-item danger',
                  role: 'menuitem',
                  onClick: () =>
                    send({
                      type: 'ui/deleteProjectPermanentRequested',
                      project: contextMenu.project,
                    }),
                }}
              >
                Delete Permanently
              </MenuRow>
            </>
          )}
          </PopoverSurface>
        </>
      ) : null}

      {ingestingMedia && !pendingMedia && (!activeTab || !activeTab.isBlank) ? (
        <div className="desk-modal-backdrop">
          <div className="desk-loader-stage" role="status" aria-live="polite">
            <span className="desk-loader-ring" aria-hidden="true" />
            <div className="desk-loader-title">Reading {ingestingMedia.label}…</div>
            <div className="desk-loader-sub">Preparing style previews</div>
          </div>
        </div>
      ) : null}

      {pendingMedia ? (
        <MediaStylePickerModal
          pending={pendingMedia}
          busy={mediaBusy}
          synthesisProgress={synthesisProgress}
          onApplyStyle={(styleId) => send({ type: 'ui/pendingStyleApplyRequested', styleId })}
          onBack={() => send({ type: 'ui/pendingMediaClosed' })}
          onClose={() => send({ type: 'ui/pendingMediaClosed' })}
        />
      ) : null}

      {projectDrawerOpen && activeTab ? (
        <ProjectContextDrawer
          key={activeTab.sessionId}
          tab={activeTab}
          engines={buildRegistryForSession(customPluginsBySession, activeTab.sessionId).capabilities()}
          refreshToken={drawerRefreshToken}
          onStyleApplied={(updated) => send({ type: 'ui/tabStyleApplied', updated })}
          onHistoryRestored={(snap) =>
            send({
              type: 'ui/sessionMutated',
              tab: activeTab,
              snapshot: snap as unknown as StudioSessionSnapshot,
              reason: 'restored',
            })
          }
          onPcHotReloaded={() =>
            send({ type: 'ui/tabReloadRequested', sessionId: activeTab.sessionId })
          }
          onNotify={(text) => send({ type: 'ui/noticeReported', text })}
          onError={(text) => send({ type: 'ui/errorReported', text })}
          onClose={() => send({ type: 'ui/projectDrawerToggled', open: false })}
        />
      ) : null}

      {exportJob ? (
        <div
          className={`desk-export-progress ${exportJob.phase === 'error' ? 'err' : ''}`}
          role="status"
          aria-live="polite"
        >
          <div className="desk-export-progress-head">
            <div className="desk-export-progress-title">
              {exportJob.phase === 'done' ? (
                <svg
                  width="13"
                  height="13"
                  viewBox="0 0 16 16"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.8"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  aria-hidden="true"
                >
                  <path d="M3.5 8.5 6.5 11.5 12.5 4.5" />
                </svg>
              ) : exportJob.phase === 'error' ? (
                <span className="desk-export-progress-dot err" aria-hidden="true" />
              ) : (
                <span className="desk-spinner" aria-hidden="true" />
              )}
              <span className="desk-export-progress-name">{exportJob.filename ?? 'Export'}</span>
            </div>
            <div className="desk-export-progress-right">
              {exportJob.phase !== 'done' && exportJob.phase !== 'error' ? (
                <span className="desk-export-progress-pct">
                  {Math.round(Math.max(0, Math.min(1, exportJob.progress)) * 100)}%
                </span>
              ) : null}
              {exportJob.phase === 'done' && exportJob.path ? (
                <button
                  type="button"
                  className="desk-export-reveal"
                  onClick={() =>
                    send({ type: 'ui/revealInFinderRequested', path: exportJob.path! })
                  }
                >
                  Reveal
                </button>
              ) : null}
              <button
                type="button"
                className="desk-export-dismiss"
                aria-label="Dismiss export status"
                onClick={() => send({ type: 'ui/exportJobDismissed' })}
              >
                ×
              </button>
            </div>
          </div>

          {exportJob.phase !== 'done' && exportJob.phase !== 'error' ? (
            <div className="desk-progress-track">
              <div
                className="desk-progress-fill"
                style={{
                  width: `${Math.round(Math.max(0.03, Math.min(1, exportJob.progress)) * 100)}%`,
                }}
              />
            </div>
          ) : null}

          <div className="desk-export-progress-msg">{exportJob.message}</div>
        </div>
      ) : null}

      {notice || error ? (
        <div className={`desk-toast ${error ? 'err' : ''}`}>
          <span>{error ?? notice}</span>
          <button type="button" onClick={() => send({ type: 'ui/toastDismissed' })}>
            ×
          </button>
        </div>
      ) : null}
    </>
  );
}
