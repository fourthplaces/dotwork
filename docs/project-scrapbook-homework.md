# Design Homework — Chat-Native Taste Memory, Variation Trees & Full-App Portal Frames

> **Status:** Locked UX Homework (Validated through blind dialectical calibration, live interactive role-play, and full clean-room Dotwork Studio prototyping in [`w10-taste-memory-flows.pc`](../libs/ui/src/studio-cleanroom.dotproj/pc/w10-taste-memory-flows.pc)).  
> **Companion Architecture Spec:** [`docs/taste-memory-and-portals-architecture.md`](./taste-memory-and-portals-architecture.md).  
> **Scope:** Steering AI toward a consistent, human-calibrated visual direction across a Dotwork project — **without** adding a separate heavy moodboard app or breaking Dotwork Studio's 2-Bar Law.

---

## 1. Problem & Non-Goals

### The Real User Job
When building real UI with AI in Dotwork, creators face a recurring gap between two modes of communication:

1. **Symbolic rules (tokens, `.pc` code, text guidelines):** Exact for spacing, colors, and structure, but terrible at capturing *taste*, *atmosphere*, *restraint*, or *"editorial warmth, not 90s boxy UI or glossy SaaS."*
2. **Ephemeral chat drops & pointing:** Great for a single turn (*"make this screen feel like this painting"*), but references vanish up the scrollback, drift three turns later, or must be re-explained across new threads, teammates, and external coding agents.

Meanwhile, exploring aesthetic directions creates a second UX gap:
- Dropping an abstract reference (a painting, photograph, or screenshot) rarely has one obvious UI translation — creators want to **branch variations visually on the canvas** (like Midjourney) and **stress-test a promising direction across real desktop and mobile screens of their app** before committing tokens across their project.

What creators actually want is **two quiet, native capabilities woven directly into Dotwork Studio**:
1. **Chat-Native Taste Memory:** Drop inspiration right into the existing `✦` Chat rail (images, screenshots, anti-references, canvas doodles, short gut reactions). Behind the scenes, Dotwork maintains an inspectable, editable, project-scoped **Taste Memory** — atomic notes + a versioned **Locked Direction** — that steers every new thread and external agent consistently until you pause or revise it.
2. **On-Canvas Variation Trees + Multi-Device Breadcrumb Portals (`↻` / `⊞` / `✓`):** Explore full-scale candidate directions directly on the existing infinite canvas, branch variations below any take with `↻`, pop into a live multi-device **Full-App Portal** (`⊞`) to test the direction at true Desktop & iOS dimensions with isolated preview tokens, and commit cleanly with `✓`.

### Confirmed Product Boundaries
- **Zero Extra Top-Level Chrome:** No separate "Scrapbook" tab and no modal "Explore Mode" with stacked sub-bars. Taste Memory lives inside the existing `✦` Chat rail (header pill → slide-over **Taste Memory Drawer**) + `⌘/` Spotlight + `.dotproj`. Exploration lives directly on the existing infinite canvas.
- **Human-Curated & Reversible:** AI can propose saving a reference, capturing a screen, or updating the Locked Direction, but nothing mutates Taste Memory or `tokens.pc` without explicit human approval — and every direction lock is versioned for 1-click **Revert**.
- **Explicit Scoped Controls:**
  - On the **Variation Tree** (comparing candidate directions): every candidate card exposes **`↻`** (roll 3 variations below), **`⊞`** (open multi-device Full-App preview in this style), and **`✓`** (commit this candidate).
  - Inside the **`⊞ Full App` Portal** (evaluating one cohesive direction across true device sizes): per-card pick buttons disappear, and **`↻`** + **`✓`** sit directly in the top **Breadcrumb Control Bar** (`Project › ⊞ 2b · Tactile Cedar | ↻ ✓ | Esc`) so you roll or commit the *whole direction* without backing out.
- **Hard Isolation From Production Builds:** Taste Memory references and unchosen exploration namespaces never leak into compiled `.pc` outputs, runtime assets, or exported bundles.

