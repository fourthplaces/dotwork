// Bounded, theme-reactive `ComponentPreviewProvider` for Paperclip `target html`.
// Uses ONE deterministic serialized SVG foreignObject renderer with a bounded LRU cache
// (never mounts N live Shadow DOMs or GPU contexts per component card).

import type {
  ComponentPreviewFrame,
  ComponentPreviewLease,
  ComponentPreviewProvider,
  ComponentPreviewRequest,
} from '@dotwork/stage-protocol';
import { formatCssRuleText } from './patcher.ts';
import type { HtmlCssOutput, HtmlNode } from './types.ts';

function escapeHtmlAttr(val: string): string {
  return val
    .replace(/&/g, '&amp;')
    .replace(/"/g, '&quot;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
}

function escapeHtmlText(val: string): string {
  return val
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
}

const VOID_TAGS = new Set([
  'area',
  'base',
  'br',
  'col',
  'embed',
  'hr',
  'img',
  'input',
  'link',
  'meta',
  'param',
  'source',
  'track',
  'wbr',
]);

function serializeHtmlNodeToXhtml(node: HtmlNode): string {
  switch (node.kind) {
    case 'text': {
      const txt = escapeHtmlText(node.value);
      if (node.className) {
        return `<span class="${escapeHtmlAttr(node.className)}">${txt}</span>`;
      }
      return txt;
    }
    case 'slotStart':
    case 'slotEnd': {
      return '';
    }
    case 'mountedTarget': {
      return `<div class="${escapeHtmlAttr(node.className)}" style="display:flex;align-items:center;justify-content:center;min-width:88px;min-height:48px;border-radius:8px;background:radial-gradient(circle at 30% 30%, rgba(110,231,183,0.28), rgba(20,24,42,0.92));border:1px solid rgba(255,255,255,0.14);color:#e6f7f2;font-size:10px;font-family:monospace;padding:6px;">${escapeHtmlText(node.componentName)}</div>`;
    }
    case 'element': {
      const tag = /^[a-z][a-z0-9-]*$/i.test(node.tag) ? node.tag.toLowerCase() : 'div';
      const attrs: string[] = [];
      if (node.className) attrs.push(`class="${escapeHtmlAttr(node.className)}"`);
      if (node.attrs) {
        for (const [k, v] of Object.entries(node.attrs)) {
          if (!/^[a-z_:][a-z0-9_.:-]*$/i.test(k)) continue;
          if (k.toLowerCase().startsWith('on')) continue;
          attrs.push(`${k}="${escapeHtmlAttr(v)}"`);
        }
      }
      const attrStr = attrs.length > 0 ? ' ' + attrs.join(' ') : '';
      if (VOID_TAGS.has(tag)) {
        return `<${tag}${attrStr} />`;
      }
      const children = (node.children ?? []).map(serializeHtmlNodeToXhtml).join('');
      return `<${tag}${attrStr}>${children}</${tag}>`;
    }
  }
}

function collectNodeClasses(node: HtmlNode, out: Set<string>): void {
  if ('className' in node && node.className) {
    for (const cls of node.className.split(/\s+/)) {
      if (cls) out.add(cls);
    }
  }
  if (node.kind === 'element' || node.kind === 'mountedTarget') {
    const children = node.children;
    if (children) {
      for (let i = 0; i < children.length; i += 1) {
        collectNodeClasses(children[i]!, out);
      }
    }
  }
}

interface IndexedOutputCss {
  formattedRules: string[];
  globalRuleIndices: number[];
  classToRuleIndices: Map<string, number[]>;
  rootPixelDims: Map<string, { width?: number; height?: number }>;
}

const indexedCssCache = new WeakMap<HtmlCssOutput, IndexedOutputCss>();

function parsePxNumber(raw: string): number | undefined {
  const m = /^(\d+(?:\.\d+)?)px$/i.exec(raw.trim());
  if (!m) return undefined;
  const n = Number(m[1]);
  return Number.isFinite(n) && n > 0 ? n : undefined;
}

function getIndexedOutputCss(output: HtmlCssOutput): IndexedOutputCss {
  const cached = indexedCssCache.get(output);
  if (cached) return cached;

  const rules = output.rules ?? [];
  const formattedRules: string[] = new Array(rules.length);
  const globalRuleIndices: number[] = [];
  const classToRuleIndices = new Map<string, number[]>();
  const rootPixelDims = new Map<string, { width?: number; height?: number }>();

  for (let i = 0; i < rules.length; i += 1) {
    const r = rules[i]!;
    formattedRules[i] = formatCssRuleText(r, false)
      .replace(/<\/style/gi, '<\\/style')
      .replace(/\]\]>/g, ']]]]><![CDATA[>');

    // Strip quoted attribute values so dots inside `[attr="a.b"]` are not treated as class selectors.
    const stripped = r.selector.replace(/"[^"]*"|'[^']*'/g, '');
    const classMatches = stripped.match(/\.([a-zA-Z_-][a-zA-Z0-9_-]*)/g);
    if (!classMatches || classMatches.length === 0) {
      globalRuleIndices.push(i);
      continue;
    }

    const seenInRule = new Set<string>();
    for (let j = 0; j < classMatches.length; j += 1) {
      const cls = classMatches[j]!.slice(1);
      if (seenInRule.has(cls)) continue;
      seenInRule.add(cls);
      let list = classToRuleIndices.get(cls);
      if (!list) {
        list = [];
        classToRuleIndices.set(cls, list);
      }
      list.push(i);
    }

    // Track explicit top-level px dimensions on simple single-class base rules for unframed sizing.
    if (
      !r.media &&
      !r.container &&
      classMatches.length === 1 &&
      stripped.trim() === classMatches[0]
    ) {
      const cls = classMatches[0]!.slice(1);
      for (let d = 0; d < r.declarations.length; d += 1) {
        const [prop, val] = r.declarations[d]!;
        if (prop === 'width' || prop === 'min-width') {
          const px = parsePxNumber(val);
          if (px !== undefined) {
            const cur = rootPixelDims.get(cls) ?? {};
            cur.width = Math.max(cur.width ?? 0, px);
            rootPixelDims.set(cls, cur);
          }
        } else if (prop === 'height' || prop === 'min-height') {
          const px = parsePxNumber(val);
          if (px !== undefined) {
            const cur = rootPixelDims.get(cls) ?? {};
            cur.height = Math.max(cur.height ?? 0, px);
            rootPixelDims.set(cls, cur);
          }
        }
      }
    }
  }

  const indexed: IndexedOutputCss = {
    formattedRules,
    globalRuleIndices,
    classToRuleIndices,
    rootPixelDims,
  };
  indexedCssCache.set(output, indexed);
  return indexed;
}

