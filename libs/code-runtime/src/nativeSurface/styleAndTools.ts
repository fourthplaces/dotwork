import type {
  CanvasToolCommitPlan,
  CanvasToolGesture,
  EnginePcStyleSchema,
  InspectorControlValue,
  InspectorSection,
  PcExpr,
  PcLayerNode,
  PcMutationOp,
  SelectionManipulatorContext,
} from '@dotwork/stage-protocol';
import {
  DEFAULT_SURFACE_PRIMITIVES,
  type NativeArtboardFrame,
  type NativeFramesViewportState,
  type SurfacePrimitivesDescriptor,
} from './typesAndLayout.ts';

const NATIVE_LAYOUT_CONTROL_ID = 'pc.layout.direction';
const NATIVE_STYLE_PREFIX = 'pc.native.';

const NATIVE_FONT_OPTIONS: ReadonlyArray<{ value: string; label: string }> = [
  { value: '', label: 'SF Pro (System)' },
  { value: 'SF Pro', label: 'SF Pro' },
  { value: 'SF Mono', label: 'SF Mono' },
  { value: 'New York', label: 'New York (Serif)' },
  { value: 'Avenir Next', label: 'Avenir Next' },
  { value: 'Helvetica Neue', label: 'Helvetica Neue' },
  { value: 'Georgia', label: 'Georgia' },
  { value: 'Menlo', label: 'Menlo' },
];

const NATIVE_WEIGHT_OPTIONS: ReadonlyArray<{ value: string; label: string }> = [
  { value: '', label: 'Auto' },
  { value: '300', label: '300 · Light' },
  { value: '400', label: '400 · Regular' },
  { value: '500', label: '500 · Medium' },
  { value: '600', label: '600 · Semibold' },
  { value: '700', label: '700 · Bold' },
  { value: '800', label: '800 · Heavy' },
  { value: '900', label: '900 · Black' },
];

const NATIVE_TYPO_TAGS = new Set([
  'Text',
  'Label',
  'Button',
  'TextField',
  'SecureField',
  'TextEditor',
  'Image',
  'Link',
]);

function readNativeStyleRaw(
  styles: Record<string, unknown> | undefined,
  ...keys: string[]
): { raw: string; num: number | null; unit: string | null } | null {
  if (!styles) return null;
  for (const key of keys) {
    const entry = styles[key];
    if (entry === undefined || entry === null) continue;
    const val =
      typeof entry === 'object' && entry !== null && 'value' in entry
        ? (entry as { value: unknown }).value
        : entry;
    if (typeof val === 'string') {
      const trimmed = val.trim();
      const m = /^(-?\d+(?:\.\d+)?)([a-z%]*)$/i.exec(trimmed);
      return {
        raw: trimmed,
        num: m ? Number(m[1]) : null,
        unit: m && m[2] ? m[2] : null,
      };
    }
    if (typeof val === 'number' && Number.isFinite(val)) {
      return { raw: String(val), num: val, unit: null };
    }
    if (typeof val === 'object' && val !== null) {
      const obj = val as Record<string, unknown>;
      if (obj.kind === 'measurement' && typeof obj.value === 'object' && obj.value !== null) {
        const mv = obj.value as { value?: number; unit?: string };
        if (typeof mv.value === 'number') {
          return {
            raw: `${mv.value}${mv.unit ?? 'px'}`,
            num: mv.value,
            unit: mv.unit ?? 'px',
          };
        }
      }
      if (obj.kind === 'number' && typeof obj.value === 'number') {
        return { raw: String(obj.value), num: obj.value, unit: null };
      }
      if ((obj.kind === 'str' || obj.kind === 'raw' || obj.kind === 'color') && typeof obj.value === 'string') {
        const trimmed = obj.value.trim();
        const m = /^(-?\d+(?:\.\d+)?)([a-z%]*)$/i.exec(trimmed);
        return { raw: trimmed, num: m ? Number(m[1]) : null, unit: m && m[2] ? m[2] : null };
      }
      if (obj.kind === 'var' && typeof obj.value === 'object' && obj.value !== null) {
        const segs = (obj.value as { segments?: unknown }).segments;
        if (Array.isArray(segs)) {
          return { raw: segs.join('.'), num: null, unit: null };
        }
      }
    }
  }
  return null;
}

