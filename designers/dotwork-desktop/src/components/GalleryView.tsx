import React from 'react';
import { useDesktop, useDesktopSend } from '../machine/hooks';
import {
  selectActiveProjects,
  selectArchivedProjects,
  selectFilteredProjects,
} from '../machine/state';

export function GalleryView(props: { isTauriEnv: boolean }): React.ReactElement {
  const send = useDesktopSend();
  const info = useDesktop((s) => s.info);
  const projects = useDesktop((s) => s.projects);
  const tabs = useDesktop((s) => s.tabs);
  const navFilter = useDesktop((s) => s.navFilter);
  const search = useDesktop((s) => s.search);
  const draggingOverGallery = useDesktop((s) => s.draggingOverGallery);
  const activeProjects = useDesktop(selectActiveProjects);
  const archivedProjects = useDesktop(selectArchivedProjects);
  const filteredProjects = useDesktop(selectFilteredProjects);

  return (
    <div
      className={`desk-home ${draggingOverGallery ? 'dragging' : ''}`}
      onDragOver={(e) => {
        e.preventDefault();
        send({ type: 'ui/dragStateChanged', target: 'gallery', dragging: true });
      }}
      onDragLeave={(e) => {
        if (e.currentTarget === e.target) {
          send({ type: 'ui/dragStateChanged', target: 'gallery', dragging: false });
        }
      }}
      onDrop={(e) => {
        e.preventDefault();
        send({ type: 'ui/dragStateChanged', target: 'gallery', dragging: false });
        if (props.isTauriEnv) return;
        const dropped = Array.from(e.dataTransfer.files);
        if (dropped.length > 0) send({ type: 'ui/droppedMediaReceived', files: dropped });
      }}
    >
      <aside className="desk-sidebar">
        <div className="desk-brand">
          <svg
            className="desk-brand-mark"
            width="18"
            height="18"
            viewBox="0 0 18 18"
            fill="none"
            aria-hidden="true"
          >
            <circle cx="9" cy="9" r="7.2" stroke="currentColor" strokeOpacity="0.22" strokeWidth="1.2" />
            <circle cx="9" cy="9" r="1.65" fill="#ffffff" />
          </svg>
          <span className="desk-brand-name">Dotwork</span>
        </div>

        <div className="desk-nav-group">
          <button
            type="button"
            className={`desk-nav-item ${navFilter === 'all' ? 'active' : ''}`}
            onClick={() => send({ type: 'ui/navFilterSelected', filter: 'all' })}
          >
            <span>All Projects</span>
            <span className="desk-nav-count">{activeProjects.length}</span>
          </button>
          <button
            type="button"
            className={`desk-nav-item ${navFilter === 'recents' ? 'active' : ''}`}
            onClick={() => send({ type: 'ui/navFilterSelected', filter: 'recents' })}
          >
            <span>Recents</span>
            <span className="desk-nav-count">
              {activeProjects.filter((p) => p.isRecent).length}
            </span>
          </button>
          <button
            type="button"
            className={`desk-nav-item ${navFilter === 'local' ? 'active' : ''}`}
            onClick={() => send({ type: 'ui/navFilterSelected', filter: 'local' })}
          >
            <span>Local Folder</span>
            <span className="desk-nav-count">
              {activeProjects.filter((p) => p.isLocal).length}
            </span>
          </button>
          <button
            type="button"
            className={`desk-nav-item ${navFilter === 'archive' ? 'active' : ''}`}
            onClick={() => send({ type: 'ui/navFilterSelected', filter: 'archive' })}
          >
            <span>Archive</span>
            <span className="desk-nav-count">{archivedProjects.length}</span>
          </button>
        </div>

        <div className="desk-nav-divider" />

        <div className="desk-nav-group">
          <button
            type="button"
            className="desk-nav-item"
            onClick={() => send({ type: 'ui/createFromMediaDialogRequested' })}
          >
            <span>From Media…</span>
            <span className="desk-kbd">⇧⌘N</span>
          </button>
          <button
            type="button"
            className="desk-nav-item"
            onClick={() => send({ type: 'ui/openFromDiskRequested' })}
          >
            <span>Open…</span>
            <span className="desk-kbd">⌘O</span>
          </button>
          <button
            type="button"
            className="desk-nav-item"
            onClick={() => send({ type: 'ui/importDotworkRequested' })}
          >
            <span>Import .dotwork…</span>
            <span className="desk-kbd">⌘I</span>
          </button>
        </div>

        {info ? (
          <div
            className="desk-engine-foot"
            title={`gRPC: ${info.grpcAddr}\nMCP: ${info.mcpUrl}\nVision: ${info.capabilities.vision.coremlAvailable ? 'CoreML' : info.capabilities.vision.provider}\nLLM: ${info.capabilities.designer.ready ? info.capabilities.designer.provider : 'Not configured'}`}
          >
            <span className="desk-live-dot" />
            <span>Local Engine</span>
            <span className="desk-engine-meta">
              {info.capabilities.vision.coremlAvailable ? 'CoreML' : 'Ready'}
            </span>
          </div>
        ) : null}
      </aside>

      <main className="desk-gallery-main">
        <div className="desk-gallery-top">
          <h1 className="desk-gallery-title">
            {navFilter === 'recents'
              ? 'Recents'
              : navFilter === 'local'
                ? 'Local Folder'
                : navFilter === 'archive'
                  ? 'Archive'
                  : 'Projects'}
          </h1>

          <div className="desk-gallery-controls">
            <div className="desk-search-wrap">
              <svg
                className="desk-search-icon"
                width="13"
                height="13"
                viewBox="0 0 16 16"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.5"
                strokeLinecap="round"
                aria-hidden="true"
              >
                <circle cx="7" cy="7" r="4.5" />
                <path d="m10.5 10.5 3 3" />
              </svg>
              <input
                type="search"
                className="desk-search"
                placeholder="Search"
                value={search}
                onChange={(e) => send({ type: 'ui/searchChanged', query: e.target.value })}
              />
            </div>
            {navFilter === 'archive' ? (
              archivedProjects.length > 0 ? (
                <button
                  type="button"
                  className="desk-btn-danger-ghost"
                  onClick={() => send({ type: 'ui/emptyArchiveRequested' })}
                >
                  Empty Archive
                </button>
              ) : null
            ) : (
              <>
                {(info?.appStarters ?? []).map((starter) => (
                  <button
                    key={starter.id}
                    type="button"
                    className="desk-btn-ghost"
                    title={starter.description}
                    data-testid={`gallery-starter-${starter.id}`}
                    onClick={() =>
                      send({
                        type: 'ui/projectCreateRequested',
                        title: `${starter.categoryBadge} App ${projects.length + 1}`,
                        starter: starter.id,
                      })
                    }
                  >
                    <span>{starter.shortLabel}</span>
                  </button>
                ))}
                <button
                  type="button"
                  className="desk-btn-primary"
                  onClick={() =>
                    send({
                      type: 'ui/projectCreateRequested',
                      title: `Untitled ${projects.length + 1}`,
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
                    strokeWidth="1.75"
                    strokeLinecap="round"
                    aria-hidden="true"
                  >
                    <path d="M6 2v8M2 6h8" />
                  </svg>
                  <span>New Project</span>
                </button>
              </>
            )}
          </div>
        </div>

        {filteredProjects.length === 0 ? (
          <div className="desk-empty-gallery">
            {navFilter === 'archive'
              ? 'No archived projects. Right-click any project to archive it.'
              : 'No matching projects.'}
          </div>
        ) : (
          <div className="dw-home-grid">
            {filteredProjects.map((proj) => {
              const isOpen = tabs.some((t) => t.path === proj.path);
              return (
                <button
                  key={proj.path}
                  type="button"
                  className={`dw-project-card${proj.isArchived ? ' archived' : ''}`}
                  onClick={() => {
                    if (!proj.isArchived) send({ type: 'ui/projectOpenRequested', path: proj.path });
                  }}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    const menuW = 210;
                    const menuH = proj.isArchived ? 148 : 184;
                    const x = Math.min(e.clientX, window.innerWidth - menuW - 12);
                    const y = Math.min(e.clientY, window.innerHeight - menuH - 12);
                    send({
                      type: 'ui/contextMenuOpened',
                      menu: { project: proj, x: Math.max(8, x), y: Math.max(8, y) },
                    });
                  }}
                >
                  <div className="dw-project-card-media">
                    {proj.previewDataUrl ? (
                      <img src={proj.previewDataUrl} alt={proj.title} />
                    ) : (
                      <div className="dw-project-card-placeholder" />
                    )}
                  </div>
                  <div className="dw-project-card-body">
                    <div className="desk-card-title-row">
                      <span className="dw-project-card-title">{proj.title}</span>
                      {isOpen ? <span className="desk-open-dot" title="Open in tab" /> : null}
                    </div>
                    <div className="dw-project-card-sub">{proj.displayDir}</div>
                  </div>
                </button>
              );
            })}
          </div>
        )}
      </main>
    </div>
  );
}
