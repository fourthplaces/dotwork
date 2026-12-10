# Design Homework — Mixed-Media & AI-Authored Paperclip Renderers ("Paperclip Provides the Bones, AI Fills in the Rest")

> **Status:** Design Homework — Approved.
> **Architecture Spec:** [mixed-media-ai-renderers-architecture.md](./mixed-media-ai-renderers-architecture.md)
> **Builds On:** [paperclip-agentic-ui-homework.md](./paperclip-agentic-ui-homework.md) (T62 — Agentic Paperclip Fundamentals).
> **Core Question:** If Paperclip provides the structural bones (layout, slots, tokens, variants, states, live tuning) and AI fills in the rest (WebGL/WebGPU shaders, physics, painterly or procedural styles, bespoke interactions), **what makes creating, composing, verifying, and shipping radically original mixed-media UIs effortless for both coding agents and humans—whether inside an existing app repo or Dotwork Studio?**

---

## 1. Problem & Non-Goals

### The Real User & AI Job
Today's UI tools lock creators into a single visual world:
- Standard HTML/CSS/native frameworks give you layout, real typography, forms, accessibility, and app ergonomics—but keep every app looking like variations of the same rounded rectangles.
- Creative coding tools (raw WebGL/WebGPU, game engines, standalone canvases) let you invent completely original visual languages—but trap you in an isolated canvas silo where layout, real text, accessibility, theme tokens, reusable component composition, and live visual sculpting disappear.

Meanwhile, frontier AI coding agents can now write astonishing shaders, physics simulations, and experimental visual effects in seconds—yet when told to "build something wild using whatever you want," those creations almost always stall out as disposable one-off demos:
1. **No structural bones:** Hardcoded magic numbers, fragile layout hacks, and tangled glue code collapse after 10–15 iterations.
2. **No interactive sculpting:** Tuning a wild aesthetic from "gimmick" to "tactile, iconic UI" requires scrubbing timing, color, viscosity, and hover response live—not re-prompting an AI twenty times to nudge a float.
3. **Siloed canvas islands:** Even inside Dotwork today, custom web engines are effectively isolated 2D-locked leaf rectangles rather than true mixed-media renderers that can use unconstrained WebGL2/WebGPU/DOM, wrap real interactive UI children, react to live UI state, and drop seamlessly into a real application.
4. **Blind headless iteration:** A coding agent working in a terminal or IDE without Studio open can easily write a shader or custom renderer that compiles cleanly yet renders solid black, clips text, steals clicks, or exhausts browser GPU contexts—and has no fast, built-in way to *see* and verify what it actually drew.

**The goal ("an 11"):** Make Dotwork + Paperclip the easiest, highest-ceiling platform on earth for an AI agent and human creator to invent a completely new visual/interactive medium, wrap real application UI inside it, sculpt its feel live, and ship it straight into a real app—with zero boilerplate and zero silos.

### Explicit Non-Goals (v1)
- **Not requiring strict native Metal parity for every experimental web renderer on day 1:** Web-first creative freedom (raw WebGL2, WebGPU, shaders, hybrid DOM+GPU, browser APIs) comes first. Native Apple Metal / cross-platform portability is an explicit, well-guided upgrade lane—not a gatekeeper that blocks wild web exploration.
- **Not inventing a new shader or physics language inside `.pc`:** Paperclip owns the *bones* (structure, tokens, slots, variants, props, transitions, bindings). Shaders, rendering math, and custom procedural drawing belong in real code where AIs are already fluent.
- **Not replacing standard HTML/native UI where standard UI is already right:** Mixed-media renderers must *co-exist and blend* with ordinary crisp text, forms, tables, and platform controls—not force an entire app to re-implement text editing on a canvas.
- **Not solving whole-app renderer-swapping (automatic custom rendering of every semantic primitive with zero per-component wiring) in v1:** v1 nails **mixed-media wrappers & custom renderers** that compose cleanly into reusable component libraries (a button, card, panel, slider, stage, or chrome family); whole-UI theme-renderer swapping builds on that foundation in a later phase.
- **Not requiring Dotwork Studio to be open for an AI or developer to author, verify, or ship:** Studio must feel magical when opened for live sculpting, but an existing React/Vite/Next (or SwiftUI) repo + terminal/IDE agent must work end-to-end headless.

