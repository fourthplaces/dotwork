//! Helpers over `serde_json::Value`, the one raw wire format every Dotwork crate shares.
//!
//! The Swift engine reads every JSON number as a `Double`. Here integer numbers stay exact
//! (`u64`/`i64`) on the wire; the evaluator reads them as `f64` where Swift does arithmetic and
//! keeps them exact where Swift only asks "is this a whole number" (seed and choice values).

use serde_json::{Map, Number, Value};

use crate::eval::num::{MAX_EXACT, MAX_EXACT_INT};

/// JSON `null`, for lookups that fall back to it.
pub static NULL: Value = Value::Null;

/// The number a value holds as a `Double`, as Swift's `JSONValue.number` reads it. Booleans are not
/// numbers.
#[inline]
pub fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

/// A finite number with no fraction that a `Double` holds exactly (|n| ≤ 2^53), as an integer.
/// Integer JSON numbers are checked exactly, so 2^53 + 1 is refused rather than read as 2^53.
pub fn whole_number(value: &Value) -> Option<i64> {
    let Value::Number(n) = value else {
        return None;
    };
    if let Some(i) = n.as_i64() {
        return (i.unsigned_abs() <= MAX_EXACT_INT).then_some(i);
    }
    if n.is_u64() {
        // Above i64::MAX: far beyond 2^53.
        return None;
    }
    let f = n.as_f64()?;
    (f.is_finite() && f == f.round() && f.abs() <= MAX_EXACT).then_some(f as i64)
}

/// A number value. Whole numbers within ±2^53 are written as integers, so `3` reads back as `3`
/// (as Swift's and JavaScript's encoders write it) rather than `3.0`. Not-finite numbers have no
/// JSON form and become `null`.
pub fn from_f64(n: f64) -> Value {
    if n.is_finite() && n == n.trunc() && n.abs() <= MAX_EXACT {
        return Value::Number(Number::from(n as i64));
    }
    Number::from_f64(n).map_or(Value::Null, Value::Number)
}

/// Equality as Swift's `JSONValue ==` sees it: numbers by value (integers exactly), objects by
/// keys regardless of order.
pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => same_number(x, y),
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(u, v)| same(u, v))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

fn same_number(x: &Number, y: &Number) -> bool {
    if let (Some(a), Some(b)) = (x.as_i64(), y.as_i64()) {
        return a == b;
    }
    if let (Some(a), Some(b)) = (x.as_u64(), y.as_u64()) {
        return a == b;
    }
    match (x.as_f64(), y.as_f64()) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// `a[key]` as an object member.
#[inline]
pub fn get<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    object.get(key)
}

/// `a[key]` as a string.
#[inline]
pub fn get_str<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    object.get(key).and_then(Value::as_str)
}

/// `a[key]` as a number.
#[inline]
pub fn get_f64(object: &Map<String, Value>, key: &str) -> Option<f64> {
    object.get(key).and_then(number)
}

/// `a[key]` as a bool.
#[inline]
pub fn get_bool(object: &Map<String, Value>, key: &str) -> Option<bool> {
    object.get(key).and_then(Value::as_bool)
}

/// `a[key]` as an array.
#[inline]
pub fn get_array<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a Vec<Value>> {
    object.get(key).and_then(Value::as_array)
}

/// `a[key]` as an object.
#[inline]
pub fn get_object<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a Map<String, Value>> {
    object.get(key).and_then(Value::as_object)
}

/// `a[key]` as a list of strings (non-strings dropped), or `None` when it isn't an array.
pub fn get_strings(object: &Map<String, Value>, key: &str) -> Option<Vec<String>> {
    get_array(object, key).map(|items| {
        items.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()
    })
}

/// A JSON number from an `f32` lane (exact: every `f32` is an `f64`).
#[inline]
pub fn from_f32(x: f32) -> Value {
    from_f64(f64::from(x))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn whole_numbers_are_exact() {
        assert_eq!(whole_number(&json!(9_007_199_254_740_992u64)), Some(9_007_199_254_740_992));
        assert_eq!(whole_number(&json!(9_007_199_254_740_993u64)), None);
        assert_eq!(whole_number(&json!(-7)), Some(-7));
        assert_eq!(whole_number(&json!(12.0)), Some(12));
        assert_eq!(whole_number(&json!(1.5)), None);
        assert_eq!(whole_number(&json!(9_007_199_254_740_994.0)), None);
        assert_eq!(whole_number(&json!(u64::MAX)), None);
        assert_eq!(whole_number(&json!(true)), None);
    }

    #[test]
    fn numbers_compare_by_value() {
        assert!(same(&json!(3), &json!(3.0)));
        assert!(same(&json!({"a": [1, 2.0]}), &json!({"a": [1.0, 2]})));
        assert!(!same(&json!(1), &json!(true)));
        assert!(!same(&json!("1"), &json!(1)));
    }

    #[test]
    fn whole_floats_write_as_integers() {
        assert_eq!(from_f64(3.0).to_string(), "3");
        assert_eq!(from_f64(0.5).to_string(), "0.5");
        assert_eq!(from_f64(f64::NAN), Value::Null);
        assert_eq!(from_f64(1e300).as_f64(), Some(1e300));
    }
}
