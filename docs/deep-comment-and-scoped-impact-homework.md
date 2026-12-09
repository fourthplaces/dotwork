# Design Homework — Tool-Aware Canvas Targeting, Deep Commenting & Scoped Impact Review

> **Status:** Design Homework (Step 2 — zero solutioning; user affordances, flows, edge cases, and behavioral invariants only).  
> **Companion context:** Designed to align cleanly with the Playground / Takes / History workflow ([change-reel-homework.md](change-reel-homework.md)).

---

## 1. Problem & Non-Goals

### The User Job
A designer looking at a live multi-screen canvas wants **zero friction between seeing something wrong and asking for a visual change — with zero surprises about what else changes as a result**:

1. **Tool-aware targeting (different tools, different visual granularity):**
   - When using the **Select tool**, hovering and clicking should respect component boundaries — targeting outer instances by default, with deliberate drill-in (double-click) to edit inside a component so direct manipulation never accidentally breaks shared design-system pieces.
   - When using the **Comment tool**, the user's intent is *pointing at what looks wrong*, not manipulating layout geometry. Every visible layer rect — including deep text, icons, borders, and sub-elements nested multiple levels inside component instances — must be directly hoverable and clickable on a single click.
2. **One universal visual-first, surprise-free change review (not comment-specific):**
   - Whether a proposed change originates from a **stage comment pin**, **DW Chat**, an **external coding agent**, a **Playground Take**, a **History / Change Reel bring-back**, or a **cross-file refactor**, the user gets **one consistent mental model and one review surface**:
   - If the change affects only an **unshared local element**, it applies cleanly without confirmation dialogs or impact modals.
   - If the change touches a **reusable component**, a **shared design token**, a **shared shader/asset**, or **multiple views**, the change is drafted visually first and presented via a compact, visual-first decision card — with a 1-click expandable **Blast-Radius Gallery** showing every affected screen/instance — so the user can choose the exact scope (*Override just this instance*, *New variant*, *Update component / token globally*, or *Detach just this copy*) *while seeing the actual visual result*.

### Explicit Non-Goals (v1)
- **Not changing direct-manipulation Select tool defaults:** Single-clicking an instance with the Select tool still selects the instance (not its internal leaf); double-clicking still enters component editing.
- **Not prompting on manual Inspector edits:** Direct manual drags/tweaks inside Component Workshop or the Inspector stay immediate; this review flow is for proposed/AI/Take changes with non-obvious blast radius (and shares the same review surface when committing a historical or parallel Take).
- **Not forcing a blocking full-screen modal on every edit:** Plain unshared edits never pop a review card; shared-impact reviews start compact inline in the thread and only expand into a full Blast-Radius Gallery when the user opens it.
- **Not requiring users to know Paperclip/code terminology:** Labels speak in plain design intent (*"Only this button"*, *"All 12 Buttons"*, *"New style variant"*, *"Unlink this copy"*), not AST or compiler jargon.

---

## 2. Required User Affordances

### A. Tool-Aware Target Granularity (Hover & Click)
1. **Select tool (`V`):**
   - Hover highlights outer instances and direct frame children; internal shadow layers of an instance stay quiet until drilled into or Cmd/Ctrl-deep-selected.
2. **Comment tool (`C`):**
   - Hover immediately reveals **every visible element rect** at any nesting depth (including inside nested instances, wrapper components, slots, and embedded custom/native surfaces).
   - Hover badge clearly communicates **both what you're pointing at and its reuse context** — e.g.:
     - Plain element: `HeroTitle`
     - Leaf inside a shared instance: `Label · inside Button (used 14×)`
     - Nested chain: `Icon · inside Button ← PricingCard`
     - Slot content: `Badge · in Card › header slot`
   - Single-clicking pins that exact leaf immediately (no Cmd-click, no double-clicking into a workshop first) and keeps Comment mode active so the user can drop several pins in a row.
   - Optional quick breadcrumb/parent step inside the pin composer (e.g., `Icon` → `Button` → `PricingCard`) so if the user accidentally pinned the icon inside the button when they meant the whole button, they can step up one level in a single click before submitting.

