# Universal Creative Editing & Multi-Engine UX — Design Homework

> **Status:** Design Homework (Step 2 — zero solutioning, zero architecture/implementation picks).
> **Purpose:** Enumerate every user affordance, end-to-end user flow, cross-platform journey, adversarial edge case, and behavioral invariant for Dotwork's universal "select, comment, or doodle on any screen to craft any visual medium" experience — so we can pressure-test the entire problem space before committing to the minimal Occam's-razor architecture.

---

## 1. Problem & Non-Goals

### The Real User Job
A creator (designer, creative technologist, indie builder, or product engineer) is looking at a live screen in Dotwork — whether it is a Web app, an iOS app, an Android app, an interactive illustration, or a mixed-media experiment. They want to **point at anything on screen** (by selecting an element, pinning an AI comment, dropping a reference, or doodling directly on the canvas) and **describe any visual or interactive idea they can dream up** in plain creative language:

- *"Clean up the spacing and make this card feel calmer."*
- *"Change this hero image into an interactive 3D product model users can spin."*
- *"Turn this sketch into a hand-painted watercolor boat gliding gently right across the water."*
- *"Wrap this button in physical frosted sapphire glass that reacts when you hover."*
- *"I drew an arrow here — make this panel glide in with that exact snappy tempo."*
- *"Invent a completely new visual style — like an oscilloscope etched into brushed brass."*

From the user's perspective, **there is no concept of "waking up an engine," "installing a plugin," "switching pipelines," or "managing backends."** There is only one calm, unified creative dialogue anchored directly to what they pointed at on screen. Behind the scenes, the system must coordinate seamlessly with radically different visual mediums (declarative UI, vector motion, painterly multi-stage illustration, 3D models/scenes, real-time shaders, or brand-new custom mediums added years from now) — and work predictably across Web, iOS, and Android.

### Explicit Non-Goals (for v1)
1. **No forced engine picker or mandatory intake wizard:** Users must never have to select a rendering engine from a dropdown or fill out a multi-page questionnaire before an edit can happen.
2. **No black-box raster replacement of real UI:** Styling or wrapping a real interactive button, input, or screen must never flatten real accessible UI into an unclickable picture or strip its text/interaction semantics.
3. **No full game-engine IDE inside Studio:** Dotwork coordinates interactive visual mediums and custom renderers, not full 3D mesh sculpting (Blender) or AAA scene-graph authoring (Unreal).
4. **No silent faking of unsupported platform capabilities:** If a user asks for an unconstrained web-only effect inside a native iOS/Android screen where it cannot run natively, Dotwork must never silently drop in a broken placeholder or pretend it is portable — it must explain the tradeoff honestly and offer clean native-compatible options.
5. **No hidden magic that cannot be inspected, tweaked, or undone:** Every creative result must land as editable project artifacts with live controls and single-step Undo.

---

## 2. Required User Affordances

Every capability below is phrased strictly in terms of what the user can see, trigger, steer, undo, or trust.

### A. Pointing & Expressing Intent (Input Surface)
1. **Element-Anchored AI Comment:** Select any element (or multiple elements) on any platform canvas (Web, iOS, Android, illustration, custom engine) → click the inline AI comment action → write a plain-language request anchored to that exact element.
2. **Freehand Canvas Doodle & Motion Arrows:** Draw directly over any screen using freehand strokes (silhouettes, regions, rough shapes), directional arrows (movement paths, transitions, flow, camera orbit — capturing *how fast* and *with what easing* the user drew the arrow), and callout boxes (circling an area to change or add something).
3. **Combined Gesture + Comment:** Draw a doodle or arrow *and* attach a comment or voice/text note (e.g., circle a hero area, draw a sweeping arrow right, and say *"put a watercolor sailboat here drifting like this"*).
4. **Media & Reference Drop:** Drag an image, rough sketch, video frame, 3D model, animation file, or brand screenshot onto the canvas, onto a specific element, or directly into a comment thread as visual context.
5. **Whole-Screen / Unanchored Prompt:** Open the room conversation without selecting a node to create new screens, re-theme the whole app, or ask broad questions (*"make the entire app feel like a Dieter Rams instrument"*).
6. **Direct Follow-Up in Place:** Reply inside the same element's comment thread to refine (*"warmer lighting"*, *"slower spin"*, *"make the edges sharper"*), without losing context of what was just crafted.

