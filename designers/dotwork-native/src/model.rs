//! What the window shows, read from the bundle: stations (moods), state layers, cues and
//! drivers, and dials (the look's params). Nothing here names a particular look.

use serde_json::Value;

/// A station: one of the look's moods, which a canvas springs between.
pub struct Station {
    pub id: String,
    pub title: String,
}

/// A layer of discrete states the look can sit in, like water that's calm or stirred.
pub struct StateLayer {
    pub id: String,
    pub title: String,
    /// State ids and their labels, in the bundle's order.
    pub states: Vec<(String, String)>,
    pub initial: usize,
}

/// An input the look reacts to: a cue fires once, a driver holds a number.
pub struct Cue {
    pub id: String,
    pub title: String,
}

pub struct Driver {
    pub id: String,
    pub title: String,
    pub min: f64,
    pub max: f64,
}

/// Everything the window shows about the loaded look, read from its bundle so any look works.
/// An empty canvas has the default: no stations, layers, inputs or dials.
#[derive(Default)]
pub struct Look {
    pub stations: Vec<Station>,
    pub layers: Vec<StateLayer>,
    pub cues: Vec<Cue>,
    pub drivers: Vec<Driver>,
    pub groups: Vec<Group>,
}

impl Look {
    pub fn read(bundle: &Value) -> Self {
        let recipe = &bundle["skin"]["recipe"];
        let scenes = bundle.pointer("/skin/document/scenes").and_then(Value::as_array);
        let scene_label = |id: &str| {
            scenes?.iter().find(|s| s["id"] == id).and_then(|s| s["label"].as_str()).map(str::to_owned)
        };
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();

        // The recipe's scenes are the moods; the document's other scenes are internal states.
        let stations = list(&recipe["scenes"])
            .iter()
            .filter_map(|s| {
                let id = s["id"].as_str()?;
                let title = s["label"].as_str().map(str::to_owned).or_else(|| scene_label(id)).unwrap_or_else(|| title_case(id));
                Some(Station { id: id.to_owned(), title })
            })
            .collect();

        // A layer blended by a driver follows that driver, so only free layers get a picker.
        let states = list(&recipe["states"]);
        let layers = list(&recipe["layers"])
            .iter()
            .filter(|l| l.get("blend").is_none())
            .filter_map(|l| {
                let id = l["id"].as_str()?;
                let states: Vec<(String, String)> = states
                    .iter()
                    .filter(|s| s["layer"] == id)
                    .filter_map(|s| {
                        let sid = s["id"].as_str()?;
                        let label = scene_label(&format!("state-{id}-{sid}")).unwrap_or_else(|| title_case(sid));
                        Some((sid.to_owned(), label))
                    })
                    .collect();
                if states.len() < 2 {
                    return None;
                }
                let initial = l["initial"].as_str().and_then(|i| states.iter().position(|s| s.0 == i)).unwrap_or(0);
                let title = l["label"].as_str().map_or_else(|| title_case(id), str::to_owned);
                Some(StateLayer { id: id.to_owned(), title, states, initial })
            })
            .collect();

        let signals = list(&recipe["signals"]);
        let signal = |s: &Value| {
            let id = s["id"].as_str()?.to_owned();
            let title = s["label"].as_str().map_or_else(|| title_case(&id), str::to_owned);
            Some((id, title))
        };
        let cues = signals
            .iter()
            .filter(|s| s["kind"] == "cue")
            .filter_map(|s| signal(s).map(|(id, title)| Cue { id, title }))
            .collect();
        let drivers = signals
            .iter()
            .filter(|s| s["kind"] == "driver")
            .filter_map(|s| {
                let (id, title) = signal(s)?;
                Some(Driver { id, title, min: s["min"].as_f64().unwrap_or(0.0), max: s["max"].as_f64().unwrap_or(1.0) })
            })
            .collect();

        Self { stations, layers, cues, drivers, groups: groups(bundle) }
    }
}

/// `scroll_sweep` to "Scroll Sweep", for ids that came without a label.
fn title_case(id: &str) -> String {
    id.split(['_', '-', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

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
    /// Where the engine keeps its value: a node (pass) and that node's param.
    pub node: String,
    pub param: String,
    pub label: String,
    /// The SF Symbol its field leads with: the param's `extra.symbol`, else one for its unit.
    pub symbol: Option<String>,
    pub kind: DialKind,
}

pub struct Group {
    pub title: String,
    pub dials: Vec<Dial>,
}

/// The look's params, in the bundle's own groups and order.
fn groups(bundle: &Value) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    let Some(modules) = bundle.pointer("/skin/modules").and_then(Value::as_object) else {
        return out;
    };
    // The document's interface says which node and param each dial drives; without an entry,
    // the dial is assumed to be a param of the same name on the first node.
    let interface = bundle.pointer("/skin/document/interface/params").and_then(Value::as_array);
    let first_node = bundle.pointer("/skin/document/nodes/0/id").and_then(Value::as_str).unwrap_or_default();
    let target = |id: &str| {
        interface
            .and_then(|ps| ps.iter().find(|p| p["id"] == id))
            .and_then(|p| Some((p["target"]["node"].as_str()?.to_owned(), p["target"]["param"].as_str()?.to_owned())))
            .unwrap_or_else(|| (first_node.to_owned(), id.to_owned()))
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
            let (node, param) = target(id);
            let symbol = p.pointer("/extra/symbol").and_then(Value::as_str).or_else(|| unit_symbol(p["unit"].as_str()?)).map(str::to_owned);
            let label = p["label"].as_str().unwrap_or(id).to_owned();
            let dial = Dial { id: id.to_owned(), node, param, label, symbol, kind };
            let title = p["group"].as_str().unwrap_or("Other").to_owned();
            match out.iter_mut().find(|g| g.title == title) {
                Some(g) => g.dials.push(dial),
                None => out.push(Group { title, dials: vec![dial] }),
            }
        }
    }
    out
}

/// A symbol a unit implies, for params whose bundle names none.
fn unit_symbol(unit: &str) -> Option<&'static str> {
    match unit {
        "deg" | "°" => Some("angle"),
        "%" => Some("percent"),
        "s" | "ms" => Some("timer"),
        _ => None,
    }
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
