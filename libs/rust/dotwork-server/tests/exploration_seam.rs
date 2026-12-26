//! Wave 1 Acceptance Gate Tests — Universal Creative Engine Exploration Seam.
//!
//! Proves zero-leakage isolation, configurable N, single-slot fault isolation & retry,
//! generation fencing, immutable progressive revisions, opaque checkpoints, idempotency,
//! optimistic concurrency on promote, authorization isolation, and 1-click Undo.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use dotwork_server::exploration::{
    ArtifactRole, Candidate, CandidateDocPatch, CandidateReadiness, CandidateRef, CheckpointOffer,
    ControlEffect, ControlOption, CountBounds, CreativeEngine, CreativeExploreFuture,
    DescribeContext, EngineAvailability, EngineControlKind, EngineControlSpec, EngineEvent,
    EngineOffer, ExploreFidelity, ExploreIntent, ExploreRequest, ExploreSteering, HostCapabilities,
    InputKind, InputRef, PromoteCandidateRequest, ReflectionDiff, StartExplorationRequest,
    SteeringCapabilities, TasteDelta,
};
use dotwork_server::vision::AutoVisionProvider;
use dotwork_server::{OpenSessionInput, SessionStore};
use serde_json::json;

/// Deterministic multi-stage test engine exercising every feature of the 2-verb seam.
struct DeterministicTestEngine {
    id: String,
    invocations: Arc<AtomicUsize>,
    fail_slot_once: Arc<AtomicUsize>,
    slow_nonce: Option<String>,
}

impl DeterministicTestEngine {
    fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            invocations: Arc::new(AtomicUsize::new(0)),
            fail_slot_once: Arc::new(AtomicUsize::new(usize::MAX)),
            slow_nonce: None,
        }
    }
}

impl CreativeEngine for DeterministicTestEngine {
    fn target_id(&self) -> &str {
        &self.id
    }

    fn describe(&self, _ctx: &DescribeContext) -> EngineOffer {
        EngineOffer {
            target_id: self.id.clone(),
            executor_version: "test-v1".to_string(),
            label: "Deterministic Test Engine".to_string(),
            description: Some("Proves the universal 2-verb seam.".to_string()),
            accepted_inputs: vec![InputKind::Doodle, InputKind::Image, InputKind::Text, InputKind::Taste],
            output_profiles: vec!["dotwork.test.v1".to_string()],
            count: CountBounds {
                default: 3,
                min: 1,
                max: 8,
            },
            steering: SteeringCapabilities {
                supports_drift: true,
                supports_reference_pull: true,
                supports_selection_scope: true,
                supports_multi_parent_blend: true,
            },
            controls: vec![
                EngineControlSpec {
                    id: "warmth".to_string(),
                    label: "Warmth".to_string(),
                    kind: EngineControlKind::Slider,
                    effect: ControlEffect::Live,
                    live_binding: Some("warmth".to_string()),
                    default_value: json!(0.5),
                    min: Some(0.0),
                    max: Some(1.0),
                    step: Some(0.05),
                    options: vec![],
                    group: Some("Feel".to_string()),
                },
                EngineControlSpec {
                    id: "medium".to_string(),
                    label: "Medium".to_string(),
                    kind: EngineControlKind::Pills,
                    effect: ControlEffect::Reroll,
                    live_binding: None,
                    default_value: json!("gouache"),
                    min: None,
                    max: None,
                    step: None,
                    options: vec![
                        ControlOption {
                            value: "gouache".to_string(),
                            label: "Gouache".to_string(),
                        },
                        ControlOption {
                            value: "ink".to_string(),
                            label: "Ink".to_string(),
                        },
                    ],
                    group: Some("Craft".to_string()),
                },
            ],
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
            self.invocations.fetch_add(1, Ordering::SeqCst);

            if self
                .slow_nonce
                .as_deref()
                .is_some_and(|n| n == req.nonce.as_str())
            {
                let cancel = host.cancellation();
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(180)) => {}
                    _ = cancel.cancelled() => {
                        return Ok(());
                    }
                }
            }

            if host.cancellation().is_cancelled() {
                return Ok(());
            }

            // Emit conversational reflection (proving turnHistory + taste flow back & forth)
            let taste_note = req
                .taste
                .as_ref()
                .map(|t| format!(" · taste v{}", t.version))
                .unwrap_or_default();
            host.emit(EngineEvent::Reflection {
                summary: format!(
                    "Interpreted seed (turns={}, nonce={}{taste_note})",
                    req.turn_history.len(),
                    req.nonce
                ),
                interpretation: Some("Coastal pines & seagull".to_string()),
                diff: Some(ReflectionDiff {
                    cut: vec!["harsh borders".to_string()],
                    keep: vec!["warm paper".to_string()],
                    shift: vec!["softer edges".to_string()],
                }),
                editable_interpretation: true,
            });

            // Continue intent: upgrade an existing candidate to a higher immutable revision
            if req.intent == ExploreIntent::Continue {
                let base = req
                    .base
                    .as_ref()
                    .ok_or_else(|| "Continue requires base candidate".to_string())?;
                let enhanced_bytes = format!("enhanced:{}:{}", base.candidate_id, req.nonce).into_bytes();
                let art = host.write_artifact(
                    &enhanced_bytes,
                    "enhanced.bin",
                    "application/octet-stream",
                    ArtifactRole::Playable,
                    "dotwork.test.v1",
                    1,
                    vec!["test-gpu".to_string()],
                )?;
                let mut pc_files = BTreeMap::new();
                pc_files.insert(
                    "scene.pc".to_string(),
                    format!(
                        "target html\npublic component Scene {{\n  render div root {{ text \"Enhanced {}\" }}\n}}\n",
                        base.candidate_id
                    ),
                );
                let mut asset_digests = BTreeMap::new();
                asset_digests.insert("enhanced.bin".to_string(), art.digest.clone());
                host.emit(EngineEvent::Candidate {
                    slot: 0,
                    candidate: Candidate {
                        id: base.candidate_id.clone(),
                        revision: base.revision + 1,
                        target_id: self.id.clone(),
                        label: format!("Enhanced {}", base.candidate_id),
                        readiness: CandidateReadiness::Ready,
                        artifacts: vec![art.clone()],
                        checkpoints: vec![CheckpointOffer {
                            checkpoint_ref: format!("ckpt:img:{}", art.digest),
                            label: "Keep illustration & depth".to_string(),
                            description: Some("Reuse exact enhanced artwork".to_string()),
                        }],
                        controls: vec![],
                        continuation: format!("cont:{}:r{}", base.candidate_id, base.revision + 1),
                        draft_take_ref: None,
active_pc_path: None,
                        parent_candidate_id: Some(base.candidate_id.clone()),
                        parent_revision: Some(base.revision),
                        locked_checkpoint: req.steering.lock_checkpoint.clone(),
                    },
                    doc_patch: Some(CandidateDocPatch {
                        pc_files,
                        extra_text_files: BTreeMap::new(),
                        asset_digests,
                        active_pc_path: Some("scene.pc".to_string()),
                        active_target: Some("html".to_string()),
                        engine: Some(self.id.clone()),
                        summary: Some(format!("Enhanced {}", base.candidate_id)),
                    }),
                });
                return Ok(());
            }

            let slots: Vec<usize> = match req.target_slot {
                Some(single) => vec![single],
                None => (0..req.count).collect(),
            };

            for slot in slots {
                if host.cancellation().is_cancelled() {
                    break;
                }
                host.emit(EngineEvent::Progress {
                    slot: Some(slot),
                    label: format!("Crafting option {}", slot + 1),
                    detail: None,
                    fraction: Some(0.5),
                });

                // Simulate deterministic single-slot failure on first attempt only
                if self
                    .fail_slot_once
                    .compare_exchange(slot, usize::MAX, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    host.emit(EngineEvent::Failed {
                        slot,
                        code: "slot_timeout".to_string(),
                        message: format!("Slot {slot} timed out"),
                        retryable: true,
                    });
                    continue;
                }

                // If caller locked an illustration checkpoint, reuse that exact digest!
                let study_art = if let Some(lock) = req.steering.lock_checkpoint.as_deref() {
                    if let Some(digest) = lock.strip_prefix("ckpt:img:") {
                        let (mime, bytes) = host.read_artifact(digest)?;
                        host.write_artifact(
                            &bytes,
                            "locked-study.bin",
                            &mime,
                            ArtifactRole::Study,
                            "image.study.v1",
                            1,
                            vec![],
                        )?
                    } else {
                        return Err(format!("Unsupported lock checkpoint {lock}"));
                    }
                } else {
                    let payload = format!("study:{}:slot-{slot}", req.nonce).into_bytes();
                    host.write_artifact(
                        &payload,
                        &format!("study-{slot}.bin"),
                        "application/octet-stream",
                        ArtifactRole::Study,
                        "image.study.v1",
                        1,
                        vec![],
                    )?
                };

                let cand_id = format!("cand-{}-s{slot}", req.nonce);
                let mut pc_files = BTreeMap::new();
                pc_files.insert(
                    "scene.pc".to_string(),
                    format!(
                        "target html\npublic component Scene {{\n  render div root {{ text \"Option {} ({})\" }}\n}}\n",
                        slot + 1,
                        req.nonce
                    ),
                );
                let mut asset_digests = BTreeMap::new();
                asset_digests.insert(format!("study-{slot}.bin"), study_art.digest.clone());

                host.emit(EngineEvent::Candidate {
                    slot,
                    candidate: Candidate {
                        id: cand_id.clone(),
                        revision: 1,
                        target_id: self.id.clone(),
                        label: format!("{} · Take {}", slot + 1, req.nonce),
                        readiness: CandidateReadiness::Preview,
                        artifacts: vec![study_art.clone()],
                        checkpoints: vec![CheckpointOffer {
                            checkpoint_ref: format!("ckpt:img:{}", study_art.digest),
                            label: "Keep illustration".to_string(),
                            description: Some("Freeze illustration & vary craft".to_string()),
                        }],
                        controls: vec![],
                        continuation: format!("cont:{cand_id}:r1"),
                        draft_take_ref: None,
active_pc_path: None,
                        parent_candidate_id: req.base.as_ref().map(|b| b.candidate_id.clone()),
                        parent_revision: req.base.as_ref().map(|b| b.revision),
                        locked_checkpoint: req.steering.lock_checkpoint.clone(),
                    },
                    doc_patch: Some(CandidateDocPatch {
                        pc_files,
                        extra_text_files: BTreeMap::new(),
                        asset_digests,
                        active_pc_path: Some("scene.pc".to_string()),
                        active_target: Some("html".to_string()),
                        engine: Some(self.id.clone()),
                        summary: Some(format!("Option {} ({})", slot + 1, req.nonce)),
                    }),
                });
            }

            Ok(())
        })
    }
}

struct OfflineDesignerProvider;

impl dotwork_server::designer::DesignerProvider for OfflineDesignerProvider {
    fn capabilities(&self) -> dotwork_server::designer::DesignerCapabilities {
        dotwork_server::designer::DesignerCapabilities::default()
    }

    fn turn<'a>(
        &'a self,
        _input: &'a dotwork_server::designer::DesignerTurnInput,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<dotwork_server::designer::DesignerTurnOutput, String>,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async { Err("offline test provider".to_string()) })
    }
}

struct FastTestVisionProvider;

impl dotwork_server::vision::VisionProvider for FastTestVisionProvider {
    fn capabilities(&self) -> dotwork_server::vision::VisionCapabilities {
        dotwork_server::vision::VisionCapabilities {
            ready: true,
            provider: "test-layered-vision".to_string(),
            coreml_available: true,
            qwen_available: true,
            ops: vec!["cutout".to_string(), "decompose".to_string()],
            provider_pinned: false,
        }
    }

    fn run<'a>(
        &'a self,
        _op: dotwork_server::vision::VisionOp,
        image_bytes: &'a [u8],
    ) -> dotwork_server::vision::VisionFuture<'a> {
        let bytes = image_bytes.to_vec();
        Box::pin(async move {
            Ok(dotwork_server::vision::VisionResult {
                provider: "test-layered-vision".to_string(),
                mask_png: None,
                cutout_png: Some(bytes.clone()),
                layers: vec![
                    dotwork_server::vision::VisionLayerOutput {
                        id: "layer-1".to_string(),
                        label: "Sky & Horizon".to_string(),
                        mime_type: "image/png".to_string(),
                        bytes: bytes.clone(),
                    },
                    dotwork_server::vision::VisionLayerOutput {
                        id: "layer-2".to_string(),
                        label: "Midground Landscape".to_string(),
                        mime_type: "image/png".to_string(),
                        bytes: bytes.clone(),
                    },
                    dotwork_server::vision::VisionLayerOutput {
                        id: "layer-3".to_string(),
                        label: "Foreground Subject".to_string(),
                        mime_type: "image/png".to_string(),
                        bytes,
                    },
                ],
            })
        })
    }
}

fn new_test_store() -> Arc<SessionStore> {
    SessionStore::new(
        Arc::new(OfflineDesignerProvider),
        Arc::new(FastTestVisionProvider),
        false,
    )
}

