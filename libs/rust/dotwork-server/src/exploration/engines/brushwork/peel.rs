//! Hero-guided multiplane peeling, blind vision fallback, checkpoint layer persistence, and full-fidelity slot runner.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::exploration::protocol::{
    ArtifactRef, ArtifactRole, Candidate, CandidateDocPatch, CandidateReadiness, CandidateRef,
    CheckpointOffer, EngineEvent, ExecutionBudget, HostCapabilities,
};
use crate::ingest::extract_palette_from_image;
use crate::vision::VisionOp;

use super::builder::{build_brushwork_book_and_bundle, BrushworkBuild};
use super::recipes::{sanitize_pc_ident, CraftRecipe};
use super::{
    BrushworkCheckpointPayload, BrushworkCreativeEngine, BrushworkLayerRef,
    OUTPUT_PROFILE_BRUSHWORK_GPU,
};

/// Outcome of the slicing stage (Hero peel → blind vision → nothing).
pub(super) struct SliceOutcome {
    pub(super) layers: Vec<(String, String, Vec<u8>, f32, f32)>,
    pub(super) single_cutout: Option<Vec<u8>>,
    pub(super) peeled: bool,
    pub(super) cancelled: bool,
}

/// Time left for the peel stage inside the run deadline, keeping a reserve for compile & emit.
/// `None` = no deadline configured.
pub(super) fn peel_window(budget: ExecutionBudget, started: Instant) -> Option<Duration> {
    if budget.deadline_ms == 0 {
        return None;
    }
    let deadline = Duration::from_millis(budget.deadline_ms);
    let reserve = (deadline / 5).min(Duration::from_secs(20));
    Some(deadline.saturating_sub(started.elapsed()).saturating_sub(reserve))
}

/// Per-slot peel concurrency so `N` concurrent slots never exceed the run's `max_concurrency`.
pub(super) fn per_slot_peel_concurrency(budget: ExecutionBudget, concurrent_slots: usize) -> usize {
    let total = budget.max_concurrency.max(1);
    (total / concurrent_slots.clamp(1, total)).max(1)
}

fn layered_from_vision(layers: Vec<crate::vision::VisionLayerOutput>) -> Vec<(String, String, Vec<u8>, f32, f32)> {
    let n = layers.len();
    layers
        .into_iter()
        .enumerate()
        .map(|(idx, layer)| {
            let z = -0.35 + (idx as f32 / (n.saturating_sub(1).max(1)) as f32) * 0.78;
            let sway = if idx == 0 { 0.0 } else { 0.45 + idx as f32 * 0.22 };
            (layer.id, layer.label, layer.bytes, z, sway)
        })
        .collect()
}

/// Await a host future unless the run is cancelled first (`None` = cancelled).
async fn unless_cancelled<T>(
    host: &dyn HostCapabilities,
    fut: impl std::future::Future<Output = T>,
) -> Option<T> {
    let cancel = host.cancellation();
    if cancel.is_cancelled() {
        return None;
    }
    tokio::select! {
        biased;
        _ = cancel.cancelled() => None,
        out = fut => Some(out),
    }
}

/// Hero-guided peel first (exact `<role>_<n>` layers), then the blind vision fallback
/// (`Decompose` → multi-layer or cutout, else `Cutout`). Never horizontal strip cuts.
pub(super) async fn peel_or_slice(
    host: &dyn HostCapabilities,
    ill_bytes: &[u8],
    max_concurrency: usize,
    window: Option<Duration>,
) -> SliceOutcome {
    let mut out = SliceOutcome {
        layers: Vec::new(),
        single_cutout: None,
        peeled: false,
        cancelled: false,
    };
    let vg = host.vision_guarantees();
    if !vg.vision_provider_pinned {
        let peel = async {
            match window {
                Some(w) if w.is_zero() => Err("no time left in the run budget to peel".to_string()),
                Some(w) => tokio::time::timeout(
                    w,
                    crate::exploration::engines::brushwork_hero::peel_hero_with_host(
                        host,
                        ill_bytes,
                        max_concurrency.max(1),
                    ),
                )
                .await
                .unwrap_or_else(|_| Err("hero peel exceeded the run budget".to_string())),
                None => {
                    crate::exploration::engines::brushwork_hero::peel_hero_with_host(
                        host,
                        ill_bytes,
                        max_concurrency.max(1),
                    )
                    .await
                }
            }
        };
        let Some(peeled) = unless_cancelled(host, peel).await else {
            out.cancelled = true;
            return out;
        };
        if let Ok(vres) = peeled {
            if vres.layers.len() >= 2 {
                out.layers = layered_from_vision(vres.layers);
                out.peeled = true;
                return out;
            }
        }
    }

    let op = if vg.layer_decomposition {
        VisionOp::Decompose
    } else if vg.subject_cutout {
        VisionOp::Cutout
    } else {
        return out;
    };
    let Some(blind) = unless_cancelled(host, host.run_vision(op, ill_bytes)).await else {
        out.cancelled = true;
        return out;
    };
    if let Ok(vres) = blind {
        if op == VisionOp::Decompose && vres.layers.len() >= 2 {
            out.layers = layered_from_vision(vres.layers);
        } else if let Some(cutout) = vres.cutout_png {
            out.single_cutout = Some(cutout);
        }
    }
    out
}

