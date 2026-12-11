# Design Homework — Unified Multi-Engine Exploration & Synthesis Pipeline

> **Status:** Design Homework — Ready for Checkpoint Review (**zero architecture, schemas, or implementation picks**).
> **Synthesizes:** Brushwork Doodle-to-Options Pipeline + **DW Mobile** (*Doodle → Wander → Tap & Speak*) + **DW Scrapbook** (*Split → Roll / Drift / Reference Pull → Taste Memory → Lock*) across **all Dotwork engines** (Brushwork, HTML/CSS UI, Shaders/Skins, Doodle-to-3D, and future custom engines).

---

## 1. Problem & Non-Goals

### The Real User Job
Creators use Dotwork across radically different creative mediums:
- Sketching a 5-second coastal doodle and turning it into a **living painted artwork** (Brushwork: interpreting the doodle, generating multiple illustrated studies, slicing foreground/subject/sky into depth layers, and applying painterly brushwork filters and motion).
- Dropping a reference photo, wireframe sketch, or rough prompt and exploring **interactive HTML & CSS interfaces** (AI + Taste Memory: proposing distinct visual directions, rolling subtle vs. wild variations, tuning reference pull, and locking a cohesive design language).
- Turning a rough silhouette and spin arrow into an **interactive 3D scene or turntable** (Doodle-to-3D: interpreting form, proposing N sculptural/material takes, converting into 3D volumes, and lighting/rigging).
- Exploring **procedural shaders, motion graphics, and custom community engines** with their own specialized stages.

Today, each of these experiences feels fragmented—either producing a single "take it or leave it" output with no way to explore variance, or forcing each surface (Desktop Studio vs. Mobile Mini Studio) and each engine (Brushwork vs. HTML vs. 3D) to invent its own ad-hoc workflow.

**The Core Goal — One Consistent Creative Loop, Infinite Engine-Specific Craft:**
Give creators **one universal, unmistakable creative exploration rhythm** that works identically whether they are on Desktop Studio or Mobile, and whether they are working in Brushwork, HTML/CSS, Shaders, or 3D—while letting every engine stay 100% faithful to its own unique craft stages behind the scenes:

1. **Seed:** Start from a freehand doodle (with optional motion cues), a reference image/mood, an existing screen/selection, a short voice/text note, or any combination.
2. **Fan Out (`N` Options):** Ask the engine (or AI working inside that engine) for **`N` distinct interpretations** (`3` by default, configurable—e.g., `2`, `3`, `4`, `6`—never hardcoded). Show real visual candidates quickly, with honest progressive enrichment for heavy engine stages.
3. **Roll & Steer:** Explore by eye instead of writing essays:
   - **Roll** again with a **Drift** dial (**Subtle ↔ Balanced ↔ Wild**).
   - Dial **Reference Pull** (**Hint ↔ Literal**) when working from a visual reference or doodle.
   - Switch **Scope** (**Whole piece** vs. **Selected region/element**).
   - Hit **Surprise me** (Desktop) or **Shuffle** (Mobile) to jump wider across interpretations or mediums.
