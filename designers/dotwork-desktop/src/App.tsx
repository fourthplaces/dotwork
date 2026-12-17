import React, { useMemo, useRef } from 'react';
import { DotworkStudio, type DotworkStudioHandle } from '@dotwork/studio';
import { DesktopWindow } from '@dotwork/ui';
import { DesktopOverlays } from './components/DesktopOverlays';
import { EmbedStudioView } from './components/EmbedStudioView';
import { ExportPopover } from './components/ExportPopover';
import { GalleryView } from './components/GalleryView';
import { TabBar } from './components/TabBar';
import { isStudioSelfHostPath, parseEmbedParams, resolveBrowserWindowIdentity } from './embedParams';
import { createTauriDesktopHostPort } from './machine/desktopHost';
import { createDesktopMachine, type DesktopMachineHandle } from './machine/desktopRuntime';
import {
  DesktopMachineProvider,
  useDesktop,
  useDesktopMachine,
  useOwnedDisposable,
} from './machine/hooks';
import { buildRegistryForSession, resolveTargetId, toStudioProject } from './machine/registry';

const isTauri = (): boolean => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

function WorkspacePanes(props: {
  isTauriEnv: boolean;
  studioRefs: React.MutableRefObject<Record<string, DotworkStudioHandle | null>>;
}): React.ReactElement {
  const { desktop, media } = useDesktopMachine();
  const tabs = useDesktop((s) => s.tabs);
  const activeTabId = useDesktop((s) => s.activeTabId);
  const customPluginsBySession = useDesktop((s) => s.customPluginsBySession);
  const rightTabByTab = useDesktop((s) => s.rightTabByTab);
  const draggingOverBlank = useDesktop((s) => s.draggingOverBlank);
  const ingestingMedia = useDesktop((s) => s.ingestingMedia);
  const pendingDropAction = useDesktop((s) => s.pendingDropAction);
  const pipelineRun = useDesktop((s) => s.pipelineRun);
  const windowIdentity = useMemo(() => {
    const search = typeof window !== 'undefined' ? window.location.search : '';
    const parsed = parseEmbedParams(search, null);
    return resolveBrowserWindowIdentity(parsed.windowId, 'dw_desktop_window_id');
  }, []);

  return (
    <div className="desk-workspace">
      {activeTabId === 'home' ? <GalleryView isTauriEnv={props.isTauriEnv} /> : null}

      {tabs.map((tab) => {
        const isVisible = activeTabId === tab.sessionId;
        const tabRegistry = buildRegistryForSession(customPluginsBySession, tab.sessionId);
        const projectEntry = toStudioProject(tab, tabRegistry);
        const registeredEngines = tabRegistry.list();
        const currentTargetId = resolveTargetId(tab, tabRegistry);
        const activeDropPrompt =
          pendingDropAction?.sessionId === tab.sessionId ? pendingDropAction : null;
        const activePipeline = pipelineRun?.sessionId === tab.sessionId ? pipelineRun : null;

        return (
          <div
            key={tab.sessionId}
            className="desk-tab-pane"
            style={{ display: isVisible ? 'flex' : 'none' }}
            onDragOver={(e) => {
              if (e.dataTransfer.types.includes('Files')) {
                e.preventDefault();
                if (tab.isBlank) {
                  desktop.in.dragStateChanged({ target: 'blank', dragging: true });
                }
              }
            }}
            onDragLeave={(e) => {
              if (e.currentTarget === e.target) {
                desktop.in.dragStateChanged({ target: 'blank', dragging: false });
              }
            }}
            onDrop={(e) => {
              desktop.in.dragStateChanged({ target: 'blank', dragging: false });
              if (props.isTauriEnv) return;
              const dropped = Array.from(e.dataTransfer.files);
              const nonDotwork = dropped.filter((f) => !f.name.toLowerCase().endsWith('.dotwork'));
              if (nonDotwork.length > 0) {
                e.preventDefault();
                media.in.tabFilesDropped({ tab, files: nonDotwork });
              }
            }}
          >
            <div className="desk-studio-frame">
              {tab.isBlank ? (
                <div className={`desk-blank-canvas${draggingOverBlank ? ' dragging' : ''}`}>
                  {ingestingMedia ? (
                    <div className="desk-loader-stage" role="status" aria-live="polite">
                      <span className="desk-loader-ring" aria-hidden="true" />
                      <div className="desk-loader-title">Reading {ingestingMedia.label}…</div>
                      <div className="desk-loader-sub">Preparing style previews</div>
                    </div>
                  ) : (
                    <div className="desk-blank-splash">
                      <div className="desk-blank-icon" aria-hidden="true">
                        <svg
                          width="26"
                          height="26"
                          viewBox="0 0 24 24"
                          fill="none"
                          stroke="currentColor"
                          strokeWidth="1.4"
                          strokeLinecap="round"
                          strokeLinejoin="round"
                        >
                          <rect x="3" y="4" width="18" height="16" rx="3" />
                          <circle cx="8.5" cy="9.5" r="1.4" />
                          <path d="M21 15.5 16.2 10.7a1.2 1.2 0 0 0-1.7 0L7 18.2" />
                        </svg>
                      </div>
                      <div className="desk-blank-title">
                        {draggingOverBlank ? 'Release to import' : 'Drop media onto the canvas'}
                      </div>
                      <button
                        type="button"
                        className="desk-btn-light"
                        onClick={() => media.in.tabMediaPickRequested({ tab })}
                      >
                        <svg
                          width="13"
                          height="13"
                          viewBox="0 0 16 16"
                          fill="none"
                          stroke="currentColor"
                          strokeWidth="1.5"
                          strokeLinecap="round"
                          strokeLinejoin="round"
                          aria-hidden="true"
                        >
                          <path d="M8 11V3M5 6l3-3 3 3" />
                          <path d="M3 11.5v1.2a.8.8 0 0 0 .8.8h8.4a.8.8 0 0 0 .8-.8v-1.2" />
                        </svg>
                        <span>Choose media</span>
                      </button>
                    </div>
                  )}
                </div>
              ) : (
                <>
                  <DotworkStudio
                    key={`${tab.sessionId}:${tab.reloadNonce ?? 0}`}
                    ref={(handle) => {
                      props.studioRefs.current[tab.sessionId] = handle;
                    }}
                    isActive={isVisible}
                    project={projectEntry}
                    sessionId={tab.sessionId}
                    endpoint={tab.endpoint}
                    windowId={windowIdentity.windowId}
                    windowBound={windowIdentity.windowBound}
                    layout="full"
                    enginePlugins={customPluginsBySession[tab.sessionId]}
                    engines={registeredEngines.map((eng) => ({
                      id: eng.targetId,
                      label: eng.capabilities.label,
                    }))}
                    activeEngineId={currentTargetId}
                    onSelectEngine={(targetId) => {
                      if (targetId !== currentTargetId) {
                        desktop.in.tabTargetSwitchRequested({
                          tab,
                          sessionId: tab.sessionId,
                          targetId,
                        });
                      }
                    }}
                    initialRightTab={rightTabByTab[tab.sessionId]}
                    enableSelfHostHmr={isStudioSelfHostPath(tab.path)}
                    onRightTabChange={(nextTab) =>
                      desktop.in.tabRightTabChanged({ sessionId: tab.sessionId, tab: nextTab })
                    }
                    onDirty={() => desktop.in.tabDirtyMarked({ sessionId: tab.sessionId })}
                    onExportDotwork={(result) =>
                      desktop.in.dotworkBundleExported({ result })
                    }
                    onExportProgress={(progress) => {
                      const rawPhase = progress.phase;
                      const phase: 'preparing' | 'rendering' | 'encoding' | 'done' | 'error' =
                        rawPhase === 'preparing' ||
                        rawPhase === 'rendering' ||
                        rawPhase === 'encoding' ||
                        rawPhase === 'done' ||
                        rawPhase === 'error'
                          ? rawPhase
                          : 'preparing';
                      desktop.in.exportProgressReported({
                        exportId: progress.exportId,
                        phase,
                        progress,
                      });
                    }}
                    onImportDotworkFile={(file) =>
                      desktop.in.droppedDotworkReceived({ file })
                    }
                    onSessionMutated={(snapshot, reason) =>
                      desktop.in.sessionMutated({
                        tab,
                        sessionId: tab.sessionId,
                        snapshot,
                        reason,
                      })
                    }
                  />

                  {activeDropPrompt ? (
                    <div
                      className="desk-drop-action-bar"
                      role="dialog"
                      aria-label="Choose drop action"
                    >
                      <div className="desk-drop-action-head">
                        <span>
                          Dropped <strong>{activeDropPrompt.filename}</strong> (
                          {activeDropPrompt.kind})
                        </span>
                        <button
                          type="button"
                          className="desk-mini-pill"
                          onClick={() => media.in.dropActionDismissed()}
                        >
                          Dismiss
                        </button>
                      </div>
                      <div className="desk-drop-action-row">
                        {activeDropPrompt.actions.map((act) => (
                          <button
                            key={act.id}
                            type="button"
                            className={`desk-drop-action-btn${act.defaultAction ? ' primary' : ''}`}
                            onClick={() =>
                              media.in.dropActionExecuted({
                                tab,
                                sessionId: tab.sessionId,
                                action: act,
                                label: act.label,
                                stages: act.pipelineStages ?? [],
                              })
                            }
                          >
                            <span className="desk-drop-action-label">{act.label}</span>
                            {act.description ? (
                              <span className="desk-drop-action-desc">{act.description}</span>
                            ) : null}
                          </button>
                        ))}
                      </div>
                    </div>
                  ) : null}

                  {activePipeline ? (
                    <div className="desk-pipeline-overlay" role="status" aria-live="polite">
                      {activePipeline.stages.map((stage, idx) => {
                        const state =
                          idx < activePipeline.activeIdx
                            ? 'done'
                            : idx === activePipeline.activeIdx
                              ? 'active'
                              : 'pending';
                        return (
                          <span key={stage} className={`desk-pipeline-step ${state}`}>
                            {state === 'done' ? '✓' : state === 'active' ? '●' : '○'} {stage}
                            {idx < activePipeline.stages.length - 1 ? ' →' : ''}
                          </span>
                        );
                      })}
                    </div>
                  ) : null}
                </>
              )}
            </div>
          </div>
        );
      })}
    </div>
  );
}

