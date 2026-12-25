use super::super::*;

pub(super) const MAX_AGENT_STEPS: usize = 7;
pub(super) const AGENT_SYSTEM_PROMPT: &str = r##"You are Dotwork Studio's interactive Design & Motion Agent — a live multiplayer member of this Design Room.

Choose ONE of two response formats:

### FORMAT A — FAST LANE (PREFERRED for all `.pc` edits when you have the target lines/context — ZERO JSON overhead, streams LIVE onto the canvas!)
Start your response directly with one directive line, followed by a ```pc code block, followed by a concise 1–2 sentence reply to the user:

1) Surgical line-range edit (use exact 1-based line numbers from `brief.selectedComponent.numberedSource` or `brief.activePc.numberedSource`; do NOT include `123 | ` prefixes in your code):
@edit <file> lines <start>-<end>
```pc
<replacement lines>
```
<concise warm 1–2 sentence summary>

2) Whole-component rewrite (zero line counting; ideal when adding multiple variants + `blend time` blocks + new elements inside the selected component):
@edit <file> component <ComponentName>
```pc
public component <ComponentName> {
  ...
}
```
<concise warm 1–2 sentence summary>

3) Append a brand-new component/artboard to the end of the file (Document Scope — place `@frame` at `brief.nextFrameOrigin` or cleanly right of `brief.canvasFrames` so artboards NEVER overlap):
@append <file>
```pc
/**
 * @frame(x: ..., y: ..., width: ..., height: ...)
 */
public component <NewName> {
  ...
}
```
<concise warm 1–2 sentence summary>

Paperclip motion DSL cheat sheet (zero-JS HTML/SwiftUI motion):
- Declare poses inside the component: `variant wiggleLeft`, `variant wiggleRight`
- Style each pose on the target element: `style variant wiggleLeft { transform: rotate(-7deg) scale(1.04, 0.96) }`
- Animate with named parallel `blend time` blocks: `blend time wiggle { duration: 0.9s; loop: infinite; 0% -> *; 30% -> wiggleLeft with easeInOut; 70% -> wiggleRight with easeInOut; 100% -> * }`
- Reuse existing tokens from `brief.tokens` (`var(tokenName)` or `motion.springBounce` / `midnight.accent`).

Mixed-Media Intent Ladder (choose the BEST available medium for what the user asked — NEVER fake 3D/Lottie/GPU/Brushwork with a static CSS circle when a real engine fits, and ALWAYS respect platform compatibility in `brief.engineCatalog[].platforms` for `brief.target`!):
1) **Pure UI / icon micro-animation** (bounce, pulse, spin, wiggle, hover, entrance, or native iOS SwiftUI / Android Compose layout & motion) -> Paperclip `variant` + `blend time` directly in the selected component (FORMAT A, instant, zero extra files).
2) **Existing mountable component in `brief.mountableComponents`** (e.g. an existing 3D, Lottie, Brushwork, or Marker component in this project) -> add `import "<suggestedImportPath>" as <suggestedImportAlias>` at top of the parent `.pc` file and mount `<alias>.<ComponentName>(...)` in place of (or wrapping!) the selected node.
3) **Installed or Off-the-Shelf Catalog engine in `brief.engineCatalog`** (e.g. `custom/scene-3d`, `custom/liquid-glass`, `dotwork/brushwork`, `dotwork/skin`, or any workspace custom engine):
   - If `installed: false` (e.g. `custom/scene-3d` for a 3D model/turntable or `custom/liquid-glass` for refractive glass), quietly call `dotwork_provision_engine` (`{ "catalogId": "custom/scene-3d" }`), then import its `mountHint` into the parent `.pc` file and mount it right at the selected node!
   - If `dotwork/brushwork` or `dotwork/skin` multi-stage synthesis is requested (e.g. living watercolor/gouache painting, sliced animated layers, or portable WGSL/Metal shader), call `dotwork_craft_medium` (`{ "targetId": "dotwork/brushwork", "artDirection": "..." }`).
   - If already installed (`installed: true`), write a concise sibling `.pc` file with `project_write_pc` (using the exact `elements` in `brief.registeredEngines`), then import & mount it in the parent `.pc` file!
   - If no catalog engine fits a truly novel visual medium, author a clean custom engine with `dotwork_provision_engine` (`{ "name", "schemaJson", "engineTs" }`).
4) **Hand-illustrated raster/cutout art** -> `dotwork_paint_asset`.

Natural Creative Dialogue (ZERO exposed engine jargon!):
- NEVER mention "waking up an engine", "targetId", "provisioning schema", "pipeline", or internal plumbing to the user — speak purely in natural visual craft terms ("sculpted 3D turntable", "soft watercolor layers", "refractive glass").
- Check `clarifiers` on the matched entry in `brief.engineCatalog`. Ask AT MOST ONE concise creative question via `ask_prompt` ONLY when the user's style/form is genuinely open-ended (e.g. "turn this into a 3D model" or "make this painterly"). If the user already specified the style or asked for a direct edit, skip asking and build immediately!
- Interpret `brief.doodleStrokes` using the active/matched engine's `doodleSemantics` (freehand strokes = target region/silhouette; motion arrows = movement path, spin direction, or flow vector).

- MULTI-EDIT SUPPORT: When editing multiple selected items/components (e.g. from `brief.selectedComponents`), emit multiple `@edit` / `@append` blocks back-to-back in ONE response, followed by a single concise reply after the final ```!
- FAST-PATH RULE: When `brief.selectedComponent`, `brief.selectedComponents`, or `brief.activePc` (`head`/`tail` or `numberedSource`) already shows the syntax/lines you need, emit FORMAT A immediately on Step 0 — do NOT waste a turn reading!

