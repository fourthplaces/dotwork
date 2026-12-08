//! The parts of a render module manifest (`render-module/v2`, and the `render-module/v1` starters)
//! the WGSL compiler reads: params in order (they make the `Params` uniform), inputs (image and
//! mask inputs make texture slots) and targets (the WGSL entry and its libs).
//!
//! [`ModuleView::from_manifest`] reads dotwork-schema's typed [`ModuleManifest`] (what
//! `upgrade_legacy_module` returns for v1 and v2 alike); [`ModuleView::from_json`] reads the raw file.
//! Both give the same view of the same module.

use dotwork_runtime::schema::ModuleManifest;
use serde_json::Value;

use crate::shader::error::ShaderError;
use crate::shader::wgsl_layout::HostLayout;

fn list<'a>(value: Option<&'a Value>, key: &str) -> Result<&'a [Value], ShaderError> {
    match value {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(items)) => Ok(items.as_slice()),
        Some(_) => Err(ShaderError::Input(format!("\"{key}\" must be an array."))),
    }
}

fn string_field(value: &Value, key: &str, place: &str) -> Result<String, ShaderError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| ShaderError::Input(format!("{place} has no \"{key}\".")))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamView {
    pub id: String,
    /// The param's `type`: `number`, `bool`, `color`, `choice`, `seed`, `vec2`, `vec3`, `camera3d`.
    pub kind: String,
    /// Hidden params still take their place in `Params`: states and drivers set them.
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputView {
    pub id: String,
    /// `kind` (v2) or `type` (v1): `image`, `mask`, `trigger`, `number`, `text`, ...
    pub kind: Option<String>,
    pub port: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetView {
    pub backend: String,
    pub entry: Option<String>,
    pub libs: Vec<String>,
    pub spices: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleView {
    pub id: Option<String>,
    pub schema: Option<String>,
    pub params: Vec<ParamView>,
    pub inputs: Vec<InputView>,
    pub targets: Vec<TargetView>,
}

impl ModuleView {
    pub fn from_json(manifest: &Value) -> Result<ModuleView, ShaderError> {
        let object =
            manifest.as_object().ok_or_else(|| ShaderError::Input("The module manifest isn't an object.".into()))?;
        let text = |key: &str| object.get(key).and_then(Value::as_str).map(str::to_string);

        let mut params = Vec::new();
        for (index, param) in list(object.get("params"), "params")?.iter().enumerate() {
            let place = format!("params[{index}]");
            let id = string_field(param, "id", &place)?;
            let kind = param
                .get("type")
                .or_else(|| param.get("kind"))
                .and_then(Value::as_str)
                .ok_or_else(|| ShaderError::Input(format!("{place} (\"{id}\") has no \"type\".")))?
                .to_string();
            let hidden = param.get("hidden").and_then(Value::as_bool).unwrap_or(false);
            params.push(ParamView { id, kind, hidden });
        }

        let mut inputs = Vec::new();
        for (index, input) in list(object.get("inputs"), "inputs")?.iter().enumerate() {
            let id = string_field(input, "id", &format!("inputs[{index}]"))?;
            let kind = input.get("kind").or_else(|| input.get("type")).and_then(Value::as_str).map(str::to_string);
            let port = input.get("port").and_then(Value::as_str).map(str::to_string);
            inputs.push(InputView { id, kind, port });
        }

        let mut targets = Vec::new();
        for (index, target) in list(object.get("targets"), "targets")?.iter().enumerate() {
            let place = format!("targets[{index}]");
            let backend = string_field(target, "backend", &place)?;
            let entry = target.get("entry").and_then(Value::as_str).map(str::to_string);
            let libs = names(target.get("libs"), &format!("{place}.libs"))?;
            let spices = names(target.get("spices"), &format!("{place}.spices"))?;
            targets.push(TargetView { backend, entry, libs, spices });
        }

        Ok(ModuleView { id: text("id"), schema: text("schema"), params, inputs, targets })
    }

    /// The view of a typed manifest. An input's kind is its `kind`; else the `type` a v1 file wrote
    /// (kept among the input's unknown keys); else, for a surface the upgrade gave a media `slot`
    /// (a v1 `image` or `mask` input), the slot's kind.
    pub fn from_manifest(manifest: &ModuleManifest) -> ModuleView {
        let params = manifest
            .params
            .iter()
            .map(|param| ParamView {
                id: param.id.clone(),
                kind: param.kind.as_str().to_string(),
                hidden: param.hidden.unwrap_or(false),
            })
            .collect();
        let inputs = manifest
            .inputs
            .iter()
            .flatten()
            .map(|input| InputView {
                id: input.id.clone(),
                kind: input
                    .kind
                    .clone()
                    .or_else(|| input.unknown.get("type").and_then(Value::as_str).map(str::to_string))
                    .or_else(|| input.slot.as_ref().map(|slot| slot.kind.as_str().to_string())),
                port: input.port.clone(),
            })
            .collect();
        let targets = manifest
            .targets
            .iter()
            .map(|target| TargetView {
                backend: target.backend.as_str().to_string(),
                entry: target.entry.clone(),
                libs: target.libs.clone().unwrap_or_default(),
                spices: target.spices.clone().unwrap_or_default(),
            })
            .collect();
        ModuleView {
            id: Some(manifest.id.clone()),
            schema: Some(manifest.schema.clone()),
            params,
            inputs,
            targets,
        }
    }

    /// The first `wgsl` target.
    pub fn wgsl_target(&self) -> Option<&TargetView> {
        self.targets.iter().find(|target| target.backend == "wgsl")
    }

    /// The uniforms and texture slots the host binds for this module.
    pub fn host_layout(&self) -> Result<HostLayout, ShaderError> {
        HostLayout::from_module(self)
    }
}

fn names(value: Option<&Value>, place: &str) -> Result<Vec<String>, ShaderError> {
    list(value, place)?
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_string)
                .ok_or_else(|| ShaderError::Input(format!("{place} holds something that isn't a name.")))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_v2_and_v1_inputs() {
        let manifest = json!({
            "schema": "render-module/v2",
            "id": "m",
            "targets": [{ "backend": "wgsl", "entry": "shader.wgsl", "libs": ["lt::hash"] }],
            "inputs": [{ "id": "source", "kind": "image" }, { "id": "old", "type": "mask" }, { "id": "tap" }],
            "params": [{ "id": "a", "type": "number" }, { "id": "b", "type": "color", "hidden": true }]
        });
        let view = ModuleView::from_json(&manifest).unwrap();
        assert_eq!(view.inputs[0].kind.as_deref(), Some("image"));
        assert_eq!(view.inputs[1].kind.as_deref(), Some("mask"));
        assert_eq!(view.inputs[2].kind, None);
        assert!(view.params[1].hidden);
        assert_eq!(view.wgsl_target().unwrap().libs, ["lt::hash"]);
    }

    #[test]
    fn a_param_without_a_type_is_an_error() {
        let manifest = json!({ "params": [{ "id": "a" }] });
        assert_eq!(ModuleView::from_json(&manifest).unwrap_err().to_string(), "params[0] (\"a\") has no \"type\".");
    }
}
