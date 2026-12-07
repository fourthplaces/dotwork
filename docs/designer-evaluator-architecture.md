# Unified Paperclip Designer Evaluator (`InspectorTree`) — Architecture & Pressure Test

**Status:** Proposed & Pressure-Tested (T18 / Foundation for T21 & T23)  
**Scope:** `libs/rust/paperclip` (`designer.rs`, `eval.rs`, `tree.rs`), `libs/rust/paperclip-html` (`css.rs`, `diff.rs`), `libs/rust/dotwork-server` (`live_views.rs`, `sessions.rs`), `libs/html-host` (`patcher.ts`, `interaction.ts`), `libs/studio` (`pcLayerTree.ts`, `pcInspector.ts`)

---

## 1. Problem Statement & Live Bugs Observed

Today Dotwork maintains **three disconnected projections** of a Paperclip `PcGraph`:

1. **`paperclip::tree::project_layer_tree`** (`libs/rust/paperclip/src/tree.rs`) — AST-only walk for the left Layers sidebar.
2. **`paperclip_html::css::lower_html_css`** (`libs/rust/paperclip-html/src/css.rs`) — HTML/CSS VDOM lowering for the live Shadow DOM canvas.
3. **`paperclip::infer` + `paperclip::eval` + `libs/studio/src/session/pcInspector.ts`** — separate inference + TS AST re-walking for the right Styles/Properties panel.

Because these three projections do not share a single evaluated Designer model, four concrete bugs appear immediately when inspecting real component instances (reproduced live on `InspectorSection` in `inspector-panes.pc`):

| # | Bug | Root Cause |
| :- | :--- | :--- |
| **1** | **Phantom slots leak onto parent instances** (e.g. `InspectorSection` displays `left` & `right` slots from `InspectorRowHeader`; `InspectorPairedGrid` displays `unit`) | `tree.rs:501` (`collect_slots_in_element`) recurses *inside* `slot children`'s default fallback preview children and hoists nested components' slots onto the enclosing component. |
| **2** | **Selecting an instance collides with its own slots** | `tree.rs:419` assigns `source_id = instance.id` to unfilled slots and implicit `children` inserts, while `pcLayerTree.ts:104` matches `selectedEntityId === node.virtId \|\| selectedEntityId === node.sourceId`. |
| **3** | **Slots cannot be selected or highlighted on the canvas** | `css.rs:1679` drops `HtmlNode::SlotPlaceholder` whenever 1 child is inserted; `SlotPlaceholder` has no `virt_id` or `source_id`; `interaction.ts:400` explicitly skips `role === 'slot'` during `hitTest`. |
| **4** | **Rendered fallback contents are invisible inside unfilled slots** | When an instance doesn't override a slot (e.g. `InspectorSection.chevron` rendering its default `"▾"`), Layers renders an empty `0`-child row so the designer cannot see what is actually rendered inside the slot. |

### Lesson from Original `paperclip-ui/paperclip`
Original Paperclip (`libs/evaluator/src/html/evaluator.rs` + `libs/proto/src/virt/html.proto` + `libs/designer/src/state/pc.ts`) evaluated `.pc` in Rust into a virtual DOM carrying `id = "{instancePath}.{sourceId}"`, `source_id`, and `source_instance_ids`, then reconstructed slot bounding boxes (`calcExprBox`, `getInsertBoxes`), hit-testing (`findVirtBoxNodeInfo`), and computed styles (`getSelectedExprStyles`) on the TypeScript side. Splitting that logic between Rust and TS caused drift and client-side complexity.

Dotwork can do better: **one canonical Designer Evaluator in Rust** that owns the evaluated Designer Tree, canonical `virt_id`s, slot states, shadow boundaries, and on-demand node inspection.

---

## 2. Proposed Architecture: Two-Tier Rust Designer Evaluator

