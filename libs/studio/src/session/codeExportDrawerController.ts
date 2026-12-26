// Universal Engine-Aware Code & Export Drawer controller.
// Wraps Tinkertank `codeExportDrawer.machine`, composes engine-declared `exportFormats`
// alongside session Paperclip multi-target codegen and universal bundle/PNG downloads,
// and performs zero target-specific branching in Studio core.

import type { RenderEngineRegistry, StageHost } from '@dotwork/stage-protocol';
import { selectActiveProject, selectAuthoredBook } from '../app/selectors.ts';
import {
  formatByteCount,
  formatExportArtifactMeta,
  resolveDefaultFormatId,
  resolveExportFormats,
  type ExportDrawerFormat,
} from '../domains/export/exportCatalog.ts';
import {
  createCodeExportDrawerContext,
  type CedUiView,
  type CodeExportDrawerContextHandle,
} from '../machines/contexts/codeExportDrawer.gen.ts';
import { codeExportDrawerPure } from '../machines/contexts/codeExportDrawer.pure.ts';
import type { StudioRuntime } from '../studio/studioRuntime.ts';
import type { DotworkSessionClient } from './client.ts';
import type { ExportDotworkResult } from './types.ts';

export interface CodeExportDownloadPayload {
  readonly filename: string;
  readonly mimeType: string;
  readonly text?: string;
  readonly bytes?: Uint8Array;
}

export interface CodeExportDrawerController {
  readonly ctx: CodeExportDrawerContextHandle;
  getSnapshot(): CedUiView;
  isOpen(): boolean;
  open(preferredFormatId?: string): boolean;
  close(): void;
  toggle(): boolean;
  subscribe(listener: () => void): () => void;
  dispose(): void;
}

export interface CodeExportDrawerControllerDeps {
  readonly studio: StudioRuntime;
  readonly engineRegistry: RenderEngineRegistry;
  readonly getSessionClient: () => DotworkSessionClient | null;
  readonly getHost: () => StageHost | null;
  readonly getActivePcPath: () => string | null;
  readonly exportDotwork: () => Promise<ExportDotworkResult | null>;
  readonly capturePreviewPngAsync: () => Promise<string | null>;
  /** Dismisses any active canvas preview (Compare / Variations / History) and awaits live restore. */
  readonly ensureLiveCanvas?: () => Promise<
    { readonly ok: true } | { readonly ok: false; readonly error: string } | void
  >;
  /** Synchronous pre-open hook (kept for lightweight callers/tests). */
  readonly onBeforeOpen?: () => void;
  readonly onDownload?: (payload: CodeExportDownloadPayload) => void;
}

type CachedArtifact = {
  readonly filename: string;
  readonly mimeType: string;
  readonly files: ReadonlyArray<{ filename: string; language: string; code: string }>;
  readonly bytes?: Uint8Array;
  readonly isBinary: boolean;
};

function parseDataUrl(dataUrl: string): { mimeType: string; bytes: Uint8Array } | null {
  const idx = dataUrl.indexOf(',');
  if (idx < 0) return null;
  const header = dataUrl.slice(0, idx);
  const payload = dataUrl.slice(idx + 1);
  const mimeMatch = header.match(/^data:([^;,]+)/i);
  const mimeType = mimeMatch?.[1]?.toLowerCase() ?? 'application/octet-stream';
  const isBase64 = /;base64(?:$|;)/i.test(header);
  if (isBase64) {
    try {
      if (typeof atob === 'function') {
        const bin = atob(payload);
        const out = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i += 1) out[i] = bin.charCodeAt(i);
        return { mimeType, bytes: out };
      }
      if (typeof Buffer !== 'undefined') {
        return { mimeType, bytes: new Uint8Array(Buffer.from(payload, 'base64')) };
      }
    } catch {
      return null;
    }
    return null;
  }
  try {
    const decoded = decodeURIComponent(payload);
    if (typeof TextEncoder !== 'undefined') {
      return { mimeType, bytes: new TextEncoder().encode(decoded) };
    }
    if (typeof Buffer !== 'undefined') {
      return { mimeType, bytes: new Uint8Array(Buffer.from(decoded, 'utf8')) };
    }
  } catch {
    return null;
  }
  return null;
}

