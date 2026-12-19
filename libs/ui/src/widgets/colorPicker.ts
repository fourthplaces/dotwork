// Pure, zero-React Wall-25b DOM Color & Gradient Picker widget.
// Features: 2D HSV canvas drag, live WCAG/APCA SVG contrast curve + AA snap, Hue & Alpha sliders,
// Solid/Linear/Radial gradient stop editor, token swatches, Save-as-Token, EyeDropper, and
// sidebar-clamped floating popover. Zero React, zero `.machine` imports, zero Studio state sidecars.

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
type EyeDropperCtor = new () => { open: () => Promise<{ sRGBHex: string }> };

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

function resolveTokenDisplayValue(
  raw: string,
  tokenSwatches?: InspectorTokenSwatch[],
): string {
  const s = raw.trim();
  const varMatch = /^var\(\s*([a-zA-Z0-9_.-]+)\s*\)$/.exec(s);
  if (varMatch && tokenSwatches) {
    const key = varMatch[1]!;
    const hit = tokenSwatches.find(
      (t) => t.ref === s || t.name === key || t.ref === `var(${key})`,
    );
    if (hit) return hit.value;
  }
  return s;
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

export function createColorPickerWidget(initialOpts: ColorPickerWidgetOptions) {
  let opts = initialOpts;
  let open = false;
  let format: ColorFormat = 'hex';
  let mode: 'solid' | 'gradient' = isCssGradient(opts.control.value) ? 'gradient' : 'solid';
  let activeStopIdx = 0;
  let popoverEl: HTMLDivElement | null = null;
  let backdropEl: HTMLDivElement | null = null;
  let saveNameDraft = '';
  let saveMode = false;

  const root = el('div', { display: 'inline-flex', alignItems: 'center', width: opts.triggerClassName ? 'auto' : '100%' });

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
        { type: 'button', 'data-testid': opts.triggerTestId ?? `color-trigger-${opts.control.id}` },
      );

  const triggerSwatch = el('span', {
    width: '15px',
    height: '15px',
    borderRadius: '4px',
    border: '1px solid rgba(255,255,255,0.22)',
    flexShrink: '0',
  });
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
    triggerBtn.append(triggerSwatch, triggerLabel);
  }
  root.appendChild(triggerBtn);

  const getCurrentPreviewCss = (): string => {
    const resolved = resolveTokenDisplayValue(opts.control.value, opts.control.tokenSwatches);
    return resolved || '#85aed1';
  };

  const getActiveRgba = (): RgbaColor => {
    const resolved = getCurrentPreviewCss();
    if (isCssGradient(resolved)) {
      const g = parseCssGradient(resolved);
      const stop = g?.stops[Math.min(activeStopIdx, Math.max(0, (g?.stops.length ?? 1) - 1))];
      return stop?.color ?? { r: 133, g: 174, b: 209, a: 1 };
    }
    return parseCssColor(resolved) ?? { r: 133, g: 174, b: 209, a: 1 };
  };

  const emitSolid = (rgba: RgbaColor, coalesce?: string) => {
    const nextStr = rgba.a < 0.999 ? rgbaToCssString(rgba) : rgbaToHex(rgba);
    opts.onChange(opts.targetId, opts.control.id, nextStr, coalesce);
  };

  const emitGradient = (grad: ParsedGradient, coalesce?: string) => {
    opts.onChange(opts.targetId, opts.control.id, serializeCssGradient(grad), coalesce);
  };

  const syncTrigger = () => {
    const css = getCurrentPreviewCss();
    triggerSwatch.style.background = css;
    triggerLabel.textContent = opts.customTriggerLabel ?? opts.control.value;
    triggerBtn.setAttribute('data-testid', `color-trigger-${opts.control.id}`);
  };

  const closePopover = () => {
    open = false;
    saveMode = false;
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

  const renderPopoverContent = () => {
    if (!popoverEl) return;
    popoverEl.replaceChildren();

    const resolved = getCurrentPreviewCss();
    const parsedGrad = isCssGradient(resolved) ? parseCssGradient(resolved) : null;
    const isGrad = mode === 'gradient' && Boolean(opts.control.allowGradient);
    const activeGrad: ParsedGradient =
      parsedGrad ?? createDefaultGradientFromColor(getActiveRgba());
    if (activeStopIdx >= activeGrad.stops.length) activeStopIdx = 0;

    const rgba = isGrad
      ? (activeGrad.stops[activeStopIdx]?.color ?? { r: 133, g: 174, b: 209, a: 1 })
      : getActiveRgba();
    const hsva: HsvaColor = rgbaToHsva(rgba);
    const bgRgba = opts.contrastBackground ? parseCssColor(opts.contrastBackground) : null;

    const commitColor = (nextHsva: HsvaColor, coalesce?: string) => {
      const nextRgba = hsvaToRgba(nextHsva);
      if (isGrad) {
        const nextStops = activeGrad.stops.map((st, idx) =>
          idx === activeStopIdx ? { ...st, color: nextRgba } : st,
        );
        emitGradient({ ...activeGrad, stops: nextStops }, coalesce);
      } else {
        emitSolid(nextRgba, coalesce);
      }
    };

    // Header
    const head = el('div', {
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'space-between',
      gap: '6px',
    });
    const title = el('span', { fontSize: 'var(--dw-textXs, 12px)', fontWeight: '600' });
    title.textContent = opts.control.label;
    head.appendChild(title);

    const headTools = el('div', { display: 'inline-flex', alignItems: 'center', gap: '4px' });
    if (opts.control.allowGradient) {
      const solidBtn = el(
        'button',
        {
          height: '20px',
          padding: '0 6px',
          borderRadius: '999px',
          border: 'none',
          background: !isGrad ? 'var(--dw-accentSoft)' : 'transparent',
          color: !isGrad ? 'var(--dw-accent)' : 'var(--dw-inkMuted)',
          fontSize: '10px',
          cursor: 'pointer',
        },
        { type: 'button' },
      );
      solidBtn.textContent = 'Solid';
      solidBtn.addEventListener('click', () => {
        mode = 'solid';
        emitSolid(rgba);
        renderPopoverContent();
      });
      const gradBtn = el(
        'button',
        {
          height: '20px',
          padding: '0 6px',
          borderRadius: '999px',
          border: 'none',
          background: isGrad ? 'var(--dw-accentSoft)' : 'transparent',
          color: isGrad ? 'var(--dw-accent)' : 'var(--dw-inkMuted)',
          fontSize: '10px',
          cursor: 'pointer',
        },
        { type: 'button' },
      );
      gradBtn.textContent = 'Gradient';
      gradBtn.addEventListener('click', () => {
        mode = 'gradient';
        emitGradient(activeGrad);
        renderPopoverContent();
      });
      headTools.append(solidBtn, gradBtn);
    }

    const EyeDropperApi = (window as unknown as { EyeDropper?: EyeDropperCtor }).EyeDropper;
    if (EyeDropperApi) {
      const eyeBtn = el(
        'button',
        {
          width: '22px',
          height: '22px',
          borderRadius: '6px',
          border: 'none',
          background: 'transparent',
          color: 'var(--dw-inkMuted)',
          cursor: 'pointer',
        },
        { type: 'button', title: 'Eyedropper' },
      );
      eyeBtn.textContent = '💧';
      eyeBtn.addEventListener('click', () => {
        void new EyeDropperApi().open().then((res) => {
          const parsed = parseCssColor(res.sRGBHex);
          if (parsed) commitColor(rgbaToHsva(parsed));
        }).catch(() => {});
      });
      headTools.appendChild(eyeBtn);
    }

    const closeBtn = el(
      'button',
      {
        width: '22px',
        height: '22px',
        borderRadius: '6px',
        border: 'none',
        background: 'transparent',
        color: 'var(--dw-inkMuted)',
        cursor: 'pointer',
      },
      { type: 'button', 'aria-label': 'Close color picker' },
    );
    closeBtn.textContent = '×';
    closeBtn.addEventListener('click', closePopover);
    headTools.appendChild(closeBtn);
    head.appendChild(headTools);
    popoverEl.appendChild(head);

    // Gradient stops bar when in gradient mode
    if (isGrad) {
      const gRow = el('div', { display: 'flex', alignItems: 'center', gap: '4px' });
      const kindSelect = el(
        'select',
        {
          height: '22px',
          borderRadius: '5px',
          border: '1px solid var(--dw-border)',
          background: 'var(--dw-bgWell)',
          color: 'var(--dw-inkPrimary)',
          fontSize: '11px',
        },
      );
      for (const k of ['linear', 'radial'] as GradientKind[]) {
        const o = document.createElement('option');
        o.value = k;
        o.textContent = k;
        if (activeGrad.kind === k) o.selected = true;
        kindSelect.appendChild(o);
      }
      kindSelect.addEventListener('change', () => {
        emitGradient({ ...activeGrad, kind: kindSelect.value as GradientKind });
      });
      gRow.appendChild(kindSelect);
      if (activeGrad.kind === 'linear') {
        const degInp = el(
          'input',
          {
            width: '54px',
            height: '22px',
            padding: '0 4px',
            borderRadius: '5px',
            border: '1px solid var(--dw-border)',
            background: 'var(--dw-bgWell)',
            color: 'var(--dw-inkPrimary)',
            fontSize: '11px',
          },
          { type: 'number', value: String(Math.round(activeGrad.angle)) },
        );
        degInp.addEventListener('input', () => {
          const deg = Number(degInp.value);
          if (Number.isFinite(deg)) emitGradient({ ...activeGrad, angle: deg }, `${opts.control.id}:angle`);
        });
        gRow.appendChild(degInp);
      }
      popoverEl.appendChild(gRow);

      const bar = el('div', {
        position: 'relative',
        height: '18px',
        borderRadius: '6px',
        background: serializeCssGradient(activeGrad),
        border: '1px solid var(--dw-border)',
      });
      activeGrad.stops.forEach((st, idx) => {
        const handle = el(
          'button',
          {
            position: 'absolute',
            top: '50%',
            left: `${Math.max(4, Math.min(96, st.position))}%`,
            transform: 'translate(-50%, -50%)',
            width: '12px',
            height: '12px',
            borderRadius: '999px',
            border: idx === activeStopIdx ? '2px solid #fff' : '1px solid rgba(0,0,0,0.6)',
            background: rgbaToCssString(st.color),
            cursor: 'pointer',
            padding: '0',
          },
          { type: 'button', title: `Stop ${idx + 1} (${Math.round(st.position)}%)` },
        );
        handle.addEventListener('click', () => {
          activeStopIdx = idx;
          renderPopoverContent();
        });
        bar.appendChild(handle);
      });
      popoverEl.appendChild(bar);
    }

    // 2D SV Canvas + live AA Contrast Curve SVG
    const svBox = el('div', {
      position: 'relative',
      width: '100%',
      height: '132px',
      borderRadius: '8px',
      overflow: 'hidden',
      cursor: 'crosshair',
      background: `hsl(${hsva.h}, 100%, 50%)`,
      border: '1px solid var(--dw-border)',
      touchAction: 'none',
    });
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

    if (bgRgba) {
      const curvePath = buildAaCurvePath(hsva.h, bgRgba, 4.5);
      if (curvePath) {
        const svg = document.createElementNS(SVG_NS, 'svg');
        svg.setAttribute('viewBox', '0 0 100 100');
        svg.setAttribute('preserveAspectRatio', 'none');
        Object.assign(svg.style, {
          position: 'absolute',
          inset: '0',
          width: '100%',
          height: '100%',
          pointerEvents: 'none',
        });
        const path = document.createElementNS(SVG_NS, 'path');
        path.setAttribute('d', curvePath);
        path.setAttribute('fill', 'none');
        path.setAttribute('stroke', 'rgba(255,255,255,0.72)');
        path.setAttribute('stroke-width', '1.4');
        path.setAttribute('stroke-dasharray', '3 2');
        svg.appendChild(path);
        svBox.appendChild(svg);
      }
    }

    const thumb = el('div', {
      position: 'absolute',
      left: `${hsva.s * 100}%`,
      top: `${(1 - hsva.v) * 100}%`,
      transform: 'translate(-50%, -50%)',
      width: '12px',
      height: '12px',
      borderRadius: '999px',
      border: '2px solid #fff',
      boxShadow: '0 0 0 1px rgba(0,0,0,0.45)',
      background: rgbaToCssString(rgba),
      pointerEvents: 'none',
    });
    svBox.appendChild(thumb);

    let draggingSv = false;
    const updateSvFromPointer = (e: PointerEvent) => {
      const rect = svBox.getBoundingClientRect();
      const s = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
      const v = Math.max(0, Math.min(1, 1 - (e.clientY - rect.top) / Math.max(1, rect.height)));
      thumb.style.left = `${s * 100}%`;
      thumb.style.top = `${(1 - v) * 100}%`;
      commitColor({ ...hsva, s, v }, `${opts.control.id}:sv`);
    };
    svBox.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      svBox.setPointerCapture(e.pointerId);
      draggingSv = true;
      opts.onControlDragStateChange?.(opts.control.id, true);
      updateSvFromPointer(e);
    });
    svBox.addEventListener('pointermove', (e) => {
      if (draggingSv) updateSvFromPointer(e);
    });
    const endSv = (e: PointerEvent) => {
      if (!draggingSv) return;
      draggingSv = false;
      if (svBox.hasPointerCapture(e.pointerId)) svBox.releasePointerCapture(e.pointerId);
      opts.onControlDragStateChange?.(opts.control.id, false);
    };
    svBox.addEventListener('pointerup', endSv);
    svBox.addEventListener('pointercancel', endSv);
    popoverEl.appendChild(svBox);

    // Hue slider
    const hueSlider = el(
      'input',
      {
        width: '100%',
        height: '10px',
        margin: '2px 0',
        accentColor: `hsl(${hsva.h}, 100%, 50%)`,
      },
      { type: 'range', min: '0', max: '360', step: '1', 'aria-label': 'Hue' },
    );
    hueSlider.value = String(Math.round(hsva.h));
    hueSlider.addEventListener('input', () => {
      commitColor({ ...hsva, h: Number(hueSlider.value) }, `${opts.control.id}:hue`);
    });
    popoverEl.appendChild(hueSlider);

    // Alpha slider
    const alphaSlider = el(
      'input',
      { width: '100%', height: '10px', margin: '0' },
      { type: 'range', min: '0', max: '1', step: '0.01', 'aria-label': 'Opacity' },
    );
    alphaSlider.value = String(rgba.a);
    alphaSlider.addEventListener('input', () => {
      commitColor({ ...hsva, a: Number(alphaSlider.value) }, `${opts.control.id}:alpha`);
    });
    popoverEl.appendChild(alphaSlider);

    // Text input + format toggle
    const valRow = el('div', { display: 'flex', alignItems: 'center', gap: '4px' });
    const textInp = el(
      'input',
      {
        flex: '1',
        minWidth: '0',
        height: '26px',
        padding: '0 7px',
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
    textInp.value = isGrad ? opts.control.value : formatColorForDisplay(rgba, format);
    textInp.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Enter') {
        const raw = textInp.value.trim();
        if (raw) opts.onChange(opts.targetId, opts.control.id, raw);
      }
    });
    textInp.addEventListener('change', () => {
      const raw = textInp.value.trim();
      if (raw) opts.onChange(opts.targetId, opts.control.id, raw);
    });
    const fmtBtn = el(
      'button',
      {
        height: '26px',
        padding: '0 6px',
        borderRadius: '6px',
        border: '1px solid var(--dw-border)',
        background: 'transparent',
        color: 'var(--dw-inkMuted)',
        fontSize: '10px',
        cursor: 'pointer',
      },
      { type: 'button' },
    );
    fmtBtn.textContent = format.toUpperCase();
    fmtBtn.addEventListener('click', () => {
      const order: ColorFormat[] = ['hex', 'rgb', 'hsl'];
      format = order[(order.indexOf(format) + 1) % order.length] ?? 'hex';
      renderPopoverContent();
    });
    valRow.append(textInp, fmtBtn);
    popoverEl.appendChild(valRow);

    // Contrast badge + AA Snap button
    if (bgRgba) {
      const ratio = wcagContrastRatio(rgba, bgRgba);
      const lc = Math.abs(apcaContrastLc(rgba, bgRgba));
      const cRow = el('div', {
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        fontSize: '11px',
        color: 'var(--dw-inkMuted)',
      });
      const cLbl = el('span');
      cLbl.textContent = `${ratio.toFixed(1)}:1 · Lc ${Math.round(lc)}`;
      cRow.appendChild(cLbl);
      if (ratio < 4.5) {
        const snapBtn = el(
          'button',
          {
            height: '20px',
            padding: '0 6px',
            borderRadius: '999px',
            border: '1px solid var(--dw-accentBorder)',
            background: 'var(--dw-accentSoft)',
            color: 'var(--dw-accent)',
            fontSize: '10px',
            cursor: 'pointer',
          },
          { type: 'button' },
        );
        snapBtn.textContent = 'Snap AA';
        snapBtn.addEventListener('click', () => {
          const snappedV = snapHsvaValueToContrast(hsva, bgRgba, 4.5);
          commitColor({ ...hsva, v: snappedV });
        });
        cRow.appendChild(snapBtn);
      }
      popoverEl.appendChild(cRow);
    }

    // Token swatches
    if (opts.control.tokenSwatches && opts.control.tokenSwatches.length > 0) {
      const tokWrap = el('div', { display: 'flex', flexWrap: 'wrap', gap: '4px', paddingTop: '4px', borderTop: '1px solid var(--dw-border)' });
      for (const sw of opts.control.tokenSwatches.slice(0, 24)) {
        const btn = el(
          'button',
          {
            width: '18px',
            height: '18px',
            borderRadius: '4px',
            border: opts.control.value === sw.ref ? '2px solid var(--dw-accent)' : '1px solid rgba(255,255,255,0.2)',
            background: sw.value,
            cursor: 'pointer',
            padding: '0',
          },
          { type: 'button', title: `${sw.name} (${sw.value})` },
        );
        btn.addEventListener('click', () => {
          opts.onChange(opts.targetId, opts.control.id, sw.ref);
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
          renderPopoverContent();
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
          renderPopoverContent();
        };
        sInp.addEventListener('input', () => { saveNameDraft = sInp.value; });
        sInp.addEventListener('keydown', (e) => {
          e.stopPropagation();
          if (e.key === 'Enter') doSave();
          else if (e.key === 'Escape') {
            saveMode = false;
            renderPopoverContent();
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
  };

  const openPopover = () => {
    closePopover();
    open = true;
    const rect = triggerBtn.getBoundingClientRect();
    const sidebar = triggerBtn.closest('[data-floating-panel="right"]');
    const sidebarLeft = sidebar ? sidebar.getBoundingClientRect().left : rect.left;
    const popW = 248;
    const popH = 340;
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
        background: 'var(--dw-bgPanel, #181a20)',
        border: '1px solid var(--dw-border, rgba(255,255,255,0.12))',
        boxShadow: '0 14px 40px var(--dw-shadowPanel, rgba(0,0,0,0.45))',
        display: 'flex',
        flexDirection: 'column',
        gap: '8px',
        color: 'var(--dw-inkPrimary, #f4f4f6)',
      },
      { role: 'dialog', 'aria-label': `${opts.control.label} color picker`, 'data-testid': 'color-picker-popover' },
    );
    renderPopoverContent();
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
      syncTrigger();
      if (open) renderPopoverContent();
    },
    destroy() {
      closePopover();
      root.remove();
    },
  };
}

export interface ColorPickerStandaloneCtx {
  getOptions(): ColorPickerWidgetOptions;
  subscribe(fn: () => void): () => void;
}

export function mountColorPickerStandalone(
  rootEl: Element,
  ctx: ColorPickerStandaloneCtx,
): { destroy(): void } {
  const widget = createColorPickerWidget(ctx.getOptions());
  rootEl.appendChild(widget.root);
  const unsub = ctx.subscribe(() => widget.update(ctx.getOptions()));
  return {
    destroy() {
      unsub();
      widget.destroy();
    },
  };
}