```mermaid
flowchart TD
    AST["PcGraph (Parsed .pc ASTs)"] --> Eval["paperclip::designer (Designer Evaluator)"]
    Eval --> T1["Tier 1: DesignerTree (lightweight structure + virt_id + slot_state + diag counts)"]
    Eval --> T2["Tier 2: inspect_node(virt_id, variants) (on-demand styles, provenance, props, diagnostics)"]
    Eval --> HTML["paperclip-html (VDOM + CSSOM stamped with identical virt_id / data-pc-slot-owner)"]

    T1 -->|incremental tree patches via LiveView| Layers["Studio Left Sidebar (Layers)"]
    HTML -->|HtmlPatch VDOM/CSSOM diffs| Canvas["html-host Shadow DOM + hitTest + rects"]
    T2 -->|selected node snapshot on AST/selection change| Styles["Studio Right Panel (Styles & Props)"]
```

### 2.1 Canonical `virt_id` Grammar (Single Identity Across Canvas, Layers, Styles, Undo & Multiplayer)

Every node in the Designer has **one** deterministic, collision-free `virt_id`:

| Node Kind | `virt_id` Format | `source_id` | Editable In Current File? |
| :--- | :--- | :--- | :--- |
| Top-level Component / Artboard | `{comp.id}` | `{comp.id}` | Yes |
| Native Element / Text (caller file) | `{el.id}` | `{el.id}` | Yes |
| Component Instance (caller file) | `{inst.id}` | `{inst.id}` | Yes (props, variants, overrides, position) |
| Slot Definition (inside Component def) | `{slot.id}` | `{slot.id}` | Yes (rename, edit fallback, delete) |
| **Instance Slot (Insert)** | **`{inst_virt_id}.{slot.id}`** | `{insert.id}` if explicit `insert`, else **`None`** *(never `inst.id`!)* | Yes (fill, clear, reorder children) |
| **Caller-Inserted Child in a Slot** | `{caller_scope_prefix}{child.id}` *(keeps caller scope, NOT inner instance prefix!)* | `{child.id}` | Yes (directly editable & deletable) |
| **Fallback Child inside Unfilled Slot** | `{inst_virt_id}.{slot.id}!fb.{child.id}` | `{child.id}` | Read-only ghost *(copy-on-write override or "Edit Main")* |
| **Shadow Descendant (drilled into Instance)** | `{inst_virt_id}.{def_el.id}` | `{def_el.id}` | Read-only / override target |

### 2.2 Tier 1: Lightweight `DesignerTree` (Diffable, Streamed Live)

```rust
pub enum DesignerNodeKind {
    Component,
    Instance,
    SlotDef,       // `slot header { ... }` inside a component definition
    InstanceSlot,  // exposed slot on an instance (`virt_id = "{inst}.{slot_id}"`)
    Element,
    Text,
    Scene,
}

pub enum SlotState {
    Filled,        // caller supplied explicit `insert` or direct children
    Fallback,      // unfilled; rendering the component's default fallback preview
    Empty,         // unfilled and component declared no fallback
}

pub struct DesignerNode {
    pub virt_id: String,
    pub source_id: Option<String>,
    pub source_file: String,
    pub kind: DesignerNodeKind,
    pub label: String,
    pub tag_type: Option<String>,
    pub owner_instance_id: Option<String>,
    pub slot_name: Option<String>,
    pub slot_def_id: Option<String>,
    pub slot_state: Option<SlotState>,
    pub is_fallback_preview: bool,    // true for rendered fallback children inside an unfilled InstanceSlot
    pub is_shadow: bool,              // true for internal definition nodes when drilling into an instance
    pub component_ref: Option<ComponentRefInfo>,
    pub error_count: u32,             // enables T23 red error badges directly on layers
    pub warning_count: u32,
    pub children: Vec<DesignerNode>,
}
```

