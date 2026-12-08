//! Dial maths from DotworkEval/Dials.swift, line for line: `clamp`, `check`, `resolved`,
//! `overrides`, `roll`, plus the seed hash `MetalSource.seedFloats` and the roll/reset plans the app
//! gives Claude (`AppCommandHandler.rollPlan` / `resetPlan`).

use std::collections::{BTreeMap, HashSet};

use serde_json::{Map, Value};

pub use crate::eval::color::{HexColor, Rgba};
use crate::eval::num::{decimals, rounded, swift_max, swift_min};
use crate::eval::rng::{fnv1a64, Rng};
use crate::eval::spec::{DialSpec, DialType};
use crate::eval::value::{from_f64, number, same, whole_number};

/// The look's defaults with a canvas's overrides on top, every value clamped to its spec.
pub fn resolved(specs: &[DialSpec], overrides: Option<&Map<String, Value>>) -> Map<String, Value> {
    let mut out = Map::new();
    for spec in specs {
        let value = overrides.and_then(|o| o.get(&spec.id)).unwrap_or(&spec.default);
        out.insert(spec.id.clone(), clamp(spec, value));
    }
    out
}

/// Bring a value into the spec's type and range. Values that can't be used, such as the wrong type,
/// a number that isn't finite, or a choice index out of range, fall back to the default. Never fails.
pub fn clamp(spec: &DialSpec, value: &Value) -> Value {
    clamped(spec, value)
        .or_else(|| clamped(spec, &spec.default))
        .unwrap_or_else(|| spec.default.clone())
}

/// The value in the spec's type and range, or `None` when it can't be used.
pub fn clamped(spec: &DialSpec, value: &Value) -> Option<Value> {
    match spec.ty {
        DialType::Number => {
            let mut n = number(value).or_else(|| value.as_bool().map(|b| if b { 1.0 } else { 0.0 }))?;
            if !n.is_finite() {
                return None;
            }
            let step = spec.step.filter(|s| *s > 0.0 && s.is_finite());
            if let Some(period) = spec.wrap_period() {
                return wrapped_number(spec, n, period, step);
            }
            // Snap to the step first, then clamp, so the bounds always win.
            if let Some(step) = step {
                let base = spec.min.filter(|m| m.is_finite()).unwrap_or(0.0);
                n = base + ((n - base) / step).round() * step;
            }
            if let Some(lo) = spec.min.filter(|m| m.is_finite()) {
                n = swift_max(lo, n);
            }
            if let Some(hi) = spec.max.filter(|m| m.is_finite()) {
                n = swift_min(hi, n);
            }
            if let Some(step) = step {
                // Steps of 0.1 would otherwise leave values like 0.30000000000000004.
                let places = decimals(step)
                    .max(decimals(spec.min.unwrap_or(0.0)))
                    .max(decimals(spec.max.unwrap_or(0.0)));
                n = rounded(n, places);
            }
            n.is_finite().then(|| from_f64(n))
        }
        DialType::Bool => {
            if let Some(b) = value.as_bool() {
                return Some(Value::Bool(b));
            }
            number(value).filter(|n| n.is_finite()).map(|n| Value::Bool(n != 0.0))
        }
        DialType::Color => value.as_str().and_then(HexColor::canonical).map(Value::String),
        DialType::Choice => {
            if let Some(s) = value.as_str() {
                return match &spec.options {
                    Some(options) if !options.iter().any(|o| o == s) => None,
                    _ => Some(Value::String(s.to_owned())),
                };
            }
            let options = spec.options.as_ref()?;
            let i = whole_number(value)?;
            if i < 0 || i as u64 >= options.len() as u64 {
                return None;
            }
            Some(Value::String(options[i as usize].clone()))
        }
        DialType::Seed => {
            if let Some(s) = value.as_str() {
                return Some(Value::String(s.to_owned()));
            }
            whole_number(value).map(|i| Value::String(i.to_string()))
        }
        DialType::Vec2 => clamped_vector(spec, value, 2),
        DialType::Vec3 => clamped_vector(spec, value, 3),
        DialType::Camera3d => clamped_camera(spec, value),
    }
}