### B. Zero-Surprise Visual-First Scope Review
3. **Silent fast path (zero blast radius):**
   - If the requested change affects only the pinned element (not shared anywhere else and not mutating a shared token), the proposal applies or previews directly with no scope-picker friction.
4. **Compact inline Decision Card (when blast radius > 1):**
   - Appears directly in the pin thread / DW Chat once the visual draft is ready (never blocking the canvas while thinking).
   - Shows:
     - A crisp **Before / After thumbnail** (or live stage preview toggle) of the pinned spot.
     - Plain-language **impact summary**: e.g., *"Touches `Button` (14 instances across 4 pages)"* or *"Touches color token `accent` (22 uses across 6 pages)"*.
     - **Explicit scope choices** (only showing choices that are actually valid for this edit):
       - **Only this instance (Override):** Keeps the instance linked to the component; applies only the style/text/prop tweak here. *(Shown whenever the edit can be expressed without breaking the component link.)*
       - **New variant on component:** Keeps it reusable (e.g. `Button · quiet`) and activates that variant on this instance only; siblings stay untouched.
       - **Update everywhere (`N` places):** Applies to the upstream component or shared token globally.
       - **Detach just this copy:** Unlinks this single instance so arbitrary structural changes (adding/removing/reordering elements) affect nothing else. *(Clearly labeled as unlinking from future component updates.)*
     - **1-click "Preview all `N` affected views"** trigger to expand the Visual Blast-Radius Gallery.
     - **1-click "Preview on live canvas"** toggle (blink/compare the chosen scope right on the main stage without committing to disk).
5. **Expandable Visual Blast-Radius Gallery (Overlay / Modal):**
   - Opens on demand from the Decision Card (and is the exact same review gallery used when committing a Playground Take or History beat).
   - Displays a scannable grid of **every affected component/screen** showing **Before vs. After** (blink toggle or side-by-side) with changed regions subtly highlighted.
   - Switching the scope pill inside the gallery (*Only this instance* ↔ *New variant* ↔ *Update everywhere* ↔ *Detach*) updates the affected count and thumbnails live — e.g., switching from *"Update everywhere (14)"* to *"Only this instance (1)"* visibly collapses the blast radius to just the pinned card.
   - Clicking any tile in the gallery jumps/focuses that screen for closer inspection without losing the pending proposal.
   - **Commit** applies the chosen scope atomically (`1× Cmd+Z` undoes the entire change across all touched files); **Dismiss / Keep Drafting** discards or sends follow-up feedback to the AI.

### C. Multi-Target & Shared-Token Parity
6. **Shared token awareness:**
   - When the user pins a blue button and says *"make this red"* and that blue fill comes from a shared token (`accent`, used in 22 places), the user is explicitly shown the choice between:
     - **Break away on this button / component** (use a local color or different token — 1 place changes), vs.
     - **Update shared token `accent`** (all 22 places turn red — visible in the Blast-Radius Gallery).
7. **Target-agnostic behavior:**
   - Works identically whether the pinned element lives in an HTML/CSS screen, a native SwiftUI/Compose preview, a Brushwork/Skin/custom engine mount, or a nested combination.

---

## 3. End-to-End User Flows

### Flow 1 — Plain Element Comment (Zero Extra Chrome)
1. User clicks **Comment** (`C`), hovers over a page-specific hero heading (`HeroTitle`, not an instance and not using a shared token being edited).
2. Hover highlights the exact `HeroTitle` rect with badge `HeroTitle`.
3. User clicks, types *"Make this 36px and tighter tracking"*, and presses Enter.
4. AI drafts the change, confirms blast radius = 1 (this heading only), and applies/previews it cleanly with no scope modal or blast-radius dialog.
5. Comment mode remains active so the user can immediately pin the next item.