### B. Invisible Medium Selection & Natural Creative Dialogue
7. **Automatic Medium Matching:** Given the user's words, doodles, references, selected element, and target platform, the system chooses the best visual medium automatically — whether an off-the-shelf medium, an existing component in the project, a multi-stage craft process (e.g., illustration → layer slicing → motion → painterly rendering), or inventing a brand-new custom style.
8. **Zero-Friction Fast Path for Clear Requests:** When the user's request is already specific and unambiguous, the system starts crafting immediately with **zero** clarifying questions.
9. **Lightweight Creative Clarification (Only When Ambiguous):** When a request is genuinely open-ended (e.g., *"change this to a 3D model"* with no subject/material/interactivity specified, or *"turn this into brushwork"* with no painterly style specified), the system asks **one concise, natural creative question** right inside that comment bubble — with 2–4 tappable visual/text quick-choice chips *plus* a freeform reply box (and the option to sketch/drop a reference as the answer).
10. **Visual Direction Previews / Variations:** For high-taste decisions (palette, painterly finish, lighting mood, layout direction), the system can offer 2–3 quick selectable variations right in the thread so the user picks with their eyes instead of guessing words.

### C. Calm, Legible Multi-Step Craft & Steering
11. **Unified Progress Arc on the Target:** Whether an edit takes 1 second (spacing tweak) or 25 seconds (generating an illustration study → separating foreground/background layers → rigging motion → compiling painterly brushwork → mounting into the selected slot), the user sees one calm, human-readable progress arc right on the anchored element / comment thread — never raw tool names or internal plumbing.
12. **Mid-Flight Steering & Cancellation:** While multi-step craft is running, the user can type a quick steer (*"actually make it darker / nocturnal"*) or hit **Cancel** at any moment, leaving the canvas completely clean and untouched.
13. **Atomic Landing with 1-Click Undo:** Multi-step work never flashes half-broken intermediate files onto the live canvas. It lands atomically as one finished state, and pressing **Undo (`Cmd+Z`)** once cleanly reverses the entire operation (including any newly created helper files or assets).

### D. Post-Creation Control, Inspection & Cross-Platform Trust
14. **Immediate Sculptable Controls:** Whatever medium lands on screen (3D model, watercolor scene, frosted glass wrapper, native iOS/Android view, motion icon) immediately exposes clean, human-labeled Inspector controls (sliders, color swatches, toggles, presets) when selected — no code editing required to fine-tune.
15. **Layered Selection for Mixed-Media Wrappers:** When a custom visual effect wraps real UI (e.g., a 3D glass shell wrapping a real button or card), the user can cleanly select and comment on *either* the outer visual shell *or* the real UI children inside it, and see both clearly in the Layers tree.
16. **Cross-Platform Parity (Web, iOS, Android):** Clicking elements, pinning comments, drawing doodles/motion arrows, seeing live previews, and getting platform-accurate edits work with the exact same gestures on Web HTML, iOS SwiftUI, and Android Jetpack Compose/Kotlin screens.
17. **Honest Platform Capability Feedback:** When editing a native iOS or Android screen, if a requested effect can run natively (e.g., portable GPU shader, native spring motion, Brushwork), it builds natively; if the user asks for something inherently web-only, the comment transparently explains why and offers the closest native-faithful alternative (or web-only preview option).
18. **Future-Engine Self-Onboarding:** When someone adds a brand-new custom visual engine later, it automatically participates in element comments, clarifying questions, doodle interpretation, multi-step progress, and Inspector controls without requiring changes to Studio or the user's workflow.

