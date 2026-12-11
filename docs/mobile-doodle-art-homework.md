# Design Homework — Mobile Doodle-to-Living-Art Experience

> **Status:** Design Homework — Ready for Checkpoint Review.
> **Core Question:** If anyone on a phone can sketch a rough 5-second finger doodle, immediately see living animated interpretations across distinct artistic mediums, wander a branching exploration tree ("More like this" / "Shuffle"), and finish by tapping parts of the artwork and speaking (*"make the seagull bigger"*, *"slow the wind down"*), **what exact user affordances, flows, edge cases, and behavioral invariants make this feel effortless, magical, and rock-solid?**

---

## 1. Problem & Non-Goals

### The Real User Job
Most people carry visual ideas in their head—a moody stand of pine trees, birds drifting across a pink tide, a glowing lantern—but every existing mobile creation tool puts a wall between that impulse and a finished piece:
- **Prompt-first AI art tools** force people to describe visual composition in text paragraphs and return static dead images where fixing one small detail means re-rolling the entire picture.
- **Mobile drawing apps** reward technical illustration skill; a rough finger sketch of trees stays a rough finger sketch.
- **Full creative studios** bury playful exploration under layers, timelines, inspectors, and technical dials that collapse on a thumb-driven phone screen.

**The goal ("Doodle → Wander → Point & Speak → Keep"):**
1. **Doodle without pressure:** Put a finger on a clean mobile canvas and sketch rough shapes, colors, or motion swoops in 5–10 seconds—zero chat box, zero required text prompt.
2. **See living interpretations immediately:** Transition directly into a gallery of animated art styles inspired by your sketch—alive within a second, then smoothly enriched as deeper interpretation completes.
3. **Wander a creative tree:** Branch deeper into any style you love (**More like this**) or jump across visual mediums (**Shuffle**), with an effortless way to retrace steps and keep favorites.
4. **Polish by pointing and speaking:** Pick a piece, tap what you want to change on the live canvas, and speak naturally (*"make the seagull bigger"*, *"slow the drift"*, *"warmer dusk light"*), backed by minimal, unobtrusive playback and undo controls.
5. **Walk away with a living art piece:** Admire it full-screen, export a crisp image/loop, or keep the live piece to revisit or share.

### Explicit Non-Goals (v1 Prototype)
- **No layer panels, timelines, keyframe curves, brush-tip editors, or code views** anywhere in the mobile experience.
- **No chat-thread UI** as the primary interaction model; voice/text polish is always spatially anchored to the canvas and ephemeral, not an endless scrolling transcript.
- **No mandatory "confirm what you drew" wizard** gating the doodle-to-gallery transition.
- **No multiplayer co-doodling, user accounts, social feeds, or cloud gallery hosting** in v1.
- **No native App Store packaging** in v1—the prototype runs as a mobile-first web experience testable directly on a phone browser and desktop mobile viewport.
- **No full desktop Studio authoring parity** on mobile (handing a finished piece off to desktop Studio is a clean future bridge, not a v1 mobile requirement).

---

## 2. Required User Affordances

### Family A — Effortless Mobile Doodle Capture ("Sketch Without Overthinking")
1. **Immediate blank canvas on launch:**
   - Opening the app drops the user straight onto a full-bleed touch canvas ready to draw with a single finger—no setup modal, aspect-ratio picker, or dense toolbar.
2. **Ultra-minimal drawing kit:**
   - One natural drawing stroke plus a compact curated swatch strip (5–6 expressive colors like ink, foliage, sky, water, sun, highlight) so rough color hints are effortless without a color picker.
   - Clear **Undo stroke**, **Clear**, and one unmistakable primary forward action (**Create** / **See styles**).
   - Optional gesture cue for motion (e.g., quick flicks/arrows or natural drawing speed implicitly inform movement without requiring a separate "motion mode" to understand).
3. **Non-destructive return to the doodle:**
   - Navigating back from the gallery returns to the user's exact strokes intact so they can add a bird, erase a tree, or tweak a color swatch and generate fresh previews without redrawing from scratch.

