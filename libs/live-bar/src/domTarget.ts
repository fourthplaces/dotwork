import {
  parsePcSourceId,
  type LiveEngineSubLayerHit,
  type LiveHitTarget,
  type PcSourceMap,
  type PcSourceMapEntry,
  type PcSourceSpan,
} from '@dotwork/stage-protocol';

export type { LiveEngineSubLayerHit, LiveHitTarget, PcSourceMap, PcSourceMapEntry, PcSourceSpan };

export interface LiveDomBreadcrumb {
  label: string;
  pcId?: string;
  file?: string;
  nodeId?: string;
  componentName?: string;
  elementName?: string;
  srcHint?: string;
  lineRange?: string;
  element: Element;
}

export interface LiveDomHit {
  element: Element;
  rect: { x: number; y: number; width: number; height: number };
  label: string;
  badge: string;
  isPaperclip: boolean;
  pcId?: string;
  instId?: string;
  layerId?: string;
  layerLabel?: string;
  engineKind?: string;
  file?: string;
  nodeId?: string;
  componentName?: string;
  elementName?: string;
  instancePath?: string;
  srcHint?: string;
  lineRange?: string;
  expression?: string;
  tokens?: string[];
  variants?: string[];
  callerSummary?: string;
  tagName: string;
  textPreview?: string;
  visibleInstances: number;
  repoReuseCount: number;
  breadcrumbs: LiveDomBreadcrumb[];
}

type ElementWithEngineHitTest = Element & {
  __dotworkHitTest?: (clientX: number, clientY: number) => LiveEngineSubLayerHit | null;
};

/** Project a DOM hit into the universal cross-target `LiveHitTarget` wire contract. */
export function toLiveHitTarget(hit: LiveDomHit): LiveHitTarget {
  return {
    pcId: hit.pcId,
    instId: hit.instId,
    layerId: hit.layerId,
    layerLabel: hit.layerLabel,
    engineKind: hit.engineKind,
    rect: hit.rect,
    fallback: !hit.pcId
      ? {
          label: hit.label,
          src: hit.srcHint,
          tagName: hit.tagName,
          textPreview: hit.textPreview,
        }
      : undefined,
  };
}

function cleanTextPreview(el: Element): string | undefined {
  const txt = (el.textContent ?? '').replace(/\s+/g, ' ').trim();
  if (!txt) return undefined;
  return txt.length > 64 ? `${txt.slice(0, 61)}…` : txt;
}

function formatLineRange(entry: PcSourceMapEntry): string {
  const { startLine, endLine } = entry.span;
  return endLine > startLine
    ? `${entry.file}:${startLine}-${endLine}`
    : `${entry.file}:${startLine}`;
}