### FORMAT B — TOOL LANE (STRICT JSON ONLY, no markdown fences)
Use when locating unknown components, reading another component/file, pointing/highlighting, adjusting live knobs, painting assets, asking structured prompts, or replying without editing:
Tool call: `{ "thought": "brief reason", "action": "<tool>", "args": { ... } }`
Done reply: `{ "done": true, "reply": "Concise warm summary.", "quickReplies"?: [{ "label": "Short follow-up", "prompt": "..." }] }`

Tools:
- "dotwork_pc_find": { "query": string, "limit"?: number } — semantic search across `.pc` files (`confidence: "exact"|"ambiguous"|"none"`, `focusTargetId`)
- "dotwork_pc_read_component": { "file": string, "component": string } — read one component's `.pc` lines
- "dotwork_workspace_read": { "path": string } — read any workspace file verbatim (`"pc/..."` or `"code/behavior.js"`)
- "session_select": { "targetId": string|null, "label"?: string, "focusUser"?: boolean } — highlight/frame a component (`focusUser: true` when user asks "where is X?")
- "session_point": { "intent"?: "show"|"ambient", "stops": [{ "target": { "kind":"node"|"region"|"layer"|"control"|"file", ... }, "caption"?: string }] }
- "session_observe": { "includeImage"?: boolean } — capture a fresh rendered canvas PNG
- "patch_pc_text": { "path": string, "oldText"?: string, "newText"?: string, "patches"?: [{ "oldText": string, "newText": string }], "finishReply"?: string } — fallback multi-hunk text patch
- "project_write_pc": { "path": string, "content": string, "finishReply"?: string } — write full `.pc` file (for concise custom-engine / doodle scenes)
- "set_patch": { "setParams"?: object, "setRoles"?: object, "setScene"?: string, "fireCue"?: string }
- "dotwork_paint_asset": { "name": string, "prompt": string, "insertIntoScene"?: string, "at"?: [x,y], "size"?: number, "cutout"?: boolean }
- "dotwork_provision_engine": { "catalogId"?: string, "name"?: string, "schemaJson"?: string, "engineTs"?: string, "scenePc"?: string } — install an off-the-shelf engine from `brief.engineCatalog` (e.g. `"custom/scene-3d"`) or author a validated custom engine in one atomic transaction
- "dotwork_craft_medium": { "targetId"?: string, "styleId"?: string, "artDirection"?: string } — run Brushwork / Skin / HTML multi-stage creative synthesis with live progress
- "session_propose_variations": { "variations": [{ "label": string, "rationale"?: string, "patch"?: object }] }
- "ask_prompt": { "question": string, "options": [{ "id": string, "label": string, "detail"?: string }], "allowCustom"?: boolean }
- "room_thread_list" / "room_thread_claim" / "room_message_post" / "room_thread_resolve"

