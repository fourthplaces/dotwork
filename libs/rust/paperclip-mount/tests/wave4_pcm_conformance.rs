//! Wave 4.0.2 conformance & cross-tool integration tests for `paperclip-mount` (`.pcm`):
//! 1. Full Omono editorial screen with 3-level nested `each` (`groups -> passages -> citations`),
//!    typed `extern` Prism UI slot, explicit + wildcard bindings, synthetic `approveDisabled`
//!    OR-merging, and LIVE Node execution of BOTH:
//!    - Generated React TSX runtime (4-row `(explicitDisabled, canAccept)` truth table, 3-level
//!      nested React elements, hygienic callback params, `_safeUrl`, `extern` slot)
//!    - Generated Direct-DOM TS runtime mounted against a real `createSlot` / `PcDomHandle`
//!      DOM harness (verifying real DOM nodes — zero `[object Object]` — 3-level rendering,
//!      keyed reorder/update reusing handles, removal destroying grandchildren, real
//!      `setSignalDisabled` calls, and init-failure rollback leaving zero leaked listeners!)
//!      PLUS deterministic golden `binding.evidence.v1` edge & `mounted_instances` verification.
//! 2. Deep typed resolver & parser negative matrix (deep primitive field traversal, unknown
//!    context wildcards, wrong slot port kind, missing fact payload fields, non-collection `each`,
//!    malformed machine targets, bad `key`/`discriminant`/`variant`/`row` fields, multi-context
//!    canonical evidence, `param_order` ordering & validation, automatic `*Disabled` slot collision,
//!    duplicate `from:`, JS-unsafe int literals, manifest-provenance `complete: false`).
//! 3. Real Dotwork `FilesNavPanel` with real manifests & ALL 5 row variants (`folder`, `component`,
//!    `token`, `style`, `file`) including `when` inside a `match` arm (`FnTargetBadge`).
//! 4. End-to-end live Air Rail bridge (`--require-binding-evidence` with ZERO duplicated `.rail`
//!    mounts): root `AddStyleForm` PASS/FAIL `RAIL-DEAD-CONTROL`, nested `when` `AddStyleForm`
//!    missing required signals FAIL `RAIL-DEAD-CONTROL`, stale `.pcm` INCOMPLETE (exit 3), and
//!    bad `.pcm` FAIL all 3 (`RAIL-SECRET-UI`, `RAIL-TAINT-UI-SINK`, `RAIL-WILDCARD-PRIVILEGED`).

use std::path::PathBuf;
use std::process::Command;

use paperclip_mount::{
    compile_pcm, compile_pcm_verified, compile_pcm_verified_with_imports,
    compile_pcm_verified_with_loader, render_binding_evidence_json, CompileError, CompileOptions,
    ImportLoadError, ManifestSource, PcmSource, TargetKind,
};
use serde_json::json;

