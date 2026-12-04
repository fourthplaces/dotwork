//! Every case, curve and clamp in libs/bridge/states.vectors.json, checked the way
//! libs/bridge/states.test.js checks the JavaScript bridge, and counted the same way:
//!
//! - each expected time of each run of each case: one check per dial in the union of the computed
//!   and expected values, plus one for the layers (state and progress of every layer), evaluated
//!   from the full input history;
//! - each curve: one check that the name is known or not, plus one per sample;
//! - each clamp case: one check.
//!
//! The vectors were written by the Swift engine (LayerThingEngine). On macOS Rust's `exp`, `sin` and
//! `cos` are Apple's libm, the one Swift used, so every number must match exactly. Elsewhere state
//! and curve numbers may differ by four machine epsilons (as states.test.js allows on V8); clamps
//! are exact everywhere.

use std::collections::BTreeSet;
use std::fs;

use dotwork_eval::{clamp, Carries, Curve, DialSpec, InputEvent, Look, Machine};
use serde_json::{Map, Value};

const VECTORS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bridge/states.vectors.json");

/// What states.test.js counts for the vectors file as committed.
const TOTAL_CHECKS: usize = 8926;

fn vectors() -> Value {
    let text = fs::read_to_string(VECTORS).unwrap_or_else(|e| panic!("read {VECTORS}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{VECTORS} is not JSON: {e}"))
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn numbers_equal(a: f64, b: f64, exact: bool) -> bool {
    if a == b || (a.is_nan() && b.is_nan()) {
        return true;
    }
    let tolerant = !exact && !cfg!(target_os = "macos");
    tolerant && a.is_finite() && b.is_finite() && (a - b).abs() <= 4.0 * f64::EPSILON * a.abs().max(b.abs()).max(1.0)
}

/// states.test.js's `equal`: numbers by value, objects by keys regardless of order.
fn equal(a: &Value, b: &Value, exact: bool) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            if let (Some(i), Some(j)) = (x.as_i64(), y.as_i64()) {
                return i == j;
            }
            match (x.as_f64(), y.as_f64()) {
                (Some(u), Some(v)) => numbers_equal(u, v, exact),
                _ => false,
            }
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(u, v)| equal(u, v, exact)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, u)| y.get(k).is_some_and(|v| equal(u, v, exact)))
        }
        _ => a == b,
    }
}

#[derive(Default)]
struct Checks {
    count: usize,
    failures: Vec<String>,
}

impl Checks {
    fn expect(&mut self, got: Option<&Value>, want: Option<&Value>, exact: bool, what: impl FnOnce() -> String) {
        self.count += 1;
        let ok = match (got, want) {
            (Some(g), Some(w)) => equal(g, w, exact),
            (None, None) => true,
            _ => false,
        };
        if !ok {
            let show = |v: Option<&Value>| v.map_or_else(|| "undefined".to_owned(), Value::to_string);
            self.failures.push(format!("{}: got {}, engine {}", what(), show(got), show(want)));
        }
    }

    fn assert_clean(&self, part: &str) {
        assert!(
            self.failures.is_empty(),
            "{part}: {} of {} checks differ:\n{}",
            self.failures.len(),
            self.count,
            self.failures.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
        );
    }
}

fn check_cases(vectors: &Value, checks: &mut Checks) -> usize {
    let mut expects = 0;
    for case in list(vectors, "cases") {
        let name = case.get("name").and_then(Value::as_str).unwrap_or("?");
        let look = Look::from_value(&case["look"]).unwrap_or_else(|e| panic!("{name}: look: {e}"));
        let machine = Machine::new(&look);
        for (i, run) in list(case, "runs").iter().enumerate() {
            let spec = &run["run"];
            let inputs: Map<String, Value> = spec.get("inputs").and_then(Value::as_object).cloned().unwrap_or_default();
            let events: Vec<InputEvent> = list(spec, "events")
                .iter()
                .map(|e| InputEvent::from_value(e).unwrap_or_else(|| panic!("{name}: bad event {e}")))
                .collect();
            let base = spec.get("base").and_then(Value::as_object);
            for want in list(run, "expect") {
                let time = want["time"].as_f64().unwrap_or_else(|| panic!("{name}: an expectation has no time"));
                let got = machine.evaluate(&inputs, &events, time, base, &Carries::new());
                let want_values = want["values"].as_object().unwrap_or_else(|| panic!("{name}: no values"));
                let ids: BTreeSet<&String> = got.values.keys().chain(want_values.keys()).collect();
                for id in ids {
                    checks.expect(got.values.get(id.as_str()), want_values.get(id.as_str()), false, || {
                        format!("{name}, run {}, t={time}, {id}", i + 1)
                    });
                }
                checks.expect(Some(&got.layers_to_value()), want.get("layers"), false, || {
                    format!("{name}, run {}, t={time}, layers", i + 1)
                });
                expects += 1;
            }
        }
    }
    expects
}

