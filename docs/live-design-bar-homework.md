# Design Homework — Embedded Live Design Bar & Draft-First Live Editing

> **Status:** Design Homework (Step 2 — zero solutioning; user affordances, flows, adversarial scenarios, and behavioral invariants only).  
> **Companion context:** Aligns directly with [deep-comment-and-scoped-impact-homework.md](deep-comment-and-scoped-impact-homework.md) (deep element commenting & visual blast-radius review) and [change-reel-homework.md](change-reel-homework.md) (draft history, scrubbing, and safe commit).

---

## 1. Problem & Non-Goals

### The Real User Job
When building a real web or native app, visual flaws and design ideas rarely happen in an isolated artboard — they happen **inside the live, running app**, surrounded by real data, real scroll containers, real modals, real authentication states, real responsive viewports, and real navigation stacks.

Launching a separate design studio, locating the right file, and recreating the exact runtime state where a card overflows or a sheet feels cramped breaks creative flow.

The user wants a **featherweight, dev-only Design Bar embedded directly inside any live running app** (Web apps on Webpack/Vite/plain HTML, SwiftUI apps on iOS/macOS, and native Android apps) so they can:

1. **Point and direct in live context without launching Studio:** Summon a minimal floating bar, click *any* visible element (or sketch a rough mark/arrow), drop one or many visual comments across the live app, and watch changes appear right in place while keeping the live app's state intact.
2. **Explore freely in a safe live draft before touching disk:** Accumulate one or many AI-assisted or direct tweaks in an ephemeral live draft without dirtying tracked source files or breaking builds — compare before vs. after, undo/scrub, discard cleanly, and persist to disk **only when explicitly saved**.
3. **Enjoy full Studio safety without Studio chrome:** Keep deep element targeting, reuse/blast-radius awareness, and visual-first scope decisions (*"Only this instance"* vs. *"Update everywhere"*) right inside the live app experience.

### Confirmed v1 Product Boundaries
- **Dev-only by construction:** Enabled strictly via a development flag / dev build integration; never present in production or release builds.
- **Target any visible element:** Both design-system components and hand-written app elements are hoverable and commentable. Design-system components unlock richer context (exact component identity, reuse counts, shared-token awareness, instant in-place draft updates); hand-written elements still carry visual + source context so comments can span visual tweaks and surrounding app behavior.
- **Hybrid editing rhythm:** A single comment fires into the live draft immediately by default, with an optional **Batch / Queue** toggle to drop multiple pins across elements or screens and dispatch them together.
- **Draft-first persistence:** All live-bar changes stay in a live local draft until the user explicitly chooses **Save** (or **Review & Save**).

### Explicit Non-Goals (v1)
- **Not shipping full Studio inside the host app:** No persistent left file tree, no full multi-screen artboard canvas, no multi-track animation editor, and no heavy right-side inspector chrome living inside the running app. (An optional *"Open in Studio"* jump-out handles deep multi-screen design work.)
- **Not a production end-user feedback widget:** This is strictly a local/dev authoring and vibe-coding surface, not a customer bug-reporting widget shipped to end users.
- **Not silently mutating tracked source files on every keystroke or experiment:** Exploratory live-bar edits must never leave unrequested dirty git diffs behind unless the user saves them.
- **Not replacing the user's code editor or coding workflow:** External edits from an IDE, terminal, or coding agent remain first-class citizens that coexist cleanly with live-bar drafts.

---

## 2. Required User Affordances

### Family A — Summoning, Minimizing & Staying Out of the Way
1. **Unobtrusive Dormant Pill (Off by Default):**
   - When running in dev mode, a tiny, quiet pill sits tucked at a screen edge (draggable to any corner, hideable via hotkey).
   - While dormant, the live app behaves 100% identically to an app without the bar — clicks, drags, hovers, scroll, gestures, text input, and keyboard shortcuts pass straight through untouched.
2. **One-Action Arm / Disarm:**
   - Clicking the pill (or pressing a single shortcut / native shake or corner tap on mobile) expands the compact **Design Bar** (`Select / Comment`, `Doodle`, `Batch Toggle`, `Compare`, `History / Undo`, `Save` / `Discard`, `Open in Studio`).
   - Pressing `Esc` (or clicking the pill again) immediately disarms targeting and returns full control to the live app without losing any active draft or open pins.
3. **Interactive App Mode vs. Design Mode Toggle:**
   - While a draft is live, the user must be able to **use the app normally** (click buttons, open dropdowns, type into forms, navigate to another page, open a modal/sheet) *with the draft changes still live*, and then re-arm targeting to comment on the newly revealed state.

