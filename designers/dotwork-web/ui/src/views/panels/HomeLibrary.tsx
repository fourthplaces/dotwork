import { useState } from 'react';

export type HomeProjectCard = {
  id: string;
  title: string;
  collectionTitle: string;
  previewUrl: string | null;
  isSketchPreview?: boolean;
  engineBadge?: string;
};

export type HomeWorkspaceKind = 'board' | 'look' | 'dotwork' | 'brushwork' | 'skin';

/** A `workspace.list` card: a LayerThing board, look, `.dotwork`, Brushwork book or skin. */
export type HomeWorkspaceCard = {
  path: string;
  title: string;
  kind: HomeWorkspaceKind;
  subtitle: string;
  tags: string[];
  previewUrl: string | null;
};

const KIND_LABEL: Record<HomeWorkspaceKind, string> = {
  board: 'Board',
  look: 'Look',
  dotwork: 'Bundle',
  brushwork: 'Brushwork',
  skin: 'Skin',
};

const FILTERS: Array<{ value: 'all' | HomeWorkspaceKind; label: string }> = [
  { value: 'all', label: 'All' },
  { value: 'board', label: 'Boards' },
  { value: 'look', label: 'Looks' },
  { value: 'dotwork', label: 'Bundles' },
  { value: 'skin', label: 'Skins' },
  { value: 'brushwork', label: 'Brushwork' },
];

export function HomeLibrary(props: {
  projects: HomeProjectCard[];
  workspace?: HomeWorkspaceCard[];
  workspaceOpening?: string | null;
  onOpenProject: (id: string) => void;
  onOpenWorkspaceCard?: (card: HomeWorkspaceCard) => void;
  onNewProject: () => void;
}) {
  const [filter, setFilter] = useState<'all' | HomeWorkspaceKind>('all');
  const workspace = props.workspace ?? [];
  const kinds = new Set(workspace.map((c) => c.kind));
  const shown = filter === 'all' ? workspace : workspace.filter((c) => c.kind === filter);

  return (
    <div className="dw-home">
      <div className="dw-home-head">
        <h1 className="dw-home-title">Dotwork</h1>
        <button type="button" className="dw-pill-btn dw-pill-btn--primary" onClick={props.onNewProject}>
          + New
        </button>
      </div>

      {workspace.length > 0 ? (
        <section className="dw-home-section" data-testid="workspace-gallery">
          <div className="dw-home-section-head">
            <h2 className="dw-home-section-title">Workspace</h2>
            <div className="dw-seg" role="tablist" aria-label="Kinds">
              {FILTERS.filter((f) => f.value === 'all' || kinds.has(f.value)).map((f) => (
                <button
                  key={f.value}
                  type="button"
                  role="tab"
                  aria-selected={filter === f.value}
                  className={`dw-seg-btn${filter === f.value ? ' dw-seg-btn--active' : ''}`}
                  data-testid={`gallery-filter-${f.value}`}
                  onClick={() => setFilter(f.value)}
                >
                  {f.label}
                </button>
              ))}
            </div>
          </div>
          <div className="dw-home-grid">
            {shown.map((c) => (
              <button
                key={c.path}
                type="button"
                className={`dw-project-card${props.workspaceOpening === c.path ? ' dw-project-card--opening' : ''}`}
                data-workspace-path={c.path}
                data-kind={c.kind}
                title={c.path}
                onClick={() => props.onOpenWorkspaceCard?.(c)}
              >
                <div className="dw-project-card-media">
                  {c.previewUrl ? (
                    <img src={c.previewUrl} alt={c.title} loading="lazy" />
                  ) : (
                    <span className={`dw-ws-glyph dw-ws-glyph--${c.kind}`} aria-hidden="true" />
                  )}
                  <span className="dw-project-card-badge">{KIND_LABEL[c.kind]}</span>
                </div>
                <div className="dw-project-card-body">
                  <span className="dw-project-card-title">{c.title}</span>
                  <span className="dw-project-card-sub">{c.subtitle}</span>
                  {c.tags.length > 0 ? (
                    <span className="dw-ws-tags">
                      {c.tags.map((t) => (
                        <span key={t} className="dw-ws-tag">
                          {t}
                        </span>
                      ))}
                    </span>
                  ) : null}
                </div>
              </button>
            ))}
          </div>
        </section>
      ) : null}

      <section className="dw-home-section">
        {workspace.length > 0 ? (
          <div className="dw-home-section-head">
            <h2 className="dw-home-section-title">Studies</h2>
          </div>
        ) : null}
        <div className="dw-home-grid" data-testid="home-grid">
          {props.projects.map((p) => (
            <button
              key={p.id}
              type="button"
              className="dw-project-card"
              data-project-id={p.id}
              onClick={() => props.onOpenProject(p.id)}
            >
              <div className={`dw-project-card-media${p.isSketchPreview ? ' dw-project-card-media--sketch' : ''}`}>
                {p.previewUrl ? (
                  <img src={p.previewUrl} alt={p.title} loading="lazy" />
                ) : (
                  <span className="dw-project-card-placeholder" aria-hidden="true" />
                )}
                {p.engineBadge ? (
                  <span className="dw-project-card-badge">{p.engineBadge}</span>
                ) : null}
              </div>
              <div className="dw-project-card-body">
                <span className="dw-project-card-title">{p.title}</span>
                <span className="dw-project-card-sub">{p.collectionTitle}</span>
              </div>
            </button>
          ))}
        </div>
      </section>
    </div>
  );
}
