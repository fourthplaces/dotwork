import crypto from 'node:crypto';
import fs from 'node:fs';
import type { IncomingMessage, ServerResponse } from 'node:http';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  connectOrSpawnDaemon,
  DraftOverlayController,
  resolveProjectRoot,
  stampJsxSourceAttributes,
  type DaemonHandle,
} from '@dotwork/bundler-core';
import { PcDepGraph } from './depGraph.ts';
import { createHmrRouter, type ServedJsEntry } from './hmrRouter.ts';
import {
  buildDevHtmlTags,
  renderDevBridgeModule,
  VIRTUAL_DEV_BRIDGE_ID,
} from './htmlInjector.ts';
import {
  dotworkBuild,
  hashText,
  realpathSafe,
  resolveMountIdentity,
  VIRTUAL_PC_CSS_SUFFIX,
} from './moduleCompiler.ts';
import { mountDotworkMiddlewares, validateLocalProxyRequest } from './overlayBridge.ts';
import { renderStageEntryModule, VIRTUAL_STAGE_BRIDGE_ID, VIRTUAL_STAGE_ENTRY_ID, type DotworkViteStageOptions } from './stage.ts';

export { PcDepGraph } from './depGraph.ts';
export { VIRTUAL_DEV_BRIDGE_ID } from './htmlInjector.ts';
export { dotworkBuild, resolveMountIdentity } from './moduleCompiler.ts';
export { validateLocalProxyRequest } from './overlayBridge.ts';
export {
  renderStageEntryModule,
  renderStageHtml,
  resolveStageEntryViteUrl,
  sanitizeComponentName,
  sanitizeStageEntryPath,
  VIRTUAL_STAGE_BRIDGE_ID,
  VIRTUAL_STAGE_ENTRY_ID,
  type DotworkViteStageOptions,
} from './stage.ts';

const pluginRequire = createRequire(import.meta.url);
const pluginDir = path.dirname(fileURLToPath(import.meta.url));

function resolveDotworkStagePackage(
  specifier: '@dotwork/code-runtime' | '@dotwork/stage-protocol',
): string | null {
  const bundledBridge = path.join(pluginDir, 'bridge.mjs');
  if (specifier === '@dotwork/code-runtime' && fs.existsSync(bundledBridge)) {
    return bundledBridge;
  }
  try {
    if (specifier === '@dotwork/code-runtime') {
      return pluginRequire.resolve('@dotwork/code-runtime');
    }
    const cr = pluginRequire.resolve('@dotwork/code-runtime');
    return createRequire(cr).resolve('@dotwork/stage-protocol');
  } catch {
    return null;
  }
}

export interface EditorHandoffOption {
  mode: 'tab' | 'deeplink' | 'event';
  label?: string;
  urlTemplate?: string;
  eventName?: string;
}

export interface DotworkViteOptions {
  /** Path to `.dotproj`, `dotwork.toml`, or `pc/` directory (auto-detected if omitted). */
  project?: string;
  /** Optional existing `dotwork-serve` endpoint URL (auto-spawned headlessly if omitted). */
  endpoint?: string;
  /** Optional explicit `dotwork-serve` binary path (dev server only). */
  binaryPath?: string;
  /** Optional explicit stateless `dotwork` CLI binary path (used by `vite build` `.pc` compilation). */
  cliBinaryPath?: string;
  /** Optional bearer token for authenticated local daemons. */
  token?: string;
  /** Optional CSS token prefix override (e.g. `"dw"`). */
  tokenPrefix?: string;
  /** Draft Take ref name (defaults to `"take/live-bar/default"`). */
  refName?: string;
  /** Stamp dev `data-dw-src` provenance onto hand-written JSX/TSX elements (default `true`). */
  stampHostJsx?: boolean;
  /** Auto-inject the Shadow-DOM Live Design Bar into dev HTML (default `true`). */
  injectBar?: boolean;
  /** Hydrate Git history into `GraphHistoryStore` on startup (default `false`). */
  importGitHistory?: boolean;
  /** Optional pluggable destination for the "Open in Studio" affordance. */
  editor?: EditorHandoffOption | string | false;
  /** Dev-only isolated Dotwork Studio stage route (`/__dotwork/stage` by default). */
  stage?: DotworkViteStageOptions | boolean;
}