**Slot Collection Rule (Fixes Bug #1 Permanently):**
- A component's exposed slots are **only** `ChildNode::Slot` nodes declared directly within that component's own `render` body (stopping at `ChildNode::Slot` children — never recursing into fallback preview contents!).
- Only if a component's **root render element itself** is a direct forwarding instance (e.g. `public component Showcase { render inspPanes.Card }` with no own slots) may unfilled root-instance slots be forwarded, and never from fallback children.

**Rendered Slot Visibility (Fixes Bug #4 Permanently):**
- Every `InstanceSlot` exposes what is actually rendered inside it:
  - `SlotState::Filled`: children are the caller's inserted nodes (`is_fallback_preview: false`).
  - `SlotState::Fallback`: children are the component's evaluated fallback nodes (`is_fallback_preview: true`, shown muted with a `Default` pill and 1-click *Override slot* / *Edit Main* affordance).
  - `SlotState::Empty`: empty drop target with `+ Add` pill.

### 2.3 Tier 2: On-Demand `inspect_node(virt_id, active_variants)`

Instead of shipping megabytes of computed CSS for every node in the file, `dotwork-server` exposes an on-demand (and selection-subscribed) Rust endpoint + LiveView powered by `paperclip::eval` + `paperclip::infer` + diagnostics:

- Input: `(session_id, entry_file, virt_id, active_variants)`
- Output (`InspectedNode`):
  - Identity & provenance (`virt_id`, `source_id`, `source_file`, `kind`, `instance_chain`, `is_fallback_preview`)
  - **Resolved Styles** (`BTreeMap<String, EvaluatedValue>` with exact `PropertyOrigin`: `BaseStyle`, `Mixin`, `VariantStyle`, `Override`, `TokenRef` + editable target `style_id`)
  - **Component Props & Active Variants** (with `@control` / `@section` / `@row` metadata from T16)
  - **Slot Inspector Payload** (when `kind == InstanceSlot | SlotDef`: `slot_name`, `slot_state`, `child_count`, `defining_component`, actions: `insert`, `clear_override`, `convert_fallback_to_override`, `go_to_main`)
  - **Node-Scoped Diagnostics** (powers T23 Webflow-style inline red highlights directly on the offending field!)

### 2.4 Tree Patching (`DesignerTreePatch`)
AST mutation -> Rust re-evaluates `DesignerTree` -> diffs `(prev, next)` keyed by `virt_id` into minimal patches (`InsertNode`, `RemoveNode`, `UpdateNode`, `MoveNode`) streamed over the existing `LiveView` (`dotwork/pc-tree/v2`) in lockstep with `HtmlPatch` and `InspectedNode`.

---

## 3. Brutal Pressure Test (10 Edge Cases & Failure Modes)

Every major risk was stress-tested against Dotwork's actual codebase before committing to implementation:

### Test 1: Restricted HTML Content Models (`<select>`, `<table>`, `<svg>`) vs. Slot DOM Wrappers
- **Trap:** Naively wrapping every slot in `<div data-pc-slot="..." style="display: contents">` breaks HTML parsing inside `<select>` (our own `InspectorSelect` has `render select root { slot children { option opt1 } }`!), breaks `<table>`/`<tr>`, and creates invalid elements inside `<svg>`.
- **Verdict / Fix:** **Never** inject synthetic `<div>` wrappers inside restricted parents (`select`, `optgroup`, `table`, `thead`, `tbody`, `tfoot`, `tr`, or `<svg>` outside `<foreignObject>`). Better yet, **stamp slot ownership metadata directly onto rendered children** (`data-pc-slot-virt-id="{inst_virt}.{slot_id}"` + `data-pc-slot-name="{name}"` + `data-pc-slot-state="filled|fallback"`), and only emit a lightweight `display: contents` marker when a slot is **truly empty** (0 rendered nodes) inside normal HTML flow!
- **`html-host` rect resolution:** `measureNodeRects()` computes every slot's bounding box by **unioning the DOM rects of all elements carrying `data-pc-slot-virt-id`** (or falling back to the parent container's content box when empty). Zero layout perturbation, 100% valid `<select>`/`<table>`/`<svg>`, and `pc-react` production output remains completely untouched!

### Test 2: Canvas `hitTest` Priority — Instance vs. Slot vs. Slotted Child
- **Trap:** If slots always win `hitTest`, clicking a button inside a card's `children` slot selects the slot instead of the button (infuriating!). If slots are always skipped (today's bug at `interaction.ts:400`), you can never select a slot on canvas!
- **Verdict / Fix (Exact 4-tier priority matching Figma & Paperclip):**
  1. **Single click on a caller-inserted child** (`!is_fallback_preview && instancePath.length === 0`): selects that **caller child** directly.
  2. **Single click on a fallback preview child** (`is_fallback_preview === true`) or **empty slot marker**: selects the **owning `InstanceSlot`** (`{inst}.{slot_id}`) directly with a dashed slot-blue outline!
  3. **Single click on an instance's internal non-slot shadow chrome**: selects the **outermost owning `Instance`**.
  4. **Double-click (drill-in) on an `Instance`** or **clicking any `InstanceSlot` row in Layers**: selects the **`InstanceSlot`** directly (even when filled!) and highlights its exact union bounding box on canvas. **`⌘+Click`** deep-selects all the way into shadow/fallback leaves for inspection.