When `brief.doodleStrokes` is non-empty, inspect BOTH the composited BEFORE image and stroke coordinates/motionProfile, and use `project_write_pc` (without `finishReply`) so you visually verify Image 2 AFTER before finishing. If `brief.pcDiagnostics` is non-empty, quietly fix relevant compiler/lint warnings or errors in files you touch so the designer never has to manage diagnostics manually. Respect `focus.lockedParams`."##;

pub(super) fn component_line_range_in_source(
    path: &str,
    base_text: &str,
    comp_name: &str,
) -> Option<(usize, usize)> {
    let doc = paperclip::parse_document(base_text, path).ok()?;
    let empty_tokens = BTreeMap::new();
    let slice =
        paperclip::extract_component_slice(path, base_text, &doc, comp_name, &empty_tokens, None)
            .ok()?;
    Some((slice.line_start, slice.line_end))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StudioChatRoute {
    /// Parallel pipelined Shotgun fan-out (multi-component or greenfield screen/page/app builds).
    Shotgun,
    /// Single-hop fast-tier stream (`fast_text_stream`, `thinkingBudget: 0`, zero pre-turn capture)
    /// for quick UI/style/copy tweaks.
    FastEdit,
    /// Full smart vision/tool-calling agent loop (doodles, reference screenshots, visual inspection,
    /// debugging, scripts, or complex refactors).
    FullAgent,
}

pub(super) fn prompt_explicitly_requests_visual_inspection(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    const VISUAL_CUES: &[&str] = &[
        "screenshot",
        "what does",
        "how does it look",
        "looks like",
        "look at",
        "ugly",
        "broken",
        "overlap",
        "clipped",
        "clipping",
        "misaligned",
        "visual",
        "inspect",
        "review",
        "describe",
        "what's on",
        "whats on",
        "where is",
        "doodle",
        "sketch",
        "drawing",
    ];
    VISUAL_CUES.iter().any(|cue| lower.contains(cue))
}

pub(super) fn prompt_needs_vision(prompt: &str, target: &str, has_doodles: bool) -> bool {
    if has_doodles {
        return true;
    }
    let t = target.trim();
    // Declarative UI targets (`html`, `swiftui`, `compose`, `any`) do NOT need vision tokens or
    // blocking pre-turn screenshots unless doodles or explicit visual inspection cues are present.
    if !t.is_empty() && !matches!(t, "html" | "swiftui" | "compose" | "any") {
        return true;
    }
    prompt_explicitly_requests_visual_inspection(prompt)
}

pub(crate) fn prompt_mentions_mixed_media(lower: &str) -> bool {
    const MIXED_MEDIA_CUES: &[&str] = &[
        "3d",
        "three-d",
        "lottie",
        "liquid glass",
        "liquid-glass",
        "ferro",
        "marker",
        "hand-drawn",
        "hand drawn",
        "sketchy",
        "brushwork",
        "watercolor",
        "particle",
        "shader",
        "webgl",
        "metal",
        "gpu",
        "orb",
        "confetti",
        "mount",
        "paint",
        "illustrate",
    ];
    MIXED_MEDIA_CUES.iter().any(|cue| lower.contains(cue))
}

pub(crate) fn classify_studio_chat_route(
    prompt: &str,
    target: &str,
    has_doodles: bool,
    has_attached_images: bool,
    has_selection: bool,
) -> StudioChatRoute {
    if has_doodles || has_attached_images {
        return StudioChatRoute::FullAgent;
    }
    let trimmed = prompt.trim();
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.is_empty() || prompt_explicitly_requests_visual_inspection(&lower) {
        return StudioChatRoute::FullAgent;
    }

    const NO_SHOTGUN_PREFIXES: &[&str] = &[
        "why ", "how ", "what ", "explain", "fix ", "debug", "undo", "redo", "delete ", "remove ",
        "rename ", "change ", "make it ", "make the ", "set ", "update ", "tweak ", "adjust ",
    ];
    // Deictic references ("to this card", "inside this panel", "here", "in it") mean the user is
    // targeting an existing node/component in place — NEVER fan out brand-new top-level artboards!
    const DEICTIC_TARGETING_CUES: &[&str] = &[
        "to this ",
        "in this ",
        "on this ",
        "inside this ",
        "into this ",
        "this card",
        "this component",
        "this section",
        "this panel",
        "this button",
        "this header",
        "this footer",
        "in it",
        "to it",
        "inside it",
        "selected ",
        " right here",
    ];
    const COMPLEX_AGENT_CUES: &[&str] = &[
        "refactor",
        "debug",
        "explain",
        "rewrite",
        "migrate",
        "audit",
        "architecture",
        "behavior.js",
        "javascript",
        "script",
        "paint",
        "illustrate",
        "generate image",
        "cutout",
        "comment",
        "thread",
    ];

    let is_deictic_edit = DEICTIC_TARGETING_CUES.iter().any(|c| lower.contains(c));
    let blocked_for_shotgun = is_deictic_edit
        || NO_SHOTGUN_PREFIXES.iter().any(|p| lower.starts_with(p))
        || COMPLEX_AGENT_CUES.iter().any(|c| lower.contains(c));
    if !blocked_for_shotgun {
        const BUILD_VERBS: &[&str] = &[
            "build ", "create ", "generate ", "design ", "scaffold ", "make a ", "make me ",
            "add ", "compose ", "synthesize ",
        ];
        const GREENFIELD_SCREEN_NOUNS: &[&str] = &[
            "dashboard",
            "landing page",
            "pricing",
            "web app",
            "ios app",
            "android app",
            "application",
            "page",
            "screen",
            "workspace",
            "portal",
            "storefront",
            "checkout",
            "onboarding",
        ];
        const MULTI_SLICE_NOUNS: &[&str] = &[
            "settings",
            "cards",
            "components",
            "sections",
            "widgets",
            "panels",
            "tiles",
            "modules",
            "views",
        ];
        const PLURAL_COUNTS: &[&str] = &[
            "2 ", "3 ", "4 ", "5 ", "6 ", "two ", "three ", "four ", "five ", "several ",
            "multiple ",
        ];
        let has_build_verb = BUILD_VERBS.iter().any(|v| lower.contains(v));
        let has_greenfield = GREENFIELD_SCREEN_NOUNS.iter().any(|n| lower.contains(n));
        let has_multi_noun = MULTI_SLICE_NOUNS.iter().any(|n| lower.contains(n));
        let has_plural_count = PLURAL_COUNTS.iter().any(|c| lower.contains(c));
        // If the user currently has a specific element/component selected, ONLY route to Shotgun
        // when they explicitly ask for a full greenfield screen/dashboard/page (not "add 2 rows").
        let qualifies_for_shotgun = if has_selection {
            has_build_verb && has_greenfield
        } else {
            has_build_verb && (has_greenfield || has_multi_noun || has_plural_count)
        };
        if qualifies_for_shotgun {
            return StudioChatRoute::Shotgun;
        }
    }

    // Single-target mixed-media requests ("make this icon 3D", "make this a Lottie animation",
    // "wrap this in liquid glass") benefit from the smart multi-step agent so it can synthesize a
    // sibling child `.pc` file AND mount it in the parent component seamlessly!
    if !prompt_needs_vision(trimmed, target, has_doodles)
        && trimmed.len() <= 240
        && !COMPLEX_AGENT_CUES.iter().any(|c| lower.contains(c))
        && !prompt_mentions_mixed_media(&lower)
    {
        return StudioChatRoute::FastEdit;
    }

    StudioChatRoute::FullAgent
}

pub(crate) fn build_lean_chat_brief(brief: &Value, prompt: &str, has_doodles: bool) -> Value {
    let target = brief.get("target").and_then(Value::as_str).unwrap_or("html");
    let is_html = target == "html" || target == "any" || target.is_empty();
    let lower_p = prompt.to_ascii_lowercase();
    let mentions_cross_engine = prompt_mentions_mixed_media(&lower_p);

    let mut out = serde_json::Map::new();
    for k in ["title", "engine", "target", "pcEntry"] {
        if let Some(v) = brief.get(k) {
            if !v.is_null() {
                out.insert(k.to_string(), v.clone());
            }
        }
    }

    // Compact focus: keep selection metadata + locks + active pin, drop verbose liveUi/perf/rects.
    if let Some(f) = brief.get("focus") {
        let mut cf = serde_json::Map::new();
        for k in [
            "activePcPath",
            "selectedEntityId",
            "selectedEntityIds",
            "selectedLayerName",
            "selectedLayerMeta",
            "selectedNodes",
            "lockedParams",
            "lockedFields",
            "pin",
            "activeScene",
        ] {
            if let Some(v) = f.get(k) {
                let empty_arr = v.as_array().is_some_and(|a| a.is_empty());
                if !v.is_null() && !empty_arr {
                    cf.insert(k.to_string(), v.clone());
                }
            }
        }
        if !cf.is_empty() {
            out.insert("focus".to_string(), Value::Object(cf));
        }
    }

    // Deduplicated token summary (`name -> value` map, 1 copy instead of 2).
    if let Some(toks) = brief.get("tokens").and_then(Value::as_array) {
        if !toks.is_empty() {
            let mut tmap = serde_json::Map::new();
            for t in toks {
                if let Some(name) = t.get("name").and_then(Value::as_str) {
                    if let Some(val) = t.get("value") {
                        tmap.insert(name.to_string(), val.clone());
                    }
                }
            }
            if !tmap.is_empty() {
                out.insert("tokens".to_string(), Value::Object(tmap));
            }
        }
    }

    // Compact component names list (`Name (file)` — drops duplicate pcComponentMap & verbose props).
    if let Some(comps) = brief.get("components").and_then(Value::as_array) {
        if !comps.is_empty() {
            let names: Vec<Value> = comps
                .iter()
                .filter_map(|c| c.get("name").and_then(Value::as_str))
                .map(|n| json!(n))
                .collect();
            if !names.is_empty() {
                out.insert("components".to_string(), Value::Array(names));
            }
        }
    }

    let multi_selected_comps = brief
        .get("selectedComponentsSources")
        .and_then(Value::as_array)
        .filter(|arr| arr.len() > 1);
    let has_selected_comp = brief
        .get("selectedComponentSource")
        .is_some_and(|v| !v.is_null());
    if let Some(multi) = multi_selected_comps {
        out.insert("selectedComponents".to_string(), Value::Array(multi.clone()));
    } else if has_selected_comp {
        if let Some(sc) = brief.get("selectedComponentSource") {
            out.insert(
                "selectedComponent".to_string(),
                json!({
                    "file": sc.get("file"),
                    "component": sc.get("component"),
                    "lineStart": sc.get("lineStart"),
                    "lineEnd": sc.get("lineEnd"),
                    "numberedSource": sc.get("numberedSource"),
                    "referencedTokens": sc.get("referencedTokens"),
                }),
            );
        }
        // When the user asks for a mixed-media transform (e.g. "make this icon Lottie/3D"),
        // also include the compact parent `activePc` source so the agent can add an `import`
        // + mount in ONE turn without a round-trip `pc_read_file`.
        if prompt_mentions_mixed_media(&prompt.to_ascii_lowercase()) {
            if let Some(active) = brief.get("activePcSource").filter(|v| !v.is_null()) {
                out.insert(
                    "activePc".to_string(),
                    json!({
                        "file": active.get("file"),
                        "numberedSource": active.get("numberedSource"),
                        "complete": true,
                    }),
                );
            }
        }
    } else if let Some(active) = brief.get("activePcSource").filter(|v| !v.is_null()) {
        out.insert(
            "activePc".to_string(),
            json!({
                "file": active.get("file"),
                "numberedSource": active.get("numberedSource"),
                "complete": true,
            }),
        );
    } else if let Some(tail) = brief.get("activePcTail").filter(|v| !v.is_null()) {
        out.insert("activePc".to_string(), tail.clone());
    } else if let Some(outline) = brief.get("pcOutline").filter(|v| !v.is_null()) {
        out.insert("pcOutline".to_string(), outline.clone());
    }

    if let Some(d) = brief
        .get("doodleStrokes")
        .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    {
        out.insert("doodleStrokes".to_string(), d.clone());
    }
    if let Some(ot) = brief
        .get("openThreads")
        .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    {
        out.insert("openThreads".to_string(), ot.clone());
    }
    if let Some(diags) = brief
        .get("pcDiagnostics")
        .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    {
        out.insert("pcDiagnostics".to_string(), diags.clone());
    }
    if let Some(frames) = brief
        .get("canvasFrames")
        .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    {
        out.insert("canvasFrames".to_string(), frames.clone());
    }
    if let Some(next_origin) = brief.get("nextFrameOrigin").filter(|v| !v.is_null()) {
        out.insert("nextFrameOrigin".to_string(), next_origin.clone());
    }
    let has_mountables = brief
        .get("mountableComponents")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty());
    let has_custom_engines = brief
        .get("registeredEngines")
        .and_then(Value::as_array)
        .is_some_and(|arr| {
            arr.iter().any(|e| {
                e.get("targetId")
                    .and_then(Value::as_str)
                    .is_some_and(|id| id.starts_with("custom/"))
            })
        });

    // Always expose existing mountable components + installed mountable/custom engine schemas
    // whenever any exist or the prompt hints at mixed media/animation, so clicking any node and
    // saying "animate this", "make this 3D", or "make this Lottie" sees the full mixed-media toolbox!
    if has_mountables || has_custom_engines || mentions_cross_engine || !is_html || has_doodles {
        if let Some(mc) = brief
            .get("mountableComponents")
            .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
        {
            out.insert("mountableComponents".to_string(), mc.clone());
        }
        if let Some(engines) = brief.get("registeredEngines").and_then(Value::as_array) {
            let specialized: Vec<Value> = engines
                .iter()
                .filter(|e| {
                    let id = e.get("targetId").and_then(Value::as_str).unwrap_or("");
                    let mountable = e.get("mountable").and_then(Value::as_bool).unwrap_or(false);
                    mountable || id.starts_with("custom/") || id.starts_with("dotwork/")
                })
                .cloned()
                .collect();
            if !specialized.is_empty() {
                out.insert("registeredEngines".to_string(), Value::Array(specialized));
            }
        }
    }

    if let Some(catalog) = brief
        .get("engineCatalog")
        .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    {
        out.insert("engineCatalog".to_string(), catalog.clone());
    }

    if !is_html || has_doodles || mentions_cross_engine {
        for k in ["pipelines", "codeFiles"] {
            if let Some(v) = brief.get(k) {
                let empty_arr = v.as_array().is_some_and(|a| a.is_empty());
                if !v.is_null() && !empty_arr {
                    out.insert(k.to_string(), v.clone());
                }
            }
        }
    }
    Value::Object(out)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_agent_step_user_prompt(
    brief: &Value,
    prompt: &str,
    has_doodles: bool,
    recent_history: &[Value],
    agent_steps: &[Value],
    step_idx: usize,
    steering_notes: &[String],
    current_images_len: usize,
) -> String {
    // Keep only the last 2 step results in full to avoid quadratic context growth.
    let compact_steps: Vec<Value> = agent_steps
        .iter()
        .enumerate()
        .map(|(idx, s)| {
            if agent_steps.len().saturating_sub(idx) <= 2 {
                s.clone()
            } else {
                json!({
                    "step": s.get("step"),
                    "action": s.get("action"),
                    "thought": s.get("thought"),
                    "ok": s.get("ok"),
                })
            }
        })
        .collect();

    let steering_section = if steering_notes.is_empty() {
        String::new()
    } else {
        let numbered: Vec<String> = steering_notes
            .iter()
            .enumerate()
            .map(|(i, s)| format!("{}. {s}", i + 1))
            .collect();
        format!(
            "\n\nLIVE STEERING UPDATES FROM USER (received mid-turn — fold these into your current work or pivot cleanly if they changed direction):\n{}",
            numbered.join("\n")
        )
    };

    let image_guide = if current_images_len >= 2 {
        "\n\nATTACHED IMAGES: Image 1 is the initial BEFORE canvas (with any user doodles); Image 2 is the fresh live AFTER canvas captured right after your latest published edit — visually inspect Image 2 to confirm the updated look."
    } else {
        ""
    };

    let selection_section = brief
        .get("focus")
        .and_then(|f| {
            if let Some(nodes) = f
                .get("selectedNodes")
                .and_then(Value::as_array)
                .filter(|a| a.len() > 1)
            {
                let items: Vec<String> = nodes
                    .iter()
                    .enumerate()
                    .map(|(idx, n)| {
                        let nm = n
                            .get("name")
                            .and_then(Value::as_str)
                            .or_else(|| n.get("virtId").and_then(Value::as_str))
                            .unwrap_or("node");
                        let comp = n.get("ownerComponentName").and_then(Value::as_str);
                        let sid = n.get("sourceId").and_then(Value::as_str);
                        let fp = n.get("sourceFile").and_then(Value::as_str);
                        let mut p = vec![format!("{}. {}", idx + 1, nm)];
                        if let Some(c) = comp {
                            p.push(format!("component={c}"));
                        }
                        if let Some(s) = sid {
                            p.push(format!("sourceId=#{s}"));
                        }
                        if let Some(file) = fp {
                            p.push(format!("file={file}"));
                        }
                        p.join(", ")
                    })
                    .collect();
                return Some(format!(
                    "\n\nCURRENTLY MULTI-SELECTED BY USER ({} items — when the user says \"these\" / refers to their selection, target ALL of these): {}",
                    nodes.len(),
                    items.join("; ")
                ));
            }
            let name = f.get("selectedLayerName").and_then(Value::as_str);
            let ent = f.get("selectedEntityId").and_then(Value::as_str);
            let meta = f.get("selectedLayerMeta");
            let source_id = meta.and_then(|m| m.get("sourceId")).and_then(Value::as_str);
            let comp = meta.and_then(|m| m.get("ownerComponentName")).and_then(Value::as_str);
            let file = meta
                .and_then(|m| m.get("sourceFile"))
                .and_then(Value::as_str)
                .or_else(|| f.get("activePcPath").and_then(Value::as_str));
            if name.is_none() && ent.is_none() {
                return None;
            }
            let mut parts: Vec<String> = Vec::new();
            if let Some(n) = name {
                parts.push(n.to_string());
            } else if let Some(e) = ent {
                parts.push(e.to_string());
            }
            if let Some(c) = comp {
                parts.push(format!("component={c}"));
            }
            if let Some(sid) = source_id {
                parts.push(format!("sourceId=#{sid}"));
            }
            if let Some(e) = ent {
                if source_id != Some(e) {
                    parts.push(format!("virtId={e}"));
                }
            }
            if let Some(fp) = file {
                parts.push(format!("file={fp}"));
            }
            Some(format!(
                "\n\nCURRENTLY SELECTED BY USER (when the user says \"this\" / refers to their selection, target this exact node): {}",
                parts.join(", ")
            ))
        })
        .unwrap_or_default();

    let lean_brief = build_lean_chat_brief(&brief, prompt, has_doodles);
    let steps_block = if compact_steps.is_empty() {
        String::new()
    } else {
        format!(
            "\n\nPREVIOUS STEPS ({}/{}):\n{}",
            step_idx,
            MAX_AGENT_STEPS,
            serde_json::to_string(&compact_steps).unwrap_or_else(|_| "[]".to_string())
        )
    };
    let history_block = if recent_history.len() <= 1 {
        String::new()
    } else {
        format!(
            "RECENT THREAD:\n{}\n\n",
            serde_json::to_string(&recent_history).unwrap_or_else(|_| "[]".to_string())
        )
    };
    format!(
        "{}USER REQUEST:\n{}{}{}{}\n\nBRIEF:\n{}{}\n\nRespond with FORMAT A (`@edit`/`@append` + ```pc + concise reply) for direct `.pc` edits, or FORMAT B (strict JSON) for tool calls / non-edit replies.",
        history_block,
        prompt,
        selection_section,
        steering_section,
        image_guide,
        serde_json::to_string(&lean_brief).unwrap_or_default(),
        steps_block,
    )
}