/// Persist sliced layers as immutable checkpoint artifacts so downstream locks / continues reuse
/// the exact digests. A lone cutout persists as backdrop + subject.
pub(super) fn persist_slice_layers(
    host: &dyn HostCapabilities,
    ill_bytes: &[u8],
    slice: &SliceOutcome,
) -> Result<Vec<BrushworkLayerRef>, String> {
    let mut refs = Vec::with_capacity(slice.layers.len().max(2));
    for (lid, llabel, lbytes, z, sway) in &slice.layers {
        let lref = host.write_artifact(
            lbytes,
            &format!("{lid}.png"),
            "image/png",
            ArtifactRole::Checkpoint,
            "image.layer.v1",
            1,
            vec![],
        )?;
        refs.push(BrushworkLayerRef {
            id: lid.clone(),
            label: llabel.clone(),
            digest: lref.digest,
            depth_z: *z,
            sway: *sway,
        });
    }
    if refs.is_empty() {
        if let Some(ref cut) = slice.single_cutout {
            let bg_ref = host.write_artifact(
                ill_bytes,
                "layer-backdrop.png",
                "image/png",
                ArtifactRole::Checkpoint,
                "image.layer.v1",
                1,
                vec![],
            )?;
            let cut_ref = host.write_artifact(
                cut,
                "layer-subject.png",
                "image/png",
                ArtifactRole::Checkpoint,
                "image.layer.v1",
                1,
                vec![],
            )?;
            refs.push(BrushworkLayerRef {
                id: "layer-backdrop".to_string(),
                label: "Atmosphere Backdrop".to_string(),
                digest: bg_ref.digest,
                depth_z: -0.35,
                sway: 0.0,
            });
            refs.push(BrushworkLayerRef {
                id: "layer-subject".to_string(),
                label: "Lifted Subject".to_string(),
                digest: cut_ref.digest,
                depth_z: 0.35,
                sway: 0.9,
            });
        }
    }
    Ok(refs)
}

/// Resolve every immutable layer of an already-sliced checkpoint (`None` if any is missing).
pub(super) fn resolve_checkpoint_layers(
    host: &dyn HostCapabilities,
    refs: &[BrushworkLayerRef],
) -> Option<Vec<(String, String, Vec<u8>, f32, f32)>> {
    if refs.is_empty() {
        return None;
    }
    refs.iter()
        .map(|lr| {
            host.read_artifact(&lr.digest)
                .ok()
                .map(|(_, bytes)| (lr.id.clone(), lr.label.clone(), bytes, lr.depth_z, lr.sway))
        })
        .collect()
}

/// Live control overrides shared by every compile.
#[derive(Debug, Clone)]
pub(super) struct BuildKnobs {
    pub(super) wind: f32,
    pub(super) density: f32,
    pub(super) depth: f32,
    pub(super) look_override: Option<String>,
    pub(super) paper: Option<f32>,
    pub(super) bristles: Option<f32>,
}

