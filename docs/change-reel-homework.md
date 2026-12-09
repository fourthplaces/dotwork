# Design Homework — Stage-Native History Mode & Change Reel

> **Status:** Design Homework (Updated after User Checkpoint — **zero premature architecture, schemas, or implementation picks**).  
> **Scope:** Stage-native History / Draft Preview Mode, live full-graph movie-reel playback & scrubbing, native spatial commenting on any past state, AI-directed selective bring-back, and compatibility-checked **Commit / Graft** onto the live workspace across **Dotwork Studio** and all connected participants (**human creators**, **in-app Designer**, and **external agents** like Claude, Codex, and Antigravity).

---

## 1. Problem & Non-Goals

### The Real User Job
When iterating rapidly on a visual design — especially alongside AI agents that can reshape layout, tokens, components, shaders, or motion in seconds — creators constantly hit **"creative drift"**:

1. **"Wait, it looked way better 10 iterations ago — let me watch how we got here."** After 15–30 fast iterations, the current design may have better structure, yet an earlier moment had a warmer glow, cleaner hierarchy, or snappier motion feel that drifted away.
2. **"I want to watch and scrub through history right on the stage without disturbing my live work."** Traditional Undo (`Cmd+Z`) and version checkouts punish curiosity: stepping backward mutates your live workspace, risks destroying your redo stack, and forces the designer out of the current state just to *look*.
3. **"I want to inspect, comment on, or bring back what I see — safely onto what we have now."** Git diffs show code, not live feel, and conventional version history forces an all-or-nothing revert. The creator wants to slip into a **calm History / Draft Mode right inside the Stage**, watch the real design evolve (including past imported documents, added/removed files, and live motion), use **all the exact same Stage tools** (zoom, hover, drop pins, comment on any element), and then either:
   - **Comment on anything in the window** so AI selectively grafts that look/behavior back onto the live design, OR
   - **Commit** that historical view (or full state) forward onto the live workspace — with clear compatibility checks whenever the rest of the project has moved on.

### Confirmed v1 Product Boundaries
- **Surface & Mode:** **Stage-native History / Draft Mode.** Clicking **History** in the top bar smoothly collapses standard editing top/bottom chrome and expands the bottom bar outward into the **History Scrubber / Movie Reel** bar, elevating the Stage into a live, side-channel **Draft Preview Mode** with a **Commit** action and full reuse of native Stage commenting/pinning tools.
- **Full-Graph Fidelity:** Every beat represents the **entire project graph** at that moment — including files added, modified, moved, and removed, plus older imported components, tokens, and assets — rendered live as you scrub or play.
- **Bring-Back Modes:** **Both** — (1) native spatial commenting/pinning on anything in the historical stage window to have AI selectively bring parts of it back onto Live, **and** (2) **Commit** directly from History Mode (scoped to the current view with compatibility checking, or full-graph restore), always moving history forward without erasing intermediate beats.
- **Beat Granularity:** **Semantic beats** — every AI turn, settled human edit burst, external file edit, and explicit user bookmark.
- **Persistence & Authorship Scope:** **Persistent local per-project history** surviving Studio restarts, automatically capturing beats from humans, built-in Studio AI, and external connected agents (Claude, Codex, Antigravity, external editor saves).

### Explicit Non-Goals (v1)
- **No separate duplicated "history viewer" app or duplicated commenting UI:** History Mode lives inside the Stage and reuses the Stage's real rendering, zoom/pan, selection/hover inspection, and Pin/Comment tooling.
- **No real-time multiplayer history sync across remote machines (v1):** The v1 history log is local to the project workspace on the user's machine (while faithfully attributing edits from any local human or connected agent session).
- **No polluting the user's git working tree or exported builds:** Local history metadata stays completely invisible to `git status` and never ships inside exported production bundles.
- **No replacing git for team branching, code review, or PR workflows:** History Mode is a live visual creative-memory, draft-projection, and selective-graft surface, not a git GUI.

---

## 2. Required User Affordances

Every capability below is phrased strictly in plain user-visible terms.

