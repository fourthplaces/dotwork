import type { SlotHandle } from "./targets.ts";

const SVG_NS = "http://www.w3.org/2000/svg";

// ---------------------------------------------------------------------------
// 1. Template Caching & O(1) Compile-Time Pointer Walks (ZERO querySelector)
// ---------------------------------------------------------------------------

/**
 * Compile a static HTML/SVG fragment into a reusable `<template>` cloner.
 * When `isSvg` is true, parses inside `<svg xmlns="http://www.w3.org/2000/svg">`
 * so both `<svg>` roots and `<g>`/`<path>`/`<circle>` fragments are true `SVGElement`s.
 */
export function tpl(html: string, isSvg = false): () => Element {
  let cached: Node | null = null;
  return () => {
    if (!cached) {
      const t = document.createElement("template");
      if (isSvg) {
        const trimmed = html.trimStart();
        if (trimmed.startsWith("<svg")) {
          t.innerHTML = trimmed;
          cached = t.content.firstChild;
        } else {
          t.innerHTML = `<svg xmlns="${SVG_NS}">${html}</svg>`;
          cached = t.content.firstChild?.firstChild ?? null;
        }
      } else {
        t.innerHTML = html;
        cached = t.content.firstChild;
      }
    }
    return cached!.cloneNode(true) as Element;
  };
}

/**
 * Compile a static HTML fragment (0..N sibling nodes) into a reusable `<template>` fragment cloner,
 * used for `insert <slot> { ... }` projection inside unified `MountedTarget` widgets.
 */
export function tplFrag(html: string): () => DocumentFragment {
  let cached: DocumentFragment | null = null;
  return () => {
    if (!cached) {
      const t = document.createElement("template");
      t.innerHTML = html;
      cached = t.content;
    }
    return cached.cloneNode(true) as DocumentFragment;
  };
}

export function first(node: Node): Node | null {
  return node.firstChild;
}

export function next(node: Node | null, count = 1): Node | null {
  let cur = node;
  for (let i = 0; i < count && cur; i++) {
    cur = cur.nextSibling;
  }
  return cur;
}

// ---------------------------------------------------------------------------
// 2. Sink Sanitizer & Fault Boundary
// ---------------------------------------------------------------------------

export type UrlDestination = "any" | "navigation" | "image" | "bundledAsset";

