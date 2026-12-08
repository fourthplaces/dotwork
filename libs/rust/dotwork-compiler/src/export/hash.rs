//! Content hashes: `sha256:<64 hex digits>` over bytes, and over a JSON value in one of two canonical
//! texts. Both sort keys at every depth, write no whitespace, write strings exactly, write integers
//! (`u64` and `i64`, beyond 2^53 too) exactly, and write a whole decimal (`3.0`) as the integer it
//! is, so the same value hashes the same whatever key order or `3` versus `3.0` a file used.
//!
//! - **Stable** ([`stable_json`], [`stable_value_hash`]) is what every stage input hash, runner
//!   hash, `skinHash` and receipt hash is taken over (docs/skin-dsl-and-springs.md, section 7,
//!   crack 7). A
//!   decimal (a number serde_json holds as an `f64`) is written as StableJSON writes it
//!   ([`dotwork_runtime::schema::stable_number`]: 12 significant digits, formatted in software, so arm64, x64,
//!   WASM and Android write the same text). A param a few ULPs off (`0.1 + 0.2` against `0.3`, an `exp`
//!   one ULP apart on two machines) hashes the same; a change a person could see (the 12th digit and
//!   up) hashes differently. The rounding is relative, so a small value (`1e-13` against `2e-13`)
//!   never collapses to zero. Like any rounding it has edges: two neighbours that straddle a
//!   12-digit boundary still hash apart, which only re-runs a stage. The text is hashed behind
//!   [`STABLE_HASH_TAG`], so a stable hash is never the exact hash of anything.
//! - **Exact** ([`canonical_json`], [`value_hash`]) writes a decimal in serde_json's shortest
//!   round-trip form, bit for bit. It is for payloads, not taste: compiled shaders and JSON slot
//!   payloads enter a stable input as their exact hash, so materially different artifacts never
//!   alias. It is also the unversioned hash every bundle written before stable hashing carries
//!   (`skinHash`, `inputHash`, `runnerHash`), which [`crate::export::PackedBundle::check`] and
//!   [`crate::export::compile`] still accept.
//!
//! Bytes ([`content_hash`]) are never quantized: assets, shader text and SPIR-V keep their exact
//! identity.

use dotwork_runtime::schema::stable_number;
use serde_json::{Number, Value};
use sha2::{Digest, Sha256};

/// The prefix every content hash carries, so a later algorithm can sit beside it.
pub const HASH_PREFIX: &str = "sha256:";

/// What a stable hash's text starts with: the scheme and its version, so stable hashes and exact
/// hashes can never coincide, and a later quantization can sit beside this one.
pub const STABLE_HASH_TAG: &str = "dotwork.stable-json/1\n";

/// `sha256:<hex>` of the bytes.
pub fn content_hash(bytes: &[u8]) -> String {
    format!("{HASH_PREFIX}{}", hex(&Sha256::digest(bytes)))
}

/// `sha256:<hex>` of the value's exact canonical text ([`canonical_json`]): every decimal bit for bit.
/// For payloads and artifacts, and the unversioned hashes of older bundles.
pub fn value_hash(value: &Value) -> String {
    content_hash(canonical_json(value).as_bytes())
}

/// `sha256:<hex>` of [`STABLE_HASH_TAG`] followed by the value's stable canonical text
/// ([`stable_json`]): decimals at StableJSON's 12 significant digits, integers and strings exact.
pub fn stable_value_hash(value: &Value) -> String {
    let mut text = String::from(STABLE_HASH_TAG);
    write_json(value, &mut text, stable_number_text);
    content_hash(text.as_bytes())
}

/// The 64 hex digits of a `sha256:` hash, or `None` when it isn't one.
pub fn hash_hex(hash: &str) -> Option<&str> {
    let hex = hash.strip_prefix(HASH_PREFIX)?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then_some(hex)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[usize::from(byte >> 4)] as char);
        out.push(DIGITS[usize::from(byte & 0x0f)] as char);
    }
    out
}