/// Compile a sliced (multiplane / actor) book off the async runtime.
pub(super) async fn compile_sliced(
    title: String,
    recipe: &'static CraftRecipe,
    ill_bytes: Vec<u8>,
    layers: Vec<(String, String, Vec<u8>, f32, f32)>,
    single_cutout: Option<Vec<u8>>,
    knobs: BuildKnobs,
) -> Result<BrushworkBuild, String> {
    tokio::task::spawn_blocking(move || {
        let layer_slices: Vec<(&str, &str, &[u8], f32, f32)> = layers
            .iter()
            .map(|(id, lbl, b, z, s)| (id.as_str(), lbl.as_str(), b.as_slice(), *z, *s))
            .collect();
        build_brushwork_book_and_bundle(
            &title,
            recipe,
            &ill_bytes,
            &layer_slices,
            single_cutout.as_deref(),
            true,
            knobs.wind,
            knobs.density,
            knobs.depth,
            knobs.look_override.as_deref(),
            knobs.paper,
            knobs.bristles,
        )
    })
    .await
    .map_err(|e| format!("brushwork slice compile join: {e}"))?
}

pub(super) fn resolve_base_checkpoint(
    host: &dyn HostCapabilities,
    base: &CandidateRef,
) -> Result<BrushworkCheckpointPayload, String> {
    let cont_str = match base.continuation.as_deref() {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => host
            .read_candidate(&base.candidate_id, base.revision)?
            .continuation,
    };
    let cont_digest = cont_str
        .strip_prefix("ckpt:bw:")
        .ok_or_else(|| "Missing Brushwork continuation digest.".to_string())?;
    let (_, cont_bytes) = host.read_artifact(cont_digest)?;
    serde_json::from_slice(&cont_bytes)
        .map_err(|e| format!("decode Brushwork continuation: {e}"))
}

pub(super) fn layer_asset_digests(refs: &[BrushworkLayerRef], into: &mut BTreeMap<String, String>) {
    for lr in refs {
        into.insert(format!("layers/{}.png", sanitize_pc_ident(&lr.id)), lr.digest.clone());
    }
}