---

## 2. Required User (AI Agent & Human) Affordances

### Family A — Unconstrained Creative Mediums ("Zero Ceiling for the Renderer")
1. **Freedom to choose the rendering medium per custom renderer:**
   - An AI or developer authoring a custom renderer can freely choose to draw with **WebGL2**, **WebGPU**, **2D Canvas**, **raw/hybrid DOM + CSS/SVG**, or **combined GPU + DOM layers**—without the host silently hijacking or locking the canvas context beforehand.
   - Standard browser APIs and web libraries (e.g., shader math, noise, physics, 3D scene helpers, audio/media inputs) work naturally inside a web-first custom renderer.
2. **Optional, transparent upgrade path to portable native GPU:**
   - Authors can explicitly mark or check a renderer for native cross-platform portability (WebGPU + WebGL2 + Apple Metal with zero WebView).
   - When checked, the system clearly reports which capabilities are portable vs. web-only, rather than forcing strict native constraints on exploratory web prototypes.
3. **Zero-ceremony live parameter exposure:**
   - Any knob the author or AI wants to tune (colors, speeds, turbulence, glow, distortion, spring stiffness, mode enums) can be declared once and immediately becomes:
     - a typed prop on the Paperclip component,
     - a bindable target for shared design tokens and theme variants,
     - a live control in Dotwork Studio's Inspector (sliders, color pickers, segmented pills), and
     - a documented, inspectable parameter for AI agents.

### Family B — True Mixed-Media Composition ("Renderers That Wrap & Inhabit Real UI")
4. **Wrapping real interactive UI children inside a custom renderer:**
   - A `.pc` component backed by a custom renderer can accept real child UI content (text, icons, buttons, inputs, nested `.pc` components, slots) instead of being restricted to an empty leaf rectangle.
   - The custom renderer can visually render **behind**, **around** (bleeding outside or framing edges), and **in front of** (lighting, refraction, ink, sheen, particles, masks) those real children.
5. **Live awareness of wrapped UI geometry and interaction state:**
   - Without brittle manual DOM querying, a custom renderer can observe:
     - its own size, pixel ratio, visibility, and scroll position,
     - the live bounding rectangles of named child elements / slots inside it (staying accurate across resizes, font loads, and dynamic content changes),
     - live interaction state on the component and its wrapped UI (pointer position & velocity, hover, active/press, focus, disabled, open/selected variants), and
     - resolved live design tokens (so switching Light / Dark / Ember theme instantly updates shader colors and materials too).
6. **First-class two-way reactive bridge between App/UI bones and Custom Renderers:**
   - App code and `.pc` bones can drive custom renderers continuously (scroll progress, audio level, hover intensity, selection index, loading progress, arbitrary app state) without ad-hoc global window events.
   - Custom renderers can emit semantic events and state changes back out to the host app and sibling components (e.g., a physics dial emitting a snapped value, a liquid button signaling release completion, a spatial canvas reporting selection).
7. **Natural multi-renderer layering & co-existence:**
   - Multiple distinct custom renderers (e.g., a WebGPU atmospheric backdrop, a painterly avatar, and a tactile WebGL2 button strip) can live in the same `.pc` screen, share one token file, and blend cleanly without fighting over pointer events, focus, or scroll gestures.

### Family C — Effortless AI Pick-Up ("Turn-1 Success, Self-Healing Visual Verification")
8. **Tiny, zero-hunt creative onboarding for any coding agent:**
   - An AI dropped into a repo with zero prior Paperclip familiarity can learn how to build a custom mixed-media renderer, wrap UI in it, and mount it into the host app from a single compact briefing—never needing to hunt through dozens of internal docs or burn huge context windows.
9. **One-step scaffolding from idea to running renderer:**
   - A single command or tool call scaffolds a working custom renderer + `.pc` wrapper component wired cleanly into the project's existing tokens and host app, choosing the right medium (e.g., WebGL2, WebGPU, 2D, hybrid DOM, or portable-GPU).
