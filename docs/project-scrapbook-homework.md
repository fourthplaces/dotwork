# Design Homework — Project Scrapbook (Visual Moodboard & AI Steering Canvas)

> **Status:** Design Homework (Updated after live dialectical role-play & blind probe validation — **zero premature architecture, schemas, or implementation picks**).  
> **Scope:** A dedicated, per-project spatial Scrapbook canvas inside **Dotwork Studio** for collecting visual inspiration (images, screenshots, GIFs, short video motion references), annotating intent (*"match vibe"*, *"steal spacing"*, *"NOT this"*), curating a pinned **Active Direction** brief, and steering both built-in Studio AI and external AI assistants (Claude, Codex, Antigravity) without polluting compiled `.pc` code or production exports.

---

## 1. Problem & Non-Goals

### The Real User Job
When building a visual product, screen, shader, or animated experience with AI in Dotwork, creators today have two modes of communication — and a frustrating gap right between them:

1. **Symbolic rules (tokens, `.pc` code, text guidelines):** Great for exact colors, typography scales, and structural constraints, but terrible at capturing *taste*, *atmosphere*, *pacing*, *visual density*, or *"something with this editorial warmth, not corporate SaaS gloss."*
2. **Moment-to-moment canvas pointing (doodles, pins, chat attachments):** Great for one-off surgical edits (*"make this card feel like this screenshot"*), but **ephemeral**. The reference disappears up the chat scrollback, gets forgotten three turns later, or has to be re-pasted across sessions, teammates, and external agents.

What creators actually want is a **project-scoped Scrapbook** — part moodboard, part visual notebook, part creative director's brief — where you can:
- **Dump inspiration effortlessly** as you browse, prototype, or discover references (screenshots, artwork, UI details, GIFs/videos of animations you love, and short steering notes), without worrying about breaking or cluttering real artboards.
- **Say *why* something is there** — because an untagged screenshot is ambiguous (*"Do you like the layout, the typography, the warm paper grain, or are you showing me what to avoid?"*).
- **Steer AI continuously *and* surgically** — keeping a clear, human-approved **Active Direction** that quietly informs every AI turn in the project, while letting you point directly at specific clippings or clusters when tackling a particular screen, motion, or mood.
- **Share the same visual north star** across teammates and external AI coding agents working on the same project.

### Confirmed v1 Product Boundaries
- **Dedicated Board Per Project:** The Scrapbook lives as its own dedicated spatial board inside each Dotwork project — cleanly separated from compiled `.pc` artboards so it can stay messy, exploratory, and experimental with zero risk of leaking into generated code or exported builds.
- **Hybrid AI Steering Model:**
  1. **Ambient Project Direction:** A pinned, human-curated **Active Direction** summary always biases AI across the project.
  2. **Explicit Per-Turn Pointing:** At any time, you can select, mention, or attach specific clippings or spatial clusters from the Scrapbook to steer a specific task or conversation turn.
- **Core v1 Material:** Images, screenshots, and GIF/video motion references — paired with lightweight intent tags (*"match vibe"*, *"steal spacing"*, *"match motion"*, *"NOT this"*, etc.), short notes/annotations, and spatial grouping into labeled clusters.
- **Persistence & Ownership:** Stored inside the project so it travels cleanly with teammates and is readable by external AI assistants. **Human-curated by default:** AI can read the Scrapbook and *propose* additions, groupings, or Active Direction summary updates, but nothing changes on the board without explicit human approval.

### Explicit Non-Goals (v1)
- **Not a general-purpose diagramming or whiteboarding suite:** No complex flowchart connectors, UML shapes, Kanban boards, spreadsheets, or full Figma-style vector drawing tools on the Scrapbook.
- **Not mixed into the production `.pc` Stage (v1):** Clippings do not sit beside live artboards on the production canvas or participate in `.pc` layout, compilation, or linting.
- **Not a blind "dump 200 images into every prompt" firehose:** Raw uncurated piles on the board must never silently overwhelm AI context, inflate latency/cost, or create unpredictable visual drift.
- **Not autonomous AI redecorating:** AI may never silently drop items onto the board, delete/rearrange your clusters, or rewrite your Active Direction without your approval.
- **Not an asset library or production media manager:** Putting an image on the Scrapbook means *"study this / steer by this"* — never *"embed this copyrighted screenshot into my shipping app."*
- **Not a live web-scraping / bookmarking browser (v1):** Rich interactive webpage embeds, live URL unfurling, or automatic Pinterest/Are.na sync are out of scope for v1 (pasting a screenshot + optional source URL note handles attribution simply).

