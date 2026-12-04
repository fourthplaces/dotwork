//! The parts of a LayerThing `look.json` the Metal assembler reads: the dials, in order, and the
//! outputs. Everything else in the file is ignored here; `dotwork-schema` owns the full format.

use serde_json::Value;

use crate::error::ShaderError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialView {
    pub id: String,
    /// The dial's `type` (`number`, `bool`, `color`, `choice`, `seed`). Every dial is one float4,
    /// whatever its type.
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputView {
    /// `metal`, `web`, ...
    pub kind: String,
    /// The entry file, relative to the look folder.
    pub entry: String,
    /// Spice names, in order, as listed.
    pub spices: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookView {
    pub name: Option<String>,
    pub dials: Vec<DialView>,
    pub outputs: Vec<OutputView>,
}

impl LookView {
    /// Reads the view from a parsed `look.json`. A missing `dials` or `outputs` list is empty; a dial
    /// or output without its required string fields is an error.
    pub fn from_json(look: &Value) -> Result<LookView, ShaderError> {
        let object = look.as_object().ok_or_else(|| ShaderError::Input("look.json isn't an object.".into()))?;
        let name = object.get("name").and_then(Value::as_str).map(str::to_string);

        let mut dials = Vec::new();
        for (index, dial) in list(object.get("dials"), "dials")?.iter().enumerate() {
            let id = string_field(dial, "id", &format!("dials[{index}]"))?;
            let kind = dial.get("type").and_then(Value::as_str).unwrap_or("number").to_string();
            dials.push(DialView { id, kind });
        }

        let mut outputs = Vec::new();
        for (index, output) in list(object.get("outputs"), "outputs")?.iter().enumerate() {
            let place = format!("outputs[{index}]");
            let kind = string_field(output, "kind", &place)?;
            let entry = string_field(output, "entry", &place)?;
            let mut spices = Vec::new();
            for spice in list(output.get("spices"), &format!("{place}.spices"))? {
                let spice = spice
                    .as_str()
                    .ok_or_else(|| ShaderError::Input(format!("{place}.spices holds something that isn't a name.")))?;
                spices.push(spice.to_string());
            }
            outputs.push(OutputView { kind, entry, spices });
        }
        Ok(LookView { name, dials, outputs })
    }

    /// The view of a typed look (`dotwork_schema::Look::load`), the same as [`LookView::from_json`]
    /// gives for its file.
    pub fn from_look(look: &dotwork_schema::Look) -> LookView {
        let dials =
            look.dials.iter().map(|dial| DialView { id: dial.id.clone(), kind: dial.kind.as_str().to_string() }).collect();
        let outputs = look
            .outputs
            .iter()
            .map(|output| OutputView {
                kind: output.kind.as_str().to_string(),
                entry: output.entry.clone(),
                spices: output.spices.clone().unwrap_or_default(),
            })
            .collect();
        LookView { name: Some(look.name.clone()), dials, outputs }
    }

    /// The first output of this kind.
    pub fn output(&self, kind: &str) -> Option<&OutputView> {
        self.outputs.iter().find(|output| output.kind == kind)
    }
}

/// A list field: missing or `null` is empty, anything else that isn't a list is an error.
pub(crate) fn list<'a>(value: Option<&'a Value>, place: &str) -> Result<&'a [Value], ShaderError> {
    match value {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(items)) => Ok(items.as_slice()),
        Some(_) => Err(ShaderError::Input(format!("\"{place}\" isn't a list."))),
    }
}

pub(crate) fn string_field(value: &Value, key: &str, place: &str) -> Result<String, ShaderError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| ShaderError::Input(format!("{place} has no \"{key}\".")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_dials_and_outputs_in_order() {
        let look = json!({
            "name": "Specks",
            "outputs": [{ "kind": "metal", "entry": "outputs/metal/look.metal", "spices": ["hash"] }],
            "dials": [{ "id": "paper", "type": "color" }, { "id": "cells", "type": "number" }]
        });
        let view = LookView::from_json(&look).unwrap();
        assert_eq!(view.dials.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["paper", "cells"]);
        assert_eq!(view.output("metal").unwrap().spices, ["hash"]);
        assert!(view.output("web").is_none());
    }

    #[test]
    fn a_dial_without_an_id_is_an_error() {
        let look = json!({ "dials": [{ "type": "number" }] });
        assert_eq!(LookView::from_json(&look).unwrap_err().to_string(), "dials[0] has no \"id\".");
    }
}
