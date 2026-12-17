import React from 'react';
import type { StudioSessionSnapshot } from '@dotwork/studio';
import { MenuDivider, MenuRow, PopoverSurface } from '@dotwork/ui';
import { MediaStylePickerModal, ProjectContextDrawer } from '../ProjectMediaPanels';
import { useDesktop, useDesktopMachine, useMachineView } from '../machine/hooks';
import { buildRegistryForSession } from '../machine/registry';
import { selectActiveTab } from '../machine/state';

export function DesktopOverlays(): React.ReactElement {
  const { desktop, media } = useDesktopMachine();
  const contextMenu = useDesktop((s) => s.contextMenu);
  const ingestingMedia = useDesktop((s) => s.ingestingMedia);
  const pendingMedia = useDesktop((s) => s.pendingMedia);
  const selectedStyleId = useMachineView(media, 'ui', (v) => v.selectedStyleId);
  const mediaBusy = useDesktop((s) => s.mediaBusy);
  const synthesisProgress = useDesktop((s) => s.synthesisProgress);
  const projectDrawerOpen = useDesktop((s) => s.projectDrawerOpen);
  const drawerRefreshToken = useDesktop((s) => s.drawerRefreshToken);
  const customPluginsBySession = useDesktop((s) => s.customPluginsBySession);
  const activeTab = useDesktop(selectActiveTab);
  const exportJob = useDesktop((s) => s.exportJob);

  return (
    <>
      {contextMenu ? (
        <>
          <div
            aria-hidden="true"
            style={{ position: 'fixed', inset: 0, zIndex: 119 }}
            onMouseDown={() => desktop.in.contextMenuClosed()}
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
                  desktop.in.contextMenuClosed();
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
                    desktop.in.restoreProjectRequested({
                      queueKey: 'gallery',
                      kind: 'restore',
                      project: contextMenu.project,
                      path: contextMenu.project.path,
                      title: contextMenu.project.title,
                    }),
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
                    desktop.in.contextMenuClosed();
                    desktop.in.revealInFinderRequested({
                      queueKey: 'gallery',
                      kind: 'revealInFinder',
                      path: p,
                    });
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
                    desktop.in.deleteProjectPermanentRequested({
                      queueKey: 'gallery',
                      kind: 'deletePermanent',
                      project: contextMenu.project,
                      path: contextMenu.project.path,
                      title: contextMenu.project.title,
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
                    desktop.in.contextMenuClosed();
                    desktop.in.projectOpenRequested({ path: p });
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
                    desktop.in.contextMenuClosed();
                    desktop.in.revealInFinderRequested({
                      queueKey: 'gallery',
                      kind: 'revealInFinder',
                      path: p,
                    });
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
                    desktop.in.archiveProjectRequested({
                      queueKey: 'gallery',
                      kind: 'archive',
                      project: contextMenu.project,
                      path: contextMenu.project.path,
                      title: contextMenu.project.title,
                    }),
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
                    desktop.in.deleteProjectPermanentRequested({
                      queueKey: 'gallery',
                      kind: 'deletePermanent',
                      project: contextMenu.project,
                      path: contextMenu.project.path,
                      title: contextMenu.project.title,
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
          selectedStyleId={selectedStyleId}
          busy={mediaBusy}
          synthesisProgress={synthesisProgress}
          onSelectStyle={(styleId) => media.in.pendingStyleSelected({ styleId })}
          onApplyStyle={(styleId) =>
            media.in.pendingStyleApplyRequested({ styleId, artDirection: null })
          }
          onBack={() => media.in.pendingMediaClosed()}
          onClose={() => media.in.pendingMediaClosed()}
        />
      ) : null}

      {projectDrawerOpen && activeTab ? (
        <ProjectContextDrawer
          key={activeTab.sessionId}
          tab={activeTab}
          engines={buildRegistryForSession(customPluginsBySession, activeTab.sessionId).capabilities()}
          customPlugins={customPluginsBySession[activeTab.sessionId] ?? []}
          refreshToken={drawerRefreshToken}
          onStyleApplied={(updated) =>
            desktop.in.tabStyleApplied({ updated, sessionId: updated.sessionId })
          }
          onHistoryRestored={(snap) =>
            desktop.in.sessionMutated({
              tab: activeTab,
              sessionId: activeTab.sessionId,
              snapshot: snap as unknown as StudioSessionSnapshot,
              reason: 'restored',
            })
          }
          onPcHotReloaded={() =>
            desktop.in.tabReloadRequested({ sessionId: activeTab.sessionId })
          }
          onNotify={(text) => desktop.in.noticeReported({ text })}
          onError={(text) => desktop.in.errorReported({ text })}
          onClose={() => desktop.in.projectDrawerToggled({ open: false })}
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
                    desktop.in.revealInFinderRequested({
                      queueKey: 'gallery',
                      kind: 'revealInFinder',
                      path: exportJob.path!,
                    })
                  }
                >
                  Reveal
                </button>
              ) : null}
              <button
                type="button"
                className="desk-export-dismiss"
                aria-label="Dismiss export status"
                onClick={() => desktop.in.exportJobDismissed()}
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
    </>
  );
}