### Family A — Entering, Watching & Scrubbing History Mode (Inside the Stage)
1. **Seamless Stage Transition ("History / Draft Mode"):**
   - Clicking **History** in the top bar transitions the Stage smoothly into **History Mode**: standard editing toolbars tuck away, a subtle unmistakable mode indicator appears (`History Mode · Beat #14 · 22m ago · Exit (Esc)`), and the bottom bar expands outward into the **Movie Reel Scrubber & Action Bar**.
   - Pressing `Esc` or clicking **Exit** returns instantaneously to the exact live state, selection, and camera position you left — with zero changes to live files or undo history.
2. **Live Movie Playback & Rapid Scrubbing:**
   - **Play / Pause** (`Space`) replays the evolution of the real, live-rendered design forward like a movie reel.
   - **Playback speed controls** (`0.5×`, `1×`, `2×`, `4×`) and optional **Loop** let you watch the creative arc slowly or skim 40 iterations in seconds.
   - **Tactile Scrubber Bar:** Drag smoothly along the timeline or step beat-by-beat (`←` / `→`), jumping straight to `First`, `Live`, or `Prev / Next Bookmark`.
   - Because each beat renders live on the Stage, **animations, shaders, transitions, and responsive layouts actually come alive** when you pause on a past beat — no flat frozen screenshots hiding how motion felt.
3. **Full-Graph Awareness Across Time (Added, Edited & Removed Files):**
   - Scrubbing back to a moment when the view imported a completely different component, used older tokens, or included files since deleted renders that exact historical dependency graph cleanly — never breaking with "missing import" errors just because the present looks different.
   - Beats clearly indicate structural milestones (files added, removed, or renamed) when relevant.
4. **Rich Beat Metadata & Attribution:**
   - Every beat displays **who** made it (`You`, `Designer`, `Claude`, `Codex`, `External Edit`), **when** (`14m ago`, `Yesterday 4:12 PM`), a **plain-language summary** (prompt, agent summary, or concise change label), and visual markers on the scrubber for **Bookmarks** and **Comments**.
5. **Subject Filtering & Scope Switching:**
   - **Default scope ("This View"):** Steps smoothly through beats that affected the active view (including its transitive imports and tokens!) so playback feels like a cohesive transformation of what you're looking at, cleanly bounded by when the view was created or deleted.
   - **Scope switcher:** Widen to **Whole Project** (every beat across all files, including deleted files marked `(Removed)`), or filter to **Bookmarks & Commented** or by **Author** (`All`, `Mine`, `AI`).
6. **Compare With Live:**
   - Toggle **Compare with Live** (or hold a quick-compare key) to **blink-flip**, **split-wipe**, or inspect **side-by-side** against the current Live state — making subtle drift immediately obvious before commenting or committing.

### Family B — Bookmarks & Semantic Beat Curation
7. **One-Click Bookmark ("Pin This Moment"):**
   - From either Live editing or inside History Mode, click **Bookmark** (with an optional short label like `"Warm sunset pass"`) to star that beat on the scrubber and protect it from automatic compaction.
8. **Quiet Automatic Capture (Zero Friction):**
   - Meaningful beats accumulate automatically as you and agents work.
   - Rapid human micro-edits (dragging a slider, nudging layout, typing copy) coalesce into a single settled beat; unrenderable mid-keystroke syntax errors never pollute the movie reel.

### Family C — Native Spatial Commenting & Selective Bring-Back
9. **Comment on Anything in the Historical Window (Same Native Tooling):**
   - While paused on any past beat in History Mode, use the **exact same Stage Pin / Comment / Doodle tools** to click any element or region in the window (*"I loved this warm amber glow and button hierarchy — bring this back onto our current layout"*).
   - Because the historical graph is live, clicking an element automatically knows **which exact component/element** you pointed at in that past beat!
   - Two clear actions right in the comment popover:
     - **Bring This Back (Send to AI):** Dispatches the comment (to built-in Studio Designer or a chosen external agent like Claude/Codex) with the pinned beat, element/region identity, and historical-vs-live diff so the agent selectively grafts what you loved onto the **Live** workspace.
     - **Save Note Only:** Anchors the comment to that past beat as a persistent review note (marked on the scrubber, reusable later with 1-click **Bring This Back**).
