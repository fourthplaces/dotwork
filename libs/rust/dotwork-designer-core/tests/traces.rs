use dotwork_designer_core::{
    canonical_node_eq, decide_escape, transition_selection, transition_tool, validate_hit_fence,
    CanvasToolEvent, CanvasToolState, EscapeContext, EscapeDecision, HitFence, NodeRef,
    SelectionContext, SelectionEvent, SelectionState,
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
