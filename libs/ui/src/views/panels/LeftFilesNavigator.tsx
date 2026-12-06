import { useEffect, useMemo, useState } from 'react';
import { IconChevron, IconPlus } from '../../primitives/Icons.tsx';
import {
  FileNavDrawer,
  FileNavRow,
  FileNavSearch,
  RowIconAction,
} from '../../studio-ui.dotproj/pc/left-sidebar.pc.tsx';
import { BadgePill } from '../../studio-ui.dotproj/pc/primitives.pc.tsx';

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
  onSelectFile: (path: string, focusComponent?: string) => void;
  onCreateFile?: (relPath: string) => void;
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

function NodeGlyph(props: { kind: 'folder' | 'file' | 'component' | 'token' | 'mixin' }) {
  switch (props.kind) {
    case 'folder':
      return (
        <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <path d="M2 4.5A1.5 1.5 0 0 1 3.5 3h3l1.5 1.6h4.5A1.5 1.5 0 0 1 14 6.1v5.4a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.5v-7Z" />
        </svg>
      );
    case 'component':
      return (
        <svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <path d="M8 1.8 14.2 8 8 14.2 1.8 8 8 1.8Z" />
        </svg>
      );
    case 'token':
      return (
        <svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true">
          <circle cx="8" cy="8" r="4.2" />
        </svg>
      );
    case 'mixin':
      return (
        <svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <rect x="2.5" y="2.5" width="4.5" height="4.5" rx="1" />
          <rect x="9" y="9" width="4.5" height="4.5" rx="1" />
          <path d="M9 4.75h4.5M2.5 11.25H7" />
        </svg>
      );
    default:
      return (
        <svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <path d="M4 2.2h5.2L12.8 5.8v8H4v-11.6Z" />
          <path d="M9.2 2.2v3.6h3.6" />
        </svg>
      );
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

function dirnameLabel(path: string): string {
  const idx = path.lastIndexOf('/');
  return idx > 0 ? path.slice(0, idx) : '';
}

function shortTargetTag(target: string, showTargetBadge: boolean): string | null {
  if (!target) return null;
  if (target === 'any') return 'tokens';
  if (!showTargetBadge) return null;
  const parts = target.split('/');
  return parts[parts.length - 1] || target;
}

export function LeftFilesNavigator(props: LeftFilesNavigatorProps) {
  const { entries, activePath, symbols = [], onSelectFile, onCreateFile } = props;
  const [collapsed, setCollapsed] = useState(false);
  const [query, setQuery] = useState('');
  const [preselectedIdx, setPreselectedIdx] = useState(0);
  const [collapsedFolders, setCollapsedFolders] = useState<Record<string, boolean>>({});
  const [creating, setCreating] = useState(false);
  const [newFileName, setNewFileName] = useState('');

  const tree = useMemo(() => buildFolderTree(entries), [entries]);
  const hasMultipleTargets = useMemo(() => {
    const distinct = new Set(entries.map((e) => e.target).filter((t) => Boolean(t) && t !== 'any'));
    return distinct.size > 1;
  }, [entries]);

  const activeEntry = useMemo(
    () => entries.find((e) => e.path === activePath) ?? entries.find((e) => e.active) ?? entries[0] ?? null,
    [entries, activePath],
  );

  const searchResults = useMemo(() => {
    const q = query.trim();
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
  }, [entries, symbols, query]);

  useEffect(() => {
    setPreselectedIdx(0);
  }, [query, searchResults.length]);

  if (entries.length === 0 && !onCreateFile) {
    return null;
  }

  const handleSubmitNewFile = () => {
    const raw = newFileName.trim().replace(/^\/+/, '').replace(/^pc\//, '');
    if (!raw || !onCreateFile) {
      setCreating(false);
      setNewFileName('');
      return;
    }
    const normalized = raw.endsWith('.pc') ? raw : `${raw}.pc`;
    onCreateFile(normalized);
    setCreating(false);
    setNewFileName('');
    setCollapsed(false);
  };

  const renderTreeNodes = (nodes: Array<FolderTreeNode | FileTreeNode>, depth: number) =>
    nodes.map((node) => {
      if (node.kind === 'folder') {
        const isClosed = Boolean(collapsedFolders[node.fullPath]);
        return (
          <div key={`dir:${node.fullPath}`}>
            <FileNavRow
              depth={depth}
              kind="folder"
              root={{
                role: 'button',
                tabIndex: 0,
                'data-testid': `pc-folder-${node.fullPath}`,
                onClick: () =>
                  setCollapsedFolders((prev) => ({
                    ...prev,
                    [node.fullPath]: !prev[node.fullPath],
                  })),
              }}
              chevron={<IconChevron open={!isClosed} />}
              icon={<NodeGlyph kind="folder" />}
            >
              {node.name}
            </FileNavRow>
            {!isClosed ? renderTreeNodes(node.children, depth + 1) : null}
          </div>
        );
      }

      const isActive = node.entry.path === activeEntry?.path;
      const targetTag = shortTargetTag(node.entry.target, hasMultipleTargets);
      return (
        <FileNavRow
          key={`file:${node.entry.path}`}
          depth={depth}
          kind={node.entry.target === 'any' ? 'token' : 'file'}
          active={isActive}
          root={{
            role: 'button',
            tabIndex: 0,
            'aria-current': isActive ? 'page' : undefined,
            'data-testid': `pc-page-${node.entry.path}`,
            title: node.entry.path,
            onClick: () => onSelectFile(node.entry.path),
          }}
          icon={<NodeGlyph kind={node.entry.target === 'any' ? 'token' : 'file'} />}
          meta={targetTag ? <BadgePill>{targetTag}</BadgePill> : null}
        >
          {node.name}
        </FileNavRow>
      );
    });

  return (
    <FileNavDrawer
      collapsed={collapsed}
      root={{ 'data-testid': 'left-files-navigator' }}
      header={
        <>
          <button
            type="button"
            onClick={() => setCollapsed((c) => !c)}
            aria-expanded={!collapsed}
            data-testid="files-nav-collapse-btn"
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 5,
              border: 'none',
              background: 'transparent',
              color: 'inherit',
              padding: 0,
              cursor: 'pointer',
              fontSize: 11,
              fontWeight: 600,
              letterSpacing: '0.02em',
              flexShrink: 0,
            }}
          >
            <IconChevron open={!collapsed} />
            <span>{collapsed ? (activeEntry?.path.split('/').pop() ?? 'Pages') : 'Pages'}</span>
            <BadgePill>{entries.length}</BadgePill>
          </button>

          {!collapsed ? (
            <FileNavSearch
              root={{
                placeholder: 'Filter…',
                value: query,
                'aria-label': 'Filter pages, components, and tokens',
                'data-testid': 'files-nav-search',
                onChange: (e) => setQuery(e.target.value),
                onKeyDown: (e) => {
                  if (e.key === 'Escape') {
                    setQuery('');
                  } else if (e.key === 'ArrowDown' && searchResults.length > 0) {
                    e.preventDefault();
                    setPreselectedIdx((i) => Math.min(i + 1, searchResults.length - 1));
                  } else if (e.key === 'ArrowUp' && searchResults.length > 0) {
                    e.preventDefault();
                    setPreselectedIdx((i) => Math.max(i - 1, 0));
                  } else if (e.key === 'Enter' && searchResults.length > 0) {
                    e.preventDefault();
                    const hit = searchResults[preselectedIdx] ?? searchResults[0];
                    if (hit) {
                      onSelectFile(hit.path, hit.kind === 'component' ? hit.name : undefined);
                      setQuery('');
                    }
                  }
                },
              }}
            />
          ) : (
            <span style={{ flex: 1 }} />
          )}

          {onCreateFile ? (
            <RowIconAction
              root={{
                title: 'New Paperclip Page (.pc)',
                'aria-label': 'New Page',
                'data-testid': 'files-nav-new-btn',
                onClick: () => {
                  setCollapsed(false);
                  setCreating((v) => !v);
                  setNewFileName('');
                },
              }}
            >
              <IconPlus />
            </RowIconAction>
          ) : null}
        </>
      }
      body={
        <>
          {creating ? (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                handleSubmitNewFile();
              }}
              style={{ display: 'flex', gap: 4, padding: '2px 4px 4px' }}
            >
              <FileNavSearch
                root={{
                  autoFocus: true,
                  placeholder: 'pages/my-view.pc',
                  value: newFileName,
                  'data-testid': 'files-nav-new-input',
                  onChange: (e) => setNewFileName(e.target.value),
                  onKeyDown: (e) => {
                    if (e.key === 'Escape') {
                      setCreating(false);
                      setNewFileName('');
                    }
                  },
                  onBlur: () => {
                    if (!newFileName.trim()) setCreating(false);
                  },
                }}
              />
            </form>
          ) : null}

          {query.trim() ? (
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
                    onMouseEnter: () => setPreselectedIdx(idx),
                    onClick: () => {
                      onSelectFile(hit.path, hit.kind === 'component' ? hit.name : undefined);
                      setQuery('');
                    },
                  }}
                  icon={<NodeGlyph kind={hit.kind} />}
                  meta={
                    hit.kind === 'file'
                      ? dirnameLabel(hit.path) || shortTargetTag(hit.target ?? '', hasMultipleTargets) || null
                      : hit.path.split('/').pop()
                  }
                >
                  {hit.name}
                </FileNavRow>
              ))
            ) : (
              <div style={{ padding: '8px 10px', fontSize: 11, opacity: 0.55 }}>
                No matching pages or symbols
              </div>
            )
          ) : (
            renderTreeNodes(tree, 0)
          )}
        </>
      }
    />
  );
}