/// A wrapping number (`"wrap": 360`): moved by whole periods into `[min, min + period)` (`min`
/// defaults to 0) instead of held at the ends, then snapped to the step from `min` with the same
/// decimal cleanup as any number; a snap that lands on `min + period` wraps back to `min`.
fn wrapped_number(spec: &DialSpec, n: f64, period: f64, step: Option<f64>) -> Option<Value> {
    let lo = spec.min.filter(|m| m.is_finite()).unwrap_or(0.0);
    let wrap = |x: f64| lo + (x - lo).rem_euclid(period);
    let mut n = wrap(n);
    if let Some(step) = step {
        n = lo + ((n - lo) / step).round() * step;
        let places = decimals(step).max(decimals(lo)).max(decimals(period));
        n = rounded(n, places);
        if n >= lo + period {
            n = rounded(wrap(n), places);
        }
    }
    n.is_finite().then(|| from_f64(n))
}

/// `[x, y]` / `[x, y, z]` of finite numbers, each held to the dial's `min`/`max` when it has them.
fn clamped_vector(spec: &DialSpec, value: &Value, len: usize) -> Option<Value> {
    let items = value.as_array()?;
    if items.len() != len {
        return None;
    }
    let mut out = Vec::with_capacity(len);
    for item in items {
        let mut x = number(item).filter(|x| x.is_finite())?;
        if let Some(lo) = spec.min.filter(|m| m.is_finite()) {
            x = swift_max(lo, x);
        }
        if let Some(hi) = spec.max.filter(|m| m.is_finite()) {
            x = swift_min(hi, x);
        }
        out.push(from_f64(x));
    }
    Some(Value::Array(out))
}

/// The fields of a `camera3d` value, in packing order.
pub const CAMERA_FIELDS: [&str; 4] = ["yaw_deg", "pitch_deg", "distance", "fov_deg"];

/// A camera with every field a finite number: the value's own, else the default's.
fn clamped_camera(spec: &DialSpec, value: &Value) -> Option<Value> {
    let o = value.as_object()?;
    let d = spec.default.as_object();
    let finite = |v: Option<&Value>| v.and_then(number).filter(|x| x.is_finite());
    let mut out = Map::new();
    for field in CAMERA_FIELDS {
        let x = finite(o.get(field)).or_else(|| d.and_then(|d| finite(d.get(field))))?;
        out.insert(field.to_owned(), from_f64(x));
    }
    let target3 = |v: Option<&Value>| -> Option<Vec<Value>> {
        let items = v?.as_array()?;
        if items.len() != 3 {
            return None;
        }
        items.iter().map(|i| finite(Some(i)).map(from_f64)).collect()
    };
    let target = target3(o.get("target")).or_else(|| d.and_then(|d| target3(d.get("target"))))?;
    out.insert("target".to_owned(), Value::Array(target));
    Some(Value::Object(out))
}

/// Why a value doesn't fit a dial's type, as a plain sentence, or `None` when it does. Range doesn't
/// count: in-type values out of range are clamped, not refused. A colour needs its leading `#` here,
/// as the contract writes it, though `clamp` reads one without.
pub fn check(spec: &DialSpec, value: &Value) -> Option<String> {
    let id = &spec.id;
    match spec.ty {
        DialType::Number => {
            let ok = number(value).is_some_and(f64::is_finite);
            (!ok).then(|| format!("{id} takes a number"))
        }
        DialType::Bool => value.as_bool().is_none().then(|| format!("{id} takes true or false")),
        DialType::Color => {
            let ok = value.as_str().is_some_and(|s| s.starts_with('#') && HexColor::canonical(s).is_some());
            (!ok).then(|| format!("{id} takes \"#rrggbb\" or \"#rrggbbaa\""))
        }
        DialType::Choice => {
            let options: &[String] = spec.options.as_deref().unwrap_or(&[]);
            if let Some(s) = value.as_str() {
                if options.is_empty() || options.iter().any(|o| o == s) {
                    return None;
                }
            }
            Some(if options.is_empty() {
                format!("{id} takes a word")
            } else {
                format!("{id} takes one of: {}", options.join(", "))
            })
        }
        DialType::Seed => {
            let ok = value.is_string() || whole_number(value).is_some();
            (!ok).then(|| format!("{id} takes a word or a whole number"))
        }
        DialType::Vec2 => {
            let ok = is_vector(value, 2);
            (!ok).then(|| format!("{id} takes [x, y]"))
        }
        DialType::Vec3 => {
            let ok = is_vector(value, 3);
            (!ok).then(|| format!("{id} takes [x, y, z]"))
        }
        DialType::Camera3d => {
            let ok = value.as_object().is_some_and(|o| {
                CAMERA_FIELDS.iter().all(|f| o.get(*f).map_or(true, |v| number(v).is_some_and(f64::is_finite)))
                    && o.get("target").map_or(true, |t| is_vector(t, 3))
            });
            (!ok).then(|| format!("{id} takes a camera: yaw_deg, pitch_deg, distance, fov_deg and target"))
        }
    }
}

