//! Rough-sketch detection, motion inference from art direction, and deterministic local ink-wash rendering.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use image::imageops::FilterType;
use image::{DynamicImage, RgbaImage};
use serde_json::{json, Map, Value};

use crate::designer::VisionImageInput;
use crate::dotproj::{ProjectSourceItem, QuickReplyOption};
use crate::synthesis::SynthesisHost;

use super::ArtDirectionHints;

#[derive(Debug, Clone)]
pub(super) struct SketchMotion {
    pub(super) kind: String,
    pub(super) direction: [f32; 2],
    pub(super) strength: f32,
    pub(super) has_diagram_arrows: bool,
    pub(super) note: Option<String>,
}

#[derive(Debug, Clone)]
pub(super) struct SketchArtPlan {
    pub(super) interpretation: String,
    pub(super) feeling: String,
    pub(super) illustration_prompt: String,
    pub(super) chat_note: Option<String>,
    pub(super) follow_up_question: Option<String>,
    pub(super) quick_replies: Vec<QuickReplyOption>,
    pub(super) motion: Option<SketchMotion>,
}

pub(super) fn infer_motion_from_text(direction: Option<&str>) -> Option<SketchMotion> {
    let text = direction?.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let dx = if lower.contains("left") && !lower.contains("left to right") && !lower.contains("left-to-right") {
        -1.0
    } else {
        1.0
    };
    if lower.contains("wind") || lower.contains("breeze") || lower.contains("gust") || lower.contains("blow") {
        return Some(SketchMotion {
            kind: "wind".to_string(),
            direction: [dx, -0.08],
            strength: if lower.contains("gust") || lower.contains("storm") { 0.85 } else { 0.55 },
            has_diagram_arrows: true,
            note: Some(if dx > 0.0 {
                "Added a live breeze sweeping particles from left to right.".to_string()
            } else {
                "Added a live breeze sweeping particles from right to left.".to_string()
            }),
        });
    }
    if lower.contains("walk") || lower.contains("stride") || lower.contains("march") || lower.contains("stroll") {
        return Some(SketchMotion {
            kind: "walk".to_string(),
            direction: [dx, 0.0],
            strength: 0.6,
            has_diagram_arrows: false,
            note: Some("Added a rhythmic walking bob and forward lean.".to_string()),
        });
    }
    if lower.contains("orbit") || lower.contains("swirl") || lower.contains("spin") || lower.contains("revolve") {
        return Some(SketchMotion {
            kind: "orbit".to_string(),
            direction: [0.0, 0.0],
            strength: 0.65,
            has_diagram_arrows: true,
            note: Some("Added gentle orbital motion and revolving particle trails.".to_string()),
        });
    }
    if lower.contains("rise") || lower.contains("float") || lower.contains("lantern") || lower.contains("bloom") || lower.contains("sparkle") {
        return Some(SketchMotion {
            kind: "rise".to_string(),
            direction: [0.05, -1.0],
            strength: 0.6,
            has_diagram_arrows: false,
            note: Some("Added buoyant upward drifting motes rising gently through the scene.".to_string()),
        });
    }
    if lower.contains("wave") || lower.contains("water") || lower.contains("sail") || lower.contains("ocean") {
        return Some(SketchMotion {
            kind: "wave".to_string(),
            direction: [dx, 0.0],
            strength: 0.55,
            has_diagram_arrows: false,
            note: Some("Added rolling wave swell and gentle rocking motion.".to_string()),
        });
    }
    if lower.contains("pulse") || lower.contains("breath") || lower.contains("glow") {
        return Some(SketchMotion {
            kind: "pulse".to_string(),
            direction: [0.0, 0.0],
            strength: 0.5,
            has_diagram_arrows: false,
            note: Some("Added soft breathing pulse motion.".to_string()),
        });
    }
    None
}