### Explicit Non-Goals (v1)
- **Not a standalone infinite-canvas moodboard / whiteboarding suite:** No separate Scrapbook workspace tab, flowchart connectors, or Pinterest/Are.na live syncing.
- **Not a blind "dump 200 images into every prompt" firehose:** Steering uses a tight, calibrated active brief plus a small curated anchor budget; raw history stays inspectable without blowing up context.
- **Not autonomous AI redecorating:** AI never silently rewrites Taste Memory, edits locked tokens, or leaves dead candidate screens cluttering production `.pc` files.
- **Not a copyright-cloning asset library:** Inspiration images steer transferable qualities (proportion, contrast, rhythm, surface calm), never raw pixel tracing or bundled media.

---

## 2. Required User Affordances

Every capability below is phrased in plain user-visible terms.

### Family A — Chat-Native Taste Capture & Conversational Calibration
1. **Drop Inspiration Directly in Chat (Invisible Default, Inspectable Anytime):**
   - Drop or paste a painting, screenshot, or anti-reference directly into the `✦` Chat composer. It appears as a real visual thumbnail (never a fake placeholder card) and quietly offers to save to **Taste Memory** when you react positively.
   - Sketch directly on the canvas (doodle overlay) or use lightweight inline feel dials (*Warmth / Pull*, *Corner softness*) to steer nuance without writing paragraphs.
2. **Dialectical Taste Calibration ("Split → React → Prove → Lock"):**
   - Because cross-domain references (e.g., a dusk pergola painting) can translate into UI in multiple valid ways, AI presents **2–3 contrasting interpretations** side-by-side so you react by eye instead of reading vague adjectives.
   - React naturally in plain gut language (*"borders look too harsh and 90s — make it clean, natural, almost zen, with subtle paper texture"*). AI reflects the shift clearly and proves the direction holds up across contrasting screens (e.g., content view + dense utility/settings screen) before you lock it.
3. **Quiet Taste Memory Drawer (1 Click From Chat Header):**
   - Clicking the subtle color-dot trigger in the Chat header (e.g., `··· Zen Washi · 3`) opens the **Taste Memory Drawer** inside the right rail:
     - **Locked Direction** summary (human-editable verbatim) + **Revision history & 1-click Revert** (never shifts the ground beneath your feet).
     - **Influence Slider** (`Whisper` ↔ `Strict`) controlling how strongly ambient taste steers new screens.
     - **Atomic Taste Notes** (images, anti-references clearly marked `Avoid`, and short principles) that can be individually toggled on/off, edited, or deleted.
     - **`Capture screen`** button to freeze an existing canvas screen's look as a Taste Note.
     - **`Sync tokens`** (optional, previewed) to push calibrated palette/typography/radius tokens into `tokens.pc`.
4. **Unified Composer Context Strip & Turn-Only Detours:**
   - One quiet strip inside the chat composer shows active turn context (`◈ Selected layer`, `Pins`, `🔒 Lock`, `··· Zen Washi`).
   - Clicking the taste pill toggles **Pause for this turn** (e.g., *"Try a wildly different brutalist poster for Launch.pc only"*) without mutating project Taste Memory.
   - Starting `+ New thread` automatically carries forward project Taste Memory so new screens stay cohesive by default.
5. **Command Palette (`⌘/`) Taste Controls:**
   - Inspect, toggle, pause, capture current screen, or jump to Taste Memory revisions directly from `⌘/` Spotlight without hunting through menus.

### Family B — On-Canvas Variation Tree (`↻` / `⊞` / `✓`)
6. **Three Consistent Corner Icon Buttons (With Hover Tooltips):**
   - When asking for multiple takes (*"Show me 3 directions for VesperNotes"*), AI lays out full-scale canvases side-by-side on the existing Stage. Each candidate carries three quiet icon buttons in its top-right corner:
     - **`↻`** (*More variations of this screen*): Branches 3 new variations (`2a`, `2b`, `2c`) directly beneath that candidate on the same canvas, connected by a subtle branch stem and active `↻` highlight on the parent so lineage is always unmistakable.
     - **`⊞`** (*Preview full app in this style*): Pops into the **Breadcrumb Full-App Portal** for that specific candidate.
     - **`✓`** (*Keep this screen*): Commits that candidate cleanly into the project.
7. **Clean Promotion & Zero Clutter After `✓`:**
   - Tapping `✓` promotes the chosen candidate to the active screen and **folds unchosen sibling takes into a single quiet History / Change-Reel snapshot** — keeping the `.pc` file pristine while keeping every explored branch recoverable via `⌘Z` or History.
