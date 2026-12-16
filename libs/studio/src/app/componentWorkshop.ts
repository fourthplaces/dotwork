// Shared pure helpers for entering Component Workshop & naming variants across
// Stage, RightPanel, and LeftPanel (single canonical path, zero duplication).

import type { Box } from '@dotwork/stage-protocol';
import type { StudioRuntime } from '../studio/studioRuntime.ts';
import type { DotworkState } from './state.ts';
import type { ProjectSummary } from '../domains/workspace/state.ts';
import { buildComponentScopeFromParts, type EntityRow } from './selectors.ts';

export function normalizePcRelPath(raw?: string | null): string {
  return (raw ?? '').replace(/^\/+/, '').replace(/^pc\//, '');
}

export function toVariantIdentifier(raw?: string, existingCount = 0): string {
  const cleaned = (raw ?? '').trim().replace(/[^A-Za-z0-9_]+/g, ' ').trim();
  if (!cleaned) return `variant${existingCount + 1}`;
  const parts = cleaned.split(/\s+/);
  const camel = parts
    .map((w, idx) =>
      idx === 0 ? w[0]!.toLowerCase() + w.slice(1) : w[0]!.toUpperCase() + w.slice(1),
    )
    .join('');
  return /^[A-Za-z_]/.test(camel) ? camel : `v${camel}`;
}

export type EnterComponentWorkshopArgs = {
  componentName: string;
  componentSourceId?: string | null;
  componentFile?: string | null;
  returnEntityId?: string | null;
  activeVariants?: string[];
  activePcPath?: string | null;
  pcTree: DotworkState['session']['pcTree'];
  pcInterface: DotworkState['stage']['pcInterface'];
  entityRows: EntityRow[];
  project: ProjectSummary | null;
  stageRects: Record<string, Box>;
  studio: StudioRuntime;
  onSelectPcPage?: (path: string, focusComponent?: string, focusNodeId?: string) => void;
  fallbackSelectEntity?: boolean;
};

/**
 * Enter Component Workshop for `componentName` from any Studio entry point
 * (canvas double-click, canvas context menu, Left Sidebar, or Right Panel).
 * Returns `true` if navigation or Workshop entry succeeded.
 */
export function enterComponentWorkshop(args: EnterComponentWorkshopArgs): boolean {
  const {
    componentName,
    componentSourceId,
    componentFile,
    returnEntityId,
    activeVariants,
    activePcPath,
    pcTree,
    pcInterface,
    entityRows,
    project,
    stageRects,
    studio,
    onSelectPcPage,
    fallbackSelectEntity,
  } = args;

  const bareName = componentName.includes('.')
    ? componentName.slice(componentName.lastIndexOf('.') + 1)
    : componentName;
  const activeEntry = normalizePcRelPath(activePcPath ?? pcTree?.entry ?? pcInterface?.entry);
  const compIface =
    pcInterface?.components?.find((c) => c.name === componentName || c.name === bareName) ?? null;
  const rawFile = compIface?.file ?? componentFile ?? '';
  const targetFile = normalizePcRelPath(rawFile);

  if (targetFile && activeEntry && targetFile !== activeEntry && onSelectPcPage) {
    studio.actions.resetZoom();
    onSelectPcPage(rawFile, bareName);
    return true;
  }

  const built = buildComponentScopeFromParts(
    { pcTree, pcInterface, entityRows, project },
    bareName,
    {
      componentSourceId: componentSourceId ?? null,
      returnEntityId: returnEntityId ?? null,
      activeVariants,
    },
  );
  if (built) {
    studio.contexts.selection.in.componentScopeEntered({
      root: built.root ?? null,
      scope: built.scope,
    });
    const compBox = built.scope.componentVirtId ? stageRects[built.scope.componentVirtId] : null;
    if (compBox) {
      studio.actions.centerBox(compBox, false);
    }
    return true;
  }

  if (fallbackSelectEntity) {
    const compNode = pcTree?.nodes.find(
      (n) =>
        n.kind === 'component' &&
        ((componentSourceId && n.sourceId === componentSourceId) ||
          n.label === componentName ||
          n.label === bareName),
    );
    studio.actions.selectEntity(compNode?.virtId ?? componentSourceId ?? bareName);
    return true;
  }
  return false;
}
