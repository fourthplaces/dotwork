//! Zero-dependency CSS color parsing, CIE Lab perceptual ΔE distance, OKLCH conversion,
//! alpha compositing, WCAG 2.1 contrast, APCA-W3 perceptual contrast, and accessibility solvers.

use serde::{Deserialize, Serialize};

use crate::ast::Expr;

/// Readability policy governing text contrast evaluation across static and rendered checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContrastPolicy {
    /// Disable contrast checking.
    Off,
    /// Industry-standard WCAG 2.1 AA (4.5:1 normal, 3.0:1 large).
    WcagAa,
    /// WCAG 2.1 AA paired with APCA-W3 perceptual floor for thin/small dark-mode legibility.
    #[default]
    #[serde(rename = "wcag-aa+apca")]
    WcagAaPlusApca,
    /// Pure APCA-W3 polarity-, size-, and weight-aware perceptual readability.
    Apca,
    /// Enhanced WCAG 2.1 AAA (7.0:1 normal, 4.5:1 large).
    WcagAaa,
}

impl ContrastPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::WcagAa => "wcag-aa",
            Self::WcagAaPlusApca => "wcag-aa+apca",
            Self::Apca => "apca",
            Self::WcagAaa => "wcag-aaa",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "none" => Some(Self::Off),
            "aa" | "wcag-aa" | "wcag_aa" => Some(Self::WcagAa),
            "aa+" | "wcag-aa+apca" | "wcag_aa_apca" | "aa+apca" => Some(Self::WcagAaPlusApca),
            "apca" => Some(Self::Apca),
            "aaa" | "wcag-aaa" | "wcag_aaa" => Some(Self::WcagAaa),
            _ => None,
        }
    }
}

/// Unified readability verdict combining WCAG 2.1 ratio and APCA-W3 perceptual contrast `Lc`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadabilityVerdict {
    pub passed: bool,
    pub wcag_ratio: f64,
    pub required_wcag: f64,
    pub apca_lc: f64,
    pub required_apca_lc: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disagreement: Option<String>,
}

