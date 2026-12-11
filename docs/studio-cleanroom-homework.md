# Design Homework — Clean-Room Dotwork Studio UX

> **Status:** Design Homework (Phase 1 — zero architecture, zero code, zero premature component lists).  
> **Core Thesis:** Dotwork is **not** a Figma clone, a Storybook wrapper, or an integration hub for third-party design tools. Dotwork is a **purpose-built, vibe-coding creative studio** powered by **Paperclip**, **multi-platform rendering** (Web, iOS SwiftUI, Android Compose, Metal/GLES), and **modular, user-authored rendering engines** — all designed as one calm, cohesive instrument.  
> **Grounded in:** [paperclip-dsl-to-studio-map.md](paperclip-dsl-to-studio-map.md) (complete 1:1 Paperclip v2 DSL ↔ Studio visual map), [ENGINE_SPEC.md](ENGINE_SPEC.md), [universal-creative-editing-homework.md](universal-creative-editing-homework.md), [change-reel-homework.md](change-reel-homework.md), [deep-comment-and-scoped-impact-homework.md](deep-comment-and-scoped-impact-homework.md), [live-design-bar-homework.md](live-design-bar-homework.md), original Paperclip Designer (`crcn/paperclip`), and clean inspector ergonomics from Open-Pencil.

---

## 1. Problem & Non-Goals

### The Real User Job
Creators use Dotwork to **vibe-code and directly craft real software and visual experiences for any platform** — switching fluidly between:
1. **Direct visual editing & Paperclip authoring** (screens, components, variants, slots, tokens, layout, typography, motion across Web, iOS SwiftUI, and Android Compose).
2. **Modular rendering engines — built-in or user-created** (GPU shaders, liquid glass wrappers, painterly brushwork, particle simulations, 3D scenes, generative typography, physics canvases — either standalone or mounted directly inside UI elements).
3. **Live AI & multiplayer collaboration** (pointing/pinning at any element, doodling over the screen, streaming parallel AI variations, reviewing blast radius visually, scrubbing Change Reel history, and tweaking live running apps).

Today's UI feels fragmented because features landed piecemeal and because UI-only assumptions leak into non-UI engines (and vice-versa). The clean-room job is:
> **Design one calm, modular Studio where Universal chrome stays rock-steady, every capability-specific panel/tool composes cleanly on or off based on what the active target or custom engine actually supports, and zero external-tool baggage gets in the way of vibe-coding.**

### Explicit Non-Goals
1. **Zero Figma / Storybook / third-party tool integration chrome:** No Figma importers/sync status, no Storybook connectors, no cloud-org billing/enterprise portals. Pure Dotwork + Paperclip competencies.
2. **Zero raw CSS / raw code editing inside Studio:** No raw CSS declaration key/value lists, no Global Targets escape-hatch forms, no in-Studio code editor or code-preview panels. Studio is **100% visual and token-driven** — code is abstracted away, Paperclip's linter enforces clean CSS/tokens on the AI behind the scenes, and anyone who wants raw code simply opens the `.pc` file in their IDE.
3. **No general-purpose vector/CAD suite:** No complex bezier pen-tool path editors or print/CMYK workflows.
4. **No visible error-management UX for designers:** Designers never triage compiler errors, stack traces, or red diagnostic counters — AI auto-heals silently in the background.
5. **No forced engine picker or pipeline wizard up front:** Creating or editing never requires understanding rendering internals, while custom engines remain first-class, inspectable, and drop-in usable the moment they exist in `engines/<name>/`.
6. **No dead or grayed-out chrome:** If an engine has no animations, the Motion/Playback module is simply absent — never a row of disabled play buttons.

---

## 2. Modular Composition Model: Universal Core vs. Engine-Composed Modules

This is the backbone of Dotwork's UX. Instead of hardcoding one bloated sidebar for every medium, Studio is composed from **Universal Modules** (always present) + **Capability-Gated Modules** (automatically composed in or out based on the active target, selected element, or custom engine schema).

