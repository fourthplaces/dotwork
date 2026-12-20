// Pure, zero-React Wall-25b DOM Color, Gradient & Glass Picker widget.
// All markup, layout, icons, glass backdrop, and theme tokens live 100% in `color-picker.pc`
// (compiled to `color-picker.pc.dom.ts`). This controller owns only color math, 60fps
// pointer-captured dragging (zero DOM teardown during drag), and popover lifecycle.

import type { InspectorControlSpec, InspectorTokenSwatch } from '@dotwork/stage-protocol';
import type { SaveColorTokenRequest, SaveColorTokenResult } from '../models.ts';
import {
  apcaContrastLc,
  buildAaCurvePath,
  createDefaultGradientFromColor,
  formatColorForDisplay,
  hsvaToRgba,
  isCssGradient,
  parseCssColor,
  parseCssGradient,
  rgbaToCssString,
  rgbaToHex,
  rgbaToHsva,
  sampleGradientColor,
  serializeCssGradient,
  snapHsvaValueToContrast,
  wcagContrastRatio,
  type ColorFormat,
  type GradientKind,
  type HsvaColor,
  type ParsedGradient,
  type RgbaColor,
} from '../primitives/ColorMath.ts';
import {
  createColorPickerBackdrop,
  createColorPickerGradStopHandle,
  createColorPickerPopover,
  createColorPickerSwatchBtn,
  createColorPickerTrigger,
  type PcDomHandle,
} from '../studio-ui.dotproj/pc/color-picker.pc.dom.ts';

const DEFAULT_CONTRAST_BG: RgbaColor = { r: 21, g: 25, b: 32, a: 1 };

type EyeDropperCtor = new () => { open: () => Promise<{ sRGBHex: string }> };
type PickerMode = 'solid' | 'gradient' | 'glass';

export interface ColorPickerWidgetOptions {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'color' }>;
  onChange: (
    targetId: string | null,
    controlId: string,
    value: string,
    coalesceKey?: string,
  ) => void;
  onControlDragStateChange?: (controlId: string, dragging: boolean) => void;
  onSaveColorToken?: (
    req: SaveColorTokenRequest,
  ) => Promise<SaveColorTokenResult | void> | SaveColorTokenResult | void;
  colorTokenTargetLabel?: string | null;
  contrastBackground?: string | null;
  placement?: 'left-of-sidebar' | 'above' | 'below';
  customTriggerLabel?: string | null;
  triggerVariant?: 'default' | 'rainbowDot';
  /** @deprecated Prefer `triggerVariant: 'rainbowDot'`. */
  triggerClassName?: string | null;
  triggerTestId?: string | null;
  triggerTitle?: string | null;
}

interface ParsedGlass {
  blur: number;
  fallback: RgbaColor;
}

function isGlassValue(raw: string): boolean {
  return /^glass\s*\(/i.test(raw.trim());
}

function parseGlassValue(raw: string): ParsedGlass {
  const s = raw.trim();
  const blurMatch = /blur\s*:\s*([0-9.]+)/i.exec(s);
  const fbMatch = /fallback\s*:\s*([^)]+)\)/i.exec(s);
  const blur = blurMatch ? Math.max(0, Math.min(48, Number(blurMatch[1]) || 16)) : 16;
  const fallback =
    (fbMatch ? parseCssColor(fbMatch[1]!.trim()) : null) ?? { r: 24, g: 28, b: 38, a: 0.65 };
  return { blur, fallback };
}

function serializeGlassValue(g: ParsedGlass): string {
  const fb = g.fallback.a < 0.999 ? rgbaToCssString(g.fallback) : rgbaToHex(g.fallback);
  return `glass(blur: ${Math.round(g.blur)}px, fallback: ${fb})`;
}

function detectMode(raw: string, allowGradient?: boolean, allowGlass?: boolean): PickerMode {
  if (allowGlass && isGlassValue(raw)) return 'glass';
  if (allowGradient && isCssGradient(raw)) return 'gradient';
  return 'solid';
}

function resolveTokenDisplayValue(
  raw: string,
  tokenSwatches?: InspectorTokenSwatch[],
): { resolved: string; tokenName: string | null } {
  const s = raw.trim();
  const varMatch = /^var\(\s*([a-zA-Z0-9_.-]+)\s*\)$/.exec(s);
  if (varMatch && tokenSwatches) {
    const key = varMatch[1]!;
    const hit = tokenSwatches.find(
      (t) => t.ref === s || t.name === key || t.ref === `var(${key})`,
    );
    if (hit) return { resolved: hit.value, tokenName: hit.name };
  }
  return { resolved: s, tokenName: varMatch ? varMatch[1]! : null };
}

function isRainbowDotTrigger(opts: ColorPickerWidgetOptions): boolean {
  return opts.triggerVariant === 'rainbowDot' || Boolean(opts.triggerClassName);
}