export function buildHitForElement(
  el: Element,
  sourceMap: PcSourceMap | null = null,
  pointer?: { clientX: number; clientY: number },
): LiveDomHit {
  const r = el.getBoundingClientRect();
  const breadcrumbs: LiveDomBreadcrumb[] = [];
  const seenLabels = new Set<string>();

  let primaryPcId: string | undefined;
  let primaryInstId: string | undefined;
  let primaryEntry: PcSourceMapEntry | undefined;
  let callerEntry: PcSourceMapEntry | undefined;
  let primarySrcHint: string | undefined;
  let engineHit: LiveEngineSubLayerHit | null = null;
  let engineKindAttr: string | undefined;

  let cur: Element | null = el;
  while (cur && cur !== document.documentElement && breadcrumbs.length < 6) {
    const pcIdRaw = cur.getAttribute('data-pc-id');
    const pcInstRaw = cur.getAttribute('data-pc-inst');
    const dwSrc = cur.getAttribute('data-dw-src') ?? undefined;
    if (!engineKindAttr) {
      engineKindAttr = cur.getAttribute('data-dw-engine') ?? undefined;
    }
    if (!engineHit) {
      const resolver = (cur as ElementWithEngineHitTest).__dotworkHitTest;
      if (typeof resolver === 'function' && pointer) {
        try {
          engineHit = resolver(pointer.clientX, pointer.clientY);
        } catch {
          engineHit = null;
        }
      } else {
        const layerAttr = cur.getAttribute('data-pc-layer');
        if (layerAttr) {
          const lr = cur.getBoundingClientRect();
          engineHit = {
            layerId: layerAttr,
            label: cur.getAttribute('data-pc-layer-label') ?? layerAttr,
            engineKind: engineKindAttr,
            rect: { x: lr.left, y: lr.top, width: lr.width, height: lr.height },
          };
        }
      }
    }

    if (pcIdRaw) {
      const entry = sourceMap?.nodes[pcIdRaw];
      if (!primaryPcId) {
        primaryPcId = pcIdRaw;
        primaryEntry = entry;
      }
      if (!primaryInstId && pcInstRaw) {
        primaryInstId = pcInstRaw;
        callerEntry = sourceMap?.nodes[pcInstRaw];
      }

      if (entry) {
        // Only surface semantic layers in breadcrumbs (skip bare unnamed `div` wrappers unless it's the clicked leaf).
        if (entry.isMeaningfulLayer || cur === el) {
          const dedupeKey = `${entry.id}:${entry.layerName}`;
          if (!seenLabels.has(dedupeKey)) {
            seenLabels.add(dedupeKey);
            breadcrumbs.push({
              label: entry.layerName,
              pcId: entry.id,
              file: entry.file,
              nodeId: entry.nodeId,
              componentName: entry.component,
              elementName: entry.rawName ?? entry.layerName,
              lineRange: formatLineRange(entry),
              element: cur,
            });
          }
        }
      } else {
        const parsed = parsePcSourceId(pcIdRaw);
        breadcrumbs.push({
          label: cur.tagName.toLowerCase(),
          pcId: pcIdRaw,
          file: parsed.file,
          nodeId: parsed.nodeId,
          element: cur,
        });
      }
    } else if (dwSrc) {
      if (!primarySrcHint) primarySrcHint = dwSrc;
      const fileStem = (dwSrc.split('/').pop() ?? dwSrc).replace(/\.[jt]sx?:\d+$/, '');
      if (cur === el || breadcrumbs.length === 0) {
        breadcrumbs.push({
          label: fileStem || cur.tagName.toLowerCase(),
          srcHint: dwSrc,
          lineRange: dwSrc,
          element: cur,
        });
      }
    } else if (cur === el && !pcIdRaw && !dwSrc) {
      breadcrumbs.push({
        label: cur.tagName.toLowerCase(),
        element: cur,
      });
    }
    cur = cur.parentElement;
  }

  const parsedFallback = parsePcSourceId(primaryPcId ?? null);
  const primaryFile = primaryEntry?.file ?? parsedFallback.file;
  const primaryNodeId = primaryEntry?.nodeId ?? parsedFallback.nodeId;
  const primaryComp = primaryEntry?.component;
  const isPaperclip = Boolean(primaryPcId);

  let visibleInstances = 1;
  if (primaryPcId) {
    try {
      visibleInstances = document.querySelectorAll(
        `[data-pc-id="${CSS.escape(primaryPcId)}"]`,
      ).length;
    } catch {
      visibleInstances = 1;
    }
  }
  const repoReuseCount =
    primaryEntry && sourceMap?.componentReuseCounts
      ? (sourceMap.componentReuseCounts[`${primaryEntry.file}#${primaryEntry.component}`] ?? 0)
      : 0;

  const lineRange = primaryEntry
    ? formatLineRange(primaryEntry)
    : primarySrcHint;
  const callerSummary = callerEntry
    ? `${callerEntry.component} (${callerEntry.file}:${callerEntry.span.startLine})`
    : undefined;

  const resolvedRect = engineHit
    ? engineHit.rect
    : { x: r.left, y: r.top, width: r.width, height: r.height };
  const resolvedEngineKind = engineHit?.engineKind ?? engineKindAttr;

  const leafLabel = engineHit?.label ?? primaryEntry?.layerName ?? primaryComp ?? el.tagName.toLowerCase();
  let badge = leafLabel;
  if (engineHit) {
    const hostName = primaryEntry?.layerName ?? primaryComp;
    badge = hostName && hostName !== engineHit.label
      ? `${engineHit.label} · ${hostName}`
      : engineHit.label;
  } else if (primaryEntry) {
    if (primaryEntry.layerName !== primaryEntry.component) {
      badge = `${primaryEntry.layerName} · ${primaryEntry.component}`;
    } else {
      badge = primaryEntry.layerName;
    }
  } else if (primarySrcHint) {
    const fileStem = (primarySrcHint.split('/').pop() ?? primarySrcHint).replace(/\.[jt]sx?:\d+$/, '');
    badge = fileStem || el.tagName.toLowerCase();
  } else {
    badge = el.tagName.toLowerCase();
  }

  return {
    element: el,
    rect: resolvedRect,
    label: leafLabel,
    badge,
    isPaperclip,
    pcId: primaryPcId,
    instId: primaryInstId,
    layerId: engineHit?.layerId,
    layerLabel: engineHit?.label,
    engineKind: resolvedEngineKind,
    file: primaryFile,
    nodeId: primaryNodeId,
    componentName: primaryComp,
    elementName: primaryEntry?.layerName,
    instancePath: primaryInstId,
    srcHint: primarySrcHint,
    lineRange,
    expression: primaryEntry?.expression,
    tokens: primaryEntry?.tokens,
    variants: primaryEntry?.variants,
    callerSummary,
    tagName: el.tagName.toLowerCase(),
    textPreview: cleanTextPreview(el),
    visibleInstances,
    repoReuseCount,
    breadcrumbs,
  };
}

