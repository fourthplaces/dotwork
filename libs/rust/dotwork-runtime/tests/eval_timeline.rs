//! The project timeline: layout, hold / transition / end, cuts, the last canvas, parts, and the
//! JSON form the designers and the CLI exchange.

use dotwork_runtime::eval::timeline::{
    evaluate_project_timeline_json, layout, CanvasPart, CanvasTransition, SequenceActive, TransitionMode,
};
use dotwork_runtime::eval::{evaluate_project_timeline, Curve, SequenceItem};
use serde_json::json;

fn item(id: &str, hold: f64, transition: f64, mode: TransitionMode, curve: Option<&str>) -> SequenceItem {
    let mut item = SequenceItem::new(id, hold);
    item.transition_out = CanvasTransition { duration_secs: transition, mode, curve: curve.map(str::to_owned) };
    item
}

/// A: hold 2, 1 s linear into B; B: hold 3, then a cut (its 5 s never play); C: hold 1, and its
/// 4 s transition never plays (it is last).
fn sequence() -> Vec<SequenceItem> {
    let mut a = item("a", 2.0, 1.0, TransitionMode::Auto, Some("linear"));
    a.title = Some("Opening".to_owned());
    a.parts = vec![
        CanvasPart { id: "intro".to_owned(), label: "Intro".to_owned(), at_fraction: 0.0 },
        CanvasPart { id: "mid".to_owned(), label: "Mid".to_owned(), at_fraction: 0.5 },
        CanvasPart { id: "mid-again".to_owned(), label: "Mid again".to_owned(), at_fraction: 0.5 },
        CanvasPart { id: "late".to_owned(), label: "Late".to_owned(), at_fraction: 0.9 },
    ];
    vec![a, item("b", 3.0, 5.0, TransitionMode::Cut, None), item("c", 1.0, 4.0, TransitionMode::CrossDissolve, None)]
}

fn hold(active: &SequenceActive) -> (usize, &str, f64, f64, f64, Option<&str>) {
    match active {
        SequenceActive::Hold { canvas_index, canvas_id, local_secs, remaining_secs, progress, active_part } => {
            (*canvas_index, canvas_id.as_str(), *local_secs, *remaining_secs, *progress, active_part.as_deref())
        }
        other => panic!("expected a hold, got {other:?}"),
    }
}

#[test]
fn segments_lay_canvases_end_to_end() {
    let segments = layout(&sequence());
    let spans: Vec<(&str, f64, f64, f64)> =
        segments.iter().map(|s| (s.canvas_id.as_str(), s.start_secs, s.hold_end_secs, s.transition_end_secs)).collect();
    assert_eq!(spans, vec![("a", 0.0, 2.0, 3.0), ("b", 3.0, 6.0, 6.0), ("c", 6.0, 7.0, 7.0)]);
    assert_eq!(segments[0].title, "Opening");
    assert_eq!(segments[1].title, "b", "a canvas with no title shows its id");
    let markers: Vec<(&str, f64)> = segments[0].parts.iter().map(|p| (p.id.as_str(), p.at_secs)).collect();
    assert_eq!(markers, vec![("intro", 0.0), ("mid", 1.0), ("mid-again", 1.0), ("late", 1.8)]);
}

#[test]
fn holds_transitions_cuts_and_the_end() {
    let items = sequence();
    let frame = evaluate_project_timeline(&items, 1.0);
    assert_eq!(frame.total_secs, 7.0);
    assert_eq!(hold(&frame.active), (0, "a", 1.0, 1.0, 0.5, Some("mid-again")));

    let frame = evaluate_project_timeline(&items, 2.5);
    match &frame.active {
        SequenceActive::Transition {
            from_index,
            from_canvas_id,
            to_index,
            to_canvas_id,
            raw_progress,
            eased_progress,
            duration_secs,
            mode,
        } => {
            assert_eq!((*from_index, from_canvas_id.as_str(), *to_index, to_canvas_id.as_str()), (0, "a", 1, "b"));
            assert_eq!(*raw_progress, 0.5);
            assert_eq!(*eased_progress, 0.5, "linear");
            assert_eq!(*duration_secs, 1.0);
            assert_eq!(*mode, TransitionMode::Auto);
        }
        other => panic!("expected a transition, got {other:?}"),
    }

    // B cuts straight to C at 6.
    let frame = evaluate_project_timeline(&items, 5.0);
    let (index, id, local, remaining, progress, _) = hold(&frame.active);
    assert_eq!((index, id, local, remaining), (1, "b", 2.0, 1.0));
    assert!((progress - 2.0 / 3.0).abs() < 1e-15);
    let cut = evaluate_project_timeline(&items, 6.0);
    assert_eq!(hold(&cut.active), (2, "c", 0.0, 1.0, 0.0, None));

    // Past the end shows the last canvas fully held; before the start shows the first.
    let end = evaluate_project_timeline(&items, 100.0);
    assert_eq!(end.t_secs, 7.0);
    assert_eq!(hold(&end.active), (2, "c", 1.0, 0.0, 1.0, None));
    let start = evaluate_project_timeline(&items, -5.0);
    assert_eq!(start.t_secs, 0.0);
    assert_eq!(hold(&start.active), (0, "a", 0.0, 2.0, 0.0, Some("intro")));
}

