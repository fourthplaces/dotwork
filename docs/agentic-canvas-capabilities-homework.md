# Design Homework — Expressive Canvas Capabilities, Interactive Agent Knobs & Multi-Stage Storytelling Pipelines

> **Status:** Design Homework (Step 2 of `design-homework` — **zero premature architecture or wire schemas**).  
> **Scope:** Cross-product creative & conversational affordances across **Dotwork Studio** (Brushwork storytelling, Paperclip UI, WGSL/Metal/3D engines), **Mothership** (multi-agent orchestration), **Omono** (calm minimal workspace chat), and external participants (**Claude**, **Codex**, headless renderers, human teammates).

---

## 1. Problem & Non-Goals

### The Real User Job
A creator wants to **vibe-code, doodle, direct, and iterate** on living visual artifacts — from a Paperclip UI screen to an animated WGSL shader to an illustrated Brushwork storybook scene — while talking naturally with **any** mix of collaborators (human teammates, an in-app assistant, Claude, Codex, or a team of Mothership specialists).

Today, three forces pull against each other:
1. **Rich visual intent is hard to type:** Trying to describe *"put a crooked lighthouse here, wind swirling up and right through the fireflies, painterly depth on the hills but keep the boat flat"* in plain text is slow and imprecise — a 5-second doodle + a motion swirl + a reference image communicates it instantly.
2. **Agents want structured UI knobs, but every host surface is different:** An agent may want to ask a quick multiple-choice question, show 3 visual takes side-by-side, expose a stylization slider, or stream multi-stage pipeline progress (*doodle → illustration → Core ML / Qwen layer slicing → shape/depth interpretation → hidden polish iterations*). Yet **Dotwork Studio** has a full spatial canvas, **Mothership** has a multi-agent huddle canvas, **Omono** has a calm minimal drawer, and a terminal has plain text.
3. **Engine pipelines differ radically, while the creative experience should feel unified:** Turning a doodle into a layered Brushwork scene (illustration → cutout/slicing → depth/3D/dotwork interpretation → self-critique polish → live render) is completely different under the hood from tweaking a WGSL shader or refactoring a Paperclip component — yet the user should experience one coherent, reversible, non-destructive creative loop where **Studio owns all file persistence and rendering** and the AI works cleanly alongside it.

### Explicit Non-Goals (v1)
- **No arbitrary untrusted UI code execution inside chat:** Participants may compose from a clear, finite vocabulary of interactive UI affordances — never inject arbitrary HTML/JS/CSS into a host app.
- **No "agent-only" protocol walls:** Even if a human rarely constructs a 4-option A/B visual card or streams a 5-stage ML pipeline, every affordance remains participant-neutral (humans can use doodles, spotlights, polls, and attachments with zero AI present).
- **No forcing every app to render every widget:** Omono must never be forced to grow a spatial canvas or complex toolbars just to talk to an agent that also works in Dotwork.
- **No direct disk/file writes by remote agents:** External participants (Claude, Codex, Mothership dots) never mutate project files behind Studio's back; all committed state flows through the Studio hub so live rendering, validation, conflict safety, and Undo stay unbroken.
- **No forcing a single monolithic AI model:** The system must stay agnostic to whether interpretation, illustration, slicing, or critique is performed by macOS Core ML, Qwen, Claude, Codex, a local model, or a human illustrator.

---

## 2. Complete Inventory of User & Participant Affordances

Grouped into **6 orthogonal families** — every item phrased in plain user-visible terms.

### Family A — Expressive Spatial Communication ("Meaning, Not Final Art")
An optional, toggleable communication overlay usable by **both** humans and agents:
1. **Freehand Doodle Board (Spatial Sketching):** Draw rough shapes, layouts, silhouettes, or annotations directly over the canvas or anchored to a specific artboard/element. Supports basic pen color, stroke weight, undo stroke, erase, toggle visibility ("hide sketches"), and archive (keep original doodle as a remix input even after final art renders).
2. **Motion & Flow Path Drawing:** Draw directional arrows, swirl curves, or arcs distinctly from object outlines to express *how things should move* (e.g., *"fireflies drift along this S-curve"*, *"boat rocks gently here"*, *"camera pans from left to right"*).
3. **Spatial Callouts & Region Lasso:** Circle an area, box a region, drop an anchored comment pin, or fire a fleeting canvas spotlight ping (*"look right here"*) without creating permanent clutter.
4. **Reference & Mood Drops:** Drag, paste, or upload images, paintings, screenshots, palettes, PDFs, or audio clips onto the board or into any thread — with an optional **intent tag** (*"match this mood/style"*, *"use this subject"*, *"steal these colors"*, *"exact asset"*).
5. **Selection & Element Attachment:** Point directly at one or more selected canvas elements, layers, or scenes when asking a question or giving feedback (*"make these three buttons calmer"*).

