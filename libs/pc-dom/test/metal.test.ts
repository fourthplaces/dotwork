import test from "node:test";
import assert from "node:assert/strict";
import {
  adaptBackingComponent,
  bindInput,
  createLiveSlotProjector,
  createScheduler,
  createSlot,
  createSlotProjector,
  createTargetRegistry,
  createWasmContextBridge,
  mountTarget,
  pcmCreateScrollport,
  pcmCreateVirtualList,
  pcmSafeUrl,
  pushTopLayer,
  reconcileKeyed,
  reconcileVirtual,
  registerTargetAdapter,
  safeUrl,
  scrollIntoViewNearest,
  setControlDisabled,
  type PcDomHandle,
  type SurfaceCue,
  type SurfaceDriverHandle,
  type TargetMountDiagnostic,
  type UiAdapterHandle,
} from "../src/index.ts";

// Minimal zero-dependency DOM shim for Node unit testing (real Chromium browser conformance runs separately)
class FakeNode {
  parentNode: FakeNode | null = null;
  childNodes: FakeNode[] = [];
  listeners = new Map<string, Set<(ev: any) => void>>();

  get firstChild(): FakeNode | null {
    return this.childNodes[0] ?? null;
  }
  get lastChild(): FakeNode | null {
    return this.childNodes[this.childNodes.length - 1] ?? null;
  }
  get nextSibling(): FakeNode | null {
    if (!this.parentNode) return null;
    const idx = this.parentNode.childNodes.indexOf(this);
    return idx >= 0 ? this.parentNode.childNodes[idx + 1] ?? null : null;
  }
  get previousSibling(): FakeNode | null {
    if (!this.parentNode) return null;
    const idx = this.parentNode.childNodes.indexOf(this);
    return idx > 0 ? this.parentNode.childNodes[idx - 1] ?? null : null;
  }
  appendChild(child: FakeNode): FakeNode {
    return this.insertBefore(child, null);
  }
  insertBefore(child: FakeNode, ref: FakeNode | null): FakeNode {
    if (child instanceof FakeDocumentFragment) {
      const items = [...child.childNodes];
      for (const item of items) this.insertBefore(item, ref);
      return child;
    }
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    if (!ref) {
      this.childNodes.push(child);
    } else {
      const idx = this.childNodes.indexOf(ref);
      if (idx === -1) this.childNodes.push(child);
      else this.childNodes.splice(idx, 0, child);
    }
    return child;
  }
  removeChild(child: FakeNode): FakeNode {
    const idx = this.childNodes.indexOf(child);
    if (idx !== -1) {
      this.childNodes.splice(idx, 1);
      child.parentNode = null;
    }
    return child;
  }
  remove(): void {
    this.parentNode?.removeChild(this);
  }
  addEventListener(type: string, fn: (ev: any) => void): void {
    let set = this.listeners.get(type);
    if (!set) {
      set = new Set();
      this.listeners.set(type, set);
    }
    set.add(fn);
  }
  removeEventListener(type: string, fn: (ev: any) => void): void {
    this.listeners.get(type)?.delete(fn);
  }
  dispatchEvent(ev: any): void {
    const path: FakeNode[] = [];
    let cur: FakeNode | null = this;
    while (cur) {
      path.push(cur);
      cur = cur.parentNode;
    }
    ev.target = ev.target ?? this;
    ev.composedPath = () => path;
    ev.preventDefault = ev.preventDefault ?? (() => { ev.defaultPrevented = true; });
    ev.stopPropagation = ev.stopPropagation ?? (() => {});
    for (const node of path) {
      for (const fn of [...(node.listeners.get(ev.type) ?? [])]) {
        fn(ev);
      }
    }
  }
  cloneNode(deep = false): FakeNode {
    const copy = new FakeNode();
    if (deep) {
      for (const c of this.childNodes) copy.appendChild(c.cloneNode(true));
    }
    return copy;
  }
}

class FakeText extends FakeNode {
  data: string;
  constructor(data: string) {
    super();
    this.data = data;
  }
  override cloneNode(): FakeText {
    return new FakeText(this.data);
  }
}

class FakeComment extends FakeNode {
  data: string;
  constructor(data: string) {
    super();
    this.data = data;
  }
  override cloneNode(): FakeComment {
    return new FakeComment(this.data);
  }
}

class FakeDocumentFragment extends FakeNode {
  override cloneNode(deep = false): FakeDocumentFragment {
    const frag = new FakeDocumentFragment();
    if (deep) {
      for (const c of this.childNodes) frag.appendChild(c.cloneNode(true));
    }
    return frag;
  }
}

class FakeElement extends FakeNode {
  tagName: string;
  attrs = new Map<string, string>();
  style: Record<string, string> = {};
  value = "";
  scrollTop = 0;
  clientHeight = 200;
  focused = false;
  constructor(tag: string) {
    super();
    this.tagName = tag.toUpperCase();
  }
  setAttribute(k: string, v: string) {
    this.attrs.set(k, v);
  }
  getAttribute(k: string) {
    return this.attrs.get(k) ?? null;
  }
  removeAttribute(k: string) {
    this.attrs.delete(k);
  }
  hasAttribute(k: string) {
    return this.attrs.has(k);
  }
  focus() {
    this.focused = true;
    (globalThis as any).document.activeElement = this;
  }
  get textContent(): string {
    return this.childNodes
      .map((c) => (c instanceof FakeText ? c.data : c instanceof FakeElement ? c.textContent : ""))
      .join("");
  }
  set textContent(v: string) {
    for (const c of this.childNodes) c.parentNode = null;
    this.childNodes = [];
    if (v) this.appendChild(new FakeText(v));
  }
  override cloneNode(deep = false): FakeElement {
    const el = new FakeElement(this.tagName);
    for (const [k, v] of this.attrs) el.attrs.set(k, v);
    if (deep) {
      for (const c of this.childNodes) el.appendChild(c.cloneNode(true));
    }
    return el;
  }
}

function installFakeDom() {
  const docListeners = new Map<string, Set<(ev: any) => void>>();
  (globalThis as any).Node = FakeNode;
  (globalThis as any).Element = FakeElement;
  (globalThis as any).HTMLElement = FakeElement;
  (globalThis as any).document = {
    activeElement: null as FakeElement | null,
    createElement: (tag: string) => new FakeElement(tag),
    createTextNode: (data: string) => new FakeText(data),
    createComment: (data: string) => new FakeComment(data),
    createDocumentFragment: () => new FakeDocumentFragment(),
    addEventListener: (type: string, fn: any) => {
      if (!docListeners.has(type)) docListeners.set(type, new Set());
      docListeners.get(type)!.add(fn);
    },
    removeEventListener: (type: string, fn: any) => {
      docListeners.get(type)?.delete(fn);
    },
    dispatchEvent: (ev: any) => {
      ev.preventDefault = ev.preventDefault ?? (() => {});
      ev.stopPropagation = ev.stopPropagation ?? (() => {});
      for (const fn of [...(docListeners.get(ev.type) ?? [])]) fn(ev);
    },
  };
}

installFakeDom();

test("safeUrl blocks javascript/vbscript/data:text/html and control-char smuggling", () => {
  assert.equal(safeUrl("https://dotwork.dev/a"), "https://dotwork.dev/a");
  assert.equal(safeUrl("/relative/path"), "/relative/path");
  assert.equal(safeUrl("#section"), "#section");
  assert.equal(safeUrl("mailto:hi@dotwork.dev"), "mailto:hi@dotwork.dev");
  assert.equal(safeUrl("javascript:alert(1)"), "about:blank");
  assert.equal(safeUrl("  JaVa\tScRiPt:alert(1)"), "about:blank");
  assert.equal(safeUrl("vbscript:msgbox(1)"), "about:blank");
  assert.equal(safeUrl("data:text/html,<script>alert(1)</script>"), "about:blank");
  assert.equal(safeUrl("data:image/png;base64,iVBORw0KGgo="), "data:image/png;base64,iVBORw0KGgo=");
  assert.equal(safeUrl("//evil.example/a"), "about:blank");
  assert.equal(safeUrl("/\\evil.example/a"), "about:blank");
  assert.equal(safeUrl("\\\\evil.example/a"), "about:blank");
  assert.equal(pcmSafeUrl("//evil.example/a"), "about:blank");
  assert.equal(pcmSafeUrl("/\\evil.example/a"), "about:blank");
  assert.equal(pcmSafeUrl(123), "about:blank");
  assert.equal(pcmSafeUrl("/relative/path"), "/relative/path");
});

test("createSlot captures and restores .pc default fallback without wrapper elements", () => {
  const host = new FakeElement("div");
  const start = new FakeComment("s:body");
  const fallbackSpan = new FakeElement("span");
  fallbackSpan.textContent = "Default empty";
  const end = new FakeComment("/s:body");
  host.appendChild(start);
  host.appendChild(fallbackSpan);
  host.appendChild(end);

  const slot = createSlot(start as any, end as any);
  assert.equal(host.textContent, "Default empty");

  slot.set("Live content");
  assert.equal(host.textContent, "Live content");
  assert.equal(host.childNodes.length, 3); // start, Text, end (zero <span> wrapper!)

  slot.set(undefined);
  assert.equal(host.textContent, "Default empty");
  assert.equal((host.childNodes[1] as FakeElement).tagName, "SPAN");
});

test("createScheduler runs top-down by depth and prevents when zombie-child reads", () => {
  const sched = createScheduler();
  const log: string[] = [];

  const childTask = {
    depth: 1,
    alive: true,
    flush() {
      log.push("child-read-stale-view");
    },
  };
  const parentTask = {
    depth: 0,
    alive: true,
    flush() {
      log.push("parent-unmount-when");
      childTask.alive = false;
    },
  };

  // Schedule child FIRST, parent SECOND — top-down flush must STILL run parent first and skip child!
  sched.schedule(childTask);
  sched.schedule(parentTask);
  sched.flushSync();

  assert.deepEqual(log, ["parent-unmount-when"]);
});

