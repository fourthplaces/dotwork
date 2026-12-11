# Phase A — Exhaustive User Flows → Triggers → UI Surfaces, Modals & Atomic Blueprint

> **Purpose:** Enumerate *every* real user flow across Dotwork Studio — UI design, Brushwork/Shaders/3D/Games/Mounted engines, Animations/Blends, AI Dialogue & Doodling, Multiplayer Follow, History/Change Reel, Token Binding & Variant Overrides — map every triggered UI surface/modal/bar state, and **pattern-match** them down to the smallest, whisper-consistent **Atomic System** (Atoms → Molecules → Organisms) for the clean-room Paperclip directory `libs/ui/src/studio-cleanroom.dotproj/`.
>
> **Vibe-Coding Quietness Filter (North Star):** *Only show what is absolutely necessary within reach to noodle and steer visually. Everything deeper stays calmly tucked one click away so the canvas and creative flow breathe.*

---

## 1. Exhaustive User-Flow → Trigger → UI Matrix (32 Concrete Flows)

### A. Entry, Workspace & Global Assets
| # | User Flow | Trigger | Primary UI Rendered | Secondary / Modal / Popover |
|---|---|---|---|---|
| **1** | **Open Desktop App** | App launch | **Home Gallery** (DesktopTabBar + ProjectCard grid + Filter pills + Search) | Empty State CTA when zero projects |
| **2** | **Start New Project** | Click `+ New` | **New Study Modal** (Title + calm visual starters: *App*, *Design System*, *Visual Canvas*, *Story/Book*, *From Prompt*) | Optional 3-way **Taste Explorer** on blank stage |
| **3** | **Drop Reference / Media on Canvas** | Drag image / SVG / PDF / GLB / JSON onto stage | **Drop Action Picker Popover** (anchored at drop point: *Place Image*, *Extract Palette*, *Match Vibe (3 Takes)*, or active engine's `dropActions`) | **Ingestion Loader Overlay** (non-blocking L2 pill) |
| **4** | **Manage Global Components & Tokens** | Open Left Rail → `Library` or `Tokens` tab | **Left Rail (`Library`):** visual Component tiles + Shared Styles + Mountable Engines.<br>**Left Rail (`Tokens`):** quick color/space/font overview + `Open Table` | **Global Tokens, Fonts & Triggers Drawer/Modal** (Collections × `Base \| Light \| Compact \| Mobile` columns + Global Reusable Triggers) |
| **5** | **Export / Share** | Click `Export` in Top Bar or Desktop Tab Bar | **Export Popover** (adapts chips to valid target formats: Web, SwiftUI, Compose, `.dotwork`, SVG, Lottie) | **Export Progress Toast** (non-blocking L2 corner pill) |
| **6** | **Quick Jump / Shortcuts** | Press `⌘K` or `?` | **Command Palette Modal** (search pages, screens, components, tokens, actions) | **Shortcuts Modal** (grouped `ShortcutRow`s) |

### B. Canvas Modes & Dynamic Top / Bottom Bars (Strict 2-Bar Law)
| # | User Flow | Trigger | Top Bar State (Morphs In-Place) | Bottom Bar State (Morphs In-Place) |
|---|---|---|---|---|
| **7** | **Default Design Mode (Static UI)** | Default / click `Design` | `Design (active) \| Preview \| History` · `PresenceCluster` · `Export` | `[Select V, Frame F, Text T, Pin C, Doodle D]` · `✦ AI` (collapsed) · `Zoom` |
| **8** | **Interactive Preview Mode (UI)** | Click `Preview` or `⌘P` | Sidebars tuck · **Preview HUD** (`Back` · `Auto/390/768/1440` · `Web/iOS/Android` · `Theme/A11y` · `Edit Here` · `Pop Out`) | Minimal floating `Zoom` (or auto-hides on interaction) |
| **9** | **Playable Preview Mode (Game/Sim)** | Click `Preview` on `solaris-arena` / `platformer` / `brushwork` | **Playable Preview HUD** (`Back` · `Restart` · Keybindings pill `WASD · Space` · `Seed`) | Simulation status / FPS-free clean exit |
| **10** | **History Mode (Change Reel)** | Click `History` | `Design \| Preview \| History (active)` (read-only stage safety cue) | **Expandable Dock Shelf → Change Reel Scrubber** (Play, revision ticks, timestamp, `Diff`, `Pin Past State`, `Restore`) |
| **11** | **Component Workshop (Isolation)** | Double-click any Component | **Workshop Top Bar** (violet accent border · `← Done` · Component name · `State Matrix` toggle · `Used by N`) | Normal UI tools + `✦ AI` + `Zoom` |
| **12** | **Multiplayer Follow / Tour** | Click active collaborator/agent avatar | **Follow Top Bar** (emerald border · Avatar + `"Following Design Agent"` · `Next` · `Unfollow`) | Yields to **Paused** (amber border · `Resume`) the instant user pans/clicks; **AttentionSpotlight** halo + caption pill on target |
| **13** | **Expand / Collapse Side Rails** | Click rail toggle or `⌘[` / `⌘]` | Rails collapse cleanly to whisper-quiet corner expand buttons | Canvas expands edge-to-edge |
| **14** | **Responsive Breakpoint Resize / Sync** | Drag artboard edge or `+ Breakpoint` | Artboard `@frame` resizes live; universal triggers (`mobile`) snap live | Optional synced sibling artboards (`390 \| 820 \| 1440`) |

### C. Direct Visual Craft, Token Binding & Variant Overrides
| # | User Flow | Trigger | Right Rail / Canvas UI Rendered | Triggered Popovers / Modals |
|---|---|---|---|---|
| **15** | **On-Canvas Spatial Polish** | Hover selected Auto-Layout container | **Direct On-Canvas Handles** (Padding/Gap scrub bars snapping to `t.space*`, Corner Radius drag dots, inline `+` insert button) + **Whisper Selection Action Pill** (`✦ Ask AI`, `Pin`, `⋯`) | Live snapped token readout badge (`t.space4 · 8px`) |
| **16** | **Bind Token / Prop to Any Property** | Click any value input (Padding, Color, Radius, `href`, Prop) | **Smart Value Autocomplete Popover** (type `8px` → suggests `t.space4 · 8px` first; type `#818` → `t.accent`; type `@` → Component Props; `+ Promote to Token`) | **Color / Gradient / Glass / Derived-Token Picker** (with **Live Hover-Peek**) |
| **17** | **Hover-Peek Typography / Styles / Themes** | Hover options in Font, Color, Shared Style, Variant, Map Style, or Theme picker | **Live Ephemeral Engine Peek** directly on canvas (zero AST edit, zero Undo pollution); reverts cleanly on mouseout | Subtle `"Previewing"` chip inside picker |
| **18** | **Inspect Provenance & Reset Override** | Click colored property label (`muted` Default · `amber` Inherited · `indigo` Token · `blue` Local · `violet` Overwritten) | **Origin Popover** (cascade chain + live computed `usedValue` + `Reset` + `Promote to Token` + `Push to Main`); **`⌥`-click** resets immediately; hovering `Reset` peeks fallback | Optional **Scoped Impact Card** if pushing to Main affects multiple screens |
| **19** | **Author Compound Variant (`a + b`) & Triggers** | Select states in top-of-Inspector **Active State Bar** | Tinted active banner (*"Editing: `solid` + `hover`"* + `Done`) + **Variant & Trigger Picker Popover** (toggle boolean/exclusive variants, reusable Global Triggers `mobile`/`dark`/`touch`, visual `When…` builder) | None (stays lightweight inline!) |
| **20** | **Swap Instance / Fill Slots / Deep Override** | Select Component Instance → `Properties` tab | **Swap Instance** picker (live thumbnail preview), Variant/Prop inputs, Named **Slots** (`insert`) drop wells, and Override dots on deep-selected children | Right-click **Context Menu** (`Go to Main`, `Reset Overrides`, `Detach`, `Create Component`, `Add Slot`) |
| **21** | **AI-Protect Lock** | Click Lock icon on layer or property | Subtle lock icon (`Protected from AI`) — AI respects locked craft during surrounding edits | None |

### D. Animations, Transitions, Blends & Engine Clocks
| # | User Flow | Trigger | UI Surface Rendered | Clock Behavior |
|---|---|---|---|---|
| **22** | **Author UI State Transition** | Right Rail → `Motion` tab → `+ Transition` | **Transition Card** (`Base ↔ Hover` or `Enter → Open`, `→`/`↔` toggle, Named Preset picker `extends`, Duration/Delay, **CurveEditor** Bezier/Spring graph, inline `Playtest`) | Runs on interaction / Playtest (`static` base) |
| **23** | **Author Time Keyframe Blend (`blend time`)** | `Motion` tab → `+ Keyframe Track` | **TrackScrubber (Time)** (`0% → 100%` horizontal track, draggable pose stops, per-segment `with spring/ease` chips, Loop mode, Play/Pause/Scrub) | Scrubbable / looping preview |
| **24** | **Author Continuous Driver Blend (`blend scroll`)** | `Motion` tab → `+ Driver Blend` | **TrackScrubber (Driver)** (`0 → 1` interactive scrub slider with pose markers + threshold crossing dot) | Live scrub drives canvas poses |
| **25** | **Scrubbable Engine (`lottie`, `dotwork/skin`)** | Select `lottie` or `skin` scene | Bottom Dock expands **Timeline Scrubber Shelf** with **Named `Marker` pills** (`intro`, `loop`), frame readout, Play/Pause/Loop + Trim/Signal sliders in Right Rail | `scrubbable` clock |
| **26** | **Static Custom Engine (`svg-studio`)** | Select `svg-studio` scene | **Zero playback/motion chrome!** Left Tree hides `LayerOverride` plumbing & exposes virtual SVG sub-layers; Right Rail shows only `Artwork`, `Stroke & Color`, `ViewBox` | `static` clock |

### E. Brushwork, Mixed-Media, 3D & Storytelling Engines
| # | User Flow | Trigger | UI Surface Rendered | Secondary / Drawer |
|---|---|---|---|---|
| **27** | **Painterly / Shader Engine (`brushwork`, `watercolor`)** | Select Brushwork / Watercolor canvas | Bottom Dock shows engine **Brush / Tool slot** + **Seed Reroll** + Play/Pause; Right Rail shows grouped schema knobs (`@sweet` sliders, swatches); Left Tree lists `Paper → Wash, Wind` | Toggleable **Artwork Layers Strip Drawer** (horizontal pass thumbnails) + **Pipeline Progress Strip** when generating |
| **28** | **Mounted Mixed-Media Wrapper (`liquid-glass`, `ferro-synth`, `meridian-globe`)** | Select UI element wrapped in custom engine | Right Rail shows **Dual-Layer Surface Switcher** (`UI Layer ↔ Mounted Surface`), Placement (`Underlay/Overlay/Both`), **Bleed (`px`)** guide outline on canvas, honest **Platform Badges** (`Web ✓ / iOS Metal ✓ / Android fallback`) | Schema controls render natively from the exact same 14 controls |
| **29** | **3D Scene / Playable Game Entity Editing (`scene-3d`, `solaris-arena`)** | Select 3D object or Game entity (`PlayerShip`, `BossShip`) | Universal **TreeView** lists all entities + `+ Add Entity` pill; canvas supports direct drag placement; Right Rail renders `Vec3` Transform, Camera/Lighting pills w/ Peek, PBR sliders, or `Combat`/`Physics` groups | Preview switches cleanly to live playable `previewController` |
| **30** | **Finding Light Storytelling & Sketch ↔ Rendered Loop** | Activate `Doodle (D)` or open `dotwork/book` project | **Doodle Toolbar** (ink colors, arrow/freehand hint from `doodleSemantics`, `Sketch ↔ Rendered` toggle, `Clear`, `Send Sketch`); on narrative projects, collapsible **Manuscript Cue Strip** + **Slim 4-State Voice Recorder** + **Page Cards** | AI immediately renders first reading → select doodle to narrate/refine in dialogue |

### F. AI Collaboration, Chat Dialogue & Cascading-Change Safety
| # | User Flow | Trigger | UI Surface / Dialogue Cards Rendered | Triggered Modals / Drawers |
|---|---|---|---|---|
| **31** | **Direct with AI, Spatial Pins, Clarifiers & Shotgun Variations** | Click `✦ AI` in Bottom Dock (toggles expanded shelf), press `C` (single or **Batch Queue** pins), or ask for directions | **AI Dock Shelf** (expanded above Bottom Dock: input + attachments + batch count + **Stop** button when running) OR collapsible **Room Chat Rail** containing structured Dialogue Cards: **User/Agent Bubble**, **Doodle Stroke Preview Card**, **Interactive Choice Card** (single/multi-select + **inline Slider knob**!), **Step Progress Pill**, **Revision Snapshot Pill**, **Variation Gallery Cards**, **Queued Message Tray**, **Quick-Reply Chips** | **Ghost Artboards** stream live on canvas during Shotgun with one-click **Stop** |
| **32** | **Cascading Impact / History Commit Review** | AI edit, Push-to-Main, or Change Reel Restore affects a shared component or token used across multiple screens | Compact inline **Scope Choice Card** in thread (*"Only this copy"* · *"Update all 8 screens"* · *"Save as new variant"*) | Expandable **Scoped Impact Gallery Drawer** (L2 overlay showing visual before/after thumbnails of every impacted screen + compatibility badge + `Commit` / `Cancel`) |

---

## 2. Pattern-Matching Collapse: The Minimal "Whisper-Consistent" Atomic System

Notice how **all 32 flows across all 18 engines** collapse into **ONE tiny, ultra-consistent Atomic Library** — zero one-off modals, zero duplicate bars, zero bespoke engine UI:

### Layer 0 · Foundations (`tokens.pc`, `icons.pc`)
- **4-Level Neutral-Zinc Surface Ladder:** `L0 bgCanvas` · `L1 bgChrome / bgChromeGlass` · `L1.5 bgSubtle` · `L2 bgOverlay / bgOverlayGlass` (every floating surface!) · `L3 bgControl`
- **Multi-Theme Modes (`public variant`):** `Base (Dark)` · `light` · `compact` · `mobile` (+ reusable `public trigger`s)
- **6-State Provenance Tokens:** `default` (muted) · `remote` (amber) · `token` (indigo) · `local` (blue) · `overwritten` (violet) · `success` (emerald)
- **6-Step Geist + Geist Mono Ramp** (`10 / 11 / 12 / 13 / 15 / 19px`, weights `400 / 500 / 600`) & **12-Step Spacing Scale** (`2px → 64px`)
- **30+ Canonical Lucide Icons** (`xs / sm / md`, `1.65px` stroke)

### Layer 1 · Atoms (`atoms.pc` — ~18 Atoms)
`Text` · `Button` · `IconButton` · `Badge` · `Chip` (leading + trailing) · `Kbd` · `Input` · `Textarea` · `Toggle` · `Checkbox` · `Swatch` · `StatusDot` · `Avatar` (stacked + online + following) · `Divider` · `Tooltip` · `Spinner` · `ResizeHandle` · `EmptyState`

### Layer 2 · Molecules & Universal Controls (`molecules.pc`, `controls.pc`, `chat-blocks.pc`)
- **Structural Molecules (9):** `SegmentedControl` · `TabBar` · `FieldRow` (with 6-state Provenance label!) · `TreeRow` (one unified row for Pages, Layers, 3D/Game Entities, Slots, Overrides) · `MenuSurface`/`MenuRow`/`MenuHeading` · `DropdownTrigger` · `PresenceCluster` · `ZoomControl` · `Toast`
- **The 14 Universal Controls (`controls.pc`):**
  `ScrubNumber` (unit conversion + inline math) · `RangeSlider` (with `@sweet` band) · `VectorInput` (`Vec2` / `Vec3` / `Quad4` / `BoxInset` Spacing Box) · `AngleDial` · `ColorTokenControl` · `AlignmentMatrix` · `SelectPicker` (with Hover-Peek) · `AssetPicker` · `LayerStackList` (also powers `Array<Record>` props!) · `CurveEditor` · `TrackScrubber` (`0%→100%` keyframe & `0→1` driver + named Markers) · `SmartValueAutocomplete` (type `8px` → `t.space4`) · `OriginPopover` (cascade chain + Reset) · `VariantTriggerPicker` (compound `a + b` + `When…`)
- **AI Dialogue & Chat Molecules (`chat-blocks.pc` — 8 Cards):**
  `ChatBubble` (user / agent + quick replies) · `DoodlePreviewCard` (strokes + arrows) · `PromptChoiceCard` (single / multi / **inline slider knob** + answered state) · `ScopeChoiceCard` (*Only here* vs *All N screens*) · `VariationCard` · `StepProgressPill` · `RevisionChip` · `QueuedTray`

### Layer 3 · Organisms, Dynamic Bars & Event Modals (`organisms.pc`, `bars.pc`, `modals.pc`)
- **Shared Rails & Sections:** `RailShell` (Left & Right identical!) · `SectionCard` (with collapsed provenance summary dots + `Show more`) · `DualSurfaceSwitcher` (`UI Layer ↔ Mounted Surface`)
- **Strict 2-Bar Dynamic Shells (`bars.pc`):**
  - **`TopBarShell` (7 morphing states):** `Design` · `Preview (UI)` · `Preview (Playable Game)` · `History` · `Workshop (violet)` · `Follow (emerald)` · `Paused (amber)`
  - **`BottomDockShell` (7 morphing states):** `Static UI Tools` · `Brushwork/Engine Tools` · `AI Direct (collapsed ↔ expanded shelf)` · `Doodle (+ Sketch↔Rendered + semantics hint)` · `Batch Pins Queue` · `Scrubbable Timeline (+ Markers)` · `Change Reel Scrubber`
- **On-Canvas Overlays:** `SelectionActionPill` (`✦ Ask AI`, `Pin`, `⋯`) · `DirectSpatialHandles` (Padding/Gap/Radius) · `MarqueeAndGroupBox` · `AttentionSpotlight` · `CanvasPinMarker` + `CanvasPinComposer`
- **Event-Triggered Modals & Drawers (`modals.pc` — only 6 unified L2 overlays!):**
  1. **Cascading Impact Gallery Drawer** (visual before/after blast-radius review + Prepare Commit)
  2. **Global Tokens, Fonts & Triggers Modal/Drawer** (multi-mode table)
  3. **Unified `ModalCard`** (reused cleanly for *New Study*, *Command Palette `⌘K`*, *Shortcuts*, *Refinements*, *Confirm Delete*)
  4. **Contextual Pickers (`Color/Gradient/Glass`, `Drop Action Picker`, `Export Popover`, `Context Menu`)**
  5. **Floating `LayersStripDrawer`** (virtual passes for Brushwork / Shaders)
  6. **Optional `StoryManuscriptDrawer`** (Finding Light word cues + slim 4-state Voice Recorder + Page Cards)

---

## 3. Clean-Room Phased Build Plan (`libs/ui/src/studio-cleanroom.dotproj/`)

To keep every layer ultra-crisp and reviewable live in your browser pane:

1. **Phase B — Foundations & Atoms:** `tokens.pc` (Dark/Light/Compact + Provenance tokens + Reusable Triggers), `icons.pc`, `atoms.pc` + `01-foundations-atoms.pc` canvas board.
2. **Phase C — Universal Controls, Provenance & Chat Molecules:** `molecules.pc`, `controls.pc` (all 14 controls + Smart Token Autocomplete + Origin Popover + Hover-Peek + Variant/Trigger Picker), `chat-blocks.pc` + `02-controls-chat.pc` canvas board.
3. **Phase D — Dynamic Bars, Rails, Modals & Drawers:** `organisms.pc`, `bars.pc` (every Top Bar & Bottom Dock state including AI expanded/collapsed, Follow, Workshop, Timeline, Doodle, Change Reel), `modals.pc` (Impact Gallery, Global Tokens Table, Pickers, Modals) + `03-bars-modals.pc` canvas board.
4. **Phase E — Complete End-to-End Studio Screens & Engine Modes:** `04-screens.pc` showing full live compositions side-by-side:
   - Default UI Design Stage (Dark + Light via `mode: t.light`)
   - Component Workshop + State Matrix
   - Brushwork / Watercolor Painterly Mode (with Sketch↔Rendered + Layers Strip + Doodle)
   - Mounted Mixed-Media Wrapper (`liquid-glass` on UI) & 3D / Game Entity Mode (`scene-3d` / `solaris-arena`)
   - Interactive Preview (UI + Playable Game) & Change Reel History Mode
   - Finding Light Storytelling Mode (Manuscript + Voice Recorder)
   - Desktop Home Gallery, Embedded Slim (`400px`), and Live Design Bar
