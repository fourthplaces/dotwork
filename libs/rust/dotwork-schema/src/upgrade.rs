//! Older files into the current formats, so every host loads one model.
//!
//! [`upgrade_legacy_module`] turns a LayerThing `look.json` or a `render-module/v1` manifest into
//! `render-module/v2` (a v2 manifest passes through). The mapping, field by field:
//!
//! | look.json / v1                         | render-module/v2                                        |
//! |----------------------------------------|---------------------------------------------------------|
//! | look `name`, `about`                   | `id` (the name as a slug), `name`, `description`        |
//! | look `outputs[]`                       | `targets[]`: metal, web, webgl2 as is; webgpu as `wgsl`  |
//! | look `dials[]` / v1 `params[]`         | `params[]`, `sweet` / `validRange` as `press`           |
//! | number sweet `[lo, hi]`                | `press: sweet_range { min, max }`                       |
//! | colour sweet list                      | `press: sweet_palette { colors }`                       |
//! | choice sweet list                      | `press: sweet_options { options }`                      |
//! | seed dial                              | `press: rollable`                                       |
//! | dial `cost` word                       | `cost`: a tier, or `{ custom }`                         |
//! | image / mask / text input              | `rgba8_unorm` surface, `role` `color` / `matte` / `text`, a `slot` (text: `placeholder` is the old `default`, which stays) |
//! | trigger / number / bool / choice input | `signal` of kind `trigger` / `scalar` / `toggle` / `choice` |
//! | layers `[[at, "state"]]` blend stops   | `{ at, state }` (v1 layers keep `params`, as they did)  |
//! | v1 `shaderLibs`                        | `libs` on its webgl2 targets (the key stays too)        |
//! | look `sizes`                           | `extra.sizes`                                           |
//! | (none)                                 | `outputs`: one colour surface `out`, labelled `Output`  |
//!
//! Every manifest that comes out, a v2 one included, gets the defaults the runtime's old upgrade
//! (`upgradeLegacyModuleJson` in libs/render-host/wasm/pkg-studio, checked by
//! tests/upgrade_goldens.rs) wrote, so a host reads the same module either way:
//!
//! - every param: `cost` `live` (`realtime` and `precompute` are old names for `live` and `rebake`),
//!   `hidden` false and `press` `fixed` when it says nothing else;
//! - every input `required` false, and a surface port with no `format` is `rgba8_unorm` (outputs too);
//! - every transition `duration` 0 (it jumps) and `interruptible` true;
//! - a plugin target with no `runtime` runs `js/v1`.
//!
//! `temporal`, when a v1 manifest or a look doesn't say, is `continuous` if a transition takes time (its
//! animation needs a clock) and `clockless` otherwise. Keys neither format knows are kept, at every
//! depth. A sweet spot that can't become a press policy stays on the param under its old name.

use std::path::Path;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::board::{Board, CanvasSpec, BOARD_FORMAT, BOARD_VERSION};
use crate::decode::{self, SchemaError};
use crate::document::{
    DocumentNode, PortRef, ProjectCanvas, ProjectViewport, RenderDocument, RenderProject, SlotKind,
    RENDER_DOCUMENT_SCHEMA, RENDER_PROJECT_SCHEMA,
};
use crate::graph::slug;
use crate::keyed::KeyedList;
use crate::wire::{module_wire_value, project_wire_value};
use crate::look::{DialSpec, InputSpec, LayerSpec, Look, LookOutput, OutputKind, TransitionSpec, LOOK_FORMAT};
use crate::module::{
    Backend, BlendStop, BlendStopAt, CostTier, EngineTarget, MediaSlotSpec, ModuleBlend, ModuleInput, ModuleLayer,
    ModuleManifest, ModuleOutput, ParamCost, ParamSpec, ParamType, PressKind, PressPolicy, Temporal,
    LEGACY_MODULE_SCHEMA, MODULE_SCHEMA,
};

/// The texture format a surface port has when it names none.
const SURFACE_FORMAT: &str = "rgba8_unorm";

/// The keys that tell the formats apart.
#[derive(Deserialize)]
struct Header {
    #[serde(default)]
    schema: Option<String>,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    temporal: Option<Value>,
}