test("reconcileKeyed minimizes DOM moves via LIS, handles polymorphic arms, and uses 1 delegated listener", () => {
  const host = new FakeElement("ul");
  const start = new FakeComment("s:rows");
  const emptyFallback = new FakeElement("li");
  emptyFallback.textContent = "No rows";
  const end = new FakeComment("/s:rows");
  host.appendChild(start);
  host.appendChild(emptyFallback);
  host.appendChild(end);

  const slot = createSlot(start as any, end as any);
  let updates = 0;
  let moves = 0;
  const origInsert = host.insertBefore.bind(host);
  host.insertBefore = (c: FakeNode, r: FakeNode | null) => {
    moves++;
    return origInsert(c, r);
  };

  const clicked: string[] = [];
  type Row = { id: string; kind: "text" | "code"; label: string };

  const list = reconcileKeyed<Row>(slot, {
    key: (r) => r.id,
    tag: (r) => r.kind,
    create: (_item, tag) => {
      const li = new FakeElement("li");
      li.setAttribute("data-kind", tag);
      const label = new FakeElement("span");
      const btn = new FakeElement("button");
      btn.textContent = "x";
      li.appendChild(label);
      li.appendChild(btn);
      return {
        root: li as any,
        nodes: { deleteBtn: btn as any },
        slots: {},
        setVar() {},
        update(p: any) {
          updates++;
          if ("label" in p) label.textContent = p.label;
        },
        destroy() {
          li.remove();
        },
      } as PcDomHandle;
    },
    update: (h, item) => h.update({ label: item.label }),
    delegates: {
      click: [{ port: "deleteBtn", handler: (item) => clicked.push(item.id) }],
    },
  });

  // Strictly 1 delegated click listener on host regardless of row count!
  assert.equal(host.listeners.get("click")?.size, 1);

  const r1: Row = { id: "a", kind: "text", label: "Alpha" };
  const r2: Row = { id: "b", kind: "text", label: "Beta" };
  const r3: Row = { id: "c", kind: "code", label: "Gamma" };
  const r4: Row = { id: "d", kind: "text", label: "Delta" };
  list.reconcile([r1, r2, r3, r4]);
  assert.equal(list.size, 4);
  assert.equal(updates, 4);

  // Reference equality short-circuit: zero updates, zero moves!
  moves = 0;
  list.reconcile([r1, r2, r3, r4]);
  assert.equal(updates, 4);
  assert.equal(moves, 0);

  // Move single item `d` to front: LIS is [a, b, c] so ONLY 1 DOM move!
  moves = 0;
  list.reconcile([r4, r1, r2, r3]);
  assert.equal(moves, 1);

  // Polymorphic arm tag switch on key `c` (`code` -> `text`) replaces handle cleanly
  const r3Text: Row = { id: "c", kind: "text", label: "GammaText" };
  list.reconcile([r4, r1, r2, r3Text]);
  const lastLi = host.childNodes[host.childNodes.length - 2] as FakeElement;
  assert.equal(lastLi.getAttribute("data-kind"), "text");

  // Delegated click fires with exact row.id via composedPath!
  const firstLi = host.childNodes[1] as FakeElement;
  const firstBtn = firstLi.childNodes[1] as FakeElement;
  firstBtn.dispatchEvent({ type: "click" });
  assert.deepEqual(clicked, ["d"]);

  // Emptying restores `.pc` default fallback!
  list.reconcile([]);
  assert.equal(list.size, 0);
  assert.equal(host.textContent, "No rows");

  list.destroy();
  assert.equal(host.listeners.get("click")?.size, 0);
});

test("reconcileVirtual renders 10,000 rows using a tiny recycled DOM handle pool", () => {
  const scroller = new FakeElement("div");
  scroller.clientHeight = 200;
  const start = new FakeComment("s:v");
  const end = new FakeComment("/s:v");
  scroller.appendChild(start);
  scroller.appendChild(end);
  const slot = createSlot(start as any, end as any);

  let created = 0;
  const vlist = reconcileVirtual<{ id: number; name: string }>(slot, {
    scrollContainer: scroller as any,
    itemHeight: 40,
    overscan: 2,
    create: () => {
      created++;
      const el = new FakeElement("div");
      return {
        root: el as any,
        nodes: {},
        slots: {},
        setVar() {},
        update(p: any) {
          el.textContent = p.name;
        },
        destroy() {
          el.remove();
        },
      };
    },
    update: (h, item) => h.update({ name: item.name }),
  });

  const rows = Array.from({ length: 10_000 }, (_, i) => ({ id: i, name: `Row ${i}` }));
  vlist.reconcile(rows);
  assert.ok(vlist.poolSize <= 12, `expected tiny pool, got ${vlist.poolSize}`);
  assert.equal(created, vlist.poolSize);

  // Scroll deep into list — pool reuses existing handles with ZERO new allocations!
  scroller.scrollTop = 200_000;
  scroller.dispatchEvent({ type: "scroll" });
  assert.ok(created <= 15, `expected handle reuse, got ${created} created`);
  vlist.destroy();
});

test("bindInput guards CJK IME composition and supports commit/cancel semantics", () => {
  const input = new FakeElement("input");
  input.value = "hello";
  const events: string[] = [];

  const handle = bindInput(input as any, {
    onInput: (v) => events.push(`input:${v}`),
    onCommit: (v) => events.push(`commit:${v}`),
    onCancel: () => events.push("cancel"),
  });

  // During IME composition, intermediate input events MUST be suppressed
  input.dispatchEvent({ type: "compositionstart" });
  input.value = "n";
  input.dispatchEvent({ type: "input" });
  assert.deepEqual(events, []);

  // Ending IME composition flushes the final composed string
  input.value = "你";
  input.dispatchEvent({ type: "compositionend" });
  assert.deepEqual(events, ["input:你"]);

  // Enter commits
  input.dispatchEvent({ type: "keydown", key: "Enter" });
  assert.deepEqual(events, ["input:你", "commit:你"]);

  // Sync from view, then dirty edit + Escape cancels & restores view value
  handle.syncValue("saved");
  input.value = "dirty";
  input.dispatchEvent({ type: "keydown", key: "Escape" });
  assert.equal(input.value, "saved");
  assert.deepEqual(events, ["input:你", "commit:你", "cancel"]);

  handle.destroy();
});

test("pushTopLayer dismisses only topmost layer on Escape and restores trigger focus", () => {
  const trigger = new FakeElement("button");
  trigger.focus();

  const modal1 = new FakeElement("dialog");
  const modal2 = new FakeElement("dialog");
  const dismissed: string[] = [];

  const pop1 = pushTopLayer(modal1 as any, { onDismiss: () => dismissed.push("m1") });
  const pop2 = pushTopLayer(modal2 as any, { onDismiss: () => dismissed.push("m2") });

  (globalThis as any).document.dispatchEvent({ type: "keydown", key: "Escape" });
  assert.deepEqual(dismissed, ["m2"]);
  pop2();

  (globalThis as any).document.dispatchEvent({ type: "keydown", key: "Escape" });
  assert.deepEqual(dismissed, ["m2", "m1"]);
  pop1();

  assert.equal((globalThis as any).document.activeElement, trigger);
});

test("reconcileVirtual supports polymorphic tags, window slices, and delegated clicks", () => {
  const scroller = new FakeElement("div");
  scroller.clientHeight = 120;
  const start = new FakeComment("s:pv");
  const end = new FakeComment("/s:pv");
  scroller.appendChild(start);
  scroller.appendChild(end);
  const slot = createSlot(start as any, end as any);

  const clicked: string[] = [];
  const allRows = Array.from({ length: 10_000 }, (_, i) => ({
    id: `r-${i}`,
    kind: i % 2 === 0 ? "folder" : "node",
    label: `Row ${i}`,
  }));

  const vlist = reconcileVirtual<(typeof allRows)[number]>(slot, {
    scrollContainer: scroller as any,
    itemHeight: 30,
    overscan: 1,
    tag: (r) => r.kind,
    window: {
      total: () => allRows.length,
      slice: (s, c) => allRows.slice(s, s + c),
    },
    create: (_item, tag) => {
      const el = new FakeElement("div");
      el.setAttribute("data-kind", tag);
      const btn = new FakeElement("button");
      el.appendChild(btn);
      return {
        root: el as any,
        nodes: { actionBtn: btn as any },
        slots: {},
        setVar() {},
        update(p: any) {
          btn.textContent = p.label;
        },
        destroy() {
          el.remove();
        },
      };
    },
    update: (h, item) => h.update({ label: item.label }),
    delegates: {
      click: [
        { tag: "folder", port: "actionBtn", handler: (r) => clicked.push(`folder:${r.id}`) },
        { tag: "node", port: "actionBtn", handler: (r) => clicked.push(`node:${r.id}`) },
      ],
    },
  });

  vlist.reconcile();
  assert.ok(vlist.poolSize <= 10, `expected small polymorphic pool, got ${vlist.poolSize}`);

  // Click folder row 0 and node row 1 via 1 delegated listener — tag filter routes cleanly!
  const viewport = scroller.childNodes[1] as FakeElement;
  const row0Btn = (viewport.childNodes[0] as FakeElement).childNodes[0] as FakeElement;
  const row1Btn = (viewport.childNodes[1] as FakeElement).childNodes[0] as FakeElement;
  row0Btn.dispatchEvent({ type: "click" });
  row1Btn.dispatchEvent({ type: "click" });
  assert.deepEqual(clicked, ["folder:r-0", "node:r-1"]);
  vlist.destroy();
});

test("createWasmContextBridge pulls only dirty views by bitmask and forwards epoch/canAccept", () => {
  let uiPulls = 0;
  let treePulls = 0;
  let epoch = 1;
  let phase = "idle";
  const fakeCore = {
    dispatch(ev: string) {
      if (ev === "open") {
        phase = "open";
        epoch++;
        return 1 << 0; // only ui bit dirty!
      }
      return 1 << 1; // only tree bit dirty!
    },
    can_accept: (ev: string) => (phase === "idle" ? ev === "open" : ev === "close"),
    state_epoch: () => epoch,
  };

  const bridge = createWasmContextBridge(fakeCore, {
    ui: { bit: 1 << 0, pull: () => { uiPulls++; return { phase }; } },
    tree: { bit: 1 << 1, pull: () => { treePulls++; return { rows: [1, 2] }; } },
  });

  let uiNotified = 0;
  let treeNotified = 0;
  bridge.subscribeView("ui", () => uiNotified++);
  bridge.subscribeView("tree", () => treeNotified++);

  bridge.send("open");
  assert.equal(uiPulls, 2);
  assert.equal(treePulls, 1); // tree was NOT pulled!
  assert.equal(uiNotified, 1);
  assert.equal(treeNotified, 0);
  assert.equal(bridge.getStateEpoch(), 2);
  assert.equal(bridge.canAccept("close"), true);

  bridge.dispose();
  bridge.send("open");
  assert.equal(uiNotified, 1); // no notifications after dispose()
});