10. **Headless visual & behavioral verification ("AI can actually see what it drew"):**
    - A headless coding agent (with no Studio open) can run a single verification command that:
      - validates `.pc` bones, schema, TypeScript/JS, and shader compilation (reporting exact shader source line numbers on compile errors),
      - mounts and renders the real component (including wrapped HTML children and custom WebGL/WebGPU layers) in a real rendering environment,
      - captures visual snapshots at specific timestamps and interaction states (e.g., idle, hover, pressed, dark/light theme, narrow/wide viewport), and
      - automatically flags silent failure signals (runtime exceptions, uncaught console errors, WebGL/WebGPU validation errors, blank/solid-transparent/NaN frames, or wrapped children clipped/invisible).
11. **Actionable, 1-turn error diagnostics:**
    - Every failure—whether a `.pc` syntax slip, a mismatched prop/token, a GLSL/WGSL compile error, a runtime throw inside `render`, or a missing host mount—returns exact file, line, column, human-readable cause, and a concrete fix hint.
12. **Safe experimentation & non-destructive iteration:**
    - An AI can try radical visual variations (e.g., three competing custom renderers for the same `.pc` component bones) without corrupting the user's app or losing the working baseline, making side-by-side comparison and rollback effortless.

### Family D — Live Interactive Sculpting & Zero-Boilerplate App Shipping
13. **Drop straight into a real app like any normal component:**
    - Inside an existing React/Vite/Next (or SwiftUI) application, a developer or AI imports the `.pc` component directly and passes normal props, event handlers, and children—with zero manual canvas wiring, zero manual runtime bootstrapping, and normal hot module reload during app development.
14. **Optional live sculpting in Dotwork Studio on the exact same files:**
    - At any moment, the human can open the project in Dotwork Studio to visually inspect the mixed-media component, scrub animation time, toggle variants (`hover`, `press`, `dark`), drag exposed renderer knobs with live sliders, tweak `.pc` layout/tokens directly on canvas, and save back to the exact same source files the app imports.
15. **Clean separation between editing and playing:**
    - In Studio's Design mode, the human can select, inspect, resize, and edit text/layout inside a mixed-media wrapper without fighting physics animations, pointer-tracking shaders, or click handlers.
    - In Preview mode (and in the shipped host app), full interactive shaders, physics, pointer velocity, keyboard navigation, and app handlers come alive at full frame rate.
16. **Fault isolation that never crashes the app or Studio:**
    - A broken edit to a custom renderer shows an inline, legible diagnostic card on that component (with exact error location and a one-click AI fix path in Studio), while the rest of the screen, Studio controls, and wrapped fallback UI remain intact.
    - Saving a fix hot-reloads the renderer immediately while preserving live tuning state whenever compatible.

### Family E — Composing a Personal Visual Language ("Toward Style-as-a-Renderer")
17. **Reusable renderer families across an app:**
    - An author can package a cohesive aesthetic (e.g., "wet ink," "frosted refraction," "analog phosphor") as a small set of `.pc` wrapper components backed by shared renderer logic and shared tokens, so dropping `<InkButton>`, `<InkCard>`, `<InkPanel>` into an app gives the entire experience a unified, unmistakable custom medium while keeping app code completely ordinary and semantic.

---

## 3. End-to-End User Flows