function parseNativeExprFromControl(
  raw: string,
  unitFallback?: 'px' | null,
): PcExpr {
  const trimmed = raw.trim();
  if (/^[a-zA-Z_][a-zA-Z0-9_]*\.[a-zA-Z0-9_.]+$/.test(trimmed)) {
    return { kind: 'var', value: { segments: trimmed.split('.') } };
  }
  const m = /^(-?\d+(?:\.\d+)?)(px|pt|rem|em|%)?$/i.exec(trimmed);
  if (m) {
    const n = Number(m[1]);
    const u = m[2] || unitFallback;
    if (u) {
      return { kind: 'measurement', value: { value: n, unit: u === 'pt' ? 'px' : u } };
    }
    return { kind: 'number', value: n };
  }
  if (/^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(trimmed)) {
    return { kind: 'hexColor', value: trimmed };
  }
  return { kind: 'str', value: trimmed };
}

/**
 * Native iOS / Android Design-tab style schema driven by `SurfacePrimitivesDescriptor`.
 * Synthesizes idiomatic **Layout** (`Direction`, `Gap`, `Padding`), **Typography** (`Font`,
 * `Weight`, `Size`, `Line Height`, `Color`, `Align`), and **Appearance** (`Fill`, `Radius`,
 * `Opacity`) sections backed by canonical Paperclip AST mutation ops.
 */