test("pushTopLayer ignores Escape during IME composition or defaultPrevented and skips disconnected focus restore", () => {
  const trigger = new FakeElement("button") as any;
  let focused = 0;
  trigger.isConnected = false;
  trigger.focus = () => {
    focused++;
  };
  (globalThis as any).document.activeElement = trigger;

  const modal = new FakeElement("dialog");
  let dismissed = 0;
  const pop = pushTopLayer(modal as any, {
    onDismiss: () => dismissed++,
  });

  // Escape during CJK IME composition must NOT close modal
  (globalThis as any).document.dispatchEvent({ type: "keydown", key: "Escape", isComposing: true });
  assert.equal(dismissed, 0);

  // Escape already handled by an inner inline-edit input (`defaultPrevented`) must NOT close modal
  (globalThis as any).document.dispatchEvent({ type: "keydown", key: "Escape", defaultPrevented: true });
  assert.equal(dismissed, 0);

  // Regular Escape dismisses modal
  (globalThis as any).document.dispatchEvent({ type: "keydown", key: "Escape" });
  assert.equal(dismissed, 1);

  // Popping does NOT call focus() on a detached trigger
  pop();
  assert.equal(focused, 0);
});

test("reconcileVirtual restores .pc empty-state fallback when total becomes 0 and remounts when non-empty", () => {
  const scroller = new FakeElement("div");
  scroller.clientHeight = 120;
  const start = new FakeComment("s:v");
  const fallback = new FakeElement("p");
  fallback.textContent = "No matching layers";
  const end = new FakeComment("/s:v");
  scroller.appendChild(start);
  scroller.appendChild(fallback);
  scroller.appendChild(end);
  const slot = createSlot(start as any, end as any, true);

  const vlist = reconcileVirtual<{ id: number }>(slot, {
    scrollContainer: scroller as any,
    itemHeight: 30,
    overscan: 1,
    create: () => {
      const el = new FakeElement("div");
      return {
        root: el as any,
        nodes: {},
        slots: {},
        setVar() {},
        update(p: any) {
          el.textContent = `row-${p.id}`;
        },
        destroy() {
          el.remove();
        },
      };
    },
    update: (h, item) => h.update(item),
  });

  vlist.reconcile([{ id: 1 }, { id: 2 }]);
  assert.ok(!scroller.textContent.includes("No matching layers"));
  assert.ok(scroller.textContent.includes("row-1"));

  // Filter down to 0 rows -> restores `.pc` default fallback!
  vlist.reconcile([]);
  assert.equal(scroller.textContent, "No matching layers");

  // Filter back to non-empty -> hides fallback & re-attaches virtual viewport!
  vlist.reconcile([{ id: 42 }]);
  assert.ok(!scroller.textContent.includes("No matching layers"));
  assert.ok(scroller.textContent.includes("row-42"));
  vlist.destroy();
});

test("reconcileKeyed uses soleChild single-call clear fast path and still destroys row handles", () => {
  const host = new FakeElement("ul");
  const start = new FakeComment("s:rows");
  const end = new FakeComment("/s:rows");
  host.appendChild(start);
  host.appendChild(end);

  const slot = createSlot(start as any, end as any, false, true);
  assert.equal(slot.soleChild, true);

  let destroyedCount = 0;
  let removeChildCalls = 0;
  const origRemoveChild = host.removeChild.bind(host);
  host.removeChild = (c: FakeNode) => {
    removeChildCalls++;
    return origRemoveChild(c);
  };

  const list = reconcileKeyed<{ id: number }>(slot, {
    key: (r) => r.id,
    create: () => {
      const li = new FakeElement("li");
      return {
        root: li as any,
        nodes: {},
        slots: {},
        setVar() {},
        update() {},
        destroy() {
          destroyedCount++;
          li.remove();
        },
      } as PcDomHandle;
    },
    update() {},
  });

  list.reconcile([{ id: 1 }, { id: 2 }, { id: 3 }, { id: 4 }]);
  assert.equal(list.size, 4);
  assert.equal(host.childNodes.length, 6); // start + 4 rows + end

  removeChildCalls = 0;
  list.reconcile([]);
  assert.equal(list.size, 0);
  assert.equal(destroyedCount, 4);
  assert.equal(removeChildCalls, 0); // Cleared via parent.textContent = "" with ZERO per-row removeChild!
  assert.equal(host.childNodes.length, 2); // start + end comments preserved
  assert.equal(host.childNodes[0], start);
  assert.equal(host.childNodes[1], end);
});

test("createSlot preserves live original fallback DOM node identity across clear/restore cycles", () => {
  const host = new FakeElement("div");
  const start = new FakeComment("s:empty");
  const emptyEl = new FakeElement("p");
  emptyEl.textContent = "Empty";
  const end = new FakeComment("/s:empty");
  host.appendChild(start);
  host.appendChild(emptyEl);
  host.appendChild(end);

  const slot = createSlot(start as any, end as any, true);
  slot.set("Populated");
  assert.equal(host.textContent, "Populated");
  slot.clear();
  // Exact same DOM node reference restored — listeners & `handle.nodes.empty` stay live!
  assert.equal(host.childNodes[1], emptyEl);
  slot.set("Again");
  slot.clear();
  assert.equal(host.childNodes[1], emptyEl);
});

test("bindInput commits on blur even when live onInput syncs draft value back", () => {
  const input = new FakeElement("input");
  input.value = "folder_0";
  let committed = "";
  const handle = bindInput(input as any, {
    onInput: (v) => handle.syncValue(v), // live draft sync back (exact Studio pattern!)
    onCommit: (v) => {
      committed = v;
    },
  });
  handle.syncValue("folder_0");

  input.dispatchEvent({ type: "focus" });
  input.value = "changed";
  input.dispatchEvent({ type: "input" });
  input.dispatchEvent({ type: "blur" });
  assert.equal(committed, "changed");
  handle.destroy();
});

test("reconcileVirtual sets flexShrink=0 and clamps deep scrollTop before window slice when list shrinks", () => {
  const scroller = new FakeElement("div");
  scroller.clientHeight = 280;
  const start = new FakeComment("s:v");
  const end = new FakeComment("/s:v");
  scroller.appendChild(start);
  scroller.appendChild(end);
  const slot = createSlot(start as any, end as any, false);

  let total = 10_000;
  const slicedStarts: number[] = [];
  const vlist = reconcileVirtual<{ id: number }>(slot, {
    scrollContainer: scroller as any,
    itemHeight: 28,
    overscan: 2,
    create: () => {
      const el = new FakeElement("div");
      return {
        root: el as any,
        nodes: {},
        slots: {},
        setVar() {},
        update(p: any) {
          el.textContent = `n_${p.id}`;
        },
        destroy() {
          el.remove();
        },
      };
    },
    update: (h, item) => h.update(item),
    window: {
      total: () => total,
      slice: (s, c) => {
        slicedStarts.push(s);
        return Array.from({ length: Math.min(c, Math.max(0, total - s)) }, (_, i) => ({ id: s + i }));
      },
    },
  });

  vlist.reconcile();
  const viewport = scroller.childNodes[1] as FakeElement;
  assert.equal(viewport.style.flexShrink, "0");

  // Deep scroll to 140,000px -> index 5000
  scroller.scrollTop = 140_000;
  scroller.dispatchEvent({ type: "scroll" });
  assert.ok(slicedStarts[slicedStarts.length - 1] >= 4990);

  // Filter shrinks total to 500 -> scrollTop MUST clamp BEFORE slicing (no out-of-range slice!)
  total = 500;
  vlist.reconcile();
  assert.ok(scroller.scrollTop <= 500 * 28 - 280);
  assert.ok(slicedStarts[slicedStarts.length - 1] < 500);
  vlist.destroy();
});

test("createScheduler isolates task exceptions and re-sorts reentrant lower-depth tasks", () => {
  const errors: unknown[] = [];
  const order: string[] = [];
  const scheduler = createScheduler((err) => errors.push(err));

  const parentTask = {
    depth: 0,
    alive: true,
    flush() {
      order.push("parent");
    },
  };
  const midTask = {
    depth: 1,
    alive: true,
    flush() {
      order.push("mid");
      scheduler.schedule(parentTask);
      throw new Error("boom");
    },
  };
  const leafTask = {
    depth: 2,
    alive: true,
    flush() {
      order.push("leaf");
    },
  };

  scheduler.schedule(leafTask);
  scheduler.schedule(midTask);
  scheduler.flushSync();
  assert.equal(errors.length, 1);
  // parentTask (depth 0) ran BEFORE leafTask (depth 2) even though scheduled reentrantly!
  assert.deepEqual(order, ["mid", "parent", "leaf"]);
});

test("pushTopLayer does not steal focus when closing a non-topmost background layer", () => {
  const bgTrigger = new FakeElement("button") as any;
  let bgFocused = 0;
  bgTrigger.focus = () => bgFocused++;
  const fgTrigger = new FakeElement("button") as any;
  let fgFocused = 0;
  fgTrigger.focus = () => fgFocused++;

  (globalThis as any).document.activeElement = bgTrigger;
  const popBg = pushTopLayer(new FakeElement("dialog") as any, { onDismiss() {} });
  (globalThis as any).document.activeElement = fgTrigger;
  const popFg = pushTopLayer(new FakeElement("dialog") as any, { onDismiss() {} });

  // Closing background layer while foreground layer is still on top must NOT focus bgTrigger
  popBg();
  assert.equal(bgFocused, 0);
  // Closing topmost layer restores fgTrigger
  popFg();
  assert.equal(fgFocused, 1);
});

