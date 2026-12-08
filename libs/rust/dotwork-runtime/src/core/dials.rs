//! Pure dial clamping, hex colors, FNV-1a seed hashing, 4-layer value precedence stack,
//! and deterministic `u64` sweet-spot rolling.

use serde_json::Value;
use std::collections::BTreeMap;

use crate::core::skin::{Param, ParamType};

#[derive(Debug, Clone, PartialEq)]
pub enum DialValue {
    Number(f64),
    Color(String),
    Bool(bool),
    Choice(String),
    Seed(String),
    Vec2([f64; 2]),
}

/// Counts decimal digits of a finite floating-point step/bound (capped at 9).
fn decimals_of(v: f64) -> u32 {
    if !v.is_finite() {
        return 0;
    }
    let mut scaled = v.abs();
    let mut places = 0u32;
    while places < 9 && (scaled - scaled.round()).abs() > 1e-9 * scaled.abs().max(1.0) {
        scaled *= 10.0;
        places += 1;
    }
    places
}

/// Canonical number clamp matching Dotwork `Dials.clamp` semantics, plus optional
/// shortest-arc modular `wrap` (e.g. `wrap = 360.0` for angles).
pub fn clamp_number(
    raw: f64,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
    wrap: Option<f64>,
) -> f64 {
    let mut v = if raw.is_finite() { raw } else { 0.0 };

    if let Some(period) = wrap.filter(|p| p.is_finite() && *p > 0.0) {
        let base = min.unwrap_or(0.0);
        v = ((v - base).rem_euclid(period)) + base;
    }

    if let Some(s) = step.filter(|s| s.is_finite() && *s > 0.0) {
        let origin = min.unwrap_or(0.0);
        // Rust f64::round() is round-half-away-from-zero, matching Swift's `.rounded()`.
        v = origin + ((v - origin) / s).round() * s;
    }

    if wrap.is_none() {
        if let Some(lo) = min {
            v = v.max(lo);
        }
        if let Some(hi) = max {
            v = v.min(hi);
        }
    }

    // Eliminate float dust (e.g. 0.30000000000000004)
    let mut d = 0u32;
    if let Some(s) = step {
        d = d.max(decimals_of(s));
    }
    if let Some(lo) = min {
        d = d.max(decimals_of(lo));
    }
    if let Some(hi) = max {
        d = d.max(decimals_of(hi));
    }
    if step.is_some() {
        let pow = 10_f64.powi(d as i32);
        v = (v * pow).round() / pow;
    }
    if v == 0.0 {
        0.0 // normalize -0.0
    } else {
        v
    }
}

/// Parses `#rrggbb` or `#rrggbbaa` into normalized `[r, g, b, a]` in `0.0..=1.0`.
pub fn hex_to_rgba(hex: &str) -> Option<[f32; 4]> {
    let body = hex.strip_prefix('#')?;
    if !body.is_ascii() || (body.len() != 6 && body.len() != 8) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&body[i..i + 2], 16).ok();
    let r = byte(0)? as f32 / 255.0;
    let g = byte(2)? as f32 / 255.0;
    let b = byte(4)? as f32 / 255.0;
    let a = if body.len() == 8 {
        byte(6)? as f32 / 255.0
    } else {
        1.0
    };
    Some([r, g, b, a])
}

/// Four floats in `0..=1` from a seed string: 64-bit FNV-1a over UTF-8 bytes,
/// split into four 16-bit lanes from the low end, each divided by `65535.0`.
/// Bit-identical to Dotwork `MetalSource.seedFloats` and Dotwork `rng_seedFloats`.
pub fn seed_floats(seed: &str) -> [f32; 4] {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in seed.as_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    [
        ((hash & 0xffff) as f32) / 65535.0,
        (((hash >> 16) & 0xffff) as f32) / 65535.0,
        (((hash >> 32) & 0xffff) as f32) / 65535.0,
        (((hash >> 48) & 0xffff) as f32) / 65535.0,
    ]
}

