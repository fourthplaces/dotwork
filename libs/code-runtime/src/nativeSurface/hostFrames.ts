import {
  clipBoxToViewport,
  type Box,
  type NodeRect,
  type PcMutationOp,
} from '@dotwork/stage-protocol';
import {
  computeNativeFramesLayout,
  DEFAULT_SURFACE_PRIMITIVES,
  type NativePreviewResponse,
} from './typesAndLayout.ts';
import {
  MAX_FRAME_PREVIEW_CACHE,
  type CachedFramePreview,
  type FramesCardEntry,
  type NativeSurfaceHostContext,
} from './hostContext.ts';

export interface NativeFramesController {
  syncFramesToolbarButtons(): void;
  commitFramesGeometry(): void;
  computeAndApplyFramesGeometry(): void;
  buildFramesCardsDom(): void;
  requestFramesRender(): Promise<void>;
  emitAddArtboardFrame(): void;
  requestMultiDeviceRender(): Promise<void>;
}

export function createNativeFramesController(
  ctx: NativeSurfaceHostContext,
): NativeFramesController {
  const syncFramesToolbarButtons = () => {
    if (ctx.framesButtonEl) {
      if (ctx.artboardFrames.length > 0) {
        ctx.framesButtonEl.style.display = 'inline-flex';
        ctx.framesButtonEl.textContent = `Frames (${ctx.artboardFrames.length})`;
      } else {
        ctx.framesButtonEl.style.display = 'none';
      }
    }
    if (ctx.addFrameButtonEl) {
      ctx.addFrameButtonEl.style.display = ctx.options.primitives?.stack?.trim()
        ? 'inline-flex'
        : 'none';
    }
    ctx.syncComponentOptions();
    ctx.syncExternalBarPosition();
    ctx.refreshDeviceButtonStylesFn?.();
  };

  const commitFramesGeometry = () => {
    if (ctx.disposed || ctx.viewMode !== 'frames') return;
    const nodes: NodeRect[] = [];
    let z = 0;
    for (const entry of ctx.framesCardEntries) {
      const f = entry.frame;
      const frameBox = ctx.framesStageBoxes[entry.rectKey];
      if (!frameBox || frameBox.width <= 0 || frameBox.height <= 0) continue;
      nodes.push({
        nodeId: entry.rectKey,
        sourceId: entry.rectKey,
        frameId: f.id,
        label: f.label || f.component,
        role: 'frame',
        bounds: frameBox,
        zOrder: z++,
      });
      const w = Math.max(120, Math.round(f.width));
      const h = Math.max(120, Math.round(f.height));
      const cacheKey = `${ctx.activePcPath ?? ''}|${f.component}|${w}x${h}|${ctx.colorScheme}|${ctx.sourceFingerprint}`;
      const preview = ctx.framePreviewCache.get(cacheKey) ?? entry.lastPreview;
      if (preview && preview.width > 0 && preview.height > 0 && preview.rects) {
        const sx = frameBox.width / preview.width;
        const sy = frameBox.height / preview.height;
        for (const [rawKey, rawRect] of Object.entries(preview.rects)) {
          if (!rawRect || (rawRect.width <= 0 && rawRect.height <= 0)) continue;
          const srcId =
            typeof rawRect.sourceId === 'string' && rawRect.sourceId.length > 0
              ? rawRect.sourceId
              : rawKey;
          // The owning screen's root container is already represented by the outer `frame` node.
          if (srcId === f.rootId || srcId === f.id) continue;
          const projected: Box = {
            x: Math.round((frameBox.x + rawRect.x * sx) * 10000) / 10000,
            y: Math.round((frameBox.y + rawRect.y * sy) * 10000) / 10000,
            width: Math.round(rawRect.width * sx * 10000) / 10000,
            height: Math.round(rawRect.height * sy * 10000) / 10000,
          };
          const clipped = clipBoxToViewport(projected, frameBox);
          if (!clipped) continue;
          const baseSrcId = srcId.replace(/@\d+$/, '');
          const rawSegments = rawKey.includes('/') ? rawKey.split('/').filter(Boolean) : [];
          const instancePath = rawSegments.length > 1 ? rawSegments.slice(0, -1) : undefined;
          nodes.push({
            nodeId: `${f.component}::${rawKey}`,
            sourceId: srcId,
            frameId: f.id,
            ...(instancePath ? { instancePath } : {}),
            label: ctx.resolveNativeNodeLabel(srcId, baseSrcId),
            role: ctx.literalTextNodeIds.has(baseSrcId) ? 'text' : 'object',
            bounds: clipped,
            zOrder: z++,
          });
        }
      }
    }
    ctx.geometry.commit({
      revision: ++ctx.geomRevision,
      epoch: ctx.geometry.getEpoch(),
      nodes,
    });
  };

  const computeAndApplyFramesGeometry = () => {
    if (!ctx.containerEl || ctx.viewMode !== 'frames') return;
    // Prefer untransformed local layout dimensions (`clientWidth`/`offsetWidth`) so zooming
    // `.dw-render-layer` via CSS `transform: scale(z)` never inflates `cW`/`cH` and launches
    // artboard frames off-screen when a sidebar toggles or ResizeObserver fires.
    const localW =
      typeof ctx.containerEl.clientWidth === 'number' && ctx.containerEl.clientWidth > 0
        ? ctx.containerEl.clientWidth
        : typeof ctx.containerEl.offsetWidth === 'number' && ctx.containerEl.offsetWidth > 0
          ? ctx.containerEl.offsetWidth
          : 0;
    const localH =
      typeof ctx.containerEl.clientHeight === 'number' && ctx.containerEl.clientHeight > 0
        ? ctx.containerEl.clientHeight
        : typeof ctx.containerEl.offsetHeight === 'number' && ctx.containerEl.offsetHeight > 0
          ? ctx.containerEl.offsetHeight
          : 0;
    const rect = localW > 0 && localH > 0 ? null : ctx.containerEl.getBoundingClientRect?.();
    const cW = localW > 0 ? localW : rect && rect.width > 0 ? rect.width : 1200;
    const cH = localH > 0 ? localH : rect && rect.height > 0 ? rect.height : 820;
    const padTop = ctx.barMountedExternally ? 76 : 96;
    const { left, right } = ctx.getStageSideInsets();
    const layout = computeNativeFramesLayout(ctx.artboardFrames, cW, cH, {
      top: padTop,
      bottom: 96,
      left,
      right,
    });
    ctx.syncExternalBarPosition();
    ctx.framesStageBoxes = layout.boxes;
    ctx.framesScale = layout.scale;
    ctx.framesMinX = layout.minX;
    ctx.framesMinY = layout.minY;
    ctx.framesOriginX = layout.originX;
    ctx.framesOriginY = layout.originY;
    for (const entry of ctx.framesCardEntries) {
      const b = layout.boxes[entry.rectKey];
      if (!b) continue;
      entry.card.style.left = `${b.x}px`;
      entry.card.style.top = `${b.y}px`;
      entry.card.style.width = `${b.width}px`;
      entry.card.style.height = `${b.height}px`;
      const r = Math.max(10, Math.min(30, Math.round(Math.min(b.width, b.height) * 0.08)));
      entry.bezel.style.borderRadius = `${r}px`;
    }
    ctx.notifyFramesState();
    commitFramesGeometry();
  };

  const buildFramesCardsDom = () => {
    if (!ctx.framesStageEl || !ctx.containerEl) return;
    const doc = ctx.containerEl.ownerDocument;
    ctx.framesStageEl.textContent = '';
    const built: FramesCardEntry[] = [];
    const inStudioShell = ctx.barMountedExternally;

    for (const frame of ctx.artboardFrames) {
      const rectKey = frame.rootId ?? frame.id;
      const card = doc.createElement('div');
      card.setAttribute('data-native-frame-id', frame.id);
      card.setAttribute('data-native-frame-component', frame.component);
      card.style.position = 'absolute';
      card.style.boxSizing = 'border-box';
      card.style.pointerEvents = 'auto';

      // Standalone / Preview-mode header (Studio Design mode draws canonical ToolsLayer `.dw-frame-header` above)
      const header = doc.createElement('div');
      header.setAttribute('data-native-frame-header', frame.id);
      header.style.position = 'absolute';
      header.style.left = '0';
      header.style.top = '-24px';
      header.style.right = '0';
      header.style.height = '20px';
      header.style.display = inStudioShell ? 'none' : 'flex';
      header.style.alignItems = 'center';
      header.style.justifyContent = 'space-between';
      header.style.gap = '6px';
      header.style.fontFamily = 'ui-sans-serif, -apple-system, BlinkMacSystemFont, sans-serif';
      header.style.fontSize = '11px';
      header.style.fontWeight = '600';
      header.style.color = '#cbd5e1';
      header.style.cursor = 'grab';
      header.style.userSelect = 'none';
      header.style.whiteSpace = 'nowrap';
      header.textContent = frame.label || frame.component;

      // Direct header drag in Preview / standalone mode
      header.addEventListener('pointerdown', (ev) => {
        if (ev.button !== 0) return;
        ev.preventDefault();
        ev.stopPropagation();
        const startX = ev.clientX;
        const startY = ev.clientY;
        const baseLeft = Number.parseFloat(card.style.left) || 0;
        const baseTop = Number.parseFloat(card.style.top) || 0;
        let dxLogical = 0;
        let dyLogical = 0;
        let moved = false;
        header.style.cursor = 'grabbing';
        const onMove = (mev: PointerEvent) => {
          const dxPx = mev.clientX - startX;
          const dyPx = mev.clientY - startY;
          if (!moved && Math.hypot(dxPx, dyPx) < 3) return;
          moved = true;
          card.style.left = `${baseLeft + dxPx}px`;
          card.style.top = `${baseTop + dyPx}px`;
          const s = Math.max(0.05, ctx.framesScale);
          dxLogical = Math.round(dxPx / s);
          dyLogical = Math.round(dyPx / s);
        };
        const cleanupDrag = () => {
          window.removeEventListener('pointermove', onMove);
          window.removeEventListener('pointerup', onUp);
          window.removeEventListener('pointercancel', onUp);
          if (ctx.activeFrameDragCleanup === cleanupDrag) ctx.activeFrameDragCleanup = null;
        };
        const onUp = () => {
          cleanupDrag();
          header.style.cursor = 'grab';
          if (moved && (dxLogical !== 0 || dyLogical !== 0)) {
            ctx.emit({
              kind: 'pcMutationRequested',
              label: `Move ${frame.label || frame.component}`,
              ops: [
                {
                  op: 'setFrameBounds',
                  targetId: frame.id,
                  x: Math.round(frame.x + dxLogical),
                  y: Math.round(frame.y + dyLogical),
                  width: Math.round(frame.width),
                  height: Math.round(frame.height),
                },
              ],
            });
          }
        };
        ctx.activeFrameDragCleanup?.();
        ctx.activeFrameDragCleanup = cleanupDrag;
        window.addEventListener('pointermove', onMove);
        window.addEventListener('pointerup', onUp);
        window.addEventListener('pointercancel', onUp);
      });

      const bezel = doc.createElement('div');
      bezel.setAttribute('data-native-frame-bezel', frame.component);
      bezel.style.position = 'relative';
      bezel.style.boxSizing = 'border-box';
      bezel.style.border = 'none';
      bezel.style.width = '100%';
      bezel.style.height = '100%';
      bezel.style.overflow = 'hidden';
      bezel.style.display = 'flex';
      bezel.style.alignItems = 'center';
      bezel.style.justifyContent = 'center';
      bezel.style.boxShadow = '0 0 0 1px rgba(148, 163, 184, 0.25), 0 20px 50px rgba(0, 0, 0, 0.52)';
      bezel.style.cursor = 'pointer';
      bezel.title = `Double-click to open ${frame.label || frame.component} in live 60fps stream`;

      bezel.addEventListener('click', () => {
        ctx.selectedComponent = frame.component;
        ctx.syncComponentOptions();
        ctx.syncDeviceFrameChrome();
      });
      bezel.addEventListener('dblclick', () => {
        ctx.activateSingleDeviceFn?.(ctx.device, frame.component);
      });

      const placeholder = doc.createElement('span');
      placeholder.style.fontFamily = 'ui-sans-serif, -apple-system, BlinkMacSystemFont, sans-serif';
      placeholder.style.fontSize = '11px';
      placeholder.style.color = '#64748b';
      placeholder.textContent = 'Rendering…';

      const img = doc.createElement('img');
      img.setAttribute('data-native-frame-img', frame.component);
      img.alt = `${frame.label || frame.component} preview`;
      img.style.width = '100%';
      img.style.height = '100%';
      img.style.objectFit = 'fill';
      img.style.display = 'none';
      img.style.userSelect = 'none';
      img.draggable = false;

      const dimLabel = doc.createElement('div');
      dimLabel.style.position = 'absolute';
      dimLabel.style.left = '0';
      dimLabel.style.right = '0';
      dimLabel.style.bottom = '-20px';
      dimLabel.style.textAlign = 'center';
      dimLabel.style.fontFamily = 'ui-monospace, SFMono-Regular, Menlo, monospace';
      dimLabel.style.fontSize = '10px';
      dimLabel.style.color = 'rgba(148, 163, 184, 0.72)';
      dimLabel.style.pointerEvents = 'none';
      dimLabel.textContent = `${Math.round(frame.width)}×${Math.round(frame.height)}`;

      bezel.appendChild(placeholder);
      bezel.appendChild(img);
      card.appendChild(header);
      card.appendChild(bezel);
      card.appendChild(dimLabel);
      ctx.framesStageEl.appendChild(card);
      built.push({ frame, rectKey, card, header, bezel, img, placeholder, dimLabel });
    }

    ctx.framesCardEntries = built;
    ctx.syncDeviceFrameChrome();
    computeAndApplyFramesGeometry();
  };

  const requestFramesRender = async () => {
    if (ctx.disposed || ctx.viewMode !== 'frames' || !ctx.fetchFn || ctx.framesCardEntries.length === 0) return;
    const gen = ++ctx.framesRenderGen;
    let cachedCount = 0;
    let needsFetch = false;

    const tasks = ctx.framesCardEntries.map((entry) => {
      const f = entry.frame;
      const w = Math.max(120, Math.round(f.width));
      const h = Math.max(120, Math.round(f.height));
      const cacheKey = `${ctx.activePcPath ?? ''}|${f.component}|${w}x${h}|${ctx.colorScheme}|${ctx.sourceFingerprint}`;
      const hit = ctx.framePreviewCache.get(cacheKey);
      if (hit) {
        entry.lastPreview = hit;
        entry.img.src = hit.dataUrl;
        entry.img.style.display = 'block';
        entry.placeholder.style.display = 'none';
        cachedCount += 1;
        return null;
      }
      needsFetch = true;
      return { entry, w, h, cacheKey };
    });

    if (!needsFetch) {
      commitFramesGeometry();
      ctx.setStatusBadge(
        '',
        `${ctx.displayLabel} · ${cachedCount} @frame artboards · double-click any screen to stream live`,
        'live',
      );
      return;
    }

    ctx.setStatusBadge(
      'Rendering…',
      `${ctx.displayLabel} · rendering ${ctx.framesCardEntries.length} @frame artboards…`,
      'busy',
    );

    let okCount = cachedCount;
    await Promise.all(
      tasks.map(async (task) => {
        if (!task || !ctx.fetchFn) return;
        const { entry, w, h, cacheKey } = task;
        const url = ctx.options.buildPreviewUrl({
          pcPath: ctx.activePcPath,
          component: entry.frame.component,
          width: w,
          height: h,
          scale: Math.min(3, Math.max(ctx.device.scale || 2, 3)),
          colorScheme: ctx.colorScheme,
          beatId: ctx.activeBeatId,
        });
        try {
          const resp = await ctx.fetchFn(url, { headers: { accept: 'application/json' } });
          if (ctx.disposed || gen !== ctx.framesRenderGen) return;
          const body = (await resp.json()) as NativePreviewResponse;
          if (ctx.disposed || gen !== ctx.framesRenderGen) return;
          if (!resp.ok || !body.ok || !body.preview) {
            entry.placeholder.textContent = body.unavailable
              ? 'Double-click to stream'
              : body.error || `HTTP ${resp.status}`;
            return;
          }
          const cachedEntry: CachedFramePreview = {
            dataUrl: `data:image/png;base64,${body.preview.pngBase64}`,
            width: body.preview.width || w,
            height: body.preview.height || h,
            rects: body.preview.rects ?? {},
          };
          if (ctx.framePreviewCache.has(cacheKey)) ctx.framePreviewCache.delete(cacheKey);
          if (ctx.framePreviewCache.size >= MAX_FRAME_PREVIEW_CACHE) {
            const oldest = ctx.framePreviewCache.keys().next().value;
            if (oldest !== undefined) ctx.framePreviewCache.delete(oldest);
          }
          ctx.framePreviewCache.set(cacheKey, cachedEntry);
          entry.lastPreview = cachedEntry;
          entry.img.src = cachedEntry.dataUrl;
          entry.img.style.display = 'block';
          entry.placeholder.style.display = 'none';
          okCount += 1;
        } catch {
          if (ctx.disposed || gen !== ctx.framesRenderGen) return;
          entry.placeholder.textContent = 'Double-click to stream';
        }
      }),
    );

    if (ctx.disposed || gen !== ctx.framesRenderGen) return;
    commitFramesGeometry();
    ctx.setStatusBadge(
      '',
      `${ctx.displayLabel} · ${okCount}/${ctx.framesCardEntries.length} @frame artboards synced · double-click any screen to stream live`,
      okCount > 0 ? 'live' : 'idle',
    );
  };

  const emitAddArtboardFrame = () => {
    const stackTag = ctx.options.primitives?.stack?.trim() || DEFAULT_SURFACE_PRIMITIVES.stack;
    const textTag = ctx.options.primitives?.text?.trim();
    const existingNames = new Set<string>([
      ...ctx.availableComponents,
      ...ctx.artboardFrames.map((f) => f.component),
    ]);
    let idx = Math.max(1, ctx.artboardFrames.length + 1);
    while (existingNames.has(`Screen${idx}`)) idx += 1;
    const name = `Screen${idx}`;
    const compId = `comp:${name}`;
    const rootId = `el:${name}:root`;

    const defaultW = ctx.device.width;
    const defaultH = ctx.device.height;
    let nextX = 0;
    let nextY = 0;
    if (ctx.artboardFrames.length > 0) {
      let maxRight = -Infinity;
      for (const f of ctx.artboardFrames) {
        if (f.x + f.width > maxRight) maxRight = f.x + f.width;
      }
      nextX = Math.round(maxRight + 47);
      nextY = Math.round(ctx.artboardFrames[0]!.y);
    }

    const bgHex = ctx.colorScheme === 'light' ? '#f8fafc' : '#0b0e14';
    const fgHex = ctx.colorScheme === 'light' ? '#0f172a' : '#f8fafc';
    const ops: PcMutationOp[] = [
      { op: 'createComponent', name, isPublic: true, rootTag: stackTag },
      { op: 'setFrameBounds', targetId: compId, x: nextX, y: nextY, width: defaultW, height: defaultH },
      { op: 'setElementStyleDecl', elementId: rootId, property: 'width', value: { kind: 'measurement', value: { value: 100, unit: '%' } } },
      { op: 'setElementStyleDecl', elementId: rootId, property: 'height', value: { kind: 'measurement', value: { value: 100, unit: '%' } } },
      { op: 'setElementStyleDecl', elementId: rootId, property: 'padding', value: { kind: 'measurement', value: { value: 20, unit: 'px' } } },
      { op: 'setElementStyleDecl', elementId: rootId, property: 'gap', value: { kind: 'measurement', value: { value: 14, unit: 'px' } } },
      { op: 'setElementStyleDecl', elementId: rootId, property: 'background', value: { kind: 'hexColor', value: bgHex } },
    ];
    if (textTag) {
      const titleId = `${name.toLowerCase()}_title`;
      ops.push(
        {
          op: 'insertChildElement',
          parentId: rootId,
          element: {
            id: titleId,
            tag: textTag,
            name: null,
            args: [],
            styles: [],
            overrides: [],
            children: [
              {
                kind: 'text',
                id: `${titleId}_t`,
                value: { kind: 'str', value: name },
              },
            ],
          },
        },
        { op: 'setElementStyleDecl', elementId: titleId, property: 'color', value: { kind: 'hexColor', value: fgHex } },
        { op: 'setElementStyleDecl', elementId: titleId, property: 'fontSize', value: { kind: 'measurement', value: { value: 24, unit: 'px' } } },
        { op: 'setElementStyleDecl', elementId: titleId, property: 'fontWeight', value: { kind: 'raw', value: '700' } },
      );
    }

    ctx.userChoseViewMode = false;
    ctx.emit({ kind: 'pcMutationRequested', ops, label: `Add Frame ${name}` });
  };

  const requestMultiDeviceRender = async () => {
    if (ctx.disposed || ctx.viewMode !== 'allDevices' || !ctx.fetchFn || ctx.multiDeviceCards.length === 0) return;
    const gen = ++ctx.multiRenderGen;
    if (ctx.statusEl) {
      ctx.statusEl.textContent = `${ctx.displayLabel} · All ${ctx.presets.length} devices · rendering…`;
    }
    const snapshotComponent = ctx.snapshotFallbackComponent ?? ctx.selectedComponent;
    let okCount = 0;
    await Promise.all(
      ctx.multiDeviceCards.map(async (entry) => {
        if (!ctx.fetchFn) return;
        entry.status.textContent = `${entry.preset.width}×${entry.preset.height} · …`;
        const url = ctx.options.buildPreviewUrl({
          pcPath: ctx.activePcPath,
          component: snapshotComponent,
          width: entry.preset.width,
          height: entry.preset.height,
          scale: entry.preset.scale,
          colorScheme: ctx.colorScheme,
          beatId: ctx.activeBeatId,
        });
        try {
          const resp = await ctx.fetchFn(url, { headers: { accept: 'application/json' } });
          if (ctx.disposed || gen !== ctx.multiRenderGen) return;
          const body = (await resp.json()) as NativePreviewResponse;
          if (ctx.disposed || gen !== ctx.multiRenderGen) return;
          if (!resp.ok || !body.ok || !body.preview) {
            entry.status.textContent = body.unavailable
              ? 'Click to stream live'
              : body.error || `HTTP ${resp.status}`;
            return;
          }
          okCount += 1;
          entry.img.src = `data:image/png;base64,${body.preview.pngBase64}`;
          entry.img.style.display = 'block';
          const timing = body.preview.cached
            ? 'cached'
            : `${(body.preview.compileMs ?? 0) + (body.preview.renderMs ?? 0)} ms`;
          entry.status.textContent = `${entry.preset.width}×${entry.preset.height} · ${timing}`;
        } catch {
          if (ctx.disposed || gen !== ctx.multiRenderGen) return;
          entry.status.textContent = 'Click to stream live';
        }
      }),
    );
    if (ctx.disposed || gen !== ctx.multiRenderGen) return;
    if (ctx.statusEl) {
      ctx.statusEl.textContent =
        okCount > 0
          ? `${ctx.displayLabel} · All ${okCount}/${ctx.presets.length} devices · synced`
          : `${ctx.displayLabel} · All ${ctx.presets.length} devices · click any device to stream`;
    }
  };

  return {
    syncFramesToolbarButtons,
    commitFramesGeometry,
    computeAndApplyFramesGeometry,
    buildFramesCardsDom,
    requestFramesRender,
    emitAddArtboardFrame,
    requestMultiDeviceRender,
  };
}
