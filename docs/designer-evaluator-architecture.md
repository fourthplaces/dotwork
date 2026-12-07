# Unified Paperclip Designer Evaluator (`paperclip::expand` + `DesignerTree`) — Architecture & Pressure Test

**Status:** Approved & Hardened (T18 / Foundation for T21 & T23)  
**Scope:** `libs/rust/paperclip` (`expand.rs`, `tree.rs`, `eval.rs`), `libs/rust/paperclip-html` (`css.rs`, `diff.rs`), `libs/rust/dotwork-server` (`live_views.rs`, `sessions.rs`), `libs/html-host` (`patcher.ts`, `interaction.ts`), `libs/studio` (`pcLayerTree.ts`, `pcInspector.ts`)

---

## 1. Problem Statement & Live Bugs Observed

Today Dotwork maintains **three disconnected instance-expansion implementations** over a Paperclip `PcGraph`:

1. **`paperclip::tree::project_layer_tree`** (`libs/rust/paperclip/src/tree.rs`) — AST-only walk for the left Layers sidebar (shared `visited` set across siblings, pulls up slots from nested instances & fallbacks).
2. **`paperclip_html::css::lower_html_css`** (`libs/rust/paperclip-html/src/css.rs`) — HTML/CSS VDOM lowering for the live Shadow DOM canvas (per-branch cycle detection, per-instance variants, `make_virt_id` via `instance_stack`).
3. **`paperclip::eval` + `paperclip::infer` + `libs/studio/src/session/pcInspector.ts`** — separate DFS-by-`source_id` evaluation (depth < 8, drops text in slots, ignores per-instance variants, puts instance `style {}` on the instance rather than component root).

Because these three projections do not share a single expansion pass, concrete bugs appear immediately when inspecting real component instances (reproduced live on `InspectorSection` in `inspector-panes.pc`):

| # | Bug | Root Cause |
| :- | :--- | :--- |
| **1** | **Phantom slots leak onto parent instances** (e.g. `InspectorSection` displays `left` & `right` slots from `InspectorRowHeader`; `InspectorPairedGrid` displays `unit`) | `tree.rs:465-488, 501` pulls up slots from *any* nested instance inside a component's render body (including default slot fallbacks), even though `css.rs` never forwards them. |
| **2** | **Selecting an instance collides with its own slots (and same-named instances)** | `tree.rs:419` assigns `source_id = instance.id` to unfilled slots and implicit `children` inserts; `pcLayerTree.ts:104` matches `sourceId`; `pcLayerTree.ts:201-209, 233-246` falls back to wrong child-index mapping; `pcLayerTree.ts:38-41, 117` collides same-named layers. |
| **3** | **Slots cannot be selected or highlighted on the canvas** | `css.rs:1679` drops `HtmlNode::SlotPlaceholder` for 1-child inserts; `SlotPlaceholder` has no `virt_id`; `interaction.ts:198-207` returns no `virtId`; `interaction.ts:400` explicitly skips `role === 'slot'`. |
| **4** | **Rendered fallback contents are invisible inside unfilled slots** | When an instance doesn't override a slot (e.g. `InspectorSection.chevron` rendering its default `"▾"`), Layers renders an empty `0`-child row so the designer cannot see what is actually rendered inside the slot. |
| **5** | **Component roots & DOM slot bugs** | `tree.rs` emits `{comp.id}` while canvas roots carry `render.id` (`css.rs:345` → `:1601`); `patcher.ts:1143` drops `inSvg` on slot children; `diff.rs:511-537` emits `SetClass` on bare `Text` nodes (`patcher.ts:316-318` ignores it); `measureNodeRects` disagrees with `interaction.ts:68-100` on `display:contents`. |

### Lesson from Original `paperclip-ui/paperclip`
Original Paperclip evaluated `.pc` in Rust into a virtual DOM carrying `id`, `source_id`, and `source_instance_ids`, then reconstructed slot bounding boxes, hit-testing, and computed styles in TypeScript. Splitting expansion across multiple Rust and TS passes causes permanent drift.

