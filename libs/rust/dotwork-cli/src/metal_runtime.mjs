const SVG_ROOT_RE = /^<(svg|g|path|circle|rect|line|polygon|polyline|ellipse|defs)\b/i;
const templateCache = new Map();

function cloneTemplate(name) {
  let tpl = templateCache.get(name);
  if (!tpl) {
    const raw = (TEMPLATES[name] || "<div></div>").trim();
    tpl = document.createElement("template");
    if (SVG_ROOT_RE.test(raw) && !/^<svg\b/i.test(raw)) {
      tpl.innerHTML = `<svg xmlns="http://www.w3.org/2000/svg">${raw}</svg>`;
      tpl._svgInner = true;
    } else {
      tpl.innerHTML = raw;
      tpl._svgInner = false;
    }
    templateCache.set(name, tpl);
  }
  const first = tpl.content.firstElementChild;
  return (tpl._svgInner ? first.firstElementChild : first).cloneNode(true);
}

function resolvePath(root, path) {
  let cur = root;
  for (const seg of path.split(".")) {
    if (cur == null) return undefined;
    cur = cur[seg];
  }
  return cur;
}

function applyDynamicCssVars(el, compName, values) {
  const vars = DYNAMIC_CSS_VARS[compName];
  if (!vars || !vars.length || !values) return;
  for (const [propPath, cssVar] of vars) {
    const val = resolvePath(values, propPath);
    if (val != null) {
      el.style.setProperty(cssVar, String(val));
    }
  }
}

/**
 * Mount a verified Air Rail component straight onto browser DOM metal
 * (zero React, zero VDOM, zero third-party dependencies).
 *
 * Notifications are coalesced into a single top-down microtask flush per turn,
 * eliminating multi-view intermediate tearing and zombie-child glitches.
 *
 * @param {HTMLElement} hostEl
 * @param {{
 *   getView: (name: string) => any,
 *   send: (event: string, payload?: any) => void,
 *   canAccept: (event: string, key?: string | number) => boolean,
 *   subscribe: (fn: () => void) => () => void,
 *   component?: string,
 *   shadow?: boolean,
 * }} ports
 */