/// Autonomous `Generate` + `fidelity: Full` slot: illustration → Hero peel (→ blind fallback) →
/// rigged living playable, emitted as a `Ready` r1 with both stage checkpoints.
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_full_fidelity_slot(
    host: &dyn HostCapabilities,
    slot: usize,
    recipe: &'static CraftRecipe,
    interpretation: String,
    study_png: Vec<u8>,
    study_ref: ArtifactRef,
    nonce: String,
    base_ref: Option<CandidateRef>,
    knobs: BuildKnobs,
    peel_concurrency: usize,
    started: Instant,
) {
    let fail = |code: &str, message: String| {
        host.emit(EngineEvent::Failed {
            slot,
            code: code.to_string(),
            message,
            retryable: true,
        });
    };
    host.emit(EngineEvent::Progress {
        slot: Some(slot),
        label: "Peeling living layers…".to_string(),
        detail: Some("Separating sky, scenery, and actors for rigging".to_string()),
        fraction: Some(0.55),
    });
    let slice = peel_or_slice(host, &study_png, peel_concurrency, peel_window(host.budget(), started)).await;
    if slice.cancelled || host.cancellation().is_cancelled() {
        return;
    }
    let stored_layers = match persist_slice_layers(host, &study_png, &slice) {
        Ok(v) => v,
        Err(e) => return fail("artifact_write_failed", e),
    };
    host.emit(EngineEvent::Progress {
        slot: Some(slot),
        label: "Rigging living actors…".to_string(),
        detail: Some(if slice.peeled {
            format!("{} peeled layers", stored_layers.len())
        } else {
            "Blind layer fallback".to_string()
        }),
        fraction: Some(0.8),
    });

    let palette = image::load_from_memory(&study_png)
        .ok()
        .map(|img| extract_palette_from_image(&img, 6))
        .unwrap_or_else(|| vec![recipe.bg_hex.to_string()]);
    let look_preset = knobs
        .look_override
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "auto")
        .unwrap_or(recipe.look_preset)
        .to_string();
    let build = match compile_sliced(
        interpretation.clone(),
        recipe,
        study_png.clone(),
        slice.layers,
        slice.single_cutout,
        knobs,
    )
    .await
    {
        Ok(b) => b,
        Err(e) => return fail("brushwork_compile_failed", e),
    };
    if host.cancellation().is_cancelled() {
        return;
    }

    let write = |bytes: &[u8], name: String, media: &str, role: ArtifactRole, format: &str, requires: Vec<String>| {
        host.write_artifact(bytes, &name, media, role, format, 1, requires)
    };
    let book_ref = match write(&build.book_json, format!("book-{slot}.json"), "application/json", ArtifactRole::Source, "dotwork.book.v1", vec![]) {
        Ok(r) => r,
        Err(e) => return fail("artifact_write_failed", e),
    };
    let bundle_ref = match write(
        &build.gpu_bundle,
        format!("brushwork-living-{slot}.dotwork"),
        "application/zip",
        ArtifactRole::Playable,
        OUTPUT_PROFILE_BRUSHWORK_GPU,
        vec!["brushwork-gpu".to_string()],
    ) {
        Ok(r) => r,
        Err(e) => return fail("artifact_write_failed", e),
    };
    let ill_payload = BrushworkCheckpointPayload {
        kind: "illustration".to_string(),
        interpretation: interpretation.clone(),
        illustration_digest: study_ref.digest.clone(),
        medium: recipe.medium.to_string(),
        look_preset: Some(look_preset),
        palette,
        layers: vec![],
    };
    let sliced_payload = BrushworkCheckpointPayload {
        kind: "sliced".to_string(),
        layers: stored_layers.clone(),
        ..ill_payload.clone()
    };
    let ill_ckpt = match write(
        &serde_json::to_vec(&ill_payload).unwrap_or_default(),
        format!("ckpt-ill-{slot}.json"),
        "application/json",
        ArtifactRole::Checkpoint,
        "dotwork.brushwork.checkpoint.v1",
        vec![],
    ) {
        Ok(r) => r,
        Err(e) => return fail("artifact_write_failed", e),
    };
    let sliced_ckpt = match write(
        &serde_json::to_vec(&sliced_payload).unwrap_or_default(),
        format!("ckpt-sliced-{slot}.json"),
        "application/json",
        ArtifactRole::Checkpoint,
        "dotwork.brushwork.checkpoint.v1",
        vec![],
    ) {
        Ok(r) => r,
        Err(e) => return fail("artifact_write_failed", e),
    };

    let mut asset_digests = BTreeMap::new();
    asset_digests.insert("book.json".to_string(), book_ref.digest.clone());
    asset_digests.insert("brushwork.dotwork".to_string(), bundle_ref.digest.clone());
    asset_digests.insert("study.png".to_string(), study_ref.digest.clone());
    layer_asset_digests(&stored_layers, &mut asset_digests);

    let n_layers = stored_layers.len();
    let n_actors = build.rigged_actors.len();
    host.emit(EngineEvent::Candidate {
        slot,
        candidate: Candidate {
            id: format!("bw-{nonce}-s{slot}"),
            revision: 1,
            target_id: "dotwork/brushwork".to_string(),
            label: format!("{} · {} ({} layers, {} living actors)", slot + 1, recipe.name, n_layers, n_actors),
            readiness: CandidateReadiness::Ready,
            artifacts: vec![study_ref, bundle_ref],
            checkpoints: vec![
                CheckpointOffer {
                    checkpoint_ref: format!("ckpt:bw:{}", ill_ckpt.digest),
                    label: "Keep illustration".to_string(),
                    description: Some("Freeze the painted artwork and vary brushwork filters & motion".to_string()),
                },
                CheckpointOffer {
                    checkpoint_ref: format!("ckpt:bw:{}", sliced_ckpt.digest),
                    label: "Keep illustration & depth".to_string(),
                    description: Some("Freeze all peeled layers & actors and vary motion & pigment feel".to_string()),
                },
            ],
            controls: BrushworkCreativeEngine::default_controls(),
            continuation: format!("ckpt:bw:{}", sliced_ckpt.digest),
            draft_take_ref: None,
            parent_candidate_id: base_ref.as_ref().map(|b| b.candidate_id.clone()),
            parent_revision: base_ref.as_ref().map(|b| b.revision),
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
                "Brushwork {} ({interpretation}) · {n_layers} layers, {n_actors} living actors",
                recipe.name
            )),
        }),
    });
}

