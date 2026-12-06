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
    case 'slotPlaceholder': {
      const inner = (node.fallback ?? []).map(serializeHtmlNodeToXhtml).join('');
      if (inner) return inner;
      return `<span style="display:inline-flex;align-items:center;padding:2px 6px;border-radius:4px;border:1px dashed rgba(52,211,153,0.55);color:#34d399;font-size:10px;font-family:monospace;">${escapeHtmlText(node.name)}</span>`;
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

  const rulesCss = (output.rules ?? [])
    .map((r) => formatCssRuleText(r, false))
    .join('\n')
    .replace(/<\/style/gi, '<\\/style');

  const variantAttr =
    opts.docVariants && opts.docVariants.length > 0
      ? ` data-pc-variant="${escapeHtmlAttr(opts.docVariants.join(' '))}"`
      : '';

  const innerXhtml = serializeHtmlNodeToXhtml(comp.root);
  // Render inside a slightly larger virtual stage and scale down so full cards fit cleanly inside the 200x76 preview well.
  const virtualW = Math.round(w * 1.45);
  const virtualH = Math.round(h * 1.45);
  const scale = (w / virtualW).toFixed(4);
  const bg = isLight ? '#f4f5f7' : '#0f1116';
  const fg = isLight ? '#0f172a' : '#f3f2ed';

  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><foreignObject x="0" y="0" width="${virtualW}" height="${virtualH}" transform="scale(${scale})"><div xmlns="http://www.w3.org/1999/xhtml"${variantAttr} style="width:${virtualW}px;height:${virtualH}px;display:flex;align-items:center;justify-content:center;padding:10px;box-sizing:border-box;overflow:hidden;background:${bg};color:${fg};font-family:Inter,-apple-system,BlinkMacSystemFont,sans-serif;"><style><![CDATA[*,*::before,*::after{box-sizing:border-box;} ${rulesCss}]]></style><div style="max-width:100%;max-height:100%;pointer-events:none;">${innerXhtml}</div></div></foreignObject></svg>`;

  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

export interface HtmlPreviewProviderOptions {
  /** Async resolver returning the compiled `HtmlCssOutput` for a given `.pc` file path. */
  resolveOutput?: (file: string) => Promise<HtmlCssOutput | null> | HtmlCssOutput | null;
  /** Maximum cached preview frames (default: 64). */
  maxCacheEntries?: number;
}

export function createHtmlPreviewProvider(
  options?: HtmlPreviewProviderOptions,
): ComponentPreviewProvider {
  const maxCache = Math.max(8, options?.maxCacheEntries ?? 64);
  const frameCache = new Map<string, ComponentPreviewFrame>();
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
    const output = await options?.resolveOutput?.(req.file);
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
    },
  };
}