test("reconcileKeyed delegates IME-safe Enter/blur commit and Escape revert for row inputs", () => {
  const host = new FakeElement("div");
  const start = new FakeComment("s:rows");
  const end = new FakeComment("/s:rows");
  host.appendChild(start);
  host.appendChild(end);
  const slot = createSlot(start as any, end as any);

  const committed: Array<{ id: string; val: string }> = [];
  const cancelled: string[] = [];
  const rowInputs = new Map<string, any>();

  const list = reconcileKeyed(slot, {
    key: (r: { id: string; val: string }) => r.id,
    create: (r) => {
      const root = new FakeElement("div");
      const inp = new FakeElement("input") as any;
      inp.value = r.val;
      inp.defaultValue = r.val;
      root.appendChild(inp);
      rowInputs.set(r.id, inp);
      return {
        root: root as any,
        slots: {},
        nodes: { valueCommitted: inp, valueCancelled: inp },
        update(next: any) {
          if (next?.val !== undefined) inp.value = next.val;
        },
        setVar() {},
        destroy() {
          root.remove();
        },
      };
    },
    update: (h, r) => h.update(r),
    delegates: {
      commit: [
        {
          port: "valueCommitted",
          handler: (row, ev) => committed.push({ id: row.id, val: (ev.target as any).value }),
        },
      ],
      cancel: [
        {
          port: "valueCancelled",
          handler: (row) => cancelled.push(row.id),
        },
      ],
    },
  });

  list.reconcile([{ id: "decl-gap", val: "8px" }]);
  const inp = rowInputs.get("decl-gap");
  // Focus captures baseline "8px"
  inp.dispatchEvent({ type: "focusin" });
  // IME Enter must NOT commit
  inp.dispatchEvent({ type: "compositionstart" });
  inp.value = "12px";
  inp.dispatchEvent({ type: "keydown", key: "Enter" });
  assert.equal(committed.length, 0);
  inp.dispatchEvent({ type: "compositionend" });

  // Escape reverts value to "8px" and fires cancel delegate
  inp.dispatchEvent({ type: "keydown", key: "Escape" });
  assert.equal(inp.value, "8px");
  assert.deepEqual(cancelled, ["decl-gap"]);

  // Real Enter commits "16px", and subsequent focusout does NOT double-commit
  inp.value = "16px";
  inp.dispatchEvent({ type: "keydown", key: "Enter" });
  inp.dispatchEvent({ type: "focusout" });
  assert.deepEqual(committed, [{ id: "decl-gap", val: "16px" }]);

  // Dirty blur commits "24px"
  inp.value = "24px";
  inp.dispatchEvent({ type: "focusout" });
  assert.deepEqual(committed, [
    { id: "decl-gap", val: "16px" },
    { id: "decl-gap", val: "24px" },
  ]);

  list.destroy();
});

test("mountTarget resolves host:Component adapters and routes typed emit() signals", () => {
  const received: Array<{ sig: string; payload: unknown }> = [];
  const updates: Array<Record<string, unknown>> = [];
  let destroyed = false;

  registerTargetAdapter("host:MarkdownStream", (el, spec) => {
    updates.push({ ...spec.params });
    (el as any)._triggerLink = (href: string) => spec.emit?.("linkClicked", { href });
    return {
      update(next) {
        updates.push({ ...next });
      },
      destroy() {
        destroyed = true;
      },
    };
  });

  const hostEl = new FakeElement("div") as any;
  const h = mountTarget(hostEl, {
    target: "host",
    component: "MarkdownStream",
    sourceFile: "chat.pc",
    params: { markdown: "# Hello" },
    emit: (sig, payload) => received.push({ sig, payload }),
  });
  assert.ok(h);
  h.update({ markdown: "# Updated" });
  hostEl._triggerLink("https://dotwork.dev");
  h.destroy();

  assert.deepEqual(updates, [{ markdown: "# Hello" }, { markdown: "# Updated" }]);
  assert.deepEqual(received, [{ sig: "linkClicked", payload: { href: "https://dotwork.dev" } }]);
  assert.equal(destroyed, true);
});

test("reconcileKeyed and reconcileVirtual route row host-widget onSignal() with live item across updates and recycling", () => {
  const scroller = new FakeElement("div");
  scroller.clientHeight = 60;
  const start = new FakeComment("s:msgs");
  const end = new FakeComment("/s:msgs");
  scroller.appendChild(start);
  scroller.appendChild(end);
  const slot = createSlot(start as any, end as any, false);

  const emitters: Array<(sig: string, payload: unknown) => void> = [];
  const fired: Array<{ id: string; href: string }> = [];

  const vlist = reconcileVirtual<{ id: string; body: string }>(slot, {
    scrollContainer: scroller as any,
    itemHeight: 30,
    overscan: 0,
    create: () => {
      const root = new FakeElement("div");
      const listeners = new Map<string, Set<(p?: unknown) => void>>();
      emitters.push((sig, payload) => {
        for (const fn of listeners.get(sig) ?? []) fn(payload);
      });
      return {
        root: root as any,
        nodes: {},
        slots: {},
        onSignal(sig, fn) {
          let s = listeners.get(sig);
          if (!s) {
            s = new Set();
            listeners.set(sig, s);
          }
          s.add(fn);
          return () => s!.delete(fn);
        },
        setVar() {},
        update() {},
        destroy() {
          listeners.clear();
          root.remove();
        },
      };
    },
    update() {},
    signals: [
      {
        signal: "linkClicked",
        handler: (row, payload: any) => fired.push({ id: row.id, href: payload.href }),
      },
    ],
  });

  vlist.reconcile([
    { id: "m1", body: "a" },
    { id: "m2", body: "b" },
    { id: "m3", body: "c" },
    { id: "m4", body: "d" },
  ]);
  emitters[0]("linkClicked", { href: "https://a.example" });
  // Scroll down so pooled slot 0 recycles to m3!
  scroller.scrollTop = 60;
  scroller.dispatchEvent({ type: "scroll" });
  emitters[0]("linkClicked", { href: "https://c.example" });

  assert.deepEqual(fired, [
    { id: "m1", href: "https://a.example" },
    { id: "m3", href: "https://c.example" },
  ]);
  vlist.destroy();
});

test("unified WidgetContext: createSlotProjector, adaptBackingComponent (renderMode + mountSlot + emit + snapshot/restore), and setControlDisabled", () => {
  let stateVal = { panX: 0, zoom: 12 };
  let unmounted = 0;
  let lastMode = "";
  const pinFactory = () => {
    const badge = new FakeElement("span");
    badge.textContent = "SF Studio";
    return badge as any;
  };

  registerTargetAdapter(
    "host:UnifiedMapWidget",
    adaptBackingComponent((ctx, props) => {
      lastMode = ctx.renderMode;
      stateVal.zoom = Number(props.zoom ?? 12);
      const outlet = new FakeElement("div") as any;
      ctx.el.appendChild(outlet);
      const unmountPin = ctx.mountSlot("pin", outlet);
      return {
        update(nextProps, _variants, mode) {
          lastMode = mode;
          if (nextProps.zoom != null) stateVal.zoom = Number(nextProps.zoom);
        },
        snapshot() {
          return { ...stateVal };
        },
        restore(snap: any) {
          stateVal = { ...snap };
        },
        unmount() {
          unmountPin();
          unmounted++;
        },
      };
    }),
  );

  const hostEl = new FakeElement("div") as any;
  const emitted: Array<{ sig: string; payload: any }> = [];
  const handle = mountTarget(hostEl, {
    target: "host",
    component: "UnifiedMapWidget",
    sourceFile: "map.pc",
    params: { zoom: 14 },
    renderMode: "canvas",
    mountSlot: createSlotProjector({ pin: pinFactory }),
    emit: (sig, payload) => emitted.push({ sig, payload }),
  });
  assert.ok(handle);
  assert.equal(lastMode, "canvas");
  assert.equal(stateVal.zoom, 14);
  assert.equal(hostEl.childNodes[0].childNodes[0].textContent, "SF Studio");

  handle.update({ zoom: 18 }, "preview");
  assert.equal(lastMode, "preview");
  assert.equal(stateVal.zoom, 18);

  stateVal.panX = 42;
  const snap = handle.snapshot?.();
  stateVal = { panX: 0, zoom: 1 };
  handle.restore?.(snap);
  assert.deepEqual(stateVal, { panX: 42, zoom: 18 });

  handle.destroy();
  assert.equal(unmounted, 1);
  assert.equal(hostEl.childNodes[0].childNodes.length, 0, "mountSlot disposer removed projected pin node");

  // setControlDisabled toggles both .disabled and aria-disabled/data-disabled
  const btn = new FakeElement("button") as any;
  setControlDisabled(btn, true);
  assert.equal(btn.disabled, true);
  assert.equal(btn.getAttribute("aria-disabled"), "true");
  assert.equal(btn.getAttribute("data-disabled"), "true");
  setControlDisabled(btn, false);
  assert.equal(btn.disabled, false);
  assert.equal(btn.getAttribute("aria-disabled"), null);
  assert.equal(btn.getAttribute("data-disabled"), null);
});

test("bindInput handles semantic Enter/AltEnter/Arrow/Tab without blur-commit and respects IME", () => {
  const input = new FakeElement("input") as any;
  input.value = "btn";
  const events: string[] = [];
  const handle = bindInput(input, {
    onInput: (v) => events.push(`input:${v}`),
    onEnter: (v) => events.push(`enter:${v}`),
    onAltEnter: (v) => events.push(`altEnter:${v}`),
    onMoveNext: () => events.push("next"),
    onMovePrev: () => events.push("prev"),
    onTab: () => events.push("tab"),
    onCancel: () => events.push("cancel"),
  });

  input.dispatchEvent({ type: "keydown", key: "ArrowDown", preventDefault() {} });
  input.dispatchEvent({ type: "keydown", key: "ArrowUp", preventDefault() {} });
  input.dispatchEvent({ type: "keydown", key: "Tab", preventDefault() {} });
  input.dispatchEvent({ type: "keydown", key: "Enter", metaKey: true, preventDefault() {} });
  input.dispatchEvent({ type: "keydown", key: "Enter", preventDefault() {} });
  // Blur MUST NOT fire onEnter (clicking a search result row must not double-submit!)
  input.dispatchEvent({ type: "blur" });

  // IME composition suppresses nav/submit keys
  input.dispatchEvent({ type: "compositionstart" });
  input.dispatchEvent({ type: "keydown", key: "Enter", preventDefault() {} });
  input.dispatchEvent({ type: "keydown", key: "ArrowDown", preventDefault() {} });
  input.dispatchEvent({ type: "compositionend" });

  assert.deepEqual(events, ["next", "prev", "tab", "altEnter:btn", "enter:btn", "input:btn"]);
  handle.destroy();
});

