import type { LeftPcPageEntry, LeftPcSearchSymbol } from '@dotwork/ui';
import {
  defineFilesNavPure,
  type FilesNavFlowData,
  type FnRow,
} from './filesNav.gen.ts';

type FolderTreeNode = {
  kind: 'folder';
  name: string;
  fullPath: string;
  children: Array<FolderTreeNode | FileTreeNode>;
};

type FileTreeNode = {
  kind: 'file';
  name: string;
  entry: LeftPcPageEntry;
};

function buildFolderTree(entries: ReadonlyArray<LeftPcPageEntry>): Array<FolderTreeNode | FileTreeNode> {
  const root: FolderTreeNode = { kind: 'folder', name: '', fullPath: '', children: [] };
  for (const entry of entries) {
    const clean = entry.path.replace(/^\/+/, '').replace(/^pc\//, '');
    const parts = clean.split('/').filter(Boolean);
    if (parts.length === 0) continue;
    let cursor = root;
    for (let i = 0; i < parts.length - 1; i++) {
      const seg = parts[i]!;
      const fullPath = parts.slice(0, i + 1).join('/');
      let folder = cursor.children.find(
        (c): c is FolderTreeNode => c.kind === 'folder' && c.name === seg,
      );
      if (!folder) {
        folder = { kind: 'folder', name: seg, fullPath, children: [] };
        cursor.children.push(folder);
      }
      cursor = folder;
    }
    cursor.children.push({ kind: 'file', name: parts[parts.length - 1]!, entry });
  }
  const sortNodes = (nodes: Array<FolderTreeNode | FileTreeNode>) => {
    nodes.sort((a, b) => {
      if (a.kind !== b.kind) return a.kind === 'folder' ? -1 : 1;
      return a.name.localeCompare(b.name);
    });
    for (const n of nodes) {
      if (n.kind === 'folder') sortNodes(n.children);
    }
  };
  sortNodes(root.children);
  return root.children;
}

function fuzzyScore(needle: string, haystack: string): number {
  const q = needle.toLowerCase();
  const h = haystack.toLowerCase();
  if (!q) return 0;
  if (h === q) return 100;
  if (h.startsWith(q)) return 85;
  const idx = h.indexOf(q);
  if (idx >= 0) return 65 - Math.min(idx, 20);
  let qi = 0;
  for (let i = 0; i < h.length && qi < q.length; i++) {
    if (h[i] === q[qi]) qi++;
  }
  return qi === q.length ? 30 : 0;
}

interface SearchHit {
  id: string;
  item: LeftPcSearchSymbol;
}

function computeSearchHits(data: FilesNavFlowData): SearchHit[] {
  const q = data.query.trim();
  if (!q) return [];
  const pool: LeftPcSearchSymbol[] = [
    ...data.entries.map((e) => ({
      kind: (e.target === 'any' ? 'token' : 'file') as LeftPcSearchSymbol['kind'],
      name: e.path.split('/').pop() ?? e.path,
      path: e.path,
      target: e.target,
    })),
    ...data.symbols,
  ];
  return pool
    .map((item) => ({
      item,
      score: Math.max(fuzzyScore(q, item.name), fuzzyScore(q, item.path) - 5),
    }))
    .filter((x) => x.score > 0)
    .sort((a, b) => b.score - a.score || a.item.name.localeCompare(b.item.name))
    .slice(0, 32)
    .map((x, idx) => ({
      id: `sym:${x.item.kind}:${x.item.path}:${x.item.name}:${idx}`,
      item: x.item,
    }));
}

function emitAction(
  data: FilesNavFlowData,
  kind: FilesNavFlowData['actionKind'],
  patch: {
    path?: string;
    targetPath?: string;
    focusComponent?: string | null;
    mixinName?: string | null;
    deletePolicy?: FilesNavFlowData['actionDeletePolicy'];
  } = {},
) {
  data.actionSeq += 1;
  data.actionKind = kind;
  data.actionPath = patch.path ?? '';
  data.actionTargetPath = patch.targetPath ?? '';
  data.actionFocusComponent = patch.focusComponent ?? null;
  data.actionMixinName = patch.mixinName ?? null;
  data.actionDeletePolicy = patch.deletePolicy ?? 'refuseIfUsed';
}

function emitSymbolSelect(data: FilesNavFlowData, sym: LeftPcSearchSymbol) {
  if (sym.kind === 'mixin') {
    emitAction(data, 'selectMixin', { path: sym.path, mixinName: sym.name });
  } else if (sym.kind === 'component') {
    emitAction(data, 'selectFile', { path: sym.path, focusComponent: sym.name });
  } else {
    emitAction(data, 'selectFile', { path: sym.path });
  }
}

export const filesNavPure = defineFilesNavPure({
  flow: {
    ready: {
      synced(_st, ev, data) {
        data.entries = [...ev.entries];
        data.activePath = ev.activePath;
        data.symbols = [...ev.symbols];
        data.embedded = ev.embedded;
        data.canCreate = ev.canCreate;
        data.canRename = ev.canRename;
        data.canDelete = ev.canDelete;
      },
      queryChanged(_st, ev, data) {
        data.query = ev.value;
        data.preselectedSymbolId = '';
      },
      searchActivated(_st, _ev, data) {
        const hits = computeSearchHits(data);
        if (hits.length === 0) return;
        const selected = hits.find((h) => h.id === data.preselectedSymbolId) ?? hits[0]!;
        emitSymbolSelect(data, selected.item);
      },
      queryCleared(_st, _ev, data) {
        data.query = '';
        data.preselectedSymbolId = '';
      },
      movedNext(_st, _ev, data) {
        const hits = computeSearchHits(data);
        if (hits.length === 0) return;
        const idx = hits.findIndex((h) => h.id === data.preselectedSymbolId);
        const nextIdx = idx < 0 ? 0 : (idx + 1) % hits.length;
        data.preselectedSymbolId = hits[nextIdx]!.id;
      },
      movedPrev(_st, _ev, data) {
        const hits = computeSearchHits(data);
        if (hits.length === 0) return;
        const idx = hits.findIndex((h) => h.id === data.preselectedSymbolId);
        const prevIdx = idx < 0 ? hits.length - 1 : (idx - 1 + hits.length) % hits.length;
        data.preselectedSymbolId = hits[prevIdx]!.id;
      },
      toggleFolder(_st, ev, data) {
        const key = ev.id.replace(/^dir:/, '');
        data.collapsedFolders = {
          ...data.collapsedFolders,
          [key]: !data.collapsedFolders[key],
        };
      },
      selectFile(_st, ev, data) {
        emitAction(data, 'selectFile', { path: ev.id });
      },
      selectSymbol(_st, ev, data) {
        const hits = computeSearchHits(data);
        const found = hits.find((h) => h.id === ev.id);
        if (found) emitSymbolSelect(data, found.item);
      },
      hoverSymbol(_st, ev, data) {
        data.preselectedSymbolId = ev.id;
      },
      startCreate(_st, _ev, data) {
        if (!data.canCreate) return;
        data.creating = !data.creating;
        data.newFileDraft = '';
      },
      newFileDraftChanged(_st, ev, data) {
        data.newFileDraft = ev.value;
      },
      newFileSubmitted(_st, ev, data) {
        const raw = (ev.value || data.newFileDraft).trim().replace(/^\/+/, '').replace(/^pc\//, '');
        data.creating = false;
        data.newFileDraft = '';
        if (!raw || !data.canCreate) return;
        const normalized = raw.endsWith('.pc') ? raw : `${raw}.pc`;
        emitAction(data, 'createFile', { path: normalized });
      },
      createCancelled(_st, _ev, data) {
        data.creating = false;
        data.newFileDraft = '';
      },
      startRename(_st, ev, data) {
        if (!data.canRename) return;
        data.renamingPath = ev.id;
        data.renameDraft = ev.id.replace(/^\/+/, '').replace(/^pc\//, '');
      },
      renameDraftChanged(_st, ev, data) {
        data.renameDraft = ev.value;
      },
      renameSubmitted(_st, ev, data) {
        const fromFile = data.renamingPath || ev.id;
        const raw = (ev.value || data.renameDraft).trim().replace(/^\/+/, '').replace(/^pc\//, '');
        data.renamingPath = '';
        data.renameDraft = '';
        if (!fromFile || !raw || !data.canRename) return;
        const toFile = raw.endsWith('.pc') ? raw : `${raw}.pc`;
        if (toFile === fromFile || `pc/${toFile}` === fromFile) return;
        emitAction(data, 'renameFile', { path: fromFile, targetPath: toFile });
      },
      renameCancelled(_st, _ev, data) {
        data.renamingPath = '';
        data.renameDraft = '';
      },
      requestDelete(_st, ev, data) {
        if (!data.canDelete) return;
        emitAction(data, 'deleteFile', { path: ev.id, deletePolicy: 'refuseIfUsed' });
      },
      refactorPreviewResolved(_st, ev, data) {
        data.refactorKind = ev.kind;
        data.refactorFrom = ev.fromFile;
        data.refactorTo = ev.toFile;
        data.refactorImpact = ev.impactCount;
        data.refactorAffected = ev.affectedFiles;
        data.refactorError = ev.error;
      },
      confirmRefactorPrimary(_st, _ev, data) {
        if (data.refactorKind === 'rename') {
          const fromFile = data.refactorFrom;
          const toFile = data.refactorTo;
          data.refactorKind = 'none';
          emitAction(data, 'renameFile', { path: fromFile, targetPath: toFile });
        } else if (data.refactorKind === 'delete') {
          const file = data.refactorFrom;
          data.refactorKind = 'none';
          emitAction(data, 'deleteFile', { path: file, deletePolicy: 'detachAndInline' });
        }
      },
      confirmRefactorCascade(_st, _ev, data) {
        if (data.refactorKind !== 'delete') return;
        const file = data.refactorFrom;
        data.refactorKind = 'none';
        emitAction(data, 'deleteFile', { path: file, deletePolicy: 'cascadeDelete' });
      },
      cancelRefactor(_st, _ev, data) {
        data.refactorKind = 'none';
        data.refactorError = null;
      },
    },
  },
  views: {
    ui(_st, data) {
      const hasRefactor = data.refactorKind !== 'none';
      const isDelete = data.refactorKind === 'delete';
      const isError = Boolean(data.refactorError);
      const refactorTitle = isError
        ? 'Refactor blocked'
        : isDelete
          ? `Delete ${data.refactorFrom}?`
          : `Rename to ${data.refactorTo}?`;
      const refactorSummary =
        data.refactorError ||
        `Affects ${data.refactorImpact} reference${data.refactorImpact === 1 ? '' : 's'} across ${data.refactorAffected} file${data.refactorAffected === 1 ? '' : 's'}.`;
      return {
        fileCountLabel: String(data.entries.length),
        canCreate: data.canCreate,
        hasQuery: data.query.trim().length > 0,
        embedded: data.embedded,
        creating: data.creating,
        hasRefactor,
        refactorTitle,
        refactorSummary,
        refactorPrimaryLabel: isDelete ? 'Detach & inline' : 'Update imports',
        refactorIsDelete: isDelete && !isError,
        refactorIsError: isError,
      };
    },
    draft(_st, data) {
      return {
        query: data.query,
        newFileDraft: data.newFileDraft,
      };
    },
    tree(_st, data) {
      const rows: FnRow[] = [];
      const q = data.query.trim();
      if (q) {
        const hits = computeSearchHits(data);
        const activeId = hits.some((h) => h.id === data.preselectedSymbolId)
          ? data.preselectedSymbolId
          : hits[0]?.id ?? '';
        for (const h of hits) {
          const isAct = h.id === activeId;
          rows.push({
            id: h.id,
            kind: { kind: 'symbol' },
            name: h.item.name,
            depthPx: '8px',
            targetBadge: '',
            pathLabel: h.item.path.replace(/^\/+/, '').replace(/^pc\//, ''),
            kindLabel: h.item.kind,
            draft: '',
            expanded: false,
            active: isAct,
            activeAttr: isAct ? 'true' : 'false',
            hasBadge: false,
            canRename: false,
            canDelete: false,
            isComponent: h.item.kind === 'component' || h.item.kind === 'mixin',
            isToken: h.item.kind === 'token',
          });
        }
        return { rows };
      }

      const distinctTargets = new Set(
        data.entries.map((e) => e.target).filter((t) => Boolean(t) && t !== 'any'),
      );
      const showTargets = distinctTargets.size > 1;
      const tree = buildFolderTree(data.entries);

      const walk = (nodes: Array<FolderTreeNode | FileTreeNode>, depth: number) => {
        const padPx = `${8 + depth * 14}px`;
        for (const n of nodes) {
          if (n.kind === 'folder') {
            const expanded = !data.collapsedFolders[n.fullPath];
            rows.push({
              id: `dir:${n.fullPath}`,
              kind: { kind: 'folder' },
              name: n.name,
              depthPx: padPx,
              targetBadge: '',
              pathLabel: '',
              kindLabel: '',
              draft: '',
              expanded,
              active: false,
              activeAttr: 'false',
              hasBadge: false,
              canRename: false,
              canDelete: false,
              isComponent: false,
              isToken: false,
            });
            if (expanded) walk(n.children, depth + 1);
          } else {
            const entry = n.entry;
            if (data.renamingPath === entry.path) {
              rows.push({
                id: entry.path,
                kind: { kind: 'renaming' },
                name: n.name,
                depthPx: padPx,
                targetBadge: '',
                pathLabel: '',
                kindLabel: '',
                draft: data.renameDraft,
                expanded: false,
                active: true,
                activeAttr: 'true',
                hasBadge: false,
                canRename: false,
                canDelete: false,
                isComponent: false,
                isToken: false,
              });
            } else {
              const isAct = entry.path === data.activePath || (!data.activePath && entry.active);
              const badge = showTargets && entry.target && entry.target !== 'any' ? entry.target : '';
              rows.push({
                id: entry.path,
                kind: { kind: 'file' },
                name: n.name.replace(/\.pc$/i, ''),
                depthPx: padPx,
                targetBadge: badge,
                pathLabel: '',
                kindLabel: '',
                draft: '',
                expanded: false,
                active: isAct,
                activeAttr: isAct ? 'true' : 'false',
                hasBadge: Boolean(badge),
                canRename: data.canRename,
                canDelete: data.canDelete,
                isComponent: false,
                isToken: false,
              });
            }
          }
        }
      };

      walk(tree, 0);
      return { rows };
    },
    action(_st, d) {
      return {
        seq: d.actionSeq,
        kind: d.actionKind,
        path: d.actionPath,
        targetPath: d.actionTargetPath,
        focusComponent: d.actionFocusComponent,
        mixinName: d.actionMixinName,
        deletePolicy: d.actionDeletePolicy,
      };
    },
  },
});
