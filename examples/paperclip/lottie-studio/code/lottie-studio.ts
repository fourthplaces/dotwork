// Interactive SPA controller for `examples/paperclip/lottie-studio/app.pc`.
// Zero logic inside `.pc`: hydrates file drop & file picker (`.json` & `.lottie`),
// timeline scrubbing, play/pause, speed/loop/direction, marker jumps, live layer visibility,
// live color swatch recoloring, and standard Bodymovin `.json` export — working seamlessly
// inside BOTH Shadow DOM (`HtmlPatchSurface` in Studio) AND Light DOM (`Surface::Web`).

interface SpaMountContext {
  el: HTMLElement;
  renderMode: 'canvas' | 'preview';
  emit: (event: string, detail?: unknown) => void;
}

interface TelemetryLayer {
  index: number;
  name: string;
  typeLabel: string;
  visible: boolean;
  inFrame: number;
  outFrame: number;
  colors: string[];
}

interface TelemetryMarker {
  cm: string;
  tm: number;
  dr: number;
}

interface LottieTelemetry {
  name: string;
  src: string;
  playing: boolean;
  frame: number;
  inFrame: number;
  outFrame: number;
  fps: number;
  width: number;
  height: number;
  durationSeconds: number;
  progress: number;
  speed: number;
  loopMode: 'loop' | 'bounce' | 'once';
  direction: 'forward' | 'reverse';
  marker: string;
  markers: TelemetryMarker[];
  layers: TelemetryLayer[];
  palette: string[];
  colorOverrides: Record<string, string>;
}

function bytesToBase64(bytes: Uint8Array): string {
  let bin = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(bin);
}