Dotwork's rule: **one target-agnostic expansion pass (`paperclip::expand`) in Rust** that owns canonical `virt_id`s, slot resolution, override routing, per-instance variants, and per-branch cycle detection — feeding `DesignerTree`, `paperclip-html`, and Tier 2 `inspect_node` from the same source of truth.

---

## 2. Architecture: Shared `paperclip::expand` + Two-Tier Designer Projection

```mermaid
flowchart TD
    AST["PcGraph (Parsed .pc ASTs, graph revision N)"] --> Expand["paperclip::expand (Single Canonical Expansion Pass)"]
    Expand --> T1["Tier 1: DesignerTree (lightweight projection + virt_id + slot_state + diag counts)"]
    Expand --> HTML["paperclip-html (VDOM + SlotStart/SlotEnd comment anchors + CSSOM)"]
    Expand --> T2["Tier 2: inspect_node(virt_id, variants) (lookup in Expand + single-node style/provenance eval)"]

    T1 -->|revision-tagged tree patches| Layers["Studio Left Sidebar (Layers)"]
    HTML -->|revision-tagged HtmlPatch| Canvas["html-host Shadow DOM + Range slot rects + hitTest"]
    T2 -->|revision-tagged InspectedNode| Styles["Studio Right Panel (Styles & Props)"]
```

### 2.1 Canonical `virt_id` Rules (Opaque, Single Identity)

**Invariant:** `virt_id` is an **opaque identifier** across Layers, Canvas, Styles, Undo, and Multiplayer — clients NEVER parse or split `virt_id` (existing IDs already contain `:`, `.`, and `/` such as `{el}:ovtext` and `tokens-board:{entry}`). Structured metadata (`instance_path`, `slot_path`, `owner_instance_virt_id`) is carried in explicit fields.

All IDs are generated exclusively by `paperclip::expand::make_virt_id(source_id, instance_stack)`:

| Node Kind | `virt_id` | `source_id` | Notes |
| :--- | :--- | :--- | :--- |
| Top-level Component / Artboard | **`render.id`** (canvas root) | `render.id` (with `component_id: comp.id`) | Clicking the component root on canvas matches the Component Layers row directly! |
| Native Element / Text (caller file) | `{el.id}` | `{el.id}` | Directly editable |
| Component Instance (caller file) | `{inst.id}` | `{inst.id}` | Directly editable (props, variants, overrides, position) |
| Slot Definition (inside Component def) | `{slot.id}` | `{slot.id}` | Editable in component definition |
| **Instance Slot** | **`{inst_virt}.{slot.id}`** | `{insert.id}` if explicit `insert`, else **`None`** *(never `inst.id`!)* | Same `virt_id` as the drilled-in shadow slot — one unified identity, never duplicated! |
| **Caller-Inserted Child in a Slot** | `{caller_scope_prefix}{child.id}` | `{child.id}` | Keeps caller scope (not inner instance prefix); directly editable & deletable |
| **Fallback Child inside Unfilled Slot** | **`{inst_virt}.{child.id}`** *(no `!fb.` prefix!)* | `{child.id}` | Already unique per instance via `instance_stack`; carries `is_fallback_preview: true` (read-only CoW) so slot preview & shadow drill-in share **one** identity |
| **Shadow Descendant (drilled into Instance)** | `{inst_virt}.{def_el.id}` | `{def_el.id}` | Read-only / override target |

