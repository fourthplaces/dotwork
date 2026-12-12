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

        // Verify the actual ZIP bundle contains `portableGpu` + compiled Metal MSL + embedded book!
        let (_mime, zip_bytes) = store
            .exploration_get_artifact(&ws, &playable.digest)
            .expect("artifact readable");
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&zip_bytes)).expect("valid zip");
        let mut manifest_str = String::new();
        use std::io::Read as _;
        archive
            .by_name("bundle.json")
            .expect("bundle.json inside .dotwork")
            .read_to_string(&mut manifest_str)
            .unwrap();
        let manifest: serde_json::Value = serde_json::from_str(&manifest_str).unwrap();
        assert!(
            manifest.get("portableGpu").is_some(),
            "Brushwork candidate MUST carry portableGpu compiled Metal passes for native iOS playback!"
        );
        assert!(manifest.to_string().contains("metalMsl"));
        // Verify the embedded `skin.book` actually loads into the real Metal Brushwork runtime with live brushstrokes!
        let rt_engine = dotwork_runtime::brushwork::BrushworkEngine::from_book_value(
            &manifest["skin"]["book"],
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
            title: Some("Coastal Lighthouse Doodle".to_string()),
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
                    label: Some("Coastal Lighthouse Doodle".to_string()),
                    text: None,
                    candidate_id: None,
                    candidate_revision: None,
                    metadata: None,
                }],
                instruction: Some(
                    "Coastal lighthouse on a pine cliff with a coral sailboat, crescent moon, and gliding gull at twilight".to_string(),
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
                    ("lookPreset".to_string(), json!("gouache studio")),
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
    let rt = dotwork_runtime::brushwork::BrushworkEngine::from_book_value(book_val, 32_768).unwrap();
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
    let look_preset = manifest["skin"]["book"]["look"]["preset"]
        .as_str()
        .expect("book.look.preset must be emitted");
    assert!(
        matches!(
            look_preset,
            "gouache studio"
                | "watercolour"
                | "oil on linen"
                | "oil framed"
                | "oil painting"
                | "gallery oil"
                | "impasto"
                | "sumi-e"
                | "fine gouache"
                | "pointillist"
        ),
        "Unexpected look.preset: {look_preset}"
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
    assert!(
        live_res["payload"]["look"]["preset"].is_string(),
        "Live compiled brushwork payload must hydrate book.look from assets/book.json! got: {}",
        live_res["payload"]["look"]
    );
}