/// Top-level keys of a v2 manifest: a look key with one of these names goes under `extra`.
const MODULE_KEYS: &[&str] = &[
    "schema", "id", "name", "description", "temporal", "targets", "inputs", "outputs", "params", "presets",
    "states", "transitions", "layers", "stages", "sizing", "pipeline", "extra",
];

/// A LayerThing `look.json` (with or without its `format`), a `render-module/v1` or a
/// `render-module/v2` manifest, as `render-module/v2`.
pub fn upgrade_legacy_module(raw: &str) -> Result<ModuleManifest, SchemaError> {
    let header: Header = serde_json::from_str(raw)?;
    let module = match header.schema.as_deref() {
        Some(MODULE_SCHEMA) => ModuleManifest::from_json(raw)?,
        Some(LEGACY_MODULE_SCHEMA) => module_from_v1(serde_json::from_str(raw)?, header.temporal.is_some()),
        Some(other) => {
            return Err(SchemaError::Invalid(format!(
                "\"{other}\" isn't a module schema this build reads; it reads {MODULE_SCHEMA}, {LEGACY_MODULE_SCHEMA} and LayerThing look.json."
            )))
        }
        None => match header.format.as_deref() {
            None | Some(LOOK_FORMAT) => module_from_look(&Look::from_json(raw)?),
            Some(other) => {
                return Err(SchemaError::Invalid(format!("A \"{other}\" file isn't a look or a render module.")))
            }
        },
    };
    Ok(with_runtime_defaults(module))
}

/// The defaults the runtime's old upgrade wrote into every manifest it returned (see the module notes).
/// Only missing fields are filled; nothing a file says is changed, except old cost words.
fn with_runtime_defaults(mut module: ModuleManifest) -> ModuleManifest {
    for param in &mut module.params {
        param.cost = Some(match param.cost.take() {
            None => ParamCost::Tier(CostTier::Live),
            Some(ParamCost::Tier(CostTier::Other(word))) => legacy_cost(&word),
            Some(cost) => cost,
        });
        param.hidden.get_or_insert(false);
        param.press.get_or_insert_with(|| PressPolicy::new(PressKind::Fixed));
    }
    for target in &mut module.targets {
        if target.backend == Backend::Plugin && target.runtime.is_none() {
            target.runtime = Some("js/v1".to_string());
        }
    }
    for input in module.inputs.iter_mut().flatten() {
        input.required.get_or_insert(false);
        if input.port.as_deref() == Some("surface") {
            input.format.get_or_insert_with(|| SURFACE_FORMAT.to_string());
        }
    }
    for output in module.outputs.iter_mut().flatten() {
        if output.port.as_deref() == Some("surface") {
            output.format.get_or_insert_with(|| SURFACE_FORMAT.to_string());
        }
    }
    for transition in module.transitions.iter_mut().flatten() {
        transition.duration.get_or_insert(0.0);
        transition.interruptible.get_or_insert(true);
    }
    module
}

/// A cost word: a tier, the old names `realtime` (live) and `precompute` (rebake), or a custom word.
fn legacy_cost(word: &str) -> ParamCost {
    match word {
        "realtime" => ParamCost::Tier(CostTier::Live),
        "precompute" => ParamCost::Tier(CostTier::Rebake),
        other => ParamCost::from_word(other),
    }
}

/// [`upgrade_legacy_module`] as pretty JSON (`upgradeLegacyModuleJson` in the WASM hosts), shaped the
/// way the old upgrade wrote it ([`module_wire_value`]): the lists and `null`s hosts rely on are always
/// there.
pub fn upgrade_legacy_module_json(raw: &str) -> Result<String, SchemaError> {
    let module = upgrade_legacy_module(raw)?;
    Ok(serde_json::to_string_pretty(&module_wire_value(&module)).unwrap_or_default())
}

/// What the runtime's old project upgrade said about anything that isn't a project or a board.
pub const UNRECOGNIZED_PROJECT: &str = "Unrecognized project schema; expected render-project/v2 or layerthing.board";

/// The title a board gets as a project when it has none of its own (the old upgrade's).
pub const BOARD_PROJECT_TITLE: &str = "LayerThing Board";

