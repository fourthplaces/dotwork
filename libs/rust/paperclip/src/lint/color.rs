//! Zero-dependency CSS color parsing, CIE Lab perceptual ΔE distance, alpha compositing,
//! and WCAG 2.1 static contrast ratio computation.

use crate::ast::Expr;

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
                _ => {
                    if let Expr::HexColor(h) = crate::eval::eval_math_expr(expr) {
                        parse_hex_color(&h)
                    } else {
                        None
                    }
                }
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
