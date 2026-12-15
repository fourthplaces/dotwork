//! Brushwork illustration style recipes, look-preset mapping, and offline procedural paintings.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use serde_json::{json, Map, Value};

/// Paired illustration direction + native `PaintStyle` surface calibration (`brushwork_strokes.wgsl`
/// + `brushwork_present.wgsl`). Legacy 32-preset JS filter names are retired.
#[derive(Debug, Clone)]
pub(super) struct CraftRecipe {
    pub(super) name: &'static str,
    pub(super) medium: &'static str,
    pub(super) bg_hex: &'static str,
    pub(super) paper: f32,
    pub(super) relief: f32,
    pub(super) bristle: f32,
    pub(super) matte: f32,
    pub(super) glow: f32,
    pub(super) saturation: f32,
    pub(super) dot_budget: usize,
    pub(super) dot_scale: f32,
    pub(super) wind_speed: f32,
    pub(super) depth_scale: f32,
    pub(super) tint_rgb: [f32; 3],
    pub(super) prompt_clause: &'static str,
}

pub(super) const CRAFT_RECIPES: &[CraftRecipe] = &[
    CraftRecipe {
        name: "Luminous Watercolor",
        medium: "watercolor",
        bg_hex: "#f7f4ec",
        paper: 0.32,
        relief: 0.14,
        bristle: 0.35,
        matte: 0.20,
        glow: 0.10,
        saturation: 1.08,
        dot_budget: 10500,
        dot_scale: 1.05,
        wind_speed: 0.85,
        depth_scale: 1.05,
        tint_rgb: [0.96, 0.99, 1.04],
        prompt_clause: "delicate misty Japanese watercolor and gouache washes on cold-press cotton paper, airy twilight atmosphere, luminous pigment blooms, Studio Ghibli background painting sensibility",
    },
    CraftRecipe {
        name: "Studio Ghibli Gouache",
        medium: "gouache",
        bg_hex: "#f2ece0",
        paper: 0.22,
        relief: 0.28,
        bristle: 0.42,
        matte: 0.14,
        glow: 0.08,
        saturation: 1.06,
        dot_budget: 11200,
        dot_scale: 1.02,
        wind_speed: 1.0,
        depth_scale: 1.25,
        tint_rgb: [1.06, 0.98, 0.88],
        prompt_clause: "rich matte Studio Ghibli storybook gouache brushwork, warm golden sky light, expressive hand-painted clouds and foliage, cinematic painterly depth",
    },
    CraftRecipe {
        name: "Shin-Hanga Woodblock",
        medium: "woodblock",
        bg_hex: "#f3ead8",
        paper: 0.36,
        relief: 0.18,
        bristle: 0.30,
        matte: 0.24,
        glow: 0.06,
        saturation: 1.12,
        dot_budget: 11500,
        dot_scale: 0.98,
        wind_speed: 0.75,
        depth_scale: 1.4,
        tint_rgb: [0.82, 0.86, 1.12],
        prompt_clause: "crisp Japanese shin-hanga ukiyo-e woodblock print, indigo dusk sky, luminous warm coral and gold highlights, clean layered silhouettes on mulberry paper",
    },
    CraftRecipe {
        name: "Rich Impasto Oil",
        medium: "impasto",
        bg_hex: "#ece6da",
        paper: 0.24,
        relief: 0.65,
        bristle: 0.72,
        matte: 0.04,
        glow: 0.16,
        saturation: 1.18,
        dot_budget: 11800,
        dot_scale: 1.05,
        wind_speed: 1.15,
        depth_scale: 1.30,
        tint_rgb: [1.05, 1.01, 0.93],
        prompt_clause: "vibrant post-impressionist impasto oil painting with thick palette-knife brushwork, golden-hour light, textured directional strokes and rich atmospheric depth",
    },
    CraftRecipe {
        name: "Sumi-e Ink & Paper",
        medium: "ink-wash",
        bg_hex: "#f2ece0",
        paper: 0.42,
        relief: 0.10,
        bristle: 0.48,
        matte: 0.32,
        glow: 0.04,
        saturation: 0.92,
        dot_budget: 9600,
        dot_scale: 1.0,
        wind_speed: 0.5,
        depth_scale: 0.85,
        tint_rgb: [0.95, 0.95, 0.92],
        prompt_clause: "minimalist sumi-e ink calligraphy with restrained mineral-pigment wash on textured washi paper, meditative negative space",
    },
    CraftRecipe {
        name: "Sunlit Pastel Drift",
        medium: "pastel",
        bg_hex: "#faf2ea",
        paper: 0.48,
        relief: 0.20,
        bristle: 0.38,
        matte: 0.28,
        glow: 0.12,
        saturation: 1.10,
        dot_budget: 10200,
        dot_scale: 1.08,
        wind_speed: 1.35,
        depth_scale: 1.15,
        tint_rgb: [1.08, 1.02, 0.94],
        prompt_clause: "luminous dry pastel chalk strokes on warm cream tooth paper, breezy sunlit highlights and soft feathered edges",
    },
    CraftRecipe {
        name: "Pointillist Golden Hour",
        medium: "pointillist",
        bg_hex: "#efece4",
        paper: 0.26,
        relief: 0.34,
        bristle: 0.28,
        matte: 0.10,
        glow: 0.18,
        saturation: 1.24,
        dot_budget: 11200,
        dot_scale: 0.96,
        wind_speed: 1.4,
        depth_scale: 1.35,
        tint_rgb: [1.02, 1.03, 0.97],
        prompt_clause: "vibrant post-impressionist pointillist dabbing, shimmering broken color, lively directional wind rhythm",
    },
];