/** Minimal structural Vite types so `@dotwork/vite` compiles without forcing a Vite dep in core checks. */
export interface ViteModuleNodeLike {
  id: string | null;
  url: string;
  file: string | null;
  type: 'js' | 'css';
  isSelfAccepting?: boolean;
  acceptedHmrDeps?: Set<ViteModuleNodeLike>;
  importers: Set<ViteModuleNodeLike>;
}

export interface ViteDevServerLike {
  config: { root: string };
  middlewares: {
    use(
      route: string,
      fn: (req: IncomingMessage, res: ServerResponse, next: () => void) => void,
    ): void;
  };
  moduleGraph: {
    idToModuleMap?: Map<string, ViteModuleNodeLike>;
    getModulesByFile(file: string): Set<ViteModuleNodeLike> | undefined;
    getModuleById(id: string): ViteModuleNodeLike | undefined;
    invalidateModule(
      mod: ViteModuleNodeLike,
      seen?: Set<ViteModuleNodeLike>,
      timestamp?: number,
      isHmr?: boolean,
    ): void;
  };
  watcher?: {
    add(paths: string | string[]): void;
  };
  ws: {
    send(payload: Record<string, unknown>): void;
  };
  transformIndexHtml?(url: string, html: string, originalUrl?: string): Promise<string>;
  httpServer?: {
    once(event: string, listener: () => void): void;
  } | null;
}

export interface DotworkVitePlugin {
  name: string;
  apply: 'serve' | 'build';
  enforce?: 'pre' | 'post';
  configResolved?(config: { root: string }): void;
  configureServer?(server: ViteDevServerLike): Promise<void> | void;
  handleHotUpdate?(ctx: {
    file: string;
    server: ViteDevServerLike;
    modules: ViteModuleNodeLike[];
  }): Promise<ViteModuleNodeLike[] | void> | ViteModuleNodeLike[] | void;
  resolveId?(
    source: string,
    importer?: string,
  ): Promise<string | { id: string } | null> | string | null;
  load?(id: string): Promise<string | null> | string | null;
  transform?(code: string, id: string): { code: string; map: null } | null;
  transformIndexHtml?(
    html?: string,
    ctx?: { path?: string; originalUrl?: string },
  ): Array<{
    tag: string;
    attrs?: Record<string, string | boolean>;
    children?: string;
    injectTo?: 'head' | 'body' | 'head-prepend' | 'body-prepend';
  }>;
}

/**
 * Batteries-included Vite plugin pair for Dotwork:
 * - `dotworkServe` (`apply: 'serve'`): Live Design Bar, Draft Take HMR, JSX source stamping, local proxy
 * - `dotworkBuild` (`apply: 'build'`): Stateless zero-daemon `.pc` production compiler (0 dev bytes!)
 */
export function dotwork(options: DotworkViteOptions = {}): DotworkVitePlugin[] {
  return [dotworkServe(options), dotworkBuild(options)];
}

/**
 * Dev-only Vite plugin (`apply: 'serve'`) for the Embedded Dotwork Live Design Bar.
 * Composed cleanly across 7 modules: `stage`, `depGraph`, `htmlInjector`, `moduleCompiler`,
 * `overlayBridge`, `hmrRouter`, and `index`.
 */
