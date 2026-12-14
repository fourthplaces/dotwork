//! Brushwork Living Illustration [`CreativeEngine`] (`dotwork/brushwork`).
//!
//! Completely encapsulated behind the universal 2-verb seam (`describe` + `explore`):
//! - Zero dependency on `SessionStore`, Studio chat chrome, or vendor provider names.
//! - Root exploration (`Generate`): interprets seed doodle once → fans out `N` independent
//!   illustrated studies (bounded concurrency, per-slot isolation) → builds fast living
//!   Brushwork GPU previews packaged via canonical `dotwork_compiler::export::bundle_for_book`
//!   (containing compiled Metal MSL + WebGPU/WebGL2 passes for native iOS & Web playback!).
//! - Lazy enhancement (`Continue`, `fidelity: Full`): calls Hero-guided
//!   `brushwork_hero::peel_hero_with_host` first (using generic `HostCapabilities::inference_json`
//!   + `edit_image` to produce exact `<role>_<n>` layers), then falls back to blind `host.run_vision`
//!   `Cutout`) and finally the semantic saliency split (degrading cleanly when offline or on Linux
//!   without CoreML). Scenery becomes parallax `Backplate`s; explicit actors (tree / trunk / canopy /
//!   character / bird / butterfly) are rigged via `rig::rig_painting` into living painted entities
//!   whose swing data drives BOTH the native book and the Paperclip `Bone`/`Joint` source. Emits an
//!   immutable higher revision (`r2`/`r3`) without rug-pulling the inspected preview; an already
//!   sliced base reuses its immutable layer digests instead of re-peeling.
//! - Autonomous one-shot (`Generate`, `fidelity: Full`): doodle → illustration → peel → rigged
//!   playable in one request (bounded concurrency, cancellation-aware, same fallback chain).
//!   `fidelity: Preview` stays the cheap single-plane path (no vision calls).
//! - Stage-aware locking (`lock_checkpoint`):
//!   - `Keep illustration`: verifiably reuses the exact upstream illustration digest and varies
//!     downstream brushwork craft (`N` distinct filter/density/parallax/wind interpretations).
//!   - `Keep illustration & depth`: verifiably reuses the exact sliced layer manifest and varies
//!     living motion & brushwork treatment.

mod actors;
mod builder;
mod peel;
mod recipes;
mod rig;
mod scoped;
mod sketch;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Semaphore;

use crate::designer::VisionImageInput;
use crate::exploration::protocol::{
    ArtifactRole, Candidate, CandidateDocPatch, CandidateReadiness,
    CheckpointOffer, ControlEffect, ControlOption, CountBounds, CreativeEngine,
    CreativeExploreFuture, DescribeContext, EngineAvailability, EngineControlKind,
    EngineControlSpec, EngineEvent, EngineOffer, ExploreFidelity, ExploreIntent,
    ExploreRequest, HostCapabilities, InputKind, InteractionMode, ReflectionDiff,
    SteeringCapabilities,
};
use crate::ingest::extract_palette_from_image;
use builder::{build_brushwork_book_and_bundle, BrushworkBuild};
use peel::{
    compile_sliced, layer_asset_digests, peel_or_slice, peel_window,
    per_slot_peel_concurrency, persist_slice_layers, resolve_base_checkpoint,
    resolve_checkpoint_layers, run_full_fidelity_slot, BuildKnobs,
};
use recipes::{
    encode_png, map_clarifier_to_medium, sanitize_pc_ident, select_recipe,
    synthesize_local_study_png, to_pascal_case, CRAFT_RECIPES,
};

const OUTPUT_PROFILE_BRUSHWORK_GPU: &str = "dotwork.brushwork.gpu.v1";
const OUTPUT_PROFILE_STUDY_IMAGE: &str = "image.study.v1";
const OUTPUT_PROFILE_POSTER: &str = "image.poster.v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrushworkLayerRef {
    id: String,
    label: String,
    digest: String,
    depth_z: f32,
    sway: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrushworkCheckpointPayload {
    kind: String, // "illustration" | "sliced"
    interpretation: String,
    illustration_digest: String,
    medium: String,
    #[serde(default)]
    look_preset: Option<String>,
    palette: Vec<String>,
    #[serde(default)]
    layers: Vec<BrushworkLayerRef>,
}


pub struct BrushworkCreativeEngine;

impl BrushworkCreativeEngine {
    pub fn new() -> Self {
        Self
    }

    fn default_controls() -> Vec<EngineControlSpec> {
        vec![
            EngineControlSpec {
                id: "medium".to_string(),
                label: "Illustration Style".to_string(),
                kind: EngineControlKind::Pills,
                effect: ControlEffect::Reroll,
                live_binding: None,
                default_value: json!("auto"),
                min: None,
                max: None,
                step: None,
                options: vec![
                    ControlOption { value: "auto".into(), label: "Auto Mix".into() },
                    ControlOption { value: "watercolor".into(), label: "Watercolor".into() },
                    ControlOption { value: "gouache".into(), label: "Ghibli Gouache".into() },
                    ControlOption { value: "woodblock".into(), label: "Woodblock".into() },
                    ControlOption { value: "impasto".into(), label: "Impasto Oil".into() },
                    ControlOption { value: "ink-wash".into(), label: "Sumi-e Ink".into() },
                    ControlOption { value: "pastel".into(), label: "Pastel".into() },
                ],
                group: Some("Illustration".to_string()),
            },
            EngineControlSpec {
                id: "lookPreset".to_string(),
                label: "Brushwork Filter".to_string(),
                kind: EngineControlKind::Select,
                effect: ControlEffect::Live,
                live_binding: Some("look".to_string()),
                default_value: json!("auto"),
                min: None,
                max: None,
                step: None,
                options: vec![
                    ControlOption { value: "auto".into(), label: "Matched to Style".into() },
                    ControlOption { value: "gouache studio".into(), label: "Gouache Studio (Painterly)".into() },
                    ControlOption { value: "watercolour".into(), label: "Watercolour".into() },
                    ControlOption { value: "fine gouache".into(), label: "Fine Gouache".into() },
                    ControlOption { value: "impasto".into(), label: "Impasto".into() },
                    ControlOption { value: "oil on linen".into(), label: "Oil on Linen".into() },
                    ControlOption { value: "oil painting".into(), label: "Oil Painting (Painterly)".into() },
                    ControlOption { value: "oil framed".into(), label: "Oil Framed".into() },
                    ControlOption { value: "gallery oil".into(), label: "Gallery Oil".into() },
                    ControlOption { value: "sumi-e".into(), label: "Sumi-e".into() },
                    ControlOption { value: "ink".into(), label: "Ink".into() },
                    ControlOption { value: "chalk".into(), label: "Chalk".into() },
                    ControlOption { value: "pointillist".into(), label: "Pointillist".into() },
                    ControlOption { value: "moonlight".into(), label: "Moonlight".into() },
                ],
                group: Some("Brushwork Filter".to_string()),
            },
            EngineControlSpec {
                id: "paperTooth".to_string(),
                label: "Paper tooth".to_string(),
                kind: EngineControlKind::Slider,
                effect: ControlEffect::Live,
                live_binding: Some("paper".to_string()),
                default_value: json!(0.28),
                min: Some(0.0),
                max: Some(0.6),
                step: Some(0.02),
                options: vec![],
                group: Some("Brushwork Filter".to_string()),
            },
            EngineControlSpec {
                id: "bristleGrain".to_string(),
                label: "Bristles".to_string(),
                kind: EngineControlKind::Slider,
                effect: ControlEffect::Live,
                live_binding: Some("bristles".to_string()),
                default_value: json!(6.0),
                min: Some(1.0),
                max: Some(14.0),
                step: Some(1.0),
                options: vec![],
                group: Some("Brushwork Filter".to_string()),
            },
            EngineControlSpec {
                id: "strokeDensity".to_string(),
                label: "Stroke density".to_string(),
                kind: EngineControlKind::Slider,
                effect: ControlEffect::Live,
                live_binding: Some("density".to_string()),
                default_value: json!(1.0),
                min: Some(0.3),
                max: Some(1.6),
                step: Some(0.05),
                options: vec![],
                group: Some("Brushwork".to_string()),
            },
            EngineControlSpec {
                id: "depthParallax".to_string(),
                label: "Depth parallax".to_string(),
                kind: EngineControlKind::Slider,
                effect: ControlEffect::Live,
                live_binding: Some("depth".to_string()),
                default_value: json!(1.0),
                min: Some(0.0),
                max: Some(2.0),
                step: Some(0.05),
                options: vec![],
                group: Some("Brushwork".to_string()),
            },
            EngineControlSpec {
                id: "windSpeed".to_string(),
                label: "Wind speed".to_string(),
                kind: EngineControlKind::Slider,
                effect: ControlEffect::Live,
                live_binding: Some("wind".to_string()),
                default_value: json!(1.0),
                min: Some(0.0),
                max: Some(2.5),
                step: Some(0.05),
                options: vec![],
                group: Some("Motion".to_string()),
            },
        ]
    }
}