---

## 2. Required User Affordances

Every capability below is phrased strictly in plain user-visible terms.

### Family A — Capturing & Arranging Material (Zero-Friction Dumping)
1. **Instant Capture Without Interruption:**
   - Paste an image or screenshot from clipboard (`Cmd+V`), drag-and-drop image/GIF/video files from Finder or the browser, or drop a quick note directly onto the Scrapbook canvas.
   - Dropping an item places it cleanly where you dropped it (or near the viewport center on paste) **immediately**, with zero blocking modal forms or required fields — you can dump 10 references in 15 seconds and annotate later.
2. **Spatial Canvas Navigation & Arrangement:**
   - Smooth pan, zoom, zoom-to-fit, drag to reposition, multi-select marquee, resize clippings cleanly (preserving aspect ratio by default), and bring-to-front ordering.
   - Quick visual inspection: click/spacebar lightbox zoom to inspect fine details of a screenshot or play a motion clip at full clarity.
3. **Motion Reference Playback (GIFs & Short Videos):**
   - GIFs and short screen recordings render with a clear **Motion** badge and lightweight hover-to-play / click-to-scrub playback (plus mute by default and optional loop) so you can feel easing, timing, and micro-interactions right on the board without noisy autoplaying walls of video.
4. **Lightweight Spatial Clusters (Named Groups):**
   - Draw a simple labeled region around related clippings — e.g., *"Hero Typography"*, *"Motion Feel"*, *"Color & Texture"*, *"Avoid / Anti-References"* — or select several clippings and click **Group into Cluster**.
   - Moving a cluster moves everything inside it together; collapsing or dimming a cluster lets you park old explorations out of active view without deleting them.
5. **Short Notes & Callouts:**
   - Add a plain short note card directly on the board (for principles like *"Never more than 2 font weights on a card"* or *"Voice should feel like an instrument manual, not a marketer"*), or attach a note directly to any clipping.
   - Optional **crop / highlight region** on a screenshot (*"just this top-right header, ignore the rest of the page"*) so both humans and AI immediately see which part of a busy screenshot actually matters.

### Family B — Intent Tagging & Anti-References ("Why Is This Here?")
6. **Expressive Intent Tags on Every Clipping or Cluster:**
   - Assign one or more quick intent tags to any clipping or cluster with 1–2 clicks, choosing from clear built-in presets or a custom short phrase:
     - Positive steering: `Match vibe`, `Steal layout/spacing`, `Typography`, `Color mood`, `Motion & easing`, `Texture / surface`, `Interaction feel`
     - Explicit negative steering: `NOT this` (Anti-reference)
   - Visually distinct styling makes intent scannable at a glance — especially `NOT this` items, which carry an unmistakable muted/crossed visual treatment so you never confuse an anti-reference with inspiration.
7. **One-Line Steering Caption ("What to Take / What to Ignore"):**
   - Every clipping supports a crisp inline caption directly below the frame (e.g., *"Love the generous vertical breathing room and hairline dividers — ignore the serif font"*).
   - Optional source label / URL field so you remember where a reference came from without cluttering the steering note.
8. **Active / Parked / Archived Status:**
   - Every clipping and cluster has a simple visibility-to-AI state:
     - **In Direction:** Included when synthesizing or updating the project's Active Direction.
     - **Reference Only (Default for freshly dumped items or exploratory piles):** On the board and available for explicit pointing/attachment, without silently altering the global Active Direction until you promote it or refresh the summary.
     - **Parked / Dimmed:** Visually recessed on the board (kept for creative memory, excluded from Active Direction unless explicitly pointed at).

### Family C — The Pinned "Active Direction" Brief (Ambient Steering)
9. **Always-Visible Active Direction Card:**
   - A clean, human-editable **Active Direction** panel/card anchored to the Scrapbook (and peekable from the main Stage/chat header) that distills the project's current visual & motion north star into a tight, readable creative brief:
     - **Look & Mood** (concise aesthetic principles)
     - **Layout, Type & Motion Feel** (structural and pacing cues)
     - **Guardrails / Avoid** (explicit anti-patterns derived from `NOT this` clippings and notes)
     - **Key Visual Anchors** (a small curated strip of 3–6 pinned hero references that represent the brief visually)