pub(super) fn apply_inferred_motion_to_form(
    form: &mut Map<String, Value>,
    flows: &mut Vec<Value>,
    motion: &SketchMotion,
    motion_scale: f32,
) {
    let s = (motion.strength.clamp(0.2, 1.0) * motion_scale).clamp(0.2, 1.4);
    match motion.kind.as_str() {
        "wind" => {
            flows.push(json!({
                "kind": "wave",
                "far": 0.006 * s,
                "duration": (4.2 / s).clamp(2.2, 8.0),
                "along": [motion.direction[0], motion.direction[1]]
            }));
            flows.push(json!({
                "kind": "gust",
                "far": 0.008 * s,
                "duration": (5.5 / s).clamp(2.8, 9.0),
                "reverse": motion.direction[0] < 0.0
            }));
        }
        "walk" => {
            form.insert(
                "swing".to_string(),
                json!({
                    "about": [0.0, 0.36],
                    "angle": 0.075 * s,
                    "duration": (1.45 / s).clamp(0.85, 2.4),
                    "power": 0.25
                }),
            );
        }
        "orbit" => {
            form.insert(
                "spin".to_string(),
                json!({
                    "duration": (18.0 / s).clamp(8.0, 32.0),
                    "axis": [0, 0, 1]
                }),
            );
            flows.push(json!({
                "kind": "orbit",
                "far": 0.012 * s,
                "duration": (9.0 / s).clamp(4.5, 16.0)
            }));
        }
        "rise" => {
            flows.push(json!({
                "kind": "pulse",
                "far": 0.005 * s,
                "duration": (4.8 / s).clamp(2.5, 8.0)
            }));
        }
        "wave" => {
            form.insert(
                "swing".to_string(),
                json!({
                    "about": [0.0, 0.28],
                    "angle": 0.055 * s,
                    "duration": (3.8 / s).clamp(2.2, 6.5)
                }),
            );
            flows.push(json!({
                "kind": "wave",
                "far": 0.008 * s,
                "duration": (5.2 / s).clamp(2.8, 9.0)
            }));
        }
        "pulse" => {
            flows.push(json!({
                "kind": "pulse",
                "far": 0.008 * s,
                "duration": (3.8 / s).clamp(2.0, 7.0)
            }));
        }
        _ => {}
    }
}

pub(super) fn build_motion_stream_entity(
    motion: &SketchMotion,
    accent: &str,
    idx: usize,
) -> Option<(String, Value, Value)> {
    match motion.kind.as_str() {
        "wind" => {
            let sid = format!("wind_stream_{}", idx + 1);
            let left_to_right = motion.direction[0] >= 0.0;
            let (x0, x1) = if left_to_right { (-0.48, 0.48) } else { (0.48, -0.48) };
            let dy = (motion.direction[1] * 0.14).clamp(-0.18, 0.18);
            let ent = json!({
                "label": "Wind Breeze",
                "dots": 950,
                "forms": {
                    "main": {
                        "arrow": {
                            "path": [[x0, -0.18], [0.0, -0.22 + dy], [x1, -0.16 + dy]],
                            "width": 0.14,
                            "loop": true,
                            "pace": (0.28 + motion.strength * 0.25).clamp(0.22, 0.62),
                            "size": 0.9,
                            "opacity": 0.48,
                            "palette": ["#f7f2e4", accent, "#dce9f5"]
                        }
                    }
                }
            });
            Some((sid, ent, json!({ "as": "main", "at": [0, 0], "size": 1.0 })))
        }
        "rise" => {
            let sid = format!("rising_motes_{}", idx + 1);
            let ent = json!({
                "label": "Rising Glow",
                "dots": 700,
                "forms": {
                    "main": {
                        "arrow": {
                            "path": [[0.0, 0.36], [0.04, 0.0], [-0.02, -0.42]],
                            "width": 0.32,
                            "loop": true,
                            "pace": (0.14 + motion.strength * 0.14).clamp(0.12, 0.36),
                            "size": 0.95,
                            "opacity": 0.56,
                            "palette": ["#f7e29c", accent, "#fff5d4"]
                        }
                    }
                }
            });
            Some((sid, ent, json!({ "as": "main", "at": [0, 0], "size": 1.0 })))
        }
        _ => None,
    }
}