### Family B — Targeting Any Visible Element (Deep & Context-Aware)
4. **Live Hover Highlight & Plain-Language Context Badge:**
   - Moving the cursor (or dragging a finger on touch devices) highlights the exact visible element underneath — including elements nested deep inside reusable components, slots, modals, sheets, and scrolling containers.
   - The hover badge clearly distinguishes **what you're pointing at and what kind of element it is**:
     - Design-system local element: `HeroTitle`
     - Shared component leaf: `Label · inside Button (used 14×)`
     - Repeated list item: `Title · inside FeedCard (item 4 of 24)`
     - Hand-written host element: `CheckoutSummary · app component`
   - Clicking pins that element immediately; a subtle **parent breadcrumb** (`Icon → Button → PricingCard`) inside the composer lets the user step up one or more levels in a single click before submitting if they clicked too deep.
5. **Spatial Doodle / Region Mark (Optional Quick Sketch):**
   - Alongside single-element clicks, the user can circle a region or draw a quick directional arrow over the live screen (*"move this whole cluster right and align with the header"*) attached directly to a comment.

### Family C — Hybrid Commenting (Instant-Fire & Multi-Pin Batching)
6. **Instant-Fire Single Comment (Default):**
   - Clicking an element opens a compact floating composer anchored near the element (automatically flipping to stay inside the viewport).
   - Typing a request (*"tighten spacing, make the badge subtler"*) and pressing Enter immediately starts drafting the change with a calm inline progress indicator — never blocking the user from scrolling or looking around.
7. **Multi-Pin Queue / Batch Mode:**
   - Toggling **Queue** (or holding Shift while dropping pins) lets the user walk through a page — or even across multiple routes/modals — dropping numbered pins (`#1`, `#2`, `#3`, `#4`) with separate notes before clicking **Apply All (4)**.
   - Users can inspect, edit, or delete any queued pin before sending, and see a tiny badge on the bar showing how many pins live on the current view vs. other views in the app.
8. **Multi-Change Accumulation on the Same Page:**
   - After one change lands in the live draft, the user can keep dropping more comments on the same element or other elements on the page. Each settled change stacks cleanly onto the active draft so the user can sculpt an entire screen (or multi-screen flow) iteratively before saving once.

### Family D — Live Draft Preview, Comparison & History
9. **In-Place Live Draft Updates (State-Preserving):**
   - As draft changes arrive, the running app updates right in place while keeping the user's current route, open modal/sheet, scroll position, and typed form inputs intact whenever possible.
   - On compiled native platforms where visual style/token tweaks can apply live immediately but structural layout changes require a rebuild, the bar gives instant visual feedback where possible and honestly indicates when a quick native rebuild is needed rather than stalling silently.
10. **Honest Draft Status Strip (`Unsaved Draft`):**
    - The moment at least one draft change exists, the Design Bar clearly shows an unmistakable yet calm draft indicator: e.g., **`3 draft changes · Compare · Undo · Discard · Save`**.
    - Tracked files on disk remain completely untouched while in draft state.
11. **Hold / Toggle Before-vs-After Compare:**
    - A single button (or hold-key) temporarily toggles the live view between **Disk (Original)** and **Live Draft** in place so the user can blink-compare every pixel in real app context.
12. **Draft Undo / Redo & Lightweight Step Scrub:**
    - Users can step backward and forward through their live draft changes (`Undo` / `Redo` or a compact step scrubber) without affecting the host app's own text-input undo stack when the bar is disarmed.

### Family E — Zero-Surprise Save, Scope Review & Escalation
13. **Explicit Save to Disk (Silent Fast Path + Blast-Radius Review):**
    - Clicking **Save** persists the accumulated live draft cleanly to the project's source files on disk and clears the unsaved draft indicator.
    - **If blast radius is local (unshared elements only):** Save succeeds in one click with a brief confirmation toast (*"Saved 3 changes to disk · Undo"*).
    - **If any draft change touches a shared component, shared token, or multiple views:** Save pauses on a compact visual **Review Before Saving** sheet showing:
      - Plain-language summary of what will change on disk (e.g., *"Touches `Button` (14 places) and token `accent` (22 places)"*),
      - Per-change scope choices where valid (*Only this instance*, *New variant*, *Update everywhere*, *Detach just this copy*),
      - Visual Before/After thumbnails of affected screens so nothing surprises the user after saving.
