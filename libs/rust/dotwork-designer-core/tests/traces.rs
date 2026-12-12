use dotwork_designer_core::{
    canonical_node_eq, decide_escape, format_shortcut_label, search_quick_find,
    transition_edit_session, transition_keymap, transition_selection, transition_tool,
    validate_hit_fence, CanvasToolEvent, CanvasToolState, CommandBindingDescriptor, CommandEnv,
    EditSessionEvent, EditSessionState, EscapeContext, EscapeDecision, HitFence,
    KeymapTransitionEvent, NodeRef, QuickFindItem, SelectionContext, SelectionEvent,
    SelectionState,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct EscapeFixtureFile {
    cases: Vec<EscapeCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EscapeCase {
    name: String,
    ctx: EscapeContext,
    expected: EscapeDecision,
}

#[derive(Deserialize)]
struct SelectionFixtureFile {
    traces: Vec<SelectionTrace>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SelectionTrace {
    name: String,
    #[serde(default)]
    ctx: SelectionContext,
    steps: Vec<SelectionStep>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SelectionStep {
    event: SelectionEvent,
    expect_entity_ids: Vec<String>,
    expect_primary: Option<String>,
    #[serde(default)]
    expect_scope_depth: Option<usize>,
    #[serde(default)]
    expect_marquee_origin_empty: Option<bool>,
    #[serde(default)]
    expect_selected_ref_mount_path: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GestureFixtureFile {
    tool_traces: Vec<ToolTrace>,
    fence_cases: Vec<FenceCase>,
}

#[derive(Deserialize)]
struct ToolTrace {
    name: String,
    steps: Vec<ToolStep>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ToolStep {
    event: CanvasToolEvent,
    expect_mode: String,
}

#[derive(Deserialize)]
struct FenceCase {
    name: String,
    expected: HitFence,
    incoming: HitFence,
    accept: bool,
}

#[test]
fn replay_escape_unwind_fixtures() {
    let raw = include_str!("fixtures/escape_unwind.json");
    let file: EscapeFixtureFile = serde_json::from_str(raw).expect("valid escape fixture json");
    for case in file.cases {
        let actual = decide_escape(&case.ctx);
        assert_eq!(
            actual, case.expected,
            "escape fixture '{}' failed",
            case.name
        );
    }
}

#[test]
fn replay_selection_and_marquee_fixtures() {
    let raw = include_str!("fixtures/selection_and_marquee.json");
    let file: SelectionFixtureFile =
        serde_json::from_str(raw).expect("valid selection fixture json");
    for trace in file.traces {
        let mut state = SelectionState::default();
        for (idx, step) in trace.steps.into_iter().enumerate() {
            let res = transition_selection(&state, step.event, &trace.ctx);
            state = res.state;
            assert_eq!(
                state.entity_ids, step.expect_entity_ids,
                "trace '{}' step {} entity_ids mismatch",
                trace.name, idx
            );
            assert_eq!(
                state.entity_id, step.expect_primary,
                "trace '{}' step {} primary mismatch",
                trace.name, idx
            );
            if let Some(depth) = step.expect_scope_depth {
                assert_eq!(
                    state.scope_stack.len(),
                    depth,
                    "trace '{}' step {} scope depth mismatch",
                    trace.name,
                    idx
                );
            }
            if step.expect_marquee_origin_empty == Some(true) {
                assert!(
                    state.marquee_origin.is_none(),
                    "trace '{}' step {} expected marquee_origin to be None",
                    trace.name,
                    idx
                );
            }
            if let Some(ref mp) = step.expect_selected_ref_mount_path {
                assert_eq!(
                    state.selected_ref.as_ref().map(|r| &r.mount_path),
                    Some(mp),
                    "trace '{}' step {} mountPath mismatch",
                    trace.name,
                    idx
                );
            }
        }
    }
}

#[test]
fn replay_gesture_and_fence_fixtures() {
    let raw = include_str!("fixtures/gesture_and_fence.json");
    let file: GestureFixtureFile = serde_json::from_str(raw).expect("valid gesture fixture json");

    for trace in file.tool_traces {
        let mut state = CanvasToolState::Idle;
        for (idx, step) in trace.steps.into_iter().enumerate() {
            state = transition_tool(&state, step.event);
            let mode_val = serde_json::to_value(&state).unwrap();
            let mode = mode_val.get("mode").and_then(|v| v.as_str()).unwrap_or("");
            assert_eq!(
                mode, step.expect_mode,
                "tool trace '{}' step {} mode mismatch",
                trace.name, idx
            );
        }
    }

    for case in file.fence_cases {
        let actual = validate_hit_fence(&case.expected, &case.incoming);
        assert_eq!(
            actual, case.accept,
            "fence case '{}' failed",
            case.name
        );
    }
}

#[test]
fn canonical_node_eq_distinguishes_repeated_instances_and_mount_paths() {
    let inst_a = NodeRef {
        target_id: "html".into(),
        surface_id: "main".into(),
        mount_path: vec!["mount-1".into()],
        runtime_id: "inst-a::btn".into(),
        virt_id: Some("virt-a".into()),
        source_id: Some("btn".into()),
        source_file: Some("ui.pc".into()),
        instance_path: Some(vec!["inst-a".into()]),
        component_ref: None,
        slot_name: None,
        slot_state: None,
        owner_virt_id: None,
    };
    let inst_b = NodeRef {
        runtime_id: "inst-b::btn".into(),
        virt_id: Some("virt-b".into()),
        instance_path: Some(vec!["inst-b".into()]),
        ..inst_a.clone()
    };
    let diff_mount = NodeRef {
        mount_path: vec!["mount-2".into()],
        ..inst_a.clone()
    };
    assert!(canonical_node_eq(&inst_a, &inst_a));
    assert!(!canonical_node_eq(&inst_a, &inst_b));
    assert!(!canonical_node_eq(&inst_a, &diff_mount));
}

#[derive(Deserialize)]
struct EditSessionFixtureFile {
    traces: Vec<EditSessionTrace>,
}

#[derive(Deserialize)]
struct EditSessionTrace {
    name: String,
    steps: Vec<EditSessionStep>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EditSessionStep {
    event: EditSessionEvent,
    expect_active_edit_id: Option<String>,
    #[serde(default)]
    expect_dirty: Option<bool>,
    expect_effect_kinds: Vec<String>,
}

#[test]
fn replay_edit_session_fixtures() {
    let raw = include_str!("fixtures/edit_session.json");
    let file: EditSessionFixtureFile =
        serde_json::from_str(raw).expect("valid edit_session fixture json");
    for trace in file.traces {
        let mut state = EditSessionState::default();
        for (idx, step) in trace.steps.into_iter().enumerate() {
            let res = transition_edit_session(&state, step.event);
            state = res.state;
            let actual_id = state.active.as_ref().map(|a| a.edit_id.clone());
            assert_eq!(
                actual_id, step.expect_active_edit_id,
                "edit trace '{}' step {} active editId mismatch",
                trace.name, idx
            );
            if let Some(exp_dirty) = step.expect_dirty {
                assert_eq!(
                    state.active.as_ref().map(|a| a.dirty),
                    Some(exp_dirty),
                    "edit trace '{}' step {} dirty mismatch",
                    trace.name, idx
                );
            }
            let actual_kinds: Vec<String> = res
                .effects
                .iter()
                .map(|eff| {
                    serde_json::to_value(eff)
                        .unwrap()
                        .get("kind")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string()
                })
                .collect();
            assert_eq!(
                actual_kinds, step.expect_effect_kinds,
                "edit trace '{}' step {} effects mismatch",
                trace.name, idx
            );
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommandsFixtureFile {
    format_cases: Vec<FormatCase>,
    commands: Vec<CommandBindingDescriptor>,
    keymap_traces: Vec<KeymapTrace>,
    quick_find_items: Vec<QuickFindItem>,
    quick_find_queries: Vec<QuickFindQueryCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FormatCase {
    shortcut: String,
    is_mac: bool,
    hold: bool,
    expected: String,
}

#[derive(Deserialize)]
struct KeymapTrace {
    name: String,
    steps: Vec<KeymapStep>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeymapStep {
    env: CommandEnv,
    event: KeymapTransitionEvent,
    expect_decision_kind: String,
    #[serde(default)]
    expect_command_id: Option<String>,
    expect_active_holds: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QuickFindQueryCase {
    query: String,
    expect_top_id: String,
    #[serde(default)]
    expect_count: Option<usize>,
    #[serde(default)]
    expect_min_count: Option<usize>,
}

#[test]
fn replay_commands_and_quickfind_fixtures() {
    let raw = include_str!("fixtures/commands_and_quickfind.json");
    let file: CommandsFixtureFile =
        serde_json::from_str(raw).expect("valid commands_and_quickfind fixture json");

    for fc in &file.format_cases {
        assert_eq!(
            format_shortcut_label(&fc.shortcut, fc.is_mac, fc.hold),
            fc.expected,
            "format_shortcut_label mismatch for {}",
            fc.shortcut
        );
    }

    for trace in &file.keymap_traces {
        let mut active_holds: Vec<String> = Vec::new();
        for (idx, step) in trace.steps.iter().enumerate() {
            let res = transition_keymap(&active_holds, &file.commands, &step.env, step.event.clone());
            active_holds = res.active_holds;
            let dec_val = serde_json::to_value(&res.decision).unwrap();
            let actual_kind = dec_val.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            assert_eq!(
                actual_kind, step.expect_decision_kind,
                "keymap trace '{}' step {} decision mismatch",
                trace.name, idx
            );
            if let Some(ref exp_cmd) = step.expect_command_id {
                let actual_cmd = dec_val.get("commandId").and_then(|v| v.as_str());
                assert_eq!(
                    actual_cmd,
                    Some(exp_cmd.as_str()),
                    "keymap trace '{}' step {} commandId mismatch",
                    trace.name, idx
                );
            }
            assert_eq!(
                active_holds, step.expect_active_holds,
                "keymap trace '{}' step {} activeHolds mismatch",
                trace.name, idx
            );
        }
    }

    for q in &file.quick_find_queries {
        let hits = search_quick_find(&file.quick_find_items, &q.query);
        assert!(
            !hits.is_empty(),
            "quickfind query '{}' returned no results",
            q.query
        );
        assert_eq!(
            hits[0].id, q.expect_top_id,
            "quickfind query '{}' top hit mismatch",
            q.query
        );
        if let Some(c) = q.expect_count {
            assert_eq!(hits.len(), c, "quickfind query '{}' count mismatch", q.query);
        }
        if let Some(min_c) = q.expect_min_count {
            assert!(
                hits.len() >= min_c,
                "quickfind query '{}' expected >= {min_c} hits, got {}",
                q.query,
                hits.len()
            );
        }
    }
}

#[derive(Deserialize)]
struct ExplorationFixtureFile {
    traces: Vec<ExplorationTrace>,
}

#[derive(Deserialize)]
struct ExplorationTrace {
    name: String,
    steps: Vec<ExplorationStep>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExplorationStep {
    event: dotwork_designer_core::ExplorationUiEvent,
    #[serde(default)]
    expect_selected_target_id: Option<String>,
    #[serde(default)]
    expect_active_generation: Option<u64>,
    #[serde(default)]
    expect_slot0_status: Option<dotwork_designer_core::ExplorationSlotStatus>,
    #[serde(default)]
    expect_focused_revision: Option<u32>,
    #[serde(default)]
    expect_pending_upgrade: Option<bool>,
    #[serde(default)]
    expect_live_control_ids: Option<Vec<String>>,
    #[serde(default)]
    expect_reroll_control_ids: Option<Vec<String>>,
    #[serde(default)]
    build_request_options: Option<dotwork_designer_core::BuildStartRequestOptions>,
    #[serde(default)]
    expect_request_lock_checkpoint: Option<String>,
    #[serde(default)]
    expect_request_reroll_control_keys: Option<Vec<String>>,
    #[serde(default)]
    expect_request_interpretation_override: Option<String>,
}

#[test]
fn replay_exploration_session_fixtures() {
    let raw = include_str!("fixtures/exploration_session.json");
    let file: ExplorationFixtureFile =
        serde_json::from_str(raw).expect("valid exploration_session fixture json");

    for trace in file.traces {
        let mut state = dotwork_designer_core::ExplorationUiState::default();
        for (idx, step) in trace.steps.into_iter().enumerate() {
            state = dotwork_designer_core::transition_exploration(&state, step.event);

            if let Some(exp_tid) = step.expect_selected_target_id {
                assert_eq!(
                    state.selected_target_id.as_deref(),
                    Some(exp_tid.as_str()),
                    "trace '{}' step {} targetId",
                    trace.name,
                    idx
                );
            }
            if let Some(exp_gen) = step.expect_active_generation {
                assert_eq!(
                    state.active_generation, exp_gen,
                    "trace '{}' step {} generation",
                    trace.name, idx
                );
            }
            if let Some(exp_s0) = step.expect_slot0_status {
                assert_eq!(
                    state.slots.first().map(|s| s.status),
                    Some(exp_s0),
                    "trace '{}' step {} slot0 status",
                    trace.name,
                    idx
                );
            }
            if let Some(exp_rev) = step.expect_focused_revision {
                let actual = dotwork_designer_core::select_focused_candidate(&state)
                    .map(|c| c.revision);
                assert_eq!(
                    actual,
                    Some(exp_rev),
                    "trace '{}' step {} focused revision",
                    trace.name,
                    idx
                );
            }
            if let Some(exp_up) = step.expect_pending_upgrade {
                let cid = state
                    .focused_candidate_id
                    .as_deref()
                    .expect("focused candidate for pending upgrade");
                assert_eq!(
                    dotwork_designer_core::select_candidate_has_pending_upgrade(&state, cid),
                    exp_up,
                    "trace '{}' step {} pending upgrade",
                    trace.name,
                    idx
                );
            }
            if let Some(exp_live) = step.expect_live_control_ids {
                let knobs = dotwork_designer_core::select_active_chat_controls(&state);
                let live_ids: Vec<String> = knobs.live.into_iter().map(|c| c.id).collect();
                assert_eq!(
                    live_ids, exp_live,
                    "trace '{}' step {} live controls",
                    trace.name, idx
                );
            }
            if let Some(exp_reroll) = step.expect_reroll_control_ids {
                let knobs = dotwork_designer_core::select_active_chat_controls(&state);
                let reroll_ids: Vec<String> = knobs.reroll.into_iter().map(|c| c.id).collect();
                assert_eq!(
                    reroll_ids, exp_reroll,
                    "trace '{}' step {} reroll controls",
                    trace.name, idx
                );
            }
            if let Some(opts) = step.build_request_options {
                let req = dotwork_designer_core::select_build_start_request(&state, &opts)
                    .expect("build start request");
                if let Some(exp_lock) = step.expect_request_lock_checkpoint {
                    assert_eq!(
                        req.steering.lock_checkpoint.as_deref(),
                        Some(exp_lock.as_str())
                    );
                }
                if let Some(exp_keys) = step.expect_request_reroll_control_keys {
                    let keys: Vec<String> = req.controls.keys().cloned().collect();
                    assert_eq!(keys, exp_keys);
                }
                if let Some(exp_interp) = step.expect_request_interpretation_override {
                    assert_eq!(
                        req.interpretation_override.as_deref(),
                        Some(exp_interp.as_str())
                    );
                }
            }
        }
    }
}

// ============================================================================
// Seam 2: workspace shell (`transition_workspace`)
// ============================================================================

use dotwork_designer_core::{
    transition_workspace, workspace_command_bindings, CommandWhen, PcFileEntry, PcInspectedNode,
    Point2D, ServerCommand, ServerInvalidationReason, StageRect, StageSize, StageSurfaceKind,
    WorkspaceEffect, WorkspaceEvent, WorkspaceInflight, WorkspaceState, WorkspaceTool,
    WorkspaceTransitionResult, ZoomDirection, DEFAULT_STAGE_ZOOM, MAX_STAGE_ZOOM, MIN_STAGE_ZOOM,
};
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Deserialize)]
struct WorkspaceFixtureFile {
    traces: Vec<WorkspaceTrace>,
}

#[derive(Deserialize)]
struct WorkspaceTrace {
    name: String,
    initial: Value,
    steps: Vec<WorkspaceStep>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceStep {
    event: Value,
    expected_state: Value,
    expected_effects: Value,
    #[serde(default)]
    expected_key_handled: Option<bool>,
}

fn ws(state: Value) -> WorkspaceState {
    serde_json::from_value(state).expect("valid WorkspaceState json")
}

#[test]
fn replay_workspace_session_fixtures() {
    let raw = include_str!("fixtures/workspace_session.json");
    let file: WorkspaceFixtureFile =
        serde_json::from_str(raw).expect("valid workspace_session fixture json");
    assert!(!file.traces.is_empty(), "workspace fixture has no traces");

    for trace in file.traces {
        let mut state: WorkspaceState = serde_json::from_value(trace.initial.clone())
            .unwrap_or_else(|e| panic!("trace '{}' initial state: {e}", trace.name));
        for (idx, step) in trace.steps.into_iter().enumerate() {
            let ctx = format!("workspace trace '{}' step {}", trace.name, idx);
            let event: WorkspaceEvent = serde_json::from_value(step.event.clone())
                .unwrap_or_else(|e| panic!("{ctx}: event decode: {e}"));
            let event_rt: WorkspaceEvent =
                serde_json::from_value(serde_json::to_value(&event).unwrap()).unwrap();
            assert_eq!(event_rt, event, "{ctx}: event wire round-trip");

            let res = transition_workspace(&state, event);

            // Exact, full next state: same key set and identical JSON values.
            let actual_state = serde_json::to_value(&res.state).unwrap();
            {
                let actual_keys: BTreeSet<String> =
                    actual_state.as_object().unwrap().keys().cloned().collect();
                let expected_keys: BTreeSet<String> = step
                    .expected_state
                    .as_object()
                    .unwrap_or_else(|| panic!("{ctx}: expectedState must be an object"))
                    .keys()
                    .cloned()
                    .collect();
                assert_eq!(
                    actual_keys, expected_keys,
                    "{ctx}: expectedState must list every field"
                );
            }
            assert_eq!(actual_state, step.expected_state, "{ctx}: state json mismatch");
            let expected_state: WorkspaceState = serde_json::from_value(step.expected_state)
                .unwrap_or_else(|e| panic!("{ctx}: expectedState decode: {e}"));
            assert_eq!(res.state, expected_state, "{ctx}: state mismatch");

            // Exact effects.
            assert_eq!(
                serde_json::to_value(&res.effects).unwrap(),
                step.expected_effects,
                "{ctx}: effects json mismatch"
            );
            let expected_effects: Vec<WorkspaceEffect> =
                serde_json::from_value(step.expected_effects)
                    .unwrap_or_else(|e| panic!("{ctx}: expectedEffects decode: {e}"));
            assert_eq!(res.effects, expected_effects, "{ctx}: effects mismatch");

            assert_eq!(res.changed, res.state != state, "{ctx}: changed flag");
            if let Some(handled) = step.expected_key_handled {
                assert_eq!(res.key_handled, handled, "{ctx}: keyHandled");
            }

            let res_rt: WorkspaceTransitionResult =
                serde_json::from_str(&serde_json::to_string(&res).unwrap()).unwrap();
            assert_eq!(res_rt, res, "{ctx}: result wire round-trip");

            state = res.state;
        }
    }
}

#[test]
fn workspace_defaults_and_wire_tags() {
    let d = ws(json!({}));
    assert_eq!(d, WorkspaceState::default());
    let v = serde_json::to_value(&d).unwrap();
    assert_eq!(v["sessionId"], Value::Null);
    assert_eq!(v["activeSurfaceKind"], json!("dotwork/brushwork"));
    assert_eq!(v["stageZoom"], json!(DEFAULT_STAGE_ZOOM));
    assert_eq!(v["stagePan"], json!({"x": 0.0, "y": 0.0}));
    assert_eq!(v["stageViewport"], json!({"width": 0.0, "height": 0.0}));
    assert_eq!(v["leftTab"], json!("layers"));
    assert_eq!(v["leftPanelOpen"], json!(true));
    assert_eq!(v["rightPanelOpen"], json!(true));
    assert_eq!(v["activeTool"], json!("select"));
    assert_eq!(
        v["inflight"],
        json!({"files": null, "tree": null, "history": null, "inspect": null})
    );
    assert_eq!(d.effective_tool(), WorkspaceTool::Select);
    let held = WorkspaceState {
        active_tool: WorkspaceTool::Box,
        tool_override: Some(WorkspaceTool::Hand),
        ..WorkspaceState::default()
    };
    assert_eq!(held.effective_tool(), WorkspaceTool::Hand);

    assert_eq!(
        serde_json::to_value(&WorkspaceEvent::StageZoomReset).unwrap(),
        json!({"type": "stageZoomReset"})
    );
    assert_eq!(
        serde_json::to_value(&WorkspaceEvent::InspectTargetChanged {
            virt_id: Some("n".into())
        })
        .unwrap(),
        json!({"type": "inspectTargetChanged", "virtId": "n"})
    );
    assert_eq!(
        serde_json::to_value(&WorkspaceEffect::ApplyPcTree { request_id: 3 }).unwrap(),
        json!({"kind": "applyPcTree", "requestId": 3})
    );
    assert_eq!(
        serde_json::to_value(&WorkspaceEffect::DispatchServerCommand {
            session_id: "s".into(),
            command: ServerCommand::Undo,
        })
        .unwrap(),
        json!({"kind": "dispatchServerCommand", "sessionId": "s", "command": "undo"})
    );
    for (kind, wire) in [
        (StageSurfaceKind::Html, "html"),
        (StageSurfaceKind::Brushwork, "dotwork/brushwork"),
        (StageSurfaceKind::SwiftUi, "swiftui"),
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(wire));
        assert_eq!(kind.as_str(), wire);
    }

    let unknown: ServerInvalidationReason =
        serde_json::from_value(json!("agent_frame_started")).unwrap();
    assert_eq!(
        unknown,
        ServerInvalidationReason::Other("agent_frame_started".into())
    );
    assert!(!unknown.invalidates_document());
    assert_eq!(serde_json::to_value(&unknown).unwrap(), json!("agent_frame_started"));
    let reverted: ServerInvalidationReason =
        serde_json::from_value(json!("reconcile_reverted")).unwrap();
    assert_eq!(reverted, ServerInvalidationReason::ReconcileReverted);
    assert!(reverted.invalidates_document());

    let res = transition_workspace(&d, WorkspaceEvent::LeftPanelToggled);
    let rv = serde_json::to_value(&res).unwrap();
    assert!(rv.get("state").is_some());
    assert_eq!(rv["effects"], json!([]));
    assert_eq!(rv["changed"], json!(true));
    assert_eq!(rv["keyHandled"], json!(false));
}

#[test]
fn workspace_command_bindings_cover_tool_and_zoom_shortcuts() {
    let cmds = workspace_command_bindings();
    let summary: Vec<(&str, &str, Vec<String>, bool)> = cmds
        .iter()
        .map(|c| (c.id.as_str(), c.shortcut.as_str(), c.aliases.clone(), c.hold))
        .collect();
    let expected: Vec<(&str, &str, Vec<String>, bool)> = vec![
        ("tool.select", "V", Vec::new(), false),
        ("tool.hand", "H", Vec::new(), false),
        ("tool.box", "R", Vec::new(), false),
        ("tool.text", "T", Vec::new(), false),
        ("tool.hand_temporary", "Space", Vec::new(), true),
        ("view.zoom_in", "Mod+=", vec!["Mod++".to_string()], false),
        ("view.zoom_out", "Mod+-", Vec::new(), false),
        ("view.zoom_reset", "Mod+0", Vec::new(), false),
    ];
    assert_eq!(summary, expected);
    assert!(cmds.iter().all(|c| c.when == CommandWhen::Canvas));
}

#[test]
fn workspace_zoom_clamps_to_bounds_and_ignores_non_finite_input() {
    let mut s = WorkspaceState::default();
    for _ in 0..64 {
        s = transition_workspace(
            &s,
            WorkspaceEvent::StageZoomStepped {
                direction: ZoomDirection::In,
                anchor: Some(Point2D { x: 10.0, y: 20.0 }),
            },
        )
        .state;
    }
    assert_eq!(s.stage_zoom, MAX_STAGE_ZOOM);
    let at_max = transition_workspace(
        &s,
        WorkspaceEvent::StageZoomStepped {
            direction: ZoomDirection::In,
            anchor: None,
        },
    );
    assert!(!at_max.changed);
    for _ in 0..128 {
        s = transition_workspace(
            &s,
            WorkspaceEvent::StageZoomStepped {
                direction: ZoomDirection::Out,
                anchor: Some(Point2D { x: 10.0, y: 20.0 }),
            },
        )
        .state;
    }
    assert_eq!(s.stage_zoom, MIN_STAGE_ZOOM);
    assert!(s.stage_pan.x.is_finite() && s.stage_pan.y.is_finite());

    let ignored = [
        WorkspaceEvent::StageViewportCommitted {
            zoom: f64::NAN,
            pan: Point2D { x: 0.0, y: 0.0 },
        },
        WorkspaceEvent::StageViewportCommitted {
            zoom: 0.0,
            pan: Point2D { x: 0.0, y: 0.0 },
        },
        WorkspaceEvent::StageViewportCommitted {
            zoom: 2.0,
            pan: Point2D {
                x: f64::INFINITY,
                y: 0.0,
            },
        },
        WorkspaceEvent::StageViewportResized {
            width: -1.0,
            height: 10.0,
        },
        WorkspaceEvent::StageViewportResized {
            width: f64::NAN,
            height: 10.0,
        },
        WorkspaceEvent::StageZoomFit {
            content: StageRect {
                x: f64::NAN,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            },
        },
        // Fit needs a known (non-zero) viewport.
        WorkspaceEvent::StageZoomFit {
            content: StageRect {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            },
        },
    ];
    for ev in ignored {
        let r = transition_workspace(&s, ev.clone());
        assert!(!r.changed, "expected {ev:?} to be ignored");
        assert!(r.effects.is_empty());
    }

    // A non-finite anchor falls back to the viewport center (100, 50).
    let mut c = WorkspaceState {
        stage_zoom: 1.0,
        stage_viewport: StageSize {
            width: 200.0,
            height: 100.0,
        },
        ..WorkspaceState::default()
    };
    let r = transition_workspace(
        &c,
        WorkspaceEvent::StageZoomStepped {
            direction: ZoomDirection::In,
            anchor: Some(Point2D {
                x: f64::NAN,
                y: 5.0,
            }),
        },
    );
    assert_eq!(r.state.stage_zoom, 1.25);
    assert_eq!(r.state.stage_pan, Point2D { x: -25.0, y: -12.5 });

    // A corrupt stored zoom is treated as 100%.
    c.stage_zoom = f64::NAN;
    let r = transition_workspace(
        &c,
        WorkspaceEvent::StageZoomStepped {
            direction: ZoomDirection::In,
            anchor: None,
        },
    );
    assert_eq!(r.state.stage_zoom, 1.25);
    assert_eq!(r.state.stage_pan, Point2D { x: -25.0, y: -12.5 });
}

#[test]
fn workspace_style_edit_requires_session_inspected_node_and_path() {
    let node = json!({"virtId": "v1", "activeStyles": {}, "authoredStyles": {}});
    let edit = || WorkspaceEvent::PcStyleEdited {
        property: "color".into(),
        value: "blue".into(),
    };
    let offline = ws(json!({
        "activePcPath": "a.pc", "activeSurfaceKind": "html",
        "inspectTarget": "v1", "inspectedNode": node.clone()
    }));
    let no_node = ws(json!({"sessionId": "s1", "activePcPath": "a.pc", "activeSurfaceKind": "html"}));
    let no_path = ws(json!({
        "sessionId": "s1", "activeSurfaceKind": "html",
        "inspectTarget": "v1", "inspectedNode": node.clone()
    }));
    for (label, s) in [("offline", &offline), ("no node", &no_node), ("no path", &no_path)] {
        let r = transition_workspace(s, edit());
        assert!(!r.changed && r.effects.is_empty(), "{label}: edit must be a no-op");
    }

    let ok = ws(json!({
        "sessionId": "s1", "activePcPath": "a.pc", "activeSurfaceKind": "html",
        "inspectTarget": "v1", "inspectedNode": node
    }));
    let r = transition_workspace(
        &ok,
        WorkspaceEvent::PcStyleEdited {
            property: String::new(),
            value: "x".into(),
        },
    );
    assert!(!r.changed && r.effects.is_empty(), "empty property must be a no-op");

    let r = transition_workspace(&ok, edit());
    assert_eq!(
        r.effects,
        vec![WorkspaceEffect::MutatePcStyle {
            request_id: 1,
            session_id: "s1".into(),
            path: "a.pc".into(),
            element_id: "v1".into(),
            property: "color".into(),
            value: "blue".into(),
        }]
    );
}

#[test]
fn workspace_failed_edit_for_previous_target_leaves_current_inspector_untouched() {
    let s = ws(json!({
        "sessionId": "s1", "activePcPath": "a.pc", "activeSurfaceKind": "html",
        "inspectTarget": "v1",
        "inspectedNode": {"virtId": "v1", "activeStyles": {"color": "red"}, "authoredStyles": {"color": "red"}}
    }));
    let s = transition_workspace(
        &s,
        WorkspaceEvent::PcStyleEdited {
            property: "color".into(),
            value: "blue".into(),
        },
    )
    .state;
    let s = transition_workspace(
        &s,
        WorkspaceEvent::InspectTargetChanged {
            virt_id: Some("v2".into()),
        },
    )
    .state;
    assert_eq!(s.inflight.inspect, Some(2));
    let v2: PcInspectedNode = serde_json::from_value(json!({
        "virtId": "v2", "activeStyles": {"color": "green"}, "authoredStyles": {}
    }))
    .unwrap();
    let s = transition_workspace(
        &s,
        WorkspaceEvent::InspectedNodeSynced {
            request_id: 2,
            node: Some(v2.clone()),
        },
    )
    .state;
    assert_eq!(s.inspected_node.as_ref(), Some(&v2));

    let r = transition_workspace(
        &s,
        WorkspaceEvent::PcStyleEditFailed {
            request_id: 1,
            message: Some("boom".into()),
        },
    );
    assert_eq!(r.state.inspected_node.as_ref(), Some(&v2));
    assert!(r.state.pending_style_edits.is_empty());
    assert_eq!(
        r.effects,
        vec![WorkspaceEffect::StyleEditReverted {
            request_id: 1,
            virt_id: "v1".into(),
            property: "color".into(),
            message: Some("boom".into()),
        }]
    );
}

#[test]
fn workspace_tree_response_adopts_server_entry_before_files_arrive() {
    let r1 = transition_workspace(
        &WorkspaceState::default(),
        WorkspaceEvent::SessionConnected {
            session_id: "s1".into(),
            rev: 0,
            active_pc_path: None,
            target: Some("html".into()),
        },
    );
    assert_eq!(r1.state.inflight.tree, Some(2));
    let r2 = transition_workspace(
        &r1.state,
        WorkspaceEvent::PcTreeSynced {
            request_id: 2,
            entry: "ui/x.pc".into(),
            target: "html".into(),
        },
    );
    assert_eq!(r2.state.active_pc_path.as_deref(), Some("ui/x.pc"));
    assert_eq!(r2.effects, vec![WorkspaceEffect::ApplyPcTree { request_id: 2 }]);

    let r3 = transition_workspace(
        &r2.state,
        WorkspaceEvent::PcFilesSynced {
            request_id: 1,
            files: vec![
                PcFileEntry {
                    path: "a.pc".into(),
                    label: String::new(),
                    target: String::new(),
                },
                PcFileEntry {
                    path: "ui/x.pc".into(),
                    label: "X".into(),
                    target: "html".into(),
                },
            ],
        },
    );
    assert_eq!(r3.state.active_pc_path.as_deref(), Some("ui/x.pc"));
    assert!(r3.effects.is_empty());
    assert_eq!(r3.state.surface_revision, r2.state.surface_revision);
    assert_eq!(
        r3.state.pc_files[0],
        PcFileEntry {
            path: "a.pc".into(),
            label: "a.pc".into(),
            target: "html".into(),
        }
    );
}

#[test]
fn workspace_reconnect_same_file_keeps_inspect_target_and_refetches() {
    let s = ws(json!({
        "sessionId": "s1", "serverRev": 7, "activePcPath": "ui/a.pc", "activeSurfaceKind": "html",
        "inspectTarget": "n1",
        "inspectedNode": {"virtId": "n1", "activeStyles": {"color": "red"}, "authoredStyles": {}},
        "pendingStyleEdits": [{"requestId": 3, "virtId": "n1", "property": "color", "value": "red"}],
        "canUndo": true, "nextRequestId": 3, "inflight": {"files": 1}
    }));
    let r = transition_workspace(
        &s,
        WorkspaceEvent::SessionConnected {
            session_id: "s1".into(),
            rev: 2,
            active_pc_path: Some("ui/a.pc".into()),
            target: Some("html".into()),
        },
    );
    assert_eq!(r.state.session_id.as_deref(), Some("s1"));
    assert_eq!(r.state.server_rev, 2);
    assert_eq!(r.state.inspect_target.as_deref(), Some("n1"));
    assert!(r.state.inspected_node.is_none());
    assert!(r.state.pending_style_edits.is_empty());
    assert!(!r.state.can_undo);
    assert_eq!(r.state.surface_revision, 1);
    assert_eq!(
        r.state.inflight,
        WorkspaceInflight {
            files: Some(4),
            tree: Some(5),
            history: Some(6),
            inspect: Some(7),
        }
    );
    assert_eq!(
        r.effects,
        vec![
            WorkspaceEffect::RefreshPcFiles {
                request_id: 4,
                session_id: "s1".into(),
            },
            WorkspaceEffect::RefreshPcTree {
                request_id: 5,
                session_id: "s1".into(),
                entry: Some("ui/a.pc".into()),
            },
            WorkspaceEffect::RefreshHistory {
                request_id: 6,
                session_id: "s1".into(),
            },
            WorkspaceEffect::InspectPcNode {
                request_id: 7,
                session_id: "s1".into(),
                path: "ui/a.pc".into(),
                virt_id: "n1".into(),
            },
        ]
    );
}

#[test]
fn workspace_new_session_for_other_project_does_not_inherit_files_path_or_target() {
    let s = ws(json!({
        "sessionId": "s1", "activePcPath": "ui/a.pc", "activeSurfaceKind": "html",
        "pcFiles": [{"path": "ui/a.pc", "label": "A", "target": "html"}],
        "inspectTarget": "n1"
    }));
    // Same filename, different session/project.
    let r = transition_workspace(
        &s,
        WorkspaceEvent::SessionConnected {
            session_id: "s2".into(),
            rev: 0,
            active_pc_path: Some("ui/a.pc".into()),
            target: Some("html".into()),
        },
    );
    assert!(r.state.pc_files.is_empty());
    assert_eq!(r.state.active_pc_path.as_deref(), Some("ui/a.pc"));
    assert!(r.state.inspect_target.is_none());
    assert!(!r
        .effects
        .iter()
        .any(|e| matches!(e, WorkspaceEffect::InspectPcNode { .. })));

    // No path supplied: nothing inherited either.
    let r = transition_workspace(
        &s,
        WorkspaceEvent::SessionConnected {
            session_id: "s2".into(),
            rev: 0,
            active_pc_path: None,
            target: None,
        },
    );
    assert!(r.state.active_pc_path.is_none());
    assert!(r.state.pc_files.is_empty());
    assert!(r.state.inspect_target.is_none());
    assert!(r.effects.contains(&WorkspaceEffect::RefreshPcTree {
        request_id: 2,
        session_id: "s2".into(),
        entry: None,
    }));
}

fn edit_state() -> WorkspaceState {
    ws(json!({
        "sessionId": "s1", "serverRev": 1, "activePcPath": "a.pc", "activeSurfaceKind": "html",
        "inspectTarget": "v1",
        "inspectedNode": {"virtId": "v1", "activeStyles": {"color": "red", "gap": "1px"},
                          "authoredStyles": {"color": "red", "gap": "1px"}}
    }))
}

fn edit(s: &WorkspaceState, property: &str, value: &str) -> WorkspaceState {
    transition_workspace(
        s,
        WorkspaceEvent::PcStyleEdited {
            property: property.into(),
            value: value.into(),
        },
    )
    .state
}

#[test]
fn workspace_commit_of_newer_edit_retires_older_same_key_so_late_failure_keeps_new_value() {
    let s = edit(&edit_state(), "color", "blue"); // A = 1
    let s = edit(&s, "color", "green"); // B = 2
    let s = transition_workspace(
        &s,
        WorkspaceEvent::PcStyleEditCommitted {
            request_id: 2,
            rev: None,
        },
    )
    .state;
    assert!(s.pending_style_edits.is_empty(), "A must be retired by B's commit");
    let r = transition_workspace(
        &s,
        WorkspaceEvent::PcStyleEditFailed {
            request_id: 1,
            message: Some("late".into()),
        },
    );
    assert!(!r.changed && r.effects.is_empty());
    let node = r.state.inspected_node.as_ref().unwrap();
    assert_eq!(node.active_styles["color"], "green");
    assert_eq!(node.authored_styles["color"], "green");

    // A fresh inspect after the commit is not overlaid with the retired A value.
    let s = transition_workspace(
        &r.state,
        WorkspaceEvent::InspectTargetChanged { virt_id: None },
    )
    .state;
    let s = transition_workspace(
        &s,
        WorkspaceEvent::InspectTargetChanged {
            virt_id: Some("v1".into()),
        },
    )
    .state;
    let id = s.inflight.inspect.unwrap();
    let fresh: PcInspectedNode = serde_json::from_value(json!({
        "virtId": "v1", "activeStyles": {"color": "green"}, "authoredStyles": {"color": "green"}
    }))
    .unwrap();
    let s = transition_workspace(
        &s,
        WorkspaceEvent::InspectedNodeSynced {
            request_id: id,
            node: Some(fresh.clone()),
        },
    )
    .state;
    assert_eq!(s.inspected_node, Some(fresh));
}

#[test]
fn workspace_commit_keeps_other_properties_and_newer_same_key_edits_pending() {
    let s = edit(&edit_state(), "color", "blue"); // 1
    let s = edit(&s, "gap", "2px"); // 2 (other property)
    let s = edit(&s, "color", "green"); // 3
    let s = edit(&s, "color", "pink"); // 4 (newer than the commit)
    let s = transition_workspace(
        &s,
        WorkspaceEvent::PcStyleEditCommitted {
            request_id: 3,
            rev: None,
        },
    )
    .state;
    let ids: Vec<u64> = s.pending_style_edits.iter().map(|e| e.request_id).collect();
    assert_eq!(ids, vec![2, 4]);
    // Newer edit 4 still rolls back correctly to its own snapshot ("green").
    let r = transition_workspace(
        &s,
        WorkspaceEvent::PcStyleEditFailed {
            request_id: 4,
            message: None,
        },
    );
    let node = r.state.inspected_node.as_ref().unwrap();
    assert_eq!(node.active_styles["color"], "green");
    assert_eq!(node.active_styles["gap"], "2px");
    // Other property's failure still reverts only itself.
    let r = transition_workspace(
        &r.state,
        WorkspaceEvent::PcStyleEditFailed {
            request_id: 2,
            message: None,
        },
    );
    let node = r.state.inspected_node.as_ref().unwrap();
    assert_eq!(node.active_styles["gap"], "1px");
    assert_eq!(node.active_styles["color"], "green");
}