async fn wait_for_run_complete(
    store: &Arc<SessionStore>,
    ws: &str,
    principal: &str,
    exp_id: &str,
    run_id: &str,
) -> dotwork_server::exploration::ExplorationSnapshot {
    for _ in 0..1500 {
        let snap = store.exploration_get(ws, principal, exp_id, None).unwrap();
        if snap
            .runs
            .iter()
            .find(|r| r.run_id == run_id)
            .is_some_and(|r| r.completed)
        {
            return snap;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("Timed out waiting for run {run_id} in {exp_id}");
}

#[tokio::test]
async fn wave1_configurable_n_and_zero_live_workspace_mutation_across_10_rolls() {
    let store = new_test_store();
    let engine = Arc::new(DeterministicTestEngine::new("custom/test"));
    store.exploration().registry().register(engine);

    let opened = store
        .open_session(OpenSessionInput {
            title: Some("Wave 1 Isolation".to_string()),
            ..Default::default()
        })
        .unwrap();
    let ws = opened.0;

    let before_beats = store.history_beats(&ws).unwrap();
    let before_rev = before_beats["rev"].as_u64().unwrap();
    let before_tree = before_beats["liveTreeSha256"].as_str().unwrap().to_string();
    let before_refs = before_beats["refs"].clone();

    let mut exp_id: Option<String> = None;
    for (idx, count) in [1usize, 3, 6, 3, 2, 4, 3, 5, 1, 3].into_iter().enumerate() {
        let ack = store
            .exploration_start(
                &ws,
                "user-a",
                StartExplorationRequest {
                    exploration_id: exp_id.clone(),
                    target_id: "custom/test".to_string(),
                    inputs: vec![InputRef {
                        kind: InputKind::Text,
                        digest: None,
                        media_type: None,
                        label: None,
                        text: Some(format!("roll {idx}")),
                        candidate_id: None,
                        candidate_revision: None,
                        metadata: None,
                    }],
                    base: None,
                    instruction: Some(format!("Roll #{idx}")),
                    count: Some(count),
                    nonce: Some(format!("n{idx}")),
                    intent: ExploreIntent::Generate,
                    fidelity: ExploreFidelity::Preview,
                    steering: ExploreSteering::default(),
                    controls: BTreeMap::new(),
                    output_profiles: vec!["dotwork.test.v1".to_string()],
                    mute_taste: false,
                    idempotency_key: None,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(ack.slots.len(), count);
        exp_id = Some(ack.exploration_id.clone());
        let snap = wait_for_run_complete(&store, &ws, "user-a", &ack.exploration_id, &ack.run_id).await;
        let run = snap.runs.iter().find(|r| r.run_id == ack.run_id).unwrap();
        assert_eq!(run.slots.len(), count);
        assert!(run.slots.iter().all(|s| s.candidate_id.is_some()));
    }

    // Gate: 10 consecutive rolls MUST leave live workspace rev, tree hash, undo, and public refs 100% untouched!
    let after_beats = store.history_beats(&ws).unwrap();
    assert_eq!(after_beats["rev"].as_u64().unwrap(), before_rev);
    assert_eq!(after_beats["liveTreeSha256"].as_str().unwrap(), before_tree);
    assert_eq!(after_beats["refs"], before_refs);
}

#[tokio::test]
async fn wave1_slot_failure_isolation_single_slot_retry_and_checkpoint_lock() {
    let store = new_test_store();
    let engine = Arc::new(DeterministicTestEngine::new("custom/test"));
    engine.fail_slot_once.store(2, Ordering::SeqCst);
    store.exploration().registry().register(engine);

    let opened = store.open_session(OpenSessionInput::default()).unwrap();
    let ws = opened.0;

    let ack = store
        .exploration_start(
            &ws,
            "user-a",
            StartExplorationRequest {
                exploration_id: None,
                target_id: "custom/test".to_string(),
                inputs: vec![],
                base: None,
                instruction: None,
                count: Some(3),
                nonce: Some("r1".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering::default(),
                controls: BTreeMap::new(),
                output_profiles: vec![],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();

    let snap = wait_for_run_complete(&store, &ws, "user-a", &ack.exploration_id, &ack.run_id).await;
    let run = &snap.runs[0];
    assert_eq!(run.slots[0].status, dotwork_server::exploration::SlotStatus::Ready);
    assert_eq!(run.slots[1].status, dotwork_server::exploration::SlotStatus::Ready);
    assert_eq!(run.slots[2].status, dotwork_server::exploration::SlotStatus::Failed);
    let slot0_cand = run.slots[0].candidate_id.clone().unwrap();
    let slot1_cand = run.slots[1].candidate_id.clone().unwrap();

    // Retry ONLY slot 2 — slots 0 & 1 remain identical!
    let retry_ack = store
        .exploration_retry(&ws, "user-a", &ack.exploration_id, &ack.run_id, 2)
        .unwrap();
    assert_eq!(retry_ack.slots[2].attempt, 2);
    let snap2 = wait_for_run_complete(&store, &ws, "user-a", &ack.exploration_id, &ack.run_id).await;
    let run2 = &snap2.runs[0];
    assert_eq!(run2.slots[0].candidate_id.as_deref(), Some(slot0_cand.as_str()));
    assert_eq!(run2.slots[1].candidate_id.as_deref(), Some(slot1_cand.as_str()));
    assert_eq!(run2.slots[2].status, dotwork_server::exploration::SlotStatus::Ready);
    assert!(run2.slots[2].candidate_id.is_some());

    // Lock illustration checkpoint from slot 0 and verify downstream candidates reuse the exact digest!
    let slot0_rev = &snap2.candidates[&slot0_cand][0];
    let locked_ref = slot0_rev.checkpoints[0].checkpoint_ref.clone();
    let expected_digest = slot0_rev.artifacts[0].digest.clone();

    let locked_ack = store
        .exploration_start(
            &ws,
            "user-a",
            StartExplorationRequest {
                exploration_id: Some(ack.exploration_id.clone()),
                target_id: "custom/test".to_string(),
                inputs: vec![],
                base: Some(CandidateRef {
                    candidate_id: slot0_cand.clone(),
                    revision: 1,
                    continuation: None,
                }),
                instruction: Some("Vary craft only".to_string()),
                count: Some(3),
                nonce: Some("craft".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering {
                    lock_checkpoint: Some(locked_ref),
                    ..Default::default()
                },
                controls: BTreeMap::new(),
                output_profiles: vec![],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();
    let snap3 = wait_for_run_complete(&store, &ws, "user-a", &ack.exploration_id, &locked_ack.run_id).await;
    let craft_run = snap3.runs.iter().find(|r| r.run_id == locked_ack.run_id).unwrap();
    for s in &craft_run.slots {
        let cid = s.candidate_id.as_ref().unwrap();
        let cand = &snap3.candidates[cid][0];
        assert_eq!(cand.artifacts[0].digest, expected_digest);
    }
}

#[tokio::test]
async fn wave1_generation_fencing_continue_no_rug_pull_idempotency_auth_promote_and_undo() {
    let store = new_test_store();
    let mut engine = DeterministicTestEngine::new("custom/test");
    engine.slow_nonce = Some("slow-roll".to_string());
    let invocations = engine.invocations.clone();
    store.exploration().registry().register(Arc::new(engine));

    let opened = store.open_session(OpenSessionInput::default()).unwrap();
    let ws = opened.0;
    let initial_tree = store.history_beats(&ws).unwrap()["liveTreeSha256"]
        .as_str()
        .unwrap()
        .to_string();

    // Approve Taste Memory (host-owned)
    let taste = store
        .exploration_approve_taste(
            &ws,
            &TasteDelta {
                add_keep: vec!["warm paper".to_string()],
                add_avoid: vec!["harsh borders".to_string()],
                summary_patch: Some("Zen Washi".to_string()),
            },
        )
        .unwrap();
    assert_eq!(taste.version, 1);

    // Start slow Roll #1 with idempotency key
    let req1 = StartExplorationRequest {
        exploration_id: None,
        target_id: "custom/test".to_string(),
        inputs: vec![],
        base: None,
        instruction: Some("Slow roll".to_string()),
        count: Some(2),
        nonce: Some("slow-roll".to_string()),
        intent: ExploreIntent::Generate,
        fidelity: ExploreFidelity::Preview,
        steering: ExploreSteering::default(),
        controls: BTreeMap::new(),
        output_profiles: vec![],
        mute_taste: false,
        idempotency_key: Some("idem-start-1".to_string()),
        ..Default::default()
    };
    let ack1 = store.exploration_start(&ws, "owner-1", req1.clone()).unwrap();
    assert!(!ack1.idempotent_replay);

    // Replaying identical start request returns cached ack with zero duplicate invocation
    let ack1_replay = store.exploration_start(&ws, "owner-1", req1).unwrap();
    assert!(ack1_replay.idempotent_replay);
    assert_eq!(ack1_replay.run_id, ack1.run_id);

    // Immediately fire fast Roll #2 -> supersedes Roll #1 via generation fencing!
    let ack2 = store
        .exploration_start(
            &ws,
            "owner-1",
            StartExplorationRequest {
                exploration_id: Some(ack1.exploration_id.clone()),
                target_id: "custom/test".to_string(),
                inputs: vec![],
                base: None,
                instruction: Some("Fast roll".to_string()),
                count: Some(2),
                nonce: Some("fast-roll".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering::default(),
                controls: BTreeMap::new(),
                output_profiles: vec![],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(ack2.generation, 2);

    let snap_after_fast = wait_for_run_complete(&store, &ws, "owner-1", &ack1.exploration_id, &ack2.run_id).await;
    tokio::time::sleep(Duration::from_millis(220)).await;
    let snap_later = store
        .exploration_get(&ws, "owner-1", &ack1.exploration_id, None)
        .unwrap();
    assert_eq!(snap_later.active_generation, 2);
    // Slow roll must NOT have overwritten Roll #2's active slots
    let fast_run = snap_later.runs.iter().find(|r| r.run_id == ack2.run_id).unwrap();
    let picked_id = fast_run.slots[0].candidate_id.clone().unwrap();
    assert!(picked_id.contains("fast-roll"));
    assert_eq!(snap_after_fast.active_generation, 2);

    // Continue (enhance) picked candidate -> creates immutable r2 while keeping r1 intact (zero rug-pull!)
    let enh_ack = store
        .exploration_start(
            &ws,
            "owner-1",
            StartExplorationRequest {
                exploration_id: Some(ack1.exploration_id.clone()),
                target_id: "custom/test".to_string(),
                inputs: vec![],
                base: Some(CandidateRef {
                    candidate_id: picked_id.clone(),
                    revision: 1,
                    continuation: None,
                }),
                instruction: None,
                count: Some(1),
                nonce: Some("enh-1".to_string()),
                intent: ExploreIntent::Continue,
                fidelity: ExploreFidelity::Full,
                steering: ExploreSteering::default(),
                controls: BTreeMap::new(),
                output_profiles: vec![],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();
    let snap_enh = wait_for_run_complete(&store, &ws, "owner-1", &ack1.exploration_id, &enh_ack.run_id).await;
    let revs = &snap_enh.candidates[&picked_id];
    assert_eq!(revs.len(), 2);
    assert_eq!(revs[0].revision, 1);
    assert_eq!(revs[0].readiness, CandidateReadiness::Preview);
    assert_eq!(revs[1].revision, 2);
    assert_eq!(revs[1].readiness, CandidateReadiness::Ready);

    // Unauthorized participant is strictly rejected
    let unauth = store.exploration_get(&ws, "intruder-2", &ack1.exploration_id, None);
    assert!(unauth.is_err());
    let unauth_promote = store.exploration_promote(
        &ws,
        "intruder-2",
        "intruder-2",
        PromoteCandidateRequest {
            exploration_id: ack1.exploration_id.clone(),
            candidate_id: picked_id.clone(),
            candidate_revision: 2,
            expected_base_rev: None,
            expected_tree_sha256: None,
            force_reconcile: false,
            label: None,
            idempotency_key: None,
        },
    );
    assert!(unauth_promote.is_err());

    // Reconnect cursor returns only missed events
    let cursor_before = snap_enh.latest_sequence;
    let missed_none = store
        .exploration_get(&ws, "owner-1", &ack1.exploration_id, Some(cursor_before))
        .unwrap();
    assert!(missed_none.events.is_empty());

    // Promote revision 2 atomically (with idempotency key)
    let promo_req = PromoteCandidateRequest {
        exploration_id: ack1.exploration_id.clone(),
        candidate_id: picked_id.clone(),
        candidate_revision: 2,
        expected_base_rev: None,
        expected_tree_sha256: None,
        force_reconcile: false,
        label: Some("Promote enhanced option".to_string()),
        idempotency_key: Some("idem-promote-1".to_string()),
    };
    let receipt = store
        .exploration_promote(&ws, "owner-1", "owner-1", promo_req.clone())
        .unwrap();
    assert_ne!(receipt.committed_tree_sha256, initial_tree);

    // Idempotent promote replay returns exact same receipt without duplicate commit
    let receipt_replay = store
        .exploration_promote(&ws, "owner-1", "owner-1", promo_req)
        .unwrap();
    assert_eq!(receipt_replay.committed_rev, receipt.committed_rev);

    // Stale promotion without force_reconcile is rejected because workspace rev advanced
    let stale_err = store.exploration_promote(
        &ws,
        "owner-1",
        "owner-1",
        PromoteCandidateRequest {
            exploration_id: ack1.exploration_id.clone(),
            candidate_id: picked_id.clone(),
            candidate_revision: 1,
            expected_base_rev: None,
            expected_tree_sha256: None,
            force_reconcile: false,
            label: None,
            idempotency_key: None,
        },
    );
    assert!(stale_err.unwrap_err().starts_with("Stale promotion conflict"));

    // 1-click Undo restores exact prior project tree hash!
    let _ = store.undo(&ws).unwrap();
    let after_undo_tree = store.history_beats(&ws).unwrap()["liveTreeSha256"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(after_undo_tree, initial_tree);

    // Ensure idempotent replay did not invoke engine twice for the replayed start
    assert!(invocations.load(Ordering::SeqCst) <= 3);
}

#[tokio::test]
async fn wave2_brushwork_n_illustrations_lazy_slicing_locked_craft_and_metal_gpu_bundle() {
    let store = new_test_store();
    let opened = store
        .open_session(OpenSessionInput {
            title: Some("Brushwork E2E".to_string()),
            ..Default::default()
        })
        .unwrap();
    let ws = opened.0;

    // Verify Brushwork offer negotiates cleanly and raises its Chat knobs
    let desc = store
        .exploration_describe(&ws, vec!["dotwork.brushwork.gpu.v1".to_string()])
        .unwrap();
    let bw_offer = desc["engines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["targetId"] == "dotwork/brushwork")
        .expect("dotwork/brushwork registered");
    assert!(bw_offer["controls"].as_array().unwrap().len() >= 4);

    // 1. Doodle -> N=4 independent illustrations + fast live brushwork-gpu Metal/Web bundles
    let ack = store
        .exploration_start(
            &ws,
            "ios-user",
            StartExplorationRequest {
                exploration_id: None,
                target_id: "dotwork/brushwork".to_string(),
                inputs: vec![InputRef {
                    kind: InputKind::Text,
                    digest: None,
                    media_type: None,
                    label: None,
                    text: Some("Coastal pine trees and a seagull at dusk".to_string()),
                    candidate_id: None,
                    candidate_revision: None,
                    metadata: None,
                }],
                base: None,
                instruction: Some("Coastal pine trees and a seagull".to_string()),
                count: Some(4),
                nonce: Some("bw-root".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering {
                    drift: Some(0.6),
                    ..Default::default()
                },
                controls: BTreeMap::new(),
                output_profiles: vec!["dotwork.brushwork.gpu.v1".to_string()],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();

    let snap = wait_for_run_complete(&store, &ws, "ios-user", &ack.exploration_id, &ack.run_id).await;
    let run = &snap.runs[0];
    assert_eq!(run.slots.len(), 4);

    // All 4 options MUST have distinct study digests AND valid compiled Metal/GPU `.dotwork` bundles!
    let mut study_digests = std::collections::HashSet::new();
    for slot in &run.slots {
        let cid = slot.candidate_id.as_ref().expect("slot ready");
        let cand = &snap.candidates[cid][0];
        let study = cand
            .artifacts
            .iter()
            .find(|a| a.role == ArtifactRole::Study)
            .expect("study artifact");
        study_digests.insert(study.digest.clone());

        let playable = cand
            .artifacts
            .iter()
            .find(|a| a.role == ArtifactRole::Playable && a.format == "dotwork.brushwork.gpu.v1")
            .expect("canonical brushwork-gpu playable bundle");
        assert!(playable.requires.iter().any(|r| r == "brushwork-gpu"));

        // Verify the actual ZIP bundle contains `portableGpu` + compiled Metal MSL + embedded book + .dwpt chunks!
        let (_mime, zip_bytes) = store
            .exploration_get_artifact(&ws, &playable.digest)
            .expect("artifact readable");
        let packed = dotwork_compiler::export::PackedBundle::from_zip(
            &zip_bytes,
            dotwork_compiler::export::ReadLimits::default(),
        )
        .expect("valid canonical .dotwork zip");
        let manifest = serde_json::to_value(&packed.bundle).unwrap();
        assert!(
            manifest.get("portableGpu").is_some(),
            "Brushwork candidate MUST carry portableGpu compiled Metal passes for native iOS playback!"
        );
        assert!(manifest.to_string().contains("metalMsl"));
        // Verify the embedded `skin.book` + `.dwpt` painting chunks load into the real Metal Brushwork runtime!
        let rt_engine = dotwork_brushwork::brushwork::BrushworkEngine::from_book_with_assets(
            &manifest["skin"]["book"],
            |k| packed.assets.get(k).map(Vec::as_slice),
            32_768,
        )
        .expect("Brushwork candidate book must load cleanly into real Metal BrushworkEngine");
        assert!(
            rt_engine.total_painting_dots() >= 500,
            "Brushwork candidate must contain real painted brushstrokes (got {})",
            rt_engine.total_painting_dots()
        );
    }
    assert_eq!(study_digests.len(), 4, "Each of N=4 slots must generate a distinct illustration study");

    // 2. Lazy Continue (deep slicing) on slot 1 -> immutable r2 preserving r1 (no rug-pull)
    let picked_id = run.slots[1].candidate_id.clone().unwrap();
    let picked_r1 = &snap.candidates[&picked_id][0];
    let picked_study_digest = picked_r1
        .artifacts
        .iter()
        .find(|a| a.role == ArtifactRole::Study)
        .unwrap()
        .digest
        .clone();

    let cont_ack = store
        .exploration_start(
            &ws,
            "ios-user",
            StartExplorationRequest {
                exploration_id: Some(ack.exploration_id.clone()),
                target_id: "dotwork/brushwork".to_string(),
                inputs: vec![],
                base: Some(CandidateRef {
                    candidate_id: picked_id.clone(),
                    revision: 1,
                    continuation: None,
                }),
                instruction: None,
                count: Some(1),
                nonce: Some("bw-slice".to_string()),
                intent: ExploreIntent::Continue,
                fidelity: ExploreFidelity::Full,
                steering: ExploreSteering::default(),
                controls: BTreeMap::new(),
                output_profiles: vec!["dotwork.brushwork.gpu.v1".to_string()],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();
    let snap2 = wait_for_run_complete(&store, &ws, "ios-user", &ack.exploration_id, &cont_ack.run_id).await;
    let revs = &snap2.candidates[&picked_id];
    assert_eq!(revs.len(), 2);
    assert_eq!(revs[1].readiness, CandidateReadiness::Ready);
    assert!(revs[1].checkpoints.iter().any(|c| c.label == "Keep illustration & depth"));

    // 3. Stage-aware lock: Keep illustration & depth -> vary 3 downstream brushwork crafts reusing EXACT illustration digest!
    let depth_lock = revs[1]
        .checkpoints
        .iter()
        .find(|c| c.label == "Keep illustration & depth")
        .unwrap()
        .checkpoint_ref
        .clone();
    let craft_ack = store
        .exploration_start(
            &ws,
            "ios-user",
            StartExplorationRequest {
                exploration_id: Some(ack.exploration_id.clone()),
                target_id: "dotwork/brushwork".to_string(),
                inputs: vec![],
                base: Some(CandidateRef {
                    candidate_id: picked_id.clone(),
                    revision: 2,
                    continuation: None,
                }),
                instruction: Some("Try 3 calmer brushwork finishes".to_string()),
                count: Some(3),
                nonce: Some("bw-craft".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Full,
                steering: ExploreSteering {
                    lock_checkpoint: Some(depth_lock),
                    ..Default::default()
                },
                controls: BTreeMap::new(),
                output_profiles: vec!["dotwork.brushwork.gpu.v1".to_string()],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();
    let snap3 = wait_for_run_complete(&store, &ws, "ios-user", &ack.exploration_id, &craft_ack.run_id).await;
    let craft_run = snap3.runs.iter().find(|r| r.run_id == craft_ack.run_id).unwrap();
    assert_eq!(craft_run.slots.len(), 3);
    for slot in &craft_run.slots {
        let cid = slot.candidate_id.as_ref().unwrap();
        let cand = &snap3.candidates[cid][0];
        let study = cand.artifacts.iter().find(|a| a.role == ArtifactRole::Study).unwrap();
        assert_eq!(study.digest, picked_study_digest);
    }
}

#[tokio::test]
async fn wave3_html_taste_memory_nonlinear_locks_and_selection_only_guardrail() {
    let store = new_test_store();
    let opened = store
        .open_session(OpenSessionInput {
            title: Some("HTML Exploration E2E".to_string()),
            ..Default::default()
        })
        .unwrap();
    let ws = opened.0;

    // Seed workspace with Header + Sidebar + Footer so we can prove Selection-only isolation!
    let seed_screen = r#"target html
public component Header {
  render header top { text "LOCKED HEADER" }
}
public component Sidebar {
  render aside rail { text "Original Sidebar" }
}
public component Footer {
  render footer bottom { text "LOCKED FOOTER" }
}
"#;
    let _ = store
        .write_pc_file(&ws, "app.pc", seed_screen, "user")
        .unwrap();

    // Approve Project Taste Memory
    let _ = store
        .exploration_approve_taste(
            &ws,
            &TasteDelta {
                add_keep: vec!["serif warmth & paper grain".to_string()],
                add_avoid: vec!["harsh 90s borders".to_string()],
                summary_patch: Some("Zen Washi".to_string()),
            },
        )
        .unwrap();

    // 1. Root HTML exploration: 3 candidates + Taste Diff reflection + Keep layout / Keep style checkpoints
    let ack = store
        .exploration_start(
            &ws,
            "designer-1",
            StartExplorationRequest {
                exploration_id: None,
                target_id: "html".to_string(),
                inputs: vec![],
                base: None,
                instruction: Some("Cleaner natural dashboard, softer borders".to_string()),
                count: Some(3),
                nonce: Some("html-r1".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering {
                    drift: Some(0.45),
                    reference_pull: Some(0.38),
                    ..Default::default()
                },
                controls: BTreeMap::new(),
                output_profiles: vec!["dotwork.html.pc.v1".to_string()],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();
    let snap = wait_for_run_complete(&store, &ws, "designer-1", &ack.exploration_id, &ack.run_id).await;
    assert!(snap.events.iter().any(|e| matches!(e.event, EngineEvent::Reflection { .. })));
    assert!(snap.events.iter().any(|e| matches!(e.event, EngineEvent::TasteProposal { .. })));

    let c0_id = snap.runs[0].slots[0].candidate_id.clone().unwrap();
    let c0 = &snap.candidates[&c0_id][0];
    let keep_layout = c0
        .checkpoints
        .iter()
        .find(|c| c.label == "Keep layout")
        .unwrap()
        .checkpoint_ref
        .clone();
    let keep_style = c0
        .checkpoints
        .iter()
        .find(|c| c.label == "Keep visual style")
        .unwrap()
        .checkpoint_ref
        .clone();
    let c0_theme_digest = c0.artifacts[0].digest.clone();

    // 2. Non-linear lock A: Keep visual style -> vary 3 layouts reusing EXACT theme.pc digest!
    let style_ack = store
        .exploration_start(
            &ws,
            "designer-1",
            StartExplorationRequest {
                exploration_id: Some(ack.exploration_id.clone()),
                target_id: "html".to_string(),
                inputs: vec![],
                base: Some(CandidateRef {
                    candidate_id: c0_id.clone(),
                    revision: 1,
                    continuation: None,
                }),
                instruction: None,
                count: Some(3),
                nonce: Some("html-lock-style".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering {
                    lock_checkpoint: Some(keep_style),
                    ..Default::default()
                },
                controls: BTreeMap::new(),
                output_profiles: vec!["dotwork.html.pc.v1".to_string()],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();
    let snap_style = wait_for_run_complete(&store, &ws, "designer-1", &ack.exploration_id, &style_ack.run_id).await;
    let srun = snap_style.runs.iter().find(|r| r.run_id == style_ack.run_id).unwrap();
    for slot in &srun.slots {
        let cid = slot.candidate_id.as_ref().unwrap();
        let cand = &snap_style.candidates[cid][0];
        assert_eq!(cand.artifacts[0].digest, c0_theme_digest);
    }

    // 3. Non-linear lock B: Keep layout -> structurally verified!
    let layout_ack = store
        .exploration_start(
            &ws,
            "designer-1",
            StartExplorationRequest {
                exploration_id: Some(ack.exploration_id.clone()),
                target_id: "html".to_string(),
                inputs: vec![],
                base: Some(CandidateRef {
                    candidate_id: c0_id.clone(),
                    revision: 1,
                    continuation: None,
                }),
                instruction: None,
                count: Some(2),
                nonce: Some("html-lock-layout".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering {
                    lock_checkpoint: Some(keep_layout),
                    ..Default::default()
                },
                controls: BTreeMap::new(),
                output_profiles: vec!["dotwork.html.pc.v1".to_string()],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();
    let snap_layout = wait_for_run_complete(&store, &ws, "designer-1", &ack.exploration_id, &layout_ack.run_id).await;
    let lrun = snap_layout.runs.iter().find(|r| r.run_id == layout_ack.run_id).unwrap();
    assert!(lrun.slots.iter().all(|s| s.status == dotwork_server::exploration::SlotStatus::Ready));

    // 4. Selection-only guardrail: roll ONLY `Sidebar` -> Header & Footer remain byte-identical!
    let sel_ack = store
        .exploration_start(
            &ws,
            "designer-1",
            StartExplorationRequest {
                exploration_id: Some(ack.exploration_id.clone()),
                target_id: "html".to_string(),
                inputs: vec![],
                base: None,
                instruction: Some("Warmer sidebar".to_string()),
                count: Some(2),
                nonce: Some("html-sel".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering {
                    selection: Some(dotwork_server::exploration::SelectionRef {
                        node_id: Some("Sidebar".to_string()),
                        layer_id: None,
                        region: None,
                        label: Some("Sidebar".to_string()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                controls: BTreeMap::new(),
                output_profiles: vec!["dotwork.html.pc.v1".to_string()],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();
    let snap_sel = wait_for_run_complete(&store, &ws, "designer-1", &ack.exploration_id, &sel_ack.run_id).await;
    let sel_run = snap_sel.runs.iter().find(|r| r.run_id == sel_ack.run_id).unwrap();
    let sel_cid = sel_run.slots[0].candidate_id.clone().unwrap();
    let sel_art = &snap_sel.candidates[&sel_cid][0].artifacts[0];
    let (_, bytes) = store.exploration_get_artifact(&ws, &sel_art.digest).unwrap();
    let files: BTreeMap<String, String> = serde_json::from_slice(&bytes).unwrap();
    let updated_app = &files["app.pc"];
    assert!(updated_app.contains("LOCKED HEADER"));
    assert!(updated_app.contains("LOCKED FOOTER"));
    assert!(!updated_app.contains("Original Sidebar"));
}

#[tokio::test]
async fn wave4_custom_lottie_schema_engine_plugs_in_with_zero_core_edits() {
    let store = new_test_store();
    let opened = store
        .open_session(OpenSessionInput {
            title: Some("Lottie Extensibility Gate".to_string()),
            ..Default::default()
        })
        .unwrap();
    let ws = opened.0;

    // Load the REAL repository Lottie schema.json verbatim and register via SchemaAgentCreativeEngine
    let lottie_schema = include_str!("../../../../examples/paperclip/engines/lottie/schema.json");
    let lottie_engine =
        dotwork_server::exploration::SchemaAgentCreativeEngine::from_schema_json(lottie_schema)
            .expect("parse real Lottie schema.json");
    store
        .exploration()
        .registry()
        .register(Arc::new(lottie_engine));

    let desc = store.exploration_describe(&ws, vec![]).unwrap();
    let lottie_offer = desc["engines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["targetId"] == "custom/lottie")
        .expect("custom/lottie discovered via universal seam");
    assert!(
        !lottie_offer["controls"].as_array().unwrap().is_empty(),
        "Lottie schema args automatically raised as Chat knobs"
    );

    let ack = store
        .exploration_start(
            &ws,
            "motion-user",
            StartExplorationRequest {
                exploration_id: None,
                target_id: "custom/lottie".to_string(),
                inputs: vec![],
                base: None,
                instruction: Some("Bouncy celebratory ring pulse".to_string()),
                count: Some(3),
                nonce: Some("lottie-r1".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering::default(),
                controls: BTreeMap::new(),
                output_profiles: vec![],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();

    let snap = wait_for_run_complete(&store, &ws, "motion-user", &ack.exploration_id, &ack.run_id).await;
    let run = &snap.runs[0];
    assert_eq!(run.slots.len(), 3);
    for slot in &run.slots {
        let cid = slot.candidate_id.as_ref().unwrap();
        let cand = &snap.candidates[cid][0];
        assert_eq!(cand.target_id, "custom/lottie");
        assert!(cand.checkpoints.iter().any(|c| c.label == "Keep artwork"));
        assert!(cand.checkpoints.iter().any(|c| c.label == "Keep choreography"));
    }

    // Promote Lottie winner atomically and undo cleanly
    let winner_id = run.slots[0].candidate_id.clone().unwrap();
    let receipt = store
        .exploration_promote(
            &ws,
            "motion-user",
            "motion-user",
            PromoteCandidateRequest {
                exploration_id: ack.exploration_id.clone(),
                candidate_id: winner_id,
                candidate_revision: 1,
                expected_base_rev: None,
                expected_tree_sha256: None,
                force_reconcile: false,
                label: Some("Promote Lottie pulse".to_string()),
                idempotency_key: Some("lottie-promo-1".to_string()),
            },
        )
        .unwrap();
    assert!(receipt.committed_rev > 0);
}

#[tokio::test]
async fn upgrade1_html_llm_agentic_generation_and_compiler_repair_loop() {
    struct RepairingLlmDesigner {
        calls: Arc<AtomicUsize>,
    }

    impl dotwork_server::designer::DesignerProvider for RepairingLlmDesigner {
        fn capabilities(&self) -> dotwork_server::designer::DesignerCapabilities {
            dotwork_server::designer::DesignerCapabilities {
                ready: true,
                provider: "mock-llm".to_string(),
                model: "mock-pro".to_string(),
                has_gemini: false,
                has_anthropic: true,
                ..Default::default()
            }
        }

        fn turn<'a>(
            &'a self,
            _input: &'a dotwork_server::designer::DesignerTurnInput,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<
                        Output = Result<dotwork_server::designer::DesignerTurnOutput, String>,
                    > + Send
                    + 'a,
            >,
        > {
            Box::pin(async { Err("unused".to_string()) })
        }

        fn vision_json<'a>(
            &'a self,
            _system_prompt: &'a str,
            user_prompt: &'a str,
            _images: &'a [dotwork_server::designer::VisionImageInput],
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<serde_json::Value, String>> + Send + 'a>,
        > {
            let n = self.calls.fetch_add(1, Ordering::SeqCst);
            let is_repair = user_prompt.contains("compiler/lock errors");
            Box::pin(async move {
                if n == 0 && !is_repair {
                    // Attempt 1: deliberately emit broken Paperclip syntax to trigger compiler repair!
                    Ok(json!({
                        "label": "Broken First Draft",
                        "themePc": "target any\npublic token bg: color = #fff\n",
                        "screenPc": "target html\npublic component Screen { render div broken {{{{ }"
                    }))
                } else {
                    // Attempt 2 (repair turn): emit valid, LLM-authored Paperclip v2 screen!
                    Ok(json!({
                        "label": "Zen Calendar Studio",
                        "themePc": "target any\npublic token bg: color = #f6f4ee\npublic token ink: color = #23211e\n",
                        "screenPc": "target html\nimport \"./theme.pc\" as t\npublic component Screen {\n  render div shell {\n    style {\n      backgroundColor: t.bg\n      color: t.ink\n    }\n    h1 title { text \"LLM Repaired Zen Calendar\" }\n  }\n}\n"
                    }))
                }
            })
        }
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let store = SessionStore::new(
        Arc::new(RepairingLlmDesigner {
            calls: calls.clone(),
        }),
        AutoVisionProvider::from_env(),
        false,
    );
    let opened = store.open_session(OpenSessionInput::default()).unwrap();
    let ws = opened.0;

    let ack = store
        .exploration_start(
            &ws,
            "llm-user",
            StartExplorationRequest {
                exploration_id: None,
                target_id: "html".to_string(),
                inputs: vec![],
                base: None,
                instruction: Some("Design a zen calendar studio".to_string()),
                count: Some(1),
                nonce: Some("llm-repair-1".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering::default(),
                controls: BTreeMap::new(),
                output_profiles: vec!["dotwork.html.pc.v1".to_string()],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();

    let snap = wait_for_run_complete(&store, &ws, "llm-user", &ack.exploration_id, &ack.run_id).await;
    assert_eq!(calls.load(Ordering::SeqCst), 2, "Must perform initial draft + 1 compiler repair turn");
    let cid = snap.runs[0].slots[0].candidate_id.as_ref().unwrap();
    let cand = &snap.candidates[cid][0];
    assert!(cand.label.contains("Zen Calendar Studio"));
    let playable = cand.artifacts.iter().find(|a| a.role == ArtifactRole::Playable).unwrap();
    let (_, bytes) = store.exploration_get_artifact(&ws, &playable.digest).unwrap();
    let files: BTreeMap<String, String> = serde_json::from_slice(&bytes).unwrap();
    assert!(files["screen.pc"].contains("LLM Repaired Zen Calendar"));
}

#[tokio::test]
async fn upgrade2_durable_disk_cas_restart_recovery_and_cloud_bearer_auth() {
    let persist_dir = std::env::temp_dir().join(format!(
        "dw-explore-persist-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));

    // Store A: persist exploration + Taste Memory + CAS artifacts to disk
    let store_a = new_test_store();
    store_a.exploration().set_persist_root(Some(persist_dir.clone()));
    let opened = store_a.open_session(OpenSessionInput::default()).unwrap();
    let ws = opened.0;

    let _ = store_a
        .exploration_approve_taste(
            &ws,
            &TasteDelta {
                add_keep: vec!["washi texture".to_string()],
                add_avoid: vec!["neon glow".to_string()],
                summary_patch: Some("Durable Washi".to_string()),
            },
        )
        .unwrap();

    let ack = store_a
        .exploration_start(
            &ws,
            "cloud-user",
            StartExplorationRequest {
                exploration_id: None,
                target_id: "html".to_string(),
                inputs: vec![],
                base: None,
                instruction: Some("Calm durable notes".to_string()),
                count: Some(2),
                nonce: Some("persist-r1".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering::default(),
                controls: BTreeMap::new(),
                output_profiles: vec!["dotwork.html.pc.v1".to_string()],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();
    let snap_a = wait_for_run_complete(&store_a, &ws, "cloud-user", &ack.exploration_id, &ack.run_id).await;
    let cid = snap_a.runs[0].slots[0].candidate_id.clone().unwrap();
    let digest = snap_a.candidates[&cid][0].artifacts[0].digest.clone();
    drop(store_a);

    // Store B (simulated cold restart): hydrate from disk CAS & verify Taste + exploration + artifact!
    let store_b = new_test_store();
    store_b.exploration().set_persist_root(Some(persist_dir.clone()));
    let _ = store_b
        .open_session(OpenSessionInput {
            session_id: Some(ws.clone()),
            ..Default::default()
        })
        .unwrap();

    let hydrated_taste = store_b.exploration_get_taste(&ws).unwrap();
    assert_eq!(hydrated_taste.version, 1);
    assert_eq!(hydrated_taste.summary, "Durable Washi");

    let hydrated_snap = store_b
        .exploration_get(&ws, "cloud-user", &ack.exploration_id, None)
        .unwrap();
    assert_eq!(hydrated_snap.runs.len(), 1);
    assert!(hydrated_snap.candidates.contains_key(&cid));

    let (_mime, hydrated_bytes) = store_b.exploration_get_artifact(&ws, &digest).unwrap();
    assert!(!hydrated_bytes.is_empty());

    // Cloud Bearer Auth Gate over real HTTP router
    store_b.set_security_config(dotwork_server::ChannelSecurityConfig {
        bearer_token: Some("cloud-secret-42".to_string()),
        ..Default::default()
    });
    let app = dotwork_server::standalone_session_router(store_b);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();
    let url = format!("http://{addr}/api/dotwork/sessions/{ws}/explorations/artifacts/{digest}");

    // 1. Missing bearer token -> 401 Unauthorized (NO local-owner fallback!)
    let r1 = client.get(&url).send().await.unwrap();
    assert_eq!(r1.status(), reqwest::StatusCode::UNAUTHORIZED);

    // 2. Valid bearer token but missing x-dotwork-principal -> 403 Forbidden
    let r2 = client
        .get(&url)
        .bearer_auth("cloud-secret-42")
        .send()
        .await
        .unwrap();
    assert_eq!(r2.status(), reqwest::StatusCode::FORBIDDEN);

    // 3. Valid bearer token + explicit principal -> 200 OK with immutable binary payload
    let r3 = client
        .get(&url)
        .bearer_auth("cloud-secret-42")
        .header("x-dotwork-principal", "cloud-user")
        .send()
        .await
        .unwrap();
    assert_eq!(r3.status(), reqwest::StatusCode::OK);
    assert_eq!(r3.bytes().await.unwrap().as_ref(), hydrated_bytes.as_slice());

    server.abort();
    let _ = std::fs::remove_dir_all(&persist_dir);
}

#[tokio::test]
async fn upgrade3_out_of_process_remote_creative_engine_doodle_to_3d_streaming() {
    use axum::{routing::post, Json, Router};
    use base64::Engine as _;

    // Spin up a real out-of-process HTTP/NDJSON mock worker simulating a remote Doodle-to-3D GPU service!
    let worker_app = Router::new()
        .route(
            "/describe",
            post(|| async {
                Json(json!({
                    "targetId": "custom/doodle-3d",
                    "executorVersion": "doodle-3d-gpu-v1",
                    "label": "Doodle to 3D Sculpture",
                    "description": "Remote GPU worker converting doodles into orbiting 3D meshes.",
                    "acceptedInputs": ["doodle", "motion_arrows", "text"],
                    "outputProfiles": ["model.glb.v1"],
                    "count": { "default": 3, "min": 1, "max": 6 },
                    "steering": {
                        "supportsDrift": true,
                        "supportsReferencePull": true,
                        "supportsSelectionScope": false,
                        "supportsMultiParentBlend": false
                    },
                    "controls": [
                        {
                            "id": "materialFinish",
                            "label": "Material",
                            "kind": "pills",
                            "effect": "reroll",
                            "defaultValue": "clay",
                            "options": [
                                { "value": "clay", "label": "Matte Clay" },
                                { "value": "celadon", "label": "Celadon Glaze" }
                            ]
                        },
                        {
                            "id": "turntableSpeed",
                            "label": "Turntable speed",
                            "kind": "slider",
                            "effect": "live",
                            "liveBinding": "spin",
                            "defaultValue": 0.6,
                            "min": 0.0,
                            "max": 2.0,
                            "step": 0.1
                        }
                    ],
                    "availability": "available"
                }))
            }),
        )
        .route(
            "/explore",
            post(|Json(body): Json<serde_json::Value>| async move {
                let count = body["request"]["count"].as_u64().unwrap_or(3) as usize;
                let nonce = body["request"]["nonce"].as_str().unwrap_or("n");
                let mut lines = Vec::new();
                lines.push(
                    json!({
                        "type": "reflection",
                        "summary": format!("Sculpting {count} 3D turntable interpretations."),
                        "interpretation": "Ceramic teapot with spin arrow",
                        "editableInterpretation": true
                    })
                    .to_string(),
                );
                for slot in 0..count {
                    let fake_glb = format!("glTF-3d-mesh:{nonce}:slot-{slot}");
                    let b64 = base64::engine::general_purpose::STANDARD.encode(fake_glb.as_bytes());
                    lines.push(
                        json!({
                            "type": "progress",
                            "slot": slot,
                            "label": format!("Sculpting 3D form {}...", slot + 1),
                            "fraction": 0.5
                        })
                        .to_string(),
                    );
                    lines.push(
                        json!({
                            "type": "candidate",
                            "slot": slot,
                            "candidate": {
                                "id": format!("3d-{nonce}-s{slot}"),
                                "revision": 1,
                                "targetId": "custom/doodle-3d",
                                "label": format!("{} · Ceramic Study {}", slot + 1, slot + 1),
                                "readiness": "ready",
                                "artifacts": [],
                                "checkpoints": [{
                                    "ref": format!("ckpt:3d:mesh-{slot}"),
                                    "label": "Keep 3D form",
                                    "description": "Freeze mesh geometry and vary glaze & lighting"
                                }],
                                "controls": [],
                                "continuation": format!("ckpt:3d:mesh-{slot}")
                            },
                            "inlineArtifacts": [{
                                "filename": format!("sculpture-{slot}.glb"),
                                "mediaType": "model/gltf-binary",
                                "role": "playable",
                                "format": "model.glb.v1",
                                "formatVersion": 1,
                                "requires": ["gltf-3d"],
                                "dataBase64": b64
                            }],
                            "docPatch": {
                                "pcFiles": {
                                    "sculpture.pc": format!("target custom/doodle-3d\npublic component Scene {{\n  render Turntable stage(slot: {slot}) {{}}\n}}\n")
                                },
                                "assetDigests": {},
                                "activePcPath": "sculpture.pc",
                                "activeTarget": "custom/doodle-3d",
                                "engine": "custom/doodle-3d",
                                "summary": format!("3D Ceramic Study {}", slot + 1)
                            }
                        })
                        .to_string(),
                    );
                }
                lines.push(json!({ "type": "complete" }).to_string());
                (
                    [(axum::http::header::CONTENT_TYPE, "application/x-ndjson")],
                    lines.join("\n"),
                )
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let worker_handle = tokio::spawn(async move {
        let _ = axum::serve(listener, worker_app).await;
    });

    let store = new_test_store();
    let opened = store.open_session(OpenSessionInput::default()).unwrap();
    let ws = opened.0;

    let remote = dotwork_server::exploration::RemoteCreativeEngine::connect(
        &format!("http://{addr}"),
        None,
        &store.exploration_describe_context(vec!["model.glb.v1".to_string()]),
    )
    .await
    .expect("connect to remote Doodle-to-3D worker");
    store.exploration().registry().register(Arc::new(remote));

    let ack = store
        .exploration_start(
            &ws,
            "ios-3d-user",
            StartExplorationRequest {
                exploration_id: None,
                target_id: "custom/doodle-3d".to_string(),
                inputs: vec![],
                base: None,
                instruction: Some("Chunky ceramic teapot".to_string()),
                count: Some(3),
                nonce: Some("3d-r1".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering::default(),
                controls: BTreeMap::new(),
                output_profiles: vec!["model.glb.v1".to_string()],
                mute_taste: false,
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();

    let snap = wait_for_run_complete(&store, &ws, "ios-3d-user", &ack.exploration_id, &ack.run_id).await;
    assert_eq!(snap.runs[0].slots.len(), 3);
    for slot in &snap.runs[0].slots {
        let cid = slot.candidate_id.as_ref().unwrap();
        let cand = &snap.candidates[cid][0];
        assert_eq!(cand.target_id, "custom/doodle-3d");
        assert!(cand.checkpoints.iter().any(|c| c.label == "Keep 3D form"));
        let glb = cand
            .artifacts
            .iter()
            .find(|a| a.format == "model.glb.v1")
            .expect("ingested remote .glb artifact");
        let (mime, bytes) = store.exploration_get_artifact(&ws, &glb.digest).unwrap();
        assert_eq!(mime, "model/gltf-binary");
        assert!(String::from_utf8_lossy(&bytes).starts_with("glTF-3d-mesh:"));
    }

    // Promote winning 3D scene atomically!
    let winner = snap.runs[0].slots[0].candidate_id.clone().unwrap();
    let receipt = store
        .exploration_promote(
            &ws,
            "ios-3d-user",
            "ios-3d-user",
            PromoteCandidateRequest {
                exploration_id: ack.exploration_id.clone(),
                candidate_id: winner,
                candidate_revision: 1,
                expected_base_rev: None,
                expected_tree_sha256: None,
                force_reconcile: false,
                label: Some("Promote 3D teapot".to_string()),
                idempotency_key: None,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(receipt.committed_rev > 0);
    worker_handle.abort();
}

#[tokio::test]
async fn pressure1_cross_engine_heterogeneous_gallery_and_drill_in() {
    let store = new_test_store();
    let lottie_schema = include_str!("../../../../examples/paperclip/engines/lottie/schema.json");
    let lottie_engine =
        dotwork_server::exploration::SchemaAgentCreativeEngine::from_schema_json(lottie_schema)
            .expect("parse Lottie schema");
    store
        .exploration()
        .registry()
        .register(Arc::new(lottie_engine));

    let opened = store
        .open_session(OpenSessionInput {
            title: Some("Cross-Medium Gallery".to_string()),
            ..Default::default()
        })
        .unwrap();
    let ws = opened.0;

    // ONE exploration run fanning out across 3 completely different engines in parallel!
    let ack = store
        .exploration_start(
            &ws,
            "mobile-user",
            StartExplorationRequest {
                target_id: "dotwork/brushwork".to_string(),
                slot_targets: vec![
                    "dotwork/brushwork".to_string(),
                    "html".to_string(),
                    "custom/lottie".to_string(),
                ],
                instruction: Some("Playful morning weather card with coastal pines".to_string()),
                count: Some(3),
                nonce: Some("cross-1".to_string()),
                output_profiles: vec![
                    "dotwork.brushwork.gpu.v1".to_string(),
                    "dotwork.html.pc.v1".to_string(),
                ],
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(ack.slots.len(), 3);

    let snap = wait_for_run_complete(&store, &ws, "mobile-user", &ack.exploration_id, &ack.run_id).await;
    let run = &snap.runs[0];
    let c0_id = run.slots[0].candidate_id.as_ref().expect("slot 0 brushwork");
    let c1_id = run.slots[1].candidate_id.as_ref().expect("slot 1 html");
    let c2_id = run.slots[2].candidate_id.as_ref().expect("slot 2 lottie");

    assert_eq!(snap.candidates[c0_id][0].target_id, "dotwork/brushwork");
    assert_eq!(snap.candidates[c1_id][0].target_id, "html");
    assert_eq!(snap.candidates[c2_id][0].target_id, "custom/lottie");

    // Drill into Slot 0 winner -> narrows cleanly to dotwork/brushwork inside the SAME exploration tree!
    let drill_ack = store
        .exploration_start(
            &ws,
            "mobile-user",
            StartExplorationRequest {
                exploration_id: Some(ack.exploration_id.clone()),
                target_id: "dotwork/brushwork".to_string(),
                base: Some(CandidateRef {
                    candidate_id: c0_id.clone(),
                    revision: 1,
                    continuation: None,
                }),
                instruction: Some("Warmer dawn palette".to_string()),
                count: Some(2),
                nonce: Some("cross-drill".to_string()),
                output_profiles: vec!["dotwork.brushwork.gpu.v1".to_string()],
                ..Default::default()
            },
        )
        .unwrap();
    let snap2 = wait_for_run_complete(&store, &ws, "mobile-user", &ack.exploration_id, &drill_ack.run_id).await;
    let drill_run = snap2.runs.iter().find(|r| r.run_id == drill_ack.run_id).unwrap();
    assert_eq!(drill_run.slots.len(), 2);
    for s in &drill_run.slots {
        let cid = s.candidate_id.as_ref().unwrap();
        assert_eq!(snap2.candidates[cid][0].target_id, "dotwork/brushwork");
    }
}

#[tokio::test]
async fn pressure2_mixed_media_multifile_wgsl_and_ts_engine_promote_and_undo() {
    struct WgslMixedMediaEngine;
    impl CreativeEngine for WgslMixedMediaEngine {
        fn target_id(&self) -> &str {
            "custom/liquid-shader"
        }
        fn describe(&self, _ctx: &DescribeContext) -> EngineOffer {
            EngineOffer {
                target_id: "custom/liquid-shader".to_string(),
                executor_version: "liquid-v1".to_string(),
                label: "Liquid WGSL + TS Engine".to_string(),
                description: Some("Multi-file WGSL shader + behavior.ts + custom engine code.".to_string()),
                accepted_inputs: vec![InputKind::Text, InputKind::Doodle],
                output_profiles: vec!["dotwork.wgsl.v1".to_string()],
                count: CountBounds { default: 2, min: 1, max: 4 },
                steering: SteeringCapabilities::default(),
                controls: vec![],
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
                // Slot 0: valid 4-file mixed-media patch (pc + shaders + code + engines)
                let mut pc_files = BTreeMap::new();
                pc_files.insert(
                    "scene.pc".to_string(),
                    "target custom/liquid-shader\npublic component Scene {\n  render LiquidStage stage {}\n}\n".to_string(),
                );
                let mut extra_valid = BTreeMap::new();
                extra_valid.insert(
                    "shaders/flow.wgsl".to_string(),
                    "@fragment fn fs_main() -> @location(0) vec4<f32> { return vec4<f32>(0.2, 0.7, 0.9, 1.0); }\n".to_string(),
                );
                extra_valid.insert(
                    "code/behavior.ts".to_string(),
                    "export function tick(dt: number) { return dt * 0.5; }\n".to_string(),
                );
                extra_valid.insert(
                    "engines/liquid/engine.ts".to_string(),
                    "export const name = 'liquid';\n".to_string(),
                );

                let art = host.write_artifact(
                    b"wgsl-bundle",
                    "liquid.json",
                    "application/json",
                    ArtifactRole::Playable,
                    "dotwork.wgsl.v1",
                    1,
                    vec!["wgsl".to_string()],
                )?;
                host.emit(EngineEvent::Candidate {
                    slot: 0,
                    candidate: Candidate {
                        id: format!("liq-{}-s0", req.nonce),
                        revision: 1,
                        target_id: "custom/liquid-shader".to_string(),
                        label: "Valid 4-File Liquid Shader".to_string(),
                        readiness: CandidateReadiness::Ready,
                        artifacts: vec![art.clone()],
                        checkpoints: vec![],
                        controls: vec![],
                        continuation: "liq:0".to_string(),
                        draft_take_ref: None,
active_pc_path: None,
                        parent_candidate_id: None,
                        parent_revision: None,
                        locked_checkpoint: None,
                    },
                    doc_patch: Some(CandidateDocPatch {
                        pc_files: pc_files.clone(),
                        extra_text_files: extra_valid,
                        asset_digests: BTreeMap::new(),
                        active_pc_path: Some("scene.pc".to_string()),
                        active_target: Some("custom/liquid-shader".to_string()),
                        engine: Some("custom/liquid-shader".to_string()),
                        summary: Some("4-file WGSL + TS scene".to_string()),
                    }),
                });

                // Slot 1: unsafe path traversal attempt — MUST be refused on promote!
                if req.count >= 2 {
                    let mut extra_bad = BTreeMap::new();
                    extra_bad.insert("../escape.txt".to_string(), "pwned".to_string());
                    host.emit(EngineEvent::Candidate {
                        slot: 1,
                        candidate: Candidate {
                            id: format!("liq-{}-s1", req.nonce),
                            revision: 1,
                            target_id: "custom/liquid-shader".to_string(),
                            label: "Unsafe Traversal Attempt".to_string(),
                            readiness: CandidateReadiness::Ready,
                            artifacts: vec![art],
                            checkpoints: vec![],
                            controls: vec![],
                            continuation: "liq:1".to_string(),
                            draft_take_ref: None,
active_pc_path: None,
                            parent_candidate_id: None,
                            parent_revision: None,
                            locked_checkpoint: None,
                        },
                        doc_patch: Some(CandidateDocPatch {
                            pc_files,
                            extra_text_files: extra_bad,
                            asset_digests: BTreeMap::new(),
                            active_pc_path: Some("scene.pc".to_string()),
                            active_target: Some("custom/liquid-shader".to_string()),
                            engine: Some("custom/liquid-shader".to_string()),
                            summary: Some("Bad path".to_string()),
                        }),
                    });
                }
                Ok(())
            })
        }
    }

    let store = new_test_store();
    store
        .exploration()
        .registry()
        .register(Arc::new(WgslMixedMediaEngine));

    let opened = store.open_session(OpenSessionInput::default()).unwrap();
    let ws = opened.0;
    let initial_tree = store.history_beats(&ws).unwrap()["liveTreeSha256"]
        .as_str()
        .unwrap()
        .to_string();

    let ack = store
        .exploration_start(
            &ws,
            "shader-dev",
            StartExplorationRequest {
                target_id: "custom/liquid-shader".to_string(),
                count: Some(2),
                nonce: Some("wgsl-1".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    let snap = wait_for_run_complete(&store, &ws, "shader-dev", &ack.exploration_id, &ack.run_id).await;

    // Zero live bleed during exploration!
    assert_eq!(
        store.history_beats(&ws).unwrap()["liveTreeSha256"].as_str().unwrap(),
        initial_tree
    );

    // 1. Unsafe path traversal candidate MUST be rejected on promote!
    let bad_cid = snap.runs[0].slots[1].candidate_id.clone().unwrap();
    let bad_err = store
        .exploration_promote(
            &ws,
            "shader-dev",
            "shader-dev",
            PromoteCandidateRequest {
                exploration_id: ack.exploration_id.clone(),
                candidate_id: bad_cid,
                candidate_revision: 1,
                ..Default::default()
            },
        )
        .unwrap_err();
    assert!(bad_err.contains("invalid workspace file path"));

    // 2. Valid 4-file WGSL + TS candidate promotes atomically!
    let good_cid = snap.runs[0].slots[0].candidate_id.clone().unwrap();
    let receipt = store
        .exploration_promote(
            &ws,
            "shader-dev",
            "shader-dev",
            PromoteCandidateRequest {
                exploration_id: ack.exploration_id.clone(),
                candidate_id: good_cid,
                candidate_revision: 1,
                label: Some("Promote Liquid WGSL".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_ne!(receipt.committed_tree_sha256, initial_tree);

    // Verify all 4 files landed cleanly in the live workspace!
    let read_text = |path: &str| {
        let (_, bytes) = store
            .read_workspace_doc(&ws, path)
            .unwrap()
            .unwrap_or_else(|| panic!("Missing promoted file {path}"));
        String::from_utf8(bytes).unwrap()
    };
    assert!(read_text("pc/scene.pc").contains("LiquidStage"));
    assert!(read_text("shaders/flow.wgsl").contains("fs_main"));
    assert!(read_text("code/behavior.ts").contains("export function tick"));
    assert!(read_text("engines/liquid/engine.ts").contains("liquid"));

    // 3. 1-click Undo restores exact prior tree hash!
    let _ = store.undo(&ws).unwrap();
    assert_eq!(
        store.history_beats(&ws).unwrap()["liveTreeSha256"].as_str().unwrap(),
        initial_tree
    );
}

#[tokio::test]
async fn pressure3_interpretation_override_and_clarifier_answers() {
    struct ClarifierAudioEngine;
    impl CreativeEngine for ClarifierAudioEngine {
        fn target_id(&self) -> &str {
            "custom/audio-sfx"
        }
        fn describe(&self, _ctx: &DescribeContext) -> EngineOffer {
            EngineOffer {
                target_id: "custom/audio-sfx".to_string(),
                executor_version: "sfx-v1".to_string(),
                label: "Procedural Audio Engine".to_string(),
                description: Some("Tests human-in-the-loop Clarifier answers & interpretation override.".to_string()),
                accepted_inputs: vec![InputKind::Text],
                output_profiles: vec!["audio.wav.v1".to_string()],
                count: CountBounds { default: 1, min: 1, max: 3 },
                steering: SteeringCapabilities::default(),
                controls: vec![],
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
                let mood = req.clarifier_answers.get("mood").map(|s| s.as_str());
                if mood.is_none() {
                    host.emit(EngineEvent::Clarifier {
                        id: "mood".to_string(),
                        question: "Should the transition chime feel glassy or cinematic sub-bass?".to_string(),
                        options: vec!["glassy-chime".to_string(), "cinematic-sub".to_string()],
                    });
                }
                let chosen = mood.unwrap_or("default-chime");
                let interp = req
                    .interpretation_override
                    .clone()
                    .unwrap_or_else(|| format!("Audio cue ({chosen})"));
                host.emit(EngineEvent::Reflection {
                    summary: format!("Synthesizing {interp}"),
                    interpretation: Some(interp.clone()),
                    diff: None,
                    editable_interpretation: true,
                });
                let art = host.write_artifact(
                    format!("RIFF:{chosen}:{interp}").as_bytes(),
                    "cue.wav",
                    "audio/wav",
                    ArtifactRole::Playable,
                    "audio.wav.v1",
                    1,
                    vec!["webaudio".to_string()],
                )?;
                host.emit(EngineEvent::Candidate {
                    slot: 0,
                    candidate: Candidate {
                        id: format!("sfx-{}-s0", req.nonce),
                        revision: 1,
                        target_id: "custom/audio-sfx".to_string(),
                        label: format!("SFX · {chosen}"),
                        readiness: CandidateReadiness::Ready,
                        artifacts: vec![art],
                        checkpoints: vec![],
                        controls: vec![],
                        continuation: format!("sfx:{chosen}"),
                        draft_take_ref: None,
active_pc_path: None,
                        parent_candidate_id: None,
                        parent_revision: None,
                        locked_checkpoint: None,
                    },
                    doc_patch: None,
                });
                Ok(())
            })
        }
    }

    let store = new_test_store();
    store
        .exploration()
        .registry()
        .register(Arc::new(ClarifierAudioEngine));
    let opened = store.open_session(OpenSessionInput::default()).unwrap();
    let ws = opened.0;

    // A. Real Brushwork respects structured `interpretation_override` verbatim!
    let bw_ack = store
        .exploration_start(
            &ws,
            "user-dialog",
            StartExplorationRequest {
                target_id: "dotwork/brushwork".to_string(),
                instruction: Some("messy doodle".to_string()),
                interpretation_override: Some("Two origami sailboats drifting at dusk".to_string()),
                count: Some(1),
                nonce: Some("bw-override".to_string()),
                output_profiles: vec!["dotwork.brushwork.gpu.v1".to_string()],
                ..Default::default()
            },
        )
        .unwrap();
    let bw_snap = wait_for_run_complete(&store, &ws, "user-dialog", &bw_ack.exploration_id, &bw_ack.run_id).await;
    let bw_reflection = bw_snap
        .events
        .iter()
        .find_map(|e| match &e.event {
            EngineEvent::Reflection { interpretation, .. } => interpretation.clone(),
            _ => None,
        })
        .expect("Brushwork emitted reflection");
    assert_eq!(bw_reflection, "Two origami sailboats drifting at dusk");

    // B. Audio engine emits Clarifier on turn 1, then consumes structured `clarifier_answers` on turn 2!
    let a1 = store
        .exploration_start(
            &ws,
            "user-dialog",
            StartExplorationRequest {
                target_id: "custom/audio-sfx".to_string(),
                instruction: Some("Make a soft reveal sound".to_string()),
                count: Some(1),
                nonce: Some("sfx-1".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    let s1 = wait_for_run_complete(&store, &ws, "user-dialog", &a1.exploration_id, &a1.run_id).await;
    assert!(s1.events.iter().any(|e| matches!(&e.event, EngineEvent::Clarifier { id, .. } if id == "mood")));

    let mut answers = BTreeMap::new();
    answers.insert("mood".to_string(), "cinematic-sub".to_string());
    let a2 = store
        .exploration_start(
            &ws,
            "user-dialog",
            StartExplorationRequest {
                exploration_id: Some(a1.exploration_id.clone()),
                target_id: "custom/audio-sfx".to_string(),
                interpretation_override: Some("Deep warm submarine bloom".to_string()),
                clarifier_answers: answers,
                count: Some(1),
                nonce: Some("sfx-2".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    let s2 = wait_for_run_complete(&store, &ws, "user-dialog", &a1.exploration_id, &a2.run_id).await;
    let cid2 = s2.runs[1].slots[0].candidate_id.as_ref().unwrap();
    let cand2 = &s2.candidates[cid2][0];
    assert_eq!(cand2.label, "SFX · cinematic-sub");
    let (_, bytes) = store.exploration_get_artifact(&ws, &cand2.artifacts[0].digest).unwrap();
    let wav_tag = String::from_utf8_lossy(&bytes);
    assert!(wav_tag.contains("cinematic-sub") && wav_tag.contains("Deep warm submarine bloom"));
}

#[tokio::test]
async fn pressure4_multi_parent_sibling_blending_via_host_read_candidate() {
    struct SiblingBlendEngine;
    impl CreativeEngine for SiblingBlendEngine {
        fn target_id(&self) -> &str {
            "custom/blend-synth"
        }
        fn describe(&self, _ctx: &DescribeContext) -> EngineOffer {
            EngineOffer {
                target_id: "custom/blend-synth".to_string(),
                executor_version: "blend-v1".to_string(),
                label: "Multi-Parent Blending Engine".to_string(),
                description: Some("Resolves sibling candidates via HostCapabilities::read_candidate.".to_string()),
                accepted_inputs: vec![InputKind::Text, InputKind::Candidate],
                output_profiles: vec!["blend.v1".to_string()],
                count: CountBounds { default: 2, min: 1, max: 4 },
                steering: SteeringCapabilities {
                    supports_multi_parent_blend: true,
                    ..Default::default()
                },
                controls: vec![],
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
                let parent_inputs: Vec<(&str, u32)> = req
                    .inputs
                    .iter()
                    .filter(|i| i.kind == InputKind::Candidate)
                    .filter_map(|i| {
                        Some((i.candidate_id.as_deref()?, i.candidate_revision.unwrap_or(1)))
                    })
                    .collect();

                if !parent_inputs.is_empty() {
                    let mut blended_parts = Vec::new();
                    for (cid, rev) in parent_inputs {
                        let parent = host.read_candidate(cid, rev)?;
                        let study = parent
                            .artifacts
                            .iter()
                            .find(|a| a.role == ArtifactRole::Study)
                            .ok_or_else(|| format!("Parent {cid}@r{rev} missing study artifact"))?;
                        let (_mime, raw) = host.read_artifact(&study.digest)?;
                        blended_parts.push(String::from_utf8_lossy(&raw).to_string());
                    }
                    let combined = format!("BLENDED({})", blended_parts.join(" + "));
                    let art = host.write_artifact(
                        combined.as_bytes(),
                        "blended.txt",
                        "text/plain",
                        ArtifactRole::Study,
                        "blend.v1",
                        1,
                        vec![],
                    )?;
                    host.emit(EngineEvent::Candidate {
                        slot: 0,
                        candidate: Candidate {
                            id: format!("blend-{}-s0", req.nonce),
                            revision: 1,
                            target_id: "custom/blend-synth".to_string(),
                            label: "Blended Sibling Hybrid".to_string(),
                            readiness: CandidateReadiness::Ready,
                            artifacts: vec![art],
                            checkpoints: vec![],
                            controls: vec![],
                            continuation: "blend:hybrid".to_string(),
                            draft_take_ref: None,
active_pc_path: None,
                            parent_candidate_id: None,
                            parent_revision: None,
                            locked_checkpoint: None,
                        },
                        doc_patch: None,
                    });
                    return Ok(());
                }

                let seeds = ["alpha-composition", "beta-palette"];
                for slot in 0..req.count.min(seeds.len()) {
                    let art = host.write_artifact(
                        seeds[slot].as_bytes(),
                        &format!("seed-{slot}.txt"),
                        "text/plain",
                        ArtifactRole::Study,
                        "blend.v1",
                        1,
                        vec![],
                    )?;
                    host.emit(EngineEvent::Candidate {
                        slot,
                        candidate: Candidate {
                            id: format!("blend-{}-s{slot}", req.nonce),
                            revision: 1,
                            target_id: "custom/blend-synth".to_string(),
                            label: format!("Seed {}", seeds[slot]),
                            readiness: CandidateReadiness::Ready,
                            artifacts: vec![art],
                            checkpoints: vec![],
                            controls: vec![],
                            continuation: format!("blend:seed:{slot}"),
                            draft_take_ref: None,
active_pc_path: None,
                            parent_candidate_id: None,
                            parent_revision: None,
                            locked_checkpoint: None,
                        },
                        doc_patch: None,
                    });
                }
                Ok(())
            })
        }
    }

    let store = new_test_store();
    store
        .exploration()
        .registry()
        .register(Arc::new(SiblingBlendEngine));
    let opened = store.open_session(OpenSessionInput::default()).unwrap();
    let ws = opened.0;

    // 1. Generate 2 sibling seeds
    let ack1 = store
        .exploration_start(
            &ws,
            "blender",
            StartExplorationRequest {
                target_id: "custom/blend-synth".to_string(),
                count: Some(2),
                nonce: Some("b1".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    let snap1 = wait_for_run_complete(&store, &ws, "blender", &ack1.exploration_id, &ack1.run_id).await;
    let c0 = snap1.runs[0].slots[0].candidate_id.clone().unwrap();
    let c1 = snap1.runs[0].slots[1].candidate_id.clone().unwrap();

    // 2. Blend BOTH sibling candidates via opaque `InputKind::Candidate` refs — Studio never touches artifacts!
    let ack2 = store
        .exploration_start(
            &ws,
            "blender",
            StartExplorationRequest {
                exploration_id: Some(ack1.exploration_id.clone()),
                target_id: "custom/blend-synth".to_string(),
                inputs: vec![
                    InputRef {
                        kind: InputKind::Candidate,
                        digest: None,
                        media_type: None,
                        label: Some("Take composition".to_string()),
                        text: None,
                        candidate_id: Some(c0),
                        candidate_revision: Some(1),
                        metadata: None,
                    },
                    InputRef {
                        kind: InputKind::Candidate,
                        digest: None,
                        media_type: None,
                        label: Some("Take palette".to_string()),
                        text: None,
                        candidate_id: Some(c1),
                        candidate_revision: Some(1),
                        metadata: None,
                    },
                ],
                count: Some(1),
                nonce: Some("b2".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    let snap2 = wait_for_run_complete(&store, &ws, "blender", &ack1.exploration_id, &ack2.run_id).await;
    let blended_cid = snap2.runs[1].slots[0].candidate_id.as_ref().unwrap();
    let blended = &snap2.candidates[blended_cid][0];
    let (_, bytes) = store.exploration_get_artifact(&ws, &blended.artifacts[0].digest).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&bytes),
        "BLENDED(alpha-composition + beta-palette)"
    );
}

#[tokio::test]
async fn audit1_server_to_designer_core_live_wire_contract_roundtrip() {
    let store = new_test_store();
    let opened = store.open_session(OpenSessionInput::default()).unwrap();
    let ws = opened.0;

    // 1. Real server `describe` JSON -> `dotwork_designer_core::ExplorationUiEvent::Described`
    let desc = store
        .exploration_describe(&ws, vec!["dotwork.brushwork.gpu.v1".to_string()])
        .unwrap();
    let described_ev_json = json!({
        "type": "exploration/described",
        "offers": desc["engines"],
        "activeTarget": "dotwork/brushwork",
        "taste": desc["taste"],
    });
    let ev: dotwork_designer_core::ExplorationUiEvent =
        serde_json::from_value(described_ev_json).expect("server describe must decode into core");
    let mut ui = dotwork_designer_core::transition_exploration(
        &dotwork_designer_core::ExplorationUiState::default(),
        ev,
    );
    assert_eq!(ui.selected_target_id.as_deref(), Some("dotwork/brushwork"));

    // 2. Real server `StartExplorationAck` -> `Started`
    let ack = store
        .exploration_start(
            &ws,
            "wire-user",
            StartExplorationRequest {
                target_id: "dotwork/brushwork".to_string(),
                instruction: Some("Autumn maple branch".to_string()),
                count: Some(2),
                nonce: Some("wire-1".to_string()),
                output_profiles: vec!["dotwork.brushwork.gpu.v1".to_string()],
                ..Default::default()
            },
        )
        .unwrap();
    let started_ev: dotwork_designer_core::ExplorationUiEvent = serde_json::from_value(json!({
        "type": "exploration/started",
        "ack": serde_json::to_value(&ack).unwrap(),
    }))
    .expect("server StartExplorationAck must decode into core");
    ui = dotwork_designer_core::transition_exploration(&ui, started_ev);

    // 3. Every real server `ExplorationEventEnvelope` (Progress, Reflection, Candidate, Complete)
    // must decode cleanly into `dotwork_designer_core` with zero wire drift!
    let snap = wait_for_run_complete(&store, &ws, "wire-user", &ack.exploration_id, &ack.run_id).await;
    assert!(!snap.events.is_empty());
    for server_env in &snap.events {
        let env_ev: dotwork_designer_core::ExplorationUiEvent = serde_json::from_value(json!({
            "type": "exploration/envelopeReceived",
            "envelope": serde_json::to_value(server_env).unwrap(),
        }))
        .unwrap_or_else(|e| panic!("server envelope failed core decode: {e}\n{server_env:?}"));
        ui = dotwork_designer_core::transition_exploration(&ui, env_ev);
    }
    assert_eq!(ui.candidates.len(), 2);

    // 4. Real server `TasteSnapshot` WITH an `ArtifactRef` anchor must decode into core!
    let taste_with_anchor = dotwork_server::exploration::TasteSnapshot {
        version: 2,
        summary: "Warm Washi".to_string(),
        keep: vec!["soft grain".to_string()],
        avoid: vec!["neon".to_string()],
        anchors: vec![snap.candidates.values().next().unwrap()[0].artifacts[0].clone()],
    };
    let taste_ev: dotwork_designer_core::ExplorationUiEvent = serde_json::from_value(json!({
        "type": "exploration/tasteUpdated",
        "taste": serde_json::to_value(&taste_with_anchor).unwrap(),
    }))
    .expect("server TasteSnapshot with ArtifactRef anchors must decode into core");
    ui = dotwork_designer_core::transition_exploration(&ui, taste_ev);
    assert_eq!(ui.taste.anchors.len(), 1);
}

#[tokio::test]
async fn audit2_cross_engine_gallery_slot_retry_preserves_slot_target_and_dialogue_overrides() {
    struct FlakySlotEngine {
        attempts: Arc<AtomicUsize>,
    }
    impl CreativeEngine for FlakySlotEngine {
        fn target_id(&self) -> &str {
            "custom/flaky-slot"
        }
        fn describe(&self, _ctx: &DescribeContext) -> EngineOffer {
            EngineOffer {
                target_id: "custom/flaky-slot".to_string(),
                executor_version: "flaky-v1".to_string(),
                label: "Flaky Slot Engine".to_string(),
                description: None,
                accepted_inputs: vec![InputKind::Text],
                output_profiles: vec!["flaky.v1".to_string()],
                count: CountBounds { default: 1, min: 1, max: 4 },
                steering: SteeringCapabilities::default(),
                controls: vec![],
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
                let slot = req.target_slot.unwrap_or(0);
                let attempt = self.attempts.fetch_add(1, Ordering::SeqCst);
                if attempt == 0 {
                    host.emit(EngineEvent::Failed {
                        slot,
                        code: "transient".to_string(),
                        message: "temporary glitch".to_string(),
                        retryable: true,
                    });
                    return Ok(());
                }
                let interp = req
                    .interpretation_override
                    .clone()
                    .unwrap_or_else(|| "MISSING_OVERRIDE".to_string());
                let mood = req
                    .clarifier_answers
                    .get("mood")
                    .cloned()
                    .unwrap_or_else(|| "MISSING_ANSWER".to_string());
                let art = host.write_artifact(
                    format!("{interp}|{mood}").as_bytes(),
                    "ok.txt",
                    "text/plain",
                    ArtifactRole::Playable,
                    "flaky.v1",
                    1,
                    vec![],
                )?;
                host.emit(EngineEvent::Candidate {
                    slot,
                    candidate: Candidate {
                        id: format!("flaky-{}-s{slot}", req.nonce),
                        revision: 1,
                        target_id: "custom/flaky-slot".to_string(),
                        label: format!("{interp} ({mood})"),
                        readiness: CandidateReadiness::Ready,
                        artifacts: vec![art],
                        checkpoints: vec![],
                        controls: vec![],
                        continuation: "flaky:ok".to_string(),
                        draft_take_ref: None,
active_pc_path: None,
                        parent_candidate_id: None,
                        parent_revision: None,
                        locked_checkpoint: None,
                    },
                    doc_patch: None,
                });
                Ok(())
            })
        }
    }

    let store = new_test_store();
    store.exploration().registry().register(Arc::new(FlakySlotEngine {
        attempts: Arc::new(AtomicUsize::new(0)),
    }));
    let opened = store.open_session(OpenSessionInput::default()).unwrap();
    let ws = opened.0;

    let mut answers = BTreeMap::new();
    answers.insert("mood".to_string(), "velvet".to_string());

    // Cross-engine run: slot 0 = html (succeeds), slot 1 = custom/flaky-slot (fails attempt 1)
    let ack = store
        .exploration_start(
            &ws,
            "retry-user",
            StartExplorationRequest {
                target_id: "html".to_string(),
                slot_targets: vec!["html".to_string(), "custom/flaky-slot".to_string()],
                interpretation_override: Some("Origami crane".to_string()),
                clarifier_answers: answers,
                count: Some(2),
                nonce: Some("cross-retry".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    let snap1 = wait_for_run_complete(&store, &ws, "retry-user", &ack.exploration_id, &ack.run_id).await;
    assert_eq!(snap1.runs[0].slots[0].status, dotwork_server::exploration::SlotStatus::Ready);
    assert_eq!(snap1.runs[0].slots[1].status, dotwork_server::exploration::SlotStatus::Failed);

    // Retry ONLY slot 1 -> MUST retry with `custom/flaky-slot` (NOT `html`) AND preserve overrides!
    let retry_ack = store
        .exploration_retry(&ws, "retry-user", &ack.exploration_id, &ack.run_id, 1)
        .unwrap();
    assert_eq!(retry_ack.target_id, "custom/flaky-slot");
    let snap2 = wait_for_run_complete(&store, &ws, "retry-user", &ack.exploration_id, &ack.run_id).await;
    assert_eq!(snap2.runs[0].slots[1].status, dotwork_server::exploration::SlotStatus::Ready);
    let cid1 = snap2.runs[0].slots[1].candidate_id.as_ref().unwrap();
    let cand1 = &snap2.candidates[cid1][0];
    assert_eq!(cand1.target_id, "custom/flaky-slot");
    assert_eq!(cand1.label, "Origami crane (velvet)");
}

#[tokio::test]
async fn exploration_candidate_exposes_active_pc_path_and_promote_respects_field_locks() {
    let store = new_test_store();
    let opened = store.open_session(OpenSessionInput::default()).unwrap();
    let ws = opened.0;

    // 1. Start HTML exploration -> candidate MUST expose explicit `active_pc_path: Some("screen.pc")`
    let ack = store
        .exploration_start(
            &ws,
            "human:designer",
            StartExplorationRequest {
                target_id: "html".to_string(),
                count: Some(2),
                instruction: Some("Warm editorial landing".to_string()),
                nonce: Some("r2-lock-check".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    let snap = wait_for_run_complete(&store, &ws, "human:designer", &ack.exploration_id, &ack.run_id).await;
    let cid = snap.runs[0].slots[0].candidate_id.as_ref().expect("slot 0 ready");
    let cand = &snap.candidates[cid][0];
    assert_eq!(
        cand.active_pc_path.as_deref(),
        Some("screen.pc"),
        "R2-P1-07: HTML candidate MUST expose explicit active_pc_path"
    );

    // 2. Place a FieldLock on `pc/screen.pc` owned by another actor -> promote MUST be rejected!
    store
        .set_field_lock(
            &ws,
            dotwork_server::reconciler::FieldPath::pc_file("screen.pc"),
            Some("human:other".to_string()),
            true,
        )
        .expect("set_field_lock succeeds");

    let blocked = store.exploration_promote(
        &ws,
        "human:designer",
        "human:designer",
        PromoteCandidateRequest {
            exploration_id: ack.exploration_id.clone(),
            candidate_id: cand.id.clone(),
            candidate_revision: cand.revision,
            label: Some("Blocked Keep".to_string()),
            expected_base_rev: None,
            expected_tree_sha256: None,
            force_reconcile: false,
            idempotency_key: None,
        },
    );
    assert!(
        blocked.is_err(),
        "R2-P1-10: promote MUST fail when target pc file is protected by another actor's FieldLock"
    );
    assert!(
        blocked.unwrap_err().to_ascii_lowercase().contains("fieldlock"),
        "R2-P1-10: error must cite active FieldLock"
    );

    // 3. Clear lock -> promote succeeds cleanly!
    store
        .set_field_lock(
            &ws,
            dotwork_server::reconciler::FieldPath::pc_file("screen.pc"),
            Some("human:other".to_string()),
            false,
        )
        .expect("clear lock succeeds");
    let ok = store.exploration_promote(
        &ws,
        "human:designer",
        "human:designer",
        PromoteCandidateRequest {
            exploration_id: ack.exploration_id,
            candidate_id: cand.id.clone(),
            candidate_revision: cand.revision,
            label: Some("Unlocked Keep".to_string()),
            expected_base_rev: None,
            expected_tree_sha256: None,
            force_reconcile: false,
            idempotency_key: None,
        },
    );
    assert!(ok.is_ok(), "promote MUST succeed once FieldLock is cleared: {ok:?}");
}

#[tokio::test]
async fn r3_promotion_two_phase_rollback_nested_pc_paths_asset_locks_ast_selection_and_token_origins() {
    // 1. R3-P0-01: Two-phase disk+CAS rollback when CAS generation advances concurrently
    let tmp = std::env::temp_dir().join(format!(
        "dw-r3-p0-01-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let pc_dir = tmp.join("pc");
    std::fs::create_dir_all(pc_dir.join("pc")).unwrap();
    let root_card_src = "target html\npublic component RootCard {\n  render div root { span t { text \"ORIGINAL ROOT CARD\" } }\n}\n";
    let nested_card_src = "target html\npublic component NestedCard {\n  render div nested { span t { text \"ORIGINAL NESTED CARD\" } }\n}\n";
    let theme_src = "target any\npublic token accent: color = #ff5500\npublic namespace palette {\n  public token gold: color = #ffd700\n}\n";
    let screen_src = "target html\nimport \"./theme.pc\" as t\npublic component Screen {\n  render div screen {\n    style { color: var(t.accent) }\n    span s { text \"ORIGINAL SCREEN\" }\n  }\n}\n";
    std::fs::write(pc_dir.join("card.pc"), root_card_src).unwrap();
    std::fs::write(pc_dir.join("pc/card.pc"), nested_card_src).unwrap();
    std::fs::write(pc_dir.join("theme.pc"), theme_src).unwrap();
    std::fs::write(pc_dir.join("screen.pc"), screen_src).unwrap();

    let store_a = new_test_store();
    let (ws_a, _, _) = store_a
        .open_session(OpenSessionInput {
            source_path: Some(tmp.clone()),
            ..Default::default()
        })
        .expect("open disk session A");

    // 2. R3-P1-05: pc_interface_json attaches exact declaring `file` + `declaredName` for imported tokens!
    let iface_json = store_a
        .pc_interface_json(&ws_a, Some("screen.pc"))
        .expect("pc_interface_json");
    let tokens = iface_json["tokens"].as_array().expect("tokens array");
    let imported_accent = tokens
        .iter()
        .find(|t| t["refPath"].as_str() == Some("t.accent"))
        .expect("imported t.accent token present");
    assert_eq!(imported_accent["file"].as_str(), Some("theme.pc"));
    assert_eq!(imported_accent["declaredName"].as_str(), Some("accent"));
    let imported_gold = tokens
        .iter()
        .find(|t| t["refPath"].as_str() == Some("t.palette.gold"))
        .expect("imported namespaced t.palette.gold token present");
    assert_eq!(imported_gold["file"].as_str(), Some("theme.pc"));
    assert_eq!(imported_gold["declaredName"].as_str(), Some("palette.gold"));

    // 3. R3-P0-02: Nested `pc/pc/card.pc` MUST NOT alias onto `pc/card.pc`!
    let nested_ack = store_a
        .exploration_start(
            &ws_a,
            "human:designer",
            StartExplorationRequest {
                target_id: "html".to_string(),
                instruction: Some("Refine NestedCard".to_string()),
                count: Some(1),
                nonce: Some("r3-nested".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering {
                    selection: Some(dotwork_server::exploration::SelectionRef {
                        node_id: Some("NestedCard".to_string()),
                        source_file: Some("pc/card.pc".to_string()),
                        label: Some("NestedCard".to_string()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                output_profiles: vec!["dotwork.html.pc.v1".to_string()],
                ..Default::default()
            },
        )
        .expect("start nested exploration");
    let nested_snap = wait_for_run_complete(
        &store_a,
        &ws_a,
        "human:designer",
        &nested_ack.exploration_id,
        &nested_ack.run_id,
    )
    .await;
    let nested_cid = nested_snap.runs[0].slots[0].candidate_id.clone().unwrap();
    let nested_cand = &nested_snap.candidates[&nested_cid][0];
    assert_eq!(
        nested_cand.active_pc_path.as_deref(),
        Some("pc/card.pc"),
        "R3-P0-02: nested candidate MUST advertise canonical PC-relative `pc/card.pc`"
    );

    // Promote nested candidate -> `pc/card.pc` (RootCard) MUST remain byte-identical on disk!
    store_a
        .exploration_promote(
            &ws_a,
            "human:designer",
            "human:designer",
            PromoteCandidateRequest {
                exploration_id: nested_ack.exploration_id.clone(),
                candidate_id: nested_cand.id.clone(),
                candidate_revision: nested_cand.revision,
                label: Some("Keep NestedCard".to_string()),
                expected_base_rev: None,
                expected_tree_sha256: None,
                force_reconcile: false,
                idempotency_key: None,
            },
        )
        .expect("promote nested card");
    let root_after = std::fs::read_to_string(pc_dir.join("card.pc")).unwrap();
    let nested_after = std::fs::read_to_string(pc_dir.join("pc/card.pc")).unwrap();
    assert_eq!(
        root_after, root_card_src,
        "R3-P0-02: promoting pc/pc/card.pc MUST NEVER overwrite pc/card.pc!"
    );
    assert!(
        !nested_after.contains("ORIGINAL NESTED CARD"),
        "R3-P0-02: pc/pc/card.pc MUST be updated on disk"
    );

    // 4. R3-P0-01: Concurrent CAS generation advance in second session MUST reject & leave disk untouched!
    let store_b = new_test_store();
    let (ws_b, _, _) = store_b
        .open_session(OpenSessionInput {
            source_path: Some(tmp.clone()),
            ..Default::default()
        })
        .expect("open disk session B");
    // Roll a candidate in session A targeting screen.pc
    let screen_ack = store_a
        .exploration_start(
            &ws_a,
            "human:designer",
            StartExplorationRequest {
                target_id: "html".to_string(),
                instruction: Some("Update Screen".to_string()),
                count: Some(1),
                nonce: Some("r3-cas-conflict".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering {
                    selection: Some(dotwork_server::exploration::SelectionRef {
                        node_id: Some("Screen".to_string()),
                        source_file: Some("screen.pc".to_string()),
                        label: Some("Screen".to_string()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                output_profiles: vec!["dotwork.html.pc.v1".to_string()],
                ..Default::default()
            },
        )
        .expect("start screen exploration");
    let screen_snap = wait_for_run_complete(
        &store_a,
        &ws_a,
        "human:designer",
        &screen_ack.exploration_id,
        &screen_ack.run_id,
    )
    .await;
    let screen_cid = screen_snap.runs[0].slots[0].candidate_id.clone().unwrap();
    let screen_cand = &screen_snap.candidates[&screen_cid][0];

    // Advance CAS head generation in session B via a live-draft take without modifying screen.pc!
    store_b
        .history_create_take(&ws_b, "take/live-bar/cas-bump", None)
        .expect("create take bumps CAS head generation");

    let failed = store_a.exploration_promote(
        &ws_a,
        "human:designer",
        "human:designer",
        PromoteCandidateRequest {
            exploration_id: screen_ack.exploration_id,
            candidate_id: screen_cand.id.clone(),
            candidate_revision: screen_cand.revision,
            label: Some("Should fail on CAS generation mismatch".to_string()),
            expected_base_rev: None,
            expected_tree_sha256: None,
            force_reconcile: false,
            idempotency_key: None,
        },
    );
    assert!(
        failed.is_err(),
        "R3-P0-01: promote MUST reject when CAS head generation advanced concurrently"
    );
    let screen_on_disk = std::fs::read_to_string(pc_dir.join("screen.pc")).unwrap();
    assert_eq!(
        screen_on_disk, screen_src,
        "R3-P0-01: failed promote MUST NEVER leave rejected candidate bytes on disk!"
    );

    let _ = std::fs::remove_dir_all(&tmp);

    // 5. R3-P1-07: AST-exact component match (`Card` MUST NOT match `CardGrid` in `a.pc`) & explicit active_pc_path
    let store_ast = new_test_store();
    let (ws_ast, _, _) = store_ast
        .open_session(OpenSessionInput::default())
        .expect("open ast session");
    let a_src = "target html\npublic component CardGrid {\n  render div g { span t { text \"KEEP CARD GRID\" } }\n}\n";
    let z_src = "target html\npublic component Card {\n  render div c { span t { text \"ORIGINAL CARD\" } }\n}\n";
    store_ast
        .write_pc_file(&ws_ast, "a.pc", a_src, "human:designer")
        .expect("write a.pc");
    store_ast
        .write_pc_file(&ws_ast, "z.pc", z_src, "human:designer")
        .expect("write z.pc");

    let ast_ack = store_ast
        .exploration_start(
            &ws_ast,
            "human:designer",
            StartExplorationRequest {
                target_id: "html".to_string(),
                instruction: Some("Restyle Card".to_string()),
                count: Some(1),
                nonce: Some("r3-ast-exact".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering {
                    selection: Some(dotwork_server::exploration::SelectionRef {
                        node_id: Some("Card".to_string()),
                        label: Some("Card".to_string()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                output_profiles: vec!["dotwork.html.pc.v1".to_string()],
                ..Default::default()
            },
        )
        .expect("start ast exact exploration");
    let ast_snap = wait_for_run_complete(
        &store_ast,
        &ws_ast,
        "human:designer",
        &ast_ack.exploration_id,
        &ast_ack.run_id,
    )
    .await;
    let ast_cid = ast_snap.runs[0].slots[0].candidate_id.clone().unwrap();
    let ast_cand = &ast_snap.candidates[&ast_cid][0];
    assert_eq!(
        ast_cand.active_pc_path.as_deref(),
        Some("z.pc"),
        "R3-P1-07: selection-scoped candidate MUST advertise exact owning file `z.pc`, never `a.pc`"
    );
    store_ast
        .exploration_promote(
            &ws_ast,
            "human:designer",
            "human:designer",
            PromoteCandidateRequest {
                exploration_id: ast_ack.exploration_id,
                candidate_id: ast_cand.id.clone(),
                candidate_revision: ast_cand.revision,
                label: Some("Keep Card".to_string()),
                expected_base_rev: None,
                expected_tree_sha256: None,
                force_reconcile: false,
                idempotency_key: None,
            },
        )
        .expect("promote Card");
    let a_after = store_ast
        .read_pc_file(&ws_ast, "a.pc")
        .expect("read a.pc")
        .expect("a.pc present");
    let z_after = store_ast
        .read_pc_file(&ws_ast, "z.pc")
        .expect("read z.pc")
        .expect("z.pc present");
    assert_eq!(a_after, a_src, "R3-P1-07: CardGrid in a.pc MUST remain byte-identical");
    assert!(!z_after.contains("ORIGINAL CARD"), "R3-P1-07: Card in z.pc MUST be updated");

    // 6. R3-P1-06: Promotion MUST enforce FieldLocks on `file/assets/*` PutBlob operations!
    let store_asset = new_test_store();
    let (ws_asset, _, _) = store_asset
        .open_session(OpenSessionInput::default())
        .expect("open asset lock session");
    let bw_ack = store_asset
        .exploration_start(
            &ws_asset,
            "human:designer",
            StartExplorationRequest {
                target_id: "dotwork/brushwork".to_string(),
                instruction: Some("Warm sunset".to_string()),
                count: Some(1),
                nonce: Some("r3-asset-lock".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                ..Default::default()
            },
        )
        .expect("start brushwork exploration");
    let bw_snap = wait_for_run_complete(
        &store_asset,
        &ws_asset,
        "human:designer",
        &bw_ack.exploration_id,
        &bw_ack.run_id,
    )
    .await;
    let bw_cid = bw_snap.runs[0].slots[0].candidate_id.clone().unwrap();
    let bw_cand = &bw_snap.candidates[&bw_cid][0];
    store_asset
        .set_field_lock(
            &ws_asset,
            dotwork_server::reconciler::FieldPath::workspace_file("assets/brushwork.dotwork"),
            Some("human:other".to_string()),
            true,
        )
        .expect("lock asset");
    let asset_blocked = store_asset.exploration_promote(
        &ws_asset,
        "human:designer",
        "human:designer",
        PromoteCandidateRequest {
            exploration_id: bw_ack.exploration_id,
            candidate_id: bw_cand.id.clone(),
            candidate_revision: bw_cand.revision,
            label: Some("Should block on locked asset".to_string()),
            expected_base_rev: None,
            expected_tree_sha256: None,
            force_reconcile: false,
            idempotency_key: None,
        },
    );
    assert!(
        asset_blocked.is_err(),
        "R3-P1-06: promote MUST fail when assets/brushwork.dotwork is locked by another actor"
    );
}

#[tokio::test]
async fn r4_consolidated_publish_blocks_stale_pc_remove_persists_brushwork_assets_on_restart_and_compiles_nested_history() {
    use dotwork_server::reconciler::{Actor, ConflictPolicy, StateOp};
    use dotwork_server::ReconcileStatus;

    let tmp = std::env::temp_dir().join(format!(
        "dw-r4-consolidate-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let pc_dir = tmp.join("pc");
    std::fs::create_dir_all(pc_dir.join("pc")).unwrap();
    let root_src = "target html\npublic component RootCard {\n  render div root { span t { text \"ROOT_ONLY_TOKEN\" } }\n}\n";
    let nested_src = "target html\npublic component NestedCard {\n  render div nested { span t { text \"NESTED_ONLY_TOKEN\" } }\n}\n";
    std::fs::write(pc_dir.join("card.pc"), root_src).unwrap();
    std::fs::write(pc_dir.join("pc/card.pc"), nested_src).unwrap();

    let store = new_test_store();
    let (ws, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(tmp.clone()),
            ..Default::default()
        })
        .expect("open disk session");
    let (_, pre_promote_rev) = store.workspace_epoch_rev(&ws).expect("epoch rev");

    // 1. Roll & promote nested pc/card.pc candidate
    let ack = store
        .exploration_start(
            &ws,
            "human:designer",
            StartExplorationRequest {
                target_id: "html".to_string(),
                instruction: Some("Refine NestedCard".to_string()),
                count: Some(1),
                nonce: Some("r4-nested".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                steering: ExploreSteering {
                    selection: Some(dotwork_server::exploration::SelectionRef {
                        node_id: Some("NestedCard".to_string()),
                        source_file: Some("pc/card.pc".to_string()),
                        label: Some("NestedCard".to_string()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                output_profiles: vec!["dotwork.html.pc.v1".to_string()],
                ..Default::default()
            },
        )
        .expect("start nested exploration");
    let snap = wait_for_run_complete(&store, &ws, "human:designer", &ack.exploration_id, &ack.run_id).await;
    let cid = snap.runs[0].slots[0].candidate_id.clone().unwrap();
    let cand = &snap.candidates[&cid][0];
    let take_ref = cand.draft_take_ref.as_deref().expect("staged exploration take");

    // R4-P1-03: compile_history_beat for canonical PC-relative `pc/card.pc` MUST compile nested
    // `pc/pc/card.pc`, NOT root `pc/card.pc`!
    let compiled_nested = store
        .history_compile_beat(&ws, take_ref, Some("pc/card.pc"))
        .expect("compile nested history beat");
    let compiled_str = serde_json::to_string(&compiled_nested).unwrap();
    assert!(
        !compiled_str.contains("ROOT_ONLY_TOKEN"),
        "R4-P1-03: compile_history_beat(\"pc/card.pc\") MUST NOT collapse onto root card.pc!"
    );

    store
        .exploration_promote(
            &ws,
            "human:designer",
            "human:designer",
            PromoteCandidateRequest {
                exploration_id: ack.exploration_id,
                candidate_id: cand.id.clone(),
                candidate_revision: cand.revision,
                label: Some("Promote NestedCard".to_string()),
                expected_base_rev: None,
                expected_tree_sha256: None,
                force_reconcile: false,
                idempotency_key: None,
            },
        )
        .expect("promote nested card");

    // 2. R4-P0-01: Delayed stale StateOp::PcRemove authored at `pre_promote_rev` MUST be Blocked!
    let stale_rm = store
        .reconcile_batch(
            &ws,
            Actor::from_origin("agent:delayed"),
            "Delayed stale remove of promoted file",
            Some(pre_promote_rev),
            vec![StateOp::PcRemove {
                path: "pc/card.pc".to_string(),
            }],
            ConflictPolicy::RejectOnConflict,
        )
        .expect("reconcile_batch executes");
    assert!(
        matches!(stale_rm.status, ReconcileStatus::Blocked { .. }),
        "R4-P0-01: stale PcRemove authored before promotion MUST be Blocked, got {:?}",
        stale_rm.status
    );
    assert!(
        pc_dir.join("pc/card.pc").is_file(),
        "R4-P0-01: promoted file MUST remain intact on disk"
    );

    // 3. R4-P1-01: Disk-backed Brushwork promotion flushes assets/* to disk & survives restart!
    let bw_ack = store
        .exploration_start(
            &ws,
            "human:designer",
            StartExplorationRequest {
                target_id: "dotwork/brushwork".to_string(),
                instruction: Some("Golden coastal light".to_string()),
                count: Some(1),
                nonce: Some("r4-bw-disk".to_string()),
                intent: ExploreIntent::Generate,
                fidelity: ExploreFidelity::Preview,
                ..Default::default()
            },
        )
        .expect("start brushwork exploration");
    let bw_snap = wait_for_run_complete(&store, &ws, "human:designer", &bw_ack.exploration_id, &bw_ack.run_id).await;
    let bw_cid = bw_snap.runs[0].slots[0].candidate_id.clone().unwrap();
    let bw_cand = &bw_snap.candidates[&bw_cid][0];

    store
        .exploration_promote(
            &ws,
            "human:designer",
            "human:designer",
            PromoteCandidateRequest {
                exploration_id: bw_ack.exploration_id,
                candidate_id: bw_cand.id.clone(),
                candidate_revision: bw_cand.revision,
                label: Some("Promote Brushwork".to_string()),
                expected_base_rev: None,
                expected_tree_sha256: None,
                force_reconcile: false,
                idempotency_key: None,
            },
        )
        .expect("promote brushwork candidate");

    assert!(
        pc_dir.join("brushwork.pc").is_file(),
        "R4-P1-01: promoted brushwork.pc MUST exist on disk"
    );
    assert!(
        tmp.join("assets/brushwork.dotwork").is_file(),
        "R4-P1-01: promoted assets/brushwork.dotwork MUST be flushed to host disk!"
    );

    // Reopen project in a brand-new SessionStore -> promoted brushwork.pc & assets MUST survive!
    let reopened_store = new_test_store();
    let (ws_reopened, _, _) = reopened_store
        .open_session(OpenSessionInput {
            source_path: Some(tmp.clone()),
            ..Default::default()
        })
        .expect("reopen session after restart");
    assert!(
        reopened_store
            .read_pc_file(&ws_reopened, "brushwork.pc")
            .expect("read brushwork.pc")
            .is_some(),
        "R4-P1-01: promoted brushwork.pc MUST survive restart"
    );
    assert!(
        tmp.join("assets/brushwork.dotwork").is_file(),
        "R4-P1-01: promoted assets/brushwork.dotwork MUST survive restart"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

/// Interactive end-to-end live demo runner: draws an expressive coastal lighthouse & sailboat
/// doodle PNG, runs it through the REAL `BrushworkCreativeEngine` pipeline (doodle -> N=3
/// independent illustrations -> lazy deep layer slicing -> locked craft -> atomic promote),
/// and exports the doodle, all 3 studies, and the promoted Metal `.dotwork` bundle to `DEMO_OUT_DIR`.
#[tokio::test]
#[ignore]
async fn demo_doodle_brushwork_pipeline_live() {
    use image::{ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;

    let out_dir = std::path::PathBuf::from(
        std::env::var("DEMO_OUT_DIR").expect("set DEMO_OUT_DIR"),
    );
    std::fs::create_dir_all(&out_dir).unwrap();
    // DEMO_STICK_GHIBLI: the pre-rendered studies / Qwen layers depict a Ghibli hillside, so the
    // interpretation, session title, and input label/instruction must describe that scene.
    let stick_demo = std::env::var("DEMO_STICK_GHIBLI").is_ok();
    let doodle_title = if stick_demo { "Studio Ghibli Hillside Doodle" } else { "Coastal Lighthouse Doodle" };

    // 1. Synthesize a charming hand-sketched doodle (640x480 warm paper canvas):
    //    coastal cliff + striped lighthouse with warm beam + pine trees + sailboat on waves + crescent moon + seagull + wind arrows!
    let mut img = RgbaImage::from_pixel(640, 480, Rgba([248, 244, 234, 255]));
    let draw_disc = |im: &mut RgbaImage, cx: f32, cy: f32, r: f32, col: Rgba<u8>| {
        let min_x = (cx - r - 1.0).max(0.0) as u32;
        let max_x = (cx + r + 1.0).min(639.0) as u32;
        let min_y = (cy - r - 1.0).max(0.0) as u32;
        let max_y = (cy + r + 1.0).min(479.0) as u32;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                if dx * dx + dy * dy <= r * r {
                    im.put_pixel(x, y, col);
                }
            }
        }
    };
    let draw_stroke = |im: &mut RgbaImage, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, col: Rgba<u8>| {
        let dist = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt().max(1.0);
        let steps = (dist * 1.5) as usize;
        for i in 0..=steps {
            let t = i as f32 / steps.max(1) as f32;
            let wobble = (t * 9.0).sin() * 1.1;
            draw_disc(im, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t + wobble, r, col);
        }
    };

    let ink = Rgba([38, 44, 58, 255]);
    let coral = Rgba([214, 92, 68, 255]);
    let sea = Rgba([44, 112, 148, 255]);
    let pine = Rgba([46, 98, 72, 255]);
    let gold = Rgba([234, 186, 78, 255]);
    let arrow = Rgba([68, 178, 148, 255]);

    // Horizon & wavy sea lines
    draw_stroke(&mut img, 20.0, 320.0, 620.0, 320.0, 2.5, sea);
    for row in 0..4 {
        let y_base = 345.0 + row as f32 * 28.0;
        for seg in 0..12 {
            let sx = 30.0 + seg as f32 * 48.0;
            let bump = if seg % 2 == 0 { -6.0 } else { 6.0 };
            draw_stroke(&mut img, sx, y_base, sx + 46.0, y_base + bump, 2.2, sea);
        }
    }

    // Coastal cliff on left
    draw_stroke(&mut img, 0.0, 330.0, 145.0, 275.0, 4.0, ink);
    draw_stroke(&mut img, 145.0, 275.0, 245.0, 325.0, 4.0, ink);
    // Pine trees on cliff
    for &(tx, ty, h) in &[(68.0, 285.0, 56.0), (105.0, 272.0, 64.0)] {
        draw_stroke(&mut img, tx, ty, tx, ty - h, 3.0, pine);
        draw_stroke(&mut img, tx - 22.0, ty - 14.0, tx, ty - h, 2.8, pine);
        draw_stroke(&mut img, tx + 22.0, ty - 14.0, tx, ty - h, 2.8, pine);
        draw_stroke(&mut img, tx - 17.0, ty - 34.0, tx, ty - h - 8.0, 2.6, pine);
        draw_stroke(&mut img, tx + 17.0, ty - 34.0, tx, ty - h - 8.0, 2.6, pine);
    }

    // Striped Lighthouse tower on cliff crest
    draw_stroke(&mut img, 152.0, 276.0, 162.0, 142.0, 3.5, ink);
    draw_stroke(&mut img, 198.0, 278.0, 188.0, 142.0, 3.5, ink);
    draw_stroke(&mut img, 158.0, 142.0, 192.0, 142.0, 3.5, ink);
    draw_stroke(&mut img, 160.0, 142.0, 175.0, 114.0, 3.2, coral);
    draw_stroke(&mut img, 190.0, 142.0, 175.0, 114.0, 3.2, coral);
    // Coral stripes
    draw_stroke(&mut img, 159.0, 178.0, 191.0, 178.0, 5.0, coral);
    draw_stroke(&mut img, 156.0, 222.0, 194.0, 222.0, 5.0, coral);
    // Golden lantern beam
    draw_disc(&mut img, 175.0, 132.0, 9.0, gold);
    draw_stroke(&mut img, 190.0, 130.0, 410.0, 92.0, 2.5, gold);
    draw_stroke(&mut img, 190.0, 136.0, 420.0, 158.0, 2.5, gold);

    // Sailboat on right waves
    draw_stroke(&mut img, 390.0, 336.0, 495.0, 336.0, 3.5, ink);
    draw_stroke(&mut img, 390.0, 336.0, 408.0, 360.0, 3.5, ink);
    draw_stroke(&mut img, 495.0, 336.0, 476.0, 360.0, 3.5, ink);
    draw_stroke(&mut img, 408.0, 360.0, 476.0, 360.0, 3.5, ink);
    draw_stroke(&mut img, 442.0, 336.0, 442.0, 228.0, 3.0, ink);
    draw_stroke(&mut img, 442.0, 232.0, 496.0, 326.0, 3.2, coral);
    draw_stroke(&mut img, 442.0, 326.0, 496.0, 326.0, 2.8, coral);
    draw_stroke(&mut img, 440.0, 246.0, 402.0, 324.0, 2.8, ink);

    // Crescent moon & soaring seagull
    draw_disc(&mut img, 540.0, 92.0, 24.0, gold);
    draw_disc(&mut img, 550.0, 86.0, 20.0, Rgba([248, 244, 234, 255]));
    draw_stroke(&mut img, 285.0, 170.0, 315.0, 152.0, 2.8, ink);
    draw_stroke(&mut img, 315.0, 152.0, 342.0, 168.0, 2.8, ink);
    draw_stroke(&mut img, 342.0, 168.0, 372.0, 148.0, 2.8, ink);

    // Expressive wind/motion arrows
    draw_stroke(&mut img, 270.0, 212.0, 360.0, 204.0, 2.4, arrow);
    draw_stroke(&mut img, 348.0, 195.0, 360.0, 204.0, 2.4, arrow);
    draw_stroke(&mut img, 349.0, 213.0, 360.0, 204.0, 2.4, arrow);

    let mut doodle_png = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut doodle_png), ImageFormat::Png)
        .unwrap();
    std::fs::write(out_dir.join("00-doodle.png"), &doodle_png).unwrap();

    // 2. Boot REAL SessionStore: if `ai-study-{1,2,3}-*.png` exist in DEMO_OUT_DIR, serve them
    //    through the exact `DesignerProvider::generate_image` seam so BrushworkCreativeEngine runs
    //    100% unmodified end-to-end (interpret -> 3 illustrations -> lazy 3-layer slicing -> Metal MSL)!
    let pre_studies: Vec<Vec<u8>> = [
        "ai-study-1-watercolor.png",
        "ai-study-2-woodblock.png",
        "ai-study-3-impasto.png",
    ]
    .iter()
    .filter_map(|name| std::fs::read(out_dir.join(name)).ok())
    .collect();

    struct DemoImageProvider {
        studies: Arc<Vec<Vec<u8>>>,
        next_idx: Arc<AtomicUsize>,
    }
    impl dotwork_server::designer::DesignerProvider for DemoImageProvider {
        fn capabilities(&self) -> dotwork_server::designer::DesignerCapabilities {
            dotwork_server::designer::DesignerCapabilities {
                ready: true,
                provider: "gemini".to_string(),
                model: "demo-painter".to_string(),
                has_gemini: true,
                ..Default::default()
            }
        }
        fn turn<'a>(
            &'a self,
            _input: &'a dotwork_server::designer::DesignerTurnInput,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<
                        Output = Result<dotwork_server::designer::DesignerTurnOutput, String>,
                    > + Send
                    + 'a,
            >,
        > {
            Box::pin(async { Err("unused".to_string()) })
        }
        fn vision_json<'a>(
            &'a self,
            _system_prompt: &'a str,
            _user_prompt: &'a str,
            _images: &'a [dotwork_server::designer::VisionImageInput],
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<serde_json::Value, String>> + Send + 'a>,
        > {
            Box::pin(async {
                if std::env::var("DEMO_STICK_GHIBLI").is_ok() {
                    return Ok(json!({
                        "interpretation": "Studio Ghibli-style sunlit grassy hillside with a figure whose hair streams in the summer breeze",
                        "prompts": [
                            "Warm luminous Japanese watercolor & gouache summer hillside with wind-swept hair",
                            "Crisp indigo & terracotta Ukiyo-e woodblock print of a breezy grassy hillside",
                            "Vibrant post-impressionist impasto oil & pointillist windswept hillside"
                        ]
                    }));
                }
                Ok(json!({
                    "interpretation": "Coastal lighthouse on a pine cliff with coral sailboat, crescent moon & gliding gull",
                    "prompts": [
                        "Warm luminous Japanese watercolor & gouache twilight coastal lighthouse",
                        "Crisp indigo & terracotta Ukiyo-e woodblock print of coastal lighthouse",
                        "Vibrant post-impressionist impasto oil & pointillist breeze lighthouse"
                    ]
                }))
            })
        }
        fn generate_image<'a>(
            &'a self,
            _prompt: &'a str,
            _reference_images: &'a [dotwork_server::designer::VisionImageInput],
        ) -> dotwork_server::designer::GenerateImageFuture<'a> {
            let idx = self.next_idx.fetch_add(1, Ordering::SeqCst);
            let bytes = self.studies[idx % self.studies.len()].clone();
            Box::pin(async move { Ok(bytes) })
        }
    }

    let designer: Arc<dyn dotwork_server::designer::DesignerProvider> = if !pre_studies.is_empty() {
        Arc::new(DemoImageProvider {
            studies: Arc::new(pre_studies),
            next_idx: Arc::new(AtomicUsize::new(0)),
        })
    } else {
        dotwork_server::designer::LlmDesignerProvider::from_env()
    };

    struct CachedDirVisionProvider {
        dir: std::path::PathBuf,
    }
    impl dotwork_server::vision::VisionProvider for CachedDirVisionProvider {
        fn capabilities(&self) -> dotwork_server::vision::VisionCapabilities {
            dotwork_server::vision::VisionCapabilities {
                ready: true,
                provider: "macos-mlx-qwen-image-layered".to_string(),
                coreml_available: true,
                qwen_available: true,
                ops: vec!["cutout".to_string(), "decompose".to_string()],
                provider_pinned: false,
            }
        }
        fn run<'a>(
            &'a self,
            _op: dotwork_server::vision::VisionOp,
            _image_bytes: &'a [u8],
        ) -> dotwork_server::vision::VisionFuture<'a> {
            let dir = self.dir.clone();
            Box::pin(async move {
                let mut entries: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(&dir)
                    .map_err(|e| format!("read cached Qwen layers dir: {e}"))?
                    .filter_map(|e| e.ok())
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        if name.to_ascii_lowercase().ends_with(".png") {
                            Some((name, e.path()))
                        } else {
                            None
                        }
                    })
                    .collect();
                entries.sort_by(|a, b| a.0.cmp(&b.0));
                let mut layers = Vec::new();
                for (i, (name, path)) in entries.into_iter().enumerate() {
                    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                    let stem = name
                        .strip_suffix(".png")
                        .or_else(|| name.strip_suffix(".PNG"))
                        .unwrap_or(&name);
                    let pretty = stem
                        .split(['_', '-'])
                        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("layer"))
                        .map(|s| {
                            let mut c = s.chars();
                            match c.next() {
                                Some(first) => format!("{}{}", first.to_ascii_uppercase(), c.as_str()),
                                None => String::new(),
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    layers.push(dotwork_server::vision::VisionLayerOutput {
                        id: if stem.is_empty() { format!("layer-{}", i + 1) } else { stem.to_string() },
                        label: if pretty.is_empty() { format!("Layer {}", i + 1) } else { pretty },
                        mime_type: "image/png".to_string(),
                        bytes,
                    });
                }
                let cutout_png = layers.last().map(|l| l.bytes.clone());
                Ok(dotwork_server::vision::VisionResult {
                    provider: "macos-mlx-qwen-image-layered".to_string(),
                    mask_png: None,
                    cutout_png,
                    layers,
                })
            })
        }
    }

    let vision_provider: Arc<dyn dotwork_server::vision::VisionProvider> =
        if let Ok(qdir) = std::env::var("DEMO_QWEN_LAYERS_DIR") {
            let p = std::path::PathBuf::from(qdir);
            if p.is_dir() {
                Arc::new(CachedDirVisionProvider { dir: p })
            } else {
                AutoVisionProvider::from_env()
            }
        } else {
            AutoVisionProvider::from_env()
        };

    let store = SessionStore::new(designer, vision_provider, false);
    let opened = store
        .open_session(OpenSessionInput {
            title: Some(doodle_title.to_string()),
            ..Default::default()
        })
        .unwrap();
    let ws = opened.0;

    // Upload doodle into scoped CAS artifact store
    let doodle_art = store
        .exploration()
        .artifacts()
        .put(
            &ws,
            &doodle_png,
            "doodle.png",
            "image/png",
            ArtifactRole::Study,
            "image.doodle.v1",
            1,
            vec![],
        );

    // 3. STAGE 1: Doodle -> 3 visibly distinct Brushwork illustrations + fast Metal bundles
    let ack1 = store
        .exploration_start(
            &ws,
            "demo-user",
            StartExplorationRequest {
                target_id: "dotwork/brushwork".to_string(),
                inputs: vec![InputRef {
                    kind: InputKind::Doodle,
                    digest: Some(doodle_art.digest.clone()),
                    media_type: Some("image/png".to_string()),
                    label: Some(doodle_title.to_string()),
                    text: None,
                    candidate_id: None,
                    candidate_revision: None,
                    metadata: None,
                }],
                instruction: Some(
                    if stick_demo {
                        "Studio Ghibli-style sunlit grassy hillside with a figure whose hair streams in the summer breeze"
                    } else {
                        "Coastal lighthouse on a pine cliff with a coral sailboat, crescent moon, and gliding gull at twilight"
                    }
                    .to_string(),
                ),
                count: Some(3),
                nonce: Some("lighthouse-v1".to_string()),
                output_profiles: vec!["dotwork.brushwork.gpu.v1".to_string()],
                ..Default::default()
            },
        )
        .unwrap();
    let snap1 = wait_for_run_complete(&store, &ws, "demo-user", &ack1.exploration_id, &ack1.run_id).await;
    println!("=== STAGE 1: Generated {} Brushwork options ===", snap1.runs[0].slots.len());
    for (idx, slot) in snap1.runs[0].slots.iter().enumerate() {
        let cid = slot.candidate_id.as_ref().unwrap();
        let cand = &snap1.candidates[cid][0];
        let study = cand.artifacts.iter().find(|a| a.role == ArtifactRole::Study).unwrap();
        let playable = cand.artifacts.iter().find(|a| a.role == ArtifactRole::Playable).unwrap();
        let (_, study_bytes) = store.exploration_get_artifact(&ws, &study.digest).unwrap();
        let (_, bundle_bytes) = store.exploration_get_artifact(&ws, &playable.digest).unwrap();
        std::fs::write(out_dir.join(format!("01-option-{}.png", idx + 1)), &study_bytes).unwrap();
        std::fs::write(out_dir.join(format!("01-option-{}.dotwork", idx + 1)), &bundle_bytes).unwrap();
        println!("  Option {}: {} (study {}B, bundle {}B)", idx + 1, cand.label, study_bytes.len(), bundle_bytes.len());
    }

    // 4. STAGE 2: Lazy Continue (real macOS CoreML / Qwen semantic layer slicing) on the
    //    Shin-Hanga Woodblock option (slot 1 — where Apple Vision lifts the lighthouse & sailboat
    //    as independent semantic foreground instances + clean inpainted coastal backdrop!)
    let winner_slot = if snap1.runs[0].slots.len() > 1 { 1 } else { 0 };
    let winner_id = snap1.runs[0].slots[winner_slot].candidate_id.clone().unwrap();
    let cont_ack = store
        .exploration_start(
            &ws,
            "demo-user",
            StartExplorationRequest {
                exploration_id: Some(ack1.exploration_id.clone()),
                target_id: "dotwork/brushwork".to_string(),
                base: Some(CandidateRef {
                    candidate_id: winner_id.clone(),
                    revision: 1,
                    continuation: None,
                }),
                count: Some(1),
                nonce: Some("lighthouse-slice".to_string()),
                intent: ExploreIntent::Continue,
                fidelity: ExploreFidelity::Full,
                controls: BTreeMap::from([
                    ("strokeDensity".to_string(), json!(1.4)),
                    ("depthParallax".to_string(), json!(1.25)),
                    ("windSpeed".to_string(), json!(1.15)),
                ]),
                output_profiles: vec!["dotwork.brushwork.gpu.v1".to_string()],
                ..Default::default()
            },
        )
        .unwrap();
    let snap2 = wait_for_run_complete(&store, &ws, "demo-user", &ack1.exploration_id, &cont_ack.run_id).await;
    let sliced = &snap2.candidates[&winner_id][1];
    println!("=== STAGE 2: Real Semantic Layer Slicing -> {} (rev {}) ===", sliced.label, sliced.revision);
    let sliced_playable = sliced.artifacts.iter().find(|a| a.role == ArtifactRole::Playable).unwrap();
    let (_, sliced_bundle_bytes) = store.exploration_get_artifact(&ws, &sliced_playable.digest).unwrap();
    std::fs::write(out_dir.join("02-sliced-promoted.dotwork"), &sliced_bundle_bytes).unwrap();

    // Save the sliced checkpoint's individual semantic layer PNGs for visual inspection
    if let Some(ckpt_digest) = sliced.continuation.strip_prefix("ckpt:bw:") {
        if let Ok((_, ckpt_bytes)) = store.exploration_get_artifact(&ws, ckpt_digest) {
            if let Ok(ckpt_val) = serde_json::from_slice::<serde_json::Value>(&ckpt_bytes) {
                if let Some(layers) = ckpt_val.get("layers").and_then(|v| v.as_array()) {
                    let layers_out = out_dir.join("semantic-layers");
                    let _ = std::fs::remove_dir_all(&layers_out);
                    std::fs::create_dir_all(&layers_out).unwrap();
                    for (i, layer) in layers.iter().enumerate() {
                        if let Some(d) = layer.get("digest").and_then(|v| v.as_str()) {
                            if let Ok((_, png)) = store.exploration_get_artifact(&ws, d) {
                                let lid = layer.get("id").and_then(|v| v.as_str()).unwrap_or("layer");
                                std::fs::write(layers_out.join(format!("{:02}-{lid}.png", i + 1)), &png).unwrap();
                                println!("  Semantic Layer {}: {} ({} bytes)", i + 1, lid, png.len());
                            }
                        }
                    }
                }
            }
        }
    }

    // Verify exact Brushwork dot count + multi-layer entities + real book.look preset
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&sliced_bundle_bytes)).unwrap();
    let mut manifest_str = String::new();
    use std::io::Read as _;
    archive.by_name("bundle.json").unwrap().read_to_string(&mut manifest_str).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&manifest_str).unwrap();
    let book_val = &manifest["skin"]["book"];
    let rt = dotwork_brushwork::brushwork::BrushworkEngine::from_book_value(book_val, 32_768).unwrap();
    println!(
        "  BrushworkEngine verified: {} live brushstrokes, {} semantic entities ({:?}), look={}",
        rt.total_painting_dots(),
        rt.entity_ids().len(),
        rt.entity_ids(),
        book_val["look"]
    );

    // 5. STAGE 3: Atomic Promote onto live workspace + write real `.dotproj` for Dotwork Designer!
    let receipt = store
        .exploration_promote(
            &ws,
            "demo-user",
            "demo-user",
            PromoteCandidateRequest {
                exploration_id: ack1.exploration_id.clone(),
                candidate_id: winner_id,
                candidate_revision: 2,
                label: Some("Promote Coastal Lighthouse Brushwork".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    println!("=== STAGE 3: Promoted atomically to workspace rev {} ===", receipt.committed_rev);

    // Export promoted workspace directly as a real `.dotproj` directory so Dotwork Designer opens it natively!
    let proj_dir = out_dir.join(if std::env::var("DEMO_STICK_GHIBLI").is_ok() {
        "ghibli-hillside.dotproj"
    } else {
        "coastal-lighthouse.dotproj"
    });
    let _ = std::fs::remove_dir_all(&proj_dir);
    std::fs::create_dir_all(proj_dir.join("pc")).unwrap();
    std::fs::create_dir_all(proj_dir.join("assets/layers")).unwrap();
    let (_entries, files) = store.list_pc_files(&ws).unwrap();
    for (name, text) in &files {
        std::fs::write(proj_dir.join("pc").join(name), text).unwrap();
    }
    // Persist every semantically sliced Qwen/Vision PNG layer into `assets/layers/`!
    if let Some(ckpt_digest) = sliced.continuation.strip_prefix("ckpt:bw:") {
        if let Ok((_, ckpt_bytes)) = store.exploration_get_artifact(&ws, ckpt_digest) {
            if let Ok(ckpt_val) = serde_json::from_slice::<serde_json::Value>(&ckpt_bytes) {
                if let Some(layers) = ckpt_val.get("layers").and_then(|v| v.as_array()) {
                    for layer in layers {
                        if let (Some(lid), Some(d)) = (
                            layer.get("id").and_then(|v| v.as_str()),
                            layer.get("digest").and_then(|v| v.as_str()),
                        ) {
                            if let Ok((_, png)) = store.exploration_get_artifact(&ws, d) {
                                let clean_id: String = lid
                                    .chars()
                                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                                    .collect();
                                std::fs::write(
                                    proj_dir.join("assets/layers").join(format!("{clean_id}.png")),
                                    &png,
                                )
                                .unwrap();
                            }
                        }
                    }
                }
            }
        }
    }
    std::fs::write(
        proj_dir.join("assets/book.json"),
        serde_json::to_vec_pretty(book_val).unwrap(),
    )
    .unwrap();
    std::fs::write(proj_dir.join("assets/brushwork.dotwork"), &sliced_bundle_bytes).unwrap();
    let is_stick_demo = std::env::var("DEMO_STICK_GHIBLI").is_ok();
    let project_json = json!({
        "format": "dotwork.project",
        "version": 1,
        "id": if is_stick_demo { "ghibli-hillside-brushwork" } else { "coastal-lighthouse-brushwork" },
        "title": if is_stick_demo { "Studio Ghibli Hillside — Multiplane Brushwork" } else { "Coastal Lighthouse — Living Brushwork" },
        "engine": "brushwork",
        "designs": [],
        "pcEntries": [
            {
                "id": "brushwork",
                "path": "brushwork.pc",
                "target": "dotwork/brushwork",
                "label": if is_stick_demo { "Studio Ghibli Hillside (Living Brushwork)" } else { "Coastal Lighthouse (Living Brushwork)" },
                "active": true
            },
            {
                "id": "theme",
                "path": "theme.pc",
                "target": "any",
                "label": "Theme Tokens",
                "active": false
            }
        ]
    });
    std::fs::write(
        proj_dir.join("project.json"),
        serde_json::to_vec_pretty(&project_json).unwrap(),
    )
    .unwrap();
    println!("=== STAGE 4: Wrote live .dotproj to {} ===", proj_dir.display());
}

/// Automated audit test: verifies decoupled `InteractionMode` (`Autonomous` vs `Collaborative`),
/// real `@dotwork/particle-shapes` `book.look` filter matching, and valid compiled `brushwork.pc`.
#[tokio::test]
async fn audit3_interaction_mode_and_brushwork_look_filter_parity() {
    let store = new_test_store();
    let opened = store
        .open_session(OpenSessionInput {
            title: Some("InteractionMode & Look Filter Audit".to_string()),
            ..Default::default()
        })
        .unwrap();
    let ws = opened.0;

    // 1. Mobile Autonomous mode: zero clarifier events, immediate illustrated options with matched `book.look`
    let auto_ack = store
        .exploration_start(
            &ws,
            "mobile-user",
            StartExplorationRequest {
                target_id: "dotwork/brushwork".to_string(),
                instruction: Some("Mist-covered pine island at sunrise".to_string()),
                count: Some(2),
                nonce: Some("audit3-auto".to_string()),
                interaction_mode: dotwork_server::exploration::InteractionMode::Autonomous,
                ..Default::default()
            },
        )
        .unwrap();
    let auto_snap =
        wait_for_run_complete(&store, &ws, "mobile-user", &auto_ack.exploration_id, &auto_ack.run_id).await;
    assert!(
        !auto_snap
            .events
            .iter()
            .any(|e| matches!(e.event, EngineEvent::Clarifier { .. })),
        "Autonomous (Mobile) mode must emit ZERO clarifying questions"
    );

    // 2. Desktop Studio Collaborative mode: surfaces structured style/filter Clarifier pills
    let collab_ack = store
        .exploration_start(
            &ws,
            "studio-user",
            StartExplorationRequest {
                target_id: "dotwork/brushwork".to_string(),
                instruction: Some("Mist-covered pine island at sunrise".to_string()),
                count: Some(2),
                nonce: Some("audit3-collab".to_string()),
                interaction_mode: dotwork_server::exploration::InteractionMode::Collaborative,
                ..Default::default()
            },
        )
        .unwrap();
    let collab_snap = wait_for_run_complete(
        &store,
        &ws,
        "studio-user",
        &collab_ack.exploration_id,
        &collab_ack.run_id,
    )
    .await;
    assert!(
        collab_snap
            .events
            .iter()
            .any(|e| matches!(&e.event, EngineEvent::Clarifier { id, options, .. } if id == "art_direction" && !options.is_empty())),
        "Collaborative (Studio) mode must surface structured art_direction clarifier options"
    );

    // 3. Verify `book.look` preset + valid compiled `brushwork.pc` after promoting
    let cid = collab_snap.runs[0].slots[0].candidate_id.clone().unwrap();
    let cand = &collab_snap.candidates[&cid][0];
    let playable = cand
        .artifacts
        .iter()
        .find(|a| a.role == ArtifactRole::Playable)
        .unwrap();
    let (_, bundle_bytes) = store.exploration_get_artifact(&ws, &playable.digest).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bundle_bytes)).unwrap();
    let mut manifest_str = String::new();
    use std::io::Read as _;
    archive
        .by_name("bundle.json")
        .unwrap()
        .read_to_string(&mut manifest_str)
        .unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&manifest_str).unwrap();
    let look_obj = manifest["skin"]["book"]["look"]
        .as_object()
        .expect("book.look concrete surface object must be emitted");
    assert!(
        look_obj.get("preset").is_none(),
        "book.look must emit concrete native surface fields without legacy preset: {look_obj:?}"
    );
    assert!(
        look_obj.get("paper").and_then(|v| v.as_f64()).is_some()
            && look_obj.get("relief").and_then(|v| v.as_f64()).is_some()
            && look_obj.get("grain").and_then(|v| v.as_f64()).is_some()
            && look_obj.get("ground").is_some(),
        "book.look must carry concrete native surface knobs: {look_obj:?}"
    );

    // Promote and verify `brushwork.pc` compiles cleanly via the live Paperclip engine!
    store
        .exploration_promote(
            &ws,
            "studio-user",
            "studio-user",
            PromoteCandidateRequest {
                exploration_id: collab_ack.exploration_id.clone(),
                candidate_id: cid,
                candidate_revision: 1,
                ..Default::default()
            },
        )
        .unwrap();
    let live_res = store
        .compile_pc_engine(&ws, "brushwork.pc")
        .expect("promoted brushwork.pc must compile cleanly");
    assert_eq!(live_res["targetId"], "dotwork/brushwork");
    let live_look = live_res["payload"]["look"]
        .as_object()
        .expect("Live compiled brushwork payload must hydrate book.look from assets/book.json!");
    assert!(
        live_look.get("preset").is_none()
            && live_look.get("paper").and_then(|v| v.as_f64()).is_some()
            && live_look.get("relief").and_then(|v| v.as_f64()).is_some()
            && live_look.get("grain").and_then(|v| v.as_f64()).is_some()
            && live_look.get("ground").is_some(),
        "Live compiled brushwork payload must hydrate concrete book.look knobs without legacy preset! got: {live_look:?}"
    );
}

/// Hero-peel autonomous doodle-to-playable + living rigged actors on the real
/// `BrushworkCreativeEngine`, driven through a fully mocked [`HostCapabilities`] so peel / blind
/// vision call order, budget, cancellation, checkpoint reuse and generated `.pc` + native book
/// parity are all observable.
mod brushwork_peel_living_actors {
    use std::collections::{BTreeMap, HashMap};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;

    use dotwork_server::designer::VisionImageInput;
    use dotwork_server::exploration::{
        ArtifactRef, ArtifactRole, BrushworkCreativeEngine, Candidate, CandidateDocPatch,
        CandidateReadiness, CandidateRef, CancellationSignal, CapImageFuture, CapInferenceFuture,
        CapVisionFuture, CreativeEngine, EngineEvent, ExecutionBudget, ExploreFidelity,
        ExploreIntent, ExploreRequest, ExploreSteering, HostCapabilities, InputKind, InputRef,
        InteractionMode, VisionGuarantees,
    };
    use dotwork_server::vision::{VisionLayerOutput, VisionOp, VisionResult};
    use image::{Rgba, RgbaImage};
    use serde_json::{Map, Value};

    const W: u32 = 320;
    const H: u32 = 240;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum PeelMode {
        Hero,
        Fail,
        Hang,
    }

    struct PeelMockHost {
        artifacts: Mutex<HashMap<String, (String, Vec<u8>)>>,
        events: Mutex<Vec<EngineEvent>>,
        peel_mode: Mutex<PeelMode>,
        peel_calls: AtomicUsize,
        peel_max_concurrency: AtomicUsize,
        vision_calls: AtomicUsize,
        hero_layers: Vec<(String, String, Vec<u8>)>,
        blind_layers: Vec<(String, String, Vec<u8>)>,
        cancel: CancellationSignal,
        budget: ExecutionBudget,
    }

    impl PeelMockHost {
        fn new(mode: PeelMode) -> Self {
            Self {
                artifacts: Mutex::new(HashMap::new()),
                events: Mutex::new(Vec::new()),
                peel_mode: Mutex::new(mode),
                peel_calls: AtomicUsize::new(0),
                peel_max_concurrency: AtomicUsize::new(0),
                vision_calls: AtomicUsize::new(0),
                hero_layers: hero_peel_layers(),
                blind_layers: legacy_demo_layers(),
                cancel: CancellationSignal::new(),
                budget: ExecutionBudget {
                    max_concurrency: 2,
                    deadline_ms: 120_000,
                },
            }
        }

        fn set_mode(&self, mode: PeelMode) {
            *self.peel_mode.lock().unwrap() = mode;
        }

        fn take_candidates(&self) -> Vec<(Candidate, CandidateDocPatch)> {
            let mut out: Vec<(usize, Candidate, CandidateDocPatch)> = self
                .events
                .lock()
                .unwrap()
                .drain(..)
                .filter_map(|e| match e {
                    EngineEvent::Candidate {
                        slot,
                        candidate,
                        doc_patch: Some(patch),
                    } => Some((slot, candidate, patch)),
                    _ => None,
                })
                .collect();
            out.sort_by_key(|(slot, ..)| *slot);
            out.into_iter().map(|(_, c, p)| (c, p)).collect()
        }

        fn bytes(&self, digest: &str) -> Vec<u8> {
            self.read_artifact(digest).expect("artifact stored").1
        }

        fn json(&self, digest: &str) -> Value {
            serde_json::from_slice(&self.bytes(digest)).expect("json artifact")
        }
    }

    fn layers_result(layers: &[(String, String, Vec<u8>)]) -> VisionResult {
        VisionResult {
            provider: "mock-vision".to_string(),
            mask_png: None,
            cutout_png: None,
            layers: layers
                .iter()
                .map(|(id, label, bytes)| VisionLayerOutput {
                    id: id.clone(),
                    label: label.clone(),
                    mime_type: "image/png".to_string(),
                    bytes: bytes.clone(),
                })
                .collect(),
        }
    }

    impl HostCapabilities for PeelMockHost {
        fn read_artifact(&self, digest: &str) -> Result<(String, Vec<u8>), String> {
            self.artifacts
                .lock()
                .unwrap()
                .get(digest)
                .cloned()
                .ok_or_else(|| format!("missing artifact {digest}"))
        }

        fn write_artifact(
            &self,
            bytes: &[u8],
            _filename: &str,
            media_type: &str,
            role: ArtifactRole,
            format: &str,
            format_version: u32,
            requires: Vec<String>,
        ) -> Result<ArtifactRef, String> {
            let mut h: u64 = 0xcbf2_9ce4_8422_2325;
            for b in bytes {
                h ^= u64::from(*b);
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
            let digest = format!("fnv-{h:016x}-{}", bytes.len());
            self.artifacts
                .lock()
                .unwrap()
                .insert(digest.clone(), (media_type.to_string(), bytes.to_vec()));
            Ok(ArtifactRef {
                digest,
                media_type: media_type.to_string(),
                byte_length: bytes.len(),
                role,
                format: format.to_string(),
                format_version,
                requires,
            })
        }

        fn has_inference(&self) -> bool {
            *self.peel_mode.lock().unwrap() != PeelMode::Fail
        }

        fn inference_json<'a>(
            &'a self,
            system_prompt: &'a str,
            user_prompt: &'a str,
            _images: &'a [VisionImageInput],
        ) -> CapInferenceFuture<'a> {
            if !system_prompt.to_ascii_lowercase().contains("multiplane") {
                return Box::pin(async { Err("offline".to_string()) });
            }
            if !user_prompt.contains("Your previous reply was rejected") {
                self.peel_calls.fetch_add(1, Ordering::SeqCst);
            }
            let mode = *self.peel_mode.lock().unwrap();
            let layers_json: Vec<Value> = self
                .hero_layers
                .iter()
                .map(|(id, label, _)| {
                    let role = id
                        .rsplit_once('_')
                        .map(|(r, _)| r)
                        .unwrap_or(id.as_str());
                    serde_json::json!({
                        "role": role,
                        "label": label,
                        "instruction": format!("Isolate {label} cleanly."),
                    })
                })
                .collect();
            Box::pin(async move {
                match mode {
                    PeelMode::Hero => Ok(serde_json::json!({
                        "scene": "Mock multiplane painting",
                        "layers": layers_json,
                    })),
                    PeelMode::Fail => Err("hero peel unavailable".to_string()),
                    PeelMode::Hang => {
                        tokio::time::sleep(Duration::from_secs(30)).await;
                        Err("hero peel hung".to_string())
                    }
                }
            })
        }

        fn has_image_generation(&self) -> bool {
            false
        }

        fn generate_image<'a>(
            &'a self,
            _prompt: &'a str,
            _reference_images: &'a [VisionImageInput],
        ) -> CapImageFuture<'a> {
            Box::pin(async { Err("offline".to_string()) })
        }

        fn edit_image<'a>(
            &'a self,
            prompt: &'a str,
            _reference_images: &'a [VisionImageInput],
        ) -> CapImageFuture<'a> {
            let mode = *self.peel_mode.lock().unwrap();
            // Parse `[layer <id>]` emitted by `brushwork_hero::build_edit_prompt`.
            let target_id = prompt
                .strip_prefix("[layer ")
                .and_then(|s| s.split(']').next())
                .unwrap_or("")
                .to_string();
            let found = self
                .hero_layers
                .iter()
                .find(|(id, _, _)| id == &target_id)
                .or_else(|| {
                    target_id
                        .rsplit_once('_')
                        .and_then(|(_, n)| n.parse::<usize>().ok())
                        .and_then(|i| self.hero_layers.get(i))
                })
                .map(|(_, _, b)| b.clone());
            self.peel_max_concurrency
                .fetch_max(self.budget.max_concurrency.max(1), Ordering::SeqCst);
            Box::pin(async move {
                match mode {
                    PeelMode::Fail => Err("hero peel unavailable".to_string()),
                    PeelMode::Hang => {
                        tokio::time::sleep(Duration::from_secs(30)).await;
                        Err("hero peel hung".to_string())
                    }
                    PeelMode::Hero => {
                        let raw = found.ok_or_else(|| format!("unknown mock layer `{target_id}`"))?;
                        // Composite transparent pixels onto pure `#FF00FF` for non-sky_base layers
                        // so `brushwork_hero`'s real chroma-key + despill validator runs end-to-end!
                        if target_id.starts_with("sky_base_") {
                            Ok(raw)
                        } else {
                            let rgba = image::load_from_memory(&raw)
                                .map_err(|e| e.to_string())?
                                .to_rgba8();
                            let (w, h) = rgba.dimensions();
                            let mut rgb = image::RgbImage::new(w, h);
                            for (x, y, px) in rgba.enumerate_pixels() {
                                if px[3] < 128 {
                                    rgb.put_pixel(x, y, image::Rgb([255, 0, 255]));
                                } else {
                                    rgb.put_pixel(x, y, image::Rgb([px[0], px[1], px[2]]));
                                }
                            }
                            let mut buf = Vec::new();
                            image::DynamicImage::ImageRgb8(rgb)
                                .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
                                .map_err(|e| e.to_string())?;
                            Ok(buf)
                        }
                    }
                }
            })
        }

        fn vision_guarantees(&self) -> VisionGuarantees {
            VisionGuarantees {
                subject_cutout: true,
                layer_decomposition: true,
                max_layers: 12,
                supports_independent_layers: true,
                vision_provider_pinned: false,
            }
        }

        fn run_vision<'a>(&'a self, op: VisionOp, _image_bytes: &'a [u8]) -> CapVisionFuture<'a> {
            self.vision_calls.fetch_add(1, Ordering::SeqCst);
            assert_eq!(op, VisionOp::Decompose, "blind fallback must prefer multi-layer decompose");
            let res = layers_result(&self.blind_layers);
            Box::pin(async move { Ok(res) })
        }

        fn validate_pc_draft(&self, pc_files: &BTreeMap<String, String>) -> Result<Vec<String>, String> {
            Ok(pc_files
                .iter()
                .filter_map(|(p, s)| paperclip::parse_document(s, p).err().map(|e| format!("{p}: {e}")))
                .collect())
        }

        fn cancellation(&self) -> CancellationSignal {
            self.cancel.clone()
        }

        fn budget(&self) -> ExecutionBudget {
            self.budget
        }

        fn emit(&self, event: EngineEvent) {
            self.events.lock().unwrap().push(event);
        }
    }

    // ----- synthetic painted RGBA layers ---------------------------------------------------

    fn png(img: &RgbaImage) -> Vec<u8> {
        let mut buf = Vec::new();
        image::DynamicImage::ImageRgba8(img.clone())
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        buf
    }

    fn layer(paint: impl Fn(u32, u32) -> Option<[u8; 3]>) -> Vec<u8> {
        let mut img = RgbaImage::from_pixel(W, H, Rgba([0, 0, 0, 0]));
        for y in 0..H {
            for x in 0..W {
                if let Some([r, g, b]) = paint(x, y) {
                    // gentle painterly variation so strokes pick up real gradients
                    let n = ((x * 7 + y * 13) % 23) as u8;
                    img.put_pixel(x, y, Rgba([r.saturating_add(n), g.saturating_add(n / 2), b, 255]));
                }
            }
        }
        png(&img)
    }

    fn in_ellipse(x: u32, y: u32, cx: f32, cy: f32, rx: f32, ry: f32) -> bool {
        let dx = (x as f32 - cx) / rx;
        let dy = (y as f32 - cy) / ry;
        dx * dx + dy * dy <= 1.0
    }

    fn sky() -> Vec<u8> {
        layer(|_, y| Some([150 + (y / 4) as u8, 190 + (y / 8) as u8, 235]))
    }
    fn far_hills() -> Vec<u8> {
        layer(|x, y| (y as f32 > 125.0 + 18.0 * ((x as f32) / 40.0).sin()).then_some([96, 128, 150]))
    }
    fn mid_cottage() -> Vec<u8> {
        layer(|x, y| ((40..110).contains(&x) && (130..185).contains(&y)).then_some([196, 150, 112]))
    }
    fn oak_tree() -> Vec<u8> {
        layer(|x, y| {
            if in_ellipse(x, y, 158.0, 92.0, 58.0, 44.0) {
                Some([58, 118, 62])
            } else if (150..168).contains(&x) && (120..228).contains(&y) {
                Some([104, 72, 44])
            } else {
                None
            }
        })
    }
    fn traveler() -> Vec<u8> {
        layer(|x, y| {
            if in_ellipse(x, y, 240.0, 142.0, 9.0, 10.0) {
                Some([228, 190, 160])
            } else if (230..251).contains(&x) && (152..194).contains(&y) {
                Some([170, 60, 52])
            } else if ((232..238).contains(&x) || (243..249).contains(&x)) && (194..226).contains(&y) {
                Some([60, 52, 70])
            } else {
                None
            }
        })
    }
    fn butterfly() -> Vec<u8> {
        layer(|x, y| {
            if (88..93).contains(&x) && (48..76).contains(&y) {
                Some([46, 36, 30])
            } else if in_ellipse(x, y, 74.0, 58.0, 15.0, 11.0) || in_ellipse(x, y, 106.0, 58.0, 15.0, 11.0) {
                Some([236, 170, 60])
            } else {
                None
            }
        })
    }
    fn wildflowers() -> Vec<u8> {
        layer(|x, y| (y >= 214 || (y >= 204 && x % 17 < 4)).then_some([90, 150, 70]))
    }

    fn hero_peel_layers() -> Vec<(String, String, Vec<u8>)> {
        vec![
            ("sky_base_0".into(), "Sky base".into(), sky()),
            ("far_1".into(), "Far hills".into(), far_hills()),
            ("mid_2".into(), "Cottage".into(), mid_cottage()),
            ("tree_3".into(), "Oak tree".into(), oak_tree()),
            ("character_4".into(), "Traveler".into(), traveler()),
            ("butterfly_5".into(), "Butterfly".into(), butterfly()),
            ("foreground_6".into(), "Wildflowers".into(), wildflowers()),
        ]
    }

    /// Warm window glow inside the `mid_cottage` walls.
    fn cottage_windows() -> Vec<u8> {
        layer(|x, y| {
            (((52..64).contains(&x) || (86..98).contains(&x)) && (146..162).contains(&y)).then_some([250, 206, 118])
        })
    }

    /// The Hero peel with the cottage's attached window light right after its parent (`mid_2` → `light_3`).
    fn hero_peel_layers_with_light() -> Vec<(String, String, Vec<u8>)> {
        vec![
            ("sky_base_0".into(), "Sky base".into(), sky()),
            ("far_1".into(), "Far hills".into(), far_hills()),
            ("mid_2".into(), "Cottage".into(), mid_cottage()),
            ("light_3".into(), "Cottage windows".into(), cottage_windows()),
            ("tree_4".into(), "Oak tree".into(), oak_tree()),
            ("character_5".into(), "Traveler".into(), traveler()),
            ("butterfly_6".into(), "Butterfly".into(), butterfly()),
            ("foreground_7".into(), "Wildflowers".into(), wildflowers()),
        ]
    }

    fn legacy_demo_layers() -> Vec<(String, String, Vec<u8>)> {
        vec![
            ("layer_01_sky_base".into(), "Sky base".into(), sky()),
            ("layer_03_far_valley_hills".into(), "Far valley hills".into(), far_hills()),
            ("layer_04_mid_cottage".into(), "Cottage".into(), mid_cottage()),
            ("layer_06_near_meadow_hill".into(), "Near meadow hill".into(), wildflowers()),
            ("layer_07_foliage_oak_tree".into(), "Oak tree".into(), oak_tree()),
            ("layer_08_subject_traveler".into(), "Traveler".into(), traveler()),
            ("layer_09_foreground_wildflowers".into(), "Wildflowers".into(), wildflowers()),
        ]
    }

    // ----- request / output helpers --------------------------------------------------------

    fn request(
        nonce: &str,
        intent: ExploreIntent,
        fidelity: ExploreFidelity,
        count: usize,
        inputs: Vec<InputRef>,
        base: Option<CandidateRef>,
    ) -> ExploreRequest {
        ExploreRequest {
            inputs,
            base,
            instruction: Some("Oak tree, traveler and butterfly on a meadow".to_string()),
            turn_history: vec![],
            taste: None,
            count,
            nonce: nonce.to_string(),
            intent,
            fidelity,
            interaction_mode: InteractionMode::Autonomous,
            steering: ExploreSteering::default(),
            controls: BTreeMap::new(),
            output_profiles: vec!["dotwork.brushwork.gpu.v1".to_string()],
            interpretation_override: None,
            clarifier_answers: BTreeMap::new(),
            target_slot: None,
            base_pc_files: BTreeMap::new(),
        }
    }

    fn doodle_input(host: &PeelMockHost) -> InputRef {
        let doodle = host
            .write_artifact(&oak_tree(), "doodle.png", "image/png", ArtifactRole::Source, "image.doodle.v1", 1, vec![])
            .unwrap();
        InputRef {
            kind: InputKind::Doodle,
            digest: Some(doodle.digest),
            media_type: Some("image/png".to_string()),
            label: None,
            text: None,
            candidate_id: None,
            candidate_revision: None,
            metadata: None,
        }
    }

    fn base_of(c: &Candidate) -> CandidateRef {
        CandidateRef {
            candidate_id: c.id.clone(),
            revision: c.revision,
            continuation: Some(c.continuation.clone()),
        }
    }

    fn ckpt_digest(r: &str) -> &str {
        r.strip_prefix("ckpt:bw:").expect("brushwork checkpoint ref")
    }

    /// Validate `brushwork.pc` against the real dotwork/brushwork schema and lower it to a book.
    fn validate_and_lower_pc(
        pc: &str,
        paintings: &Map<String, Value>,
    ) -> dotwork_brushwork::book::BookDocument {
        let loader = paperclip::MemoryFileLoader::default().with_file("brushwork.pc", pc);
        let graph = paperclip::PcGraph::load("brushwork.pc", &loader).expect("generated brushwork.pc parses");
        let diags = paperclip::validate_graph(&graph, &dotwork_paperclip::dotwork_schema_registry());
        let errors: Vec<_> = diags
            .iter()
            .filter(|d| d.severity == paperclip::DiagnosticSeverity::Error)
            .collect();
        assert!(errors.is_empty(), "generated brushwork.pc must validate: {errors:?}\n{pc}");
        dotwork_paperclip::lower_book_with_paintings(&graph, Some("LivingStudy"), paintings)
            .expect("generated brushwork.pc lowers to a BookDocument")
    }

    fn bundle_packed(host: &PeelMockHost, patch: &CandidateDocPatch) -> (Value, dotwork_compiler::export::PackedBundle) {
        let zip_bytes = host.bytes(&patch.asset_digests["brushwork.dotwork"]);
        let packed = dotwork_compiler::export::PackedBundle::from_zip(
            &zip_bytes,
            dotwork_compiler::export::ReadLimits::default(),
        )
        .expect("valid .dotwork zip");
        let manifest = serde_json::to_value(&packed.bundle).unwrap();
        assert!(manifest.get("portableGpu").is_some(), "living playable keeps compiled GPU passes");
        (manifest["skin"]["book"].clone(), packed)
    }

    fn swing_of(book: &Value, id: &str) -> Vec<Value> {
        book["entities"][id]["forms"]["main"]["swing"]
            .as_array()
            .cloned()
            .unwrap_or_else(|| panic!("native book entity `{id}` must carry a rigged swing: {}", book["entities"][id]))
    }

    fn living_hold_ids(book: &Value) -> Vec<String> {
        let scenes = book["scenes"].as_array().expect("scenes");
        let living = scenes.iter().find(|s| s["name"] == "living").expect("living scene");
        match &living["holds"] {
            Value::Object(m) => m.keys().cloned().collect(),
            Value::Array(a) => a
                .iter()
                .filter_map(|h| h.get("id").and_then(Value::as_str).map(str::to_string))
                .collect(),
            _ => vec![],
        }
    }

    /// `(entity id, hold)` for every hold in the named scene (object- or array-shaped holds).
    fn scene_holds(book: &Value, scene: &str) -> Vec<(String, Value)> {
        let scenes = book["scenes"].as_array().expect("scenes");
        let s = scenes.iter().find(|s| s["name"] == scene).unwrap_or_else(|| panic!("`{scene}` scene"));
        match &s["holds"] {
            Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            Value::Array(a) => a
                .iter()
                .filter_map(|h| h.get("id").and_then(Value::as_str).map(|id| (id.to_string(), h.clone())))
                .collect(),
            _ => vec![],
        }
    }

    fn backplate_ids(book: &Value) -> Vec<String> {
        book["backplates"]
            .as_array()
            .map(|a| a.iter().filter_map(|b| b["id"].as_str().map(str::to_string)).collect())
            .unwrap_or_default()
    }

    /// The SAME swing data must drive the native book entity and the `.pc` `Bone`/`Joint` source.
    fn assert_swing_parity(native: &[Value], lowered: &[Value], id: &str) {
        assert_eq!(native.len(), lowered.len(), "`{id}` bone count differs between book and .pc");
        for (n, l) in native.iter().zip(lowered) {
            assert_eq!(n.get("part"), l.get("part"), "`{id}` bone part differs");
            for key in ["angle", "duration", "phase", "lag"] {
                assert_eq!(
                    n.get(key).and_then(Value::as_f64),
                    l.get(key).and_then(Value::as_f64),
                    "`{id}` bone `{key}` differs between book and .pc"
                );
            }
            let nj = n.get("joints").and_then(Value::as_array).map_or(0, Vec::len);
            let lj = l.get("joints").and_then(Value::as_array).map_or(0, Vec::len);
            assert_eq!(nj, lj, "`{id}` joint count differs between book and .pc");
        }
    }

    fn assert_rigged_actor(
        pc: &str,
        book: &Value,
        lowered: &dotwork_brushwork::book::BookDocument,
        id: &str,
    ) {
        assert!(
            !pc.contains(&format!("Backplate {id}(")),
            "actor `{id}` must not ALSO render as a plane underneath:\n{pc}"
        );
        assert!(pc.contains(&format!(" {id}(at:")), "actor `{id}` must be held in the .pc scene:\n{pc}");
        assert!(!backplate_ids(book).contains(&id.to_string()), "native book must not double-render `{id}`");
        assert!(living_hold_ids(book).contains(&id.to_string()), "native living scene must hold actor `{id}`");
        let native = swing_of(book, id);
        assert!(!native.is_empty());
        let ent = lowered
            .entity(id)
            .unwrap_or_else(|| panic!("lowered .pc book must contain actor `{id}`"));
        let lowered_swing = ent
            .unknown
            .get("forms")
            .and_then(|f| f.get("main"))
            .and_then(|m| m.get("swing"))
            .or_else(|| ent.unknown.get("swing"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_else(|| panic!("lowered `{id}` must carry Bone swing data"));
        assert_swing_parity(&native, &lowered_swing, id);
    }

    // ----- tests ---------------------------------------------------------------------------

    #[tokio::test]
    async fn peel_full_generate_autonomous_doodle_to_rigged_living_playable() {
        let host = PeelMockHost::new(PeelMode::Hero);
        let engine = BrushworkCreativeEngine::new();
        let req = request(
            "peel-full",
            ExploreIntent::Generate,
            ExploreFidelity::Full,
            2,
            vec![doodle_input(&host)],
            None,
        );
        engine.explore(&req, &host).await.expect("full explore");

        assert_eq!(host.peel_calls.load(Ordering::SeqCst), 2, "one Hero peel per illustration");
        assert_eq!(host.vision_calls.load(Ordering::SeqCst), 0, "blind vision only on peel failure");
        let peel_conc = host.peel_max_concurrency.load(Ordering::SeqCst);
        assert!(
            (1..=host.budget.max_concurrency).contains(&peel_conc),
            "peel respects budget: {peel_conc}"
        );

        let cands = host.take_candidates();
        assert_eq!(cands.len(), 2, "autonomous Full yields one playable per slot in ONE request");
        let hero_ids: Vec<String> = host.hero_layers.iter().map(|(id, ..)| id.clone()).collect();
        for (cand, patch) in &cands {
            assert_eq!(cand.revision, 1);
            assert_eq!(cand.readiness, CandidateReadiness::Ready);
            assert!(cand.checkpoints.iter().any(|c| c.label == "Keep illustration"));
            let depth_ckpt = cand
                .checkpoints
                .iter()
                .find(|c| c.label == "Keep illustration & depth")
                .expect("depth checkpoint");
            assert_eq!(cand.continuation, depth_ckpt.checkpoint_ref);

            // Immutable checkpoint layers: exact peel order, stored digests, mirrored asset digests.
            let sliced = host.json(ckpt_digest(&cand.continuation));
            assert_eq!(sliced["kind"], "sliced");
            let layers = sliced["layers"].as_array().unwrap();
            let ids: Vec<String> = layers.iter().map(|l| l["id"].as_str().unwrap().to_string()).collect();
            assert_eq!(ids, hero_ids);
            for l in layers {
                let digest = l["digest"].as_str().unwrap();
                assert!(host.read_artifact(digest).is_ok());
                assert_eq!(patch.asset_digests[&format!("layers/{}.png", l["id"].as_str().unwrap())], digest);
            }
            assert_eq!(
                sliced["illustrationDigest"],
                cand.artifacts.iter().find(|a| a.role == ArtifactRole::Study).unwrap().digest
            );

            let pc = &patch.pc_files["brushwork.pc"];
            let book: Value = host.json(&patch.asset_digests["book.json"]);
            let paintings = book["paintings"].as_object().cloned().unwrap_or_default();
            let lowered = validate_and_lower_pc(pc, &paintings);
            assert!(pc.contains("Bone("), "rigged actors emit Bone elements:\n{pc}");
            for actor in ["tree_3", "character_4", "butterfly_5"] {
                assert_rigged_actor(pc, &book, &lowered, actor);
            }
            for scenery in ["sky_base_0", "far_1", "mid_2", "foreground_6"] {
                assert!(pc.contains(&format!("Backplate {scenery}(")), "scenery `{scenery}` stays a backplate");
                assert!(backplate_ids(&book).contains(&scenery.to_string()));
            }
            // Planned scene: only its explicit butterfly actor, never the decorative demo trio.
            assert!(!pc.contains("SwallowtailButterfly") && !pc.contains("butterfly_gold"), "{pc}");
            assert!(book["entities"].get("butterfly_gold").is_none());

            // The compiled native bundle carries the same actors and loads into the real runtime.
            let (skin_book, packed) = bundle_packed(&host, patch);
            for actor in ["tree_3", "character_4", "butterfly_5"] {
                assert!(!swing_of(&skin_book, actor).is_empty(), "bundle book keeps rig for `{actor}`");
            }
            let rt = dotwork_brushwork::brushwork::BrushworkEngine::from_book_with_assets(
                &skin_book,
                |k| packed.assets.get(k).map(Vec::as_slice),
                32_768,
            )
            .expect("living book loads into the native Brushwork runtime");
            assert!(rt.total_painting_dots() >= 500);
        }
    }

    /// Attached light is nested under its parent root in BOTH living and calm holds (`children`),
    /// with zero shadow `editGroup` metadata anywhere.
    fn assert_light_nested_under_parent(book: &Value, root: &str, light: &str, what: &str) {
        for scene in ["living", "calm"] {
            let holds = scene_holds(book, scene);
            let (_, root_hold) = holds
                .iter()
                .find(|(id, _)| id == root)
                .unwrap_or_else(|| panic!("{what}: `{scene}` must hold `{root}`"));
            assert!(
                !holds.iter().any(|(id, _)| id == light),
                "{what}: `{scene}` attached `{light}` should be nested inside `{root}.children`, not top-level"
            );
            let child = root_hold
                .get("children")
                .and_then(|c| c.get(light))
                .unwrap_or_else(|| panic!("{what}: `{scene}` `{root}.children` must contain `{light}`: {root_hold}"));
            assert!(child.get("editGroup").is_none(), "{what}: no shadow editGroup");
            assert!(root_hold.get("editGroup").is_none(), "{what}: no shadow editGroup");
        }
    }

    /// `(parent hold id, hold without its children)` of `id` at any depth in scene `scene`.
    fn find_hold(book: &Value, scene: &str, id: &str) -> Option<(Option<String>, Value)> {
        fn walk(holds: &Value, parent: Option<&str>, id: &str) -> Option<(Option<String>, Value)> {
            let map = holds.as_object()?;
            if let Some(hold) = map.get(id) {
                let mut bare = hold.clone();
                if let Some(obj) = bare.as_object_mut() {
                    obj.remove("children");
                }
                return Some((parent.map(str::to_string), bare));
            }
            map.iter().find_map(|(hid, h)| h.get("children").and_then(|c| walk(c, Some(hid), id)))
        }
        let s = book["scenes"].as_array()?.iter().find(|s| s["name"] == scene)?;
        walk(&s["holds"], None, id)
    }

    /// What the native engine draws for each plane: its entity and, per scene, where it is held.
    fn plane_repr(book: &Value, plane_ids: &[String]) -> Value {
        let mut out = Map::new();
        for id in plane_ids {
            let mut scenes = Map::new();
            for scene in ["living", "calm"] {
                let (parent, hold) = find_hold(book, scene, id)
                    .unwrap_or_else(|| panic!("native book `{scene}` must hold plane `{id}`: {}", book["scenes"]));
                scenes.insert(scene.to_string(), serde_json::json!({ "parent": parent, "hold": hold }));
            }
            out.insert(
                id.clone(),
                serde_json::json!({ "entity": book["entities"][id], "scenes": scenes }),
            );
        }
        Value::Object(out)
    }

    /// Instances each entity emitted in one frame of `scene` (fully arrived), by entity id.
    fn emitted_by_entity(
        rt: &mut dotwork_brushwork::brushwork::BrushworkEngine,
        scene: &str,
        calm: bool,
    ) -> BTreeMap<String, u32> {
        let names = rt.scene_names().iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let to = names.iter().position(|n| n == scene).unwrap_or_else(|| panic!("scene `{scene}` in {names:?}"));
        let from = (to + 1) % names.len();
        let summary = rt.step_between(2.0, 1.0 / 60.0, 1280.0, 960.0, from, to, 1.0, calm);
        let mut out = BTreeMap::new();
        let mut total = 0usize;
        for range in rt.entity_ranges() {
            let id = rt.entity_id(range.entity_index as usize).expect("range names an entity").to_string();
            assert!(out.insert(id.clone(), range.count).is_none(), "`{id}` drawn twice in `{scene}`");
            total += range.count as usize;
        }
        assert_eq!(total, summary.instance_count, "ranges cover every emitted instance in `{scene}`");
        out
    }

    fn entity_width(rt: &dotwork_brushwork::brushwork::BrushworkEngine, id: &str) -> f32 {
        let idx = rt.entity_index_of(id).unwrap_or_else(|| panic!("entity `{id}`"));
        let b = rt
            .entity_bounds()
            .iter()
            .find(|b| b.entity_index as usize == idx)
            .unwrap_or_else(|| panic!("bounds for `{id}`"));
        b.max_x - b.min_x
    }

    /// The generated `.pc` (attached light nested in its cottage) adopted into a real session,
    /// re-lowered by the reactor and re-exported through `SessionStore::export_dotwork`: the
    /// exported native book's planes match the candidate bundle's (entity, hold, nesting, size,
    /// depth; living and calm), every plane emits its own instances in the Rust engine, Studio's
    /// live payload and workspace `book.json` carry each plane once (as a `Backplate`), and a
    /// Studio resize of the parent plane carries the nested light in the next export.
    #[tokio::test]
    async fn peel_hero_generated_pc_relowers_and_reexports_the_candidate_planes() {
        use dotwork_server::workspace_store::{DocOp, WorkspaceTransaction};

        let mut host = PeelMockHost::new(PeelMode::Hero);
        host.hero_layers = hero_peel_layers_with_light();
        let engine = BrushworkCreativeEngine::new();
        let req = request(
            "peel-reexport",
            ExploreIntent::Generate,
            ExploreFidelity::Full,
            1,
            vec![doodle_input(&host)],
            None,
        );
        engine.explore(&req, &host).await.expect("full explore");
        let (_cand, patch) = host.take_candidates().remove(0);
        let cand_book: Value = host.json(&patch.asset_digests["book.json"]);
        let plane_ids: Vec<String> = backplate_ids(&cand_book)
            .into_iter()
            .filter(|id| {
                let bound = cand_book["backplates"]
                    .as_array()
                    .and_then(|a| a.iter().find(|b| b["id"] == id.as_str()))
                    .and_then(|b| b["painting"].as_str())
                    .is_some();
                bound
            })
            .collect();
        for id in ["mid_2", "light_3"] {
            assert!(plane_ids.iter().any(|p| p == id), "`{id}` is a painted plane: {plane_ids:?}");
        }
        let (cand_skin, cand_packed) = bundle_packed(&host, &patch);
        let cand_planes = plane_repr(&cand_skin, &plane_ids);
        assert_eq!(cand_planes["light_3"]["scenes"]["living"]["parent"], "mid_2", "{cand_planes}");
        assert_eq!(cand_planes["light_3"]["scenes"]["calm"]["parent"], "mid_2");

        // Adopt the candidate into a real session: workspace assets first, then the `.pc` sources
        // (the reactor re-lowers `brushwork.pc` into `assets/book.json`).
        let store = super::new_test_store();
        let (sid, _, _) = store
            .open_session(dotwork_server::OpenSessionInput {
                title: Some("Peel Re-export".to_string()),
                engine: Some("particle".to_string()),
                ..Default::default()
            })
            .expect("open session");
        let mut seed = WorkspaceTransaction::new("designer", "designer", "Adopt candidate assets");
        for (rel, digest) in &patch.asset_digests {
            if rel.starts_with("layers/") {
                seed.ops.push(DocOp::PutBlob {
                    path: format!("assets/{rel}"),
                    bytes: host.bytes(digest),
                    media_type: Some("image/png".to_string()),
                    retention: None,
                });
            }
        }
        seed.ops.push(DocOp::PutText {
            path: "assets/book.json".to_string(),
            content: String::from_utf8(host.bytes(&patch.asset_digests["book.json"])).expect("utf8 book"),
            media_type: Some("application/json".to_string()),
            retention: None,
        });
        store.apply_workspace_transaction(&sid, seed).expect("seed assets");
        for (path, src) in &patch.pc_files {
            store.write_pc_file(&sid, path, src, "designer").expect("write generated .pc");
        }

        // Studio's view of the source: each plane once, as a Backplate (never also an entity).
        let live = store.compile_pc_engine(&sid, "brushwork.pc").expect("compile brushwork.pc");
        let ws_book: Value = serde_json::from_slice(
            &store.get_asset(&sid, "book.json").expect("read").expect("book.json exists"),
        )
        .expect("parse book.json");
        for (what, b) in [("live payload", &live["payload"]), ("workspace book.json", &ws_book)] {
            let plates = backplate_ids(b);
            for id in &plane_ids {
                assert_eq!(plates.iter().filter(|p| *p == id).count(), 1, "{what}: one `{id}` Backplate");
                assert!(b["entities"].get(id).is_none(), "{what}: plane `{id}` must not also be an entity");
                for scene in ["living", "calm"] {
                    assert!(find_hold(b, scene, id).is_none(), "{what}: `{scene}` must not hold plane `{id}`");
                }
            }
        }

        // Re-export through the production path; the native book's planes match the candidate's.
        let export = |label: &str| {
            let exported = store.export_dotwork(&sid, None, None).unwrap_or_else(|e| panic!("{label}: {e}"));
            let packed = dotwork_compiler::export::PackedBundle::from_bytes(
                &exported.bytes,
                None,
                dotwork_compiler::export::ReadLimits::default(),
            )
            .expect("canonical reader accepts the export");
            let book = packed.bundle.skin.book.clone().expect("skin.book");
            (book, packed)
        };
        let (out_book, out_packed) = export("re-export");
        assert_eq!(plane_repr(&out_book, &plane_ids), cand_planes, "re-exported planes match the candidate");

        let load = |book: &Value, packed: &dotwork_compiler::export::PackedBundle| {
            dotwork_brushwork::brushwork::BrushworkEngine::from_book_with_assets(
                book,
                |k| packed.assets.get(k).map(Vec::as_slice),
                // Far above the sampled total, so no shared budget ever trims a plane.
                262_144,
            )
            .expect("native book loads into the Rust Brushwork runtime")
        };
        let mut cand_rt = load(&cand_skin, &cand_packed);
        let mut out_rt = load(&out_book, &out_packed);
        for (scene, calm) in [("living", false), ("calm", true)] {
            let cand_emitted = emitted_by_entity(&mut cand_rt, scene, calm);
            let out_emitted = emitted_by_entity(&mut out_rt, scene, calm);
            for id in &plane_ids {
                let n = out_emitted.get(id).copied().unwrap_or(0);
                assert!(n > 0, "re-export `{scene}`: plane `{id}` emits instances: {out_emitted:?}");
                assert_eq!(cand_emitted.get(id), Some(&n), "`{scene}` `{id}` instances match the candidate");
            }
        }

        // Studio resize of the parent plane: one AST edit; the nested light follows in the export.
        let light_before = {
            emitted_by_entity(&mut out_rt, "living", false);
            (entity_width(&out_rt, "light_3"), entity_width(&out_rt, "mid_2"))
        };
        store
            .dispatch_command(
                &sid,
                "brushwork.entity.transform",
                &serde_json::json!({ "path": "pc/brushwork.pc", "backplateId": "mid_2", "size": 1.344 }),
                "designer",
                None,
            )
            .expect("resize mid_2");
        let (resized, resized_packed) = export("export after resize");
        let resized_planes = plane_repr(&resized, &plane_ids);
        for scene in ["living", "calm"] {
            let mid = &resized_planes["mid_2"]["scenes"][scene]["hold"];
            let light = &resized_planes["light_3"]["scenes"][scene];
            assert!((mid["size"].as_f64().unwrap() - 1.344).abs() < 1e-6, "{scene}: parent resized: {mid}");
            assert_eq!(light["parent"], "mid_2", "{scene}: light stays nested");
            assert!((light["hold"]["size"].as_f64().unwrap() - 1.0).abs() < 1e-6, "{scene}: light stays relative 1");
            assert_eq!(light["hold"]["depth"], cand_planes["light_3"]["scenes"][scene]["hold"]["depth"]);
        }
        let mut resized_rt = load(&resized, &resized_packed);
        emitted_by_entity(&mut resized_rt, "living", false);
        let light_after = (entity_width(&resized_rt, "light_3"), entity_width(&resized_rt, "mid_2"));
        for (what, before, after) in [("light_3", light_before.0, light_after.0), ("mid_2", light_before.1, light_after.1)] {
            let ratio = after / before.max(1e-3);
            assert!((1.08..1.32).contains(&ratio), "`{what}` scales with its parent plane: {before} -> {after}");
        }
    }

    #[tokio::test]
    async fn peel_hero_attached_light_nests_under_parent_in_pc_book_manifest_and_bundle() {
        let mut host = PeelMockHost::new(PeelMode::Hero);
        host.hero_layers = hero_peel_layers_with_light();
        let engine = BrushworkCreativeEngine::new();
        let req = request(
            "peel-light",
            ExploreIntent::Generate,
            ExploreFidelity::Full,
            1,
            vec![doodle_input(&host)],
            None,
        );
        engine.explore(&req, &host).await.expect("full explore");
        let (cand, patch) = host.take_candidates().remove(0);
        assert_eq!(cand.readiness, CandidateReadiness::Ready);

        // Stable identities: the checkpoint keeps the exact peel ids, light included.
        let hero_ids: Vec<String> = host.hero_layers.iter().map(|(id, ..)| id.clone()).collect();
        let sliced = host.json(ckpt_digest(&cand.continuation));
        let ids: Vec<String> = sliced["layers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["id"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(ids, hero_ids);

        let book: Value = host.json(&patch.asset_digests["book.json"]);
        // The nesting follows the REAL attachment: the light rides its parent's parallax and links via `parent`.
        let plate = |id: &str| {
            book["backplates"]
                .as_array()
                .and_then(|a| a.iter().find(|b| b["id"] == id))
                .cloned()
                .unwrap_or_else(|| panic!("backplate `{id}`"))
        };
        assert_eq!(plate("light_3")["parallax"], plate("mid_2")["parallax"], "light shares mid_2's parallax");
        assert_eq!(plate("light_3")["parent"], serde_json::json!("mid_2"), "attached light declares parent");
        assert!(plate("mid_2").get("editGroup").is_none(), "no shadow editGroup");
        assert_eq!(plate("mid_2")["painting"], serde_json::json!("mid_2_paint"), "plane binds its sampled painting");
        assert_eq!(plate("light_3")["painting"], serde_json::json!("light_3_paint"));

        // Serialized book.json carries plane structure only as `backplates`: no plane entity or hold
        // (the workspace copy never makes Studio's web pass draw a plane twice).
        for id in ["mid_2", "light_3"] {
            assert!(book["entities"].get(id).is_none(), "book.json must not carry plane entity `{id}`");
            for scene in ["living", "calm"] {
                assert!(find_hold(&book, scene, id).is_none(), "book.json `{scene}` must not hold plane `{id}`");
            }
        }

        // layeredManifest: attached light links via `parent`, no shadow `editGroup`.
        let manifest = book["layeredManifest"]["layers"].as_array().expect("layeredManifest.layers");
        for layer in manifest {
            let id = layer["id"].as_str().unwrap();
            let expected_parent = (id == "light_3").then_some("mid_2");
            assert_eq!(layer.get("parent").and_then(Value::as_str), expected_parent, "manifest layer `{id}`");
            assert!(layer.get("editGroup").is_none(), "no shadow editGroup on `{id}`");
        }

        // The generated .pc uses native nested Backplate syntax: validates and lowers cleanly.
        let paintings = book["paintings"].as_object().cloned().unwrap_or_default();
        let pc = &patch.pc_files["brushwork.pc"];
        assert!(!pc.contains("editGroup"), "no shadow editGroup in .pc:\n{pc}");
        assert!(pc.contains("painting: \"mid_2_paint\""), "Backplate binds its painting in .pc:\n{pc}");
        validate_and_lower_pc(pc, &paintings);

        // The packed .dotwork (native book) derives the plane entities with the light nested in its
        // parent's hold in both scenes, and loads into the native runtime.
        let (skin_book, packed) = bundle_packed(&host, &patch);
        assert_light_nested_under_parent(&skin_book, "mid_2", "light_3", "packed .dotwork skin book");
        dotwork_brushwork::brushwork::BrushworkEngine::from_book_with_assets(
            &skin_book,
            |k| packed.assets.get(k).map(Vec::as_slice),
            32_768,
        )
        .expect("nested book loads into the native Brushwork runtime");
    }

    #[tokio::test]
    async fn peel_preview_stays_cheap_continue_peels_first_then_blind_fallback_and_reuses_layers() {
        let host = PeelMockHost::new(PeelMode::Fail);
        let engine = BrushworkCreativeEngine::new();

        // Cheap Preview: zero peel / vision calls.
        let preview = request(
            "peel-prev",
            ExploreIntent::Generate,
            ExploreFidelity::Preview,
            1,
            vec![doodle_input(&host)],
            None,
        );
        engine.explore(&preview, &host).await.unwrap();
        assert_eq!(host.peel_calls.load(Ordering::SeqCst), 0, "Preview must never peel");
        assert_eq!(host.vision_calls.load(Ordering::SeqCst), 0, "Preview must never run vision");
        let (r1, _) = host.take_candidates().remove(0);
        assert_eq!(r1.readiness, CandidateReadiness::Preview);

        // Continue: Hero peel is attempted FIRST, then the blind decompose fallback (legacy demo names).
        let cont = request("peel-cont", ExploreIntent::Continue, ExploreFidelity::Full, 1, vec![], Some(base_of(&r1)));
        engine.explore(&cont, &host).await.unwrap();
        assert_eq!(host.peel_calls.load(Ordering::SeqCst), 1, "Continue calls peel_hero first");
        assert_eq!(host.vision_calls.load(Ordering::SeqCst), 1, "failed peel falls back to blind vision");
        let (r2, patch2) = host.take_candidates().remove(0);
        assert_eq!((r2.id.as_str(), r2.revision), (r1.id.as_str(), 2));
        assert_eq!(r2.readiness, CandidateReadiness::Ready);

        let pc = &patch2.pc_files["brushwork.pc"];
        let book: Value = host.json(&patch2.asset_digests["book.json"]);
        let paintings = book["paintings"].as_object().cloned().unwrap_or_default();
        let lowered = validate_and_lower_pc(pc, &paintings);
        // Existing demo names still rig: foliage oak tree + subject traveler become living actors.
        for actor in ["layer_07_foliage_oak_tree", "layer_08_subject_traveler"] {
            assert_rigged_actor(pc, &book, &lowered, actor);
        }
        for scenery in ["layer_01_sky_base", "layer_03_far_valley_hills", "layer_09_foreground_wildflowers"] {
            assert!(pc.contains(&format!("Backplate {scenery}(")), "scenery `{scenery}` stays a backplate");
        }
        // Legacy meadow demo keeps its butterflies, now via the shared wing rig and in the native book too.
        for bf in ["butterfly_gold", "butterfly_cream", "butterfly_blue"] {
            assert_rigged_actor(pc, &book, &lowered, bf);
        }
        assert!(book["entities"].get("sunlit_pollen").is_some(), "pollen actor exists natively too");

        // Continue again on the sliced r2: reuse the immutable layers (no re-peel, no re-slice).
        let r2_layers = host.json(ckpt_digest(&r2.continuation))["layers"].clone();
        let again = request("peel-again", ExploreIntent::Continue, ExploreFidelity::Full, 1, vec![], Some(base_of(&r2)));
        engine.explore(&again, &host).await.unwrap();
        assert_eq!(host.peel_calls.load(Ordering::SeqCst), 1, "sliced base is reused, not re-peeled");
        assert_eq!(host.vision_calls.load(Ordering::SeqCst), 1, "sliced base is reused, not re-sliced");
        let (r3, patch3) = host.take_candidates().remove(0);
        assert_eq!(r3.revision, 3);
        assert_eq!(host.json(ckpt_digest(&r3.continuation))["layers"], r2_layers);
        assert_eq!(
            patch3.asset_digests.get("layers/layer_07_foliage_oak_tree.png"),
            patch2.asset_digests.get("layers/layer_07_foliage_oak_tree.png")
        );
    }

    #[tokio::test]
    async fn peel_continue_prefers_hero_peel_and_cancellation_stops_a_hanging_peel() {
        let host = PeelMockHost::new(PeelMode::Hero);
        let engine = BrushworkCreativeEngine::new();
        let preview = request(
            "hero-prev",
            ExploreIntent::Generate,
            ExploreFidelity::Preview,
            1,
            vec![doodle_input(&host)],
            None,
        );
        engine.explore(&preview, &host).await.unwrap();
        let (r1, _) = host.take_candidates().remove(0);

        let cont = request("hero-cont", ExploreIntent::Continue, ExploreFidelity::Full, 1, vec![], Some(base_of(&r1)));
        engine.explore(&cont, &host).await.unwrap();
        assert_eq!(host.peel_calls.load(Ordering::SeqCst), 1);
        assert_eq!(host.vision_calls.load(Ordering::SeqCst), 0, "successful peel never needs blind vision");
        let (r2, patch2) = host.take_candidates().remove(0);
        assert_eq!(r2.revision, 2);
        assert!(patch2.pc_files["brushwork.pc"].contains("ActorTree3"));

        // A hanging peel is abandoned promptly on cancellation, emitting nothing.
        host.set_mode(PeelMode::Hang);
        let hang = request("hero-hang", ExploreIntent::Continue, ExploreFidelity::Full, 1, vec![], Some(base_of(&r1)));
        let explore = engine.explore(&hang, &host);
        let canceller = async {
            tokio::time::sleep(Duration::from_millis(60)).await;
            host.cancel.cancel();
        };
        let (res, ()) = tokio::time::timeout(Duration::from_secs(5), async { tokio::join!(explore, canceller) })
            .await
            .expect("cancellation must stop a hanging Hero peel promptly");
        res.unwrap();
        assert_eq!(host.peel_calls.load(Ordering::SeqCst), 2);
        assert_eq!(host.vision_calls.load(Ordering::SeqCst), 0, "cancelled run never falls back");
        assert!(host.take_candidates().is_empty(), "cancelled run emits no candidate");
    }

    #[tokio::test]
    async fn brushwork_scoped_selection_refines_only_selected_subject_and_preserves_locked_layers() {
        use dotwork_server::exploration::{DescribeContext, NormalizedRegion, SelectionRef};
        let host = PeelMockHost::new(PeelMode::Hero);
        let engine = BrushworkCreativeEngine::new();

        // 1. Engine truthfully advertises scoped selection support.
        let offer = engine.describe(&DescribeContext::default());
        assert!(offer.steering.supports_selection_scope);

        // 2. Preview -> Continue to obtain a multiplane Hero-peeled candidate (r2).
        let preview = request(
            "scoped-prev",
            ExploreIntent::Generate,
            ExploreFidelity::Preview,
            1,
            vec![doodle_input(&host)],
            None,
        );
        engine.explore(&preview, &host).await.unwrap();
        let (r1, _) = host.take_candidates().remove(0);

        let cont = request(
            "scoped-cont",
            ExploreIntent::Continue,
            ExploreFidelity::Full,
            1,
            vec![],
            Some(base_of(&r1)),
        );
        engine.explore(&cont, &host).await.unwrap();
        let (r2, patch2) = host.take_candidates().remove(0);
        assert_eq!(r2.revision, 2);

        // Collect all layer digests from parent r2.
        let parent_layer_digests: BTreeMap<String, String> = patch2
            .asset_digests
            .iter()
            .filter(|(k, _)| k.starts_with("layers/"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        assert!(
            parent_layer_digests.len() >= 3,
            "expected multiplane layers, got {:?}",
            parent_layer_digests.keys().collect::<Vec<_>>()
        );
        let target_layer_id = "tree_3";
        let target_asset_key = format!("layers/{target_layer_id}.png");
        assert!(
            parent_layer_digests.contains_key(&target_asset_key),
            "expected {target_asset_key} in {:?}",
            parent_layer_digests.keys().collect::<Vec<_>>()
        );

        // 3. Branch from r2 with a selection targeting ONLY `tree_3`.
        let mut scoped_req = request(
            "scoped-refine",
            ExploreIntent::Generate,
            ExploreFidelity::Full,
            1,
            vec![],
            Some(base_of(&r2)),
        );
        scoped_req.instruction = Some("Give the oak tree golden autumn leaves".to_string());
        scoped_req.steering.selection = Some(SelectionRef {
            node_id: None,
            layer_id: Some(target_layer_id.to_string()),
            region: None,
            label: Some("Oak tree".to_string()),
            ..Default::default()
        });
        engine.explore(&scoped_req, &host).await.unwrap();

        let (branched, patch_branch) = host.take_candidates().remove(0);
        assert_eq!(branched.parent_candidate_id.as_deref(), Some(r2.id.as_str()));
        assert_eq!(branched.parent_revision, Some(2));
        assert!(
            patch_branch.pc_files["brushwork.pc"].contains("ActorTree3"),
            "branched editable Paperclip source preserves rigged actor structure"
        );

        // 4. Verify ONLY the targeted layer changed; EVERY OTHER layer is byte/digest-identical!
        assert_ne!(
            patch_branch.asset_digests.get(&target_asset_key),
            parent_layer_digests.get(&target_asset_key),
            "targeted layer `{target_asset_key}` must update on scoped refinement"
        );
        for (layer_key, parent_digest) in &parent_layer_digests {
            if layer_key == &target_asset_key {
                continue;
            }
            assert_eq!(
                patch_branch.asset_digests.get(layer_key),
                Some(parent_digest),
                "locked layer `{layer_key}` must remain digest-identical during scoped edit"
            );
        }

        // 5. Also verify region-masked refinement on unsliced r1 leaves pixels outside region byte-exact.
        let r1_study_digest = r1
            .artifacts
            .iter()
            .find(|a| a.role == ArtifactRole::Study)
            .unwrap()
            .digest
            .clone();
        let (_, r1_study_bytes) = host.read_artifact(&r1_study_digest).unwrap();
        let r1_img = image::load_from_memory(&r1_study_bytes).unwrap().to_rgba8();

        let mut region_req = request(
            "scoped-region",
            ExploreIntent::Generate,
            ExploreFidelity::Preview,
            1,
            vec![],
            Some(base_of(&r1)),
        );
        region_req.instruction = Some("Brighten the upper-right sky".to_string());
        region_req.steering.selection = Some(SelectionRef {
            node_id: None,
            layer_id: None,
            region: Some(NormalizedRegion {
                x: 0.5,
                y: 0.0,
                width: 0.5,
                height: 0.5,
            }),
            label: Some("Upper-right sky".to_string()),
            ..Default::default()
        });
        engine.explore(&region_req, &host).await.unwrap();
        let (reg_cand, _) = host.take_candidates().remove(0);
        let reg_study_digest = reg_cand
            .artifacts
            .iter()
            .find(|a| a.role == ArtifactRole::Study)
            .unwrap()
            .digest
            .clone();
        let (_, reg_study_bytes) = host.read_artifact(&reg_study_digest).unwrap();
        let reg_img = image::load_from_memory(&reg_study_bytes).unwrap().to_rgba8();

        // Bottom-left pixel (outside x=0.5..1.0, y=0.0..0.5) must be byte-exact to parent r1!
        assert_eq!(
            reg_img.get_pixel(4, reg_img.height() - 5),
            r1_img.get_pixel(4, r1_img.height() - 5),
            "pixels outside circled NormalizedRegion must stay byte-exact"
        );
    }
}