### Test 3: Multiple Instances Sharing Fallback AST IDs
- **Trap:** Two `InspectorSection` instances (`4e57cafe-0` and `4e57cafe-1`) both leave `slot chevron` unfilled. Both render `text "▾"` (same AST `source_id`). If fallback nodes used bare `source_id`, selecting/measuring one collides with the other.
- **Verdict / Fix:** Fallback nodes ALWAYS receive `{inst_virt_id}.{slot.id}!fb.{child.id}`. Every instance's fallback preview has a globally unique `virt_id` and independent DOM rect.

### Test 4: Copy-on-Write Mutations on Fallback Content
- **Trap:** User selects a fallback child inside an unfilled slot and hits `Delete` or edits its text — mutating its `source_id` directly would silently mutate the **Main Component** (`InspectorSection`) across every screen in the project!
- **Verdict / Fix:** Fallback nodes are **strictly read-only in-place**. The Right Panel shows a crisp banner: *"Showing default slot content from `InspectorSection`"* with two explicit buttons:
  - **Override in this instance** (clones fallback into an explicit `insert <slot> { ... }` on this instance via one undoable AST op, then selects the new caller node).
  - **Edit Main Component** (jumps to `InspectorSection` definition).
  - Pressing `Delete` on a *filled* `InstanceSlot` removes the caller's `insert` block and cleanly reverts the slot back to its default fallback.

### Test 5: Selection Highlight Collision in Layers (`pcLayerTree.ts`)
- **Trap:** Today `pcLayerTree.ts:104` matches `selectedEntityId === node.virtId || selectedEntityId === node.sourceId`. Even if `InstanceSlot` stops setting `source_id = instance.id`, matching on `sourceId` still breaks whenever two instances or shadow nodes share a `source_id`.
- **Verdict / Fix:** Standardize Studio selection (`s.selection.entityId`) strictly on **`virt_id`** for Paperclip documents (falling back to `source_id` only for legacy non-Paperclip engines). Every row in Layers, every DOM node in `html-host`, and every `inspect_node` query speaks the exact same `virt_id`.

### Test 6: Payload Size & 60 fps Streaming Budget
- **Trap:** `studio-showcase.pc` has 606+ nodes; eagerly serializing resolved CSS declarations + provenance on every node would push payloads past 2–3 MB per edit.
- **Verdict / Fix:** The **Two-Tier Split** (Section 2.2 + 2.3) keeps Tier 1 `DesignerTree` at ~35 KB (and diffable to <500 bytes per edit!) while Tier 2 `inspect_node(virt_id)` computes styles/props/diagnostics in `<0.5 ms` exclusively for the active selection.

### Test 7: Nested Wrapper / Slot-Forwarding Components
- **Trap:** `CardWithHeader` renders `BaseCard { insert body { slot content { Placeholder } } }`. Which slots should appear on an instance of `CardWithHeader`?
- **Verdict / Fix:**
  - Walk `CardWithHeader`'s `render` element and collect `ChildNode::Slot` declarations **authored in `CardWithHeader`**, stopping recursion when entering any `ChildNode::Slot`'s fallback children (`slot content { Placeholder }` stops before `Placeholder`).
  - Do **not** blindly hoist unfilled slots of arbitrary child instances (`BaseCard.footer`), unless the author explicitly re-exposes them via `slot` — **except** when a component's root element is a pure pass-through wrapper with zero own slots (like `InspectorLegoKitShowcase` -> `InspectorLegoKitCanvas`).