14. **Clean Discard:**
    - Clicking **Discard** (with confirmation if multiple changes exist) reverts the live view immediately back to disk state with zero leftover files or artifacts.
15. **One-Click "Open in Studio" Escalation:**
    - Any active live draft, selected element, or pin thread can be handed off directly to full Dotwork Studio in one click when the user wants multi-screen galleries, full token boards, or deep visual exploration.

---

## 3. End-to-End User Flows

### Flow 1 (Flagship) — Instant Live Polish Without Leaving the App
1. Developer runs their app locally in dev mode (web browser or iOS Simulator) and navigates to a real Checkout screen with live cart items loaded.
2. They notice the promo badge is cramped and the primary CTA looks weak. They click the dormant Design Bar pill (or press shortcut) to arm Comment mode.
3. They hover directly over the promo badge text (`PromoBadge · inside CartRow`), click it, type *"More breathing room and switch to subtle amber tint"*, and press Enter.
4. A calm working indicator appears on the pin; seconds later, the live Checkout screen updates in place — the cart items, scroll position, and form fields remain untouched.
5. The Design Bar now reads `1 draft change · Compare · Undo · Discard · Save`.
6. They click the primary CTA button next, ask to *"bump vertical padding and tighten letter spacing"*, and see that land on top of the first change (`2 draft changes`).
7. They tap **Compare** twice to blink between Original and Live Draft, love it, and click **Save**.
8. Because the primary CTA is a shared `Button` used on 9 other screens, a compact Review card asks: *"Only this Checkout button"* vs. *"Update all 10 Buttons"* with Before/After previews. They choose **Only this Checkout button** → **Confirm Save**.
9. Tracked source files on disk update cleanly in one atomic save; the bar returns to a quiet saved state.

### Flow 2 — Multi-Pin Batch Across Live App States (Including Modals & Routes)
1. Developer toggles **Queue / Batch** on the Design Bar.
2. On the Feed screen, they drop Pin `#1` on the header search bar (*"make this taller and softer border"*) and Pin `#2` on a card timestamp (*"too loud, use muted text"*).
3. They temporarily disarm targeting (`Esc`), click **Filters** in the live app to open a live modal/sheet, re-arm targeting, and drop Pin `#3` inside the open sheet (*"align reset button to the right"*).
4. The bar shows `3 queued pins (1 on this modal, 2 on Feed) · Apply All (3)`.
5. They click **Apply All (3)**. All three changes are drafted together into the live draft; the currently open modal updates in place immediately, and when they close the modal, Feed already reflects Pins `#1` and `#2`.
6. They inspect both views, tweak Pin `#2` with one follow-up reply, and click **Save**.

### Flow 3 — Commenting on Hand-Written App Elements (Design + App Behavior)
1. On a Notifications drawer, the user hovers over a hand-written unread counter badge (not authored as a design-system file).
2. The hover badge shows `UnreadBadge · app component` (no false claims of shared design tokens).
3. They click and write: *"Hide this pill completely when unread count is 0, and nudge it 2px higher."*
4. The draft previews the change (or queues the pin cleanly for the connected coding assistant if host-app logic edits are required), clearly indicating what was previewed live vs. what edits host app code, and lets the user approve/save cleanly.

### Flow 4 — Live Native App (SwiftUI iOS / macOS)
1. Developer runs their iOS app in Simulator (or macOS dev build) with the dev flag enabled.
2. A subtle floating pill sits above the safe area (and stays accessible above `.sheet` / `.popover` presentations).
3. User taps the pill, taps the title inside a live `FeedStoryCard`, and types *"Slightly tighter line height and warmer surface fill."*
4. Style and token updates appear immediately in the live Simulator view without restarting the app or losing the current navigation stack.
5. Next, the user drops a second pin asking to *"add a bookmark icon next to the share button"* (a structural view-hierarchy change).
6. The bar honestly shows a live visual preview / *"Structural change ready — rebuild to apply live, or Save to disk"* indicator so the user is never tricked into thinking the edit failed.
7. User clicks **Save** → source files update cleanly and Xcode/Simulator picks up the saved change.

### Flow 5 — Page Reload / Dev Server Restart With Unsaved Draft
1. User has `4 draft changes` live in their browser tab (not yet saved to disk) and accidentally hits `Cmd+R` to refresh the page (or restarts their dev server).
2. On reload, tracked files on disk are still clean, and the Design Bar displays a calm recovery notice: **`4 unsaved draft changes restored · View Draft · Discard`** (auto-reapplying the draft view if the user had it active, or letting them re-enable with one click).
3. Zero work is silently lost, and zero unapproved changes were silently written to disk.