export function mountMetalApp(hostEl, ports) {
  const mountSpec = ports.component
    ? MOUNTS.find((m) => m.component === ports.component) || MOUNTS[0]
    : MOUNTS[0];
  if (!mountSpec) throw new Error(`No mount spec found for ${RAIL_NAME}`);

  const useShadow = ports.shadow !== false;
  const container = useShadow
    ? hostEl.shadowRoot || hostEl.attachShadow({ mode: "open" })
    : hostEl;
  container.textContent = "";

  const styleEl = document.createElement("style");
  styleEl.textContent = METAL_CSS;
  container.appendChild(styleEl);

  const root = cloneTemplate(mountSpec.component);
  root.setAttribute("data-rail-mount", `${RAIL_NAME}.${mountSpec.component}`);
  container.appendChild(root);

  const cleanups = [];
  let disposed = false;
  let flushScheduled = false;

  const readBinding = (from) => {
    const [vn, ...rest] = from.split(".");
    const v = ports.getView(vn);
    return rest.length ? resolvePath(v, rest.join(".")) : v;
  };

  // Cache direct DOM handles once at mount time (zero querySelector on update!)
  const slotHandles = (mountSpec.slots || []).map((s) => ({
    ...s,
    el:
      root.querySelector(`[data-pc-slot="${s.name}"]`) ||
      root.querySelector(`[data-pc-node="${s.name}"]`),
    lastText: undefined,
  }));

  const listHandles = (mountSpec.lists || []).map((l) => ({
    ...l,
    el:
      root.querySelector(`[data-pc-slot="${l.slot}"]`) ||
      root.querySelector(`[data-pc-node="${l.slot}"]`),
    rowMap: new Map(),
  }));

  const inputHandles = (mountSpec.inputs || []).map((inp) => {
    const el = root.querySelector(`[data-pc-node="${inp.node}"]`);
    const state = { ...inp, el, composing: false };
    if (el) {
      const domEvent = inp.event === "change" ? "input" : inp.event;
      const emitValue = () => {
        ports.send(inp.send, { value: el.value, query: el.value });
      };
      const onCompStart = () => {
        state.composing = true;
      };
      const onCompEnd = () => {
        state.composing = false;
        emitValue();
      };
      const onInput = () => {
        if (!state.composing) emitValue();
      };
      el.addEventListener("compositionstart", onCompStart);
      el.addEventListener("compositionend", onCompEnd);
      el.addEventListener(domEvent, onInput);
      cleanups.push(() => {
        el.removeEventListener("compositionstart", onCompStart);
        el.removeEventListener("compositionend", onCompEnd);
        el.removeEventListener(domEvent, onInput);
      });
    }
    return state;
  });

  const eventHandles = (mountSpec.events || []).map((ev) => {
    const el = root.querySelector(`[data-pc-node="${ev.node}"]`);
    if (el) {
      const handler = () => {
        if (ev.auto_disable && !ports.canAccept(ev.send)) return;
        ports.send(ev.send, {});
      };
      const domEv = ev.event || "click";
      el.addEventListener(domEv, handler);
      cleanups.push(() => el.removeEventListener(domEv, handler));
    }
    return { ...ev, el };
  });

  const activeVariantClasses = new Map();

  function patch() {
    if (disposed) return;

    // 1. Variants: toggle Paperclip `.v-<arm>` class + `data-variant-<name>` attribute
    for (const v of mountSpec.variants || []) {
      const val = readBinding(v.from);
      const strVal = val == null ? "" : String(val);
      const prevClass = activeVariantClasses.get(v.name);
      const nextClass =
        typeof val === "boolean"
          ? val
            ? `v-${v.name}`
            : ""
          : strVal
            ? `v-${strVal}`
            : "";
      if (prevClass && prevClass !== nextClass) root.classList.remove(prevClass);
      if (nextClass && prevClass !== nextClass) root.classList.add(nextClass);
      activeVariantClasses.set(v.name, nextClass);
      root.setAttribute(`data-variant-${v.name}`, strVal);
    }

    // 2. Dynamic CSS vars on root component if declared in Paperclip
    const primaryView =
      (mountSpec.variants && mountSpec.variants[0]?.from.split(".")[0]) ||
      (mountSpec.slots && mountSpec.slots[0]?.from.split(".")[0]);
    if (primaryView) {
      applyDynamicCssVars(root, mountSpec.component, ports.getView(primaryView));
    }

    // 3. Slots: surgical textContent patch only when changed
    for (const s of slotHandles) {
      if (!s.el) continue;
      const val = readBinding(s.from);
      const nextText = val == null ? "" : String(val);
      if (s.lastText !== nextText) {
        s.el.textContent = nextText;
        s.lastText = nextText;
      }
    }

    // 4. Keyed Lists: reuse existing row DOM nodes by row[key], clone <template> only for new keys
    for (const l of listHandles) {
      if (!l.el) continue;
      const rows = readBinding(l.from) || [];
      const nextKeys = new Set();
      let cursor = null;
      for (const row of rows) {
        const k = String(row[l.key]);
        nextKeys.add(k);
        let rowEl = l.rowMap.get(k);
        if (!rowEl) {
          rowEl = cloneTemplate(l.component);
          rowEl.setAttribute("data-rail-key", k);
          l.rowMap.set(k, rowEl);
        }
        applyDynamicCssVars(rowEl, l.component, row);
        const rowSlots = rowEl.querySelectorAll("[data-pc-slot]");
        const keys = Object.keys(row).filter((rk) => rk !== l.key);
        rowSlots.forEach((slotEl, idx) => {
          const sName = slotEl.getAttribute("data-pc-slot");
          const val =
            sName && Object.prototype.hasOwnProperty.call(row, sName)
              ? row[sName]
              : keys[idx] !== undefined
                ? row[keys[idx]]
                : "";
          const txt = val == null ? "" : String(val);
          if (slotEl.textContent !== txt) slotEl.textContent = txt;
        });
        const expectedNext = cursor ? cursor.nextSibling : l.el.firstChild;
        if (rowEl !== expectedNext) {
          l.el.insertBefore(rowEl, expectedNext);
        }
        cursor = rowEl;
      }
      for (const [k, oldEl] of l.rowMap.entries()) {
        if (!nextKeys.has(k)) {
          oldEl.remove();
          l.rowMap.delete(k);
        }
      }
      for (const child of Array.from(l.el.childNodes)) {
        if (child.nodeType === 3 && rows.length > 0) child.remove();
      }
    }

    // 5. Inputs: IME-safe + caret-preserving value sync + canAccept auto-disable
    for (const inp of inputHandles) {
      if (!inp.el) continue;
      const nextVal = String(readBinding(inp.from) ?? "");
      if (!inp.composing && inp.el.value !== nextVal) {
        const isFocused = (container.activeElement || document.activeElement) === inp.el;
        const start = isFocused ? inp.el.selectionStart : null;
        const end = isFocused ? inp.el.selectionEnd : null;
        inp.el.value = nextVal;
        if (isFocused && start != null && end != null) {
          try {
            inp.el.setSelectionRange(start, end);
          } catch {}
        }
      }
      const disabled = !ports.canAccept(inp.send);
      if (inp.el.disabled !== disabled) inp.el.disabled = disabled;
    }

    // 6. Events: automatic `canAccept` gating (safe-by-default!)
    for (const ev of eventHandles) {
      if (!ev.el || !ev.auto_disable) continue;
      const disabled = !ports.canAccept(ev.send);
      if (ev.el.disabled !== disabled) {
        ev.el.disabled = disabled;
        ev.el.setAttribute("aria-disabled", String(disabled));
      }
    }
  }

  function schedulePatch() {
    if (disposed || flushScheduled) return;
    flushScheduled = true;
    queueMicrotask(() => {
      flushScheduled = false;
      patch();
    });
  }

  patch();
  const unsub = ports.subscribe(schedulePatch);
  cleanups.push(unsub);

  return {
    root,
    shadowRoot: useShadow ? container : null,
    patch,
    dispose() {
      disposed = true;
      for (const fn of cleanups) fn();
      container.textContent = "";
    },
  };
}