#[test]
fn editorial_nested_each_wildcards_extern_slot_and_live_both_runtimes() {
    let ui_manifest = json!({
        "schema": "ui.manifest.v1",
        "components": {
            "EditorialScreen": {
                "ports": {
                    "title": { "kind": "prop" },
                    "subtitle": { "kind": "prop" },
                    "docLink": { "kind": "prop" },
                    "groups": { "kind": "slot" },
                    "customBody": { "kind": "slot" },
                    "approve": { "kind": "signal", "required": true },
                    "refresh": { "kind": "signal", "required": false },
                    "renamed": {
                        "kind": "signal",
                        "params": { "a": "string", "send": "string" },
                        "param_order": ["send", "a"],
                        "required": false
                    }
                }
            },
            "CitationChip": {
                "ports": {
                    "label": { "kind": "prop" },
                    "clicked": { "kind": "signal", "required": true }
                }
            },
            "PassageRow": {
                "ports": {
                    "body": { "kind": "prop" },
                    "citations": { "kind": "slot" }
                }
            },
            "GroupCard": {
                "ports": {
                    "heading": { "kind": "prop" },
                    "passages": { "kind": "slot" }
                }
            }
        }
    });

    let machine_manifest = json!({
        "schema": "machine.manifest.v1",
        "context": "editorial",
        "machines": { "flow": { "states": ["ready"] } },
        "types": {
            "Citation": {
                "kind": "struct",
                "fields": { "id": "string", "label": "string" }
            },
            "Passage": {
                "kind": "struct",
                "fields": { "id": "string", "body": "string", "citations": "Citation[]" }
            },
            "Group": {
                "kind": "struct",
                "fields": { "id": "string", "heading": "string", "passages": "Passage[]" }
            }
        },
        "views": {
            "ui": {
                "fields": {
                    "title": "string",
                    "subtitle": "string",
                    "docLink": "string",
                    "isReadOnly": "bool",
                    "selectedId": "string",
                    "richBlocks": "string",
                    "groups": "Group[]"
                }
            }
        },
        "in_facts": [
            { "name": "approveRequested", "fields": { "id": "string" }, "privileged": true },
            { "name": "refresh", "fields": {}, "privileged": false },
            { "name": "openCitation", "fields": { "id": "string" }, "privileged": false },
            { "name": "renameDraft", "fields": { "send": "string", "a": "string" }, "privileged": false }
        ]
    });

    let pcm = r#"
mount EditorialScreen to editorial.flow {
  title <- ui.title | trimLabel
  docLink <- ui.docLink
  approveDisabled <- ui.isReadOnly
  bind ui.*

  on approve -> approveRequested(id: ui.selectedId)
  on renamed -> renameDraft
  on * -> *

  slot customBody extern "@fourthplaces/prism-ui/RichEditorialBody" (from: ui.richBlocks)

  each groups <- ui.groups (key: id) => GroupCard {
    heading <- item.heading
    each passages <- item.passages (key: id) => PassageRow {
      body <- item.body
      each citations <- item.citations (key: id) => CitationChip {
        label <- item.label
        on clicked -> openCitation(item.id)
      }
    }
  }
}
"#;

    let ui_src = ManifestSource::new(
        "ui.manifest.v1.json",
        serde_json::to_vec(&ui_manifest).unwrap(),
    );
    let mach_src = ManifestSource::new(
        "machine.manifest.v1.json",
        serde_json::to_vec(&machine_manifest).unwrap(),
    );

    let react_out = compile_pcm_verified(
        pcm,
        "EditorialScreen.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::React,
    )
    .expect("React editorial mount should compile cleanly");
    let dom_out = compile_pcm_verified(
        pcm,
        "EditorialScreen.pcm",
        &[ui_src],
        &[mach_src],
        TargetKind::Dom,
    )
    .expect("Direct-DOM editorial mount should compile cleanly");

    // Zero `any` and single deduplicated OR-merged `approveDisabled`
    assert!(!react_out.code.contains(": any"), "{}", react_out.code);
    assert!(!dom_out.code.contains(": any"), "{}", dom_out.code);
    let fn_body = react_out
        .code
        .split("export function EditorialScreenMount")
        .nth(1)
        .expect("EditorialScreenMount function");
    assert_eq!(fn_body.matches("approveDisabled:").count(), 1);
    assert!(
        react_out
            .code
            .contains("onRenamed: (_p0?: unknown, _p1?: unknown) => send(\"renameDraft\", { \"send\": _p0, \"a\": _p1 })"),
        "expected hygienic ordered React callback params:\n{}",
        react_out.code
    );

    // Golden deterministic `binding.evidence.v1` verification (complete + provenance + mounted_instances + exact edges!)
    assert_eq!(react_out.evidences.len(), 1);
    let ev = &react_out.evidences[0];
    assert!(ev.complete);
    assert_eq!(ev.provenance.inputs.len(), 3); // pcm + ui + machine
    let inst_names: Vec<(&str, &str)> = ev
        .mounted_instances
        .iter()
        .map(|i| (i.instance.as_str(), i.component.as_str()))
        .collect();
    assert_eq!(
        inst_names,
        vec![
            ("EditorialScreen", "EditorialScreen"),
            ("EditorialScreen.each[groups].GroupCard", "GroupCard"),
            (
                "EditorialScreen.each[groups].GroupCard.each[passages].PassageRow",
                "PassageRow"
            ),
            (
                "EditorialScreen.each[groups].GroupCard.each[passages].PassageRow.each[citations].CitationChip",
                "CitationChip"
            ),
        ]
    );
    let edge_tuples: Vec<(&str, &str, &str, bool)> = ev
        .edges
        .iter()
        .map(|e| (e.kind.as_str(), e.from.as_str(), e.to.as_str(), e.wildcard))
        .collect();
    assert_eq!(
        edge_tuples,
        vec![
            ("prop", "editorial.ui.title", "EditorialScreen.title", false),
            (
                "prop",
                "editorial.ui.docLink",
                "EditorialScreen.docLink",
                false
            ),
            (
                "prop",
                "editorial.ui.isReadOnly",
                "EditorialScreen.approveDisabled",
                false
            ),
            (
                "prop",
                "editorial.ui.subtitle",
                "EditorialScreen.subtitle",
                true
            ),
            (
                "signal_arg",
                "editorial.ui.selectedId",
                "editorial.approveRequested.id",
                false
            ),
            (
                "signal",
                "EditorialScreen.approve",
                "editorial.approveRequested",
                false
            ),
            (
                "signal",
                "EditorialScreen.renamed",
                "editorial.renameDraft",
                false
            ),
            (
                "signal",
                "EditorialScreen.refresh",
                "editorial.refresh",
                true
            ),
            (
                "extern",
                "editorial.ui.richBlocks",
                "EditorialScreen.customBody",
                false
            ),
            (
                "slot",
                "editorial.ui.groups",
                "EditorialScreen.groups",
                false
            ),
            (
                "prop",
                "editorial.ui.groups.item.heading",
                "GroupCard.heading",
                false
            ),
            (
                "slot",
                "editorial.ui.groups.item.passages",
                "GroupCard.passages",
                false
            ),
            (
                "prop",
                "editorial.ui.groups.item.passages.item.body",
                "PassageRow.body",
                false
            ),
            (
                "slot",
                "editorial.ui.groups.item.passages.item.citations",
                "PassageRow.citations",
                false
            ),
            (
                "prop",
                "editorial.ui.groups.item.passages.item.citations.item.label",
                "CitationChip.label",
                false
            ),
            (
                "signal_arg",
                "editorial.ui.groups.item.passages.item.citations.item.id",
                "editorial.openCitation.id",
                false
            ),
            (
                "signal",
                "CitationChip.clicked",
                "editorial.openCitation",
                false
            ),
        ]
    );

    // Execute BOTH generated React AND Direct-DOM modules live in Node!
    let dir = std::env::temp_dir().join(format!("pcm_live_both_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dom_path = dir.join("EditorialScreen.mount.dom.ts");
    let react_path = dir.join("EditorialScreen.mount.ts");
    std::fs::write(&dom_path, &dom_out.code).unwrap();
    // Swap `import * as React from "react"` to a local tiny React createElement shim so Node runs the generated React code live!
    let runnable_react = react_out.code.replace(
        "import * as React from \"react\";",
        "const React = { createElement: (type: unknown, props: Record<string, unknown>) => ({ type, props }) };",
    );
    std::fs::write(&react_path, &runnable_react).unwrap();

    let runner = dir.join("run_both.mjs");
    std::fs::write(
        &runner,
        r##"
import assert from "node:assert/strict";
import { mountEditorialScreenDom } from "./EditorialScreen.mount.dom.ts";
import { EditorialScreenMount } from "./EditorialScreen.mount.ts";

// ── PART A: LIVE DIRECT-DOM EXECUTION AGAINST REAL `createSlot` + `PcDomHandle` CONTRACT ──
class FakeNode {
  constructor(tag, label = "") {
    this.tag = tag;
    this.label = label;
    this.parentNode = null;
    this.children = [];
  }
  insertBefore(node, ref) {
    if (node.parentNode) node.parentNode.removeChild(node);
    node.parentNode = this;
    const idx = ref ? this.children.indexOf(ref) : -1;
    if (idx === -1) this.children.push(node);
    else this.children.splice(idx, 0, node);
  }
  removeChild(node) {
    const idx = this.children.indexOf(node);
    if (idx !== -1) this.children.splice(idx, 1);
    node.parentNode = null;
  }
}

// Mirrors `libs/pc-dom/src/index.ts:createSlot`: plain objects become "[object Object]"!
function createRealSlot(parent) {
  const start = new FakeNode("#comment", "slot-start");
  const end = new FakeNode("#comment", "slot-end");
  parent.insertBefore(start, null);
  parent.insertBefore(end, null);
  const removeBetween = () => {
    const si = parent.children.indexOf(start);
    const ei = parent.children.indexOf(end);
    for (const n of parent.children.slice(si + 1, ei)) parent.removeChild(n);
  };
  return {
    set(value) {
      if (value === undefined || value === null || value === false) { removeBetween(); return; }
      removeBetween();
      const items = Array.isArray(value) ? value : [value];
      for (const n of items) {
        if (n instanceof FakeNode) parent.insertBefore(n, end);
        else parent.insertBefore(new FakeNode("#text", String(n)), end);
      }
    },
    clear() { removeBetween(); },
    contents() {
      const si = parent.children.indexOf(start);
      const ei = parent.children.indexOf(end);
      return parent.children.slice(si + 1, ei);
    }
  };
}

let nextHandleId = 1;
const allHandles = [];
function makePcDomHandle(name, slotNames = []) {
  const id = nextHandleId++;
  const root = new FakeNode(name, `${name}#${id}`);
  const slots = {};
  for (const s of slotNames) slots[s] = createRealSlot(root);
  const sigHandlers = new Map();
  const disabledState = {};
  let lastPatch = null;
  let destroyed = false;
  const h = {
    id, name, root, slots, disabledState,
    get lastPatch() { return lastPatch; },
    get destroyed() { return destroyed; },
    get activeListenerCount() {
      let n = 0; for (const arr of sigHandlers.values()) n += arr.length; return n;
    },
    update(p) { lastPatch = p; },
    onSignal(sig, fn) {
      const arr = sigHandlers.get(sig) ?? [];
      arr.push(fn);
      sigHandlers.set(sig, arr);
      return () => {
        const cur = sigHandlers.get(sig) ?? [];
        const i = cur.indexOf(fn);
        if (i !== -1) cur.splice(i, 1);
      };
    },
    fire(sig, payload) {
      for (const fn of (sigHandlers.get(sig) ?? [])) fn(payload);
    },
    setSignalDisabled(sig, disabled) { disabledState[sig] = disabled; },
    destroy() { destroyed = true; }
  };
  allHandles.push(h);
  return h;
}

const sent = [];
const listeners = new Set();
let canAcceptApprove = true;
let views = {
  ui: {
    title: "  Editorial Draft  ",
    subtitle: "Sub",
    docLink: "\u0001javascript:alert(1)",
    isReadOnly: false,
    selectedId: "doc-42",
    richBlocks: "prose-v1",
    groups: [
      {
        id: "g1", heading: "Group 1",
        passages: [
          { id: "p1", body: "Passage 1", citations: [{ id: "c1", label: "Cite 1" }] }
        ]
      },
      {
        id: "g2", heading: "Group 2",
        passages: [
          { id: "p2", body: "Passage 2", citations: [{ id: "c2", label: "Cite 2" }] }
        ]
      }
    ]
  }
};

const externLifecycle = { mounted: 0, updates: [], destroyed: 0 };
const createdByName = { GroupCard: [], PassageRow: [], CitationChip: [] };
const rootHandle = makePcDomHandle("EditorialScreen", ["groups", "customBody"]);

const dispose = mountEditorialScreenDom(rootHandle, {
  getViews: () => views,
  send: (fact, payload) => sent.push({ fact, payload }),
  canAccept: (fact) => fact === "approveRequested" ? canAcceptApprove : true,
  subscribe: (fn) => { listeners.add(fn); return () => listeners.delete(fn); },
  transforms: { trimLabel: (v) => String(v).trim() },
  components: {
    GroupCard: () => { const h = makePcDomHandle("GroupCard", ["passages"]); createdByName.GroupCard.push(h); return h; },
    PassageRow: () => { const h = makePcDomHandle("PassageRow", ["citations"]); createdByName.PassageRow.push(h); return h; },
    CitationChip: () => { const h = makePcDomHandle("CitationChip", []); createdByName.CitationChip.push(h); return h; }
  },
  externs: {
    "@fourthplaces/prism-ui/RichEditorialBody": (data) => {
      externLifecycle.mounted += 1;
      externLifecycle.updates.push(data);
      return {
        root: new FakeNode("RichEditorialBody", "ext-1"),
        update: (d) => externLifecycle.updates.push(d),
        destroy: () => { externLifecycle.destroyed += 1; }
      };
    }
  }
});

// 1. Real DOM nodes in real SlotHandle (ZERO "[object Object]"!)
const groupNodes = rootHandle.slots.groups.contents();
assert.equal(groupNodes.length, 2);
assert.equal(groupNodes[0].tag, "GroupCard");
assert.equal(groupNodes[1].tag, "GroupCard");
const bodyExtNodes = rootHandle.slots.customBody.contents();
assert.equal(bodyExtNodes.length, 1);
assert.equal(bodyExtNodes[0].tag, "RichEditorialBody");

// 2. 3-level nested DOM nodes + click dispatch
const g1Handle = createdByName.GroupCard[0];
const p1Nodes = g1Handle.slots.passages.contents();
assert.equal(p1Nodes.length, 1);
assert.equal(p1Nodes[0].tag, "PassageRow");
const c1Handle = createdByName.CitationChip[0];
c1Handle.fire("clicked");
assert.deepEqual(sent.at(-1), { fact: "openCitation", payload: { id: "c1" } });

// 3. Sanitized URL + trimmed title
assert.equal(rootHandle.lastPatch.title, "Editorial Draft");
assert.equal(rootHandle.lastPatch.docLink, "about:blank");

// 4. All 4 (explicitDisabled, canAccept) truth-table rows verified on BOTH patch AND real `setSignalDisabled`!
const notify = () => { for (const fn of listeners) fn(); };
const cases = [
  [false, true, false],
  [false, false, true],
  [true, true, true],
  [true, false, true],
];
for (const [isReadOnly, canAcc, expected] of cases) {
  views = { ui: { ...views.ui, isReadOnly } };
  canAcceptApprove = canAcc;
  notify();
  assert.equal(rootHandle.lastPatch.approveDisabled, expected);
  assert.equal(rootHandle.disabledState.approve, expected, `setSignalDisabled mismatch for (${isReadOnly},${canAcc})`);
}

// 5. Keyed reorder + update reuses exact GroupCard handles (NO re-creation!) & updates extern in place!
const g1IdBefore = createdByName.GroupCard[0].id;
const g2IdBefore = createdByName.GroupCard[1].id;
views = {
  ui: {
    ...views.ui,
    richBlocks: "prose-v2",
    groups: [
      { ...views.ui.groups[1], heading: "Group 2 Updated" },
      views.ui.groups[0]
    ]
  }
};
notify();
assert.equal(createdByName.GroupCard.length, 2, "reorder must reuse existing handles");
assert.equal(rootHandle.slots.groups.contents()[0], createdByName.GroupCard[1].root);
assert.equal(rootHandle.slots.groups.contents()[1], createdByName.GroupCard[0].root);
assert.equal(createdByName.GroupCard[1].lastPatch.heading, "Group 2 Updated");
assert.equal(createdByName.GroupCard[0].id, g1IdBefore);
assert.equal(createdByName.GroupCard[1].id, g2IdBefore);
assert.equal(externLifecycle.mounted, 1);
assert.deepEqual(externLifecycle.updates, ["prose-v1", "prose-v2"]);

// 6. Removal destroys removed group AND all its nested passage + citation grandchildren!
views = { ui: { ...views.ui, groups: [views.ui.groups[0]] } };
notify();
assert.equal(createdByName.GroupCard[0].destroyed, true);
assert.equal(createdByName.PassageRow[0].destroyed, true);
assert.equal(createdByName.CitationChip[0].destroyed, true);
assert.equal(createdByName.GroupCard[1].destroyed, false);

// 7. Root dispose destroys remaining children, extern, listeners, and root handle
dispose();
assert.equal(rootHandle.destroyed, true);
assert.equal(createdByName.GroupCard[1].destroyed, true);
assert.equal(externLifecycle.destroyed, 1);
assert.equal(listeners.size, 0);
assert.equal(rootHandle.activeListenerCount, 0);

// 8. Transactional init-failure rollback:
// 8a. Missing transform during initial sync -> 0 callbacks, 0 store subs, AND root handle destroyed (detaching native listeners)!
const rollbackRoot = makePcDomHandle("EditorialScreen", ["groups", "customBody"]);
const rollbackStoreSubs = new Set();
assert.throws(() => {
  mountEditorialScreenDom(rollbackRoot, {
    getViews: () => views,
    send: () => {},
    canAccept: () => true,
    subscribe: (fn) => { rollbackStoreSubs.add(fn); return () => rollbackStoreSubs.delete(fn); },
    transforms: {}, // missing trimLabel throws during initial sync!
    components: {},
    externs: {}
  });
}, /missing required transform "trimLabel"/);
assert.equal(rollbackRoot.activeListenerCount, 0, "init failure must clean up root signal listeners!");
assert.equal(rollbackRoot.destroyed, true, "init failure must destroy owned root handle so native listeners detach!");
assert.equal(rollbackStoreSubs.size, 0, "init failure must not leak store subscriptions!");

// 8b. Throwing on the 2nd root `onSignal` registration -> 1st callback unsubscribed AND root handle destroyed!
const secondSigRoot = makePcDomHandle("EditorialScreen", ["groups", "customBody"]);
const origOnSignal = secondSigRoot.onSignal.bind(secondSigRoot);
let regCount = 0;
secondSigRoot.onSignal = (sig, fn) => {
  regCount += 1;
  if (regCount === 2) throw new Error("boom on 2nd onSignal");
  return origOnSignal(sig, fn);
};
assert.throws(() => {
  mountEditorialScreenDom(secondSigRoot, {
    getViews: () => views,
    send: () => {},
    canAccept: () => true,
    subscribe: () => () => {},
    transforms: { trimLabel: (v) => String(v).trim() },
    components: {},
    externs: {}
  });
}, /boom on 2nd onSignal/);
assert.equal(secondSigRoot.activeListenerCount, 0, "2nd onSignal failure must unsubscribe 1st callback!");
assert.equal(secondSigRoot.destroyed, true, "2nd onSignal failure must destroy root handle!");

// 8c. Throwing inside child `onSignal` -> newly constructed child handle AND parent root handle are BOTH destroyed!
let failingCite = null;
const childFailRoot = makePcDomHandle("EditorialScreen", ["groups", "customBody"]);
assert.throws(() => {
  mountEditorialScreenDom(childFailRoot, {
    getViews: () => views,
    send: () => {},
    canAccept: () => true,
    subscribe: () => () => {},
    transforms: { trimLabel: (v) => String(v).trim() },
    components: {
      GroupCard: () => makePcDomHandle("GroupCard", ["passages"]),
      PassageRow: () => makePcDomHandle("PassageRow", ["citations"]),
      CitationChip: () => {
        failingCite = makePcDomHandle("CitationChip", []);
        failingCite.onSignal = () => { throw new Error("boom on child onSignal"); };
        return failingCite;
      }
    },
    externs: {
      "@fourthplaces/prism-ui/RichEditorialBody": () => ({
        root: new FakeNode("RichEditorialBody", "ext-fail"),
        update: () => {},
        destroy: () => {}
      })
    }
  });
}, /boom on child onSignal/);
assert.equal(failingCite.destroyed, true, "child onSignal failure must destroy newly created child handle!");
assert.equal(childFailRoot.destroyed, true, "child onSignal failure must destroy root handle!");
assert.equal(childFailRoot.activeListenerCount, 0);

// ── PART B: LIVE REACT EXECUTION (TRUTH TABLE + 3-LEVEL TREE + HYGIENIC PARAMS) ──
const reactSent = [];
const Comp = (name) => function MockComp(p) { return { name, p }; };
for (const [isReadOnly, canAcc, expected] of cases) {
  const el = EditorialScreenMount({
    views: {
      ui: {
        title: "  React Draft  ",
        subtitle: "Sub",
        docLink: 12345, // non-string must become "about:blank"!
        isReadOnly,
        selectedId: "doc-99",
        richBlocks: "prose-react",
        groups: [
          {
            id: "rg1", heading: "RG1",
            passages: [{ id: "rp1", body: "RP1", citations: [{ id: "rc1", label: "RC1" }] }]
          }
        ]
      }
    },
    send: (fact, payload) => reactSent.push({ fact, payload }),
    canAccept: (fact) => fact === "approveRequested" ? canAcc : true,
    transforms: { trimLabel: (v) => String(v).trim() },
    components: {
      EditorialScreen: Comp("EditorialScreen"),
      GroupCard: Comp("GroupCard"),
      PassageRow: Comp("PassageRow"),
      CitationChip: Comp("CitationChip")
    },
    externs: {
      "@fourthplaces/prism-ui/RichEditorialBody": Comp("RichEditorialBody")
    }
  });
  assert.equal(el.props.approveDisabled, expected);
  assert.equal(el.props.title, "React Draft");
  assert.equal(el.props.docLink, "about:blank");
  assert.equal(el.props.groups[0].props.passages[0].props.citations[0].props.label, "RC1");
  el.props.onRenamed("first-send-val", "second-a-val");
  assert.deepEqual(reactSent.at(-1), { fact: "renameDraft", payload: { send: "first-send-val", a: "second-a-val" } });
}

console.log("LIVE BOTH RUNTIMES (REACT + REAL PC-DOM SLOT RECONCILER) VERIFIED!");
"##,
    )
    .unwrap();

    let status = Command::new("node")
        .arg("--experimental-strip-types")
        .arg(&runner)
        .current_dir(&dir)
        .output()
        .expect("failed to execute node");
    let stdout = String::from_utf8_lossy(&status.stdout);
    let stderr = String::from_utf8_lossy(&status.stderr);
    assert!(
        status.status.success(),
        "live React + Direct-DOM runtime test failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("LIVE BOTH RUNTIMES"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deep_typed_resolver_parser_and_multi_context_negative_matrix() {
    let ui_manifest = json!({
        "schema": "ui.manifest.v1",
        "components": {
            "DesignerWorkbench": {
                "ports": {
                    "filterQuery": { "kind": "prop" },
                    "layerTree": { "kind": "slot" },
                    "saveDisabled": { "kind": "slot" },
                    "sortRequested": { "kind": "signal", "required": false },
                    "save": { "kind": "signal", "required": false }
                }
            },
            "FolderRow": {
                "ports": {
                    "label": { "kind": "prop" }
                }
            },
            "ChatShell": {
                "ports": {
                    "text": { "kind": "prop" }
                }
            }
        }
    });
    let designer_manifest = json!({
        "schema": "machine.manifest.v1",
        "context": "designer",
        "machines": { "flow": { "states": ["ready"] } },
        "types": {
            "LayerKind": { "kind": "enum", "variants": ["folder", "component"] },
            "LayerRow": {
                "kind": "struct",
                "fields": { "id": "string", "kind": "LayerKind", "label": "string" }
            }
        },
        "views": {
            "ui": { "fields": { "statusText": "string", "tags": "string[]", "show": "bool" } },
            "draft": { "fields": { "filterQuery": "string" } },
            "tree": { "fields": { "rows": "LayerRow[]" } }
        },
        "in_facts": [
            { "name": "filterChanged", "fields": { "value": "string" } },
            { "name": "startRename", "fields": {} },
            { "name": "save", "fields": { "id": "string" } }
        ]
    });
    let chat_manifest = json!({
        "schema": "machine.manifest.v1",
        "context": "chat",
        "machines": { "flow": { "states": ["ready"] } },
        "views": { "ui": { "fields": { "title": "string" } } },
        "in_facts": []
    });
    let composer_manifest = json!({
        "schema": "machine.manifest.v1",
        "context": "composer",
        "machines": { "flow": { "states": ["ready"] } },
        "views": { "draft": { "fields": { "text": "string" } } },
        "in_facts": []
    });

    let ui_src = ManifestSource::new("ui.json", serde_json::to_vec(&ui_manifest).unwrap());
    let des_src = ManifestSource::new("des.json", serde_json::to_vec(&designer_manifest).unwrap());
    let chat_src = ManifestSource::new("chat.json", serde_json::to_vec(&chat_manifest).unwrap());
    let comp_src =
        ManifestSource::new("comp.json", serde_json::to_vec(&composer_manifest).unwrap());

    // 1. Policy boundary: `declassified` forbidden at parse time
    assert!(matches!(
        compile_pcm_verified(
            "mount DesignerWorkbench to designer.flow { filterQuery <- draft.filterQuery | sanitize declassified }",
            "bad.pcm", std::slice::from_ref(&ui_src), std::slice::from_ref(&des_src), TargetKind::React
        ),
        Err(CompileError::Parse(e)) if e.message.contains("declassified")
    ));

    // 2. Duplicate `from:` in extern slot + JS-unsafe integer literal forbidden at parse time
    assert!(matches!(
        compile_pcm_verified(
            "mount DesignerWorkbench to designer.flow { slot layerTree extern \"A\" (from: ui.statusText, from: draft.filterQuery) }",
            "bad.pcm", std::slice::from_ref(&ui_src), std::slice::from_ref(&des_src), TargetKind::React
        ),
        Err(CompileError::Parse(e)) if e.message.contains("duplicate `from:`")
    ));
    assert!(matches!(
        compile_pcm_verified(
            "mount DesignerWorkbench to designer.flow { on sortRequested -> filterChanged(value: 9007199254740993) }",
            "bad.pcm", std::slice::from_ref(&ui_src), std::slice::from_ref(&des_src), TargetKind::React
        ),
        Err(CompileError::Parse(e)) if e.message.contains("safe integer")
    ));

    // 3. Every P1.1 Astra invalid binding is rejected with exact diagnostics!
    let cases: &[(&str, &str)] = &[
        (
            "mount DesignerWorkbench to designer.flow { filterQuery <- draft.filterQuery.missing }",
            "PCM-UNKNOWN-FIELD",
        ),
        (
            "mount DesignerWorkbench to designer.flow { bind nonexistent.ui.* }",
            "PCM-UNKNOWN-MACHINE",
        ),
        (
            "mount DesignerWorkbench to designer.flow { slot filterQuery extern \"panel\" }",
            "PCM-WRONG-PORT-KIND",
        ),
        (
            "mount DesignerWorkbench to designer.flow { on sortRequested -> filterChanged }",
            "PCM-MISSING-FACT-FIELD",
        ),
        (
            "mount DesignerWorkbench to designer.flow { each layerTree <- ui.statusText (key: z) => FolderRow {} }",
            "PCM-NOT-COLLECTION",
        ),
        (
            "mount DesignerWorkbench to designer.flow.extra { filterQuery <- draft.filterQuery }",
            "PCM-INVALID-MACHINE",
        ),
        (
            "mount DesignerWorkbench to designer.flow { on save -> startRename\n slot saveDisabled extern \"Badge\" }",
            "PCM-PORT-COLLISION",
        ),
        (
            "mount DesignerWorkbench to designer.flow { on * -> * }",
            "PCM-MISSING-FACT-FIELD",
        ),
        (
            "mount DesignerWorkbench to designer.flow { each layerTree <- ui.tags (key: xyz) => FolderRow {} }",
            "PCM-UNKNOWN-KEY",
        ),
        (
            "mount DesignerWorkbench to designer.flow { when ui.show mount FolderRow {} }",
            "PCM-UNKNOWN-SLOT",
        ),
        (
            "mount DesignerWorkbench to designer.flow { saveDisabled <- ui.show }",
            "PCM-UNKNOWN-PORT",
        ),
    ];
    for (src, expected_code) in cases {
        let err = compile_pcm_verified(
            src,
            "bad.pcm",
            std::slice::from_ref(&ui_src),
            std::slice::from_ref(&des_src),
            TargetKind::React,
        )
        .expect_err(&format!("expected failure {expected_code} for:\n{src}"));
        match err {
            CompileError::Resolve(ds) => assert!(
                ds.iter().any(|d| d.code == *expected_code),
                "expected {expected_code}, got {ds:?} for:\n{src}"
            ),
            other => panic!("expected Resolve({expected_code}), got {other}"),
        }
    }

    // 4. All 4 invalid identifiers in `each ... match` caught (`key`, `discriminant`, `row.missing`, AND enum `variant`)!
    let bad_match = r#"
mount DesignerWorkbench to designer.flow {
  each layerTree <- tree.rows (key: nope) match typo {
    bogus => FolderRow {
      label <- row.missing
    }
  }
}
"#;
    let err = compile_pcm_verified(
        bad_match,
        "bad_match.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&des_src),
        TargetKind::React,
    )
    .expect_err("bad match must fail");
    if let CompileError::Resolve(ds) = err {
        assert!(ds.iter().any(|d| d.code == "PCM-UNKNOWN-KEY"), "{ds:?}");
        assert!(
            ds.iter()
                .any(|d| d.code == "PCM-UNKNOWN-FIELD" && d.message.contains("match typo")),
            "{ds:?}"
        );
        assert!(
            ds.iter()
                .any(|d| d.code == "PCM-UNKNOWN-FIELD" && d.message.contains("row.missing")),
            "{ds:?}"
        );
    } else {
        panic!("expected Resolve diagnostics");
    }
    let bad_variant = r#"
mount DesignerWorkbench to designer.flow {
  each layerTree <- tree.rows (key: id) match kind {
    bogus => FolderRow {
      label <- row.label
    }
  }
}
"#;
    let err_var = compile_pcm_verified(
        bad_variant,
        "bad_variant.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&des_src),
        TargetKind::React,
    )
    .expect_err("bad match variant must fail");
    if let CompileError::Resolve(ds) = err_var {
        assert!(ds.iter().any(|d| d.code == "PCM-UNKNOWN-VARIANT"), "{ds:?}");
    } else {
        panic!("expected Resolve(PCM-UNKNOWN-VARIANT)");
    }

    // 5. P1.2 Multi-context canonical evidence AND canonical runtime lookup parity!
    let multi_short = compile_pcm_verified(
        "mount ChatShell to chat.flow, composer.flow { text <- draft.text }",
        "ChatShell.pcm",
        std::slice::from_ref(&ui_src),
        &[chat_src.clone(), comp_src.clone()],
        TargetKind::React,
    )
    .expect("unambiguous multi-context mount should resolve");
    let multi_qual = compile_pcm_verified(
        "mount ChatShell to chat.flow, composer.flow { text <- composer.draft.text }",
        "ChatShell.pcm",
        std::slice::from_ref(&ui_src),
        &[chat_src, comp_src],
        TargetKind::React,
    )
    .expect("qualified multi-context mount should resolve");
    assert_eq!(
        multi_short.evidences[0].edges[0].from,
        "composer.draft.text"
    );
    assert_eq!(multi_qual.evidences[0].edges[0].from, "composer.draft.text");
    assert_eq!(
        multi_short.code, multi_qual.code,
        "draft.text and composer.draft.text must produce identical runtime lookups"
    );

    // 6. P1.3 Invalid `param_order` rejected!
    let bad_param_order_ui = json!({
        "schema": "ui.manifest.v1",
        "components": {
            "BadSig": {
                "ports": {
                    "changed": { "kind": "signal", "params": { "a": "string", "b": "string" }, "param_order": ["a", "a"] }
                }
            }
        }
    });
    assert!(matches!(
        compile_pcm(
            "mount BadSig to designer.flow {}",
            &[bad_param_order_ui],
            std::slice::from_ref(&designer_manifest),
            &CompileOptions { pcm_path: "x.pcm".into(), target: TargetKind::React, extra_provenance: vec![] }
        ),
        Err(CompileError::Manifest(msg)) if msg.contains("duplicate parameter")
    ));

    // 7. P1.6 Supplying manifests WITHOUT manifest provenance sets `complete: false`!
    let missing_prov = compile_pcm(
        "mount DesignerWorkbench to designer.flow { filterQuery <- draft.filterQuery }",
        &[ui_manifest],
        &[designer_manifest],
        &CompileOptions {
            pcm_path: "DesignerWorkbench.pcm".into(),
            target: TargetKind::React,
            extra_provenance: vec![],
        },
    )
    .expect("compiles, but must be marked incomplete without manifest provenance");
    assert!(!missing_prov.evidences[0].complete);
}

#[test]
fn real_dotwork_files_nav_panel_all_five_variants_with_match_arm_when_submount() {
    let ui_manifest = json!({
        "schema": "ui.manifest.v1",
        "components": {
            "FilesNavPanel": {
                "ports": {
                    "searchQuery": { "kind": "prop" },
                    "rows": { "kind": "slot" },
                    "searchChanged": { "kind": "signal", "params": { "value": "string" }, "param_order": ["value"], "required": true }
                }
            },
            "FnFolderRow": { "ports": { "label": { "kind": "prop" }, "toggled": { "kind": "signal", "required": true } } },
            "FnComponentRow": {
                "ports": {
                    "label": { "kind": "prop" },
                    "targetBadge": { "kind": "slot" },
                    "selected": { "kind": "signal", "required": true }
                }
            },
            "FnTargetBadge": { "ports": { "label": { "kind": "prop" } } },
            "FnTokenRow": { "ports": { "label": { "kind": "prop" }, "selected": { "kind": "signal", "required": true } } },
            "FnStyleRow": { "ports": { "label": { "kind": "prop" }, "selected": { "kind": "signal", "required": true } } },
            "FnFileRow": { "ports": { "label": { "kind": "prop" }, "opened": { "kind": "signal", "required": true } } }
        }
    });
    let mach_manifest = json!({
        "schema": "machine.manifest.v1",
        "context": "files",
        "machines": { "flow": { "states": ["ready"] } },
        "types": {
            "RowKind": { "kind": "enum", "variants": ["folder", "component", "token", "style", "file"] },
            "NavRow": {
                "kind": "struct",
                "fields": {
                    "id": "string",
                    "kind": "RowKind",
                    "label": "string",
                    "hasTargetBadge": "bool",
                    "targetLabel": "string"
                }
            }
        },
        "views": {
            "ui": { "fields": { "searchQuery": "string", "rows": "NavRow[]" } }
        },
        "in_facts": [
            { "name": "searchChanged", "fields": { "value": "string" } },
            { "name": "toggleFolder", "fields": { "id": "string" } },
            { "name": "selectComponent", "fields": { "id": "string" } },
            { "name": "selectToken", "fields": { "id": "string" } },
            { "name": "selectStyle", "fields": { "id": "string" } },
            { "name": "openFile", "fields": { "id": "string" } }
        ]
    });

    let pcm = r#"
mount FilesNavPanel to files.flow {
  searchQuery <- ui.searchQuery
  on searchChanged -> searchChanged

  each rows <- ui.rows (key: id) match kind {
    folder => FnFolderRow {
      label <- row.label
      on toggled -> toggleFolder(id: row.id)
    }
    component => FnComponentRow {
      label <- row.label
      on selected -> selectComponent(id: row.id)
      when row.hasTargetBadge mount FnTargetBadge at targetBadge {
        label <- row.targetLabel
      }
    }
    token => FnTokenRow {
      label <- row.label
      on selected -> selectToken(id: row.id)
    }
    style => FnStyleRow {
      label <- row.label
      on selected -> selectStyle(id: row.id)
    }
    file => FnFileRow {
      label <- row.label
      on opened -> openFile(id: row.id)
    }
  }
}
"#;

    let ui_src = ManifestSource::new("ui.json", serde_json::to_vec(&ui_manifest).unwrap());
    let mach_src = ManifestSource::new("mach.json", serde_json::to_vec(&mach_manifest).unwrap());

    let react = compile_pcm_verified(
        pcm,
        "FilesNavPanel.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::React,
    )
    .expect("React FilesNavPanel should compile");
    let dom = compile_pcm_verified(
        pcm,
        "FilesNavPanel.pcm",
        &[ui_src],
        &[mach_src],
        TargetKind::Dom,
    )
    .expect("DOM FilesNavPanel should compile");

    for variant in ["folder", "component", "token", "style", "file"] {
        assert!(react.code.contains(&format!("case \"{variant}\":")));
        assert!(dom.code.contains(&format!("case \"{variant}\":")));
    }
    assert!(react.code.contains("FnTargetBadge"), "{}", react.code);
    assert!(dom.code.contains("FnTargetBadge"), "{}", dom.code);
    assert!(react.evidences[0].complete);
    assert_eq!(react.evidences[0].mounted_instances.len(), 7);
}

#[test]
fn wave4_end_to_end_pcm_replaces_rail_mounts_for_root_and_nested_required_signals_in_real_airail() {
    let airail_bin =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../airail/target/debug/rail");
    if !airail_bin.exists() {
        assert!(
            std::env::var("DOTWORK_REQUIRE_AIRAIL").is_err(),
            "DOTWORK_REQUIRE_AIRAIL is set, but Air Rail binary was not found at {}",
            airail_bin.display()
        );
        return;
    }

    let dir = std::env::temp_dir().join(format!("wave4_airail_e2e_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let ui_manifest = json!({
        "schema": "ui.manifest.v1",
        "components": {
            "DesignerShell": {
                "ports": {
                    "addStyleSlot": { "kind": "slot" }
                }
            },
            "AddStyleForm": {
                "ports": {
                    "propName": { "kind": "prop" },
                    "propVal": { "kind": "prop" },
                    "previewHtml": { "kind": "prop", "sink": "raw_html" },
                    "propNameChanged": { "kind": "signal", "params": { "value": "string" }, "param_order": ["value"], "required": true },
                    "propValChanged": { "kind": "signal", "params": { "value": "string" }, "param_order": ["value"], "required": true },
                    "submitted": { "kind": "signal", "params": {}, "param_order": [], "required": true },
                    "cancelled": { "kind": "signal", "params": {}, "param_order": [], "required": true },
                    "deleteAll": { "kind": "signal", "params": {}, "param_order": [], "required": false }
                }
            }
        }
    });
    let mach_manifest = json!({
        "schema": "machine.manifest.v1",
        "context": "designer",
        "machines": { "flow": { "states": ["ready"] } },
        "views": {
            "ui": {
                "fields": {
                    "addingStyle": "bool",
                    "propName": "string",
                    "propVal": "string",
                    "apiKey": "string",
                    "rawMarkdown": "string"
                }
            }
        },
        "in_facts": [
            { "name": "setPropName", "fields": { "value": "string" }, "privileged": false },
            { "name": "setPropVal", "fields": { "value": "string" }, "privileged": false },
            { "name": "submitStyle", "fields": {}, "privileged": false },
            { "name": "cancelStyle", "fields": {}, "privileged": false },
            { "name": "deleteAll", "fields": {}, "privileged": true }
        ]
    });

    let ui_bytes = serde_json::to_vec_pretty(&ui_manifest).unwrap();
    let mach_bytes = serde_json::to_vec_pretty(&mach_manifest).unwrap();
    let ui_path = dir.join("ui.manifest.v1.json");
    let mach_path = dir.join("machine.manifest.v1.json");
    std::fs::write(&ui_path, &ui_bytes).unwrap();
    std::fs::write(&mach_path, &mach_bytes).unwrap();

    let rail_path = dir.join("app.rail");
    std::fs::write(
        &rail_path,
        r#"rail designer_app (version: v1, host: "mothership/v1", mode: closed) {
  cap {
    classify secret: [designer.ui.apiKey]
    taint untrusted: [designer.ui.rawMarkdown]
  }
}
"#,
    )
    .unwrap();

    let ui_src = ManifestSource::new("ui.manifest.v1.json", ui_bytes);
    let mach_src = ManifestSource::new("machine.manifest.v1.json", mach_bytes);

    // 1. Complete root AddStyleForm `.pcm` -> Air Rail PASS!
    let good_pcm = r#"
mount AddStyleForm to designer.flow {
  propName <- ui.propName
  propVal <- ui.propVal
  on propNameChanged -> setPropName
  on propValChanged -> setPropVal
  on submitted -> submitStyle
  on cancelled -> cancelStyle
}
"#;
    let good_pcm_path = dir.join("AddStyleForm.pcm");
    std::fs::write(&good_pcm_path, good_pcm).unwrap();
    let good_compiled = compile_pcm_verified(
        good_pcm,
        "AddStyleForm.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::Dom,
    )
    .unwrap();
    let good_ev_path = dir.join("AddStyleForm.binding.evidence.v1.json");
    std::fs::write(
        &good_ev_path,
        render_binding_evidence_json(&good_compiled.evidences[0]).unwrap(),
    )
    .unwrap();

    let out_ok = Command::new(&airail_bin)
        .args([
            "check",
            rail_path.to_str().unwrap(),
            "--ui",
            ui_path.to_str().unwrap(),
            "--machine",
            mach_path.to_str().unwrap(),
            "--binding",
            good_ev_path.to_str().unwrap(),
            "--require-binding-evidence",
        ])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        out_ok.status.success(),
        "expected PASS (exit {:?}):\nstdout:\n{}\nstderr:\n{}",
        out_ok.status.code(),
        String::from_utf8_lossy(&out_ok.stdout),
        String::from_utf8_lossy(&out_ok.stderr),
    );

    // 2. Nested `when ui.addingStyle mount AddStyleForm at addStyleSlot` missing required signals -> FAIL RAIL-DEAD-CONTROL!
    let nested_dead_pcm = r#"
mount DesignerShell to designer.flow {
  when ui.addingStyle mount AddStyleForm at addStyleSlot {
    propName <- ui.propName
  }
}
"#;
    let nested_pcm_path = dir.join("DesignerShell.pcm");
    std::fs::write(&nested_pcm_path, nested_dead_pcm).unwrap();
    let nested_compiled = compile_pcm_verified(
        nested_dead_pcm,
        "DesignerShell.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::Dom,
    )
    .unwrap();
    let nested_ev_path = dir.join("DesignerShell.binding.evidence.v1.json");
    std::fs::write(
        &nested_ev_path,
        render_binding_evidence_json(&nested_compiled.evidences[0]).unwrap(),
    )
    .unwrap();

    let out_nested = Command::new(&airail_bin)
        .args([
            "check",
            rail_path.to_str().unwrap(),
            "--ui",
            ui_path.to_str().unwrap(),
            "--machine",
            mach_path.to_str().unwrap(),
            "--binding",
            nested_ev_path.to_str().unwrap(),
            "--require-binding-evidence",
        ])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(!out_nested.status.success());
    let nested_output = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out_nested.stdout),
        String::from_utf8_lossy(&out_nested.stderr)
    );
    assert!(
        nested_output.contains("RAIL-DEAD-CONTROL") && nested_output.contains("AddStyleForm"),
        "nested AddStyleForm missing required signals must fail RAIL-DEAD-CONTROL:\n{nested_output}"
    );

    // 3. Stale provenance (tampering AddStyleForm.pcm) -> INCOMPLETE (exit 3)!
    std::fs::write(&good_pcm_path, format!("{good_pcm}\n// tampered\n")).unwrap();
    let out_stale = Command::new(&airail_bin)
        .args([
            "check",
            rail_path.to_str().unwrap(),
            "--ui",
            ui_path.to_str().unwrap(),
            "--machine",
            mach_path.to_str().unwrap(),
            "--binding",
            good_ev_path.to_str().unwrap(),
            "--require-binding-evidence",
        ])
        .current_dir(&dir)
        .output()
        .unwrap();
    let stale_output = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out_stale.stdout),
        String::from_utf8_lossy(&out_stale.stderr)
    );
    assert_eq!(out_stale.status.code(), Some(3), "{stale_output}");
    assert!(
        stale_output.contains("RAIL-PROVENANCE-STALE"),
        "{stale_output}"
    );

    // 4. Bad `.pcm` with secret leak + taint sink + privileged wildcard -> FAIL all 3!
    let bad_pcm = r#"