pub(super) fn map_clarifier_to_medium(answer: &str) -> Option<&'static str> {
    let lower = answer.trim().to_ascii_lowercase();
    if lower.contains("watercolor") || lower.contains("watercolour") {
        Some("watercolor")
    } else if lower.contains("ghibli") || lower.contains("gouache") {
        Some("gouache")
    } else if lower.contains("woodblock") || lower.contains("ukiyo") || lower.contains("shin-hanga") {
        Some("woodblock")
    } else if lower.contains("impasto") || lower.contains("oil") {
        Some("impasto")
    } else if lower.contains("sumi") || lower.contains("ink") {
        Some("ink-wash")
    } else if lower.contains("pastel") || lower.contains("chalk") {
        Some("pastel")
    } else if lower.contains("pointill") {
        Some("pointillist")
    } else {
        None
    }
}

pub(super) fn build_book_look_json(
    recipe: &CraftRecipe,
    paper_override: Option<f32>,
    bristles_override: Option<f32>,
) -> Value {
    let paper = paper_override.unwrap_or(recipe.paper).clamp(0.0, 0.8);
    let bristle = bristles_override
        .map(|b| (b / 12.0).clamp(0.0, 1.5))
        .unwrap_or(recipe.bristle);
    let mut obj = Map::new();
    obj.insert("ground".to_string(), Value::String(recipe.bg_hex.to_string()));
    obj.insert("paper".to_string(), json!(paper));
    obj.insert("relief".to_string(), json!(recipe.relief));
    obj.insert("bristle".to_string(), json!(bristle));
    obj.insert("matte".to_string(), json!(recipe.matte));
    obj.insert("glow".to_string(), json!(recipe.glow));
    obj.insert("saturation".to_string(), json!(recipe.saturation));
    Value::Object(obj)
}

pub(super) fn sanitize_pc_ident(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if ch == '-' || ch == '_' || ch == ' ' {
            out.push('_');
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'l');
    }
    out
}

pub(super) fn to_pascal_case(raw: &str) -> String {
    let mut out = String::new();
    for part in raw.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars.map(|c| c.to_ascii_lowercase()));
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert_str(0, "Layer");
    }
    out
}