### Flow 1 — Headless AI in an Existing React/Vite App Invents a Crazy Mixed-Media Component
1. **Entry:** User opens an existing React + Vite app in Cursor / Claude Code / Antigravity and prompts: *"Make our primary CTA button and pricing card feel like liquid mercury glass using WebGL2 refraction around the real text and icons, reacting to cursor velocity and our light/dark tokens."*
2. **Orient (Turn 1):** Agent reads the compact project briefing (or runs one init/orient step). In one shot it sees the repo's existing tokens, how `.pc` components wrap custom renderers, and how to scaffold + verify a WebGL2 mixed-media renderer.
3. **Create (Turn 1–2):** Agent scaffolds a custom WebGL2 wrapper renderer + `.pc` bones (`LiquidCard`, `LiquidButton`) declaring slots for real HTML children, token bindings, variants (`hover`, `press`, `dark`), and tunable knobs (`refraction`, `viscosity`, `specular`, `edgeGlow`).
4. **Verify Headless (Turn 2):** Agent runs one verify command. It validates `.pc` + TypeScript + shader compilation, renders the component with real sample children across `idle`, `hover`, `press`, and `dark` states, checks for console/WebGL errors and non-blank pixels, and produces inspectable frames.
5. **Self-Heal (if needed):** Suppose the fragment shader had a GLSL typo on line 42 or rendered fully opaque and covered the button label. The verify output pinpoints the exact shader line (or the agent sees the obscured text in the captured frame), fixes it in 1 turn, and re-verifies green.
6. **Blend into Real App:** Agent imports `LiquidCard` and `LiquidButton` directly in the React app's JSX, passing real children, `onClick` handlers, and dynamic app data. Hot reload updates the running app immediately; keyboard focus, Tab navigation, and screen-reader labels work natively.

### Flow 2 — Human Opens Dotwork Studio to Sculpt the Feel Live
1. **Entry:** The component works in the React app, but the human feels the refraction is too harsh and the hover spring is too stiff. They open Dotwork Studio against the same repo.
2. **Design & Inspect:** Studio renders the exact `LiquidCard` and `LiquidButton` live. Selecting `LiquidButton` immediately reveals the AI-declared knobs (`refraction`, `viscosity`, `specular`, `edgeGlow`) as smooth sliders alongside normal `.pc` padding, typography, and token controls.
3. **Interactive Sculpting:** The human switches to Preview mode (or scrubs time/hover state), sweeps their mouse across the button, adjusts `viscosity` and `edgeGlow` live until the physical feel clicks, and flips the `dark` variant to confirm contrast on both themes.
4. **Zero-Drift Write-Back:** Every tweak writes cleanly back to the canonical `.pc` file (and tokens). Switching back to the running React app shows the exact refined look immediately—no export step, no copy-paste.

### Flow 3 — Recovery from a Broken Shader, Runtime Crash, or Silent Black Frame
- **Headless Agent Path:** Agent edits shader math and introduces a division by zero (`NaN` pixels) or a WebGL compile error. Running verify immediately reports either the exact shader compile error with source snippet, or flags a blank/corrupted frame + saves the captured screenshot so the agent diagnoses and fixes it in 1 turn.
- **Studio Path:** Human or AI saves a broken `engine.ts` while Studio is open. Studio does **not** crash or freeze; the affected component renders an inline fault banner with `file:line:col` and error message (keeping the wrapped HTML readable or accessible), preserves previous valid state snapshot, and seamlessly recovers on the next valid save.
- **Shipped App Path:** If a user's browser loses WebGL context or lacks WebGPU support at runtime, the mixed-media wrapper degrades cleanly to its styled HTML/CSS fallback surface so the button/card remains 100% legible and clickable.

### Flow 4 — Composing Multiple Mixed-Media Renderers in One Screen
1. A screen composes three distinct mediums in one `.pc` file: an ambient WebGPU atmospheric background, a custom physics-driven data visualization panel, and a row of WebGL2 interactive mixed-media cards containing real HTML text, badges, and buttons.
2. All three read from the same `tokens.pc`. Switching the document's theme variant updates CSS colors and all three GPU renderers in the same frame.
3. Hovering a button inside a card updates both the button's local shader response and (via reactive signals) ripples the ambient background behind it—while scrolling the page, clicking buttons, and selecting text all behave normally.

### Flow 5 — Promoting a Web-First Experimental Renderer to Native Apple Metal
1. A web-first WebGL/shader surface proves so iconic that the team wants it running natively inside their iOS SwiftUI app with zero WebView.
2. The author or AI runs a portability check on the renderer.
3. The tool lists every concrete blocker (e.g., *"Uses DOM text measurement inside frame loop"*, *"Uses WebGL2 compute workaround / unsupported extension"*, *"No portable WGSL pass manifest"*), guiding the AI step-by-step to convert the visual core to the portable-GPU profile while keeping the exact same `.pc` component contract and tokens.
4. Once green, the SwiftUI app mounts the component natively on Apple Metal with pixel-verified parity.