function defaultBrowserDownload(payload: CodeExportDownloadPayload): void {
  if (typeof document === 'undefined' || typeof URL === 'undefined' || typeof Blob === 'undefined') {
    return;
  }
  const blobPart: BlobPart = payload.bytes
    ? new Uint8Array(payload.bytes)
    : (payload.text ?? '');
  const blob = new Blob([blobPart], { type: payload.mimeType || 'application/octet-stream' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = payload.filename || 'export';
  a.style.display = 'none';
  document.body.appendChild(a);
  a.click();
  a.remove();
  queueMicrotask(() => URL.revokeObjectURL(url));
}

export function createCodeExportDrawerController(
  deps: CodeExportDrawerControllerDeps,
): CodeExportDrawerController {
  const { studio, engineRegistry } = deps;
  const ctx = createCodeExportDrawerContext({
    pure: codeExportDrawerPure,
    group: studio.group,
    enforceProperties: true,
  });

  let activeFormats: ExportDrawerFormat[] = [];
  const artifactCache = new Map<string, CachedArtifact>();
  let lastFormatId: string | null = null;
  let reqGen = 0;
  let disposed = false;

  const triggerDownload = (payload: CodeExportDownloadPayload) => {
    if (deps.onDownload) {
      deps.onDownload(payload);
    } else {
      defaultBrowserDownload(payload);
    }
  };

  const loadFormat = async (formatId: string) => {
    reqGen += 1;
    const myGen = reqGen;
    const fmt = activeFormats.find((f) => f.id === formatId);
    if (!fmt) {
      ctx.in.artifactFailed({ formatId, error: `Unknown export format "${formatId}".` });
      return;
    }
    lastFormatId = fmt.id;

    const st = studio.getState();
    const activePcPath = deps.getActivePcPath() ?? st.session.activePcPath ?? null;
    const client = deps.getSessionClient();
    const host = deps.getHost();

    try {
      // 1. Engine-declared production format (`RenderEnginePlugin.exportFormats` + `host.authoring.exportArtifact`)
      if (fmt.source === 'engine') {
        if (deps.ensureLiveCanvas) {
          const liveRes = await deps.ensureLiveCanvas();
          if (disposed || myGen !== reqGen) return;
          if (liveRes && !liveRes.ok) {
            ctx.in.artifactFailed({ formatId, error: liveRes.error });
            return;
          }
        }
        const liveHost = deps.getHost();
        const engineId = fmt.engineFormatId ?? fmt.id;
        if (typeof liveHost?.authoring?.exportArtifact !== 'function') {
          ctx.in.artifactFailed({
            formatId,
            error: `Active engine does not expose an artifact exporter for "${fmt.label}".`,
          });
          return;
        }
        const res = await liveHost.authoring.exportArtifact(engineId);
        if (disposed || myGen !== reqGen) return;
        if (!res) {
          ctx.in.artifactFailed({
            formatId,
            error: `Engine returned no artifact for "${fmt.label}".`,
          });
          return;
        }
        const filename = res.filename || fmt.filename;
        const mimeType = res.mimeType || fmt.mimeType;
        if (fmt.binary || (res.bytes && !res.text)) {
          const byteLen = res.bytes?.byteLength ?? 0;
          const summary =
            res.text?.trim() ||
            `Binary ${fmt.label} archive ready to download (${filename}${byteLen > 0 ? ` · ${formatByteCount(byteLen)}` : ''}).`;
          artifactCache.set(formatId, {
            filename,
            mimeType,
            files: [],
            bytes: res.bytes,
            isBinary: true,
          });
          ctx.in.artifactLoaded({
            formatId,
            files: [],
            activeFilename: filename,
            isBinary: true,
            binarySummary: summary,
            metaText: formatExportArtifactMeta({ filename, byteSize: byteLen, binary: true }),
          });
          return;
        }
        const code = res.text ?? '';
        const files = [{ filename, language: res.language ?? fmt.language, code }];
        artifactCache.set(formatId, {
          filename,
          mimeType,
          files,
          bytes: res.bytes,
          isBinary: false,
        });
        ctx.in.artifactLoaded({
          formatId,
          files,
          activeFilename: filename,
          isBinary: false,
          binarySummary: '',
          metaText: formatExportArtifactMeta({ filename, text: code, binary: false }),
        });
        return;
      }

      // 2. Session Paperclip multi-target codegen (`GET /pc/compile`)
      if (fmt.source === 'pcTarget') {
        if (!client || !fmt.pcTarget) {
          ctx.in.artifactFailed({
            formatId,
            error: 'Multi-target code generation requires an active Studio session.',
          });
          return;
        }
        const compiled = await client.compilePcTarget(fmt.pcTarget, activePcPath);
        if (disposed || myGen !== reqGen) return;
        if (!compiled || compiled.files.length === 0) {
          ctx.in.artifactFailed({
            formatId,
            error: `No files emitted for target "${fmt.label}".`,
          });
          return;
        }
        const first = compiled.files[0]!;
        artifactCache.set(formatId, {
          filename: first.filename,
          mimeType: fmt.mimeType,
          files: compiled.files,
          isBinary: false,
        });
        ctx.in.artifactLoaded({
          formatId,
          files: compiled.files,
          activeFilename: first.filename,
          isBinary: false,
          binarySummary: '',
          metaText: formatExportArtifactMeta({
            filename: first.filename,
            text: first.code,
            binary: false,
          }),
        });
        return;
      }

      // 3. Raw Paperclip `.pc` source (`GET /pc/{path}`)
      if (fmt.source === 'pcSource') {
        if (!client || !activePcPath) {
          ctx.in.artifactFailed({ formatId, error: 'No active .pc file to inspect.' });
          return;
        }
        const source = await client.readPcFile(activePcPath);
        if (disposed || myGen !== reqGen) return;
        if (source == null) {
          ctx.in.artifactFailed({ formatId, error: `Could not read "${activePcPath}".` });
          return;
        }
        const files = [{ filename: fmt.filename, language: 'paperclip', code: source }];
        artifactCache.set(formatId, {
          filename: fmt.filename,
          mimeType: fmt.mimeType,
          files,
          isBinary: false,
        });
        ctx.in.artifactLoaded({
          formatId,
          files,
          activeFilename: fmt.filename,
          isBinary: false,
          binarySummary: '',
          metaText: formatExportArtifactMeta({
            filename: fmt.filename,
            text: source,
            binary: false,
          }),
        });
        return;
      }

      // 4. Universal `.dotwork` portable bundle (lazy-built on Download click so tab switch is 0ms)
      if (fmt.source === 'dotworkBundle') {
        artifactCache.set(formatId, {
          filename: fmt.filename,
          mimeType: fmt.mimeType,
          files: [],
          isBinary: true,
        });
        ctx.in.artifactLoaded({
          formatId,
          files: [],
          activeFilename: fmt.filename,
          isBinary: true,
          binarySummary:
            'Portable .dotwork bundle containing compiled shaders, skins, assets, and manifest for Web, Metal (iOS/macOS), and Android players. Click Download to build and save.',
          metaText: formatExportArtifactMeta({ filename: fmt.filename, binary: true }),
        });
        return;
      }

      // 5. Offline Authored BookDocument JSON (includes all committed local overrides at active cursor)
      if (fmt.source === 'bookJson') {
        const book = selectAuthoredBook(st);
        if (!book) {
          ctx.in.artifactFailed({ formatId, error: 'No scene document loaded yet.' });
          return;
        }
        const jsonText = JSON.stringify(book, null, 2);
        const files = [{ filename: fmt.filename, language: 'json', code: jsonText }];
        artifactCache.set(formatId, {
          filename: fmt.filename,
          mimeType: fmt.mimeType,
          files,
          isBinary: false,
        });
        ctx.in.artifactLoaded({
          formatId,
          files,
          activeFilename: fmt.filename,
          isBinary: false,
          binarySummary: '',
          metaText: formatExportArtifactMeta({
            filename: fmt.filename,
            text: jsonText,
            binary: false,
          }),
        });
        return;
      }

      // 6. Universal PNG Snapshot (works across all engines, online or offline; awaits settled live canvas)
      if (fmt.source === 'pngFrame') {
        if (deps.ensureLiveCanvas) {
          const liveRes = await deps.ensureLiveCanvas();
          if (disposed || myGen !== reqGen) return;
          if (liveRes && !liveRes.ok) {
            ctx.in.artifactFailed({ formatId, error: liveRes.error });
            return;
          }
        }
        const dataUrl = await deps.capturePreviewPngAsync();
        if (disposed || myGen !== reqGen) return;
        const parsed = dataUrl ? parseDataUrl(dataUrl) : null;
        if (!parsed || parsed.bytes.byteLength === 0) {
          ctx.in.artifactFailed({
            formatId,
            error: 'Canvas frame capture is not available on this surface yet.',
          });
          return;
        }
        const isSvgFallback = parsed.mimeType === 'image/svg+xml';
        const effectiveMime = isSvgFallback ? 'image/svg+xml' : 'image/png';
        const effectiveFilename = isSvgFallback
          ? fmt.filename.replace(/\.png$/i, '.svg')
          : fmt.filename;
        artifactCache.set(formatId, {
          filename: effectiveFilename,
          mimeType: effectiveMime,
          files: [],
          bytes: parsed.bytes,
          isBinary: true,
        });
        ctx.in.artifactLoaded({
          formatId,
          files: [],
          activeFilename: effectiveFilename,
          isBinary: true,
          binarySummary: isSvgFallback
            ? `Captured live SVG fallback snapshot (${formatByteCount(parsed.bytes.byteLength)}). Click Download to save "${effectiveFilename}".`
            : `Captured live PNG snapshot (${formatByteCount(parsed.bytes.byteLength)}). Click Download to save "${effectiveFilename}".`,
          metaText: formatExportArtifactMeta({
            filename: effectiveFilename,
            byteSize: parsed.bytes.byteLength,
            binary: true,
          }),
        });
        return;
      }
    } catch (err) {
      if (disposed || myGen !== reqGen) return;
      ctx.in.artifactFailed({
        formatId,
        error: err instanceof Error ? err.message : String(err),
      });
    }
  };

  const handleDownload = async (formatId: string, requestedFilename: string) => {
    const fmt = activeFormats.find((f) => f.id === formatId);
    if (!fmt) return;
    const cached = artifactCache.get(formatId);

    if (fmt.source === 'dotworkBundle') {
      try {
        const exported = await deps.exportDotwork();
        if (!exported) {
          studio.contexts.studioShell.in.noticeShown({
            kind: 'error',
            text: 'No active session available to export .dotwork bundle.',
          });
          return;
        }
        triggerDownload({
          filename: exported.filename,
          mimeType: 'application/octet-stream',
          bytes: exported.bytes,
        });
        studio.contexts.studioShell.in.noticeShown({
          kind: 'info',
          text: `Exported ${exported.filename} (${formatByteCount(exported.bytes.byteLength)})`,
        });
      } catch (err) {
        studio.contexts.studioShell.in.noticeShown({
          kind: 'error',
          text: err instanceof Error ? err.message : String(err),
        });
      }
      return;
    }

    if (!cached) return;
    if (cached.isBinary && cached.bytes) {
      triggerDownload({
        filename: requestedFilename || cached.filename,
        mimeType: cached.mimeType,
        bytes: cached.bytes,
      });
      studio.contexts.studioShell.in.noticeShown({
        kind: 'info',
        text: `Downloaded ${requestedFilename || cached.filename}`,
      });
      return;
    }

    const file =
      cached.files.find((f) => f.filename === requestedFilename) ?? cached.files[0];
    if (!file) return;
    triggerDownload({
      filename: file.filename,
      mimeType: cached.mimeType,
      text: file.code,
    });
    studio.contexts.studioShell.in.noticeShown({
      kind: 'info',
      text: `Downloaded ${file.filename}`,
    });
  };

  const unsubBus = studio.bus.subscribe((fact, payload) => {
    if (fact === 'codeExportDrawer/cedFormatRequested') {
      const formatId = String(payload.emitFormatId ?? '');
      if (formatId) void loadFormat(formatId);
    } else if (fact === 'codeExportDrawer/cedCopyRequested') {
      const text = String(payload.emitText ?? '');
      if (text) {
        studio.contexts.studioShell.in.textCopied({ text });
      }
    } else if (fact === 'codeExportDrawer/cedDownloadRequested') {
      const formatId = String(payload.emitFormatId ?? '');
      const filename = String(payload.emitFilename ?? '');
      if (formatId) void handleDownload(formatId, filename);
    } else if (fact === 'codeExportDrawer/cedClosed') {
      reqGen += 1;
      artifactCache.clear();
    }
  });

  const open = (preferredFormatId?: string): boolean => {
    deps.onBeforeOpen?.();
    const st = studio.getState();
    const project = selectActiveProject(st);
    const activePcPath = deps.getActivePcPath() ?? st.session.activePcPath ?? project?.pcPath ?? null;
    const targetId = project?.targetId ?? st.session.pcTree?.target ?? null;
    const plugin = targetId ? engineRegistry.get(targetId) : undefined;

    const formats = resolveExportFormats({
      engineExportFormats: plugin?.exportFormats ?? null,
      hasSessionClient: Boolean(deps.getSessionClient()),
      activePcPath,
      projectTitle: project?.title ?? null,
      hasBookDocument: Boolean(st.stage.baseBook),
      supportsPngCapture: true,
    });
    if (formats.length === 0) return false;

    activeFormats = formats;
    artifactCache.clear();
    const activeFormatId = resolveDefaultFormatId(formats, preferredFormatId ?? lastFormatId);
    const subtitle = activePcPath
      ? activePcPath.replace(/^\/+/, '').replace(/^pc\//, '')
      : (project?.title ?? targetId ?? '');

    if (ctx.views.ui().open) {
      ctx.in.closed();
    }
    ctx.in.opened({
      title: 'Code & Export',
      subtitle,
      formats: formats.map((f) => ({
        id: f.id,
        label: f.label,
        filename: f.filename,
        binary: f.binary,
      })),
      activeFormatId,
    });
    return ctx.views.ui().open;
  };

  const close = () => {
    if (ctx.views.ui().open) {
      ctx.in.closed();
    }
  };

  return {
    ctx,
    getSnapshot: () => ctx.views.ui(),
    isOpen: () => ctx.views.ui().open,
    open,
    close,
    toggle() {
      if (ctx.views.ui().open) {
        close();
        return true;
      }
      return open();
    },
    subscribe(listener) {
      return ctx.subscribeView('ui', listener);
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      reqGen += 1;
      artifactCache.clear();
      unsubBus();
      ctx.dispose();
    },
  };
}