pub(super) fn build_sketch_variation_proposals(
    art_direction: Option<&str>,
    is_dark: bool,
    plan: Option<&SketchArtPlan>,
) -> Vec<crate::observe::VariationProposal> {
    use crate::designer::DesignerPatch;
    use crate::observe::VariationProposal;

    let mut p1 = DesignerPatch::default();
    p1.set_params.insert("style.relief".to_string(), json!(0.32));
    p1.set_params.insert("style.paper".to_string(), json!(0.24));
    p1.set_params.insert("style.vivid".to_string(), json!(1.15));

    let mut p2 = DesignerPatch::default();
    p2.set_params.insert("style.paper".to_string(), json!(0.42));
    p2.set_params.insert("style.relief".to_string(), json!(0.12));
    p2.set_params.insert("style.vivid".to_string(), json!(1.08));
    p2.set_params.insert("style.glow".to_string(), json!(0.14));

    let lower = art_direction.unwrap_or("").to_ascii_lowercase();
    let interp = plan.map(|p| p.interpretation.as_str()).unwrap_or("dress_up");
    let (third_label, third_rationale, third_glow, third_paper, third_vivid) = if is_dark
        || lower.contains("night")
        || lower.contains("moon")
        || lower.contains("lantern")
        || lower.contains("dream")
        || interp == "kinetic_diagram"
    {
        (
            "Luminous Glow",
            "Soft atmospheric halo & radiant particles",
            0.75,
            0.10,
            1.35,
        )
    } else if lower.contains("minimal") || lower.contains("ink") || lower.contains("poster") {
        (
            "Crisp Ink & Paper",
            "Fine calligraphic strokes on textured paper",
            0.04,
            0.48,
            0.95,
        )
    } else {
        (
            "Soft Chalk Pastel",
            "Tactile dry-chalk grain with warm storybook tooth",
            0.12,
            0.52,
            1.18,
        )
    };
    let mut p3 = DesignerPatch::default();
    p3.set_params.insert("style.glow".to_string(), json!(third_glow));
    p3.set_params.insert("style.paper".to_string(), json!(third_paper));
    p3.set_params.insert("style.vivid".to_string(), json!(third_vivid));

    vec![
        VariationProposal {
            id: "take-gouache".to_string(),
            label: "Painterly Gouache".to_string(),
            rationale: "Rich bristled brushwork with warm studio texture".to_string(),
            target_scope: None,
            patch: p1,
            pc_ops: Vec::new(),
            code_writes: std::collections::BTreeMap::new(),
            asset_writes: std::collections::BTreeMap::new(),
            private: false,
            base_rev: None,
            thread_id: None,
            tx_group_id: None,
            status: "pending".to_string(),
            origin: "ai".to_string(),
            preview_data_url: None,
            pc_paths_normalized: false,
            staged_pc_target_existed: std::collections::BTreeMap::new(),
            staged_pc_target_incarnations: std::collections::BTreeMap::new(),
        },
        VariationProposal {
            id: "take-watercolour".to_string(),
            label: "Airy Watercolour".to_string(),
            rationale: "Soft translucent washes that let the motion breathe".to_string(),
            target_scope: None,
            patch: p2,
            pc_ops: Vec::new(),
            code_writes: std::collections::BTreeMap::new(),
            asset_writes: std::collections::BTreeMap::new(),
            private: false,
            base_rev: None,
            thread_id: None,
            tx_group_id: None,
            status: "pending".to_string(),
            origin: "ai".to_string(),
            preview_data_url: None,
            pc_paths_normalized: false,
            staged_pc_target_existed: std::collections::BTreeMap::new(),
            staged_pc_target_incarnations: std::collections::BTreeMap::new(),
        },
        VariationProposal {
            id: "take-atmosphere".to_string(),
            label: third_label.to_string(),
            rationale: third_rationale.to_string(),
            target_scope: None,
            patch: p3,
            pc_ops: Vec::new(),
            code_writes: std::collections::BTreeMap::new(),
            asset_writes: std::collections::BTreeMap::new(),
            private: false,
            base_rev: None,
            thread_id: None,
            tx_group_id: None,
            status: "pending".to_string(),
            origin: "ai".to_string(),
            preview_data_url: None,
            pc_paths_normalized: false,
            staged_pc_target_existed: std::collections::BTreeMap::new(),
            staged_pc_target_incarnations: std::collections::BTreeMap::new(),
        },
    ]
}

pub(super) fn direction_requests_minimal_ink(direction: &str) -> bool {
    let lower = direction.to_ascii_lowercase();
    lower.contains("minimal ink")
        || lower.contains("minimal dotwork")
        || lower.contains("keep my ink")
        || lower.contains("keep my lines")
        || lower.contains("raw sketch")
        || lower.contains("just my lines")
        || lower.contains("minimalist ink")
}

