//! The upgrade's JSON as the runtime's old upgrade put it on the wire.
//!
//! The typed codecs ([`ModuleManifest`], [`RenderProject`]) write a file back exactly as it was read:
//! a key the file left out stays out. The old upgrade (`upgradeLegacyModuleJson` and
//! `upgradeProjectJson` in libs/render-host/wasm/pkg-studio) instead always wrote some keys, as an empty
//! list or `null`, and hosts rely on that (`module.layers.find(...)`). These functions shape only the
//! upgrade's output that way; they are not used when a file is saved.
//!
//! Every key added here is one the old upgrade's own output shows being added to a file that left it
//! out (tests/golden/upgrade/*.json, tests/golden/project/examples.json). Nothing else is guessed: a
//! key no golden shows filled stays as the file had it. Keys the file has are never changed.

use serde_json::{Map, Value};

use crate::schema::document::RenderProject;
use crate::schema::module::ModuleManifest;

/// The manifest as the old upgrade wrote it:
///
/// | where | always written |
/// |---|---|
/// | top level | `inputs`, `outputs`, `states`, `transitions`, `layers`, `stages` (empty lists); `pipeline`, `sizing` (`null`) |
/// | a `metal` target | `spices` (empty list) |
/// | a `plugin` target | `entry` (`null`) |
/// | an input | `default` (`null`); on a `surface` port also `role` and `slot` (`null`) |
/// | an input's or output's `slot` | `placeholder` (`null`) |
/// | an output | `slot` (`null`) |
/// | a param | `help`, `group`, `role`, `unit` (`null`) |
/// | a transition | `when`, `curve` (`null`) |
/// | a layer | `dials` (empty list); `initial`, `blend`, `z_depth` (`null`) |
///
/// `cost`, `hidden`, `press`, `required`, `format`, `duration` and `interruptible` are filled by the
/// upgrade itself, on the typed manifest.
pub fn module_wire_value(module: &ModuleManifest) -> Value {
    let mut value = serde_json::to_value(module).unwrap_or(Value::Null);
    let Value::Object(top) = &mut value else { return value };
    for key in ["inputs", "outputs", "states", "transitions", "layers", "stages"] {
        list_if_missing(top, key);
    }
    for key in ["pipeline", "sizing"] {
        null_if_missing(top, key);
    }
    for target in objects(top, "targets") {
        match target.get("backend").and_then(Value::as_str) {
            Some("metal") => list_if_missing(target, "spices"),
            Some("plugin") => null_if_missing(target, "entry"),
            _ => {}
        }
    }
    for input in objects(top, "inputs") {
        null_if_missing(input, "default");
        if input.get("port").and_then(Value::as_str) == Some("surface") {
            null_if_missing(input, "role");
            null_if_missing(input, "slot");
        }
        slot_placeholder(input);
    }
    for output in objects(top, "outputs") {
        null_if_missing(output, "slot");
        slot_placeholder(output);
    }
    for param in objects(top, "params") {
        for key in ["help", "group", "role", "unit"] {
            null_if_missing(param, key);
        }
    }
    for transition in objects(top, "transitions") {
        null_if_missing(transition, "when");
        null_if_missing(transition, "curve");
    }
    for layer in objects(top, "layers") {
        list_if_missing(layer, "dials");
        for key in ["initial", "blend", "z_depth"] {
            null_if_missing(layer, key);
        }
    }
    value
}

/// The project as the old upgrade wrote it: every document node has `preset` (`null` when it names
/// none). A document's `edges`, `interface`, `scenes`, `cues` and `drivers` are always written by the
/// typed codec already.
pub fn project_wire_value(project: &RenderProject) -> Value {
    let mut value = serde_json::to_value(project).unwrap_or(Value::Null);
    let Value::Object(top) = &mut value else { return value };
    for canvas in objects(top, "canvases") {
        if let Some(Value::Object(document)) = canvas.get_mut("document") {
            for node in objects(document, "nodes") {
                null_if_missing(node, "preset");
            }
        }
    }
    value
}

/// The objects in the list under `key`.
fn objects<'a>(parent: &'a mut Map<String, Value>, key: &str) -> impl Iterator<Item = &'a mut Map<String, Value>> {
    parent
        .get_mut(key)
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object_mut)
}

fn null_if_missing(object: &mut Map<String, Value>, key: &str) {
    object.entry(key.to_string()).or_insert(Value::Null);
}

fn list_if_missing(object: &mut Map<String, Value>, key: &str) {
    object.entry(key.to_string()).or_insert_with(|| Value::Array(Vec::new()));
}

fn slot_placeholder(port: &mut Map<String, Value>) {
    if let Some(Value::Object(slot)) = port.get_mut("slot") {
        null_if_missing(slot, "placeholder");
    }
}