### Part A — Universal Modules (Always On, Identical Across Every Engine & Platform)
1. **Infinite Stage & Spatial Navigation:** Pan, zoom dropdown (`50% / 100% / Fit All / Fit Selection`), smart guides & pixel measurements, marquee drag selection, multi-selection group box, optional canvas minimap, hierarchy breadcrumb, and rich right-click context menu.
2. **The 2-Bar Stage Shell (Strict 2-Bar Law):**
   - **Top Bar:** Primary mode switch (`Design` · `Preview` · `History`), live collaborator/agent **Presence Cluster** (click any avatar to enter Follow Mode), and **Export / Share** trigger.
   - **Bottom Dock:** Modular **Tool Slot** (universal tools `Select V`, `Hand H`, `Comment C`, `Doodle D` + active engine's contributed tools), **Direct with AI** toggle/shelf, and **Zoom Control**.
3. **Left Structure Rail (Collapsible, Switchable Panes):**
   - **Pages & Tree:** Collapsible Pages/Files header + unified **Element/Layer Tree** (sticky parent headers while scrolling, inline rename, drag-reorder indicators, eye/lock hover controls, semantic icons for Frames, Components, Instances, Slots, UI nodes, and Custom Engine elements).
   - **Library (Components & Assets):** Visual tiles of reusable Paperclip components, icons, images, and available **Mountable Engines / Starters** ready to drop onto the canvas.
   - **Tokens & Variables Manager:** First-class multi-mode token table (`Colors`, `Typography`, `Spacing`, `Radii`, `Motion` × `Dark | Light | Compact` columns, alias links, swatches, usage counts).
   - **Comments Index:** Filterable open/resolved pin list across all screens; clicking any item glides straight to that pin.
4. **AI Collaboration & Safety Modules (Always Available):**
   - Deep spatial pinning (piercing any nesting depth, instant or **Batch Queue** dispatch).
   - Canvas **Doodle** sketching (`D`) with color strokes and "Send Sketch".
   - **Direct with AI** dock shelf + crisp interactive **Choice Cards** when taste is ambiguous.
   - **Parallel Variations / Shotgun** live ghost artboards + immediate **Stop** control.
   - **Scoped Impact Review** (*"Only here"* vs. *"Update all N places"* vs. *"New variant"*) + expandable **Impact Gallery**.
   - **Dedicated Follow / Tour Mode** (emerald accent shell, spotlight halo, guided caption pill, instant yield on user pan/click).
   - **Stage-Native Change Reel (History Mode):** Live visual scrubbing across past snapshots, pinning past states, and compatibility-checked **Prepare Commit**.
5. **Host Shells & Utilities:**
   - **Desktop App Shell** (multi-tab title bar + Home Gallery + New Project + non-blocking Export/Ingestion progress overlays).
   - **Web Studio Shell** (single-project full canvas).
   - **Embedded Slim Shell** (`~400px` host sidepane with auto-tucked rails).
   - **Live Design Bar** (minimal floating pill inside a running dev app: draft-first pins, batch queue, explicit Save).
   - **Command Palette (`⌘K`)**, **Shortcuts Modal**, **Refinements Note Modal**, and **Dark / Light / Compact** appearance parity.

### Part B — Capability-Gated & Custom-Engine Modules (Compose On/Off Automatically)
Any built-in target (`html`, `swiftui`, `compose`, `skin`, `brushwork`) or **user-created custom engine** (`engines/<name>/schema.json` + `engine.ts`) activates *only* the modules matching its declared capabilities:

| Module | Activates When… | What the User Sees |
|---|---|---|
| **1. Declarative UI Styling** | Target is a UI platform (`html`, `swiftui`, `compose`) | **100% visual, token-first controls (zero raw CSS declarations):** Frame presets & Align/Distribute · Position & Pin Constraints (`Flow/Absolute/Sticky/Fixed`, `Rotation`) · Auto-Layout / Stack / Grid (`Hug/Fill/Fixed`, Gap, 4-side Padding, 9-point alignment matrix, Clip) · Appearance (Opacity, Blend, 4-corner Radius + **Squircle**) · Multi-layer **Fill** (Solid, Gradient, Image, **Glass** + 1-click Token Bind) · Multi-layer **Stroke** · **Typography** (visual type-scale tokens & alignment) · Multi-layer **Effects** (Shadow, Blur) · **Selection Colors** (batch-swap colors across a frame or multi-selection) · Visual **Shared Styles** (`extends`) with clean reuse badges. |
| **2. Paperclip Component & Variant System** | Node is a Paperclip component, instance, slot, or element | **Component Definition:** Variants, exposed visual Props + 1-click Property Bindings, Named **Slots** + fallbacks, visual Interactive States (`Hover`, `Focus`, `Pressed`, `Light`, `Compact`, breakpoints), **Used By** click-to-jump references · **Instance Controls:** Variant switches, Slot fills, Swap, Go to Main, Push/Reset Overrides, Detach · Focused **Component Workshop** isolation mode. |
| **3. Schema-Driven Engine Parameter Inspector** | Selection is a custom engine scene or custom engine element (`schema.elements[].args`) | Auto-composed grouped sections (`group`) and paired rows (`rowGroup`) using the exact same Design Kit controls: **Slider** (with visual `sweetRange` sweet-spot band!), **Number / Unit Box**, **Paired `vec2`**, **Color + Token Swatch**, **Angle Dial**, **Select / Segmented / Pills**, **Toggle**, **Text Input**, plus **Add/Reorder Child Engine Elements** (e.g. `Stage` → `Light`, `Emitter`, `BrushPass`) and **Seed / Reset Defaults**. |
| **4. Mounted / Wrapper Engine Module** | A `mountable: true` custom engine wraps or embeds inside a UI node (e.g. Liquid Glass button, 3D product card, shader hero) | Clean dual-layer switcher in the Inspector (**UI Layer** ↔ **Mounted Surface**), **Placement** (`Underlay` · `Overlay` · `Both`), **Bleed (`px`)** inset, **Platform Support** badges (`Web` · `iOS Metal` · `Android GLES`) with honest fallback guidance when a platform isn't covered, and one-click **Detach Surface**. |
| **5. Playback, Simulation & Motion Module** | Engine has `animate: true` (`clockModel: "simulation"`), declares `triggers`, OR UI element has transitions/blends | **Hidden completely for static engines!** When active: **Transitions & Springs** (duration, delay, easing/spring curve preview), **Enter/Exit & Looping Blends**, **Playback Controls** (Play / Pause / Restart / Time scrub / Seed reroll), **Driver Sliders** (scroll/pointer progress with threshold dot), and **Cue Trigger Buttons** (`Fire Enter`, custom engine cues). |
| **6. Virtual Sub-Layers / Passes Strip** | Engine exposes virtual sub-layers (e.g. Brushwork painterly passes, multi-pass GPU shaders) | Floating **Layers Strip Drawer** (horizontal pass thumbnails with visibility/solo/add pass) — hidden when an engine doesn't use sub-layers. |
| **7. Engine-Contributed Tools, Drops & Pipeline** | `engine.ts` / `schema.json` declares `tools`, `dropActions`, `pipeline`, or `clarifiers` | Custom **Canvas Tools** appear seamlessly in the Bottom Dock (e.g. Frame/Box/Text for UI; Brush for Brushwork; Orbit/Light for 3D) · Dropping an image/model/audio pops a crisp **Drop Action Picker** (*"Place Image"*, *"Use as Shader Texture"*, *"Extract Palette"*) · **Pipeline Strip** renders only if the engine defines multi-stage steps (`Sketch → Wash → Glaze`). |
| **8. Multi-Platform Preview & Export Module** | Adapts to declared `platforms` + `exportFormats` | Preview HUD shows **only** the platforms this project/engine targets (`Web`, `iOS SwiftUI`, `Android Compose`, `Metal`, `GLES`), responsive device widths, and A11y checks (`Contrast`, `Calm`, `No Blur`, `RTL`) for UI targets. Export Popover shows only valid bundle/target exports (`Web`, `iOS`, `Android`, `.dotwork`, custom engine formats). |

---

## 3. End-to-End User Flows

### Flow 1 — Vibe-Coding a Multi-Platform App from Scratch (0 → 1)
1. Open Dotwork → calm **Home Gallery** → **New Project** (pick *Multi-Platform App*, *Design System*, *Visual Canvas*, or *Start from Prompt*).
2. Drop a Screen (`F`) or prompt the AI directly from the Bottom Dock (`Direct with AI` / Taste Explorer 3-way visual directions).
3. Refine directly with Auto-Layout, Fill/Glass/Token controls, inline text editing (`T`), and **Selection Colors**, or drop pins (`C`) / doodle (`D`) for rapid AI iteration.
4. Flip into **Preview** → check Web, iOS SwiftUI, and Android Compose side-by-side at Phone/Tablet/Desktop widths + Dark/Light + A11y toggles.

### Flow 2 — Authoring a Reusable Paperclip Component & Token System
1. Select a card or button → right-click **Create Component** → double-click to enter **Component Workshop** (Top Bar morphs with violet cue).
2. In **Properties**, define Variants (`tone`, `size`), named **Slots** (`icon`, `children`), `:hover`/`:focus` Triggers, and bind Fill/Radius to tokens in the **Tokens & Variables** table.
3. Review **Used By** to inspect all screens referencing the component, then click **Done** (`Esc`) to return cleanly to the canvas.

### Flow 3 — Using a User-Created Custom Rendering Engine (Standalone)
1. Creator adds `engines/ferro-synth/` (`schema.json` + `engine.ts`) — zero Studio modifications needed.
2. Opens a `.pc` scene using that engine:
   - Studio automatically hides irrelevant CSS/HTML typography panels and composes the **Schema-Driven Parameter Inspector** (`group` sections, sliders with `sweetRange`, color tokens, `vec2` pairs, angle dials, enum pills).
   - If `animate: false` (static engine), the **Playback / Motion** module is completely absent; if `animate: true`, Play/Pause/Scrub + Cue triggers appear cleanly.
   - Any custom `tools` appear in the Bottom Dock; dropping a reference image triggers the engine's `dropActions` picker; `pipeline` steps (if declared) appear in the Pipeline Strip.
   - AI pinning, doodling, Shotgun variations, Follow mode, and Change Reel history all work **identically** on the custom engine canvas.

### Flow 4 — Mounting a Custom Engine Inside a Real UI Element (Mixed-Media Composition)
1. Designer selects a real interactive Button or Hero Card on a Web/iOS screen.
2. From the **Library** (or via AI prompt *"wrap this button in interactive liquid glass"*), mounts `liquid-glass` onto the Button.
3. The Right Inspector cleanly shows the **Mounted Surface** card alongside the UI styles: toggle **UI Layer ↔ Mounted Surface**, adjust **Placement** (`Underlay` / `Overlay` / `Both`) and **Bleed (`px`)**, tune the glass schema sliders (`refraction`, `tint`, `roughness`), and see honest **Platform Badges** (`Web ✓` · `iOS Metal ✓` · `Android fallback`) — while the button's real text, slots, and accessibility stay 100% intact.

### Flow 5 — Spatial AI Collaboration, Shotgun Variations & Blast-Radius Safety
1. Pin any nested element (`C`) or queue 3 pins in **Batch Mode**, or sketch a motion arrow (`D`).
2. Watch live progress or parallel **Shotgun** ghost artboards stream onto canvas with an immediate **Stop** button.
3. If an edit touches a shared component or token, pick from plain visual scope options (*"Only this copy"* vs. *"Update all 8 screens"* vs. *"New variant"*) with an expandable **Impact Gallery**.

### Flow 6 — Multiplayer Follow, Change Reel History & Live Design Bar
1. Click an active collaborator/agent avatar in the Top Bar → enter **Follow / Tour Mode** (emerald border, spotlight halo, caption pill; yields immediately on pan/click).
2. Click **History** → scrub live through the **Change Reel**, pin a past state for selective AI bring-back, or **Prepare Commit** with visual impact verification.
3. Inside a running dev app, summon the **Live Design Bar** (minimal floating pill) to pin/queue live draft tweaks and **Save** only when ready.

---

## 4. Adversarial & Edge Scenarios

1. **Brand-new custom engine with minimal schema (only 2 static args, no animation, no tools, no sub-layers):** Studio renders a super crisp, minimal inspector with *only* those 2 controls + universal canvas/AI/history bars — zero empty tabs, zero disabled playback chrome, zero HTML layout clutter.
2. **Rich custom engine with 30+ params, custom tools, sub-layers, triggers, and pipeline stages:** Grouped sections collapse cleanly, `rowGroup` pairs compact inputs, `sweetRange` prevents accidental wild values, and sub-layers tuck into the toggleable Layers Strip Drawer without crowding the canvas.
3. **Mixed-media screen mixing UI + mounted shader + 3D viewport across Web & iOS:** Selecting the UI card vs. the mounted surface is effortless and unambiguous; if an effect isn't portable to a target platform, Studio calmly explains the tradeoff and offers a native fallback instead of faking a broken box.
4. **Concurrent human + AI edits:** Human drag/input always wins focus; incoming AI updates never steal focus, jump the camera, or wipe active text fields.
5. **AI hits an internal compile/schema/lint slip:** Zero red error banners or stack traces shown to the user; last valid frame holds while AI auto-heals silently.
6. **Mid-flight cancellation of Shotgun / AI generation:** Clicking **Stop** immediately removes ghost artboards and leaves undoable, clean state.
7. **Scale & Narrow Viewports (`380px` Embedded Slim vs. 20+ artboards):** Sidebars auto-tuck cleanly in Slim mode; sticky tree headers, search, and Canvas Minimap keep huge canvases effortless.
8. **Theme & Accessibility stress (`Light`, `High Contrast`, `No Blur`, `Calm`, `RTL`):** Every L0–L3 surface step, focus ring, and badge remains WCAG AA legible without relying on backdrop blur.

---

## 5. Behavioral Quirks & Hard Invariants

1. **Universal Core, Modular Capabilities:** Never show controls for capabilities the active target/engine doesn't have (e.g., no animation bar on a static engine, no CSS typography on a pure particle field, no irrelevant platform tabs).
2. **Custom Engines Are First-Class Citizens:** A user-authored `engines/<name>/` plugin must look, feel, and compose *indistinguishably* from built-in targets — same tokens, same control grammar, same AI/Pin/Doodle/History/Follow/Export flows.
3. **The 2-Bar Law:** At most one top floating shell and one bottom floating shell on stage; secondary modes morph them in place with an unmistakable exit (`Done` / `Unfollow` / `Stop` / `Esc`).
4. **One Surface Ladder Everywhere:** `L0` Stage backdrop · `L1` Side rails & sections · `L2` *All* floating surfaces (Modals, Popovers, Menus, Tooltips, Floating Bars, Drawers, Toasts) · `L3` Interactive controls.
5. **100% Visual, Zero Raw Code / Zero Error Chrome:** No raw CSS key/value lists, no in-app code editors, no red compiler error badges, no Figma/Storybook sync chrome. Paperclip's linter enforces clean CSS/tokens on the AI behind the scenes; designers stay 100% visual.
6. **Progressive Disclosure:** Clean visual defaults for vibe-coding; deeper authoring controls (Shared Styles, Slots, Triggers, Used By, custom engine groups) tuck neatly into collapsible sections so beginners stay calm and power users stay fast.
7. **Never Steal Camera or Focus:** Background sync, agent activity, and presence never hijack viewport or focus; Follow Mode always yields immediately on user pan/click.
8. **Dark & Light Are Equal First-Class Citizens:** Designed natively side-by-side from token zero.

---

## 6. Clean-Room Paperclip Screen & State Map

Every single screen and state we will design cleanly in a fresh Paperclip directory (`libs/ui/src/studio-cleanroom.dotproj/`):

| Band | Screens & States to Design |
|---|---|
| **0 · System Foundations** | Unified L0–L3 Surface Ladder (Dark + Light), 6-step Type Ramp, 12-step Spacing, Canonical Icons, Minimal Atoms & Molecules (every primitive earned by the screens below) |
| **1 · Entry, Desktop & Utilities** | Desktop Home Gallery (populated + empty), New Project (zero engine jargon), Multi-Tab Desktop Chrome, Unified Export Popover (adapts to engine formats) & Background Progress, Command Palette (`⌘K`), Shortcuts & Refinements |
| **2 · Universal Stage & Left Panes** | Full Design Stage (Dark + Light), Modular Bottom Dock (Universal tools + Engine-contributed tool slot), Marquee + Multi-Selection Group Box, Smart Guides + Minimap + Hierarchy Breadcrumb + Context Menu, Pages & Sticky Layer Tree (showing Slots, Inserts & Override dots), Library (Components + Shared Styles + Mountable Engines/Assets), **Global Tokens, Fonts & Motion Presets Table** (`Dark`/`Light`/`Compact` + namespaces), Comments Index |
| **3 · Paperclip UI, States & Motion Modules (1:1 DSL)** | Canvas Page Inspector (Empty selection), **Active Compound State Bar** (`Base`, `Hover`, `solid + hover`, `Enter`/`Exit`, `::placeholder`), Full Visual `Design` Tab (Auto-Layout, Appearance + Squircle, Multi-Layer Fill/Glass/Derived Color/Stroke/Effects, Typography & Font picker, Selection Colors, Shared Style Mixins stack + nested states), Full Visual `Properties` Tab (Typed Props + Prop Namespaces + `@doc` Metadata editor, Variants + Visual `When…` Universal Triggers, Slots + Ambient Styles + Inserts, Deep Instance Overrides with Reset/Push, Used By, Cross-Platform Contract badge), Full Visual `Motion` Tab (State Transitions + Named Presets, **Time Keyframe Blend Tracks** `0%→100%`, **Continuous Driver Blend Scrubbers** `0→1`, Live Playtest), Component Workshop Isolation, Popovers (Color/Derived-Token/Glass, Variant, Token Picker) |
| **4 · Custom Engine & Mixed-Media Modules** | **Minimal Static Custom Engine** (proving zero dead animation/UI chrome!), **Rich Animated Custom Engine** (Schema-driven groups, `sweetRange` sliders, `vec2`, angle dial, color tokens, Playback/Triggers bar, Custom Dock Tools, Pipeline Strip, Virtual Sub-Layers Strip), **Mounted Wrapper Engine on UI** (UI Layer ↔ Mounted Surface switcher, Underlay/Overlay/Both, Bleed, Platform compatibility + honest fallback), **Media Drop Action Picker** |
| **5 · Vibe-Coding AI & Multiplayer** | Deep Canvas Pinning (Single + Batch Queue), Comment Thread, Doodle Sketch Mode, Direct with AI Dock Shelf + Interactive Choice Card, Parallel Shotgun Ghost Artboards (+ Stop state), Scoped Impact Review Gallery, Dedicated Follow / Tour Spotlight Mode |
| **6 · Preview, History & Compact Shells** | Multi-Platform Preview Mode (Web / iOS / Android + Device Widths + A11y HUD), Stage-Native Change Reel History Mode (Scrubbing + Past-State Pinning + Prepare Commit), Embedded Slim Studio (`~400px`), Live Design Bar (idle pill, active draft/pin, batch queue, save review) |
