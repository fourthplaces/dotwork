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
    compile_pcm, compile_pcm_verified, render_binding_evidence_json, CompileError, CompileOptions,
    ManifestSource, TargetKind,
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