### Family B — Interactive Clarification & Taste-Gathering Knobs (Structured Prompts)
Optional interactive cards any participant (typically an agent) can attach to a message to disambiguate intent faster than back-and-forth prose:
1. **Quick-Reply Chips:** 1-click short answers directly under a message (e.g., `["Tighten spacing", "Keep it loose", "Show 3 takes"]`).
2. **Single-Select & Multi-Select Multiple Choice:** A compact question card (or bundled 2–4 question mini-interview) with clear options, optional one-line descriptions, color swatches, or tiny visual thumbnails, plus an always-available freeform **"Other…"** and **"Use defaults / Surprise me"** escape hatch.
   - *Brushwork example:* *"What feel for this doodle?"* → `[Painterly storybook, Graphic woodblock, Soft watercolor, 3D paper-cut depth]` + *"How closely should I follow your doodle?"* → `[Loose inspiration, Faithful shapes, Exact silhouette]`.
3. **Inline Taste Spectrum / Slider Probe:** A labeled range knob inside a question (e.g., `Literal ◄──●──► Stylized`, `Flat ◄──●──► Deep 3D`, `Calm ◄──●──► Lively motion`) so a creator doesn't have to invent adjectives.
4. **Palette / Mood Swatch Picker:** 2–5 clickable color palettes or lighting moods (*"Amber dusk"*, *"Foggy morning"*, *"Midnight ink"*) to lock color direction before running expensive stages.
5. **Explicit Confirmation / Approval Gate:** A clear approve/decline card before slow, costly, or high-impact work (e.g., running an external image generator, slicing 8 layers, or overwriting an artboard).

### Family C — Visual Exploration, Comparison & Non-Destructive Review
1. **Visual Multi-Take Gallery (A/B/C Comparison):** 2–6 generated illustrations, style studies, or scene variations displayed side-by-side. Supports full-screen zoom/lightbox, **hover-to-preview live on the real canvas** without committing, and **Keep** to commit the chosen take.
2. **Decomposed Layer / Slice Review Strip:** For multi-layer engines like Brushwork, inspect the individual sliced layers (*Sky*, *Distant Mountains*, *River*, *Boat*, *Fireflies*) — solo/hide any slice, mark a slice as *"flat"* vs. *"3D depth"* vs. *"animated dots"*, or ask to **re-slice / regenerate just one layer** without losing the rest.
3. **Inline Motion Filmstrip & Live Scrub Preview:** View a 4–6 frame storyboard strip (or scrub a mini progress bar) inside a thread to approve *motion, transitions, and timing* before committing.
4. **Before / After Visual Diff & One-Click Group Undo:** Toggle or scrub between the state before an agent's multi-step turn and after, and revert the entire turn (all files, layers, and assets it touched) in one click.

### Family D — Engine-Specific Multi-Stage Pipeline & Private Polish Loops
1. **Transparent Stage Progress (Tailored to the Engine):** Every engine exposes its own meaningful pipeline stages in plain language:
   - *Brushwork Storytelling:* `Reading Doodle & Motion → Clarifying Direction → Generating Illustration → Slicing Layers (Core ML / Qwen) → Interpreting Shapes, Depth & Style → Polishing (Pass 2 of 3) → Streaming to Live Canvas`.
   - *WGSL / Metal Shader:* `Drafting Shader → Compiling GPU Targets → Verifying Motion → Tuning Sweet Spots`.
   - *Paperclip UI:* `Inspecting Components → Applying Layout & Tokens → Verifying Visual Fit`.
2. **Private Self-Critique / Polish Loop ("Don't Flash Half-Baked Garbage"):** An agent can iterate multiple times behind the scenes — generating, rendering, visually critiquing its own output, adjusting composition/colors/dot density/depth — while the user sees calm, collapsible step progress (and optional opt-in *"Peek at drafts"*), landing only the polished result on the live canvas.
3. **Mid-Flight Steering & Cooperative Stop:** While a multi-stage pipeline is mid-run, the user can steer the next stage (*"make the sky stormier"*) without throwing away completed stages, or click **Stop** to halt cleanly at the next safe boundary.
4. **Stage-Level Caching & Remix:** Changing a downstream dial (e.g., Brushwork impasto or wind speed) updates instantly at 60fps; replacing only the input doodle re-runs illustration & slicing while **inheriting** all previously approved style choices, palette, and motion settings.

