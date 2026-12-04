//! Content hashes: `sha256:<64 hex digits>` over bytes, and over a JSON value in one canonical text
//! (keys sorted at every depth, no whitespace, integers exact, a decimal that is a whole number below
//! 2^53 written as that integer, other decimals in serde_json's shortest round-trip form). The same
//! value always hashes the same, whatever key order or `3` versus `3.0` a file used.

use serde_json::{Number, Value};
use sha2::{Digest, Sha256};

/// The prefix every content hash carries, so a later algorithm can sit beside it.
pub const HASH_PREFIX: &str = "sha256:";

/// `sha256:<hex>` of the bytes.
pub fn content_hash(bytes: &[u8]) -> String {
    format!("{HASH_PREFIX}{}", hex(&Sha256::digest(bytes)))
}

/// `sha256:<hex>` of the value's canonical text ([`canonical_json`]).
pub fn value_hash(value: &Value) -> String {
    content_hash(canonical_json(value).as_bytes())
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

/// One text per value: sorted keys, compact, numbers by value.
pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => out.push_str(&canonical_number(number)),
        Value::String(text) => out.push_str(&serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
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
                write_canonical(&fields[key], out);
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn standard_vectors() {
        assert_eq!(content_hash(b""), "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(content_hash(b"abc"), "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(hash_hex(&content_hash(b"x")).is_some());
        assert_eq!(hash_hex("sha256:ABC"), None);
    }

    #[test]
    fn one_text_per_value() {
        let a = json!({ "b": [1, 2.5, 3.0], "a": { "y": -0.0, "x": 9007199254740993u64 } });
        let b: Value = serde_json::from_str(r#"{"a":{"x":9007199254740993,"y":0},"b":[1.0,2.5,3]}"#).unwrap();
        assert_eq!(canonical_json(&a), r#"{"a":{"x":9007199254740993,"y":0},"b":[1,2.5,3]}"#);
        assert_eq!(value_hash(&a), value_hash(&b));
    }
}
