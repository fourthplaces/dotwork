// libs/stage-protocol/src/canvasBridge.ts
var CANVAS_BRIDGE_CHANNEL = "dotwork.canvas-bridge/v1";
function createCanvasBridgeEnvelope(sessionId, revision, message, token) {
  return token ? { channel: CANVAS_BRIDGE_CHANNEL, sessionId, revision, token, message } : { channel: CANVAS_BRIDGE_CHANNEL, sessionId, revision, message };
}
function isStudioToSurfaceMessage(value) {
  if (!value || typeof value !== "object") return false;
  const m = value;
  switch (m.type) {
    case "handshake":
      return (m.mode === "design" || m.mode === "preview") && typeof m.paused === "boolean";
    case "setMode":
      return m.mode === "design" || m.mode === "preview";
    case "setPaused":
      return typeof m.paused === "boolean";
    case "patchVars":
      return typeof m.vars === "object" && m.vars !== null && !Array.isArray(m.vars);
    case "patchNodeOverrides":
      return typeof m.nodeId === "string" && m.nodeId.length > 0 && typeof m.overrides === "object" && m.overrides !== null && !Array.isArray(m.overrides);
    case "selectNode":
      return m.nodeId === null || typeof m.nodeId === "string";
    case "applyPayload":
      return typeof m.revision === "number";
    case "setVariants":
      return typeof m.variants === "object" && m.variants !== null && !Array.isArray(m.variants);
    case "reset":
      return true;
    case "hitTest":
      return typeof m.requestId === "number" && typeof m.surfaceId === "string" && typeof m.x === "number" && typeof m.y === "number" && (m.intent === "hover" || m.intent === "select" || m.intent === "deep-select") && (m.deep === void 0 || typeof m.deep === "boolean");
    default:
      return false;
  }
}
function isCanvasBridgeEnvelope(value, expectedSessionId, expectedToken) {
  if (!value || typeof value !== "object") return false;
  const obj = value;
  if (obj.channel !== CANVAS_BRIDGE_CHANNEL) return false;
  if (typeof obj.sessionId !== "string" || !obj.sessionId) return false;
  if (expectedSessionId !== void 0 && obj.sessionId !== expectedSessionId) return false;
  if (expectedToken !== void 0 && obj.token !== expectedToken) return false;
  if (typeof obj.revision !== "number") return false;
  if (!obj.message || typeof obj.message !== "object") return false;
  return typeof obj.message.type === "string";
}