export function createColorPickerWidget(initialOpts: ColorPickerWidgetOptions) {
  let opts = initialOpts;
  let open = false;
  let format: ColorFormat = 'hex';
  let lastIdentityKey = `${opts.targetId ?? ''}:${opts.control.id}`;
  let mode: PickerMode = detectMode(
    resolveTokenDisplayValue(opts.control.value, opts.control.tokenSwatches).resolved,
    opts.control.allowGradient,
    opts.control.allowGlass,
  );
  let activeStopIdx = 0;
  let stopIdSeq = 0;
  let saveMode = false;
  let draggingCount = 0;

  let liveHsva: HsvaColor = { h: 210, s: 0.36, v: 0.82, a: 1 };
  let liveGrad: ParsedGradient | null = null;
  let liveGlass: ParsedGlass = { blur: 16, fallback: { r: 24, g: 28, b: 38, a: 0.65 } };

  let popover: PcDomHandle | null = null;
  let backdrop: PcDomHandle | null = null;
  let popoverCleanups: Array<() => void> = [];
  let stopHandles: Array<{ handle: PcDomHandle; cleanup: () => void }> = [];
  let swatchHandles: Array<{ handle: PcDomHandle; unsub: () => void }> = [];
  let tokenSwatchHandles: Array<{ handle: PcDomHandle; unsub: () => void }> = [];
  let lastStopsSig = '';
  let lastSwatchesSig = '';
  let lastTokenSwatchesSig = '';

  const triggerHandle = createColorPickerTrigger({
    label: '',
    testId: opts.triggerTestId ?? `color-trigger-${opts.control.id}`,
    titleText: opts.triggerTitle ?? opts.control.label,
    isToken: false,
    rainbowDot: isRainbowDotTrigger(opts),
  });
  const root = triggerHandle.root as HTMLDivElement;
  const triggerBtn = triggerHandle.nodes.triggerBtn as HTMLButtonElement;
  const triggerSwatch = triggerHandle.nodes.swatchFill as HTMLSpanElement;

  const getContrastBg = (): RgbaColor =>
    (opts.contrastBackground ? parseCssColor(opts.contrastBackground) : null) ?? DEFAULT_CONTRAST_BG;

  const readStateFromOpts = () => {
    const { resolved } = resolveTokenDisplayValue(opts.control.value, opts.control.tokenSwatches);
    const css = resolved || '#85aed1';
    const isGrad = mode === 'gradient' && Boolean(opts.control.allowGradient);
    const isGlass = mode === 'glass' && Boolean(opts.control.allowGlass);

    if (isGlass) {
      liveGlass = isGlassValue(css)
        ? parseGlassValue(css)
        : {
            blur: liveGlass.blur || 16,
            fallback: parseCssColor(css) ?? liveGlass.fallback,
          };
      liveHsva = rgbaToHsva(liveGlass.fallback);
      liveGrad = null;
      return;
    }

    if (isGrad) {
      const parsed = isCssGradient(css) ? parseCssGradient(css) : null;
      const baseRgba = parseCssColor(css) ?? { r: 133, g: 174, b: 209, a: 1 };
      liveGrad = parsed ?? liveGrad ?? createDefaultGradientFromColor(baseRgba);
      if (activeStopIdx >= liveGrad.stops.length) activeStopIdx = 0;
      const stopColor = liveGrad.stops[activeStopIdx]?.color ?? baseRgba;
      liveHsva = rgbaToHsva(stopColor);
      return;
    }

    liveGrad = null;
    const solidRgba =
      (isCssGradient(css)
        ? parseCssGradient(css)?.stops[0]?.color
        : isGlassValue(css)
          ? parseGlassValue(css).fallback
          : parseCssColor(css)) ?? { r: 133, g: 174, b: 209, a: 1 };
    liveHsva = rgbaToHsva(solidRgba);
  };

  const emitSolid = (rgba: RgbaColor, coalesce?: string) => {
    const nextStr = rgba.a < 0.999 ? rgbaToCssString(rgba) : rgbaToHex(rgba);
    opts.onChange(opts.targetId, opts.control.id, nextStr, coalesce);
  };

  const emitGradient = (grad: ParsedGradient, coalesce?: string) => {
    liveGrad = grad;
    opts.onChange(opts.targetId, opts.control.id, serializeCssGradient(grad), coalesce);
  };

  const emitGlass = (glass: ParsedGlass, coalesce?: string) => {
    liveGlass = glass;
    opts.onChange(opts.targetId, opts.control.id, serializeGlassValue(glass), coalesce);
  };

  const formatTriggerSummary = (): { css: string; label: string; isToken: boolean } => {
    const { resolved, tokenName } = resolveTokenDisplayValue(
      opts.control.value,
      opts.control.tokenSwatches,
    );
    const css = resolved || '#85aed1';
    if (opts.customTriggerLabel) {
      return { css, label: opts.customTriggerLabel, isToken: Boolean(tokenName) };
    }
    if (tokenName) {
      return { css, label: tokenName, isToken: true };
    }
    if (isGlassValue(css)) {
      const g = parseGlassValue(css);
      return {
        css: rgbaToCssString(g.fallback),
        label: `Glass · ${Math.round(g.blur)}px`,
        isToken: false,
      };
    }
    if (isCssGradient(css)) {
      const g = parseCssGradient(css);
      const kind = g ? g.kind.charAt(0).toUpperCase() + g.kind.slice(1) : 'Gradient';
      return {
        css,
        label: g ? `${kind} (${g.stops.length} stops)` : 'Gradient',
        isToken: false,
      };
    }
    const rgba = parseCssColor(css);
    if (rgba) {
      const hex = rgbaToHex(rgba, true);
      const label = rgba.a < 0.999 ? `${hex} · ${Math.round(rgba.a * 100)}%` : hex;
      return { css: rgbaToCssString(rgba), label, isToken: false };
    }
    return { css, label: opts.control.value, isToken: false };
  };

  const syncTrigger = () => {
    const { css, label, isToken } = formatTriggerSummary();
    triggerHandle.update({
      label,
      isToken,
      rainbowDot: isRainbowDotTrigger(opts),
      testId: opts.triggerTestId ?? `color-trigger-${opts.control.id}`,
      titleText: opts.triggerTitle ?? opts.control.label,
    });
    triggerSwatch.style.background = css;
  };

  const clearStopHandles = () => {
    for (const s of stopHandles) {
      s.cleanup();
      s.handle.destroy();
    }
    stopHandles = [];
    lastStopsSig = '';
  };

  const clearSwatches = () => {
    for (const s of swatchHandles) {
      s.unsub();
      s.handle.destroy();
    }
    swatchHandles = [];
    lastSwatchesSig = '';
  };

  const clearTokenSwatches = () => {
    for (const s of tokenSwatchHandles) {
      s.unsub();
      s.handle.destroy();
    }
    tokenSwatchHandles = [];
    lastTokenSwatchesSig = '';
  };

  const syncGradientStops = () => {
    if (!popover) return;
    const gradBar = popover.nodes.gradBar as HTMLDivElement;
    if (mode !== 'gradient' || !opts.control.allowGradient || !liveGrad) {
      if (stopHandles.length > 0) {
        clearStopHandles();
        gradBar.replaceChildren();
      }
      return;
    }

    const sig = `${liveGrad.stops.length}:${liveGrad.stops.map((s) => s.id).join(',')}`;
    if (sig !== lastStopsSig) {
      clearStopHandles();
      gradBar.replaceChildren();
      lastStopsSig = sig;
      liveGrad.stops.forEach((st, idx) => {
        const handle = createColorPickerGradStopHandle({
          active: idx === activeStopIdx,
          titleText: `Stop ${idx + 1} (${Math.round(st.position)}%) · Drag to move`,
        });
        const btn = handle.root as HTMLButtonElement;
        let draggingStop = false;
        const onDown = (e: PointerEvent) => {
          e.preventDefault();
          e.stopPropagation();
          btn.setPointerCapture(e.pointerId);
          draggingStop = true;
          draggingCount += 1;
          activeStopIdx = idx;
          if (liveGrad?.stops[idx]) {
            liveHsva = rgbaToHsva(liveGrad.stops[idx]!.color);
          }
          syncPopoverInPlace();
          opts.onControlDragStateChange?.(opts.control.id, true);
        };
        const onMove = (e: PointerEvent) => {
          if (!draggingStop || !liveGrad) return;
          const rect = gradBar.getBoundingClientRect();
          const pos = Math.round(
            Math.max(0, Math.min(100, ((e.clientX - rect.left) / Math.max(1, rect.width)) * 100)),
          );
          const nextStops = liveGrad.stops.map((s, i) => (i === idx ? { ...s, position: pos } : s));
          liveGrad = { ...liveGrad, stops: nextStops };
          syncPopoverInPlace();
          emitGradient(liveGrad, `${opts.control.id}:stop-${idx}`);
        };
        const onEnd = (e: PointerEvent) => {
          if (!draggingStop) return;
          draggingStop = false;
          if (draggingCount > 0) draggingCount -= 1;
          if (btn.hasPointerCapture(e.pointerId)) btn.releasePointerCapture(e.pointerId);
          opts.onControlDragStateChange?.(opts.control.id, false);
        };
        btn.addEventListener('pointerdown', onDown);
        btn.addEventListener('pointermove', onMove);
        btn.addEventListener('pointerup', onEnd);
        btn.addEventListener('pointercancel', onEnd);
        gradBar.appendChild(btn);
        stopHandles.push({
          handle,
          cleanup: () => {
            btn.removeEventListener('pointerdown', onDown);
            btn.removeEventListener('pointermove', onMove);
            btn.removeEventListener('pointerup', onEnd);
            btn.removeEventListener('pointercancel', onEnd);
          },
        });
      });
    }

    // Update live positions & colors in place
    liveGrad.stops.forEach((st, idx) => {
      const entry = stopHandles[idx];
      if (!entry) return;
      entry.handle.update({
        active: idx === activeStopIdx,
        titleText: `Stop ${idx + 1} (${Math.round(st.position)}%) · Drag to move`,
      });
      const btn = entry.handle.root as HTMLButtonElement;
      btn.style.left = `${Math.max(3, Math.min(97, st.position))}%`;
      btn.style.background = rgbaToCssString(st.color);
    });
  };

  const syncSwatches = () => {
    if (!popover) return;
    const swatchesGrid = popover.nodes.swatchesGrid as HTMLDivElement;
    const swatches = (opts.control.swatches ?? []).slice(0, 18);
    const swSig = `${swatches.join('|')}::${opts.control.value.toLowerCase()}`;
    if (swSig !== lastSwatchesSig) {
      clearSwatches();
      swatchesGrid.replaceChildren();
      lastSwatchesSig = swSig;
      for (const hex of swatches) {
        const handle = createColorPickerSwatchBtn({
          selected: opts.control.value.toLowerCase() === hex.toLowerCase(),
          titleText: hex,
        });
        (handle.root as HTMLButtonElement).style.background = hex;
        const unsub =
          handle.onSignal?.('clicked', () => {
            mode = detectMode(hex, opts.control.allowGradient, opts.control.allowGlass);
            opts.onChange(opts.targetId, opts.control.id, hex);
          }) ?? (() => {});
        swatchesGrid.appendChild(handle.root);
        swatchHandles.push({ handle, unsub });
      }
    }

    const tokenGrid = popover.nodes.tokenSwatchesGrid as HTMLDivElement;
    const tokens = (opts.control.tokenSwatches ?? []).slice(0, 24);
    const tokSig = `${tokens.map((t) => `${t.name}=${t.ref}:${t.value}`).join('|')}::${opts.control.value}`;
    if (tokSig !== lastTokenSwatchesSig) {
      clearTokenSwatches();
      tokenGrid.replaceChildren();
      lastTokenSwatchesSig = tokSig;
      for (const sw of tokens) {
        const isSelected = opts.control.value === sw.ref || opts.control.value === sw.value;
        const handle = createColorPickerSwatchBtn({
          selected: isSelected,
          titleText: `${sw.name} (${sw.value})`,
        });
        (handle.root as HTMLButtonElement).style.background = sw.value;
        const unsub =
          handle.onSignal?.('clicked', () => {
            const emitVal = opts.control.supportsTokenRef !== false ? sw.ref : sw.value;
            if (opts.control.allowGradient && isCssGradient(sw.value)) {
              mode = 'gradient';
            } else if (opts.control.allowGlass && isGlassValue(sw.value)) {
              mode = 'glass';
            } else {
              mode = 'solid';
            }
            opts.onChange(opts.targetId, opts.control.id, emitVal);
          }) ?? (() => {});
        tokenGrid.appendChild(handle.root);
        tokenSwatchHandles.push({ handle, unsub });
      }
    }
  };

  const syncPopoverInPlace = () => {
    if (!popover) return;
    const rgba = hsvaToRgba(liveHsva);
    const pureHue = `hsl(${Math.round(liveHsva.h)}, 100%, 50%)`;
    const opaqueRgb = `rgb(${Math.round(rgba.r)}, ${Math.round(rgba.g)}, ${Math.round(rgba.b)})`;
    const bgRgba = getContrastBg();
    const ratio = wcagContrastRatio(rgba, bgRgba);
    const lc = Math.abs(apcaContrastLc(rgba, bgRgba));
    const grade = ratio >= 7 ? 'AAA' : ratio >= 4.5 ? 'AA' : ratio >= 3 ? 'AA+' : 'Low';
    const EyeDropperApi = (window as unknown as { EyeDropper?: EyeDropperCtor }).EyeDropper;
    const isGrad = mode === 'gradient' && Boolean(opts.control.allowGradient) && Boolean(liveGrad);
    const isGlass = mode === 'glass' && Boolean(opts.control.allowGlass);

    popover.update({
      titleText: opts.control.label,
      ariaLabel: `${opts.control.label} color picker`,
      formatLabel: format.toUpperCase(),
      textTestId: `color-text-input-${opts.control.id}`,
      contrastText: `${ratio.toFixed(1)}:1 · ${grade} · Lc ${Math.round(lc)}`,
      saveButtonLabel: opts.colorTokenTargetLabel
        ? `+ Save token to ${opts.colorTokenTargetLabel}`
        : '+ Save as token',
      glassBlurLabel: `${Math.round(liveGlass.blur)}px`,
      showModeTabs: Boolean(opts.control.allowGradient || opts.control.allowGlass),
      allowGradient: Boolean(opts.control.allowGradient),
      allowGlass: Boolean(opts.control.allowGlass),
      modeSolid: mode === 'solid',
      modeGradient: isGrad,
      modeGlass: isGlass,
      showEyedropper: Boolean(EyeDropperApi),
      showGradAngle: isGrad && (liveGrad!.kind === 'linear' || liveGrad!.kind === 'conic'),
      showRemoveStop: isGrad && liveGrad!.stops.length > 2,
      showSnapAa: ratio < 4.5,
      hasSwatches: Boolean(opts.control.swatches && opts.control.swatches.length > 0),
      hasTokenSwatches: Boolean(opts.control.tokenSwatches && opts.control.tokenSwatches.length > 0),
      showSaveToken: Boolean(opts.onSaveColorToken),
      savingToken: saveMode,
    });

    const svBox = popover.nodes.svBox as HTMLDivElement;
    svBox.style.background = pureHue;

    const svThumb = popover.nodes.svThumb as HTMLDivElement;
    svThumb.style.left = `${liveHsva.s * 100}%`;
    svThumb.style.top = `${(1 - liveHsva.v) * 100}%`;
    svThumb.style.background = rgbaToCssString(rgba);

    const aaPath = popover.nodes.aaPath as SVGPathElement;
    aaPath.setAttribute('d', buildAaCurvePath(liveHsva.h, bgRgba, 4.5) || '');

    const hueThumb = popover.nodes.hueThumb as HTMLDivElement;
    hueThumb.style.left = `${(liveHsva.h / 360) * 100}%`;
    hueThumb.style.background = pureHue;

    const alphaGrad = popover.nodes.alphaGrad as HTMLDivElement;
    alphaGrad.style.background = `linear-gradient(to right, rgba(${Math.round(rgba.r)},${Math.round(rgba.g)},${Math.round(rgba.b)},0), ${opaqueRgb})`;

    const alphaThumb = popover.nodes.alphaThumb as HTMLDivElement;
    alphaThumb.style.left = `${liveHsva.a * 100}%`;
    alphaThumb.style.background = rgbaToCssString(rgba);

    const textInp = popover.nodes.textInput as HTMLInputElement;
    if (document.activeElement !== textInp) {
      textInp.value =
        isGrad && liveGrad
          ? serializeCssGradient(liveGrad)
          : isGlass
            ? serializeGlassValue(liveGlass)
            : formatColorForDisplay(rgba, format);
    }

    const alphaInp = popover.nodes.alphaInput as HTMLInputElement;
    if (document.activeElement !== alphaInp) {
      alphaInp.value = String(Math.round(liveHsva.a * 100));
    }

    if (isGrad && liveGrad) {
      const gradKindSelect = popover.nodes.gradKindSelect as HTMLSelectElement;
      if (gradKindSelect.value !== liveGrad.kind) gradKindSelect.value = liveGrad.kind;
      const gradAngleInput = popover.nodes.gradAngleInput as HTMLInputElement;
      if (document.activeElement !== gradAngleInput) {
        gradAngleInput.value = String(Math.round(liveGrad.angle));
      }
      const gradBar = popover.nodes.gradBar as HTMLDivElement;
      gradBar.style.background = serializeCssGradient(liveGrad);
    }

    if (isGlass) {
      const blurInp = popover.nodes.glassBlurRange as HTMLInputElement;
      if (document.activeElement !== blurInp) {
        blurInp.value = String(Math.round(liveGlass.blur));
      }
    }

    syncGradientStops();
    syncSwatches();
  };

  const commitHsva = (nextHsva: HsvaColor, coalesce?: string) => {
    liveHsva = nextHsva;
    const nextRgba = hsvaToRgba(nextHsva);
    if (mode === 'glass' && opts.control.allowGlass) {
      liveGlass = { ...liveGlass, fallback: nextRgba };
      syncPopoverInPlace();
      emitGlass(liveGlass, coalesce);
    } else if (mode === 'gradient' && opts.control.allowGradient && liveGrad) {
      const nextStops = liveGrad.stops.map((st, idx) =>
        idx === activeStopIdx ? { ...st, color: nextRgba } : st,
      );
      liveGrad = { ...liveGrad, stops: nextStops };
      syncPopoverInPlace();
      emitGradient(liveGrad, coalesce);
    } else {
      syncPopoverInPlace();
      emitSolid(nextRgba, coalesce);
    }
  };

  const onEscape = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      e.stopImmediatePropagation();
      closePopover();
    }
  };

  const closePopover = () => {
    open = false;
    saveMode = false;
    draggingCount = 0;
    window.removeEventListener('keydown', onEscape, true);
    for (const c of popoverCleanups) c();
    popoverCleanups = [];
    clearStopHandles();
    clearSwatches();
    clearTokenSwatches();
    popover?.destroy();
    popover = null;
    backdrop?.destroy();
    backdrop = null;
  };

  const bindDragTrack = (
    el: HTMLElement,
    onSample: (e: PointerEvent) => void,
  ) => {
    let active = false;
    const onDown = (e: PointerEvent) => {
      e.preventDefault();
      el.setPointerCapture(e.pointerId);
      active = true;
      draggingCount += 1;
      opts.onControlDragStateChange?.(opts.control.id, true);
      onSample(e);
    };
    const onMove = (e: PointerEvent) => {
      if (active) onSample(e);
    };
    const onEnd = (e: PointerEvent) => {
      if (!active) return;
      active = false;
      if (draggingCount > 0) draggingCount -= 1;
      if (el.hasPointerCapture(e.pointerId)) el.releasePointerCapture(e.pointerId);
      opts.onControlDragStateChange?.(opts.control.id, false);
    };
    el.addEventListener('pointerdown', onDown);
    el.addEventListener('pointermove', onMove);
    el.addEventListener('pointerup', onEnd);
    el.addEventListener('pointercancel', onEnd);
    popoverCleanups.push(() => {
      el.removeEventListener('pointerdown', onDown);
      el.removeEventListener('pointermove', onMove);
      el.removeEventListener('pointerup', onEnd);
      el.removeEventListener('pointercancel', onEnd);
    });
  };

  const openPopover = () => {
    closePopover();
    open = true;
    readStateFromOpts();

    const rect = triggerBtn.getBoundingClientRect();
    const sidebar = triggerBtn.closest('[data-floating-panel="right"]');
    const sidebarLeft = sidebar ? sidebar.getBoundingClientRect().left : rect.left;
    const popW = 264;
    const popH = 380;
    const leftPx =
      opts.placement === 'above' || opts.placement === 'below'
        ? Math.max(10, Math.min(rect.left, window.innerWidth - popW - 10))
        : Math.max(10, Math.min(sidebarLeft - popW - 10, window.innerWidth - popW - 10));
    const topPx =
      opts.placement === 'above'
        ? Math.max(10, rect.top - popH - 8)
        : Math.max(10, Math.min(rect.top, window.innerHeight - popH - 10));

    backdrop = createColorPickerBackdrop();
    const onBackdropDown = () => closePopover();
    backdrop.root.addEventListener('mousedown', onBackdropDown);
    popoverCleanups.push(() => backdrop?.root.removeEventListener('mousedown', onBackdropDown));

    popover = createColorPickerPopover({ leftPx, topPx });

    const onSignal = (name: string, fn: () => void) => {
      const u = popover?.onSignal?.(name, fn);
      if (u) popoverCleanups.push(u);
    };

    const switchMode = (m: PickerMode) => {
      mode = m;
      if (m === 'solid') {
        emitSolid(hsvaToRgba(liveHsva));
      } else if (m === 'gradient') {
        const g = liveGrad ?? createDefaultGradientFromColor(hsvaToRgba(liveHsva));
        liveGrad = g;
        emitGradient(g);
      } else if (m === 'glass') {
        const g: ParsedGlass = { blur: liveGlass.blur || 16, fallback: hsvaToRgba(liveHsva) };
        liveGlass = g;
        emitGlass(g);
      }
      syncPopoverInPlace();
    };

    onSignal('modeSolidClicked', () => switchMode('solid'));
    onSignal('modeGradientClicked', () => switchMode('gradient'));
    onSignal('modeGlassClicked', () => switchMode('glass'));
    onSignal('closeClicked', closePopover);
    onSignal('eyedropperClicked', () => {
      const EyeDropperApi = (window as unknown as { EyeDropper?: EyeDropperCtor }).EyeDropper;
      if (!EyeDropperApi) return;
      void new EyeDropperApi()
        .open()
        .then((res) => {
          const parsed = parseCssColor(res.sRGBHex);
          if (parsed) commitHsva(rgbaToHsva(parsed));
        })
        .catch(() => {});
    });
    onSignal('removeStopClicked', () => {
      if (!liveGrad || liveGrad.stops.length <= 2) return;
      const nextStops = liveGrad.stops.filter((_, i) => i !== activeStopIdx);
      activeStopIdx = Math.max(0, Math.min(activeStopIdx, nextStops.length - 1));
      emitGradient({ ...liveGrad, stops: nextStops });
      syncPopoverInPlace();
    });
    onSignal('formatCycled', () => {
      const order: ColorFormat[] = ['hex', 'rgb', 'hsl', 'oklch'];
      format = order[(order.indexOf(format) + 1) % order.length] ?? 'hex';
      syncPopoverInPlace();
    });
    onSignal('snapAaClicked', () => {
      const snappedV = snapHsvaValueToContrast(liveHsva, getContrastBg(), 4.5);
      commitHsva({ ...liveHsva, v: snappedV });
    });

    const saveInp = popover.nodes.saveTokenInput as HTMLInputElement;
    const doSaveToken = () => {
      const clean = saveInp.value.trim();
      if (!clean) return;
      saveMode = false;
      void Promise.resolve(
        opts.onSaveColorToken?.({
          name: clean,
          value: opts.control.value,
          targetId: opts.targetId,
          controlId: opts.control.id,
        }),
      );
      syncPopoverInPlace();
    };
    onSignal('saveOpenClicked', () => {
      saveMode = true;
      saveInp.value = '';
      syncPopoverInPlace();
      queueMicrotask(() => saveInp.focus());
    });
    onSignal('saveConfirmClicked', doSaveToken);

    const onSaveKeyDown = (e: KeyboardEvent) => {
      e.stopPropagation();
      if (e.key === 'Enter') doSaveToken();
      else if (e.key === 'Escape') {
        saveMode = false;
        syncPopoverInPlace();
      }
    };
    saveInp.addEventListener('keydown', onSaveKeyDown);
    popoverCleanups.push(() => {
      saveInp.removeEventListener('keydown', onSaveKeyDown);
    });

    // Glass blur range
    const blurInp = popover.nodes.glassBlurRange as HTMLInputElement;
    const onBlurDown = () => {
      draggingCount += 1;
      opts.onControlDragStateChange?.(opts.control.id, true);
    };
    const onBlurEnd = () => {
      if (draggingCount > 0) draggingCount -= 1;
      opts.onControlDragStateChange?.(opts.control.id, false);
    };
    const onBlurInput = () => {
      liveGlass = { ...liveGlass, blur: Number(blurInp.value) || 0 };
      syncPopoverInPlace();
      emitGlass(liveGlass, `${opts.control.id}:glass-blur`);
    };
    blurInp.addEventListener('pointerdown', onBlurDown);
    blurInp.addEventListener('pointerup', onBlurEnd);
    blurInp.addEventListener('pointercancel', onBlurEnd);
    blurInp.addEventListener('input', onBlurInput);
    popoverCleanups.push(() => {
      blurInp.removeEventListener('pointerdown', onBlurDown);
      blurInp.removeEventListener('pointerup', onBlurEnd);
      blurInp.removeEventListener('pointercancel', onBlurEnd);
      blurInp.removeEventListener('input', onBlurInput);
    });

    // Gradient kind & angle & click-to-add stop
    const gradKindSelect = popover.nodes.gradKindSelect as HTMLSelectElement;
    const onKindChange = () => {
      if (!liveGrad) return;
      emitGradient({ ...liveGrad, kind: gradKindSelect.value as GradientKind });
      syncPopoverInPlace();
    };
    gradKindSelect.addEventListener('change', onKindChange);
    popoverCleanups.push(() => gradKindSelect.removeEventListener('change', onKindChange));

    const gradAngleInput = popover.nodes.gradAngleInput as HTMLInputElement;
    const onAngleInput = () => {
      const deg = Number(gradAngleInput.value);
      if (liveGrad && Number.isFinite(deg)) {
        emitGradient({ ...liveGrad, angle: deg }, `${opts.control.id}:angle`);
      }
    };
    gradAngleInput.addEventListener('input', onAngleInput);
    popoverCleanups.push(() => gradAngleInput.removeEventListener('input', onAngleInput));

    const gradBar = popover.nodes.gradBar as HTMLDivElement;
    const onGradBarClick = (e: MouseEvent) => {
      if (e.target !== gradBar || !liveGrad) return;
      const barRect = gradBar.getBoundingClientRect();
      const pos = Math.round(
        Math.max(0, Math.min(100, ((e.clientX - barRect.left) / Math.max(1, barRect.width)) * 100)),
      );
      const sampled = sampleGradientColor(liveGrad.stops, pos);
      const newStop = {
        id: `stop-${++stopIdSeq}-${pos}`,
        color: sampled,
        position: pos,
      };
      const nextStops = [...liveGrad.stops, newStop].sort((a, b) => a.position - b.position);
      activeStopIdx = nextStops.findIndex((s) => s.id === newStop.id);
      if (activeStopIdx < 0) activeStopIdx = 0;
      emitGradient({ ...liveGrad, stops: nextStops });
      syncPopoverInPlace();
    };
    gradBar.addEventListener('click', onGradBarClick);
    popoverCleanups.push(() => gradBar.removeEventListener('click', onGradBarClick));

    // 2D SV Canvas, Hue Track, Alpha Track pointer-captured drags
    const svBox = popover.nodes.svBox as HTMLDivElement;
    bindDragTrack(svBox, (e) => {
      const r = svBox.getBoundingClientRect();
      const s = Math.max(0, Math.min(1, (e.clientX - r.left) / Math.max(1, r.width)));
      const v = Math.max(0, Math.min(1, 1 - (e.clientY - r.top) / Math.max(1, r.height)));
      commitHsva({ ...liveHsva, s, v }, `${opts.control.id}:sv`);
    });

    const hueTrack = popover.nodes.hueTrack as HTMLDivElement;
    bindDragTrack(hueTrack, (e) => {
      const r = hueTrack.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (e.clientX - r.left) / Math.max(1, r.width)));
      commitHsva({ ...liveHsva, h: Math.round(ratio * 360) }, `${opts.control.id}:hue`);
    });

    const alphaTrack = popover.nodes.alphaTrack as HTMLDivElement;
    bindDragTrack(alphaTrack, (e) => {
      const r = alphaTrack.getBoundingClientRect();
      const a =
        Math.round(Math.max(0, Math.min(1, (e.clientX - r.left) / Math.max(1, r.width))) * 100) /
        100;
      commitHsva({ ...liveHsva, a }, `${opts.control.id}:alpha`);
    });

    // Value & Alpha text inputs
    const textInp = popover.nodes.textInput as HTMLInputElement;
    const commitTextInput = () => {
      const raw = textInp.value.trim();
      if (!raw) return;
      opts.onChange(opts.targetId, opts.control.id, raw);
    };
    const onTextKeyDown = (e: KeyboardEvent) => {
      e.stopPropagation();
      if (e.key === 'Enter') commitTextInput();
    };
    textInp.addEventListener('keydown', onTextKeyDown);
    textInp.addEventListener('change', commitTextInput);
    popoverCleanups.push(() => {
      textInp.removeEventListener('keydown', onTextKeyDown);
      textInp.removeEventListener('change', commitTextInput);
    });

    const alphaInp = popover.nodes.alphaInput as HTMLInputElement;
    const onAlphaChange = () => {
      const pct = Math.max(0, Math.min(100, Number(alphaInp.value) || 0));
      commitHsva({ ...liveHsva, a: Math.round(pct) / 100 });
    };
    const onAlphaKeyDown = (e: KeyboardEvent) => {
      e.stopPropagation();
      if (e.key === 'Enter') onAlphaChange();
    };
    alphaInp.addEventListener('keydown', onAlphaKeyDown);
    alphaInp.addEventListener('change', onAlphaChange);
    popoverCleanups.push(() => {
      alphaInp.removeEventListener('keydown', onAlphaKeyDown);
      alphaInp.removeEventListener('change', onAlphaChange);
    });

    syncPopoverInPlace();
    document.body.append(backdrop.root, popover.root);
    window.addEventListener('keydown', onEscape, true);
  };

  const unsubTrigger =
    triggerHandle.onSignal?.('clicked', () => {
      if (open) closePopover();
      else openPopover();
    }) ?? (() => {});

  syncTrigger();

  return {
    root,
    update(nextOpts: ColorPickerWidgetOptions) {
      opts = nextOpts;
      const nextKey = `${opts.targetId ?? ''}:${opts.control.id}`;
      if (nextKey !== lastIdentityKey) {
        lastIdentityKey = nextKey;
        const { resolved } = resolveTokenDisplayValue(
          opts.control.value,
          opts.control.tokenSwatches,
        );
        mode = detectMode(resolved, opts.control.allowGradient, opts.control.allowGlass);
        activeStopIdx = 0;
        saveMode = false;
      }
      syncTrigger();
      if (open) {
        if (draggingCount === 0) readStateFromOpts();
        syncPopoverInPlace();
      }
    },
    destroy() {
      closePopover();
      unsubTrigger();
      triggerHandle.destroy();
    },
  };
}