### Flow 6 — Concurrent External Edit or Git Branch Switch While Draft Is Open
1. User has `2 draft changes` live in the browser bar. Meanwhile, they switch to VS Code (or run `git pull` / another coding agent commits a change to disk).
2. **Disjoint file/element changed on disk:** The live app smoothly reflects the new disk changes underneath while preserving the user's 2 draft edits on top — no clobbering, no warning spam.
3. **Same element/file modified on disk:** The bar shows a clear, non-destructive badge: **`Disk changed under 1 draft item · Review`**, letting the user compare their draft against the new disk version and choose *Keep my draft*, *Accept disk*, or *Merge & Save* — never silently overwriting disk work or silently wiping the user's draft.

### Flow 7 — Cancellation, Disconnection & Offline Graceful Degradation
1. User submits a comment, then realizes halfway through they clicked the wrong card and clicks **Cancel** — the in-flight turn stops cleanly with no partial or corrupted visual state left behind.
2. If the local headless service disconnects or no AI assistant is configured, the Design Bar still lets the user inspect elements, drop & edit queued pins, and tweak basic live values locally — showing a clear *"Offline / Connect assistant to apply comments"* status rather than crashing or hanging indefinitely.

---

## 4. Adversarial & Edge Scenarios

1. **Repeated List Items & Dynamic Collections:**
   - A feed renders 40 instances of `StoryCard` from live API data. User clicks the author name on card #7 and says *"make the author name bold"*.
   - The bar must make clear that card #7 is one instance of a repeated template (`StoryCard · repeated item`), not silently invent a hardcoded index-7 override unless explicitly asked, and when saved, clearly preview that all 40 cards update together.
2. **Ephemeral / Disappearing Target Elements:**
   - User drops a pin on an error banner, tooltip, hover menu, or row in a filtered table. Before or after the edit arrives, the banner auto-dismisses or the user navigates away.
   - The pin must not crash, float at `(0, 0)`, or vanish without trace — it must gracefully park in the bar's **Off-screen / Hidden pins** list (*"1 pin on closed modal / other view"*) and re-anchor automatically if that element reappears.
3. **Modals, Sheets, Portals, Sticky Headers & Nested Scroll Containers:**
   - On Web: elements inside `position: fixed`, CSS transforms, Shadow DOM, `<dialog>` top-layer, or portals with `z-index: 2147483647`.
   - On SwiftUI: elements inside `.sheet`, `.fullScreenCover`, `.popover`, or `NavigationStack` transitions.
   - Hover boxes and pin badges must track the real visual bounds accurately while scrolling and stay clickable above modals/sheets without clipping behind them.
4. **Host App CSS & Event Collisions:**
   - Host app defines aggressive global resets (`* { all: unset }`, `button { ... }`), intercepts `keydown` globally (e.g., a rich text editor or game canvas capturing `C`, `V`, `Esc`, `Cmd+Z`), or cancels pointer events on capture phase.
   - The Design Bar's own styling must never leak into the host app or be broken by the host app's CSS, and typing inside the bar's comment box must never trigger host app hotkeys (and vice versa: typing in a host app `<input>` must never arm the Design Bar).
5. **Runtime State Fragility Across Live Updates:**
   - User is halfway through a multi-step checkout wizard or has typed text into a search field and opened a dropdown. A live draft update lands.
   - Naive full-page reload destroys the exact state the user is designing! Draft updates must preserve live component state, route, scroll position, and open overlays whenever technically possible — and if a structural change truly requires a remount, warn gently rather than silently wiping form state.
6. **Multiple Overlapping Draft Changes Before Save:**
   - Change #1 edits `Button`'s background color globally; Change #2 changes a shared `accent` token that `Button` references; Change #3 tweaks padding on just one `Button` instance.
   - The live draft must show the exact composed result of `#1 + #2 + #3`, Undo must step back cleanly in order, and Save must present the true combined blast radius rather than conflicting or dropping earlier changes.
7. **Two Live Surfaces Connected to the Same Project Simultaneously:**
   - Developer has both Desktop Web (`localhost:3000`) and Mobile Web (or iOS Simulator, or Studio) open side by side against the same project.
   - Dropping a comment on Desktop Web and applying a draft change updates the shared draft consistently — or makes it explicitly clear whether drafts are shared across connected views — without fighting over who owns the active preview.
