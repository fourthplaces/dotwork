//! The LayerThing standalone exports, ported from `Export.swift`: a look written out so it runs with
//! no app (`dotwork export ./examples/screen --target metal`).
//!
//! - [`metal`]: `look.metal` (MetalSource's one file, without its `#line` marks), `dials.json`,
//!   `states.json`, `README.md`, and `reference.png` when a [`MetalRenderer`] drew one.
//! - [`web`]: the web output's folder, `look.json`, its spices, the bridge (with a script tag added to
//!   the page) and a README.
//!
//! Both build the whole export in a folder beside the destination and move it into place at the end,
//! so a refused or failed export leaves nothing. The destination must be new or empty, with the same
//! sentence the app gives.

use std::path::Path;

use dotwork_eval::{pack_lt_dials, resolved, DialSpec};
use dotwork_schema::{stable_number, stable_text, STABLE_ELEMENT};
use dotwork_shader::{metal_identifier, LookView, MetalSource};
use serde_json::{Map, Value};

use crate::compile::{encode_png, RenderedFrame};
use crate::error::{ExportError, Result};
use crate::files::{join, relative, tree, Staging};

/// What `reference.png` shows (Swift's `Render.Request`).
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceRequest {
    pub width: u32,
    pub height: u32,
    /// Dial values over the defaults (and over the state's values).
    pub dials: Map<String, Value>,
    /// Start in this state: its dial values apply under `dials`.
    pub state: Option<String>,
    /// Seconds into the look.
    pub time: f64,
}

/// Something that compiles Metal source and draws it (the app's `Render.draw`). This crate has none.
pub trait MetalRenderer {
    /// Draws `source` with `lt_vertex` / `look_main`, `LTDials` packed as `dials`, at `time` seconds.
    fn draw(&self, source: &str, dials: &[[f32; 4]], width: u32, height: u32, time: f64) -> Result<RenderedFrame>;
}

/// `reference.png`: drawn, or left out by the caller's choice. Never drawn by anything else.
pub enum Reference<'a> {
    Draw(&'a dyn MetalRenderer, ReferenceRequest),
    Omit,
}

fn refuse(message: String) -> ExportError {
    ExportError::Refused(message)
}

fn read_look(folder: &Path) -> Result<Value> {
    let path = folder.join("look.json");
    let text = std::fs::read_to_string(&path).map_err(|error| ExportError::io(&path, error))?;
    serde_json::from_str(&text).map_err(|error| ExportError::Schema(format!("{}: {error}", path.display())))
}

fn look_name(look: &Value) -> String {
    look.get("name").and_then(Value::as_str).unwrap_or("").to_string()
}

fn look_about(look: &Value) -> String {
    look.get("about").and_then(Value::as_str).unwrap_or("").to_string()
}

fn list<'v>(look: &'v Value, key: &str) -> &'v [Value] {
    look.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// Swift encodes these through its typed structs, so only their fields (and only those present) are
/// written.
fn typed(items: &[Value], fields: &[&str]) -> Value {
    Value::Array(
        items
            .iter()
            .map(|item| {
                let object = item.as_object().cloned().unwrap_or_default();
                Value::Object(object.into_iter().filter(|(key, value)| fields.contains(&key.as_str()) && !value.is_null()).collect())
            })
            .collect(),
    )
}

const DIAL_FIELDS: &[&str] = &["id", "label", "type", "min", "max", "step", "default", "sweet", "options", "group", "cost", "hidden", "help"];
const INPUT_FIELDS: &[&str] = &["id", "label", "kind", "options", "min", "max", "optional"];
const STATE_FIELDS: &[&str] = &["id", "label", "layer", "values"];
const TRANSITION_FIELDS: &[&str] = &["from", "to", "layer", "when", "duration", "curve", "interruptible"];
const LAYER_FIELDS: &[&str] = &["id", "label", "dials", "initial", "blend"];