// libs/stage-protocol/src/gpuBudget.ts
function createGpuBudgetManager(opts) {
  let maxActive = Math.max(1, Math.floor(opts?.maxActiveContexts ?? 6));
  const entries = /* @__PURE__ */ new Map();
  let seq = 0;
  const computeUsage = () => {
    let dedicated = 0;
    const sharedEngines = /* @__PURE__ */ new Set();
    let frozenCount = 0;
    for (const e of entries.values()) {
      if (e.frozen) {
        frozenCount += 1;
        continue;
      }
      if (e.sharedPool) {
        sharedEngines.add(e.targetId);
      } else {
        dedicated += 1;
      }
    }
    return {
      activeContexts: dedicated + sharedEngines.size,
      sharedPoolEngines: sharedEngines.size,
      frozenCount
    };
  };
  const enforceBudget = async (protectId) => {
    while (computeUsage().activeContexts > maxActive) {
      let victim = null;
      for (const e of entries.values()) {
        if (e.frozen || e.sharedPool || e.id === protectId) continue;
        if (!victim) {
          victim = e;
          continue;
        }
        if (e.visible !== victim.visible) {
          if (!e.visible) victim = e;
          continue;
        }
        if (e.priority !== victim.priority) {
          if (e.priority < victim.priority) victim = e;
          continue;
        }
        if (e.lastUsedSeq < victim.lastUsedSeq) {
          victim = e;
        }
      }
      if (!victim) break;
      await freezeEntry(victim);
    }
  };
  const freezeEntry = async (entry) => {
    if (entry.frozen) return entry.frozenPoster;
    entry.frozen = true;
    try {
      const poster = await entry.onFreeze();
      entry.frozenPoster = poster ?? entry.frozenPoster;
    } catch {
    }
    return entry.frozenPoster;
  };
  const thawEntry = async (entry) => {
    entry.lastUsedSeq = ++seq;
    if (!entry.frozen) {
      await enforceBudget(entry.id);
      return;
    }
    entry.frozen = false;
    await enforceBudget(entry.id);
    try {
      await entry.onThaw();
    } catch {
      entry.frozen = true;
    }
  };
  return {
    get maxActiveContexts() {
      return maxActive;
    },
    register(entry) {
      const internal = {
        ...entry,
        frozen: false,
        frozenPoster: null,
        lastUsedSeq: ++seq,
        priority: entry.priority ?? 10,
        visible: entry.visible ?? true
      };
      entries.set(entry.id, internal);
      if (computeUsage().activeContexts > maxActive) {
        void enforceBudget(entry.id);
      }
      return () => {
        entries.delete(entry.id);
      };
    },
    async touch(id, update) {
      const entry = entries.get(id);
      if (!entry) return;
      if (update?.priority !== void 0) entry.priority = update.priority;
      if (update?.visible !== void 0) entry.visible = update.visible;
      entry.lastUsedSeq = ++seq;
      if (entry.visible && entry.frozen) {
        await thawEntry(entry);
      } else {
        await enforceBudget(id);
      }
    },
    async markVisible(id, visible) {
      const entry = entries.get(id);
      if (!entry) return;
      entry.visible = visible;
      if (visible) {
        await thawEntry(entry);
      } else {
        await enforceBudget();
      }
    },
    async freeze(id) {
      const entry = entries.get(id);
      if (!entry) return null;
      return freezeEntry(entry);
    },
    async thaw(id) {
      const entry = entries.get(id);
      if (!entry) return;
      await thawEntry(entry);
    },
    isFrozen(id) {
      return entries.get(id)?.frozen ?? false;
    },
    getFrozenPoster(id) {
      return entries.get(id)?.frozenPoster ?? null;
    },
    getStats() {
      const usage = computeUsage();
      return {
        maxActiveContexts: maxActive,
        activeContexts: usage.activeContexts,
        sharedPoolEngines: usage.sharedPoolEngines,
        frozenCount: usage.frozenCount,
        totalRegistered: entries.size
      };
    },
    async setMaxActiveContexts(limit) {
      maxActive = Math.max(1, Math.floor(limit));
      await enforceBudget();
    },
    reset() {
      entries.clear();
      seq = 0;
    }
  };
}
var globalGpuBudget = createGpuBudgetManager({ maxActiveContexts: 6 });