10. **Multi-Beat References ("Blend Two Past Moments"):**
    - While drafting a bring-back comment on Beat #12, optionally attach a second beat reference (e.g., Beat #19) so an agent can combine qualities from multiple past states into Live.
11. **External Agent Parity:**
    - One click sends or copies a structured reference for any commented past beat to external agents (Claude, Codex, Antigravity) with full historical-vs-live graph context.

### Family D — Parallel Draft Graph & Compatibility-Checked Commit
12. **Commit From History Mode (View-Scoped or Full-Graph):**
    - On any past beat (or after making optional draft tweaks inside the parallel draft graph), click **Commit** in the expanded History bar:
      - **Commit This View (Default when focused on one view):** Diffs what you're seeing against Live, **checks compatibility with the current Live graph**, and projects those changes forward onto Live:
        - If cleanly compatible → applies in 1 click as a new forward beat.
        - If the historical view depends on tokens, components, or assets that changed or were removed in Live → clearly shows the exact dependency list (e.g., *"Also needs `tokens.pc` (`--amber-glow`) and `GlowCard.pc`"*) and lets you choose **`Commit with dependencies`**, **`Adapt to current Live with AI`**, or **`Commit this file only`**.
        - If callers in Live now pass props or expect slots that didn't exist in that older beat → flags the exact caller incompatibility and offers **`Adapt with AI`** or **`Commit anyway`**.
      - **Commit Entire Project State:** Projects the full historical graph forward onto Live (adding, updating, and removing files to match that exact beat) as a single new forward beat.
    - **Non-Destructive Forward Commit:** Committing *never* deletes the beats between then and now. If Live has uncaptured edits when you click Commit, Studio silently captures Live as a beat first, then lands the commit as a single standard **Undo** (`Cmd+Z`) step.

### Family E — Storage Transparency & Cleanup
13. **Calm History Management:**
    - View total stored beats and approximate disk size in project settings / reel menu, remove an individual unwanted beat, or run **"Trim old unbookmarked beats"** — while bookmarked and commented beats remain protected unless explicitly deleted.

---

## 3. End-to-End User Flows

### Flow 1 (Flagship) — Enter History Mode, Watch the Movie Reel, Comment & Bring Back
1. Creator has iterated through 28 beats with Claude and manual adjustments.
2. Creator clicks **History** in the top bar. Normal editing bars smoothly collapse; the bottom bar expands outward into the **History Scrubber** with Play, Speed, Scope, Bookmark, Comment, and Commit controls. The Live workspace stays parked untouched on the main channel.
3. Creator presses `Space` at `2×` speed and watches the live Stage transform beat-by-beat — including layout, color tokens, and animation feel.
4. At Beat #14 (`Claude · "Warm editorial hero pass · 22m ago"`), creator presses `Space` to pause, hovers/zooms around the live rendered draft to inspect details, and toggles **Compare with Live** to split-wipe against Beat #28.
5. Creator drops a native Stage Pin directly on `HeroHeader` inside Beat #14 and writes: *"Bring back this warm amber glow and tighter display tracking onto our current layout — keep the new CTA buttons."*
6. Creator clicks **Bring This Back**. History Mode closes smoothly back to Live, showing a calm progress indicator while the agent applies the targeted graft onto Live, landing Beat #29 (`Designer · "Grafted Beat #14 glow & tracking"`).

### Flow 2 — View-Scoped Commit With Dependency Compatibility Check
1. Creator scrubs back to Beat #7 where `PricingCard.pc` had a simpler layout that imported an older `Badge.pc` component and used a token `--dw-gold` later renamed to `--dw-accent` in Beat #18.
2. Creator clicks **Commit → Commit This View (`PricingCard.pc`)**.
3. Studio checks Beat #7's `PricingCard.pc` against the Live graph at Beat #28 and reports clearly before writing a single byte:
   - *"`PricingCard.pc` at Beat #7 references `Badge.pc` (deleted in Beat #15) and `--dw-gold` (renamed to `--dw-accent` in Beat #18)."*
   - Offers 3 crisp choices: **`Adapt to Live with AI`**, **`Commit with `Badge.pc` + token restored`**, or **`Cancel`**.
