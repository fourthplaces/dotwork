// Pure, zero-React Wall-25b DOM Color, Gradient & Glass Picker widget.
// Features: 2D HSV canvas drag (in-place pointer-captured updates with zero DOM teardown),
// live WCAG/APCA SVG AA+ readability curve + Snap AA, custom rainbow Hue & checkerboard Alpha tracks,
// Solid / Linear-Radial-Conic Gradient (add/drag/remove stops) / Glass (`glass(blur, fallback)`) modes,
// HEX/RGB/HSL/OKLCH + Alpha % inputs, swatches & token swatches, Save-as-Token, EyeDropper SVG,
// and sidebar-clamped glass popover.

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

const SVG_NS = 'http://www.w3.org/2000/svg';
const DEFAULT_CONTRAST_BG: RgbaColor = { r: 21, g: 25, b: 32, a: 1 };
const CHECKER_BG =
  'repeating-conic-gradient(rgba(255,255,255,0.14) 0% 25%, rgba(0,0,0,0.22) 0% 50%) 50% / 8px 8px';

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

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  styles?: Partial<CSSStyleDeclaration>,
  attrs?: Record<string, string>,
): HTMLElementTagNameMap[K] {
  const n = document.createElement(tag);
  if (styles) Object.assign(n.style, styles);
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
  }
  return n;
}

