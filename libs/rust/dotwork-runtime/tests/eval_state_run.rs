//! `StateRun`, the O(1) epoch + carry runtime, against the full input history. Stepping a canvas
//! frame by frame, taking events in and dropping them as the epoch moves up, must give exactly what
//! evaluating every event from the start gives. Times here are multiples of 1/4 s, so every offset
//! the carry shifts by is exact in binary and the two paths agree bit for bit, through triggers,
//! interruptions, conditions on number inputs, a blend layer and a loop.

use std::collections::BTreeMap;

use dotwork_runtime::eval::value::same;
use dotwork_runtime::eval::{evaluate, resolved, Carries, Carry, InputEvent, LayerStatus, Look, StateRun};
use serde_json::{json, Map, Value};

/// Host time at which the canvas clock reads 0.
const HOST0: f64 = 1000.0;

fn look() -> Look {
    Look::from_value(&json!({
        "dials": [
            {"id": "size", "type": "number", "min": 0, "max": 100, "default": 10},
            {"id": "ink", "type": "color", "default": "#000000"},
            {"id": "mode", "type": "choice", "options": ["in", "out"], "default": "in"},
            {"id": "spin", "type": "number", "min": 0, "max": 360, "default": 0},
            {"id": "glow", "type": "number", "min": 0, "max": 1, "default": 0}
        ],
        "inputs": [
            {"id": "tap", "kind": "trigger"},
            {"id": "level", "kind": "number"},
            {"id": "scroll", "kind": "number"}
        ],
        "layers": [
            {"id": "pulse", "dials": ["spin"], "initial": "lo"},
            {"id": "fade", "dials": ["glow"], "blend": {"input": "scroll", "stops": [[0, "dim"], [1, "lit"]]}}
        ],
        "states": [
            {"id": "closed", "values": {"size": 0, "ink": "#000000", "mode": "in"}},
            {"id": "open", "values": {"size": 100, "ink": "#ffffff", "mode": "out"}},
            {"id": "big", "values": {"size": 80}},
            {"id": "lo", "layer": "pulse", "values": {"spin": 0}},
            {"id": "hi", "layer": "pulse", "values": {"spin": 360}},
            {"id": "dim", "layer": "fade", "values": {"glow": 0}},
            {"id": "lit", "layer": "fade", "values": {"glow": 1}}
        ],
        "transitions": [
            {"from": "closed", "to": "open", "when": "tap", "duration": 1, "curve": "spring(0.3)"},
            {"from": "open", "to": "closed", "when": "tap", "duration": 1, "curve": "easeInOut"},
            {"from": "*", "to": "big", "when": "level > 0.5", "duration": 0.5},
            {"from": "big", "to": "closed", "when": "level <= 0.5", "duration": 0.75, "curve": "cubic(0.25, 0.1, 0.25, 1)"},
            {"from": "lo", "to": "hi", "duration": 0.5},
            {"from": "hi", "to": "lo", "duration": 0.5}
        ]
    }))
    .expect("look")
}

/// What happens to the canvas, at canvas time.
#[derive(Clone)]
enum Step {
    Set(f64, Value),
    Tap(f64),
}

fn script() -> Vec<Step> {
    vec![
        Step::Set(0.25, json!({"level": 0, "scroll": 0.25})),
        Step::Tap(0.5),
        Step::Tap(1.0),
        Step::Set(1.25, json!({"scroll": 0.75})),
        Step::Set(1.5, json!({"level": 0.75})),
        Step::Set(2.5, json!({"level": 0.25})),
        Step::Tap(3.0),
        Step::Tap(5.0),
    ]
}

/// The script as the full input history (inputs set together apply in id order, as `set_inputs`
/// records them).
fn history() -> Vec<InputEvent> {
    let mut events = Vec::new();
    for step in script() {
        match step {
            Step::Set(t, values) => {
                let mut ids: Vec<(String, Value)> =
                    values.as_object().expect("values").iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                ids.sort_by(|(a, _), (b, _)| a.cmp(b));
                for (id, value) in ids {
                    events.push(InputEvent::new(t, id, value));
                }
            }
            Step::Tap(t) => events.push(InputEvent::trigger(t, "tap")),
        }
    }
    events
}

fn status_without_empty_default(layers: BTreeMap<String, LayerStatus>) -> BTreeMap<String, LayerStatus> {
    layers.into_iter().filter(|(id, s)| !(id.is_empty() && s.state.is_none())).collect()
}

