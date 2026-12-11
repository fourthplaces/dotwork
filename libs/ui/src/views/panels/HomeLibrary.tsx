import { useState } from 'react';
import {
  FilterPillBtn,
  FilterPillGroup,
  HomeLibraryHead,
  HomeLibraryShell,
  ProjectCard,
} from '../../studio-ui.dotproj/pc/board-home.pc.tsx';
import { KitButton } from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import { IconPlus } from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';

export type HomeProjectCard = {
  id: string;
  title: string;
  collectionTitle: string;
  previewUrl: string | null;
  isSketchPreview?: boolean;
  engineBadge?: string;
};

export type HomeWorkspaceKind = string;

/** A `workspace.list` card: a Dotwork board, look, `.dotwork` bundle, or any registered engine project. */
export type HomeWorkspaceCard = {
  path: string;
  title: string;
  kind: HomeWorkspaceKind;
  /** Optional engine-supplied singular badge label (falls back to built-in or capitalized kind). */
  kindLabel?: string;
  /** Optional engine-supplied plural filter tab label. */
  pluralLabel?: string;
  subtitle: string;
  tags: string[];
  previewUrl: string | null;
};

const BUILTIN_KIND_META: Record<string, { label: string; plural: string }> = {
  board: { label: 'Board', plural: 'Boards' },
  look: { label: 'Look', plural: 'Looks' },
  dotwork: { label: 'Bundle', plural: 'Bundles' },
};

function formatKindLabel(kind: string, explicit?: string): string {
  if (explicit) return explicit;
  const builtin = BUILTIN_KIND_META[kind];
  if (builtin) return builtin.label;
  const tail = kind.includes('/') ? kind.split('/').pop() ?? kind : kind;
  return tail ? tail.charAt(0).toUpperCase() + tail.slice(1) : kind;
}

function formatKindPlural(kind: string, explicit?: string, singular?: string): string {
  if (explicit) return explicit;
  const builtin = BUILTIN_KIND_META[kind];
  if (builtin) return builtin.plural;
  const label = formatKindLabel(kind, singular);
  return label.endsWith('s') || label.endsWith('work') ? label : `${label}s`;
}

export function HomeLibrary(props: {
  projects: HomeProjectCard[];
  workspace?: HomeWorkspaceCard[];
  workspaceOpening?: string | null;
  onOpenProject: (id: string) => void;
  onOpenWorkspaceCard?: (card: HomeWorkspaceCard) => void;
  onNewProject: () => void;
}) {
  const [filter, setFilter] = useState<string>('all');
  const workspace = props.workspace ?? [];
  const dynamicFilters: Array<{ value: string; label: string }> = [{ value: 'all', label: 'All' }];
  const seenKinds = new Set<string>();
  for (const card of workspace) {
    if (!seenKinds.has(card.kind)) {
      seenKinds.add(card.kind);
      dynamicFilters.push({
        value: card.kind,
        label: formatKindPlural(card.kind, card.pluralLabel, card.kindLabel),
      });
    }
  }
  const activeFilter = filter === 'all' || seenKinds.has(filter) ? filter : 'all';
  const shown = activeFilter === 'all' ? workspace : workspace.filter((c) => c.kind === activeFilter);

  return (
    <HomeLibraryShell className="dw-home">
      <HomeLibraryHead
        title="Dotwork"
        actions={
          <KitButton
            tone="solid"
            size="md"
            icon={<IconPlus size="xs" />}
            root={{ onClick: props.onNewProject }}
          >
            New
          </KitButton>
        }
      />

      {workspace.length > 0 ? (
        <section className="dw-home-section" data-testid="workspace-gallery">
          <div className="dw-home-section-head">
            <h2 className="dw-home-section-title">Workspace</h2>
            <FilterPillGroup root={{ role: 'tablist', 'aria-label': 'Kinds' }}>
              {dynamicFilters.map((f) => (
                <FilterPillBtn
                  key={f.value}
                  active={activeFilter === f.value}
                  root={{
                    role: 'tab',
                    'aria-selected': activeFilter === f.value,
                    'data-testid': `gallery-filter-${f.value}`,
                    onClick: () => setFilter(f.value),
                  }}
                >
                  {f.label}
                </FilterPillBtn>
              ))}
            </FilterPillGroup>
          </div>
          <div className="dw-home-grid">
            {shown.map((c) => (
              <ProjectCard
                key={c.path}
                opening={props.workspaceOpening === c.path}
                root={{
                  'data-workspace-path': c.path,
                  'data-kind': c.kind,
                  title: c.path,
                  onClick: () => props.onOpenWorkspaceCard?.(c),
                }}
                media={
                  c.previewUrl ? (
                    <img
                      src={c.previewUrl}
                      alt={c.title}
                      loading="lazy"
                      style={{ width: '100%', height: '100%', objectFit: 'cover', display: 'block' }}
                    />
                  ) : (
                    <span className={`dw-ws-glyph dw-ws-glyph--${c.kind}`} aria-hidden="true" />
                  )
                }
                badge={<span className="dw-project-card-badge">{formatKindLabel(c.kind, c.kindLabel)}</span>}
                title={c.title}
                subtitle={c.subtitle}
                tags={
                  c.tags.length > 0 ? (
                    <>
                      {c.tags.map((t) => (
                        <span key={t} className="dw-ws-tag">
                          {t}
                        </span>
                      ))}
                    </>
                  ) : null
                }
              />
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
            <ProjectCard
              key={p.id}
              sketch={Boolean(p.isSketchPreview)}
              root={{
                'data-project-id': p.id,
                onClick: () => props.onOpenProject(p.id),
              }}
              media={
                p.previewUrl ? (
                  <img
                    src={p.previewUrl}
                    alt={p.title}
                    style={{
                      width: '100%',
                      height: '100%',
                      objectFit: p.isSketchPreview ? 'contain' : 'cover',
                      padding: p.isSketchPreview ? 6 : 0,
                      display: 'block',
                    }}
                  />
                ) : (
                  <span className="dw-project-card-placeholder" aria-hidden="true" />
                )
              }
              badge={p.engineBadge ? <span className="dw-project-card-badge">{p.engineBadge}</span> : null}
              title={p.title}
              subtitle={p.collectionTitle}
            />
          ))}
        </div>
      </section>
    </HomeLibraryShell>
  );
}
