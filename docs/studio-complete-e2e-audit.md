# Dotwork Studio — Complete End-to-End Audit ("Works With Zero AI")

> **Design North Star:** If every AI feature were switched off tomorrow, Dotwork Studio must still be a complete, joyful, end-to-end visual design & authoring tool across Paperclip UI (`html`, `swiftui`, `compose`) and all custom Dotwork engines — without ever forcing users into raw CSS or code.

This audit puts **every panel, every canvas tool, every mutation, every modal, and every keyboard shortcut** under the microscope, grounded in:
- Original Paperclip Designer (`/Users/craig/Developer/crcn/paperclip/libs/designer/`)
- Framer (Stacks vs. Freeform, Pinning, Direct Gap/Padding Handles) & Webflow/Webstudio (Flow-first CSS & 6-State Provenance)
- Current Dotwork Rust AST (`libs/rust/paperclip/src/mutate.rs`) & Studio (`libs/studio/`, `libs/html-host/`)

---

## 1. Deep Analysis: Canvas Direct Manipulation & Relative Positioning

### What Original Paperclip Did (`crcn/paperclip`)
Inspecting `domains/ui/state.ts:44-98` (`handleDragEvent`) and `Canvas/Tools/index.tsx:148-154`:
- Dragging any nested element wrote `position: relative` (if `static`), `left: Δx`, `top: Δy`, plus explicit `width` and `height`.
- **Why original Paperclip eventually disabled it (`false && style?.position && /relative|fixed|absolute/`):**
  1. `position: relative; left/top` leaves an **invisible layout hole** in Flexbox where the element used to sit, causing overlaps at other viewport sizes.
  2. Writing hardcoded `width`/`height` on drag destroys responsive `Hug` / `Fill` sizing.
  3. Dragging a sibling across a Flex row should **reorder the AST child** (`MoveNode`), not translate it with CSS offsets.

### Dotwork's Recommended Architecture: "Flow-First, Zero-Broken-CSS"
Currently in `libs/html-host/src/selectionManipulator.ts`, top-level `@frame` artboards support Move/Resize/Scale/Nudge, while **nested HTML elements only expose `canRotate: true`**. We should upgrade nested canvas manipulation to this clean 4-part model:

| User Gesture on Nested Element | Resulting AST / Style Behavior | Clean CSS Guarantee |
|---|---|---|
| **Drag a Flow Child** | **Live Flex/Grid Reorder & Reparent:** renders 1.5px insertion line between siblings or highlights container/`<Slot>` drop zone; commits `MoveNode(Before \| Inside \| After)`. | Zero broken `left/top` offsets; real semantic tree order. |
| **Drag Edge/Corner Resize Handle** | **Sizing-Aware Resize:** updates `width`/`height` (snapping to `t.space*` tokens or `100%` Fill); double-click edge handle snaps back to `Hug` (`auto`). | Preserves `Hug`/`Fill`/`Fixed` intent explicitly. |
| **Hover-Drag Padding / Gap / Radius Handles** | **On-Canvas Spatial Scrubbing (Framer / Utopia):** drag inner edges for `padding`, between siblings for `gap`, corner dots for `radius` — all snapping to theme tokens with live readout pill. | Solves 95% of "pushing pixels" without touching `position`. |
| **Explicit Free Placement (`Absolute` / `Fixed`) OR Optical Nudge** | **Only when opted in:** (a) Switching `Position → Absolute/Fixed` enables free canvas dragging with **Framer-style edge Pinning** (`top/right/bottom/left` pins shown on canvas). (b) Switching `Position → Relative` unlocks explicit `Offset X/Y` (or `⌥ + Arrow` nudges `margin`) for optical 1–4px craft tweaks. | Intentional overlays & optical nudges work cleanly; flow layouts can never be accidentally corrupted. |

---

## 2. Left Rail — Complete Zero-AI Surface Audit

Shared `RailShell` with crisp segmented tabs (**Pages/Files · Layers · Components · Tokens · Assets** — collapsed cleanly to the 3 primary tabs `Files | Layers | System` or `Pages | Layers | Assets` with `Components` + `Tokens` inside System so the tab bar never overflows).