fn is_vector(value: &Value, len: usize) -> bool {
    value
        .as_array()
        .is_some_and(|a| a.len() == len && a.iter().all(|v| number(v).is_some_and(f64::is_finite)))
}

/// Only the values that differ from the defaults, for writing back to a board. Compares clamped
/// values, so `"#FF0000"` against a default of `"#ff0000"` counts as the default.
pub fn overrides(specs: &[DialSpec], values: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    for spec in specs {
        let Some(value) = values.get(&spec.id) else {
            continue;
        };
        if !same(&clamp(spec, value), &clamp(spec, &spec.default)) {
            out.insert(spec.id.clone(), value.clone());
        }
    }
    out
}

/// `MetalSource.seedFloats`: four floats in 0-1 from a seed string (FNV-1a 64, split into four
/// 16-bit parts, low first).
pub fn seed_to_vec4(seed: &str) -> [f32; 4] {
    let h = fnv1a64(seed.as_bytes());
    let f = |shift: u32| ((h >> shift) & 0xffff) as f32 / 65535.0;
    [f(0), f(16), f(32), f(48)]
}

// MARK: - Rolls

/// Where a roll may land.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum RollMode {
    /// Inside each dial's sweet spot (the Swift engine's `roll`).
    #[default]
    SweetOnly,
    /// Inside the sweet spot, but each dial with a sweet range has a 15% chance of reaching 35% of the
    /// range's span past either end (within min/max); choices with sweet options may reach any option.
    Explore15,
    /// Anywhere in min...max (palettes still pick from the palette).
    FullRange,
}

impl RollMode {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "sweet_only" | "sweet" => Self::SweetOnly,
            "explore15" | "explore" => Self::Explore15,
            "full_range" | "wild" => Self::FullRange,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::SweetOnly => "sweet_only",
            Self::Explore15 => "explore15",
            Self::FullRange => "full_range",
        }
    }
}

/// Letters a rolled seed is made of: no i, l, o, 0 or 1 (base 31).
pub const SEED_LETTERS: &[u8; 31] = b"abcdefghjkmnpqrstuvwxyz23456789";

/// One dial a roll changed.
#[derive(Clone, Debug, PartialEq)]
pub struct RolledDial {
    pub id: String,
    pub value: Value,
    /// The draw came from past the sweet spot (`Explore15`).
    pub explored_outside_sweet: bool,
}

/// What a roll did.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RollResult {
    /// `current` with the rolled dials replaced.
    pub values: Map<String, Value>,
    /// The rolled dials, in spec order.
    pub rolled: Vec<RolledDial>,
    /// Candidates left alone, with why (`"locked"`).
    pub skipped: BTreeMap<String, String>,
}

impl RollResult {
    pub fn explored_outside_sweet(&self) -> bool {
        self.rolled.iter().any(|r| r.explored_outside_sweet)
    }
}

/// New values for the given dials, landing in each dial's sweet spot. With `ids` `None` that's every
/// live, visible dial not marked `press: fixed`: rebake and hidden dials only roll when named.
/// Locked dials keep their value.
pub fn roll(
    specs: &[DialSpec],
    current: &Map<String, Value>,
    ids: Option<&[String]>,
    locked: &HashSet<String>,
    mode: RollMode,
    rng: &mut Rng,
) -> RollResult {
    let mut out = RollResult { values: current.clone(), ..RollResult::default() };
    for spec in specs {
        let candidate = match ids {
            Some(ids) => ids.contains(&spec.id),
            None => spec.hidden != Some(true) && spec.is_live() && !spec.roll_fixed,
        };
        if !candidate {
            continue;
        }
        if locked.contains(&spec.id) {
            out.skipped.insert(spec.id.clone(), "locked".to_owned());
            continue;
        }
        let (raw, explored) = roll_one(spec, mode, rng);
        let value = clamp(spec, &raw);
        out.values.insert(spec.id.clone(), value.clone());
        out.rolled.push(RolledDial { id: spec.id.clone(), value, explored_outside_sweet: explored });
    }
    out
}