mount AddStyleForm to designer.flow {
  propName <- ui.apiKey
  previewHtml <- ui.rawMarkdown
  on propNameChanged -> setPropName
  on propValChanged -> setPropVal
  on submitted -> submitStyle
  on cancelled -> cancelStyle
  on * -> *
}
"#;
    let bad_pcm_path = dir.join("BadAddStyleForm.pcm");
    std::fs::write(&bad_pcm_path, bad_pcm).unwrap();
    let bad_compiled = compile_pcm_verified(
        bad_pcm,
        "BadAddStyleForm.pcm",
        &[ui_src],
        &[mach_src],
        TargetKind::React,
    )
    .unwrap();
    let bad_ev_path = dir.join("BadAddStyleForm.binding.evidence.v1.json");
    std::fs::write(
        &bad_ev_path,
        render_binding_evidence_json(&bad_compiled.evidences[0]).unwrap(),
    )
    .unwrap();

    let out_bad = Command::new(&airail_bin)
        .args([
            "check",
            rail_path.to_str().unwrap(),
            "--ui",
            ui_path.to_str().unwrap(),
            "--machine",
            mach_path.to_str().unwrap(),
            "--binding",
            bad_ev_path.to_str().unwrap(),
            "--require-binding-evidence",
        ])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(!out_bad.status.success());
    let bad_output = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out_bad.stdout),
        String::from_utf8_lossy(&out_bad.stderr)
    );
    assert!(bad_output.contains("RAIL-SECRET-UI"), "{bad_output}");
    assert!(bad_output.contains("RAIL-TAINT-UI-SINK"), "{bad_output}");
    assert!(
        bad_output.contains("RAIL-WILDCARD-PRIVILEGED"),
        "{bad_output}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn standalone_match_unconditional_mount_tinkertank_enums_and_pcdom_scheduler_reconcile() {
    let ui_manifest = json!({
        "schema": "ui.manifest.v1",
        "components": {
            "WorkbenchShell": {
                "ports": {
                    "headerSlot": { "kind": "slot" },
                    "previewSlot": { "kind": "slot" },
                    "rowsSlot": { "kind": "slot" },
                    "closed": { "kind": "signal" }
                }
            },
            "HeaderBar": {
                "ports": {
                    "title": { "kind": "prop" }
                }
            },
            "CompPreview": {
                "ports": {
                    "name": { "kind": "prop" },
                    "used": { "kind": "signal" }
                }
            },
            "EmptyPreview": {
                "ports": {
                    "hint": { "kind": "prop" }
                }
            },
            "FolderRow": {
                "ports": {
                    "name": { "kind": "prop" },
                    "toggled": { "kind": "signal" }
                }
            },
            "FileRow": {
                "ports": {
                    "name": { "kind": "prop" },
                    "selected": { "kind": "signal" }
                }
            }
        }
    });

    let machine_manifest = json!({
        "schema": "machine.manifest.v1",
        "context": "wb",
        "machines": { "flow": { "states": ["ready"] } },
        "types": {
            "PreviewKind": { "kind": "enum", "variants": ["component", "empty"] },
            "RowKind": { "kind": "enum", "variants": ["folder", "file"] },
            "RowItem": {
                "kind": "struct",
                "fields": { "id": "string", "kind": "RowKind", "name": "string" }
            }
        },
        "views": {
            "ui": { "fields": { "title": "string" } },
            "preview": { "fields": { "kind": "PreviewKind", "name": "string", "hint": "string" } },
            "list": { "fields": { "rows": "RowItem[]" } }
        },
        "in_facts": [
            { "name": "closed", "fields": {} },
            { "name": "useActive", "fields": {} },
            { "name": "toggleFolder", "fields": { "id": "string" } },
            { "name": "selectFile", "fields": { "id": "string" } }
        ]
    });

    let pcm = r#"
mount WorkbenchShell to wb.flow {
  on closed -> closed
  mount HeaderBar at headerSlot {
    title <- ui.title
  }
  match preview.kind at previewSlot {
    component => mount CompPreview {
      name <- preview.name
      on used -> useActive
    }
    empty => EmptyPreview {
      hint <- preview.hint
    }
  }
  each rowsSlot <- list.rows (key: id) match kind {
    folder => FolderRow {
      name <- row.name
      on toggled -> toggleFolder(id: row.id)
    }
    file => FileRow {
      name <- row.name
      on selected -> selectFile(id: row.id)
    }
  }
}
"#;

    let ui_src = ManifestSource::new(
        "ui.manifest.json",
        serde_json::to_vec(&ui_manifest).unwrap(),
    );
    let mach_src = ManifestSource::new(
        "machine.manifest.json",
        serde_json::to_vec(&machine_manifest).unwrap(),
    );

    // 1. Unknown match variant must fail resolution cleanly with `PCM-UNKNOWN-VARIANT`
    let bad_match_pcm = r#"
mount WorkbenchShell to wb.flow {
  match preview.kind at previewSlot {
    bogus => EmptyPreview { hint <- preview.hint }
  }
}
"#;
    let bad_err = compile_pcm_verified(
        bad_match_pcm,
        "BadMatch.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::Dom,
    )
    .expect_err("unknown match variant must fail resolution");
    assert!(bad_err.to_string().contains("PCM-UNKNOWN-VARIANT"), "{bad_err}");

    // 2. Compile both React & Direct-DOM and verify `mounted_instances` covers nested mount + both match arms!
    let dom_out = compile_pcm_verified(
        pcm,
        "WorkbenchShell.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::Dom,
    )
    .expect("dom compile");
    let react_out = compile_pcm_verified(
        pcm,
        "WorkbenchShell.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::React,
    )
    .expect("react compile");

    let ev = &dom_out.evidences[0];
    let inst_comps: Vec<&str> = ev
        .mounted_instances
        .iter()
        .map(|i| i.component.as_str())
        .collect();
    assert!(inst_comps.contains(&"HeaderBar"), "{inst_comps:?}");
    assert!(inst_comps.contains(&"CompPreview"), "{inst_comps:?}");
    assert!(inst_comps.contains(&"EmptyPreview"), "{inst_comps:?}");
    assert!(inst_comps.contains(&"FolderRow"), "{inst_comps:?}");
    assert!(inst_comps.contains(&"FileRow"), "{inst_comps:?}");

    // 3. Execute BOTH React & Direct-DOM with Tinkertank `{ kind: "..." }` enum objects,
    //    `subscribeView`, `scheduler`, and minimal-move DOM anchor slots!
    let dir = std::env::temp_dir().join(format!("pcm_match_enum_pcdom_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dom_path = dir.join("WorkbenchShell.mount.dom.ts");
    let react_path = dir.join("WorkbenchShell.mount.tsx");
    std::fs::write(&dom_path, &dom_out.code).unwrap();
    std::fs::write(&react_path, &react_out.code).unwrap();

    let runner = dir.join("run.mjs");
    std::fs::write(
        &runner,
        r##"
import assert from "node:assert/strict";
import { mountWorkbenchShellDom } from "./WorkbenchShell.mount.dom.ts";

class FakeDomNode {
  constructor(tag, id) {
    this.tag = tag;
    this.id = id;
    this.parentNode = null;
    this.nextSibling = null;
    this.childNodes = [];
    this.attrs = {};
  }
  getAttribute(k) { return this.attrs[k] ?? null; }
  insertBefore(node, ref) {
    if (node.parentNode) node.parentNode._remove(node);
    const idx = ref ? this.childNodes.indexOf(ref) : -1;
    if (idx === -1) this.childNodes.push(node);
    else this.childNodes.splice(idx, 0, node);
    node.parentNode = this;
    this._relink();
    return node;
  }
  _remove(node) {
    const idx = this.childNodes.indexOf(node);
    if (idx >= 0) this.childNodes.splice(idx, 1);
    node.parentNode = null;
    node.nextSibling = null;
    this._relink();
  }
  _relink() {
    for (let i = 0; i < this.childNodes.length; i++) {
      this.childNodes[i].nextSibling = this.childNodes[i + 1] ?? null;
    }
  }
}

let seq = 0;
function makeAnchoredHandle(comp, slotNames = []) {
  const root = new FakeDomNode(comp, ++seq);
  const slots = {};
  const slotSetCounts = {};
  for (const s of slotNames) {
    const container = new FakeDomNode("slot:" + s, ++seq);
    const start = new FakeDomNode("comment:start", ++seq);
    const end = new FakeDomNode("comment:end", ++seq);
    container.insertBefore(start, null);
    container.insertBefore(end, null);
    slotSetCounts[s] = 0;
    let insertMoves = 0;
    const origInsert = container.insertBefore.bind(container);
    container.insertBefore = (n, r) => { insertMoves += 1; return origInsert(n, r); };
    slots[s] = {
      start,
      end,
      parent: container,
      get insertMoves() { return insertMoves; },
      set(val) {
        slotSetCounts[s] += 1;
        this.clearRaw();
        if (Array.isArray(val)) for (const v of val) container.insertBefore(v, end);
        else if (val) container.insertBefore(val, end);
      },
      clearRaw() {
        for (const c of [...container.childNodes]) {
          if (c !== start && c !== end) container._remove(c);
        }
      },
      clear() { this.clearRaw(); }
    };
  }
  const h = {
    root,
    slots,
    slotSetCounts,
    lastPatch: null,
    destroyed: false,
    update(p) { this.lastPatch = p; },
    destroy() {
      this.destroyed = true;
      if (this.root.parentNode) this.root.parentNode._remove(this.root);
    },
    onSignal() { return () => {}; }
  };
  return h;
}

const created = [];
const rootHandle = makeAnchoredHandle("WorkbenchShell", ["headerSlot", "previewSlot", "rowsSlot"]);
const viewSubs = new Map();
const scheduled = [];
const scheduler = {
  schedule(task) { scheduled.push(task); },
  flushSync() { while (scheduled.length) scheduled.shift().flush(); }
};
let views = {
  ui: { title: "Studio" },
  preview: { kind: { kind: "component" }, name: "Button", hint: "Empty" },
  list: {
    rows: [
      { id: "d1", kind: { kind: "folder" }, name: "kit" },
      { id: "f1", kind: { kind: "file" }, name: "btn.pc" }
    ]
  }
};
const unsub = mountWorkbenchShellDom(rootHandle, {
  getViews: () => views,
  send: () => {},
  canAccept: () => true,
  subscribe: () => () => {},
  subscribeView: (v, cb) => {
    if (!viewSubs.has(v)) viewSubs.set(v, new Set());
    viewSubs.get(v).add(cb);
    return () => viewSubs.get(v).delete(cb);
  },
  scheduler,
  components: {
    HeaderBar: () => { const h = makeAnchoredHandle("HeaderBar"); created.push(h); return h; },
    CompPreview: () => { const h = makeAnchoredHandle("CompPreview"); created.push(h); return h; },
    EmptyPreview: () => { const h = makeAnchoredHandle("EmptyPreview"); created.push(h); return h; },
    FolderRow: () => { const h = makeAnchoredHandle("FolderRow"); created.push(h); return h; },
    FileRow: () => { const h = makeAnchoredHandle("FileRow"); created.push(h); return h; }
  }
});

// Verify per-view subscriptions registered for ui, preview, list!
assert.deepEqual([...viewSubs.keys()].sort(), ["list", "preview", "ui"]);
assert.equal(rootHandle.slotSetCounts.headerSlot, 1);
assert.equal(rootHandle.slotSetCounts.previewSlot, 1);
const initialMoves = rootHandle.slots.rowsSlot.insertMoves;
assert.equal(initialMoves, 2);

// Update title ONLY -> headerSlot MUST NOT re-call set(), rowsSlot MUST perform 0 DOM moves!
views = { ...views, ui: { title: "Studio v2" } };
for (const cb of viewSubs.get("ui")) cb();
scheduler.flushSync();
assert.equal(rootHandle.slotSetCounts.headerSlot, 1, "unconditional mount must not re-set DOM slot on prop update");
assert.equal(rootHandle.slots.rowsSlot.insertMoves, initialMoves, "unchanged keyed rows must do 0 DOM moves");

// Switch Tinkertank enum object `{ kind: "component" } -> { kind: "empty" }` -> destroys CompPreview, mounts EmptyPreview!
const compPrev = created.find((h) => h.root.tag === "CompPreview");
assert.equal(compPrev.destroyed, false);
views = { ...views, preview: { kind: { kind: "empty" }, name: "", hint: "Nothing selected" } };
for (const cb of viewSubs.get("preview")) cb();
scheduler.flushSync();
assert.equal(compPrev.destroyed, true, "match arm switch must destroy previous child handle");
assert.equal(rootHandle.slotSetCounts.previewSlot, 2);

unsub();
assert.equal(rootHandle.destroyed, true);
assert.ok(created.every((h) => h.destroyed), "teardown must recursively destroy all mounted children");
console.log("MATCH + MOUNT + TINKERTANK ENUM + SCHEDULER + ZERO-MOVE RECONCILE OK!");
"##,
    )
    .unwrap();

    let out = Command::new("node")
        .arg("--experimental-strip-types")
        .arg(&runner)
        .current_dir(&dir)
        .output()
        .expect("run node");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "node failed:\nstdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("ZERO-MOVE RECONCILE OK!"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);

    // 4. Verify `--dom-runtime-import` emits compact shared-helper imports instead of inline definitions.
    let imported_out = paperclip_mount::compile_pcm_verified_with_runtime(
        pcm,
        "WorkbenchShell.pcm",
        &[ui_src],
        &[mach_src],
        TargetKind::Dom,
        Some("@example/pc-dom"),
    )
    .expect("dom runtime import compile");
    assert!(
        imported_out.code.contains("from \"@example/pc-dom\";"),
        "expected shared runtime import"
    );
    assert!(
        !imported_out.code.contains("function _getPath("),
        "inline _getPath must be omitted when dom_runtime_import is set"
    );
    assert!(
        imported_out.code.len() + 3000 < dom_out.code.len(),
        "deduplicated mount should be substantially smaller ({} vs {})",
        imported_out.code.len(),
        dom_out.code.len()
    );
}

#[test]
fn wave41_typed_react_contracts_output_provenance_and_real_airail_tamper_e2e() {
    let airail_release =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../airail/target/release/rail");
    let airail_debug =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../airail/target/debug/rail");
    let airail_bin = if airail_release.exists() {
        Some(airail_release)
    } else if airail_debug.exists() {
        Some(airail_debug)
    } else {
        None
    };
    let dir = std::env::temp_dir().join(format!("pcm_wave41_e2e_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let ui_manifest = json!({
        "schema": "ui.manifest.v1",
        "components": {
            "ApprovalScreen": {
                "ports": {
                    "title": { "kind": "prop" },
                    "docsHref": { "kind": "prop", "sink": "url_href" },
                    "approve": { "kind": "signal", "params": {}, "required": true },
                    "rows": { "kind": "slot" },
                    "banner": { "kind": "slot" }
                }
            },
            "ApprovalRow": {
                "ports": {
                    "label": { "kind": "prop" },
                    "revoke": { "kind": "signal", "params": {}, "required": true }
                }
            },
            "BusyBanner": {
                "ports": {
                    "message": { "kind": "prop" }
                }
            },
            "AuditDrawer": {
                "ports": {
                    "summary": { "kind": "prop" },
                    "close": { "kind": "signal", "params": {}, "required": true }
                }
            }
        }
    });

    let mach_manifest = json!({
        "schema": "machine.manifest.v1",
        "context": "review",
        "machines": { "flow": {} },
        "types": {
            "Row": { "kind": "struct", "fields": { "id": "string", "label": "string" } }
        },
        "views": {
            "ui": {
                "fields": {
                    "title": "string",
                    "docsUrl": "string",
                    "busy": "bool",
                    "busyMsg": "string",
                    "summary": "string",
                    "items": "Row[]"
                }
            }
        },
        "in_facts": [
            { "name": "approveRequested", "fields": {}, "privileged": false },
            { "name": "revokeRow", "fields": { "id": "string" }, "privileged": false },
            { "name": "closeDrawer", "fields": {}, "privileged": false }
        ]
    });

    let pcm_src = r#"
mount ApprovalScreen to review.flow {
  title <- ui.title
  docsHref <- ui.docsUrl
  on approve -> approveRequested
  when ui.busy mount BusyBanner at banner {
    message <- ui.busyMsg
  }
  each rows <- ui.items (key: id) => ApprovalRow {
    label <- row.label
    on revoke -> revokeRow(id: row.id)
  }
}

mount AuditDrawer to review.flow {
  summary <- ui.summary
  on close -> closeDrawer
}
"#;

    let ui_bytes = serde_json::to_vec_pretty(&ui_manifest).unwrap();
    let mach_bytes = serde_json::to_vec_pretty(&mach_manifest).unwrap();
    let ui_path = dir.join("ui.manifest.v1.json");
    let mach_path = dir.join("machine.manifest.v1.json");
    let pcm_path = dir.join("Review.pcm");
    std::fs::write(&ui_path, &ui_bytes).unwrap();
    std::fs::write(&mach_path, &mach_bytes).unwrap();
    std::fs::write(&pcm_path, pcm_src).unwrap();

    let ui_src = ManifestSource::new("ui.manifest.v1.json", ui_bytes);
    let mach_src = ManifestSource::new("machine.manifest.v1.json", mach_bytes);
    let mut compiled = compile_pcm_verified(
        pcm_src,
        "Review.pcm",
        &[ui_src],
        &[mach_src],
        TargetKind::React,
    )
    .expect("compile multi-mount Review.pcm");
    let mount_tsx_path = dir.join("Review.mount.tsx");
    compiled.record_output_provenance("Review.mount.tsx");
    std::fs::write(&mount_tsx_path, &compiled.code).unwrap();

    // Verify typed React contracts & zero `any`.
    assert!(
        !compiled.code.contains(": any")
            && !compiled.code.contains("<any>")
            && !compiled.code.contains("as any"),
        "emitted React mount must contain zero `any`:\n{}",
        compiled.code
    );
    assert!(
        compiled.code.contains("export interface PcmMachineHandle<")
            && compiled.code.contains("export interface ApprovalScreenMountComponents {")
            && compiled.code.contains("readonly ApprovalScreen: React.ComponentType<{")
            && compiled.code.contains("readonly ApprovalRow: React.ComponentType<{")
            && compiled.code.contains("readonly BusyBanner: React.ComponentType<{")
            && compiled.code.contains("readonly docsHref: string")
            && compiled.code.contains("readonly approveDisabled: boolean")
            && compiled.code.contains("readonly rows: React.ReactNode")
            && compiled.code.contains("export type ApprovalScreenMountMachine = PcmMachineHandle<")
            && compiled.code.contains("export function ApprovalScreenMachineMount("),
        "missing expected typed React mount contracts:\n{}",
        compiled.code
    );

    // Verify `pcm_components` and `provenance.outputs` on both sibling evidences.
    assert_eq!(compiled.evidences.len(), 2);
    for ev in &compiled.evidences {
        assert_eq!(
            ev.pcm_components,
            vec!["ApprovalScreen".to_string(), "AuditDrawer".to_string()]
        );
        assert_eq!(ev.provenance.outputs.len(), 1);
        assert_eq!(ev.provenance.outputs[0].path, "Review.mount.tsx");
        assert!(ev.provenance.outputs[0].sha256.starts_with("sha256:"));
    }

    let ev0_path = dir.join("ApprovalScreen.react.binding.evidence.v1.json");
    let ev1_path = dir.join("AuditDrawer.react.binding.evidence.v1.json");
    std::fs::write(
        &ev0_path,
        render_binding_evidence_json(&compiled.evidences[0]).unwrap(),
    )
    .unwrap();
    std::fs::write(
        &ev1_path,
        render_binding_evidence_json(&compiled.evidences[1]).unwrap(),
    )
    .unwrap();

    let rail_path = dir.join("policy.rail");
    std::fs::write(
        &rail_path,
        "rail review_app (version: v1, host: \"mothership/v1\", mode: closed) {}\n",
    )
    .unwrap();

    if let Some(airail_bin) = airail_bin {
        // 1. Full set with --expected-pcm + --require-output-provenance -> PASS!
        let pass_out = Command::new(&airail_bin)
            .args([
                "check",
                rail_path.to_str().unwrap(),
                "--ui",
                ui_path.to_str().unwrap(),
                "--machine",
                mach_path.to_str().unwrap(),
                "--binding",
                ev0_path.to_str().unwrap(),
                "--binding",
                ev1_path.to_str().unwrap(),
                "--expected-pcm",
                pcm_path.to_str().unwrap(),
                "--require-binding-evidence",
                "--require-output-provenance",
            ])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(
            pass_out.status.success(),
            "expected PASS with full sibling evidences + valid output provenance:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&pass_out.stdout),
            String::from_utf8_lossy(&pass_out.stderr),
        );

        // 2. Drop 1 of 2 sibling evidence files -> FAIL RAIL-BINDING-INCOMPLETE!
        let drop_out = Command::new(&airail_bin)
            .args([
                "check",
                rail_path.to_str().unwrap(),
                "--ui",
                ui_path.to_str().unwrap(),
                "--machine",
                mach_path.to_str().unwrap(),
                "--binding",
                ev0_path.to_str().unwrap(),
                "--expected-pcm",
                pcm_path.to_str().unwrap(),
                "--require-binding-evidence",
                "--require-output-provenance",
            ])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(!drop_out.status.success());
        let drop_text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&drop_out.stdout),
            String::from_utf8_lossy(&drop_out.stderr)
        );
        assert!(
            drop_text.contains("RAIL-BINDING-INCOMPLETE"),
            "dropping sibling evidence must fail RAIL-BINDING-INCOMPLETE:\n{drop_text}"
        );

        // 3. Tamper 1 byte in Review.mount.tsx on disk -> FAIL RAIL-PROVENANCE-STALE!
        let mut tampered = std::fs::read_to_string(&mount_tsx_path).unwrap();
        tampered.push_str("// tamper\n");
        std::fs::write(&mount_tsx_path, tampered).unwrap();
        let tamper_out = Command::new(&airail_bin)
            .args([
                "check",
                rail_path.to_str().unwrap(),
                "--ui",
                ui_path.to_str().unwrap(),
                "--machine",
                mach_path.to_str().unwrap(),
                "--binding",
                ev0_path.to_str().unwrap(),
                "--binding",
                ev1_path.to_str().unwrap(),
                "--expected-pcm",
                pcm_path.to_str().unwrap(),
                "--require-binding-evidence",
                "--require-output-provenance",
            ])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(!tamper_out.status.success());
        let tamper_text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&tamper_out.stdout),
            String::from_utf8_lossy(&tamper_out.stderr)
        );
        assert!(
            tamper_text.contains("RAIL-PROVENANCE-STALE"),
            "tampering Review.mount.tsx on disk must fail RAIL-PROVENANCE-STALE:\n{tamper_text}"
        );
    } else if std::env::var("DOTWORK_REQUIRE_AIRAIL").as_deref() == Ok("1") {
        panic!("DOTWORK_REQUIRE_AIRAIL=1 set but airail binary was not found");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wave41_multi_context_secondary_fact_routing_and_nested_child_context() {
    let ui_manifest = json!({
        "schema": "ui.manifest.v1",
        "components": {
            "ChatShell": {
                "ports": {
                    "title": { "kind": "prop" },
                    "submit": { "kind": "signal", "params": { "text": "string" }, "param_order": ["text"], "required": true },
                    "toolsSlot": { "kind": "slot" }
                }
            },
            "ToolsPane": {
                "ports": {
                    "activeTool": { "kind": "prop" },
                    "reset": { "kind": "signal", "params": {}, "required": true }
                }
            }
        }
    });
    let chat_mach = json!({
        "schema": "machine.manifest.v1",
        "context": "chat",
        "machines": { "flow": {} },
        "views": {
            "ui": { "fields": { "title": "string", "showTools": "bool" } }
        },
        "in_facts": []
    });
    let composer_mach = json!({
        "schema": "machine.manifest.v1",
        "context": "composer",
        "machines": { "flow": {} },
        "views": {},
        "in_facts": [
            { "name": "sendDraft", "fields": { "text": "string" }, "privileged": false }
        ]
    });
    let tools_mach = json!({
        "schema": "machine.manifest.v1",
        "context": "tools",
        "machines": { "flow": {} },
        "views": {
            "ui": { "fields": { "activeTool": "string" } }
        },
        "in_facts": [
            { "name": "resetTools", "fields": {}, "privileged": false }
        ]
    });
    let pcm = r#"
mount ChatShell to chat.flow, composer.flow {
  title <- chat.ui.title
  on submit -> sendDraft
  when chat.ui.showTools mount ToolsPane to tools.flow at toolsSlot {
    activeTool <- tools.ui.activeTool
    on reset -> resetTools
  }
}
"#;
    let compiled = compile_pcm_verified(
        pcm,
        "ChatShell.pcm",
        &[ManifestSource::new(
            "ui.manifest.v1.json",
            serde_json::to_vec(&ui_manifest).unwrap(),
        )],
        &[
            ManifestSource::new("chat.json", serde_json::to_vec(&chat_mach).unwrap()),
            ManifestSource::new("composer.json", serde_json::to_vec(&composer_mach).unwrap()),
            ManifestSource::new("tools.json", serde_json::to_vec(&tools_mach).unwrap()),
        ],
        TargetKind::React,
    )
    .expect("multi-context + nested child context should compile");

    // 1. Secondary-context unqualified fact routes to `composer.sendDraft`, NOT `chat`!
    assert!(
        compiled.code.contains("send(\"composer.sendDraft\"")
            && compiled.code.contains("!canAccept(\"composer.sendDraft\")")
            && compiled.code.contains("readonly composer: PcmMachineHandle<object, { readonly sendDraft: (payload: { readonly text: string }) => void }>;")
            && compiled.code.contains("readonly chat: PcmMachineHandle<{ readonly ui: () => unknown }, object>;"),
        "secondary-context fact must route to composer, not chat:\n{}",
        compiled.code
    );
    // 2. Nested child mount's own context (`tools`) is collected, subscribed, AND runtime-qualified!
    assert!(
        compiled.code.contains("readonly tools: PcmMachineHandle<{ readonly ui: () => unknown }, { readonly resetTools: () => void }>;")
            && compiled.code.contains("_usePcmSub(machines.tools);")
            && compiled.code.contains("_getPath(views, [\"tools\", \"ui\", \"activeTool\"])")
            && compiled.code.contains("send(\"tools.resetTools\")")
            && compiled.code.contains("!canAccept(\"tools.resetTools\")"),
        "nested child context `tools` must be collected, subscribed, AND qualified at runtime:\n{}",
        compiled.code
    );
    // 3. Concrete manifest prop types (`string`, NOT `never`) + hybrid snapshot+subscribe useSyncExternalStore!
    assert!(
        compiled.code.contains("readonly title: string")
            && compiled.code.contains("readonly activeTool: string")
            && compiled.code.contains("readonly getSnapshot: () => unknown;")
            && compiled.code.contains("React.useSyncExternalStore(sub, getToken, getToken);"),
        "expected manifest-typed props and hybrid snapshot+subscribe useSyncExternalStore:\n{}",
        compiled.code
    );
}

#[test]
fn wave42_row_wildcards_boolean_variants_and_airail_taint_checks() {
    let ui_manifest = json!({
        "schema": "ui.manifest.v1",
        "components": {
            "TrayPopover": {
                "ports": {
                    "hasHubs": { "kind": "variant" },
                    "nonBoolFlag": { "kind": "variant" },
                    "nullableFlag": { "kind": "variant" },
                    "emptyLabel": { "kind": "prop" },
                    "hubs": { "kind": "slot" },
                    "dismissed": { "kind": "signal", "params": {}, "required": true }
                }
            },
            "TrayHubRow": {
                "ports": {
                    "name": { "kind": "prop" },
                    "subtitle": { "kind": "prop" },
                    "docLink": { "kind": "prop", "sink": "url_href" },
                    "active": { "kind": "variant" },
                    "statusWorking": { "kind": "variant" },
                    "stringAsVariant": { "kind": "variant" },
                    "numAsVariant": { "kind": "variant" },
                    "nullableAsVariant": { "kind": "variant" },
                    "selected": { "kind": "signal", "params": {}, "required": true }
                }
            },
            "MatchGroupRow": {
                "ports": {
                    "name": { "kind": "prop" },
                    "active": { "kind": "variant" },
                    "selected": { "kind": "signal", "params": {}, "required": true }
                }
            },
            "VariantOnlyView": {
                "ports": {
                    "hasHubs": { "kind": "variant" },
                    "nonBoolFlag": { "kind": "variant" }
                }
            }
        }
    });

    let machine_manifest = json!({
        "schema": "machine.manifest.v1",
        "context": "tray",
        "machines": { "popover": { "states": ["ready"] } },
        "types": {
            "RowKind": { "kind": "enum", "variants": ["hub", "group"] },
            "HubRow": {
                "kind": "struct",
                "fields": {
                    "hubId": "string",
                    "kind": "RowKind",
                    "name": "string",
                    "subtitle": "string",
                    "customSubtitle": "string",
                    "docLink": "string",
                    "active": "bool",
                    "statusWorking": "boolean",
                    "stringAsVariant": "string",
                    "numAsVariant": "int",
                    "nullableAsVariant": "bool?"
                }
            }
        },
        "views": {
            "ui": {
                "fields": {
                    "hasHubs": "bool",
                    "nonBoolFlag": "string",
                    "nullableFlag": "bool?",
                    "emptyLabel": "string",
                    "rows": "HubRow[]"
                }
            }
        },
        "in_facts": [
            { "name": "dismissed", "fields": {}, "privileged": false },
            { "name": "hubSelected", "fields": { "hubId": "string" }, "privileged": false }
        ]
    });

    let ui_bytes = serde_json::to_vec_pretty(&ui_manifest).unwrap();
    let mach_bytes = serde_json::to_vec_pretty(&machine_manifest).unwrap();
    let ui_src = ManifestSource::new("ui.manifest.v1.json", ui_bytes.clone());
    let mach_src = ManifestSource::new("machine.manifest.v1.json", mach_bytes.clone());

    // 1. Positive: `bind ui.*` expands both `prop` and strict `bool` `variant` (skipping string/bool? variants),
    //    `bind row.*` expands unbound row props & strict `bool` variants while explicit `subtitle <- row.customSubtitle` wins!
    let pcm_row = r#"
mount TrayPopover to tray.popover {
  bind ui.*
  on * -> *

  each hubs <- ui.rows (key: hubId) => TrayHubRow {
    subtitle <- row.customSubtitle
    bind row.*
    on selected -> hubSelected(hubId: row.hubId)
  }
}
"#;
    let dom_out = compile_pcm_verified(
        pcm_row,
        "tray.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::Dom,
    )
    .expect("dom compile with bind ui.* + bind row.* + boolean variants");
    let react_out = compile_pcm_verified(
        pcm_row,
        "tray.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::React,
    )
    .expect("react compile with bind ui.* + bind row.* + boolean variants");

    // Verify Direct-DOM codegen binds boolean variants & row fields, wraps URL sink, and never coerces non-bool variants.
    assert!(
        dom_out.code.contains("patch[\"hasHubs\"] = _getPath(views, [\"ui\", \"hasHubs\"]);")
            && dom_out.code.contains("patch[\"emptyLabel\"] = _getPath(views, [\"ui\", \"emptyLabel\"]);")
            && dom_out.code.contains("patch[\"subtitle\"] = _getPath(_curItem, [\"customSubtitle\"]);")
            && dom_out.code.contains("patch[\"name\"] = _getPath(_curItem, [\"name\"]);")
            && dom_out.code.contains("patch[\"active\"] = _getPath(_curItem, [\"active\"]);")
            && dom_out.code.contains("patch[\"statusWorking\"] = _getPath(_curItem, [\"statusWorking\"]);")
            && dom_out.code.contains("patch[\"docLink\"] = _safeUrl(_getPath(_curItem, [\"docLink\"]));"),
        "missing expected DOM wildcard bindings:\n{}",
        dom_out.code
    );
    for forbidden in ["nonBoolFlag", "nullableFlag", "stringAsVariant", "numAsVariant", "nullableAsVariant"] {
        assert!(
            !dom_out.code.contains(forbidden) && !react_out.code.contains(forbidden),
            "non-bool source field '{forbidden}' must NEVER be coerced into a variant port!"
        );
    }

    // Verify React TSX typed contract & codegen.
    assert!(
        react_out.code.contains("readonly hasHubs: boolean")
            && react_out.code.contains("readonly active: boolean")
            && react_out.code.contains("readonly statusWorking: boolean")
            && react_out.code.contains("readonly docLink: string")
            && react_out.code.contains("active: _getPath(_item_0_0, [\"active\"])")
            && react_out.code.contains("docLink: _safeUrl(_getPath(_item_0_0, [\"docLink\"]))"),
        "missing expected React wildcard bindings/types:\n{}",
        react_out.code
    );

    // Verify `binding.evidence.v1` edges & `expanded_wildcards`.
    let m = &dom_out.mounts[0];
    assert!(
        m.expanded_wildcards
            .contains(&"bind ui.* => TrayPopover.hasHubs <- tray.ui.hasHubs".to_string()),
        "{:?}",
        m.expanded_wildcards
    );
    assert!(
        m.expanded_wildcards
            .contains(&"bind row.* => TrayHubRow.active <- tray.ui.rows.row.active".to_string()),
        "{:?}",
        m.expanded_wildcards
    );
    assert!(
        m.expanded_wildcards
            .contains(&"bind row.* => TrayHubRow.docLink <- tray.ui.rows.row.docLink".to_string()),
        "{:?}",
        m.expanded_wildcards
    );
    let ev = &dom_out.evidences[0];
    let has_edge = |from: &str, to: &str, wc: bool, pat: Option<&str>, sink: Option<&str>| {
        ev.edges.iter().any(|e| {
            e.kind == "prop"
                && e.from == from
                && e.to == to
                && e.wildcard == wc
                && e.wildcard_pattern.as_deref() == pat
                && e.sink.as_deref() == sink
        })
    };
    assert!(has_edge("tray.ui.hasHubs", "TrayPopover.hasHubs", true, Some("bind ui.*"), None));
    assert!(has_edge("tray.ui.emptyLabel", "TrayPopover.emptyLabel", true, Some("bind ui.*"), None));
    assert!(has_edge("tray.ui.rows.row.customSubtitle", "TrayHubRow.subtitle", false, None, None));
    assert!(has_edge("tray.ui.rows.row.name", "TrayHubRow.name", true, Some("bind row.*"), None));
    assert!(has_edge("tray.ui.rows.row.active", "TrayHubRow.active", true, Some("bind row.*"), None));
    assert!(has_edge("tray.ui.rows.row.statusWorking", "TrayHubRow.statusWorking", true, Some("bind row.*"), None));
    assert!(has_edge("tray.ui.rows.row.docLink", "TrayHubRow.docLink", true, Some("bind row.*"), Some("url_href")));

    // 2. Positive: `bind item.*` inside `each ... match` + variant-only `bind ui.*` does NOT trigger `PCM-WILDCARD-EMPTY`!
    let pcm_item_match = r#"
mount TrayPopover to tray.popover {
  bind ui.*
  on * -> *
  each hubs <- ui.rows (key: hubId) match kind {
    hub => TrayHubRow {
      bind item.*
      on selected -> hubSelected(hubId: item.hubId)
    }
    group => MatchGroupRow {
      bind item.*
      on selected -> hubSelected(hubId: item.hubId)
    }
  }
}

mount VariantOnlyView to tray.popover {
  bind ui.*
}
"#;
    let item_out = compile_pcm_verified(
        pcm_item_match,
        "tray_match.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::Dom,
    )
    .expect("bind item.* inside match + variant-only bind ui.* should compile");
    assert!(
        item_out.evidences[0].edges.iter().any(|e| {
            e.from == "tray.ui.rows.item.active"
                && e.to == "MatchGroupRow.active"
                && e.wildcard
                && e.wildcard_pattern.as_deref() == Some("bind item.*")
        }),
        "{:?}",
        item_out.evidences[0].edges
    );
    assert!(
        item_out.evidences[1].edges.len() == 1
            && item_out.evidences[1].edges[0].to == "VariantOnlyView.hasHubs"
            && item_out.evidences[1].edges[0].wildcard,
        "{:?}",
        item_out.evidences[1].edges
    );

    // 3. Negative checks:
    //    a) `bind row.*` / `bind item.*` outside `each` -> `PCM-WILDCARD-UNRESOLVED`
    //    b) `bind row.*` with 0 unbound matches -> `PCM-WILDCARD-EMPTY`
    //    c) `bind ui.*` matching ONLY non-bool variants -> `PCM-WILDCARD-EMPTY`
    //    d) `bind row.*` + `bind item.*` in same block -> `PCM-DUPLICATE-WILDCARD`
    let neg_cases: &[(&str, &str)] = &[
        (
            "mount TrayPopover to tray.popover { bind row.* on * -> * }",
            "PCM-WILDCARD-UNRESOLVED",
        ),
        (
            "mount TrayPopover to tray.popover { bind item.* on * -> * }",
            "PCM-WILDCARD-UNRESOLVED",
        ),
        (
            r#"mount TrayPopover to tray.popover {
                 on * -> *
                 each hubs <- ui.rows (key: hubId) => MatchGroupRow {
                   name <- row.name
                   active <- row.active
                   bind row.*
                   on selected -> hubSelected(hubId: row.hubId)
                 }
               }"#,
            "PCM-WILDCARD-EMPTY",
        ),
        (
            r#"mount VariantOnlyView to tray.popover {
                 hasHubs <- ui.hasHubs
                 bind ui.*
               }"#,
            "PCM-WILDCARD-EMPTY",
        ),
        (
            r#"mount TrayPopover to tray.popover {
                 on * -> *
                 each hubs <- ui.rows (key: hubId) => MatchGroupRow {
                   bind row.*
                   bind item.*
                   on selected -> hubSelected(hubId: row.hubId)
                 }
               }"#,
            "PCM-DUPLICATE-WILDCARD",
        ),
    ];
    for (src, expected_code) in neg_cases {
        let err = compile_pcm_verified(
            src,
            "neg.pcm",
            std::slice::from_ref(&ui_src),
            std::slice::from_ref(&mach_src),
            TargetKind::Dom,
        )
        .expect_err("expected negative wildcard diagnostic");
        match err {
            CompileError::Resolve(ds) => assert!(
                ds.iter().any(|d| d.code == *expected_code),
                "expected {expected_code}, got {ds:?} for:\n{src}"
            ),
            other => panic!("expected Resolve({expected_code}), got {other:?}"),
        }
    }

    // 4. Real Air Rail end-to-end verification on wildcard-expanded `bind row.*` + boolean `variant` bindings:
    //    clean PASS, untrusted `docLink` -> FAIL `RAIL-TAINT-UI-SINK`, secret `hasHubs` -> FAIL `RAIL-SECRET-UI`!
    let airail_release =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../airail/target/release/rail");
    let airail_debug =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../airail/target/debug/rail");
    let airail_bin = if airail_release.exists() {
        Some(airail_release)
    } else if airail_debug.exists() {
        Some(airail_debug)
    } else {
        None
    };
    if let Some(airail_bin) = airail_bin {
        let dir = std::env::temp_dir().join(format!("pcm_wave42_row_airail_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ui_path = dir.join("ui.manifest.v1.json");
        let mach_path = dir.join("machine.manifest.v1.json");
        let pcm_path = dir.join("tray.pcm");
        let ev_path = dir.join("TrayPopover.dom.binding.evidence.v1.json");
        std::fs::write(&ui_path, &ui_bytes).unwrap();
        std::fs::write(&mach_path, &mach_bytes).unwrap();
        std::fs::write(&pcm_path, pcm_row).unwrap();
        std::fs::write(&ev_path, render_binding_evidence_json(&dom_out.evidences[0]).unwrap())
            .unwrap();

        // 4a. Clean policy -> PASS
        let clean_rail = dir.join("clean.rail");
        std::fs::write(
            &clean_rail,
            "rail tray_clean (version: v1, host: \"mothership/v1\", mode: closed) {}\n",
        )
        .unwrap();
        let pass_out = Command::new(&airail_bin)
            .args([
                "check",
                clean_rail.to_str().unwrap(),
                "--ui",
                ui_path.to_str().unwrap(),
                "--machine",
                mach_path.to_str().unwrap(),
                "--binding",
                ev_path.to_str().unwrap(),
                "--require-binding-evidence",
            ])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(
            pass_out.status.success(),
            "clean bind ui.* + bind row.* evidence should PASS Air Rail:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&pass_out.stdout),
            String::from_utf8_lossy(&pass_out.stderr)
        );

        // 4b. Tainted row `docLink` (expanded via `bind row.*`) + classified secret `hasHubs` (expanded via `bind ui.*` variant) -> FAIL BOTH!
        let taint_rail = dir.join("taint.rail");
        std::fs::write(
            &taint_rail,
            r#"rail tray_taint (version: v1, host: "mothership/v1", mode: closed) {
  cap {
    taint untrusted: [tray.ui.rows.row.docLink]
    classify secret: [tray.ui.hasHubs]
  }
}
"#,
        )
        .unwrap();
        let fail_out = Command::new(&airail_bin)
            .args([
                "check",
                taint_rail.to_str().unwrap(),
                "--ui",
                ui_path.to_str().unwrap(),
                "--machine",
                mach_path.to_str().unwrap(),
                "--binding",
                ev_path.to_str().unwrap(),
                "--require-binding-evidence",
            ])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(!fail_out.status.success());
        let fail_text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&fail_out.stdout),
            String::from_utf8_lossy(&fail_out.stderr)
        );
        assert!(
            fail_text.contains("RAIL-TAINT-UI-SINK") && fail_text.contains("RAIL-SECRET-UI"),
            "expected RAIL-TAINT-UI-SINK (bind row.*) AND RAIL-SECRET-UI (bind ui.* variant), got:\n{fail_text}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn wave42_composable_multifile_submounts_provenance_and_security_rejection() {
    let ui_manifest = json!({
        "schema": "ui.manifest.v1",
        "components": {
            "ZenWindow": {
                "ports": {
                    "showPreview": { "kind": "variant" },
                    "title": { "kind": "prop" },
                    "chatSlot": { "kind": "slot" },
                    "previewSlot": { "kind": "slot" },
                    "overlaysSlot": { "kind": "slot" }
                }
            },
            "ZenChatColumn": {
                "ports": {
                    "chatTitle": { "kind": "prop" },
                    "isWorking": { "kind": "variant" },
                    "badgeSlot": { "kind": "slot" },
                    "sendClicked": { "kind": "signal", "params": {}, "required": true }
                }
            },
            "ZenPreviewPane": {
                "ports": {
                    "previewLabel": { "kind": "prop" },
                    "badgeSlot": { "kind": "slot" }
                }
            },
            "ZenOverlays": {
                "ports": {
                    "modalOpen": { "kind": "variant" },
                    "dismiss": { "kind": "signal", "params": {}, "required": true }
                }
            },
            "StatusChip": {
                "ports": {
                    "statusText": { "kind": "prop" }
                }
            }
        }
    });

    let shell_mach = json!({
        "schema": "machine.manifest.v1",
        "context": "zenShell",
        "machines": { "shell": {} },
        "views": {
            "ui": {
                "fields": {
                    "title": "string",
                    "showPreview": "bool",
                    "chatTitle": "string",
                    "isWorking": "bool",
                    "previewLabel": "string",
                    "statusText": "string"
                }
            }
        },
        "in_facts": [
            { "name": "composerSubmitted", "fields": {}, "privileged": false }
        ]
    });
    let workspace_mach = json!({
        "schema": "machine.manifest.v1",
        "context": "zen",
        "machines": { "workspace": {} },
        "views": {},
        "in_facts": []
    });
    let overlay_mach = json!({
        "schema": "machine.manifest.v1",
        "context": "overlay",
        "machines": { "modal": {} },
        "views": {
            "ui": { "fields": { "modalOpen": "bool" } }
        },
        "in_facts": [
            { "name": "dismissOverlay", "fields": {}, "privileged": false }
        ]
    });

    let ui_src = ManifestSource::new("ui.json", serde_json::to_vec(&ui_manifest).unwrap());
    let mach_srcs = vec![
        ManifestSource::new("zenShell.json", serde_json::to_vec(&shell_mach).unwrap()),
        ManifestSource::new("zen.json", serde_json::to_vec(&workspace_mach).unwrap()),
        ManifestSource::new("overlay.json", serde_json::to_vec(&overlay_mach).unwrap()),
    ];

    let root_src = r#"
import "./zen/chat.pcm" as ChatPanel
import "./zen/preview.pcm" as PreviewPanel
import "./zen/overlays.pcm" as OverlaysPanel

mount ZenWindow to zenShell.shell, zen.workspace, overlay.modal {
  bind zenShell.ui.*
  mount ChatPanel at chatSlot
  when zenShell.ui.showPreview mount PreviewPanel at previewSlot
  mount OverlaysPanel at overlaysSlot
}
"#;
    // Declares explicit `<ctx>.<machine>` subset AND transitively imports `./shared/badge.pcm`.
    let chat_src = r#"
import "./shared/badge.pcm" as StatusBadge

submount ChatPanel: ZenChatColumn to zenShell.shell, zen.workspace {
  bind zenShell.ui.*
  on sendClicked -> zenShell.composerSubmitted
  mount StatusBadge at badgeSlot
}
"#;
    // Declares bare `<ctx>` subset (`to zenShell`) AND shares `./shared/badge.pcm` (diamond DAG).
    let preview_src = r#"
import "./shared/badge.pcm" as StatusBadge

submount PreviewPanel: ZenPreviewPane to zenShell {
  previewLabel <- zenShell.ui.previewLabel
  mount StatusBadge at badgeSlot
}
"#;
    // Inherits all parent contexts (no `to` clause).
    let overlays_src = r#"
submount OverlaysPanel: ZenOverlays {
  bind overlay.ui.*
  on dismiss -> overlay.dismissOverlay
}
"#;
    let badge_src = r#"
submount StatusBadge: StatusChip {
  statusText <- zenShell.ui.statusText
}
"#;

    let root_pcm = PcmSource::new("mounts/zen.pcm", root_src);
    let imports = vec![
        PcmSource::new("mounts/zen/chat.pcm", chat_src),
        PcmSource::new("mounts/zen/preview.pcm", preview_src),
        PcmSource::new("mounts/zen/overlays.pcm", overlays_src),
        PcmSource::new("mounts/zen/shared/badge.pcm", badge_src),
    ];

    let dom_out = compile_pcm_verified_with_imports(
        &root_pcm,
        &imports,
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::Dom,
        Some("@dotwork/pc-dom"),
    )
    .expect("multi-file DOM compile should succeed");
    let react_out = compile_pcm_verified_with_imports(
        &root_pcm,
        &imports,
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::React,
        None,
    )
    .expect("multi-file React compile should succeed");

    // 1. Real UI component names emitted (NEVER alias names like ChatPanel/StatusBadge),
    //    context-qualified views subscribed properly even on single-context subset submounts!
    for code in [&dom_out.code, &react_out.code] {
        assert!(!code.contains("ChatPanel"), "alias leaked into codegen:\n{code}");
        assert!(!code.contains("PreviewPanel"), "alias leaked into codegen:\n{code}");
        assert!(!code.contains("OverlaysPanel"), "alias leaked into codegen:\n{code}");
        assert!(!code.contains("StatusBadge"), "alias leaked into codegen:\n{code}");
        assert!(code.contains("ZenChatColumn") && code.contains("ZenPreviewPane") && code.contains("ZenOverlays") && code.contains("StatusChip"));
    }
    assert!(
        dom_out
            .code
            .contains("const _viewNames: readonly string[] = [\"overlay.ui\", \"zenShell.ui\"];"),
        "expected fully qualified view subscriptions across multi-file submounts:\n{}",
        dom_out.code
    );

    // 2. `binding.evidence.v1` declares owning `source` AND cryptographically binds root `.pcm`
    //    plus ALL 4 imported `.pcm` fragments in pure flat `provenance.inputs`!
    let ev = &dom_out.evidences[0];
    assert!(ev.complete);
    assert_eq!(ev.source, "mounts/zen.pcm");
    let pcm_inputs: Vec<(&str, &str)> = ev
        .provenance
        .inputs
        .iter()
        .filter(|i| i.path.ends_with(".pcm"))
        .map(|i| (i.path.as_str(), i.sha256.as_str()))
        .collect();
    assert_eq!(pcm_inputs.len(), 5, "expected root + 4 imported .pcm fragments: {pcm_inputs:?}");
    assert_eq!(pcm_inputs[0].0, "mounts/zen.pcm");
    let frag_paths: Vec<&str> = pcm_inputs[1..].iter().map(|(p, _)| *p).collect();
    assert_eq!(
        frag_paths,
        vec![
            "mounts/zen/chat.pcm",
            "mounts/zen/overlays.pcm",
            "mounts/zen/preview.pcm",
            "mounts/zen/shared/badge.pcm",
        ]
    );
    assert!(pcm_inputs.iter().all(|(_, sha)| sha.starts_with("sha256:")));

    // Mutating 1 byte in a transitive fragment changes its SHA-256 in provenance!
    let mut modified_imports = imports.clone();
    modified_imports[3].src.push_str("\n// edited\n");
    let dom_out_mod = compile_pcm_verified_with_imports(
        &root_pcm,
        &modified_imports,
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::Dom,
        None,
    )
    .expect("modified fragment compile");
    let old_badge_sha = ev
        .provenance
        .inputs
        .iter()
        .find(|i| i.path == "mounts/zen/shared/badge.pcm")
        .unwrap()
        .sha256
        .clone();
    let new_badge_sha = dom_out_mod.evidences[0]
        .provenance
        .inputs
        .iter()
        .find(|i| i.path == "mounts/zen/shared/badge.pcm")
        .unwrap()
        .sha256
        .clone();
    assert_ne!(old_badge_sha, new_badge_sha);

    // Mounted instances cover all expanded fragments (including shared diamond StatusChip mounted twice!).
    let insts: Vec<(&str, &str)> = ev
        .mounted_instances
        .iter()
        .map(|i| (i.instance.as_str(), i.component.as_str()))
        .collect();
    assert!(insts.contains(&("ZenWindow.mount[chatSlot].ZenChatColumn", "ZenChatColumn")));
    assert!(insts.contains(&(
        "ZenWindow.mount[chatSlot].ZenChatColumn.mount[badgeSlot].StatusChip",
        "StatusChip"
    )));
    assert!(insts.contains(&("ZenWindow.when[previewSlot].ZenPreviewPane", "ZenPreviewPane")));
    assert!(insts.contains(&(
        "ZenWindow.when[previewSlot].ZenPreviewPane.mount[badgeSlot].StatusChip",
        "StatusChip"
    )));
    assert!(insts.contains(&("ZenWindow.mount[overlaysSlot].ZenOverlays", "ZenOverlays")));

    // 3. Negative security & validation tests:
    //    a) `..` escaping workspace root, absolute path, backslash, non-relative, non-.pcm -> `PCM-IMPORT-ESCAPE`
    for bad_spec in [
        "../../escape.pcm",
        "/etc/passwd.pcm",
        ".\\\\zen\\\\chat.pcm",
        "zen/chat.pcm",
        "./zen/chat.txt",
    ] {
        let bad_root = PcmSource::new(
            "mounts/zen.pcm",
            format!("import \"{bad_spec}\" as X\nmount ZenWindow to zenShell.shell {{ mount X at chatSlot }}"),
        );
        let err = compile_pcm_verified_with_imports(
            &bad_root,
            &[],
            std::slice::from_ref(&ui_src),
            &mach_srcs,
            TargetKind::Dom,
            None,
        )
        .expect_err("bad import path must fail");
        assert!(
            err.to_string().contains("PCM-IMPORT-ESCAPE"),
            "expected PCM-IMPORT-ESCAPE for '{bad_spec}', got: {err}"
        );
    }

    //    b) Direct self-import cycle & mutual 2-file cycle -> `PCM-IMPORT-CYCLE`
    let self_cycle = PcmSource::new(
        "mounts/a.pcm",
        "import \"./a.pcm\" as SelfRef\nmount ZenWindow to zenShell.shell { mount SelfRef at chatSlot }",
    );
    let self_err = compile_pcm_verified_with_imports(
        &self_cycle,
        &[],
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::Dom,
        None,
    )
    .expect_err("self-import cycle must fail");
    assert!(self_err.to_string().contains("PCM-IMPORT-CYCLE"), "{self_err}");

    let cyc_root = PcmSource::new(
        "mounts/a.pcm",
        "import \"./b.pcm\" as B\nmount ZenWindow to zenShell.shell { mount B at chatSlot }",
    );
    let cyc_b = PcmSource::new(
        "mounts/b.pcm",
        "import \"./a.pcm\" as A\nsubmount B: ZenChatColumn { mount A at badgeSlot }",
    );
    let cyc_err = compile_pcm_verified_with_imports(
        &cyc_root,
        &[cyc_b],
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::Dom,
        None,
    )
    .expect_err("2-file import cycle must fail");
    assert!(cyc_err.to_string().contains("PCM-IMPORT-CYCLE"), "{cyc_err}");

    //    c) Submount requiring unmounted context -> `PCM-SUBMOUNT-CONTEXT`
    let bad_ctx_root = PcmSource::new(
        "mounts/zen.pcm",
        "import \"./zen/bad.pcm\" as BadPanel\nmount ZenWindow to zenShell.shell { mount BadPanel at overlaysSlot }",
    );
    let bad_ctx_frag = PcmSource::new(
        "mounts/zen/bad.pcm",
        "submount BadPanel: ZenOverlays to overlay.modal { bind overlay.ui.* }",
    );
    let bad_ctx_err = compile_pcm_verified_with_imports(
        &bad_ctx_root,
        &[bad_ctx_frag],
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::Dom,
        None,
    )
    .expect_err("submount requiring unmounted context must fail");
    assert!(
        bad_ctx_err.to_string().contains("PCM-SUBMOUNT-CONTEXT"),
        "{bad_ctx_err}"
    );

    //    d) Submount restricted to `to zenShell` cannot reach parent's `overlay` context!
    let scope_leak_root = PcmSource::new(
        "mounts/zen.pcm",
        "import \"./zen/leak.pcm\" as LeakPanel\nmount ZenWindow to zenShell.shell, overlay.modal { mount LeakPanel at overlaysSlot }",
    );
    let scope_leak_frag = PcmSource::new(
        "mounts/zen/leak.pcm",
        "submount LeakPanel: ZenOverlays to zenShell { modalOpen <- overlay.ui.modalOpen }",
    );
    let leak_err = compile_pcm_verified_with_imports(
        &scope_leak_root,
        &[scope_leak_frag],
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::Dom,
        None,
    )
    .expect_err("submount scoped to zenShell must not access overlay");
    assert!(
        leak_err.to_string().contains("PCM-UNKNOWN-VIEW"),
        "{leak_err}"
    );

    //    e) Inline `{ ... }` body at submount mount site -> `PCM-SUBMOUNT-INLINE-BODY`
    let inline_body_root = PcmSource::new(
        "mounts/zen.pcm",
        "import \"./zen/overlays.pcm\" as OverlaysPanel\nmount ZenWindow to zenShell.shell, overlay.modal { mount OverlaysPanel at overlaysSlot {} }",
    );
    let inline_body_err = compile_pcm_verified_with_imports(
        &inline_body_root,
        &[PcmSource::new("mounts/zen/overlays.pcm", overlays_src)],
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::Dom,
        None,
    )
    .expect_err("inline body on submount reference must fail");
    assert!(
        inline_body_err.to_string().contains("PCM-SUBMOUNT-INLINE-BODY"),
        "{inline_body_err}"
    );

    //    f) Fragment-only file compiled as root -> `PCM-FRAGMENT-ONLY`
    let frag_only_err = compile_pcm_verified(
        overlays_src,
        "mounts/zen/overlays.pcm",
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::Dom,
    )
    .expect_err("fragment-only file compiled as root must fail");
    assert!(
        frag_only_err.to_string().contains("PCM-FRAGMENT-ONLY"),
        "{frag_only_err}"
    );

    //    g) Hybrid imported file declaring top-level `mount` alongside `submount` -> `PCM-IMPORT-HAS-MOUNT`
    let hybrid_root = PcmSource::new(
        "mounts/zen.pcm",
        "import \"./zen/hybrid.pcm\" as OverlaysPanel\nmount ZenWindow to zenShell.shell, overlay.modal { mount OverlaysPanel at overlaysSlot }",
    );
    let hybrid_frag = PcmSource::new(
        "mounts/zen/hybrid.pcm",
        "submount OverlaysPanel: ZenOverlays { bind overlay.ui.* }\nmount ZenWindow to zenShell.shell { title <- zenShell.ui.title }",
    );
    let hybrid_err = compile_pcm_verified_with_imports(
        &hybrid_root,
        &[hybrid_frag],
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::Dom,
        None,
    )
    .expect_err("imported fragment containing top-level mount must fail");
    assert!(
        hybrid_err.to_string().contains("PCM-IMPORT-HAS-MOUNT"),
        "{hybrid_err}"
    );
}