| Area | Required Capabilities (Zero-AI Complete) | Current Status in Dotwork | Clean-Room Design Needed |
|---|---|---|---|
| **Files & Folders (Pages)** | Tree of project `.pc` files, folders, and engine bundles; `+ New File (.pc / engine)`, `+ New Folder`, **Inline Rename**, **Duplicate File**, **Move File into Folder (D&D)**, **Delete File** (with safe refactor / detach-inline policy), **Quick Search Filter (`⌘P` / `^F`)**, active page indicator, expand/collapse folders, right-click Context Menu. | `renameFile` & `deleteFile` exist in `LeftPanel.tsx`; **Missing:** `+ New Folder`, drag-to-move file into folder, full clean-room file/folder tree UI & modals. | Dedicated **Files & Folders** panel state + `+ New` menu + Context Menu + Refactor Confirm sheet. |
| **Layers / Scene Graph** | Unified `TreeView` for HTML/SwiftUI/Compose DOM (`@frame` Artboards, Elements, Instances, `<Slot>` + `insert` overrides, Text, Mounted Engine badge) AND 3D Entities / SVG Sub-layers. **Drag-and-drop reorder & reparent** (`Before / Inside / After`), **Inline Double-Click Rename**, **Visibility Toggle (Eye)**, **Lock / AI-Protect Lock**, **Collapse/Expand All**, **Search/Filter Layers**, **Context Menu** (Create Component `⌥⌘K`, Detach Instance, Convert to Slot, Wrap in Stack `⇧A`, Duplicate `⌘D`, Copy/Paste/Copy Styles, Go to Main Component, Delete). | `MoveNode`, `RenameNode`, `DeleteNode`, `DuplicateNode`, `ConvertToComponent`, `DetachInstance`, `ConvertToSlot`, `UnwrapSlot`, `OverrideSlot` all exist in Rust `mutate.rs`! **Missing in Rust:** `WrapInElement` / `UnwrapElement` (`⇧A` auto-layout wrap!). | Full Layer Tree states (Component, Instance, Slot Fallback vs. Inserted, Mounted Surface, AI-Locked, Hidden, Multi-selected) + Context Menu. |
| **Components Pane (Global)** | Browse all `public component`s across the project grouped by file/folder; **live thumbnail preview**; **Drag-and-drop onto canvas or into Layers** (auto-inserts `EnsureImport`); **+ New Component**; double-click to enter **Component Workshop**; shows instance usage count (`Used in 8 screens`). | `CreateComponent` & `EnsureImport` exist in Rust. | Clean-room **Components Grid / List** + Drag-to-Insert preview. |
| **Tokens & Styles Pane (Global)** | Browse & edit all `token` groups (Color, Space, Radius, Type, Shadow, Opacity) + `public style` Mixins + `public trigger` Breakpoints; **Mode Columns** (`Base | Atelier | Daylight | Compact`) so you edit themes side-by-side visually; **+ Add Token**, **+ Add Theme Mode**, **+ Add Mixin**, **+ Add Trigger**, safe Rename/Delete. | `SetToken`, `AddToken`, `RemoveToken`, `AddStyleMixin`, `RemoveStyleMixin` exist in Rust. **Missing in Rust:** `SetTokenVariant`, `AddVariantTrigger` / `UpdateTrigger`, `RenameToken` refactor. | Clean-room **Tokens Table & Theme Matrix** + **Shared Style Mixins** + **Reusable Triggers** editor. |
| **Assets / Media** | Project images, SVGs, fonts, Lottie, 3D GLTF models; drag from OS Finder onto Assets or Canvas; upload/copy into project; click or drag to insert. | Blob asset pipeline exists. | Clean-room **Assets Grid** + Drop-on-Canvas action menu. |

---

## 3. Center Canvas — Complete Zero-AI Surface Audit