### Flow 6 — Concurrent Human & AI Iteration
1. Human has the component open in Dotwork Studio while an external AI agent refines the shader and adds a new `rippleIntensity` knob in the terminal.
2. When the agent saves, Studio hot-reloads the renderer without losing the human's current viewport, active variant, or compatible simulation state, and the new `rippleIntensity` slider appears live in the Inspector.
3. If the human also tweaked a `.pc` layout prop in Studio moments earlier, neither edit silently overwrites the other; conflicts surface clearly rather than vanishing.

---

## 4. Adversarial & Edge Scenarios

1. **The 20-Buttons-on-One-Page GPU Exhaustion Trap:**
   - An app renders a pricing table or dashboard with 25 `<LiquidButton>` and `<LiquidCard>` instances on one screen. Browsers strictly cap active WebGL contexts (often 8–16 per tab) and silently evict older contexts, turning earlier buttons blank or crashing the tab.
   - **Requirement:** Authors and AIs must be able to drop 25+ instances of a GPU-backed mixed-media component onto a page without blowing browser context limits or melting the laptop—whether by transparently sharing GPU resources or prioritizing/pooling visible surfaces.
2. **Pointer, Focus, & Accessibility Hijacking:**
   - A custom renderer places an effect layer *over* wrapped HTML (for specular sheen, refraction, or ink bleed), accidentally blocking clicks, swallowing scroll wheels, hiding keyboard focus rings, or preventing text selection and screen-reader traversal.
   - Conversely, a renderer that needs pointer coordinates over a button must still receive pointer movement/hover/press signals even when the real HTML `<button>` sits above it and handles clicks.
3. **Dynamic Child Reflow & Layout Drift:**
   - Wrapped HTML content changes size asynchronously: web fonts finish loading, localization doubles button text length, an accordion expands inside a custom-rendered card, or the user resizes the browser window.
   - If the custom renderer caches stale dimensions or child rects, borders/glows/masks misalign visibly or clip the content.
4. **The "Silent Black / Transparent / Stretched Canvas" AI Failure Mode:**
   - One of the most common failure modes when AIs write WebGL/WebGPU code: zero TypeScript errors, zero runtime throws, yet the canvas draws completely black, completely transparent, upside-down, blurry (missing DPR scaling), or stretched to the wrong aspect ratio.
   - Without automated visual/pixel sanity checks and frame capture in the headless verify loop, the AI confidently declares "Done!" on a visually broken component.
5. **Runaway Infinite Loop or 1-FPS Shader Freeze:**
   - An AI writes an accidental `while (true)` in simulation setup, allocates massive GPU buffers every frame, or writes an overly heavy raymarch loop that locks the main thread.
   - Must never permanently brick Studio, hang headless verification indefinitely (strict timeouts + clear diagnostics), or leak memory across repeated hot reloads.
6. **SSR, Hydration, & Headless Test Environments (Next.js / Remix / Vitest):**
   - A React/Next.js app imports a mixed-media `.pc` component during server-side rendering or in a unit test where `window`, `HTMLCanvasElement`, WebGL2, and WebGPU do not exist.
   - Rendering must never throw on the server, must produce valid semantic HTML for wrapped children immediately (zero flash of missing text), and must hydrate the custom renderer cleanly on the client without React hydration mismatch errors.
7. **Reduced Motion, No-WebGPU, Low-Power, & Mid-Session Context Loss:**
   - A user has `prefers-reduced-motion: reduce` enabled, opens the app on a browser without WebGPU, or their OS sleeps and triggers `webglcontextlost`.
   - The component must respect reduced motion (static/calm presentation), never crash when WebGPU is absent, automatically recover when a GPU context is restored, and always keep the underlying UI usable.
