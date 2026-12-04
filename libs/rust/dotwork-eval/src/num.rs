//! Swift `Double` semantics the evaluator reproduces exactly.
//!
//! LayerThingEngine is the reference. Its results depend on details of Swift's standard library
//! that Rust does differently by default: `min`/`max` with NaN, `.rounded()` (halves away from
//! zero, which `f64::round` matches), `Double(String)`, the shortest-digits `description` that
//! `Dials.decimals` counts, and `CharacterSet.whitespaces`.

/// 2^53: every whole number up to this magnitude is a `Double` exactly.
pub const MAX_EXACT: f64 = 9_007_199_254_740_992.0;

/// 2^53 as an integer, for exact whole-number checks on integer JSON numbers.
pub const MAX_EXACT_INT: u64 = 1 << 53;

/// Swift's `min(x, y)`: `y < x ? y : x`. With a NaN it returns `x`.
#[inline]
pub fn swift_min(x: f64, y: f64) -> f64 {
    if y < x {
        y
    } else {
        x
    }
}

/// Swift's `max(x, y)`: `y >= x ? y : x`. With a NaN it returns `x`.
#[inline]
pub fn swift_max(x: f64, y: f64) -> f64 {
    if y >= x {
        y
    } else {
        x
    }
}

/// `min(1, max(0, x))` as Swift evaluates it: NaN becomes 0.
#[inline]
pub fn clamp01(x: f64) -> f64 {
    swift_min(1.0, swift_max(0.0, x))
}

/// Exact powers of ten for `rounded(_:places:)` (Swift's `pow(10, Double(places))` is exact here).
const POW10: [f64; 16] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15,
];

/// `10^places` for `places` in 0...15 (clamped to that range).
#[inline]
pub fn pow10(places: i32) -> f64 {
    POW10[places.clamp(0, 15) as usize]
}

/// `Dials.rounded`: `n` rounded to `places` decimals, halves away from zero. Numbers too large to
/// carry that many decimals (|n|·10^places ≥ 2^53, or not finite) come back unchanged.
pub fn rounded(n: f64, places: i32) -> f64 {
    let scale = pow10(places);
    let scaled = n.abs() * scale;
    // NaN fails every comparison, so it is named on its own; infinities are >= 2^53.
    if scaled.is_nan() || scaled >= MAX_EXACT {
        return n;
    }
    (n * scale).round() / scale
}

/// `Dials.decimals`: digits after the decimal point in the shortest way to write `x`
/// (0.05 is 2, 1e-05 is 5, 3 is 0), at most 15. Rust's `{:e}` writes the same shortest
/// round-trip digits Swift's `description` does; only the layout differs, and the count of digits
/// after the point in fixed notation is `fraction digits - exponent` either way.
pub fn decimals(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let text = format!("{:e}", x.abs());
    let (mantissa, exponent) = match text.split_once('e') {
        Some((m, e)) => (m, e.parse::<i32>().unwrap_or(0)),
        None => (text.as_str(), 0),
    };
    let fraction = match mantissa.split_once('.') {
        Some((_, f)) => f.len() as i32,
        None => 0,
    };
    (fraction - exponent).clamp(0, 15)
}

/// Swift's `CharacterSet.whitespaces`: CHARACTER TABULATION and Unicode general category Zs.
/// Line breaks are not included.
#[inline]
pub fn is_swift_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | ' '
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
    )
}

/// `text.trimmingCharacters(in: .whitespaces)`.
#[inline]
pub fn trim_whitespaces(text: &str) -> &str {
    text.trim_matches(is_swift_whitespace)
}

/// Swift's `Double(String)`: a decimal number (`1`, `-0.5`, `.5`, `5.`, `1e-3`), a hexadecimal one
/// (`0x1p-2`, `0x.8`), or `inf` / `infinity` / `nan` in any case, each with an optional sign. Nothing
/// else, not even surrounding spaces. Decimals round correctly (Rust's parser, like strtod).
pub fn swift_double(text: &str) -> Option<f64> {
    if text.is_empty() {
        return None;
    }
    if is_decimal(text.as_bytes()) {
        return text.parse::<f64>().ok();
    }
    if let Some(value) = parse_hex(text.as_bytes()) {
        return Some(value);
    }
    parse_special(text)
}

/// `^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$`
fn is_decimal(b: &[u8]) -> bool {
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let int_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - int_start;
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let frac_start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        frac_digits = i - frac_start;
    }
    if int_digits == 0 && frac_digits == 0 {
        return false;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let exp_start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == exp_start {
            return false;
        }
    }
    i == b.len()
}