function buildPrunedRulesCss(output: HtmlCssOutput, usedClasses: Set<string>): string {
  const indexed = getIndexedOutputCss(output);
  const matched = new Set<number>(indexed.globalRuleIndices);
  for (const cls of usedClasses) {
    const indices = indexed.classToRuleIndices.get(cls);
    if (!indices) continue;
    for (let i = 0; i < indices.length; i += 1) {
      matched.add(indices[i]!);
    }
  }
  const sorted = Array.from(matched).sort((a, b) => a - b);
  let out = '';
  for (let i = 0; i < sorted.length; i += 1) {
    const chunk = indexed.formattedRules[sorted[i]!];
    if (chunk) out += `${chunk}\n`;
  }
  return out;
}

export function renderHtmlComponentPreviewSvg(
  output: HtmlCssOutput,
  componentName: string,
  opts: {
    width: number;
    height: number;
    docVariants?: string[];
  },
): string | null {
  const comp = (output.components ?? []).find((c) => c.name === componentName);
  if (!comp) return null;

  const w = Math.max(80, Math.round(opts.width));
  const h = Math.max(48, Math.round(opts.height));
  const isLight = (opts.docVariants ?? []).includes('light');

  const usedClasses = new Set<string>();
  if (comp.rootClass) {
    for (const cls of comp.rootClass.split(/\s+/)) {
      if (cls) usedClasses.add(cls);
    }
  }
  collectNodeClasses(comp.root, usedClasses);

  const rulesCss = buildPrunedRulesCss(output, usedClasses);

  const variantAttr =
    opts.docVariants && opts.docVariants.length > 0
      ? ` data-pc-variant="${escapeHtmlAttr(opts.docVariants.join(' '))}"`
      : '';

  const innerXhtml = serializeHtmlNodeToXhtml(comp.root);
  const bg = isLight ? '#f4f5f7' : '#0f1116';
  const fg = isLight ? '#0f172a' : '#f3f2ed';

  const frame = comp.frame;
  const hasFrame = Boolean(
    frame &&
      Number.isFinite(frame.width) &&
      Number.isFinite(frame.height) &&
      frame.width > 0 &&
      frame.height > 0,
  );

  let svg: string;
  if (hasFrame) {
    // Framed artboard/screen: render at exact @frame dimensions and zoom-to-fit centered without clipping or squishing.
    const fw = Math.max(16, Math.round(frame!.width));
    const fh = Math.max(16, Math.round(frame!.height));
    const pad = Math.min(10, Math.round(Math.min(w, h) * 0.05));
    const availW = Math.max(24, w - pad * 2);
    const availH = Math.max(24, h - pad * 2);
    const fitScale = Math.min(availW / fw, availH / fh, 1);
    const tx = ((w - fw * fitScale) / 2).toFixed(2);
    const ty = ((h - fh * fitScale) / 2).toFixed(2);

    svg = `<svg xmlns="http://www.w3.org/2000/svg"${variantAttr} width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><rect width="${w}" height="${h}" fill="${bg}" /><foreignObject x="0" y="0" width="${fw}" height="${fh}" transform="translate(${tx} ${ty}) scale(${fitScale.toFixed(5)})"><div xmlns="http://www.w3.org/1999/xhtml"${variantAttr} style="width:${fw}px;height:${fh}px;position:relative;overflow:hidden;box-sizing:border-box;color:${fg};font-family:Inter,-apple-system,BlinkMacSystemFont,sans-serif;"><style><![CDATA[*,*::before,*::after{box-sizing:border-box;} ${rulesCss}]]></style>${innerXhtml}</div></foreignObject></svg>`;
  } else {
    // Unframed reusable component: respect any declared root pixel dimensions so modals/panels never squish,
    // while keeping small atoms (buttons, badges, inputs) crisp and legible.
    const indexed = getIndexedOutputCss(output);
    let declaredW = 0;
    let declaredH = 0;
    const rootClasses = (comp.rootClass || ('className' in comp.root ? comp.root.className : '') || '').split(/\s+/);
    for (const cls of rootClasses) {
      const dims = indexed.rootPixelDims.get(cls);
      if (dims?.width) declaredW = Math.max(declaredW, dims.width);
      if (dims?.height) declaredH = Math.max(declaredH, dims.height);
    }

    const baseScale = Math.max(
      1.15,
      declaredW > 0 ? (declaredW + 48) / w : 0,
      declaredH > 0 ? (declaredH + 48) / h : 0,
    );
    const virtualW = Math.round(w * baseScale);
    const virtualH = Math.round(h * baseScale);
    const scale = (w / virtualW).toFixed(5);

    svg = `<svg xmlns="http://www.w3.org/2000/svg"${variantAttr} width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><rect width="${w}" height="${h}" fill="${bg}" /><foreignObject x="0" y="0" width="${virtualW}" height="${virtualH}" transform="scale(${scale})"><div xmlns="http://www.w3.org/1999/xhtml"${variantAttr} style="width:${virtualW}px;height:${virtualH}px;display:flex;align-items:center;justify-content:center;padding:18px;box-sizing:border-box;overflow:hidden;background:${bg};color:${fg};font-family:Inter,-apple-system,BlinkMacSystemFont,sans-serif;"><style><![CDATA[*,*::before,*::after{box-sizing:border-box;} ${rulesCss}]]></style><div style="display:flex;align-items:center;justify-content:center;width:100%;pointer-events:none;">${innerXhtml}</div></div></foreignObject></svg>`;
  }

  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

export interface HtmlPreviewProviderOptions {
  /** Async resolver returning the compiled `HtmlCssOutput` for a given `.pc` file path. */
  resolveOutput?: (file: string) => Promise<HtmlCssOutput | null> | HtmlCssOutput | null;
  /** Maximum cached preview frames (default: 160). */
  maxCacheEntries?: number;
}

export function createHtmlPreviewProvider(
  options?: HtmlPreviewProviderOptions,
): ComponentPreviewProvider {
  const maxCache = Math.max(8, options?.maxCacheEntries ?? 160);
  const frameCache = new Map<string, ComponentPreviewFrame>();
  const outputCache = new Map<string, HtmlCssOutput>();
  const inflightOutputs = new Map<string, Promise<HtmlCssOutput | null>>();
  let disposed = false;

  const cacheSet = (key: string, frame: ComponentPreviewFrame) => {
    if (frameCache.has(key)) frameCache.delete(key);
    frameCache.set(key, frame);
    while (frameCache.size > maxCache) {
      const oldest = frameCache.keys().next().value;
      if (oldest !== undefined) frameCache.delete(oldest);
      else break;
    }
  };

  const resolveOutputCached = async (
    file: string,
    compiledRevision: number,
  ): Promise<HtmlCssOutput | null> => {
    if (!options?.resolveOutput) return null;
    const outKey = `${file}::${compiledRevision}`;
    const hit = outputCache.get(outKey);
    if (hit) return hit;

    let pending = inflightOutputs.get(outKey);
    if (!pending) {
      pending = Promise.resolve(options.resolveOutput(file))
        .then((res) => {
          inflightOutputs.delete(outKey);
          if (res && !disposed) {
            if (outputCache.has(outKey)) outputCache.delete(outKey);
            outputCache.set(outKey, res);
            while (outputCache.size > 32) {
              const oldest = outputCache.keys().next().value;
              if (oldest !== undefined) outputCache.delete(oldest);
              else break;
            }
          }
          return res ?? null;
        })
        .catch(() => {
          inflightOutputs.delete(outKey);
          return null;
        });
      inflightOutputs.set(outKey, pending);
    }
    return pending;
  };

  const renderForRequest = async (
    req: ComponentPreviewRequest,
    isCancelled: () => boolean,
    onFrame: (frame: ComponentPreviewFrame) => void,
  ) => {
    const key = `${req.file}::${req.name}::${req.compiledRevision}::${req.environmentKey}::${req.width}x${req.height}`;
    const cached = frameCache.get(key);
    if (cached) {
      if (!isCancelled()) onFrame(cached);
      return;
    }
    const output = await resolveOutputCached(req.file, req.compiledRevision);
    if (disposed || isCancelled() || !output) return;
    const docVariants = req.environmentKey
      .split(/[\s,:]+/)
      .filter((tok) => tok && tok !== 'dark' && tok !== 'default');
    const dataUrl = renderHtmlComponentPreviewSvg(output, req.name, {
      width: req.width,
      height: req.height,
      docVariants,
    });
    if (!dataUrl || disposed || isCancelled()) return;
    const frame: ComponentPreviewFrame = {
      dataUrl,
      width: req.width,
      height: req.height,
      format: 'svg',
      revision: req.compiledRevision,
      environmentKey: req.environmentKey,
    };
    cacheSet(key, frame);
    onFrame(frame);
  };

  return {
    acquire(req, onFrame): ComponentPreviewLease {
      let released = false;
      let generation = 0;
      const run = (r: ComponentPreviewRequest) => {
        const gen = ++generation;
        void renderForRequest(r, () => released || gen !== generation, onFrame);
      };
      run(req);
      return {
        update(next) {
          if (released) return;
          run(next);
        },
        release() {
          released = true;
          generation += 1;
        },
      };
    },
    dispose() {
      disposed = true;
      frameCache.clear();
      outputCache.clear();
      inflightOutputs.clear();
    },
  };
}
