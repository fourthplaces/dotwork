import type { LeftPcPageEntry, LeftPcSearchSymbol } from '@dotwork/ui/models';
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

function normalizeFileKey(raw: string): string {
  return raw.trim().replace(/^\/+/, '').replace(/^pc\//, '');
}

function buildFolderTree(entries: ReadonlyArray<LeftPcPageEntry>): Array<FolderTreeNode | FileTreeNode> {
  const root: FolderTreeNode = { kind: 'folder', name: '', fullPath: '', children: [] };
  for (const entry of entries) {
    const clean = normalizeFileKey(entry.path);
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

function groupSymbolsByFile(symbols: ReadonlyArray<LeftPcSearchSymbol>): Map<string, LeftPcSearchSymbol[]> {
  const map = new Map<string, LeftPcSearchSymbol[]>();
  for (const sym of symbols) {
    if (sym.kind === 'file') continue;
    const key = normalizeFileKey(sym.path);
    let list = map.get(key);
    if (!list) {
      list = [];
      map.set(key, list);
    }
    if (list.length < 40) list.push(sym);
  }
  return map;
}

function normalizePcPath(raw: string): string {
  const clean = raw.trim().replace(/^\/+/, '');
  if (!clean) return '';
  return clean.endsWith('.pc') ? clean : `${clean}.pc`;
}

function hasEntryPath(entries: ReadonlyArray<LeftPcPageEntry>, path: string): boolean {
  return entries.some((e) => e.path === path);
}

function canDeletePath(data: FilesNavFlowData, path: string): boolean {
  return Boolean(data.canDelete && data.entries.length > 1 && hasEntryPath(data.entries, path));
}

function canRenamePath(data: FilesNavFlowData, path: string): boolean {
  return Boolean(data.canRename && hasEntryPath(data.entries, path));
}

function applySynced(
  ev: {
    readonly entries: ReadonlyArray<LeftPcPageEntry>;
    readonly activePath: string | null;
    readonly symbols: ReadonlyArray<LeftPcSearchSymbol>;
    readonly embedded: boolean;
    readonly canCreate: boolean;
    readonly canRename: boolean;
    readonly canDelete: boolean;
  },
  data: FilesNavFlowData,
) {
  data.entries = ev.entries;
  data.activePath = ev.activePath;
  data.symbols = ev.symbols;
  data.embedded = ev.embedded;
  data.canCreate = ev.canCreate;
  data.canRename = ev.canRename;
  data.canDelete = ev.canDelete;
}

function stageSymbolSelection(item: LeftPcSearchSymbol | null, data: FilesNavFlowData) {
  if (!item) {
    data.emitPath = '';
    data.emitFocusComponent = null;
    data.emitMixinName = null;
    return;
  }
  data.emitPath = item.path;
  if (item.kind === 'mixin') {
    data.emitFocusComponent = null;
    data.emitMixinName = item.name;
  } else {
    data.emitFocusComponent = item.kind === 'component' ? item.name : null;
    data.emitMixinName = null;
  }
}

function beginDeleteRequest<TAwait, TFallback>(
  file: string,
  data: FilesNavFlowData,
  onAwait: (fields: { readonly reqId: number; readonly fromFile: string }) => TAwait,
  onReject: () => TFallback,
): TAwait | TFallback {
  if (!canDeletePath(data, file)) {
    data.emitPath = '';
    return onReject();
  }
  const reqId = (data.nextRefactorReqId += 1);
  data.emitReqId = reqId;
  data.emitPath = file;
  return onAwait({ reqId, fromFile: file });
}

export const filesNavPure = defineFilesNavPure({
  flow: {
    browsing: {
      synced(_st, ev, data) {
        applySynced(ev, data);
      },
      focusSearchRequested(_st, _ev, data) {
        data.focusSearchSeq += 1;
      },
      queryChanged(_st, ev, data) {
        data.query = ev.value;
        const hits = computeSearchHits(data);
        data.preselectedSymbolId = hits[0]?.id ?? '';
      },
      searchActivated(_st, _ev, next, data) {
        const hits = computeSearchHits(data);
        const chosen = hits.find((h) => h.id === data.preselectedSymbolId) ?? hits[0];
        stageSymbolSelection(chosen?.item ?? null, data);
        if (chosen) {
          data.query = '';
          data.preselectedSymbolId = '';
        }
        return next.stay();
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
        data.preselectedSymbolId = hits[nextIdx]?.id ?? '';
      },
      movedPrev(_st, _ev, data) {
        const hits = computeSearchHits(data);
        if (hits.length === 0) return;
        const idx = hits.findIndex((h) => h.id === data.preselectedSymbolId);
        const prevIdx = idx < 0 ? hits.length - 1 : (idx - 1 + hits.length) % hits.length;
        data.preselectedSymbolId = hits[prevIdx]?.id ?? '';
      },
      toggleFolder(_st, ev, data) {
        const key = ev.id.startsWith('dir:') ? ev.id.slice(4) : ev.id;
        const nextMap = { ...data.collapsedFolders };
        nextMap[key] = !nextMap[key];
        data.collapsedFolders = nextMap;
      },
      toggleFileOutline(_st, ev, data) {
        const nextMap = { ...data.expandedFiles };
        nextMap[ev.id] = !nextMap[ev.id];
        data.expandedFiles = nextMap;
      },
      selectFile(_st, ev, next, data) {
        data.emitPath = ev.id;
        return next.stay();
      },
      selectOutlineSymbol(_st, ev, next, data) {
        const hit =
          data.symbols.find((s) => `out:${normalizeFileKey(s.path)}:${s.kind}:${s.name}` === ev.id) ??
          null;
        stageSymbolSelection(hit, data);
        return next.stay();
      },
      selectSymbol(_st, ev, next, data) {
        const hits = computeSearchHits(data);
        const hit = hits.find((h) => h.id === ev.id);
        stageSymbolSelection(hit?.item ?? null, data);
        if (hit) {
          data.query = '';
          data.preselectedSymbolId = '';
        }
        return next.stay();
      },
      hoverSymbol(_st, ev, data) {
        data.preselectedSymbolId = ev.id;
      },
      startCreate(_st, _ev, next) {
        return next.creating({ draft: '' });
      },
      startRename(_st, ev, next) {
        return next.renaming({ path: ev.id, draft: ev.id });
      },
      requestDelete(_st, ev, next, data) {
        return beginDeleteRequest(ev.id, data, next.awaitingDeletePreview, next.stay);
      },
    },

    creating: {
      synced(_st, ev, data) {
        applySynced(ev, data);
      },
      focusSearchRequested(_st, _ev, next, data) {
        data.focusSearchSeq += 1;
        return next.browsing();
      },
      newFileDraftChanged(_st, ev, next) {
        return next.creating({ draft: ev.value });
      },
      newFileSubmitted(st, ev, next, data) {
        const rel = normalizePcPath(ev.value || st.draft);
        data.emitPath = rel;
        return next.browsing();
      },
      createCancelled(_st, _ev, next) {
        return next.browsing();
      },
      selectFile(_st, ev, next, data) {
        data.emitPath = ev.id;
        return next.browsing();
      },
    },

    renaming: {
      synced(_st, ev, data) {
        applySynced(ev, data);
      },
      focusSearchRequested(_st, _ev, next, data) {
        data.focusSearchSeq += 1;
        return next.browsing();
      },
      renameDraftChanged(st, ev, next) {
        return next.renaming({ path: st.path, draft: ev.value });
      },
      renameSubmitted(st, ev, next, data) {
        const fromFile = st.path || ev.id;
        const toFile = normalizePcPath(ev.value || st.draft);
        if (fromFile && toFile && toFile !== fromFile && canRenamePath(data, fromFile)) {
          const reqId = (data.nextRefactorReqId += 1);
          data.emitReqId = reqId;
          data.emitPath = fromFile;
          data.emitTargetPath = toFile;
          return next.awaitingRenamePreview({ reqId, fromFile, toFile });
        }
        data.emitPath = '';
        data.emitTargetPath = '';
        return next.browsing();
      },
      renameCancelled(_st, _ev, next) {
        return next.browsing();
      },
      selectFile(_st, ev, next, data) {
        data.emitPath = ev.id;
        return next.browsing();
      },
    },

    awaitingRenamePreview: {
      synced(st, ev, next, data) {
        applySynced(ev, data);
        if (!canRenamePath(data, st.fromFile)) return next.browsing();
        return next.awaitingRenamePreview({
          reqId: st.reqId,
          fromFile: st.fromFile,
          toFile: st.toFile,
        });
      },
      focusSearchRequested(_st, _ev, next, data) {
        data.focusSearchSeq += 1;
        return next.browsing();
      },
      queryChanged(_st, ev, next, data) {
        data.query = ev.value;
        const hits = computeSearchHits(data);
        data.preselectedSymbolId = hits[0]?.id ?? '';
        return next.browsing();
      },
      toggleFolder(_st, ev, next, data) {
        const key = ev.id.startsWith('dir:') ? ev.id.slice(4) : ev.id;
        const nextMap = { ...data.collapsedFolders };
        nextMap[key] = !nextMap[key];
        data.collapsedFolders = nextMap;
        return next.browsing();
      },
      toggleFileOutline(_st, ev, next, data) {
        const nextMap = { ...data.expandedFiles };
        nextMap[ev.id] = !nextMap[ev.id];
        data.expandedFiles = nextMap;
        return next.browsing();
      },
      selectFile(_st, ev, next, data) {
        data.emitPath = ev.id;
        return next.browsing();
      },
      selectOutlineSymbol(_st, ev, next, data) {
        const hit =
          data.symbols.find((s) => `out:${normalizeFileKey(s.path)}:${s.kind}:${s.name}` === ev.id) ??
          null;
        stageSymbolSelection(hit, data);
        return next.browsing();
      },
      startCreate(_st, _ev, next) {
        return next.creating({ draft: '' });
      },
      startRename(_st, ev, next) {
        return next.renaming({ path: ev.id, draft: ev.id });
      },
      requestDelete(_st, ev, next, data) {
        return beginDeleteRequest(ev.id, data, next.awaitingDeletePreview, next.browsing);
      },
      cancelRefactor(_st, _ev, next) {
        return next.browsing();
      },
      refactorPreviewResolved(st, ev, next, data) {
        if (ev.reqId !== st.reqId) return next.stay();
        const errMsg = ev.error?.trim() ?? '';
        if (!ev.ok || errMsg.length > 0) {
          return next.refactorBlocked({
            fromFile: st.fromFile,
            error: errMsg || 'Rename preview failed; rename aborted.',
          });
        }
        if (!canRenamePath(data, st.fromFile)) {
          return next.refactorBlocked({
            fromFile: st.fromFile,
            error: 'File is no longer available to rename.',
          });
        }
        if (ev.impactCount > 0 || ev.affectedFiles > 1) {
          return next.confirmingRename({
            fromFile: st.fromFile,
            toFile: st.toFile,
            impactCount: ev.impactCount,
            affectedFiles: ev.affectedFiles,
          });
        }
        const commitReqId = (data.nextRefactorReqId += 1);
        data.emitReqId = commitReqId;
        data.emitRefactorKind = 'rename';
        data.emitPath = st.fromFile;
        data.emitTargetPath = st.toFile;
        data.emitDeletePolicy = 'refuseIfUsed';
        return next.committing({
          reqId: commitReqId,
          kind: 'rename',
          fromFile: st.fromFile,
          toFile: st.toFile,
        });
      },
    },

    awaitingDeletePreview: {
      synced(st, ev, next, data) {
        applySynced(ev, data);
        if (!canDeletePath(data, st.fromFile)) return next.browsing();
        return next.awaitingDeletePreview({
          reqId: st.reqId,
          fromFile: st.fromFile,
        });
      },
      focusSearchRequested(_st, _ev, next, data) {
        data.focusSearchSeq += 1;
        return next.browsing();
      },
      queryChanged(_st, ev, next, data) {
        data.query = ev.value;
        const hits = computeSearchHits(data);
        data.preselectedSymbolId = hits[0]?.id ?? '';
        return next.browsing();
      },
      toggleFolder(_st, ev, next, data) {
        const key = ev.id.startsWith('dir:') ? ev.id.slice(4) : ev.id;
        const nextMap = { ...data.collapsedFolders };
        nextMap[key] = !nextMap[key];
        data.collapsedFolders = nextMap;
        return next.browsing();
      },
      toggleFileOutline(_st, ev, next, data) {
        const nextMap = { ...data.expandedFiles };
        nextMap[ev.id] = !nextMap[ev.id];
        data.expandedFiles = nextMap;
        return next.browsing();
      },
      selectFile(_st, ev, next, data) {
        data.emitPath = ev.id;
        return next.browsing();
      },
      selectOutlineSymbol(_st, ev, next, data) {
        const hit =
          data.symbols.find((s) => `out:${normalizeFileKey(s.path)}:${s.kind}:${s.name}` === ev.id) ??
          null;
        stageSymbolSelection(hit, data);
        return next.browsing();
      },
      startCreate(_st, _ev, next) {
        return next.creating({ draft: '' });
      },
      startRename(_st, ev, next) {
        return next.renaming({ path: ev.id, draft: ev.id });
      },
      requestDelete(_st, ev, next, data) {
        return beginDeleteRequest(ev.id, data, next.awaitingDeletePreview, next.browsing);
      },
      cancelRefactor(_st, _ev, next) {
        return next.browsing();
      },
      refactorPreviewResolved(st, ev, next, data) {
        if (ev.reqId !== st.reqId) return next.stay();
        const errMsg = ev.error?.trim() ?? '';
        if (!ev.ok || errMsg.length > 0) {
          return next.refactorBlocked({
            fromFile: st.fromFile,
            error: errMsg || 'Delete preview failed; deletion aborted.',
          });
        }
        if (!canDeletePath(data, st.fromFile)) {
          return next.refactorBlocked({
            fromFile: st.fromFile,
            error: 'Cannot delete the last remaining file in the workspace.',
          });
        }
        if (ev.impactCount > 0) {
          return next.confirmingDelete({
            fromFile: st.fromFile,
            impactCount: ev.impactCount,
            affectedFiles: ev.affectedFiles,
          });
        }
        const commitReqId = (data.nextRefactorReqId += 1);
        data.emitReqId = commitReqId;
        data.emitRefactorKind = 'delete';
        data.emitPath = st.fromFile;
        data.emitTargetPath = '';
        data.emitDeletePolicy = 'refuseIfUsed';
        return next.committing({
          reqId: commitReqId,
          kind: 'delete',
          fromFile: st.fromFile,
          toFile: '',
        });
      },
    },

    confirmingRename: {
      synced(st, ev, next, data) {
        applySynced(ev, data);
        if (!canRenamePath(data, st.fromFile)) return next.browsing();
        return next.confirmingRename({
          fromFile: st.fromFile,
          toFile: st.toFile,
          impactCount: st.impactCount,
          affectedFiles: st.affectedFiles,
        });
      },
      focusSearchRequested(_st, _ev, next, data) {
        data.focusSearchSeq += 1;
        return next.browsing();
      },
      confirmRefactorPrimary(st, _ev, next, data) {
        if (!canRenamePath(data, st.fromFile)) {
          return next.refactorBlocked({
            fromFile: st.fromFile,
            error: 'File is no longer available to rename.',
          });
        }
        const commitReqId = (data.nextRefactorReqId += 1);
        data.emitReqId = commitReqId;
        data.emitRefactorKind = 'rename';
        data.emitPath = st.fromFile;
        data.emitTargetPath = st.toFile;
        data.emitDeletePolicy = 'refuseIfUsed';
        return next.committing({
          reqId: commitReqId,
          kind: 'rename',
          fromFile: st.fromFile,
          toFile: st.toFile,
        });
      },
      cancelRefactor(_st, _ev, next) {
        return next.browsing();
      },
    },

    confirmingDelete: {
      synced(st, ev, next, data) {
        applySynced(ev, data);
        if (!canDeletePath(data, st.fromFile)) return next.browsing();
        return next.confirmingDelete({
          fromFile: st.fromFile,
          impactCount: st.impactCount,
          affectedFiles: st.affectedFiles,
        });
      },
      focusSearchRequested(_st, _ev, next, data) {
        data.focusSearchSeq += 1;
        return next.browsing();
      },
      confirmRefactorPrimary(st, _ev, next, data) {
        if (!canDeletePath(data, st.fromFile)) {
          return next.refactorBlocked({
            fromFile: st.fromFile,
            error: 'Cannot delete the last remaining file in the workspace.',
          });
        }
        const commitReqId = (data.nextRefactorReqId += 1);
        data.emitReqId = commitReqId;
        data.emitRefactorKind = 'delete';
        data.emitPath = st.fromFile;
        data.emitTargetPath = '';
        data.emitDeletePolicy = 'detachAndInline';
        return next.committing({
          reqId: commitReqId,
          kind: 'delete',
          fromFile: st.fromFile,
          toFile: '',
        });
      },
      confirmRefactorCascade(st, _ev, next, data) {
        if (!canDeletePath(data, st.fromFile)) {
          return next.refactorBlocked({
            fromFile: st.fromFile,
            error: 'Cannot delete the last remaining file in the workspace.',
          });
        }
        const commitReqId = (data.nextRefactorReqId += 1);
        data.emitReqId = commitReqId;
        data.emitRefactorKind = 'delete';
        data.emitPath = st.fromFile;
        data.emitTargetPath = '';
        data.emitDeletePolicy = 'cascadeDelete';
        return next.committing({
          reqId: commitReqId,
          kind: 'delete',
          fromFile: st.fromFile,
          toFile: '',
        });
      },
      cancelRefactor(_st, _ev, next) {
        return next.browsing();
      },
    },

    committing: {
      synced(_st, ev, data) {
        applySynced(ev, data);
      },
      refactorCommitResolved(st, ev, next, data) {
        if (ev.reqId !== st.reqId) return next.stay();
        const errMsg = ev.error?.trim() ?? '';
        if (!ev.ok || errMsg.length > 0) {
          return next.refactorBlocked({
            fromFile: st.fromFile,
            error: errMsg || 'Refactor failed.',
          });
        }
        data.emitPath =
          st.kind === 'rename' && data.activePath === st.fromFile && st.toFile ? st.toFile : '';
        return next.browsing();
      },
      cancelRefactor(_st, _ev, next) {
        return next.browsing();
      },
    },

    refactorBlocked: {
      synced(_st, ev, data) {
        applySynced(ev, data);
      },
      focusSearchRequested(_st, _ev, next, data) {
        data.focusSearchSeq += 1;
        return next.browsing();
      },
      startCreate(_st, _ev, next) {
        return next.creating({ draft: '' });
      },
      startRename(_st, ev, next) {
        return next.renaming({ path: ev.id, draft: ev.id });
      },
      requestDelete(_st, ev, next, data) {
        return beginDeleteRequest(ev.id, data, next.awaitingDeletePreview, next.browsing);
      },
      cancelRefactor(_st, _ev, next) {
        return next.browsing();
      },
    },

    properties: {
      'createCancelled always returns flow to browsing'(_before, after, ev) {
        if (ev.type !== 'createCancelled') return true;
        return after.flow.state === 'browsing';
      },
      'renameCancelled always returns flow to browsing'(_before, after, ev) {
        if (ev.type !== 'renameCancelled') return true;
        return after.flow.state === 'browsing';
      },
      'cancelRefactor always returns flow to browsing'(_before, after, ev) {
        if (ev.type !== 'cancelRefactor') return true;
        return after.flow.state === 'browsing';
      },
    },
  },

  views: {
    ui(st, data) {
      const isRenameConfirm = st.state === 'confirmingRename';
      const isDeleteConfirm = st.state === 'confirmingDelete';
      const isErr = st.state === 'refactorBlocked';
      const hasQuery = data.query.trim().length > 0;
      const title = isErr
        ? 'Refactor blocked'
        : isRenameConfirm
          ? `Rename ${st.fromFile.split('/').pop() ?? st.fromFile}?`
          : isDeleteConfirm
            ? `Delete ${st.fromFile.split('/').pop() ?? st.fromFile}?`
            : '';
      const summary = isErr
        ? st.error
        : isRenameConfirm
          ? st.impactCount > 0
            ? `Updates ${st.impactCount} import${st.impactCount === 1 ? '' : 's'} across ${st.affectedFiles} file${st.affectedFiles === 1 ? '' : 's'} -> ${st.toFile}`
            : `Rename to ${st.toFile}`
          : isDeleteConfirm
            ? st.impactCount > 0
              ? `Referenced ${st.impactCount} time${st.impactCount === 1 ? '' : 's'} across ${st.affectedFiles} file${st.affectedFiles === 1 ? '' : 's'}.`
              : 'No other files import this file.'
            : '';
      const primaryLabel = isRenameConfirm ? 'Rename' : 'Detach & Delete';
      return {
        fileCountLabel: `${data.entries.length}`,
        emptyText: hasQuery ? 'No matching files or symbols' : 'Single-file workspace',
        focusSearchSeq: data.focusSearchSeq,
        canCreate: data.canCreate,
        hasQuery,
        embedded: data.embedded,
        creating: st.state === 'creating',
        hasRefactor: isRenameConfirm || isDeleteConfirm || isErr,
        refactorTitle: title,
        refactorSummary: summary,
        refactorPrimaryLabel: primaryLabel,
        refactorIsDelete: isDeleteConfirm,
        refactorIsError: isErr,
      };
    },
    draft(st, data) {
      return {
        query: data.query,
        newFileDraft: st.state === 'creating' ? st.draft : '',
      };
    },
    tree(st, data) {
      const q = data.query.trim();
      if (q) {
        const hits = computeSearchHits(data);
        const activeId = hits.some((h) => h.id === data.preselectedSymbolId)
          ? data.preselectedSymbolId
          : hits[0]?.id ?? '';
        const rows: FnRow[] = hits.map(({ id, item }) => {
          const isAct = id === activeId;
          return {
            id,
            kind: { kind: 'symbol' },
            name: item.name,
            depth: 0,
            targetBadge: '',
            pathLabel: item.path.split('/').pop() ?? item.path,
            kindLabel:
              item.kind === 'component'
                ? 'comp'
                : item.kind === 'token'
                  ? 'tok'
                  : item.kind === 'mixin'
                    ? 'style'
                    : 'file',
            draft: '',
            expanded: false,
            active: isAct,
            hasBadge: false,
            hasOutline: false,
            outlineExpanded: false,
            canRename: false,
            canDelete: false,
            isComponent: item.kind === 'component',
            isToken: item.kind === 'token',
          };
        });
        return { rows };
      }

      const roots = buildFolderTree(data.entries);
      const outlineByFile = groupSymbolsByFile(data.symbols);
      const rows: FnRow[] = [];
      const renamingPath = st.state === 'renaming' ? st.path : '';
      const renameDraft = st.state === 'renaming' ? st.draft : '';
      const allowDelete = data.canDelete && data.entries.length > 1;
      const walk = (nodes: Array<FolderTreeNode | FileTreeNode>, depth: number) => {
        for (const node of nodes) {
          if (node.kind === 'folder') {
            const expanded = !data.collapsedFolders[node.fullPath];
            rows.push({
              id: `dir:${node.fullPath}`,
              kind: { kind: 'folder' },
              name: node.name,
              depth,
              targetBadge: '',
              pathLabel: '',
              kindLabel: '',
              draft: '',
              expanded,
              active: false,
              hasBadge: false,
              hasOutline: false,
              outlineExpanded: false,
              canRename: false,
              canDelete: false,
              isComponent: false,
              isToken: false,
            });
            if (expanded) walk(node.children, depth + 1);
          } else {
            const p = node.entry.path;
            const normKey = normalizeFileKey(p);
            const isRenaming = renamingPath === p;
            const isAct = p === data.activePath || node.entry.active;
            const showBadge = Boolean(node.entry.target && node.entry.target !== 'any');
            const fileExports = outlineByFile.get(normKey) ?? [];
            const hasOutline = fileExports.length > 0;
            const outlineExpanded = hasOutline && Boolean(data.expandedFiles[p]);
            rows.push({
              id: p,
              kind: { kind: isRenaming ? 'renaming' : 'file' },
              name: node.name.replace(/\.pc$/, ''),
              depth,
              targetBadge: showBadge ? node.entry.target : '',
              pathLabel: p,
              kindLabel: '',
              draft: isRenaming ? renameDraft : '',
              expanded: false,
              active: isAct,
              hasBadge: showBadge,
              hasOutline,
              outlineExpanded,
              canRename: data.canRename,
              canDelete: allowDelete,
              isComponent: false,
              isToken: false,
            });
            if (!isRenaming && outlineExpanded) {
              for (const sym of fileExports) {
                rows.push({
                  id: `out:${normKey}:${sym.kind}:${sym.name}`,
                  kind: { kind: 'outline' },
                  name: sym.name,
                  depth: depth + 1,
                  targetBadge: '',
                  pathLabel: p,
                  kindLabel:
                    sym.kind === 'component' ? 'comp' : sym.kind === 'token' ? 'tok' : 'style',
                  draft: '',
                  expanded: false,
                  active: false,
                  hasBadge: false,
                  hasOutline: false,
                  outlineExpanded: false,
                  canRename: false,
                  canDelete: false,
                  isComponent: sym.kind === 'component',
                  isToken: sym.kind === 'token',
                });
              }
            }
          }
        }
      };
      walk(roots, 0);
      return { rows };
    },
  },
});