export interface ColorPickerLeafData {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'color' }>;
}

export interface ColorPickerLeafCallbacks {
  onChange: (
    targetId: string | null,
    controlId: string,
    value: string,
    coalesceKey?: string,
  ) => void;
  onControlDragStateChange?: (controlId: string, dragging: boolean) => void;
  onSaveColorToken?: (
    req: SaveColorTokenRequest,
  ) => Promise<SaveColorTokenResult | void> | SaveColorTokenResult | void;
  colorTokenTargetLabel?: string | null;
}

/**
 * Pure Wall-25b `.pcm` extern factory for `@dotwork/ui/ColorPickerLeaf`.
 * Hosts `createColorPickerWidget` inside an `InspColorRow` slot.
 */
export function createColorPickerLeafExtern(getCallbacks: () => ColorPickerLeafCallbacks) {
  return (initialData: unknown) => {
    const host = document.createElement('div');
    host.style.display = 'contents';
    let widget: ReturnType<typeof createColorPickerWidget> | null = null;

    const apply = (raw: unknown) => {
      const data =
        raw && typeof raw === 'object' && 'control' in raw
          ? (raw as ColorPickerLeafData)
          : null;
      if (!data?.control) return;
      const cbs = getCallbacks();
      const opts: ColorPickerWidgetOptions = {
        targetId: data.targetId,
        control: data.control,
        onChange: cbs.onChange,
        onControlDragStateChange: cbs.onControlDragStateChange,
        onSaveColorToken: cbs.onSaveColorToken,
        colorTokenTargetLabel: cbs.colorTokenTargetLabel,
      };
      if (!widget) {
        widget = createColorPickerWidget(opts);
        host.appendChild(widget.root);
      } else {
        widget.update(opts);
      }
    };

    apply(initialData);
    return {
      root: host,
      update(nextData: unknown) {
        apply(nextData);
      },
      destroy() {
        widget?.destroy();
        widget = null;
        host.remove();
      },
    };
  };
}