8. **Collision-Free Branch Layout:**
   - Repeated `↻` taps (branching a child take or branching two siblings) auto-lay out cleanly on the infinite canvas without overlapping neighboring columns or frames.

### Family C — Multi-Device Full-App Portal (`⊞`)
9. **Breadcrumb Navigation (Pop In & Pop Out Like a Portal):**
   - Tapping `⊞` on any candidate (e.g., `2b · Tactile Cedar`) pops cleanly into a dedicated child canvas showing the **Breadcrumb Control Bar** at the top:
     `Vesper App › ⊞ 2b · Tactile Cedar  |  [↻] [✓]  |  Esc`
   - Clicking `Vesper App` or pressing `Esc` pops immediately back out to the parent Variation Tree with viewport state preserved.
10. **True-to-Device Canvases (Not Cramped Uniform Thumbnails):**
    - Inside `⊞ Full App`, screens render at **actual device proportions and generous scale** — e.g., **Desktop `1440×900`**, **Utility/Settings Desktop `1280×800`**, and **iOS `390×844`** — so typography, forms, density, and mobile responsiveness are stress-tested simultaneously.
    - Individual sample screens carry **no per-card `↻` or `✓` buttons** because you are evaluating the direction as a whole, not picking among competing variants.
11. **Live Scoped Preview Tokens & Whole-Style Steering:**
    - All screens inside `⊞ Full App` share an **isolated preview token scope**. Steering in chat (*"Soften the borders slightly and keep the warm cedar footer"*) updates Desktop, Settings, and iOS in lockstep while leaving root `tokens.pc` untouched.
    - Tapping **`✓`** in the top Breadcrumb Control Bar commits the calibrated direction (chosen screen, optional synced tokens, and Taste Memory update) in one step without forcing you to back out to the parent first; tapping **`↻`** rolls a fresh take of that direction.

### Family D — Spatial Grounding, Safety & External Agent Parity
12. **Unified Spatial Pins, Layer Locks & Scoped Impact:**
    - Spatial canvas pins (`1`, `2`, `3`), locked layers (`🔒 NavRail`), inline clarification dials, and Scoped Impact previews (*"Affects 4 screens · Hold to compare"*) coexist in the exact same `✦` Chat stream and composer context strip.
13. **External Agent & Teammate Parity:**
    - Taste Memory persists inside the `.dotproj` project so teammates on `git pull` and external AI coding agents (Claude Code, Codex, Antigravity) read the exact same Locked Direction, `Avoid` guardrails, influence level, and visual anchors — and external proposals route through approval in Studio.

---

## 3. End-to-End User Flows (Mapped 1:1 to `w10-taste-memory-flows.pc`)

### Step 1 — Drop Reference & Calibrate in Unified Chat (`W10_01`)
1. Creator drops a dusk pergola painting directly into `✦` Chat (*"Give VesperNotes this calm, natural mood — nothing stiff or 90s"*).
2. AI renders the real painting thumbnail, shows contrasting direction takes, accepts a quick canvas doodle + feel dials (*Pull*, *Radius*), and offers a quiet whisper log when Taste Memory updates.

### Step 2 — Branch Variations on Canvas (`W10_08`)
1. Creator asks: *"Show me 3 directions for VesperNotes."*
2. Canvas lays out 3 full-scale takes on Row 1 (`1 · Cool Mist`, `2 · Warm Cedar`, `3 · Deep Dusk`), each with `↻` / `⊞` / `✓` corner icons.
3. Creator taps **`↻`** on `2 · Warm Cedar`; its `↻` icon highlights and Row 2 branches `2a · Airy Paper`, `2b · Tactile Cedar`, and `2c · Quiet Serif` directly underneath on the same canvas.
4. Creator hovers **`⊞`** on `2b · Tactile Cedar` → tooltip reads **`⊞ Preview full app in this style`** and clicks.