pub(super) fn default_sketch_quick_replies(interpretation: &str) -> Vec<QuickReplyOption> {
    if interpretation == "reimagine" {
        vec![
            QuickReplyOption {
                label: "Dreamscape".to_string(),
                prompt: "Reimagine this as a lush, glowing painterly dreamscape with soft atmospheric light and rich depth".to_string(),
            },
            QuickReplyOption {
                label: "Oil painting".to_string(),
                prompt: "Paint this as a rich, tactile oil painting with warm brushwork and natural proportions".to_string(),
            },
            QuickReplyOption {
                label: "Storybook gouache".to_string(),
                prompt: "Illustrate this as a warm whimsical storybook gouache scene with real expressive characters and lush foliage".to_string(),
            },
            QuickReplyOption {
                label: "Minimal dotwork".to_string(),
                prompt: "Keep my ink lines minimal and clean on warm textured paper with delicate watercolor washes".to_string(),
            },
        ]
    } else {
        vec![
            QuickReplyOption {
                label: "Dress up (keep my shapes)".to_string(),
                prompt: "Dress up and shade my exact drawing cleanly in warm gouache without adding any extra outlines or face shapes".to_string(),
            },
            QuickReplyOption {
                label: "Dreamscape".to_string(),
                prompt: "Place this drawing in a lush, atmospheric storybook dreamscape with glowing warm light".to_string(),
            },
            QuickReplyOption {
                label: "Oil painting".to_string(),
                prompt: "Paint this as a rich textured oil painting with expressive brushwork and warm studio lighting".to_string(),
            },
            QuickReplyOption {
                label: "Minimal dotwork".to_string(),
                prompt: "Keep my ink lines minimal and clean on warm textured paper with delicate watercolor washes".to_string(),
            },
        ]
    }
}

/// Fast (<2ms) pixel heuristic to distinguish rough doodles & notebook/napkin sketches
/// (including photographed cream sketchbook paper with desk borders or 1-2 accent markers)
/// from finished full-color paintings or photographs.
pub fn detect_rough_sketch(img: &DynamicImage) -> bool {
    let small = img.resize(160, 160, FilterType::Triangle).to_rgba8();
    let (sw, sh) = small.dimensions();
    // Sample the interior 72% so wooden desks / book spines around photographed sketches don't skew stats
    let x0 = (sw as f32 * 0.14) as u32;
    let x1 = ((sw as f32 * 0.86) as u32).max(x0 + 1).min(sw);
    let y0 = (sh as f32 * 0.14) as u32;
    let y1 = ((sh as f32 * 0.86) as u32).max(y0 + 1).min(sh);
    let total = ((x1 - x0) * (y1 - y0)).max(1) as f32;

    let mut light_or_clear = 0u32;
    let mut dark_ink = 0u32;
    let mut mid_graphite = 0u32;
    let mut chromatic = 0u32;

    for y in y0..y1 {
        for x in x0..x1 {
            let [r, g, b, a] = small.get_pixel(x, y).0;
            if a < 28 {
                light_or_clear += 1;
                continue;
            }
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let spread = (max_c - min_c) as f32;
            let sat = if max_c > 0 { spread / max_c as f32 } else { 0.0 };
            let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;

            if luma >= 175.0 && sat <= 0.24 {
                light_or_clear += 1;
            } else if luma <= 120.0 && sat <= 0.28 {
                dark_ink += 1;
            } else if luma > 120.0 && luma < 175.0 && sat <= 0.24 {
                mid_graphite += 1;
            } else if sat >= 0.24 && luma > 24.0 && luma < 245.0 {
                chromatic += 1;
            }
        }
    }

    let light_ratio = light_or_clear as f32 / total;
    let ink_ratio = dark_ink as f32 / total;
    let graphite_ratio = (dark_ink + mid_graphite) as f32 / total;
    let chroma_ratio = chromatic as f32 / total;
    let paper_plus_ink = light_ratio + graphite_ratio;

    light_ratio >= 0.42
        && (0.005..=0.52).contains(&graphite_ratio)
        && ink_ratio >= 0.003
        && chroma_ratio <= 0.22
        && paper_plus_ink >= 0.72
}

pub(super) fn default_sketch_illustration_prompt(feeling: &str) -> String {
    format!(
        "Transform this rough hand-drawn sketch into a rich, cleaned-up, full-color painted illustration \
         with a {feeling} feel. Preserve the artist's exact composition, pose, silhouette, proportions, \
         and playful spirit — turn rough stick elements (like stick trees, stick figures, shapes, or doodles) \
         into lush, believable painterly objects and expressive characters. Paint on a clean, uncluttered \
         soft warm-ivory backdrop with rich gouache/watercolor texture and natural shading. Omit any \
         handwritten margin notes or labels from the artwork itself."
    )
}