export function dotworkServe(options: DotworkViteOptions = {}): DotworkVitePlugin {
  let rootDir = process.cwd();
  let daemon: DaemonHandle | null = null;
  let overlay: DraftOverlayController | null = null;
  let initPromise: Promise<DraftOverlayController> | null = null;
  let activeServer: ViteDevServerLike | null = null;
  let activeUnsub: (() => void) | null = null;
  let serverClosed = false;
  let detachedOnce = false;
  const watchedDirs = new Set<string>();
  const lastServedJs = new Map<string, ServedJsEntry>();
  const depGraph = new PcDepGraph();
  const hmrProducerEpoch = crypto.randomUUID();

  const detachOverlay = (targetCtrl?: DraftOverlayController) => {
    if (targetCtrl && overlay !== targetCtrl) return;
    if (overlay) detachedOnce = true;
    const [prevUnsub, prevOverlay, prevDaemon] = [activeUnsub, overlay, daemon];
    activeUnsub = overlay = initPromise = daemon = null;
    prevUnsub?.();
    prevOverlay?.stopEventStream();
    void prevDaemon?.close();
  };

  const attachOverlay = (ctrl: DraftOverlayController) => {
    activeUnsub?.();
    activeUnsub = null;
    if (!activeServer || serverClosed) return;
    for (const dir of ctrl.pcDirs) {
      if (!watchedDirs.has(dir)) {
        watchedDirs.add(dir);
        activeServer.watcher?.add?.(dir);
      }
    }
    activeUnsub = ctrl.onUpdate((ev) => {
      if (ev.kind === 'session_closed') { detachOverlay(ctrl); return; }
      if (activeServer) void hmrRouter.enqueueSurgicalHmr(activeServer, ev);
    });
    if (detachedOnce) {
      detachedOnce = false;
      const catchUp = (ctrl.getManifest()?.pcFiles ?? []).map((p) => (p.startsWith('pc/') ? p : `pc/${p}`));
      if (catchUp.length > 0) {
        void hmrRouter.enqueueSurgicalHmr(activeServer, {
          kind: 'draft_updated',
          treeSha256: ctrl.effectiveTreeSha(),
          mode: ctrl.getMode(),
          changedPaths: catchUp,
          refName: ctrl.refName,
          sessionId: ctrl.daemon.sessionId,
        });
      }
    }
  };

  const ensureOverlay = async (): Promise<DraftOverlayController> => {
    if (overlay) return overlay;
    if (!initPromise) {
      initPromise = (async () => {
        try {
          const projectRoot = resolveProjectRoot(rootDir, options.project);
          const nextDaemon = await connectOrSpawnDaemon({
            projectRoot,
            endpoint: options.endpoint ?? process.env.DOTWORK_SERVER_URL,
            binaryPath: options.binaryPath,
            token: options.token,
            importGitHistory: options.importGitHistory ?? false,
          });
          const nextOverlay = new DraftOverlayController({
            daemon: nextDaemon,
            refName: options.refName,
            tokenPrefix: options.tokenPrefix,
          });
          await nextOverlay.refreshManifest();
          if (serverClosed) {
            nextOverlay.stopEventStream();
            void nextDaemon.close();
            initPromise = null;
            return nextOverlay;
          }
          daemon = nextDaemon;
          overlay = nextOverlay;
          attachOverlay(nextOverlay);
          nextOverlay.startEventStream();
          return nextOverlay;
        } catch (err) {
          initPromise = null;
          throw err;
        }
      })();
    }
    return initPromise;
  };

  const hmrRouter = createHmrRouter({
    hmrProducerEpoch,
    getRootDir: () => rootDir,
    getOverlay: () => overlay,
    lastServedJs,
    depGraph,
  });

  return {
    name: 'dotwork-live-design-bar',
    apply: 'serve',
    enforce: 'pre',

    configResolved(config) {
      rootDir = config.root;
    },

    async configureServer(server) {
      rootDir = server.config.root;
      activeServer = server;
      serverClosed = false;
      watchedDirs.clear();
      const ctrl = await ensureOverlay();
      if (!activeUnsub) attachOverlay(ctrl);

      server.httpServer?.once('close', () => {
        serverClosed = true;
        detachOverlay();
      });

      mountDotworkMiddlewares({
        server,
        options,
        hmrProducerEpoch,
        ensureOverlay,
      });
    },

    async handleHotUpdate(ctx) {
      let activeOverlay = overlay;
      if (!activeOverlay) {
        try {
          activeOverlay = await ensureOverlay();
        } catch {
          return;
        }
      }
      const target = activeOverlay.resolvePcTarget(ctx.file);
      if (!target) return;
      activeOverlay.clearCache();
      const sync = await activeOverlay.syncDiskPcFile(target.pcRel);
      if (sync.error) {
        console.warn(`[dotwork-vite] Failed to sync disk edit for ${target.pcRel}: ${sync.error}`);
        ctx.server.ws.send({
          type: 'custom',
          event: 'dotwork:sync-error',
          data: { pcPath: target.pcRel, error: sync.error },
        });
        return [];
      }
      if (!sync.supported) {
        return [];
      }
      if (!sync.ingested) {
        await hmrRouter.enqueueSurgicalHmr(ctx.server, {
          kind: 'draft_updated',
          treeSha256: activeOverlay.effectiveTreeSha(),
          mode: activeOverlay.getMode(),
          changedPaths: [`pc/${target.pcRel}`],
        });
      }
      return [];
    },

    resolveId(source, importer) {
      if (source === VIRTUAL_DEV_BRIDGE_ID) {
        return source;
      }
      if (options.stage !== false) {
        if (source === VIRTUAL_STAGE_ENTRY_ID || source === VIRTUAL_STAGE_BRIDGE_ID) {
          return source;
        }
        if (source === '@dotwork/code-runtime' || source === '@dotwork/stage-protocol') {
          return resolveDotworkStagePackage(source);
        }
      }
      if (source.endsWith(VIRTUAL_PC_CSS_SUFFIX)) {
        return source;
      }
      const [sourceClean, sourceQuery = ''] = source.split('?');
      if (sourceClean!.endsWith('.pc')) {
        let resolved: string | null = null;
        if (sourceClean!.startsWith('/@fs/')) {
          resolved = `/${sourceClean!.slice('/@fs/'.length)}`;
        } else if (sourceClean!.startsWith('/')) {
          resolved = fs.existsSync(sourceClean!)
            ? sourceClean!
            : path.resolve(rootDir, sourceClean!.slice(1));
        } else if (importer) {
          const importerDir = path.dirname(importer.split('?')[0]!);
          resolved = path.resolve(importerDir, sourceClean!);
        }
        if (resolved) {
          const params = sourceQuery ? new URLSearchParams(sourceQuery) : null;
          const takeParam = params?.get('take')?.trim();
          return takeParam ? `${resolved}?take=${encodeURIComponent(takeParam)}` : resolved;
        }
      }
      if (importer) {
        const importerClean = importer.split('?')[0]!;
        const importerDir = path.dirname(importerClean);
        if (source.endsWith('.pc.css')) {
          const absCss = path.resolve(importerDir, source);
          const absPc = absCss.slice(0, -'.css'.length);
          if (!fs.existsSync(absCss) && fs.existsSync(absPc)) {
            return `${absPc}${VIRTUAL_PC_CSS_SUFFIX}`;
          }
        }
        if (source.endsWith('.pc.tsx')) {
          const absTsx = path.resolve(importerDir, source);
          const absPc = absTsx.slice(0, -'.tsx'.length);
          if (!fs.existsSync(absTsx) && fs.existsSync(absPc)) {
            return absPc;
          }
        }
        const ctx = this as {
          resolve?: (
            s: string,
            imp?: string,
            opts?: { skipSelf?: boolean },
          ) => Promise<{ id: string } | null>;
        };
        if (
          importerClean.endsWith('.pc') &&
          !source.startsWith('.') &&
          !source.startsWith('/') &&
          !source.startsWith('\0') &&
          typeof ctx?.resolve === 'function'
        ) {
          return ctx.resolve(source, path.join(rootDir, '__dotwork_surface_root__.ts'), {
            skipSelf: true,
          });
        }
      }
      return null;
    },

    async load(id) {
      if (id === VIRTUAL_DEV_BRIDGE_ID) {
        return renderDevBridgeModule();
      }
      if (options.stage !== false) {
        if (id === VIRTUAL_STAGE_BRIDGE_ID) {
          return "export { attachDomCanvasBridge, computeRevealOverrides } from '@dotwork/code-runtime';\n";
        }
        if (id === VIRTUAL_STAGE_ENTRY_ID) {
          const active = await ensureOverlay();
          const stageCfg: DotworkViteStageOptions =
            typeof options.stage === 'object' && options.stage !== null ? options.stage : {};
          const relPcDir = path.relative(path.resolve(rootDir), path.resolve(active.pcDir)).replace(/\\/g, '/');
          const pcDirVitePrefix = relPcDir.startsWith('..')
            ? `/@fs/${path.resolve(active.pcDir).replace(/\\/g, '/').replace(/^\/+/, '')}`
            : relPcDir
              ? `/${relPcDir.replace(/^\/+/, '')}`
              : '/';
          const wrapperModuleId = stageCfg.wrapper
            ? stageCfg.wrapper.startsWith('/') || stageCfg.wrapper.startsWith('.')
              ? '/' +
                path
                  .relative(path.resolve(rootDir), path.resolve(rootDir, stageCfg.wrapper))
                  .replace(/\\/g, '/')
                  .replace(/^\/+/, '')
              : stageCfg.wrapper
            : null;
          return renderStageEntryModule({
            pcDirVitePrefix,
            bridgeModuleId: VIRTUAL_STAGE_BRIDGE_ID,
            wrapperModuleId,
            extraImports: stageCfg.imports,
          });
        }
      }

      const activeOverlay = overlay ?? (await ensureOverlay());
      if (!activeOverlay) return null;

      const [cleanId, rawQuery = ''] = id.split('?');
      const queryParams = rawQuery ? new URLSearchParams(rawQuery) : null;
      const takeOverride = queryParams?.get('take')?.trim() || undefined;
      const mountIdentity = resolveMountIdentity(takeOverride, activeOverlay.refName);

      const virtualCssKey = VIRTUAL_PC_CSS_SUFFIX.slice(1);
      if (id.endsWith(VIRTUAL_PC_CSS_SUFFIX) || Boolean(queryParams?.has(virtualCssKey))) {
        const pcAbs = cleanId!;
        const target = activeOverlay.resolvePcTarget(pcAbs);
        if (!target) return null;
        const compiled = await activeOverlay.compilePc(target.pcRel, undefined, true, takeOverride);
        if (!compiled.ok) {
          throw new Error(
            `Dotwork CSS compile failed for ${target.pcRel}: ${compiled.error ?? 'compile failed'}`,
          );
        }
        return compiled.css ?? '';
      }

      const pcTarget = activeOverlay.resolvePcTargetWithDir(id);
      if (pcTarget) {
        const isDirectPc = cleanId!.endsWith('.pc');
        const cssImportPath = isDirectPc
          ? takeOverride
            ? `${cleanId}?take=${encodeURIComponent(takeOverride)}&${virtualCssKey}`
            : `${cleanId}${VIRTUAL_PC_CSS_SUFFIX}`
          : `./${path.basename(pcTarget.pcRel)}.css${takeOverride ? `?take=${encodeURIComponent(takeOverride)}` : ''}`;
        const compiled = await activeOverlay.compilePc(pcTarget.pcRel, cssImportPath, true, takeOverride);
        if (!compiled.ok) {
          throw new Error(
            `Dotwork compile failed for ${pcTarget.pcRel}: ${compiled.error ?? 'compile failed'}`,
          );
        }
        if (pcTarget.kind === 'css') {
          return compiled.css ?? '';
        }
        const outCode = isDirectPc
          ? (compiled.js ?? compiled.tsx ?? '')
          : (compiled.tsx ?? '');
        const resolvedRef = compiled.refName || takeOverride || activeOverlay.effectiveRefName();
        lastServedJs.set(`${mountIdentity}|${pcTarget.pcDir}|${pcTarget.pcRel}`, {
          hash: hashText(outCode),
          cssImportPath,
          isDirectPc,
          mountIdentity,
          resolvedRef,
        });
        depGraph.record(resolvedRef, pcTarget.pcRel, compiled.dependencies, outCode);
        return outCode;
      }

      const overlaidWsPath = activeOverlay.resolveOverlaidHostPath(id);
      if (overlaidWsPath) {
        const overlaid = await activeOverlay.readOverlaidFile(overlaidWsPath);
        if (overlaid.kind === 'present') {
          return overlaid.text;
        }
        if (overlaid.kind === 'removed') {
          throw new Error(
            `[dotwork] File "${overlaidWsPath}" was deleted in Draft Take "${activeOverlay.refName}".`,
          );
        }
        if (overlaid.kind === 'error') {
          throw new Error(`[dotwork] ${overlaid.error}`);
        }
      }

      return null;
    },

    transform(code, id) {
      if (options.stampHostJsx === false) return null;
      const cleanId = id.split('?')[0]!;
      if (
        cleanId.includes('/node_modules/') ||
        cleanId.endsWith('.pc') ||
        cleanId.endsWith('.pc.tsx') ||
        (!cleanId.endsWith('.tsx') && !cleanId.endsWith('.jsx'))
      ) {
        return null;
      }
      const rel = path.relative(realpathSafe(rootDir), realpathSafe(cleanId)).replace(/\\/g, '/');
      const stamped = stampJsxSourceAttributes(code, rel);
      if (stamped === code) return null;
      return { code: stamped, map: null };
    },

    transformIndexHtml(_html, ctx) {
      return buildDevHtmlTags(options, ctx);
    },
  };
}
