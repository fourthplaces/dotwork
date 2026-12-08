//! JSON text, written the way Dotwork writes it.
//!
//! There is no JSON value type here: every value is a [`serde_json::Value`], whose integers keep their
//! exact `u64`/`i64` value and whose decimals read back bit for bit (the workspace turns on serde_json's
//! `float_roundtrip`). This module only turns values into text: the stable board layout (`StableJSON`
//! in `Board.swift`), the compact sorted form Swift's `JSONEncoder` gives the validator's messages,
//! and the number forms Swift prints, so boards and messages match the macOS app byte for byte.

use serde_json::{Number, Value};

/// The path step that stands for any element of a list (`StableJSON.element`).
pub const ELEMENT: &str = "[]";

/// An object or list that holds only plain values goes on one line when the line fits in this many characters.
const WIDTH: usize = 120;

/// For the object at a path, the keys to write first, in order; its other keys follow, sorted.
pub type KeyOrder = fn(&[&str]) -> &'static [&'static str];

/// `StableJSON.text`: two-space indents, objects and lists that hold only plain values on one line
/// when they fit, keys in the given order then sorted, numbers without float noise. No trailing
/// newline.
pub fn stable_text(value: &Value, order: KeyOrder) -> String {
    let mut path = Vec::new();
    stable_write(value, &mut path, 0, order)
}

fn stable_write<'a>(value: &'a Value, path: &mut Vec<&'a str>, indent: usize, order: KeyOrder) -> String {
    let pad = " ".repeat(indent);
    let inner = " ".repeat(indent + 2);
    match value {
        Value::Object(fields) => {
            if fields.is_empty() {
                return "{}".to_string();
            }
            let mut keys: Vec<&'a str> = Vec::with_capacity(fields.len());
            for wanted in order(path.as_slice()) {
                if let Some(key) = fields.keys().find(|key| key.as_str() == *wanted) {
                    keys.push(key.as_str());
                }
            }
            for key in fields.keys() {
                if !keys.contains(&key.as_str()) {
                    keys.push(key.as_str());
                }
            }
            let mut entries = Vec::with_capacity(keys.len());
            for key in keys {
                let Some(child) = fields.get(key) else { continue };
                path.push(key);
                let text = stable_write(child, path, indent + 2, order);
                path.pop();
                entries.push(format!("{}: {}", string_text(key), text));
            }
            if is_flat(value) {
                let line = format!("{{ {} }}", entries.join(", "));
                if indent + line.chars().count() <= WIDTH {
                    return line;
                }
            }
            let lines: Vec<String> = entries.iter().map(|entry| format!("{inner}{entry}")).collect();
            format!("{{\n{}\n{pad}}}", lines.join(",\n"))
        }
        Value::Array(items) => {
            if items.is_empty() {
                return "[]".to_string();
            }
            let mut entries = Vec::with_capacity(items.len());
            path.push(ELEMENT);
            for item in items {
                entries.push(stable_write(item, path, indent + 2, order));
            }
            path.pop();
            if is_flat(value) {
                let line = format!("[{}]", entries.join(", "));
                if indent + line.chars().count() <= WIDTH {
                    return line;
                }
            }
            let lines: Vec<String> = entries.iter().map(|entry| format!("{inner}{entry}")).collect();
            format!("[\n{}\n{pad}]", lines.join(",\n"))
        }
        Value::String(text) => string_text(text),
        Value::Number(number) => stable_number_text(number),
        Value::Bool(flag) => flag.to_string(),
        Value::Null => "null".to_string(),
    }
}

/// Holds only plain values, or lists of plain values.
fn is_flat(value: &Value) -> bool {
    match value {
        Value::Object(fields) => fields
            .values()
            .all(|child| is_plain(child) || child.as_array().is_some_and(|items| items.iter().all(is_plain))),
        Value::Array(items) => items.iter().all(is_plain),
        _ => true,
    }
}

fn is_plain(value: &Value) -> bool {
    !matches!(value, Value::Object(_) | Value::Array(_))
}

/// An integer exactly as read; a decimal through [`stable_number`].
fn stable_number_text(number: &Number) -> String {
    if let Some(n) = number.as_u64() {
        return n.to_string();
    }
    if let Some(n) = number.as_i64() {
        return n.to_string();
    }
    stable_number(number.as_f64().unwrap_or(f64::NAN))
}

/// `StableJSON.number`: whole numbers without a decimal point; others to 12 significant digits, which
/// drops noise like the 4 in 0.30000000000000004 and changes nothing a person would see.
pub fn stable_number(n: f64) -> String {
    if !n.is_finite() {
        return "null".to_string();
    }
    // `{:.11e}` is `%.12g`'s 12 significant digits; parsing either text gives the same double.
    let clean: f64 = format!("{n:.11e}").parse().unwrap_or(n);
    if clean == clean.round() && clean.abs() < 1e15 {
        return format!("{}", clean as i64);
    }
    swift_description(clean)
}

/// A string as JSON, without escaping `/`.
pub(crate) fn string_text(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

/// `LookValidator.format`: a whole number below 10^15 without a decimal point, anything else the way
/// Swift prints a `Double`. Every number in a Dotwork message is written this way.
pub fn format_number(n: f64) -> String {
    if n == n.round() && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    swift_description(n)
}

/// A value the way Swift's `JSONEncoder` writes it with sorted keys and unescaped slashes: compact,
/// integers exact, decimals as Swift prints them with a trailing `.0` dropped. The validator quotes
/// values this way.
#[cfg(feature = "legacy-codecs")]
pub(crate) fn compact_text(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => encoder_number_text(number),
        Value::String(text) => string_text(text),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(compact_text).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Object(fields) => {
            let parts: Vec<String> =
                fields.iter().map(|(key, child)| format!("{}:{}", string_text(key), compact_text(child))).collect();
            format!("{{{}}}", parts.join(","))
        }
    }
}

