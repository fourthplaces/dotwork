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
  folderMap: Map<string, FolderTreeNode>;
  children: Array<FolderTreeNode | FileTreeNode>;
};

type FileTreeNode = {
  kind: 'file';
  name: string;
  entry: LeftPcPageEntry;
};

function compareDeterministic(a: string, b: string): number {
  const al = a.toLowerCase();
  const bl = b.toLowerCase();
  if (al < bl) return -1;
  if (al > bl) return 1;
  if (a < b) return -1;
  if (a > b) return 1;
  return 0;
}

function normalizeFileKey(raw: string): string {
  return raw.trim().replace(/^\/+/, '').replace(/^pc\//, '');
}

function buildFolderTree(entries: ReadonlyArray<LeftPcPageEntry>): Array<FolderTreeNode | FileTreeNode> {
  const root: FolderTreeNode = {
    kind: 'folder',
    name: '',
    fullPath: '',
    folderMap: new Map(),
    children: [],
  };
  for (let ei = 0; ei < entries.length; ei++) {
    const entry = entries[ei]!;
    const clean = normalizeFileKey(entry.path);
    const parts = clean.split('/').filter(Boolean);
    if (parts.length === 0) continue;
    let cursor = root;
    for (let i = 0; i < parts.length - 1; i++) {
      const seg = parts[i]!;
      let folder = cursor.folderMap.get(seg);
      if (!folder) {
        const fullPath = parts.slice(0, i + 1).join('/');
        folder = { kind: 'folder', name: seg, fullPath, folderMap: new Map(), children: [] };
        cursor.folderMap.set(seg, folder);
        cursor.children.push(folder);
      }
      cursor = folder;
    }
    cursor.children.push({ kind: 'file', name: parts[parts.length - 1]!, entry });
  }
  const sortNodes = (nodes: Array<FolderTreeNode | FileTreeNode>) => {
    nodes.sort((a, b) => {
      if (a.kind !== b.kind) return a.kind === 'folder' ? -1 : 1;
      return compareDeterministic(a.name, b.name);
    });
    for (let i = 0; i < nodes.length; i++) {
      const n = nodes[i]!;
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
  readonly id: string;
  readonly item: LeftPcSearchSymbol;
  readonly score: number;
}

const MAX_SEARCH_HITS = 32;

function compareSearchHit(a: SearchHit, b: SearchHit): number {
  return (
    b.score - a.score ||
    compareDeterministic(a.item.name, b.item.name) ||
    compareDeterministic(a.item.path, b.item.path) ||
    compareDeterministic(a.item.kind, b.item.kind)
  );
}

/**
 * Bounded top-32 deterministic search (never sorts 10k+ matches and assigns stable,
 * rank-independent row IDs so row identity does not churn across score ties).
 */
function computeSearchHitsUncached(data: FilesNavFlowData): SearchHit[] {
  const q = data.query.trim();
  if (!q) return [];
  const top: SearchHit[] = [];
  const seenIds = new Set<string>();

  const consider = (item: LeftPcSearchSymbol) => {
    const score = Math.max(fuzzyScore(q, item.name), fuzzyScore(q, item.path) - 5);
    if (score <= 0) return;
    if (top.length === MAX_SEARCH_HITS) {
      const worst = top[MAX_SEARCH_HITS - 1]!;
      if (score < worst.score) return;
    }
    const baseId = `sym:${item.kind}:${item.path}:${item.name}`;
    let id = baseId;
    if (seenIds.has(id)) {
      let dup = 2;
      while (seenIds.has(`${baseId}#${dup}`)) dup += 1;
      id = `${baseId}#${dup}`;
    }
    const candidate: SearchHit = { id, item, score };
    let lo = 0;
    let hi = top.length;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (compareSearchHit(candidate, top[mid]!) < 0) hi = mid;
      else lo = mid + 1;
    }
    if (lo >= MAX_SEARCH_HITS) return;
    seenIds.add(id);
    top.splice(lo, 0, candidate);
    if (top.length > MAX_SEARCH_HITS) {
      const dropped = top.pop()!;
      seenIds.delete(dropped.id);
    }
  };

  for (let i = 0; i < data.entries.length; i++) {
    const e = data.entries[i]!;
    consider({
      kind: (e.target === 'any' ? 'token' : 'file') as LeftPcSearchSymbol['kind'],
      name: e.path.split('/').pop() ?? e.path,
      path: e.path,
      target: e.target,
    });
  }
  for (let i = 0; i < data.symbols.length; i++) {
    consider(data.symbols[i]!);
  }
  return top;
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
  onAwait: (fields: { readonly fromFile: string }) => TAwait,
  onReject: () => TFallback,
): TAwait | TFallback {
  if (!canDeletePath(data, file)) {
    data.emitPath = '';
    return onReject();
  }
  data.refactorKind = 'delete';
  data.refactorFromFile = file;
  data.refactorToFile = '';
  data.refactorExpectedRev = null;
  return onAwait({ fromFile: file });
}

interface FilesNavIndexCache {
  entries: ReadonlyArray<LeftPcPageEntry> | null;
  symbols: ReadonlyArray<LeftPcSearchSymbol> | null;
  roots: Array<FolderTreeNode | FileTreeNode>;
  outlineByFile: Map<string, LeftPcSearchSymbol[]>;
  // Tier 2: flattened base rows (excluding transient renaming draft overlay)
  collapsedFolders: Readonly<Record<string, boolean>> | null;
  expandedFiles: Readonly<Record<string, boolean>> | null;
  activePath: string | null | undefined;
  canRename: boolean;
  canDelete: boolean;
  baseRows: FnRow[];
  idToIndex: Map<string, number>;
  // Tier 3: memoized top-32 search hits
  searchEntries: ReadonlyArray<LeftPcPageEntry> | null;
  searchSymbols: ReadonlyArray<LeftPcSearchSymbol> | null;
  searchQuery: string;
  searchHits: SearchHit[];
}

export function createFilesNavPure() {
  const cache: FilesNavIndexCache = {
    entries: null,
    symbols: null,
    roots: [],
    outlineByFile: new Map(),
    collapsedFolders: null,
    expandedFiles: null,
    activePath: undefined,
    canRename: false,
    canDelete: false,
    baseRows: [],
    idToIndex: new Map(),
    searchEntries: null,
    searchSymbols: null,
    searchQuery: '',
    searchHits: [],
  };

  const getSearchHits = (data: FilesNavFlowData): SearchHit[] => {
    const q = data.query.trim();
    if (!q) return [];
    if (
      cache.searchEntries !== data.entries ||
      cache.searchSymbols !== data.symbols ||
      cache.searchQuery !== q
    ) {
      cache.searchEntries = data.entries;
      cache.searchSymbols = data.symbols;
      cache.searchQuery = q;
      cache.searchHits = computeSearchHitsUncached(data);
    }
    return cache.searchHits;
  };

  const ensureBaseRows = (data: FilesNavFlowData): { baseRows: FnRow[]; idToIndex: Map<string, number> } => {
    let structureChanged = false;
    if (cache.entries !== data.entries) {
      cache.entries = data.entries;
      cache.roots = buildFolderTree(data.entries);
      structureChanged = true;
    }
    if (cache.symbols !== data.symbols) {
      cache.symbols = data.symbols;
      cache.outlineByFile = groupSymbolsByFile(data.symbols);
      structureChanged = true;
    }
    if (
      !structureChanged &&
      cache.collapsedFolders === data.collapsedFolders &&
      cache.expandedFiles === data.expandedFiles &&
      cache.activePath === data.activePath &&
      cache.canRename === data.canRename &&
      cache.canDelete === data.canDelete
    ) {
      return { baseRows: cache.baseRows, idToIndex: cache.idToIndex };
    }

    cache.collapsedFolders = data.collapsedFolders;
    cache.expandedFiles = data.expandedFiles;
    cache.activePath = data.activePath;
    cache.canRename = data.canRename;
    cache.canDelete = data.canDelete;

    const rows: FnRow[] = [];
    const idToIndex = new Map<string, number>();
    const allowDelete = data.canDelete && data.entries.length > 1;
    const outlineByFile = cache.outlineByFile;
    const normActive = data.activePath ? normalizeFileKey(data.activePath) : '';
    let activeEntryCount = 0;
    if (!normActive) {
      for (let i = 0; i < data.entries.length; i += 1) {
        if (data.entries[i]!.active) activeEntryCount += 1;
      }
    }
    const singleEntryActive = activeEntryCount === 1;

    const walk = (nodes: Array<FolderTreeNode | FileTreeNode>, depth: number) => {
      for (let i = 0; i < nodes.length; i++) {
        const node = nodes[i]!;
        if (node.kind === 'folder') {
          const expanded = !data.collapsedFolders[node.fullPath];
          const id = `dir:${node.fullPath}`;
          idToIndex.set(id, rows.length);
          rows.push({
            id,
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
            isMixin: false,
          });
          if (expanded) walk(node.children, depth + 1);
        } else {
          const p = node.entry.path;
          const normKey = normalizeFileKey(p);
          const isAct = normActive
            ? p === data.activePath || normKey === normActive
            : singleEntryActive && Boolean(node.entry.active);
          const showBadge = Boolean(node.entry.target && node.entry.target !== 'any');
          const fileExports = outlineByFile.get(normKey) ?? [];
          const hasOutline = fileExports.length > 0;
          const outlineExpanded = hasOutline && Boolean(data.expandedFiles[p]);
          idToIndex.set(p, rows.length);
          rows.push({
            id: p,
            kind: { kind: 'file' },
            name: node.name.replace(/\.pc$/, ''),
            depth,
            targetBadge: showBadge ? node.entry.target : '',
            pathLabel: p,
            kindLabel: '',
            draft: '',
            expanded: false,
            active: isAct,
            hasBadge: showBadge,
            hasOutline,
            outlineExpanded,
            canRename: data.canRename,
            canDelete: allowDelete,
            isComponent: false,
            isToken: node.entry.target === 'any',
            isMixin: false,
          });
          if (outlineExpanded) {
            for (let si = 0; si < fileExports.length; si++) {
              const sym = fileExports[si]!;
              const oid = `out:${normKey}:${sym.kind}:${sym.name}`;
              idToIndex.set(oid, rows.length);
              rows.push({
                id: oid,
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
                isMixin: sym.kind === 'mixin',
              });
            }
          }
        }
      }
    };
    walk(cache.roots, 0);
    cache.baseRows = rows;
    cache.idToIndex = idToIndex;
    return { baseRows: rows, idToIndex };
  };

  return defineFilesNavPure({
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
          const hits = getSearchHits(data);
          data.preselectedSymbolId = hits[0]?.id ?? '';
        },
        searchActivated(_st, _ev, next, data) {
          const hits = getSearchHits(data);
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
          const hits = getSearchHits(data);
          if (hits.length === 0) return;
          const idx = hits.findIndex((h) => h.id === data.preselectedSymbolId);
          const nextIdx = idx < 0 ? 0 : (idx + 1) % hits.length;
          data.preselectedSymbolId = hits[nextIdx]?.id ?? '';
        },
        movedPrev(_st, _ev, data) {
          const hits = getSearchHits(data);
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
          const hits = getSearchHits(data);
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
        synced(st, ev, next, data) {
          applySynced(ev, data);
          if (!hasEntryPath(ev.entries, st.path)) {
            return next.refactorBlocked({
              fromFile: st.path,
              error: 'File was removed from the workspace while renaming.',
            });
          }
          return next.stay();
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
          data.refactorKind = 'rename';
          data.refactorFromFile = fromFile;
          data.refactorToFile = toFile;
          data.refactorExpectedRev = null;
          return next.awaitingRenamePreview({ fromFile, toFile });
        }
        data.emitPath = '';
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
        return next.stay();
      },
      focusSearchRequested(_st, _ev, next, data) {
        data.focusSearchSeq += 1;
        return next.browsing();
      },
      queryChanged(_st, ev, next, data) {
        data.query = ev.value;
        const hits = getSearchHits(data);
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
      'previewRename.ok'(st, ev, next, data) {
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
            expectedRev: ev.rev,
          });
        }
        data.refactorKind = 'rename';
        data.refactorFromFile = st.fromFile;
        data.refactorToFile = st.toFile;
        data.refactorDeletePolicy = 'refuseIfUsed';
        data.refactorExpectedRev = ev.rev;
        return next.committing({
          kind: 'rename',
          fromFile: st.fromFile,
          toFile: st.toFile,
        });
      },
      'previewRename.fail'(st, ev, next) {
        return next.refactorBlocked({
          fromFile: st.fromFile,
          error: ev.error?.trim() || 'Rename preview failed; rename aborted.',
        });
      },
    },

    awaitingDeletePreview: {
      synced(st, ev, next, data) {
        applySynced(ev, data);
        if (!canDeletePath(data, st.fromFile)) return next.browsing();
        return next.stay();
      },
      focusSearchRequested(_st, _ev, next, data) {
        data.focusSearchSeq += 1;
        return next.browsing();
      },
      queryChanged(_st, ev, next, data) {
        data.query = ev.value;
        const hits = getSearchHits(data);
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
      'previewDelete.ok'(st, ev, next, data) {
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
            expectedRev: ev.rev,
            cascadeReady: ev.cascadeReady,
            cascadeImpactCount: ev.cascadeImpactCount,
            cascadeAffectedFiles: ev.cascadeAffectedFiles,
          });
        }
        data.refactorKind = 'delete';
        data.refactorFromFile = st.fromFile;
        data.refactorToFile = '';
        data.refactorDeletePolicy = 'refuseIfUsed';
        data.refactorExpectedRev = ev.rev;
        return next.committing({
          kind: 'delete',
          fromFile: st.fromFile,
          toFile: '',
        });
      },
      'previewDelete.fail'(st, ev, next) {
        return next.refactorBlocked({
          fromFile: st.fromFile,
          error: ev.error?.trim() || 'Delete preview failed; deletion aborted.',
        });
      },
    },

    confirmingRename: {
      synced(st, ev, next, data) {
        applySynced(ev, data);
        if (!canRenamePath(data, st.fromFile)) return next.browsing();
        return next.stay();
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
        data.refactorKind = 'rename';
        data.refactorFromFile = st.fromFile;
        data.refactorToFile = st.toFile;
        data.refactorDeletePolicy = 'refuseIfUsed';
        data.refactorExpectedRev = st.expectedRev;
        return next.committing({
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
        return next.stay();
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
        data.refactorKind = 'delete';
        data.refactorFromFile = st.fromFile;
        data.refactorToFile = '';
        data.refactorDeletePolicy = 'detachAndInline';
        data.refactorExpectedRev = st.expectedRev;
        return next.committing({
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
        if (!st.cascadeReady) {
          return next.refactorBlocked({
            fromFile: st.fromFile,
            error: 'Cascade delete preview was not available; deletion aborted.',
          });
        }
        data.refactorKind = 'delete';
        data.refactorFromFile = st.fromFile;
        data.refactorToFile = '';
        data.refactorDeletePolicy = 'cascadeDelete';
        data.refactorExpectedRev = st.expectedRev;
        return next.committing({
          kind: 'delete',
          fromFile: st.fromFile,
          toFile: '',
        });
      },
      confirmRefactorLeaveRef(st, _ev, next, data) {
        if (!canDeletePath(data, st.fromFile)) {
          return next.refactorBlocked({
            fromFile: st.fromFile,
            error: 'Cannot delete the last remaining file in the workspace.',
          });
        }
        data.refactorKind = 'delete';
        data.refactorFromFile = st.fromFile;
        data.refactorToFile = '';
        data.refactorDeletePolicy = 'leaveBrokenRef';
        data.refactorExpectedRev = st.expectedRev;
        return next.committing({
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
      'commitRefactor.ok'(st, _ev, next, data) {
        data.emitPath =
          st.kind === 'rename' && data.activePath === st.fromFile && st.toFile ? st.toFile : '';
        return next.browsing();
      },
      'commitRefactor.fail'(st, ev, next) {
        return next.refactorBlocked({
          fromFile: st.fromFile,
          error: ev.error?.trim() || 'Refactor failed.',
        });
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
      'createCancelled always returns flow to browsing'(before, after, ev) {
        if (ev.type !== 'createCancelled' || before.flow.state !== 'creating') return true;
        return after.flow.state === 'browsing';
      },
      'renameCancelled always returns flow to browsing'(before, after, ev) {
        if (ev.type !== 'renameCancelled' || before.flow.state !== 'renaming') return true;
        return after.flow.state === 'browsing';
      },
      'cancelRefactor always returns flow to browsing'(before, after, ev) {
        if (ev.type !== 'cancelRefactor') return true;
        if (
          before.flow.state !== 'awaitingRenamePreview' &&
          before.flow.state !== 'awaitingDeletePreview' &&
          before.flow.state !== 'confirmingRename' &&
          before.flow.state !== 'confirmingDelete' &&
          before.flow.state !== 'committing' &&
          before.flow.state !== 'refactorBlocked'
        ) {
          return true;
        }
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
              ? st.cascadeReady
                ? `Referenced ${st.impactCount} time${st.impactCount === 1 ? '' : 's'} across ${st.affectedFiles} file${st.affectedFiles === 1 ? '' : 's'}. Delete usages removes ${st.cascadeImpactCount} usage${st.cascadeImpactCount === 1 ? '' : 's'} across ${st.cascadeAffectedFiles} file${st.cascadeAffectedFiles === 1 ? '' : 's'}.`
                : `Referenced ${st.impactCount} time${st.impactCount === 1 ? '' : 's'} across ${st.affectedFiles} file${st.affectedFiles === 1 ? '' : 's'}.`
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
        refactorIsDelete: isDeleteConfirm && st.cascadeReady,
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
        const hits = getSearchHits(data);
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
            isMixin: item.kind === 'mixin',
          };
        });
        return { rows };
      }

      const { baseRows, idToIndex } = ensureBaseRows(data);
      if (st.state !== 'renaming') {
        return { rows: baseRows };
      }
      const idx = idToIndex.get(st.path);
      if (idx === undefined) {
        return { rows: baseRows };
      }
      const target = baseRows[idx]!;
      const renamedRow: FnRow = {
        ...target,
        kind: { kind: 'renaming' },
        draft: st.draft,
      };
      // O(1) shallow copy-on-write over the cached structural index (0 tree rebuild, 0 sort!)
      // If this file had expanded outline children directly below it, hide them while renaming.
      if (target.outlineExpanded) {
        const rows: FnRow[] = [];
        for (let i = 0; i < baseRows.length; i++) {
          if (i === idx) {
            rows.push(renamedRow);
          } else {
            const r = baseRows[i]!;
            if (r.kind.kind === 'outline' && r.pathLabel === st.path) continue;
            rows.push(r);
          }
        }
        return { rows };
      }
      const rows = baseRows.slice();
      rows[idx] = renamedRow;
      return { rows };
    },
  },
  });
}

export const filesNavPure = createFilesNavPure();