// libs/code-runtime/src/domCanvasBridge.ts
var PC_NODE_SELECTOR = "[data-pc-inst], [data-pc-virt-id], [data-pc-id]";
function resolveValidOrigin(raw) {
  if (!raw || raw === "*") return null;
  try {
    const parsed = new URL(raw);
    return parsed.origin && parsed.origin !== "null" ? parsed.origin : null;
  } catch {
    return null;
  }
}
function isEditableTarget(target) {
  if (!target || typeof target !== "object") return false;
  const el = target;
  const tag = typeof el.tagName === "string" ? el.tagName.toUpperCase() : "";
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || el.isContentEditable === true;
}
function round2(n) {
  return Math.round(n * 100) / 100;
}
function measureElementBounds(el) {
  const direct = el.getBoundingClientRect();
  if (direct.width > 0 || direct.height > 0) {
    return {
      x: round2(direct.left),
      y: round2(direct.top),
      width: round2(direct.width),
      height: round2(direct.height)
    };
  }
  let isContents = false;
  if (typeof window !== "undefined" && typeof window.getComputedStyle === "function") {
    try {
      isContents = window.getComputedStyle(el).display === "contents";
    } catch {
      isContents = false;
    }
  }
  if (!isContents && el.style?.display === "contents") {
    isContents = true;
  }
  if (!isContents) return null;
  let minX = Number.POSITIVE_INFINITY;
  let minY = Number.POSITIVE_INFINITY;
  let maxX = Number.NEGATIVE_INFINITY;
  let maxY = Number.NEGATIVE_INFINITY;
  const stack = Array.from(el.children);
  while (stack.length > 0) {
    const child = stack.pop();
    const r = child.getBoundingClientRect();
    if (r.width > 0 || r.height > 0) {
      if (r.left < minX) minX = r.left;
      if (r.top < minY) minY = r.top;
      if (r.right > maxX) maxX = r.right;
      if (r.bottom > maxY) maxY = r.bottom;
    } else if (child.children.length > 0) {
      for (let i = 0; i < child.children.length; i += 1) {
        stack.push(child.children[i]);
      }
    }
  }
  if (!Number.isFinite(minX) || !Number.isFinite(minY) || maxX <= minX || maxY <= minY) {
    return null;
  }
  return {
    x: round2(minX),
    y: round2(minY),
    width: round2(maxX - minX),
    height: round2(maxY - minY)
  };
}
function getPcElementIdentity(el) {
  const inst = el.getAttribute("data-pc-inst");
  const virtId = el.getAttribute("data-pc-virt-id");
  const id = el.getAttribute("data-pc-id");
  const runtimeId = inst || virtId || id;
  if (!runtimeId) return null;
  let sourceFile = el.getAttribute("data-pc-source-file") || void 0;
  let sourceId = el.getAttribute("data-pc-source-id") || runtimeId;
  if (inst && inst.includes("#")) {
    const hashIdx = inst.lastIndexOf("#");
    if (!sourceFile) sourceFile = inst.slice(0, hashIdx) || void 0;
    if (!el.getAttribute("data-pc-source-id")) {
      sourceId = inst.slice(hashIdx + 1) || inst;
    }
  }
  const externalName = el.getAttribute("data-pc-external") || void 0;
  const slotName = el.getAttribute("data-pc-slot") || void 0;
  const trapsFocus = el.getAttribute("data-pc-traps-focus") === "true";
  return {
    runtimeId,
    sourceId,
    sourceFile,
    externalName,
    slotName,
    trapsFocus
  };
}
function parseRevealAttribute(raw) {
  if (!raw) return null;
  const eq = raw.indexOf("=");
  if (eq <= 0) return null;
  const prop = raw.slice(0, eq).trim();
  const valRaw = raw.slice(eq + 1).trim();
  if (!prop) return null;
  try {
    return [prop, JSON.parse(valRaw)];
  } catch {
    return [prop, valRaw];
  }
}
function normalizeSelectedNodeId(raw) {
  let id = raw.trim();
  const hashIdx = id.lastIndexOf("#");
  if (hashIdx >= 0) id = id.slice(hashIdx + 1);
  const colonIdx = id.lastIndexOf("::");
  if (colonIdx >= 0) id = id.slice(colonIdx + 2);
  return id;
}
function computeRevealOverrides(root, selectedNodeId) {
  if (!selectedNodeId) return {};
  const bareSelected = normalizeSelectedNodeId(selectedNodeId);
  const overrides = {};
  const applyRevealFromElement = (el) => {
    const revealAttr = el.getAttribute("data-pc-reveal");
    if (!revealAttr) return;
    const ident = getPcElementIdentity(el);
    const parsed = parseRevealAttribute(revealAttr);
    if (ident && parsed) {
      const [prop, val] = parsed;
      overrides[ident.runtimeId] = { ...overrides[ident.runtimeId] ?? {}, [prop]: val };
    }
  };
  const nodes = root.querySelectorAll(PC_NODE_SELECTOR);
  let matchedEl = null;
  for (let i = 0; i < nodes.length; i += 1) {
    const el = nodes[i];
    if (!el) continue;
    const ident = getPcElementIdentity(el);
    if (!ident) continue;
    const revealAttr = el.getAttribute("data-pc-reveal");
    if (revealAttr) {
      const descAttr = el.getAttribute("data-pc-reveal-descendants");
      if (descAttr) {
        const ids = descAttr.split(",");
        if (ids.includes(selectedNodeId) || ids.includes(bareSelected)) {
          applyRevealFromElement(el);
        }
      }
    }
    if (!matchedEl && (ident.runtimeId === selectedNodeId || ident.sourceId === selectedNodeId || ident.sourceId === bareSelected)) {
      matchedEl = el;
    }
  }
  if (matchedEl) {
    let cur = matchedEl;
    while (cur) {
      applyRevealFromElement(cur);
      if (cur === root) break;
      cur = cur.parentElement;
    }
  }
  return overrides;
}
function collectPcNodeRects(root) {
  const rects = {};
  const nodes = root.querySelectorAll(PC_NODE_SELECTOR);
  nodes.forEach((el) => {
    const ident = getPcElementIdentity(el);
    if (!ident) return;
    const box = measureElementBounds(el);
    if (!box) return;
    rects[ident.runtimeId] = box;
    if (ident.sourceId && ident.sourceId !== ident.runtimeId && !(ident.sourceId in rects)) {
      rects[ident.sourceId] = box;
    }
  });
  return rects;
}
function hitTestPcDom(root, opts) {
  const doc = opts.doc ?? (typeof document !== "undefined" ? document : null);
  if (!doc || typeof doc.elementsFromPoint !== "function") {
    return { target: null, path: [] };
  }
  const rawElements = doc.elementsFromPoint(opts.x, opts.y);
  const seen = /* @__PURE__ */ new Set();
  const path = [];
  const trapsFocusIds = /* @__PURE__ */ new Set();
  for (const hitEl of rawElements) {
    let cur = hitEl;
    while (cur) {
      if (cur.matches?.(PC_NODE_SELECTOR)) {
        const ident = getPcElementIdentity(cur);
        if (ident && !seen.has(ident.runtimeId)) {
          seen.add(ident.runtimeId);
          const box = measureElementBounds(cur);
          if (box) {
            const role = ident.slotName ? "slot" : ident.externalName ? "instance" : "object";
            const label = ident.externalName ?? (ident.slotName ? `slot:${ident.slotName}` : cur.tagName.toLowerCase());
            if (ident.trapsFocus) {
              trapsFocusIds.add(ident.runtimeId);
            }
            path.push({
              ref: {
                targetId: opts.targetId,
                surfaceId: opts.surfaceId,
                mountPath: [],
                runtimeId: ident.runtimeId,
                virtId: ident.sourceId,
                sourceId: ident.sourceId,
                ...ident.sourceFile ? { sourceFile: ident.sourceFile } : {},
                ...ident.slotName ? { slotName: ident.slotName } : {}
              },
              label,
              role,
              selectable: true,
              drillable: Boolean(ident.externalName) || Boolean(ident.slotName),
              overlays: [
                {
                  id: `hit:${ident.runtimeId}`,
                  shape: { kind: "rect", box },
                  tone: opts.intent === "hover" ? "hover" : ident.externalName ? "component" : "selection",
                  label
                }
              ]
            });
          }
        }
      }
      if (cur === root) break;
      cur = cur.parentElement;
    }
  }
  const deep = opts.deep === true || opts.intent === "deep-select";
  let target = path[0] ?? null;
  if (!deep && trapsFocusIds.size > 0) {
    for (let i = path.length - 1; i >= 0; i -= 1) {
      const cand = path[i];
      if (trapsFocusIds.has(cand.ref.runtimeId)) {
        target = cand;
        break;
      }
    }
  }
  return { target, path };
}
var DESIGN_SHIELD_STYLE_ID = "dw-stage-design-shield-style";
function syncDesignShieldStyle(doc, active) {
  let styleEl = doc.getElementById(DESIGN_SHIELD_STYLE_ID);
  if (!active) {
    if (styleEl) styleEl.remove();
    return;
  }
  if (!styleEl) {
    styleEl = doc.createElement("style");
    styleEl.id = DESIGN_SHIELD_STYLE_ID;
    doc.head.appendChild(styleEl);
  }
  styleEl.textContent = `
    vite-error-overlay, nextjs-portal, #webpack-dev-server-client-overlay {
      display: none !important;
    }
    body[data-dw-stage-mode="design"] {
      user-select: none;
      -webkit-user-select: none;
    }
  `;
}
function attachDomCanvasBridge(options = {}) {
  const searchParams = typeof window !== "undefined" && window.location ? new URLSearchParams(window.location.search) : new URLSearchParams();
  const targetId = options.targetId ?? "html";
  const sessionId = options.sessionId ?? searchParams.get("session") ?? "host-stage";
  const pinnedParentOrigin = resolveValidOrigin(
    options.parentOrigin ?? searchParams.get("parentOrigin")
  );
  const bridgeToken = options.bridgeToken ?? searchParams.get("token") ?? void 0;
  const embedded = typeof window !== "undefined" && Boolean(window.parent && window.parent !== window);
  const queryMode = searchParams.get("mode");
  let mode = queryMode === "design" || queryMode === "preview" ? queryMode : options.initialMode ?? (embedded ? "design" : "preview");
  let revision = 0;
  let disposed = false;
  let rafId = 0;
  let settleTimer = null;
  const getRoot = () => {
    if (options.root) return options.root;
    if (typeof document !== "undefined") return document.body;
    return null;
  };
  const postToParent = (message) => {
    if (disposed || !embedded || !pinnedParentOrigin) return;
    try {
      window.parent.postMessage(
        createCanvasBridgeEnvelope(sessionId, revision, message, bridgeToken),
        pinnedParentOrigin
      );
    } catch {
    }
  };
  const emitRectsNow = () => {
    if (disposed) return;
    const root = typeof document !== "undefined" && document.body ? document.body : getRoot();
    if (!root) return;
    const rects = collectPcNodeRects(root);
    postToParent({ type: "rectsUpdated", revision, rects });
  };
  const scheduleRects = () => {
    if (disposed) return;
    const debounceMs = options.settleDebounceMs ?? 0;
    if (debounceMs > 0) {
      if (settleTimer !== null) clearTimeout(settleTimer);
      settleTimer = setTimeout(() => {
        settleTimer = null;
        if (typeof requestAnimationFrame === "function") {
          if (rafId) cancelAnimationFrame(rafId);
          rafId = requestAnimationFrame(() => {
            rafId = 0;
            emitRectsNow();
          });
        } else {
          emitRectsNow();
        }
      }, debounceMs);
      return;
    }
    if (rafId) return;
    if (typeof requestAnimationFrame === "function") {
      rafId = requestAnimationFrame(() => {
        rafId = 0;
        emitRectsNow();
      });
    } else {
      queueMicrotask(() => emitRectsNow());
    }
  };
  const applyMode = (nextMode) => {
    mode = nextMode;
    if (typeof document !== "undefined" && document.body) {
      document.body.setAttribute("data-dw-stage-mode", mode);
      document.body.inert = mode === "design";
      syncDesignShieldStyle(document, mode === "design");
      if (mode === "design") {
        const active = document.activeElement;
        if (active && active !== document.body && typeof active.blur === "function") {
          active.blur();
        }
      }
    }
    options.onModeChange?.(mode);
    scheduleRects();
  };
  const blockDesignInteraction = (ev) => {
    if (disposed || mode !== "design") return;
    ev.preventDefault();
    ev.stopPropagation();
  };
  const blockDesignFocus = (ev) => {
    if (disposed || mode !== "design") return;
    ev.stopPropagation();
    const target = ev.target;
    if (target && typeof target.blur === "function") {
      target.blur();
    }
  };
  const onKeyDown = (ev) => {
    if (disposed) return;
    if (mode === "preview" && ev.key === "Escape" && !isEditableTarget(ev.target)) {
      postToParent({ type: "requestExit" });
      return;
    }
    if (mode === "design" && !isEditableTarget(ev.target)) {
      ev.preventDefault();
      ev.stopPropagation();
    }
  };
  const onMessage = (ev) => {
    if (disposed || !embedded || !pinnedParentOrigin) return;
    if (ev.origin !== pinnedParentOrigin) return;
    if (ev.source !== window.parent) return;
    if (!isCanvasBridgeEnvelope(ev.data, sessionId, bridgeToken)) return;
    const msg = ev.data.message;
    if (!isStudioToSurfaceMessage(msg)) return;
    switch (msg.type) {
      case "handshake":
        applyMode(msg.mode);
        emitRectsNow();
        break;
      case "setMode":
        applyMode(msg.mode);
        break;
      case "setPaused":
        break;
      case "patchVars":
        if (typeof document !== "undefined") {
          const docEl = document.documentElement;
          for (const [k, v] of Object.entries(msg.vars)) {
            const cssName = k.startsWith("--") ? k : `--${k}`;
            docEl.style.setProperty(cssName, String(v));
          }
        }
        options.onPatchVars?.(msg.vars);
        scheduleRects();
        break;
      case "patchNodeOverrides":
        options.onPatchNodeOverrides?.(msg.nodeId, msg.overrides);
        scheduleRects();
        break;
      case "selectNode":
        options.onSelectNode?.(msg.nodeId);
        scheduleRects();
        break;
      case "setVariants":
        options.onVariantsChange?.(msg.variants);
        scheduleRects();
        break;
      case "applyPayload":
        revision = Math.max(revision, msg.revision);
        postToParent({ type: "updated", revision, outcome: "hot" });
        scheduleRects();
        break;
      case "reset":
        options.onReset?.();
        scheduleRects();
        break;
      case "hitTest": {
        const root = typeof document !== "undefined" && document.body ? document.body : getRoot();
        const result = root ? hitTestPcDom(root, {
          surfaceId: msg.surfaceId,
          targetId,
          x: msg.x,
          y: msg.y,
          intent: msg.intent,
          deep: msg.deep
        }) : { target: null, path: [] };
        postToParent({
          type: "hitTestResult",
          requestId: msg.requestId,
          revision,
          target: result.target,
          path: result.path
        });
        break;
      }
    }
  };
  let resizeObserver = null;
  let mutationObserver = null;
  if (typeof window !== "undefined") {
    window.addEventListener("message", onMessage);
    window.addEventListener("resize", scheduleRects);
    window.addEventListener("scroll", scheduleRects, true);
  }
  if (typeof document !== "undefined") {
    const captureOpts = { capture: true };
    document.addEventListener("click", blockDesignInteraction, captureOpts);
    document.addEventListener("mousedown", blockDesignInteraction, captureOpts);
    document.addEventListener("pointerdown", blockDesignInteraction, captureOpts);
    document.addEventListener("submit", blockDesignInteraction, captureOpts);
    document.addEventListener("focusin", blockDesignFocus, captureOpts);
    document.addEventListener("keydown", onKeyDown, captureOpts);
    if (document.body) {
      document.body.setAttribute("data-dw-stage-mode", mode);
      document.body.inert = mode === "design";
      syncDesignShieldStyle(document, mode === "design");
      if (typeof ResizeObserver === "function") {
        resizeObserver = new ResizeObserver(() => scheduleRects());
        resizeObserver.observe(document.body);
      }
      if (typeof MutationObserver === "function") {
        mutationObserver = new MutationObserver(() => scheduleRects());
        mutationObserver.observe(document.body, {
          childList: true,
          subtree: true,
          attributes: true,
          attributeFilter: ["class", "style", "data-pc-inst", "data-pc-virt-id", "data-pc-id", "hidden", "open"]
        });
      }
    }
    if (document.fonts && typeof document.fonts.ready?.then === "function") {
      void document.fonts.ready.then(() => scheduleRects());
    }
  }
  postToParent({ type: "ready", capabilities: { supportsHotPatch: true } });
  scheduleRects();
  return {
    getMode: () => mode,
    getRevision: () => revision,
    notifyUpdated(outcome = "hot") {
      revision += 1;
      postToParent({ type: "updated", revision, outcome });
      scheduleRects();
    },
    emitRectsNow,
    scheduleRects,
    reportLog(level, text) {
      postToParent({ type: "log", level, text });
    },
    reportError(diagnostic, fatal = false) {
      postToParent({ type: "error", diagnostic, fatal });
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      if (rafId && typeof cancelAnimationFrame === "function") {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
      if (settleTimer !== null) {
        clearTimeout(settleTimer);
        settleTimer = null;
      }
      resizeObserver?.disconnect();
      mutationObserver?.disconnect();
      if (typeof window !== "undefined") {
        window.removeEventListener("message", onMessage);
        window.removeEventListener("resize", scheduleRects);
        window.removeEventListener("scroll", scheduleRects, true);
      }
      if (typeof document !== "undefined") {
        const captureOpts = { capture: true };
        document.removeEventListener("click", blockDesignInteraction, captureOpts);
        document.removeEventListener("mousedown", blockDesignInteraction, captureOpts);
        document.removeEventListener("pointerdown", blockDesignInteraction, captureOpts);
        document.removeEventListener("submit", blockDesignInteraction, captureOpts);
        document.removeEventListener("focusin", blockDesignFocus, captureOpts);
        document.removeEventListener("keydown", onKeyDown, captureOpts);
        if (document.body) document.body.inert = false;
        syncDesignShieldStyle(document, false);
      }
    }
  };
}
export {
  attachDomCanvasBridge,
  collectPcNodeRects,
  computeRevealOverrides,
  getPcElementIdentity,
  hitTestPcDom,
  measureElementBounds,
  parseRevealAttribute
};