10. **Human-Editable First, AI-Assisted Refresh on Demand:**
    - You can type or edit any line of the Active Direction directly like a living note — your words are always preserved verbatim.
    - Clicking **Suggest Refresh from Board** asks AI to read your tagged clippings/clusters and propose an updated draft of the Active Direction side-by-side (showing exact additions/edits and citing which clippings informed each bullet) for you to **Accept**, **Edit**, or **Dismiss**.
11. **Staleness & Drift Indicator:**
    - When you add, retag, park, or remove clippings marked **In Direction** after the last brief update, a calm, non-intrusive badge appears on the Active Direction card (*"3 clippings changed since last refresh — Review updates"*). Nothing rewrites itself behind your back.
12. **One-Click Global Steering Toggle ("Mute Scrapbook"):**
    - Quickly pause ambient Active Direction steering for the current turn or session (e.g., when doing pure utility/debugging work or deliberately exploring a totally different direction) with a clear indicator when muted.

### Family D — Surgical Pointing & Active AI Collaboration
13. **Point at Specific Clippings or Clusters From Anywhere:**
    - From the Scrapbook: select 1–5 clippings or a named cluster and click **Steer AI with Selection** (opens/focuses your prompt with those exact clippings attached and their intent tags visible).
    - From the main Stage or chat prompt: type a quick reference trigger (like `@scrapbook` or pick from a compact Scrapbook picker) to attach a specific cluster (*"Motion Feel"*) or individual clipping (*"Header spacing ref"*) to the current turn — without leaving the Stage.
14. **Transparent AI Attribution ("What Steered This?"):**
    - Whenever AI responds or makes a visual edit influenced by the Scrapbook, a compact, expandable cue shows which parts were active (e.g., *Active Direction + Cluster "Motion Feel" (2 clips)*), so steering never feels like black-box magic.
15. **Approval-Gated AI Proposals on the Scrapbook:**
    - While collaborating, AI can propose helpful scrapbook actions — shown in a calm **Proposed Updates** tray/ghost state on the board until approved:
      - **Propose a Direction Update:** *"You've asked for warmer contrast three times — add this note to Active Direction?"*
      - **Propose Saving a Clipping / Rejected Take:** *"Save this discarded variation to Scrapbook under 'Explorations'?"*
      - **Propose Organizing / Tagging a Raw Dump:** *"Group these 8 untagged screenshots into 3 clusters and draft captions?"*
    - Every proposal supports **Accept**, **Edit before accepting**, or **Dismiss** (and bulk Accept/Dismiss when multiple items are proposed).
16. **External Agent Parity (Claude, Codex, Antigravity & Teammates):**
    - External coding/design agents connected to the project see the exact same **Active Direction** brief, explicit `NOT this` guardrails, cluster names, captions, and visual references (including motion summaries/key frames for video clips so agents that only inspect still images still understand the motion intent).
    - External agents can also submit approval-gated proposals (e.g., proposing a note or Active Direction refinement) that surface cleanly for human review in Studio.

### Family D-bis — Conversational & Dialectical Taste-Locking ("Split, React, Prove, Lock")
17. **Multi-Direction Visual Split ("Explore 2–3 Interpretations"):**
    - From any Scrapbook selection (especially abstract or cross-domain references like paintings, photography, or physical objects), ask AI to spin up **2–3 distinct artistic interpretations side-by-side** (e.g., *Nocturnal Gallery Plate* vs. *Airy Zen Washi Paper* vs. *Deep Moody Dusk*) rendered as concrete sample screens — so you choose the overall temperature and abstraction level by eye rather than being forced into one literal guess.
18. **Conversational Back-and-Forth With Visible Taste Diffs:**
    - React naturally in plain gut language (*"borders feel too harsh and 90s — make it cleaner, natural, almost zen, with subtle paper texture"*).
    - Before regenerating, AI shows a concise **Taste Diff** — explicitly listing what it is **Cutting**, **Keeping**, and **Shifting** in the candidate Active Direction brief — so you can verify your intent landed and edit any rule directly.