/// A `render-project/v2` project, or a LayerThing `layerthing.board` as one (the runtime's old
/// `upgradeProjectJson`). A canvas document with no `schema` gets `render-document/v2`. Anything else
/// is refused with [`UNRECOGNIZED_PROJECT`]; a board saved by a newer LayerThing is refused as the app
/// refuses it.
///
/// A board becomes a project canvas by canvas, in order:
///
/// | layerthing.board                  | render-project/v2                                                      |
/// |-----------------------------------|------------------------------------------------------------------------|
/// | `title` (else "LayerThing Board") | `title`, and `id` as its slug                                           |
/// | canvas `id`, `name`               | canvas `id`, `title` (the name, else the id)                            |
/// | canvas `look`                     | a `document` (id: the canvas id) with one node `main` running that module, output `main.out` |
/// | canvas `output`                   | `output_profile`                                                       |
/// | canvas `size`, `position`         | the same                                                               |
/// | canvas `dials`, `locked`, `page`, `url`, unknown keys | kept on the canvas as written                      |
/// | `viewport`                        | `viewport`                                                             |
/// | `pages`, `page`, unknown keys     | kept on the project as written                                          |
/// | `format`, `version`               | `legacy_format`; `legacy_version` when it isn't 1                      |
///
/// A canvas with no look (a plain `url` canvas) gets a document with no nodes: there is no module to
/// run, and its `url` stays on the canvas for a host that frames it.
pub fn upgrade_project(raw: &str) -> Result<RenderProject, SchemaError> {
    let value: Value = serde_json::from_str(raw)?;
    let schema = value.get("schema").and_then(Value::as_str);
    let format = value.get("format").and_then(Value::as_str);
    match (schema, format) {
        (Some(RENDER_PROJECT_SCHEMA), _) => {
            let mut project: RenderProject = serde_json::from_value(value)?;
            for canvas in &mut project.canvases {
                if canvas.document.schema.is_empty() {
                    canvas.document.schema = RENDER_DOCUMENT_SCHEMA.to_string();
                }
            }
            Ok(project)
        }
        (None, Some(BOARD_FORMAT)) => Ok(project_from_board(Board::from_value(value)?)),
        _ => Err(SchemaError::Invalid(UNRECOGNIZED_PROJECT.to_string())),
    }
}

/// [`upgrade_project`] as pretty JSON (`upgradeProjectJson` in the WASM hosts), shaped the way the old
/// upgrade wrote it ([`project_wire_value`]).
pub fn upgrade_project_json(raw: &str) -> Result<String, SchemaError> {
    let project = upgrade_project(raw)?;
    Ok(serde_json::to_string_pretty(&project_wire_value(&project)).unwrap_or_default())
}

/// [`upgrade_project`] on a file: a `*.layerthing` board or a project, told apart by what it says, not
/// by its name.
pub fn upgrade_project_file(path: &Path) -> Result<RenderProject, SchemaError> {
    upgrade_project(&decode::read_text(path)?)
}

fn project_from_board(board: Board) -> RenderProject {
    let mut unknown = board.unknown;
    let title = match unknown.remove("title") {
        Some(Value::String(title)) => title,
        Some(other) => {
            // A title that isn't text is kept as written, under its old name.
            unknown.insert("legacy_title".to_string(), other);
            BOARD_PROJECT_TITLE.to_string()
        }
        None => BOARD_PROJECT_TITLE.to_string(),
    };
    unknown.insert("legacy_format".to_string(), Value::from(board.format));
    if board.version != BOARD_VERSION {
        unknown.insert("legacy_version".to_string(), Value::from(board.version));
    }
    if let Some(pages) = board.pages {
        unknown.insert("pages".to_string(), serde_json::to_value(pages).unwrap_or(Value::Null));
    }
    if let Some(page) = board.page {
        unknown.insert("page".to_string(), Value::from(page));
    }
    RenderProject {
        schema: RENDER_PROJECT_SCHEMA.to_string(),
        id: slug(&title),
        title,
        canvases: board.canvases.into_iter().map(project_canvas_from_board).collect(),
        sequence: None,
        viewport: board.viewport.map(|viewport| ProjectViewport {
            center: pair(&viewport.center),
            zoom: viewport.zoom,
            unknown: viewport.unknown,
        }),
        unknown,
    }
}

