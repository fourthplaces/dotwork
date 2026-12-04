//! `HexColor` from LayerThingEngine/Dials.swift: the one way a colour is written (`#rrggbb` or
//! `#rrggbbaa`, lowercase), parsing to 0-1 RGBA, and writing back.

use crate::num::{swift_max, swift_min, trim_whitespaces};

/// A colour as 0-1 sRGB channels and alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

/// `HexColor`.
pub struct HexColor;

impl HexColor {
    /// `#rrggbb` or `#rrggbbaa` to 0-1 RGBA. The `#` may be left out; signs and other characters
    /// may not. Surrounding spaces and tabs are trimmed.
    pub fn parse(hex: &str) -> Option<Rgba> {
        let digits = canonical_digits(hex)?;
        let v = u64::from_str_radix(digits, 16).ok()?;
        let byte = |shift: u32| ((v >> shift) & 0xff) as f64 / 255.0;
        if digits.len() == 6 {
            Some(Rgba { r: byte(16), g: byte(8), b: byte(0), a: 1.0 })
        } else {
            Some(Rgba { r: byte(24), g: byte(16), b: byte(8), a: byte(0) })
        }
    }

    /// `#` then 6 or 8 lowercase hex digits, or `None` when `hex` isn't a colour.
    pub fn canonical(hex: &str) -> Option<String> {
        let digits = canonical_digits(hex)?;
        let mut out = String::with_capacity(digits.len() + 1);
        out.push('#');
        out.push_str(&digits.to_ascii_lowercase());
        Some(out)
    }

    /// `HexColor.hex(r:g:b:)`: `#rrggbb` from 0-1 channels, clamped, NaN read as 0.
    pub fn to_hex(r: f64, g: f64, b: f64) -> String {
        format!("#{:02x}{:02x}{:02x}", channel(r), channel(g), channel(b))
    }

    /// `StateMachine.hex(r:g:b:a:)`: `#rrggbb`, or `#rrggbbaa` when not opaque.
    pub fn to_hex_rgba(r: f64, g: f64, b: f64, a: f64) -> String {
        let rgb = Self::to_hex(r, g, b);
        // Swift: Int((max(0, min(1, a)) * 255).rounded()); a NaN alpha reads as opaque there.
        let alpha = (swift_max(0.0, swift_min(1.0, a)) * 255.0).round() as i64;
        if alpha == 255 {
            rgb
        } else {
            format!("{rgb}{alpha:02x}")
        }
    }
}

/// The 6 or 8 hex digits of a colour, after trimming and an optional `#`.
fn canonical_digits(hex: &str) -> Option<&str> {
    let trimmed = trim_whitespaces(hex);
    let digits = trimmed.strip_prefix('#').unwrap_or(trimmed);
    let ok = (digits.len() == 6 || digits.len() == 8) && digits.bytes().all(|b| b.is_ascii_hexdigit());
    ok.then_some(digits)
}

/// `Int((max(0, min(1, x.isNaN ? 0 : x)) * 255).rounded())`.
fn channel(x: f64) -> i64 {
    let x = if x.is_nan() { 0.0 } else { x };
    (swift_max(0.0, swift_min(1.0, x)) * 255.0).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_forms() {
        assert_eq!(HexColor::canonical("#FF0000").as_deref(), Some("#ff0000"));
        assert_eq!(HexColor::canonical("ff0000").as_deref(), Some("#ff0000"));
        assert_eq!(HexColor::canonical(" #00ff0080 ").as_deref(), Some("#00ff0080"));
        assert_eq!(HexColor::canonical("#fff"), None);
        assert_eq!(HexColor::canonical("+ff0000"), None);
        assert_eq!(HexColor::canonical("#gg0000"), None);
        assert_eq!(HexColor::canonical("##ff0000"), None);
    }

    #[test]
    fn parse_and_write() {
        let c = HexColor::parse("#ff800080").unwrap();
        assert_eq!((c.r, c.g, c.b), (1.0, 128.0 / 255.0, 0.0));
        assert_eq!(c.a, 128.0 / 255.0);
        assert_eq!(HexColor::parse("0000ff").unwrap().a, 1.0);
        assert_eq!(HexColor::to_hex(1.0, 0.5, f64::NAN), "#ff8000");
        assert_eq!(HexColor::to_hex_rgba(0.0, 0.0, 0.0, 1.0), "#000000");
        assert_eq!(HexColor::to_hex_rgba(0.0, 0.0, 0.0, 0.5), "#00000080");
    }
}
