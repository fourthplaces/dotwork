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

// MARK: - Mix spaces

/// Where colours interpolate (docs/skin-dsl-and-springs.md, section 7, crack 3): `srgb`, the
/// LayerThing engine's per-channel mix that every legacy `look.json` and states vector uses, or
/// `oklab`, perceptual, the default for `dotwork.skin/v1`. Alpha mixes linearly in both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MixSpace {
    #[default]
    Srgb,
    Oklab,
}

impl MixSpace {
    /// `"srgb"` or `"oklab"`.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "srgb" => Some(Self::Srgb),
            "oklab" => Some(Self::Oklab),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Srgb => "srgb",
            Self::Oklab => "oklab",
        }
    }

    /// The colour's four lanes in this space: sRGB `[r, g, b, a]` or OKLab `[L, a, b, alpha]`.
    pub fn lanes(self, c: Rgba) -> [f64; 4] {
        match self {
            Self::Srgb => [c.r, c.g, c.b, c.a],
            Self::Oklab => {
                let [l, a, b] = srgb_to_oklab(c.r, c.g, c.b);
                [l, a, b, c.a]
            }
        }
    }

    /// Lanes in this space back to sRGB, each channel held to 0-1.
    pub fn color(self, lanes: [f64; 4]) -> Rgba {
        let [r, g, b] = match self {
            Self::Srgb => [lanes[0], lanes[1], lanes[2]],
            Self::Oklab => oklab_to_srgb(lanes[0], lanes[1], lanes[2]),
        };
        let unit = |x: f64| swift_min(1.0, swift_max(0.0, if x.is_nan() { 0.0 } else { x }));
        Rgba { r: unit(r), g: unit(g), b: unit(b), a: unit(lanes[3]) }
    }

    /// `a` to `b` at `p` in this space.
    pub fn mix(self, a: Rgba, b: Rgba, p: f64) -> Rgba {
        let (x, y) = (self.lanes(a), self.lanes(b));
        let mut out = [0.0; 4];
        for (o, (u, v)) in out.iter_mut().zip(x.iter().zip(&y)) {
            *o = u + (v - u) * p;
        }
        self.color(out)
    }
}

/// The sRGB transfer function, encoded to linear.
fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear to sRGB-encoded.
fn linear_to_srgb(c: f64) -> f64 {
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// sRGB (encoded, 0-1) to OKLab, by Björn Ottosson's published matrices.
pub fn srgb_to_oklab(r: f64, g: f64, b: f64) -> [f64; 3] {
    let (r, g, b) = (srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b));
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

/// OKLab to sRGB (encoded; not yet held to 0-1).
pub fn oklab_to_srgb(l: f64, a: f64, b: f64) -> [f64; 3] {
    let l_ = l + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m_ = l - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s_ = l - 0.089_484_177_5 * a - 1.291_485_548_0 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    [
        linear_to_srgb(4.076_741_662_1 * l3 - 3.307_711_591_3 * m3 + 0.230_969_929_2 * s3),
        linear_to_srgb(-1.268_438_004_6 * l3 + 2.609_757_401_1 * m3 - 0.341_319_396_5 * s3),
        linear_to_srgb(-0.004_196_086_3 * l3 - 0.703_418_614_7 * m3 + 1.707_614_701_0 * s3),
    ]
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
    fn oklab_round_trips_and_differs_from_srgb() {
        let white = srgb_to_oklab(1.0, 1.0, 1.0);
        assert!((white[0] - 1.0).abs() < 1e-6 && white[1].abs() < 1e-6 && white[2].abs() < 1e-6, "{white:?}");
        for (r, g, b) in [(0.2, 0.5, 0.9), (1.0, 0.0, 0.0), (0.0, 0.0, 0.0), (0.75, 0.75, 0.1)] {
            let [l, a, bb] = srgb_to_oklab(r, g, b);
            let back = oklab_to_srgb(l, a, bb);
            for (x, y) in back.iter().zip([r, g, b]) {
                assert!((x - y).abs() < 1e-6, "{r} {g} {b} -> {back:?}");
            }
        }
        let red = Rgba { r: 1.0, g: 0.0, b: 0.0, a: 1.0 };
        let green = Rgba { r: 0.0, g: 1.0, b: 0.0, a: 0.5 };
        let s = MixSpace::Srgb.mix(red, green, 0.5);
        assert_eq!((s.r, s.g, s.b, s.a), (0.5, 0.5, 0.0, 0.75));
        let o = MixSpace::Oklab.mix(red, green, 0.5);
        assert!(o.g > 0.5 && o.r > 0.5, "OKLab keeps the midpoint bright: {o:?}");
        assert_eq!(o.a, 0.75);
        assert_eq!(MixSpace::Oklab.mix(red, green, 0.0), MixSpace::Oklab.color(MixSpace::Oklab.lanes(red)));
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