fn check_curves(vectors: &Value, checks: &mut Checks) -> usize {
    let curves = list(vectors, "curves");
    for entry in curves {
        let name = entry["curve"].as_str().expect("a curve entry names its curve");
        let known = entry["known"].as_bool().expect("a curve entry says whether it is known");
        checks.expect(
            Some(&Value::Bool(Curve::parse(name).is_some())),
            Some(&Value::Bool(known)),
            false,
            || format!("curve {name:?} known"),
        );
        let curve = Curve::new(Some(name));
        for sample in list(entry, "samples") {
            let t = sample[0].as_f64().expect("a curve sample's time is a number");
            let got = Value::from(curve.eval(t));
            checks.expect(Some(&got), sample.get(1), false, || format!("curve {name:?} at {t}"));
        }
    }
    curves.len()
}

fn check_clamps(vectors: &Value, checks: &mut Checks) -> usize {
    let mut cases = 0;
    for group in list(vectors, "clamps") {
        let raw = &group["spec"];
        let spec = DialSpec::from_value(raw).unwrap_or_else(|e| panic!("clamp spec {raw}: {e}"));
        for pair in list(group, "cases") {
            let got = clamp(&spec, &pair[0]);
            checks.expect(Some(&got), pair.get(1), true, || format!("clamp {raw} {}", pair[0]));
            cases += 1;
        }
    }
    cases
}

#[test]
fn every_vector_matches_the_engine() {
    let vectors = vectors();
    let mut checks = Checks::default();
    let expects = check_cases(&vectors, &mut checks);
    checks.assert_clean("cases");
    let case_checks = checks.count;
    let curves = check_curves(&vectors, &mut checks);
    checks.assert_clean("curves");
    let curve_checks = checks.count - case_checks;
    let clamps = check_clamps(&vectors, &mut checks);
    checks.assert_clean("clamps");
    let clamp_checks = checks.count - case_checks - curve_checks;

    assert!(expects > 0 && curves > 0 && clamps > 0, "the vectors file lost a section");
    assert_eq!(clamp_checks, clamps);
    assert_eq!(
        checks.count, TOTAL_CHECKS,
        "states: ok, but {} checks ({case_checks} case, {curve_checks} curve, {clamp_checks} clamp) where \
         states.test.js counts {TOTAL_CHECKS}: the vectors changed, or a section was skipped",
        checks.count
    );
}

#[test]
fn layers_report_every_layer_with_state_and_progress() {
    // The shape `layers_to_value` writes is the one the vectors (and states.test.js) compare whole.
    let vectors = vectors();
    let case = list(&vectors, "cases").first().expect("cases");
    let look = Look::from_value(&case["look"]).expect("look");
    let got = Machine::new(&look).evaluate(&Map::new(), &[], 0.0, None, &Carries::new());
    let layers = got.layers_to_value();
    let default = layers.get("").and_then(Value::as_object).expect("the default layer");
    assert_eq!(default.len(), 2);
    assert_eq!(default.get("state"), Some(&Value::Null));
    assert_eq!(default.get("progress").and_then(Value::as_f64), Some(1.0));
}

#[test]
fn integers_on_the_wire_stay_exact() {
    // A seed of exactly 2^53 survives as a whole number. One past it is kept exactly on the wire
    // (u64), so it is refused as past what a Double holds, rather than rounded to 2^53 the way
    // Swift's and JavaScript's JSON readers round it before the engine sees it.
    let spec = DialSpec::from_value(&serde_json::json!({"id": "s", "type": "seed", "default": "a1"})).expect("spec");
    let exact: Value = serde_json::from_str("9007199254740992").expect("json");
    assert_eq!(clamp(&spec, &exact), Value::String("9007199254740992".to_owned()));
    let past: Value = serde_json::from_str("9007199254740993").expect("json");
    assert_eq!(clamp(&spec, &past), Value::String("a1".to_owned()));
    let big: Value = serde_json::from_str("18446744073709551615").expect("json");
    assert!(big.is_u64());
    assert_eq!(clamp(&spec, &big), Value::String("a1".to_owned()));
}
