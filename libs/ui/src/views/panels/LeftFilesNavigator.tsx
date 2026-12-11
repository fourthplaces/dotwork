import { useEffect, useMemo, useReducer, useRef } from 'react';
import { IconChevron, IconPlus, IconSearch, IconTrash } from '../../primitives/Icons.tsx';
import { KitText } from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import {
  IconComponent,
  IconFile,
  IconFolder,
  IconFolderOpen,
  IconToken,
} from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';
import {
  FileNavRow,
  FileNavSearch,
  RowIconAction,
} from '../../studio-ui.dotproj/pc/left-sidebar.pc.tsx';
import { BadgePill, SidebarSectionPanel } from '../../studio-ui.dotproj/pc/primitives.pc.tsx';
import {
  InspectorNoticeActionBtn,
  InspectorNoticeCard,
} from '../../studio-ui.dotproj/pc/right-panel.pc.tsx';

export type LeftFileDeletePolicy =
  | 'refuseIfUsed'
  | 'detachAndInline'
  | 'leaveBrokenRef'
  | 'cascadeDelete';

export type LeftFileRefactorPreview = {
  impactCount: number;
  affectedFiles: number;
  error?: string;
};

export type LeftPcPageEntry = {
  id: string;
  path: string;
  label: string;
  target: string;
  active: boolean;
};

export type LeftPcSearchSymbol = {
  kind: 'file' | 'component' | 'token' | 'mixin';
  name: string;
  path: string;
  target?: string;
};

export type LeftFilesNavigatorProps = {
  entries: LeftPcPageEntry[];
  activePath: string | null;
  symbols?: LeftPcSearchSymbol[];
  /** Render full-height directly inside the dedicated Left Panel `Files` tab (no redundant collapsible `Pages` header or 240px cap). */
  embedded?: boolean;
  /** Incrementing nonce triggered by `⌘P` / `⌃F` to expand Pages and focus the filter input. */
  focusSearchNonce?: number;
  onSelectFile: (path: string, focusComponent?: string) => void;
  onSelectStyleMixin?: (mixin: { file: string; name: string }) => void;
  onCreateFile?: (relPath: string) => void;
  onPreviewRenameFile?: (fromFile: string, toFile: string) => Promise<LeftFileRefactorPreview | null>;
  onRenameFile?: (fromFile: string, toFile: string) => void | Promise<void>;
  onPreviewDeleteFile?: (file: string) => Promise<LeftFileRefactorPreview | null>;
  onDeleteFile?: (file: string, policy: LeftFileDeletePolicy) => void | Promise<void>;
};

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

