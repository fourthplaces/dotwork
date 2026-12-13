//! How closely root illustrations should follow the seed sketch.
//!
//! Pure string/JSON logic: the single interpretation call classifies the sketch, and the
//! user's `reference_pull` (when set) always overrides the inferred closeness.

use serde_json::Value;

const FALLBACK_CLOSENESS: f32 = 0.70;
const MAX_PRESERVE_CHARS: usize = 400;
const MAX_REASON_CHARS: usize = 120;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct SketchGuidance {
    closeness: f32,
    manual: bool,
    preserve: Option<String>,
    reason: Option<String>,
}

/// A usable user-chosen closeness: finite values clamped to `0..=1`.
fn manual_closeness(reference_pull: Option<f32>) -> Option<f32> {
    reference_pull
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(0.0, 1.0))
}

/// Model text collapsed to a single bounded line.
fn short_text(value: Option<&Value>, max_chars: usize) -> Option<String> {
    let words: Vec<&str> = value?.as_str()?.split_whitespace().collect();
    let text: String = words.join(" ").chars().take(max_chars).collect();
    (!text.is_empty()).then_some(text)
}

fn percent(closeness: f32) -> u32 {
    (closeness * 100.0).round() as u32
}

/// Addendum to the interpretation prompt, used only when a sketch seed is attached.
pub(super) fn interpretation_instructions(reference_pull: Option<f32>) -> String {
    let user_choice = match manual_closeness(reference_pull) {
        Some(v) => format!(
            "\nThe user chose sketch closeness {v:.2} (0 = loose hint, 1 = literal). This has the highest priority: write every prompt to match it."
        ),
        None => String::new(),
    };
    format!(
        "\nBefore writing any prompt, you MUST FIRST identify the intent of the sketch and let it set how closely the prompts follow it:\n\
         - \"gesture\" (closeness 0.40): shorthand. A stick figure means a person in the same pose; keep the arrangement and the links between things.\n\
         - \"composition\" (closeness 0.70): a layout of subjects; keep placement and proportions. An oval coin with a forest and spilling water keeps a recognizable rim while the forest may grow.\n\
         - \"finished\" (closeness 0.95): a developed drawing. A finished butterfly keeps its contour and wing pattern.\n\
         - \"diagram\" (closeness 0.95): simple intentional icons, such as an infinity sign or overlapping orbs; keep their geometry, links and ordering.\n\
         Motion arrows, labels and prose are optional annotations, not things to draw; a drawn line that links subjects is part of the sketch.\n\
         Vary the painting medium independently of the subject. Drift varies style only, never the subject or how closely the sketch is followed.{user_choice}\n\
         Also include in the same JSON object: \"sketch\": {{\"kind\": \"gesture\"|\"composition\"|\"finished\"|\"diagram\", \"preserve\": \"short concrete visual anchors\", \"reason\": \"why, in a few words\"}}"
    )
}

impl SketchGuidance {
    /// Decides from the interpretation response (if any) and the user's override.
    pub(super) fn decide(response: Option<&Value>, reference_pull: Option<f32>) -> Self {
        let sketch = response.and_then(|v| v.get("sketch"));
        let preserve = short_text(sketch.and_then(|s| s.get("preserve")), MAX_PRESERVE_CHARS);
        if let Some(closeness) = manual_closeness(reference_pull) {
            return Self {
                closeness,
                manual: true,
                preserve,
                reason: None,
            };
        }
        let inferred = sketch
            .and_then(|s| s.get("kind"))
            .and_then(Value::as_str)
            .and_then(|kind| match kind.trim().to_ascii_lowercase().as_str() {
                "gesture" => Some(0.40),
                "composition" => Some(0.70),
                "finished" | "diagram" => Some(0.95),
                _ => None,
            });
        Self {
            closeness: inferred.unwrap_or(FALLBACK_CLOSENESS),
            manual: false,
            preserve,
            // A rationale only describes the decision when its kind was understood.
            reason: inferred
                .and_then(|_| short_text(sketch.and_then(|s| s.get("reason")), MAX_REASON_CHARS)),
        }
    }

    /// Sentence appended to the reflection summary.
    pub(super) fn summary_note(&self) -> String {
        let pct = percent(self.closeness);
        if self.manual {
            return format!("Sketch closeness {pct}% (manual).");
        }
        match &self.reason {
            Some(reason) => format!(
                "Sketch closeness {pct}% (auto). {}.",
                reason.trim_end_matches('.').replace(':', ",")
            ),
            None => format!("Sketch closeness {pct}% (auto)."),
        }
    }

    fn image_instructions(&self) -> String {
        let fidelity = if self.closeness < 0.20 {
            "Use the sketch only as a loose hint: keep the subject recognizable and reinvent pose, layout and contours freely."
        } else if self.closeness < 0.55 {
            "Read the sketch as shorthand: draw real, fully formed subjects (a stick figure is a person) in the same pose, arrangement and links, without copying its rough lines."
        } else if self.closeness < 0.85 {
            "Keep the sketch's composition: the same subjects, placement, relative proportions, poses and links, with freely painted contours and detail."
        } else {
            "Follow the sketch closely: keep its contours, shapes, placement, proportions and patterns, and keep every iconic element identifiable."
        };
        let anchors = match &self.preserve {
            Some(preserve) => format!(" Preserve these visual anchors: {preserve}."),
            None => String::new(),
        };
        format!(
            "Sketch closeness {}%. {fidelity}{anchors} The painting medium and style may vary; the original subject must not. Do not paint motion arrows, labels or prose from the sketch; a drawn link between subjects is not an annotation, so keep it.",
            percent(self.closeness)
        )
    }
}