4. Creator picks **`Adapt to Live with AI`** (or **`Commit with dependencies`**). Live advances cleanly to Beat #29 as a single undoable forward step, leaving Beat #28 intact in history.

### Flow 3 — Full-Graph Commit Across Added & Removed Files
1. Creator ran an ambitious 6-beat restructure that added 3 new files and deleted 2 old files, then decides to return to Beat #11 cleanly.
2. Creator opens **History**, scrubs to Beat #11 (seeing the old file graph live on stage!), and picks **Commit → Commit Entire Project State**.
3. Studio preserves current Live as Beat #17 (if uncaptured), applies the full graph diff (restoring the 2 deleted files and removing the 3 experimental files) as Beat #18 (`"Restored full project from Beat #11"`), and exits History Mode.
4. Because history only moves forward, Beat #17 remains right there in the reel if the creator later wants to cherry-pick something from the abandoned experiment.

### Flow 4 — Live Agent Edit Arrives While User Is Scrubbing History Mode
1. Creator is scrubbed back at Beat #5 in History Mode while an external agent (Claude) finishes an edit on the Live project.
2. The main Live graph advances to Beat #19 silently in the background.
3. The creator's History Stage **never jumps, flickers, or loses Beat #5**. A quiet badge pulses at the right end of the scrubber: `Live updated (+1) · Jump to Live`.

### Flow 5 — Restart Persistence & External Git Branch Changes
1. Creator quits Dotwork Studio and reopens the project two days later. Clicking **History** shows prior sessions grouped calmly by day, with every bookmark and comment intact.
2. If the user ran `git checkout other-branch` in a terminal, Studio inserts a clear external-jump marker on the timeline (`"Workspace changed externally (branch: main)"`) so scrubbing across the boundary is transparent and restoring across branches warns clearly.

### Flow 6 — Cancellation & Offline Recovery
1. User drops a pin on Beat #8 and clicks **Bring This Back**, then clicks **Stop** mid-flight (or is offline with no agent connected).
2. Live remains completely untouched, the comment stays safely anchored to Beat #8 (never lost), and Studio offers **Retry**, **Copy Context for External Agent**, or **Commit Beat #8** directly.

---

## 4. Adversarial & Edge Scenarios

1. **Historical Import & File-Deletion Graph Integrity:** At Beat #4, `app.pc` imported `LegacyNav.pc` (deleted in Beat #12) and `v1-tokens.pc` (heavily modified in Beat #16). Scrubbing to Beat #4 must resolve `LegacyNav.pc` and `v1-tokens.pc` from Beat #4's graph without touching or failing against Live disk files.
2. **Rapid Drag Scrubbing Over Heavy Beats (Shaders / Code Bundles / Large Graphs):** Dragging the scrubber rapidly across 50 beats in half a second must never queue 50 blocking compiles or freeze the UI; intermediate positions skip cleanly to the latest playhead, and re-visiting cached beats is instantaneous.
3. **Rapid Human Micro-Edits & Slider Drag Flood:** Dragging a color slider for 6 seconds or nudging padding 20 times must coalesce into a single settled beat rather than flooding the reel with 100 micro-frames.
4. **Transient Syntax Errors & Mid-Keystroke Saves:** Half-typed `.pc` files with parse errors must never record broken error states as beats on the movie reel.
5. **View-Scoped Commit Breaking Live Callers or Missing Dependencies:** Committing an older `Card.pc` onto Live when `Dashboard.pc` now passes a new prop (or when `Card.pc` referenced a deleted token/asset) must be detected *before* mutating Live, with actionable resolution paths.
6. **Concurrent Live Mutation While Clicking Commit:** If an agent is mid-turn modifying the Live workspace when the user clicks **Commit**, Studio must never race or write a half-merged state — prompt cleanly to stop the active turn first or defer safely.
7. **Target Element Renamed or Deleted Since Beat `T`:** Pinning a button in Beat #6 that was renamed or deleted by Beat #24 must still provide clean visual + code context so AI can adapt to the renamed successor or offer to re-introduce it.
8. **Deleted File Resurrection:** If `OldPricing.pc` was deleted an hour ago, switching the History scope to **Whole Project** still shows its beats marked `(Removed)` and allows inspecting, commenting, or committing it back into Live.
9. **Multi-Engine & Multi-Target Jumps Across History:** If a project switched engines (e.g., Paperclip HTML → Brushwork or Lottie) or added mounted cross-target scenes across beats, scrubbing transitions cleanly without crashing the Stage host.
10. **Long-Lived Project Scale & Disk Budget (500+ Beats):** Scrubbing stays fast and disk usage stays bounded via smart compaction of old minor unbookmarked beats — while **never** silently deleting bookmarked or commented beats.
11. **External Git Branch Switches / Rebase / Stash:** Never crash on vanished files or misattribute a branch switch as a manual edit; mark external workspace jumps explicitly on the timeline.
12. **No-Op Formatting Saves:** Visually/semantically identical saves do not clutter the movie reel with redundant beats.
13. **Reduced Motion / Photosensitivity:** Respect OS reduced-motion preferences by stepping gently instead of auto-playing rapid high-contrast flashing.
14. **Empty / Single-Beat New Project:** Opening History Mode on a brand-new project explains calmly that beats accumulate automatically as you and AI iterate, with zero broken controls.

