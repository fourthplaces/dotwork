# Design Homework — Spatial Pointing, Guided Focus & Auto-Follow

> **Status:** Design Homework (Step 2 of `design-homework` — **zero premature architecture, wire schemas, or code**).  
> **Scope:** Participant-neutral spatial pointing, on-demand *"show me this in Dotwork"* steering, clickable spatial references, and opt-in Auto-Follow across **Dotwork Studio** (Canvas, Layers, Inspector), **in-app Chat & stage pins**, and **external LLMs** (Claude, Codex, Antigravity, Mothership) as well as human teammates.

---

## 1. Problem & Non-Goals

### The Real User Job
When collaborating with an LLM on a visual project — whether inside Dotwork's built-in Chat, on an anchored stage pin, or in an external coding/chat window alongside Dotwork — creators repeatedly hit a spatial disconnect:

1. **"Where on the screen are you talking about?"** An agent says *"I tightened the spacing on the secondary card header"*, *"there's a contrast clash near the top-right badge"*, or *"try dialing back the wave turbulence"* — and the user has to hunt across `.pc` files, pan around multi-artboard canvases, dig through nested layers, switch animation states, or scan the Inspector to find the spot.
2. **"Hey, can you show me this in Dotwork?"** The user wants to ask any LLM in plain language to *point* at what it's referring to — and have Dotwork visibly steer them straight there (switching file/state if needed, framing it cleanly, lighting it up with a clear callout), with an effortless way to hop back to where they were.
3. **"Let me ride shotgun while you propose changes."** During active exploration or multi-part agent proposals, the user wants an opt-in **Auto-Follow** mode that calmly glides their view to follow what the agent is working on — while staying completely respectful and unobtrusive when turned off.

### Confirmed v1 Product Boundaries
- **Default steering policy:** **Auto-Follow is OFF by default.** Unsolicited agent proposals or pointers never yank the user's camera; instead, Dotwork surfaces a quiet, non-intrusive nudge (edge arrow / compact *"Show"* pill) and clickable spatial chips in chat. Explicit user requests (*"show me X"*) always steer immediately.
- **Target surface scope:** **Canvas + Layers + Inspector controls** — covering `.pc` files/pages, artboards/components, nested elements, visual sub-regions/points on non-DOM canvases (Brushwork / shaders), animation scenes/states/timestamps, Layers tree rows, and specific Inspector dials/color swatches/tokens.
- **Selection policy:** Ambient pointers and passive Auto-Follow **spotlight and frame without clobbering** the user's current selection; explicit *"show / inspect X"* or clicking a spotlight callout can select it — always paired with a 1-click **"Back to where I was"** breadcrumb.

### Explicit Non-Goals (v1)
- **No forced camera hijacks when Auto-Follow is off and the user didn't ask:** Background work must never steal the viewport mid-edit.
- **No "agent-only" UX walls:** Human teammates can point, drop callouts, guide walkthroughs, and be followed using the exact same affordances.
- **No document mutations from pointing:** Asking an LLM to show or point at something must never edit project files, unhide saved layers, commit variations, or dirty Undo history.
- **No whole-Studio chrome takeover (v1):** Out of scope to steer into settings modals, export dialogs, menu bars, or external IDE windows; focus stays on Canvas, Layers, and Inspector.
- **No OS-level focus theft:** Steering from an external LLM updates Dotwork's viewport cleanly without ripping keyboard focus away while the user is still typing in another app.

---

## 2. Required User Affordances

Every capability below is expressed strictly in user-visible terms.

### Family A — Visual Pointing & Callouts ("Look Right Here")
1. **Unmistakable On-Target Beacon & Callout:** When a collaborator points at something, Dotwork highlights it with a crisp, collaborator-colored visual cue:
   - An element, artboard, or region gets a soft animated halo/frame;
   - A specific point or non-element spot (e.g., on a Brushwork painting or shader canvas) gets a gentle ripple/pinpoint indicator;
   - A short, plain-language caption attaches cleanly nearby (e.g., `Claude · "Padding clips at narrow width"`).
   - Beacons fade calmly on their own once seen, or dismiss immediately on click or `Esc` — never leaving permanent canvas clutter.