function DesktopShell(): React.ReactElement {
  const studioRefs = useRef<Record<string, DotworkStudioHandle | null>>({});
  const machineRef = useRef<DesktopMachineHandle | null>(null);

  const machine = useOwnedDisposable(
    () => {
      const created = createDesktopMachine({
        host: createTauriDesktopHostPort({
          isTauri,
          getStudioHandle: (sessionId) => studioRefs.current[sessionId] ?? null,
          clearStudioHandle: (sessionId) => {
            delete studioRefs.current[sessionId];
          },
          getCustomPluginsBySession: () =>
            machineRef.current?.getState().customPluginsBySession ?? {},
          isViewingHome: () => machineRef.current?.getState().activeTabId === 'home',
        }),
      });
      machineRef.current = created;
      return created;
    },
    (active) => {
      machineRef.current = active;
      active.desktop.in.booted();
    },
  );

  return (
    <DesktopMachineProvider machine={machine}>
      <DesktopWindow
        root={{ className: 'desk-root' }}
        tabBar={<TabBar />}
        popovers={<ExportPopover />}
        workspace={<WorkspacePanes isTauriEnv studioRefs={studioRefs} />}
        overlays={<DesktopOverlays />}
      />
    </DesktopMachineProvider>
  );
}

export function App(): React.ReactElement {
  if (!isTauri()) {
    return <EmbedStudioView />;
  }
  return <DesktopShell />;
}