test("reconcileKeyed dispatches innermost matching port only and deduplicates row pointerover hover", () => {
  const host = new FakeElement("div");
  const start = new FakeComment("s:nested");
  const end = new FakeComment("/s:nested");
  host.appendChild(start);
  host.appendChild(end);
  const slot = createSlot(start as any, end as any);

  const log: string[] = [];
  const list = reconcileKeyed<{ id: string }>(slot, {
    key: (r) => r.id,
    create: () => {
      const row = new FakeElement("div");
      const label = new FakeElement("span");
      const useBtn = new FakeElement("button");
      row.appendChild(label);
      row.appendChild(useBtn);
      return {
        root: row as any,
        nodes: { selected: row as any, used: useBtn as any, hovered: row as any },
        slots: {},
        setVar() {},
        update() {},
        destroy() { row.remove(); },
      };
    },
    update() {},
    delegates: {
      click: [
        { port: "selected", handler: (r) => log.push(`select:${r.id}`) },
        { port: "used", handler: (r) => log.push(`use:${r.id}`) },
      ],
      pointerover: [
        { port: "hovered", handler: (r) => log.push(`hover:${r.id}`) },
      ],
    },
  });

  list.reconcile([{ id: "a" }, { id: "b" }]);
  const rowA = host.childNodes[1] as FakeElement;
  const labelA = rowA.childNodes[0] as FakeElement;
  const useBtnA = rowA.childNodes[1] as FakeElement;
  const rowB = host.childNodes[2] as FakeElement;

  // Clicking nested `+` button fires ONLY `use:a`, NEVER `select:a`!
  useBtnA.dispatchEvent({ type: "click" });
  // Clicking label fires `select:a`
  labelA.dispatchEvent({ type: "click" });
  // Hovering label then button inside rowA fires `hover:a` ONCE, then hovering rowB fires `hover:b`
  labelA.dispatchEvent({ type: "pointerover" });
  useBtnA.dispatchEvent({ type: "pointerover" });
  rowB.dispatchEvent({ type: "pointerover" });

  assert.deepEqual(log, ["use:a", "select:a", "hover:a", "hover:b"]);
  list.destroy();
});

test("reconcileKeyed autofocuses newly swapped polymorphic editor row", () => {
  const host = new FakeElement("div");
  const start = new FakeComment("s");
  const end = new FakeComment("e");
  host.appendChild(start);
  host.appendChild(end);
  const slot = createSlot(start as any, end as any);

  type Row = { id: string; kind: "file" | "renaming" };
  let renameInput: FakeElement | null = null;
  const list = reconcileKeyed<Row>(slot, {
    key: (r) => r.id,
    tag: (r) => r.kind,
    create: (r) => {
      const row = new FakeElement("div");
      if (r.kind === "renaming") {
        const inp = new FakeElement("input");
        inp.setAttribute("autofocus", "true");
        row.appendChild(inp);
        renameInput = inp;
      }
      return {
        root: row as any,
        nodes: {},
        slots: {},
        setVar() {},
        update() {},
        destroy() { row.remove(); },
      };
    },
    update() {},
  });

  list.reconcile([{ id: "chat.pc", kind: "file" }]);
  assert.equal(renameInput, null);

  // Polymorphic arm swap from `file` -> `renaming` MUST automatically focus the `[autofocus]` input
  list.reconcile([{ id: "chat.pc", kind: "renaming" }]);
  assert.ok(renameInput !== null);
  assert.equal((globalThis as any).document.activeElement, renameInput);
  list.destroy();
});

test("pushTopLayer trapFocus ignores hidden elements and wraps Tab back to first visible control", () => {
  const modal = new FakeElement("div");
  const firstInput = new FakeElement("input");
  const visibleBtn = new FakeElement("button");
  const hiddenBtn = new FakeElement("button");
  hiddenBtn.style.display = "none";
  modal.appendChild(firstInput);
  modal.appendChild(visibleBtn);
  modal.appendChild(hiddenBtn);

  const pop = pushTopLayer(modal as any, { onDismiss() {}, trapFocus: true });
  visibleBtn.focus();

  let prevented = false;
  let stopped = false;
  (globalThis as any).document.dispatchEvent({
    type: "keydown",
    key: "Tab",
    shiftKey: false,
    preventDefault() { prevented = true; },
    stopPropagation() { stopped = true; },
  });

  assert.equal(prevented, true);
  assert.equal(stopped, true);
  assert.equal((globalThis as any).document.activeElement, firstInput);
  pop();
});

test("bindInput onBlur cancels cleanly on blur without firing onEnter", () => {
  const input = new FakeElement("input");
  input.value = "chat.pc";
  const events: string[] = [];
  const handle = bindInput(input as any, {
    onEnter: (v) => events.push(`enter:${v}`),
    onBlur: () => events.push("blur"),
    onCancel: () => events.push("cancel"),
  });

  input.dispatchEvent({ type: "focus" });
  input.value = "renamed";
  input.dispatchEvent({ type: "blur" });
  assert.deepEqual(events, ["blur"]);
  handle.destroy();
});

test("pushTopLayer dismissOnOutsidePointer dismisses on backdrop pointerdown but ignores inside clicks", async () => {
  const backdrop = new FakeElement("div");
  const modal = new FakeElement("div");
  const innerBtn = new FakeElement("button");
  modal.appendChild(innerBtn);
  backdrop.appendChild(modal);

  let dismissed = 0;
  const pop = pushTopLayer(modal as any, {
    onDismiss: () => { dismissed += 1; },
    dismissOnOutsidePointer: true,
  });

  // Immediately before microtask arming: opening pointerdown does NOT self-dismiss
  (globalThis as any).document.dispatchEvent({ type: "pointerdown", target: backdrop });
  assert.equal(dismissed, 0);

  await Promise.resolve();

  // Clicking inside modal does NOT dismiss
  (globalThis as any).document.dispatchEvent({ type: "pointerdown", target: innerBtn });
  assert.equal(dismissed, 0);

  // Clicking backdrop outside modal cleanly dismisses
  (globalThis as any).document.dispatchEvent({ type: "pointerdown", target: backdrop });
  assert.equal(dismissed, 1);

  pop();
});

test("bindInput stops Escape propagation, ignores Shift+Tab on onTab, and handles Cmd+comma onSettings", () => {
  const input = new FakeElement("input");
  input.value = "query";
  const events: string[] = [];
  const handle = bindInput(input as any, {
    onTab: () => events.push("tab"),
    onCancel: () => events.push("cancel"),
    onSettings: () => events.push("settings"),
  });

  // Shift+Tab MUST NOT trigger onTab (so modal focus trap can reverse-tab!)
  input.dispatchEvent({ type: "keydown", key: "Tab", shiftKey: true });
  assert.deepEqual(events, []);

  // Plain Tab triggers onTab
  let tabStopped = false;
  input.dispatchEvent({
    type: "keydown",
    key: "Tab",
    shiftKey: false,
    stopPropagation() { tabStopped = true; },
  });
  assert.deepEqual(events, ["tab"]);
  assert.equal(tabStopped, true);

  // Cmd+, triggers onSettings
  input.dispatchEvent({ type: "keydown", key: ",", metaKey: true });
  assert.deepEqual(events, ["tab", "settings"]);

  // Escape MUST call BOTH preventDefault and stopPropagation so Studio global Escape never double-fires!
  let escPrevented = false;
  let escStopped = false;
  input.dispatchEvent({
    type: "keydown",
    key: "Escape",
    preventDefault() { escPrevented = true; },
    stopPropagation() { escStopped = true; },
  });
  assert.deepEqual(events, ["tab", "settings", "cancel"]);
  assert.equal(escPrevented, true);
  assert.equal(escStopped, true);

  handle.destroy();
});

test("scrollIntoViewNearest defers scrolling detached elements until connected in microtask", async () => {
  let scrollCalls = 0;
  const el: any = {
    isConnected: false,
    scrollIntoView() {
      scrollCalls += 1;
    },
  };
  scrollIntoViewNearest(el);
  assert.equal(scrollCalls, 0, "must not scroll before attachment");
  el.isConnected = true;
  await Promise.resolve();
  assert.equal(scrollCalls, 1, "must scroll once connected after mount attaches root");
});