### Family E — Capability Negotiation & Graceful Degradation ("Boolean Feature Flags")
1. **Host Surface Feature Advertisement:** Every host app announces what UI affordances it can render (e.g., *Dotwork Studio*: doodle board, motion paths, visual gallery, layer slicer, live hover preview, spotlights, cursors; *Mothership*: multi-agent huddles, multiple-choice prompts, approvals, attachments; *Omono*: calm prose, quick-reply chips, file drops, change log; *CLI*: plain text).
2. **Participant Ability Advertisement:** Every connected participant announces what it can do (e.g., *can interpret doodles*, *can run Brushwork illustration/slicing*, *can ask structured prompts*, *can stream work steps*, *can respond to Stop*, *read-only observer*).
3. **Guaranteed Plain-Text Fallback:** Any rich UI card (multiple choice, slider, gallery, layer strip) always carries a clear plain-text fallback so simpler apps (like Omono) and simpler agents never crash or show broken empty boxes.

### Family F — Multiplayer Presence & Respectful Co-Editing
1. **Live Ephemeral Presence (Auto-Expiring):** Live cursors, hover highlights, active selections, per-thread typing indicators (stage pins, main chat, or DMs), fleeting cursor chat bubbles (`/`), canvas spotlights, Follow Mode (with follower awareness), and read watermarks (*"Seen by Nova"*).
2. **Mechanical Respect for Human Taste:** User-locked dials, locked layers, and manually tweaked elements are visibly respected — an agent proposing a dramatic polish either preserves locked elements or stages a preview for explicit approval.

---

## 3. End-to-End User Flows (Happy Paths & Recovery Paths)

### Flow 1 (Flagship) — Brushwork Storytelling: Doodle to Polished Layered Scene
1. **Doodle & Motion Intent:** Creator opens a blank Brushwork storybook scene in Dotwork Studio, switches to the **Doodle Overlay**, sketches a quick sailboat on waves beneath a moon in 8 seconds, and draws a swirling **Motion Path** arrow across the sky for fireflies/wind.
2. **Conversation Start (Any Agent):** Creator drops a pin (or writes in main chat / Mothership): *"Turn this into a moody night crossing scene."* The connected agent (whether in-app, Claude, Codex, or a Mothership designer dot) receives the live doodle image, motion curve geometry, current canvas state, and the Brushwork engine's available knobs/capabilities via Studio.
3. **Targeted Clarification (Not an Interrogation):** Seeing real ambiguity in the rough doodle, the agent sends **one compact prompt card** with sensible defaults pre-highlighted:
   - *Art style:* `Gouache storybook (Recommended)` | `Woodblock ink` | `3D paper-cut diorama`
   - *Doodle fidelity:* Slider defaulting to `65% — Keep layout & silhouette, elevate detail`
   - *Scene depth:* `Layered 2.5D parallax` | `Flat painterly` | `3D volumetric`
   - Plus a 1-click **"Go with defaults"** button.
4. **Answer Locked In:** Creator picks `Gouache storybook` + `Layered 2.5D parallax` and clicks **Continue**. The prompt card locks in place showing the chosen answers for all participants.
5. **Engine-Encapsulated Multi-Stage Pipeline (Progress Visible, Canvas Calm):**
   - *Stage 1 (Illustrate):* Agent generates 2–3 visual direction takes from the doodle + chosen style (optionally pausing for a 1-click Visual Gallery pick, or proceeding with the strongest take if user chose *"Surprise me"*).
   - *Stage 2 (Slice Layers):* Chosen illustration passes through **macOS Core ML / Qwen** layer decomposition, splitting cleanly into `sky-moon`, `distant-sea`, `sailboat`, `foreground-waves`, and `fireflies`.
   - *Stage 3 (Interpret Shapes, Depth & Motion):* An artistic interpretation pass inspects each layer's shapes, palette, and the creator's doodled motion swirl — mapping each layer onto Brushwork's real knobs (painterly dot density, depth plane, 3D/flat treatment, wind/river flow curve).
   - *Stage 4 (Private Self-Critique Polish):* Behind the scenes, the agent renders frames, critiques balance/contrast/motion across 2–3 quiet cycles, and tightens spacing, dot brushwork, and transitions — **without flashing ugly intermediate drafts onto the creator's screen**.