pub(super) fn round_to(v: f32, decimals: i32) -> f64 {
    let scale = 10f64.powi(decimals);
    (f64::from(v) * scale).round() / scale
}

pub(super) fn stable_hash(s: &str) -> usize {
    let mut h: u64 = 14695981039346656037;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h as usize
}

pub(super) fn select_recipe(slot: usize, nonce: &str, medium_pref: Option<&str>, drift: f32) -> &'static CraftRecipe {
    if let Some(pref) = medium_pref.filter(|m| !m.is_empty() && *m != "auto") {
        if slot == 0 && drift < 0.65 {
            if let Some(exact) = CRAFT_RECIPES.iter().find(|r| r.medium == pref) {
                return exact;
            }
        }
    }
    let offset = stable_hash(nonce) % CRAFT_RECIPES.len();
    &CRAFT_RECIPES[(offset + slot) % CRAFT_RECIPES.len()]
}

pub(super) fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    let dyn_img = DynamicImage::ImageRgba8(img.clone());
    dyn_img
        .write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
        .map_err(|e| format!("encode PNG: {e}"))?;
    Ok(buf)
}

/// Deterministic stylized study renderer used when image generation is unavailable/offline
/// (produces genuinely distinct visual treatments per slot + drift so offline & CI tests work end-to-end).
pub(super) fn synthesize_local_study_png(
    seed_img: Option<&DynamicImage>,
    recipe: &CraftRecipe,
    slot: usize,
    nonce: &str,
) -> Result<Vec<u8>, String> {
    let (w, h) = (320u32, 240u32);
    let bg_rgb = parse_hex_rgb(recipe.bg_hex).unwrap_or([245, 241, 232]);
    let mut out = RgbaImage::from_pixel(w, h, Rgba([bg_rgb[0], bg_rgb[1], bg_rgb[2], 255]));
    let seed_h = stable_hash(&format!("{nonce}:{slot}")) as u32;

    if let Some(src) = seed_img {
        let resized = src.resize_exact(w, h, image::imageops::FilterType::Triangle).to_rgba8();
        for y in 0..h {
            let fy = y as f32 / h as f32;
            for x in 0..w {
                let px = resized.get_pixel(x, y);
                let fx = x as f32 / w as f32;
                let wash = ((fx * 3.1 + fy * 2.3 + (slot as f32) * 1.1).sin() * 14.0) as i32;
                let r = (((px[0] as f32 * recipe.tint_rgb[0]) as i32) + wash).clamp(0, 255) as u8;
                let g = (((px[1] as f32 * recipe.tint_rgb[1]) as i32) + wash / 2).clamp(0, 255) as u8;
                let b = (((px[2] as f32 * recipe.tint_rgb[2]) as i32) - wash / 2).clamp(0, 255) as u8;
                let a = px[3];
                if a > 24 {
                    let alpha = a as f32 / 255.0;
                    let mr = (bg_rgb[0] as f32 * (1.0 - alpha) + r as f32 * alpha) as u8;
                    let mg = (bg_rgb[1] as f32 * (1.0 - alpha) + g as f32 * alpha) as u8;
                    let mb = (bg_rgb[2] as f32 * (1.0 - alpha) + b as f32 * alpha) as u8;
                    out.put_pixel(x, y, Rgba([mr, mg, mb, 255]));
                }
            }
        }
    } else {
        // Expressive atmospheric landscape wash when started from text-only seed
        let horizon = (h as f32 * (0.56 + ((seed_h % 17) as f32 - 8.0) * 0.01)) as u32;
        for y in 0..h {
            let t = y as f32 / h as f32;
            for x in 0..w {
                let fx = x as f32 / w as f32;
                let wave = ((fx * 5.0 + slot as f32 * 1.3).sin() * 10.0) as i32;
                let is_ground = (y as i32) > (horizon as i32 + wave);
                let (br, bg, bb) = if is_ground {
                    (
                        ((52.0 + 48.0 * fx) * recipe.tint_rgb[0]).clamp(0.0, 255.0) as u8,
                        ((84.0 + 42.0 * (1.0 - t)) * recipe.tint_rgb[1]).clamp(0.0, 255.0) as u8,
                        ((74.0 + 36.0 * t) * recipe.tint_rgb[2]).clamp(0.0, 255.0) as u8,
                    )
                } else {
                    (
                        ((bg_rgb[0] as f32 * (0.9 + 0.1 * (1.0 - t))) * recipe.tint_rgb[0])
                            .clamp(0.0, 255.0) as u8,
                        ((bg_rgb[1] as f32 * (0.88 + 0.12 * (1.0 - t))) * recipe.tint_rgb[1])
                            .clamp(0.0, 255.0) as u8,
                        ((bg_rgb[2] as f32 * (0.94 + 0.06 * fx)) * recipe.tint_rgb[2])
                            .clamp(0.0, 255.0) as u8,
                    )
                };
                out.put_pixel(x, y, Rgba([br, bg, bb, 255]));
            }
        }
    }
    encode_png(&out)
}