function makeSvgIcon(pathD: string, size = 12): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('width', String(size));
  svg.setAttribute('height', String(size));
  svg.setAttribute('viewBox', '0 0 16 16');
  svg.setAttribute('fill', 'none');
  svg.setAttribute('stroke', 'currentColor');
  svg.setAttribute('stroke-width', '1.6');
  svg.setAttribute('stroke-linecap', 'round');
  svg.setAttribute('stroke-linejoin', 'round');
  const p = document.createElementNS(SVG_NS, 'path');
  p.setAttribute('d', pathD);
  svg.appendChild(p);
  return svg;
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
  let popoverEl: HTMLDivElement | null = null;
  let backdropEl: HTMLDivElement | null = null;
  let saveNameDraft = '';
  let saveMode = false;
  let draggingCount = 0;
  let lastStructureSig = '';

  // Mutable live refs for in-place 60fps updates (no DOM rebuild during drag!)
  let liveHsva: HsvaColor = { h: 210, s: 0.36, v: 0.82, a: 1 };
  let liveGrad: ParsedGradient | null = null;
  let liveGlass: ParsedGlass = { blur: 16, fallback: { r: 24, g: 28, b: 38, a: 0.65 } };
  let refs: {
    svBox?: HTMLDivElement;
    svThumb?: HTMLDivElement;
    aaPath?: SVGPathElement;
    hueThumb?: HTMLDivElement;
    alphaGrad?: HTMLDivElement;
    alphaThumb?: HTMLDivElement;
    textInp?: HTMLInputElement;
    alphaInp?: HTMLInputElement;
    contrastLbl?: HTMLSpanElement;
    snapBtn?: HTMLButtonElement;
    gradBar?: HTMLDivElement;
    stopHandles?: HTMLButtonElement[];
    degInp?: HTMLInputElement;
    glassBlurVal?: HTMLSpanElement;
    glassBlurRange?: HTMLInputElement;
  } = {};

  const root = el('div', {
    display: 'inline-flex',
    alignItems: 'center',
    width: opts.triggerClassName ? 'auto' : '100%',
  });

  const triggerBtn = opts.triggerClassName
    ? el(
        'button',
        {},
        {
          type: 'button',
          class: opts.triggerClassName,
          title: opts.triggerTitle ?? opts.control.label,
          'aria-label': opts.triggerTitle ?? opts.control.label,
          'aria-haspopup': 'dialog',
          'data-testid': opts.triggerTestId ?? `color-trigger-${opts.control.id}`,
        },
      )
    : el(
        'button',
        {
          display: 'inline-flex',
          alignItems: 'center',
          gap: '6px',
          width: '100%',
          height: '26px',
          padding: '0 7px',
          borderRadius: '6px',
          border: '1px solid var(--dw-border, rgba(255,255,255,0.1))',
          background: 'var(--dw-bgWell, rgba(255,255,255,0.04))',
          color: 'var(--dw-inkPrimary, var(--dw-ink))',
          fontSize: 'var(--dw-textXs, 12px)',
          cursor: 'pointer',
          textAlign: 'left',
        },
        {
          type: 'button',
          'aria-haspopup': 'dialog',
          'data-testid': opts.triggerTestId ?? `color-trigger-${opts.control.id}`,
        },
      );

  const triggerSwatchWrap = el('span', {
    position: 'relative',
    width: '15px',
    height: '15px',
    borderRadius: '4px',
    border: '1px solid rgba(255,255,255,0.22)',
    background: CHECKER_BG,
    overflow: 'hidden',
    flexShrink: '0',
  });
  const triggerSwatch = el('span', {
    position: 'absolute',
    inset: '0',
  });
  triggerSwatchWrap.appendChild(triggerSwatch);

  const triggerLabel = el('span', {
    flex: '1',
    minWidth: '0',
    overflow: 'hidden',
    textOverflow: 'ellipsis',
    whiteSpace: 'nowrap',
    fontFamily: 'var(--dw-fontMono, monospace)',
    fontSize: 'var(--dw-textMicro, 11px)',
  });
  if (!opts.triggerClassName) {
    triggerBtn.append(triggerSwatchWrap, triggerLabel);
  }
  root.appendChild(triggerBtn);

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
    triggerSwatch.style.background = css;
    triggerLabel.textContent = label;
    triggerLabel.style.color = isToken
      ? 'var(--dw-live, #34d399)'
      : 'var(--dw-inkPrimary, var(--dw-ink))';
    triggerBtn.setAttribute('data-testid', opts.triggerTestId ?? `color-trigger-${opts.control.id}`);
  };

  const syncPopoverInPlace = () => {
    const rgba = hsvaToRgba(liveHsva);
    const pureHue = `hsl(${Math.round(liveHsva.h)}, 100%, 50%)`;
    const opaqueRgb = `rgb(${Math.round(rgba.r)}, ${Math.round(rgba.g)}, ${Math.round(rgba.b)})`;
    const bgRgba = getContrastBg();

    if (refs.svBox) refs.svBox.style.background = pureHue;
    if (refs.svThumb) {
      refs.svThumb.style.left = `${liveHsva.s * 100}%`;
      refs.svThumb.style.top = `${(1 - liveHsva.v) * 100}%`;
      refs.svThumb.style.background = rgbaToCssString(rgba);
    }
    if (refs.aaPath) {
      const d = buildAaCurvePath(liveHsva.h, bgRgba, 4.5);
      refs.aaPath.setAttribute('d', d || '');
    }
    if (refs.hueThumb) {
      refs.hueThumb.style.left = `${(liveHsva.h / 360) * 100}%`;
      refs.hueThumb.style.background = pureHue;
    }
    if (refs.alphaGrad) {
      refs.alphaGrad.style.background = `linear-gradient(to right, rgba(${Math.round(rgba.r)},${Math.round(rgba.g)},${Math.round(rgba.b)},0), ${opaqueRgb})`;
    }
    if (refs.alphaThumb) {
      refs.alphaThumb.style.left = `${liveHsva.a * 100}%`;
      refs.alphaThumb.style.background = rgbaToCssString(rgba);
    }
    if (refs.textInp && document.activeElement !== refs.textInp) {
      refs.textInp.value =
        mode === 'gradient' && liveGrad
          ? serializeCssGradient(liveGrad)
          : mode === 'glass'
            ? serializeGlassValue(liveGlass)
            : formatColorForDisplay(rgba, format);
    }
    if (refs.alphaInp && document.activeElement !== refs.alphaInp) {
      refs.alphaInp.value = String(Math.round(liveHsva.a * 100));
    }
    if (refs.contrastLbl) {
      const ratio = wcagContrastRatio(rgba, bgRgba);
      const lc = Math.abs(apcaContrastLc(rgba, bgRgba));
      const grade = ratio >= 7 ? 'AAA' : ratio >= 4.5 ? 'AA' : ratio >= 3 ? 'AA+' : 'Low';
      refs.contrastLbl.textContent = `${ratio.toFixed(1)}:1 · ${grade} · Lc ${Math.round(lc)}`;
      if (refs.snapBtn) {
        refs.snapBtn.style.display = ratio < 4.5 ? 'inline-flex' : 'none';
      }
    }
    if (mode === 'gradient' && liveGrad && refs.gradBar) {
      refs.gradBar.style.background = serializeCssGradient(liveGrad);
      if (refs.stopHandles && refs.stopHandles.length === liveGrad.stops.length) {
        liveGrad.stops.forEach((st, idx) => {
          const h = refs.stopHandles![idx]!;
          h.style.left = `${Math.max(3, Math.min(97, st.position))}%`;
          h.style.background = rgbaToCssString(st.color);
          h.style.border =
            idx === activeStopIdx ? '2px solid #fff' : '1px solid rgba(0,0,0,0.65)';
          h.title = `Stop ${idx + 1} (${Math.round(st.position)}%) · Drag to move`;
        });
      }
    }
    if (mode === 'glass' && refs.glassBlurVal && refs.glassBlurRange) {
      refs.glassBlurVal.textContent = `${Math.round(liveGlass.blur)}px`;
      if (document.activeElement !== refs.glassBlurRange) {
        refs.glassBlurRange.value = String(Math.round(liveGlass.blur));
      }
    }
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

  const closePopover = () => {
    open = false;
    saveMode = false;
    draggingCount = 0;
    lastStructureSig = '';
    refs = {};
    window.removeEventListener('keydown', onEscape);
    if (popoverEl) {
      popoverEl.remove();
      popoverEl = null;
    }
    if (backdropEl) {
      backdropEl.remove();
      backdropEl = null;
    }
  };

  const onEscape = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.stopPropagation();
      closePopover();
    }
  };

  const computeStructureSig = (): string => {
    const stopsLen = mode === 'gradient' ? (liveGrad?.stops.length ?? 2) : 0;
    const gradKind = mode === 'gradient' ? (liveGrad?.kind ?? 'linear') : '';
    const tokCount = opts.control.tokenSwatches?.length ?? 0;
    const swCount = opts.control.swatches?.length ?? 0;
    return [
      opts.targetId ?? '',
      opts.control.id,
      mode,
      format,
      saveMode ? '1' : '0',
      activeStopIdx,
      stopsLen,
      gradKind,
      tokCount,
      swCount,
    ].join('|');
  };

  const renderPopoverContent = (forceRebuild = false) => {
    if (!popoverEl) return;
    if (draggingCount === 0) readStateFromOpts();

    const sig = computeStructureSig();
    if (!forceRebuild && sig === lastStructureSig) {
      syncPopoverInPlace();
      return;
    }
    lastStructureSig = sig;
    refs = {};
    popoverEl.replaceChildren();

    const rgba = hsvaToRgba(liveHsva);
    const bgRgba = getContrastBg();

    // Header
    const head = el('div', {
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'space-between',
      gap: '6px',
    });
    const title = el('span', {
      fontSize: 'var(--dw-textXs, 12px)',
      fontWeight: '600',
      overflow: 'hidden',
      textOverflow: 'ellipsis',
      whiteSpace: 'nowrap',
    });
    title.textContent = opts.control.label;
    head.appendChild(title);

    const headTools = el('div', { display: 'inline-flex', alignItems: 'center', gap: '3px', flexShrink: '0' });

    if (opts.control.allowGradient || opts.control.allowGlass) {
      const modePill = (m: PickerMode, lbl: string) => {
        const active = mode === m;
        const b = el(
          'button',
          {
            height: '20px',
            padding: '0 6px',
            borderRadius: '999px',
            border: 'none',
            background: active ? 'var(--dw-accentSoft)' : 'transparent',
            color: active ? 'var(--dw-accent)' : 'var(--dw-inkMuted)',
            fontSize: '10px',
            fontWeight: active ? '600' : '500',
            cursor: 'pointer',
          },
          { type: 'button' },
        );
        b.textContent = lbl;
        b.addEventListener('click', () => {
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
          renderPopoverContent(true);
        });
        return b;
      };
      headTools.appendChild(modePill('solid', 'Solid'));
      if (opts.control.allowGradient) headTools.appendChild(modePill('gradient', 'Grad'));
      if (opts.control.allowGlass) headTools.appendChild(modePill('glass', 'Glass'));
    }

    const EyeDropperApi = (window as unknown as { EyeDropper?: EyeDropperCtor }).EyeDropper;
    if (EyeDropperApi) {
      const eyeBtn = el(
        'button',
        {
          display: 'inline-flex',
          alignItems: 'center',
          justifyContent: 'center',
          width: '22px',
          height: '22px',
          borderRadius: '6px',
          border: 'none',
          background: 'transparent',
          color: 'var(--dw-inkMuted)',
          cursor: 'pointer',
          padding: '0',
        },
        { type: 'button', title: 'Eyedropper', 'aria-label': 'Eyedropper' },
      );
      eyeBtn.appendChild(
        makeSvgIcon('M11.6 2.4a1.8 1.8 0 0 1 2.5 2.5l-1.9 1.9.8.8-1 1-.8-.8-5.1 5.1-2.5.7.7-2.5 5.1-5.1-.8-.8 1-1 .8.8 1.4-2.6Z'),
      );
      eyeBtn.addEventListener('click', () => {
        void new EyeDropperApi()
          .open()
          .then((res) => {
            const parsed = parseCssColor(res.sRGBHex);
            if (parsed) commitHsva(rgbaToHsva(parsed));
          })
          .catch(() => {});
      });
      headTools.appendChild(eyeBtn);
    }

    const closeBtn = el(
      'button',
      {
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
        width: '22px',
        height: '22px',
        borderRadius: '6px',
        border: 'none',
        background: 'transparent',
        color: 'var(--dw-inkMuted)',
        cursor: 'pointer',
        padding: '0',
      },
      { type: 'button', 'aria-label': 'Close color picker', title: 'Close (Esc)' },
    );
    closeBtn.appendChild(makeSvgIcon('M4 4l8 8M12 4l-8 8'));
    closeBtn.addEventListener('click', closePopover);
    headTools.appendChild(closeBtn);
    head.appendChild(headTools);
    popoverEl.appendChild(head);

    // Glass blur controls
    if (mode === 'glass' && opts.control.allowGlass) {
      const gRow = el('div', { display: 'flex', flexDirection: 'column', gap: '4px' });
      const gHead = el('div', {
        display: 'flex',
        justifyContent: 'space-between',
        fontSize: '11px',
        color: 'var(--dw-inkMuted)',
      });
      const gLbl = el('span');
      gLbl.textContent = 'Backdrop Blur';
      const gVal = el('span', {
        fontFamily: 'var(--dw-fontMono, monospace)',
        color: 'var(--dw-inkPrimary)',
      });
      gVal.textContent = `${Math.round(liveGlass.blur)}px`;
      refs.glassBlurVal = gVal;
      gHead.append(gLbl, gVal);

      const blurInp = el(
        'input',
        { width: '100%', accentColor: 'var(--dw-accent)', cursor: 'pointer', margin: '0' },
        { type: 'range', min: '0', max: '48', step: '1', 'aria-label': 'Glass blur' },
      );
      blurInp.value = String(Math.round(liveGlass.blur));
      refs.glassBlurRange = blurInp;
      blurInp.addEventListener('pointerdown', () => {
        draggingCount += 1;
        opts.onControlDragStateChange?.(opts.control.id, true);
      });
      const endBlur = () => {
        if (draggingCount > 0) draggingCount -= 1;
        opts.onControlDragStateChange?.(opts.control.id, false);
      };
      blurInp.addEventListener('pointerup', endBlur);
      blurInp.addEventListener('pointercancel', endBlur);
      blurInp.addEventListener('input', () => {
        liveGlass = { ...liveGlass, blur: Number(blurInp.value) || 0 };
        syncPopoverInPlace();
        emitGlass(liveGlass, `${opts.control.id}:glass-blur`);
      });
      gRow.append(gHead, blurInp);
      popoverEl.appendChild(gRow);
    }

    // Interactive Gradient Stops Editor (linear / radial / conic + add / drag / remove)
    if (mode === 'gradient' && opts.control.allowGradient && liveGrad) {
      const gRow = el('div', { display: 'flex', alignItems: 'center', gap: '4px' });
      const kindSelect = el('select', {
        height: '22px',
        padding: '0 4px',
        borderRadius: '5px',
        border: '1px solid var(--dw-border)',
        background: 'var(--dw-bgWell)',
        color: 'var(--dw-inkPrimary)',
        fontSize: '11px',
      });
      for (const k of ['linear', 'radial', 'conic'] as GradientKind[]) {
        const o = document.createElement('option');
        o.value = k;
        o.textContent = k.charAt(0).toUpperCase() + k.slice(1);
        if (liveGrad.kind === k) o.selected = true;
        kindSelect.appendChild(o);
      }
      kindSelect.addEventListener('change', () => {
        if (!liveGrad) return;
        emitGradient({ ...liveGrad, kind: kindSelect.value as GradientKind });
        renderPopoverContent(true);
      });
      gRow.appendChild(kindSelect);

      if (liveGrad.kind === 'linear' || liveGrad.kind === 'conic') {
        const degInp = el(
          'input',
          {
            width: '54px',
            height: '22px',
            padding: '0 5px',
            borderRadius: '5px',
            border: '1px solid var(--dw-border)',
            background: 'var(--dw-bgWell)',
            color: 'var(--dw-inkPrimary)',
            fontFamily: 'var(--dw-fontMono, monospace)',
            fontSize: '11px',
          },
          { type: 'number', value: String(Math.round(liveGrad.angle)), title: 'Angle (deg)' },
        );
        refs.degInp = degInp;
        degInp.addEventListener('input', () => {
          const deg = Number(degInp.value);
          if (liveGrad && Number.isFinite(deg)) {
            emitGradient({ ...liveGrad, angle: deg }, `${opts.control.id}:angle`);
          }
        });
        gRow.appendChild(degInp);
      }

      if (liveGrad.stops.length > 2) {
        const remStopBtn = el(
          'button',
          {
            marginLeft: 'auto',
            height: '22px',
            padding: '0 6px',
            borderRadius: '5px',
            border: '1px solid var(--dw-border)',
            background: 'transparent',
            color: 'var(--dw-danger, #f87171)',
            fontSize: '10px',
            cursor: 'pointer',
          },
          { type: 'button', title: 'Remove active stop' },
        );
        remStopBtn.textContent = 'Remove stop';
        remStopBtn.addEventListener('click', () => {
          if (!liveGrad || liveGrad.stops.length <= 2) return;
          const nextStops = liveGrad.stops.filter((_, i) => i !== activeStopIdx);
          activeStopIdx = Math.max(0, Math.min(activeStopIdx, nextStops.length - 1));
          emitGradient({ ...liveGrad, stops: nextStops });
          renderPopoverContent(true);
        });
        gRow.appendChild(remStopBtn);
      }
      popoverEl.appendChild(gRow);

      const bar = el(
        'div',
        {
          position: 'relative',
          height: '20px',
          borderRadius: '6px',
          background: serializeCssGradient(liveGrad),
          border: '1px solid var(--dw-border)',
          cursor: 'copy',
          touchAction: 'none',
        },
        { title: 'Click bar to add stop; drag handles to reposition' },
      );
      refs.gradBar = bar;
      refs.stopHandles = [];

      bar.addEventListener('click', (e) => {
        if (e.target !== bar || !liveGrad) return;
        const rect = bar.getBoundingClientRect();
        const pos = Math.round(Math.max(0, Math.min(100, ((e.clientX - rect.left) / Math.max(1, rect.width)) * 100)));
        const sampled = sampleGradientColor(liveGrad.stops, pos);
        const newStop = {
          id: `stop-${++stopIdSeq}-${pos}`,
          color: sampled,
          position: pos,
        };
        const nextStops = [...liveGrad.stops, newStop].sort(
          (a, b) => a.position - b.position,
        );
        activeStopIdx = nextStops.findIndex((s) => s.id === newStop.id);
        if (activeStopIdx < 0) activeStopIdx = 0;
        emitGradient({ ...liveGrad, stops: nextStops });
        renderPopoverContent(true);
      });

      liveGrad.stops.forEach((st, idx) => {
        const handle = el(
          'button',
          {
            position: 'absolute',
            top: '50%',
            left: `${Math.max(3, Math.min(97, st.position))}%`,
            transform: 'translate(-50%, -50%)',
            width: '14px',
            height: '14px',
            borderRadius: '999px',
            border: idx === activeStopIdx ? '2px solid #fff' : '1px solid rgba(0,0,0,0.65)',
            boxShadow: '0 1px 4px rgba(0,0,0,0.55)',
            background: rgbaToCssString(st.color),
            cursor: 'ew-resize',
            padding: '0',
            touchAction: 'none',
          },
          { type: 'button', title: `Stop ${idx + 1} (${Math.round(st.position)}%) · Drag to move` },
        );
        let draggingStop = false;
        handle.addEventListener('pointerdown', (e) => {
          e.preventDefault();
          e.stopPropagation();
          handle.setPointerCapture(e.pointerId);
          draggingStop = true;
          draggingCount += 1;
          activeStopIdx = idx;
          if (liveGrad?.stops[idx]) {
            liveHsva = rgbaToHsva(liveGrad.stops[idx]!.color);
          }
          syncPopoverInPlace();
          opts.onControlDragStateChange?.(opts.control.id, true);
        });
        handle.addEventListener('pointermove', (e) => {
          if (!draggingStop || !liveGrad) return;
          const rect = bar.getBoundingClientRect();
          const pos = Math.round(
            Math.max(0, Math.min(100, ((e.clientX - rect.left) / Math.max(1, rect.width)) * 100)),
          );
          const nextStops = liveGrad.stops.map((s, i) => (i === idx ? { ...s, position: pos } : s));
          liveGrad = { ...liveGrad, stops: nextStops };
          syncPopoverInPlace();
          emitGradient(liveGrad, `${opts.control.id}:stop-${idx}`);
        });
        const endStop = (e: PointerEvent) => {
          if (!draggingStop) return;
          draggingStop = false;
          if (draggingCount > 0) draggingCount -= 1;
          if (handle.hasPointerCapture(e.pointerId)) handle.releasePointerCapture(e.pointerId);
          opts.onControlDragStateChange?.(opts.control.id, false);
        };
        handle.addEventListener('pointerup', endStop);
        handle.addEventListener('pointercancel', endStop);
        refs.stopHandles!.push(handle);
        bar.appendChild(handle);
      });
      popoverEl.appendChild(bar);
    }

    // 2D SV Canvas + live AA+ Contrast Curve SVG
    const svBox = el('div', {
      position: 'relative',
      width: '100%',
      height: '132px',
      borderRadius: '8px',
      overflow: 'hidden',
      cursor: 'crosshair',
      background: `hsl(${Math.round(liveHsva.h)}, 100%, 50%)`,
      border: '1px solid var(--dw-border)',
      touchAction: 'none',
    });
    refs.svBox = svBox;
    const whiteGrad = el('div', {
      position: 'absolute',
      inset: '0',
      background: 'linear-gradient(to right, #fff, rgba(255,255,255,0))',
      pointerEvents: 'none',
    });
    const blackGrad = el('div', {
      position: 'absolute',
      inset: '0',
      background: 'linear-gradient(to top, #000, rgba(0,0,0,0))',
      pointerEvents: 'none',
    });
    svBox.append(whiteGrad, blackGrad);

    const aaSvg = document.createElementNS(SVG_NS, 'svg');
    aaSvg.setAttribute('viewBox', '0 0 100 100');
    aaSvg.setAttribute('preserveAspectRatio', 'none');
    Object.assign(aaSvg.style, {
      position: 'absolute',
      inset: '0',
      width: '100%',
      height: '100%',
      pointerEvents: 'none',
    });
    const aaPath = document.createElementNS(SVG_NS, 'path');
    aaPath.setAttribute('d', buildAaCurvePath(liveHsva.h, bgRgba, 4.5) || '');
    aaPath.setAttribute('fill', 'none');
    aaPath.setAttribute('stroke', 'rgba(255,255,255,0.78)');
    aaPath.setAttribute('stroke-width', '1.4');
    aaPath.setAttribute('stroke-dasharray', '3 2');
    aaSvg.appendChild(aaPath);
    refs.aaPath = aaPath;
    svBox.appendChild(aaSvg);

    const thumb = el('div', {
      position: 'absolute',
      left: `${liveHsva.s * 100}%`,
      top: `${(1 - liveHsva.v) * 100}%`,
      transform: 'translate(-50%, -50%)',
      width: '13px',
      height: '13px',
      borderRadius: '999px',
      border: '2px solid #fff',
      boxShadow: '0 1px 4px rgba(0,0,0,0.55)',
      background: rgbaToCssString(rgba),
      pointerEvents: 'none',
    });
    refs.svThumb = thumb;
    svBox.appendChild(thumb);

    let draggingSv = false;
    const updateSvFromPointer = (e: PointerEvent) => {
      const rect = svBox.getBoundingClientRect();
      const s = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
      const v = Math.max(0, Math.min(1, 1 - (e.clientY - rect.top) / Math.max(1, rect.height)));
      commitHsva({ ...liveHsva, s, v }, `${opts.control.id}:sv`);
    };
    svBox.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      svBox.setPointerCapture(e.pointerId);
      draggingSv = true;
      draggingCount += 1;
      opts.onControlDragStateChange?.(opts.control.id, true);
      updateSvFromPointer(e);
    });
    svBox.addEventListener('pointermove', (e) => {
      if (draggingSv) updateSvFromPointer(e);
    });
    const endSv = (e: PointerEvent) => {
      if (!draggingSv) return;
      draggingSv = false;
      if (draggingCount > 0) draggingCount -= 1;
      if (svBox.hasPointerCapture(e.pointerId)) svBox.releasePointerCapture(e.pointerId);
      opts.onControlDragStateChange?.(opts.control.id, false);
    };
    svBox.addEventListener('pointerup', endSv);
    svBox.addEventListener('pointercancel', endSv);
    popoverEl.appendChild(svBox);

    // Custom Rainbow Hue Track
    const hueTrack = el(
      'div',
      {
        position: 'relative',
        width: '100%',
        height: '12px',
        borderRadius: '999px',
        background:
          'linear-gradient(to right, #ff0000 0%, #ffff00 17%, #00ff00 33%, #00ffff 50%, #0000ff 67%, #ff00ff 83%, #ff0000 100%)',
        border: '1px solid rgba(255,255,255,0.14)',
        cursor: 'ew-resize',
        touchAction: 'none',
      },
      { role: 'slider', 'aria-label': 'Hue', 'aria-valuemin': '0', 'aria-valuemax': '360' },
    );
    const hueThumb = el('div', {
      position: 'absolute',
      top: '50%',
      left: `${(liveHsva.h / 360) * 100}%`,
      transform: 'translate(-50%, -50%)',
      width: '14px',
      height: '14px',
      borderRadius: '999px',
      border: '2px solid #fff',
      boxShadow: '0 1px 4px rgba(0,0,0,0.55)',
      background: `hsl(${Math.round(liveHsva.h)}, 100%, 50%)`,
      pointerEvents: 'none',
    });
    refs.hueThumb = hueThumb;
    hueTrack.appendChild(hueThumb);
    let draggingHue = false;
    const updateHueFromPointer = (e: PointerEvent) => {
      const rect = hueTrack.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
      commitHsva({ ...liveHsva, h: Math.round(ratio * 360) }, `${opts.control.id}:hue`);
    };
    hueTrack.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      hueTrack.setPointerCapture(e.pointerId);
      draggingHue = true;
      draggingCount += 1;
      opts.onControlDragStateChange?.(opts.control.id, true);
      updateHueFromPointer(e);
    });
    hueTrack.addEventListener('pointermove', (e) => {
      if (draggingHue) updateHueFromPointer(e);
    });
    const endHue = (e: PointerEvent) => {
      if (!draggingHue) return;
      draggingHue = false;
      if (draggingCount > 0) draggingCount -= 1;
      if (hueTrack.hasPointerCapture(e.pointerId)) hueTrack.releasePointerCapture(e.pointerId);
      opts.onControlDragStateChange?.(opts.control.id, false);
    };
    hueTrack.addEventListener('pointerup', endHue);
    hueTrack.addEventListener('pointercancel', endHue);
    popoverEl.appendChild(hueTrack);

    // Custom Checkerboard Alpha Track
    const alphaTrack = el(
      'div',
      {
        position: 'relative',
        width: '100%',
        height: '12px',
        borderRadius: '999px',
        background: CHECKER_BG,
        border: '1px solid rgba(255,255,255,0.14)',
        cursor: 'ew-resize',
        touchAction: 'none',
      },
      { role: 'slider', 'aria-label': 'Opacity', 'aria-valuemin': '0', 'aria-valuemax': '100' },
    );
    const alphaGrad = el('div', {
      position: 'absolute',
      inset: '0',
      borderRadius: '999px',
      pointerEvents: 'none',
    });
    refs.alphaGrad = alphaGrad;
    const alphaThumb = el('div', {
      position: 'absolute',
      top: '50%',
      left: `${liveHsva.a * 100}%`,
      transform: 'translate(-50%, -50%)',
      width: '14px',
      height: '14px',
      borderRadius: '999px',
      border: '2px solid #fff',
      boxShadow: '0 1px 4px rgba(0,0,0,0.55)',
      background: rgbaToCssString(rgba),
      pointerEvents: 'none',
    });
    refs.alphaThumb = alphaThumb;
    alphaTrack.append(alphaGrad, alphaThumb);
    let draggingAlpha = false;
    const updateAlphaFromPointer = (e: PointerEvent) => {
      const rect = alphaTrack.getBoundingClientRect();
      const a = Math.round(Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width))) * 100) / 100;
      commitHsva({ ...liveHsva, a }, `${opts.control.id}:alpha`);
    };
    alphaTrack.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      alphaTrack.setPointerCapture(e.pointerId);
      draggingAlpha = true;
      draggingCount += 1;
      opts.onControlDragStateChange?.(opts.control.id, true);
      updateAlphaFromPointer(e);
    });
    alphaTrack.addEventListener('pointermove', (e) => {
      if (draggingAlpha) updateAlphaFromPointer(e);
    });
    const endAlpha = (e: PointerEvent) => {
      if (!draggingAlpha) return;
      draggingAlpha = false;
      if (draggingCount > 0) draggingCount -= 1;
      if (alphaTrack.hasPointerCapture(e.pointerId)) alphaTrack.releasePointerCapture(e.pointerId);
      opts.onControlDragStateChange?.(opts.control.id, false);
    };
    alphaTrack.addEventListener('pointerup', endAlpha);
    alphaTrack.addEventListener('pointercancel', endAlpha);
    popoverEl.appendChild(alphaTrack);

    // Value input + Alpha % input + Format toggle (HEX/RGB/HSL/OKLCH)
    const valRow = el('div', { display: 'flex', alignItems: 'center', gap: '4px' });
    const textInp = el(
      'input',
      {
        flex: '1',
        minWidth: '0',
        height: '26px',
        padding: '0 6px',
        borderRadius: '6px',
        border: '1px solid var(--dw-border)',
        background: 'var(--dw-bgWell)',
        color: 'var(--dw-inkPrimary)',
        fontFamily: 'var(--dw-fontMono, monospace)',
        fontSize: '11px',
        outline: 'none',
      },
      { type: 'text', 'data-testid': `color-text-input-${opts.control.id}` },
    );
    refs.textInp = textInp;
    const commitTextInput = () => {
      const raw = textInp.value.trim();
      if (!raw) return;
      opts.onChange(opts.targetId, opts.control.id, raw);
    };
    textInp.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Enter') commitTextInput();
    });
    textInp.addEventListener('change', commitTextInput);

    const alphaBox = el('label', {
      display: 'inline-flex',
      alignItems: 'center',
      gap: '1px',
      height: '26px',
      padding: '0 4px',
      borderRadius: '6px',
      border: '1px solid var(--dw-border)',
      background: 'var(--dw-bgWell)',
      color: 'var(--dw-inkMuted)',
      fontSize: '10px',
      flexShrink: '0',
    });
    const alphaInp = el(
      'input',
      {
        width: '28px',
        border: 'none',
        background: 'transparent',
        color: 'var(--dw-inkPrimary)',
        fontFamily: 'var(--dw-fontMono, monospace)',
        fontSize: '11px',
        textAlign: 'right',
        outline: 'none',
      },
      { type: 'number', min: '0', max: '100', 'aria-label': 'Alpha percent' },
    );
    refs.alphaInp = alphaInp;
    alphaInp.addEventListener('change', () => {
      const pct = Math.max(0, Math.min(100, Number(alphaInp.value) || 0));
      commitHsva({ ...liveHsva, a: Math.round(pct) / 100 });
    });
    const pctSign = el('span');
    pctSign.textContent = '%';
    alphaBox.append(alphaInp, pctSign);

    const fmtBtn = el(
      'button',
      {
        height: '26px',
        padding: '0 5px',
        borderRadius: '6px',
        border: '1px solid var(--dw-border)',
        background: 'transparent',
        color: 'var(--dw-inkMuted)',
        fontSize: '10px',
        fontWeight: '600',
        cursor: 'pointer',
        flexShrink: '0',
      },
      { type: 'button', title: 'Cycle color format (HEX / RGB / HSL / OKLCH)' },
    );
    fmtBtn.textContent = format.toUpperCase();
    fmtBtn.addEventListener('click', () => {
      const order: ColorFormat[] = ['hex', 'rgb', 'hsl', 'oklch'];
      format = order[(order.indexOf(format) + 1) % order.length] ?? 'hex';
      renderPopoverContent(true);
    });
    valRow.append(textInp, alphaBox, fmtBtn);
    popoverEl.appendChild(valRow);

    // Always-on WCAG/APCA Contrast Badge + Snap AA
    const cRow = el('div', {
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'space-between',
      fontSize: '11px',
      color: 'var(--dw-inkMuted)',
      minHeight: '20px',
    });
    const cLbl = el('span', { fontFamily: 'var(--dw-fontMono, monospace)', fontSize: '10px' });
    refs.contrastLbl = cLbl;
    const snapBtn = el(
      'button',
      {
        display: 'none',
        alignItems: 'center',
        height: '20px',
        padding: '0 7px',
        borderRadius: '999px',
        border: '1px solid var(--dw-accentBorder)',
        background: 'var(--dw-accentSoft)',
        color: 'var(--dw-accent)',
        fontSize: '10px',
        fontWeight: '600',
        cursor: 'pointer',
      },
      { type: 'button', title: 'Snap lightness to meet WCAG AA (4.5:1)' },
    );
    snapBtn.textContent = 'Snap AA';
    snapBtn.addEventListener('click', () => {
      const snappedV = snapHsvaValueToContrast(liveHsva, bgRgba, 4.5);
      commitHsva({ ...liveHsva, v: snappedV });
    });
    refs.snapBtn = snapBtn;
    cRow.append(cLbl, snapBtn);
    popoverEl.appendChild(cRow);

    // Preset hex swatches (`control.swatches`)
    if (opts.control.swatches && opts.control.swatches.length > 0) {
      const swWrap = el('div', {
        display: 'flex',
        flexWrap: 'wrap',
        gap: '4px',
        paddingTop: '4px',
        borderTop: '1px solid var(--dw-borderHairline)',
      });
      for (const hex of opts.control.swatches.slice(0, 18)) {
        const btn = el(
          'button',
          {
            width: '18px',
            height: '18px',
            borderRadius: '4px',
            border:
              opts.control.value.toLowerCase() === hex.toLowerCase()
                ? '2px solid var(--dw-accent)'
                : '1px solid rgba(255,255,255,0.2)',
            background: hex,
            cursor: 'pointer',
            padding: '0',
          },
          { type: 'button', title: hex },
        );
        btn.addEventListener('click', () => {
          mode = detectMode(hex, opts.control.allowGradient, opts.control.allowGlass);
          opts.onChange(opts.targetId, opts.control.id, hex);
        });
        swWrap.appendChild(btn);
      }
      popoverEl.appendChild(swWrap);
    }

    // Design Token Swatches (respects `supportsTokenRef` & gradient tokens)
    if (opts.control.tokenSwatches && opts.control.tokenSwatches.length > 0) {
      const tokWrap = el('div', {
        display: 'flex',
        flexWrap: 'wrap',
        gap: '4px',
        paddingTop: '4px',
        borderTop: '1px solid var(--dw-borderHairline)',
      });
      for (const sw of opts.control.tokenSwatches.slice(0, 24)) {
        const isSelected = opts.control.value === sw.ref || opts.control.value === sw.value;
        const btn = el(
          'button',
          {
            width: '18px',
            height: '18px',
            borderRadius: '4px',
            border: isSelected
              ? '2px solid var(--dw-accent)'
              : '1px solid rgba(255,255,255,0.22)',
            background: sw.value,
            cursor: 'pointer',
            padding: '0',
          },
          { type: 'button', title: `${sw.name} (${sw.value})` },
        );
        btn.addEventListener('click', () => {
          const emitVal = opts.control.supportsTokenRef !== false ? sw.ref : sw.value;
          if (opts.control.allowGradient && isCssGradient(sw.value)) {
            mode = 'gradient';
          } else if (opts.control.allowGlass && isGlassValue(sw.value)) {
            mode = 'glass';
          } else {
            mode = 'solid';
          }
          opts.onChange(opts.targetId, opts.control.id, emitVal);
        });
        tokWrap.appendChild(btn);
      }
      popoverEl.appendChild(tokWrap);
    }

    // Save as token
    if (opts.onSaveColorToken) {
      if (!saveMode) {
        const saveBtn = el(
          'button',
          {
            height: '24px',
            borderRadius: '6px',
            border: '1px dashed var(--dw-border)',
            background: 'transparent',
            color: 'var(--dw-inkMuted)',
            fontSize: '11px',
            cursor: 'pointer',
          },
          { type: 'button' },
        );
        saveBtn.textContent = opts.colorTokenTargetLabel
          ? `+ Save token to ${opts.colorTokenTargetLabel}`
          : '+ Save as token';
        saveBtn.addEventListener('click', () => {
          saveMode = true;
          saveNameDraft = '';
          renderPopoverContent(true);
        });
        popoverEl.appendChild(saveBtn);
      } else {
        const sRow = el('div', { display: 'flex', gap: '4px' });
        const sInp = el(
          'input',
          {
            flex: '1',
            height: '24px',
            padding: '0 6px',
            borderRadius: '5px',
            border: '1px solid var(--dw-accentBorder)',
            background: 'var(--dw-bgWell)',
            color: 'var(--dw-inkPrimary)',
            fontSize: '11px',
            outline: 'none',
          },
          { type: 'text', placeholder: 'tokenName' },
        );
        sInp.value = saveNameDraft;
        const doSave = () => {
          const clean = sInp.value.trim();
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
          renderPopoverContent(true);
        };
        sInp.addEventListener('input', () => {
          saveNameDraft = sInp.value;
        });
        sInp.addEventListener('keydown', (e) => {
          e.stopPropagation();
          if (e.key === 'Enter') doSave();
          else if (e.key === 'Escape') {
            saveMode = false;
            renderPopoverContent(true);
          }
        });
        const okBtn = el(
          'button',
          {
            height: '24px',
            padding: '0 8px',
            borderRadius: '5px',
            border: 'none',
            background: 'var(--dw-accent)',
            color: 'var(--dw-ivoryInk)',
            fontSize: '11px',
            fontWeight: '600',
            cursor: 'pointer',
          },
          { type: 'button' },
        );
        okBtn.textContent = 'Save';
        okBtn.addEventListener('click', doSave);
        sRow.append(sInp, okBtn);
        popoverEl.appendChild(sRow);
        queueMicrotask(() => sInp.focus());
      }
    }

    syncPopoverInPlace();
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
    const left =
      opts.placement === 'above' || opts.placement === 'below'
        ? Math.max(10, Math.min(rect.left, window.innerWidth - popW - 10))
        : Math.max(10, Math.min(sidebarLeft - popW - 10, window.innerWidth - popW - 10));
    const top =
      opts.placement === 'above'
        ? Math.max(10, rect.top - popH - 8)
        : Math.max(10, Math.min(rect.top, window.innerHeight - popH - 10));

    backdropEl = el('div', { position: 'fixed', inset: '0', zIndex: '139' });
    backdropEl.addEventListener('mousedown', closePopover);
    popoverEl = el(
      'div',
      {
        position: 'fixed',
        left: `${left}px`,
        top: `${top}px`,
        width: `${popW}px`,
        zIndex: '140',
        padding: '10px',
        borderRadius: '10px',
        background: 'var(--dw-bgPanel, rgba(24,26,32,0.94))',
        backdropFilter: 'blur(18px)',
        border: '1px solid var(--dw-border, rgba(255,255,255,0.12))',
        boxShadow: '0 14px 40px var(--dw-shadowPanel, rgba(0,0,0,0.45))',
        display: 'flex',
        flexDirection: 'column',
        gap: '8px',
        color: 'var(--dw-inkPrimary, #f4f4f6)',
      },
      {
        role: 'dialog',
        'aria-label': `${opts.control.label} color picker`,
        'data-testid': 'color-picker-popover',
      },
    );
    renderPopoverContent(true);
    document.body.append(backdropEl, popoverEl);
    window.addEventListener('keydown', onEscape);
  };

  triggerBtn.addEventListener('click', () => {
    if (open) closePopover();
    else openPopover();
  });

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
        if (draggingCount > 0) {
          syncPopoverInPlace();
        } else {
          renderPopoverContent(false);
        }
      }
    },
    destroy() {
      closePopover();
      root.remove();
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