function buildFolderTree(entries: LeftPcPageEntry[]): Array<FolderTreeNode | FileTreeNode> {
  const root: FolderTreeNode = { kind: 'folder', name: '', fullPath: '', children: [] };

  for (const entry of entries) {
    const clean = entry.path.replace(/^\/+/, '').replace(/^pc\//, '');
    const parts = clean.split('/').filter(Boolean);
    if (parts.length === 0) continue;
    let cursor = root;
    for (let i = 0; i < parts.length - 1; i++) {
      const seg = parts[i];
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
    cursor.children.push({
      kind: 'file',
      name: parts[parts.length - 1],
      entry,
    });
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

function NodeGlyph(props: {
  kind: 'folder' | 'file' | 'component' | 'token' | 'mixin';
  open?: boolean;
}) {
  switch (props.kind) {
    case 'folder':
      return props.open ? <IconFolderOpen size="xs" /> : <IconFolder size="xs" />;
    case 'component':
      return <IconComponent size="xs" />;
    case 'token':
      return <IconToken size="xs" />;
    case 'mixin':
      return <IconComponent size="xs" />;
    default:
      return <IconFile size="xs" />;
  }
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

function renderDepthGuides(_depth: number) {
  return null;
}

function stripPcExt(name: string): string {
  return name.replace(/\.pc$/i, '');
}

function dirnameLabel(path: string): string {
  const idx = path.lastIndexOf('/');
  return idx > 0 ? path.slice(0, idx) : '';
}

function shortTargetTag(target: string, showTargetBadge: boolean): string | null {
  if (!target || target === 'any' || !showTargetBadge) return null;
  const parts = target.split('/');
  return parts[parts.length - 1] || target;
}

type PendingFileRefactor =
  | {
      kind: 'rename';
      fromFile: string;
      toFile: string;
      impactCount: number;
      affectedFiles: number;
      error?: string;
    }
  | {
      kind: 'delete';
      file: string;
      impactCount: number;
      affectedFiles: number;
      error?: string;
    };

type FilesNavUiState = {
  collapsed: boolean;
  searchOpen: boolean;
  query: string;
  preselectedIdx: number;
  collapsedFolders: Record<string, boolean>;
  expandedFiles: Record<string, boolean>;
  creating: boolean;
  newFileName: string;
  renamingFile: string | null;
  renameDraft: string;
  pendingRefactor: PendingFileRefactor | null;
  busy: boolean;
};

type FilesNavUiAction =
  | { type: 'toggleCollapsed' }
  | { type: 'expand' }
  | { type: 'toggleSearch' }
  | { type: 'openSearch' }
  | { type: 'closeSearch' }
  | { type: 'setQuery'; query: string }
  | { type: 'clearQuery' }
  | { type: 'setPreselectedIdx'; index: number }
  | { type: 'stepPreselected'; delta: number; max: number }
  | { type: 'toggleFolder'; path: string }
  | { type: 'toggleFileOutline'; path: string }
  | { type: 'toggleCreating' }
  | { type: 'setNewFileName'; value: string }
  | { type: 'closeCreating'; expand?: boolean }
  | { type: 'startRename'; file: string }
  | { type: 'setRenameDraft'; value: string }
  | { type: 'cancelRename' }
  | { type: 'setBusy'; busy: boolean }
  | { type: 'setPendingRefactor'; pending: PendingFileRefactor | null };

const INITIAL_FILES_NAV_UI: FilesNavUiState = {
  collapsed: false,
  searchOpen: false,
  query: '',
  preselectedIdx: 0,
  collapsedFolders: {},
  expandedFiles: {},
  creating: false,
  newFileName: '',
  renamingFile: null,
  renameDraft: '',
  pendingRefactor: null,
  busy: false,
};

function filesNavUiReducer(state: FilesNavUiState, action: FilesNavUiAction): FilesNavUiState {
  switch (action.type) {
    case 'toggleCollapsed':
      return { ...state, collapsed: !state.collapsed };
    case 'expand':
      return state.collapsed ? { ...state, collapsed: false } : state;
    case 'toggleSearch':
      return state.searchOpen
        ? { ...state, searchOpen: false, query: '', preselectedIdx: 0 }
        : { ...state, collapsed: false, searchOpen: true, creating: false };
    case 'openSearch':
      return { ...state, collapsed: false, searchOpen: true, creating: false };
    case 'closeSearch':
      return state.searchOpen || state.query || state.preselectedIdx !== 0
        ? { ...state, searchOpen: false, query: '', preselectedIdx: 0 }
        : state;
    case 'setQuery':
      return { ...state, query: action.query, preselectedIdx: 0 };
    case 'clearQuery':
      return state.query || state.preselectedIdx !== 0
        ? { ...state, query: '', preselectedIdx: 0 }
        : state;
    case 'setPreselectedIdx':
      return { ...state, preselectedIdx: action.index };
    case 'stepPreselected':
      return {
        ...state,
        preselectedIdx: Math.max(0, Math.min(action.max, state.preselectedIdx + action.delta)),
      };
    case 'toggleFolder':
      return {
        ...state,
        collapsedFolders: {
          ...state.collapsedFolders,
          [action.path]: !state.collapsedFolders[action.path],
        },
      };
    case 'toggleFileOutline':
      return {
        ...state,
        expandedFiles: {
          ...state.expandedFiles,
          [action.path]: !state.expandedFiles[action.path],
        },
      };
    case 'toggleCreating':
      return {
        ...state,
        collapsed: false,
        creating: !state.creating,
        newFileName: '',
        renamingFile: null,
        pendingRefactor: null,
      };
    case 'setNewFileName':
      return { ...state, newFileName: action.value };
    case 'closeCreating':
      return {
        ...state,
        creating: false,
        newFileName: '',
        collapsed: action.expand ? false : state.collapsed,
      };
    case 'startRename':
      return {
        ...state,
        creating: false,
        renamingFile: action.file,
        renameDraft: action.file,
        pendingRefactor: null,
      };
    case 'setRenameDraft':
      return { ...state, renameDraft: action.value };
    case 'cancelRename':
      return { ...state, renamingFile: null, renameDraft: '', busy: false };
    case 'setBusy':
      return { ...state, busy: action.busy };
    case 'setPendingRefactor':
      return {
        ...state,
        renamingFile: null,
        renameDraft: '',
        busy: false,
        pendingRefactor: action.pending,
      };
  }
}

export function LeftFilesNavigator(props: LeftFilesNavigatorProps) {
  const {
    entries,
    activePath,
    symbols = [],
    focusSearchNonce = 0,
    onSelectFile,
    onCreateFile,
    onPreviewRenameFile,
    onRenameFile,
    onPreviewDeleteFile,
    onDeleteFile,
  } = props;
  const [ui, dispatch] = useReducer(filesNavUiReducer, INITIAL_FILES_NAV_UI);
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const lastScrolledPathRef = useRef<string>('');

  useEffect(() => {
    if (focusSearchNonce <= 0) return;
    dispatch({ type: 'openSearch' });
    const id = requestAnimationFrame(() => {
      searchInputRef.current?.focus();
      searchInputRef.current?.select();
    });
    return () => cancelAnimationFrame(id);
  }, [focusSearchNonce]);

  const tree = useMemo(() => buildFolderTree(entries), [entries]);
  const symbolsByFile = useMemo(() => {
    const map = new Map<string, LeftPcSearchSymbol[]>();
    for (const sym of symbols) {
      if (sym.kind === 'file') continue;
      const key = sym.path.replace(/^\/+/, '').replace(/^pc\//, '');
      const list = map.get(key) ?? [];
      list.push(sym);
      map.set(key, list);
    }
    return map;
  }, [symbols]);
  const hasMultipleTargets = useMemo(() => {
    const distinct = new Set(entries.map((e) => e.target).filter((t) => Boolean(t) && t !== 'any'));
    return distinct.size > 1;
  }, [entries]);

  const activeEntry = useMemo(
    () => entries.find((e) => e.path === activePath) ?? entries.find((e) => e.active) ?? entries[0] ?? null,
    [entries, activePath],
  );

  const searchResults = useMemo(() => {
    const q = ui.query.trim();
    if (!q) return [];
    const pool: LeftPcSearchSymbol[] = [
      ...entries.map((e) => ({
        kind: (e.target === 'any' ? 'token' : 'file') as LeftPcSearchSymbol['kind'],
        name: e.path.split('/').pop() ?? e.path,
        path: e.path,
        target: e.target,
      })),
      ...symbols,
    ];
    return pool
      .map((item) => ({
        item,
        score: Math.max(fuzzyScore(q, item.name), fuzzyScore(q, item.path) - 5),
      }))
      .filter((x) => x.score > 0)
      .sort((a, b) => b.score - a.score || a.item.name.localeCompare(b.item.name))
      .slice(0, 32)
      .map((x) => x.item);
  }, [entries, symbols, ui.query]);

  // Clamp preselected index cleanly in render (no reset useEffect needed!)
  const preselectedIdx =
    searchResults.length > 0 ? Math.min(ui.preselectedIdx, searchResults.length - 1) : 0;

  if (entries.length === 0 && !onCreateFile) {
    return null;
  }

  const handleSubmitNewFile = () => {
    const raw = ui.newFileName.trim().replace(/^\/+/, '').replace(/^pc\//, '');
    if (!raw || !onCreateFile) {
      dispatch({ type: 'closeCreating' });
      return;
    }
    const normalized = raw.endsWith('.pc') ? raw : `${raw}.pc`;
    onCreateFile(normalized);
    dispatch({ type: 'closeCreating', expand: true });
  };

  const handleSubmitRenameFile = async (fromFile: string) => {
    const raw = ui.renameDraft.trim().replace(/^\/+/, '').replace(/^pc\//, '');
    if (!raw || !onRenameFile) {
      dispatch({ type: 'cancelRename' });
      return;
    }
    const toFile = raw.endsWith('.pc') ? raw : `${raw}.pc`;
    if (toFile === fromFile) {
      dispatch({ type: 'cancelRename' });
      return;
    }
    if (onPreviewRenameFile) {
      dispatch({ type: 'setBusy', busy: true });
      const preview = await onPreviewRenameFile(fromFile, toFile);
      if (preview && (preview.impactCount > 0 || preview.affectedFiles > 1 || preview.error)) {
        dispatch({
          type: 'setPendingRefactor',
          pending: {
            kind: 'rename',
            fromFile,
            toFile,
            impactCount: preview.impactCount,
            affectedFiles: preview.affectedFiles,
            error: preview.error,
          },
        });
        return;
      }
    }
    dispatch({ type: 'cancelRename' });
    await onRenameFile(fromFile, toFile);
  };

  const handleRequestDeleteFile = async (file: string) => {
    if (!onDeleteFile) return;
    if (onPreviewDeleteFile) {
      dispatch({ type: 'setBusy', busy: true });
      const preview = await onPreviewDeleteFile(file);
      if (preview && (preview.impactCount > 0 || preview.error)) {
        dispatch({
          type: 'setPendingRefactor',
          pending: {
            kind: 'delete',
            file,
            impactCount: preview.impactCount,
            affectedFiles: preview.affectedFiles,
            error: preview.error,
          },
        });
        return;
      }
      dispatch({ type: 'setBusy', busy: false });
    }
    await onDeleteFile(file, 'refuseIfUsed');
  };

  const renderTreeNodes = (nodes: Array<FolderTreeNode | FileTreeNode>, depth: number) =>
    nodes.map((node) => {
      if (node.kind === 'folder') {
        const isClosed = Boolean(ui.collapsedFolders[node.fullPath]);
        return (
          <div key={`dir:${node.fullPath}`} style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
            <FileNavRow
              depth={depth}
              kind="folder"
              guides={renderDepthGuides(depth)}
              root={{
                role: 'button',
                tabIndex: 0,
                'data-testid': `pc-folder-${node.fullPath}`,
                onClick: () => dispatch({ type: 'toggleFolder', path: node.fullPath }),
              }}
              chevron={<IconChevron open={!isClosed} />}
              icon={<NodeGlyph kind="folder" open={!isClosed} />}
            >
              {node.name}
            </FileNavRow>
            {!isClosed ? renderTreeNodes(node.children, depth + 1) : null}
          </div>
        );
      }

      const isActive = node.entry.path === activeEntry?.path;
      const isTokenFile = node.entry.target === 'any';
      const targetTag = shortTargetTag(node.entry.target, hasMultipleTargets);
      const normKey = node.entry.path.replace(/^\/+/, '').replace(/^pc\//, '');
      const fileSymbols = symbolsByFile.get(normKey) ?? [];
      const hasFileOutline = fileSymbols.length > 0;
      const isFileExpanded = Boolean(ui.expandedFiles[node.entry.path]);
      const isRenaming = ui.renamingFile === node.entry.path;
      if (isRenaming) {
        return (
          <form
            key={`rename:${node.entry.path}`}
            onSubmit={(e) => {
              e.preventDefault();
              void handleSubmitRenameFile(node.entry.path);
            }}
            style={{ display: 'flex', gap: 4, padding: '2px 10px 2px 14px' }}
          >
            <FileNavSearch
              root={{
                autoFocus: true,
                value: ui.renameDraft,
                'data-testid': `pc-page-rename-input-${node.entry.path}`,
                onChange: (e) => dispatch({ type: 'setRenameDraft', value: e.target.value }),
                onKeyDown: (e) => {
                  if (e.key === 'Escape') dispatch({ type: 'cancelRename' });
                },
                onBlur: () => {
                  if (!ui.busy) dispatch({ type: 'cancelRename' });
                },
              }}
            />
          </form>
        );
      }
      return (
        <div
          key={`file:${node.entry.path}`}
          style={{ display: 'flex', flexDirection: 'column', gap: 2 }}
        >
          <FileNavRow
            ref={
              isActive
                ? (el) => {
                    if (el && lastScrolledPathRef.current !== node.entry.path) {
                      lastScrolledPathRef.current = node.entry.path;
                      el.scrollIntoView({ block: 'nearest', behavior: 'instant' });
                    }
                  }
                : undefined
            }
            depth={depth}
            kind={isTokenFile ? 'token' : 'file'}
            active={isActive}
            guides={renderDepthGuides(depth)}
            root={{
              role: 'button',
              tabIndex: 0,
              'aria-current': isActive ? 'page' : undefined,
              'data-testid': `pc-page-${node.entry.path}`,
              title: onRenameFile
                ? `${node.entry.path} (double-click to rename)`
                : node.entry.path,
              onClick: () => onSelectFile(node.entry.path),
              onDoubleClick: onRenameFile
                ? (e) => {
                    e.stopPropagation();
                    dispatch({ type: 'startRename', file: node.entry.path });
                  }
                : undefined,
            }}
            chevron={
              hasFileOutline ? (
                <button
                  type="button"
                  className="dw-entity-chevron"
                  title={isFileExpanded ? 'Collapse exports' : 'Expand exports'}
                  aria-expanded={isFileExpanded}
                  data-testid={`pc-file-expand-${node.entry.path}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    dispatch({ type: 'toggleFileOutline', path: node.entry.path });
                  }}
                >
                  <IconChevron open={isFileExpanded} />
                </button>
              ) : hasAnyExpandable ? (
                <span className="dw-entity-chevron-spacer" aria-hidden="true" />
              ) : null
            }
            icon={<NodeGlyph kind={isTokenFile ? 'token' : 'file'} />}
            meta={
              targetTag ? (
                <BadgePill>{targetTag}</BadgePill>
              ) : hasFileOutline ? (
                <span>{fileSymbols.length}</span>
              ) : null
            }
            actions={
              onDeleteFile && entries.length > 1 ? (
                <RowIconAction
                  tone="danger"
                  root={{
                    title: `Delete ${node.entry.path}`,
                    'aria-label': `Delete ${node.entry.path}`,
                    'data-testid': `pc-page-delete-${node.entry.path}`,
                    onClick: (e) => {
                      e.stopPropagation();
                      void handleRequestDeleteFile(node.entry.path);
                    },
                  }}
                >
                  <IconTrash />
                </RowIconAction>
              ) : null
            }
          >
            {props.embedded ? node.name : stripPcExt(node.name)}
          </FileNavRow>
          {isFileExpanded && hasFileOutline
            ? fileSymbols.slice(0, 40).map((sym) => (
                <FileNavRow
                  key={`sym:${node.entry.path}:${sym.kind}:${sym.name}`}
                  depth={depth + 1}
                  kind={sym.kind}
                  guides={null}
                  root={{
                    role: 'button',
                    tabIndex: 0,
                    'data-testid': `pc-file-symbol-${node.entry.path}-${sym.name}`,
                    onClick: () => {
                      if (sym.kind === 'mixin' && props.onSelectStyleMixin) {
                        props.onSelectStyleMixin({ file: sym.path, name: sym.name });
                      } else {
                        onSelectFile(
                          node.entry.path,
                          sym.kind === 'component' ? sym.name : undefined,
                        );
                      }
                    },
                  }}
                  chevron={<span className="dw-entity-chevron-spacer" aria-hidden="true" />}
                  icon={<NodeGlyph kind={sym.kind} />}
                >
                  {sym.name}
                </FileNavRow>
              ))
            : null}
        </div>
      );
    });

  const hasAnyFolders = useMemo(() => tree.some((n) => n.kind === 'folder'), [tree]);
  const hasAnyExpandable = hasAnyFolders || symbolsByFile.size > 0;
  const showSearchInput = ui.searchOpen || ui.query.trim().length > 0;

  const searchInputEl = (
    <FileNavSearch
      ref={searchInputRef}
      root={{
        autoFocus: !props.embedded && ui.searchOpen,
        placeholder: props.embedded
          ? 'Filter files & symbols… (⌘P)'
          : 'Filter pages, components, tokens… (⌘P)',
        value: ui.query,
        'aria-label': 'Filter pages, components, and tokens',
        'data-testid': 'files-nav-search',
        style: { width: '100%', boxSizing: 'border-box' },
        onChange: (e) => dispatch({ type: 'setQuery', query: e.target.value }),
        onKeyDown: (e) => {
          if (e.key === 'Escape') {
            dispatch({ type: 'closeSearch' });
            (e.currentTarget as HTMLInputElement).blur();
          } else if (e.key === 'ArrowDown' && searchResults.length > 0) {
            e.preventDefault();
            dispatch({
              type: 'stepPreselected',
              delta: 1,
              max: searchResults.length - 1,
            });
          } else if (e.key === 'ArrowUp' && searchResults.length > 0) {
            e.preventDefault();
            dispatch({
              type: 'stepPreselected',
              delta: -1,
              max: searchResults.length - 1,
            });
          } else if (e.key === 'Enter' && searchResults.length > 0) {
            e.preventDefault();
            const hit = searchResults[preselectedIdx] ?? searchResults[0];
            if (hit) {
              onSelectFile(hit.path, hit.kind === 'component' ? hit.name : undefined);
              dispatch({ type: 'closeSearch' });
            }
          }
        },
      }}
    />
  );

  const createFileForm = ui.creating ? (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        handleSubmitNewFile();
      }}
      style={{ display: 'flex', gap: 4, padding: '4px 10px 6px' }}
    >
      <FileNavSearch
        root={{
          autoFocus: true,
          placeholder: 'pages/my-view.pc',
          value: ui.newFileName,
          'data-testid': 'files-nav-new-input',
          onChange: (e) => dispatch({ type: 'setNewFileName', value: e.target.value }),
          onKeyDown: (e) => {
            if (e.key === 'Escape') {
              dispatch({ type: 'closeCreating' });
            }
          },
          onBlur: () => {
            if (!ui.newFileName.trim()) dispatch({ type: 'closeCreating' });
          },
        }}
      />
    </form>
  ) : null;

  const refactorNotice = ui.pendingRefactor ? (
    <InspectorNoticeCard
      tone={ui.pendingRefactor.error ? 'error' : 'warning'}
      root={{ 'data-testid': 'files-nav-refactor-confirm', style: { margin: '2px 8px 6px' } }}
      title={
        ui.pendingRefactor.kind === 'rename'
          ? `Rename → ${ui.pendingRefactor.toFile}`
          : `Delete ${ui.pendingRefactor.file}`
      }
      badge={
        ui.pendingRefactor.impactCount > 0 ? (
          <BadgePill>{ui.pendingRefactor.impactCount} ref{ui.pendingRefactor.impactCount === 1 ? '' : 's'}</BadgePill>
        ) : null
      }
      body={
        ui.pendingRefactor.error ? (
          <div>{ui.pendingRefactor.error}</div>
        ) : ui.pendingRefactor.kind === 'rename' ? (
          <div>
            Updates {ui.pendingRefactor.impactCount} reference
            {ui.pendingRefactor.impactCount === 1 ? '' : 's'} across{' '}
            {Math.max(1, ui.pendingRefactor.affectedFiles)} file
            {ui.pendingRefactor.affectedFiles === 1 ? '' : 's'} atomically.
          </div>
        ) : (
          <div>
            Used by {ui.pendingRefactor.impactCount} reference
            {ui.pendingRefactor.impactCount === 1 ? '' : 's'}. Choose how to handle callers:
          </div>
        )
      }
      action={
        ui.pendingRefactor.kind === 'rename' ? (
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
            {!ui.pendingRefactor.error && onRenameFile ? (
              <InspectorNoticeActionBtn
                primary
                root={{
                  'data-testid': 'files-nav-refactor-confirm-btn',
                  onClick: () => {
                    const { fromFile, toFile } = ui.pendingRefactor as Extract<
                      PendingFileRefactor,
                      { kind: 'rename' }
                    >;
                    dispatch({ type: 'setPendingRefactor', pending: null });
                    void onRenameFile(fromFile, toFile);
                  },
                }}
              >
                Rename & Update
              </InspectorNoticeActionBtn>
            ) : null}
            <InspectorNoticeActionBtn
              root={{
                onClick: () => dispatch({ type: 'setPendingRefactor', pending: null }),
              }}
            >
              Cancel
            </InspectorNoticeActionBtn>
          </div>
        ) : (
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
            {onDeleteFile ? (
              <>
                <InspectorNoticeActionBtn
                  primary
                  root={{
                    'data-testid': 'files-nav-delete-detach-btn',
                    onClick: () => {
                      const target = (
                        ui.pendingRefactor as Extract<PendingFileRefactor, { kind: 'delete' }>
                      ).file;
                      dispatch({ type: 'setPendingRefactor', pending: null });
                      void onDeleteFile(target, 'detachAndInline');
                    },
                  }}
                >
                  Detach & Inline
                </InspectorNoticeActionBtn>
                <InspectorNoticeActionBtn
                  root={{
                    'data-testid': 'files-nav-delete-broken-btn',
                    onClick: () => {
                      const target = (
                        ui.pendingRefactor as Extract<PendingFileRefactor, { kind: 'delete' }>
                      ).file;
                      dispatch({ type: 'setPendingRefactor', pending: null });
                      void onDeleteFile(target, 'leaveBrokenRef');
                    },
                  }}
                >
                  Leave Ref
                </InspectorNoticeActionBtn>
                <InspectorNoticeActionBtn
                  root={{
                    'data-testid': 'files-nav-delete-cascade-btn',
                    onClick: () => {
                      const target = (
                        ui.pendingRefactor as Extract<PendingFileRefactor, { kind: 'delete' }>
                      ).file;
                      dispatch({ type: 'setPendingRefactor', pending: null });
                      void onDeleteFile(target, 'cascadeDelete');
                    },
                  }}
                >
                  Cascade
                </InspectorNoticeActionBtn>
              </>
            ) : null}
            <InspectorNoticeActionBtn
              root={{
                onClick: () => dispatch({ type: 'setPendingRefactor', pending: null }),
              }}
            >
              Cancel
            </InspectorNoticeActionBtn>
          </div>
        )
      }
    />
  ) : null;

  const listContent = ui.query.trim() ? (
    searchResults.length > 0 ? (
      searchResults.map((hit, idx) => (
        <FileNavRow
          key={`${hit.kind}:${hit.path}:${hit.name}`}
          kind={hit.kind}
          preselected={idx === preselectedIdx}
          active={hit.kind === 'file' && hit.path === activeEntry?.path}
          root={{
            role: 'button',
            tabIndex: 0,
            'data-testid': `pc-search-hit-${hit.kind}-${hit.name}`,
            onMouseEnter: () => dispatch({ type: 'setPreselectedIdx', index: idx }),
            onClick: () => {
              if (hit.kind === 'mixin' && props.onSelectStyleMixin) {
                props.onSelectStyleMixin({ file: hit.path, name: hit.name });
              } else {
                onSelectFile(hit.path, hit.kind === 'component' ? hit.name : undefined);
              }
              dispatch({ type: 'closeSearch' });
            },
          }}
          icon={<NodeGlyph kind={hit.kind} />}
          meta={
            hit.kind === 'file' || hit.kind === 'token'
              ? dirnameLabel(hit.path) || shortTargetTag(hit.target ?? '', hasMultipleTargets) || null
              : stripPcExt(hit.path.split('/').pop() ?? '')
          }
        >
          {hit.kind === 'file' || hit.kind === 'token'
            ? props.embedded
              ? hit.name
              : stripPcExt(hit.name)
            : hit.name}
        </FileNavRow>
      ))
    ) : (
      <div style={{ padding: '12px 12px', fontSize: 'var(--dw-textSmall, 12px)', color: 'var(--dw-ink-muted, var(--dw-muted))' }}>
        No matching files or symbols
      </div>
    )
  ) : (
    renderTreeNodes(tree, 0)
  );

  if (props.embedded) {
    return (
      <div
        data-testid="left-files-navigator"
        style={{
          flex: 1,
          minHeight: 0,
          display: 'flex',
          flexDirection: 'column',
          overflow: 'hidden',
        }}
      >
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            height: 32,
            padding: '0 8px 0 12px',
            flexShrink: 0,
          }}
        >
          <KitText role="micro" tone="faint">
            FILES
          </KitText>
          <div style={{ display: 'inline-flex', alignItems: 'center', gap: 2 }}>
            <RowIconAction
              root={{
                title: showSearchInput ? 'Close filter (Esc)' : 'Filter files (⌘P)',
                'aria-label': showSearchInput ? 'Close filter' : 'Filter files',
                'aria-pressed': showSearchInput,
                'data-testid': 'files-nav-search-toggle',
                onClick: (e) => {
                  e.stopPropagation();
                  const willOpen = !showSearchInput;
                  dispatch({ type: 'toggleSearch' });
                  if (willOpen) {
                    requestAnimationFrame(() => {
                      searchInputRef.current?.focus();
                    });
                  }
                },
              }}
            >
              <IconSearch />
            </RowIconAction>
            {onCreateFile ? (
              <RowIconAction
                root={{
                  title: 'New Paperclip File (.pc)',
                  'aria-label': 'New File',
                  'data-testid': 'files-nav-new-btn',
                  onClick: (e) => {
                    e.stopPropagation();
                    dispatch({ type: 'toggleCreating' });
                  },
                }}
              >
                <IconPlus />
              </RowIconAction>
            ) : null}
          </div>
        </div>
        {showSearchInput ? (
          <div style={{ padding: '2px 8px 6px', flexShrink: 0 }}>{searchInputEl}</div>
        ) : null}
        {createFileForm}
        {refactorNotice}
        <div
          style={{
            flex: 1,
            minHeight: 0,
            overflowY: 'auto',
            padding: '4px 8px 10px',
            display: 'flex',
            flexDirection: 'column',
            gap: 2,
          }}
        >
          {listContent}
        </div>
      </div>
    );
  }

  return (
    <SidebarSectionPanel
      collapsed={ui.collapsed}
      flush
      root={{ 'data-testid': 'left-files-navigator' }}
      body={{ style: { maxHeight: '240px' } }}
      toggleBtn={{
        'aria-expanded': !ui.collapsed,
        'data-testid': 'files-nav-collapse-btn',
        onClick: () => dispatch({ type: 'toggleCollapsed' }),
      }}
      chevron={<IconChevron open={!ui.collapsed} />}
      title={ui.collapsed ? stripPcExt(activeEntry?.path.split('/').pop() ?? 'Pages') : 'Pages'}
      actions={
        <>
          <RowIconAction
            root={{
              title: showSearchInput ? 'Close filter (Esc)' : 'Filter pages & symbols (⌘P)',
              'aria-label': showSearchInput ? 'Close filter' : 'Filter pages and symbols',
              'aria-pressed': showSearchInput,
              'data-testid': 'files-nav-search-toggle',
              onClick: (e) => {
                e.stopPropagation();
                const willOpen = !showSearchInput;
                dispatch({ type: 'toggleSearch' });
                if (willOpen) {
                  requestAnimationFrame(() => {
                    searchInputRef.current?.focus();
                  });
                }
              },
            }}
          >
            <IconSearch />
          </RowIconAction>
          {onCreateFile ? (
            <RowIconAction
              root={{
                title: 'New Paperclip Page (.pc)',
                'aria-label': 'New Page',
                'data-testid': 'files-nav-new-btn',
                onClick: (e) => {
                  e.stopPropagation();
                  dispatch({ type: 'toggleCreating' });
                },
              }}
            >
              <IconPlus />
            </RowIconAction>
          ) : null}
        </>
      }
    >
      {showSearchInput ? <div style={{ padding: '4px 12px 6px' }}>{searchInputEl}</div> : null}
      {createFileForm}
      {refactorNotice}
      {listContent}
    </SidebarSectionPanel>
  );
}