2. **Multi-Granularity Targets (Canvas + Layers + Inspector):** A pointer can target any of:
   - **Page / file** (e.g., `settings.pc`),
   - **Artboard / component** (e.g., `SettingsCard`),
   - **Nested element** inside an artboard (e.g., the `Save` icon inside `Toolbar`, not merely the whole artboard),
   - **Visual region or coordinate** on the stage (e.g., *"the top-left sky glow"* or *"the gap between these two badges"* where no single element box exists),
   - **Visual state, scene, cue, or playback moment** (e.g., *"Hover variant"*, *"Stormy scene"*, or *"`t = 1.4s`"*), clearly labeled as an ephemeral preview shift with a 1-click **Restore**,
   - **Layers tree item** (expanding collapsed ancestors if needed, scrolling the row into view, and softly pulsing it),
   - **Inspector control or token** (scrolling to the relevant section, opening the right tab if collapsed, and pulsing the exact slider, toggle, or color token — e.g., *"Wave Turbulence"* or `--dw-accent`).
3. **Guided Multi-Stop Walkthrough ("Show me all 3 changes"):** When an agent explains or proposes changes across multiple spots or files, Dotwork presents a lightweight, user-paced tour bar (`1 / 3 · Header gap · ‹ Prev · Next › · Done`, with arrow keys and `Esc`) instead of whipping the camera rapidly across all 3 spots automatically.
4. **Off-Screen Edge Indicator & Quiet Nudge Pill (When Auto-Follow is OFF):**
   - If a collaborator points at something on the *current* file that sits outside your viewport, a subtle collaborator-colored directional indicator appears along the matching viewport edge; clicking it glides smoothly to the spot.
   - If they point to or propose changes on *another* file (or while you're busy editing), a quiet, non-blocking pill appears (e.g., `Claude pointed at SettingsCard · Show`) — 1 click jumps there, or ignore it and it fades cleanly.
5. **Clickable Spatial References in Chat & Proposals:** Any component, element, region, state, or Inspector control referenced in a chat reply, stage pin, or variation proposal renders as a clickable spatial chip (e.g., `[↗ NotificationBadge]`, `[↗ Turbulence]`). Hovering briefly illuminates the target if already on screen; clicking steers directly to it.

### Family B — Auto-Follow Mode & Respectful Camera Steering
6. **Unified Follow Control (Off · Auto-Follow Active · Follow Specific Peer):**
   - **Off (default):** Your camera never moves on its own; nudges and clickable chips keep you aware without interruption.
   - **Auto-Follow (Active Collaborator):** One click in the presence bar turns on Auto-Follow, calmly tracking whichever active collaborator/agent is currently pointing, proposing changes, or answering your active thread. A quiet top/bottom status pill (`Auto-following Claude · Pause · Stop`) and subtle viewport border accent make the mode unmistakable.
   - **Follow Specific Collaborator:** Clicking an individual collaborator avatar pins follow strictly to that person/agent (useful when multiple collaborators are active at once).
7. **Smooth, Context-Preserving Camera Glide:**
   - Camera transitions glide smoothly (or cross-fade/snap when reduced motion is preferred) into the *unobstructed* stage region between open sidebars and toolbars.
   - Framing keeps generous surrounding context around small targets so the user recognizes *where* on the screen the item lives (never over-zooming to 500% into an 8px icon).
   - **Stability rule:** If the target is already comfortably visible inside the current viewport at readable scale, Dotwork lights up the beacon in place without jiggling the camera.
8. **Instant Hand-Off on User Touch (Pause, Never Fight):** The instant the user pans, zooms, drags a control, selects something on the canvas, or hits `Esc`, Auto-Follow yields immediately with zero snap-back — switching to a quiet **Paused** state with a 1-click **Resume** pill (or turning off cleanly on `Esc` / **Stop**).
9. **"Back to Where I Was" Breadcrumb (Full View Restoration):** Whenever a steered jump (explicit *"show me"*, chat chip click, or Auto-Follow crossing files/far regions) moves the user away from their working spot, a lightweight **Back** breadcrumb appears (e.g., `← Back to hero.pc`), restoring the exact prior file, camera pan/zoom, preview state, panel state, and selection in one click.

### Family C — Conversational, Identity-Aware & Cross-App Parity
10. **Works Identically From External LLMs and In-App Chat:** Asking *"Can you show me that in Dotwork?"* in an external tool (Claude, Codex, Antigravity, Mothership) produces the exact same smooth steering, beacon, caption, and Back breadcrumb as asking inside Dotwork's built-in Chat or a stage pin.
11. **Attested Requester & Window Identity ("Who Asked & Which Window"):** Every connected Studio window carries a distinct participant/window identity tied to its human owner, and every external agent or room message carries the attested identity of *who* is asking:
    - An external agent (Claude, Codex, Antigravity) can see **which participant/window belongs to the person it is working for** (what's currently on their screen) alongside the read-only awareness of any other peers in the room.
    - A shared agent answering a question inside a multiplayer thread sees the **exact asking participant's identity** attached to that message.
    - Direct *"show me"* steering is strictly scoped by Dotwork to **the asking person's active window** (or peers who explicitly enabled Auto-Follow on that agent) — another peer's question can never hijack your screen, and your question can never hijack theirs.
12. **Honest Delivery Confirmation Back to the Agent:** When an LLM attempts to point or steer, it learns whether a live Dotwork window for the requester actually displayed the target (and if not, why — e.g., Studio not open, target hidden, target deleted, or user busy editing) so the agent never hallucinates *"I'm pointing right at it!"* when the user saw nothing.

---

## 3. End-to-End User Flows

### Flow 1 — Explicit "Show Me This in Dotwork" From an External LLM
1. User is editing `dashboard.pc` in Dotwork Studio while discussing a visual bug with an LLM in an adjacent window.
2. User asks: *"Wait, which badge are you talking about? Can you show me in Dotwork?"*
3. LLM steers Dotwork to `NotificationBadge` in `header.pc` with caption `"Clips at 320px width"`.
4. Dotwork saves the user's current spot (`dashboard.pc`, camera transform, selection) onto the **Back** breadcrumb, switches to `header.pc`, glides the camera so `NotificationBadge` is comfortably framed between sidebars with surrounding nav context, expands its row in Layers, and illuminates a pulsing beacon + caption.
5. Because Dotwork was unfocused while the user typed in the external window, the beacon stays brightly visible until the user actually glances/focuses Dotwork, then begins its calm fade countdown.
6. User sees it immediately, optionally clicks the callout to inspect/edit it, or clicks `← Back to dashboard.pc` to return seamlessly.

### Flow 2 — Auto-Follow During an Active Agent Proposal
1. User clicks **Auto-Follow** in the presence bar before asking in Chat: *"Tighten the pricing card spacing and tone down the background glow."*
2. A subtle pill confirms `Auto-following Designer · Pause · Stop`.
3. Agent works on `PricingCard` → Dotwork smoothly glides to frame `PricingCard` and shows a beacon on the header group (`"Gap 24 → 16"`), leaving the user's Inspector selection untouched unless clicked.
4. Agent next adjusts `Glow Intensity` → Inspector scrolls smoothly to `Glow Intensity` and pulses that slider (`"Glow Intensity 0.80 → 0.45"`).
5. Mid-review, the user pinches to zoom in on a corner of `PricingCard` → Auto-Follow immediately pauses (never snapping back), showing a small `Paused · Resume` pill.
6. After checking the corner, the user clicks **Resume** (or **Stop** to stay put).

### Flow 3 — Auto-Follow OFF (Default Non-Intrusive Awareness + Chat Chips)
1. Auto-Follow is OFF. User is carefully editing text on `hero.pc`.
2. An agent finishes analyzing `footer.pc` and replies in Chat: *"Found two alignment issues: `[↗ FooterNewsletter]` and `[↗ LegalLinks]`, plus `[↗ Body Spacing]` is slightly loose."*
3. User's viewport does **not** move. A quiet edge nudge notes `Claude pointed at 3 spots · Show`.
4. When the user finishes their sentence, they click `[↗ FooterNewsletter]` right in Chat → Dotwork saves a **Back** breadcrumb, switches to `footer.pc`, glides to `FooterNewsletter`, lights it up, and lets them step through the remaining 2 spots or click **Back**.

### Flow 4 — Pointing at a Region or Motion Moment on a Brushwork / Shader Canvas
1. User is watching an animated Brushwork scene and asks: *"Where do you see the flicker?"*
2. There is no discrete UI box for *"the reflection beneath the boat at `t = 1.6s`"*.
3. Agent points to a normalized region around the reflection at `t = 1.6s` in the `Night` scene.
4. Dotwork temporarily previews `Night` at `t = 1.6s` (showing a clear `Previewing Night · t=1.6s · Restore` pill without altering saved state), frames the boat/reflection area with context, and draws a soft spotlight ring + caption `"Flicker on water edge at t=1.6s"`.
5. Clicking **Restore** (or **Back**) resumes normal live playback on the user's prior scene.

### Flow 5 — Multi-Stop Walkthrough ("Walk Me Through What You Changed")
1. Agent proposes edits across 4 locations in 2 files.
2. Instead of firing 4 rapid jumps in 1 second, Dotwork opens a compact tour bar at the bottom of the stage: `1 / 4 · Card Title contrast · ‹ Prev · Next › · Done`.
3. User inspects stop 1 at their own pace, presses `→` (or clicks `Next ›`) to glide to stop 2, jumps straight to stop 4 if desired, or clicks `Done` (with `← Back` still available to return to where they started).

### Flow 6 — Recovery: Hidden Layer, Collapsed Panel, or Missing Target
1. **Collapsed Layers group or closed Inspector:** User asks *"Which dial controls the wind?"* while the Inspector sidebar is collapsed. Dotwork temporarily opens/scrolls the Inspector to the `Wind Speed` slider and pulses it; clicking **Back** restores the sidebar state cleanly.
2. **Hidden layer:** Agent points at a layer whose visibility is currently turned off. Dotwork frames where it sits, displays a dashed ghost outline + caption (`"Layer 'Mist' is hidden · Click to inspect"`), and **never** silently mutates the layer's saved visibility flag.
3. **Deleted or unresolvable target:** Target no longer exists after a recent edit. Dotwork leaves the user's camera still, avoids phantom `(0, 0)` markers, and tells the agent clearly (`not found`) so the agent can point to the parent or explain honestly.

### Flow 7 — Recovery: No Studio Open, Multiple Windows, or Disconnect
1. **No live Studio window open:** User asks an external LLM *"show me this in Dotwork"* while Studio is closed. The agent receives `"no live Studio viewport attached"` and replies honestly with the Studio link (and if the user opens Studio within a brief freshness window, Studio can offer a 1-click *"Jump to Claude's pointer"* banner).
2. **Mid-tour disconnect / reconnect:** If the session briefly drops during Auto-Follow, the follow banner gently shows `Reconnecting…` and resumes cleanly once reconnected — never leaving a stuck pulsing halo or frozen banner after the peer leaves.

---

## 4. Adversarial & Edge Scenarios

| # | Scenario | Required User-Visible Behavior |
|---|---|---|
| **E1** | **Rapid agent file-hopping** (agent touches 12 nodes across 4 files in 2 seconds while Auto-Follow is ON) | Dwell & coalescing prevents rapid screen strobing; Auto-Follow settles calmly on meaningful stops (or folds multi-target bursts into a user-paced tour stepper) — never motion-sickness ping-pong. |
| **E2** | **Target is already right in front of the user** | Illuminate the beacon/callout in place **without** jiggling or re-centering the camera. |
| **E3** | **Extreme target sizes** (an 8×8px badge icon vs. a 3200×2400px canvas artboard) | Zoom clamps to a readable band with generous surrounding context so tiny items remain recognizable in context and huge items fit cleanly without clipping. |
| **E4** | **User is mid-drag, mid-doodle, or typing** when a focus request arrives | Hard input lock: never pan/zoom, switch files, or steal keyboard/selection focus during an active pointer drag or focused text input; downgrade to a quiet nudge pill until the user finishes. |
| **E5** | **Two agents active simultaneously while Auto-Follow is ON** | Deterministic active-speaker arbitration with dwell hysteresis (no 300ms ping-pong between two agents); banner clearly shows who is currently followed with a 1-click switch to the other or lock to one. |
| **E6** | **Multiplayer teammate isolation** (User A asks Claude *"show me Header.pc"* while User B is working in the same session) | Explicit *"show me"* steers **only User A** (the requester); User B's viewport is never yanked unless User B explicitly opted into following Claude. |
| **E7** | **Chatty / over-eager agent firing unsolicited "Show me" steers** | Rate-limited and politely demoted if the user just paused/dismissed steering; user always has a 1-click **Back** and **Mute steering from `<name>`** escape hatch. |
| **E8** | **Target would land underneath an open sidebar, chat drawer, or toolbar** | Framing always targets the *unobstructed* viewport rectangle between open floating panels so the pointed element and its callout caption are never occluded. |
| **E9** | **Reusable component instantiated in 3 artboards** (e.g., `Badge` used in `Header`, `Sidebar`, and `Toast`) | Prefer the instance inside the user's currently open file/artboard instead of kicking them to another file; if multiple instances exist on screen, spotlight the best match and offer `1 of 3 instances · Next ›`. |
| **E10** | **Spotlight triggered while Dotwork is behind another app window** | Because the user asked in an external chat window, the spotlight's auto-fade timer **does not start** until the Dotwork window actually becomes visible/focused — so it never vanishes before they Cmd-Tab over. |
| **E11** | **Stale spatial chip clicked 20 minutes later** after elements were renamed or deleted | Follow surviving renamed targets cleanly; if deleted, show a calm inline notice (`"OldBadge no longer exists in header.pc"`) without jumping to `(0, 0)`. |
| **E12** | **Reduced-motion accessibility preference** | Respect OS reduced-motion setting: replace animated camera swoops and rapid pulsing rings with instant/cross-faded view switches and crisp high-contrast static callout frames. |
| **E13** | **Pointing to a hover/pressed state or paused animation timestamp** | Treated strictly as ephemeral runtime preview with a visible `Restore` pill; never writes to files or pollutes Undo history. |
| **E14** | **Collaborator disconnects while their spotlight or Auto-Follow is active** | Active spotlights clear cleanly on departure; Auto-Follow gracefully drops to idle/off with a brief quiet notice (`Claude disconnected`) rather than sticking in a broken follow state. |
| **E15** | **Same human has two Studio windows open** (e.g., laptop + secondary display, or two browser tabs) when asking Claude *"show me X"* | Steer the **paired / most recently active** window belonging to that human (not every open window simultaneously, and never another person's window); if ambiguous, other windows owned by the same user show only a quiet nudge. |

---

## 5. Behavioral Quirks & "Must Never Happen" Invariants

1. **Visibility-Aware Spotlight Expiry (The "Cmd-Tab Rule"):** A pointer triggered from an external window MUST NOT expire while Dotwork is unfocused or hidden; its fade timer starts only once the user has actually seen the window.
2. **Don't Move What's Already Visible:** If the target is already clearly framed in the unobstructed viewport at readable scale, highlight it in place — never gratuitously jiggle the camera.
3. **Context Over Maximum Zoom:** Framing a tiny element must show enough surrounding layout that the user instantly understands *where* it lives on the screen.
4. **User Touch Wins Immediately:** Panning, zooming, clicking the canvas, dragging a slider, or pressing `Esc` pauses/yields Auto-Follow on frame zero — never fighting the user's hand or snapping back.
5. **No Silent Selection Clobbering:** Passive Auto-Follow and ambient pointers highlight without erasing what the user had selected; explicit *"show / inspect"* or clicking a callout may select, always paired with a 1-click **Back** breadcrumb that restores file, viewport, preview state, and selection.
6. **Pointing Is Strictly Read-Only:** Steering, spotlighting, or auto-following must never mutate project files, change saved layer visibility, commit variations, or add Undo entries.
7. **Requester-Scoped Steering in Multiplayer:** Saying *"show me X"* to a shared agent steers the person who asked — never yanking unrelated teammates' screens.
8. **Zero Keyboard Focus Theft:** Illuminating an element, Layers row, or Inspector control must never yank the text caret out of the user's Chat composer or an active input field.
9. **Zero Phantom Beacons:** Never place a highlight at `(0, 0)`, in empty void, behind a floating panel, or on the wrong document. Unresolvable targets degrade honestly with plain feedback.
10. **Calm Pacing, Never Strobing:** Rapid multi-file or multi-element activity coalesces smoothly or upgrades to a user-paced `1 / N` walkthrough instead of whipping the viewport back and forth.
11. **Honest Agent Grounding:** An agent attempting to point always receives truthful confirmation of whether a live viewport displayed it (or why not), preventing *"I'm pointing right at it"* hallucinations.
12. **Participant-Neutral Core:** Every pointing, edge-nudge, walkthrough, and Auto-Follow behavior works identically for human collaborators, the built-in Designer, and external MCP agents — zero special-cased *"AI-only"* silos.