/// 4-layer value precedence stack (bottom → top):
///   0. Skin param defaults
///   1. Active Scene params (resetting unmentioned scene params to default)
///   2. External / manual live overrides (`overrides`, e.g. designer edits or React `params` prop)
///   3. Driven StateMachine layer values (`state_driven`, overriding layers 0..2 while active)
///
/// Note: External overrides sit above Scene defaults, while active StateMachine drivers take
/// highest precedence for the dials they currently own/drive (matching `dials.set` + `driven`).
pub fn resolve_value_stack(
    params: &[Param],
    scene_params: &BTreeMap<String, Value>,
    live_overrides: &BTreeMap<String, Value>,
    state_driven: &BTreeMap<String, Value>,
) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for p in params {
        let chosen = state_driven
            .get(&p.id)
            .or_else(|| live_overrides.get(&p.id))
            .or_else(|| scene_params.get(&p.id))
            .unwrap_or(&p.default);
        out.insert(p.id.clone(), clamp_json_value(p, chosen));
    }
    out
}

pub fn clamp_json_value(param: &Param, raw: &Value) -> Value {
    match param.param_type {
        ParamType::Number => {
            let n = raw
                .as_f64()
                .or_else(|| param.default.as_f64())
                .unwrap_or(0.0);
            Value::from(clamp_number(n, param.min, param.max, param.step, param.wrap))
        }
        ParamType::Bool => Value::Bool(
            raw.as_bool()
                .or_else(|| param.default.as_bool())
                .unwrap_or(false),
        ),
        ParamType::Color => {
            if let Some(s) = raw.as_str().filter(|s| hex_to_rgba(s).is_some()) {
                Value::String(s.to_ascii_lowercase())
            } else {
                param.default.clone()
            }
        }
        ParamType::Choice => {
            if let (Some(s), Some(opts)) = (raw.as_str(), param.options.as_ref()) {
                if opts.iter().any(|o| o == s) {
                    return Value::String(s.to_string());
                }
            }
            param.default.clone()
        }
        ParamType::Seed => {
            if let Some(s) = raw.as_str() {
                Value::String(s.to_string())
            } else if let Some(i) = raw.as_i64() {
                Value::String(i.to_string())
            } else {
                param.default.clone()
            }
        }
        ParamType::Vec2 => {
            if let Some(arr) = raw.as_array().filter(|a| a.len() == 2) {
                if let (Some(x), Some(y)) = (arr[0].as_f64(), arr[1].as_f64()) {
                    return serde_json::json!([
                        clamp_number(x, param.min, param.max, param.step, None),
                        clamp_number(y, param.min, param.max, param.step, None)
                    ]);
                }
            }
            param.default.clone()
        }
    }
}

/// Pure `u64` deterministic SplitMix64 PRNG so sweet-spot rolls and `RenderReceipt`
/// ledgers are bit-identical across macOS, iOS, Android, Linux, and WASM.
struct SplitMix64(u64);