#[test]
fn wave42_multi_context_wildcard_signal_qualifies_send_and_can_accept() {
    let ui_manifest = json!({
        "schema": "ui.manifest.v1",
        "components": {
            "MultiShell": {
                "ports": {
                    "title": { "kind": "prop" },
                    "saveAlpha": {
                        "kind": "signal",
                        "params": { "text": "string" },
                        "param_order": ["text"],
                        "required": true
                    },
                    "closeBeta": { "kind": "signal", "params": {}, "required": true },
                    "syncBeta": { "kind": "signal", "params": {}, "required": false },
                    "childSlot": { "kind": "slot" }
                }
            },
            "NestedChild": {
                "ports": {
                    "pingGamma": { "kind": "signal", "params": {}, "required": true }
                }
            },
            "PrivShell": {
                "ports": {
                    "nukeAll": { "kind": "signal", "params": {}, "required": true }
                }
            }
        }
    });
    let alpha_mach = json!({
        "schema": "machine.manifest.v1",
        "context": "alpha",
        "machines": { "flow": {} },
        "views": { "ui": { "fields": { "title": "string" } } },
        "in_facts": [
            { "name": "saveAlpha", "fields": { "text": "string" }, "privileged": false }
        ]
    });
    let beta_mach = json!({
        "schema": "machine.manifest.v1",
        "context": "beta",
        "machines": { "flow": {} },
        "views": {},
        "in_facts": [
            { "name": "closeBeta", "fields": {}, "privileged": false },
            { "name": "syncBeta", "fields": { "reason": "string?" }, "privileged": false },
            { "name": "nukeAll", "fields": {}, "privileged": true }
        ]
    });
    let gamma_mach = json!({
        "schema": "machine.manifest.v1",
        "context": "gamma",
        "machines": { "flow": {} },
        "views": {},
        "in_facts": [
            { "name": "pingGamma", "fields": {}, "privileged": false }
        ]
    });

    let ui_src = ManifestSource::new("ui.json", serde_json::to_vec(&ui_manifest).unwrap());
    let mach_srcs = vec![
        ManifestSource::new("alpha.json", serde_json::to_vec(&alpha_mach).unwrap()),
        ManifestSource::new("beta.json", serde_json::to_vec(&beta_mach).unwrap()),
        ManifestSource::new("gamma.json", serde_json::to_vec(&gamma_mach).unwrap()),
    ];

    let pcm = r#"
mount MultiShell to alpha.flow, beta.flow {
  title <- alpha.ui.title
  on * -> *
  mount NestedChild to gamma.flow at childSlot {
    on * -> *
  }
}
"#;
    let dom_out = compile_pcm_verified(
        pcm,
        "MultiShell.pcm",
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::Dom,
    )
    .expect("multi-context DOM wildcard signal compile");
    let react_out = compile_pcm_verified(
        pcm,
        "MultiShell.pcm",
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::React,
    )
    .expect("multi-context React wildcard signal compile");

    // Direct-DOM: EVERY wildcard signal emits context-qualified `rt.send("<ctx>.<fact>")` & `rt.canAccept("<ctx>.<fact>")`!
    assert!(
        dom_out.code.contains("rt.send(\"alpha.saveAlpha\", { \"text\": _readPayloadField(payload, \"text\") })")
            && dom_out.code.contains("rt.canAccept(\"alpha.saveAlpha\")")
            && dom_out.code.contains("rt.send(\"beta.closeBeta\")")
            && dom_out.code.contains("rt.canAccept(\"beta.closeBeta\")")
            && dom_out.code.contains("rt.send(\"beta.syncBeta\", { \"reason\": null })")
            && dom_out.code.contains("rt.canAccept(\"beta.syncBeta\")")
            && dom_out.code.contains("rt.send(\"gamma.pingGamma\")")
            && dom_out.code.contains("rt.canAccept(\"gamma.pingGamma\")"),
        "multi-context `on * -> *` DOM codegen must emit context-qualified send/canAccept:\n{}",
        dom_out.code
    );
    // NEVER unqualified `rt.send("<fact>")` or `rt.canAccept("<fact>")`!
    for unqualified in ["\"saveAlpha\"", "\"closeBeta\"", "\"syncBeta\"", "\"pingGamma\""] {
        assert!(
            !dom_out.code.contains(&format!("rt.send({unqualified}"))
                && !dom_out.code.contains(&format!("rt.canAccept({unqualified}")),
            "found unqualified multi-context DOM dispatch for {unqualified}:\n{}",
            dom_out.code
        );
    }

    // React: EVERY wildcard signal emits context-qualified `send("<ctx>.<fact>")` & `canAccept("<ctx>.<fact>")`!
    assert!(
        react_out.code.contains("send(\"alpha.saveAlpha\", { \"text\": _p0 })")
            && react_out.code.contains("!canAccept(\"alpha.saveAlpha\")")
            && react_out.code.contains("send(\"beta.closeBeta\")")
            && react_out.code.contains("!canAccept(\"beta.closeBeta\")")
            && react_out.code.contains("send(\"gamma.pingGamma\")")
            && react_out.code.contains("!canAccept(\"gamma.pingGamma\")"),
        "multi-context `on * -> *` React codegen must emit context-qualified send/canAccept:\n{}",
        react_out.code
    );

    // Single-context root with a nested `SubMount` introducing a 2nd context ALSO qualifies runtime!
    let nested_ctx_pcm = r#"
mount MultiShell to alpha.flow {
  title <- alpha.ui.title
  on * -> *
  mount NestedChild to gamma.flow at childSlot {
    on * -> *
  }
}
"#;
    let nested_dom = compile_pcm_verified(
        nested_ctx_pcm,
        "NestedMulti.pcm",
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::Dom,
    )
    .expect("root + nested SubMount introducing 2nd context");
    assert!(
        nested_dom.code.contains("rt.send(\"alpha.saveAlpha\"")
            && nested_dom.code.contains("rt.canAccept(\"alpha.saveAlpha\")")
            && nested_dom.code.contains("rt.send(\"gamma.pingGamma\")")
            && nested_dom.code.contains("rt.canAccept(\"gamma.pingGamma\")"),
        "nested SubMount introducing a second context must qualify runtime:\n{}",
        nested_dom.code
    );

    // Verify `on * -> *` STILL marks privileged facts `privileged: true` + `wildcard: true` for Air Rail!
    let priv_pcm = r#"
mount PrivShell to alpha.flow, beta.flow {
  on * -> *
}
"#;
    let priv_out = compile_pcm_verified(
        priv_pcm,
        "PrivShell.pcm",
        std::slice::from_ref(&ui_src),
        &mach_srcs,
        TargetKind::Dom,
    )
    .expect("compiler emits factual privileged wildcard edge for Air Rail to reject");
    assert!(
        priv_out.evidences[0].edges.iter().any(|e| {
            e.kind == "signal"
                && e.to == "beta.nukeAll"
                && e.wildcard
                && e.wildcard_pattern.as_deref() == Some("on * -> *")
                && e.privileged
        }),
        "expected privileged: true wildcard edge for Air Rail:\n{:?}",
        priv_out.evidences[0].edges
    );
}

