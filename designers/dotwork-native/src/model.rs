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
                let (min, max) = range(&s["min"], &s["max"]);
                Some(Driver { id, title, min, max })
            })
            .collect();

        Self { stations, layers, cues, drivers, groups: groups(bundle) }
    }

    /// Every dial, in the order the inspector lists them.
    pub fn dials(&self) -> impl Iterator<Item = &Dial> {
        self.groups.iter().flat_map(|g| &g.dials)
    }

    pub fn dial(&self, id: &str) -> Option<&Dial> {
        self.dials().find(|d| d.id == id)
    }
}

/// The ends a number runs between when its bundle names none, and the step it moves in.
const DEFAULT_RANGE: (f64, f64) = (0.0, 1.0);
const DEFAULT_STEP: f64 = 0.01;
/// The heading for dials whose bundle gives them no group.
const UNGROUPED: &str = "Other";
/// The most decimals a number shows.
const MAX_DECIMALS: usize = 4;
/// A step scaled up by a power of ten counts as whole when it's this close to a whole number,
/// measured against its own size.
const WHOLE_STEP: f64 = 1e-9;
/// About how many positions a number without a step gets across its range.
const DISPLAY_POSITIONS: f64 = 100.0;

/// A number's ends as the bundle gives them, in order. A missing or non-finite end takes the
/// default, and ends given backwards are swapped, so `min <= max` always holds and clamping to
/// them can't panic.
fn range(min: &Value, max: &Value) -> (f64, f64) {
    let end = |v: &Value, default: f64| v.as_f64().filter(|v| v.is_finite()).unwrap_or(default);
    let (min, max) = (end(min, DEFAULT_RANGE.0), end(max, DEFAULT_RANGE.1));
    if min <= max { (min, max) } else { (max, min) }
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
                Some("number") => {
                    let (min, max) = range(&p["min"], &p["max"]);
                    let step = p["step"].as_f64().filter(|s| s.is_finite() && *s > 0.0).unwrap_or(DEFAULT_STEP);
                    DialKind::Number { min, max, step, unit: p["unit"].as_str().map(str::to_owned) }
                }
                Some("color") => DialKind::Color,
                Some("seed") => DialKind::Seed,
                _ => continue,
            };
            let (node, param) = target(id);
            let label = p["label"].as_str().unwrap_or(id).to_owned();
            let dial = Dial { id: id.to_owned(), node, param, label, kind };
            let title = p["group"].as_str().unwrap_or(UNGROUPED).to_owned();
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

/// How many decimals a step has: 0.25 has two, 0.5 one, 2 none. A step that isn't a short
/// decimal (a third, say) shows the most the inspector allows.
pub fn decimals(step: f64) -> usize {
    if !step.is_finite() || step <= 0.0 {
        return 0;
    }
    (0..MAX_DECIMALS)
        .find(|&d| {
            let scaled = step * 10f64.powi(d as i32);
            (scaled - scaled.round()).abs() < WHOLE_STEP * scaled.abs().max(1.0)
        })
        .unwrap_or(MAX_DECIMALS)
}

/// A step for showing a number that has none of its own: the power of ten that gives a range
/// about a hundred positions, so 0 to 1 shows two decimals and 0 to 360 shows none.
pub fn display_step((min, max): (f64, f64)) -> f64 {
    let span = (max - min).abs();
    if span <= 0.0 || !span.is_finite() {
        return DEFAULT_STEP;
    }
    10f64.powi((span / DISPLAY_POSITIONS).log10().floor() as i32)
}

/// A number as the inspector shows it: as many decimals as its step has, then its unit.
pub fn format_number(v: f64, step: f64, unit: Option<&str>) -> String {
    let places = decimals(step);
    let text = format!("{v:.places$}");
    match unit {
        Some("deg") => format!("{text}°"),
        Some("s") => format!("{text} s"),
        Some(u) => format!("{text} {u}"),
        None => text,
    }
}

