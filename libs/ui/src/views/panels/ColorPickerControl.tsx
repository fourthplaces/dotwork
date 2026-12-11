import { useCallback, useMemo, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import type { InspectorControlSpec, InspectorTokenSwatch } from '@dotwork/stage-protocol';
import { AnchoredPopover, type AnchoredPopoverPlacement } from '../../primitives/AnchoredPopover.tsx';
import { StudioSlider } from '../../primitives/StudioSlider.tsx';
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
} from '../../primitives/ColorMath.ts';
import {
  ColorFieldTrigger,
  ColorGradientBar,
  ColorGradientStopHandle,
  ColorPopoverCard,
  ColorPopoverHead,
  ColorSaveTokenBtn,
  ColorSliderTrack,
  ColorSvCanvas,
  ColorTokensSection,
  ColorTokenSwatch,
  ColorToolBtn,
  InspectorMicroBtn,
  InspectorSegmented,
  InspectorSegmentedOption,
  InspectorTextInput,
} from '../../studio-ui.dotproj/pc/inspector-controls.pc.tsx';

export type SaveColorTokenRequest = {
  name: string;
  value: string;
  targetId: string | null;
  controlId: string;
};

export type SaveColorTokenResult = {
  name: string;
  ref: string;
  file?: string;
};

export type ColorPickerControlProps = {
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
  /** Short display name of the project's canonical token file (e.g. `tokens.pc`, `groove-theme.pc`). */
  colorTokenTargetLabel?: string | null;
  /** Optional background color behind the selected element for the quiet AA+ safe-contrast curve. */
  contrastBackground?: string | null;
  /** Optional popover placement override (defaults to `'left-of-sidebar'`). */
  placement?: AnchoredPopoverPlacement;
  /** Optional custom trigger renderer (e.g. radial toolbar color wheel) reusing the full Studio popover. */
  renderTrigger?: (args: {
    open: boolean;
    toggle: (el: HTMLElement) => void;
    previewCss: string;
  }) => ReactNode;
};

type EyeDropperCtor = new () => { open: () => Promise<{ sRGBHex: string }> };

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

type ParsedGlass = {
  blur: number;
  fallback: string;
};

function isGlassValue(raw: string): boolean {
  return /^glass\s*\(/i.test(raw.trim());
}

function parseGlassValue(raw: string): ParsedGlass | null {
  const s = raw.trim();
  if (!isGlassValue(s)) return null;
  const blurMatch = /blur\s*:\s*([0-9.]+)\s*(?:px)?/i.exec(s);
  const fallbackMatch = /fallback\s*:\s*([^,)]+)/i.exec(s);
  const blur = blurMatch ? Math.max(0, Math.min(80, Math.round(Number(blurMatch[1])))) : 20;
  const fallback = fallbackMatch ? fallbackMatch[1]!.trim() : '#ffffff';
  return { blur: Number.isFinite(blur) ? blur : 20, fallback };
}

function formatGlassValue(glass: ParsedGlass): string {
  const fb = glass.fallback.trim() || '#ffffff';
  const cleanFb = /^var\(\s*([a-zA-Z0-9_.-]+)\s*\)$/.exec(fb)?.[1] ?? fb;
  return `glass(blur: ${Math.max(0, Math.round(glass.blur))}px, fallback: ${cleanFb})`;
}

function summarizeTriggerValue(args: {
  provenanceLabel?: string;
  isTokenized: boolean;
  glass: ParsedGlass | null;
  gradient: ParsedGradient | null;
  rgba: RgbaColor;
}): { primary: string; alpha: string } {
  const { provenanceLabel, isTokenized, glass, gradient, rgba } = args;
  if (glass) {
    return {
      primary: `Glass · ${glass.blur}px`,
      alpha: glass.fallback,
    };
  }
  if (isTokenized && provenanceLabel) {
    return {
      primary: provenanceLabel,
      alpha: gradient ? '' : `${Math.round(rgba.a * 100)}%`,
    };
  }
  if (gradient) {
    const kindLabel =
      gradient.kind === 'linear'
        ? `Linear · ${Math.round(gradient.angle)}°`
        : gradient.kind === 'radial'
          ? 'Radial'
          : `Conic · ${Math.round(gradient.angle)}°`;
    return { primary: kindLabel, alpha: `${gradient.stops.length} stops` };
  }
  return {
    primary: rgbaToHex({ ...rgba, a: 1 }, true),
    alpha: `${Math.round(rgba.a * 100)}%`,
  };
}

const COMPACT_SELECT_STYLE: React.CSSProperties = {
  height: 24,
  padding: '0 4px',
  borderRadius: 5,
  border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
  background: 'var(--dw-bgWell, rgba(255,255,255,0.045))',
  color: 'var(--dw-inkPrimary, var(--dw-ink))',
  fontSize: 'var(--dw-textMicro, 11px)',
  fontWeight: 600,
  fontFamily: 'var(--dw-fontMono, ui-monospace, SFMono-Regular, monospace)',
  outline: 'none',
  cursor: 'pointer',
  flexShrink: 0,
};

const COMPACT_ALPHA_STYLE: React.CSSProperties = {
  width: 44,
  height: 24,
  padding: '0 5px',
  borderRadius: 5,
  border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
  background: 'var(--dw-bgWell, rgba(255,255,255,0.045))',
  color: 'var(--dw-inkPrimary, var(--dw-ink))',
  fontSize: 'var(--dw-textMicro, 11px)',
  fontFamily: 'var(--dw-fontMono, ui-monospace, SFMono-Regular, monospace)',
  fontVariantNumeric: 'tabular-nums',
  textAlign: 'right',
  outline: 'none',
  flexShrink: 0,
};

type LocalColorState = {
  syncedExternal: string;
  mode: 'solid' | 'gradient' | 'glass';
  hsva: HsvaColor;
  gradient: ParsedGradient;
  glass: ParsedGlass;
  selectedStopId: string;
};