---

## 3. End-to-End User Flows

### Flow 1 — Instant Direct Edit (Zero Questions, Fast Path)
1. User is editing a Web, iOS, or Android screen.
2. User clicks a card title or button, clicks the AI comment icon, and types: *"Make this more spacious, align left, and give it a subtle hover lift."*
3. Intent is completely clear and fits native UI + declarative motion. No clarifying question is asked.
4. Changes stream live onto the element within ~1–2 seconds; comment resolves cleanly with a brief confirmation and a 1-click Revert pill.

### Flow 2 — Open-Ended Medium Transformation ("Change This to a 3D Model")
1. User selects a static placeholder hero image on a product landing page (Web) and opens an AI comment: *"Change this to a 3D model."*
2. The request is genuinely ambiguous (subject, look/material, and interaction aren't specified).
3. Right inside that element's comment bubble (not bouncing to a separate chat window), the system replies naturally with tappable chips + freeform input:
   - *"What kind of 3D piece should go here?"*
   - Quick chips: **Matte hardware object** · **Interactive 3D globe** · **Sculpted glass orb** · **Drop a `.glb`/reference** — plus a toggleable nuance (*"Should people be able to drag to spin it?"*).
4. User taps **Matte hardware object** and adds *"like a matte black Dieter Rams turntable, subtle drag-to-spin."*
5. Behind the scenes, the system selects/provisions the right 3D medium without exposing any "engine install" jargon. A calm progress indicator appears on the element (*"Setting up 3D lighting → Sculpting object & materials → Wiring drag-to-spin → Live on canvas"*).
6. The live interactive 3D object replaces the placeholder inside the exact same layout bounds. User switches to **Preview**, drags to spin it, switches back to **Design**, and tweaks **Lighting Angle** and **Material Roughness** directly in the Inspector.
7. User decides *"actually make the platter brushed brass"* in the same comment thread → updates in place without re-asking the original questions.

### Flow 3 — Multi-Stage Painterly Craft ("Turn This Into Brushwork")
1. User draws a rough doodle of a sailboat on a lake + draws a slow, gentle arrow curving to the right over a hero panel (on Web or iOS), and writes: *"Turn this into a living brushwork painting."*
2. Because painterly craft has strong stylistic choices (and no reference style was dropped), the thread asks one focused art-direction question with visual/style chips:
   - *"What painterly feel fits best?"* — **Soft Watercolor** · **Gouache Storybook** · **Ink & Paper Wash** · **Nocturne Oil**
3. User clicks **Soft Watercolor** (or drops a favorite reference painting directly into the bubble).
4. Calm multi-stage craft runs cleanly off-screen while showing quiet progress right on the anchored frame:
   - *Reading sketch & slow-drift arrow* → *Painting watercolor study* → *Slicing sky, water & boat layers* → *Rigging gentle rightward drift* → *Polishing brushwork* → *Live on canvas*.
5. The finished 60fps living watercolor lands inside the hero panel. The user's doodle gently dims (recoverable or clearable). The boat glides right at the exact gentle pace of the user's arrow.
6. User hits `Cmd+Z` once to compare Before/After, then `Cmd+Shift+Z` to bring it right back.

### Flow 4 — Wrapping Real Interactive UI in a New Custom Visual Medium
1. User selects a real accessible `<button>` or card (with real text, badges, and click behavior) and comments: *"Give this an iridescent brushed-mercury rim that ripples toward the cursor — keep the button text sharp and clickable."*
2. Intent is clear (no questions needed).
3. The system either matches an existing tactile shader wrapper or authors a custom wrapper medium cleanly behind the scenes, wrapping the real `<button>` inside it without removing the `<button>`'s label, focus ring, click handler, or slot structure.
4. Both the outer visual surface and the inner `<button>` remain individually selectable in the Layers tree, and the button remains 100% clickable in Preview mode.

### Flow 5 — Pure Doodle + Motion Arrow Inference (Minimal or Zero Words)
1. User turns on Doodle mode on an existing screen:
   - **Case 5A (Layout/UI screen):** User draws a rough rectangle beneath a header and writes *"pricing toggle"* inside a callout → system infers a new UI section at that exact spot, matching the screen's design tokens and layout system.
   - **Case 5B (Motion arrow on an existing element):** User selects a badge/card, draws a quick upward bounce arrow (drawn in 280ms with an ease-out flourish), and simply writes *"on open"* → system reads the arrow's direction, length, and snappy 280ms velocity to author an entrance animation matching that exact feel.
   - **Case 5C (3D / Globe / Scene):** User circles a region on a 3D globe and draws a curved arrow across it → system interprets the circle as a focal pin/hotspot and the arrow as an orbital path or camera sweep, because the 3D medium defines how it reads circles and arrows.
   - **Case 5D (Ambiguous doodle with no words):** User draws a squiggle over a card and hits Send with empty text → instead of guessing wildly, the system asks one short question in a pin right at the doodle's location (*"Want me to reshape this area, add a visual element here, or animate along this path?"*).

### Flow 6 — Cross-Platform Editing on iOS (SwiftUI) & Android (Jetpack Compose / Kotlin)
1. User opens an iOS (`SwiftUI`) or Android (`Compose`) screen in Studio.
2. Live device artboard renders faithfully with interactive hit-testing on real native components.
3. User clicks a native card/button → clicks the AI comment icon → writes *"Make this card feel warmer, add a subtle spring press, and put a living watercolor header behind the title."*
4. Or user draws a doodle box + arrow directly on the iOS/Android device frame.
5. Edits land directly in the native screen's source (preserving native idioms, spacing, dark-mode tokens, and accessibility), and any embedded living visual medium uses a native-compatible format (e.g., Brushwork / portable Metal & Vulkan GPU) so it runs natively on actual iOS & Android devices — not just as a web mockup.

### Flow 7 — Platform Capability Mismatch (Honest Graceful Guidance)
1. User is editing a native iOS SwiftUI or Android Compose screen, selects a button, and comments: *"Wrap this in a custom Three.js WebGL shader."*
2. Instead of silently failing or emitting broken web-only code inside a SwiftUI/Compose file, the comment replies transparently right on the button:
   - *"This screen targets native iOS (SwiftUI), which runs on Apple Metal rather than browser WebGL. I can build this as a native Metal-portable shader right here, or preview a web-only version alongside it — which do you prefer?"*
   - Chips: **Build native Metal shader (Recommended)** · **Use Brushwork painterly layer** · **Keep subtle native glass material**.

### Flow 8 — Mid-Flight Steering, Interruption & Cancellation
1. User starts a multi-step Brushwork or 3D craft on a hero panel.
2. Halfway through (*"Slicing layers..."*), the user realizes they want a night mood instead of daylight and types *"actually make it midnight with warm lantern glow"* in the same thread (or hits **Cancel**).
3. **If steered:** The system acknowledges the steer cleanly and incorporates it before landing (or restarts from the earliest affected stage without leaving duplicate artifacts).
4. **If cancelled:** The progress bar clears immediately, temporary work is discarded, and the canvas remains at the exact pre-request state with zero clutter.

### Flow 9 — Uncharted Visual Idea ("Something That Doesn't Exist Yet")
1. User selects a panel on a Web app and comments: *"Turn this into a live reactive oscilloscope etched into glowing green phosphor CRT glass with real-time cursor interference — something completely custom."*
2. No off-the-shelf catalog medium matches this exact invention.
3. Without forcing the user to scaffold files manually, the system crafts a new custom visual medium cleanly in the project, verifies that it compiles and renders non-blank visuals without errors, wraps/mounts it into the selected panel, and surfaces intuitive Inspector sliders (*Phosphor Glow*, *Scanlines*, *Interference*, *Frequency*).

### Flow 10 — Multiplayer Collaboration & External Coding Agents in the Same Room
1. Human Designer A pins a comment on the Hero card asking for a 3D model, while Human Designer B (or an external coding agent like Claude Code / Cursor connected to the same workspace) is tweaking the Navigation bar.
2. Each pinned comment thread maintains its own live state, ownership indicator (*"Crafting..."* / *"Waiting for your choice"*), and scoped undo history.
3. Neither collaborator's selection jumps, neither thread's dialogue leaks into the other, and external agents see the exact same available mediums, doodles, and pinned threads as Studio's built-in agent.

### Flow 11 — Third-Party Author Adding a Brand-New Custom Engine Later
1. Months later, a studio engineer creates a brand-new custom engine (e.g., a Rive adapter, Gaussian Splat viewer, or bespoke audio-reactive typography renderer) inside their project or shared library.
2. By filling out that engine's declarative manifest (what visual ideas it excels at, optional creative clarifiers when ambiguous, how it interprets doodles/arrows, and what craft stages it uses), it immediately becomes discoverable when any user clicks an element, comments, or doodles — with **zero** changes to Studio UI or core Dotwork code.

---

## 4. Adversarial & Edge Scenarios (Pressure Tests)

Every scenario below MUST have a clear, predictable answer before we design a single primitive:

1. **Nested Selection Ambiguity (Wrapper vs. Wrapped Child):**
   - User clicks a button that is *already* wrapped inside a liquid-glass or 3D surface and comments *"make it bigger"* or *"change the color to gold"*.
   - **Pressure test:** Does the system know whether the user selected the inner `<button>` vs. the outer visual wrapper — and if they say *"make the glow gold"* while the inner `<button>` is selected, does it smartly adjust the wrapping surface without breaking the button?
2. **Anchor Survival After Medium Swap:**
   - User pins a comment on `<img id="hero" />` and says *"change this to a 3D model"*. The `<img />` is replaced by a mounted `<Scene3D />` component.
   - **Pressure test:** The comment pin MUST stay attached to the new `<Scene3D />` element at the same visual spot (never disappearing or becoming orphaned!) so the user can immediately reply *"make it spin slower"* in the exact same thread.
3. **Partial Pipeline Failure Halfway Through:**
   - Brushwork generates a gorgeous illustration (step 2), then local layer slicing or shader compilation fails (step 3).
   - **Pressure test:** The live canvas must remain 100% untouched (no half-written broken `.pc` file, no black box, no orphaned assets), and the comment thread must explain clearly what failed and offer a 1-click **Retry** or **Fallback approach** (e.g., *"Layer slicing wasn't available — want me to mount it as a single animated painterly layer instead?"*).
4. **Doodle Coordinate Drift Across Zoom, Pan, Device Frames & Native Scaling:**
   - User draws a tight circle around a small icon on an iOS iPhone 16 Pro frame zoomed to `47%` (or on a scrolled mobile viewport).
   - **Pressure test:** The doodle stroke's coordinates and the composited BEFORE image seen by the agent MUST align pixel-for-pixel with the exact icon the user circled — never shifted by zoom, scroll offset, device bezel chrome, or DPR scaling.
5. **Concurrent User Edit While AI Is Crafting (Lock & Race Protection):**
   - While a 15-second Brushwork or 3D craft is running on Hero Card A, the user drags a slider on Button B, edits text inside Card C, or locks a color token.
   - **Pressure test:** When Hero Card A's craft finishes and commits, it MUST merge cleanly without reverting Button B's slider, wiping Card C's text edit, or overriding any locked parameter.
6. **Two Simultaneous Comments on the Same Element:**
   - Designer A comments *"make this blue"* and 2 seconds later Designer B (or Designer A in a second pin) comments *"turn this into a 3D cube"* on the exact same node.
   - **Pressure test:** One thread claims the active craft turn cleanly; the second queues politely or sees the updated state before acting — never interleaving corrupted edits or racing two parallel writes onto the same component.
7. **User Ignores a Clarifying Question and Pivots Mid-Thread:**
   - System asks *"What style of 3D model? [Matte Hardware] [Glass Orb] [Globe]"*. Instead of tapping a chip, the user replies *"actually forget 3D, just make it a clean Swiss stat card"*.
   - **Pressure test:** The pending clarification cleanly cancels without trapping the user in a modal state machine, and the agent immediately executes the new intent.
8. **User Answers a Clarifying Question by Drawing a Doodle or Dropping an Image:**
   - System asks *"What painterly style or silhouette are you picturing?"*. User sketches a mountain + sun directly on the canvas (or drops a photo into the comment bubble) and types *"like this"*.
   - **Pressure test:** The thread seamlessly ingests the newly drawn doodle / dropped image as the answer and proceeds directly into crafting.
9. **Read-Only / Shared Library Component Instance:**
   - User clicks a button imported from a shared read-only design kit (`kit/Button`) and comments *"wrap this instance in liquid glass"* vs. *"change all primary buttons to green"*.
   - **Pressure test:** Must respect workspace write boundaries — wrapping or overriding the *call site* locally when editing an instance, or transparently telling the user if the source library file is read-only.
10. **Offline / Missing API Keys / Missing Local Toolchains:**
    - User has no image-generation key configured (needed for Brushwork's illustration stage), OR is editing an Android Compose file on a machine without Android SDK / JVM installed, OR is editing an iOS SwiftUI file on Linux/Windows.
    - **Pressure test:** Never hang indefinitely or show raw stack traces. Report clearly what capability is unavailable on this machine, offer immediate fallback paths (e.g., edit & validate `.pc` + Kotlin/Swift code directly, or use procedural/shader visuals that need no image-gen API).
11. **Single-Step Undo Across Multi-File & Asset Operations:**
    - Swapping a node to Brushwork or a new custom 3D engine creates multiple files (e.g., `engines/<name>/...`, sibling `.pc` scene, sliced layer PNGs) and modifies the parent `.pc` file.
    - **Pressure test:** One `Cmd+Z` reverts the parent `.pc` *and* cleanly restores the canvas to its exact prior state (no dangling broken import errors!). One `Cmd+Shift+Z` brings the whole thing back.
12. **Stale Tab / Reload / Reconnect Mid-Craft:**
    - User starts a 20-second multi-stage craft and refreshes the browser tab (or switches windows and comes back).
    - **Pressure test:** The comment thread reconnects to the live in-progress craft state (showing current step or completed result) without double-running or losing the reply.
13. **Over-Questioning Fatigue vs. Blind-Guessing Waste:**
    - User tweaks 10 elements in a row (*"make this brighter"*, *"add a subtle glow"*, *"round the corners"*).
    - **Pressure test:** The system must NEVER become a chatty bureaucrat asking clarifying questions on straightforward visual tweaks. Clarification is reserved strictly for genuinely open-ended leaps (switching mediums with unspecified subject/style, or unannotated ambiguous doodles).
14. **Visual / Shader / Layout Self-Verification Before Landing:**
    - When the system invents or edits a custom WebGL2/GPU medium, a subtle GLSL typo or bad alpha blend could produce a blank/black rectangle or block clicks on wrapped HTML.
    - **Pressure test:** Before declaring victory to the user, the system must verify that the custom surface compiles with 0 shader/runtime errors, actually paints visible non-blank pixels, preserves wrapped UI clickability, and doesn't overflow its container — fixing defects automatically off-screen before the user ever sees them.
15. **Security & Trust Boundaries in Multiplayer Rooms:**
    - A review-only collaborator (`Commenter`) leaves a comment *"turn this into a custom WebGL engine"*, or an untrusted external participant tries to trigger arbitrary code execution via a comment.
    - **Pressure test:** Review-only commenters can discuss and suggest, never silently write executable engine code without owner approval; newly authored custom engines always run inside guarded crash/origin isolation boundaries.
16. **Huge Project Scale (Many Engines, Many Pages, Many Comments):**
    - A mature workspace has 15+ custom engines, 40+ screens, and 30+ comment threads across pages.
    - **Pressure test:** Pinning a comment on Page 12 must still feel instant — engine discovery and context selection must stay compact and relevant rather than dumping 15 full engine specs into every turn and slowing edits down.

---

## 5. Behavioral Quirks & Hard Invariants ("Must Never Happen")

1. **No Exposed Engine Plumbing in Normal UX:** The user must never see internal terms like *"waking up BrushworkSynthesizer"*, *"installing targetId custom/scene-3d"*, or *"running SynthesisHost"* in normal comment replies. Speak in calm creative terms (*"watercolor brushwork"*, *"interactive 3D model"*, *"frosted glass"*). (Technical details stay neatly tucked in Inspector / Developer views for users who want them.)
2. **Thread Locality:** Every comment initiated on an element stays anchored to **that element's comment thread** — clarifying questions, quick-pick chips, craft progress, previews, and final confirmation all happen in-place without hijacking the global chat panel or jumping the user's viewport camera uninvited.
3. **Never Steal Focus or Selection:** Background craft or a collaborator's AI turn must NEVER yank the user's active selection, close an Inspector control they're dragging, or hijack their keyboard focus.
4. **Never Publish Broken Intermediate States:** Multi-stage crafts and custom engine edits stage privately off-screen, validate syntax/shaders/layout, and land atomically in one commit. The live canvas must never flicker through half-written broken code.
5. **1-Action Undo Invariant:** Any AI action triggered by a single comment turn — whether a 1-line color tweak or a 6-stage Brushwork / 3D engine creation — MUST undo cleanly in **one** `Cmd+Z` with zero leftover parse/import errors.
6. **Accessible Real UI Preservation:** Wrapping a real HTML, SwiftUI, or Compose element in a visual effect must preserve real text, keyboard focus, screen-reader semantics, and hit-testing on the wrapped interactive controls.
7. **Zero Silent Degradation:** If an engine, model, image generator, or platform runtime (iOS/Android) is unavailable or incompatible with the current target platform, state it plainly in 1–2 sentences and offer concrete next choices — never silently substitute a fake static rectangle.
8. **Zero Clarifier Loops:** An agent may ask **at most one** clarifying prompt per creative leap (never a 4-question interrogation). If the user replies briefly or says *"just pick something great"*, the agent immediately commits to a tasteful default and crafts it.
9. **Doodle Auto-Fade, Never Destructive Wipe:** Once a doodle has been interpreted and crafted onto the canvas, gently dim or archive the strokes tied to that turn so the user can admire the result cleanly — while letting them inspect or undo without losing their sketch if they want to iterate on it.
10. **Platform Coordinate Truth:** Pins, element selections, and doodles must resolve identically in logical artboard coordinates across Web HTML, iOS SwiftUI, Android Compose, Brushwork, and custom engines — immune to Studio canvas zoom, pan, or device-bezel offsets.
11. **Zero Core Coupling for New Engines:** Adding a new rendering engine (today or two years from now) must require **zero** edits to Studio UI or core server logic to participate in automatic medium matching, creative clarifying questions, doodle interpretation, progress reporting, and Inspector controls.
12. **Predictability Over Cleverness:** When the user gives explicit instructions (*"keep it subtle, matte black, no glow"*), obey strictly — never override explicit user taste or locked parameters with unsolicited "creative flair."