19. **Blind Multi-Screen Generalization Check ("Does This Style Hold Up Everywhere?"):**
    - Before locking a direction, preview how the candidate brief alone steers **two contrasting probe screens** (for example, a calm content/hero view *and* a dense utility/settings view with toggles, selects, and status metrics) without copying the Scrapbook pixels — proving the taste rules produce one cohesive app across unrelated screens rather than a one-off poster.
20. **One-Click "Lock Direction" & Optional Token Sync:**
    - Clicking **Lock Direction** commits the calibrated brief to the project's Active Direction card, optionally offers to sync extracted palette/typography/radius tokens into the project's live tokens (with preview & approval), and uses the locked brief + hero anchors as a **visual critique rubric** when reviewing future Stage builds.

### Family E — Undo, Search & Project Hygiene
21. **Scoped Undo / Redo:**
    - `Cmd+Z` / `Cmd+Shift+Z` while on the Scrapbook cleanly undoes/redoes Scrapbook actions (moves, deletes, grouping, tag changes, Active Direction edits, accepted AI proposals) without touching the `.pc` Stage history.
22. **Quick Filter & Search on Large Boards:**
    - Filter the board visually by intent tag (e.g., show all `NOT this`, or all `Motion & easing`), search captions/notes/cluster titles, or jump directly to any cluster from a compact outline list.
23. **Honest Storage & Media Health Visibility:**
    - View total Scrapbook media weight for the project, spot any oversized video clips or missing media files with a clear placeholder + relink/remove option, and clean up parked/unused media without breaking the rest of the project.

---

## 3. End-to-End User Flows

### Flow 1 — First-Time Entry & Rapid Visual Dump (Empty → First Direction)
1. **Open Scrapbook:** Creator opens a new or existing Dotwork project and switches to the **Scrapbook** tab right beside the project's `.pc` pages.
2. **Calm Empty State:** Instead of a blank void or noisy tutorial modal, the canvas invites instant action: *"Drop screenshots, artwork, GIFs, or short clips here — or paste (`Cmd+V`) anywhere."* The **Active Direction** card sits quietly collapsed/empty (*"No active direction yet — drop a few references or jot down a guiding note"*), contributing **zero** steering noise to AI until populated.
3. **Fast Capture:** Over 60 seconds, the creator pastes inspiration (e.g., a painting, UI screenshots, a 3-second motion clip) and drops 1 screenshot of a cluttered dashboard.
4. **Lightweight Tagging:** The creator selects the cluttered dashboard and clicks `NOT this` + types *"Too many competing borders and badges."* On key references they add `Match vibe` or `Motion & easing` and group related items into a named cluster.

### Flow 2 (Flagship) — Conversational Taste-Locking (Split → React → Prove → Lock)
1. **Explore Visual Interpretations (The Split):** Creator marks their favorite cluster or artwork as **In Direction** and clicks **Calibrate Direction**. Because one reference can be translated into UI in radically different ways, AI presents **2–3 contrasting live direction probes side-by-side** (e.g., *Moody Nocturnal Frame* vs. *Airy Natural Washi*) so the creator reacts by eye instead of reading abstract adjectives.
2. **Gut Reaction & Taste Diff:** Creator picks the closer direction and replies conversationally: *"Closer, but the borders still feel too sharp and 90s — I want it cleaner, natural, almost zen, with subtle paper texture."* AI immediately shows a crisp **Taste Diff** (*Cut: `0px` boxy borders & harsh color-blocking · Kept: classic serif warmth, organic pigments & paper grain · Shifted: space-over-borders, gentle corners, calm breathable paper canvas*).
3. **Blind Multi-Screen Proof:** AI re-tests the refined brief blind across **two distinct probe screens** (a calm reading/content screen *and* a dense settings/preferences screen with toggles, selects, and summary metrics) and pins both up side-by-side. Seeing both screens feel unmistakably part of the same calm product universe confirms the direction generalizes.
4. **Lock Direction:** Creator clicks **Lock Direction** (optionally syncing core palette/type/radius tokens into project tokens). From this point on, every new `.pc` page and every external agent automatically builds inside that locked artistic universe.