test("Phase 1B: host-scoped TargetRegistry, SurfaceDriver ordered cues, UIAdapter live child slots, and URL taint corpus", () => {
  const diags: TargetMountDiagnostic[] = [];
  const registry = createTargetRegistry();

  // 1. Missing adapter reports structured diagnostic and returns null (no bare component fallback)
  const missingHost = new FakeElement("div");
  const missing = mountTarget(missingHost as any, {
    target: "dotwork/skin",
    component: "Currents",
    sourceFile: "currents.pc",
    params: {},
    registry,
    onDiagnostic: (d) => diags.push(d),
  });
  assert.equal(missing, null);
  assert.equal(diags.length, 1);
  assert.equal(diags[0].kind, "missing-adapter");

  // 2. Surface Driver: preserves canonical tokenBindings, receives themeRevision-only updates, delivers identical cues without coalescing
  const deliveredCues: SurfaceCue[] = [];
  const surfaceUpdates: Array<{ params: Record<string, unknown>; themeRev?: number }> = [];
  let surfaceDestroyed = 0;
  let capturedTokens: unknown = null;
  const unregSurface = registry.register(
    "dotwork/skin",
    (_el, spec): SurfaceDriverHandle => {
      capturedTokens = spec.tokenBindings;
      return {
        family: "surface",
        update(params, _rm, themeRevision) {
          surfaceUpdates.push({ params, themeRev: themeRevision });
        },
        dispatchCue(cue) {
          deliveredCues.push(cue);
        },
        destroy() {
          surfaceDestroyed += 1;
        },
      };
    },
    { family: "surface" },
  );

  const skinEl = new FakeElement("div");
  const skinHandle = mountTarget(skinEl as any, {
    target: "dotwork/skin",
    component: "Currents",
    sourceFile: "currents.pc",
    params: { wake: 0.5 },
    tokenBindings: [{ param: "accent", tokenId: "theme.accent", fallback: "#00f0ff" }],
    themeRevision: 1,
    registry,
    onDiagnostic: (d) => diags.push(d),
  })!;
  assert.equal(skinHandle.family, "surface");
  assert.equal(skinHandle.status, "mounted");
  assert.deepEqual(capturedTokens, [{ param: "accent", tokenId: "theme.accent", fallback: "#00f0ff" }]);

  // Two identical cues must be delivered as two separate ordered events (never coalesced)
  skinHandle.dispatchCue?.({ name: "pulse", seq: 1 });
  skinHandle.dispatchCue?.({ name: "pulse", seq: 2 });
  assert.equal(deliveredCues.length, 2);
  assert.equal(deliveredCues[0].seq, 1);
  assert.equal(deliveredCues[1].seq, 2);

  // Theme-only revision update propagates cleanly
  skinHandle.update({}, "preview", 2);
  assert.equal(surfaceUpdates.length, 1);
  assert.equal(surfaceUpdates[0].themeRev, 2);

  // Idempotent destroy drops late updates/cues
  skinHandle.destroy();
  skinHandle.destroy();
  assert.equal(surfaceDestroyed, 1);
  assert.equal(skinHandle.status, "disposed");
  skinHandle.update({ wake: 1.0 }, "preview", 3);
  skinHandle.dispatchCue?.({ name: "pulse", seq: 3 });
  assert.equal(surfaceUpdates.length, 1);
  assert.equal(deliveredCues.length, 2);

  // 3. UI Adapter + Live Child Slot Ownership (nested surface inside UI adapter slot!)
  let nestedSurfaceDestroyed = 0;
  let liveSpanRef: FakeElement | null = null;
  let liveTextVal = "";
  const projector = createLiveSlotProjector(
    {
      body: (initial) => {
        const span = new FakeElement("span");
        liveSpanRef = span;
        liveTextVal = String(initial?.caption ?? "init");
        const nestedEl = new FakeElement("div");
        span.appendChild(nestedEl);
        const nestedSkin = mountTarget(nestedEl as any, {
          target: "dotwork/skin",
          component: "Mini",
          sourceFile: "mini.pc",
          params: {},
          registry,
        });
        return {
          root: span as any,
          update(next) {
            if (next?.caption !== undefined) liveTextVal = String(next.caption);
          },
          destroy() {
            nestedSkin?.destroy();
            nestedSurfaceDestroyed += 1;
          },
        };
      },
    },
    { caption: "Hello" },
    (d) => diags.push(d),
    { target: "host", component: "PrismDialog" },
  );

  let dialogOutlet: FakeElement | null = null;
  let releaseSlot: (() => void) | null = null;
  const unregUi = registry.register(
    "host:PrismDialog",
    (el, spec): UiAdapterHandle => {
      dialogOutlet = new FakeElement("section");
      (el as any).appendChild(dialogOutlet);
      releaseSlot = spec.mountSlot!("body", dialogOutlet as any);
      return {
        family: "ui",
        update() {},
        destroy() {
          releaseSlot?.();
        },
      };
    },
    { family: "ui" },
  );

  const dialogEl = new FakeElement("div");
  const dialogHandle = mountTarget(dialogEl as any, {
    target: "host",
    component: "PrismDialog",
    sourceFile: "dialog.pc",
    params: {},
    mountSlot: projector.mountSlot,
    registry,
    onDiagnostic: (d) => diags.push(d),
  })!;
  assert.equal(dialogHandle.family, "ui");
  assert.equal(liveTextVal, "Hello");
  const nodeBeforeUpdate = liveSpanRef;

  // Live prop update mutates child in-place without replacing connected DOM node!
  projector.update({ caption: "Updated" });
  assert.equal(liveTextVal, "Updated");
  assert.equal(liveSpanRef, nodeBeforeUpdate, "live slot update must preserve exact DOM node identity");

  // Duplicate active outlet attachment fails loudly via diagnostic without clobbering
  const dupOutlet = new FakeElement("section");
  const diagsBeforeDup = diags.length;
  projector.mountSlot("body", dupOutlet as any);
  assert.equal(diags.length, diagsBeforeDup + 1);
  assert.equal(diags[diags.length - 1].kind, "duplicate-slot-outlet");
  assert.equal(dupOutlet.childNodes.length, 0);

  // Destroying UI adapter + projector tears down nested surface cleanly & idempotently
  dialogHandle.destroy();
  projector.destroy();
  assert.equal(nestedSurfaceDestroyed, 1);
  assert.equal(dialogOutlet!.childNodes.length, 0);

  unregUi();
  unregSurface();

  // 4. Unified destination-typed URL taint corpus
  assert.equal(safeUrl("//evil.example/a", "navigation"), "about:blank");
  assert.equal(safeUrl("/\\evil.example/a", "navigation"), "about:blank");
  assert.equal(safeUrl("\\evil.example/a", "image"), "about:blank");
  assert.equal(safeUrl("data:image/png;base64,AA==", "navigation"), "about:blank");
  assert.equal(safeUrl("data:image/png;base64,AA==", "image"), "data:image/png;base64,AA==");
  assert.equal(safeUrl("data:image/svg+xml;base64,PHN2Zz4=", "image"), "about:blank");
  assert.equal(safeUrl("mailto:hi@dotwork.dev", "navigation"), "mailto:hi@dotwork.dev");
  assert.equal(safeUrl("mailto:hi@dotwork.dev", "image"), "about:blank");
  assert.equal(safeUrl("https://evil.example/x.png", "bundledAsset"), "about:blank");
  assert.equal(safeUrl("./assets/icon.png", "bundledAsset"), "./assets/icon.png");
});

test("Phase 1C: keyed mixed-height reconcileVirtual (10k/20k rows, zero drift, pinned offscreen editor) and WebKit IME bindInput guards", async () => {
  // 1. Mixed-height FilesNav geometry: 28px file/folder/renaming, 24px outline, 30px symbol + 2px gap
  interface MixedRow {
    id: string;
    kind: "file" | "renaming" | "outline" | "symbol";
    label: string;
  }
  const heightOf = (r: MixedRow) =>
    r.kind === "outline" ? 24 : r.kind === "symbol" ? 30 : 28;
  const rows: MixedRow[] = Array.from({ length: 20_000 }, (_, i) => ({
    id: `row_${i}`,
    kind: i === 4200 ? "renaming" : i % 10 === 0 ? "outline" : "file",
    label: `Item ${i}`,
  }));

  // Exact analytical expected offset for row 4200 (420 outline rows of 24px + 3780 file rows of 28px + 4200 * 2px gap)
  const expectedOffset4200 = 420 * 24 + 3780 * 28 + 4200 * 2;

  const container = new FakeElement("div");
  const start = new FakeComment("s:list");
  const end = new FakeComment("/s:list");
  container.appendChild(start);
  container.appendChild(end);
  const slot = createSlot(start as any, end as any);
  const scroller = new FakeElement("div") as any;
  scroller.clientHeight = 300;
  scroller.scrollTop = 0;

  const mountedNodes = new Map<string, FakeElement>();
  const vh = reconcileVirtual<MixedRow>(slot, {
    scrollContainer: scroller,
    itemHeight: 28,
    gap: 2,
    itemHeightFor: heightOf,
    key: (r) => r.id,
    tag: (r) => r.kind,
    isPinned: (r) => r.kind === "renaming",
    overscan: 2,
    create(item) {
      const root = new FakeElement("div");
      mountedNodes.set(item.id, root);
      return {
        root: root as any,
        nodes: {},
        slots: {},
        setVar() {},
        update(next: any) {
          if (next?.label !== undefined) root.textContent = String(next.label);
        },
        destroy() {
          root.remove();
        },
      };
    },
    update(handle, item) {
      mountedNodes.set(item.id, handle.root as any);
      handle.update({ label: item.label });
    },
  });

  vh.reconcile(rows);
  assert.ok(vh.liveCount < 30, `expected bounded liveCount < 30 at 20k rows, got ${vh.liveCount}`);

  // Reveal row 4200 via scrollToKey -> verify exact zero-drift mixed-height transform!
  assert.equal(vh.scrollToKey("row_4200"), true);
  const editorNode = mountedNodes.get("row_4200")!;
  assert.ok(editorNode, "row_4200 must be mounted");
  assert.equal(
    editorNode.style.transform,
    `translate3d(0, ${expectedOffset4200}px, 0)`,
    "mixed-height prefix sum must have ZERO drift at row 4200",
  );

  // Scroll 500 rows away while row_4200 is pinned (renaming): exact SAME DOM node stays mounted & unrecycled!
  scroller.scrollTop = expectedOffset4200 + 500 * 30;
  scroller.dispatchEvent({ type: "scroll" });
  assert.equal(mountedNodes.get("row_4200"), editorNode, "pinned editor DOM node identity must survive 500-row scroll");
  assert.notEqual(editorNode.style.display, "none", "pinned editor must remain live, never recycled");
  assert.ok(vh.liveCount < 30, `liveCount must remain bounded with pinned editor, got ${vh.liveCount}`);

  // Remotely deleting row_4200 releases the pinned node cleanly!
  const without4200 = rows.filter((r) => r.id !== "row_4200");
  vh.reconcile(without4200);
  assert.equal(editorNode.style.display, "none", "remotely deleted pinned row must be released");
  vh.destroy();

  // 2. bindInput WebKit IME compositionend -> Enter (keyCode 229 / same-tick) & single-delivery Enter -> teardown blur
  const inp = new FakeElement("input") as any;
  inp.value = "a.pc";
  let enterCount = 0;
  let blurCount = 0;
  const bound = bindInput(inp, {
    onInput() {},
    onEnter() {
      enterCount += 1;
    },
    onBlur() {
      blurCount += 1;
    },
  });
  inp.dispatchEvent({ type: "focus" });
  inp.dispatchEvent({ type: "compositionstart" });
  inp.value = "日本";
  inp.dispatchEvent({ type: "compositionend" });
  // Immediate WebKit Enter after compositionend (keyCode 229) must NOT submit!
  inp.dispatchEvent({ type: "keydown", key: "Enter", keyCode: 229, isComposing: false, preventDefault() {}, stopPropagation() {} });
  assert.equal(enterCount, 0, "WebKit IME-confirming Enter (keyCode 229) must never submit");

  await Promise.resolve();
  // Typing ahead + stale syncValue echo must preserve user's typed-ahead value!
  inp.value = "日本a";
  inp.dispatchEvent({ type: "input" });
  inp.value = "日本ab";
  bound.syncValue("日本a");
  assert.equal(inp.value, "日本ab", "stale echo of lastEmittedValue must not clobber focused input");

  // Explicit Enter submits ONCE; subsequent teardown blur must NOT also cancel!
  inp.dispatchEvent({ type: "keydown", key: "Enter", keyCode: 13, isComposing: false, preventDefault() {}, stopPropagation() {} });
  inp.dispatchEvent({ type: "blur" });
  assert.equal(enterCount, 1);
  assert.equal(blurCount, 0, "teardown blur after Enter must not double-deliver cancel");
  bound.destroy();
});