pub(super) fn parse_hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some([r, g, b])
}

/// Build an ambient atmospheric wind-mote / drifting-pollen particle painting so the air
/// across a multiplane landscape visibly shimmers and flows in the breeze.
pub(super) fn build_ambient_breeze_painting(_palette: &[String]) -> Value {
    // Pure sunlit warm cream & golden petal tones (never dark shadows in the sky!)
    let warm_palette: Vec<String> = vec![
        "#fffaf0".to_string(),
        "#fcecc2".to_string(),
        "#f9dfa2".to_string(),
        "#fff5dc".to_string(),
    ];
    let count = 48usize;
    let mut xs = Vec::with_capacity(count);
    let mut ys = Vec::with_capacity(count);
    let mut cs = Vec::with_capacity(count);
    let mut angles = Vec::with_capacity(count);
    let mut widths = Vec::with_capacity(count);
    let mut lengths = Vec::with_capacity(count);
    // Per-dot radius scale ("s") and opacity ("o") keep the motes small and faint so they read
    // as drifting pollen rather than bright white dots over the hillside and hair.
    let mut scales = Vec::with_capacity(count);
    let mut opacities = Vec::with_capacity(count);
    let mut state: u32 = 0x51a7_3c91;
    let mut next_u32 = || -> u32 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state
    };
    for i in 0..count {
        let rx = (next_u32() % 600) + 20;
        let ry = (next_u32() % 410) + 40;
        xs.push(rx);
        ys.push(ry);
        cs.push(i % warm_palette.len());
        angles.push(12 + (i % 14) as i32);
        widths.push(3 + (i % 2) as u32);
        lengths.push(4 + (i % 3) as u32);
        // Deterministic per-index variation: s in [0.30, 0.50], o in [0.18, 0.36].
        scales.push(0.30 + 0.20 * ((i * 7) % 11) as f32 / 10.0);
        opacities.push(0.18 + 0.18 * ((i * 5) % 13) as f32 / 12.0);
    }
    json!({
        "picture": "ambient_breeze_paint",
        "width": 640,
        "height": 480,
        "painted": 0.18,
        "palette": warm_palette,
        "x": xs,
        "y": ys,
        "c": cs,
        "a": angles,
        "w": widths,
        "rl": lengths,
        "s": scales,
        "o": opacities,
    })
}