function deriveInitialLocalState(
  resolvedCss: string,
  allowGradient: boolean,
  allowGlass: boolean,
  tokenSwatches?: InspectorTokenSwatch[],
  prevHue?: number,
  prevSelectedStopId?: string,
): LocalColorState {
  const defaultFallback =
    tokenSwatches?.find((t) => /overlay|surface|ground|block/i.test(t.name))?.ref.replace(/^var\((.*)\)$/, '$1') ??
    '#ffffff';
  const parsedGlass = allowGlass ? parseGlassValue(resolvedCss) : null;
  if (parsedGlass) {
    const resolvedFb = resolveTokenDisplayValue(
      parsedGlass.fallback.includes('.') && !parsedGlass.fallback.startsWith('var(')
        ? `var(${parsedGlass.fallback})`
        : parsedGlass.fallback,
      tokenSwatches,
    );
    const solid = parseCssColor(resolvedFb) ?? { r: 245, g: 245, b: 245, a: 0.85 };
    return {
      syncedExternal: resolvedCss,
      mode: 'glass',
      hsva: rgbaToHsva(solid),
      gradient: createDefaultGradientFromColor(solid),
      glass: parsedGlass,
      selectedStopId: 'stop-0',
    };
  }
  const parsedGrad = allowGradient && isCssGradient(resolvedCss) ? parseCssGradient(resolvedCss) : null;
  if (parsedGrad) {
    const activeStop =
      (prevSelectedStopId ? parsedGrad.stops.find((s) => s.id === prevSelectedStopId) : undefined) ??
      parsedGrad.stops[0]!;
    const rawHsva = rgbaToHsva(activeStop.color);
    const hsva =
      prevHue !== undefined && (rawHsva.s < 0.001 || rawHsva.v < 0.001)
        ? { ...rawHsva, h: prevHue }
        : rawHsva;
    return {
      syncedExternal: resolvedCss,
      mode: 'gradient',
      hsva,
      gradient: parsedGrad,
      glass: { blur: 20, fallback: defaultFallback },
      selectedStopId: activeStop.id,
    };
  }
  const solid = parseCssColor(resolvedCss) ?? { r: 96, g: 149, b: 255, a: 1 };
  const rawHsva = rgbaToHsva(solid);
  const hsva =
    prevHue !== undefined && (rawHsva.s < 0.001 || rawHsva.v < 0.001)
      ? { ...rawHsva, h: prevHue }
      : rawHsva;
  return {
    syncedExternal: resolvedCss,
    mode: 'solid',
    hsva,
    gradient: createDefaultGradientFromColor(solid),
    glass: { blur: 20, fallback: defaultFallback },
    selectedStopId: 'stop-0',
  };
}