**Slot Collection & Fill Rules (Exact Match With `paperclip-html`):**
- A component's exposed slots are **strictly** the `ChildNode::Slot` declarations authored directly inside that component's own `render` body (including slots declared inside a fallback branch — marked `SlotState::Unrendered` when the enclosing slot is filled — because `css.rs:1687-1700` resolves them).
- **No implicit root pass-through forwarding:** `css.rs` never implicitly forwards child-instance slots (only explicit `insert x { slot x }` forwards a slot). Never advertise phantom slots in Layers that the renderer cannot fill.
- **Diagnostics on ambiguous fills** (matching `css.rs` semantics instead of silently merging):
  - Explicit `insert children` alongside direct children → warning diagnostic (renderer prefers explicit `insert children`).
  - Repeated `insert x` on the same instance → warning diagnostic (renderer keeps last).
  - `insert unknownSlot` naming no declared slot → warning diagnostic (renders nothing).
- **All owner references use `virt_id`** (`owner_instance_virt_id`, `slot_virt_id`), never bare `source_id`.

### 2.2 Tier 1: Lightweight `DesignerTree` (Projection of `paperclip::expand`)

```rust
pub enum DesignerNodeKind {
    Component,
    Instance,
    SlotDef,       // `slot header { ... }` inside a component definition
    InstanceSlot,  // exposed slot on an instance (`virt_id = "{inst_virt}.{slot.id}"`)
    Element,
    Text,
    Scene,
}

pub enum SlotState {
    Filled,        // caller supplied explicit `insert` or direct children
    Fallback,      // unfilled; rendering the component's default fallback preview
    Empty,         // unfilled and component declared no fallback
    Unrendered,    // slot declared inside a fallback branch that was replaced by an enclosing fill
}
```

Every `DesignerTree` response and patch carries a monotonic **`revision: u64`** shared with `HtmlPatch` and `InspectedNode`. Clients drop any stale packet whose `revision` lags the current revision.

### 2.3 DOM Slot Representation: Comment Anchors (`SlotStart` / `SlotEnd`)

Instead of `<div style="display:contents">` wrappers or `data-pc-slot-*` element attributes, Rust (`paperclip-html`) emits **sibling DOM Comment anchor nodes** directly into the `HtmlNode` tree:

```rust
HtmlNode::SlotStart {
    virt_id: String,         // "{inst_virt}.{slot.id}" or "{slot.id}"
    source_id: Option<String>,
    slot_name: String,
    owner_virt_id: Option<String>,
    state: SlotState,        // filled | fallback | empty
}
HtmlNode::SlotEnd {
    virt_id: String,
}
```

Why Comment Anchors beat both wrappers and attribute stamps on every edge case:
1. **Valid everywhere in HTML/SVG:** Comment nodes are legal inside `<select>`, `<optgroup>`, `<table>`, `<tr>`, and `<svg>` without violating HTML content models.
2. **Zero CSS perturbation:** `:empty`, `:first-child`, `:last-child`, and `:only-child` completely ignore Comment nodes — canvas styling matches production React 100%.
3. **Handles bare DOM `Text` nodes:** `slot chevron { text "▾" }` sits cleanly between `<!--pc-slot-start ...-->` and `<!--pc-slot-end ...-->` without wrapping the text in a fake `<span>`.
4. **Arbitrary nesting:** A child forwarded through `CardWithHeader.content` → `BaseCard.body` sits inside both anchor pairs, with each anchor pair carrying its own independent `SlotState` (`Fallback` outer, `Filled` inner).
5. **Marks empty slots with zero layout box:** Empty slots have `SlotStart` immediately followed by `SlotEnd` (no empty `<div>`).
6. **Exact VDOM/DOM child index parity:** Because `SlotStart` and `SlotEnd` are first-class `HtmlNode` variants emitted by Rust, `diff.rs:486-509` and `patcher.ts`'s `resolveNode(path)` keep 1:1 child index correspondence automatically.
7. **One unified rect algorithm in `html-host`:** Both `measureNodeRects` and `interaction.ts` compute any slot's rect using `document.createRange()` from `SlotStart` to `SlotEnd` (`range.getBoundingClientRect()`), falling back to the parent element's content box when the range is collapsed (empty slot).