8. **Stale / Broken Code Produced During a Draft Turn:**
   - An AI turn produces invalid syntax or a broken layout that would normally crash the host app with a red-screen error overlay.
   - The broken draft must **never** take down the live running app or overwrite disk files — the previous good draft frame stays intact while the bar surfaces a clean, recoverable error (*"Draft failed to apply · Retry / Edit prompt"*).
9. **High-Frequency / Heavy Apps (60fps Canvas, Video, Infinite Lists):**
   - Inspecting a live page with 5,000 DOM nodes, live animations, or WebGL canvases must not stutter the app when the bar is dormant (zero overhead) and must stay responsive when hovering in Comment mode.
10. **Asset & Script Changes Inside a Draft:**
    - User drops a new reference image/icon onto a live component or asks for a small interaction script tweak (*"animate the dropdown chevron when open"*).
    - The new image or behavior previews live inside the draft without littering untracked files into the repo until **Save** — and disappears cleanly on **Discard**.
11. **Accidental Production / Release Leakage:**
    - Developer runs `npm run build` / Xcode Archive / Release build.
    - Zero Design Bar UI, zero dev provenance attributes, zero local daemon connection attempts, and zero draft runtime code may survive into production output.
12. **Mixed Team / Multi-Project Isolation on Localhost:**
    - Developer runs two different local apps at once (`localhost:3000` for App A and `localhost:3001` for App B).
    - Drafts, pins, comments, and saves for App A must never bleed into App B's bar or write into App B's repository.

---

## 5. Behavioral Quirks & Hard Invariants (Must Never Happen)

1. **Zero Disk Mutation Before Explicit Save:**
   - Exploratory edits, AI turns, doodles, dropped images, and draft iterations **must never** modify tracked project files or dirty `git status` until the user clicks **Save**.
2. **Zero Production Footprint:**
   - Production / Release builds **must never** render the Design Bar, emit dev provenance metadata, open dev sockets, or ship Design Bar code to end users.
3. **Zero Interference When Dormant:**
   - When the bar is disarmed/minimized, it **must never** steal focus, swallow clicks/scrolls/gestures, hijack keyboard shortcuts, or degrade app frame rate.
4. **Never Trap Keyboard Input:**
   - Typing inside the host app's inputs/textareas **must never** trigger Design Bar shortcuts; typing inside the Design Bar's comment composer **must never** trigger host app shortcuts or mutate host app state.
5. **Never Crash the Host App on a Bad Draft:**
   - A failed or invalid draft update **must never** white-screen or red-screen the live application; the last valid live state stays intact and recoverable.
6. **Never Silently Overwrite External Disk Changes:**
   - If the user (or git, or another agent) changed a file on disk while a draft was open, clicking **Save** **must never** blindly clobber those disk edits — disjoint changes merge cleanly, and true conflicts surface explicitly before writing.
7. **Never Lose an Unsaved Draft Silently on Refresh:**
   - Refreshing the browser tab or restarting the dev server **must never** silently vaporize unsaved draft work (and **must never** silently auto-commit it to disk either).
8. **Honest Fidelity Over Fake Magic (Especially on Native):**
   - If a requested change cannot hot-swap cleanly in place (e.g., a structural SwiftUI change requiring compilation, or a complex backend/state change), the bar **must** tell the user honestly and offer the cleanest next action (visual preview / rebuild / hand off to coding agent) rather than silently doing nothing or breaking layout.
9. **One Atomic Save, One Clean Undo:**
   - Saving a draft with N accumulated edits writes cleanly and atomically to disk so the workspace is never left half-saved, and immediately offers a clean single-step undo if the user changes their mind right after saving.
10. **Strict Visual Isolation of Bar Chrome:**
    - Host app styles **must never** distort the Design Bar's typography, colors, or layout, and Design Bar styles **must never** bleed into or shift the host app's layout (zero layout shift on mount/unmount).
11. **Zero Surprise Blast Radius:**
    - Saving a change that affects only one unshared element stays 1-click frictionless; saving a change that ripples across shared components or shared tokens **must** disclose the real blast radius visually before writing to disk.
12. **App Runtime State ≠ Design Draft State:**
    - Toggling **Compare (Before / After)**, **Undo**, or **Discard** reverts *design draft edits only* — it **must never** log the user out, wipe their live form fields, or unexpectedly reset the host app's runtime navigation unless a structural remount is unavoidable.