impl Default for BrushworkCreativeEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// `v` rounded to `decimals` places as the `f64` a `.pc` literal of that rounding parses to
/// (`Display` of the result prints exactly that literal).

impl CreativeEngine for BrushworkCreativeEngine {
    fn target_id(&self) -> &str {
        "dotwork/brushwork"
    }

    fn describe(&self, ctx: &DescribeContext) -> EngineOffer {
        let mut limitations = Vec::new();
        let availability = if ctx.has_image_generation {
            EngineAvailability::Available
        } else {
            limitations.push(
                "Using local stylized ink-and-wash painting (AI image generation offline)."
                    .to_string(),
            );
            EngineAvailability::Degraded
        };
        if !ctx.vision.supports_independent_layers {
            limitations.push(
                "Using semantic foreground-vs-atmosphere saliency decomposition (multi-layer vision service unavailable)."
                    .to_string(),
            );
        }
        EngineOffer {
            target_id: "dotwork/brushwork".to_string(),
            executor_version: "brushwork-v2".to_string(),
            label: "Brushwork Living Illustration".to_string(),
            description: Some(
                "Turns doodles into N distinct painted studies, fast live GPU previews, and lazy multi-layer living artwork."
                    .to_string(),
            ),
            accepted_inputs: vec![
                InputKind::Doodle,
                InputKind::Image,
                InputKind::Text,
                InputKind::Taste,
            ],
            output_profiles: vec![
                OUTPUT_PROFILE_BRUSHWORK_GPU.to_string(),
                OUTPUT_PROFILE_STUDY_IMAGE.to_string(),
                OUTPUT_PROFILE_POSTER.to_string(),
            ],
            count: CountBounds {
                default: 3,
                min: 1,
                max: 8,
            },
            steering: SteeringCapabilities {
                supports_drift: true,
                supports_reference_pull: true,
                supports_selection_scope: true,
                supports_multi_parent_blend: false,
            },
            controls: Self::default_controls(),
            availability,
            limitations,
        }
    }