fn project_canvas_from_board(canvas: CanvasSpec) -> ProjectCanvas {
    let mut unknown = Map::new();
    if let Some(url) = canvas.url {
        unknown.insert("url".to_string(), Value::from(url));
    }
    if let Some(dials) = canvas.dials {
        unknown.insert("dials".to_string(), Value::Object(dials));
    }
    if let Some(locked) = canvas.locked {
        unknown.insert("locked".to_string(), Value::from(locked));
    }
    if let Some(page) = canvas.page {
        unknown.insert("page".to_string(), Value::from(page));
    }
    unknown.extend(canvas.unknown);
    let nodes = match canvas.look {
        Some(look) => vec![DocumentNode {
            id: "main".to_string(),
            module: look.clone(),
            label: Some(look),
            ..DocumentNode::default()
        }],
        None => Vec::new(),
    };
    ProjectCanvas {
        title: canvas.name.unwrap_or_else(|| canvas.id.clone()),
        position: pair(&canvas.position),
        size: pair(&canvas.size),
        output_profile: canvas.output.map(|output| output.as_str().to_string()),
        document: RenderDocument {
            schema: RENDER_DOCUMENT_SCHEMA.to_string(),
            id: canvas.id.clone(),
            nodes,
            output: PortRef::new("main", "out"),
            ..RenderDocument::default()
        },
        id: canvas.id,
        unknown,
    }
}

/// The first two numbers of a board's `[x, y]` list; a missing one is 0.
fn pair(values: &[f64]) -> [f64; 2] {
    [values.first().copied().unwrap_or(0.0), values.get(1).copied().unwrap_or(0.0)]
}

fn module_from_v1(mut module: ModuleManifest, has_temporal: bool) -> ModuleManifest {
    module.schema = MODULE_SCHEMA.to_string();
    if !has_temporal {
        module.temporal = temporal_of(module.transitions.as_deref());
    }
    for input in module.inputs.iter_mut().flatten() {
        let legacy_type = match (&input.kind, input.unknown.get("type")) {
            (None, Some(Value::String(kind))) => Some(kind.clone()),
            _ => None,
        };
        match legacy_type {
            Some(kind) => {
                input.unknown.remove("type");
                shape_input(input, &kind);
            }
            None if input.port.is_none() => input.port = input.kind.as_deref().map(port_for_kind),
            None => {}
        }
    }
    for param in &mut module.params {
        if param.press.is_none() {
            let press = param
                .unknown
                .get("validRange")
                .and_then(Value::as_array)
                .and_then(|range| press_from_sweet(&param.kind, range));
            if let Some(press) = press {
                param.press = Some(press);
                param.unknown.remove("validRange");
            } else if param.kind == ParamType::Seed {
                param.press = Some(PressPolicy::new(PressKind::Rollable));
            }
        }
    }
    // v1 layers keep `params` (a host reads `dials`, then `params`), and `shaderLibs` stays at the top
    // as well as on the targets, as the old upgrade left them.
    if let Some(libs) = module.unknown.get("shaderLibs").and_then(Value::as_array).and_then(|libs| string_list(libs)) {
        for target in &mut module.targets {
            if target.backend == Backend::Webgl2 && target.libs.is_none() {
                target.libs = Some(libs.clone());
            }
        }
    }
    if module.outputs.is_none() {
        module.outputs = Some(vec![surface_output()]);
    }
    module
}