#[test]
fn the_exact_hold_end_belongs_to_the_hold_before_a_played_transition() {
    // A: hold 4, then 2 s into B; B: hold 1, then a cut (its 3 s never play) into C; C: hold 1.
    let items = vec![
        item("a", 4.0, 2.0, TransitionMode::Auto, None),
        item("b", 1.0, 3.0, TransitionMode::Cut, None),
        item("c", 1.0, 0.0, TransitionMode::Auto, None),
    ];
    // As the original runtime reports it: A fully held at exactly 4, the transition just after.
    assert_eq!(hold(&evaluate_project_timeline(&items, 4.0).active), (0, "a", 4.0, 0.0, 1.0, None));
    assert!(matches!(
        evaluate_project_timeline(&items, 4.000_000_000_01).active,
        SequenceActive::Transition { from_index: 0, to_index: 1, .. }
    ));
    // The exact end of the transition is the next canvas.
    assert_eq!(hold(&evaluate_project_timeline(&items, 6.0).active), (1, "b", 0.0, 1.0, 0.0, None));
    // A cut hands over at its exact hold end.
    assert_eq!(hold(&evaluate_project_timeline(&items, 7.0).active), (2, "c", 0.0, 1.0, 0.0, None));

    // So does a zero-length transition.
    let zero = vec![item("a", 4.0, 0.0, TransitionMode::Auto, None), item("b", 1.0, 0.0, TransitionMode::Auto, None)];
    assert_eq!(hold(&evaluate_project_timeline(&zero, 4.0).active), (1, "b", 0.0, 1.0, 0.0, None));
}

#[test]
fn transitions_ease_with_their_curve() {
    // No curve is the natural default, Smooth (spring 0); designers' preset names read as springs.
    let items = vec![item("a", 1.0, 2.0, TransitionMode::NativeEngine, None), item("b", 1.0, 0.0, TransitionMode::Auto, None)];
    let frame = evaluate_project_timeline(&items, 2.0);
    let SequenceActive::Transition { raw_progress, eased_progress, .. } = frame.active else {
        panic!("expected a transition");
    };
    assert_eq!(raw_progress, 0.5);
    assert_eq!(eased_progress, Curve::Spring { bounce: 0.0 }.eval(0.5));

    let items = vec![item("a", 1.0, 2.0, TransitionMode::Auto, Some("Snappy")), item("b", 1.0, 0.0, TransitionMode::Auto, None)];
    let SequenceActive::Transition { eased_progress, .. } = evaluate_project_timeline(&items, 2.5).active else {
        panic!("expected a transition");
    };
    assert_eq!(eased_progress, Curve::Spring { bounce: 0.15 }.eval(0.75));

    let items = vec![item("a", 1.0, 2.0, TransitionMode::Auto, Some("wobbly")), item("b", 1.0, 0.0, TransitionMode::Auto, None)];
    let SequenceActive::Transition { eased_progress, .. } = evaluate_project_timeline(&items, 2.5).active else {
        panic!("expected a transition");
    };
    assert_eq!(eased_progress, 0.75, "an unknown curve is linear");
}

#[test]
fn degenerate_sequences() {
    let empty = evaluate_project_timeline(&[], 3.0);
    assert_eq!((empty.total_secs, empty.t_secs), (0.0, 0.0));
    assert_eq!(empty.active, SequenceActive::Empty);
    assert!(empty.segments.is_empty());

    // A canvas with no hold shows fully held; negative and NaN durations are 0.
    let items = vec![item("a", 0.0, f64::NAN, TransitionMode::Auto, None), item("b", -4.0, 1.0, TransitionMode::Auto, None)];
    let frame = evaluate_project_timeline(&items, 0.0);
    assert_eq!(frame.total_secs, 0.0);
    assert_eq!(hold(&frame.active), (1, "b", 0.0, 0.0, 1.0, None));
}

#[test]
fn json_in_json_out() {
    let items = json!({
        "items": [
            {"canvas_id": "a", "title": "Opening", "hold_secs": 2, "transition_out": {"duration_secs": 1, "mode": "cross_dissolve", "curve": "linear"},
             "parts": [{"id": "p1", "at_fraction": 0.25}]},
            {"canvas_id": "b", "hold_secs": 3}
        ]
    });
    let frame = evaluate_project_timeline_json(&items, 2.25).expect("frame");
    assert_eq!(frame["total_secs"], json!(6));
    assert_eq!(frame["t_secs"], json!(2.25));
    assert_eq!(
        frame["active"],
        json!({
            "phase": "transition",
            "from_index": 0, "from_canvas_id": "a",
            "to_index": 1, "to_canvas_id": "b",
            "raw_progress": 0.25, "eased_progress": 0.25,
            "duration_secs": 1, "mode": "cross_dissolve"
        })
    );
    assert_eq!(frame["segments"][0]["parts"][0], json!({"id": "p1", "label": "p1", "at_fraction": 0.25, "at_secs": 0.5}));
    assert_eq!(frame["segments"][1]["title"], json!("b"));

    let held = evaluate_project_timeline_json(&items["items"], 0.5).expect("an array works too");
    assert_eq!(held["active"]["phase"], json!("hold"));
    assert_eq!(held["active"]["active_part"], json!("p1"));

    assert!(evaluate_project_timeline_json(&json!([{"hold_secs": 1}]), 0.0).is_err(), "an item needs a canvas_id");
    assert!(evaluate_project_timeline_json(&json!("nope"), 0.0).is_err());
    assert!(evaluate_project_timeline_json(&json!({"sequence": []}), 0.0).is_err());
}