/// One rolled value and whether it came from past the sweet spot. Numbers with a step land on it
/// (through `clamp`); numbers without one are rounded to 4 significant decimals of the dial's
/// range, so 0 to 1 rolls to 0.0001.
pub fn roll_one(spec: &DialSpec, mode: RollMode, rng: &mut Rng) -> (Value, bool) {
    let sweet: &[Value] = spec.sweet.as_deref().unwrap_or(&[]);
    match spec.ty {
        DialType::Number => {
            let sweet_lo = sweet.first().and_then(number);
            let sweet_hi = sweet.get(1).and_then(number);
            let finite_min = spec.min.filter(|m| m.is_finite());
            let finite_max = spec.max.filter(|m| m.is_finite());
            let mut explored = false;
            let (lo, hi) = match mode {
                RollMode::SweetOnly => (sweet_lo.or(spec.min).unwrap_or(0.0), sweet_hi.or(spec.max).unwrap_or(1.0)),
                RollMode::FullRange => (finite_min.or(sweet_lo).unwrap_or(0.0), finite_max.or(sweet_hi).unwrap_or(1.0)),
                RollMode::Explore15 => match (sweet_lo, sweet_hi) {
                    (Some(s_lo), Some(s_hi)) if s_hi > s_lo => {
                        if rng.unit() < 0.15 {
                            explored = true;
                            let span = swift_max(spec.step.filter(|s| s.is_finite() && *s > 0.0).unwrap_or(0.0), s_hi - s_lo);
                            let lo = s_lo - span * 0.35;
                            let hi = s_hi + span * 0.35;
                            (finite_min.map_or(lo, |m| swift_max(m, lo)), finite_max.map_or(hi, |m| swift_min(m, hi)))
                        } else {
                            (s_lo, s_hi)
                        }
                    }
                    _ => (sweet_lo.or(spec.min).unwrap_or(0.0), sweet_hi.or(spec.max).unwrap_or(1.0)),
                },
            };
            if !(hi - lo).is_finite() {
                return (spec.default.clone(), false);
            }
            if lo == hi {
                return (from_f64(lo), explored);
            }
            let n = rng.closed(swift_min(lo, hi), swift_max(lo, hi));
            if spec.step.is_some() {
                return (from_f64(n), explored);
            }
            let mut range = (hi - lo).abs();
            if let (Some(a), Some(b)) = (finite_min, finite_max) {
                if b > a {
                    range = b - a;
                }
            }
            let places = (4.0 - range.log10().floor()).clamp(0.0, 15.0) as i32;
            (from_f64(rounded(n, places)), explored)
        }
        DialType::Bool => (Value::Bool(rng.boolean()), false),
        DialType::Color => {
            if let Some(i) = rng.index(sweet.len()) {
                return (sweet[i].clone(), false);
            }
            let (r, g, b) = (rng.closed(0.0, 1.0), rng.closed(0.0, 1.0), rng.closed(0.0, 1.0));
            (Value::String(HexColor::to_hex(r, g, b)), false)
        }
        DialType::Choice => {
            let pool: Vec<&str> = sweet.iter().filter_map(Value::as_str).collect();
            let options: Vec<&str> = spec.options.iter().flatten().map(String::as_str).collect();
            let (pool, explored) = match mode {
                RollMode::SweetOnly => (if pool.is_empty() { options } else { pool }, false),
                RollMode::FullRange => (if options.is_empty() { pool } else { options }, false),
                RollMode::Explore15 => {
                    if !pool.is_empty() && !options.is_empty() && rng.unit() < 0.15 {
                        (options, true)
                    } else {
                        (if pool.is_empty() { options } else { pool }, false)
                    }
                }
            };
            match rng.index(pool.len()) {
                Some(i) => (Value::String(pool[i].to_owned()), explored),
                None => (spec.default.clone(), false),
            }
        }
        DialType::Seed => {
            let mut seed = String::with_capacity(6);
            for _ in 0..6 {
                let i = rng.below(SEED_LETTERS.len() as u64) as usize;
                seed.push(SEED_LETTERS[i] as char);
            }
            (Value::String(seed), false)
        }
        DialType::Vec2 | DialType::Vec3 => {
            let len = if spec.ty == DialType::Vec2 { 2 } else { 3 };
            let lo = spec.min.filter(|m| m.is_finite());
            let hi = spec.max.filter(|m| m.is_finite());
            match (lo, hi) {
                (Some(lo), Some(hi)) if hi > lo => {
                    let items = (0..len).map(|_| from_f64(rounded(rng.closed(lo, hi), 4))).collect();
                    (Value::Array(items), false)
                }
                _ => (spec.default.clone(), false),
            }
        }
        // A camera has no range to roll in; it keeps its value.
        DialType::Camera3d => (spec.default.clone(), false),
    }
}