### Flow 2 — Commenting Deep Inside a Shared Instance (Style / Copy Edit)
1. User is in Comment mode (`C`) on a Pricing page containing 3 `PricingCard` instances, each containing a `Button` instance (also used on 11 other pages).
2. User hovers directly over the `"Upgrade"` text inside the middle card's button. Even without double-clicking or holding Cmd, the hover outline snaps cleanly to the `"Upgrade"` text rect with badge `Label · inside Button ← PricingCard (14×)`.
3. User clicks and types *"Make the label bold and add a subtle arrow icon"*.
4. AI prepares the visual change in an isolated draft (live canvas untouched) and posts a compact **Decision Card** in the pin thread:
   - Shows the updated button preview.
   - Explains: *"This label is inside `Button` (used 14× across 4 pages)."*
   - Offers: **Only this Button** · **New variant** · **All 14 Buttons** · **Detach copy** + **"Preview all 14 affected →"**.
5. User clicks **"Preview all 14 affected →"**. The **Blast-Radius Gallery** opens showing the 4 screens (Pricing, Onboarding, Settings, Header) with before/after blink.
6. User sees that bold + arrow looks awesome on Pricing CTAs, awful in the compact Header toolbar.
7. User switches scope pill to **Only this Button** (or **New variant**) inside the gallery — the gallery collapses to just the Pricing CTA (1 affected).
8. User clicks **Apply**. The change commits atomically; `Cmd+Z` reverts it in one step.

### Flow 3 — Commenting on a Shared Token Property
1. User pins a card border and says *"Make this border warmer amber"*.
2. That border is bound to `token.borderSubtle` (used on 31 elements across 5 files).
3. AI drafts the visual change and shows the Decision Card with two clear choices:
   - **Override just this card** (keeps `token.borderSubtle` intact everywhere else; 1 element changes).
   - **Update `borderSubtle` everywhere** (31 elements across 5 files — expandable in the Blast-Radius Gallery).
4. User picks **Update `borderSubtle` everywhere**, glances at the 5 affected screens in the gallery, confirms it looks cohesive, and clicks **Apply**.

### Flow 4 — Structural Edit Inside an Instance (Cannot Be a Simple Override)
1. User pins inside a `NavItem` instance and says *"Add a live pulsing green dot next to the badge and stack the subtitle underneath"*.
2. Adding/reordering DOM structure cannot be expressed as a simple style override on an instance.
3. The Decision Card **omits** *"Override this instance"* (never offering an impossible option) and clearly presents:
   - **Update `NavItem` everywhere (9×)**
   - **Add `NavItem` variant / slot**
   - **Detach just this copy** *(with clear caption: "Unlinks this copy from future `NavItem` edits")*
4. User picks **Detach just this copy** and applies — zero ripple to the other 8 nav items.

### Flow 5 — User Explicitly States Scope in the Comment
1. User pins inside `Button` and writes *"Change ALL buttons across the app to pill-shaped"* (or *"Just on this card, make the button red"*).
2. Because the user stated explicit scope:
   - For *"just on this card"* (blast radius = 1): AI applies/previews the instance-only scope directly without asking a redundant question.
   - For *"ALL buttons across the app"* (blast radius > 1): AI pre-selects **Update everywhere (14×)** in the Decision Card so the user still gets a 1-click visual sanity check of the Blast-Radius Gallery before committing — preventing unintended collateral damage on screens they forgot about.

### Flow 6 — Multi-Pin Batching ("Drop 4 Comments, Then Apply")
1. User drops 4 pins in sequence: 2 on plain elements, 1 inside `Button`, 1 on a shared token.
2. Each pin carries its exact leaf target and owning instance chain.
3. When the AI works on the batch in an isolated Playground Take:
   - Plain edits resolve automatically.
   - Shared-impact items surface together in one grouped review card (or per-pin cards linked to the same Take) so the user isn't hit with 4 consecutive popups.