| Canvas Affordance | Required Capabilities (Zero-AI Complete) | Current Status in Dotwork | Gap / Design Action |
|---|---|---|---|
| **Viewport Navigation** | Trackpad two-finger pan, Space+drag Hand tool, pinch/⌘-scroll zoom, `⌘0` 100%, `⌘1` Fit All, `⌘2` Fit Selection, Zoom popover (`50% / 100% / 200% / Fit`), **Artboard Quick-Jump**. | Exists in `Stage.tsx`. | Clean-room Zoom/Canvas pill inside Bottom Bar. |
| **Selection & Multi-Select** | Click selects logical group; `⌘`-click deep-selects leaf; **Double-click** drills in or opens **Inline Text Editor**; **Shift-click** & **Marquee drag** multi-select (`Select All ⌘A`, `Esc` select parent); Hover highlight outline + element name tag; Breadcrumb bar at bottom/top of selection. | Single + multi-select + marquee exist. **Missing:** Double-click inline Text Editor directly on canvas (Paperclip's `Tools/TextEditor`)! | Design **Inline Canvas Text Editor** + **Multi-select bounding box** + **Selection Breadcrumb**. |
| **Insertion Tools (Bottom Bar)** | `V` Select · `H` Hand · `F` Frame / Stack (drag on canvas = new `@frame` artboard; drag inside container = new Flex `div`) · `T` Text (click to insert & type immediately) · `R`/`B` Box/Media · `I` Insert Component / Primitive / Mounted Engine popover · `C` Pin/Comment · `D` Doodle *(optional/collapses when unused)*. | `InsertChildElement` & `CreateComponent` exist in Rust. **Missing in `@dotwork/html-host`:** Interactive `F` Frame-draw, `T` Text-place, `I` Quick-Insert palette wired to `htmlPlugin.canvasTools`! | Design full **Zero-AI Insert Toolset** + **`I` Quick Insert Popover** (Components, Elements, Engines, Media). |
| **Direct Manipulation (Flow-First)** | Top-level `@frame` move/resize/presets (Mobile `393` / Tablet `768` / Desktop `1440`) + **Nested Flow Reorder (D&D insertion line)** + **Sizing-Aware Resize Handles** + **Hover Gap/Padding/Radius Scrub Handles** + **Absolute Pinning Lines** + **Smart Alignment Guides & Distance Readouts (`⌥`-hover)** + **Rotation Handle** (when applicable). | `@frame` move/resize + nested rotate exist. **Missing:** Nested flow D&D reorder, nested resize handles, on-canvas Gap/Padding/Radius handles, `⌥`-measure distance guides, Absolute pinning overlay. | Design **Canvas Overlays Spec Artboard** (Gap/Padding/Radius handles, Insertion Line, Distance Guides, Pin Anchors). |
| **Clipboard & Structural Ops** | `⌘X` Cut, `⌘C` Copy, `⌘V` Paste (inside/after selection), `⌥⌘C`/`⌥⌘V` Copy/Paste Styles, `⌘D` Duplicate, `⌫` Delete, `⇧A` Wrap in Stack, `⇧⌘G` Ungroup/Unwrap, `⌥⌘K` Create Component, `⇧⌘K` Detach Instance, `⌘Z` / `⇧⌘Z` Undo/Redo (per-actor algebraic!). | Undo/Redo, Duplicate, Delete, CreateComponent, DetachInstance exist in Rust. **Missing:** `WrapInElement`, `UnwrapElement`, Clipboard Copy/Paste AST subtree, Copy/Paste Styles. | Add `WrapInElement` & `UnwrapElement` to Phase 3 Rust checklist. |
| **Artboard Header & Breakpoints** | Frame title (double-click to rename), dimensions (`393 × 852`), Device Preset picker, **Variant / Theme Mode pill** on artboard (`mode: t.daylight`), **+ Duplicate Breakpoint** (synced side-by-side Mobile / Desktop preview). | Artboard header exists. | Show clean minimal Artboard Header with Breakpoint & Theme chip. |
| **Canvas Modes** | `Design` (editing + overlays) · `Preview` (interactive runtime, zero handles, device/theme switcher, playable HUD for simulation engines, **Edit Here** state capture) · `History` (time-travel scrubber / Change Reel / Restore checkpoint). | All 3 modes exist conceptually. | Design **Preview & History Mode** living moment artboard (Step 2B). |

---

## 4. Right Rail — Complete Zero-AI Surface Audit

Shared `RailShell` with clean 2–3 tabs (driven by capabilities — dead tabs vanish): **Design · Properties · Motion** *(+ **AI** only when AI is enabled)*.

| Tab / Section | Required Controls (Zero-AI Complete) | Provenance & Expressive Inputs |
|---|---|---|
| **Context Header** | Selected node icon + editable name + tag/component badge (`div`, `button`, `PricingCard`) + **AI-Protect Lock** + `⋯` actions; **Surface Switcher** (`UI Layer ↔ Mounted Material`) if mounted engine present. | Shows Mixed indicator when multi-selecting. |
| **Design · State & Variant Bar** | Interactive state pills (`Base | Hover | Focus | Active | Disabled`) + Component Variants (`tone`, `size`) + **+ Add Variant** + **Trigger Picker** (`mobile`, `tablet`, `desktop`). | Active state tint (`t.local` / `t.component`) clearly warns you are editing a variant/state override! |
| **Design · Shared Style Mixins** | Apply / extend / detach reusable `style` mixins (`extends cardBase`), reorder cascade, **Create Mixin from selection**. | Inherited mixin values show amber `remote` provenance. |
| **Design · Layout** | Display (`Stack Row / Stack Col / Grid / Block / None`), Alignment 3×3 Matrix, Distribution (`Start / Center / End / Space Between`), **Gap** (`Expressive Value Input`), Wrap toggle, **Visual Padding & Margin Box** (click any side or linked X/Y -> Expressive Value Input with `8px → ◆ space4`), **Position** (`Flow` default vs. `Relative` w/ Offset X/Y vs. `Absolute / Fixed / Sticky` w/ Framer Pinning Matrix + Z-index). | Every label uses 6-state provenance; click label → `OriginPopover`; `⌥`-click resets. |
| **Design · Size** | Width & Height (`Hug` / `Fill` / `Fixed` + Expressive Value Input with inline clickable `px/%/rem/vw/auto`), Aspect Ratio lock, Min/Max W/H (behind `Show more`), Overflow (`Visible / Clip / Scroll`). | Token pills (`◆ controlSm`) unmistakable. |
| **Design · Appearance & Fill** | Opacity slider, Corner Radius (unified or 4-corner `Quad4` + Squircle toggle), Fill Stack (`+` Solid Color Token / Tint % / Gradient / Image), Border Row (`[ ■ border ] [ 1 px ] [ Solid ]`), Shadow Summary Chip (`[ ◐ Soft · 0·12·32 ]` → `ShadowVisualPopover`), Blend Mode & Backdrop Blur (behind `Show more`). | Zero raw CSS syntax anywhere. |
| **Design · Typography** | Font Family (with Hover-Peek), Weight, Size, Line Height, Letter Spacing, Align, Text Color Token Pill, Truncate/Ellipsis, **Text Style Mixin** quick-apply. *(Hidden when selection cannot contain text unless container inherits!)* | Hover-Peek previews fonts/styles live on canvas. |
| **Properties Tab** | **On Instance:** Swap Component (`SelectPicker`), Toggle Variants, Typed Props (String, Number, Bool, Enum, Color, Ref, `PropRefPill` binding), Slot list (Edit / Reset to Fallback / Insert into Slot), **Go to Main / Detach Instance**. **On Semantic HTML Element:** Tag switcher (`div/section/nav/button/a/input/img`), `href`, `src` (Asset Picker), `alt`, `placeholder`, `type`, `aria-label`. **On Component Definition:** Props list (`+ Add Prop`, type, default, `@doc`), Variants & Triggers, Slots (`+ Add Slot`), Sample Prop Presets (*Default / Long Copy / Empty*), Used By list. | Zero-code 1:1 map to Paperclip AST. |
| **Motion Tab** | *(Capability-gated: hidden on static engines!)* State Transitions (`property`, `duration`, `CurveEditor` spring/cubic-bezier with presets), Time Keyframe / Driver `blend` editor (`TrackScrubber`, stop timing, playtest). | Pure visual curves & stops. |
| **Custom / Mounted Engine Sections** | Auto-generated from engine `schema.json` using the exact same primitives (`SliderTrack` with `@sweet` bands, `Vec2`/`Vec3`, `AngleDial`, `SelectPicker` w/ Peek, `ColorInput`, `AssetPicker`, Placement/Bleed, Platform Support badges). | Zero dead controls; zero hardcoded engine UI. |

---

## 5. Missing Rust / Studio Mechanics Discovered by This Audit

Because Dotwork's Rust `MutationOp` (`libs/rust/paperclip/src/mutate.rs`) is already remarkably mature (~40 invertible ops!), only a small, crisp set of additions is needed for **100% Zero-AI Parity**:

1. **Rust AST (`paperclip/src/mutate.rs`):**
   - `WrapInElement` & `UnwrapElement` (for `⇧A` Wrap in Stack / `⇧⌘G` Ungroup)
   - `InsertTextNode` (direct `T` text insertion without wrapping in a dummy element)
   - `SetTokenVariant` & `AddDocumentVariant` (visual theme mode token editing)
   - `AddTrigger` / `UpdateTrigger` / `RemoveTrigger` (visual breakpoint/trigger editing)
   - `RenameToken` / `RenameStyleMixin` (workspace-safe refactor)
2. **Project / File System (`dotwork-server` + `LeftPanel`):**
   - `createFile` (`.pc` or engine), `createFolder`, `moveFile` (drag into folder with import-path rewrite!)
3. **HTML Canvas Host (`@dotwork/html-host`):**
   - Nested element **Flow D&D Reorder/Reparent** (live insertion indicator → `MoveNode`)
   - Nested element **Sizing-Aware Resize Handles** + **Hover Gap/Padding/Radius Scrub Handles**
   - **`F` Frame/Stack Draw**, **`T` Click-to-Insert & Inline Double-Click Text Editor**, **`I` Quick-Insert Palette**
   - **Absolute/Fixed Edge Pinning Overlay** & **`⌥`-Hover Distance Measurement Guides**
   - **Clipboard Subtree Copy/Paste** & **Copy/Paste Styles**

---

## 6. Clean-Room Design Roadmap (Updated to Include Zero-AI Completeness)

- **Step 1 (Done):** Foundations, Multi-Theme Modes (`ObsidianQuiet`, `WarmAtelier`, `PaperDaylight`, `Compact`), and Hero Direction (`taste-explore.pc`).
- **Step 2A (Done — Ready to Preview):** 4 Clean Expressive Input Primitives + Popovers (`primitives.pc`) + 3 Living Moments (`moments.pc`: Expressive Inputs, Vibe-Code + Doodle, Modular Engines).
- **Step 2B (Next):** **Zero-AI Complete Workbench Moments (`workbench.pc`)**:
  1. **Canvas Direct Manipulation & Insertion Spec:** Flow Reorder insertion line, Hover Gap/Padding/Radius scrub handles, Inline Canvas Text Editor, `⌥`-Measure distance guides, Absolute Pinning overlay, `I` Quick-Insert palette, and Right-Click Context Menu.
  2. **Zero-AI Full Left Rail & Global System:** Files & Folders tree (`+ New File/Folder`, search, context menu), Components Library grid, and Global Tokens & Theme Matrix (`Base | Atelier | Daylight`).
  3. **Zero-AI Full Right Rail (Design + Properties + Motion):** Complete Layout/Position/Size/Spacing Box/Appearance/Typography + Component Workshop State Matrix + Properties (Swap, Props, Slots, Semantic Attrs).
  4. **Preview, Multiplayer Follow, & History Mode:** Clean runtime Preview (with "Edit Here" state handoff), Presence Follow pill, and History Change Reel.
- **Step 3:** Zero-lint extraction into production-ready `@dotwork/ui` `.pc` modules.
- **Step 4:** Vertical-slice fold-in into `@dotwork/studio`, `@dotwork/html-host`, and `paperclip/src/mutate.rs`.
