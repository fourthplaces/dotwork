//! Generic Schema-Driven Custom [`CreativeEngine`] (`SchemaAgentCreativeEngine`).
//!
//! Proves the Wave 4 extensibility gate: ANY custom engine declaring a `schema.json`
//! (e.g. `custom/lottie`, future `custom/doodle-3d`, `engines/<name>/schema.json`) binds
//! straight into the universal 2-verb exploration seam — raising its own schema-derived
//! Chat knobs (`controls`), opaque `CheckpointOffer`s, and validated `.pc` candidates with
//! **ZERO** edits to Studio, `ExplorationService`, or the channel protocol.

use std::collections::BTreeMap;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::designer::VisionImageInput;
use crate::exploration::protocol::{
    ArtifactRole, Candidate, CandidateDocPatch, CandidateReadiness, CheckpointOffer,
    ControlEffect, ControlOption, CountBounds, CreativeEngine, CreativeExploreFuture,
    DescribeContext, EngineAvailability, EngineControlKind, EngineControlSpec, EngineEvent,
    EngineOffer, ExploreRequest, HostCapabilities, InputKind, ReflectionDiff,
    SteeringCapabilities,
};

#[derive(Debug, Clone)]
struct ParsedStyle {
    id: String,
    label: String,
    description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SchemaEngineCheckpoint {
    kind: String, // "artwork" | "parameters"
    root_tag: String,
    artwork_pc: String,
    style_id: String,
    style_label: String,
    params: BTreeMap<String, Value>,
}

/// Reusable schema-driven creative engine constructed strictly from an engine's `schema.json`.
pub struct SchemaAgentCreativeEngine {
    target_id: String,
    label: String,
    description: Option<String>,
    root_tag: String,
    output_profile: String,
    controls: Vec<EngineControlSpec>,
    styles: Vec<ParsedStyle>,
    supports_motion_arrows: bool,
    prompt_guide: Option<String>,
    doodle_semantics: Option<String>,
    element_tags: Vec<String>,
}

impl SchemaAgentCreativeEngine {
    /// Construct an executable [`CreativeEngine`] purely from a custom engine's `schema.json`.
    pub fn from_schema_json(schema_json: &str) -> Result<Self, String> {
        let val: Value =
            serde_json::from_str(schema_json).map_err(|e| format!("parse engine schema.json: {e}"))?;
        let target_id = val
            .get("id")
            .or_else(|| val.get("target"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Engine schema.json missing `id` or `target`.".to_string())?
            .to_string();
        let label = val
            .get("label")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&target_id)
            .to_string();
        let description = val
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let elements = val
            .get("elements")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let root_el = elements.first();
        let root_tag = root_el
            .and_then(|e| e.get("tag").or_else(|| e.get("name")))
            .and_then(Value::as_str)
            .unwrap_or("Stage")
            .to_string();

        // Automatically raise top-level schema `args` as Chat knobs (`controls`)!
        let mut controls = Vec::new();
        if let Some(args) = root_el.and_then(|e| e.get("args")).and_then(Value::as_array) {
            for arg in args.iter().take(6) {
                let Some(name) = arg.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let arg_label = arg
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or(name)
                    .to_string();
                let ty = arg.get("type").and_then(Value::as_str).unwrap_or("string");
                let (kind, options) = match ty {
                    "number" | "length" | "angle" => (EngineControlKind::Slider, vec![]),
                    "boolean" => (EngineControlKind::Toggle, vec![]),
                    "color" => (EngineControlKind::Color, vec![]),
                    "enum" => {
                        let opts = arg
                            .get("options")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_str)
                                    .map(|o| ControlOption {
                                        value: o.to_string(),
                                        label: o.to_string(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        (EngineControlKind::Pills, opts)
                    }
                    _ => continue,
                };
                let default_value = arg.get("default").cloned().unwrap_or_else(|| match kind {
                    EngineControlKind::Slider => json!(1.0),
                    EngineControlKind::Toggle => json!(true),
                    EngineControlKind::Color => json!("#85aed1"),
                    EngineControlKind::Pills => options
                        .first()
                        .map(|o| json!(o.value))
                        .unwrap_or_else(|| json!("default")),
                    EngineControlKind::Select => json!("default"),
                });
                controls.push(EngineControlSpec {
                    id: name.to_string(),
                    label: arg_label,
                    kind,
                    effect: ControlEffect::Live,
                    live_binding: Some(name.to_string()),
                    default_value,
                    min: arg.get("min").and_then(Value::as_f64),
                    max: arg.get("max").and_then(Value::as_f64),
                    step: arg.get("step").and_then(Value::as_f64),
                    options,
                    group: arg.get("group").and_then(Value::as_str).map(str::to_string),
                });
            }
        }

        let pipeline = val.get("pipeline");
        let supports_motion_arrows = pipeline
            .and_then(|p| p.get("supportsMotionArrows"))
            .and_then(Value::as_bool)
            .unwrap_or(false);

        let mut styles: Vec<ParsedStyle> = pipeline
            .and_then(|p| p.get("styles"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| {
                        let id = s.get("id").and_then(Value::as_str)?.to_string();
                        let label = s
                            .get("label")
                            .and_then(Value::as_str)
                            .unwrap_or(&id)
                            .to_string();
                        let description = s
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        Some(ParsedStyle {
                            id,
                            label,
                            description,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        if styles.is_empty() {
            styles = vec![
                ParsedStyle {
                    id: "balanced".to_string(),
                    label: format!("{label} Study A"),
                    description: "Balanced interpretation".to_string(),
                },
                ParsedStyle {
                    id: "expressive".to_string(),
                    label: format!("{label} Study B"),
                    description: "Expressive interpretation".to_string(),
                },
                ParsedStyle {
                    id: "minimal".to_string(),
                    label: format!("{label} Study C"),
                    description: "Minimal interpretation".to_string(),
                },
            ];
        }

        let clean_slug = target_id.replace('/', ".");
        let prompt_guide = pipeline
            .and_then(|p| p.get("promptGuide"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let doodle_semantics = pipeline
            .and_then(|p| p.get("doodleSemantics"))
            .or_else(|| val.get("doodleSemantics"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let element_tags: Vec<String> = elements
            .iter()
            .filter_map(|e| e.get("tag").or_else(|| e.get("name")).and_then(Value::as_str))
            .map(str::to_string)
            .collect();

        Ok(Self {
            target_id,
            label,
            description,
            root_tag,
            output_profile: format!("dotwork.{clean_slug}.v1"),
            controls,
            styles,
            supports_motion_arrows,
            prompt_guide,
            doodle_semantics,
            element_tags,
        })
    }
}

fn stable_hash(s: &str) -> usize {
    let mut h: u64 = 14695981039346656037;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h as usize
}

fn format_pc_arg_value(v: &Value) -> String {
    match v {
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")),
        _ => "\"default\"".to_string(),
    }
}

impl CreativeEngine for SchemaAgentCreativeEngine {
    fn target_id(&self) -> &str {
        &self.target_id
    }

    fn describe(&self, _ctx: &DescribeContext) -> EngineOffer {
        let mut accepted = vec![
            InputKind::Doodle,
            InputKind::Image,
            InputKind::Text,
            InputKind::Taste,
            InputKind::Candidate,
        ];
        if self.supports_motion_arrows {
            accepted.push(InputKind::MotionArrows);
        }
        EngineOffer {
            target_id: self.target_id.clone(),
            executor_version: "schema-agent-v1".to_string(),
            label: self.label.clone(),
            description: self.description.clone(),
            accepted_inputs: accepted,
            output_profiles: vec![self.output_profile.clone()],
            count: CountBounds {
                default: 3,
                min: 1,
                max: 6,
            },
            steering: SteeringCapabilities {
                supports_drift: true,
                supports_reference_pull: true,
                supports_selection_scope: false,
                supports_multi_parent_blend: false,
            },
            controls: self.controls.clone(),
            availability: EngineAvailability::Available,
            limitations: vec![],
        }
    }

    fn explore<'a>(
        &'a self,
        req: &'a ExploreRequest,
        host: &'a dyn HostCapabilities,
    ) -> CreativeExploreFuture<'a> {
        Box::pin(async move {
            if host.cancellation().is_cancelled() {
                return Ok(());
            }

            let locked: Option<SchemaEngineCheckpoint> = req
                .steering
                .lock_checkpoint
                .as_deref()
                .and_then(|s| s.strip_prefix("ckpt:schema:"))
                .and_then(|digest| host.read_artifact(digest).ok())
                .and_then(|(_, bytes)| serde_json::from_slice(&bytes).ok());

            host.emit(EngineEvent::Reflection {
                summary: format!(
                    "Composing {} {} takes through its native schema.",
                    req.count, self.label
                ),
                interpretation: req.instruction.clone(),
                diff: locked.as_ref().map(|ck| ReflectionDiff {
                    cut: vec![],
                    keep: vec![format!("locked {} ({})", ck.kind, ck.style_label)],
                    shift: vec!["varying downstream parameters".to_string()],
                }),
                editable_interpretation: false,
            });

            let slots: Vec<usize> = match req.target_slot {
                Some(s) => vec![s],
                None => (0..req.count).collect(),
            };
            let offset = stable_hash(&req.nonce) % self.styles.len();

            for slot in slots {
                if host.cancellation().is_cancelled() {
                    break;
                }
                let style = &self.styles[(offset + slot) % self.styles.len()];

                // Build deterministic per-slot parameters incorporating any Chat knob overrides
                let mut params = BTreeMap::new();
                for ctrl in &self.controls {
                    let val = req
                        .controls
                        .get(&ctrl.id)
                        .cloned()
                        .unwrap_or_else(|| match ctrl.kind {
                            EngineControlKind::Slider => {
                                let base = ctrl.default_value.as_f64().unwrap_or(1.0);
                                let step = ctrl.step.unwrap_or(0.1);
                                let nudged = base + (slot as f64 - 1.0) * step * 2.0;
                                let min = ctrl.min.unwrap_or(f64::MIN);
                                let max = ctrl.max.unwrap_or(f64::MAX);
                                json!((nudged.clamp(min, max) * 100.0).round() / 100.0)
                            }
                            _ => ctrl.default_value.clone(),
                        });
                    params.insert(ctrl.id.clone(), val);
                }

                let scene_pc = match locked.as_ref() {
                    Some(ck) if ck.kind == "artwork" => ck.artwork_pc.clone(),
                    _ => {
                        // Try real schema-guided LLM authoring (+ 1-turn compiler repair) when
                        // inference is available; fall back cleanly to deterministic composition offline.
                        let mut llm_scene: Option<String> = None;
                        if host.has_inference() {
                            let ref_images: Vec<VisionImageInput> = req
                                .inputs
                                .iter()
                                .filter(|i| matches!(i.kind, InputKind::Doodle | InputKind::Image))
                                .filter_map(|i| i.digest.as_deref())
                                .filter_map(|d| host.read_artifact(d).ok())
                                .take(2)
                                .map(|(mime, bytes)| VisionImageInput {
                                    mime_type: mime,
                                    data_base64: B64.encode(bytes),
                                })
                                .collect();
                            let sys = format!(
                                "You are authoring a Paperclip v2 (.pc) scene for custom engine `{}` ({}). \
                                 Allowed element tags: {:?}. {} {} \
                                 Return STRICT JSON only: {{\"scenePc\": \"target {} ...\"}}.",
                                self.target_id,
                                self.label,
                                self.element_tags,
                                self.prompt_guide.as_deref().unwrap_or(""),
                                self.doodle_semantics.as_deref().unwrap_or(""),
                                self.target_id,
                            );
                            let mut prompt = format!(
                                "Author option #{} of {} in style \"{}\" ({}).\nUser direction: {}\nControl values: {}",
                                slot + 1,
                                req.count,
                                style.label,
                                style.description,
                                req.instruction.as_deref().unwrap_or("Create an expressive scene."),
                                serde_json::to_string(&params).unwrap_or_else(|_| "{}".to_string()),
                            );
                            for attempt in 0..2 {
                                if host.cancellation().is_cancelled() {
                                    break;
                                }
                                let Ok(val) = host.inference_json(&sys, &prompt, &ref_images).await else {
                                    break;
                                };
                                let Some(src) = val
                                    .get("scenePc")
                                    .and_then(Value::as_str)
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                else {
                                    break;
                                };
                                let mut check = BTreeMap::new();
                                check.insert("scene.pc".to_string(), src.to_string());
                                let errs = host.validate_pc_draft(&check).unwrap_or_default();
                                if errs.is_empty() {
                                    llm_scene = Some(src.to_string());
                                    break;
                                }
                                if attempt == 0 {
                                    prompt = format!(
                                        "Repair these Paperclip parse errors:\n- {}\nReturn strict JSON `{{\"scenePc\": \"...\"}}` only.",
                                        errs.join("\n- ")
                                    );
                                }
                            }
                        }

                        if let Some(authored) = llm_scene {
                            authored
                        } else {
                            let args_str: Vec<String> = params
                                .iter()
                                .map(|(k, v)| format!("{k}: {}", format_pc_arg_value(v)))
                                .collect();
                            let args_clause = if args_str.is_empty() {
                                String::new()
                            } else {
                                format!("({})", args_str.join(", "))
                            };
                            format!(
                                "target {target}\n\n\
                                 public component Scene {{\n\
                                   render {root} stage{args} {{}}\n\
                                 }}\n",
                                target = self.target_id,
                                root = self.root_tag,
                                args = args_clause,
                            )
                        }
                    }
                };

                let mut pc_files = BTreeMap::new();
                pc_files.insert("scene.pc".to_string(), scene_pc.clone());

                if let Ok(errs) = host.validate_pc_draft(&pc_files) {
                    if !errs.is_empty() {
                        host.emit(EngineEvent::Failed {
                            slot,
                            code: "pc_validation_failed".to_string(),
                            message: errs.join("; "),
                            retryable: true,
                        });
                        continue;
                    }
                }

                let playable = host.write_artifact(
                    scene_pc.as_bytes(),
                    &format!("scene-{slot}.pc"),
                    "text/x-paperclip",
                    ArtifactRole::Playable,
                    &self.output_profile,
                    1,
                    vec![self.target_id.clone()],
                )?;

                let art_ckpt = SchemaEngineCheckpoint {
                    kind: "artwork".to_string(),
                    root_tag: self.root_tag.clone(),
                    artwork_pc: scene_pc.clone(),
                    style_id: style.id.clone(),
                    style_label: style.label.clone(),
                    params: params.clone(),
                };
                let param_ckpt = SchemaEngineCheckpoint {
                    kind: "parameters".to_string(),
                    ..art_ckpt.clone()
                };

                let art_ckpt_ref = host.write_artifact(
                    &serde_json::to_vec(&art_ckpt).unwrap_or_default(),
                    &format!("ckpt-art-{slot}.json"),
                    "application/json",
                    ArtifactRole::Checkpoint,
                    "dotwork.schema.checkpoint.v1",
                    1,
                    vec![],
                )?;
                let param_ckpt_ref = host.write_artifact(
                    &serde_json::to_vec(&param_ckpt).unwrap_or_default(),
                    &format!("ckpt-param-{slot}.json"),
                    "application/json",
                    ArtifactRole::Checkpoint,
                    "dotwork.schema.checkpoint.v1",
                    1,
                    vec![],
                )?;

                let (ckpt_a_label, ckpt_b_label) = if self.supports_motion_arrows {
                    ("Keep artwork", "Keep choreography")
                } else {
                    ("Keep structure", "Keep parameters")
                };

                let cand_id = format!(
                    "{}-{}-s{slot}",
                    self.target_id.replace('/', "-"),
                    req.nonce
                );
                host.emit(EngineEvent::Candidate {
                    slot,
                    candidate: Candidate {
                        id: cand_id,
                        revision: 1,
                        target_id: self.target_id.clone(),
                        label: format!("{} · {}", slot + 1, style.label),
                        readiness: CandidateReadiness::Ready,
                        artifacts: vec![playable],
                        checkpoints: vec![
                            CheckpointOffer {
                                checkpoint_ref: format!("ckpt:schema:{}", art_ckpt_ref.digest),
                                label: ckpt_a_label.to_string(),
                                description: Some(format!("Freeze {} composition", self.label)),
                            },
                            CheckpointOffer {
                                checkpoint_ref: format!("ckpt:schema:{}", param_ckpt_ref.digest),
                                label: ckpt_b_label.to_string(),
                                description: Some(format!("Freeze {} timing & controls", self.label)),
                            },
                        ],
                        controls: self.controls.clone(),
                        continuation: format!("ckpt:schema:{}", art_ckpt_ref.digest),
                        draft_take_ref: None,
                        active_pc_path: Some("scene.pc".to_string()),
                        parent_candidate_id: req.base.as_ref().map(|b| b.candidate_id.clone()),
                        parent_revision: req.base.as_ref().map(|b| b.revision),
                        locked_checkpoint: req.steering.lock_checkpoint.clone(),
                    },
                    doc_patch: Some(CandidateDocPatch {
                        pc_files,
                        extra_text_files: BTreeMap::new(),
                        asset_digests: BTreeMap::new(),
                        active_pc_path: Some("scene.pc".to_string()),
                        active_target: Some(self.target_id.clone()),
                        engine: Some(self.target_id.clone()),
                        summary: Some(if style.description.is_empty() {
                            format!("{} · {}", self.label, style.label)
                        } else {
                            format!("{} · {} — {}", self.label, style.label, style.description)
                        }),
                    }),
                });
            }

            Ok(())
        })
    }
}