export function ColorPickerControl(props: ColorPickerControlProps) {
  const {
    targetId,
    control,
    onChange,
    onControlDragStateChange,
    onSaveColorToken,
    colorTokenTargetLabel,
  } = props;

  const allowGradient = Boolean(control.allowGradient);
  const allowGlass = Boolean(control.allowGlass);
  const resolvedCss = useMemo(
    () => resolveTokenDisplayValue(control.value, control.tokenSwatches),
    [control.value, control.tokenSwatches],
  );

  const [open, setOpen] = useState(false);
  const [anchorEl, setAnchorEl] = useState<HTMLElement | null>(null);
  const [format, setFormat] = useState<ColorFormat>('hex');
  const [savingOpen, setSavingOpen] = useState(false);
  const [tokenNameDraft, setTokenNameDraft] = useState('');
  const [savingBusy, setSavingBusy] = useState(false);
  const [saveNotice, setSaveNotice] = useState<string | null>(null);
  const [textDraft, setTextDraft] = useState<string | null>(null);
  const [alphaDraft, setAlphaDraft] = useState<string | null>(null);

  const [local, setLocal] = useState<LocalColorState>(() =>
    deriveInitialLocalState(resolvedCss, allowGradient, allowGlass, control.tokenSwatches),
  );

  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const svCanvasRef = useRef<HTMLElement | null>(null);
  const hueTrackRef = useRef<HTMLElement | null>(null);
  const alphaTrackRef = useRef<HTMLElement | null>(null);
  const gradBarRef = useRef<HTMLElement | null>(null);
  const dragSeqRef = useRef(0);
  const stopSeqRef = useRef(10);
  const activeKeyRef = useRef<string | undefined>(undefined);
  const draggingRef = useRef(false);

  // Pure render-time derivation when external value changes while idle (zero useEffect!)
  const activeState: LocalColorState =
    !draggingRef.current && local.syncedExternal !== resolvedCss
      ? deriveInitialLocalState(
          resolvedCss,
          allowGradient,
          allowGlass,
          control.tokenSwatches,
          local.hsva.h,
          local.selectedStopId,
        )
      : local;

  const { mode, hsva, gradient, glass, selectedStopId } = activeState;
  const activeRgba = useMemo(() => hsvaToRgba(hsva), [hsva]);

  const emitColorValue = useCallback(
    (nextCssValue: string, coalesceKey?: string) => {
      onChange(targetId, control.id, nextCssValue, coalesceKey);
    },
    [onChange, targetId, control.id],
  );

  const commitHsva = useCallback(
    (nextHsva: HsvaColor, coalesceKey?: string) => {
      setTextDraft(null);
      setAlphaDraft(null);
      const nextRgba = hsvaToRgba(nextHsva);
      if (mode === 'glass' && allowGlass) {
        const fbHex = nextRgba.a < 0.996 ? rgbaToCssString(nextRgba) : rgbaToHex(nextRgba);
        const nextGlass: ParsedGlass = { ...glass, fallback: fbHex };
        const expr = formatGlassValue(nextGlass);
        setLocal({
          syncedExternal: expr,
          mode: 'glass',
          hsva: nextHsva,
          gradient,
          glass: nextGlass,
          selectedStopId,
        });
        emitColorValue(expr, coalesceKey);
      } else if (mode === 'gradient' && allowGradient) {
        const nextStops = gradient.stops.map((s) =>
          s.id === selectedStopId ? { ...s, color: nextRgba } : s,
        );
        const nextGrad: ParsedGradient = { ...gradient, stops: nextStops };
        const css = serializeCssGradient(nextGrad);
        setLocal({
          syncedExternal: css,
          mode: 'gradient',
          hsva: nextHsva,
          gradient: nextGrad,
          glass,
          selectedStopId,
        });
        emitColorValue(css, coalesceKey);
      } else {
        const out = nextRgba.a < 0.996 ? rgbaToCssString(nextRgba) : rgbaToHex(nextRgba);
        setLocal({
          syncedExternal: out,
          mode: 'solid',
          hsva: nextHsva,
          gradient,
          glass,
          selectedStopId,
        });
        emitColorValue(out, coalesceKey);
      }
    },
    [mode, allowGradient, allowGlass, gradient, glass, selectedStopId, emitColorValue],
  );

  const beginDrag = useCallback(() => {
    draggingRef.current = true;
    dragSeqRef.current += 1;
    activeKeyRef.current = `${targetId ?? 'scene'}:${control.id}:${dragSeqRef.current}`;
    onControlDragStateChange?.(control.id, true);
    return activeKeyRef.current;
  }, [targetId, control.id, onControlDragStateChange]);

  const endDrag = useCallback(() => {
    if (!draggingRef.current) return;
    draggingRef.current = false;
    activeKeyRef.current = undefined;
    onControlDragStateChange?.(control.id, false);
  }, [control.id, onControlDragStateChange]);

  // ── 2D S/V Canvas Pointer Handlers ──
  const updateSvFromPointer = useCallback(
    (clientX: number, clientY: number, key?: string) => {
      const el = svCanvasRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return;
      const s = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
      const v = Math.max(0, Math.min(1, 1 - (clientY - rect.top) / rect.height));
      commitHsva({ ...hsva, s, v }, key);
    },
    [hsva, commitHsva],
  );

  // ── Hue Slider Pointer Handlers ──
  const updateHueFromPointer = useCallback(
    (clientX: number, key?: string) => {
      const el = hueTrackRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      if (rect.width <= 0) return;
      const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
      commitHsva({ ...hsva, h: ratio * 360 }, key);
    },
    [hsva, commitHsva],
  );

  // ── Alpha Slider Pointer Handlers ──
  const updateAlphaFromPointer = useCallback(
    (clientX: number, key?: string) => {
      const el = alphaTrackRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      if (rect.width <= 0) return;
      const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
      commitHsva({ ...hsva, a: Math.round(ratio * 100) / 100 }, key);
    },
    [hsva, commitHsva],
  );

  // ── Gradient & Glass Controls ──
  const updateGlass = (patch: Partial<ParsedGlass>, coalesceKey?: string) => {
    const nextGlass: ParsedGlass = { ...glass, ...patch };
    const expr = formatGlassValue(nextGlass);
    setLocal({ ...activeState, syncedExternal: expr, mode: 'glass', glass: nextGlass });
    emitColorValue(expr, coalesceKey);
  };

  const switchMode = (nextMode: 'solid' | 'gradient' | 'glass') => {
    if (nextMode === mode) return;
    setTextDraft(null);
    setAlphaDraft(null);
    if (nextMode === 'glass' && allowGlass) {
      const expr = formatGlassValue(glass);
      setLocal({
        syncedExternal: expr,
        mode: 'glass',
        hsva,
        gradient,
        glass,
        selectedStopId,
      });
      emitColorValue(expr);
    } else if (nextMode === 'gradient') {
      const baseGrad = isCssGradient(resolvedCss)
        ? (parseCssGradient(resolvedCss) ?? createDefaultGradientFromColor(activeRgba))
        : createDefaultGradientFromColor(activeRgba);
      const firstStop = baseGrad.stops[0]!;
      const css = serializeCssGradient(baseGrad);
      setLocal({
        syncedExternal: css,
        mode: 'gradient',
        hsva: rgbaToHsva(firstStop.color),
        gradient: baseGrad,
        glass,
        selectedStopId: firstStop.id,
      });
      emitColorValue(css);
    } else {
      const solidVal = activeRgba.a < 0.996 ? rgbaToCssString(activeRgba) : rgbaToHex(activeRgba);
      setLocal({
        syncedExternal: solidVal,
        mode: 'solid',
        hsva,
        gradient,
        glass,
        selectedStopId,
      });
      emitColorValue(solidVal);
    }
  };

  const updateGradientKind = (kind: GradientKind) => {
    const next: ParsedGradient = { ...gradient, kind };
    const css = serializeCssGradient(next);
    setLocal({ ...activeState, syncedExternal: css, gradient: next });
    emitColorValue(css);
  };

  const updateGradientAngle = (angle: number) => {
    const clean = ((Math.round(angle) % 360) + 360) % 360;
    const next: ParsedGradient = { ...gradient, angle: clean };
    const css = serializeCssGradient(next);
    setLocal({ ...activeState, syncedExternal: css, gradient: next });
    emitColorValue(css);
  };

  const selectGradientStop = (stopId: string) => {
    const st = gradient.stops.find((s) => s.id === stopId);
    if (!st) return;
    setTextDraft(null);
    setAlphaDraft(null);
    setLocal({
      ...activeState,
      selectedStopId: stopId,
      hsva: rgbaToHsva(st.color),
    });
  };

  const addGradientStopAtClientX = (clientX: number) => {
    const el = gradBarRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) return;
    const pos = Math.round(Math.max(0, Math.min(100, ((clientX - rect.left) / rect.width) * 100)));
    const sampled = sampleGradientColor(gradient.stops, pos);
    stopSeqRef.current += 1;
    const newId = `stop-${stopSeqRef.current}`;
    const nextStops = [...gradient.stops, { id: newId, position: pos, color: sampled }].sort(
      (a, b) => a.position - b.position,
    );
    const nextGrad: ParsedGradient = { ...gradient, stops: nextStops };
    const css = serializeCssGradient(nextGrad);
    setLocal({
      syncedExternal: css,
      mode: 'gradient',
      hsva: rgbaToHsva(sampled),
      gradient: nextGrad,
      glass,
      selectedStopId: newId,
    });
    emitColorValue(css);
  };

  const moveGradientStop = (stopId: string, clientX: number, key?: string) => {
    const el = gradBarRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) return;
    const pos = Math.round(Math.max(0, Math.min(100, ((clientX - rect.left) / rect.width) * 100)));
    const nextStops = gradient.stops.map((s) => (s.id === stopId ? { ...s, position: pos } : s));
    const nextGrad: ParsedGradient = { ...gradient, stops: nextStops };
    const css = serializeCssGradient(nextGrad);
    setLocal({ ...activeState, syncedExternal: css, gradient: nextGrad });
    emitColorValue(css, key);
  };

  const removeSelectedStop = () => {
    if (gradient.stops.length <= 2) return;
    const remaining = gradient.stops.filter((s) => s.id !== selectedStopId);
    const nextGrad: ParsedGradient = { ...gradient, stops: remaining };
    const fallback = remaining[0]!;
    const css = serializeCssGradient(nextGrad);
    setLocal({
      syncedExternal: css,
      mode: 'gradient',
      hsva: rgbaToHsva(fallback.color),
      gradient: nextGrad,
      glass,
      selectedStopId: fallback.id,
    });
    emitColorValue(css);
  };

  // ── Eyedropper ──
  const supportsEyeDropper =
    typeof window !== 'undefined' &&
    typeof (window as unknown as { EyeDropper?: EyeDropperCtor }).EyeDropper === 'function';

  const handleEyeDropper = async () => {
    const Ctor = (window as unknown as { EyeDropper?: EyeDropperCtor }).EyeDropper;
    if (!Ctor) return;
    try {
      const res = await new Ctor().open();
      const parsed = parseCssColor(res.sRGBHex);
      if (parsed) {
        commitHsva(rgbaToHsva({ ...parsed, a: hsva.a }));
      }
    } catch {
      // User cancelled eyedropper
    }
  };

  // ── Format text & alpha commit ──
  const formattedDisplay = formatColorForDisplay(activeRgba, format);
  const alphaPctDisplay = `${Math.round(hsva.a * 100)}`;

  const commitTextDraft = (raw: string) => {
    setTextDraft(null);
    const trimmed = raw.trim();
    if (!trimmed) return;
    if (allowGlass && isGlassValue(trimmed)) {
      const pg = parseGlassValue(trimmed);
      if (pg) {
        updateGlass(pg);
        return;
      }
    }
    if (allowGradient && isCssGradient(trimmed)) {
      const pg = parseCssGradient(trimmed);
      if (pg) {
        const css = serializeCssGradient(pg);
        setLocal({
          syncedExternal: css,
          mode: 'gradient',
          hsva: rgbaToHsva(pg.stops[0]!.color),
          gradient: pg,
          glass,
          selectedStopId: pg.stops[0]!.id,
        });
        emitColorValue(css);
        return;
      }
    }
    const parsed = parseCssColor(trimmed);
    if (parsed) {
      commitHsva(rgbaToHsva(parsed));
    }
  };

  const commitAlphaDraft = (raw: string) => {
    setAlphaDraft(null);
    const num = parseFloat(raw.replace(/%$/, '').trim());
    if (!Number.isFinite(num)) return;
    const clamped = Math.max(0, Math.min(100, num));
    commitHsva({ ...hsva, a: Math.round(clamped) / 100 });
  };

  // ── Project Color Swatch Click ──
  const handleSelectTokenSwatch = (tok: InspectorTokenSwatch) => {
    setSaveNotice(null);
    if (mode === 'glass' && allowGlass) {
      const cleanRef = /^var\(\s*([a-zA-Z0-9_.-]+)\s*\)$/.exec(tok.ref)?.[1] ?? tok.ref;
      const parsed = parseCssColor(tok.value);
      const nextGlass: ParsedGlass = { ...glass, fallback: cleanRef };
      const expr = formatGlassValue(nextGlass);
      setLocal({
        ...activeState,
        syncedExternal: expr,
        mode: 'glass',
        glass: nextGlass,
        hsva: parsed ? rgbaToHsva(parsed) : hsva,
      });
      emitColorValue(expr);
      return;
    }
    if (mode === 'gradient' && allowGradient) {
      if (isCssGradient(tok.value)) {
        const pg = parseCssGradient(tok.value);
        if (pg) {
          setLocal({
            syncedExternal: tok.value,
            mode: 'gradient',
            hsva: rgbaToHsva(pg.stops[0]!.color),
            gradient: pg,
            glass,
            selectedStopId: pg.stops[0]!.id,
          });
        }
        const useTokenRef = control.supportsTokenRef ?? control.id.startsWith('pc.');
        emitColorValue(useTokenRef ? tok.ref : tok.value);
        return;
      }
      const parsed = parseCssColor(tok.value);
      if (parsed) {
        commitHsva(rgbaToHsva(parsed));
      }
      return;
    }

    if (allowGradient && isCssGradient(tok.value)) {
      const pg = parseCssGradient(tok.value);
      if (pg) {
        setLocal({
          syncedExternal: tok.value,
          mode: 'gradient',
          hsva: rgbaToHsva(pg.stops[0]!.color),
          gradient: pg,
          glass,
          selectedStopId: pg.stops[0]!.id,
        });
      }
    } else {
      const parsed = parseCssColor(tok.value);
      if (parsed) {
        setLocal({
          ...activeState,
          syncedExternal: tok.value,
          mode: 'solid',
          hsva: rgbaToHsva(parsed),
        });
      }
    }
    const useTokenRef = control.supportsTokenRef ?? control.id.startsWith('pc.');
    emitColorValue(useTokenRef ? tok.ref : tok.value);
  };

  // ── Save New Project Color Token ──
  const handleSaveTokenSubmit = async () => {
    if (!onSaveColorToken || savingBusy) return;
    const cleanName = tokenNameDraft.trim();
    if (!cleanName) return;
    const currentValue =
      mode === 'gradient' && allowGradient
        ? serializeCssGradient(gradient)
        : activeRgba.a < 0.996
          ? rgbaToCssString(activeRgba)
          : rgbaToHex(activeRgba);

    setSavingBusy(true);
    setSaveNotice(null);
    try {
      const res = await onSaveColorToken({
        name: cleanName,
        value: currentValue,
        targetId,
        controlId: control.id,
      });
      setTokenNameDraft('');
      setSavingOpen(false);
      if (res?.name) {
        setSaveNotice(`Saved ${res.name}${res.file ? ` → ${res.file}` : ''}`);
      }
    } finally {
      setSavingBusy(false);
    }
  };

  const isTokenized = control.provenance?.kind === 'token';
  const triggerPreviewCss =
    mode === 'glass' && allowGlass
      ? `linear-gradient(135deg, rgba(255,255,255,0.45), ${rgbaToCssString({ ...activeRgba, a: 0.45 })})`
      : mode === 'gradient' && allowGradient
        ? serializeCssGradient(gradient)
        : rgbaToCssString(activeRgba);

  const summary = summarizeTriggerValue({
    provenanceLabel: control.provenance?.label,
    isTokenized,
    glass: mode === 'glass' && allowGlass ? glass : null,
    gradient: mode === 'gradient' && allowGradient ? gradient : null,
    rgba: activeRgba,
  });

  const pureHueHex = rgbaToHex(hsvaToRgba({ h: hsva.h, s: 1, v: 1, a: 1 }));
  const opaqueCurrentHex = rgbaToHex({ ...activeRgba, a: 1 });
  const gradBarCss = serializeCssGradient({
    kind: 'linear',
    angle: 90,
    stops: gradient.stops,
  });

  const tokenSwatches = control.tokenSwatches ?? [];
  const fallbackSwatches = tokenSwatches.length === 0 ? (control.swatches ?? []) : [];
  const showTokensFooter =
    tokenSwatches.length > 0 || fallbackSwatches.length > 0 || Boolean(onSaveColorToken);

  const togglePopover = (el: HTMLElement) => {
    setAnchorEl(el);
    setSaveNotice(null);
    setOpen((cur) => !cur);
  };

  return (
    <>
      {props.renderTrigger ? (
        props.renderTrigger({
          open,
          toggle: togglePopover,
          previewCss: triggerPreviewCss,
        })
      ) : (
        <ColorFieldTrigger
          ref={triggerRef}
          open={open}
          tokenized={isTokenized}
          root={{
            'data-testid': `inspector-color-trigger-${control.id}`,
            'aria-expanded': open,
            'aria-haspopup': 'dialog',
            title: `Edit ${control.label} (${summary.primary})`,
            onClick: (e) => togglePopover(e.currentTarget),
          }}
          swatchFill={{ style: { background: triggerPreviewCss } }}
          value={summary.primary}
          alpha={summary.alpha}
        />
      )}

      <AnchoredPopover
        open={open}
        anchorEl={anchorEl ?? triggerRef.current}
        onClose={() => {
          endDrag();
          setOpen(false);
        }}
        placement={props.placement ?? 'left-of-sidebar'}
        gap={12}
        viewportPadding={12}
        ariaLabel={`${control.label} color picker`}
        testId={`color-picker-popover-${control.id}`}
      >
        <ColorPopoverCard>
          <ColorPopoverHead
            left={
              allowGradient || allowGlass ? (
                <InspectorSegmented>
                  <InspectorSegmentedOption
                    active={mode === 'solid'}
                    root={{
                      'data-testid': `color-mode-solid-${control.id}`,
                      onClick: () => switchMode('solid'),
                    }}
                  >
                    Solid
                  </InspectorSegmentedOption>
                  {allowGradient ? (
                    <InspectorSegmentedOption
                      active={mode === 'gradient'}
                      root={{
                        'data-testid': `color-mode-gradient-${control.id}`,
                        onClick: () => switchMode('gradient'),
                      }}
                    >
                      Gradient
                    </InspectorSegmentedOption>
                  ) : null}
                  {allowGlass ? (
                    <InspectorSegmentedOption
                      active={mode === 'glass'}
                      root={{
                        'data-testid': `color-mode-glass-${control.id}`,
                        onClick: () => switchMode('glass'),
                      }}
                    >
                      Glass
                    </InspectorSegmentedOption>
                  ) : null}
                </InspectorSegmented>
              ) : (
                <span style={{ fontSize: 'var(--dw-textSmall, 12px)', fontWeight: 600, color: 'var(--dw-ink)' }}>
                  {control.label}
                </span>
              )
            }
            closeBtn={{
              title: 'Close color picker (Esc)',
              'aria-label': 'Close color picker',
              onClick: () => setOpen(false),
            }}
          />

          {/* Glass Fill Controls: Blur Slider + Fallback Color Token */}
          {mode === 'glass' && allowGlass ? (
            <div
              data-testid={`color-glass-panel-${control.id}`}
              style={{
                display: 'flex',
                flexDirection: 'column',
                gap: 8,
                padding: '6px 8px',
                borderRadius: 6,
                border: '1px solid var(--dw-border, rgba(255,255,255,0.1))',
                background: 'var(--dw-surface, rgba(255,255,255,0.04))',
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                <span style={{ fontSize: 'var(--dw-textMicro, 11px)', fontWeight: 600, color: 'var(--dw-ink)' }}>Blur</span>
                <span
                  style={{
                    fontSize: 'var(--dw-textMicro, 11px)',
                    fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                    fontVariantNumeric: 'tabular-nums',
                    color: 'var(--dw-muted)',
                  }}
                >
                  {glass.blur}px
                </span>
              </div>
              <StudioSlider
                ariaLabel="Glass blur radius"
                testId={`color-glass-blur-${control.id}`}
                min={0}
                max={60}
                step={1}
                value={glass.blur}
                onChange={(n) => {
                  if (Number.isFinite(n)) updateGlass({ blur: n }, `${targetId ?? 'scene'}:${control.id}:glass-blur`);
                }}
              />
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
                <span style={{ fontSize: 'var(--dw-textMicro, 11px)', fontWeight: 600, color: 'var(--dw-ink)' }}>Fallback</span>
                <span
                  data-testid={`color-glass-fallback-${control.id}`}
                  style={{
                    fontSize: 'var(--dw-textMicro, 11px)',
                    fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                    color: 'var(--dw-muted)',
                  }}
                >
                  {glass.fallback}
                </span>
              </div>
              <div style={{ fontSize: 'var(--dw-textMicro, 11px)', color: 'var(--dw-muted)' }}>
                Pick a token swatch below or adjust the color above for Reduced Transparency fallback.
              </div>
            </div>
          ) : null}

          {/* Gradient Type, Angle & Interactive Draggable Stops Bar */}
          {mode === 'gradient' && allowGradient ? (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <select
                  aria-label="Gradient type"
                  data-testid={`color-gradient-kind-${control.id}`}
                  value={gradient.kind}
                  style={{ ...COMPACT_SELECT_STYLE, flex: 1 }}
                  onChange={(e) => updateGradientKind(e.target.value as GradientKind)}
                >
                  <option value="linear">Linear</option>
                  <option value="radial">Radial</option>
                  <option value="conic">Conic</option>
                </select>
                {gradient.kind !== 'radial' ? (
                  <label
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 3,
                      fontSize: 'var(--dw-textMicro, 11px)',
                      color: 'var(--dw-muted)',
                    }}
                  >
                    <input
                      type="number"
                      aria-label="Gradient angle"
                      data-testid={`color-gradient-angle-${control.id}`}
                      value={Math.round(gradient.angle)}
                      min={0}
                      max={360}
                      step={5}
                      style={{ ...COMPACT_ALPHA_STYLE, width: 46 }}
                      onChange={(e) => {
                        const n = Number(e.target.value);
                        if (Number.isFinite(n)) updateGradientAngle(n);
                      }}
                    />
                    <span>°</span>
                  </label>
                ) : null}
                {gradient.stops.length > 2 ? (
                  <InspectorMicroBtn
                    root={{
                      title: 'Remove selected stop',
                      'aria-label': 'Remove selected gradient stop',
                      onClick: removeSelectedStop,
                    }}
                  >
                    −
                  </InspectorMicroBtn>
                ) : null}
              </div>

              <ColorGradientBar
                ref={gradBarRef}
                track={{
                  title: 'Click bar to add a gradient stop',
                  onPointerDown: (e) => {
                    if (e.button !== 0) return;
                    addGradientStopAtClientX(e.clientX);
                  },
                }}
                fill={{ style: { background: gradBarCss } }}
                handles={gradient.stops.map((stop) => (
                  <ColorGradientStopHandle
                    key={stop.id}
                    active={stop.id === selectedStopId}
                    root={{
                      title: `Stop at ${Math.round(stop.position)}% · Drag to reposition`,
                      'data-testid': `color-gradient-stop-${stop.id}`,
                      style: { left: `${stop.position}%` },
                      onPointerDown: (e) => {
                        if (e.button !== 0) return;
                        e.stopPropagation();
                        selectGradientStop(stop.id);
                        e.currentTarget.setPointerCapture?.(e.pointerId);
                        beginDrag();
                      },
                      onPointerMove: (e) => {
                        if (!draggingRef.current) return;
                        e.stopPropagation();
                        moveGradientStop(stop.id, e.clientX, activeKeyRef.current);
                      },
                      onPointerUp: (e) => {
                        e.stopPropagation();
                        if (e.currentTarget.hasPointerCapture?.(e.pointerId)) {
                          e.currentTarget.releasePointerCapture?.(e.pointerId);
                        }
                        endDrag();
                      },
                      onPointerCancel: () => endDrag(),
                    }}
                    chip={{ style: { background: rgbaToCssString(stop.color) } }}
                  />
                ))}
              />
            </div>
          ) : null}

          {/* 2D Saturation / Value Picker Canvas with Quiet AA+ Safe-Contrast Curve */}
          {(() => {
            const bgParsed =
              (props.contrastBackground ? parseCssColor(props.contrastBackground) : null) ??
              ({ r: 21, g: 25, b: 32, a: 1 } as RgbaColor);
            const curRgba = hsvaToRgba(hsva);
            const ratio = wcagContrastRatio(curRgba, bgParsed);
            const lc = Math.abs(apcaContrastLc(curRgba, bgParsed));
            const curveD = buildAaCurvePath(hsva.h, bgParsed, 4.5);
            const passesAa = ratio >= 4.5;
            const handleSnapToCurve = () => {
              commitHsva({ ...hsva, v: snapHsvaValueToContrast(hsva, bgParsed, 4.6) });
            };
            return (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                <div style={{ position: 'relative' }}>
                  <ColorSvCanvas
                    ref={svCanvasRef}
                    root={{
                      'data-testid': `color-sv-canvas-${control.id}`,
                      style: { backgroundColor: pureHueHex },
                      onPointerDown: (e) => {
                        if (e.button !== 0) return;
                        e.preventDefault();
                        e.currentTarget.setPointerCapture?.(e.pointerId);
                        const key = beginDrag();
                        updateSvFromPointer(e.clientX, e.clientY, key);
                      },
                      onPointerMove: (e) => {
                        if (!draggingRef.current) return;
                        updateSvFromPointer(e.clientX, e.clientY, activeKeyRef.current);
                      },
                      onPointerUp: (e) => {
                        if (e.currentTarget.hasPointerCapture?.(e.pointerId)) {
                          e.currentTarget.releasePointerCapture?.(e.pointerId);
                        }
                        endDrag();
                      },
                      onPointerCancel: () => endDrag(),
                    }}
                    thumb={{
                      style: {
                        left: `${hsva.s * 100}%`,
                        top: `${(1 - hsva.v) * 100}%`,
                        backgroundColor: opaqueCurrentHex,
                      },
                    }}
                  />
                  {curveD ? (
                    <svg
                      viewBox="0 0 100 100"
                      preserveAspectRatio="none"
                      aria-hidden="true"
                      style={{
                        position: 'absolute',
                        inset: 0,
                        width: '100%',
                        height: '100%',
                        pointerEvents: 'none',
                        borderRadius: 'inherit',
                      }}
                    >
                      <path
                        d={curveD}
                        fill="none"
                        stroke="rgba(0,0,0,0.45)"
                        strokeWidth="2"
                        strokeDasharray="3 3"
                        vectorEffect="non-scaling-stroke"
                      />
                      <path
                        d={curveD}
                        fill="none"
                        stroke="rgba(255,255,255,0.82)"
                        strokeWidth="1.25"
                        strokeDasharray="3 3"
                        vectorEffect="non-scaling-stroke"
                      />
                    </svg>
                  ) : null}
                </div>
                <div
                  data-testid={`color-readability-guide-${control.id}`}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    fontSize: 11,
                    color: 'var(--dw-inkMuted, #84909e)',
                  }}
                >
                  <span style={{ fontFamily: 'var(--dw-fontMono, monospace)' }}>
                    {`${ratio.toFixed(1)}:1 ${passesAa ? 'AA' : ''} · Lc ${Math.round(lc)}`}
                  </span>
                  {!passesAa ? (
                    <InspectorMicroBtn
                      root={{
                        title: 'Nudge lightness onto the AA+ readability curve',
                        onClick: handleSnapToCurve,
                      }}
                    >
                      Snap to Curve
                    </InspectorMicroBtn>
                  ) : (
                    <span style={{ color: 'var(--dw-live, #6ec49c)' }}>AA+ Zone</span>
                  )}
                </div>
              </div>
            );
          })()}

          {/* Eyedropper + Hue & Alpha Sliders */}
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            {supportsEyeDropper ? (
              <ColorToolBtn
                root={{
                  title: 'Pick color from screen (Eyedropper)',
                  'aria-label': 'Pick color from screen',
                  onClick: () => void handleEyeDropper(),
                }}
              >
                <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path
                    d="M11.6 2.4a1.7 1.7 0 0 1 2.4 2.4l-1.3 1.3.7.7-1 1-1-.9-4.7 4.7a2 2 0 0 1-.9.5l-2.1.5.5-2.1a2 2 0 0 1 .5-.9l4.7-4.7-.9-1 1-1 .7.7 1.4-1.2Z"
                    stroke="currentColor"
                    strokeWidth="1.25"
                    strokeLinejoin="round"
                  />
                </svg>
              </ColorToolBtn>
            ) : null}

            <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: 8 }}>
              <ColorSliderTrack
                ref={hueTrackRef}
                root={{
                  'data-testid': `color-hue-slider-${control.id}`,
                  title: 'Hue',
                  onPointerDown: (e) => {
                    if (e.button !== 0) return;
                    e.preventDefault();
                    e.currentTarget.setPointerCapture?.(e.pointerId);
                    const key = beginDrag();
                    updateHueFromPointer(e.clientX, key);
                  },
                  onPointerMove: (e) => {
                    if (!draggingRef.current) return;
                    updateHueFromPointer(e.clientX, activeKeyRef.current);
                  },
                  onPointerUp: (e) => {
                    if (e.currentTarget.hasPointerCapture?.(e.pointerId)) {
                      e.currentTarget.releasePointerCapture?.(e.pointerId);
                    }
                    endDrag();
                  },
                  onPointerCancel: () => endDrag(),
                }}
                fill={{
                  style: {
                    background:
                      'linear-gradient(90deg, #ff0000 0%, #ffff00 17%, #00ff00 33%, #00ffff 50%, #0000ff 67%, #ff00ff 83%, #ff0000 100%)',
                  },
                }}
                thumb={{
                  style: {
                    left: `${(hsva.h / 360) * 100}%`,
                    backgroundColor: pureHueHex,
                  },
                }}
              />

              <ColorSliderTrack
                ref={alphaTrackRef}
                alpha
                root={{
                  'data-testid': `color-alpha-slider-${control.id}`,
                  title: 'Opacity',
                  onPointerDown: (e) => {
                    if (e.button !== 0) return;
                    e.preventDefault();
                    e.currentTarget.setPointerCapture?.(e.pointerId);
                    const key = beginDrag();
                    updateAlphaFromPointer(e.clientX, key);
                  },
                  onPointerMove: (e) => {
                    if (!draggingRef.current) return;
                    updateAlphaFromPointer(e.clientX, activeKeyRef.current);
                  },
                  onPointerUp: (e) => {
                    if (e.currentTarget.hasPointerCapture?.(e.pointerId)) {
                      e.currentTarget.releasePointerCapture?.(e.pointerId);
                    }
                    endDrag();
                  },
                  onPointerCancel: () => endDrag(),
                }}
                fill={{
                  style: {
                    background: `linear-gradient(90deg, rgba(${activeRgba.r},${activeRgba.g},${activeRgba.b},0) 0%, ${opaqueCurrentHex} 100%)`,
                  },
                }}
                thumb={{
                  style: {
                    left: `${hsva.a * 100}%`,
                    backgroundColor: rgbaToCssString(activeRgba),
                  },
                }}
              />
            </div>
          </div>

          {/* Format Switcher + Editable Color Value + Alpha % */}
          <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
            <select
              aria-label="Color format"
              data-testid={`color-format-select-${control.id}`}
              value={format}
              style={COMPACT_SELECT_STYLE}
              onChange={(e) => {
                setFormat(e.target.value as ColorFormat);
                setTextDraft(null);
              }}
            >
              <option value="hex">HEX</option>
              <option value="rgb">RGB</option>
              <option value="hsl">HSL</option>
              <option value="oklch">OKLCH</option>
            </select>

            <InspectorTextInput
              mono
              root={{
                'aria-label': 'Color value',
                'data-testid': `color-value-input-${control.id}`,
                value: textDraft ?? formattedDisplay,
                style: { height: 24, fontSize: 'var(--dw-textMicro, 11px)', padding: '0 6px' },
                onChange: (e) => setTextDraft(e.target.value),
                onBlur: () => {
                  if (textDraft !== null) commitTextDraft(textDraft);
                },
                onKeyDown: (e) => {
                  if (e.key === 'Enter') {
                    e.currentTarget.blur();
                  } else if (e.key === 'Escape') {
                    setTextDraft(null);
                  }
                },
              }}
            />

            <input
              type="text"
              aria-label="Opacity percent"
              data-testid={`color-alpha-input-${control.id}`}
              value={alphaDraft ?? `${alphaPctDisplay}%`}
              style={COMPACT_ALPHA_STYLE}
              onChange={(e) => setAlphaDraft(e.target.value)}
              onBlur={() => {
                if (alphaDraft !== null) commitAlphaDraft(alphaDraft);
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.currentTarget.blur();
                } else if (e.key === 'Escape') {
                  setAlphaDraft(null);
                }
              }}
            />
          </div>

          {/* Inline Project Colors Swatches + Save Token to Canonical Token File */}
          {showTokensFooter ? (
            <ColorTokensSection
              title="Project Colors"
              action={
                onSaveColorToken ? (
                  <ColorSaveTokenBtn
                    active={savingOpen}
                    root={{
                      'data-testid': `color-save-token-toggle-${control.id}`,
                      title: colorTokenTargetLabel
                        ? `Save color token into ${colorTokenTargetLabel}`
                        : 'Save color as a reusable project token',
                      onClick: () => setSavingOpen((v) => !v),
                    }}
                  >
                    {savingOpen ? 'Cancel' : '+ Save token'}
                  </ColorSaveTokenBtn>
                ) : null
              }
              swatches={
                <>
                  {tokenSwatches.map((tok) => {
                    const active =
                      control.value.trim() === tok.ref ||
                      resolvedCss.toLowerCase() === tok.value.toLowerCase();
                    return (
                      <ColorTokenSwatch
                        key={tok.ref}
                        active={active}
                        root={{
                          title: `${tok.name} · ${tok.value}`,
                          'aria-label': `Use token ${tok.name}`,
                          'aria-pressed': active,
                          'data-testid': `color-token-swatch-${tok.name}`,
                          onClick: () => handleSelectTokenSwatch(tok),
                        }}
                        fill={{ style: { background: tok.value } }}
                      />
                    );
                  })}
                  {fallbackSwatches.map((hex) => {
                    const active = resolvedCss.toLowerCase() === hex.toLowerCase();
                    return (
                      <ColorTokenSwatch
                        key={hex}
                        active={active}
                        root={{
                          title: hex.toUpperCase(),
                          'aria-label': `Use color ${hex}`,
                          'aria-pressed': active,
                          onClick: () => {
                            const parsed = parseCssColor(hex);
                            if (parsed) commitHsva(rgbaToHsva(parsed));
                          },
                        }}
                        fill={{ style: { background: hex } }}
                      />
                    );
                  })}
                </>
              }
              saveForm={
                <>
                  {savingOpen && onSaveColorToken ? (
                    <form
                      onSubmit={(e) => {
                        e.preventDefault();
                        void handleSaveTokenSubmit();
                      }}
                      style={{
                        display: 'flex',
                        flexDirection: 'column',
                        gap: 6,
                        paddingTop: 4,
                      }}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                        <InspectorTextInput
                          mono
                          root={{
                            autoFocus: true,
                            placeholder: 'tokenName (e.g. skyGlow)',
                            'data-testid': `color-save-token-name-${control.id}`,
                            value: tokenNameDraft,
                            style: { height: 24, fontSize: 'var(--dw-textMicro, 11px)' },
                            onChange: (e) => setTokenNameDraft(e.target.value),
                            onKeyDown: (e) => {
                              if (e.key === 'Escape') {
                                e.stopPropagation();
                                setSavingOpen(false);
                              }
                            },
                          }}
                        />
                        <InspectorMicroBtn
                          root={{
                            type: 'submit',
                            disabled: savingBusy || !tokenNameDraft.trim(),
                            'data-testid': `color-save-token-submit-${control.id}`,
                          }}
                        >
                          {savingBusy ? '…' : 'Save'}
                        </InspectorMicroBtn>
                      </div>
                      {colorTokenTargetLabel ? (
                        <div
                          style={{
                            fontSize: 'var(--dw-textMicro, 11px)',
                            color: 'var(--dw-faint)',
                            fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                          }}
                        >
                          Saves to {colorTokenTargetLabel}
                        </div>
                      ) : null}
                    </form>
                  ) : null}
                  {saveNotice ? (
                    <div
                      style={{
                        fontSize: 'var(--dw-textMicro, 11px)',
                        color: 'var(--dw-componentInk, #6ee7b7)',
                        fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                      }}
                    >
                      {saveNotice}
                    </div>
                  ) : null}
                </>
              }
            />
          ) : null}
        </ColorPopoverCard>
      </AnchoredPopover>
    </>
  );
}