/// The image-generation prompt for one root slot. Without a sketch seed (`guidance` is `None`)
/// this is the model's prompt, or the local fallback, unchanged.
pub(super) fn slot_prompt(
    custom_prompt: Option<String>,
    interpretation: &str,
    medium_clause: &str,
    guidance: Option<&SketchGuidance>,
) -> String {
    let prompt = custom_prompt.unwrap_or_else(|| {
        // With guidance, the closeness sentence alone decides how much composition to keep.
        let composition = match guidance {
            Some(_) => "",
            None => " preserving composition,",
        };
        format!(
            "Reimagine this sketch ({interpretation}) as {medium_clause},{composition} omit any motion arrows or labels."
        )
    });
    match guidance {
        Some(guidance) => format!("{prompt}\n{}", guidance.image_instructions()),
        None => prompt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn response(kind: &str) -> Value {
        json!({"sketch": {"kind": kind, "preserve": "oval coin, two trees", "reason": "sparse icons."}})
    }

    #[test]
    fn kind_sets_automatic_closeness() {
        for (kind, expected) in [
            ("gesture", 0.40),
            ("composition", 0.70),
            ("finished", 0.95),
            ("diagram", 0.95),
        ] {
            let guidance = SketchGuidance::decide(Some(&response(kind)), None);
            assert_eq!(guidance.closeness, expected, "{kind}");
            assert!(!guidance.manual);
        }
    }

    #[test]
    fn missing_or_malformed_response_falls_back() {
        for value in [
            json!({}),
            json!({"sketch": null}),
            json!({"sketch": "diagram"}),
            json!({"sketch": {"kind": 3, "preserve": [], "reason": {}}}),
            json!({"sketch": {"kind": "mystery", "reason": "unsure", "extra": true}}),
        ] {
            let guidance = SketchGuidance::decide(Some(&value), None);
            assert_eq!(guidance.closeness, FALLBACK_CLOSENESS, "{value}");
            assert_eq!(guidance.summary_note(), "Sketch closeness 70% (auto).");
        }
        assert_eq!(
            SketchGuidance::decide(None, None).closeness,
            FALLBACK_CLOSENESS
        );
    }

    #[test]
    fn user_override_wins_and_is_clamped() {
        let diagram = response("diagram");
        for (user, expected) in [(0.0, 0.0), (0.3, 0.3), (-2.0, 0.0), (7.0, 1.0)] {
            let guidance = SketchGuidance::decide(Some(&diagram), Some(user));
            assert_eq!(guidance.closeness, expected, "{user}");
            assert!(guidance.manual);
            assert!(!guidance.summary_note().contains("sparse icons"));
        }
        let zero = SketchGuidance::decide(Some(&diagram), Some(0.0));
        assert_eq!(zero.summary_note(), "Sketch closeness 0% (manual).");

        for user in [f32::NAN, f32::INFINITY] {
            let guidance = SketchGuidance::decide(Some(&diagram), Some(user));
            assert_eq!(guidance.closeness, 0.95);
            assert!(!guidance.manual);
        }
    }

    #[test]
    fn summary_reports_percentage_and_reason() {
        let guidance = SketchGuidance::decide(Some(&response("diagram")), None);
        assert_eq!(
            guidance.summary_note(),
            "Sketch closeness 95% (auto). sparse icons."
        );
    }

    #[test]
    fn interpretation_instructions_carry_user_choice_only_when_set() {
        assert!(!interpretation_instructions(None).contains("The user chose"));
        assert!(interpretation_instructions(Some(0.0)).contains("sketch closeness 0.00"));
    }

    #[test]
    fn slot_prompt_guides_both_custom_and_fallback_prompts() {
        let guidance = SketchGuidance::decide(Some(&response("gesture")), None);
        for custom in [Some("A gouache meadow".to_string()), None] {
            let prompt = slot_prompt(custom, "a runner", "gouache", Some(&guidance));
            assert!(prompt.contains("Sketch closeness 40%"));
            assert!(prompt.contains("a stick figure is a person"));
            assert!(prompt.contains("oval coin, two trees"));
            assert!(prompt.contains("Do not paint motion arrows, labels or prose"));
            assert!(!prompt.contains("preserving composition"));
        }
    }

    #[test]
    fn slot_prompt_without_sketch_is_unchanged() {
        assert_eq!(
            slot_prompt(Some("A gouache meadow".to_string()), "x", "y", None),
            "A gouache meadow"
        );
        assert_eq!(
            slot_prompt(None, "a runner", "gouache", None),
            "Reimagine this sketch (a runner) as gouache, preserving composition, omit any motion arrows or labels."
        );
    }
}
