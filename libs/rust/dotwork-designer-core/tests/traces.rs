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