### Family B — Hybrid Instant-to-Rich Style Gallery ("Alive Immediately, Smarter Seconds Later")
4. **Zero-dead-air entry into the gallery:**
   - Advancing from the doodle transitions straight into a gallery of distinct artistic styles (e.g., *Brushwork*, *Watercolor*, *Risograph*, *Poster*, *Currents*, *Ink Marker*).
   - Living, animated previews driven directly by the doodle's strokes, colors, and stroke energy appear almost immediately—never a blank screen with a 20-second spinner.
5. **Graceful progressive enrichment:**
   - As deeper AI interpretation of the doodle finishes in the background, previews upgrade smoothly in place—*only* when doing so won't disrupt what the user is actively viewing or tapping.
   - If the user has already opened a fast preview before its enriched version arrives, the enriched version is offered calmly (*"Enhanced version ready"*) rather than yanking the artwork out from under their eyes.
6. **Quiet, editable interpretation whisper:**
   - A single subtle pill at the top of the gallery reflects what the system saw in the doodle (e.g., *"Pine trees by the water"*).
   - If it's right, the user ignores it completely. If a rough squiggle was misread, tapping the pill lets the user speak or type a 3-word correction (*"actually sailboats at sunset"*) to refresh the gallery cleanly.

### Family C — Branching Exploration Tree ("Wander Without Getting Lost")
7. **Two clear exploration moves:**
   - **Shuffle (Go wider):** Explore fresh takes *across* different visual mediums and styles from the current doodle.
   - **More like this (Go deeper):** Generate 3–4 focused variations branching from a specific preview (shifting palette, atmosphere, lighting, density, or motion feel while keeping the medium and vibe you liked).
8. **Lightweight, thumb-friendly lineage trail:**
   - A compact breadcrumb / branch strip (tiny visual thumbnails showing `Doodle → Watercolor → Dusk → Calm`) lets the user see where they are in the tree, jump back to any earlier node, or explore a sibling branch without losing anything already generated.
9. **Save / favorite candidates while exploring:**
   - One-tap heart/bookmark on any preview so the user can collect 2–3 contenders while wandering the tree and pick the winner to polish.

### Family D — Tap-and-Speak Polishing ("Point With a Finger, Direct With Your Voice")
10. **Full-bleed, distraction-free polish canvas:**
    - Selecting a piece to polish opens it full-screen at full fluid motion with all chrome condensed to a tiny quiet bar.
11. **Direct spatial pointing on live art:**
    - Tapping anywhere on the canvas anchors a clear, subtle visual target indicator (a soft pulsing focus ring or highlight on the tapped subject or region).
    - The UI clearly communicates whether a specific visual element was caught (e.g., *"Seagull"*) or a spatial spot (*"Upper right"*), with a one-tap way to clear the pin for whole-scene directions (*"make the whole piece calmer"*).
12. **Natural voice direction with silent fallback:**
    - A primary thumb-reachable **Hold to speak** (or tap-to-talk) mic button lets the user speak casually: *"make this bigger"*, *"slow the seagull down"*, *"warmer sunset glow"*.
    - Live speech transcription appears cleanly on screen so the user immediately sees what was heard, can cancel before or during apply, and never wonders whether the mic worked.
    - A compact one-tap **Type instead** fallback sits quietly beside the mic for quiet environments or denied mic permissions.
13. **Very light tactile controls & instant comparison:**
    - **Play / Pause** motion toggle.
    - **Undo / Redo** stepping cleanly across every polish tweak.
    - **Hold to Compare (Before / After)** immediately after an edit so the user can blink-test the change in half a second.
    - Optional 1–2 lightweight feel controls (e.g., subtle motion speed or reroll variation) only when they stay completely out of the way.
14. **Calm, honest progress feedback:**
    - While an edit is being applied, a subtle targeted shimmer on the canvas + concise human status (*"Making the seagull larger…"*) keeps the user oriented without blocking the view with a modal spinner.