### 2.4 Tier 2: On-Demand `inspect_node(virt_id, active_variants)` (Slice 2)

Built on top of **`paperclip::expand`** (not legacy `eval.rs`'s DFS-by-`source_id`):
- Looks up the exact expanded node by `virt_id`, obtaining its resolved `instance_stack`, per-instance active variants (e.g. `InspectorPill(active: true)`), effective override chain (including instance `style {}` merged onto the component root), and slot membership.
- Evaluates resolved styles, provenance (`BaseStyle`, `Mixin`, `VariantStyle`, `Override`, `TokenRef`), props/controls, slot actions, and node-scoped diagnostics exclusively for the selected node, stamped with the same graph **`revision: u64`**.

---

## 3. Edge Cases & Hardened Invariants

### 1. Canvas `hitTest` Priority (4-Tier Figma / Paperclip Model)
Using DOM nodes + comment-anchor slot ranges (`interaction.ts` returns `virtId` on every hit result):
1. **Single click on a caller-inserted child** (outside fallback anchors): selects that **caller child** (`virtId`).
2. **Single click on a fallback preview node** (including bare `Text` like `"▾"` inside a `SlotStart[state=fallback]..SlotEnd` range) or **empty slot**: selects the **owning `InstanceSlot`** (`{inst_virt}.{slot.id}`) directly!
3. **Single click on an instance's internal non-slot shadow chrome**: selects the **outermost owning `Instance`**.
4. **Double-click (drill-in) on an `Instance`** or **clicking any `InstanceSlot` row in Layers**: selects the **`InstanceSlot`** directly (even when `Filled`) and highlights its exact `Range` bounding box on canvas. **`⌘+Click`** deep-selects into shadow/fallback leaves.

### 2. Copy-on-Write Mutations on Fallback Content
- Fallback nodes (`is_fallback_preview: true`) are strictly **read-only in-place** (preventing accidental mutation of the Main Component).
- Mutations (copy-on-write *Override in this instance*, rename, delete) return an explicit **`id_remap: BTreeMap<String, String>` (`old_virt_id → new_virt_id`)** so Studio selection cleanly follows the edited node.
- Pressing `Delete` on a `Filled` `InstanceSlot` removes the caller's `insert` block and reverts cleanly to `Fallback` / `Empty`.

### 3. ID Stability & Revision Sync (Honest Parser Semantics)
- Paperclip parser IDs are **`fnv(file, scope_path, kind)-{ordinal}`** (`parser.rs:183-214`), **not** content-addressed: deleting the first of two sibling `text` nodes shifts the second's ordinal ID, and renaming an element re-IDs its descendants.
- Therefore:
  - Every `DesignerTree` snapshot/patch, `HtmlPatch`, and `InspectedNode` carries a shared graph **`revision: u64`**; clients drop stale updates.
  - Every AST edit returns an **`id_remap`** so Studio updates selection/expansion deterministically instead of silently jumping to a sibling.
  - Tree diffing uses `InsertNode`, `RemoveNode`, `UpdateNode` (no fragile `MoveNode` heuristics).
  - Tolerant streaming retains the last valid `DesignerTree` if an incomplete mid-stream chunk yields zero frames.

### 4. Cycle Detection (Unified Across All Passes)
- Single per-branch ancestor stack `Vec<(PathBuf, String)>` + max depth guard (`16`) inside `paperclip::expand`, eliminating the 3 conflicting cycle mechanisms (`eval.rs` depth 8, `tree.rs` shared sibling set, `css.rs` per-branch set).

### 5. `html-host` / `diff.rs` Pre-Existing Bugs Fixed in Slice 1
- **Text diff shape/id changes (`diff.rs:511-537`):** Emit `ReplaceNode` when a `Text` node switches between bare `Text` and styled `<span>` (or changes `virt_id`), instead of emitting `SetClass` that `patcher.ts:316-318` silently drops.
- **SVG namespace inside slots (`patcher.ts:1143`):** Pass `inSvg` down through slot rendering (and comment anchors automatically preserve parent SVG namespace!).
- **Single rect function:** Consolidate `measureNodeRects` and `interaction.ts` slot bounds onto one comment-anchor `Range` helper.
- **Layers selection traps (`pcLayerTree.ts`):** Remove `sourceId` matching (`:104`), remove broken child-index canvas fallback (`:201-209, :233-246`), and remove layer-name ID collisions (`:38-41, :117`).

### 6. Architectural Wall 20 (Target-Agnostic Boundary)
- `paperclip::expand` and `paperclip::tree` live inside target-agnostic `libs/rust/paperclip` with **zero** HTML/CSS/DOM dependencies. `paperclip-html` lowers expanded nodes to HTML/SVG VDOM + Comment anchors. Studio consumes `DesignerTree` through engine-agnostic layer APIs.

---

## 4. Concrete Implementation Slices

### Slice 1 — Shared `paperclip::expand`, Comment Anchors & Direct Slot Selection
1. **`libs/rust/paperclip/src/expand.rs` + `tree.rs`:**
   - Extract canonical `make_virt_id`, slot collection & resolution (no nested/fallback leaks, no implicit forwarding, `SlotState::{Filled, Fallback, Empty, Unrendered}`, fallback preview children with `{inst_virt}.{child.id}` + `is_fallback_preview: true`, per-branch cycle detection, `owner_instance_virt_id`, Component → `render.id` mapping).
   - Project `LayerTree` / `DesignerTree` from `paperclip::expand` with `slot_state`, `is_fallback_preview`, `slot_virt_id`, and `revision`.
2. **`libs/rust/paperclip-html/src/{css.rs, diff.rs}`:**
   - Share `paperclip::expand`'s slot resolution & `make_virt_id` rules.
   - Replace `SlotPlaceholder` `<div style="display:contents">` wrappers with `HtmlNode::SlotStart` / `HtmlNode::SlotEnd` comment anchors (valid inside `<select>`, `<table>`, `<svg>`, enclosing bare `Text`, nestable, zero CSS side effects).
   - Fix `Text` diff in `diff.rs` to replace when shape (`has_style`) or `virt_id` changes.
   - Add a **Rust conformance test** asserting every rendered `virt_id` in `DesignerTree` matches `lower_html_css` across all `studio-ui.dotproj` `.pc` fixtures.
3. **`libs/html-host/src/{patcher.ts, interaction.ts}`:**
   - Render `SlotStart` / `SlotEnd` as real DOM `Comment` nodes with a fast WeakMap/index registry; preserve `inSvg` everywhere.
   - Compute unified slot rects via DOM `Range` between `SlotStart` and `SlotEnd` (parent content box fallback when empty).
   - Return `virtId` on every `hitTest` result and implement the 4-tier priority (caller child → fallback/empty slot → owning instance → drill-in / Layers slot selection).
4. **`libs/studio/src/session/pcLayerTree.ts` + Layers UI:**
   - Key selection strictly by `virtId`; delete `sourceId`, child-index, and layer-name fallbacks.
   - Render `InstanceSlot` rows with `Filled` / `Default` / `Empty` badges and muted fallback preview children.
   - Propagate `revision` from `dotwork-server`.

### Slice 2 — On-Demand `inspect_node(virt_id)` & Unified Styles/Props/Errors
1. Implement `inspect_node(graph, file, virt_id, active_variants)` on top of `paperclip::expand` (fixing per-instance variants, instance root styles, and slot text inspection).
2. Expose `GET /api/dotwork/sessions/{id}/pc/inspect?entry=...&virtId=...` + `id_remap` on mutations (including 1-click Copy-on-Write *Override in this instance*).
3. Switch `RightDesignerPanel` / `pcInspector.ts` to consume `InspectedNode` directly (unlocking **T21 Visual CSS Styles** & **T23 Inline Errors in Styles**).