export function createNativeContainerStyleSchema(
  primitives: SurfacePrimitivesDescriptor,
): EnginePcStyleSchema {
  const options: Array<{ value: string; label: string }> = [];
  if (primitives.stack?.trim()) {
    options.push({ value: primitives.stack.trim(), label: 'Vertical' });
  }
  if (primitives.row?.trim() && primitives.row.trim() !== primitives.stack?.trim()) {
    options.push({ value: primitives.row.trim(), label: 'Horizontal' });
  }
  if (
    primitives.overlay?.trim() &&
    !options.some((o) => o.value === primitives.overlay!.trim())
  ) {
    options.push({ value: primitives.overlay.trim(), label: 'Overlay' });
  }
  const allowedTags = new Set(options.map((o) => o.value));

  return {
    ownsControl: (controlId: string) =>
      controlId === NATIVE_LAYOUT_CONTROL_ID || controlId.startsWith(NATIVE_STYLE_PREFIX),
    buildSections: ({ node, tokenSwatches }): InspectorSection[] => {
      const isReadOnlyNode = 'isReadOnly' in node && Boolean(node.isReadOnly);
      const isFallbackPreview = 'isFallbackPreview' in node && Boolean(node.isFallbackPreview);
      const isOverridableShadow =
        isReadOnlyNode &&
        !isFallbackPreview &&
        'ownerInstanceSourceId' in node &&
        Boolean(node.ownerInstanceSourceId);
      if (isReadOnlyNode && !isOverridableShadow) return [];
      const tag = typeof node.tag === 'string' ? node.tag.trim() : '';
      const styles = (node.styles ?? {}) as Record<string, unknown>;
      const sections: InspectorSection[] = [];

      // 1. Layout (containers: VStack / HStack / ZStack / Column / Row / Box)
      if (options.length >= 2 && tag && allowedTags.has(tag)) {
        const gapVal = readNativeStyleRaw(styles, 'gap');
        const padVal = readNativeStyleRaw(styles, 'padding');
        const layoutControls: InspectorSection['controls'] = [
          ...(!isOverridableShadow
            ? [
                {
                  kind: 'pills' as const,
                  id: NATIVE_LAYOUT_CONTROL_ID,
                  label: 'Direction',
                  value: tag,
                  options,
                },
              ]
            : []),
          {
            kind: 'number',
            id: `${NATIVE_STYLE_PREFIX}gap`,
            label: 'Gap',
            prefix: 'Gap',
            value: gapVal?.num ?? 0,
            min: 0,
            max: 200,
            step: 1,
            unit: 'px',
          },
          {
            kind: 'text',
            id: `${NATIVE_STYLE_PREFIX}padding`,
            label: 'Padding',
            value: padVal?.raw ?? '',
            placeholder: '0px',
          },
        ];
        sections.push({
          id: 'native.layout',
          title: 'Layout',
          scope: 'entity',
          tab: 'design',
          replacesRawStyles: false,
          controls: layoutControls,
        });
      }

      // 2. Typography (Text, Button, Image SF Symbols, or any element with font/text styles)
      const hasTypoStyles = Boolean(
        styles.fontFamily ||
          styles['font-family'] ||
          styles.fontSize ||
          styles['font-size'] ||
          styles.fontWeight ||
          styles['font-weight'] ||
          styles.textAlign ||
          styles['text-align'] ||
          styles.lineHeight ||
          styles['line-height'] ||
          styles.color,
      );
      const isTextNode = 'kind' in node && node.kind === 'text';
      const isTypoNode = isTextNode || NATIVE_TYPO_TAGS.has(tag) || hasTypoStyles;

      if (isTypoNode) {
        const fontFam = readNativeStyleRaw(styles, 'fontFamily', 'font-family')?.raw ?? '';
        const fontWeight = readNativeStyleRaw(styles, 'fontWeight', 'font-weight')?.raw ?? '';
        const fontSize = readNativeStyleRaw(styles, 'fontSize', 'font-size');
        const lineHeight = readNativeStyleRaw(styles, 'lineHeight', 'line-height');
        const textColor = readNativeStyleRaw(styles, 'color')?.raw ?? '#ffffff';
        const textAlignRaw = (readNativeStyleRaw(styles, 'textAlign', 'text-align')?.raw ?? 'left').toLowerCase();

        const fontOptions = [...NATIVE_FONT_OPTIONS];
        if (fontFam && !fontOptions.some((o) => o.value.toLowerCase() === fontFam.toLowerCase())) {
          fontOptions.push({ value: fontFam, label: fontFam });
        }
        const weightOptions = [...NATIVE_WEIGHT_OPTIONS];
        if (fontWeight && !weightOptions.some((o) => o.value === fontWeight)) {
          weightOptions.push({ value: fontWeight, label: fontWeight });
        }

        sections.push({
          id: 'native.typography',
          title: 'Typography',
          scope: 'entity',
          tab: 'design',
          replacesRawStyles: false,
          controls: [
            {
              kind: 'select',
              id: `${NATIVE_STYLE_PREFIX}fontFamily`,
              label: 'Font',
              value: fontFam,
              options: fontOptions,
            },
            {
              kind: 'select',
              id: `${NATIVE_STYLE_PREFIX}fontWeight`,
              label: 'Weight',
              value: fontWeight,
              options: weightOptions,
            },
            {
              kind: 'number',
              id: `${NATIVE_STYLE_PREFIX}fontSize`,
              label: 'Size',
              prefix: 'Size',
              rowGroup: 'native-type-metrics',
              value: fontSize?.num ?? 15,
              min: 6,
              max: 144,
              step: 1,
              unit: 'px',
            },
            {
              kind: 'number',
              id: `${NATIVE_STYLE_PREFIX}lineHeight`,
              label: 'Line Height',
              prefix: 'LH',
              rowGroup: 'native-type-metrics',
              value: lineHeight?.num ?? 1.3,
              min: 0.8,
              max: 3,
              step: 0.05,
            },
            {
              kind: 'color',
              id: `${NATIVE_STYLE_PREFIX}color`,
              label: 'Color',
              value: textColor,
              tokenSwatches: tokenSwatches.length > 0 ? tokenSwatches : undefined,
            },
            {
              kind: 'segmented',
              id: `${NATIVE_STYLE_PREFIX}textAlign`,
              label: 'Align',
              value: ['left', 'center', 'right'].includes(textAlignRaw) ? textAlignRaw : 'left',
              options: [
                { value: 'left', label: 'Left' },
                { value: 'center', label: 'Center' },
                { value: 'right', label: 'Right' },
              ],
            },
          ],
        });
      }

      // 3. Appearance (Fill, Corner Radius, Opacity) on elements except Spacer / raw text
      if (!isTextNode && tag !== 'Spacer') {
        const bgVal = readNativeStyleRaw(styles, 'background', 'backgroundColor')?.raw ?? '';
        const radiusVal = readNativeStyleRaw(styles, 'borderRadius', 'border-radius');
        const opacityVal = readNativeStyleRaw(styles, 'opacity');
        const hasAppearance =
          Boolean(bgVal || radiusVal || opacityVal) ||
          allowedTags.has(tag) ||
          tag === 'Rectangle' ||
          tag === 'RoundedRectangle' ||
          tag === 'Circle' ||
          tag === 'Capsule' ||
          tag === 'Button';
        if (hasAppearance) {
          sections.push({
            id: 'native.appearance',
            title: 'Appearance',
            scope: 'entity',
            tab: 'design',
            replacesRawStyles: false,
            controls: [
              {
                kind: 'color',
                id: `${NATIVE_STYLE_PREFIX}background`,
                label: 'Fill',
                value: bgVal || '#00000000',
                tokenSwatches: tokenSwatches.length > 0 ? tokenSwatches : undefined,
              },
              {
                kind: 'number',
                id: `${NATIVE_STYLE_PREFIX}borderRadius`,
                label: 'Radius',
                prefix: 'R',
                rowGroup: 'native-appear-metrics',
                value: radiusVal?.num ?? 0,
                min: 0,
                max: 999,
                step: 1,
                unit: 'px',
              },
              {
                kind: 'number',
                id: `${NATIVE_STYLE_PREFIX}opacity`,
                label: 'Opacity',
                prefix: 'Op',
                rowGroup: 'native-appear-metrics',
                value: opacityVal?.num ?? 1,
                min: 0,
                max: 1,
                step: 0.05,
              },
            ],
          });
        }
      }

      return sections;
    },
    buildMutations: (
      controlId: string,
      value: InspectorControlValue,
      { elementId, variantCombo },
    ): PcMutationOp[] => {
      if (controlId === NATIVE_LAYOUT_CONTROL_ID) {
        if (typeof value !== 'string') return [];
        const nextTag = value.trim();
        if (!allowedTags.has(nextTag)) return [];
        return [{ op: 'setElementTag', elementId, tag: nextTag }];
      }
      if (!controlId.startsWith(NATIVE_STYLE_PREFIX)) return [];
      const prop = controlId.slice(NATIVE_STYLE_PREFIX.length);
      const comboOpt = variantCombo && variantCombo.length > 0 ? { variantCombo } : {};

      if (value === '' || value === null || value === undefined) {
        return [{ op: 'removeElementStyleDecl', elementId, ...comboOpt, property: prop }];
      }

      if (prop === 'fontSize' || prop === 'gap' || prop === 'borderRadius') {
        const n = typeof value === 'number' ? value : Number(String(value).replace(/px|pt/gi, ''));
        if (!Number.isFinite(n)) return [];
        return [
          {
            op: 'setElementStyleDecl',
            elementId,
            ...comboOpt,
            property: prop,
            value: { kind: 'measurement', value: { value: n, unit: 'px' } },
          },
        ];
      }
      if (prop === 'opacity' || prop === 'lineHeight') {
        const n = typeof value === 'number' ? value : Number(value);
        if (!Number.isFinite(n)) return [];
        return [
          {
            op: 'setElementStyleDecl',
            elementId,
            ...comboOpt,
            property: prop,
            value: { kind: 'number', value: n },
          },
        ];
      }
      if (prop === 'fontWeight') {
        return [
          {
            op: 'setElementStyleDecl',
            elementId,
            ...comboOpt,
            property: prop,
            value: { kind: 'raw', value: String(value).trim() },
          },
        ];
      }
      if (prop === 'color' || prop === 'background') {
        return [
          {
            op: 'setElementStyleDecl',
            elementId,
            ...comboOpt,
            property: prop,
            value: parseNativeExprFromControl(String(value), null),
          },
        ];
      }
      if (prop === 'padding') {
        return [
          {
            op: 'setElementStyleDecl',
            elementId,
            ...comboOpt,
            property: prop,
            value: parseNativeExprFromControl(String(value), 'px'),
          },
        ];
      }
      return [
        {
          op: 'setElementStyleDecl',
          elementId,
          ...comboOpt,
          property: prop,
          value: { kind: 'str', value: String(value).trim() },
        },
      ];
    },
    buildResetMutations: (controlId: string, { elementId, variantCombo }): PcMutationOp[] => {
      if (controlId === NATIVE_LAYOUT_CONTROL_ID) {
        if (!primitives.stack?.trim()) return [];
        return [{ op: 'setElementTag', elementId, tag: primitives.stack.trim() }];
      }
      if (!controlId.startsWith(NATIVE_STYLE_PREFIX)) return [];
      const prop = controlId.slice(NATIVE_STYLE_PREFIX.length);
      const comboOpt = variantCombo && variantCombo.length > 0 ? { variantCombo } : {};
      return [{ op: 'removeElementStyleDecl', elementId, ...comboOpt, property: prop }];
    },
  };
}