test("pcmCreateVirtualList derives .pc intrinsicHeight/slotGaps, self-measures height overrides, and disposes children recursively", async () => {
  const scroller = new FakeElement("div") as any;
  scroller.clientHeight = 140;
  scroller.style.overflowY = "auto";
  const start = new FakeComment("s:rows");
  const end = new FakeComment("/s:rows");
  scroller.appendChild(start);
  scroller.appendChild(end);
  const slot = createSlot(start as any, end as any);

  let disposedCount = 0;
  const makeFactory = (h: number, renderedH?: number) => {
    const fn: any = () => {
      const root = new FakeElement("div") as any;
      root.isConnected = true;
      if (renderedH !== undefined) {
        root.getBoundingClientRect = () => ({ height: renderedH });
      }
      return {
        root,
        nodes: {},
        slots: {},
        setVar() {},
        update() {},
        destroy() {
          root.remove();
        },
      };
    };
    fn.intrinsicHeight = h;
    return fn;
  };

  // Row A uses exact .pc intrinsicHeight = 28; Row B has rendered height 40 (auto-corrected from fallback 24!)
  const RowA = makeFactory(28);
  const RowB = makeFactory(24, 40);
  const rt: any = {
    getViews: () => ({}),
    send() {},
    canAccept: () => true,
    subscribe: () => () => {},
    components: { RowA, RowB },
  };

  const parentHandle: any = {
    root: scroller,
    slots: { rows: slot },
    slotGaps: { rows: 2 },
    update() {},
    destroy() {},
  };

  const vl = pcmCreateVirtualList(parentHandle, "rows", {
    keyField: "id",
    tagOf: (row) => String(row.kind),
    compOf: (tag) => (tag === "a" ? "RowA" : "RowB"),
    createRow: (_row, tag) => {
      const h = (tag === "a" ? RowA : RowB)();
      return {
        variant: tag,
        handle: h,
        sync() {},
        dispose() {
          disposedCount += 1;
          h.destroy();
        },
      };
    },
    rt,
  });

  const rows = [
    { id: "r0", kind: "a" },
    { id: "r1", kind: "b" },
    { id: "r2", kind: "a" },
  ];
  vl.sync({}, rows, {});
  // Initial estimate: 28 + 2 + 24 + 2 + 28 = 84px
  const viewport = scroller.childNodes.find((n: any) => n.tagName === "DIV");
  assert.equal(viewport.style.height, "84px");

  // Flush measurement microtask -> RowB measured at 40px -> total becomes 28 + 2 + 40 + 2 + 28 = 100px!
  await Promise.resolve();
  assert.equal(viewport.style.height, "100px", "measured DOM height must self-correct prefix-sum total");

  vl.destroy();
  assert.equal(disposedCount, 3, "destroy must recursively dispose all child instances");
});

test("500-mount-cycle leak & resource stability across TargetRegistry, live nested slots, reconcileVirtual, and bindInput", () => {
  const registry = createTargetRegistry();
  let activeSurfaceLeases = 0;
  let activeUiLeases = 0;
  let activeSlotChildren = 0;
  let totalCuesDelivered = 0;

  const unregSurface = registry.register(
    "dotwork/skin",
    (_el, _spec): SurfaceDriverHandle => {
      activeSurfaceLeases += 1;
      let disposed = false;
      return {
        family: "surface",
        update() {},
        dispatchCue() {
          if (!disposed) totalCuesDelivered += 1;
        },
        destroy() {
          if (disposed) return;
          disposed = true;
          activeSurfaceLeases -= 1;
        },
      };
    },
    { family: "surface" },
  );

  const unregUi = registry.register(
    "host:CardShell",
    (el, spec): UiAdapterHandle => {
      activeUiLeases += 1;
      let disposed = false;
      const outlet = new FakeElement("section");
      (el as any).appendChild(outlet);
      const release = spec.mountSlot?.("content", outlet as any);
      return {
        family: "ui",
        update() {},
        destroy() {
          if (disposed) return;
          disposed = true;
          release?.();
          outlet.remove();
          activeUiLeases -= 1;
        },
      };
    },
    { family: "ui" },
  );

  const hostRoot = new FakeElement("div");
  const scroller = new FakeElement("div") as any;
  scroller.clientHeight = 200;
  const inp = new FakeElement("input") as any;

  for (let cycle = 0; cycle < 500; cycle += 1) {
    // 1. Nested UI adapter + live slot projector + nested surface driver with repeated identical cues
    const projector = createLiveSlotProjector(
      {
        content: () => {
          activeSlotChildren += 1;
          const wrap = new FakeElement("div");
          const nested = mountTarget(wrap as any, {
            target: "dotwork/skin",
            component: "Orb",
            sourceFile: "orb.pc",
            params: { cycle },
            registry,
          });
          nested?.dispatchCue?.({ name: "pulse", seq: cycle * 2 + 1 });
          nested?.dispatchCue?.({ name: "pulse", seq: cycle * 2 + 2 });
          return {
            root: wrap as any,
            update() {},
            destroy() {
              nested?.destroy();
              activeSlotChildren -= 1;
            },
          };
        },
      },
      { cycle },
    );

    const cardEl = new FakeElement("div");
    hostRoot.appendChild(cardEl);
    const uiHandle = mountTarget(cardEl as any, {
      target: "host",
      component: "CardShell",
      sourceFile: "card.pc",
      params: { cycle },
      mountSlot: projector.mountSlot,
      registry,
    })!;
    projector.update({ cycle: cycle + 1 });
    uiHandle.destroy();
    uiHandle.destroy(); // idempotent double destroy
    projector.destroy();
    cardEl.remove();

    // 2. Virtual list mount + reconcile + destroy on shared scroller
    const s = new FakeComment("s:v");
    const e = new FakeComment("/s:v");
    scroller.appendChild(s);
    scroller.appendChild(e);
    const slot = createSlot(s as any, e as any);
    const vh = reconcileVirtual<{ id: string }>(slot, {
      scrollContainer: scroller,
      itemHeight: 28,
      key: (it) => it.id,
      create() {
        const el = new FakeElement("div");
        return {
          root: el as any,
          nodes: {},
          slots: {},
          setVar() {},
          update() {},
          destroy() {
            el.remove();
          },
        };
      },
      update() {},
    });
    vh.reconcile([{ id: `a_${cycle}` }, { id: `b_${cycle}` }]);
    vh.destroy();
    s.remove();
    e.remove();

    // 3. bindInput mount + destroy on shared input
    const b = bindInput(inp, { onInput() {}, onEnter() {}, onBlur() {} });
    b.syncValue(`v_${cycle}`);
    b.destroy();
  }

  unregUi();
  unregSurface();

  assert.equal(activeSurfaceLeases, 0, "all 500 nested surface leases must be released");
  assert.equal(activeUiLeases, 0, "all 500 UI adapter leases must be released");
  assert.equal(activeSlotChildren, 0, "all 500 live slot children must be destroyed");
  assert.equal(totalCuesDelivered, 1000, "every ordered identical cue must be delivered across 500 cycles");
  assert.equal(hostRoot.childNodes.length, 0, "host root must have 0 leftover DOM nodes");
  assert.equal(scroller.childNodes.length, 0, "scroller must have 0 leftover DOM nodes");
  const scrollerListeners = [...scroller.listeners.values()].reduce((acc, set) => acc + set.size, 0);
  const inputListeners = [...inp.listeners.values()].reduce((acc, set) => acc + set.size, 0);
  assert.equal(scrollerListeners, 0, "scroller must have 0 leaked event listeners after 500 cycles");
  assert.equal(inputListeners, 0, "input must have 0 leaked event listeners after 500 cycles");
});

test("20k-row reconcileVirtual preserves pinned editor DOM node across scroll, reorder, filter, resize, and undo", () => {
  interface Row {
    id: string;
    kind: "file" | "renaming" | "outline";
    label: string;
  }
  const heightOf = (r: Row) => (r.kind === "outline" ? 24 : 28);
  const initialRows: Row[] = Array.from({ length: 20_000 }, (_, i) => ({
    id: `row_${i}`,
    kind: i === 4200 ? "renaming" : i % 8 === 0 ? "outline" : "file",
    label: `Row ${i}`,
  }));

  const container = new FakeElement("div");
  const start = new FakeComment("s:stress");
  const end = new FakeComment("/s:stress");
  container.appendChild(start);
  container.appendChild(end);
  const slot = createSlot(start as any, end as any);
  const scroller = new FakeElement("div") as any;
  scroller.clientHeight = 300;
  scroller.scrollTop = 0;

  const nodes = new Map<string, FakeElement>();
  const vh = reconcileVirtual<Row>(slot, {
    scrollContainer: scroller,
    itemHeight: 28,
    gap: 2,
    itemHeightFor: heightOf,
    key: (r) => r.id,
    tag: (r) => r.kind,
    isPinned: (r) => r.kind === "renaming",
    overscan: 2,
    create(item) {
      const root = new FakeElement("div");
      nodes.set(item.id, root);
      return {
        root: root as any,
        nodes: {},
        slots: {},
        setVar() {},
        update(next: any) {
          if (next?.label !== undefined) root.textContent = String(next.label);
        },
        destroy() {
          root.remove();
        },
      };
    },
    update(handle, item) {
      nodes.set(item.id, handle.root as any);
      handle.update({ label: item.label });
    },
  });

  vh.reconcile(initialRows);
  assert.equal(vh.scrollToKey("row_4200"), true);
  const editorNode = nodes.get("row_4200")!;
  assert.ok(editorNode);

  // 1. Scroll 500 rows away -> pinned node identity survives
  scroller.scrollTop += 500 * 30;
  scroller.dispatchEvent({ type: "scroll" });
  assert.equal(nodes.get("row_4200"), editorNode);
  assert.notEqual(editorNode.style.display, "none");

  // 2. Reorder dataset (move row_4200 from index 4200 -> index 1500) -> same DOM node, updated offset!
  const reordered = initialRows.slice();
  const [moved] = reordered.splice(4200, 1);
  reordered.splice(1500, 0, moved!);
  vh.reconcile(reordered);
  assert.equal(nodes.get("row_4200"), editorNode, "pinned editor DOM node must survive reorder");
  assert.notEqual(editorNode.style.display, "none");

  // 3. Resize viewport dynamically (300 -> 640 -> 180) -> liveCount stays bounded & node identity preserved
  scroller.clientHeight = 640;
  vh.reconcile(reordered);
  assert.equal(nodes.get("row_4200"), editorNode);
  assert.ok(vh.liveCount < 40, `expected bounded liveCount after grow resize, got ${vh.liveCount}`);
  scroller.clientHeight = 180;
  vh.reconcile(reordered);
  assert.equal(nodes.get("row_4200"), editorNode);
  assert.ok(vh.liveCount < 25, `expected bounded liveCount after shrink resize, got ${vh.liveCount}`);

  // 4. Filter down to 400 rows (retaining row_4200) -> same DOM node preserved
  const filtered = reordered.filter((r, i) => i < 399 || r.id === "row_4200");
  vh.reconcile(filtered);
  assert.equal(nodes.get("row_4200"), editorNode, "pinned editor DOM node must survive filter");
  assert.notEqual(editorNode.style.display, "none");

  // 5. Undo / restore full 20,000 rows -> same DOM node preserved & liveCount bounded
  vh.reconcile(initialRows);
  assert.equal(nodes.get("row_4200"), editorNode, "pinned editor DOM node must survive undo restore");
  assert.ok(vh.liveCount < 25);

  vh.destroy();
});