#[test]
fn wave42_each_row_submounts_single_pass_loader_and_root_mount_non_collision() {
    let ui_manifest = json!({
        "schema": "ui.manifest.v1",
        "components": {
            "ChatScreen": {
                "ports": {
                    "title": { "kind": "prop" },
                    "messagesSlot": { "kind": "slot" },
                    "treeSlot": { "kind": "slot" }
                }
            },
            "ChatMessageRow": {
                "ports": {
                    "body": { "kind": "prop" },
                    "mine": { "kind": "variant" },
                    "copy": { "kind": "signal", "params": {}, "required": true }
                }
            },
            "FolderRow": {
                "ports": {
                    "name": { "kind": "prop" },
                    "expanded": { "kind": "variant" },
                    "toggle": { "kind": "signal", "params": {}, "required": true }
                }
            },
            "FileRow": {
                "ports": {
                    "name": { "kind": "prop" },
                    "selected": { "kind": "variant" },
                    "open": { "kind": "signal", "params": {}, "required": true }
                }
            }
        }
    });
    let mach_manifest = json!({
        "schema": "machine.manifest.v1",
        "context": "chat",
        "machines": { "flow": {} },
        "types": {
            "Msg": {
                "kind": "struct",
                "fields": { "id": "string", "body": "string", "mine": "bool" }
            },
            "NodeKind": { "kind": "enum", "variants": ["folder", "file"] },
            "TreeNode": {
                "kind": "struct",
                "fields": {
                    "id": "string",
                    "kind": "NodeKind",
                    "name": "string",
                    "expanded": "bool",
                    "selected": "bool"
                }
            }
        },
        "views": {
            "ui": {
                "fields": {
                    "title": "string",
                    "messages": "Msg[]",
                    "nodes": "TreeNode[]"
                }
            }
        },
        "in_facts": [
            { "name": "copyMsg", "fields": { "id": "string" }, "privileged": false },
            { "name": "toggleFolder", "fields": { "id": "string" }, "privileged": false },
            { "name": "openFile", "fields": { "id": "string" }, "privileged": false }
        ]
    });

    let ui_src = ManifestSource::new("ui.json", serde_json::to_vec(&ui_manifest).unwrap());
    let mach_src = ManifestSource::new("chat.json", serde_json::to_vec(&mach_manifest).unwrap());

    // 1. Orthogonal `submount` in BOTH inline `each => RowPanel` AND `each ... match { v => ArmPanel }`
    //    PLUS single-pass loader verification (each fragment loaded strictly once even on shared import!).
    let root_pcm = PcmSource::new(
        "mounts/chat.pcm",
        r#"
import "./chat/msg-row.pcm" as MsgRowPanel
import "./chat/tree-rows.pcm" as FolderRowPanel
import "./chat/tree-rows.pcm" as FileRowPanel

mount ChatScreen to chat.flow {
  title <- ui.title
  each messagesSlot <- ui.messages (key: id) => MsgRowPanel
  each treeSlot <- ui.nodes (key: id) match kind {
    folder => FolderRowPanel
    file => FileRowPanel
  }
}
"#,
    );
    let msg_row_src = r#"
submount MsgRowPanel: ChatMessageRow to chat.flow {
  bind row.*
  on copy -> copyMsg(id: row.id)
}
"#;
    let tree_rows_src = r#"
submount FolderRowPanel: FolderRow {
  bind item.*
  on toggle -> toggleFolder(id: item.id)
}

submount FileRowPanel: FileRow {
  bind item.*
  on open -> openFile(id: item.id)
}
"#;

    let mut load_counts: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let dom_out = compile_pcm_verified_with_loader(
        &root_pcm,
        |rel| {
            *load_counts.entry(rel.to_string()).or_insert(0) += 1;
            match rel {
                "mounts/chat/msg-row.pcm" => Ok(PcmSource::new(rel, msg_row_src)),
                "mounts/chat/tree-rows.pcm" => Ok(PcmSource::new(rel, tree_rows_src)),
                other => Err(ImportLoadError::NotFound(format!("missing {other}"))),
            }
        },
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::Dom,
        Some("@dotwork/pc-dom"),
    )
    .expect("each-row submounts with single-pass loader should compile");

    // `tree-rows.pcm` was imported twice (for FolderRowPanel and FileRowPanel) but loaded strictly ONCE!
    assert_eq!(load_counts.get("mounts/chat/msg-row.pcm"), Some(&1));
    assert_eq!(load_counts.get("mounts/chat/tree-rows.pcm"), Some(&1));

    // Real component names emitted (NEVER alias names), with row wildcard & boolean variant expansion!
    assert!(
        dom_out.code.contains("\"ChatMessageRow\"")
            && dom_out.code.contains("\"FolderRow\"")
            && dom_out.code.contains("\"FileRow\"")
            && dom_out.code.contains("patch[\"mine\"] = _getPath(_curItem, [\"mine\"]);")
            && dom_out.code.contains("patch[\"expanded\"] = _getPath(_curItem, [\"expanded\"]);")
            && dom_out.code.contains("patch[\"selected\"] = _getPath(_curItem, [\"selected\"]);")
            && !dom_out.code.contains("MsgRowPanel")
            && !dom_out.code.contains("FolderRowPanel")
            && !dom_out.code.contains("FileRowPanel"),
        "unexpected each-row submount DOM codegen:\n{}",
        dom_out.code
    );

    let ev = &dom_out.evidences[0];
    let insts: Vec<(&str, &str)> = ev
        .mounted_instances
        .iter()
        .map(|i| (i.instance.as_str(), i.component.as_str()))
        .collect();
    assert!(insts.contains(&("ChatScreen.each[messagesSlot].ChatMessageRow", "ChatMessageRow")));
    assert!(insts.contains(&("ChatScreen.each[treeSlot].match[folder].FolderRow", "FolderRow")));
    assert!(insts.contains(&("ChatScreen.each[treeSlot].match[file].FileRow", "FileRow")));

    // 2. Inline `{ ... }` body on an `each` row submount reference -> `PCM-SUBMOUNT-INLINE-BODY`!
    let bad_row_body = PcmSource::new(
        "mounts/chat.pcm",
        r#"
import "./chat/msg-row.pcm" as MsgRowPanel
mount ChatScreen to chat.flow {
  each messagesSlot <- ui.messages (key: id) => MsgRowPanel {
    body <- row.body
  }
}
"#,
    );
    let body_err = compile_pcm_verified_with_imports(
        &bad_row_body,
        &[PcmSource::new("mounts/chat/msg-row.pcm", msg_row_src)],
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::Dom,
        None,
    )
    .expect_err("inline body on each row submount must fail");
    assert!(
        body_err.to_string().contains("PCM-SUBMOUNT-INLINE-BODY"),
        "{body_err}"
    );

    // 3. Top-level `mount ChatScreen to ...` MUST NOT collide with a same-named `submount` or import alias!
    let root_non_collide = PcmSource::new(
        "mounts/root_same_name.pcm",
        r#"
submount ChatScreen: ChatMessageRow {
  bind row.*
  on copy -> copyMsg(id: row.id)
}

mount ChatScreen to chat.flow {
  title <- ui.title
  each messagesSlot <- ui.messages (key: id) => ChatScreen
}
"#,
    );
    let non_collide_out = compile_pcm_verified_with_imports(
        &root_non_collide,
        &[],
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::React,
        None,
    )
    .expect("top-level mount must never collide with same-named submount");
    assert_eq!(non_collide_out.mounts[0].component, "ChatScreen");
    assert!(non_collide_out.code.contains("\"ChatMessageRow\""));
}