/// Linearizable sRGB color with alpha (`0.0..=1.0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Rgba {
    pub fn is_opaque(self) -> bool {
        self.a >= 0.995
    }

    /// Alpha-composite `self` (foreground) over `bg` (background).
    pub fn over(self, bg: Rgba) -> Rgba {
        let out_a = self.a + bg.a * (1.0 - self.a);
        if out_a <= 1e-9 {
            return Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            };
        }
        Rgba {
            r: (self.r * self.a + bg.r * bg.a * (1.0 - self.a)) / out_a,
            g: (self.g * self.a + bg.g * bg.a * (1.0 - self.a)) / out_a,
            b: (self.b * self.a + bg.b * bg.a * (1.0 - self.a)) / out_a,
            a: out_a,
        }
    }

    /// WCAG 2.1 relative luminance (`0.0..=1.0`).
    pub fn relative_luminance(self) -> f64 {
        fn lin(c: f64) -> f64 {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }

    /// WCAG 2.1 contrast ratio (`1.0..=21.0`) for foreground `self` over opaque `bg`.
    pub fn contrast_ratio_over(self, bg: Rgba) -> f64 {
        let fg = if self.a < 0.999 { self.over(bg) } else { self };
        let l1 = fg.relative_luminance();
        let l2 = bg.relative_luminance();
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// APCA-W3 (0.0.98G-4g) signed perceptual lightness contrast `Lc` (`-108.0..=106.0`).
    /// Positive for dark text on light bg; negative for light text on dark bg.
    pub fn apca_contrast_over(self, bg: Rgba) -> f64 {
        let fg = if self.a < 0.999 { self.over(bg) } else { self };
        let y_srgb = |c: Rgba| -> f64 {
            c.r.clamp(0.0, 1.0).powf(2.4) * 0.2126729
                + c.g.clamp(0.0, 1.0).powf(2.4) * 0.7151522
                + c.b.clamp(0.0, 1.0).powf(2.4) * 0.0721750
        };
        let soft_clamp = |y: f64| -> f64 {
            if y > 0.022 {
                y
            } else {
                y + (0.022 - y).powf(1.414)
            }
        };
        let txt_y = soft_clamp(y_srgb(fg));
        let bg_y = soft_clamp(y_srgb(bg));
        if (bg_y - txt_y).abs() < 0.0005 {
            return 0.0;
        }
        let sapc = if bg_y > txt_y {
            (bg_y.powf(0.56) - txt_y.powf(0.57)) * 1.14
        } else {
            (bg_y.powf(0.65) - txt_y.powf(0.62)) * 1.14
        };
        if sapc.abs() < 0.1 {
            0.0
        } else if sapc > 0.0 {
            (sapc - 0.027) * 100.0
        } else {
            (sapc + 0.027) * 100.0
        }
    }

    /// Convert sRGB to OKLCH `(L in 0..1, C >= 0, H_deg in 0..360)`.
    pub fn to_oklch(self) -> (f64, f64, f64) {
        fn lin(c: f64) -> f64 {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        let r = lin(self.r.clamp(0.0, 1.0));
        let g = lin(self.g.clamp(0.0, 1.0));
        let b = lin(self.b.clamp(0.0, 1.0));

        let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();

        let ok_l = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
        let ok_a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
        let ok_b = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;

        let c = (ok_a * ok_a + ok_b * ok_b).sqrt();
        let h = ok_b.atan2(ok_a).to_degrees().rem_euclid(360.0);
        (ok_l.clamp(0.0, 1.0), c.max(0.0), h)
    }

    /// Convert OKLCH `(L in 0..1, C >= 0, H_deg)` back to gamut-clamped sRGB.
    pub fn from_oklch(ok_l: f64, ok_c: f64, h_deg: f64, a: f64) -> Self {
        let h_rad = h_deg.to_radians();
        let ok_a = ok_c * h_rad.cos();
        let ok_b = ok_c * h_rad.sin();

        let l_ = ok_l + 0.3963377774 * ok_a + 0.2158037573 * ok_b;
        let m_ = ok_l - 0.1055613458 * ok_a - 0.0638541728 * ok_b;
        let s_ = ok_l - 0.0894841775 * ok_a - 1.2914855480 * ok_b;

        let l = l_ * l_ * l_;
        let m = m_ * m_ * m_;
        let s = s_ * s_ * s_;

        let r_lin = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
        let g_lin = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
        let b_lin = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s;

        fn gamma(v: f64) -> f64 {
            let c = v.clamp(0.0, 1.0);
            if c <= 0.0031308 {
                12.92 * c
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            }
        }
        Self {
            r: gamma(r_lin),
            g: gamma(g_lin),
            b: gamma(b_lin),
            a: a.clamp(0.0, 1.0),
        }
    }

    /// Convert sRGB to CIE Lab (D65 illuminant) for perceptual color distance.
    pub fn to_lab(self) -> (f64, f64, f64) {
        fn lin(c: f64) -> f64 {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        let r = lin(self.r);
        let g = lin(self.g);
        let b = lin(self.b);

        // sRGB -> XYZ (D65)
        let x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047;
        let y = (0.2126729 * r + 0.7151522 * g + 0.0721750 * b) / 1.00000;
        let z = (0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883;

        fn f(t: f64) -> f64 {
            if t > 0.008856 {
                t.cbrt()
            } else {
                7.787 * t + 16.0 / 116.0
            }
        }
        let fx = f(x);
        let fy = f(y);
        let fz = f(z);
        (116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz))
    }

    /// Perceptual CIE76 ΔE distance + alpha difference penalty.
    pub fn delta_e(self, other: Rgba) -> f64 {
        let (l1, a1, b1) = self.to_lab();
        let (l2, a2, b2) = other.to_lab();
        let da = (self.a - other.a) * 100.0;
        ((l1 - l2).powi(2) + (a1 - a2).powi(2) + (b1 - b2).powi(2) + da.powi(2)).sqrt()
    }

    /// Canonical normalized string key for exact deduplication.
    pub fn canonical_key(self) -> String {
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u8;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u8;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u8;
        if self.is_opaque() {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            let a = (self.a.clamp(0.0, 1.0) * 1000.0).round() / 1000.0;
            format!("rgba({r},{g},{b},{a})")
        }
    }
}

/// Parse a Paperclip [`Expr`] into an [`Rgba`] color if it represents a concrete color literal.
pub fn parse_color_expr(expr: &Expr) -> Option<Rgba> {
    match expr {
        Expr::HexColor(h) => parse_hex_color(h),
        Expr::Keyword(k) | Expr::Str(k) => parse_named_or_hex_color(k),
        Expr::FunctionCall { name, args } => {
            let lower = name.to_ascii_lowercase();
            match lower.as_str() {
                "rgb" | "rgba" => parse_rgb_fn(args.iter().map(|a| &a.value).collect()),
                "hsl" | "hsla" => parse_hsl_fn(args.iter().map(|a| &a.value).collect()),
                _ => None,
            }
        }
        Expr::Raw(s) => parse_color_str(s),
        _ => None,
    }
}

pub fn parse_color_str(raw: &str) -> Option<Rgba> {
    let t = raw.trim();
    if t.starts_with('#') {
        return parse_hex_color(t);
    }
    let lower = t.to_ascii_lowercase();
    if let Some(inner) = lower
        .strip_prefix("rgba(")
        .or_else(|| lower.strip_prefix("rgb("))
        .and_then(|s| s.strip_suffix(')'))
    {
        let nums: Vec<f64> = inner
            .replace('/', ",")
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .filter_map(|part| {
                if let Some(pct) = part.strip_suffix('%') {
                    pct.parse::<f64>().ok().map(|v| v / 100.0)
                } else {
                    part.parse::<f64>().ok()
                }
            })
            .collect();
        if nums.len() == 3 || nums.len() == 4 {
            let r = if nums[0] > 1.0 { nums[0] / 255.0 } else { nums[0] };
            let g = if nums[1] > 1.0 { nums[1] / 255.0 } else { nums[1] };
            let b = if nums[2] > 1.0 { nums[2] / 255.0 } else { nums[2] };
            let a = nums.get(3).copied().unwrap_or(1.0).clamp(0.0, 1.0);
            return Some(Rgba {
                r: r.clamp(0.0, 1.0),
                g: g.clamp(0.0, 1.0),
                b: b.clamp(0.0, 1.0),
                a,
            });
        }
    }
    parse_named_or_hex_color(t)
}

pub fn parse_hex_color(hex: &str) -> Option<Rgba> {
    let s = hex.trim().strip_prefix('#')?;
    let parse_byte = |pair: &str| u8::from_str_radix(pair, 16).ok().map(|v| v as f64 / 255.0);
    let parse_nibble = |ch: &str| {
        u8::from_str_radix(ch, 16)
            .ok()
            .map(|v| ((v << 4) | v) as f64 / 255.0)
    };
    match s.len() {
        3 => Some(Rgba {
            r: parse_nibble(&s[0..1])?,
            g: parse_nibble(&s[1..2])?,
            b: parse_nibble(&s[2..3])?,
            a: 1.0,
        }),
        4 => Some(Rgba {
            r: parse_nibble(&s[0..1])?,
            g: parse_nibble(&s[1..2])?,
            b: parse_nibble(&s[2..3])?,
            a: parse_nibble(&s[3..4])?,
        }),
        6 => Some(Rgba {
            r: parse_byte(&s[0..2])?,
            g: parse_byte(&s[2..4])?,
            b: parse_byte(&s[4..6])?,
            a: 1.0,
        }),
        8 => Some(Rgba {
            r: parse_byte(&s[0..2])?,
            g: parse_byte(&s[2..4])?,
            b: parse_byte(&s[4..6])?,
            a: parse_byte(&s[6..8])?,
        }),
        _ => None,
    }
}

fn parse_rgb_fn(args: Vec<&Expr>) -> Option<Rgba> {
    if args.len() != 3 && args.len() != 4 {
        return None;
    }
    let ch = |e: &Expr| -> Option<f64> {
        match e {
            Expr::Number(n) => Some((*n / 255.0).clamp(0.0, 1.0)),
            Expr::Measurement { value, unit } if unit == "%" => Some((*value / 100.0).clamp(0.0, 1.0)),
            _ => None,
        }
    };
    let alpha = |e: &Expr| -> Option<f64> {
        match e {
            Expr::Number(n) => Some(n.clamp(0.0, 1.0)),
            Expr::Measurement { value, unit } if unit == "%" => Some((*value / 100.0).clamp(0.0, 1.0)),
            _ => None,
        }
    };
    Some(Rgba {
        r: ch(args[0])?,
        g: ch(args[1])?,
        b: ch(args[2])?,
        a: if args.len() == 4 { alpha(args[3])? } else { 1.0 },
    })
}

fn parse_hsl_fn(args: Vec<&Expr>) -> Option<Rgba> {
    if args.len() != 3 && args.len() != 4 {
        return None;
    }
    let h = args[0].as_f64()?.rem_euclid(360.0) / 360.0;
    let s = (args[1].as_f64()? / 100.0).clamp(0.0, 1.0);
    let l = (args[2].as_f64()? / 100.0).clamp(0.0, 1.0);
    let a = if args.len() == 4 {
        match args[3] {
            Expr::Number(n) => n.clamp(0.0, 1.0),
            Expr::Measurement { value, unit } if unit == "%" => (*value / 100.0).clamp(0.0, 1.0),
            _ => return None,
        }
    } else {
        1.0
    };
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f64| -> f64 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    Some(Rgba {
        r: hue2rgb(h + 1.0 / 3.0),
        g: hue2rgb(h),
        b: hue2rgb(h - 1.0 / 3.0),
        a,
    })
}

/// Structural color keywords that are NEVER flagged as magic colors.
pub fn is_structural_color_keyword(kw: &str) -> bool {
    matches!(
        kw.to_ascii_lowercase().as_str(),
        "transparent" | "currentcolor" | "inherit" | "initial" | "unset" | "revert" | "none"
    )
}

fn parse_named_or_hex_color(raw: &str) -> Option<Rgba> {
    let t = raw.trim();
    if t.starts_with('#') {
        return parse_hex_color(t);
    }
    let hex = match t.to_ascii_lowercase().as_str() {
        "black" => "#000000",
        "white" => "#ffffff",
        "red" => "#ff0000",
        "green" => "#008000",
        "blue" => "#0000ff",
        "yellow" => "#ffff00",
        "orange" => "#ffa500",
        "purple" => "#800080",
        "pink" => "#ffc0cb",
        "gray" | "grey" => "#808080",
        "silver" => "#c0c0c0",
        "navy" => "#000080",
        "teal" => "#008080",
        "cyan" | "aqua" => "#00ffff",
        "magenta" | "fuchsia" => "#ff00ff",
        "maroon" => "#800000",
        "olive" => "#808000",
        "lime" => "#00ff00",
        "coral" => "#ff7f50",
        "crimson" => "#dc143c",
        "gold" => "#ffd700",
        "indigo" => "#4b0082",
        "ivory" => "#fffff0",
        "salmon" => "#fa8072",
        "tomato" => "#ff6347",
        "violet" => "#ee82ee",
        "rebeccapurple" => "#663399",
        "slategray" | "slategrey" => "#708090",
        "darkgray" | "darkgrey" => "#a9a9a9",
        "lightgray" | "lightgrey" => "#d3d3d3",
        _ => return None,
    };
    parse_hex_color(hex)
}

/// Minimum required APCA `|Lc|` for a given font size (px) and weight (100..900).
pub fn apca_min_lc(font_px: f64, font_weight: u16) -> f64 {
    let bold = font_weight >= 600;
    let thin = font_weight <= 300;
    let base: f64 = if font_px >= 28.0 {
        45.0
    } else if font_px >= 20.0 {
        if bold { 45.0 } else { 55.0 }
    } else if font_px >= 16.0 {
        if bold { 55.0 } else { 60.0 }
    } else if font_px >= 14.0 {
        if bold { 60.0 } else { 65.0 }
    } else {
        75.0
    };
    if thin {
        (base + 10.0).min(90.0)
    } else {
        base
    }
}

/// Evaluate readability of `fg` over `bg` using the configured [`ContrastPolicy`].
pub fn evaluate_readability(
    fg: Rgba,
    bg: Rgba,
    font_px: f64,
    font_weight: u16,
    policy: ContrastPolicy,
) -> ReadabilityVerdict {
    let is_large = font_px >= 18.66 || (font_px >= 14.0 && font_weight >= 700);
    let required_wcag = match policy {
        ContrastPolicy::WcagAaa => if is_large { 4.5 } else { 7.0 },
        _ => if is_large { 3.0 } else { 4.5 },
    };
    let wcag_ratio = fg.contrast_ratio_over(bg);
    let apca_lc = fg.apca_contrast_over(bg);
    let required_apca_lc = apca_min_lc(font_px, font_weight);

    let wcag_ok = wcag_ratio >= required_wcag;
    let apca_ok = apca_lc.abs() >= required_apca_lc;

    let passed = match policy {
        ContrastPolicy::Off => true,
        ContrastPolicy::WcagAa | ContrastPolicy::WcagAaa => wcag_ok,
        ContrastPolicy::Apca => apca_ok,
        ContrastPolicy::WcagAaPlusApca => wcag_ok && apca_ok,
    };

    let disagreement = if wcag_ok != apca_ok && policy != ContrastPolicy::Off {
        if wcag_ok {
            Some(format!(
                "Passes WCAG ({wcag_ratio:.2}:1) but falls below APCA perceptual floor (|Lc| {:.0} < {:.0} at {}px/{}).",
                apca_lc.abs(),
                required_apca_lc,
                font_px.round() as u32,
                font_weight
            ))
        } else {
            Some(format!(
                "Passes APCA perceptual floor (|Lc| {:.0} >= {:.0}) while WCAG 2.1 scores {:.2}:1 (< {:.1}:1).",
                apca_lc.abs(),
                required_apca_lc,
                wcag_ratio,
                required_wcag
            ))
        }
    } else {
        None
    };

    ReadabilityVerdict {
        passed,
        wcag_ratio,
        required_wcag,
        apca_lc,
        required_apca_lc,
        disagreement,
    }
}

/// Find the closest hue- and chroma-preserving OKLCH lightness adjustment of `fg` that satisfies
/// `policy` over `bg`. Returns `None` if no lightness in `[0, 1]` can satisfy `policy`.
pub fn solve_minimal_lightness(
    fg: Rgba,
    bg: Rgba,
    font_px: f64,
    font_weight: u16,
    policy: ContrastPolicy,
) -> Option<Rgba> {
    if evaluate_readability(fg, bg, font_px, font_weight, policy).passed {
        return Some(fg);
    }
    let (l0, c0, h0) = fg.to_oklch();

    // Binary search both lighter (l0..=1.0) and darker (0.0..=l0) directions.
    let search_dir = |lighter: bool| -> Option<Rgba> {
        let end_l = if lighter { 1.0 } else { 0.0 };
        let end_c = Rgba::from_oklch(end_l, c0 * 0.2, h0, fg.a);
        if !evaluate_readability(end_c, bg, font_px, font_weight, policy).passed {
            return None;
        }
        let (mut lo, mut hi) = (0.0f64, 1.0f64);
        let mut best = end_c;
        for _ in 0..18 {
            let mid = (lo + hi) * 0.5;
            let l = l0 + (end_l - l0) * mid;
            // Gently taper chroma near white/black poles so sRGB gamut stays clean.
            let pole_taper = (1.0 - (l - 0.5).abs() * 1.85).clamp(0.15, 1.0);
            let cand = Rgba::from_oklch(l, c0 * pole_taper, h0, fg.a);
            if evaluate_readability(cand, bg, font_px, font_weight, policy).passed {
                best = cand;
                hi = mid;
            } else {
                lo = mid;
            }
        }
        Some(best)
    };

    match (search_dir(true), search_dir(false)) {
        (Some(a), Some(b)) => {
            if fg.delta_e(a) <= fg.delta_e(b) {
                Some(a)
            } else {
                Some(b)
            }
        }
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

/// Binary search the minimum scrim alpha (`0.0..=0.85`) of `scrim_rgb` composited between `fg`
/// and every background patch in `bg_samples` so all patches satisfy `policy`.
pub fn solve_scrim_opacity(
    fg: Rgba,
    bg_samples: &[Rgba],
    scrim_rgb: Rgba,
    font_px: f64,
    font_weight: u16,
    policy: ContrastPolicy,
) -> Option<f64> {
    if bg_samples.is_empty() {
        return Some(0.0);
    }
    let all_pass = |alpha: f64| -> bool {
        let scrim = Rgba {
            r: scrim_rgb.r,
            g: scrim_rgb.g,
            b: scrim_rgb.b,
            a: alpha,
        };
        bg_samples.iter().all(|&bg| {
            let comp = scrim.over(bg);
            evaluate_readability(fg, comp, font_px, font_weight, policy).passed
        })
    };
    if all_pass(0.0) {
        return Some(0.0);
    }
    if !all_pass(0.85) {
        return None;
    }
    let (mut lo, mut hi) = (0.0f64, 0.85f64);
    for _ in 0..16 {
        let mid = (lo + hi) * 0.5;
        if all_pass(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Some((hi * 100.0).ceil() / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apca_polarity_and_oklch_roundtrip() {
        let white = parse_hex_color("#ffffff").unwrap();
        let black = parse_hex_color("#000000").unwrap();
        assert!(black.apca_contrast_over(white) > 100.0);
        assert!(white.apca_contrast_over(black) < -100.0);

        let accent = parse_hex_color("#85aed1").unwrap();
        let (l, c, h) = accent.to_oklch();
        let rt = Rgba::from_oklch(l, c, h, 1.0);
        assert!(accent.delta_e(rt) < 0.5);
    }

    #[test]
    fn minimal_lightness_and_scrim_solvers_pass_target() {
        let bg = parse_hex_color("#151920").unwrap();
        let faint = parse_hex_color("#4b5563").unwrap();
        let fixed = solve_minimal_lightness(faint, bg, 14.0, 400, ContrastPolicy::WcagAaPlusApca)
            .expect("should find passing lightness");
        let v = evaluate_readability(fixed, bg, 14.0, 400, ContrastPolicy::WcagAaPlusApca);
        assert!(v.passed, "expected passing verdict: {v:?}");

        let white = parse_hex_color("#ffffff").unwrap();
        let hot = parse_hex_color("#facc15").unwrap();
        let scrim = parse_hex_color("#090b12").unwrap();
        let alpha = solve_scrim_opacity(white, &[hot], scrim, 14.0, 500, ContrastPolicy::WcagAa)
            .expect("should solve scrim opacity");
        assert!(alpha > 0.35 && alpha <= 0.70, "got alpha={alpha}");
    }
}