6. **Real-Time Delivery via Studio IO:** Polished scene definition, layer assets, and motion rules stream to Studio in real time. Studio validates, persists them into the project, hides/dims the raw doodle overlay (keeping it toggleable!), and renders the living 60fps scene right in front of the creator — attaching a server-minted **Undo** chip and a collapsible step summary in the thread.
7. **Post-Render Refinement:** Creator clicks the `sailboat` layer, notices one edge cut slightly too wide, circles it with the doodle pen, and says *"tighten the boat cutout and slow the moon shimmer."* Only the affected slice & motion knob re-run — the rest of the painting stays untouched.

### Flow 2 — Same Agent Across Dotwork, Mothership & Omono (Graceful Degradation)
1. **In Dotwork:** Agent sees `doodleBoard: true, visualGallery: true, promptCards: true, spotlights: true`. It asks a visual multiple-choice question, shows 3 thumbnail takes, and spotlights the sailboat.
2. **In Mothership:** The same agent joins a multi-agent huddle with a Copywriter dot. Surface announces `promptCards: true, attachments: true, spotlights: false`. The agent attaches PNG previews as blobs and uses multiple-choice cards without emitting canvas spotlights.
3. **In Omono:** The same agent helps inside a research folder drawer. Surface announces `quickReplies: true, attachments: true, promptCards: false, visualGallery: false`. The agent asks cleanly in prose with 3 clickable `Choices` chips — zero broken UI, zero protocol errors.

### Flow 3 — Multi-Agent Mothership Team on One Live Studio Canvas
1. Creator opens a Dotwork Surface inside Mothership and assigns two specialist dots: **Illustrator** and **Motion Director**.
2. Creator doodles a harbor + wave curve. Both dots appear in Dotwork Studio with distinct colors and live cursors.
3. **Illustrator** claims the visual layers (`sky`, `harbor`, `boat`), runs the illustration + slicing stages, and streams steps.
4. **Motion Director** claims the motion/transition curves (`wind`, `river`, `fireflies`) and tunes natural springs — neither dot collides with the other's edits, and the creator can **Undo** either dot's group independently or **Follow** either dot live.

### Flow 4 — Mid-Pipeline Interruption, Steering & Recovery
1. During *Stage 2 (Slicing Layers)*, creator types: *"Actually make it dawn with warm peach light instead of midnight."*
2. Instead of silently ignoring it or trashing the session, the agent acknowledges the steer at the next stage boundary, adjusts the palette/lighting interpretation, and finishes cleanly.
3. Alternatively, creator clicks **Stop** during *Pass 2 of 3* of self-critique: the agent halts within one step, clears its pulsing indicator, and asks whether to keep Pass 1's draft or discard completely.

### Flow 5 — Human-Only Co-Authoring (Zero AI Present)
1. Two human designers open the same Dotwork project.
2. Designer A turns on the **Doodle Overlay**, sketches an alternate nav layout, pings Designer B with a **Spotlight**, and drops a 2-option **Poll / Multiple-Choice** pin: *"Sidebar left or floating dock?"*
3. Designer B sees Designer A's live cursor, doodle strokes, and spotlight, clicks `Floating dock`, and both move on — proving every affordance makes sense even with zero AI.

### Flow 6 — Sleep / Disconnect Mid-Pipeline & Clean Resume
1. Creator starts a heavy doodle → illustration → Qwen slicing pass, then closes their laptop lid for 3 minutes.
2. On wake, the Studio tab reconnects, replays every missed durable step and final result (or resumes watching if still running), shows the completed live canvas + **Undo** chip, and never leaves a ghost `"Working…"` spinner.

---

## 4. Adversarial & Edge Scenarios