/// Which dials a roll covers, and which it leaves alone with why.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RollPlan {
    pub ids: Vec<String>,
    pub skipped: BTreeMap<String, String>,
}

/// `AppCommandHandler.rollPlan`: with no dials named, every visible live dial (and not `press:
/// fixed`); then locked dials are `"locked"`, dials the designer holds are `"held"`, and with no
/// dials named, dials a state is setting right now are `"driven"`.
pub fn roll_plan(
    specs: &[DialSpec],
    named: Option<&[String]>,
    locked: &HashSet<String>,
    held: &HashSet<String>,
    driven: &HashSet<String>,
) -> RollPlan {
    let candidates: Vec<String> = match named {
        Some(named) => named.to_vec(),
        None => specs
            .iter()
            .filter(|s| s.hidden != Some(true) && s.is_live() && !s.roll_fixed)
            .map(|s| s.id.clone())
            .collect(),
    };
    plan(candidates, |id| {
        if locked.contains(id) {
            Some("locked")
        } else if held.contains(id) {
            Some("held")
        } else if named.is_none() && driven.contains(id) {
            Some("driven")
        } else {
            None
        }
    })
}

/// `AppCommandHandler.resetPlan`: with no dials named, every dial that isn't locked. Held dials always
/// wait.
pub fn reset_plan(
    specs: &[DialSpec],
    named: Option<&[String]>,
    locked: &HashSet<String>,
    held: &HashSet<String>,
) -> RollPlan {
    let candidates: Vec<String> = match named {
        Some(named) => named.to_vec(),
        None => specs.iter().map(|s| s.id.clone()).collect(),
    };
    plan(candidates, |id| {
        if named.is_none() && locked.contains(id) {
            Some("locked")
        } else if held.contains(id) {
            Some("held")
        } else {
            None
        }
    })
}