/// One exact text per value: sorted keys, compact, numbers by value, decimals bit for bit.
pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_json(value, &mut out, canonical_number);
    out
}

/// One stable text per value: [`canonical_json`]'s layout, with every decimal written to StableJSON's
/// 12 significant digits. Integers and strings are written exactly.
pub fn stable_json(value: &Value) -> String {
    let mut out = String::new();
    write_json(value, &mut out, stable_number_text);
    out
}

fn write_json(value: &Value, out: &mut String, number: fn(&Number) -> String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&number(n)),
        Value::String(text) => out.push_str(&serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json(item, out, number);
            }
            out.push(']');
        }
        Value::Object(fields) => {
            let mut keys: Vec<&String> = fields.keys().collect();
            keys.sort();
            out.push('{');
            for (index, key) in keys.into_iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(key).unwrap_or_else(|_| "\"\"".to_string()));
                out.push(':');
                write_json(&fields[key], out, number);
            }
            out.push('}');
        }
    }
}

/// 2^53: below it every whole decimal is exactly an integer.
const EXACT: f64 = 9_007_199_254_740_992.0;

fn canonical_number(number: &Number) -> String {
    if let Some(n) = number.as_u64() {
        return n.to_string();
    }
    if let Some(n) = number.as_i64() {
        return n.to_string();
    }
    let n = number.as_f64().unwrap_or(f64::NAN);
    if n == 0.0 {
        return "0".to_string();
    }
    if n.fract() == 0.0 && n.abs() < EXACT {
        return format!("{}", n as i64);
    }
    Value::Number(number.clone()).to_string()
}