    fn explore<'a>(
        &'a self,
        req: &'a ExploreRequest,
        host: &'a dyn HostCapabilities,
    ) -> CreativeExploreFuture<'a> {
        Box::pin(async move {
            let started = Instant::now();
            let cancel = host.cancellation();
            if cancel.is_cancelled() {
                return Ok(());
            }

            let wind_ctrl = req
                .controls
                .get("windSpeed")
                .and_then(Value::as_f64)
                .unwrap_or(1.0) as f32;
            let density_ctrl = req
                .controls
                .get("strokeDensity")
                .and_then(Value::as_f64)
                .unwrap_or(1.0) as f32;
            let depth_ctrl = req
                .controls
                .get("depthParallax")
                .and_then(Value::as_f64)
                .unwrap_or(1.0) as f32;
            let look_preset_ctrl = req
                .controls
                .get("lookPreset")
                .and_then(Value::as_str)
                .map(str::to_string);
            let paper_ctrl = req
                .controls
                .get("paperTooth")
                .and_then(Value::as_f64)
                .map(|v| v as f32);
            let bristles_ctrl = req
                .controls
                .get("bristleGrain")
                .and_then(Value::as_f64)
                .map(|v| v as f32);
            let clarifier_medium = req
                .clarifier_answers
                .get("art_direction")
                .and_then(|ans| map_clarifier_to_medium(ans));
            let medium_pref = clarifier_medium.or_else(|| {
                req.controls
                    .get("medium")
                    .and_then(Value::as_str)
                    .filter(|m| !m.is_empty() && *m != "auto")
            });
            let drift = req.steering.drift.unwrap_or(0.5).clamp(0.0, 1.0);

            // =========================================================================
            // PATH 1: `Continue` (Lazy Deep Slicing & Rigging -> Immutable Higher Revision)
            // =========================================================================
            if req.intent == ExploreIntent::Continue {
                let base = req
                    .base
                    .as_ref()
                    .ok_or_else(|| "Continue requires a base candidate.".to_string())?;
                let mut payload = resolve_base_checkpoint(host, base)?;

                let (_, ill_bytes) = host.read_artifact(&payload.illustration_digest)?;

                // Reuse: an already-sliced base keeps its immutable layer digests (no re-peel).
                let reused_layers = if payload.kind == "sliced" {
                    resolve_checkpoint_layers(host, &payload.layers)
                } else {
                    None
                };
                let (raw_layers, single_cutout, stored_layer_refs) = if let Some(layers) = reused_layers {
                    host.emit(EngineEvent::Progress {
                        slot: Some(0),
                        label: "Reusing peeled layers…".to_string(),
                        detail: Some("Keeping the exact sliced layers and re-rigging living actors".to_string()),
                        fraction: Some(0.35),
                    });
                    (layers, None, payload.layers.clone())
                } else {
                    host.emit(EngineEvent::Progress {
                        slot: Some(0),
                        label: "Peeling depth layers…".to_string(),
                        detail: Some("Separating sky, scenery, and living actors for parallax & rigging".to_string()),
                        fraction: Some(0.35),
                    });
                    // Stage 2: Hero-guided peel first, then blind semantic slicing (zero vendor/OS
                    // names in engine; host routes to its layered / cutout services). Never strip cuts!
                    let slice = peel_or_slice(
                        host,
                        &ill_bytes,
                        host.budget().max_concurrency,
                        peel_window(host.budget(), started),
                    )
                    .await;
                    if slice.cancelled || cancel.is_cancelled() {
                        return Ok(());
                    }
                    // Persist each sliced semantic layer so downstream locks reuse exact digests.
                    let refs = persist_slice_layers(host, &ill_bytes, &slice)?;
                    (slice.layers, slice.single_cutout, refs)
                };
                if cancel.is_cancelled() {
                    return Ok(());
                }

                payload.kind = "sliced".to_string();
                payload.layers = stored_layer_refs.clone();

                let recipe = CRAFT_RECIPES
                    .iter()
                    .find(|r| r.medium == payload.medium)
                    .unwrap_or(&CRAFT_RECIPES[0]);
                let active_look_override = look_preset_ctrl
                    .clone()
                    .or_else(|| payload.look_preset.clone());

                let BrushworkBuild {
                    book_json,
                    gpu_bundle,
                    pc_files,
                    rigged_actors,
                } = compile_sliced(
                    payload.interpretation.clone(),
                    recipe,
                    ill_bytes.clone(),
                    raw_layers,
                    single_cutout,
                    BuildKnobs {
                        wind: wind_ctrl,
                        density: density_ctrl,
                        depth: depth_ctrl,
                        look_override: active_look_override,
                        paper: paper_ctrl,
                        bristles: bristles_ctrl,
                    },
                )
                .await?;
                if cancel.is_cancelled() {
                    return Ok(());
                }
                let layer_count_label = stored_layer_refs.len().max(2);

                let study_ref = host.write_artifact(
                    &ill_bytes,
                    "illustration.png",
                    "image/png",
                    ArtifactRole::Study,
                    OUTPUT_PROFILE_STUDY_IMAGE,
                    1,
                    vec![],
                )?;
                let book_ref = host.write_artifact(
                    &book_json,
                    "book.json",
                    "application/json",
                    ArtifactRole::Source,
                    "dotwork.book.v1",
                    1,
                    vec![],
                )?;
                let bundle_ref = host.write_artifact(
                    &gpu_bundle,
                    "brushwork-sliced.dotwork",
                    "application/zip",
                    ArtifactRole::Playable,
                    OUTPUT_PROFILE_BRUSHWORK_GPU,
                    1,
                    vec!["brushwork-gpu".to_string()],
                )?;

                let sliced_ckpt_bytes =
                    serde_json::to_vec(&payload).map_err(|e| format!("encode checkpoint: {e}"))?;
                let sliced_ckpt_art = host.write_artifact(
                    &sliced_ckpt_bytes,
                    "sliced-checkpoint.json",
                    "application/json",
                    ArtifactRole::Checkpoint,
                    "dotwork.brushwork.checkpoint.v1",
                    1,
                    vec![],
                )?;

                let ill_only_payload = BrushworkCheckpointPayload {
                    kind: "illustration".to_string(),
                    layers: vec![],
                    ..payload.clone()
                };
                let ill_ckpt_art = host.write_artifact(
                    &serde_json::to_vec(&ill_only_payload).unwrap_or_default(),
                    "illustration-checkpoint.json",
                    "application/json",
                    ArtifactRole::Checkpoint,
                    "dotwork.brushwork.checkpoint.v1",
                    1,
                    vec![],
                )?;

                let mut asset_digests = BTreeMap::new();
                asset_digests.insert("book.json".to_string(), book_ref.digest.clone());
                asset_digests.insert("brushwork.dotwork".to_string(), bundle_ref.digest.clone());
                asset_digests.insert("study.png".to_string(), study_ref.digest.clone());
                for lr in &stored_layer_refs {
                    let clean_id = sanitize_pc_ident(&lr.id);
                    asset_digests.insert(format!("layers/{clean_id}.png"), lr.digest.clone());
                }

                host.emit(EngineEvent::Reflection {
                    summary: format!(
                        "Semantically sliced {} layers for \"{}\" with {} filter — ready in Dotwork Designer.",
                        layer_count_label,
                        payload.interpretation,
                        recipe.look_preset
                    ),
                    interpretation: Some(payload.interpretation.clone()),
                    diff: Some(ReflectionDiff {
                        cut: vec![],
                        keep: vec!["chosen illustration".to_string()],
                        shift: vec![
                            format!("{} semantic layers rigged", layer_count_label),
                            format!("{} living actors animated", rigged_actors.len()),
                            format!("{} brushwork filter matched", recipe.look_preset),
                        ],
                    }),
                    editable_interpretation: false,
                });

                host.emit(EngineEvent::Candidate {
                    slot: 0,
                    candidate: Candidate {
                        id: base.candidate_id.clone(),
                        revision: base.revision + 1,
                        target_id: "dotwork/brushwork".to_string(),
                        label: format!("{} · {} ({} layers)", recipe.name, recipe.look_preset, layer_count_label),
                        readiness: CandidateReadiness::Ready,
                        artifacts: vec![study_ref, bundle_ref],
                        checkpoints: vec![
                            CheckpointOffer {
                                checkpoint_ref: format!("ckpt:bw:{}", ill_ckpt_art.digest),
                                label: "Keep illustration".to_string(),
                                description: Some("Freeze the painted artwork and vary brushwork filters & motion".to_string()),
                            },
                            CheckpointOffer {
                                checkpoint_ref: format!("ckpt:bw:{}", sliced_ckpt_art.digest),
                                label: "Keep illustration & depth".to_string(),
                                description: Some("Freeze all sliced depth layers and vary motion & pigment feel".to_string()),
                            },
                        ],
                        controls: Self::default_controls(),
                        continuation: format!("ckpt:bw:{}", sliced_ckpt_art.digest),
                        draft_take_ref: None,
                        parent_candidate_id: Some(base.candidate_id.clone()),
                        parent_revision: Some(base.revision),
                        locked_checkpoint: req.steering.lock_checkpoint.clone(),
                    },
                    doc_patch: Some(CandidateDocPatch {
                        pc_files,
                        extra_text_files: BTreeMap::new(),
                        asset_digests,
                        active_pc_path: Some("brushwork.pc".to_string()),
                        active_target: Some("dotwork/brushwork".to_string()),
                        engine: Some("brushwork".to_string()),
                        summary: Some(format!(
                            "Brushwork {} ({} depth layers)",
                            recipe.name,
                            stored_layer_refs.len()
                        )),
                    }),
                });
                return Ok(());
            }

            // =========================================================================
            // PATH 2: Stage-Aware Locked Branching (`Keep illustration` / `Keep depth`)
            // =========================================================================
            if let Some(lock_ref) = req
                .steering
                .lock_checkpoint
                .as_deref()
                .and_then(|s| s.strip_prefix("ckpt:bw:"))
            {
                let (_, ckpt_bytes) = host.read_artifact(lock_ref)?;
                let locked: BrushworkCheckpointPayload = serde_json::from_slice(&ckpt_bytes)
                    .map_err(|e| format!("decode locked Brushwork checkpoint: {e}"))?;
                let (_, ill_bytes) = host.read_artifact(&locked.illustration_digest)?;

                let mut resolved_layers: Vec<(String, String, Vec<u8>, f32, f32)> = Vec::new();
                for lr in &locked.layers {
                    if let Ok((_, lbytes)) = host.read_artifact(&lr.digest) {
                        resolved_layers.push((
                            lr.id.clone(),
                            lr.label.clone(),
                            lbytes,
                            lr.depth_z,
                            lr.sway,
                        ));
                    }
                }

                host.emit(EngineEvent::Reflection {
                    summary: format!(
                        "Keeping your exact {} — exploring {} living brushwork craft treatments.",
                        if locked.kind == "sliced" { "sliced artwork" } else { "illustration" },
                        req.count
                    ),
                    interpretation: Some(locked.interpretation.clone()),
                    diff: Some(ReflectionDiff {
                        cut: vec![],
                        keep: vec!["exact illustration".to_string()],
                        shift: vec!["brushwork texture, density & wind".to_string()],
                    }),
                    editable_interpretation: false,
                });

                let slots: Vec<usize> = match req.target_slot {
                    Some(s) => vec![s],
                    None => (0..req.count).collect(),
                };
                let sem = Arc::new(Semaphore::new(host.budget().max_concurrency.max(1)));
                let ill_bytes = Arc::new(ill_bytes);
                let resolved_layers = Arc::new(resolved_layers);
                let locked = Arc::new(locked);
                let lock_ref_owned = lock_ref.to_string();
                let mut futs = Vec::with_capacity(slots.len());

                for slot in slots {
                    let sem = Arc::clone(&sem);
                    let cancel = cancel.clone();
                    let ill_bytes = Arc::clone(&ill_bytes);
                    let resolved_layers = Arc::clone(&resolved_layers);
                    let locked = Arc::clone(&locked);
                    let lock_ref_owned = lock_ref_owned.clone();
                    let nonce = req.nonce.clone();
                    let base_ref = req.base.clone();
                    let recipe = select_recipe(slot, &req.nonce, medium_pref, drift);
                    let look_override_slot = look_preset_ctrl.clone();

                    futs.push(async move {
                        let _permit = sem.acquire_owned().await.ok();
                        if cancel.is_cancelled() {
                            return;
                        }
                        let ill_c = Arc::clone(&ill_bytes);
                        let layers_c = Arc::clone(&resolved_layers);
                        let title_c = locked.interpretation.clone();
                        let look_override_c = look_override_slot.clone();
                        let compiled = tokio::task::spawn_blocking(move || {
                            let layer_slices: Vec<(&str, &str, &[u8], f32, f32)> = layers_c
                                .iter()
                                .map(|(id, lbl, b, z, s)| {
                                    (id.as_str(), lbl.as_str(), b.as_slice(), *z, *s)
                                })
                                .collect();
                            build_brushwork_book_and_bundle(
                                &title_c,
                                recipe,
                                &ill_c,
                                &layer_slices,
                                None,
                                false,
                                wind_ctrl,
                                density_ctrl,
                                depth_ctrl,
                                look_override_c.as_deref(),
                                paper_ctrl,
                                bristles_ctrl,
                            )
                        })
                        .await;

                        let BrushworkBuild {
                            book_json,
                            gpu_bundle,
                            pc_files,
                            ..
                        } = match compiled {
                            Ok(Ok(v)) => v,
                            Ok(Err(e)) => {
                                host.emit(EngineEvent::Failed {
                                    slot,
                                    code: "brushwork_compile_failed".to_string(),
                                    message: e,
                                    retryable: true,
                                });
                                return;
                            }
                            Err(e) => {
                                host.emit(EngineEvent::Failed {
                                    slot,
                                    code: "brushwork_compile_join_failed".to_string(),
                                    message: e.to_string(),
                                    retryable: true,
                                });
                                return;
                            }
                        };

                        let Ok(study_ref) = host.write_artifact(
                            &ill_bytes,
                            "illustration.png",
                            "image/png",
                            ArtifactRole::Study,
                            OUTPUT_PROFILE_STUDY_IMAGE,
                            1,
                            vec![],
                        ) else {
                            return;
                        };
                        let Ok(book_ref) = host.write_artifact(
                            &book_json,
                            "book.json",
                            "application/json",
                            ArtifactRole::Source,
                            "dotwork.book.v1",
                            1,
                            vec![],
                        ) else {
                            return;
                        };
                        let Ok(bundle_ref) = host.write_artifact(
                            &gpu_bundle,
                            &format!("brushwork-craft-{slot}.dotwork"),
                            "application/zip",
                            ArtifactRole::Playable,
                            OUTPUT_PROFILE_BRUSHWORK_GPU,
                            1,
                            vec!["brushwork-gpu".to_string()],
                        ) else {
                            return;
                        };

                        let mut next_ckpt = (*locked).clone();
                        next_ckpt.medium = recipe.medium.to_string();
                        next_ckpt.look_preset = Some(
                            look_override_slot
                                .as_deref()
                                .filter(|s| !s.is_empty() && *s != "auto")
                                .unwrap_or(recipe.look_preset)
                                .to_string(),
                        );
                        let Ok(next_ckpt_art) = host.write_artifact(
                            &serde_json::to_vec(&next_ckpt).unwrap_or_default(),
                            &format!("ckpt-craft-{slot}.json"),
                            "application/json",
                            ArtifactRole::Checkpoint,
                            "dotwork.brushwork.checkpoint.v1",
                            1,
                            vec![],
                        ) else {
                            return;
                        };

                        let mut asset_digests = BTreeMap::new();
                        asset_digests.insert("book.json".to_string(), book_ref.digest.clone());
                        asset_digests
                            .insert("brushwork.dotwork".to_string(), bundle_ref.digest.clone());
                        for lr in &locked.layers {
                            let clean_id = sanitize_pc_ident(&lr.id);
                            asset_digests.insert(format!("layers/{clean_id}.png"), lr.digest.clone());
                        }

                        let cand_id = format!("bw-{nonce}-c{slot}");
                        host.emit(EngineEvent::Candidate {
                            slot,
                            candidate: Candidate {
                                id: cand_id,
                                revision: 1,
                                target_id: "dotwork/brushwork".to_string(),
                                label: format!("{} · {}", slot + 1, recipe.name),
                                readiness: if locked.kind == "sliced" {
                                    CandidateReadiness::Ready
                                } else {
                                    CandidateReadiness::Preview
                                },
                                artifacts: vec![study_ref, bundle_ref],
                                checkpoints: vec![CheckpointOffer {
                                    checkpoint_ref: format!("ckpt:bw:{lock_ref_owned}"),
                                    label: if locked.kind == "sliced" {
                                        "Keep illustration & depth".to_string()
                                    } else {
                                        "Keep illustration".to_string()
                                    },
                                    description: Some(
                                        "Preserves exact upstream artwork digest".to_string(),
                                    ),
                                }],
                                controls: Self::default_controls(),
                                continuation: format!("ckpt:bw:{}", next_ckpt_art.digest),
                                draft_take_ref: None,
                                parent_candidate_id: base_ref
                                    .as_ref()
                                    .map(|b| b.candidate_id.clone()),
                                parent_revision: base_ref.as_ref().map(|b| b.revision),
                                locked_checkpoint: Some(format!("ckpt:bw:{lock_ref_owned}")),
                            },
                            doc_patch: Some(CandidateDocPatch {
                                pc_files,
                                extra_text_files: BTreeMap::new(),
                                asset_digests,
                                active_pc_path: Some("brushwork.pc".to_string()),
                                active_target: Some("dotwork/brushwork".to_string()),
                                engine: Some("brushwork".to_string()),
                                summary: Some(format!("Brushwork {}", recipe.name)),
                            }),
                        });
                    });
                }
                futures_util::future::join_all(futs).await;
                return Ok(());
            }

            // =========================================================================
            // PATH 2B: Scoped Selection Refinement (Edit ONLY circled region / selected layer)
            // =========================================================================
            if let (Some(base), Some(selection)) =
                (req.base.as_ref(), req.steering.selection.as_ref())
            {
                let parent_ckpt = resolve_base_checkpoint(host, base)?;
                let (_, parent_ill_bytes) = host.read_artifact(&parent_ckpt.illustration_digest)?;
                let edit_instruction = req
                    .instruction
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        req.interpretation_override
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                    })
                    .or_else(|| {
                        selection
                            .label
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                    })
                    .unwrap_or("Refine selected subject while preserving surrounding artwork")
                    .to_string();

                let recipe_base = CRAFT_RECIPES
                    .iter()
                    .find(|r| r.medium == parent_ckpt.medium)
                    .unwrap_or(&CRAFT_RECIPES[0]);
                let slots: Vec<usize> = match req.target_slot {
                    Some(s) => vec![s],
                    None => (0..req.count.max(1)).collect(),
                };

                if parent_ckpt.kind == "sliced" && !parent_ckpt.layers.is_empty() {
                    let mut parent_layers: Vec<(BrushworkLayerRef, Vec<u8>)> =
                        Vec::with_capacity(parent_ckpt.layers.len());
                    for lr in &parent_ckpt.layers {
                        let (_, lbytes) = host.read_artifact(&lr.digest)?;
                        parent_layers.push((lr.clone(), lbytes));
                    }
                    let Some(target_idx) = scoped::select_target_layer(&parent_layers, selection)
                    else {
                        host.emit(EngineEvent::Failed {
                            slot: slots.first().copied().unwrap_or(0),
                            code: "selection_scope_error".to_string(),
                            message: "Selected Brushwork layer or region did not match any layer in the parent candidate."
                                .to_string(),
                            retryable: false,
                        });
                        return Ok(());
                    };

                    let target_ref = &parent_layers[target_idx].0;
                    let target_label = target_ref.label.clone();
                    let target_id = target_ref.id.clone();
                    let is_opaque_base = target_id.starts_with("sky_base")
                        || target_id == "layer-backdrop"
                        || target_idx == 0;
                    let locked_labels: Vec<String> = parent_layers
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| *i != target_idx)
                        .map(|(_, (lr, _))| lr.label.clone())
                        .collect();

                    host.emit(EngineEvent::Reflection {
                        summary: format!(
                            "Refining only \"{target_label}\" while preserving {} unrelated layer(s) and their motion intact.",
                            locked_labels.len()
                        ),
                        interpretation: Some(parent_ckpt.interpretation.clone()),
                        diff: Some(ReflectionDiff {
                            cut: vec![],
                            keep: locked_labels.clone(),
                            shift: vec![format!("{target_label}: {edit_instruction}")],
                        }),
                        editable_interpretation: false,
                    });

                    let sem = Arc::new(Semaphore::new(host.budget().max_concurrency.max(1)));
                    let parent_layers = Arc::new(parent_layers);
                    let parent_ill_bytes = Arc::new(parent_ill_bytes);
                    let parent_ckpt = Arc::new(parent_ckpt);
                    let selection_owned = selection.clone();
                    let mut futs = Vec::with_capacity(slots.len());

                    for slot in slots {
                        let sem = Arc::clone(&sem);
                        let cancel = cancel.clone();
                        let parent_layers = Arc::clone(&parent_layers);
                        let parent_ill_bytes = Arc::clone(&parent_ill_bytes);
                        let parent_ckpt = Arc::clone(&parent_ckpt);
                        let selection_owned = selection_owned.clone();
                        let edit_instruction = edit_instruction.clone();
                        let target_label = target_label.clone();
                        let target_id = target_id.clone();
                        let nonce = req.nonce.clone();
                        let base_ref = base.clone();
                        let look_override_slot = look_preset_ctrl
                            .clone()
                            .or_else(|| parent_ckpt.look_preset.clone());
                        let slot_recipe = if slot == 0 {
                            recipe_base
                        } else {
                            select_recipe(slot, &req.nonce, Some(recipe_base.medium), drift)
                        };

                        futs.push(async move {
                            let _permit = sem.acquire_owned().await.ok();
                            if cancel.is_cancelled() {
                                return;
                            }
                            let target_parent_bytes = parent_layers[target_idx].1.clone();
                            let edited_layer_bytes = if host.has_image_generation() {
                                let prompt = scoped::build_scoped_edit_prompt(
                                    &target_label,
                                    &edit_instruction,
                                    selection_owned.region,
                                    is_opaque_base,
                                );
                                let refs = vec![
                                    VisionImageInput {
                                        mime_type: "image/png".to_string(),
                                        data_base64: B64.encode(&target_parent_bytes),
                                    },
                                    VisionImageInput {
                                        mime_type: "image/png".to_string(),
                                        data_base64: B64.encode(&*parent_ill_bytes),
                                    },
                                ];
                                match host.edit_image(&prompt, &refs).await {
                                    Ok(raw) => {
                                        let tp = target_parent_bytes.clone();
                                        let reg = selection_owned.region;
                                        match tokio::task::spawn_blocking(move || {
                                            scoped::composite_region_edit(
                                                &tp,
                                                &raw,
                                                reg,
                                                is_opaque_base,
                                            )
                                        })
                                        .await
                                        {
                                            Ok(Ok(png)) => png,
                                            Ok(Err(e)) => {
                                                host.emit(EngineEvent::Failed {
                                                    slot,
                                                    code: "scoped_edit_failed".to_string(),
                                                    message: e,
                                                    retryable: true,
                                                });
                                                return;
                                            }
                                            Err(e) => {
                                                host.emit(EngineEvent::Failed {
                                                    slot,
                                                    code: "scoped_edit_failed".to_string(),
                                                    message: e.to_string(),
                                                    retryable: true,
                                                });
                                                return;
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        host.emit(EngineEvent::Failed {
                                            slot,
                                            code: "scoped_edit_failed".to_string(),
                                            message: e,
                                            retryable: true,
                                        });
                                        return;
                                    }
                                }
                            } else {
                                let tp = target_parent_bytes.clone();
                                let reg = selection_owned.region;
                                let tint = slot_recipe.tint_rgb;
                                match tokio::task::spawn_blocking(move || {
                                    scoped::synthesize_local_scoped_edit(&tp, reg, slot, tint)
                                })
                                .await
                                {
                                    Ok(Ok(png)) => png,
                                    Ok(Err(e)) => {
                                        host.emit(EngineEvent::Failed {
                                            slot,
                                            code: "scoped_edit_failed".to_string(),
                                            message: e,
                                            retryable: true,
                                        });
                                        return;
                                    }
                                    Err(e) => {
                                        host.emit(EngineEvent::Failed {
                                            slot,
                                            code: "scoped_edit_failed".to_string(),
                                            message: e.to_string(),
                                            retryable: true,
                                        });
                                        return;
                                    }
                                }
                            };

                            if cancel.is_cancelled() {
                                return;
                            }

                            let Ok(new_layer_art) = host.write_artifact(
                                &edited_layer_bytes,
                                &format!("{target_id}-scoped-{slot}.png"),
                                "image/png",
                                ArtifactRole::Checkpoint,
                                "image.layer.v1",
                                1,
                                vec![],
                            ) else {
                                return;
                            };

                            let mut next_layer_refs: Vec<BrushworkLayerRef> =
                                parent_ckpt.layers.clone();
                            next_layer_refs[target_idx].digest = new_layer_art.digest.clone();

                            let mut next_raw_layers: Vec<(String, String, Vec<u8>, f32, f32)> =
                                Vec::with_capacity(parent_layers.len());
                            for (idx, (lr, bytes)) in parent_layers.iter().enumerate() {
                                let layer_bytes = if idx == target_idx {
                                    edited_layer_bytes.clone()
                                } else {
                                    bytes.clone()
                                };
                                next_raw_layers.push((
                                    lr.id.clone(),
                                    lr.label.clone(),
                                    layer_bytes,
                                    lr.depth_z,
                                    lr.sway,
                                ));
                            }

                            let updated_study_png =
                                scoped::composite_layers_to_study(&next_raw_layers, &parent_ill_bytes)
                                    .unwrap_or_else(|_| (*parent_ill_bytes).clone());

                            let build = match compile_sliced(
                                parent_ckpt.interpretation.clone(),
                                recipe_base,
                                updated_study_png.clone(),
                                next_raw_layers,
                                None,
                                BuildKnobs {
                                    wind: wind_ctrl,
                                    density: density_ctrl,
                                    depth: depth_ctrl,
                                    look_override: look_override_slot.clone(),
                                    paper: paper_ctrl,
                                    bristles: bristles_ctrl,
                                },
                            )
                            .await
                            {
                                Ok(b) => b,
                                Err(e) => {
                                    host.emit(EngineEvent::Failed {
                                        slot,
                                        code: "brushwork_compile_failed".to_string(),
                                        message: e,
                                        retryable: true,
                                    });
                                    return;
                                }
                            };

                            // Pre-promotion preservation verification: locked layers MUST retain
                            // exact content-addressed digests and survive compilation intact.
                            if let Err(e) = scoped::verify_scoped_edit_preservation(
                                &parent_ckpt.layers,
                                &next_layer_refs,
                                target_idx,
                                &build.book_json,
                            ) {
                                host.emit(EngineEvent::Failed {
                                    slot,
                                    code: "scoped_preservation_failed".to_string(),
                                    message: e,
                                    retryable: false,
                                });
                                return;
                            }

                            let Ok(study_ref) = host.write_artifact(
                                &updated_study_png,
                                &format!("study-scoped-{slot}.png"),
                                "image/png",
                                ArtifactRole::Study,
                                OUTPUT_PROFILE_STUDY_IMAGE,
                                1,
                                vec![],
                            ) else {
                                return;
                            };
                            let Ok(book_ref) = host.write_artifact(
                                &build.book_json,
                                &format!("book-scoped-{slot}.json"),
                                "application/json",
                                ArtifactRole::Source,
                                "dotwork.book.v1",
                                1,
                                vec![],
                            ) else {
                                return;
                            };
                            let Ok(bundle_ref) = host.write_artifact(
                                &build.gpu_bundle,
                                &format!("brushwork-scoped-{slot}.dotwork"),
                                "application/zip",
                                ArtifactRole::Playable,
                                OUTPUT_PROFILE_BRUSHWORK_GPU,
                                1,
                                vec!["brushwork-gpu".to_string()],
                            ) else {
                                return;
                            };

                            let next_ckpt = BrushworkCheckpointPayload {
                                kind: "sliced".to_string(),
                                interpretation: parent_ckpt.interpretation.clone(),
                                illustration_digest: study_ref.digest.clone(),
                                medium: parent_ckpt.medium.clone(),
                                look_preset: look_override_slot.clone(),
                                palette: parent_ckpt.palette.clone(),
                                layers: next_layer_refs.clone(),
                            };
                            let Ok(next_ckpt_art) = host.write_artifact(
                                &serde_json::to_vec(&next_ckpt).unwrap_or_default(),
                                &format!("ckpt-scoped-{slot}.json"),
                                "application/json",
                                ArtifactRole::Checkpoint,
                                "dotwork.brushwork.checkpoint.v1",
                                1,
                                vec![],
                            ) else {
                                return;
                            };

                            let mut asset_digests = BTreeMap::new();
                            asset_digests.insert("book.json".to_string(), book_ref.digest.clone());
                            asset_digests.insert(
                                "brushwork.dotwork".to_string(),
                                bundle_ref.digest.clone(),
                            );
                            asset_digests.insert("study.png".to_string(), study_ref.digest.clone());
                            layer_asset_digests(&next_layer_refs, &mut asset_digests);

                            host.emit(EngineEvent::Candidate {
                                slot,
                                candidate: Candidate {
                                    id: format!("bw-{nonce}-r{slot}"),
                                    revision: 1,
                                    target_id: "dotwork/brushwork".to_string(),
                                    label: format!(
                                        "{} · {} ({} refined)",
                                        slot + 1,
                                        recipe_base.name,
                                        target_label
                                    ),
                                    readiness: CandidateReadiness::Ready,
                                    artifacts: vec![study_ref, bundle_ref],
                                    checkpoints: vec![CheckpointOffer {
                                        checkpoint_ref: format!("ckpt:bw:{}", next_ckpt_art.digest),
                                        label: "Keep illustration & depth".to_string(),
                                        description: Some(
                                            "Freeze all layers after scoped refinement".to_string(),
                                        ),
                                    }],
                                    controls: Self::default_controls(),
                                    continuation: format!("ckpt:bw:{}", next_ckpt_art.digest),
                                    draft_take_ref: None,
                                    parent_candidate_id: Some(base_ref.candidate_id.clone()),
                                    parent_revision: Some(base_ref.revision),
                                    locked_checkpoint: None,
                                },
                                doc_patch: Some(CandidateDocPatch {
                                    pc_files: build.pc_files,
                                    extra_text_files: BTreeMap::new(),
                                    asset_digests,
                                    active_pc_path: Some("brushwork.pc".to_string()),
                                    active_target: Some("dotwork/brushwork".to_string()),
                                    engine: Some("brushwork".to_string()),
                                    summary: Some(format!(
                                        "Scoped refinement on {target_label}: {edit_instruction}"
                                    )),
                                }),
                            });
                        });
                    }
                    futures_util::future::join_all(futs).await;
                    return Ok(());
                }

                // Unsliced parent candidate + circled NormalizedRegion: strictly mask raster edit
                // inside `selection.region` so pixels outside stay byte-exact to the parent study.
                if let Some(region) = selection.region {
                    host.emit(EngineEvent::Reflection {
                        summary: format!(
                            "Refining only the circled region while keeping surrounding artwork intact: {edit_instruction}."
                        ),
                        interpretation: Some(parent_ckpt.interpretation.clone()),
                        diff: Some(ReflectionDiff {
                            cut: vec![],
                            keep: vec!["surrounding illustration pixels".to_string()],
                            shift: vec![edit_instruction.clone()],
                        }),
                        editable_interpretation: false,
                    });
                    let look_override_slot = look_preset_ctrl
                        .clone()
                        .or_else(|| parent_ckpt.look_preset.clone());
                    for slot in slots {
                        if cancel.is_cancelled() {
                            return Ok(());
                        }
                        let slot_recipe = if slot == 0 {
                            recipe_base
                        } else {
                            select_recipe(slot, &req.nonce, Some(recipe_base.medium), drift)
                        };
                        let updated_study = if host.has_image_generation() {
                            let prompt = scoped::build_scoped_edit_prompt(
                                selection.label.as_deref().unwrap_or("circled region"),
                                &edit_instruction,
                                Some(region),
                                true,
                            );
                            let refs = vec![VisionImageInput {
                                mime_type: "image/png".to_string(),
                                data_base64: B64.encode(&parent_ill_bytes),
                            }];
                            match host.edit_image(&prompt, &refs).await {
                                Ok(raw) => scoped::composite_region_edit(
                                    &parent_ill_bytes,
                                    &raw,
                                    Some(region),
                                    true,
                                )?,
                                Err(e) => {
                                    host.emit(EngineEvent::Failed {
                                        slot,
                                        code: "scoped_edit_failed".to_string(),
                                        message: e,
                                        retryable: true,
                                    });
                                    continue;
                                }
                            }
                        } else {
                            scoped::synthesize_local_scoped_edit(
                                &parent_ill_bytes,
                                Some(region),
                                slot,
                                slot_recipe.tint_rgb,
                            )?
                        };

                        let study_ref = host.write_artifact(
                            &updated_study,
                            &format!("study-region-{slot}.png"),
                            "image/png",
                            ArtifactRole::Study,
                            OUTPUT_PROFILE_STUDY_IMAGE,
                            1,
                            vec![],
                        )?;
                        let build = build_brushwork_book_and_bundle(
                            &parent_ckpt.interpretation,
                            recipe_base,
                            &updated_study,
                            &[],
                            None,
                            false,
                            wind_ctrl,
                            density_ctrl,
                            depth_ctrl,
                            look_override_slot.as_deref(),
                            paper_ctrl,
                            bristles_ctrl,
                        )?;
                        let book_ref = host.write_artifact(
                            &build.book_json,
                            &format!("book-region-{slot}.json"),
                            "application/json",
                            ArtifactRole::Source,
                            "dotwork.book.v1",
                            1,
                            vec![],
                        )?;
                        let bundle_ref = host.write_artifact(
                            &build.gpu_bundle,
                            &format!("brushwork-region-{slot}.dotwork"),
                            "application/zip",
                            ArtifactRole::Playable,
                            OUTPUT_PROFILE_BRUSHWORK_GPU,
                            1,
                            vec!["brushwork-gpu".to_string()],
                        )?;
                        let next_ckpt = BrushworkCheckpointPayload {
                            kind: "illustration".to_string(),
                            illustration_digest: study_ref.digest.clone(),
                            layers: vec![],
                            ..parent_ckpt.clone()
                        };
                        let ckpt_art = host.write_artifact(
                            &serde_json::to_vec(&next_ckpt).unwrap_or_default(),
                            &format!("ckpt-region-{slot}.json"),
                            "application/json",
                            ArtifactRole::Checkpoint,
                            "dotwork.brushwork.checkpoint.v1",
                            1,
                            vec![],
                        )?;
                        let mut asset_digests = BTreeMap::new();
                        asset_digests.insert("book.json".to_string(), book_ref.digest.clone());
                        asset_digests
                            .insert("brushwork.dotwork".to_string(), bundle_ref.digest.clone());
                        asset_digests.insert("study.png".to_string(), study_ref.digest.clone());

                        host.emit(EngineEvent::Candidate {
                            slot,
                            candidate: Candidate {
                                id: format!("bw-{}-reg{slot}", req.nonce),
                                revision: 1,
                                target_id: "dotwork/brushwork".to_string(),
                                label: format!("{} · {} (region refined)", slot + 1, recipe_base.name),
                                readiness: CandidateReadiness::Preview,
                                artifacts: vec![study_ref, bundle_ref],
                                checkpoints: vec![CheckpointOffer {
                                    checkpoint_ref: format!("ckpt:bw:{}", ckpt_art.digest),
                                    label: "Keep illustration".to_string(),
                                    description: Some(
                                        "Freeze this regionally refined illustration".to_string(),
                                    ),
                                }],
                                controls: Self::default_controls(),
                                continuation: format!("ckpt:bw:{}", ckpt_art.digest),
                                draft_take_ref: None,
                                parent_candidate_id: Some(base.candidate_id.clone()),
                                parent_revision: Some(base.revision),
                                locked_checkpoint: None,
                            },
                            doc_patch: Some(CandidateDocPatch {
                                pc_files: build.pc_files,
                                extra_text_files: BTreeMap::new(),
                                asset_digests,
                                active_pc_path: Some("brushwork.pc".to_string()),
                                active_target: Some("dotwork/brushwork".to_string()),
                                engine: Some("brushwork".to_string()),
                                summary: Some(format!("Region refinement: {edit_instruction}")),
                            }),
                        });
                    }
                    return Ok(());
                }
            }

            // =========================================================================
            // PATH 3: Root Fan-Out (or Parent-Conditioned Branching when `req.base` is set)
            // =========================================================================
            let parent_seed_img: Option<(String, Vec<u8>)> = req
                .base
                .as_ref()
                .and_then(|b| resolve_base_checkpoint(host, b).ok())
                .and_then(|ckpt| host.read_artifact(&ckpt.illustration_digest).ok());

            let seed_img_bytes: Option<(String, Vec<u8>)> = parent_seed_img.or_else(|| {
                req.inputs
                    .iter()
                    .find(|i| matches!(i.kind, InputKind::Doodle | InputKind::Image))
                    .and_then(|i| i.digest.as_deref())
                    .and_then(|d| host.read_artifact(d).ok())
            });

            let seed_decoded = seed_img_bytes
                .as_ref()
                .and_then(|(_, b)| image::load_from_memory(b).ok());

            let user_text = req
                .interpretation_override
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    req.instruction
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                })
                .or_else(|| {
                    req.inputs
                        .iter()
                        .find(|i| i.kind == InputKind::Text)
                        .and_then(|i| i.text.as_deref())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                });

            host.emit(EngineEvent::Progress {
                slot: None,
                label: "Interpreting doodle…".to_string(),
                detail: Some("Reading silhouette, palette mood, and motion cues".to_string()),
                fraction: Some(0.12),
            });

            // Interpret once via Vision LLM when configured; clean human fallback otherwise.
            let mut interpretation = user_text
                .map(str::to_string)
                .unwrap_or_else(|| "Expressive painted scene from your sketch".to_string());
            let mut slot_prompts: Vec<String> = Vec::new();
            let reference_pull = req.steering.reference_pull;
            let mut sketch_response: Option<Value> = None;

            if host.has_inference() {
                let mut ref_imgs = Vec::new();
                if let Some((ref mime, ref bytes)) = seed_img_bytes {
                    ref_imgs.push(VisionImageInput {
                        mime_type: mime.clone(),
                        data_base64: B64.encode(bytes),
                    });
                }
                let taste_clause = req
                    .taste
                    .as_ref()
                    .map(|t| {
                        format!(
                            "\nProject Taste: {}. Keep: {:?}. Avoid: {:?}.",
                            t.summary, t.keep, t.avoid
                        )
                    })
                    .unwrap_or_default();
                let history_clause = if req.turn_history.is_empty() {
                    String::new()
                } else {
                    let last: Vec<String> = req
                        .turn_history
                        .iter()
                        .rev()
                        .take(4)
                        .rev()
                        .map(|t| format!("{}: {}", t.role, t.text))
                        .collect();
                    format!("\nRecent back-and-forth:\n{}", last.join("\n"))
                };
                let mut prompt = format!(
                    "Look at this rough sketch/seed and propose {count} VISIBLY DISTINCT painterly illustration directions (drift={drift:.2}).\n\
                     User note: {note}{taste_clause}{history_clause}\n\
                     Return strict JSON: {{\"interpretation\": \"short 3-6 word description of what was drawn\", \"prompts\": [\"full painting prompt 1\", ...]}}",
                    count = req.count,
                    note = user_text.unwrap_or("(none — infer purely from sketch)"),
                );
                if seed_img_bytes.is_some() {
                    prompt.push_str(&sketch::interpretation_instructions(reference_pull));
                }
                if let Ok(v) = host
                    .inference_json(
                        "You are an art director for living painted illustrations. Return strict JSON only.",
                        &prompt,
                        &ref_imgs,
                    )
                    .await
                {
                    if let Some(interp) = v
                        .get("interpretation")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        interpretation = interp.to_string();
                    }
                    if let Some(arr) = v.get("prompts").and_then(Value::as_array) {
                        slot_prompts = arr
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect();
                    }
                    sketch_response = Some(v);
                }
            }

            let sketch_guidance = seed_img_bytes
                .as_ref()
                .map(|_| sketch::SketchGuidance::decide(sketch_response.as_ref(), reference_pull));
            let mut summary = format!(
                "Painting {} distinct interpretations of \"{}\".",
                req.count, interpretation
            );
            if let Some(guidance) = &sketch_guidance {
                summary.push(' ');
                summary.push_str(&guidance.summary_note());
            }

            host.emit(EngineEvent::Reflection {
                summary,
                interpretation: Some(interpretation.clone()),
                diff: None,
                editable_interpretation: true,
            });

            // Stage 0 dialogue policy: in Collaborative mode (e.g. Desktop Studio) when no art
            // direction or clarifier answer has been chosen yet, surface structured style options
            // alongside the initial explorations; in Autonomous mode (e.g. Mobile), skip clarifiers
            // so the user gets immediate lifelike options with zero back-and-forth!
            if req.interaction_mode == InteractionMode::Collaborative
                && medium_pref.is_none()
                && req.clarifier_answers.is_empty()
            {
                host.emit(EngineEvent::Clarifier {
                    id: "art_direction".to_string(),
                    question: format!(
                        "I read \"{interpretation}\". Want to steer the next roll toward a specific illustration style & Brushwork filter?"
                    ),
                    options: vec![
                        "Studio Ghibli Gouache".to_string(),
                        "Luminous Watercolor".to_string(),
                        "Shin-Hanga Woodblock".to_string(),
                        "Rich Impasto Oil".to_string(),
                        "Sumi-e Ink & Paper".to_string(),
                    ],
                });
            }

            let slots: Vec<usize> = match req.target_slot {
                Some(s) => vec![s],
                None => (0..req.count).collect(),
            };

            // Bounded concurrency across N independent illustration slots
            let budget = host.budget();
            let sem = Arc::new(Semaphore::new(budget.max_concurrency.max(1)));
            let peel_concurrency = per_slot_peel_concurrency(budget, slots.len());
            let full_fidelity = req.fidelity == ExploreFidelity::Full;
            let mut futs = Vec::with_capacity(slots.len());

            for slot in slots {
                let sem = Arc::clone(&sem);
                let cancel = cancel.clone();
                let recipe = select_recipe(slot, &req.nonce, medium_pref, drift);
                let interp = interpretation.clone();
                let custom_prompt = slot_prompts.get(slot).cloned();
                let sketch_guidance = sketch_guidance.clone();
                let seed_img_bytes = seed_img_bytes.clone();
                let seed_decoded = seed_decoded.clone();
                let nonce = req.nonce.clone();
                let base_ref = req.base.clone();
                let look_override_slot = look_preset_ctrl.clone();

                futs.push(async move {
                    let _permit = sem.acquire_owned().await.ok();
                    if cancel.is_cancelled() {
                        return;
                    }
                    host.emit(EngineEvent::Progress {
                        slot: Some(slot),
                        label: format!("Painting {}…", recipe.name),
                        detail: Some(format!("Study {} of {}", slot + 1, req.count)),
                        fraction: Some(0.35),
                    });

                    let prompt = sketch::slot_prompt(
                        custom_prompt,
                        &interp,
                        recipe.prompt_clause,
                        sketch_guidance.as_ref(),
                    );

                    let study_png = if host.has_image_generation() {
                        let mut refs = Vec::new();
                        if let Some((ref mime, ref bytes)) = seed_img_bytes {
                            refs.push(VisionImageInput {
                                mime_type: mime.clone(),
                                data_base64: B64.encode(bytes),
                            });
                        }
                        match host.generate_image(&prompt, &refs).await {
                            Ok(raw) => raw,
                            Err(e) => {
                                host.emit(EngineEvent::Failed {
                                    slot,
                                    code: "illustration_failed".to_string(),
                                    message: e,
                                    retryable: true,
                                });
                                return;
                            }
                        }
                    } else {
                        let sd = seed_decoded.clone();
                        let n = nonce.clone();
                        match tokio::task::spawn_blocking(move || {
                            synthesize_local_study_png(sd.as_ref(), recipe, slot, &n)
                        })
                        .await
                        {
                            Ok(Ok(png)) => png,
                            Ok(Err(e)) => {
                                host.emit(EngineEvent::Failed {
                                    slot,
                                    code: "illustration_failed".to_string(),
                                    message: e,
                                    retryable: true,
                                });
                                return;
                            }
                            Err(e) => {
                                host.emit(EngineEvent::Failed {
                                    slot,
                                    code: "illustration_failed".to_string(),
                                    message: e.to_string(),
                                    retryable: true,
                                });
                                return;
                            }
                        }
                    };

                    if cancel.is_cancelled() {
                        return;
                    }

                    let study_ref = match host.write_artifact(
                        &study_png,
                        &format!("study-{slot}.png"),
                        "image/png",
                        ArtifactRole::Study,
                        OUTPUT_PROFILE_STUDY_IMAGE,
                        1,
                        vec![],
                    ) {
                        Ok(r) => r,
                        Err(e) => {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "artifact_write_failed".to_string(),
                                message: e,
                                retryable: true,
                            });
                            return;
                        }
                    };

                    // Autonomous doodle-to-playable: peel + rig this illustration in the same request.
                    if full_fidelity {
                        run_full_fidelity_slot(
                            host,
                            slot,
                            recipe,
                            interp,
                            study_png,
                            study_ref,
                            nonce,
                            base_ref,
                            BuildKnobs {
                                wind: wind_ctrl,
                                density: density_ctrl,
                                depth: depth_ctrl,
                                look_override: look_override_slot,
                                paper: paper_ctrl,
                                bristles: bristles_ctrl,
                            },
                            peel_concurrency,
                            started,
                        )
                        .await;
                        return;
                    }

                    // Cheap Preview: single painted plane, zero vision calls.
                    let interp_c = interp.clone();
                    let study_png_c = study_png.clone();
                    let look_override_c = look_override_slot.clone();
                    let compile_res = tokio::task::spawn_blocking(move || {
                        let palette = image::load_from_memory(&study_png_c)
                            .ok()
                            .map(|img| extract_palette_from_image(&img, 6))
                            .unwrap_or_else(|| vec![recipe.bg_hex.to_string()]);
                        let BrushworkBuild {
                            book_json,
                            gpu_bundle,
                            pc_files,
                            ..
                        } = build_brushwork_book_and_bundle(
                            &interp_c,
                            recipe,
                            &study_png_c,
                            &[],
                            None,
                            false,
                            wind_ctrl,
                            density_ctrl,
                            depth_ctrl,
                            look_override_c.as_deref(),
                            paper_ctrl,
                            bristles_ctrl,
                        )?;
                        Ok::<_, String>((palette, book_json, gpu_bundle, pc_files))
                    })
                    .await;

                    let (palette, book_json, gpu_bundle, pc_files) = match compile_res {
                        Ok(Ok(v)) => v,
                        Ok(Err(e)) => {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "brushwork_compile_failed".to_string(),
                                message: e,
                                retryable: true,
                            });
                            return;
                        }
                        Err(e) => {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "brushwork_compile_failed".to_string(),
                                message: e.to_string(),
                                retryable: true,
                            });
                            return;
                        }
                    };

                    let book_ref = match host.write_artifact(
                        &book_json,
                        &format!("book-{slot}.json"),
                        "application/json",
                        ArtifactRole::Source,
                        "dotwork.book.v1",
                        1,
                        vec![],
                    ) {
                        Ok(r) => r,
                        Err(e) => {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "artifact_write_failed".to_string(),
                                message: e,
                                retryable: true,
                            });
                            return;
                        }
                    };
                    let bundle_ref = match host.write_artifact(
                        &gpu_bundle,
                        &format!("brushwork-{slot}.dotwork"),
                        "application/zip",
                        ArtifactRole::Playable,
                        OUTPUT_PROFILE_BRUSHWORK_GPU,
                        1,
                        vec!["brushwork-gpu".to_string()],
                    ) {
                        Ok(r) => r,
                        Err(e) => {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "artifact_write_failed".to_string(),
                                message: e,
                                retryable: true,
                            });
                            return;
                        }
                    };

                    let ckpt_payload = BrushworkCheckpointPayload {
                        kind: "illustration".to_string(),
                        interpretation: interp.clone(),
                        illustration_digest: study_ref.digest.clone(),
                        medium: recipe.medium.to_string(),
                        look_preset: Some(
                            look_override_slot
                                .as_deref()
                                .filter(|s| !s.is_empty() && *s != "auto")
                                .unwrap_or(recipe.look_preset)
                                .to_string(),
                        ),
                        palette,
                        layers: vec![],
                    };
                    let ckpt_bytes = serde_json::to_vec(&ckpt_payload).unwrap_or_default();
                    let ckpt_art = match host.write_artifact(
                        &ckpt_bytes,
                        &format!("ckpt-ill-{slot}.json"),
                        "application/json",
                        ArtifactRole::Checkpoint,
                        "dotwork.brushwork.checkpoint.v1",
                        1,
                        vec![],
                    ) {
                        Ok(r) => r,
                        Err(e) => {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "artifact_write_failed".to_string(),
                                message: e,
                                retryable: true,
                            });
                            return;
                        }
                    };

                    let mut asset_digests = BTreeMap::new();
                    asset_digests.insert("book.json".to_string(), book_ref.digest.clone());
                    asset_digests.insert("brushwork.dotwork".to_string(), bundle_ref.digest.clone());

                    let cand_id = format!("bw-{nonce}-s{slot}");
                    host.emit(EngineEvent::Candidate {
                        slot,
                        candidate: Candidate {
                            id: cand_id,
                            revision: 1,
                            target_id: "dotwork/brushwork".to_string(),
                            label: format!("{} · {}", slot + 1, recipe.name),
                            readiness: CandidateReadiness::Preview,
                            artifacts: vec![study_ref, bundle_ref],
                            checkpoints: vec![CheckpointOffer {
                                checkpoint_ref: format!("ckpt:bw:{}", ckpt_art.digest),
                                label: "Keep illustration".to_string(),
                                description: Some(
                                    "Freeze this illustration and vary brushwork filters & motion"
                                        .to_string(),
                                ),
                            }],
                            controls: Self::default_controls(),
                            continuation: format!("ckpt:bw:{}", ckpt_art.digest),
                            draft_take_ref: None,
                            parent_candidate_id: base_ref.as_ref().map(|b| b.candidate_id.clone()),
                            parent_revision: base_ref.as_ref().map(|b| b.revision),
                            locked_checkpoint: None,
                        },
                        doc_patch: Some(CandidateDocPatch {
                            pc_files,
                            extra_text_files: BTreeMap::new(),
                            asset_digests,
                            active_pc_path: Some("brushwork.pc".to_string()),
                            active_target: Some("dotwork/brushwork".to_string()),
                            engine: Some("brushwork".to_string()),
                            summary: Some(format!("Brushwork {} ({interp})", recipe.name)),
                        }),
                    });
                });
            }

            futures_util::future::join_all(futs).await;
            Ok(())
        })
    }
}