fn plan(candidates: Vec<String>, skip: impl Fn(&str) -> Option<&'static str>) -> RollPlan {
    let mut out = RollPlan::default();
    for id in candidates {
        match skip(&id) {
            Some(why) => {
                out.skipped.insert(id, why.to_owned());
            }
            None => out.ids.push(id),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn number_spec() -> DialSpec {
        DialSpec::new("n", DialType::Number, json!(0.5)).with_range(Some(0.0), Some(1.0), Some(0.1))
    }

    #[test]
    fn clamp_number_steps_then_bounds() {
        let spec = number_spec();
        assert_eq!(clamp(&spec, &json!(0.30000000000000004)), json!(0.3));
        assert_eq!(clamp(&spec, &json!(0.25)), json!(0.3));
        assert_eq!(clamp(&spec, &json!(1.06)), json!(1));
        assert_eq!(clamp(&spec, &json!(true)), json!(1));
        assert_eq!(clamp(&spec, &json!("0.4")), json!(0.5));
    }

    #[test]
    fn check_messages() {
        let spec = number_spec();
        assert_eq!(check(&spec, &json!(true)).as_deref(), Some("n takes a number"));
        let c = DialSpec::new("c", DialType::Color, json!("#000000"));
        assert_eq!(check(&c, &json!("ff0000")).as_deref(), Some("c takes \"#rrggbb\" or \"#rrggbbaa\""));
        assert_eq!(check(&c, &json!("#ff0000")), None);
        let m = DialSpec::new("m", DialType::Choice, json!("a")).with_options(&["a", "b"]);
        assert_eq!(check(&m, &json!("z")).as_deref(), Some("m takes one of: a, b"));
        let free = DialSpec::new("m", DialType::Choice, json!("a"));
        assert_eq!(check(&free, &json!(1)).as_deref(), Some("m takes a word"));
        let s = DialSpec::new("s", DialType::Seed, json!("a1"));
        assert_eq!(check(&s, &json!(1.5)).as_deref(), Some("s takes a word or a whole number"));
        assert_eq!(check(&s, &json!(12)), None);
    }

    #[test]
    fn overrides_compare_clamped() {
        let c = DialSpec::new("c", DialType::Color, json!("#ff0000"));
        let values = json!({"c": "#FF0000"});
        assert!(overrides(std::slice::from_ref(&c), values.as_object().unwrap()).is_empty());
        let values = json!({"c": "#00ff00"});
        assert_eq!(overrides(&[c], values.as_object().unwrap()).len(), 1);
    }

    #[test]
    fn seed_floats_match_metal_source_tests() {
        let expect = |parts: [f32; 4]| parts.map(|p| p / 65535.0);
        assert_eq!(seed_to_vec4("a1"), expect([17703.0, 46405.0, 4871.0, 2204.0]));
        assert_eq!(seed_to_vec4(""), expect([8997.0, 33826.0, 40164.0, 52210.0]));
        assert_eq!(seed_to_vec4("riso"), expect([46718.0, 63593.0, 17439.0, 45595.0]));
    }

    #[test]
    fn rolls_land_in_sweet_spot_and_skip_locked() {
        let specs = vec![
            DialSpec::new("n", DialType::Number, json!(0)).with_range(Some(0.0), Some(1.0), None).with_sweet(vec![json!(0.2), json!(0.4)]),
            DialSpec::new("s", DialType::Seed, json!("a1")),
            DialSpec::new("h", DialType::Number, json!(0)).with_range(Some(0.0), Some(1.0), None),
        ];
        let mut specs = specs;
        specs[2].hidden = Some(true);
        let locked: HashSet<String> = ["s".to_owned()].into_iter().collect();
        let current = resolved(&specs, None);
        let mut rng = Rng::from_seed_str("t");
        for _ in 0..200 {
            let r = roll(&specs, &current, None, &locked, RollMode::SweetOnly, &mut rng);
            let n = r.values["n"].as_f64().unwrap();
            assert!((0.2..=0.4).contains(&n), "{n}");
            assert_eq!((n * 10_000.0).round() / 10_000.0, n);
            assert_eq!(r.values["s"], json!("a1"));
            assert_eq!(r.values["h"], json!(0));
            assert_eq!(r.skipped.get("s").map(String::as_str), Some("locked"));
        }
        let seed = roll_one(&specs[1], RollMode::SweetOnly, &mut rng).0;
        let seed = seed.as_str().unwrap();
        assert_eq!(seed.len(), 6);
        assert!(seed.bytes().all(|b| SEED_LETTERS.contains(&b)));
    }

    #[test]
    fn explore15_marks_draws_past_sweet() {
        let spec = DialSpec::new("n", DialType::Number, json!(0.5))
            .with_range(Some(0.0), Some(1.0), Some(0.01))
            .with_sweet(vec![json!(0.4), json!(0.6)]);
        let mut rng = Rng::from_seed_str("explore");
        let mut explored = 0;
        for _ in 0..2000 {
            let (v, e) = roll_one(&spec, RollMode::Explore15, &mut rng);
            let v = clamp(&spec, &v).as_f64().unwrap();
            if e {
                explored += 1;
                assert!((0.33..=0.67).contains(&v), "{v}");
            } else {
                assert!((0.4..=0.6).contains(&v), "{v}");
            }
        }
        assert!((200..=400).contains(&explored), "{explored}");
    }

    #[test]
    fn plans_follow_the_app() {
        let specs = vec![
            DialSpec::new("a", DialType::Number, json!(0)),
            DialSpec::new("b", DialType::Number, json!(0)),
            DialSpec::new("c", DialType::Number, json!(0)),
            DialSpec::new("d", DialType::Number, json!(0)),
        ];
        let set = |ids: &[&str]| ids.iter().map(|s| (*s).to_owned()).collect::<HashSet<String>>();
        let p = roll_plan(&specs, None, &set(&["a"]), &set(&["b"]), &set(&["c"]));
        assert_eq!(p.ids, vec!["d".to_owned()]);
        assert_eq!(p.skipped.len(), 3);
        let named = vec!["c".to_owned(), "a".to_owned()];
        let p = roll_plan(&specs, Some(named.as_slice()), &set(&["a"]), &set(&[]), &set(&["c"]));
        assert_eq!(p.ids, vec!["c".to_owned()]);
        let p = reset_plan(&specs, Some(named.as_slice()), &set(&["a"]), &set(&[]));
        assert_eq!(p.ids, named);
    }
}