| # | Scenario | Expected User-Visible Behavior |
|---|---|---|
| **E1** | **Silent chicken-scratch doodle** (creator doodles 4 lines and says *"go"* with zero context) | Agent asks 1 short, high-leverage clarifying card with a *"Just interpret it creatively"* option — never hallucinates silently *and* never stalls forever waiting for an essay. |
| **E2** | **Ambiguous motion arrow vs. drawn object** (creator draws a curved line — is it a river, a snake, or a wind direction arrow?) | Distinct visual affordance between **Sketch Ink** and **Motion Arrow** on the doodle overlay; if ambiguous in Sketch Ink, agent explicitly clarifies before baking motion. |
| **E3** | **Self-critique runaway loop** (agent keeps polishing for 12 rounds burning tokens/time) | Hard per-turn iteration ceiling (e.g., max 3–4 private critique cycles) with visible counter (`Polish 2/3`); exceeding cap requires explicit user **"Keep polishing"** click. |
| **E4** | **Two participants click different answers on the same Multiple-Choice card simultaneously** | Deterministic first-wins lock (or explicit multi-voter tally when `multiSelect`/poll); UI never flickers between two conflicting selections. |
| **E5** | **Agent sends a rich card the host app doesn't support** (e.g., Visual Gallery sent to Omono or CLI) | Graceful degradation to the mandatory plain-text `text` fallback + numbered options / attachment links; zero blank cards or crashes. |
| **E6** | **User manually edits or locks a dial/layer while an async pipeline is mid-flight** | When the pipeline finishes, locked fields and concurrent human edits are mechanically preserved (never clobbered), and any conflict surfaces clearly as a preview/option instead of silent overwrite. |
| **E7** | **External agent crashes after slicing 4 of 5 layers** | Backend TTL expires the `"Working…"` spinner cleanly, marks the interrupted step as failed/stopped, leaves the live canvas untouched at its last committed state, and offers **Retry**. |
| **E8** | **ML provider unavailable** (Qwen API down or rate-limited while macOS Core ML is available) | Pipeline falls back cleanly to local macOS Core ML (or tells the user transparently with a 1-click fallback choice) instead of an opaque 500 error. |
| **E9** | **Bad layer slice** (boat and water accidentally merged into one cutout) | User can isolate and re-slice *just* that region (via lasso/scribble hint) without re-running the illustration or losing tuned motion/color knobs. |
| **E10** | **Remote agent attempts direct filesystem write** (e.g., Codex editing `.pc` on disk while connected to Studio) | Studio remains authoritative: external disk edits route through the `p:filesystem` participant with AST lowering / `epoch` guard so remote state and live canvas never split-brain. |
| **E11** | **Stale prompt answered 10 minutes later after canvas completely changed** | Stale/superseded prompt cards clearly show *"Superseded — canvas updated"* (or let the user re-submit as a fresh message) instead of triggering a destructive outdated mutation. |
| **E12** | **Doodle clutter vs. remix memory** | Once a doodle produces rendered art, the doodle overlay auto-dims or hides so the user sees clean art — *without* deleting the original doodle, so re-opening the doodle layer or remixing later still has the exact source strokes. |

---

## 5. Behavioral Quirks & "Must Never Happen" Invariants

1. **Private polish stays private:** Background self-critique iterations must **never** strobe broken half-rendered states onto the user's live stage unless the user explicitly opts in to *"Watch live drafts"*.
2. **Doodle is intent, not pollution:** Doodles live on a dedicated communication/input layer — never baked permanently into the finished artwork unless the creator explicitly chooses *"Keep raw doodle linework"*.
3. **One compact interview, never 20 questions:** Clarifying prompts should batch related questions into a single scannable card with recommended defaults and a 1-click escape hatch (*"Use defaults"*).
4. **No dead UI affordances:** Never show a button, picker, or tool that the active engine or connected participant cannot fulfill; conversely, never fail when a capability flag is `false`.
5. **Studio owns all committed IO:** External agents (Claude, Codex, Mothership) stream proposals, assets, and mutations *to* Studio; Studio validates, commits, persists, updates live renderers, and mints reversible **Undo** entries.
6. **Every creative leap is 1-click reversible:** Even a 5-stage doodle → illustration → slice → depth → polish run lands as a single atomic reversible group — one click on **Undo** restores the exact pre-run state.
7. **Text fallback is sacred:** Every rich interactive block (multiple choice, slider, gallery, layer strip) must remain intelligible if read purely as plain text (in Omono, a CLI, a transcript, or a simpler agent).
8. **Human edits beat background automation:** If a creator tweaks a dial, moves a layer, or locks a property while an agent is mid-flight, the creator's edit wins by default.
9. **Stop means stop:** Clicking **Stop** immediately signals cancellation across the channel, halts further pipeline stages / polish loops, and leaves the workspace clean — never stuck in `"Working…"`.
10. **No surprise camera hijacks:** An agent working on another page, scene, or layer must never yank the user's viewport away unless the user is explicitly in Follow Mode or clicks a spotlight/pin.
11. **Engine pipelines stay encapsulated:** Studio and the multiplayer protocol never hardcode Brushwork's ML stages (Core ML / Qwen / dot-sampling); each engine declares its own pipeline stages, medium inputs, and capabilities so future engines (3D, audio-reactive, comic panels, web UI) plug in with zero core changes.
12. **Zero agent-vs-human privilege leaks:** Any participant capability (like emitting a prompt card or gallery) is governed by declared capabilities and workspace policy — never by hardcoded `"isAgent"` branches.