---

## 5. Behavioral Quirks & Hard Invariants

1. **Invariant — Strict Side-Channel Isolation (Zero Live Mutation While Browsing):** Entering History Mode, playing, scrubbing, hovering, inspecting, comparing, or writing notes must **never** modify live project files on disk, dirty the main Live graph, alter live Undo/Redo, or disturb live selection/camera upon exit.
2. **Invariant — Unmistakable History / Draft Mode Framing:** A user must never confuse History Mode with live editing. Top/bottom chrome transformation, clear beat/timestamp badge, and explicit **Commit** / **Exit (`Esc`)** affordances make the mode impossible to miss.
3. **Invariant — History Only Moves Forward (Zero Silent Data Loss):** Clicking **Commit** on Beat #12 never truncates or deletes Beats #13–#N. Any uncaptured Live edits are recorded first, and the commit lands as a single standard Undo (`Cmd+Z`) step.
4. **Invariant — Same Native Stage Tooling (Zero Duplicated Comment/Inspect UI):** Zooming, panning, hovering elements, playing live motion, and dropping spatial comment pins in History Mode behave identically to Live Stage — aimed at a past beat instead of the present.
5. **Invariant — Full Dependency-Graph Fidelity:** Every beat represents the complete graph (added, modified, moved, removed files + project metadata), never an isolated file ripped out of its historical imports.
6. **Invariant — Honest Compatibility Before Scoped Commit:** Committing a single view from History onto a diverged Live graph always runs compatibility checks first and discloses any missing tokens, deleted imports, or broken callers before writing to Live.
7. **Invariant — Sacred User Artifacts (Bookmarks & Comments):** Automatic compaction or pruning must never silently delete a beat the user bookmarked or commented on.
8. **Invariant — Live Updates Never Yank the Scrubbed Playhead:** Background edits by agents or external editors append to Live and notify quietly at the right edge of the scrubber (`Live updated · Jump to Live`), never jumping the user off the beat they are examining.
9. **Invariant — Invisible Background Capture:** Recording beats during normal editing must cause zero perceptible stutter, zero frame drop during canvas drags, and zero focus theft.
10. **Invariant — Clean Git Hygiene & Privacy:** Local history storage never dirties `git status` and never leaks into exported production bundles.
11. **Quirk — Seamless Scrub Coalescing & Repeat-Play Instantness:** Fast dragging across dozens of beats never builds a lag backlog; replaying or looping the reel hits warm caches so watching the movie feels silky smooth.
12. **Quirk — Camera Stability Across Beats:** Unless the user intentionally pans/zooms inside History Mode, scrubbing between consecutive beats preserves the user's Stage camera transform so design changes pop cleanly without camera jumpiness.