/// An integer exactly as read; a decimal as StableJSON writes it. A decimal's text is an integer's
/// only when it is that integer (whole and below 10^15); otherwise it has a `.` or an exponent, so a
/// decimal never reads as a different integer.
fn stable_number_text(number: &Number) -> String {
    if let Some(n) = number.as_u64() {
        return n.to_string();
    }
    if let Some(n) = number.as_i64() {
        return n.to_string();
    }
    match number.as_f64() {
        Some(n) => stable_number(n),
        None => Value::Number(number.clone()).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn next_ulp(x: f64) -> f64 {
        // One step away from zero: the neighbouring double of the same sign.
        f64::from_bits(x.to_bits() + 1)
    }

    #[test]
    fn standard_vectors() {
        assert_eq!(content_hash(b""), "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(content_hash(b"abc"), "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(hash_hex(&content_hash(b"x")).is_some());
        assert!(hash_hex(&stable_value_hash(&json!(1))).is_some(), "a stable hash is a sha256: hash too");
        assert_eq!(hash_hex("sha256:ABC"), None);
    }

    #[test]
    fn one_text_per_value() {
        let a = json!({ "b": [1, 2.5, 3.0], "a": { "y": -0.0, "x": 9007199254740993u64 } });
        let b: Value = serde_json::from_str(r#"{"a":{"x":9007199254740993,"y":0},"b":[1.0,2.5,3]}"#).unwrap();
        assert_eq!(canonical_json(&a), r#"{"a":{"x":9007199254740993,"y":0},"b":[1,2.5,3]}"#);
        assert_eq!(value_hash(&a), value_hash(&b));
        // No float noise here, so the stable text is the same text.
        assert_eq!(stable_json(&a), canonical_json(&a));
        assert_eq!(stable_value_hash(&a), stable_value_hash(&b));
    }

    #[test]
    fn the_exact_hash_is_the_unversioned_one_older_bundles_carry() {
        // Pinned: the text and digest every bundle before stable hashing was stamped with.
        let value = json!({ "gain": 0.1 + 0.2, "n": 9007199254740993u64, "s": "x" });
        assert_eq!(canonical_json(&value), r#"{"gain":0.30000000000000004,"n":9007199254740993,"s":"x"}"#);
        assert_eq!(value_hash(&value), content_hash(canonical_json(&value).as_bytes()));
    }

    #[test]
    fn stable_hashes_are_their_own_scheme_with_the_same_key_order() {
        let value = json!({ "b": [1, "x", null, true], "a": { "y": 2 } });
        assert_eq!(stable_json(&value), r#"{"a":{"y":2},"b":[1,"x",null,true]}"#);
        assert_eq!(stable_value_hash(&value), content_hash(format!("{STABLE_HASH_TAG}{}", stable_json(&value)).as_bytes()));
        assert_ne!(stable_value_hash(&value), value_hash(&value), "a stable hash is never an exact one");
        let respelled: Value = serde_json::from_str(r#"{"a":{"y":2.0},"b":[1.0,"x",null,true]}"#).unwrap();
        assert_eq!(stable_value_hash(&respelled), stable_value_hash(&value));
        assert_eq!(stable_json(&json!([0.1 + 0.2, 1.0 / 3.0, -0.0, 1e-5])), "[0.3,0.333333333333,0,1e-05]");
    }

    #[test]
    fn adjacent_ulps_hash_the_same_and_the_exact_hash_tells_them_apart() {
        assert_eq!((0.1f64 + 0.2).to_bits(), 0.3f64.to_bits() + 1, "0.1 + 0.2 is 0.3's neighbour");
        for x in [0.3, 0.672, 1.2, 47.0 / 3.0, 1e-7, 123.456, -0.85, 2.4e9] {
            let (a, b) = (json!({ "gain": x }), json!({ "gain": next_ulp(x) }));
            assert_eq!(stable_value_hash(&a), stable_value_hash(&b), "{x}");
            assert_ne!(value_hash(&a), value_hash(&b), "{x}: the exact hash keeps every bit");
        }
    }

    #[test]
    fn integers_stay_exact_beyond_2_pow_53() {
        let a = json!({ "n": 9007199254740993u64 });
        let b = json!({ "n": 9007199254740992u64 });
        assert_eq!(stable_json(&a), r#"{"n":9007199254740993}"#);
        assert_ne!(stable_value_hash(&a), stable_value_hash(&b));
        assert_ne!(stable_value_hash(&json!(-9007199254740993i64)), stable_value_hash(&json!(-9007199254740992i64)));
        assert_ne!(stable_value_hash(&json!(u64::MAX)), stable_value_hash(&json!(u64::MAX - 1)));
        assert_ne!(
            stable_value_hash(&json!(1_000_000_000_000_001u64)),
            stable_value_hash(&json!(1_000_000_000_000_000u64)),
            "integers aren't rounded to 12 digits"
        );
        // The nearest double isn't the integer, and its text never reads as one.
        let nearest = json!({ "n": 9007199254740993u64 as f64 });
        assert_ne!(stable_value_hash(&a), stable_value_hash(&nearest));
        assert!(stable_json(&nearest).contains('.') || stable_json(&nearest).contains('e'), "{}", stable_json(&nearest));
        // Read from text, an integer stays one.
        let parsed: Value = serde_json::from_str(r#"{"n":9007199254740993}"#).unwrap();
        assert_eq!(stable_value_hash(&parsed), stable_value_hash(&a));
    }

    #[test]
    fn a_change_a_person_could_see_hashes_differently() {
        for (a, b) in [
            (0.3, 0.3001),
            (0.3, 0.300000000001),
            (1e-13, 2e-13),
            (0.0, 1e-300),
            (47.0, 47.5),
            (-0.5, 0.5),
            (1e20, 1.0000000001e20),
        ] {
            assert_ne!(stable_value_hash(&json!(a)), stable_value_hash(&json!(b)), "{a} against {b}");
        }
    }

    #[test]
    fn strings_and_bytes_are_never_quantized() {
        assert_ne!(stable_value_hash(&json!("0.30000000000000004")), stable_value_hash(&json!("0.3")));
        assert_ne!(stable_value_hash(&json!("0.3")), stable_value_hash(&json!(0.3)), "a string isn't its number");
        assert_ne!(content_hash(&(0.1f64 + 0.2).to_le_bytes()), content_hash(&0.3f64.to_le_bytes()));
    }
}
