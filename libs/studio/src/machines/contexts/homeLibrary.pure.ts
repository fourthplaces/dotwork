import {
  defineHomeLibraryPure,
  type HlFilterItem,
  type HlProjectCardView,
  type HlWorkspaceCardView,
} from './homeLibrary.gen.ts';

const BUILTIN_KIND_META: Readonly<Record<string, { readonly label: string; readonly plural: string }>> = Object.freeze({
  board: { label: 'Board', plural: 'Boards' },
  look: { label: 'Look', plural: 'Looks' },
  dotwork: { label: 'Bundle', plural: 'Bundles' },
});

function formatKindLabel(kind: string, explicit?: string): string {
  if (explicit) return explicit;
  const builtin = BUILTIN_KIND_META[kind];
  if (builtin) return builtin.label;
  const tail = kind.includes('/') ? (kind.split('/').pop() ?? kind) : kind;
  return tail ? tail.charAt(0).toUpperCase() + tail.slice(1) : kind;
}

function formatKindPlural(kind: string, explicit?: string, singular?: string): string {
  if (explicit) return explicit;
  const builtin = BUILTIN_KIND_META[kind];
  if (builtin) return builtin.plural;
  const label = formatKindLabel(kind, singular);
  return label.endsWith('s') || label.endsWith('work') ? label : `${label}s`;
}

export const homeLibraryPure = defineHomeLibraryPure({
  flow: {
    ready: {
      synced(_st, ev, data) {
        data.projects = ev.projects;
        data.workspace = ev.workspace;
        data.workspaceOpening = ev.workspaceOpening;
      },
      filterSelected(_st, ev, data) {
        data.activeFilter = ev.id || 'all';
      },
      workspaceOpened(_st, ev, next, data) {
        data.emitPath = ev.path;
        return next.stay();
      },
      projectOpened(_st, ev, next, data) {
        data.emitId = ev.id;
        return next.stay();
      },
      newProjectRequested(_st, _ev, next) {
        return next.stay();
      },
    },
  },
  views: {
    ui(_st, data) {
      const workspace = data.workspace;
      const seenKinds = new Set<string>();
      const rawFilters: Array<{ id: string; label: string }> = [{ id: 'all', label: 'All' }];
      for (const card of workspace) {
        if (!seenKinds.has(card.kind)) {
          seenKinds.add(card.kind);
          rawFilters.push({
            id: card.kind,
            label: formatKindPlural(card.kind, card.pluralLabel, card.kindLabel),
          });
        }
      }
      const effFilter =
        data.activeFilter === 'all' || seenKinds.has(data.activeFilter) ? data.activeFilter : 'all';
      const filters: HlFilterItem[] = rawFilters.map((f) => ({
        id: f.id,
        label: f.label,
        testId: `gallery-filter-${f.id}`,
        active: effFilter === f.id,
      }));
      const shown = effFilter === 'all' ? workspace : workspace.filter((c) => c.kind === effFilter);
      const workspaceCards: HlWorkspaceCardView[] = shown.map((c) => ({
        id: c.path,
        path: c.path,
        kind: c.kind,
        title: c.title,
        subtitle: c.subtitle,
        badgeLabel: formatKindLabel(c.kind, c.kindLabel),
        previewUrl: c.previewUrl ?? '',
        opening: data.workspaceOpening === c.path,
        hasPreview: Boolean(c.previewUrl),
        hasTags: c.tags.length > 0,
        tags: c.tags.map((t, idx) => ({ id: `${c.path}:tag:${idx}:${t}`, label: t })),
      }));
      const projectCards: HlProjectCardView[] = data.projects.map((p) => ({
        id: p.id,
        projectId: p.id,
        title: p.title,
        subtitle: p.collectionTitle,
        badgeLabel: p.engineBadge ?? '',
        previewUrl: p.previewUrl ?? '',
        sketch: Boolean(p.isSketchPreview),
        hasPreview: Boolean(p.previewUrl),
        hasBadge: Boolean(p.engineBadge),
      }));
      return {
        hasWorkspace: workspace.length > 0,
        filters,
        workspaceCards,
        projectCards,
      };
    },
  },
});