### Step 3 — Stress-Test Whole Style Inside Multi-Device `⊞ Full App` Portal (`W10_07`)
1. Canvas pops cleanly into the portal breadcrumb: `Vesper App › ⊞ 2b · Tactile Cedar | ↻ ✓ | Esc`.
2. Three large true-to-device canvases appear: **`VesperNotes · Desktop 1440×900`**, **`ExportPrefs · Desktop 1280×800`**, and **`VesperNotes · iOS 390×844`** — zero per-card pick buttons, mirrored in the left file tree (`Preview tokens · isolated`).
3. Creator says in chat: *"Soften the borders slightly and keep the warm cedar footer."* All 3 device canvases update together while `tokens.pc` remains untouched.
4. Creator taps **`✓`** in the top Breadcrumb Bar to lock `2b · Tactile Cedar` into the project and Taste Memory (unchosen Row 1/Row 2 takes fold cleanly into History).

### Step 4 — Surgical Pins, Layer Locks & Scoped Impact (`W10_05`, `W10_06`)
1. While refining screens, creator drops numbered spatial pins directly on canvas elements, locks `🔒 NavRail`, answers a quick inline clarification dial, and reviews Scoped Impact (*"Affects 4 screens · Hold to compare"*) before applying.

### Step 5 — Inspect, Tune, Revert or Pause Taste Memory (`W10_02`, `W10_03`, `W10_04`)
1. Clicking `··· Zen Washi · 3` opens the **Taste Memory Drawer** to adjust `Influence`, toggle individual notes or `Avoid` anti-references, `Capture screen`, or `Revert` to an earlier revision.
2. On a later screen (`Launch.pc`), creator opens `+ New thread` (project Taste Memory carries over automatically) or clicks the composer taste pill / `⌘/` Spotlight to **Pause for this turn** for an intentional stylistic detour.

---

## 4. Adversarial & Edge Scenarios

1. **Ground-Shifting Mid-Project Edits:** Editing or replacing Taste Memory must never silently corrupt existing screens or erase prior taste. Every Locked Direction update is versioned with 1-click **Revert**, and live token sync into `tokens.pc` is always explicit and previewed.
2. **Unchosen Exploration Clutter After `✓`:** Exploring 6–12 takes must not leave dead frames littering production `.pc` files. Committing with `✓` promotes the winner and archives unchosen siblings into a single undoable History / Change-Reel entry.
3. **Tree Sprawl on Repeated `↻`:** Tapping `↻` on multiple siblings or multiple generations must auto-lay out without overlapping neighboring frames or breaking parent-child visual lineage.
4. **Isolated Preview Token Leaks Inside `⊞ Full App`:** Tweaking styles inside `⊞ Full App` must update all preview device canvases in lockstep while leaving production `tokens.pc` untouched until `✓` is confirmed.
5. **Ghost Influence & Stale References:** Dropping an image in chat defaults to turn context unless saved/promoted into Taste Memory; the Drawer and composer strip always make active taste notes transparent and toggleable.
6. **"Pink Elephant" Anti-Reference Leakage (`Avoid`):** Negative references are strictly separated into explicit `Avoid` constraints so AI never visually anchors on colors or clutter the user rejected.
7. **Precedence Conflicts (Turn Prompt vs. Locked `.pc` Tokens vs. Taste Memory):**
   1. Explicit current-turn instruction & turn attachments (or turn-paused taste)
   2. Locked layers & explicit `tokens.pc` constraints
   3. Project Taste Memory (`Locked Direction` weighted by `Influence`)
   4. General defaults.
8. **Vague Poetry Briefs & Over-Literal Cross-Domain Translations:** Abstract references (paintings, photos) can collapse into generic SaaS or rigid literal posters; visual splits + gut-reaction diffs + blind multi-screen proofing (`Desktop` + `Settings` + `iOS`) catch both failure modes before lock.
9. **Scale, Heavy Media & Missing Files:** Large media triggers friendly downscaling/keyframe stripping; missing external media degrades gracefully to a calm placeholder preserving the human's written note and intent tags.
10. **Teammate Merge Conflicts & External Agent Races:** Atomic note records and content-addressed media merge cleanly in git; stale pending external proposals detect changed state and never silently overwrite manual human edits.
11. **Accidental Leakage Into Production Exports or Across Projects:** Hard boundary — Taste Memory and unpromoted `@portal` exploration namespaces never enter compiled code, runtime bundles, or other Dotwork projects.
