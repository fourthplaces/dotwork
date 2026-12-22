import type {
  AuthoringHost,
  HitTestRequest,
  HitTestResult,
  RendererCommand,
  StageHost,
  StageInteractionHost,
  SurfaceId,
} from '@dotwork/stage-protocol';
import {
  fingerprintNativeSource,
  parseLiteralTextIds,
  parseNativeArtboardFrames,
  parseNodeLabels,
  type NativeSurfaceHostOptions,
} from './typesAndLayout.ts';
import { createNativeSurfaceHostContext } from './hostContext.ts';
import { createNativeFramesController } from './hostFrames.ts';
import { createNativeStreamAndPreviewController } from './hostStreamAndPreview.ts';
import { createNativeMountController } from './hostMount.ts';

export function createNativeSurfaceHost(options: NativeSurfaceHostOptions): StageHost {
  const ctx = createNativeSurfaceHostContext(options);
  const frames = createNativeFramesController(ctx);
  const stream = createNativeStreamAndPreviewController(ctx);
  const mount = createNativeMountController(ctx, frames, stream);

  const disposeHost = () => {
    if (ctx.disposed) return;
    ctx.disposed = true;
    if (ctx.historyColdDebounceTimer) {
      clearTimeout(ctx.historyColdDebounceTimer);
      ctx.historyColdDebounceTimer = null;
    }
    mount.cleanup();
    ctx.framePreviewCache.clear();
    ctx.beatPreviewCache.clear();
    ctx.geometry.dispose();
    ctx.listeners.clear();
  };

  const authoring: AuthoringHost = {
    attachSurfaceElement(_surfaceId: SurfaceId, container: HTMLElement | null) {
      mount.attach(container);
    },
  };

  const interaction: StageInteractionHost = {
    async hitTest(request: HitTestRequest): Promise<HitTestResult> {
      const res = ctx.geometry.hitTest(request);
      if (ctx.viewMode === 'frames' && res.target) {
        const hitNode = ctx.geometry.getNode(res.target.ref.runtimeId);
        const ownerFrame =
          ctx.artboardFrames.find(
            (f) =>
              f.id === hitNode?.frameId ||
              f.id === res.target?.ref.runtimeId ||
              f.rootId === res.target?.ref.runtimeId,
          ) ??
          ctx.artboardFrames.find((f) =>
            res.path.some((cand) => cand.ref.runtimeId === (f.rootId ?? f.id)),
          );
        if (ownerFrame) {
          if (request.intent === 'select') {
            ctx.selectedComponent = ownerFrame.component;
            ctx.syncComponentOptions();
            ctx.syncDeviceFrameChrome();
          } else if (request.intent === 'drill-in') {
            // Inside Dotwork Studio (`barMountedExternally`), stay in Frames mode so double-click
            // performs Figma-style drill-in into component instances & nested children in place.
            // In standalone hosts with the built-in native toolbar, double-clicking a non-text
            // element opens Single-Device live view for that screen.
            if (!ctx.barMountedExternally && hitNode?.role !== 'text') {
              const matchedPreset =
                ctx.presets.find(
                  (p) =>
                    Math.abs(p.width - ownerFrame.width) <= 8 &&
                    Math.abs(p.height - ownerFrame.height) <= 8,
                ) ?? ctx.device;
              ctx.activateSingleDeviceFn?.(matchedPreset, ownerFrame.component);
              return { ...res, handled: true };
            }
          }
        }
      }
      return res;
    },
    async hitTestBox(request) {
      return ctx.geometry.hitTestBox(request);
    },
  };

  return {
    send(command: RendererCommand) {
      if (ctx.disposed) return;
      switch (command.kind) {
        case 'applyPayload': {
          ctx.revision += 1;
          const p = command.payload as {
            pcPath?: string;
            historyBeatId?: string;
            historyElementCrop?: {
              baseBeatId: string;
              pastBeatId: string;
              elementId: string;
              file?: string;
              rectKey?: string;
            };
            previewableComponents?: string[];
            defaultComponent?: string;
            frames?: unknown;
          } | null;
          if (p?.historyElementCrop) {
            if (ctx.historyColdDebounceTimer) {
              clearTimeout(ctx.historyColdDebounceTimer);
              ctx.historyColdDebounceTimer = null;
            }
            ctx.activeAbort?.abort();
            ctx.renderGen += 1;
            stream.closeStream();
            ctx.activeBeatId = p.historyElementCrop.pastBeatId;
            ctx.activeElementCrop = p.historyElementCrop;
            void stream.renderElementCropOverlay(p.historyElementCrop);
            ctx.payloadInitialized = true;
            break;
          }
          stream.hideElementCropOverlay();
          const prevBeatId = ctx.activeBeatId;
          const nextBeatId =
            typeof p?.historyBeatId === 'string' && p.historyBeatId.trim()
              ? p.historyBeatId.trim()
              : undefined;
          ctx.activeBeatId = nextBeatId;
          const exitedHistoryMode = Boolean(prevBeatId && !nextBeatId);
          const nextPcPath = typeof p?.pcPath === 'string' && p.pcPath ? p.pcPath : undefined;
          const pcPathChanged = Boolean(nextPcPath && nextPcPath !== ctx.activePcPath);
          if (pcPathChanged) {
            ctx.activePcPath = nextPcPath;
            ctx.selectedComponent = undefined;
            ctx.availableComponents = [];
            ctx.lastClientState = null;
            ctx.framePreviewCache.clear();
            ctx.userChoseViewMode = false;
            ctx.geometry.resetEpoch();
          }
          const nextFp = fingerprintNativeSource(p);
          if (nextFp && nextFp !== ctx.sourceFingerprint) {
            ctx.sourceFingerprint = nextFp;
          }
          if (p && 'frames' in p) {
            ctx.artboardFrames = parseNativeArtboardFrames(p);
          }
          if (p && 'textNodeIds' in p) {
            ctx.literalTextNodeIds = parseLiteralTextIds(p);
          }
          if (p && 'nodeLabels' in p) {
            ctx.nodeLabels = parseNodeLabels(p);
          }
          if (
            (!ctx.wsConnected || pcPathChanged) &&
            p &&
            Array.isArray(p.previewableComponents) &&
            p.previewableComponents.length > 0
          ) {
            ctx.availableComponents = p.previewableComponents;
            if (!ctx.selectedComponent || !ctx.availableComponents.includes(ctx.selectedComponent)) {
              ctx.selectedComponent =
                p.defaultComponent ?? ctx.availableComponents[ctx.availableComponents.length - 1];
            }
            ctx.syncComponentOptions();
          }
          frames.syncFramesToolbarButtons();

          if (!ctx.userChoseViewMode && ctx.artboardFrames.length >= 2) {
            if (ctx.containerEl) {
              ctx.activateFramesModeFn?.(false);
            } else {
              ctx.viewMode = 'frames';
            }
            ctx.payloadInitialized = true;
            break;
          }
          if (ctx.viewMode === 'frames' && ctx.artboardFrames.length === 0) {
            ctx.viewMode = 'single';
            if (ctx.frameEl) ctx.frameEl.style.display = 'flex';
            if (ctx.framesStageEl) ctx.framesStageEl.style.display = 'none';
            ctx.notifyFramesState();
            ctx.refreshDeviceButtonStylesFn?.();
          }

          if (ctx.viewMode === 'frames') {
            frames.buildFramesCardsDom();
            void frames.requestFramesRender();
          } else if (ctx.viewMode === 'allDevices') {
            void frames.requestMultiDeviceRender();
          } else if (ctx.activeBeatId) {
            // History Mode: scrub via cached native PNG+rects snapshots (zero WS runner churn!).
            // Warm cache hits paint in 0ms synchronously; cold un-cached beats settle-debounce (120ms)
            // so dragging across 100 un-cached Swift/Kotlin beats never spawns a compile storm!
            stream.closeStream();
            const beatKey = `${ctx.activeBeatId}|${ctx.activePcPath ?? ''}|${ctx.selectedComponent ?? ''}|${ctx.device.width}x${ctx.device.height}@${ctx.device.scale}|${ctx.colorScheme}`;
            if (ctx.historyColdDebounceTimer) {
              clearTimeout(ctx.historyColdDebounceTimer);
              ctx.historyColdDebounceTimer = null;
            }
            if (ctx.beatPreviewCache.has(beatKey)) {
              void stream.requestNativeRender();
            } else {
              ctx.activeAbort?.abort();
              if (ctx.statusEl) {
                ctx.statusEl.textContent = `${ctx.displayLabel} · scrubbing…`;
              }
              ctx.historyColdDebounceTimer = setTimeout(() => {
                ctx.historyColdDebounceTimer = null;
                if (!ctx.disposed && ctx.activeBeatId) {
                  void stream.requestNativeRender();
                }
              }, 120);
            }
            ctx.payloadInitialized = true;
          } else if (options.buildStreamUrl && typeof WebSocket !== 'undefined') {
            if (ctx.historyColdDebounceTimer) {
              clearTimeout(ctx.historyColdDebounceTimer);
              ctx.historyColdDebounceTimer = null;
            }
            // Skip redundant reconnect on initial payload right after attachSurfaceElement;
            // reconnect cleanly on subsequent `.pc` edits, page switches, or exiting History Mode!
            if (ctx.payloadInitialized || pcPathChanged || exitedHistoryMode) {
              stream.connectStream();
            }
            ctx.payloadInitialized = true;
          } else {
            void stream.requestNativeRender();
          }
          break;
        }
        case 'setMode': {
          ctx.viewportMode = command.mode;
          ctx.syncNativePixelRendering();
          break;
        }
        case 'setViewport': {
          let insetsChanged = false;
          if (command.insets) {
            const next = command.insets;
            if (
              !ctx.viewportInsets ||
              ctx.viewportInsets.left !== next.left ||
              ctx.viewportInsets.right !== next.right ||
              ctx.viewportInsets.top !== next.top ||
              ctx.viewportInsets.bottom !== next.bottom
            ) {
              ctx.viewportInsets = { ...next };
              insetsChanged = true;
            }
          }
          if (typeof command.zoom === 'number' && Number.isFinite(command.zoom) && command.zoom > 0) {
            ctx.viewportZoom = command.zoom;
          }
          if (insetsChanged) {
            ctx.syncExternalBarPosition();
            if (ctx.viewMode === 'frames') {
              frames.computeAndApplyFramesGeometry();
            }
          }
          ctx.syncNativePixelRendering();
          break;
        }
        case 'setControl': {
          if (command.controlId === 'previewViewportWidth') {
            const w =
              typeof command.value === 'number' && Number.isFinite(command.value) && command.value > 0
                ? Math.round(command.value)
                : null;
            if (w && w !== ctx.device.width) {
              ctx.device = { ...ctx.device, width: w };
              ctx.syncDeviceFrameChrome();
              if (ctx.wsConnected) {
                stream.sendStreamJson({
                  type: 'resize',
                  width: ctx.device.width,
                  height: ctx.device.height,
                  scale: ctx.device.scale,
                });
              } else {
                void stream.requestNativeRender();
              }
            }
          } else if (command.controlId === 'docVariants') {
            const list =
              typeof command.value === 'string'
                ? command.value.split(/\s+/).filter(Boolean)
                : [];
            ctx.activeDocVariants = list;
            const nextScheme: 'dark' | 'light' = list.includes('dark') ? 'dark' : 'light';
            if (nextScheme !== ctx.colorScheme) {
              ctx.colorScheme = nextScheme;
              ctx.syncDeviceFrameChrome();
            }
            if (ctx.wsConnected) {
              stream.sendStreamJson({ type: 'colorScheme', value: ctx.colorScheme });
              stream.sendStreamJson({ type: 'variants', value: list });
            } else {
              void stream.requestNativeRender();
            }
          }
          break;
        }
        case 'setVariants': {
          const darkFlag = command.variants?.dark ?? command.variants?.['color-scheme'];
          if (typeof darkFlag === 'boolean') {
            ctx.colorScheme = darkFlag ? 'dark' : 'light';
            ctx.syncDeviceFrameChrome();
          }
          if (ctx.viewMode === 'frames') {
            void frames.requestFramesRender();
          } else if (ctx.viewMode === 'allDevices') {
            void frames.requestMultiDeviceRender();
          } else if (ctx.activeElementCrop) {
            void stream.renderElementCropOverlay(ctx.activeElementCrop);
          } else if (ctx.wsConnected) {
            stream.sendStreamJson({ type: 'colorScheme', value: ctx.colorScheme });
          } else {
            void stream.requestNativeRender();
          }
          break;
        }
        case 'resetSim': {
          if (ctx.viewMode === 'frames') {
            ctx.framePreviewCache.clear();
            void frames.requestFramesRender();
          } else if (ctx.viewMode === 'allDevices') {
            void frames.requestMultiDeviceRender();
          } else if (options.buildStreamUrl && typeof WebSocket !== 'undefined') {
            stream.connectStream();
          } else {
            void stream.requestNativeRender();
          }
          break;
        }
        case 'inspectNode':
        case 'inspectNodes': {
          ctx.inspectedNodeIds =
            command.kind === 'inspectNodes'
              ? [...command.nodeIds].filter(Boolean)
              : command.nodeId
                ? [command.nodeId]
                : [];
          ctx.inspectedSelectionRev = command.selectionRev;
          ctx.emitNativeComputed();
          break;
        }
        case 'dispose': {
          disposeHost();
          break;
        }
      }
    },
    subscribe(listener) {
      ctx.listeners.add(listener);
      return () => {
        ctx.listeners.delete(listener);
      };
    },
    async captureFrame() {
      if (ctx.streamActiveMode && ctx.canvasEl) {
        try {
          return {
            dataUrl: ctx.canvasEl.toDataURL('image/png'),
            width: ctx.canvasEl.width,
            height: ctx.canvasEl.height,
            format: 'png',
          };
        } catch {
          return null;
        }
      }
      if (!ctx.latestNativePreview) return null;
      return {
        dataUrl: `data:image/png;base64,${ctx.latestNativePreview.pngBase64}`,
        width:
          ctx.latestNativePreview.pixelWidth ??
          Math.round(ctx.latestNativePreview.width * ctx.latestNativePreview.scale),
        height:
          ctx.latestNativePreview.pixelHeight ??
          Math.round(ctx.latestNativePreview.height * ctx.latestNativePreview.scale),
        format: 'png',
      };
    },
    dispose: disposeHost,
    authoring,
    interaction,
  };
}