fn assert_same_values(got: &Map<String, Value>, want: &Map<String, Value>, what: &str) {
    assert_eq!(got.len(), want.len(), "{what}: dial count");
    for (id, w) in want {
        let g = got.get(id).unwrap_or_else(|| panic!("{what}: no {id}"));
        assert!(same(g, w), "{what}: {id} is {g}, full history gives {w}");
    }
}

#[test]
fn stepping_frame_by_frame_matches_the_full_history() {
    let look = look();
    let base = resolved(&look.dials, None);
    let history = history();
    let mut run = StateRun::new(&look, Map::new());
    run.start_clock(&base, HOST0);
    let mut script = script().into_iter().peekable();
    let mut moved_epoch = 0;
    for frame in 0..=32 {
        let t = f64::from(frame) * 0.25;
        let host = HOST0 + t;
        while let Some(step) = script.peek().cloned() {
            match step {
                Step::Set(at, values) if at == t => {
                    let refresh = run.set_inputs(&base, values.as_object().expect("values"), host);
                    assert!(refresh.is_some(), "t={t}: the inputs changed");
                }
                Step::Tap(at) if at == t => {
                    run.trigger(&base, "tap", host);
                }
                _ => break,
            }
            script.next();
        }
        let refresh = run.refresh(&base, host);
        let full = evaluate(&look, &Map::new(), &history, t, Some(&base), &Carries::new());

        let what = format!("t={t}");
        assert_same_values(run.rendered(), &full.values, &what);
        assert_eq!(run.layer_status(), &status_without_empty_default(full.layers.clone()), "{what}: layers");
        assert_eq!(refresh.ticking, full.moving(), "{what}: ticking");
        assert!(run.pending_events().is_empty(), "{what}: every event up to now is taken in");
        assert!(run.epoch() <= t);
        if run.epoch() > 0.0 {
            moved_epoch += 1;
        }
        // The carry never holds more than one entry per layer: the history doesn't grow.
        assert!(run.carry().len() <= 3, "{what}: carry {:?}", run.carry().keys().collect::<Vec<_>>());
    }
    assert!(moved_epoch > 0, "the epoch moved up as events were taken in");
    assert_eq!(run.epoch(), 5.0, "the epoch sits at the last event");
}

#[test]
fn a_carry_survives_json_and_goes_on_exactly() {
    let look = look();
    let base = resolved(&look.dials, None);
    let history = history();
    let mut run = StateRun::new(&look, Map::new());
    run.start_clock(&base, HOST0);
    for step in script().into_iter().take_while(|s| matches!(s, Step::Set(t, _) | Step::Tap(t) if *t <= 1.5)) {
        match step {
            Step::Set(t, values) => {
                run.set_inputs(&base, values.as_object().expect("values"), HOST0 + t);
            }
            Step::Tap(t) => {
                run.trigger(&base, "tap", HOST0 + t);
            }
        }
    }
    run.refresh(&base, HOST0 + 1.75);
    assert!(run.is_transitioning(), "mid-transition into big at 1.75");
    assert_eq!(run.epoch(), 1.5);

    let carried = Carry::all_from_value(&Carry::all_to_value(run.carry()));
    assert_eq!(&carried, run.carry());

    // A host that kept only the carry (and the inputs as they stand) goes on from the epoch.
    let later: Vec<InputEvent> = history.iter().filter(|e| e.time > 1.5).cloned().collect();
    for t in [1.75, 2.0, 2.5, 2.75, 3.0, 3.25, 4.5, 6.0] {
        let shifted: Vec<InputEvent> =
            later.iter().map(|e| InputEvent::new(e.time - 1.5, e.input.clone(), e.value.clone())).collect();
        let resumed = evaluate(&look, run.input_values(), &shifted, t - 1.5, Some(&base), &carried);
        let full = evaluate(&look, &Map::new(), &history, t, Some(&base), &Carries::new());
        assert_same_values(&resumed.values, &full.values, &format!("t={t}"));
        assert_eq!(resumed.layers, full.layers, "t={t}: layers");
    }
}

fn loop_look() -> Look {
    Look::from_value(&json!({
        "dials": [{"id": "spin", "type": "number", "min": 0, "max": 360, "default": 0}],
        "layers": [{"id": "pulse", "dials": ["spin"], "initial": "lo"}],
        "states": [
            {"id": "lo", "layer": "pulse", "values": {"spin": 0}},
            {"id": "hi", "layer": "pulse", "values": {"spin": 360}}
        ],
        "transitions": [
            {"from": "lo", "to": "hi", "duration": 0.5},
            {"from": "hi", "to": "lo", "duration": 0.5}
        ]
    }))
    .expect("loop look")
}