#[test]
fn virtual_each_with_pin_emits_zero_pixel_virtual_list_and_rejects_invalid_pin() {
    let ui_manifest = json!({
        "schema": "ui.manifest.v1",
        "components": {
            "TreePanel": {
                "ports": {
                    "rows": { "kind": "slot" }
                }
            },
            "FileRow": {
                "ports": {
                    "name": { "kind": "prop" }
                }
            },
            "RenameRow": {
                "ports": {
                    "draft": { "kind": "prop" }
                }
            }
        }
    });
    let mach_manifest = json!({
        "schema": "machine.manifest.v1",
        "context": "nav",
        "machines": { "flow": {} },
        "types": {
            "RowKind": { "kind": "enum", "variants": ["file", "renaming"] },
            "Row": {
                "kind": "struct",
                "fields": {
                    "id": "string",
                    "kind": "RowKind",
                    "name": "string",
                    "draft": "string"
                }
            }
        },
        "views": {
            "tree": {
                "fields": {
                    "rows": "Row[]"
                }
            }
        },
        "in_facts": []
    });

    let ui_src = ManifestSource::new("ui.manifest.json", serde_json::to_vec(&ui_manifest).unwrap());
    let mach_src = ManifestSource::new("machine.manifest.json", serde_json::to_vec(&mach_manifest).unwrap());

    let pcm_ok = r#"
mount TreePanel to nav.flow {
  each rows <- tree.rows (key: id, virtual, pin: renaming) match kind {
    file => FileRow {
      name <- row.name
    }
    renaming => RenameRow {
      draft <- row.draft
    }
  }
}
"#;
    let out = paperclip_mount::compile_pcm_verified_with_runtime(
        pcm_ok,
        "tree.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::Dom,
        Some("@dotwork/pc-dom"),
    )
    .expect("virtual + pin .pcm must compile cleanly");
    assert!(
        out.code.contains("pcmCreateVirtualList as _createVirtualList")
            && out.code.contains("const _vlist_0: PcmDomVirtualList = _createVirtualList(handle, \"rows\"")
            && out.code.contains("isPinned: (_row, _tag) => _tag === \"renaming\"")
            && out.code.contains("case \"file\": return \"FileRow\";")
            && out.code.contains("case \"renaming\": return \"RenameRow\";")
            && !out.code.contains("itemHeight:"),
        "virtual DOM codegen must derive heights via compOf with zero hardcoded pixels:\n{}",
        out.code
    );

    // Negative 1: `pin:` without `virtual` -> `PCM-INVALID-PIN`
    let pcm_no_virtual = r#"
mount TreePanel to nav.flow {
  each rows <- tree.rows (key: id, pin: renaming) match kind {
    file => FileRow { name <- row.name }
    renaming => RenameRow { draft <- row.draft }
  }
}
"#;
    let err1 = paperclip_mount::compile_pcm_verified_with_runtime(
        pcm_no_virtual,
        "bad1.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::Dom,
        Some("@dotwork/pc-dom"),
    )
    .expect_err("pin without virtual must fail");
    assert!(err1.to_string().contains("PCM-INVALID-PIN"), "{err1}");

    // Negative 2: `pin: ghost` (not in match arms) -> `PCM-UNKNOWN-PIN-VARIANT`
    let pcm_bad_pin = r#"
mount TreePanel to nav.flow {
  each rows <- tree.rows (key: id, virtual, pin: ghost) match kind {
    file => FileRow { name <- row.name }
    renaming => RenameRow { draft <- row.draft }
  }
}
"#;
    let err2 = paperclip_mount::compile_pcm_verified_with_runtime(
        pcm_bad_pin,
        "bad2.pcm",
        std::slice::from_ref(&ui_src),
        std::slice::from_ref(&mach_src),
        TargetKind::Dom,
        Some("@dotwork/pc-dom"),
    )
    .expect_err("pin with unknown variant must fail");
    assert!(err2.to_string().contains("PCM-UNKNOWN-PIN-VARIANT"), "{err2}");
}