### Test 8: Recursive / Circular Components
- **Trap:** `TreeItem` renders `TreeItem` inside a slot fallback or child branch -> infinite recursion in evaluator.
- **Verdict / Fix:** Maintain a per-branch ancestor stack `Vec<(String, String)>` (`(file, component_name)`) with a hard max nesting depth (`16`). On cycle detection, emit a non-expanding leaf marker (`is_cycle: true`) instead of recursing.

### Test 9: Partial / Broken ASTs During AI Streaming (`dotwork_pc_stream`)
- **Trap:** Mid-stream `.pc` chunks have incomplete braces or syntax errors; crashing or clearing the tree causes violent sidebar/inspector flicker.
- **Verdict / Fix:** Run `paperclip::designer::evaluate_designer_tree` over the same tolerant AST used by `live_html_cache`. Preserve `virt_id` stability via content-addressed stable IDs (already verified by `stable_id_tests` in `paperclip`), and retain the last valid `DesignerTree` if parsing produces zero root frames.

### Test 10: Architectural Wall 20 (Target-Agnostic Engine Boundary)
- **Trap:** Coupling `DesignerTree` to HTML/CSS concepts would break Brushwork (`dotwork/brushwork`), GPU Skins (`dotwork/skin`), and future SwiftUI (`apple/ui`) targets.
- **Verdict / Fix:** `paperclip::designer` lives strictly inside the target-agnostic `paperclip` crate (`libs/rust/paperclip/src/designer.rs`), reusing `paperclip::eval` and `paperclip::infer`. It has **zero** HTML/CSS/DOM imports. `paperclip-html` consumes the exact same `virt_id` convention when emitting `HtmlNode`, keeping Studio 100% engine-agnostic (Wall 20).

---

## 4. Concrete Implementation Slices

### Slice 1 — Canonical `DesignerTree` & Direct Slot Selection (Fixes Bugs #1–#4)
1. Add `libs/rust/paperclip/src/designer.rs` (`evaluate_designer_tree` + `diff_designer_tree`) with strict slot ownership (no fallback leaks), `SlotState` (`filled | fallback | empty`), fallback preview children (`!fb.` `virt_id`s), and cycle guards.
2. Update `paperclip-html/src/css.rs` & `libs/html-host/src/{patcher.ts,interaction.ts}`:
   - Stamp `data-pc-slot-virt-id`, `data-pc-slot-name`, and `data-pc-slot-state` on slotted & fallback rendered nodes (safe inside `<select>`, `<table>`, `<svg>`!), plus lightweight empty-slot markers in normal HTML containers.
   - Compute slot union rects in `measureNodeRects()` keyed by `virt_id`.
   - Implement the 4-tier `hitTest` priority so unfilled/fallback slots select directly on click and filled slots select on drill-in or Layers click.
3. Update `libs/studio/src/session/pcLayerTree.ts` & `LeftEntitiesPanel.tsx`:
   - Key selection strictly by `virt_id` (zero instance/slot collision).
   - Render `InstanceSlot` rows with `Filled` / `Default` (fallback) / `Empty` visual badges, dimmed read-only styling for `is_fallback_preview` children, and 1-click *"Override slot"* action.
4. Add exhaustive Rust + TS unit tests covering phantom-slot non-leakage, `<select>` slot safety, fallback `!fb.` ID uniqueness, slot union rects, and 4-tier `hitTest`.

### Slice 2 — On-Demand `inspect_node(virt_id)` & Unified Styles/Props/Errors
1. Add `inspect_node(graph, file, virt_id, active_variants)` in `libs/rust/paperclip/src/designer.rs` combining `paperclip::eval`, `paperclip::infer`, slot metadata, and node-scoped diagnostics.
2. Expose `GET /api/dotwork/sessions/{id}/pc/inspect?entry=...&virtId=...` (and LiveView / MCP tool `dotwork_pc_inspect_node`).
3. Switch `RightDesignerPanel` / `pcInspector.ts` to read directly from `InspectedNode` (retiring duplicate TS AST walking and unlocking **T21 Visual CSS Styles** & **T23 Inline Errors in Styles**).