#[test]
fn a_loop_costs_the_same_after_ten_hours() {
    // 72,000 transitions in ten hours: far past the 10,000-step cap, so only skipping whole laps
    // gets here, and it must land where stepping would.
    let look = loop_look();
    let base = resolved(&look.dials, None);
    let mut run = StateRun::new(&look, Map::new());
    run.start_clock(&base, 0.0);
    for t in [0.25, 0.75, 1.25, 3600.25, 36_000.25, 36_000.75] {
        let refresh = run.refresh(&base, t);
        let lap = t % 1.0;
        let (state, progress, spin) = if lap < 0.5 { ("hi", lap / 0.5, 360.0 * lap / 0.5) } else { ("lo", (lap - 0.5) / 0.5, 360.0 * (1.0 - (lap - 0.5) / 0.5)) };
        assert!(refresh.ticking, "t={t}: a loop never rests");
        assert_eq!(run.rendered()["spin"].as_f64(), Some(spin), "t={t}");
        let status = &run.layer_status()["pulse"];
        assert_eq!(status.state.as_deref(), Some(state), "t={t}");
        assert_eq!(status.progress, progress, "t={t}");
        assert!(run.pending_events().is_empty() && run.carry().is_empty(), "nothing to carry with no events");
    }
}

#[test]
fn the_clock_holds_at_zero_until_it_starts() {
    let look = loop_look();
    let base = resolved(&look.dials, None);
    let mut run = StateRun::new(&look, Map::new());
    let refresh = run.refresh(&base, 50.25);
    assert!(!run.clock_running());
    assert_eq!(run.canvas_time(50.25), 0.0);
    assert!(!refresh.ticking, "a stopped clock asks for no frames");
    assert_eq!(run.rendered()["spin"].as_f64(), Some(0.0));
    run.start_clock(&base, 50.0);
    run.refresh(&base, 50.25);
    assert_eq!(run.rendered()["spin"].as_f64(), Some(180.0));
    let refresh = run.stop_clock(&base);
    assert!(!refresh.ticking);
    assert_eq!(run.rendered()["spin"].as_f64(), Some(0.0), "a reload plays the load animation again");
}

#[test]
fn blend_layers_follow_their_input_with_no_clock() {
    let look = look();
    let base = resolved(&look.dials, None);
    let mut run = StateRun::new(&look, Map::new());
    run.start_clock(&base, HOST0);
    run.set_inputs(&base, json!({"scroll": 0.75}).as_object().expect("values"), HOST0);
    assert_eq!(run.rendered()["glow"].as_f64(), Some(0.75));
    assert_eq!(run.layer_status()["fade"], LayerStatus { state: Some("lit".to_owned()), progress: 1.0 });
    assert_eq!(run.blend_positions().get("fade"), Some(&0.75));
    run.set_inputs(&base, json!({"scroll": -3}).as_object().expect("values"), HOST0 + 1.0);
    assert_eq!(run.rendered()["glow"].as_f64(), Some(0.0));
    assert_eq!(run.blend_positions().get("fade"), Some(&0.0));
}

#[test]
fn pins_land_at_rest_and_the_next_tap_starts_from_them() {
    let look = look();
    let base = resolved(&look.dials, None);
    let mut run = StateRun::new(&look, Map::new());
    run.start_clock(&base, HOST0);
    run.pin_layers(&base, &[("default".to_owned(), "open".to_owned()), ("pulse".to_owned(), "hi".to_owned())], HOST0 + 2.0);
    assert_eq!(run.rendered()["size"].as_f64(), Some(100.0));
    assert_eq!(run.rendered()["mode"], json!("out"));
    assert_eq!(run.layer_status()[""], LayerStatus { state: Some("open".to_owned()), progress: 1.0 });
    // The pinned loop goes on from hi, as an arrival there would.
    run.refresh(&base, HOST0 + 2.25);
    assert_eq!(run.layer_status()["pulse"].state.as_deref(), Some("lo"));
    assert_eq!(run.rendered()["spin"].as_f64(), Some(180.0));
    // Unknown layers and states are ignored.
    run.pin_layers(&base, &[("nope".to_owned(), "open".to_owned()), ("".to_owned(), "nope".to_owned())], HOST0 + 2.5);
    assert_eq!(run.layer_status()[""].state.as_deref(), Some("open"));
    assert!(run.trigger(&base, "tap", HOST0 + 3.0));
    run.refresh(&base, HOST0 + 4.0);
    assert_eq!(run.rendered()["size"].as_f64(), Some(0.0));
}
