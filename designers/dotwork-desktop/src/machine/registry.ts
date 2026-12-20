import {
  RenderEngineRegistry,
  type DropSourceKind,
  type RenderEnginePlugin,
} from '@dotwork/stage-protocol';
import { htmlEnginePlugin } from '@dotwork/html-host';
import { brushworkEnginePlugin } from '@dotwork/particle-host';
import { skinEnginePlugin } from '@dotwork/render-host';
import { createTargetProject, type StudioProject } from '@dotwork/studio/metal';
import type { OpenedTab } from './types';

export function uint8ToBase64(bytes: Uint8Array): string {
  let binary = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

export function inferDropSourceKind(filename: string): DropSourceKind {
  const ext = filename.split('.').pop()?.toLowerCase() ?? '';
  if (ext === 'pdf') return 'pdf';
  if (ext === 'svg') return 'svg';
  if (['png', 'jpg', 'jpeg', 'webp', 'gif', 'avif', 'heic'].includes(ext)) return 'image';
  if (['mov', 'mp4', 'm4v', 'webm'].includes(ext)) return 'video';
  if (['mp3', 'wav', 'm4a', 'ogg', 'flac'].includes(ext)) return 'audio';
  if (ext === 'pc') return 'pc';
  if (['md', 'txt', 'json'].includes(ext)) return 'text';
  if (['glb', 'gltf', 'obj', 'usdz'].includes(ext)) return 'model3d';
  return 'unknown';
}

let cachedBaseRegistry: RenderEngineRegistry | null = null;
const customRegistryCache = new WeakMap<readonly RenderEnginePlugin[], RenderEngineRegistry>();

function getBaseRegistry(): RenderEngineRegistry {
  if (!cachedBaseRegistry) {
    const reg = new RenderEngineRegistry();
    reg.register(brushworkEnginePlugin);
    reg.register(skinEnginePlugin);
    reg.register(htmlEnginePlugin);
    cachedBaseRegistry = reg;
  }
  return cachedBaseRegistry;
}

export function buildRegistryForSession(
  customPluginsBySession: Readonly<Record<string, readonly RenderEnginePlugin[]>>,
  sessionId?: string | null,
): RenderEngineRegistry {
  const extras = sessionId ? customPluginsBySession[sessionId] : undefined;
  if (!extras || extras.length === 0) {
    return getBaseRegistry();
  }
  const cached = customRegistryCache.get(extras);
  if (cached) {
    return cached;
  }
  const reg = new RenderEngineRegistry();
  reg.register(brushworkEnginePlugin);
  reg.register(skinEnginePlugin);
  reg.register(htmlEnginePlugin);
  for (const extra of extras) {
    reg.register(extra);
  }
  customRegistryCache.set(extras, reg);
  return reg;
}

export function resolveTargetId(
  tab: { targetId?: string | null; engine?: string | null; renderModuleId?: string | null },
  registry: RenderEngineRegistry,
): string {
  if (tab.targetId && registry.get(tab.targetId)) return tab.targetId;
  if (tab.engine && registry.get(tab.engine)) return tab.engine;
  if (tab.targetId) return tab.targetId;
  const caps = registry.capabilities();
  if (tab.engine === 'html') {
    return caps.find((c) => c.surfaceKind === 'dom')?.targetId ?? 'html';
  }
  if (tab.renderModuleId || tab.engine === 'render-module') {
    return (
      caps.find((c) => c.clockModel === 'scrubbable' && c.surfaceKind === 'canvas')?.targetId ??
      skinEnginePlugin.targetId
    );
  }
  return (
    caps.find((c) => c.clockModel === 'simulation' && c.surfaceKind === 'canvas')?.targetId ??
    brushworkEnginePlugin.targetId
  );
}

export function defaultEntryForTarget(targetId: string, registry: RenderEngineRegistry): string {
  const cap = registry.get(targetId)?.capabilities;
  if (cap?.defaultEntryFile) return cap.defaultEntryFile;
  const stem = (targetId.split('/').pop() ?? 'main').replace(/[^a-z0-9_-]/gi, '') || 'main';
  return `${stem}.pc`;
}

export function toStudioProject(tab: OpenedTab, registry: RenderEngineRegistry): StudioProject {
  const collectionTitle = tab.path.split('/').pop() ?? 'Project';
  const tid = resolveTargetId(tab, registry);
  const cap = registry.get(tid)?.capabilities;
  const surfaceKind = cap?.surfaceKind ?? (tab.engine === 'html' ? 'dom' : 'canvas');
  return createTargetProject({
    id: `desktop-${tab.sessionId}`,
    title: tab.title,
    targetId: tid,
    surfaceKind,
    pcPath: tab.activePcPath ?? defaultEntryForTarget(tid, registry),
    renderModuleId: tab.renderModuleId ?? null,
    collectionTitle,
    badge: cap?.categoryLabel ?? tid,
  });
}