### Flow 3 — Everyday Hybrid Steering (Ambient Direction + Surgical Pointing)
1. **Ambient Steering on Stage:** Back on the `.pc` Stage, the creator asks AI: *"Draft a settings drawer for this app."* Without mentioning the Scrapbook, AI follows the pinned **Active Direction** (warm minimal spacing, hairline rules, no badge clutter) and notes quietly in the turn header: *Guided by Active Direction*.
2. **Surgical Pointing:** The drawer layout looks right, but the open/close motion feels stiff. Right from the Stage prompt bar, the creator types `@scrapbook` and selects the 3-second motion clip (`Snappy 180ms settle`) — attaching *just* that reference to this turn: *"Make the drawer reveal feel like this."*
3. **Focused Iteration:** AI adjusts the transition/spring behavior specifically to match the attached clip while still honoring the project's Active Direction guardrails.

### Flow 4 — Focusing on One Detail Inside a Busy Screenshot
1. **Problem:** Creator pastes a full-page web screenshot where they *only* love the subtle pill-tab navigation bar — the hero banner and colors are completely wrong for their project.
2. **Focus Crop & Intent:** Creator clicks **Highlight Region** on the clipping, draws a tight rectangle around the pill-tab bar, tags `Steal layout/spacing`, and captions: *"Only this tab strip proportion & active indicator — ignore colors and hero."*
3. **Result:** On the board, the highlighted region is clearly framed (while the full image remains recoverable via uncrop/lightbox). When steering AI, both the cropped detail and the explicit exclusion caption travel together so AI doesn't accidentally copy the unwanted page colors.

### Flow 5 — Approval-Gated AI Proposal (Organizing a Messy Dump & Capturing Taste)
1. **Messy Mid-Project Research:** Halfway through the project, the creator pastes 9 raw untagged screenshots into a corner of the Scrapbook and asks AI: *"Organize these new screenshots into clusters and suggest tags."*
2. **Ghost Proposal Preview:** AI does *not* silently rewrite the board. Instead, proposed cluster boundaries, suggested tags, and draft captions appear in a clear **Proposed** styling with a compact approval bar: `Accept all (9)` · `Review one by one` · `Dismiss`.
3. **Selective Acceptance:** Creator accepts 2 of the clusters, changes one tag from `Match vibe` to `NOT this`, dismisses the third cluster, and clicks **Apply**. All accepted changes land as a single Undoable Scrapbook step.
4. **Taste Capture From Stage Chat:** Later on the Stage, after the creator rejects two overly glossy AI takes saying *"Too shiny — always keep surfaces matte paper"*, AI offers a lightweight inline chip: **Propose adding "Matte paper surfaces, never glossy" to Scrapbook Active Direction**. Creator clicks **Approve**, updating the project brief permanently for all future turns and teammates.

### Flow 6 — External Agent (Claude / Codex / Antigravity) Reading the Project Scrapbook
1. **Shared Visual Brief:** The creator switches to Claude Code or Codex in the terminal to build a new component screen in the same project.
2. **Automatic Alignment:** Because the Scrapbook lives inside the project, the external agent reads the **Active Direction** (rules, `NOT this` guardrails, visual anchors) and can inspect any specific cluster or clipping the user mentions by name (*"Follow the `Hero Typography` cluster in the scrapbook"*).
3. **Honest Media Handling for Motion Clips:** If the external agent inspects a video/GIF motion reference, it receives the human's motion caption plus a clean sequence of representative frames and timing cues (duration, pacing notes) — and clearly reflects whether it inspected frames/notes rather than pretending it watched raw video.
4. **Proposal Round-Trip:** If the external agent proposes a new Scrapbook note or Direction update, it appears in Studio's **Proposed Updates** tray for the human to approve or dismiss — never silently mutating the board.

### Flow 7 — Changing Direction Mid-Project (Parking Old Inspiration Cleanly)
1. **Creative Pivot:** Two weeks in, the team pivots from *"Dark Cyberpunk Neon"* to *"Daylight Swiss Editorial."*
2. **Park Without Losing History:** Creator selects the old **Cyberpunk Neon** cluster and clicks **Park Cluster**. It dims cleanly on the board and automatically drops out of **In Direction**.
3. **Staleness Alert & Clean Reset:** The Active Direction card immediately flags *"Active references changed — Suggest Refresh."* Creator refreshes, approves the new Swiss Editorial direction, and immediately verifies that none of the parked neon references appear in the active visual anchors or brief.