fn dial_order(path: &[&str]) -> &'static [&'static str] {
    if path == ["dials", STABLE_ELEMENT] {
        DIAL_FIELDS
    } else {
        &[]
    }
}

fn state_order(path: &[&str]) -> &'static [&'static str] {
    match path {
        [] => &["inputs", "states", "transitions", "layers"],
        ["inputs", element] if *element == STABLE_ELEMENT => INPUT_FIELDS,
        ["states", element] if *element == STABLE_ELEMENT => STATE_FIELDS,
        ["transitions", element] if *element == STABLE_ELEMENT => TRANSITION_FIELDS,
        ["layers", element] if *element == STABLE_ELEMENT => LAYER_FIELDS,
        _ => &[],
    }
}

/// `dials.json`.
pub fn dials_json(look: &Value) -> String {
    let mut object = Map::new();
    object.insert("dials".into(), typed(list(look, "dials"), DIAL_FIELDS));
    stable_text(&Value::Object(object), dial_order) + "\n"
}

/// `states.json`: inputs, states, transitions and layers; missing ones are empty lists.
pub fn states_json(look: &Value) -> String {
    let mut object = Map::new();
    object.insert("inputs".into(), typed(list(look, "inputs"), INPUT_FIELDS));
    object.insert("states".into(), typed(list(look, "states"), STATE_FIELDS));
    object.insert("transitions".into(), typed(list(look, "transitions"), TRANSITION_FIELDS));
    object.insert("layers".into(), typed(list(look, "layers"), LAYER_FIELDS));
    stable_text(&Value::Object(object), state_order) + "\n"
}

/// `Export.standalone`: MetalSource's string without the `#line 1 "..."` right after a `// spice:` or
/// `// look:` note.
pub fn standalone_source(source: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for line in source.split('\n') {
        if line.starts_with("#line 1 \"") {
            if let Some(previous) = out.last() {
                if previous.starts_with("// spice: ") || previous.starts_with("// look: ") {
                    continue;
                }
            }
        }
        out.push(line);
    }
    out.join("\n")
}