### Flow 7 — Recovery: Stale Proposal / Concurrent Edit While Reviewing
1. User opens a Decision Card / Blast-Radius Gallery for `Button`.
2. While reviewing, a teammate (or another agent, or the user in another tab) edits an unrelated component — or edits `Button` itself.
3. Unrelated concurrent edit: clicking **Apply** still succeeds cleanly without losing the teammate's work.
4. Conflicting concurrent edit on `Button`: clicking **Apply** does **not** silently overwrite the teammate's edit; it refreshes the preview against the latest state and highlights the conflict cleanly so the user can re-confirm or ask the AI to rebase.

### Flow 8 — Dismissal, Follow-Up Iteration & Undo
1. User looks at the Blast-Radius Gallery, doesn't like the proposed shade of red, and replies in the pin thread *"Actually make it darker crimson"* without committing.
2. The existing draft updates in place (live canvas still clean, zero disk writes yet).
3. If the user dismisses/cancels the proposal, nothing on the live canvas or disk was ever dirtied.
4. After committing, a single `Cmd+Z` reverts the entire commit cleanly — including if it created a new variant, updated a shared token, or detached an instance.

---

## 4. Adversarial & Edge Scenarios

1. **Deep Multi-Level Nesting (`Screen → PricingSection → PricingCard → Button → Icon`):**
   - User pins `Icon` 4 levels deep inside nested instances.
   - Which boundary is "this instance"? (`Button` vs. `PricingCard` vs. `PricingSection`!)
   - User must be able to see the **full ownership chain** (`Icon` in `Button` in `PricingCard` in `PricingSection`) and understand *which* level an override, variant, detach, or global edit applies to (defaulting to the tightest owning component/instance, with clear ability to target a parent boundary like `PricingCard`).
2. **Wrapper / Root-Is-Instance Components (`Density01_Current` rendering `DensityColumn`):**
   - A preview artboard or wrapper component whose root element is itself an instance of another component.
   - Comment hover must penetrate into the inner `DensityColumn` layers (not get stuck on `Density01_Current`), AND blast-radius counting must accurately reflect `DensityColumn`'s real call sites across all files (not miscount the wrapper as 0 usages).
3. **Filled Slots vs. Fallback Slots Inside an Instance:**
   - User pins a custom badge that the *caller* passed into `Card`'s `header` slot.
   - Visually it sits *inside* `Card`'s bounding box, **but** its source belongs to the *caller* (not `Card`'s definition!).
   - Editing it must be recognized as a **local caller element (blast radius = 1)**, NOT falsely flagged as a global edit to all 20 `Card` instances!
   - Conversely, pinning an *unfilled fallback* element inside a slot belongs to `Card`'s definition (so overriding it fills the slot for this instance, while editing globally changes `Card`'s default fallback).
4. **Huge Blast Radius (50–200 Affected Instances Across 20 Files):**
   - A base token (`ink`) or primitive (`Text`, `Icon`) is used 180 times.
   - The Blast-Radius Gallery must **never** freeze Studio trying to render 180 live canvases at once: group by unique screen/page/component, prioritize currently open & visually distinct views first, cap initial gallery tiles (e.g., top 8–12 distinct views with *"and 18 more pages…"* + lazy load), and show an honest total count.
5. **Hidden / Conditional / Variant-Only Affected Instances:**
   - A component is rendered inside a `dark` theme variant, a `hover` state, or a `mobile` breakpoint that isn't currently active on the main stage.
   - Blast-radius detection must still count those call sites (never under-report impact just because a variant isn't currently toggled on!) and label affected tiles with their relevant variant/state when applicable.
6. **Multiple Users / Agents Proposing on the Same Component Simultaneously:**
   - Agent A proposes a `Button` change in Take A; Agent B proposes a `Button` change in Take B.
   - Each proposal stays isolated until committed; neither leaks into the other's preview or onto the live canvas.
   - When the user reviews Take A's gallery, they see *only* Take A's diff; if Take B commits first, Take A detects the stale base cleanly.
7. **Pinning While in Preview Mode, Component Workshop, or History / Take Mode:**
   - **Preview Mode:** Comment mode still lets you pin any visible leaf rect (even interactive hover/expanded states like an open dropdown menu!).
   - **Component Workshop:** User is already explicitly inside the component's definition — pinning here means the user is intentionally editing the component itself (still show the honest *"Affects N instances"* badge before committing, without pretending it's a single call site).
   - **History / Take Mode:** Pinning a historical beat carries that beat's provenance cleanly into the same Bring-Back / Prepare Commit flow.