fn module_from_look(look: &Look) -> ModuleManifest {
    let mut extra = Map::new();
    if let Some(sizes) = &look.sizes {
        extra.insert("sizes".to_string(), Value::from(sizes.clone()));
    }
    let mut unknown = Map::new();
    for (key, value) in &look.unknown {
        if MODULE_KEYS.contains(&key.as_str()) {
            extra.insert(key.clone(), value.clone());
        } else {
            unknown.insert(key.clone(), value.clone());
        }
    }
    ModuleManifest {
        schema: MODULE_SCHEMA.to_string(),
        id: slug(&look.name),
        name: look.name.clone(),
        description: look.about.clone(),
        temporal: temporal_of(look.transitions.as_deref()),
        targets: look.outputs.iter().map(target_from_output).collect(),
        inputs: look.inputs.as_ref().map(|inputs| inputs.iter().map(input_from_look).collect()),
        outputs: Some(vec![surface_output()]),
        params: look.dials.iter().map(param_from_dial).collect(),
        presets: KeyedList::default(),
        states: look.states.clone(),
        transitions: look.transitions.clone(),
        layers: look.layers.as_ref().map(|layers| layers.iter().map(layer_from_look).collect()),
        stages: None,
        sizing: None,
        pipeline: None,
        extra: if extra.is_empty() { None } else { Some(extra) },
        unknown,
    }
}

fn target_from_output(output: &LookOutput) -> EngineTarget {
    let backend = match output.kind {
        OutputKind::Metal => Backend::Metal,
        OutputKind::Web => Backend::Web,
        OutputKind::Webgl2 => Backend::Webgl2,
        OutputKind::Webgpu => Backend::Wgsl,
        OutputKind::React => Backend::Other("react".to_string()),
    };
    EngineTarget {
        entry: Some(output.entry.clone()),
        spices: output.spices.clone(),
        unknown: output.unknown.clone(),
        ..EngineTarget::new(backend)
    }
}

fn input_from_look(input: &InputSpec) -> ModuleInput {
    let mut unknown = input.unknown.clone();
    if let Some(options) = &input.options {
        unknown.insert("options".to_string(), Value::from(options.clone()));
    }
    if let Some(min) = input.min {
        unknown.insert("min".to_string(), Value::from(min));
    }
    if let Some(max) = input.max {
        unknown.insert("max".to_string(), Value::from(max));
    }
    let mut module_input = ModuleInput {
        id: input.id.clone(),
        label: input.label.clone(),
        required: input.optional.map(|optional| !optional),
        unknown,
        ..ModuleInput::default()
    };
    shape_input(&mut module_input, input.kind.as_str());
    module_input
}

/// An input read from a v1 `type` or a look `kind`, shaped as the runtime's old upgrade wrote it.
/// Images, masks and text are `rgba8_unorm` surfaces (role `color`, `matte`, `text`) with a slot a host
/// fills; a text slot's placeholder is the old `default`, which stays. Triggers, numbers, bools and
/// choices are signals of kind `trigger`, `scalar`, `toggle` and `choice`. A type neither knows is a
/// data port of that kind. Nothing the input already says is replaced.
pub(crate) fn shape_input(input: &mut ModuleInput, kind: &str) {
    let (port, signal, role, slot) = match kind {
        "image" => ("surface", None, Some("color"), Some(SlotKind::Image)),
        "surface" => ("surface", None, Some("color"), None),
        "mask" => ("surface", None, Some("matte"), Some(SlotKind::Mask)),
        "text" => ("surface", None, Some("text"), Some(SlotKind::Text)),
        "trigger" => ("signal", Some("trigger"), None, None),
        "number" | "scalar" => ("signal", Some("scalar"), None, None),
        "bool" | "toggle" => ("signal", Some("toggle"), None, None),
        "choice" => ("signal", Some("choice"), None, None),
        other => ("data", Some(other), None, None),
    };
    input.port.get_or_insert_with(|| port.to_string());
    input.required.get_or_insert(false);
    if let Some(signal) = signal {
        input.kind.get_or_insert_with(|| signal.to_string());
    }
    if port == "surface" {
        input.format.get_or_insert_with(|| SURFACE_FORMAT.to_string());
        if let Some(role) = role {
            input.role.get_or_insert_with(|| role.to_string());
        }
    }
    if input.slot.is_none() {
        if let Some(slot_kind) = slot {
            let placeholder = match slot_kind {
                SlotKind::Text => input.unknown.get("default").and_then(Value::as_str).map(str::to_string),
                _ => None,
            };
            input.slot = Some(MediaSlotSpec { placeholder, ..MediaSlotSpec::new(slot_kind) });
        }
    }
}