### Flow 8 — Team Sharing, Git Pull & Recovery From Missing or Broken Media
1. **Teammate Pulls Project:** Teammate opens the project after `git pull`. They see the exact same clusters, captions, `NOT this` tags, and Active Direction brief.
2. **Broken / Missing Asset Recovery:** Suppose one large video file was excluded or accidentally deleted outside Studio. Instead of crashing the Scrapbook or hiding the note, the clipping renders a calm broken-media card showing its original filename, intent tags, and human caption (*"Snappy 180ms settle"*) with **Relink file** and **Remove** actions — so the written steering intent is never lost.
3. **Interruption Mid-Upload / Mid-Proposal:** If Studio closes or disconnects while importing a large clip or while AI is generating a Direction refresh proposal, reopening restores the board cleanly with no ghost spinners, half-corrupted cards, or lost existing notes.

---

## 4. Adversarial & Edge Scenarios

These are the stress cases that break naive moodboard and AI-steering implementations:

1. **The "Ghost Influence" / Stale Scrapbook Problem:**
   - *Scenario:* Creator dumps 35 exploratory screenshots early in a project, later shifts aesthetic completely, and forgets 20 old screenshots are sitting off to the left of the zoomed-in viewport.
   - *Failure mode:* AI keeps weirdly resurrecting colors and layouts from forgotten off-screen images.
   - *Required handling:* Freshly dumped items default to **Reference Only** (not silently auto-injected into global steering) unless explicitly added to **In Direction** or referenced in a turn. The **Active Direction** card always shows the exact compact list of active anchors, and any stale mismatch is visibly flagged.

2. **The "Pink Elephant" Anti-Reference Trap (`NOT this` Leakage):**
   - *Scenario:* Creator drops a loud, gradient-heavy SaaS hero screenshot tagged `NOT this` with caption *"Too cluttered and glossy."*
   - *Failure mode:* A naive visual-steering system feeds all board images together into the AI, causing the AI to visually anchor on the loud gradients and *reproduce* what the user hated.
   - *Required handling:* Anti-references are explicitly quarantined as **Avoid / Do-Not-Match** constraints — visually unmistakable on the board, summarized into explicit negative rules in Active Direction, and never mixed into positive visual anchors without clear negative framing.

3. **Partial-Reference Ambiguity ("Steal One Thing, Ignore Five Others"):**
   - *Scenario:* Creator drops a full desktop app screenshot because they love the subtle sidebar width and typography, while hating the dark purple theme and stock photos.
   - *Failure mode:* AI adopts the dark purple theme and stock photo style along with the sidebar.
   - *Required handling:* First-class **intent tags**, **inline captions**, and **region highlight/crop** allow the user to isolate *which* trait and *which* part of an image counts, and the AI steering contract preserves those scoping constraints verbatim rather than flattening the image to "make it look like this."

4. **Verbatim Cloning / Copyright Mimicry Trap:**
   - *Scenario:* Creator drops screenshots of Stripe, Linear, or an illustrator's artwork as inspiration for pacing, layout rhythm, or lighting mood.
   - *Failure mode:* AI copies recognizable logos, brand copy, exact pixel layouts, or trademarked artwork directly into the user's `.pc` design.
   - *Required handling:* Scrapbook items are explicitly framed as **creative direction & principle references**, never raw assets to trace or copy verbatim — steering focuses on transferable qualities (proportion, rhythm, hierarchy, contrast, motion feel) while preserving the project's own tokens, content, and identity.

5. **Scale & Context-Budget Blowup (80+ Screenshots & Heavy Videos):**
   - *Scenario:* A power user builds a rich research board with 80 high-resolution screenshots, 12 screen recordings, and 30 notes.
   - *Failure mode:* (a) Canvas chugs below 60fps or eats gigabytes of RAM; (b) AI turns become painfully slow, expensive, or unfocused because too many images get stuffed into context; (c) git repository balloons with uncompressed 4K `.mov` files.
   - *Required handling:* Smooth canvas performance at 100+ items via progressive thumbnails and on-demand video playback; **Active Direction** enforces a tight, curated anchor budget (e.g., distilled brief + a small capped set of hero anchors) while the full board remains searchable/selectable on demand; Studio warns proactively when a dropped video/image is unusually large and offers sensible downscaling/trimming options before committing heavy weight into the project.