test("createWasmContextBridge supports >32 views (bigint u64 & view-name arrays), atomic two-phase notification, and post-disposal fencing", () => {
  let stateA = 0;
  let stateB = 0;
  let highViewVal = "init";
  let rev = 0;
  let coreDisposed = 0;

  const viewSpecs: Record<string, { bit: number | bigint; pull: () => any }> = {
    viewA: { bit: 1n << 0n, pull: () => ({ a: stateA }) },
    viewB: { bit: 1n << 1n, pull: () => ({ b: stateB }) },
  };
  for (let i = 2; i < 40; i += 1) {
    viewSpecs[`v${i}`] = { bit: 1n << BigInt(i), pull: () => i };
  }
  viewSpecs.highView40 = { bit: 1n << 40n, pull: () => ({ tag: highViewVal }) };

  const bridge = createWasmContextBridge(
    {
      dispatch(ev) {
        if (ev === "bumpBoth") {
          stateA += 1;
          stateB += 1;
          rev += 1;
          return { outcome: "accepted", commitRev: rev, dirtyViews: (1n << 0n) | (1n << 1n) };
        }
        if (ev === "bumpHigh") {
          highViewVal = "v40-updated";
          rev += 1;
          return { outcome: "accepted", commitRev: rev, dirtyViews: 1n << 40n };
        }
        if (ev === "reject") {
          return { outcome: "rejected", commitRev: rev, dirtyViews: (1n << 0n) | (1n << 1n) };
        }
        return { outcome: "ignoredStale", commitRev: rev, dirtyViews: [] };
      },
      can_accept: (ev, key) => ev !== "reject" && key !== "locked",
      state_epoch: () => rev,
      commit_revision: () => rev,
      dispose: () => {
        coreDisposed += 1;
      },
    },
    viewSpecs,
  );

  // Atomic two-phase notify: when viewA listener runs, viewB MUST already show the new committed value!
  let observedBDuringA = -1;
  let aCalls = 0;
  let highCalls = 0;
  const heldSnapshotA = bridge.views.viewA();
  bridge.subscribeView("viewA", () => {
    aCalls += 1;
    observedBDuringA = bridge.views.viewB().b;
  });
  bridge.subscribeView("highView40", () => {
    highCalls += 1;
  });

  bridge.send("bumpBoth");
  assert.equal(aCalls, 1);
  assert.equal(observedBDuringA, 1, "viewA listener must observe already-committed viewB (no half-updated tear)");
  assert.equal(heldSnapshotA.a, 0, "previously held owned snapshot must stay immutable across commits");
  assert.equal(bridge.views.viewA().a, 1);
  assert.equal(bridge.getCommitRevision(), 1);

  // >32-bit dirty view mask (bit 40)
  bridge.send("bumpHigh");
  assert.equal(highCalls, 1);
  assert.equal(bridge.views.highView40().tag, "v40-updated");

  // Rejected transition emits 0 notifications and advances 0 revisions
  bridge.send("reject");
  assert.equal(aCalls, 1);
  assert.equal(bridge.getCommitRevision(), 2);

  // Keyed canAccept forwarding
  assert.equal(bridge.canAccept("bumpBoth", "open"), true);
  assert.equal(bridge.canAccept("bumpBoth", "locked"), false);

  // Dispose fences late send / canAccept cleanly and idempotently
  bridge.dispose();
  bridge.dispose();
  assert.equal(coreDisposed, 1);
  assert.equal(bridge.canAccept("bumpBoth"), false);
  bridge.send("bumpBoth");
  assert.equal(aCalls, 1);
});

test("createScheduler batches Phase 1 preFlush -> Phase 2 writes -> Phase 3 reads then writes across M panes", () => {
  const sched = createScheduler();
  const order: string[] = [];

  sched.schedule({
    depth: 0,
    alive: true,
    preFlush() {
      order.push("pre:0");
    },
    flush() {
      order.push("write:0");
      sched.schedulePost({
        read() {
          order.push("postRead:paneA");
        },
        write() {
          order.push("postWrite:paneA");
        },
      });
      sched.schedulePost({
        read() {
          order.push("postRead:paneB");
        },
        write() {
          order.push("postWrite:paneB");
        },
      });
    },
  });
  sched.schedule({
    depth: 1,
    alive: true,
    preFlush() {
      order.push("pre:1");
    },
    flush() {
      order.push("write:1");
    },
  });

  sched.flushSync();
  assert.deepEqual(order, [
    "pre:0",
    "pre:1",
    "write:0",
    "write:1",
    "postRead:paneA",
    "postRead:paneB",
    "postWrite:paneA",
    "postWrite:paneB",
  ]);
});

test("scrollIntoViewNearest adjusts only the nearest scrollable ancestor without invoking native scrollIntoView", () => {
  const outer = new FakeElement("div") as any;
  outer.style.overflowY = "auto";
  outer.clientHeight = 400;
  outer.scrollHeight = 1000;
  outer.scrollTop = 100;

  const strip = new FakeElement("div") as any;
  strip.setAttribute("role", "tablist");
  strip.style.overflowX = "auto";
  strip.clientWidth = 200;
  strip.scrollWidth = 600;
  strip.scrollLeft = 0;
  strip.getBoundingClientRect = () => ({ top: 0, bottom: 40, left: 0, right: 200, width: 200, height: 40 });
  outer.appendChild(strip);

  let nativeCalls = 0;
  const tab = new FakeElement("button") as any;
  tab.isConnected = true;
  tab.getBoundingClientRect = () => ({ top: 0, bottom: 40, left: 260, right: 340, width: 80, height: 40 });
  tab.scrollIntoView = () => {
    nativeCalls += 1;
  };
  strip.appendChild(tab);

  scrollIntoViewNearest(tab);
  assert.equal(nativeCalls, 0, "must not call native scrollIntoView when nearest container handles scrolling");
  assert.equal(strip.scrollLeft, 140, "scrolls horizontal strip to reveal tab");
  assert.equal(outer.scrollTop, 100, "leaves outer split pane untouched");
});

test("pcmCreateScrollport pins to bottom on new content, resists rubber-band/layout clamps, respects upward wheel, and restores prepend anchor", () => {
  const sched = createScheduler();
  let scrollTop = 600;
  let scrollHeight = 1000;
  const clientHeight = 400;

  const viewport = new FakeElement("div") as any;
  viewport.style.overflowY = "auto";
  Object.defineProperty(viewport, "scrollTop", {
    get: () => scrollTop,
    set: (v: number) => {
      scrollTop = Math.max(0, Math.min(v, Math.max(0, scrollHeight - clientHeight)));
    },
  });
  Object.defineProperty(viewport, "scrollHeight", { get: () => scrollHeight });
  Object.defineProperty(viewport, "clientHeight", { get: () => clientHeight });
  viewport.scrollTo = ({ top }: { top: number }) => {
    viewport.scrollTop = top;
  };
  viewport.getBoundingClientRect = () => ({ top: 0, bottom: clientHeight, left: 0, right: 400, width: 400, height: clientHeight });

  const content = new FakeElement("div") as any;
  viewport.appendChild(content);
  const rows: any[] = [0, 1, 2, 3].map((i) => {
    const r = new FakeElement("article") as any;
    r.isConnected = true;
    r.topOffset = i * 250;
    r.getBoundingClientRect = () => ({ top: r.topOffset - scrollTop, bottom: r.topOffset + 250 - scrollTop, left: 0, right: 400, width: 400, height: 250 });
    content.appendChild(r);
    return r;
  });
  Object.defineProperty(content, "children", { get: () => content.childNodes });

  const awayEvents: boolean[] = [];
  const handle: any = {
    root: viewport,
    slots: { timelineSlot: { parent: content, set() {}, clear() {} } },
    update() {},
    destroy() {},
  };
  const rt: any = {
    getViews: () => ({}),
    send() {},
    canAccept: () => true,
    subscribe: () => () => {},
    scheduler: sched,
  };

  const sp = pcmCreateScrollport(handle, "timelineSlot", rt, {
    pin: "bottom",
    onAway: (away) => awayEvents.push(away),
  });

  // Initial mount snaps to bottom via Phase 3
  sp.sync({ scope: "c1", snap: 0, smooth: 0, anchor: false, changed: true });
  sched.flushSync();
  assert.equal(scrollTop, 600);

  // New message arrives while pinned -> snaps to new bottom in Phase 3
  scrollHeight = 1200;
  sp.sync({ scope: "c1", snap: 0, smooth: 0, anchor: false, changed: true });
  sched.flushSync();
  assert.equal(scrollTop, 800);

  // Status collapse clamps scrollTop downward before ResizeObserver while reply grows -> stays pinned
  scrollTop = 700;
  scrollHeight = 1150;
  viewport.dispatchEvent({ type: "scroll" });
  sp.sync({ scope: "c1", snap: 0, smooth: 0, anchor: false, changed: true });
  sched.flushSync();
  assert.equal(scrollTop, 750, "layout clamp does not unpin");

  // User wheels up and reads history -> unpins and emits away=true, new message never steals scroll
  viewport.dispatchEvent({ type: "wheel", deltaY: -60, deltaX: 0, target: viewport });
  scrollTop = 250;
  viewport.dispatchEvent({ type: "scroll" });
  assert.equal(awayEvents.at(-1), true);

  scrollHeight = 1400;
  sp.sync({ scope: "c1", snap: 0, smooth: 0, anchor: false, changed: true });
  sched.flushSync();
  assert.equal(scrollTop, 250, "never steals scroll when reading history");

  // Prepend earlier rows with anchor=true -> false preserves exact anchor row offset
  sp.sync({ scope: "c1", snap: 0, smooth: 0, anchor: true, changed: false });
  sched.flushSync();
  // Simulate 300px prepended above existing rows
  for (const r of rows) r.topOffset += 300;
  scrollHeight = 1700;
  sp.sync({ scope: "c1", snap: 0, smooth: 0, anchor: false, changed: true });
  sched.flushSync();
  assert.equal(scrollTop, 550, "restores exact reading offset after prepend");

  // Smooth Jump-to-Latest re-pins and scrolls to bottom
  sp.sync({ scope: "c1", snap: 0, smooth: 1, anchor: false, changed: false });
  sched.flushSync();
  assert.equal(scrollTop, 1300);
  assert.equal(awayEvents.at(-1), false);

  sp.destroy();
});