/// `Export.shortest`: a float as the shortest text that reads back as the same float.
fn shortest(x: f32) -> String {
    if x == x.round() && x.abs() < 1e7 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

fn packing(spec: &Value) -> String {
    match spec.get("type").and_then(Value::as_str).unwrap_or("number") {
        "bool" => "(0 or 1, 0, 0, 0)".to_string(),
        "color" => "(r, g, b, a)".to_string(),
        "choice" => {
            let options: Vec<String> = spec
                .get("options")
                .and_then(Value::as_array)
                .map(|options| options.iter().filter_map(Value::as_str).enumerate().map(|(i, o)| format!("{i} {o}")).collect())
                .unwrap_or_default();
            format!("(index, 0, 0, 0): {}", options.join(", "))
        }
        "seed" => "(h0, h1, h2, h3)".to_string(),
        _ => "(value, 0, 0, 0)".to_string(),
    }
}

fn dial_specs(look: &Value) -> Result<Vec<DialSpec>> {
    list(look, "dials")
        .iter()
        .map(|dial| DialSpec::from_value(dial).map_err(|error| ExportError::Schema(error.to_string())))
        .collect()
}

/// `Render.values`: the defaults, the state's values over them, then the request's dials.
fn reference_values(look: &Value, specs: &[DialSpec], request: &ReferenceRequest) -> Result<Map<String, Value>> {
    let mut overrides = Map::new();
    if let Some(state) = &request.state {
        let found = list(look, "states").iter().find(|spec| spec.get("id").and_then(Value::as_str) == Some(state.as_str()));
        let found = found.ok_or_else(|| refuse(format!("{} has no state \"{state}\".", look_name(look))))?;
        if let Some(values) = found.get("values").and_then(Value::as_object) {
            overrides.extend(values.clone());
        }
    }
    overrides.extend(request.dials.clone());
    Ok(resolved(specs, Some(&overrides)))
}

fn metal_readme(look: &Value, spices: &[String], reference: Option<&ReferenceRequest>) -> Result<String> {
    let specs = dial_specs(look)?;
    let defaults = resolved(&specs, None);
    let packed = pack_lt_dials(&defaults, &specs);
    let mut rows = vec!["| Slot | Field | Type | Packing | Default, packed |".to_string(), "|---|---|---|---|---|".to_string()];
    for (index, spec) in list(look, "dials").iter().enumerate() {
        let p = packed.get(index).copied().unwrap_or([0.0; 4]);
        let values = p.iter().map(|x| shortest(*x)).collect::<Vec<_>>().join(", ");
        let id = spec.get("id").and_then(Value::as_str).unwrap_or("");
        let kind = spec.get("type").and_then(Value::as_str).unwrap_or("number");
        rows.push(format!("| {index} | `{}` | {kind} | {} | ({values}) |", metal_identifier(id), packing(spec)));
    }
    if list(look, "dials").is_empty() {
        rows.push("| 0 | `_unused` | | always zero | (0, 0, 0, 0) |".to_string());
    }
    let spices = spices.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ");
    let reference_row = match reference {
        Some(request) => {
            let drawn = if request.dials.is_empty() {
                "default dials".to_string()
            } else {
                format!("dials {}", stable_text(&Value::Object(request.dials.clone()), |_| &[]))
            };
            let state = request.state.as_ref().map(|state| format!(", starting in the state `{state}`")).unwrap_or_default();
            format!(
                "| `reference.png` | {}x{}, {drawn}{state}, at {} s |\n",
                request.width,
                request.height,
                stable_number(request.time)
            )
        }
        None => String::new(),
    };
    Ok(format!(
        "# {name}\n\n{about}\n\nExported from LayerThing for Metal. Nothing here needs LayerThing.\n\n\
| File | What |\n|---|---|\n\
| `look.metal` | The whole program: LayerThing's prelude, `struct LTDials`, the spices ({spices}) and the look's own code, in that order. Compiles by itself |\n\
| `dials.json` | The dials, in slot order, with defaults, ranges and sweet spots, as in look.json |\n\
| `states.json` | Inputs, states, transitions and layers, as in look.json |\n\
{reference_row}\n\
## Drawing it\n\n\
1. `device.makeLibrary(source:options:)` on the text of `look.metal`.\n\
2. A render pipeline with `lt_vertex` and `look_main`, colour attachment `.bgra8Unorm`. The\n   output is display-ready sRGB, so use a plain (not `_srgb`) format.\n\
3. Draw one triangle of 3 vertices with no vertex buffer; `lt_vertex` covers the target.\n\
4. Fragment buffer 0 is `LTFrame`, buffer 1 is `LTDials`, both with `setFragmentBytes`.\n\n\
`LTFrame` is 16 bytes: `float2 size` (target size in pixels), `float time` (seconds since\nthe look started), `float seconds` (seconds since the latest input changed; equal to `time`\nwhen there are no inputs).\n\n\
`LTDials` is one `float4` (16 bytes) per dial, in this order:\n\n{rows}\n\n\
- Colours are 0 to 1 sRGB, alpha 1 when the hex has no alpha.\n\
- A seed is FNV-1a 64-bit over the seed's UTF-8 bytes (offset 0xcbf29ce484222325, prime\n  0x100000001b3), split into four 16-bit parts from the low bits up, each divided by 65535.\n\n\
## States\n\n\
LayerThing runs states, transitions and blends in Swift and hands the shader plain dial\nvalues; the shader never sees a state. To move between states elsewhere, interpolate the\ndial values in `states.json` the same way (numbers and colours blend, other types jump),\nor draw fixed dial values.\n",
        name = look_name(look),
        about = look_about(look),
        spices = if spices.is_empty() { "none".to_string() } else { spices },
        rows = rows.join("\n"),
    ))
}

/// The Metal export. Returns the files written, sorted.
pub fn metal(folder: &Path, spices: Option<&Path>, destination: &Path, reference: Reference<'_>) -> Result<Vec<String>> {
    let look = read_look(folder)?;
    let view = LookView::from_json(&look)?;
    let output = view.output("metal").ok_or_else(|| refuse(format!("{} has no Metal output to export.", look_name(&look))))?;
    let build = MetalSource::build(&view, output, folder, spices)?;
    let source = standalone_source(&build.source);
    let (picture, request) = match &reference {
        Reference::Draw(renderer, request) => {
            let specs = dial_specs(&look)?;
            let values = reference_values(&look, &specs, request)?;
            let packed = pack_lt_dials(&values, &specs);
            let frame = renderer.draw(&source, &packed, request.width, request.height, request.time)?;
            if (frame.width, frame.height) != (request.width, request.height) {
                return Err(ExportError::Stage {
                    stage: "reference.png".to_string(),
                    message: format!("The renderer drew {}x{}, not {}x{}.", frame.width, frame.height, request.width, request.height),
                });
            }
            let png = encode_png(&frame).map_err(|message| ExportError::Stage { stage: "reference.png".to_string(), message })?;
            (Some(png), Some(request))
        }
        Reference::Omit => (None, None),
    };
    let mut staging = Staging::new(destination)?;
    let header = format!("// {}, exported from LayerThing. README.md says how to call it.\n", look_name(&look));
    staging.write("look.metal", format!("{header}{source}").as_bytes())?;
    staging.write("dials.json", dials_json(&look).as_bytes())?;
    staging.write("states.json", states_json(&look).as_bytes())?;
    if let Some(png) = &picture {
        staging.write("reference.png", png)?;
    }
    staging.write("README.md", metal_readme(&look, &output.spices, request)?.as_bytes())?;
    staging.commit()
}

/// Where the bridge goes in a web export.
pub const BRIDGE_PATH: &str = "bridge/layerthing.js";

/// `Export.withBridge`: a classic script tag for the bridge before the page's first `<script`, else
/// at the end of `<head>`, else after the doctype, else at the top. A page that has it is unchanged.
pub fn with_bridge(html: &str, src: &str) -> String {
    let tag = format!("<script src=\"{src}\"></script>");
    if html.contains(&tag) {
        return html.to_string();
    }
    let lower = html.to_ascii_lowercase();
    let script = lower.match_indices("<script").map(|(at, _)| at).find(|at| {
        lower[at + 7..].chars().next().is_some_and(|c| c == '>' || c.is_whitespace())
    });
    if let Some(at) = script.or_else(|| lower.find("</head>")) {
        return format!("{}{tag}\n{}", &html[..at], &html[at..]);
    }
    if let Some(start) = lower.find("<!doctype") {
        if let Some(length) = lower[start..].find('>') {
            let end = start + length + 1;
            return format!("{}\n{tag}{}", &html[..end], &html[end..]);
        }
    }
    format!("{tag}\n{html}")
}

fn web_readme(look: &Value, entry: &str, spices: &[String]) -> String {
    let spices = spices.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ");
    format!(
        "# {name}\n\n{about}\n\nExported from LayerThing for the web. Nothing here needs LayerThing.\n\n\
Serve this folder from any static server and open `{entry}`, for example:\n\n```\npython3 -m http.server 8000\n```\n\n\
then `http://localhost:8000/{entry}`. Opening the file straight from disk won't\nwork: browsers block module scripts and fetches from `file://`.\n\n\
| Path | What |\n|---|---|\n\
| `{entry}` | The look's page, with a script tag added for the bridge |\n\
| `look.json` | The look's dials, states and outputs |\n\
| `spices/` | The spices the page loads ({spices}) |\n\
| `{BRIDGE_PATH}` | LayerThing's bridge: dial values, a small dial panel, `lt.look` and `lt.spice` |\n\n\
In the address, `?name=value` sets a dial, `?panel=0` hides the panel, and `?w=` and `?h=`\nfix the canvas size in pixels.\n",
        name = look_name(look),
        about = look_about(look),
    )
}

/// The web export. Returns the files written, sorted.
pub fn web(folder: &Path, spices: Option<&Path>, bridge: &Path, destination: &Path) -> Result<Vec<String>> {
    let look = read_look(folder)?;
    let view = LookView::from_json(&look)?;
    let output = view.output("web").ok_or_else(|| refuse(format!("{} has no web output to export.", look_name(&look))))?;
    let entry = folder.join(&output.entry);
    if !entry.is_file() {
        return Err(refuse(format!("No web entry file at {}.", entry.display())));
    }
    let entry_folder = entry.parent().unwrap_or(folder).to_path_buf();
    let outside = || refuse(format!("The web entry {} is outside the look folder.", output.entry));
    let entry_path = relative(&entry_folder, folder).ok_or_else(outside)?;
    let page_path = relative(&entry, folder).filter(|path| !path.is_empty()).ok_or_else(outside)?;
    crate::files::file_inside(folder, &entry)?;
    let mut spice_files = Vec::new();
    for name in &output.spices {
        if name.split('/').any(|part| part == "..") || name.starts_with('/') {
            return Err(refuse(format!(
                "Spice \"{name}\" isn't a spice name: names can't contain \"..\" or start with \"/\"."
            )));
        }
        let own = folder.join("spices").join(name);
        let drawer = spices.map(|drawer| drawer.join(name));
        if own.exists() {
            spice_files.push((name.clone(), own, folder.to_path_buf()));
        } else if let Some(found) = drawer.clone().filter(|drawer| drawer.exists()) {
            let root = spices.map(Path::to_path_buf).unwrap_or_default();
            spice_files.push((name.clone(), found, root));
        } else {
            let also = drawer.map(|drawer| format!(" and {}", drawer.display())).unwrap_or_default();
            return Err(refuse(format!("No spice \"{name}\": looked for {}{also}.", own.display())));
        }
    }
    if !bridge.exists() {
        return Err(refuse(format!("No bridge at {}.", bridge.display())));
    }
    let mut staging = Staging::new(destination)?;
    for file in tree(&entry_folder)? {
        if file.ends_with(".layerthing") || (entry_path.is_empty() && file.starts_with("spices/")) {
            continue;
        }
        staging.copy(folder, &entry_folder.join(&file), &join(&entry_path, &file))?;
    }
    if !staging.has("look.json") {
        staging.copy(folder, &folder.join("look.json"), "look.json")?;
    }
    for extra in ["assets", "bakes"] {
        if entry_path == extra || entry_path.starts_with(&format!("{extra}/")) {
            continue;
        }
        let from = folder.join(extra);
        if !from.exists() {
            continue;
        }
        for file in tree(&from)? {
            let path = join(extra, &file);
            if !staging.has(&path) {
                staging.copy(folder, &from.join(&file), &path)?;
            }
        }
    }
    for (name, from, root) in &spice_files {
        let path = format!("spices/{name}");
        if !staging.has(&path) {
            staging.copy(root, from, &path)?;
        }
    }
    staging.copy(bridge.parent().unwrap_or(Path::new(".")), bridge, BRIDGE_PATH)?;
    let html = String::from_utf8(staging.read(&page_path)?)
        .map_err(|_| refuse(format!("The web entry {} isn't UTF-8 text.", output.entry)))?;
    let depth = entry_path.split('/').filter(|part| !part.is_empty()).count();
    let src = format!("{}{BRIDGE_PATH}", "../".repeat(depth));
    staging.write(&page_path, with_bridge(&html, &src).as_bytes())?;
    staging.write("README.md", web_readme(&look, &output.entry, &output.spices).as_bytes())?;
    staging.commit()
}
