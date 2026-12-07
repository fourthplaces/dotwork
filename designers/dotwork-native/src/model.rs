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
    Number { min: f64, max: f64 },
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
            // `stir` belongs to the water state (Motion tab), not a dial.
            if id == "stir" {
                continue;
            }
            let kind = match p["type"].as_str() {
                Some("number") => DialKind::Number {
                    min: p["min"].as_f64().unwrap_or(0.0),
                    max: p["max"].as_f64().unwrap_or(1.0),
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