6. **Motion References Viewed by Still-Image or Text-Only Agents:**
   - *Scenario:* Creator pins a 4-second video of an elastic card expansion tagged `Motion & easing` and later asks an external text/image-only coding agent to implement it.
   - *Failure mode:* The agent either silently ignores the video or hallucinates generic CSS easing while claiming it followed the reference.
   - *Required handling:* Every GIF/video clipping captures human motion notes alongside a visual contact strip of key moments and basic timing metadata (duration/looping), and whenever an agent cannot inspect full-motion video directly, the experience stays honest about what cues (key frames + notes) were used.

7. **Contradictory Steering (Scrapbook vs. Explicit User Prompt vs. Locked `.pc` Tokens):**
   - *Scenario:* The project's Active Direction says *"Warm cream paper background, serif headlines"*, while `tokens.pc` defines a strict brand sans-serif token, OR the user explicitly prompts in a single turn: *"Make this modal dark-mode midnight blue."*
   - *Failure mode:* AI ignores the user's immediate prompt because the Scrapbook says "warm cream", OR violates locked design tokens without warning.
   - *Required handling:* Clear, predictable **precedence hierarchy**:
     1. Explicit instruction in the current turn (and explicitly attached clippings for this turn)
     2. Locked project tokens / locked layers on the Stage
     3. Project Scrapbook **Active Direction** (ambient taste & guardrails)
     4. General defaults.
     When a turn intentionally overrides Active Direction, AI follows the turn without silently mutating the Scrapbook.

8. **Stale Pending AI Proposals Racing With Manual Human Edits:**
   - *Scenario:* AI proposes an Active Direction update based on 6 clippings. Before clicking Accept, the user deletes 2 of those clippings and manually rewrites the "Avoid" section.
   - *Failure mode:* Clicking Accept blindly overwrites the user's fresh manual edits and resurrects references to deleted clippings.
   - *Required handling:* Pending proposals detect when their underlying board state or Active Direction has changed since the proposal was drafted, visibly marking themselves **Outdated (Re-check or Dismiss)** and never silently clobbering manual edits.

9. **Concurrent Teammate / Branch Edits & Merge Conflicts:**
   - *Scenario:* Teammate A adds a "Mobile Nav" cluster on one branch; Teammate B adds a "Pricing Table" cluster and edits one Active Direction bullet on another branch, then merges.
   - *Failure mode:* An opaque monolithic blob produces an unmergeable git conflict that wipes out one teammate's board.
   - *Required handling:* Scrapbook content and media are structured cleanly enough inside the project that independent additions by two teammates reconcile cleanly without destroying each other's work or losing media files.

10. **Accidental Leakage Into Production Builds or Across Projects:**
    - *Scenario:* Creator exports their app (`react`, `swiftui`, `compose`, or `.dotwork` bundle) or switches from Project A to Project B.
    - *Failure mode:* Scrapbook inspiration images ship in the exported app bundle (bloat + copyright hazard!), or Project A's Active Direction bleeds into Project B's AI session.
    - *Required handling:* Hard isolation boundary: Scrapbook data is strictly project-scoped and **never** included in compiled code, runtime assets, or production exports.

11. **Corrupted, Unsupported, or Oversized Drops:**
    - *Scenario:* Creator accidentally drags a 2 GB movie file, a `.psd`, a broken 0-byte PNG, or a folder of 500 mixed files onto the Scrapbook.
    - *Failure mode:* Studio freezes, crashes, or fills the board with broken tiles.
    - *Required handling:* Unsupported files are politely skipped with a clear summary toast; oversized media triggers a non-destructive size warning/confirmation; folder drops above a safe batch threshold confirm before flooding the canvas.

12. **The "Vague Poetry Brief" Trap (Unverified Summarization):**
    - *Scenario:* AI summarizes a distinctive Scrapbook into pleasant adjectives (*"warm, calm, matte minimalism"*), which sounds great to read — yet when a fresh agent builds a screen from it, the output collapses back into generic dark-mode SaaS cards.
    - *Failure mode:* Creator thinks the Scrapbook is working until three screens later when everything looks generic.
    - *Required handling:* **Calibrate Direction** validates the brief through a blind visual probe against the Scrapbook references (and across two contrasting screen archetypes), turning lossy adjectives into concrete, tested visual grammar before locking.

