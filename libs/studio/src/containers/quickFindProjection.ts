// Pure, zero-DOM QuickFind item projection from Paperclip project index, pages, and AI Standards.

import type { AiStandardsConfig, LeftPcPageEntry, QuickFindItem } from '@dotwork/ui/models';
import { buildQuickFindCommands } from './quickFindCommands.ts';
import type { PcProjectIndex } from '../session/types.ts';

export function formatTokenJsonValue(val: unknown): string {
  if (val == null) return '';
  if (typeof val === 'string' || typeof val === 'number' || typeof val === 'boolean') {
    return String(val);
  }
  if (Array.isArray(val)) return val.map(formatTokenJsonValue).filter(Boolean).join(', ');
  if (typeof val === 'object') {
    const obj = val as Record<string, unknown>;
    if (typeof obj.kind === 'string') {
      const args: string[] = [];
      for (let i = 0; i < 8; i += 1) {
        const key = `arg${i}`;
        if (!(key in obj)) break;
        args.push(formatTokenJsonValue(obj[key]));
      }
      if (args.length > 0) return `${obj.kind}(${args.join(', ')})`;
    }
    return Object.entries(obj)
      .map(([k, v]) => `${k}: ${formatTokenJsonValue(v)}`)
      .join(', ');
  }
  return '';
}

export interface ProjectQuickFindItemsInput {
  readonly pcIndex: PcProjectIndex | null | undefined;
  readonly pcPages: readonly LeftPcPageEntry[] | undefined;
  readonly standards: AiStandardsConfig;
  readonly leftPanelOpen: boolean;
  readonly rightPanelOpen: boolean;
}

export function projectQuickFindItems(input: ProjectQuickFindItemsInput): QuickFindItem[] {
  const { pcIndex, pcPages, standards, leftPanelOpen, rightPanelOpen } = input;
  const out: QuickFindItem[] = [];
  const seen = new Set<string>();
  const pushUnique = (item: QuickFindItem) => {
    const key = `${item.kind}:${item.id}`;
    if (seen.has(key)) return;
    seen.add(key);
    out.push(item);
  };

  const fileExportsMap = new Map<
    string,
    Array<{ kind: 'component' | 'token' | 'style'; name: string; detail?: string }>
  >();
  const addFileExport = (
    path: string,
    exp: { kind: 'component' | 'token' | 'style'; name: string; detail?: string },
  ) => {
    const list = fileExportsMap.get(path) ?? [];
    list.push(exp);
    fileExportsMap.set(path, list);
  };

  for (const c of pcIndex?.canvases ?? []) {
    for (const compName of c.components ?? []) {
      addFileExport(c.path, { kind: 'component', name: compName });
      const baseFile = c.path.split('/').pop() ?? c.path;
      const usedHits = pcIndex?.componentUsedBy?.[`${c.path}::${compName}`];
      pushUnique({
        id: `${c.path}#${compName}`,
        kind: 'component',
        name: compName,
        path: c.path,
        subtitle: baseFile,
        target: c.target,
        usageCount: usedHits ? usedHits.length : undefined,
      });
    }
  }

  for (const tf of pcIndex?.tokenFiles ?? []) {
    for (const [tokName, tokVal] of Object.entries(tf.tokens ?? {})) {
      const valStr = formatTokenJsonValue(tokVal);
      addFileExport(tf.path, { kind: 'token', name: tokName, detail: valStr });
      pushUnique({
        id: `${tf.path}#${tokName}`,
        kind: 'token',
        name: tokName,
        path: tf.path,
        subtitle: valStr,
        target: 'any',
        tokenValue: valStr,
      });
    }
  }

  for (const sl of pcIndex?.styleLibraries ?? []) {
    for (const styleName of sl.styles ?? []) {
      addFileExport(sl.path, { kind: 'style', name: styleName, detail: 'style' });
    }
  }

  const allFilePaths = new Map<string, { target?: string; isTokenFile?: boolean }>();
  for (const p of pcPages ?? []) allFilePaths.set(p.path, { target: p.target });
  for (const c of pcIndex?.canvases ?? []) {
    if (!allFilePaths.has(c.path)) allFilePaths.set(c.path, { target: c.target });
  }
  for (const tf of pcIndex?.tokenFiles ?? []) {
    allFilePaths.set(tf.path, { target: 'any', isTokenFile: true });
  }

  const folderMap = new Map<
    string,
    Array<{ name: string; path: string; isTokenFile?: boolean; countLabel?: string }>
  >();
  for (const [filePath, info] of allFilePaths.entries()) {
    const parts = filePath.split('/');
    const fileName = parts[parts.length - 1] ?? filePath;
    const folderPath = parts.length > 1 ? parts.slice(0, -1).join('/') : '';
    const exportsList = fileExportsMap.get(filePath) ?? [];

    pushUnique({
      id: filePath,
      kind: 'file',
      name: fileName,
      path: filePath,
      subtitle: folderPath ? `${folderPath}/` : info.isTokenFile ? 'tokens' : undefined,
      target: info.target,
      fileExports: exportsList,
    });

    if (folderPath) {
      const list = folderMap.get(folderPath) ?? [];
      const compCount = exportsList.filter((e) => e.kind === 'component').length;
      const tokCount = exportsList.filter((e) => e.kind === 'token').length;
      list.push({
        name: fileName,
        path: filePath,
        isTokenFile: info.isTokenFile,
        countLabel:
          compCount > 0
            ? `${compCount} ${compCount === 1 ? 'comp' : 'comps'}`
            : tokCount > 0
              ? `${tokCount} tokens`
              : undefined,
      });
      folderMap.set(folderPath, list);
    }
  }

  for (const [folderPath, children] of folderMap.entries()) {
    pushUnique({
      id: `folder:${folderPath}`,
      kind: 'folder',
      name: folderPath,
      path: folderPath,
      subtitle: `${children.length} ${children.length === 1 ? 'file' : 'files'}`,
      folderChildren: children.sort((a, b) => a.name.localeCompare(b.name)),
    });
  }

  for (const cmd of buildQuickFindCommands({
    standards,
    leftPanelOpen,
    rightPanelOpen,
  })) {
    pushUnique(cmd);
  }
  return out;
}