/// `^([+-]?)0x([0-9a-f]*)\.?([0-9a-f]*)(?:p([+-]?\d+))?$` (case-insensitive) with at least one
/// hex digit, rounded correctly to the nearest `f64` (ties to even).
fn parse_hex(b: &[u8]) -> Option<f64> {
    let mut i = 0;
    let mut negative = false;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        negative = b[i] == b'-';
        i += 1;
    }
    if i + 1 >= b.len() || b[i] != b'0' || (b[i + 1] != b'x' && b[i + 1] != b'X') {
        return None;
    }
    i += 2;
    let mut mantissa: u64 = 0;
    let mut sticky = false;
    let mut exponent: i64 = 0;
    let mut digits = 0usize;
    let mut seen_point = false;
    while i < b.len() {
        let c = b[i];
        if c == b'.' && !seen_point {
            seen_point = true;
            i += 1;
            continue;
        }
        let Some(d) = (c as char).to_digit(16) else {
            break;
        };
        digits += 1;
        if (mantissa >> 60) == 0 {
            mantissa = (mantissa << 4) | u64::from(d);
            if seen_point {
                exponent -= 4;
            }
        } else {
            if d != 0 {
                sticky = true;
            }
            if !seen_point {
                exponent += 4;
            }
        }
        i += 1;
    }
    if digits == 0 {
        return None;
    }
    if i < b.len() && (b[i] == b'p' || b[i] == b'P') {
        i += 1;
        let mut exp_negative = false;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            exp_negative = b[i] == b'-';
            i += 1;
        }
        let start = i;
        let mut e: i64 = 0;
        while i < b.len() && b[i].is_ascii_digit() {
            e = (e * 10 + i64::from(b[i] - b'0')).min(1_000_000);
            i += 1;
        }
        if i == start {
            return None;
        }
        exponent += if exp_negative { -e } else { e };
    }
    if i != b.len() {
        return None;
    }
    let value = compose_binary(mantissa, sticky, exponent);
    Some(if negative { -value } else { value })
}

/// `mantissa · 2^exponent` rounded to 53 bits (ties to even, `sticky` marking dropped non-zero bits).
fn compose_binary(mantissa: u64, sticky: bool, exponent: i64) -> f64 {
    if mantissa == 0 {
        return 0.0;
    }
    let bits = 64 - i64::from(mantissa.leading_zeros());
    let mut keep = mantissa;
    let mut e = exponent;
    if bits > 53 {
        let shift = (bits - 53) as u32;
        let rem = mantissa & ((1u64 << shift) - 1);
        keep = mantissa >> shift;
        let half = 1u64 << (shift - 1);
        if rem > half || (rem == half && (sticky || (keep & 1) == 1)) {
            keep += 1;
        }
        e += i64::from(shift);
    }
    scale_by_power_of_two(keep as f64, e)
}

fn scale_by_power_of_two(mut value: f64, exponent: i64) -> f64 {
    let mut e = exponent.clamp(-2200, 2200);
    while e > 1000 {
        value *= 2f64.powi(1000);
        e -= 1000;
    }
    while e < -1000 {
        value *= 2f64.powi(-1000);
        e += 1000;
    }
    value * 2f64.powi(e as i32)
}

fn parse_special(text: &str) -> Option<f64> {
    let (negative, rest) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    match rest.to_ascii_lowercase().as_str() {
        "inf" | "infinity" => Some(if negative { f64::NEG_INFINITY } else { f64::INFINITY }),
        "nan" => Some(f64::NAN),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swift_min_max_nan() {
        assert_eq!(swift_max(0.0, f64::NAN), 0.0);
        assert!(swift_max(f64::NAN, 0.0).is_nan());
        assert_eq!(swift_min(1.0, f64::NAN), 1.0);
        assert_eq!(clamp01(f64::NAN), 0.0);
        assert_eq!(clamp01(2.0), 1.0);
    }

    #[test]
    fn decimals_matches_swift_description() {
        assert_eq!(decimals(0.05), 2);
        assert_eq!(decimals(1e-5), 5);
        assert_eq!(decimals(3.0), 0);
        assert_eq!(decimals(0.25), 2);
        assert_eq!(decimals(1234.5), 1);
        assert_eq!(decimals(1.5e-5), 6);
        assert_eq!(decimals(1e20), 0);
        assert_eq!(decimals(0.30000000000000004), 15);
        assert_eq!(decimals(f64::INFINITY), 0);
        assert_eq!(decimals(0.0), 0);
    }

    #[test]
    fn rounded_halves_away() {
        assert_eq!(rounded(2.5, 0), 3.0);
        assert_eq!(rounded(-2.5, 0), -3.0);
        assert_eq!(rounded(0.30000000000000004, 1), 0.3);
        assert_eq!(rounded(1e20, 2), 1e20);
    }

    #[test]
    fn swift_double_grammar() {
        assert_eq!(swift_double("1"), Some(1.0));
        assert_eq!(swift_double("-0.5"), Some(-0.5));
        assert_eq!(swift_double(".5"), Some(0.5));
        assert_eq!(swift_double("5."), Some(5.0));
        assert_eq!(swift_double("+1e-1"), Some(0.1));
        assert_eq!(swift_double("0x1p-2"), Some(0.25));
        assert_eq!(swift_double("0x.8"), Some(0.5));
        assert_eq!(swift_double("-0X10"), Some(-16.0));
        assert_eq!(swift_double("INF"), Some(f64::INFINITY));
        assert_eq!(swift_double("-infinity"), Some(f64::NEG_INFINITY));
        assert!(swift_double("nan").is_some_and(f64::is_nan));
        for bad in ["", " 1", "1 ", "1e", "e1", ".", "0x", "0xp1", "1_000", "purple", "0x1p", "--1"] {
            assert_eq!(swift_double(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn hex_rounds_to_even() {
        // 2^53 + 1 ties to 2^53; 2^53 + 3 ties up to 2^53 + 4.
        assert_eq!(swift_double("0x20000000000001"), Some(9_007_199_254_740_992.0));
        assert_eq!(swift_double("0x20000000000003"), Some(9_007_199_254_740_996.0));
        assert_eq!(swift_double("0x1p1023"), Some(2f64.powi(1023)));
    }

    #[test]
    fn whitespace_set() {
        assert_eq!(trim_whitespaces("\t \u{00A0}x y\u{3000} "), "x y");
        assert_eq!(trim_whitespaces("\nx\n"), "\nx\n");
    }
}