/// Read a number someone typed. A unit after it ("12°", "0.5 s", "40 px") is ignored, a typeset
/// minus (−) and a decimal comma ("1,5") are understood, and anything else that isn't one plain
/// number is refused rather than guessed at.
pub fn parse_number(text: &str) -> Option<f64> {
    let number = text.trim().trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace() || matches!(c, '°' | '%'));
    let mut number = number.replace('\u{2212}', "-");
    if !number.contains('.') && number.matches(',').count() == 1 {
        number = number.replace(',', ".");
    }
    // Rust's parser also takes "inf", "nan" and exponents; only digits, a sign and a point are a
    // number someone types into a dial.
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+')) {
        return None;
    }
    number.parse::<f64>().ok().filter(|v| v.is_finite())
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The sample project the app ships, so the reader is held to a real bundle.
    fn currents() -> Value {
        serde_json::from_str(include_str!("../assets/currents.bundle.json")).expect("the sample bundle parses")
    }

    fn numbers(look: &Look) -> Vec<(&str, f64, f64, f64)> {
        look.groups
            .iter()
            .flat_map(|g| &g.dials)
            .filter_map(|d| match d.kind {
                DialKind::Number { min, max, step, .. } => Some((d.id.as_str(), min, max, step)),
                _ => None,
            })
            .collect()
    }

    /// A bundle with one module whose params are `params`.
    fn bundle_with(params: Value) -> Value {
        json!({ "skin": { "modules": { "m": { "params": params } }, "document": { "nodes": [{ "id": "n" }] } } })
    }

    #[test]
    fn the_sample_bundle_reads_as_a_look() {
        let look = Look::read(&currents());
        assert!(!look.stations.is_empty(), "stations");
        assert!(!look.groups.is_empty(), "dial groups");
        assert!(look.stations.iter().all(|s| !s.id.is_empty() && !s.title.is_empty()));
        assert!(look.layers.iter().all(|l| l.states.len() >= 2 && l.initial < l.states.len()));
        for (id, min, max, step) in numbers(&look) {
            assert!(min <= max, "{id}: {min} > {max}");
            assert!(step > 0.0, "{id}: step {step}");
        }
    }

    #[test]
    fn a_bundle_that_is_not_a_look_reads_as_empty() {
        let look = Look::read(&json!({ "hello": 1 }));
        assert!(look.stations.is_empty() && look.layers.is_empty() && look.groups.is_empty());
        assert!(look.cues.is_empty() && look.drivers.is_empty());
    }

    #[test]
    fn number_ranges_are_always_in_order() {
        let look = Look::read(&bundle_with(json!([
            { "id": "backwards", "type": "number", "min": 2.0, "max": 1.0 },
            { "id": "only_min", "type": "number", "min": 2.0 },
            { "id": "only_max", "type": "number", "max": -1.0 },
            { "id": "bad_step", "type": "number", "step": 0.0 },
        ])));
        let got = numbers(&look);
        assert_eq!(got.len(), 4);
        for (id, min, max, step) in got {
            assert!(min <= max, "{id}: {min} > {max}");
            assert!(step > 0.0, "{id}: step {step}");
            // What every control does with a range; it panics when the ends are backwards.
            let _ = 0.5f64.clamp(min, max);
        }
    }

    #[test]
    fn dials_keep_their_groups_and_hidden_ones_are_left_out() {
        let look = Look::read(&bundle_with(json!([
            { "id": "a", "type": "number", "group": "Shape" },
            { "id": "b", "type": "color" },
            { "id": "c", "type": "seed", "group": "Shape", "label": "Seed" },
            { "id": "d", "type": "number", "hidden": true },
            { "id": "e", "type": "image" },
        ])));
        let titles: Vec<&str> = look.groups.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Shape", UNGROUPED]);
        let shape: Vec<&str> = look.groups[0].dials.iter().map(|d| d.label.as_str()).collect();
        assert_eq!(shape, ["a", "Seed"]);
        // With no interface entry, a dial is a param of its own name on the first node.
        assert_eq!((look.groups[0].dials[0].node.as_str(), look.groups[0].dials[0].param.as_str()), ("n", "a"));
    }

    #[test]
    fn ids_without_labels_get_titles() {
        assert_eq!(title_case("scroll_sweep"), "Scroll Sweep");
        assert_eq!(title_case("deep-water"), "Deep Water");
        assert_eq!(title_case(""), "");
    }

    #[test]
    fn a_number_shows_as_many_decimals_as_its_step() {
        for (step, want) in [(1.0, 0), (5.0, 0), (0.5, 1), (0.25, 2), (0.02, 2), (0.005, 3), (0.001, 3), (0.0001, 4), (1.0 / 3.0, 4)] {
            assert_eq!(decimals(step), want, "step {step}");
        }
        assert_eq!(format_number(0.25, 0.25, None), "0.25");
        assert_eq!(format_number(12.0, 1.0, Some("deg")), "12°");
        assert_eq!(format_number(0.5, 0.05, Some("s")), "0.50 s");
        assert_eq!(format_number(40.0, 1.0, Some("px")), "40 px");
    }

    #[test]
    fn a_shown_number_reads_back_as_itself() {
        for (v, step, unit) in [(0.25, 0.25, None), (12.0, 1.0, Some("deg")), (0.5, 0.05, Some("s")), (-3.5, 0.5, Some("px"))] {
            assert_eq!(parse_number(&format_number(v, step, unit)), Some(v));
        }
    }

    #[test]
    fn typed_numbers_are_read_or_refused() {
        assert_eq!(parse_number(" 1.5 "), Some(1.5));
        assert_eq!(parse_number("1,5"), Some(1.5));
        assert_eq!(parse_number("\u{2212}0.5"), Some(-0.5));
        assert_eq!(parse_number("90°"), Some(90.0));
        assert_eq!(parse_number("50%"), Some(50.0));
        for junk in ["", "abc", "1e3", "1,000,000", "1.2.3", "inf", "nan", "--1", "s"] {
            assert_eq!(parse_number(junk), None, "{junk:?}");
        }
    }

    #[test]
    fn a_range_without_a_step_gets_a_round_one_to_show_by() {
        assert_eq!(display_step((0.0, 1.0)), 0.01);
        assert_eq!(display_step((0.0, 360.0)), 1.0);
        assert_eq!(display_step((0.0, 3.0)), 0.01);
        assert_eq!(display_step((2.0, 2.0)), DEFAULT_STEP);
    }

    #[test]
    fn hex_colours_are_read_and_tidied() {
        assert_eq!(normalize_hex("#ABC").as_deref(), Some("#aabbcc"));
        assert_eq!(normalize_hex(" 12ab34 ").as_deref(), Some("#12ab34"));
        assert_eq!(normalize_hex("#12345"), None);
        assert_eq!(normalize_hex("#gggggg"), None);
        assert!(hex("#ff0000").is_some());
        assert!(hex("#f00").is_none());
    }
}