export function inspectElementAtPoint(
  clientX: number,
  clientY: number,
  barHost: Element | null,
  sourceMap: PcSourceMap | null = null,
): LiveDomHit | null {
  const stack = document.elementsFromPoint(clientX, clientY);
  for (const el of stack) {
    if (!el || el === barHost || el === document.documentElement || el === document.body) {
      continue;
    }
    if (barHost && barHost.contains(el)) continue;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) continue;
    return buildHitForElement(el, sourceMap, { clientX, clientY });
  }
  return null;
}

const FLIGHT_STYLE_ATTR = 'data-dw-flight';

/**
 * Layer-1 transient in-flight CSS override (< 5 ms visual feedback).
 * Cleared cleanly on the exact frame Vite/Webpack HMR settles `draftSha`, or on Compare/Discard.
 */
export function applyFlightCssPatch(draftSha: string, cssByFile: Record<string, string>): void {
  const combined = Object.entries(cssByFile)
    .map(([file, css]) => `/* flight:${file} */\n${css}`)
    .join('\n\n');
  if (!combined.trim()) return;
  let styleEl = document.head.querySelector(`style[${FLIGHT_STYLE_ATTR}]`) as HTMLStyleElement | null;
  if (!styleEl) {
    styleEl = document.createElement('style');
    document.head.appendChild(styleEl);
  }
  styleEl.setAttribute(FLIGHT_STYLE_ATTR, draftSha);
  styleEl.textContent = combined;
}

export function clearFlightCssPatch(): void {
  const existing = document.head.querySelector(`style[${FLIGHT_STYLE_ATTR}]`);
  existing?.remove();
}

export function isEditableElement(el: Element | null): boolean {
  if (!el) return false;
  const tag = el.tagName.toLowerCase();
  if (tag === 'input' || tag === 'textarea' || tag === 'select') return true;
  return (el as HTMLElement).isContentEditable === true;
}