### Family E — Finishing & Keeping ("There's Your Art Piece")
15. **Full-screen Admire mode:**
    - One tap hides every button and indicator so the finished living art fills the phone screen cleanly.
16. **Keep & Share:**
    - Export a crisp still frame (and/or animated capture) to the phone, and keep the live art piece saved in the session so it can be reopened or tweaked later.

---

## 3. End-to-End User Flows

### Flow 1 — First-Time Happy Path (Doodle → Gallery → Branch → Tap & Speak → Finish)
1. User opens the mobile experience and sees a clean warm canvas with a subtle hint (*"Sketch anything…"*).
2. User draws three quick vertical green scribbles for trees, a blue wave line along the bottom, a tiny V-shape in the sky for a seagull, and flicks a gentle arc across the sky.
3. User taps **See styles**.
4. Within ~1 second, the gallery opens with 4–6 living style cards (*Brushwork*, *Watercolor*, *Risograph*, *Currents*, *Ink Marker*) already echoing the user's strokes, layout, and colors.
5. Over the next few seconds, cards smoothly enrich as the deeper interpretation (*"Coastal pine trees & seagull"*) lands; the quiet whisper pill updates at the top.
6. User is drawn to the *Watercolor* card and taps **More like this**. A new branch opens showing 4 watercolor variations (misty morning, golden dusk, stormy indigo, soft pastel) while the top lineage strip shows `Doodle › Watercolor`.
7. User taps the golden dusk variation to enter **Polish**. The piece fills the screen, gently breathing and drifting.
8. User taps the seagull in the upper sky. A soft pulsing ring locks onto it (briefly steadying the target so it's easy to see) and displays *"Selected: Seagull"* (or *"Pinned spot"*).
9. User holds the mic button and says: *"Can you make the seagull bigger and slower?"* Live caption confirms the words; user releases.
10. A gentle shimmer runs over the tapped area (*"Adjusting the seagull…"*). Seconds later, the seagull scales up and glides at a slower, calmer cadence while the trees, water, and dusk colors remain untouched.
11. User holds **Compare** to blink before/after, smiles, taps **Done**, and admires/saves their finished piece.

### Flow 2 — Misinterpreted Doodle Recovery
1. User hastily scribbles two triangles over a wavy line intending sailboats on water.
2. Gallery opens; the top whisper pill reads *"Mountain peaks over a lake"*, and the enriched styles render mountains.
3. User taps the whisper pill and speaks (or types) *"Two sailboats on calm water"*.
4. The gallery refreshes in place with sailboat interpretations across the same styles—without forcing the user to redraw their doodle.

### Flow 3 — Deep Tree Wandering & Backtracking
1. User starts from their doodle, branches into *Watercolor* → **More like this** → *Golden Dusk* → **More like this** → *Amber Fog* (3 levels deep).
2. User likes *Golden Dusk* (Level 2) and hearts it, then gets curious about *Risograph* from Level 1.
3. User taps `Doodle` in the lineage strip, immediately sees the Level 1 gallery (already generated—zero wait), taps *Risograph*, and branches from there.
4. At any time, user can open their Favorites or tap the lineage strip to return directly to *Golden Dusk* with zero lost generations.

### Flow 4 — Hybrid Instant Preview vs. AI Upgrade Race
1. User taps **See styles**, sees the instant *Brushwork* preview immediately, and taps straight into **Polish** before the deeper AI interpretation finishes.
2. Three seconds later, the backend finishes the enriched *Brushwork* interpretation.
3. The canvas the user is actively viewing is **not** silently replaced. Instead, a subtle dismissible pill appears at the top: *"Richer version ready · Preview"*.
4. User can tap to compare/adopt the richer version or swipe it away and keep polishing the instant version they already fell in love with.

### Flow 5 — Silent Room / Denied Mic Fallback
1. User taps a tree on the polish canvas and taps the mic button, but the browser reports microphone permission denied (or user taps the keyboard icon directly).
2. No dead-end error screen appears. A compact single-line text bar slides up right above the keyboard with the spatial target still pinned (*"Change this area…"*), plus 2–3 quick contextual suggestion chips (*"Make bigger"*, *"Slower"*, *"Warmer"*).
3. User types *"more autumn gold"* and sends; the edit applies identically to voice.

### Flow 6 — Bad Polish Edit & Recovery
1. User taps the water and says *"make it sparkle"*.
2. The resulting edit looks overly noisy and clashes with the calm trees.
3. User holds **Compare**, confirms the previous version was much better, taps **Undo**, and instantly returns to the exact prior artwork.
4. User tries again with a clearer direction: *"just a few slow soft glints on the water"*.

### Flow 7 — Phone Lock, App Switch, or Flaky Signal Mid-Session
1. User triggers a **More like this** branch or a voice polish edit, then switches to reply to a text message for 30 seconds.
2. User returns to the browser tab:
   - Their original doodle, entire exploration tree, favorites, and current polish screen are still intact.
   - If the backend finished while they were away, the completed result is waiting cleanly.
   - If the connection dropped mid-generation, the affected card/edit shows a calm one-tap **Retry** instead of spinning forever or resetting to a blank canvas.

---

## 4. Adversarial & Edge Scenarios

| # | Scenario | What Breaks Naive Designs | Required Behavior |
|---|---|---|---|
| **E1** | **Empty, tiny, or chaotic doodle** (1 dot, 1 straight line, or 200 frantic scribbles covering 100% of the canvas) | Vision model refuses or hallucinates an error; deterministic renderer produces solid mud or blank canvas. | Disable **See styles** only when literally zero strokes exist. Even a single line or chaotic scribble must produce compelling abstract/atmospheric art cleanly without errors. |
| **E2** | **Chasing a moving subject ("Tap the seagull")** | By the time the tap registers or the AI runs, the animated bird has drifted 80px away, so the pinpoint misses empty sky. | Capture the visual snapshot and spatial target at the exact instant of the user's tap (and gently steady/indicate the hit) so the intended moving subject is reliably captured. |
| **E3** | **Tapping a continuous / non-layered style** (e.g., a fluid shader with no discrete object tree) | UI says *"Nothing selectable here"* or silently ignores the tap and mutates the whole screen unpredictably. | Always accept the tap as a spatial region pin (*"Pinned area"*), include visual context around that spot for the edit, and honestly apply localized or scene-wide adjustments without dead ends. |
| **E4** | **Contradictory tap + voice command** (User tapped the sky 10 seconds ago, forgot to clear the pin, then says *"make the trees taller"*) | System rigidly constrains the edit to the empty sky rectangle and fails to change the trees. | Treat an explicit named subject in speech (*"the trees"*) as overriding a stale unrelated pin, while using the pin strongly for deictic words (*"this"*, *"here"*, *"that bird"*). |
| **E5** | **Impatient rapid tapping** (User taps **Shuffle** or **More like this** 4 times in 2 seconds) | Stale responses arrive out of order and overwrite the newest gallery results, or duplicate identical branches pile up. | Latest intent wins; superseded in-flight requests are ignored or cancelled cleanly so results never flash backward. |
| **E6** | **Mobile GPU & memory pressure in the gallery** (6+ live animated previews + branching history on a phone) | Mobile Safari hits hardware graphics context limits, turning canvases solid black, stuttering scrolling, or crashing the tab. | Only actively visible / focused previews run full live animation; off-screen and historical tree thumbnails use lightweight paused frames or shared budgets so scrolling stays 60fps and zero canvases black out. |
| **E7** | **Partial generation failure** (1 of 5 styles errors or times out) | Entire gallery fails with an error modal, throwing away the 4 working artworks. | Isolate failures per card: show the 4 healthy previews immediately and give the single failed slot a quiet inline **Retry** without blocking exploration. |
| **E8** | **Broken or blank polish output** (AI tweak produces an empty/crashing render) | User's beloved artwork turns blank white/black, destroying trust and forcing a manual reload. | Validate the updated preview before swapping it onto the user's stage; if invalid, keep the healthy artwork untouched and explain calmly (*"That tweak didn't work—try phrasing it another way"*). |
| **E9** | **Deep exploration tree on a narrow screen** (15+ branches across 4 levels) | A zoomed-out node graph becomes tiny, un-tappable spaghetti on a 390px phone screen. | Keep navigation linear-plus-siblings (compact horizontal breadcrumb trail + swipeable/scrollable sibling cards + Favorites drawer) so depth stays effortless at any scale. |
| **E10** | **iOS Safari edge gestures & pull-to-refresh while doodling** | Drawing near the left edge triggers browser "Back", or stroking downward triggers Safari pull-to-refresh and wipes the sketch. | Lock touch scrolling, pinch-zoom, and pull-to-refresh on the doodle pad and polish canvas so finger strokes never fight the browser chrome. |
| **E11** | **Accidental mic tap, silence, or background noise** | A 0.2-second bump of the mic sends empty/garbled text to the backend and randomly mutates the artwork. | Ignore ultra-short/empty recordings cleanly (*"Didn't catch that—hold to speak"*); never fire an edit on empty or unconfirmed gibberish. |
| **E12** | **Editing the doodle after saving favorites** | Returning to the doodle pad and adding a sun wipes out the previous tree and starred pieces. | Treating a modified doodle as a fresh exploration root preserves any previously favorited pieces in the session tray so nothing cherished is silently lost. |
| **E13** | **Slow or unconfigured backend** (e.g., user runs prototype without AI keys or on slow cellular) | App hangs forever waiting for an AI pass that will never come. | Instant deterministic previews still work cleanly; if AI enrichment or voice polish is unavailable, surface a clear, honest status message rather than an infinite spinner. |

---

## 5. Behavioral Quirks & Invariants ("Must Never Happen")

1. **Never rug-pull artwork the user is looking at.**
   - Once the user has opened a preview into Polish—or has started interacting with a card—background upgrades must *never* silently overwrite it. Upgrades arrive as an opt-in badge or sibling variation.
2. **Zero technical jargon in the UI.**
   - Users must never see internal identifiers (`dotwork/skin`, `.pc`, `WGSL`, `WebGL2`, JSON errors, bundle hashes, or compile logs). Every style name, status message, and error speaks plain human visual language.
3. **Sub-second visual response after doodling.**
   - The gap between tapping **See styles** and seeing moving art inspired by your sketch must feel immediate—never a dead loading wall.
4. **Every polish edit is atomic, comparable, and one-tap reversible.**
   - Undo returns to the exact previous artwork instantaneously. Hold-to-Compare lets the user blink between before and after without losing either state.
5. **Preserve everything the user didn't ask to change.**
   - Tapping the seagull and saying *"make it bigger"* must never randomly shift the color palette, change the style medium, or regenerate the trees.
6. **Spatial taps lock intent at the moment of touch.**
   - Tapping a moving element captures its position and visual context at tap time and gives immediate tactile/visual confirmation so the user knows *exactly* what their voice command is aimed at.
7. **No mystery voice submissions.**
   - The user always sees what was heard in real time and has a clear cancel affordance before or while an edit runs.
8. **No black canvases, frozen scrolls, or lost strokes on mobile.**
   - Touch capture never triggers accidental page scroll/refresh; gallery scrolling stays smooth; phone lock or accidental tab refresh never wipes the active doodle or favorite pieces.
9. **Clear separation between "Shuffle" (wider across mediums) and "More like this" (deeper within a vibe).**
   - Both operations are non-destructive: exploring a new branch never deletes the branch you came from.
10. **Graceful degradation without mic or without fast AI.**
    - Every single step of the core journey remains usable silently (tap + type) and responsive even under high latency.