export function buildNativeToolGestureOps(
  gesture: CanvasToolGesture,
  context: { targetId: string; parentId: string; sceneIndex?: number; scopeLabel?: string },
  primitives: SurfacePrimitivesDescriptor = DEFAULT_SURFACE_PRIMITIVES,
  framesState?: NativeFramesViewportState,
): CanvasToolCommitPlan | null {
  const toolId = gesture.toolId;
  if (!toolId || toolId === 'select') return null;
  const uid = `${Date.now().toString(36).slice(-4)}${Math.floor(Math.random() * 1296).toString(36)}`;
  const stackTag = primitives.stack || DEFAULT_SURFACE_PRIMITIVES.stack;
  const rowTag = primitives.row || DEFAULT_SURFACE_PRIMITIVES.row;
  const textTag = primitives.text || DEFAULT_SURFACE_PRIMITIVES.text;
  const iconTag = primitives.icon || DEFAULT_SURFACE_PRIMITIVES.icon || 'Icon';

  // Determine whether the draw gesture started inside a specific `@frame` artboard in Frames mode.
  let hitFrame: NativeArtboardFrame | null = null;
  let drawW = 0;
  let drawH = 0;
  if (framesState?.active && gesture.surfaceSize && gesture.surfaceSize.width > 0 && gesture.surfaceSize.height > 0) {
    const px0 = gesture.start[0] * gesture.surfaceSize.width;
    const py0 = gesture.start[1] * gesture.surfaceSize.height;
    const px1 = gesture.end[0] * gesture.surfaceSize.width;
    const py1 = gesture.end[1] * gesture.surfaceSize.height;
    const leftPx = Math.min(px0, px1);
    const topPx = Math.min(py0, py1);
    drawW = Math.abs(px1 - px0);
    drawH = Math.abs(py1 - py0);
    for (const frame of framesState.frames) {
      const key = frame.rootId ?? frame.id;
      const b = framesState.stageBoxes[key] ?? framesState.stageBoxes[frame.id];
      if (b && px0 >= b.x && px0 <= b.x + b.width && py0 >= b.y && py0 <= b.y + b.height) {
        hitFrame = frame;
        break;
      }
    }
    // Dragging Container (F) on empty canvas backdrop spawns a new `@frame` screen!
    if (toolId === 'frame' && !hitFrame && drawW >= 36 && drawH >= 36) {
      const s = Math.max(0.05, Number.isFinite(framesState.scale) && framesState.scale > 0 ? framesState.scale : 1);
      const minX = framesState.minX ?? 0;
      const minY = framesState.minY ?? 0;
      const originX = framesState.originX ?? 0;
      const originY = framesState.originY ?? 0;
      const logicalX = Math.round(minX + (leftPx - originX) / s);
      const logicalY = Math.round(minY + (topPx - originY) / s);
      const logicalW = Math.max(220, Math.round(drawW / s));
      const logicalH = Math.max(320, Math.round(drawH / s));
      const existing = new Set(framesState.frames.map((f) => f.component));
      let idx = Math.max(1, framesState.frames.length + 1);
      while (existing.has(`Screen${idx}`)) idx += 1;
      const name = `Screen${idx}`;
      const compId = `comp:${name}`;
      const rootId = `el:${name}:root`;
      const titleId = `${name.toLowerCase()}_title`;
      return {
        label: `Create Frame ${name}`,
        ops: [
          { op: 'createComponent', name, isPublic: true, rootTag: stackTag },
          { op: 'setFrameBounds', targetId: compId, x: logicalX, y: logicalY, width: logicalW, height: logicalH },
          { op: 'setElementStyleDecl', elementId: rootId, property: 'width', value: { kind: 'measurement', value: { value: 100, unit: '%' } } },
          { op: 'setElementStyleDecl', elementId: rootId, property: 'height', value: { kind: 'measurement', value: { value: 100, unit: '%' } } },
          { op: 'setElementStyleDecl', elementId: rootId, property: 'padding', value: { kind: 'measurement', value: { value: 20, unit: 'px' } } },
          { op: 'setElementStyleDecl', elementId: rootId, property: 'gap', value: { kind: 'measurement', value: { value: 14, unit: 'px' } } },
          { op: 'setElementStyleDecl', elementId: rootId, property: 'background', value: { kind: 'hexColor', value: '#0b0e14' } },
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
              children: [{ kind: 'text', id: `${titleId}_t`, value: { kind: 'str', value: name } }],
            },
          },
          { op: 'setElementStyleDecl', elementId: titleId, property: 'color', value: { kind: 'hexColor', value: '#f8fafc' } },
          { op: 'setElementStyleDecl', elementId: titleId, property: 'fontSize', value: { kind: 'measurement', value: { value: 24, unit: 'px' } } },
          { op: 'setElementStyleDecl', elementId: titleId, property: 'fontWeight', value: { kind: 'raw', value: '700' } },
        ],
      };
    }
  }

  // When drawing inside a specific `@frame` artboard in multi-screen Frames mode,
  // route the insertion into THAT artboard's root container (so clicking inside Screen B
  // never accidentally inserts into a previously selected Screen A).
  const targetParentId = hitFrame?.rootId ?? context.parentId;
  const drawnScale =
    hitFrame && framesState?.active && Number.isFinite(framesState.scale) && framesState.scale > 0
      ? framesState.scale
      : 1;

  if (toolId === 'text') {
    const id = `text_${uid}`;
    return {
      label: `Insert ${textTag}`,
      ops: [
        {
          op: 'insertChildElement',
          parentId: targetParentId,
          element: {
            id,
            tag: textTag,
            name: null,
            args: [],
            styles: [],
            overrides: [],
            children: [
              {
                kind: 'text',
                id: `${id}_t`,
                value: { kind: 'str', value: 'New label' },
              },
            ],
          },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'color',
          value: { kind: 'hexColor', value: '#f8fafc' },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'fontSize',
          value: { kind: 'measurement', value: { value: 16, unit: 'px' } },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'fontWeight',
          value: { kind: 'raw', value: '600' },
        },
      ],
    };
  }

  if (toolId === 'image') {
    const id = `icon_${uid}`;
    return {
      label: `Insert ${iconTag}`,
      ops: [
        {
          op: 'insertChildElement',
          parentId: targetParentId,
          element: {
            id,
            tag: iconTag,
            name: null,
            args: primitives.iconArgName
              ? [[primitives.iconArgName, { kind: 'str', value: 'sparkles' }]]
              : [],
            styles: [],
            overrides: [],
            children: [],
          },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'color',
          value: { kind: 'hexColor', value: '#52ffd8' },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'fontSize',
          value: { kind: 'measurement', value: { value: 22, unit: 'px' } },
        },
      ],
    };
  }

  const isRow = toolId === 'box';
  const id = `${isRow ? 'row' : 'card'}_${uid}`;
  const hasDrawnBounds = drawW >= 24 && drawH >= 24;
  const drawnLogicalW = hasDrawnBounds ? Math.max(48, Math.round(drawW / drawnScale)) : null;
  const drawnLogicalH = hasDrawnBounds ? Math.max(36, Math.round(drawH / drawnScale)) : null;
  const useExplicitWidth = Boolean(
    drawnLogicalW && (!hitFrame || drawnLogicalW < hitFrame.width * 0.82),
  );
  const ops: PcMutationOp[] = [
    {
      op: 'insertChildElement',
      parentId: targetParentId,
      element: {
        id,
        tag: isRow ? rowTag : stackTag,
        name: null,
        args: [],
        styles: [],
        overrides: [],
        children: [
          {
            kind: 'element',
            id: `${id}_lbl`,
            tag: textTag,
            name: null,
            args: [],
            styles: [],
            overrides: [],
            children: [
              {
                kind: 'text',
                id: `${id}_txt`,
                value: { kind: 'str', value: isRow ? 'Row Item' : 'Card Title' },
              },
            ],
          },
        ],
      },
    },
    {
      op: 'setElementStyleDecl',
      elementId: id,
      property: 'width',
      value: useExplicitWidth && drawnLogicalW
        ? { kind: 'measurement', value: { value: drawnLogicalW, unit: 'px' } }
        : { kind: 'measurement', value: { value: 100, unit: '%' } },
    },
    ...(drawnLogicalH
      ? [
          {
            op: 'setElementStyleDecl' as const,
            elementId: id,
            property: 'height',
            value: { kind: 'measurement' as const, value: { value: drawnLogicalH, unit: 'px' } },
          },
        ]
      : []),
    {
      op: 'setElementStyleDecl',
      elementId: id,
      property: 'padding',
      value: { kind: 'measurement', value: { value: 16, unit: 'px' } },
    },
    {
      op: 'setElementStyleDecl',
      elementId: id,
      property: 'gap',
      value: { kind: 'measurement', value: { value: 8, unit: 'px' } },
    },
    {
      op: 'setElementStyleDecl',
      elementId: id,
      property: 'background',
      value: { kind: 'hexColor', value: '#151b26' },
    },
    {
      op: 'setElementStyleDecl',
      elementId: id,
      property: 'borderRadius',
      value: { kind: 'measurement', value: { value: 16, unit: 'px' } },
    },
    {
      op: 'setElementStyleDecl',
      elementId: `${id}_lbl`,
      property: 'color',
      value: { kind: 'hexColor', value: '#f8fafc' },
    },
    {
      op: 'setElementStyleDecl',
      elementId: `${id}_lbl`,
      property: 'fontSize',
      value: { kind: 'measurement', value: { value: 15, unit: 'px' } },
    },
    {
      op: 'setElementStyleDecl',
      elementId: `${id}_lbl`,
      property: 'fontWeight',
      value: { kind: 'raw', value: '600' },
    },
  ];
  return {
    label: isRow ? `Insert ${rowTag}` : `Insert ${stackTag} Card`,
    ops,
  };
}