13. **The "Over-Literal Translation" Trap (Cross-Domain References → Unusable Poster UI):**
    - *Scenario:* Creator drops a fine-art painting, architectural photo, or physical object as aesthetic inspiration; AI translates its exact regions too literally into harsh color-blocked boxes and rigid framing.
    - *Failure mode:* Output technically matches the reference's colors yet feels stiff, retro, or unusable as real software.
    - *Required handling:* Multi-direction visual splits (letting the human choose between literal vs. abstracted/quiet interpretations) paired with conversational Taste Diffs let the human steer abstraction, softness, and restraint in 1–2 natural exchanges before locking.

---

## 5. Behavioral Quirks & Invariants

Subtle human-expectation traps and hard **"must never happen"** rules:

1. **Invariant — Capture Must Never Block Flow:**
   - Pasting or dragging an image/GIF/video onto the Scrapbook must land on the canvas in well under a second with zero mandatory tagging dialogs. Annotation and curation are always opt-in, progressive, and interruptible.
2. **Invariant — Human Taste Outranks AI Synthesis:**
   - Any line a human manually writes or edits in the **Active Direction** card or on a clipping caption is sacred. AI proposals may suggest edits, highlight conflicts, or offer cleanups, but **must never silently overwrite, delete, or reword human-authored notes**.
3. **Invariant — Zero Mystery Steering:**
   - The user must never have to wonder *"Wait, is the AI looking at that image right now?"* Every item's steering status (`In Direction`, `Reference Only`, `Parked`, `NOT this`) is visibly legible on the board, the Active Direction card shows exactly what is active globally, and every AI response influenced by the Scrapbook shows what guided it.
4. **Invariant — Zero Production Bleed:**
   - Adding, deleting, or editing anything on the Scrapbook must **never** break `.pc` compilation, trigger `.pc` lint errors, mark production code dirty when no `.pc` file changed, or bundle inspiration images into exported production artifacts.
5. **Invariant — Anti-References Are Hard Exclusions, Not Secret Inspiration:**
   - Tagging a clipping `NOT this` immediately changes its visual appearance on the board and quarantines it from positive visual anchors so it only steers *away* from the noted traits.
6. **Invariant — Undo Scope Matches What You Are Looking At:**
   - Pressing `Cmd+Z` while on the Scrapbook only undoes Scrapbook edits; pressing `Cmd+Z` on the `.pc` Stage only undoes Stage edits. Crossing between views never causes surprise invisible undos in the other space.
7. **Invariant — Calm Motion, Never a Noisy Wall:**
   - Having 15 GIFs and screen recordings on the Scrapbook must never turn the board into a distracting, CPU-melting wall of simultaneous autoplaying animations. Motion clips show a clean poster frame + Motion badge by default and play smoothly on hover, selection, or lightbox focus (always muted unless explicitly unmuted).
8. **Invariant — Non-Destructive Focus Cropping:**
   - Highlighting/cropping a region of a screenshot to focus AI on one component never permanently destroys the full original screenshot — you can always adjust the crop box or view the full context in lightbox.
9. **Invariant — Viewport & Selection Stability:**
   - Dropping a large high-res image auto-scales it to a comfortable sensible board footprint (never a 4000px giant covering your whole canvas), never yanks your pan/zoom camera unexpectedly, and incoming AI proposals never steal keyboard focus or jump your cursor while you are arranging clippings or typing a note.
10. **Invariant — Graceful Empty & Muted States:**
    - An empty Scrapbook (or a muted Active Direction) adds **zero** boilerplate noise to AI prompts and zero visual clutter to the main Stage.
11. **Invariant — Precedence Is Predictable:**
    - An explicit instruction or explicitly attached clipping in the current prompt always overrides ambient Active Direction for that turn — without permanently mutating Active Direction unless the user chooses to update it.
12. **Invariant — Honest Approval Boundary for All Agents:**
    - Whether the AI is Studio's built-in assistant or an external agent (Claude, Codex, Antigravity), every Scrapbook write goes through the same human-approval boundary — zero backdoor mutations behind the user's back.