8. **Nested Mounted Engines & Native Previews (`<Mount>` Brushwork/Lottie/Skin, SwiftUI, Compose):**
   - Hovering in Comment mode over a `<Mount>` child or streamed SwiftUI/Compose frame still resolves the deepest available rect (either via child engine hit-test or streamed element rects).
   - Heavy native targets (SwiftUI/Compose) must **not** trigger a 20-target compile storm just to populate a compact Decision Card — show exact static impact counts immediately, render the primary pinned view first, and render additional gallery screens lazily/on-demand (or from cached frames).
9. **Locked Layers / Locked Tokens:**
   - If the pinned element's upstream component or shared token is locked by a teammate/owner, *"Update everywhere"* must be disabled/explained (*"Locked by Craig — choose Override or Detach instead"*), never silently bypassing a lock.
10. **Non-Visual / Zero-Pixel / Overlapping Transparent Layers:**
    - A full-bleed transparent glass overlay or pointer-events-none wrapper sits above a button inside an instance.
    - Comment hover must pass through non-blocking transparent wrappers (matching what the user actually sees under the cursor) rather than trapping every comment on an invisible container.

---

## 5. Behavioral Quirks & Invariants (Must Never Happen)

1. **Zero Silent Blast Radius:** An AI comment/chat edit on a leaf inside a shared component (`usages > 1`) or bound to a shared token (`usages > 1`) must **never** silently mutate all sibling instances on disk without either an explicit user choice or a clear visual confirmation of what else changed.
2. **Zero Unnecessary Friction on Plain Elements:** Commenting on a non-shared element (or a caller-supplied child inside a filled slot) must **never** trigger a scope-picker modal or ask "Override or global?".
3. **Tool Modality Fidelity:**
   - Switching to Comment mode (`C`) immediately unlocks deep leaf rect hovering/clicking across all instances without requiring modifier keys.
   - Exiting Comment mode back to Select mode (`V` / `Esc`) immediately restores shallow instance-first selection — Comment mode must never leak deep-selection state into the Select tool.
4. **Live Canvas Purity While Reviewing:** While an AI proposal is drafted or while the user is browsing the Blast-Radius Gallery, the live `Committed` canvas and files on disk must remain **100% untouched** until the user explicitly clicks **Apply / Commit**.
5. **Never Offer Impossible Scopes:** If a proposed edit cannot be represented as a clean instance override (e.g., structural DOM rewrite), *"Only this instance (Override)"* must not be shown as a broken option — surface *"New variant"* / *"Detach copy"* / *"Update everywhere"* honestly instead.
6. **Caller Slot Children Are Never Misattributed to the Component:** A user-supplied child dropped into a component's slot must always be recognized as owned by the caller, never the component.
7. **Atomic Single-Step Undo:** Regardless of which scope the user chose (*Override*, *New variant*, *Global*, *Token update*, or *Detach*), pressing `Cmd+Z` once must cleanly undo the entire committed change.
8. **No Cross-Window / Multi-Tab Pollution:** Opening a Blast-Radius Gallery or toggling live-canvas preview on a proposal in Window A must never flip or overlay Window B.
9. **Continuous Commenting Preserved:** Submitting a comment pin keeps the user in Comment mode so they can drop multiple pins cleanly; clicking inside a Decision Card or opening the Blast-Radius Gallery does not drop a stray pin underneath.
10. **Honest Performance Under Scale:** Compact Decision Cards must appear immediately with exact impact counts; expanding the Blast-Radius Gallery must stream/paginate thumbnails smoothly without freezing interaction or causing native build storms.
