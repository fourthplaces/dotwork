# Design Homework — Dotwork AI Connection & Vibe-Coding Seams

> **Purpose:** Establish every user affordance, end-to-end journey, adversarial edge case, and non-negotiable behavioral invariant required for humans and AIs to vibe-code real applications in Dotwork quickly, efficiently, and accurately—**before** locking down the minimal Occam's-razor architecture.
>
> **Grounded in:** Codebase audit across all 13 Rust crates, Studio, Live Design Bar, and benchmarks; git history through `HEAD` (`26fdefb`) and `origin/main` (`5b158da`); and empirical findings from prior experiments (`Atelier No. 04`, `Pulse`, `Ledger`, `Lumen Pro iOS`, `Shotgun Bones`, `Harness Engineering`, and `Multiplayer Room` pressure tests).

---

## 1. Problem & Non-Goals

### The Core Problem
Dotwork already possesses extraordinary individual capabilities for AI-assisted UI and application creation—fast visual synthesis, strict multi-target design tokens and linting, deterministic layout self-healing, mixed-media GPU/shader/motion renderers, multiplayer 3-way co-editing, spatial pointing, and non-destructive history takes.

Yet when a human and an AI actually try to **vibe-code a real application end-to-end**, the seams between them leak speed, tokens, and accuracy:
- **Context & choice tax:** Coding agents either receive too many overlapping capabilities (bloating every turn's prompt and causing tool-selection confusion) or are cut off from essential context (human selection, live pins, visual verification, custom engines, or compact structural outlines).
- **Surface fragmentation:** Capabilities that work from a terminal do not work inside a running studio or live app (and vice versa); plain app repos and native targets hit sudden build, typing, or slot cliffs right as a prototype becomes a real application.
- **Silent human↔AI disconnect:** A human clicks, doodles, comments, or speaks in Studio or inside their running app, and the AI either never wakes up, never receives the exact target/visual context, or silently collides with a built-in assistant.
- **Blind or stale verification:** Agents either lack visual eyes when no window is open, receive a screenshot of the *pre-edit* state instead of their candidate change, or waste seconds per turn on redundant captures.
- **Inconsistent history & edit safety:** Because we cannot force every external LLM to follow one single edit mechanism, both direct workspace edits and live-session edits must converge cleanly into one consistent history without clobbering human manipulation.

### Day-1 Scope (All Four Surfaces × All Three App Tiers)
The seams must feel **cohesive, instantaneous, and accurate on Day 1** across:
1. **Four Human↔AI Surfaces:**
   - **Surface A — External Coding Agent + Local Repo:** Claude Code, Cursor, Codex, or Antigravity driving a local repository alongside Dotwork Studio and/or a live app preview.
   - **Surface B — Inside Dotwork Studio:** A human clicking, selecting, dragging, doodling, pinning comments, scrubbing history, and prompting directly inside Studio (desktop or web).
   - **Surface C — Live Design Bar Inside a Running App:** A human clicking live rendered elements inside their own running application (Web/React+Vite, and progressively native iOS/Android) to request edits, compare drafts, and save or discard.
   - **Surface D — Embedded / Remote / Filesystem-less Host:** An AI operating via a remote connection or embedded host (such as Mothership, a cloud sandbox, or a self-contained project archive) with no direct local filesystem access.
2. **Three Application Tiers:**
   - **Tier 1 — Real Web Applications:** Full interactive React/Vite apps with state, routing, third-party components, real TypeScript types, and working production builds.
   - **Tier 2 — Simultaneous Multi-Target Native Apps:** Shared design tokens and component contracts targeting Web, iOS (SwiftUI), and Android (Jetpack Compose) with native craft and multi-region layouts.
   - **Tier 3 — Rich Mixed-Media & Interactive Visuals:** Shaders, WebGL/WebGPU/Metal surfaces, 3D scenes, Lottie, Brushwork, particle systems, and physics-driven motion composed seamlessly with semantic UI—and cleanly pairable with deterministic app state/logic.

### Explicit Non-Goals (Preserved Hard Boundaries)
- **No conditional branching (`if`/`else`) or general-purpose app logic inside the declarative UI language:** Business logic, data fetching, filtering, routing, and state machines stay in host code, attached controllers, or dedicated logic specs—never turning the UI markup language into a Turing-complete scripting language.
- **No generated-code round-trip editing:** Emitted target outputs (React TSX, Swift, Kotlin, bundles) are strictly one-way disposable build artifacts; edits always flow through source files.
- **No platform leakage into platform-agnostic layers:** Web/HTML/Tailwind idioms are optional accelerated input conveniences for web layouts, never assumptions baked into core multi-target or mixed-media authoring.
- **No accuracy-for-speed trade-offs:** Fast generation (target: sub-second first pixels, ~3s parallel slices) is only acceptable when guarded by locked design tokens, structural contracts, and real verification—never by relaxing lint, contrast, layout, or type safety.
- **No walled-garden proprietary storage:** Everything remains plain-text, Git-friendly, inspectable, and portable.

---

## 2. Required User Affordances

Phrased strictly in terms of what the **Human** and the **AI Agent** must be able to see, trigger, undo, verify, or rely on:

### A. Zero-Friction Minute-0 Onboarding & Discovery
1. **Instant project readiness:** Creating or initializing any new Dotwork project immediately prepares the workspace so any supported coding agent (Claude Code, Cursor, Codex, Antigravity) understands the project on turn 1 with zero manual configuration steps.
2. **Automatic live-session attachment:** When Studio, the desktop app, or a local dev server is running for a workspace, an external agent automatically finds and attaches to it without copying URLs, ports, or session IDs.
3. **Clear version/capability honesty:** If an agent connects through an outdated installed binary or restricted environment, the failure or capability gap is surfaced immediately rather than silently hiding modern features.

### B. Compact Orientation & Zoom-On-Demand (Context Efficiency)
4. **One-shot compact project brief:** An AI can ask once and receive a bounded, cache-friendly summary of:
   - the canonical design tokens (grouped by semantic role, never dumping thousands of raw theme delta lines),
   - existing reusable styles, contracts, and components with their file locations and dependency map,
   - every available custom/mixed-media engine with its exact mountable elements, parameters, types, defaults, and target platform compatibility,
   - what the human is currently viewing, selecting, doodling on, or commenting about.
5. **Progressive structural zoom:** An AI can inspect a large UI file as a compact structural outline, zoom into a single component or node, and see *why* a node looks the way it does (base style → inherited style → mixin → variant → override) without reading thousands of lines of unrelated source.
6. **Zero wasted turn overhead:** The AI's available capability list is lean, orthogonal, self-describing, and stable across turns (no redundant ways to do the exact same job, no huge untyped payloads, and no unbounded binary/snapshot dumps flooding the conversation).

### C. Fast, High-Craft Authoring Across All Input Styles
7. **Single-path clarity with fast-lane acceleration:**
   - **Direct declarative authoring** works cleanly across all targets (Web, iOS, Android, Skin, Brushwork, Custom GPU/Shader) with forgiving normalization of common cross-language slips.
   - **Accelerated HTML+Tailwind authoring** remains available as a fast, high-craft web input lane that automatically snaps to the project's single canonical token system and preserves every non-HTML construct (frames, contracts, mixins, motion, scripts, mounted engines) with zero attrition.
   - **Parallel multi-slice synthesis:** Creating a new multi-screen UI or exploring multiple visual directions fans out in parallel, shows immediate spatial placeholders on canvas, streams real rendered slices live, and commits verified slices cleanly without overlapping frames or blinking siblings.
   - **External-agent direct slice commit:** When an external coding agent is already acting as the architect, it can commit one or many UI slices directly into the live workspace without paying for a redundant second LLM planner.
8. **Zero-duplication kit & engine creation:** An AI can drop in production-grade, accessible, theme-bound starter primitives (buttons, dialogs, tabs, menus, sheets, etc.) or scaffold a new mixed-media shader/canvas engine in one step, automatically adapting to the project's existing tokens.
9. **Seamless mixed-media intent resolution:** When a human points at any UI element and asks to "make this 3D", "animate this with Lottie", "give it liquid glass", or "paint a custom illustration", the AI immediately knows which real engines are installed for the current target platform and composes real multi-file mounts instead of faking effects with flat shapes.
10. **Safe cross-file refactoring:** Renaming or moving a component, token, style, variant, slot, or prop updates every UI reference atomically in one undoable step—and explicitly reports any host application call sites that need updating.

### D. Real Interactive Application Ergonomics
11. **Zero-cliff build & import consistency:** Importing a declarative UI component into a web app works identically in development and production builds using one single import style, with accurate TypeScript autocomplete and typechecking for all props, variants, slots, interactive controllers, and named-element bindings (including child DOM references).
12. **True multi-region native layouts:** Components with multiple named slots (e.g., header/body/footer, sidebar/topbar/main) work identically on React, SwiftUI, and Jetpack Compose without collapsing slots together.
13. **Live editing of *both* declarative UI and host app code:** Clicking an element in a running app works whether that element came from a Dotwork UI file *or* a hand-written application component (e.g., React JSX/TSX), even in a brand-new web project with zero Dotwork files yet.

### E. Eyes, Ground Truth & Self-Healing Verification
14. **One-stop verification with real eyes:** A single verification request compiles, checks cross-file callers, checks multi-target contract parity, checks attached controller scripts, runs design/accessibility/platform lint rules, applies deterministic safe fixes, and—when visual verification is requested—renders the **exact candidate code** (not the previous committed canvas).
15. **Headless visual parity:** Visual verification and layout/contrast/overflow/touch-target auditing work whether Studio is open *or* running completely headless in a terminal or CI environment, without blocking normal fast edits on unnecessary screenshots.
16. **Machine-actionable self-healing:** Compiler errors and lint violations include exact, machine-applicable fix suggestions (not just English prose), and deterministic layout healing can automatically repair overflow, clipping, and undersized touch targets across narrow/long-text/RTL/zoomed stress cases with zero LLM tokens.
17. **Mixed-media visual sanity:** Custom GPU/shader/animation surfaces are verified to actually render non-blank pixels, animate over time (catching frozen animations), respect reduced-motion preferences, and never obscure interactive text—failing closed if readback fails.

### F. Unified, Bidirectional Human↔AI Collaboration
18. **Explicit, transparent responder control:** When a human types a prompt or drops a pin in Studio or the Live Design Bar, they always know *who* will answer (built-in fast designer vs. connected external coding agent vs. team thread) and can switch explicitly—never encountering silent dead chats or mysterious dropped messages.
19. **Full spatial fidelity on human pointing:** Clicking, hovering, pinning, or doodling on *any* nested element delivers the exact file, AST node identity, component name, local coordinates, visual screenshot (including doodles), and surrounding context to the AI.
20. **Reliable agent wake-up across host capabilities:** When a human drops a pin or sends a request from Studio or the Live Design Bar, connected agents receive it promptly via the strongest mechanism the host supports (native bidirectional push/channels where supported, automatic context injection on next prompt, embedded host bridge forwarding, or server-dispatched agent turn)—never silently disappearing into an unwatched inbox.
21. **Clear AI→Human visibility & steering:** The human can watch AI edits happen live, toggle **Auto-Follow ON or OFF** at will, see which agent is editing what, steer or cancel an active AI turn immediately with clean artifact cleanup, jump directly from terminal links to the exact canvas node, and point/spotlight/comment back at the AI.
22. **Consistent history, non-destructive exploration & clean comparison:**
    - Every committed edit—whether from human canvas drag, Studio chat, Live Design Bar, MCP write, or direct disk edit—lands cleanly in one unified project history.
    - Exploratory variations, multi-take generations, and Live Design Bar drafts can be previewed (including structural layout changes, not just numeric dials), compared side-by-side or toggled cleanly against the committed baseline, and either saved atomically (with a blast-radius review when shared components change) or discarded cleanly with zero leftover visual artifacts.

### G. Trust, Isolation & Measurable Quality
23. **Strict identity, scope & origin boundaries:** Agent identity and permissions are always derived from the connection/auth boundary (never self-reported in arguments), scoped agents cannot escape into arbitrary code writes, multiple local projects/windows never cross-contaminate, and embedded surfaces enforce strict origin isolation.
24. **Empirical vibe-coding scorecard:** The repository continuously measures real end-to-end vibe-coding performance (tool-enabled multi-turn loops, first-try pass rate, visual/layout accuracy, token count, turn count, wall-clock latency, Day-2 edits, real app compilation, and mixed-media rendering) rather than synthetic single-shot text heuristics.

---

## 3. End-to-End User Flows

### Flow 1 — External Coding Agent Vibe-Coding a Real App (Minute 0 → Production)
1. **Setup:** Developer creates a new app (or opens an existing React/Vite or multi-target repo) and opens Claude Code, Cursor, Codex, or Antigravity. The agent immediately sees the compact project brief, design tokens, and a lean toolset with zero manual setup.
2. **0→1 Creation:** Developer asks: *"Build a billing dashboard with a sidebar, invoice table, and upgrade modal, dark mode, responsive."*
   - Agent pulls compact context (1 call), drops in canonical starter primitives where helpful (e.g., modal/tabs), authors the UI screens and interactive React state/data wiring (or fans out parallel slices into Studio if open).
   - Every `.pc` edit automatically triggers fast verification & canonical auto-fixing (~15–75ms).
3. **Visual Self-Check:** Agent runs visual verification (seeing rendered desktop/dark/mobile tiles + overflow/contrast/touch telemetry—works whether Studio is open or headless), runs deterministic layout heal if any mobile/RTL/overflow glitch appears, and inspects the final screenshot before reporting done.
4. **Live Polish & Ship:** Developer opens the running app in the browser, tweaks a card in Studio or clicks an element in the Live Design Bar, and runs the production build (`vite build` / Swift / Compose). Everything compiles and typechecks on the first try with zero manual build scripts.
5. **Recovery — Syntax or Contract Mistake:** Agent writes a mistyped token, invalid prop, or breaks a sibling caller. Verification immediately returns the exact error span, affected sibling caller, and a machine-applicable fix—resolving in 1 deterministic pass instead of 3–4 blind LLM turns.

### Flow 2 — Instant Vibe-Coding Directly Inside Dotwork Studio
1. **Greenfield:** Human opens Studio and prompts: *"Design a 3-screen minimalist weather app with an animated radar shader."*
   - Within <1s, themed ghost artboards appear in non-overlapping positions; parallel workers stream real rendered slices at smooth frame rates without blocking on unnecessary screenshots.
   - The AI recognizes the installed shader/mixed-media engine, creates the sibling shader surface + mounts it into the weather screen atomically in one turn, and frames the result cleanly.
2. **Brownfield Spatial Edit:** Human clicks a specific nested metric pill, draws a quick circle doodle around it, and types: *"Make this punchier with a subtle liquid-glass sheen and animate on hover."*
   - Studio sends the exact nested element identity, file, component, and doodle-composited screenshot.
   - The AI edits only that targeted node/component (never triggering a full-screen rewrite), preserves every sibling artboard and human-locked property, and replies on the pin without auto-resolving it until the human approves.
3. **Recovery — Mid-Turn Steer & Cancel:** Halfway through a multi-screen generation, the human says *"actually switch to warm paper light mode"* or hits **Stop**. Steering redirects the active turn immediately; hitting Stop cancels cleanly within milliseconds and removes all ghost placeholders without corrupting committed artboards.

### Flow 3 — Live Design Bar Inside a Running Real Application
1. **Attach:** Developer runs their normal React/Vite app (even a plain React app with zero `.pc` files yet). The dev-only Live Design Bar floats unobtrusively in the corner, auto-attached to the workspace session.
2. **Pin & Prompt:** Developer opens a dropdown/modal in their live app, activates target mode (without closing the open modal), clicks the target element (`.pc` *or* `.tsx`), and speaks or types: *"Tighten padding here and give the CTA stronger contrast."*
3. **Live Preview Without Dirtying Git:** Instant transient styling feedback applies in <5ms, followed by a clean virtual-module HMR update (clearing the transient override cleanly as soon as HMR settles) while the open modal/form state stays intact. The edit lives in an isolated draft take—git status stays completely clean.
4. **Inspect, Compare & Commit:** The submitted pin stays visibly anchored with the AI's reply and status. Developer toggles **Compare** (committed vs. draft), checks any shared-component blast radius if multiple screens are affected, and clicks **Save** (atomic commit to disk + unified history) or **Discard** (instant clean revert).
5. **Recovery — External Agent Handoff:** If no built-in API key is configured (or the user selects their external coding agent), the pin immediately reaches the connected coding agent with exact file/line/AST coordinates and an element screenshot, and the bar shows live progress and the agent's reply as edits stage into the draft.

### Flow 4 — Embedded / Remote Host Without Local Disk (Mothership / `.dotproj` / Cloud Sandbox)
1. **Context Forwarding:** Human views Dotwork Studio embedded inside a host workspace (e.g., Mothership) and selects an element or drops a comment pin.
   - The embedded Studio forwards complete target context (session, file, AST node ID, component name, active doodles, and preview snapshot) to the host orchestrator—never just an opaque ID.
2. **Remote Authoring & Verification:** The remote/sandboxed agent has zero local filesystem tools. Using the exact same unified capabilities over the network, it inspects the outline, commits edits or parallel slices into session memory (persisted to the workspace archive/history), verifies candidate visuals, and points the human's camera at the updated node.
3. **Recovery — Disconnect / Reconnect & Scope Limit:** If the network drops mid-session, the agent resumes cleanly from the last synced revision without duplicating messages or corrupting state. If the agent is scoped as a comment-only or UI-only collaborator, attempts to execute arbitrary host code or access files outside its workspace fail closed cleanly.

### Flow 5 — Day-90 Multi-Target (Web + iOS + Android) Brownfield Evolution
1. **Shared Change:** On a mature multi-target app with shared contracts and tokens, developer asks the AI to add a new `footer` slot and a `compact` variant to a shared `Card` component across Web, SwiftUI, and Compose.
2. **Cross-Target Verification:** The AI updates the contract and all three target implementations. Verification checks all three targets together (contract parity, portable icons, native 44pt/48dp touch targets, accessibility labels, and real multi-slot lowering) and catches any drift before the AI finishes.
3. **Cross-Boundary Rename:** Developer asks to rename `confirmBtn` → `primaryAction`. The AI runs an atomic cross-file UI refactor and receives the exact list of impacted `.tsx`/`.swift`/`.kt` host call sites so it updates both sides cleanly in one turn.

---

## 4. Adversarial & Edge Scenarios

Every proposed design MUST explicitly survive these 12 stress cases:

1. **Three-Way Simultaneous Co-Editing (Human Drag + External Disk Edit + Parallel AI Workers):**
   - Human drags a card's position/padding in Studio (uncommitted or just-saved) while Claude Code reads and edits the same `.pc` file on disk *and* a parallel generation worker finishes a sibling component in the same file.
   - *Failure mode to prevent:* Raw disk write doing a 2-way diff against Studio memory and silently erasing the human's drag, or parallel workers clobbering each other's imports/components and wiping undo stacks.
2. **Candidate Visual Verification Without Pre-Commit Mutation:**
   - An AI drafts a candidate change and calls verify with visual capture *before* committing it to the live session.
   - *Failure mode to prevent:* Returning a screenshot of the old, pre-edit canvas (giving the AI a false visual "looks great!"), or mutating the human's live canvas just to take a test screenshot.
3. **Connected Idle Agent + Expired Presence TTL Split-Brain:**
   - An external HTTP MCP agent made one tool call 5 minutes ago, went idle, and its presence expired (or stayed stale). Human types in Studio Chat.
   - *Failure mode to prevent:* Either Studio Chat goes permanently mute waiting for an idle external agent, *or* Studio stops posting the human's message to the shared room so the external agent can never see it.
4. **Wake-Up Across Heterogeneous Agent Hosts:**
   - Human pins an element in Studio or Live Design Bar while connected to (a) Claude Code with bidirectional channels, (b) Cursor/Codex/Antigravity without unsolicited turn wake-up, (c) Mothership embedded host, or (d) no external agent at all.
   - *Failure mode to prevent:* Relying solely on a transport push that 80% of MCP hosts ignore while idle, or colliding a 30s long-poll with a 30s HTTP socket timeout.
5. **Massive Real-World Token & Component Scale:**
   - Workspace has a 3,800-line multi-theme token file, 80 components, 12 custom engines, and large media exports (MP4/PNG).
   - *Failure mode to prevent:* Context window blown up by raw token files, 90-tool schemas (~16k+ tokens/turn), full session snapshot dumps on every mutation, or 500k-token base64 media strings injected into JSON text.
6. **Stale Pre-Edit Read & Broken Pin Anchors:**
   - Human drops a pin on a deeply nested button inside an instantiated component; an AI then inserts a new token or element above it, shifting line numbers and positional IDs.
   - *Failure mode to prevent:* Pin losing its target element/file metadata on creation, silently jumping to the wrong sibling after an edit, or silently pretending an orphaned anchor is still attached.
7. **Live Design Bar on a Plain React/Vite Repo (Zero `.pc` Files) & Open Transient Overlays:**
   - Developer installs the Vite plugin in an ordinary React repo, opens a Radix/HeadlessUI modal or dropdown, pins an element, and submits an edit.
   - *Failure mode to prevent:* Session failing to open due to missing `project.json`, server refusing to edit host `.tsx` files on disk, clicking the bar closing the modal, or transient flight CSS remaining stuck permanently after Vite HMR settles.
8. **Native Multi-Slot & React Controller Type Divergence:**
   - Component declares `slot header`, `slot body`, `slot footer` on SwiftUI/Compose, or wraps an interactive primitive with `script(target: "react")`.
   - *Failure mode to prevent:* Native targets silently duplicating `content()` into every slot, or React `.d.ts` stripping controller props (`onOpenChange`, `onConfirm`) and breaking `tsc`.
9. **Mixed-Media Failure Modes ("Silent Black Canvas" & Platform Mismatch):**
   - AI writes a WebGL/GLSL shader with a mismatched uniform name (`u_form` vs `uForm`), a frozen `uTime`, an opaque overlay blocking text, or mounts a web-only custom engine inside an iOS SwiftUI screen.
   - *Failure mode to prevent:* Readback error silently returning `ok`, static single-timestamp capture missing frozen animations, or web-only engines being advertised to native targets.
10. **Headless / Closed-Studio Verification & Fast-Model Slips:**
    - Agent runs in a terminal, CI job, or cloud container with no Studio browser tab open, using a fast model (`flash`/`haiku`) that emits occasional syntax slips (`export`, `className=`, kebab CSS inside `style`, multiline `Tag(a="b")`).
    - *Failure mode to prevent:* Visual verification failing completely because no browser tab is attached; pre-pass normalizer corrupting hyphenated SVG attributes (`stroke-width`) or token keys outside `style { ... }` blocks; or hitting a 4-second timeout waiting for frame capture on a host that does not support it.
11. **Multi-Window, Multi-Project & Untrusted-Agent Isolation:**
    - Two Dotwork projects and two Studio windows are open on localhost simultaneously; a scoped external agent or untrusted comment attempts to steer the wrong window, spoof `actorId`, read secrets across loopback ports, or write arbitrary executable scripts.
    - *Failure mode to prevent:* Cross-window camera hijacking, cross-port loopback origin bypass, self-reported `actorId` spoofing, or a scoped UI agent bypassing policy via a secondary workspace write endpoint.
12. **Stalled Loops, Unchecked Claims & Reward Hacking in Evals:**
    - An agent gets stuck retrying the same failing edit 4 times, reports "looks fixed" without re-running verification, or passes a benchmark using broken JSX/Tailwind that was never compiled.
    - *Failure mode to prevent:* Unbounded retry loops, stale green verification receipts after subsequent edits, or asymmetric uncompiled benchmark grading.

---

## 5. Behavioral Quirks & Non-Negotiable Invariants

1. **Single Source of Truth & One Consistent History:** Whether an edit arrives from human canvas manipulation, Studio chat, Live Design Bar, MCP session writes, or external disk writes, it converges through one reconciliation and history model—preserving human work on ties and never creating shadow diverging worlds.
2. **Never Lose Uncommitted Human Work:** An AI edit (including a raw disk save) must never silently overwrite an active human drag, locked dial, or concurrent edit on a disjoint node/property; exact same-property collisions default to preserving the human's edit while surfacing a clear conflict.
3. **Never Claim Visual Verification on Stale Pixels:** Any visual output returned by verification MUST reflect the exact candidate code being verified (never a cached pre-edit frame), and if rendering is unavailable it must fail/report honestly rather than silently reporting `passed`.
4. **Never Block Fast Edits on Unneeded Vision or Dead Captures:** Pure declarative edits with no doodles or explicit visual request must never pay multi-second screenshot timeouts or unnecessary vision token costs; hosts that do not support multi-frame capture must resolve immediately rather than stalling until timeout.
5. **Zero Silent Message Drops & Zero Silent Auto-Resolve:** A human prompt or pin must visibly show who is handling it and persist reliably; an AI reply on a comment thread never auto-resolves the thread without human confirmation.
6. **Stable, Lean Capability Surface (KV-Cache & Compliance Hygiene):** The default coding-agent capability list must stay small, strictly typed, and invariant mid-turn (never mutating tool definitions mid-turn, never leaking dead commands, and capping large responses via references/slices rather than megabyte base64 blobs).
7. **Self-Remediating Feedback Over Prose:** Every compiler error, lint rule, schema validation error, and architectural wall returns concise, exact, repo-idiomatic recovery instructions (and machine-applicable patches wherever deterministic)—never forcing the LLM to guess syntax or schema shapes.
8. **Zero HTML Leakage Into Universal Layers:** `.pc` remains the single universal source of truth across all targets; accelerated HTML+Tailwind input stays strictly isolated to web-layout projection/import with proven zero-attrition preservation of all `.pc`-only constructs.
9. **Zero Toy-to-Prod Cliffs:** Every official starter primitive, import convention, dev-server overlay, and multi-slot layout must work identically in development preview AND production builds (`vite build`, `tsc`, Swift 6, Kotlin/Compose).
10. **Human Always Keeps Agency Over Camera, Drafts & Interrupts:** Auto-Follow is explicitly toggleable ON and OFF by the human; Stop cancels immediately and cleans up transient ghosts; Live Design Bar leaves git untouched until Save and clears all transient CSS cleanly on HMR or Discard.
11. **Transport-Derived Identity & Fail-Closed Security:** Actor identity and tool permissions come strictly from the authenticated transport boundary—never from tool arguments—using a single capability allowlist enforced uniformly across every write path.
12. **Prove Every Cut With Real End-to-End Benchmarks:** No seam is declared faster or more accurate based on intuition or single-shot regexes; every major authoring and tool-loop claim is gated by real compiled, visually rendered, tool-in-the-loop measurements (pass rate, visual score, tokens, turns, latency).