/// Build a crisp, two-winged painted Studio Ghibli butterfly with explicit bilateral wing parts
/// (`["body", "leftWing", "rightWing"]`) so Paperclip `Swing(part: "leftWing" / "rightWing", hinge: [0, 1], ...)`
/// flaps each wing in true 3D around the thorax spine.
pub(super) fn build_butterfly_painting(picture_name: &str, primary: &str, accent: &str, rim: &str) -> Value {
    let palette = vec![
        "#2d241e".to_string(), // 0: slender thorax & dark wing trim
        primary.to_string(),   // 1: main wing body
        accent.to_string(),    // 2: sunlit inner wing glow
        rim.to_string(),       // 3: delicate wing spot / highlight
    ];
    let mut xs: Vec<u32> = Vec::new();
    let mut ys: Vec<u32> = Vec::new();
    let mut cs: Vec<usize> = Vec::new();
    let mut ps: Vec<usize> = Vec::new(); // 0=body, 1=leftWing, 2=rightWing
    let mut angles: Vec<i32> = Vec::new();
    let mut widths: Vec<u32> = Vec::new();
    let mut lengths: Vec<u32> = Vec::new();

    // Slender central body (x = 80, y = 42..80)
    for k in 0..9 {
        xs.push(80);
        ys.push(42 + k * 4);
        cs.push(0);
        ps.push(0);
        angles.push(90);
        widths.push(4);
        lengths.push(6);
    }

    // Symmetric left (side = -1, part = 1) and right (side = +1, part = 2) forewing + hindwing
    for (side, part_idx) in [(-1.0f32, 1usize), (1.0f32, 2usize)] {
        // Upper forewing: sweeping teardrop lobe from spine outward & slightly upward
        for row in 0..7 {
            let v = row as f32 / 6.0; // 0 = upper edge, 1 = mid hinge
            let reach = (18.0 + 48.0 * (1.0 - (v - 0.32).abs() * 1.35).clamp(0.15, 1.0)) as usize;
            let cols = (reach / 8).clamp(2, 6);
            for col in 1..=cols {
                let u = col as f32 / cols as f32;
                let dx = side * (6.0 + u * reach as f32);
                let dy = -34.0 + v * 36.0 - u * 10.0 * (1.0 - v);
                let x = (80.0 + dx).clamp(4.0, 156.0) as u32;
                let y = (60.0 + dy).clamp(4.0, 116.0) as u32;
                let color = if u > 0.86 {
                    0 // delicate dark wing margin
                } else if u > 0.65 && row % 2 == 0 {
                    3 // highlight spot
                } else if u < 0.42 {
                    2 // sunlit warm inner glow
                } else {
                    1
                };
                xs.push(x);
                ys.push(y);
                cs.push(color);
                ps.push(part_idx);
                angles.push(if side < 0.0 { -22 } else { 22 });
                widths.push(6);
                lengths.push(9);
            }
        }
        // Lower hindwing: rounded lobe trailing slightly downward
        for row in 0..5 {
            let v = row as f32 / 4.0;
            let reach = (14.0 + 32.0 * (1.0 - (v - 0.35).abs() * 1.4).clamp(0.2, 1.0)) as usize;
            let cols = (reach / 8).clamp(2, 4);
            for col in 1..=cols {
                let u = col as f32 / cols as f32;
                let dx = side * (5.0 + u * reach as f32);
                let dy = 6.0 + v * 32.0 + u * 6.0;
                let x = (80.0 + dx).clamp(4.0, 156.0) as u32;
                let y = (60.0 + dy).clamp(4.0, 116.0) as u32;
                let color = if u > 0.85 { 0 } else if u < 0.45 { 2 } else { 1 };
                xs.push(x);
                ys.push(y);
                cs.push(color);
                ps.push(part_idx);
                angles.push(if side < 0.0 { 24 } else { -24 });
                widths.push(5);
                lengths.push(8);
            }
        }
    }

    json!({
        "picture": picture_name,
        "width": 160,
        "height": 120,
        "painted": 0.42,
        "palette": palette,
        "parts": ["body", "leftWing", "rightWing"],
        "x": xs,
        "y": ys,
        "c": cs,
        "p": ps,
        "a": angles,
        "w": widths,
        "rl": lengths,
    })
}

