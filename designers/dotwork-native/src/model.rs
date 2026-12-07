//! What the window shows, read from the bundle: stations (moods) and dials (the look's params).

use serde_json::Value;

pub struct Station {
    pub id: &'static str,
    pub title: &'static str,
    pub symbol: &'static str,
}

/// The bundle's moods. Its other scenes are internal states, so they aren't stations.
pub const STATIONS: &[Station] = &[
    Station { id: "currents-classic", title: "Classic", symbol: "water.waves" },
    Station { id: "cyan-wake", title: "Cyan Wake", symbol: "drop" },
    Station { id: "amber-dusk", title: "Amber Dusk", symbol: "sun.horizon" },
];

#[derive(Clone)]
pub enum DialKind {
    /// `step` sets how many decimals the value shows; `unit` is the bundle's, e.g. "deg".
    Number { min: f64, max: f64, step: f64, unit: Option<String> },
    Color,
    Seed,
}

#[derive(Clone)]
pub struct Dial {
    pub id: String,
    pub label: String,
    pub kind: DialKind,
}

pub struct Group {
    pub title: String,
    pub dials: Vec<Dial>,
}

/// The look's params, in the bundle's own groups and order.
pub fn groups(bundle: &Value) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    let Some(modules) = bundle.pointer("/skin/modules").and_then(Value::as_object) else {
        return out;
    };
    for module in modules.values() {
        for p in module["params"].as_array().into_iter().flatten() {
            let Some(id) = p["id"].as_str() else { continue };
            // Hidden dials (like `stir`, which the water state drives) aren't for hand-setting.
            if p["hidden"].as_bool() == Some(true) {
                continue;
            }
            let kind = match p["type"].as_str() {
                Some("number") => DialKind::Number {
                    min: p["min"].as_f64().unwrap_or(0.0),
                    max: p["max"].as_f64().unwrap_or(1.0),
                    step: p["step"].as_f64().unwrap_or(0.01),
                    unit: p["unit"].as_str().map(str::to_owned),
                },
                Some("color") => DialKind::Color,
                Some("seed") => DialKind::Seed,
                _ => continue,
            };
            let dial = Dial { id: id.to_owned(), label: p["label"].as_str().unwrap_or(id).to_owned(), kind };
            let title = p["group"].as_str().unwrap_or("Other").to_owned();
            match out.iter_mut().find(|g| g.title == title) {
                Some(g) => g.dials.push(dial),
                None => out.push(Group { title, dials: vec![dial] }),
            }
        }
    }
    out
}

/// `#rrggbb` to a GPUI colour.
pub fn hex(text: &str) -> Option<gpui::Rgba> {
    let t = text.trim_start_matches('#');
    if t.len() != 6 {
        return None;
    }
    u32::from_str_radix(t, 16).ok().map(gpui::rgb)
}

/// A number as the inspector shows it: as many decimals as its step has, then its unit.
pub fn format_number(v: f64, step: f64, unit: Option<&str>) -> String {
    let decimals = if step >= 1.0 { 0 } else { (-step.log10()).ceil().clamp(0.0, 4.0) as usize };
    let text = format!("{v:.decimals$}");
    match unit {
        Some("deg") => format!("{text}°"),
        Some("s") => format!("{text} s"),
        Some(u) => format!("{text} {u}"),
        None => text,
    }
}

/// Read a number someone typed, ignoring a unit or degree sign around it.
pub fn parse_number(text: &str) -> Option<f64> {
    let t: String = text.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect();
    t.parse().ok()
}

/// A colour as `#rrggbb`.
pub fn hex_of(c: gpui::Hsla) -> String {
    let c = gpui::Rgba::from(c);
    let b = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b(c.r), b(c.g), b(c.b))
}

/// `#rgb` or `#rrggbb`, with or without the `#`, as `#rrggbb`.
pub fn normalize_hex(text: &str) -> Option<String> {
    let t = text.trim().trim_start_matches('#');
    let full = match t.len() {
        3 => t.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => t.to_owned(),
        _ => return None,
    };
    u32::from_str_radix(&full, 16).ok()?;
    Some(format!("#{}", full.to_lowercase()))
}
