//! Pure `.bundle.json` look model reader.
//!
//! Extracts stations (scenes), dials (params with groups, min/max/step/unit, color, seed),
//! state layers, drivers, and cues directly from a Dotwork bundle without hardcoding look names.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StationModel {
    pub id: String,
    pub label: String,
    pub params: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DialKind {
    Number {
        min: f64,
        max: f64,
        step: f64,
        unit: String,
    },
    Color,
    Seed,
    Toggle,
    Choice(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DialModel {
    pub id: String,
    pub label: String,
    pub group: String,
    pub kind: DialKind,
    pub default: Value,
    pub hidden: bool,
}

impl DialModel {
    /// Format a numeric value respecting the dial's `step` precision (e.g., 0.25 -> 2 decimals).
    pub fn format_number(&self, value: f64) -> String {
        let (step, unit) = match &self.kind {
            DialKind::Number { step, unit, .. } => (*step, unit.as_str()),
            _ => (0.01, ""),
        };
        let decimals = step_decimals(step);
        let formatted = format!("{value:.decimals$}");
        if unit.is_empty() {
            formatted
        } else {
            format!("{formatted} {unit}")
        }
    }

    pub fn snap_and_clamp(&self, raw: f64) -> f64 {
        match &self.kind {
            DialKind::Number { min, max, step, .. } => {
                let (lo, hi) = if min <= max { (*min, *max) } else { (*max, *min) };
                let clamped = raw.clamp(lo, hi);
                if *step > 0.0 {
                    (((clamped - lo) / step).round() * step + lo).clamp(lo, hi)
                } else {
                    clamped
                }
            }
            _ => raw,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateLayerModel {
    pub id: String,
    pub label: String,
    pub states: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DriverModel {
    pub id: String,
    pub label: String,
    pub default: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LookModel {
    pub id: String,
    pub title: String,
    pub pass_count: usize,
    pub stations: Vec<StationModel>,
    pub dials: Vec<DialModel>,
    pub layers: Vec<StateLayerModel>,
    pub drivers: Vec<DriverModel>,
    pub cues: Vec<String>,
}

impl LookModel {
    pub fn from_bundle_json(bundle_json: &str) -> Result<Self, String> {
        let root: Value =
            serde_json::from_str(bundle_json).map_err(|e| format!("Invalid bundle JSON: {e}"))?;

        let skin = root.get("skin");
        let doc = skin.and_then(|s| s.get("document"));
        let meta = root.get("meta").unwrap_or(&root);
        let recipe = skin
            .and_then(|s| s.get("recipe"))
            .or_else(|| root.get("recipe"))
            .unwrap_or(&root);

        let id = doc
            .and_then(|d| d.get("id"))
            .or_else(|| meta.get("id"))
            .or_else(|| recipe.get("id"))
            .and_then(Value::as_str)
            .unwrap_or("look")
            .to_string();
        let title = meta
            .get("title")
            .or_else(|| meta.get("name"))
            .or_else(|| recipe.get("title"))
            .or_else(|| recipe.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(&id)
            .to_string();

        let pass_count = doc
            .and_then(|d| d.get("nodes"))
            .and_then(Value::as_array)
            .map(Vec::len)
            .or_else(|| {
                root.get("passes")
                    .or_else(|| root.pointer("/compiled/passes"))
                    .and_then(Value::as_array)
                    .map(Vec::len)
            })
            .unwrap_or(1);

        // Extract stations / scenes (supports `dotwork.bundle` `skin.document.scenes` and flat `recipe.scenes`).
        let mut stations = Vec::new();
        let scenes_val = doc
            .and_then(|d| d.get("scenes"))
            .or_else(|| recipe.get("scenes"))
            .or_else(|| root.get("scenes"));
        if let Some(scenes) = scenes_val.and_then(Value::as_array) {
            for (idx, sc) in scenes.iter().enumerate() {
                let sid = sc
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("scene_{idx}"));
                let label = sc
                    .get("label")
                    .or_else(|| sc.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or(&sid)
                    .to_string();
                let params = sc
                    .get("params")
                    .or_else(|| sc.get("overrides"))
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                stations.push(StationModel {
                    id: sid,
                    label,
                    params,
                });
            }
        }
        if stations.is_empty() {
            stations.push(StationModel {
                id: "default".into(),
                label: "Default".into(),
                params: serde_json::Map::new(),
            });
        }

        // Extract dials / params (supports `skin.modules[*].params` from `dotwork.bundle` v1 as well as flat `params`).
        let mut dials = Vec::new();
        if let Some(modules) = skin.and_then(|s| s.get("modules")) {
            let mod_iter: Vec<&Value> = if let Some(obj) = modules.as_object() {
                obj.values().collect()
            } else if let Some(arr) = modules.as_array() {
                arr.iter().collect()
            } else {
                Vec::new()
            };
            for m in mod_iter {
                if let Some(arr) = m.get("params").and_then(Value::as_array) {
                    for item in arr {
                        if let Some(dial) = parse_dial_object(item, None) {
                            if !dials.iter().any(|d: &DialModel| d.id == dial.id) {
                                dials.push(dial);
                            }
                        }
                    }
                }
            }
        }
        if dials.is_empty() {
            let params_src = recipe
                .get("params")
                .or_else(|| root.get("params"))
                .or_else(|| root.pointer("/interface/params"));

            if let Some(arr) = params_src.and_then(Value::as_array) {
                for item in arr {
                    if let Some(dial) = parse_dial_object(item, None) {
                        dials.push(dial);
                    }
                }
            } else if let Some(obj) = params_src.and_then(Value::as_object) {
                for (key, item) in obj {
                    if let Some(dial) = parse_dial_object(item, Some(key)) {
                        dials.push(dial);
                    }
                }
            }
        }

        // Extract state layers.
        let mut layers = Vec::new();
        if let Some(layer_arr) = recipe
            .get("stateLayers")
            .or_else(|| recipe.get("states"))
            .and_then(Value::as_array)
        {
            for l in layer_arr {
                let lid = l
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("state")
                    .to_string();
                let llabel = l
                    .get("label")
                    .or_else(|| l.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or(&lid)
                    .to_string();
                let mut states = Vec::new();
                if let Some(st_arr) = l.get("states").and_then(Value::as_array) {
                    for s in st_arr {
                        if let Some(name) = s.as_str() {
                            states.push((name.to_string(), title_case(name)));
                        } else if let Some(sid) = s.get("id").and_then(Value::as_str) {
                            let sl = s
                                .get("label")
                                .and_then(Value::as_str)
                                .unwrap_or(sid);
                            states.push((sid.to_string(), sl.to_string()));
                        }
                    }
                }
                if !states.is_empty() {
                    layers.push(StateLayerModel {
                        id: lid,
                        label: llabel,
                        states,
                    });
                }
            }
        }

        // Extract drivers.
        let mut drivers = Vec::new();
        if let Some(drv_arr) = doc
            .and_then(|d| d.get("drivers"))
            .or_else(|| recipe.get("drivers"))
            .and_then(Value::as_array)
        {
            for d in drv_arr {
                if let Some(did) = d.get("id").and_then(Value::as_str) {
                    let dlabel = d
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or(did)
                        .to_string();
                    let default = d.get("default").and_then(Value::as_f64).unwrap_or(0.0);
                    drivers.push(DriverModel {
                        id: did.to_string(),
                        label: dlabel,
                        default,
                    });
                }
            }
        }

        // Extract cues.
        let mut cues = Vec::new();
        if let Some(cue_arr) = doc
            .and_then(|d| d.get("cues"))
            .or_else(|| recipe.get("cues"))
            .and_then(Value::as_array)
        {
            for c in cue_arr {
                if let Some(s) = c.as_str() {
                    cues.push(s.to_string());
                } else if let Some(cid) = c.get("id").and_then(Value::as_str) {
                    cues.push(cid.to_string());
                }
            }
        }

        Ok(Self {
            id,
            title,
            pass_count,
            stations,
            dials,
            layers,
            drivers,
            cues,
        })
    }

    pub fn dial(&self, id: &str) -> Option<&DialModel> {
        self.dials.iter().find(|d| d.id == id)
    }

    pub fn visible_dials(&self) -> Vec<&DialModel> {
        self.dials.iter().filter(|d| !d.hidden).collect()
    }
}

fn parse_dial_object(item: &Value, fallback_id: Option<&str>) -> Option<DialModel> {
    let id = item
        .get("id")
        .and_then(Value::as_str)
        .or(fallback_id)?
        .to_string();
    let label = item
        .get("label")
        .or_else(|| item.get("name"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| title_case(&id));
    let group = item
        .get("group")
        .or_else(|| item.get("section"))
        .and_then(Value::as_str)
        .unwrap_or("Style")
        .to_string();
    let hidden = item.get("hidden").and_then(Value::as_bool).unwrap_or(false);
    let ty = item
        .get("type")
        .or_else(|| item.get("kind"))
        .and_then(Value::as_str)
        .unwrap_or("number");
    let default = item.get("default").cloned().unwrap_or(Value::from(0.5));

    let kind = match ty {
        "color" | "colour" | "hex" => DialKind::Color,
        "seed" => DialKind::Seed,
        "bool" | "boolean" | "toggle" => DialKind::Toggle,
        "enum" | "choice" | "select" => {
            let choices = item
                .get("options")
                .or_else(|| item.get("choices"))
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| {
                            v.as_str()
                                .or_else(|| v.get("value").and_then(Value::as_str))
                                .map(str::to_string)
                        })
                        .collect()
                })
                .unwrap_or_default();
            DialKind::Choice(choices)
        }
        _ => {
            let mut min = item.get("min").and_then(Value::as_f64).unwrap_or(0.0);
            let mut max = item.get("max").and_then(Value::as_f64).unwrap_or(1.0);
            if min > max {
                std::mem::swap(&mut min, &mut max);
            }
            if (max - min).abs() < f64::EPSILON {
                max = min + 1.0;
            }
            let step = item
                .get("step")
                .and_then(Value::as_f64)
                .filter(|s| *s > 0.0)
                .unwrap_or((max - min) / 100.0);
            let unit = item
                .get("unit")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            DialKind::Number {
                min,
                max,
                step,
                unit,
            }
        }
    };

    Some(DialModel {
        id,
        label,
        group,
        kind,
        default,
        hidden,
    })
}

fn step_decimals(step: f64) -> usize {
    if step <= 0.0 || !step.is_finite() {
        return 2;
    }
    let s = format!("{step:.6}");
    let trimmed = s.trim_end_matches('0');
    match trimmed.split_once('.') {
        Some((_, frac)) => frac.len().min(4),
        None => 0,
    }
}

fn title_case(raw: &str) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for ch in raw.chars() {
        if ch == '_' || ch == '-' {
            out.push(' ');
            cap_next = true;
        } else if ch.is_ascii_uppercase() && !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
            out.push(ch);
            cap_next = false;
        } else if cap_next {
            out.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}