const SAFE_DATA_IMG_RE = /^data:image\/(png|jpe?g|webp|gif|avif);base64,[a-z0-9+/=\s]+$/i;
const SAFE_HTTP_RE = /^https?:/i;
const SAFE_NAV_SCHEME_RE = /^(https?:|mailto:|tel:|\/(?![/\\])|#|\.\.?\/)/i;
const SAFE_REL_PATH_RE = /^(\/(?![/\\])|\.\.?\/)/;

export function safeUrl(raw: unknown, destination: UrlDestination = "any"): string {
  if (raw == null) return "about:blank";
  // Strip ASCII control characters & leading/trailing whitespace to block obfuscated schemes
  const cleaned = String(raw).replace(/[\u0000-\u001F\u007F]+/g, "").trim();
  if (!cleaned || /^(?:\/\/|\/\\|\\)/.test(cleaned)) return "about:blank";

  const isDataImg = SAFE_DATA_IMG_RE.test(cleaned);
  const isHttp = SAFE_HTTP_RE.test(cleaned);
  const colonIdx = cleaned.indexOf(":");
  const slashIdx = cleaned.indexOf("/");
  const isPlainRelative = colonIdx === -1 || (slashIdx !== -1 && slashIdx < colonIdx);

  if (destination === "navigation") {
    if (SAFE_NAV_SCHEME_RE.test(cleaned) || isPlainRelative) return cleaned;
    return "about:blank";
  }
  if (destination === "image") {
    if (isHttp || isDataImg || SAFE_REL_PATH_RE.test(cleaned) || isPlainRelative) return cleaned;
    return "about:blank";
  }
  if (destination === "bundledAsset") {
    if (isDataImg || SAFE_REL_PATH_RE.test(cleaned) || isPlainRelative) return cleaned;
    return "about:blank";
  }

  // Default "any" (backwards-compatible superset of navigation + image, still blocking //, /\, \, javascript:, data:text/html, svg)
  if (SAFE_NAV_SCHEME_RE.test(cleaned) || isDataImg || isPlainRelative) {
    return cleaned;
  }
  return "about:blank";
}

export function faultBoundary<T>(
  slot: SlotHandle,
  mountFn: () => T,
  onError?: (err: unknown) => void,
): T | null {
  try {
    return mountFn();
  } catch (err) {
    onError?.(err);
    slot.clearRaw();
    const box = document.createElement("div");
    box.setAttribute("role", "alert");
    box.setAttribute("data-pc-fault", "true");
    box.textContent = err instanceof Error ? err.message : String(err);
    slot.insertBeforeEnd(box);
    return null;
  }
}

// ---------------------------------------------------------------------------
// 3. Comment-Anchor Slot with Lazy `.pc` Default Fallback Restoration
// ---------------------------------------------------------------------------

export function createSlot(
  start: Comment,
  end: Comment,
  hasFallback = true,
  soleChild = false,
): SlotHandle {
  let fallbackNodes: Node[] | null = null;
  let capturedFallback = !hasFallback;
  let showingFallback = hasFallback;
  let ownedText: Text | null = null;

  function captureFallbackIfNeeded() {
    if (capturedFallback) return;
    capturedFallback = true;
    const nodes: Node[] = [];
    let cur = start.nextSibling;
    while (cur && cur !== end) {
      const nxt = cur.nextSibling;
      cur.parentNode?.removeChild(cur);
      nodes.push(cur);
      cur = nxt;
    }
    if (nodes.length > 0) {
      fallbackNodes = nodes;
    }
  }

  function removeBetween() {
    let cur = start.nextSibling;
    while (cur && cur !== end) {
      const nxt = cur.nextSibling;
      cur.parentNode?.removeChild(cur);
      cur = nxt;
    }
    ownedText = null;
  }

  function restoreFallback() {
    removeBetween();
    if (fallbackNodes && end.parentNode) {
      for (let i = 0; i < fallbackNodes.length; i++) {
        end.parentNode.insertBefore(fallbackNodes[i], end);
      }
    }
    showingFallback = true;
  }

  function clearRaw() {
    captureFallbackIfNeeded();
    removeBetween();
    showingFallback = false;
  }

  function clear() {
    if (showingFallback) return;
    restoreFallback();
  }

  function set(value: unknown) {
    if (value === undefined || value === null || value === false) {
      clear();
      return;
    }
    captureFallbackIfNeeded();
    if (typeof value === "string" || typeof value === "number") {
      const str = String(value);
      if (ownedText && ownedText.parentNode === end.parentNode) {
        if (ownedText.data !== str) ownedText.data = str;
      } else {
        removeBetween();
        ownedText = document.createTextNode(str);
        end.parentNode?.insertBefore(ownedText, end);
      }
      showingFallback = false;
      return;
    }
    removeBetween();
    if (Array.isArray(value)) {
      for (const n of value) {
        if (n instanceof Node) end.parentNode?.insertBefore(n, end);
        else if (n != null) end.parentNode?.insertBefore(document.createTextNode(String(n)), end);
      }
    } else if (typeof Node !== "undefined" && value instanceof Node) {
      end.parentNode?.insertBefore(value, end);
    } else {
      ownedText = document.createTextNode(String(value));
      end.parentNode?.insertBefore(ownedText, end);
    }
    showingFallback = false;
  }

  function insertBeforeEnd(node: Node) {
    captureFallbackIfNeeded();
    showingFallback = false;
    end.parentNode?.insertBefore(node, end);
  }

  function destroy() {
    removeBetween();
    fallbackNodes = null;
  }

  return {
    start,
    end,
    soleChild,
    get parent() {
      return end.parentNode;
    },
    set,
    clear,
    clearRaw,
    insertBeforeEnd,
    destroy,
  };
}