4. **Drill In (Stage-Aware Branching):** Pick a favorite option to branch deeper (**More like this**):
   - Either **riff on the whole direction** (fresh variations inheriting that option's taste/vibe), **or**
   - **Lock the underlying subject/structure** (e.g., keep the chosen Brushwork illustration, HTML layout structure, or 3D form) and **vary only downstream engine craft** (different brushwork filters/textures, slice depth/motion, CSS typography/palette/warmth, lighting/materials).
5. **Polish & Commit:** Promote a winning variant to the live canvas, refine it with direct pointing/speaking/tweaking, optionally **Save to Taste** so future rolls remember what you loved, and keep/export the real living output.

### Confirmed Product Boundaries (v1)
- **Configurable Option Count (`N`):** Never assume 3 is fixed. Callers and users can ask for 1, 2, 3, 4, or more options depending on screen size (phone vs. desktop) and exploration mode.
- **Progressive Live Previews:** Multi-stage engines (like Brushwork or Doodle-to-3D) surface fast real-engine previews (or illustrated studies where needed) for all `N` options within seconds, and run heavy craft (deep layer slicing, 3D volume/rigging, deep polish) automatically when the user picks/drills into a candidate—or quietly in the background without ever rug-pulling an option the user is inspecting.
- **Stage-Aware Branching:** Every option remembers what stage it is at and what upstream ingredients produced it (the original doodle, the chosen illustration, the taste rules, the engine filters), so the user can step backward, branch wider at the root, or branch deeper *after* locking an intermediate artifact.
- **Hybrid Engine + Agent Execution:** The same exploration experience seamlessly supports engines driven by specialized visual steps (image generation, layer slicing, 3D conversion, procedural filters) **and** engines driven by conversational AI agents (such as HTML/CSS UI generation steered by Taste Memory)—without exposing that distinction as technical jargon.
- **Shared Core Across Surfaces:** Desktop Studio (side-by-side canvas fan-out + right chat rail + Taste Memory + Drift/Pull controls) and Mobile Mini Studio (touch doodle pad + swipeable option cards + Shuffle / More like this + Tap & Speak) are two ergonomic views over the exact same exploration tree and engine capabilities.

### Explicit Non-Goals (v1)
- **No node-graph / spaghetti pipeline editor for end users:** Users never wire boxes, arrows, JSON configs, or model endpoints together to run Brushwork, HTML, or 3D.
- **No one-size-fits-all flattened output:** Brushwork is not forced to look like HTML, and HTML is not forced to go through image-slicing. Engine-specific stages stay genuinely engine-specific.
- **No silent overwriting of committed work:** Rolling or exploring options must never destroy the user's current live screen or artwork until they explicitly pick/apply a winner.
- **No mandatory multi-step wizard forms before seeing art:** The user should be able to doodle and immediately see `N` real options without answering five setup questionnaires first.
- **No multiplayer simultaneous rolling on the same exploration branch (v1):** Shared project viewing and Taste Memory carry across teammates, but an active exploration tree belongs cleanly to the session/user driving it until a winner is promoted.

---

## 2. Required User Affordances

Every capability below is described strictly in user-visible terms.

### Family A — Universal Seeding & Engine Matching ("Start Naturally, Anywhere")
1. **Multi-Modal Creative Seed:**
   - Start an exploration run from any combination of: a freehand doodle (plus optional motion flicks/arrows), a dropped inspiration image, the current active screen/artwork (or a single selected region), active project Taste Memory, and an optional plain-language note or voice cue.
   - Zero required text prompt when a doodle or reference image is already present.
2. **Engine Selection & Invisible Craft Awareness:**
   - The user can either target a specific medium explicitly (e.g., *Brushwork*, *HTML UI*, *3D*, *Currents Shader*) or let the system recommend / fan out across fitting mediums (e.g., Mobile's cross-medium gallery).
   - Regardless of engine, the user sees clear human-readable craft progress (e.g., *"Interpreting sketch…"*, *"Painting 3 studies…"*, *"Slicing depth layers…"*, *"Drafting 3 UI layouts…"*, *"Sculpting 3D forms…"*), never opaque technical errors or blank spinners.
3. **Configurable Option Count (`N`):**
   - Sensible per-surface defaults (e.g., `3` side-by-side on Desktop Studio; `3–4` swipeable cards on Mobile), with a simple user-adjustable option count (e.g., `2`, `3`, `4`, `6`) or natural request (*"show me 5 takes"*).

### Family B — Viewing & Judging the Option Set ("Judge by Eye, Never by Prose")
4. **Side-by-Side / Swipeable Real Previews:**
   - All `N` generated options appear together as real, inspectable visual cards—fanned cleanly on the Desktop canvas or presented as swipeable full-height cards on Mobile—with crisp short human labels (*"1 · Misty Gouache"*, *"2 · Sunlit Woodblock"*, *"3 · Warm Ink Wash"* or *"1 · Cool Mist"*, *"2 · Warm Cedar"*, *"3 · Deep Dusk"*).
   - Whenever an option is a living medium (Brushwork motion, shader, interactive HTML UI, orbiting 3D model), the user sees and interacts with the **actual engine output**, not a misleading static mockup pretending to be live.
5. **Honest Progressive Readiness Indicators:**
   - Each option card communicates its craft state calmly and honestly:
     - *Drafting / Painting…* (subtle animated placeholder or live intermediate preview as soon as available)
     - *Quick preview live* (already viewable/animated via fast engine preview)
     - *Enhancing craft…* (subtle unobtrusive indicator while deeper slicing, 3D rigging, or multi-pass polish finishes)
     - *Ready* (full engine fidelity, ready to inspect, tweak, or promote)
   - If the user clicks into or begins interacting with a fast preview before its deeper pass finishes, the deeper pass is offered calmly (*"Richer sliced version ready · Compare"*) rather than silently swapping out what they are looking at.
6. **Quick Inspection, Playback & Side-by-Side Comparison:**
   - Inspect any option at full clarity (zoom/focus on Desktop, tap-to-open on Mobile).
   - For living mediums: play/pause motion, test hover/click interactions (HTML), or orbit/tilt (3D).
   - **Compare** any two options—or compare an option against the original active screen/artwork—with instant blink/split comparison.

### Family C — Rolling, Steering & Stage-Aware Branching ("Wander Without Getting Lost")
7. **One-Click Roll & Drift Control (`Subtle | Balanced | Wild`):**
   - Re-roll the current option set (`↻ Roll`) at any time to generate `N` fresh takes without rewriting instructions.
   - **Subtle:** Preserves composition, layout, or core subject; nudges palette warmth, brushwork grain, typography rhythm, or lighting.
   - **Balanced:** Explores meaningfully distinct interpretations while staying faithful to the seed.
   - **Wild / Surprise me:** Intentionally breaks out into unexpected artistic mediums, dramatic layouts, or bolder reinterpretations.
8. **Reference Pull (`Hint ↔ Literal`) & Scope (`Whole` vs. `Selection`):**
   - When seeded with a doodle or Scrapbook reference, a single tactile **Reference Pull** dial controls how tightly the engine adheres to the exact strokes/colors/layout vs. treating them as loose atmospheric inspiration.
   - On an existing project (especially HTML/CSS or Brushwork Polish), a **Scope** toggle lets the user roll either the **Whole screen/scene** or **Selection only** (e.g., re-roll just the hero card or just the background sky while keeping everything else frozen).
9. **Drill In ("More Like This") With Stage-Aware Locking:**
   - Choosing an option and drilling in spawns a new child set of `N` focused variations while keeping the parent set intact in the lineage trail.
   - When an engine has distinct craft stages, the user can seamlessly choose *what* to hold constant vs. vary:
     - **Vary everything (Style Riff):** Re-interpret from the original seed using the picked option as a strong direction anchor.
     - **Lock subject / Vary engine craft:** Freeze the upstream artifact the user already loves—for example:
       - *Brushwork:* Keep **this exact illustration** (and its slices), and generate `N` variations of brushwork filters, paper grain, dot density, depth parallax, and wind motion.
       - *HTML / CSS:* Keep **this layout structure**, and generate `N` variations of color mood, surface texture, typography, and spacing density (or vice versa: keep **this locked Taste**, vary layout composition).
       - *Doodle-to-3D:* Keep **this 3D form**, and generate `N` variations of shader material (clay, ceramic, cel-shaded, glass) and studio lighting.
10. **Non-Destructive Exploration Lineage & Favorites:**
    - A compact visual lineage trail (e.g., `Doodle › 2 · Warm Gouache › Soft Wind`) lets the user jump back to any earlier set of options, inspect sibling branches, or reopen a previous roll instantly with zero re-generation wait.
    - One-tap **Favorite / Pin** collects contenders across multiple rolls and branches so the user can compare winners side-by-side before committing.

### Family D — Conversational Steering, Engine-Specific Polish & Taste Memory
11. **Natural Critique & Targeted Tweaks Between Rolls:**
    - At any point in the option set—or after opening a single winner—the user can react naturally by text or voice (*"borders feel too sharp, make it calmer and more zen"*, *"keep #2's trees but give it #3's sunset sky"*, *"make the seagull bigger and slower"*).
    - For conversational engines (like HTML/CSS), the system briefly reflects what it understood (what it is keeping, shifting, or cutting) before or alongside the new rolled options so the user sees their taste landed.
12. **Engine-Specific Craft Controls (Surfaced Only When Relevant):**
    - Every engine exposes its own high-value, jargon-free craft controls on a selected option or promoted winner:
      - *Brushwork:* Filter/medium feel, stroke density, layer depth/parallax, wind speed, inspect/re-slice individual lifted layers (e.g., tap the seagull or trees independently).
      - *HTML / CSS:* Live token/feel dials (warmth, texture/grain, corner softness, spacing density), responsive viewport check, multi-screen consistency preview.
      - *Doodle-to-3D:* Material finish, lighting rig, turntable spin / camera angle, form smoothness.
    - Controls never bleed across unrelated engines (HTML never shows "Layer Slicing"; Brushwork never shows "Grid Columns").
13. **Promote to Live Stage & Optional "Save to Taste":**
    - Clicking **Use this** / **Apply** promotes the winning variant cleanly onto the user's live canvas as a single undoable step (while archiving the exploration branch safely out of production).
    - Clicking **Save to Taste** (Desktop Studio / Scrapbook) distills why the user picked that winner (compared against rejected siblings) into a human-approvable update to Project Taste Memory—so future generations in the project stay effortlessly consistent.

---

## 3. End-to-End User Flows

### Flow 1 — Brushwork Flagship (Doodle → N Illustrations → Progressive Living Options → Lock Illustration & Vary Craft → Polish)
1. **Doodle:** User sketches three pine trees, a shoreline, a small V-shaped bird in the sky, and a gentle wind arc across the top. Sets option count to `3` (default) and taps **Create**.
2. **Fast Multi-Option Fan-Out:**
   - Status quietly updates: *"Interpreting coastal sketch…"* → *"Painting 3 studies…"*.
   - Within seconds, **3 distinct painted interpretations** appear side-by-side (e.g., *1 · Misty Watercolor*, *2 · Warm Storybook Gouache*, *3 · Twilight Woodblock*), each already rendered through a fast living Brushwork preview so subtle paper texture and gentle drift are immediately alive.
   - The quiet interpretation whisper shows *"Coastal pine trees & seagull"* (editable with one tap if misread).
3. **Roll Before Committing:** User likes the direction but wants more variety; they nudge Drift to **Wild** and hit **↻ Roll**. Three new interpretations appear while Roll #1 remains one click away in the lineage trail.
4. **Drill In & Heavy Engine Craft (Slicing):** User loves *#2 · Warm Storybook Gouache* and taps **More like this** (or opens it to drill in).
   - Brushwork automatically kicks off its deep engine stage on #2—**slicing the illustration into separate sky, water, pine grove, and seagull layers** and rigging depth parallax + wind motion—showing calm progress (*"Slicing depth layers…"*).
   - User selects **Keep illustration · Vary brushwork craft**: 3 child options appear using that exact sliced artwork, each exploring a distinct living engine treatment (*Soft Dry-Brush Breeze*, *Dense Pointillist Drift*, *Calm Ink & Paper*).
5. **Spatial Polish & Finish:** User picks *Soft Dry-Brush Breeze*, taps directly on the sliced seagull layer, says *"make the seagull bigger and glide slower"*, blinks Before/After with **Compare**, and taps **Use this** / **Keep** to land the finished living artwork.

### Flow 2 — HTML / CSS UI Flagship (Reference / Sketch → Agentic Multi-Option Split → Roll & Pull → Taste Diff → Lock Taste)
1. **Seed:** In Desktop Studio, user drops a warm editorial photo into the unified chat composer (or sketches a rough wireframe box layout on the Stage) and asks: *"Design the project dashboard."*
2. **N Live UI Options on Canvas:**
   - The HTML engine + Studio AI agent generates **3 real, interactive HTML/CSS screen candidates** fanned side-by-side on the Stage (*1 · Cool Mist*, *2 · Warm Cedar*, *3 · Deep Dusk*), adhering to project tokens and real layout geometry.
3. **React, Dial & Roll:**
   - User reacts: *"Closer to #2, but the borders still feel too sharp and 90s — cleaner, natural, almost zen."*
   - User lowers **Reference Pull** from `65%` to `38%` (less literal photo color-blocking, more quiet atmosphere), keeps Drift at **Subtle**, and hits **↻ Roll**.
   - Chat shows a calm one-line Taste Diff (*Cut sharp borders · Kept serif warmth & paper grain · Shifted toward open spacing*) and rolls 3 refined UI candidates side-by-side.
4. **Stage-Aware Lock (Lock Taste, Vary Layout / Lock Layout, Vary Palette):**
   - User likes #2's calm surface & spacing but wants to explore layout arrangements, so they drill in with **Keep style · Vary layout** (or toggle **Selection only** on just the sidebar and roll 3 sidebar treatments without touching the rest of the screen).
5. **Prove & Lock:** User picks the winner, clicks **Save to Taste** (approving the distilled direction in Taste Memory), and promotes the winning screen onto the active Stage with full 1-click Undo.

### Flow 3 — Doodle-to-3D Engine (Proving Engine-Specific Pipeline Generality)
1. **Doodle:** User draws a chunky little ceramic teapot silhouette with a curved rotation arrow underneath and targets the **3D** engine (or lets intent matching pick it).
2. **N Concept Studies → 3D Conversion:**
   - Stage 1 generates `N` (e.g., 3) distinct sculptural interpretations (*1 · Hand-Thrown Matte Clay*, *2 · Glossy Celadon Porcelain*, *3 · Minimalist Brushed Brass*) as fast previews.
   - As the user focuses or picks *#1 · Hand-Thrown Matte Clay*, Stage 2 converts that study into a **real orbiting 3D model** mapped to the user's rotation arrow.
3. **Downstream Craft Branching:** User locks the 3D form (**Keep 3D form · Vary look**) and rolls 3 lighting & glaze variations (*Morning Kiln*, *Gallery Rim Light*, *Dusk Studio*), orbits each live, and promotes their favorite onto the Stage (or mounts it inside an HTML hero screen!).

### Flow 4 — Cross-Medium Mobile Exploration ("Surprise Me Across Engines")
1. **Doodle on Phone:** User draws a glowing wave crest on Mobile Mini Studio and taps **See styles**.
2. **Cross-Engine Option Set:** The gallery requests `1` fast living option from each of `4` distinct engines (*Brushwork*, *Currents Shader*, *Risograph*, *Ink Marker*) using the exact same doodle seed.
3. **Seamless Handoff Into Engine-Specific Depth:** User taps **More like this** on the *Brushwork* card—the next branch automatically narrows into Brushwork's own multi-stage pipeline (3 painterly variations + layer slicing on the chosen piece) without the user ever having to know they just crossed from multi-engine exploration into single-engine branching.

### Flow 5 — Partial Failure, Misinterpretation & Interruption Recovery
1. **Misread Doodle:** User draws two sailboats; the interpretation whisper reads *"Mountain peaks."* User taps the whisper, corrects it to *"Two sailboats at sunset"*, and the option set refreshes cleanly in place without redrawing.
2. **1 of N Options Fails:** Option #3 times out during image generation or produces an invalid/blank render. Options #1 and #2 render cleanly right away; slot #3 shows a calm inline **Retry** card instead of failing the whole batch.
3. **Mid-Run Interruption / Re-Roll:** User hits **↻ Roll** again (or edits the doodle, or locks their phone) while 3 options are still mid-synthesis. Superseded in-flight work is cleanly abandoned/ignored so late responses never overwrite the newer roll, and returning from phone lock restores the intact tree and completed options.

---

## 4. Adversarial & Edge Scenarios

| # | Scenario | What Breaks Naive Designs | Required Behavior |
|---|---|---|---|
| **E1** | **Variable option count extremes (`N = 1` vs. `N = 6+`)** | Hardcoded 3-column grid breaks at `N = 1` (tiny lonely card) or `N = 8` (unreadable microscopic tiles, GPU crash, rate-limit cascade). | Layout adapts gracefully (`1` full-focus, `2–4` side-by-side / swipeable, `5+` calm paginated/scrollable strip with bounded concurrency and GPU pausing for off-screen cards). |
| **E2** | **Expensive multi-stage cost explosion** (User rolls 10 times in Brushwork or 3D) | Running full AI illustration + deep layer slicing + 3D rigging eagerly on every rolled card across 10 rolls wastes minutes of wait time and burns huge model cost. | Eagerly run only the fast preview stage for all `N` cards; run heavy craft stages (deep slicing, 3D mesh/rigging) lazily on picked/focused candidates (or bounded low-priority background work that cancels immediately on re-roll). |
| **E3** | **The "Fake Preview Bait-and-Switch"** (Static AI illustration looks great, then real Brushwork/3D/HTML render looks totally different) | Showing raw unrendered illustrations as if they were final Brushwork/HTML outputs creates disappointment when promoted. | Previews must honestly reflect the target engine's real medium (fast live engine render wherever possible; when an intermediate study precedes heavy conversion, label it honestly as a *Study* and show the live converted preview before committing). |
| **E4** | **Mid-flight upgrade rug-pull** | User clicks Option #2's fast preview and starts inspecting/tweaking it; 4 seconds later, deep slicing finishes and yanks the canvas out from under their cursor/finger. | Never silently swap an option the user is actively viewing or editing. Surface an opt-in *"Enhanced version ready · Compare / Switch"* pill instead. |
| **E5** | **Out-of-order responses during rapid rolling** | User taps **↻ Roll** three times quickly; Roll #1 finishes 2 seconds after Roll #3 and overwrites the screen with stale cards. | Every roll is strictly generation-tagged; late completions from superseded rolls never hijack the active view (and in-flight heavy work from abandoned rolls is cancelled cleanly). |
| **E6** | **Broken / blank / unrenderable variant (especially AI-generated HTML/CSS or shaders)** | One of 3 AI-generated UI variants has invalid layout/syntax or renders a blank/black frame, crashing the whole option strip or showing a scary error stack. | Validate every variant before presentation; automatically retry once silently if trivial, or isolate that single slot with a calm **Retry** card while healthy siblings stay fully interactive. |
| **E7** | **Stage-lock mismatch after upstream edit** | User locks a Brushwork illustration and branches into filter variations, then navigates back to the root doodle and draws a new sun. | Modifying the root doodle starts a fresh sibling root branch—never corrupting or silently mutating saved favorites or downstream locked-illustration branches from the prior doodle. |
| **E8** | **Selection-only roll leaks outside selection** | User selects just the pricing card in an HTML screen, sets **Selection only**, and hits **Roll**; AI rewrites the page header, global font tokens, and footer. | Selection-scoped rolls strictly constrain visual mutations to the selected region/component and render each option in context so the user can verify surrounding chrome stayed untouched. |
| **E9** | **Conflicting signals (Doodle vs. Reference Image vs. Taste Memory vs. Text Prompt)** | User has a locked "Zen Washi" Taste Memory, drops a neon reference photo at 80% Pull, and types *"make it midnight blue"*. Engine produces an incoherent muddy mashup. | Follow a clear, transparent precedence order (Explicit turn instruction > Attached reference weighted by Pull > Active Taste Memory > Engine defaults) and show compact attribution of what steered the roll. |
| **E10** | **Offline / missing model keys / degraded vision capability** | User runs Brushwork without image-gen or slicing models configured; pipeline crashes or hangs forever. | Every engine provides an honest local/deterministic fallback (e.g., clean ink-and-wash Brushwork from strokes, token-driven HTML layout variants) and clearly notes when deeper AI enhancement is unavailable—never an infinite spinner. |
| **E11** | **Combining traits across siblings ("#2's layout with #3's colors")** | User loves two different options in the same roll, but the UI only lets them click a single card to drill in. | Allow selecting 1 or more options (or referencing them naturally in chat/voice: *"blend #2's composition with #3's twilight palette"*) as the seed for the next roll. |
| **E12** | **Tree bloat & session memory pressure** | After 12 rolls × 4 options (48 candidates with high-res illustrations, sliced PNGs, and live canvases), Desktop or Mobile runs out of memory or slows to a crawl. | Only visible active options run live animation/GPU loops; off-screen and historical tree nodes stay paused as lightweight snapshots until revisited, and unpromoted exploratory branches stay cleanly quarantined from production project exports. |
| **E13** | **Custom third-party engine with unfamiliar stages** | A creator builds a brand-new engine (e.g., *ASCII Halftone* or *Voxel Diorama*) with its own custom stages. If Studio hardcodes "Brushwork" and "HTML", the new engine becomes a second-class citizen. | Any engine that declares its own stage sequence, option-generation hook, and optional craft knobs automatically inherits the entire Roll / Drift / Pull / Branch / Compare / Promote UX with zero UI special-casing. |

---

## 5. Behavioral Quirks & Invariants ("Must Never Happen")

1. **Invariant — Never Destroy Committed Work During Exploration:**
   - Rolling, shuffling, branching, or previewing `N` options happens in an isolated exploratory space. The user's active screen or artwork is **never** overwritten until they explicitly choose **Use this / Apply**—and even then, it lands as a single atomic Undo step.
2. **Invariant — Never Hardcode Option Count:**
   - Whether a flow asks for `2`, `3`, `4`, or `6` options, every part of the experience (progress reporting, layout framing, comparison, lineage, partial-failure isolation) treats `N` as a first-class configurable parameter.
3. **Invariant — Consistent Mental Model Across Every Engine and Surface:**
   - **Roll** (fresh takes at the same level), **Drift** (`Subtle ↔ Wild`), **More like this / Drill in** (child branch), **Compare**, **Favorite**, and **Use this** mean the exact same thing in Brushwork, HTML/CSS, Shaders, and 3D—and on both Desktop and Mobile.
4. **Invariant — Engine Craft Stays Native, Never Lowest-Common-Denominator:**
   - Shared exploration controls must never strip away an engine's unique superpowers (Brushwork's illustration studies + layer slicing + living strokes; HTML's real interactive layout + Taste Memory + Selection-only scope; 3D's volumetric conversion + orbiting materials).
5. **Invariant — Zero Jargon, Honest Status:**
   - Users see human creative milestones (*"Painting 3 studies"*, *"Slicing layers"*, *"Drafting 3 layouts"*), never internal identifiers, raw JSON errors, or fake instant spinners that hide stalled work.
6. **Invariant — No Rug-Pulls on Progressive Enrichment:**
   - Background completion of deeper engine craft (slicing, 3D conversion, polish) must never silently yank or overwrite a card the user is currently viewing, hovering, or editing.
7. **Invariant — Every Roll Must Actually Differ:**
   - Asking for `N` options—or hitting **↻ Roll**—must produce visibly distinct interpretations calibrated to the Drift setting. Three near-identical copies with microscopic pixel jitter violate trust immediately.
8. **Invariant — Per-Option Fault Isolation:**
   - One failed, slow, or invalid candidate in a batch of `N` must never discard or block the healthy `N - 1` candidates.
9. **Invariant — Stage-Aware Memory Without Hidden Ground Shifts:**
   - Jumping back in the lineage trail restores that exact roll instantaneously; locking an intermediate artifact (like a Brushwork illustration or an HTML layout) guarantees downstream rolls won't secretly alter the locked artifact; and **Save to Taste** never silently rewrites existing committed screens behind the user's back.
10. **Invariant — Zero Exploratory Bleed Into Production:**
    - Discarded rolls, intermediate studies, and unpromoted exploration branches never pollute exported production code, shipping apps, or compiled bundles.