export function mount(ctx: SpaMountContext) {
  const root = ctx.el;
  const doc = root.ownerDocument;
  let activeCleanups: Array<() => void> = [];
  let hydrated = false;

  const byId = <T extends HTMLElement = HTMLElement>(id: string): T | null =>
    root.querySelector<T>(`#${id}`) ?? (doc.getElementById(id) as T | null);

  const sendControl = (detail: Record<string, unknown>) => {
    window.dispatchEvent(new CustomEvent('dotwork:lottie-control', { detail }));
  };

  const teardownInteractive = () => {
    while (activeCleanups.length > 0) {
      activeCleanups.pop()?.();
    }
    hydrated = false;
  };

  const hydrateInteractive = () => {
    if (hydrated) return;
    hydrated = true;

    let latest: LottieTelemetry | null = null;
    let lastStructureKey = '';

    const setStatus = (msg: string) => {
      const el = byId('ls-status');
      if (el) el.textContent = msg;
    };

    const on = (id: string, type: string, fn: (ev: Event) => void) => {
      const el = byId(id);
      if (!el) return;
      el.addEventListener(type, fn);
      activeCleanups.push(() => el.removeEventListener(type, fn));
    };

    // Mount interactive `<input type="range">` scrubber inside `#ls-scrubber-slot`
    const scrubberSlot = byId('ls-scrubber-slot');
    let scrubberInput: HTMLInputElement | null = null;
    if (scrubberSlot) {
      const savedHtml = scrubberSlot.innerHTML;
      scrubberSlot.textContent = '';
      const input = doc.createElement('input');
      input.type = 'range';
      input.min = '0';
      input.max = '1000';
      input.value = '250';
      input.setAttribute('aria-label', 'Timeline Scrubber');
      input.style.width = '100%';
      input.style.accentColor = '#52ffd8';
      input.style.cursor = 'pointer';
      const onInput = () => {
        const p = Number(input.value) / 1000;
        sendControl({ action: 'pause' });
        sendControl({ action: 'seekProgress', progress: p });
      };
      input.addEventListener('input', onInput);
      scrubberSlot.appendChild(input);
      scrubberInput = input;
      activeCleanups.push(() => {
        input.removeEventListener('input', onInput);
        scrubberSlot.innerHTML = savedHtml;
      });
    }

    // Hidden `<input type="file" accept=".json,.lottie,application/json,application/zip">`
    const fileInput = doc.createElement('input');
    fileInput.type = 'file';
    fileInput.accept = '.json,.lottie,application/json,application/zip';
    fileInput.style.display = 'none';
    doc.body.appendChild(fileInput);
    activeCleanups.push(() => fileInput.remove());

    const loadDroppedOrPickedFile = async (file: File) => {
      const lower = file.name.toLowerCase();
      setStatus(`Loading ${file.name}…`);
      try {
        if (lower.endsWith('.lottie') || lower.endsWith('.zip')) {
          const buf = new Uint8Array(await file.arrayBuffer());
          sendControl({
            action: 'loadDotLottieBase64',
            name: file.name.replace(/\.(?:lottie|zip)$/i, ''),
            base64: bytesToBase64(buf),
          });
          setStatus(`Loaded dotLottie archive: ${file.name}`);
        } else {
          const text = await file.text();
          const parsed = JSON.parse(text);
          sendControl({
            action: 'loadJson',
            name: file.name.replace(/\.json$/i, ''),
            json: parsed,
          });
          setStatus(`Loaded Lottie JSON: ${file.name}`);
        }
        ctx.emit('lottieFileLoaded', { filename: file.name });
      } catch (err) {
        setStatus(`Failed to load ${file.name}: ${err instanceof Error ? err.message : String(err)}`);
      }
    };

    const onFileChange = () => {
      const file = fileInput.files?.[0];
      if (file) void loadDroppedOrPickedFile(file);
      fileInput.value = '';
    };
    fileInput.addEventListener('change', onFileChange);
    activeCleanups.push(() => fileInput.removeEventListener('change', onFileChange));

    // Drag & Drop `.json` / `.lottie` onto Stage
    const dropZone = byId('ls-drop-zone');
    if (dropZone) {
      const onDragOver = (e: Event) => {
        e.preventDefault();
        dropZone.style.borderColor = '#52ffd8';
      };
      const onDragLeave = () => {
        dropZone.style.borderColor = 'var(--border, #253358)';
      };
      const onDrop = (e: Event) => {
        e.preventDefault();
        dropZone.style.borderColor = 'var(--border, #253358)';
        const dt = (e as DragEvent).dataTransfer;
        const file = dt?.files?.[0];
        if (file) void loadDroppedOrPickedFile(file);
      };
      dropZone.addEventListener('dragover', onDragOver);
      dropZone.addEventListener('dragleave', onDragLeave);
      dropZone.addEventListener('drop', onDrop);
      activeCleanups.push(() => {
        dropZone.removeEventListener('dragover', onDragOver);
        dropZone.removeEventListener('dragleave', onDragLeave);
        dropZone.removeEventListener('drop', onDrop);
      });
    }

    // Preset buttons
    const presets: Array<[string, string]> = [
      ['ls-preset-rocket', 'rocket-launch'],
      ['ls-preset-pulse', 'pulse-orb'],
      ['ls-preset-check', 'success-check'],
      ['ls-preset-equalizer', 'music-equalizer'],
      ['ls-preset-procedural', 'procedural'],
    ];
    const highlightPreset = (activeId: string) => {
      for (const [domId, preset] of presets) {
        const btn = byId(domId);
        if (!btn) continue;
        const isAct = preset === activeId;
        btn.style.background = isAct ? 'var(--accent, #52ffd8)' : 'var(--surfaceAlt, #161f38)';
        btn.style.color = isAct
          ? '#060913'
          : preset === 'procedural'
            ? 'var(--accent2, #a78bfa)'
            : 'var(--muted, #94a3b8)';
      }
    };
    for (const [domId, preset] of presets) {
      on(domId, 'click', () => {
        highlightPreset(preset);
        sendControl({ action: 'setPreset', preset });
        setStatus(`Switched preset -> ${preset}`);
      });
    }

    on('ls-btn-open', 'click', () => fileInput.click());
    on('ls-btn-export', 'click', () => sendControl({ action: 'requestExport' }));
    on('ls-btn-play', 'click', () => sendControl({ action: 'togglePlay' }));
    on('ls-btn-reset', 'click', () => sendControl({ action: 'reset' }));
    on('ls-btn-reset-colors', 'click', () => {
      sendControl({ action: 'resetColors' });
      setStatus('Reset all live color overrides');
    });

    const speedMap: Array<[string, number]> = [
      ['ls-speed-05', 0.5],
      ['ls-speed-10', 1.0],
      ['ls-speed-20', 2.0],
    ];
    for (const [domId, sp] of speedMap) {
      on(domId, 'click', () => sendControl({ action: 'setSpeed', speed: sp }));
    }

    on('ls-loop-mode', 'click', () => {
      const order: Array<'loop' | 'bounce' | 'once'> = ['loop', 'bounce', 'once'];
      const cur = latest?.loopMode ?? 'loop';
      const next = order[(order.indexOf(cur) + 1) % order.length]!;
      sendControl({ action: 'setLoopMode', loopMode: next });
    });

    on('ls-direction', 'click', () => {
      const next = latest?.direction === 'reverse' ? 'forward' : 'reverse';
      sendControl({ action: 'setDirection', direction: next });
    });

    const renderStructure = (t: LottieTelemetry) => {
      const markersRow = byId('ls-markers-row');
      if (markersRow) {
        markersRow.textContent = '';
        const lbl = doc.createElement('span');
        lbl.style.fontSize = '11px';
        lbl.style.color = 'var(--muted, #94a3b8)';
        lbl.textContent = 'Markers:';
        markersRow.appendChild(lbl);

        const allBtn = doc.createElement('button');
        allBtn.textContent = 'Full';
        allBtn.style.padding = '3px 8px';
        allBtn.style.borderRadius = '6px';
        allBtn.style.border = '1px solid var(--border, #253358)';
        allBtn.style.background = !t.marker ? 'var(--accent, #52ffd8)' : 'var(--surfaceAlt, #161f38)';
        allBtn.style.color = !t.marker ? '#060913' : 'var(--muted, #94a3b8)';
        allBtn.style.fontSize = '11px';
        allBtn.style.fontWeight = '700';
        allBtn.style.cursor = 'pointer';
        allBtn.addEventListener('click', () => sendControl({ action: 'setMarker', marker: '' }));
        markersRow.appendChild(allBtn);

        for (const m of t.markers) {
          const b = doc.createElement('button');
          const active = t.marker.toLowerCase() === m.cm.toLowerCase();
          b.textContent = m.cm;
          b.style.padding = '3px 8px';
          b.style.borderRadius = '6px';
          b.style.border = '1px solid var(--border, #253358)';
          b.style.background = active ? 'var(--accent2, #a78bfa)' : 'var(--surfaceAlt, #161f38)';
          b.style.color = active ? '#060913' : 'var(--ink, #f1f5f9)';
          b.style.fontSize = '11px';
          b.style.fontWeight = '600';
          b.style.cursor = 'pointer';
          b.addEventListener('click', () => sendControl({ action: 'setMarker', marker: m.cm }));
          markersRow.appendChild(b);
        }
      }

      const swatchesGrid = byId('ls-swatches-grid');
      if (swatchesGrid) {
        swatchesGrid.textContent = '';
        for (const hex of t.palette.slice(0, 12)) {
          const current = t.colorOverrides[hex.toLowerCase()] ?? hex;
          const wrap = doc.createElement('label');
          wrap.style.display = 'inline-flex';
          wrap.style.alignItems = 'center';
          wrap.style.gap = '6px';
          wrap.style.padding = '4px 8px';
          wrap.style.borderRadius = '8px';
          wrap.style.background = 'var(--surfaceAlt, #161f38)';
          wrap.style.border = '1px solid var(--border, #253358)';
          wrap.style.cursor = 'pointer';
          wrap.style.fontSize = '10px';
          wrap.style.fontFamily = 'ui-monospace, monospace';

          const picker = doc.createElement('input');
          picker.type = 'color';
          picker.value = current.length === 7 ? current : '#52ffd8';
          picker.style.width = '18px';
          picker.style.height = '18px';
          picker.style.border = 'none';
          picker.style.background = 'transparent';
          picker.style.cursor = 'pointer';
          picker.addEventListener('input', () => {
            sendControl({ action: 'setColorOverride', fromColor: hex, toColor: picker.value });
          });

          const code = doc.createElement('span');
          code.textContent = current.toUpperCase();
          wrap.appendChild(picker);
          wrap.appendChild(code);
          swatchesGrid.appendChild(wrap);
        }
      }

      const layersList = byId('ls-layers-list');
      if (layersList) {
        layersList.textContent = '';
        for (const layer of t.layers) {
          const row = doc.createElement('button');
          row.style.display = 'flex';
          row.style.alignItems = 'center';
          row.style.justifyContent = 'space-between';
          row.style.padding = '7px 10px';
          row.style.borderRadius = '8px';
          row.style.border = '1px solid var(--border, #253358)';
          row.style.background = layer.visible ? 'var(--surfaceAlt, #161f38)' : 'var(--bg, #080b14)';
          row.style.color = layer.visible ? 'var(--ink, #f1f5f9)' : 'var(--muted, #94a3b8)';
          row.style.opacity = layer.visible ? '1' : '0.55';
          row.style.cursor = 'pointer';
          row.style.fontSize = '12px';
          row.style.textAlign = 'left';

          const left = doc.createElement('span');
          left.textContent = `${layer.visible ? '●' : '○'}  ${layer.name}`;
          const right = doc.createElement('span');
          right.style.fontSize = '10px';
          right.style.fontFamily = 'ui-monospace, monospace';
          right.style.color = 'var(--accent, #52ffd8)';
          right.textContent = layer.typeLabel;

          row.appendChild(left);
          row.appendChild(right);
          row.addEventListener('click', () => {
            sendControl({
              action: 'toggleLayerVisibility',
              layerKey: layer.name,
              visible: !layer.visible,
            });
          });
          layersList.appendChild(row);
        }
      }
    };

    const onTelemetry = (ev: Event) => {
      const t = (ev as CustomEvent<LottieTelemetry>).detail;
      if (!t) return;
      latest = t;

      const playBtn = byId('ls-btn-play');
      if (playBtn) playBtn.textContent = t.playing ? 'Pause' : 'Play';

      const frameReadout = byId('ls-frame-readout');
      if (frameReadout) {
        frameReadout.textContent = `f ${Math.round(t.frame)} / ${Math.round(t.outFrame)} · ${t.fps}fps`;
      }

      if (scrubberInput) {
        scrubberInput.value = String(Math.round(t.progress * 1000));
      }

      const loopBtn = byId('ls-loop-mode');
      if (loopBtn) loopBtn.textContent = `Loop: ${t.loopMode}`;

      const dirBtn = byId('ls-direction');
      if (dirBtn) dirBtn.textContent = `Dir: ${t.direction}`;

      for (const [domId, sp] of speedMap) {
        const btn = byId(domId);
        if (!btn) continue;
        const active = Math.abs(t.speed - sp) < 0.05;
        btn.style.borderColor = active ? 'var(--accent, #52ffd8)' : 'var(--border, #253358)';
        btn.style.color = active ? 'var(--accent, #52ffd8)' : 'var(--muted, #94a3b8)';
      }

      const compName = byId('ls-comp-name');
      if (compName) compName.textContent = t.name;

      const compStats = byId('ls-comp-stats');
      if (compStats) {
        compStats.textContent = `${t.width}×${t.height} · ${t.fps}fps · ${t.durationSeconds.toFixed(2)}s · ${t.layers.length} layers`;
      }

      const structureKey = JSON.stringify({
        name: t.name,
        marker: t.marker,
        markers: t.markers,
        palette: t.palette,
        colorOverrides: t.colorOverrides,
        layers: t.layers.map((l) => [l.name, l.visible, l.typeLabel]),
      });
      if (structureKey !== lastStructureKey) {
        lastStructureKey = structureKey;
        renderStructure(t);
      }
    };
    window.addEventListener('dotwork:lottie-telemetry', onTelemetry);
    activeCleanups.push(() => window.removeEventListener('dotwork:lottie-telemetry', onTelemetry));

    const onExport = (ev: Event) => {
      const detail = (ev as CustomEvent<{ filename: string; json: string }>).detail;
      if (!detail?.json) return;
      try {
        const blob = new Blob([detail.json], { type: 'application/json' });
        const url = URL.createObjectURL(blob);
        const a = doc.createElement('a');
        a.href = url;
        a.download = detail.filename || 'animation.json';
        a.click();
        setTimeout(() => URL.revokeObjectURL(url), 1000);
        setStatus(`Exported standard Bodymovin Lottie JSON -> ${detail.filename} (${detail.json.length} bytes)`);
      } catch {
        setStatus(`Prepared Lottie JSON (${detail.json.length} bytes)`);
      }
    };
    window.addEventListener('dotwork:lottie-export', onExport);
    activeCleanups.push(() => window.removeEventListener('dotwork:lottie-export', onExport));

    // Request initial snapshot (and retry briefly in case mounted child engine attaches on next tick)
    sendControl({ action: 'requestTelemetry' });
    const retryTimer = window.setTimeout(() => sendControl({ action: 'requestTelemetry' }), 120);
    activeCleanups.push(() => window.clearTimeout(retryTimer));
  };

  if (ctx.renderMode === 'preview') {
    hydrateInteractive();
  }

  return {
    update(_props: Record<string, unknown>, _variants: Record<string, boolean>, nextMode: 'canvas' | 'preview') {
      if (nextMode === 'preview') {
        hydrateInteractive();
      } else {
        teardownInteractive();
      }
    },
    unmount() {
      teardownInteractive();
    },
  };
}