fn param_from_dial(dial: &DialSpec) -> ParamSpec {
    let kind = ParamType::from(dial.kind.as_str());
    let mut unknown = dial.unknown.clone();
    let mut press = None;
    if let Some(sweet) = &dial.sweet {
        press = press_from_sweet(&kind, sweet);
        if press.is_none() {
            unknown.insert("sweet".to_string(), Value::Array(sweet.clone()));
        }
    }
    if press.is_none() && kind == ParamType::Seed {
        press = Some(PressPolicy::new(PressKind::Rollable));
    }
    ParamSpec {
        id: dial.id.clone(),
        label: dial.label.clone(),
        help: dial.help.clone(),
        group: dial.group.clone(),
        kind,
        role: None,
        unit: None,
        cost: dial.cost.as_deref().map(legacy_cost),
        hidden: dial.hidden,
        press,
        min: dial.min,
        max: dial.max,
        step: dial.step,
        options: dial.options.clone(),
        default: dial.default.clone(),
        unknown,
    }
}

fn layer_from_look(layer: &LayerSpec) -> ModuleLayer {
    ModuleLayer {
        id: layer.id.clone(),
        label: layer.label.clone(),
        dials: Some(layer.dials.clone()),
        params: None,
        initial: layer.initial.clone(),
        blend: layer.blend.as_ref().map(|blend| ModuleBlend {
            input: blend.input.clone(),
            stops: blend.stops.iter().map(|stop| stop_from_look(stop)).collect(),
            unknown: blend.unknown.clone(),
        }),
        unknown: layer.unknown.clone(),
    }
}

fn stop_from_look(stop: &[Value]) -> BlendStop {
    if let [at, state] = stop {
        if let (Some(at), Some(state)) = (at.as_f64(), state.as_str()) {
            return BlendStop::At(BlendStopAt { at, state: state.to_string(), unknown: Map::new() });
        }
    }
    BlendStop::Raw(Value::Array(stop.to_vec()))
}

/// A sweet spot (`sweet`, or v1's `validRange`) as a press policy, when it has the shape its type needs.
pub(crate) fn press_from_sweet(kind: &ParamType, sweet: &[Value]) -> Option<PressPolicy> {
    match kind {
        ParamType::Number => match sweet {
            [lo, hi] => Some(PressPolicy::sweet_range(lo.as_f64()?, hi.as_f64()?)),
            _ => None,
        },
        ParamType::Color => string_list(sweet).map(PressPolicy::sweet_palette),
        ParamType::Choice => string_list(sweet).map(PressPolicy::sweet_options),
        _ => None,
    }
}

/// Every item as a string, or `None` when one isn't.
fn string_list(items: &[Value]) -> Option<Vec<String>> {
    items.iter().map(|item| item.as_str().map(str::to_string)).collect()
}

/// The port of an input that names its v2 `kind` but no port: triggers, scalars, toggles and choices
/// are signals, images and masks are surfaces, anything else is data.
fn port_for_kind(kind: &str) -> String {
    match kind {
        "trigger" | "scalar" | "number" | "toggle" | "bool" | "choice" => "signal",
        "image" | "mask" | "surface" => "surface",
        _ => "data",
    }
    .to_string()
}

/// The output a module that declares none gets (`default_color_output` in the old upgrade).
fn surface_output() -> ModuleOutput {
    ModuleOutput {
        id: "out".to_string(),
        label: Some("Output".to_string()),
        port: Some("surface".to_string()),
        format: Some("rgba8_unorm".to_string()),
        role: Some("color".to_string()),
        ..ModuleOutput::default()
    }
}

/// `continuous` when a transition takes time, since animating it needs a clock; otherwise `clockless`.
/// (v1 pop, whose one timed transition runs on load, came out `continuous`; riso-print, with none,
/// `clockless`; the poster look, whose taps jump, matches its `clockless` port.)
pub(crate) fn temporal_of(transitions: Option<&[TransitionSpec]>) -> Temporal {
    let timed = transitions.unwrap_or(&[]).iter().any(|transition| transition.duration.is_some_and(|seconds| seconds > 0.0));
    if timed {
        Temporal::Continuous
    } else {
        Temporal::Clockless
    }
}