pub(super) async fn try_infer_sketch_art_plan(
    host: &dyn SynthesisHost,
    src: &ProjectSourceItem,
    bytes: &[u8],
    art_direction: Option<&str>,
) -> Option<SketchArtPlan> {
    if !host.ai_capabilities().ready {
        return None;
    }
    let system_prompt = r#"You are a thoughtful, imaginative art director for Dotwork.
The user just dropped a rough hand-drawn doodle, notebook sketch, or motion diagram. Use your best artistic judgment to read BOTH their visual intent AND any motion narration cues:
1. "reimagine": Use when the sketch is SHORTHAND / SCENE BLOCKING (stick figures, landscapes, sailboats, hills, lanterns, rough thumbnails). Write an illustrationPrompt that turns rough blocking into a lush, full-color painted scene arranged in the artist's layout!
2. "dress_up": Use when the sketch is a SPECIFIC CHARACTER, CREATURE, OR OBJECT DESIGN (non-stick shapes, deliberate quirky proportions). Clean up, color, and shade ONLY what the artist drew — NEVER invent extra outlines or anatomy that aren't in the drawing.
3. "kinetic_diagram": Use when the sketch is an ABSTRACT KINETIC / PARTICLE / ORBIT / GRAPHIC POSTER composition (orbs, ribbons, wave bands, focal circles).
4. "storyboard": Use when the sketch shows a multi-step transformation (e.g. "1. calm -> 2. bloom"). Illustrate the culminating expressive moment cleanly without panel borders or step numbers.

CRITICAL — MOTION & ARROW NARRATION:
Look closely for hand-drawn directional arrows, curved wind lines, stride/motion lines behind feet, dotted lantern/sparkle trajectories, orbital arrows, wave lines, or handwritten words like "wind", "walk", "bloom", "calm".
- Set "motion.kind" to one of: "wind", "walk", "orbit", "rise", "wave", "pulse", or "still".
- Set "motion.direction" to normalized [dx, dy] (e.g. [1.0, 0.0] for left-to-right wind, [0.0, -1.0] for rising lanterns/petals).
- Set "motion.hasDiagramArrows": true whenever the sketch contains explanatory arrows or handwritten motion labels.
- ALWAYS instruct the illustrationPrompt to OMIT literal black arrows, dotted annotation lines, panel dividers, and handwritten notes/labels from the painted artwork — express that motion organically (billowing sails, leaning grass, warm glowing sparks) so Dotwork's live particle engine can animate the motion for real!

Also write:
- "chatNote": 1-2 short, warm plain-English sentences telling the artist what you saw, what motion you inferred (if any), and what you made (never mention SVG, JSON, shaders, or filenames).
- "followUpQuestion": 1 short conversational question asking about their intended feel or movement (e.g. "Want to lean into a warm storybook breeze or a moodier painterly look?"). Set to null ONLY if the artist already gave a very specific direction.
- "quickReplies": 4 short, distinct clickable direction options tailored to this sketch (each with a 1-3 word "label" and a vivid "prompt").

Return ONLY valid JSON:
{
  "interpretation": "reimagine" | "dress_up" | "kinetic_diagram" | "storyboard",
  "subject": "concise description of what is drawn",
  "handwrittenTitle": "optional title if handwritten notes exist, else null",
  "feeling": "2-5 evocative feeling words",
  "motion": {
    "kind": "wind" | "walk" | "orbit" | "rise" | "wave" | "pulse" | "still",
    "direction": [1.0, 0.0],
    "strength": 0.6,
    "hasDiagramArrows": true,
    "note": "I turned your wind arrows into a live breeze sweeping left to right."
  },
  "illustrationPrompt": "clear, decisive illustration prompt reflecting your chosen interpretation and omitting all literal diagram arrows/text",
  "chatNote": "1-2 warm plain-English sentences describing what you painted and how it moves",
  "followUpQuestion": "What feel or motion are you imagining?",
  "quickReplies": [
    { "label": "Dreamscape", "prompt": "..." },
    { "label": "Oil painting", "prompt": "..." },
    { "label": "Dress up", "prompt": "..." },
    { "label": "Minimal dotwork", "prompt": "..." }
  ]
}"#;

    let direction_note = art_direction
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|d| format!("User's requested style / direction: \"{d}\". Honor this closely."))
        .unwrap_or_else(|| {
            "No explicit style was given — use your best judgment for the first take, and ask what style they're looking for in followUpQuestion with 4 helpful quickReplies.".to_string()
        });
    let user_prompt = format!(
        "Inspect this rough sketch ({filename}) and return the JSON art plan.\n{direction_note}",
        filename = src.filename
    );

    let thumb_b64 = image::load_from_memory(bytes)
        .ok()
        .and_then(|img| {
            let resized = img.resize(512, 512, FilterType::Triangle);
            encode_rgba_png(&resized.to_rgba8()).map(|b| B64.encode(b))
        })
        .unwrap_or_else(|| B64.encode(bytes));

    let img_in = VisionImageInput {
        mime_type: "image/png".to_string(),
        data_base64: thumb_b64,
    };

    let val = host
        .ai_vision_json(system_prompt, &user_prompt, &[img_in])
        .await
        .ok()?;
    let interpretation = val
        .get("interpretation")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| matches!(*s, "reimagine" | "dress_up" | "kinetic_diagram" | "storyboard"))
        .unwrap_or("dress_up")
        .to_string();
    let feeling = val
        .get("feeling")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("warm whimsical storybook gouache")
        .to_string();
    let illustration_prompt = val
        .get("illustrationPrompt")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| default_sketch_illustration_prompt(&feeling));
    let chat_note = val
        .get("chatNote")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let follow_up_question = val
        .get("followUpQuestion")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let quick_replies: Vec<QuickReplyOption> = val
        .get("quickReplies")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .take(4)
                .filter_map(|item| {
                    let label = item.get("label").and_then(Value::as_str)?.trim();
                    let prompt = item.get("prompt").and_then(Value::as_str)?.trim();
                    if label.is_empty() || prompt.is_empty() {
                        None
                    } else {
                        Some(QuickReplyOption {
                            label: label.to_string(),
                            prompt: prompt.to_string(),
                        })
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let motion = val.get("motion").and_then(Value::as_object).and_then(|m| {
        let kind = m
            .get("kind")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|k| matches!(*k, "wind" | "walk" | "orbit" | "rise" | "wave" | "pulse" | "still"))?
            .to_string();
        if kind == "still" {
            return None;
        }
        let dir = m
            .get("direction")
            .and_then(Value::as_array)
            .filter(|a| a.len() >= 2)
            .map(|a| [
                a[0].as_f64().unwrap_or(1.0) as f32,
                a[1].as_f64().unwrap_or(0.0) as f32,
            ])
            .unwrap_or([1.0, 0.0]);
        let strength = m
            .get("strength")
            .and_then(Value::as_f64)
            .unwrap_or(0.6)
            .clamp(0.2, 1.0) as f32;
        let has_diagram_arrows = m
            .get("hasDiagramArrows")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let note = m
            .get("note")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        Some(SketchMotion {
            kind,
            direction: dir,
            strength,
            has_diagram_arrows,
            note,
        })
    });

    Some(SketchArtPlan {
        interpretation,
        feeling,
        illustration_prompt,
        chat_note,
        follow_up_question,
        quick_replies,
        motion,
    })
}

pub(super) fn encode_rgba_png(rgba: &RgbaImage) -> Option<Vec<u8>> {
    let mut out = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(rgba.clone())
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some(out.into_inner())
}

pub(super) fn image_has_transparent_exterior(png_bytes: &[u8]) -> bool {
    let Ok(img) = image::load_from_memory(png_bytes) else {
        return false;
    };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w < 4 || h < 4 {
        return false;
    }
    let corners = [
        rgba.get_pixel(0, 0).0[3],
        rgba.get_pixel(w - 1, 0).0[3],
        rgba.get_pixel(0, h - 1).0[3],
        rgba.get_pixel(w - 1, h - 1).0[3],
    ];
    corners.iter().filter(|&&a| a < 24).count() >= 3
}

/// Offline / zero-key editorial ink-and-wash renderer for rough monochrome sketches:
/// 1. Extracts continuous ink intensity and applies subtle calligraphic nib bolding so thin
///    1-2px pen strokes stay crisp and unbroken through Brushwork's dot sampler.
/// 2. Flood-fills exterior paper from all four borders and identifies enclosed regions,
///    strictly filtering out tiny shapes (eyes, bubbles, smiles, letter loops) so only major
///    structural regions (hats, garments, bodies, canopies) receive a gentle watercolor wash.
/// 3. Harmonizes watercolor washes by vertical band (top / middle / lower) instead of random
///    component order so symmetric pairs (like left and right legs or sleeves) always match.
/// 4. On explicit dark/nocturne moods, renders luminous warm ivory chalk on deep indigo;
///    otherwise renders deep warm espresso-sumi ink suited for warm cotton paper (`#f6f1e6`).
pub(super) fn render_clean_ink_sketch_locally(img: &DynamicImage, hints: &ArtDirectionHints) -> Vec<u8> {
    let resized = img.resize(512, 512, FilterType::Lanczos3).to_rgba8();
    let (w, h) = (resized.width() as usize, resized.height() as usize);
    let n = w * h;
    if n == 0 {
        return Vec::new();
    }

    // 1. Continuous ink intensity (0.0 = paper, 1.0 = full dark ink)
    let mut raw_ink = vec![0.0f32; n];
    for y in 0..h {
        for x in 0..w {
            let [r, g, b, a] = resized.get_pixel(x as u32, y as u32).0;
            if a < 28 {
                continue;
            }
            let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
            let strength = ((218.0 - luma) / 155.0).clamp(0.0, 1.0) * (a as f32 / 255.0);
            raw_ink[y * w + x] = strength;
        }
    }

    // Gentle calligraphic nib bolding (3x3 weighted max) so 1-2px sketches stay bold and legible
    // when sampled onto Brushwork's dot grid.
    let mut bold_ink = vec![0.0f32; n];
    for y in 0..h {
        for x in 0..w {
            let mut best = raw_ink[y * w + x];
            for dy in -1isize..=1 {
                let ny = y as isize + dy;
                if ny < 0 || ny >= h as isize {
                    continue;
                }
                for dx in -1isize..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as isize + dx;
                    if nx < 0 || nx >= w as isize {
                        continue;
                    }
                    let weight = if dx == 0 || dy == 0 { 0.58 } else { 0.34 };
                    let v = raw_ink[ny as usize * w + nx as usize] * weight;
                    if v > best {
                        best = v;
                    }
                }
            }
            bold_ink[y * w + x] = best;
        }
    }

    // 2. Flood-fill exterior paper using slightly dilated ink barrier so near-closed shapes seal
    let mut barrier = vec![false; n];
    for i in 0..n {
        barrier[i] = bold_ink[i] >= 0.28;
    }

    let mut exterior = vec![false; n];
    let mut queue = std::collections::VecDeque::new();
    for x in 0..w {
        for &y in &[0usize, h.saturating_sub(1)] {
            let idx = y * w + x;
            if !barrier[idx] && !exterior[idx] {
                exterior[idx] = true;
                queue.push_back((x, y));
            }
        }
    }
    for y in 0..h {
        for &x in &[0usize, w.saturating_sub(1)] {
            let idx = y * w + x;
            if !barrier[idx] && !exterior[idx] {
                exterior[idx] = true;
                queue.push_back((x, y));
            }
        }
    }
    while let Some((cx, cy)) = queue.pop_front() {
        let neighbors = [
            (cx.wrapping_sub(1), cy),
            (cx + 1, cy),
            (cx, cy.wrapping_sub(1)),
            (cx, cy + 1),
        ];
        for (nx, ny) in neighbors {
            if nx < w && ny < h {
                let nidx = ny * w + nx;
                if !barrier[nidx] && !exterior[nidx] {
                    exterior[nidx] = true;
                    queue.push_back((nx, ny));
                }
            }
        }
    }

    // 3. Connected components for enclosed interior regions + area & vertical centroid stats
    let mut region_id = vec![0u32; n];
    let mut region_areas: Vec<usize> = vec![0]; // 1-indexed
    let mut region_y_sum: Vec<usize> = vec![0];
    let mut next_region = 1u32;
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if !exterior[idx] && !barrier[idx] && region_id[idx] == 0 {
                let rid = next_region;
                next_region += 1;
                let mut area = 0usize;
                let mut y_sum = 0usize;
                region_id[idx] = rid;
                queue.push_back((x, y));
                while let Some((cx, cy)) = queue.pop_front() {
                    area += 1;
                    y_sum += cy;
                    let neighbors = [
                        (cx.wrapping_sub(1), cy),
                        (cx + 1, cy),
                        (cx, cy.wrapping_sub(1)),
                        (cx, cy + 1),
                    ];
                    for (nx, ny) in neighbors {
                        if nx < w && ny < h {
                            let nidx = ny * w + nx;
                            if !exterior[nidx] && !barrier[nidx] && region_id[nidx] == 0 {
                                region_id[nidx] = rid;
                                queue.push_back((nx, ny));
                            }
                        }
                    }
                }
                region_areas.push(area);
                region_y_sum.push(y_sum);
            }
        }
    }

    // Only wash structural shapes (>= ~0.19% of canvas area) so tiny eyes, bubbles,
    // and stray handwritten letter loops stay crisp paper + ink instead of blotchy fills!
    let min_wash_area = (n / 520).max(140);
    // Avoid filling a single gigantic full-page frame border if the artist drew a box around the page
    let max_wash_area = (n * 42) / 100;

    let is_dark = matches!(hints.mood_label.as_deref(), Some("nocturne" | "twilight"));
    let (top_wash, mid_wash, low_wash, ink_rgb): ([u8; 3], [u8; 3], [u8; 3], [u8; 3]) =
        match hints.mood_label.as_deref() {
            Some("nocturne") => (
                [88, 114, 166],  // moonlit slate-blue
                [122, 112, 162], // soft starlight violet
                [66, 94, 134],   // midnight sea wash
                [245, 235, 214], // luminous warm ivory chalk ink
            ),
            Some("twilight") => (
                [144, 108, 174], // dusk amethyst
                [198, 146, 136], // twilight rose
                [96, 114, 158],  // evening indigo
                [248, 238, 220], // luminous cream chalk ink
            ),
            Some("golden hour") => (
                [238, 176, 118], // warm sunset apricot
                [246, 224, 178], // honey cream
                [214, 162, 142], // terracotta blush
                [46, 32, 26],    // deep sepia umber ink
            ),
            _ => (
                [235, 168, 128], // warm storybook apricot-terracotta (hats, roofs, canopies)
                [243, 224, 184], // toasted dumpling honey-cream (bodies, trunks, mid shapes)
                [158, 184, 176], // muted storybook sage-slate (pants, boots, lower shapes)
                [34, 28, 30],    // rich espresso-sumi ink
            ),
        };

    // Determine vertical bounds of all ink so top/mid/lower wash bands adapt to the subject
    let mut ink_min_y = h;
    let mut ink_max_y = 0usize;
    for y in 0..h {
        for x in 0..w {
            if raw_ink[y * w + x] >= 0.35 {
                ink_min_y = ink_min_y.min(y);
                ink_max_y = ink_max_y.max(y);
            }
        }
    }
    let span_y = ink_max_y.saturating_sub(ink_min_y).max(1) as f32;

    let mut out = RgbaImage::new(w as u32, h as u32);
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let ink_s = bold_ink[idx];
            let rid = region_id[idx] as usize;
            let has_wash = rid > 0
                && region_areas[rid] >= min_wash_area
                && region_areas[rid] <= max_wash_area;

            let wash_px = if has_wash {
                let cy = region_y_sum[rid] as f32 / region_areas[rid].max(1) as f32;
                let rel_y = ((cy - ink_min_y as f32) / span_y).clamp(0.0, 1.0);
                let base = if rel_y < 0.36 {
                    top_wash
                } else if rel_y < 0.66 {
                    mid_wash
                } else {
                    low_wash
                };
                // Subtle sunlit watercolor gradient top-to-bottom + delicate paper warmth
                let shade = if is_dark {
                    0.86 + 0.22 * (1.0 - y as f32 / h.max(1) as f32)
                } else {
                    0.94 + 0.08 * (1.0 - y as f32 / h.max(1) as f32)
                };
                let wr = (base[0] as f32 * shade).clamp(0.0, 255.0);
                let wg = (base[1] as f32 * shade).clamp(0.0, 255.0);
                let wb = (base[2] as f32 * shade).clamp(0.0, 255.0);
                let wa = if is_dark { 175.0f32 } else { 218.0f32 };
                Some([wr, wg, wb, wa])
            } else {
                None
            };

            if ink_s >= 0.22 {
                let ink_alpha = ((ink_s - 0.16) / 0.68).clamp(0.0, 1.0);
                if let Some([wr, wg, wb, wa]) = wash_px {
                    // Alpha-composite crisp ink over the watercolor wash
                    let r = ink_rgb[0] as f32 * ink_alpha + wr * (1.0 - ink_alpha);
                    let g = ink_rgb[1] as f32 * ink_alpha + wg * (1.0 - ink_alpha);
                    let b = ink_rgb[2] as f32 * ink_alpha + wb * (1.0 - ink_alpha);
                    let a = (ink_alpha * 255.0).max(wa).clamp(0.0, 255.0) as u8;
                    out.put_pixel(x as u32, y as u32, image::Rgba([r as u8, g as u8, b as u8, a]));
                } else {
                    let a = (ink_alpha * 255.0).clamp(48.0, 255.0) as u8;
                    out.put_pixel(
                        x as u32,
                        y as u32,
                        image::Rgba([ink_rgb[0], ink_rgb[1], ink_rgb[2], a]),
                    );
                }
            } else if let Some([wr, wg, wb, wa]) = wash_px {
                out.put_pixel(
                    x as u32,
                    y as u32,
                    image::Rgba([wr as u8, wg as u8, wb as u8, wa as u8]),
                );
            } else {
                out.put_pixel(x as u32, y as u32, image::Rgba([0, 0, 0, 0]));
            }
        }
    }

    encode_rgba_png(&out).unwrap_or_default()
}

