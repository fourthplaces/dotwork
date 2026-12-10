//! Color parsing and GPUI color literal formatting for `paperclip-gpui`.
//!
//! Converts Paperclip hex (`#rrggbb`, `#rgb`, `#rrggbbaa`), `rgb(...)`, `rgba(...)`,
//! and named CSS colors into packed `0xRRGGBBAA` `gpui::rgba(...)` expressions.

use paperclip::ast::Expr;

/// Parse a Paperclip color expression into a packed `0xRRGGBBAA` `u32`.
pub fn parse_color_rgba_u32(expr: &Expr) -> Option<u32> {
    match expr {
        Expr::HexColor(hex) => parse_hex(hex),
        Expr::Str(s) | Expr::Keyword(s) | Expr::Raw(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with('#') {
                parse_hex(trimmed)
            } else {
                parse_named_or_fn(trimmed)
            }
        }
        Expr::FunctionCall { name, args } => {
            let lower = name.to_ascii_lowercase();
            if lower == "rgb" || lower == "rgba" {
                let r = args.first()?.value.as_f64()?.clamp(0.0, 255.0).round() as u32;
                let g = args.get(1)?.value.as_f64()?.clamp(0.0, 255.0).round() as u32;
                let b = args.get(2)?.value.as_f64()?.clamp(0.0, 255.0).round() as u32;
                let a = if let Some(a_arg) = args.get(3) {
                    let av = a_arg.value.as_f64()?;
                    let norm = if av > 1.0 { av / 255.0 } else { av };
                    (norm.clamp(0.0, 1.0) * 255.0).round() as u32
                } else {
                    255
                };
                Some((r << 24) | (g << 16) | (b << 8) | a)
            } else {
                None
            }
        }
        _ => None,
    }
}

pub fn format_gpui_hsla(rgba: u32) -> String {
    format!("gpui::Hsla::from(gpui::rgba(0x{rgba:08x}))")
}

fn parse_hex(raw: &str) -> Option<u32> {
    let hex = raw.trim().trim_start_matches('#');
    match hex.len() {
        3 => {
            let r = u32::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u32::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u32::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some((r << 24) | (g << 16) | (b << 8) | 0xff)
        }
        4 => {
            let r = u32::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u32::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u32::from_str_radix(&hex[2..3], 16).ok()? * 17;
            let a = u32::from_str_radix(&hex[3..4], 16).ok()? * 17;
            Some((r << 24) | (g << 16) | (b << 8) | a)
        }
        6 => {
            let rgb = u32::from_str_radix(hex, 16).ok()?;
            Some((rgb << 8) | 0xff)
        }
        8 => u32::from_str_radix(hex, 16).ok(),
        _ => None,
    }
}

fn parse_named_or_fn(s: &str) -> Option<u32> {
    match s.to_ascii_lowercase().as_str() {
        "transparent" => Some(0x0000_0000),
        "black" => Some(0x0000_00ff),
        "white" => Some(0xffff_ffff),
        "red" => Some(0xff00_00ff),
        "green" => Some(0x0080_00ff),
        "blue" => Some(0x0000_ffff),
        "none" => Some(0x0000_0000),
        _ => None,
    }
}