impl SplitMix64 {
    fn from_seed(seed: &str) -> Self {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in seed.as_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        Self(h)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn next_unit(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

/// Deterministically rolls unlocked, visible, live params within their sweet spots.
pub fn roll_dials(
    params: &[Param],
    seed: &str,
    locked: &[String],
) -> BTreeMap<String, Value> {
    const SEED_ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut rng = SplitMix64::from_seed(seed);
    let mut out = BTreeMap::new();

    for p in params {
        if p.hidden || locked.iter().any(|id| id == &p.id) {
            continue;
        }
        match p.param_type {
            ParamType::Number => {
                let (lo, hi) = p
                    .sweet
                    .as_ref()
                    .and_then(|s| Some((s.first()?.as_f64()?, s.get(1)?.as_f64()?)))
                    .unwrap_or((p.min.unwrap_or(0.0), p.max.unwrap_or(1.0)));
                let raw = lo + rng.next_unit() * (hi - lo);
                out.insert(
                    p.id.clone(),
                    Value::from(clamp_number(raw, p.min, p.max, p.step, p.wrap)),
                );
            }
            ParamType::Color => {
                if let Some(palette) = p.sweet.as_ref().filter(|s| !s.is_empty()) {
                    let idx = (rng.next_u64() as usize) % palette.len();
                    out.insert(p.id.clone(), clamp_json_value(p, &palette[idx]));
                }
            }
            ParamType::Choice => {
                let pool = p.sweet.as_ref().filter(|s| !s.is_empty());
                if let Some(pool) = pool {
                    let idx = (rng.next_u64() as usize) % pool.len();
                    out.insert(p.id.clone(), clamp_json_value(p, &pool[idx]));
                } else if let Some(opts) = p.options.as_ref().filter(|o| !o.is_empty()) {
                    let idx = (rng.next_u64() as usize) % opts.len();
                    out.insert(p.id.clone(), Value::String(opts[idx].clone()));
                }
            }
            ParamType::Bool => {
                out.insert(p.id.clone(), Value::Bool(rng.next_u64() & 1 == 1));
            }
            ParamType::Seed => {
                let mut s = String::with_capacity(6);
                for _ in 0..6 {
                    let idx = (rng.next_u64() as usize) % SEED_ALPHABET.len();
                    s.push(SEED_ALPHABET[idx] as char);
                }
                out.insert(p.id.clone(), Value::String(s));
            }
            ParamType::Vec2 => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::skin::ParamCost;

    #[test]
    fn seed_floats_matches_fnv1a_contract() {
        let a = seed_floats("currents");
        let b = seed_floats("currents");
        assert_eq!(a, b);
        for lane in a {
            assert!((0.0..=1.0).contains(&lane));
        }
        assert_ne!(seed_floats("currents"), seed_floats("a1"));
    }

    #[test]
    fn clamp_number_avoids_float_dust_and_supports_wrap() {
        assert_eq!(clamp_number(0.1 + 0.2, Some(0.0), Some(1.0), Some(0.1), None), 0.3);
        assert_eq!(clamp_number(370.0, Some(0.0), Some(360.0), None, Some(360.0)), 10.0);
        assert_eq!(clamp_number(-15.0, Some(0.0), Some(360.0), None, Some(360.0)), 345.0);
    }

    #[test]
    fn value_stack_enforces_four_layer_precedence() {
        let params = vec![
            Param {
                id: "wake".into(),
                label: None,
                group: None,
                param_type: ParamType::Number,
                min: Some(0.0),
                max: Some(0.3),
                step: Some(0.01),
                wrap: None,
                unit: None,
                options: None,
                default: serde_json::json!(0.18),
                sweet: None,
                role: None,
                cost: ParamCost::Live,
                hidden: false,
                public: true,
                extra: Default::default(),
            },
            Param {
                id: "stir".into(),
                label: None,
                group: None,
                param_type: ParamType::Number,
                min: Some(0.0),
                max: Some(1.0),
                step: Some(0.01),
                wrap: None,
                unit: None,
                options: None,
                default: serde_json::json!(1.0),
                sweet: None,
                role: None,
                cost: ParamCost::Live,
                hidden: true,
                public: false,
                extra: Default::default(),
            },
        ];
        let mut scene = BTreeMap::new();
        scene.insert("wake".into(), serde_json::json!(0.21));
        let mut overrides = BTreeMap::new();
        overrides.insert("wake".into(), serde_json::json!(0.25));
        overrides.insert("stir".into(), serde_json::json!(0.8));
        let mut driven = BTreeMap::new();
        driven.insert("stir".into(), serde_json::json!(0.0));

        let resolved = resolve_value_stack(&params, &scene, &overrides, &driven);
        assert_eq!(resolved["wake"], serde_json::json!(0.25)); // live override beats scene
        assert_eq!(resolved["stir"], serde_json::json!(0.0));  // state driver beats override
    }

    #[test]
    fn deterministic_roll_is_repeatable_and_honors_locks() {
        let params = vec![Param {
            id: "lines".into(),
            label: None,
            group: None,
            param_type: ParamType::Number,
            min: Some(20.0),
            max: Some(260.0),
            step: Some(1.0),
            wrap: None,
            unit: None,
            options: None,
            default: serde_json::json!(118),
            sweet: Some(vec![serde_json::json!(80), serde_json::json!(150)]),
            role: None,
            cost: ParamCost::Live,
            hidden: false,
            public: true,
            extra: Default::default(),
        }];
        let r1 = roll_dials(&params, "story-42", &[]);
        let r2 = roll_dials(&params, "story-42", &[]);
        assert_eq!(r1, r2);
        let n = r1["lines"].as_f64().unwrap();
        assert!((80.0..=150.0).contains(&n));
        assert!(roll_dials(&params, "story-42", &["lines".into()]).is_empty());
    }
}
