import React from 'react';
import { DesktopActionBtn, DesktopTab, DesktopTabBar } from '@dotwork/ui';
import { useDesktop, useDesktopSend } from '../machine/hooks';
import { selectActiveTab, selectExportRunning } from '../machine/state';

export function TabBar(): React.ReactElement {
  const send = useDesktopSend();
  const tabs = useDesktop((s) => s.tabs);
  const activeTabId = useDesktop((s) => s.activeTabId);
  const dirtyByTab = useDesktop((s) => s.dirtyByTab);
  const projectCount = useDesktop((s) => s.projects.length);
  const activeTab = useDesktop(selectActiveTab);
  const projectDrawerOpen = useDesktop((s) => s.projectDrawerOpen);
  const exportOpen = useDesktop((s) => s.exportOpen);
  const exportJob = useDesktop((s) => s.exportJob);
  const exportRunning = useDesktop(selectExportRunning);

  return (
    <DesktopTabBar
      root={{
        className: 'desk-tabbar',
        'data-tauri-drag-region': true,
      }}
    >
      <button
        type="button"
        className={`desk-tab desk-tab-home ${activeTabId === 'home' ? 'active' : ''}`}
        title="Home (⌘1)"
        aria-label="Home"
        onClick={() => send({ type: 'ui/tabSelected', tabId: 'home' })}
      >
        <svg
          width="14"
          height="14"
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.5"
          strokeLinecap="round"
          strokeLinejoin="round"
          aria-hidden="true"
        >
          <path d="M2.5 7.2 8 2.5l5.5 4.7" />
          <path d="M4 6.2v6.8h8V6.2" />
        </svg>
      </button>

      <div className="desk-tabs-scroll" data-tauri-drag-region>
        {tabs.map((tab) => {
          const isDirty = Boolean(dirtyByTab[tab.sessionId]);
          const isActive = activeTabId === tab.sessionId;
          return (
            <DesktopTab
              key={tab.sessionId}
              active={isActive}
              dirty={isDirty}
              root={{
                role: 'tab',
                'aria-selected': isActive,
                className: `desk-tab desk-tab-doc ${isActive ? 'active' : ''} ${isDirty ? 'dirty' : ''}`,
                onClick: () => send({ type: 'ui/tabSelected', tabId: tab.sessionId }),
              }}
              close={
                <button
                  type="button"
                  className="desk-tab-close"
                  title={isDirty ? 'Unsaved changes (⌘S to save) · Click to close (⌘W)' : 'Close Tab (⌘W)'}
                  aria-label={`Close ${tab.title}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    send({ type: 'ui/tabCloseRequested', sessionId: tab.sessionId });
                  }}
                >
                  {isDirty ? <span className="desk-tab-dirty-dot" aria-hidden="true" /> : null}
                  <svg
                    className="desk-tab-close-x"
                    width="10"
                    height="10"
                    viewBox="0 0 10 10"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="1.4"
                    strokeLinecap="round"
                  >
                    <path d="M2 2l6 6M8 2 2 8" />
                  </svg>
                </button>
              }
            >
              <span className="desk-tab-label">{tab.title}</span>
            </DesktopTab>
          );
        })}

        <button
          type="button"
          className="desk-tab-add"
          title="New Project (⌘N)"
          aria-label="New Project"
          onClick={() =>
            send({
              type: 'ui/projectCreateRequested',
              title: `Untitled ${projectCount + 1}`,
              starter: 'blank',
            })
          }
        >
          <svg
            width="12"
            height="12"
            viewBox="0 0 12 12"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinecap="round"
          >
            <path d="M6 2v8M2 6h8" />
          </svg>
        </button>

        <div className="desk-drag-spacer" data-tauri-drag-region />
      </div>

      {activeTab ? (
        <div className="desk-tabbar-right">
          <DesktopActionBtn
            active={projectDrawerOpen}
            root={{
              className: `desk-chrome-action ${projectDrawerOpen ? 'active' : ''}`,
              onClick: () => send({ type: 'ui/projectDrawerToggled' }),
              title: 'Inspect project Sources, Paperclip (.pc) files, and Conversation Log',
              'aria-expanded': projectDrawerOpen,
            }}
          >
            <svg
              width="13"
              height="13"
              viewBox="0 0 16 16"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.45"
              strokeLinecap="round"
              strokeLinejoin="round"
            >
              <rect x="2.2" y="2.5" width="11.6" height="11" rx="2" />
              <path d="M5.5 6h5M5.5 8.5h5M5.5 11h3" />
            </svg>
            <span>Project</span>
          </DesktopActionBtn>
          <DesktopActionBtn
            active={exportOpen}
            root={{
              className: `desk-chrome-action ${exportOpen ? 'active' : ''}`,
              onClick: () => send({ type: 'ui/exportPopoverToggled' }),
              title: 'Export .dotwork, Portable HTML, MOV, GIF, PNG, or SVG Glyph',
              'aria-expanded': exportOpen,
            }}
          >
            {exportRunning ? (
              <span className="desk-spinner" aria-hidden="true" />
            ) : (
              <svg
                width="13"
                height="13"
                viewBox="0 0 16 16"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.45"
                strokeLinecap="round"
                strokeLinejoin="round"
              >
                <path d="M8 10V2.5M5 5.2 8 2.2l3 3" />
                <path d="M3 10.5v2.2a.8.8 0 0 0 .8.8h8.4a.8.8 0 0 0 .8-.8v-2.2" />
              </svg>
            )}
            <span>
              {exportRunning ? `${Math.round((exportJob?.progress ?? 0) * 100)}%` : 'Export'}
            </span>
          </DesktopActionBtn>
        </div>
      ) : null}
    </DesktopTabBar>
  );
}