8. **Hot-Reload Leak Accumulation Over Long AI Sessions:**
   - An AI iterates on a custom renderer 40 times in 15 minutes. If previous instances leave behind GPU textures/programs, timers, resize observers, or global event listeners, browser memory climbs until the tab crashes.
   - Every reload must guarantee complete teardown of the prior instance before activating the next.
9. **Nested Mixed-Media Wrappers & CSS Transforms / Overflow Clipping:**
   - A `<LiquidButton>` lives inside a `<PaperCard>` which lives inside a scrollable drawer with `overflow: auto`, `border-radius`, or CSS scale/zoom (like Studio's own infinite canvas!).
   - Visual bleed effects, pointer coordinates, hit-testing, and child rect measurements must remain accurate under nested scroll containers, clipping masks, and Studio canvas zoom/pan.
10. **Token & Variant Desync Across Worlds:**
    - Switching from Light to Dark theme (or changing a CSS custom property at runtime in the host app) updates the HTML text color to dark-on-light, while the custom WebGL background stays stuck on dark—rendering text unreadable.
    - Theme/token updates must propagate reliably and synchronously across both DOM and custom renderers.
11. **AI Fighting Over-Strict Schema Ceremony During Exploration:**
    - If an AI wants to try a quick wild idea and has to manually synchronize 5 boilerplate files (schema, TypeScript types, `.pc` declarations, React wrapper, bundler config) before seeing a single pixel, it will abandon Paperclip and just dump raw React + `<canvas>`.
    - The minimum viable path from idea to visible running mixed-media component must stay tiny and self-consistent.

---

## 5. Behavioral Quirks & Invariants ("Must Never Happen")

1. **Invariant 1 — Real UI Semantics Are Sacred:**
   - Wrapping HTML/native UI inside a custom renderer must **never** turn real text into unselectable pixels, break keyboard Tab order, hide `:focus-visible`, or hide content from screen readers—unless the author explicitly opts into a pure non-semantic canvas scene.
2. **Invariant 2 — Zero Silent Visual Failures for Headless AIs:**
   - Headless verification must **never** report "all checks passed" when a renderer threw at runtime, failed shader compilation, timed out, or produced an unintended blank/empty frame.
3. **Invariant 3 — Single Source of Truth (Zero Export-Copy Drift):**
   - Editing `.pc` bones, tokens, or renderer parameters in Studio, in an IDE, or via an AI agent must always modify the **exact same canonical files** that the host application runs—never a stale exported copy that silently diverges.
4. **Invariant 4 — Predictable Editability vs. Full-Fidelity Play:**
   - In Studio Design mode, clicking wrapped text or child elements must **always** select and edit the bones predictably without the custom renderer hijacking pointer clicks or drifting targets away under the cursor. In Preview mode and the shipped app, full interactive fidelity runs unimpeded.
5. **Invariant 5 — Bounded Resource & Lifecycle Hygiene:**
   - Rendering many instances of a custom-rendered component on one page must **never** exhaust browser WebGL contexts or degrade into blank elements; off-screen instances must not burn CPU/GPU idle frames; repeated hot reloads must **never** leak listeners, animation loops, or GPU resources.
6. **Invariant 6 — Graceful Degradation Is Default, Not Optional:**
   - Server-side rendering, missing WebGPU/WebGL, GPU context loss, runtime renderer errors, and `prefers-reduced-motion` must **never** blank out or break the wrapped application UI. The bones always survive even if the exotic skin cannot run.
7. **Invariant 7 — Unconstrained First, Portable on Demand:**
   - Exploratory web-first custom renderers must **never** be blocked by native-Metal profile restrictions unless the author explicitly opts into native portability—at which point every incompatibility must be reported concretely and honestly.
8. **Invariant 8 — Zero Hidden Global Glue:**
   - Communication between host app state, `.pc` bones, and custom renderers must work cleanly per component instance—two instances of the same mixed-media component on one page must **never** accidentally cross-wire or clobber each other's state.
9. **Invariant 9 — Fast Feedback Budgets:**
   - Syntax/schema/type checks complete near-instantly so AIs don't stall; hot-reload in both app dev servers and Studio feels immediate; headless visual verification is fast enough to run routinely inside an AI's edit loop rather than only at the very end.