#[cfg(feature = "legacy-codecs")]
fn encoder_number_text(number: &Number) -> String {
    if let Some(n) = number.as_u64() {
        return n.to_string();
    }
    if let Some(n) = number.as_i64() {
        return n.to_string();
    }
    let text = swift_description(number.as_f64().unwrap_or(f64::NAN));
    match text.strip_suffix(".0") {
        Some(whole) => whole.to_string(),
        None => text,
    }
}

/// `Double.description` in Swift: the shortest digits that read back as the same double, in decimal
/// form unless the decimal exponent is below -3 or the magnitude is above 2^54, where it switches to
/// `d.ddde±XX` (at least two exponent digits). Whole numbers in decimal form end in `.0`.
pub(crate) fn swift_description(n: f64) -> String {
    if n.is_nan() {
        return "nan".to_string();
    }
    if n.is_infinite() {
        return if n < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    if n == 0.0 {
        return if n.is_sign_negative() { "-0.0" } else { "0.0" }.to_string();
    }
    let sign = if n < 0.0 { "-" } else { "" };
    // Rust's `{:e}` gives the shortest round-trip digits, the same ones Swift picks.
    let scientific = format!("{:e}", n.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((scientific.as_str(), "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    // The value is 0.<digits> × 10^decimal_exponent.
    let decimal_exponent = exponent + 1;

    if decimal_exponent < -3 || n.abs() > 18_014_398_509_481_984.0 {
        let (first, rest) = digits.split_at(1);
        let fraction = if rest.is_empty() { String::new() } else { format!(".{rest}") };
        let power = decimal_exponent - 1;
        let power_sign = if power < 0 { '-' } else { '+' };
        return format!("{sign}{first}{fraction}e{power_sign}{:02}", power.abs());
    }
    if decimal_exponent <= 0 {
        let zeros = "0".repeat(decimal_exponent.unsigned_abs() as usize);
        return format!("{sign}0.{zeros}{digits}");
    }
    let whole_digits = decimal_exponent as usize;
    if digits.len() <= whole_digits {
        let zeros = "0".repeat(whole_digits - digits.len());
        return format!("{sign}{digits}{zeros}.0");
    }
    let (whole, fraction) = digits.split_at(whole_digits);
    format!("{sign}{whole}.{fraction}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn swift_prints_doubles_like_this() {
        assert_eq!(swift_description(0.1), "0.1");
        assert_eq!(swift_description(0.0001), "0.0001");
        assert_eq!(swift_description(1e-5), "1e-05");
        assert_eq!(swift_description(1.5e-7), "1.5e-07");
        assert_eq!(swift_description(100.0), "100.0");
        assert_eq!(swift_description(-2.5), "-2.5");
        assert_eq!(swift_description(123456.789), "123456.789");
        assert_eq!(swift_description(1e20), "1e+20");
        assert_eq!(swift_description(9007199254740992.0), "9007199254740992.0");
        assert_eq!(swift_description(0.0), "0.0");
    }

    /// The numbers `boardsWriteKeysInAFixedOrderWithoutFloatNoise` pins in BoardFileTests.swift.
    #[test]
    fn stable_numbers_drop_float_noise() {
        assert_eq!(stable_number(1e-5), "1e-05");
        assert_eq!(stable_number(-0.0), "0");
        assert_eq!(stable_number(1080.0), "1080");
        assert_eq!(stable_number(0.1 + 0.2), "0.3");
        assert_eq!(stable_number(1.0 / 3.0), "0.333333333333");
        assert_eq!(stable_number(f64::NAN), "null");
        assert_eq!(string_text("a/b \"c\""), r#""a/b \"c\"""#);
    }

    #[test]
    fn integers_are_written_exactly() {
        let value = json!({ "big": 9007199254740993u64, "low": -9007199254740993i64, "half": 0.5 });
        assert_eq!(stable_text(&value, |_| &[]), r#"{ "big": 9007199254740993, "half": 0.5, "low": -9007199254740993 }"#);
        assert_eq!(compact_text(&value), r#"{"big":9007199254740993,"half":0.5,"low":-9007199254740993}"#);
    }

    #[test]
    fn messages_quote_values_like_json_encoder() {
        assert_eq!(compact_text(&json!([3.0])), "[3]");
        assert_eq!(compact_text(&json!([-2, 12.5])), "[-2,12.5]");
        assert_eq!(compact_text(&json!(["x"])), r#"["x"]"#);
        assert_eq!(compact_text(&json!({ "b": 1, "a": "/" })), r#"{"a":"/","b":1}"#);
        assert_eq!(format_number(12.0), "12");
        assert_eq!(format_number(-0.1), "-0.1");
        assert_eq!(format_number(-0.0), "0");
        assert_eq!(format_number(1e20), "1e+20");
    }

    #[test]
    fn long_flat_lines_break() {
        let long: Vec<String> = (0..30).map(|i| format!("item{i}")).collect();
        let text = stable_text(&json!({ "list": long }), |_| &[]);
        assert!(text.starts_with("{\n  \"list\": [\n    \"item0\",\n"));
        assert!(text.ends_with("\n  ]\n}"));
    }
}
