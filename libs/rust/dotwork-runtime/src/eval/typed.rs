//! Reading dotwork-schema's typed file model into the evaluator's runtime structs.
//!
//! dotwork-schema (Crate 1) decodes every file at the edge into typed serde structs; the evaluator
//! runs on its own runtime structs, read once from `serde_json::Value`. These adapters join the two
//! the one way that can't drift: the typed value is serialized back to its wire `Value`
//! (`serde_json::to_value`, unknown keys included) and read by the same `from_value` the raw path
//! uses, so a document, manifest, bundle or sequence evaluates the same whether it arrives as text,
//! as a `Value` or as a schema type.
//!
//! The schema keeps some numbers as `f64` (a param's `min`, a sweet range's ends, a driver's
//! ranges), which serde writes as floats (`6.0`) where the file had integers (`6`). The wire form
//! writes whole numbers back as integers, as the raw text, Swift's and JavaScript's encoders and
//! [`from_f64`] write them, so the typed and raw paths hand hosts the same JSON (a public
//! interface's `sweet: [6, 14]`). The evaluator reads `6` and `6.0` as the same `f64` either way.

use crate::schema;
use serde_json::Value;

use crate::eval::plan::{ModuleSet, RenderDocument};
use crate::eval::spec::{Look, SpecError};
#[cfg(feature = "legacy-codecs")]
use crate::eval::timeline::SequenceItem;
use crate::eval::value::from_f64;

/// A typed value's wire form, whole floats written as integers, or why it has none.
fn wire(value: Result<Value, serde_json::Error>, what: &str) -> Result<Value, SpecError> {
    let mut value = value.map_err(|e| SpecError::new(format!("{what} could not be written as JSON: {e}")))?;
    whole_floats_as_integers(&mut value);
    Ok(value)
}

/// Every float with no fraction within ±2^53 becomes the integer it is; other numbers stay as they
/// are.
fn whole_floats_as_integers(value: &mut Value) {
    let whole = match value {
        Value::Number(n) if n.is_f64() => n.as_f64().map(from_f64),
        Value::Array(items) => {
            items.iter_mut().for_each(whole_floats_as_integers);
            None
        }
        Value::Object(map) => {
            map.values_mut().for_each(whole_floats_as_integers);
            None
        }
        _ => None,
    };
    if let Some(whole) = whole {
        *value = whole;
    }
}

impl RenderDocument {
    /// A typed `render-document/v2`.
    pub fn from_schema(document: &schema::RenderDocument) -> Result<Self, SpecError> {
        Self::from_value(&wire(serde_json::to_value(document), "the render document")?)
    }

    /// A typed studio document: its published document, revision and locked params.
    pub fn from_studio(document: &schema::StudioDocument) -> Result<Self, SpecError> {
        Self::from_value(&wire(serde_json::to_value(document), "the studio document")?)
    }
}

impl Look {
    /// A typed `render-module/v2` manifest.
    pub fn from_module(manifest: &schema::ModuleManifest) -> Result<Self, SpecError> {
        Self::from_value(&wire(serde_json::to_value(manifest), "the module manifest")?)
    }

    /// A typed Dotwork `look.json`.
    #[cfg(feature = "legacy-codecs")]
    pub fn from_schema(look: &schema::Look) -> Result<Self, SpecError> {
        Self::from_value(&wire(serde_json::to_value(look), "the look")?)
    }
}

impl ModuleSet {
    /// Add a typed manifest under its id, which is returned. Re-adding an id replaces the module
    /// (see [`ModuleSet::insert`] for how running nodes notice).
    pub fn insert_module(&mut self, manifest: &schema::ModuleManifest) -> Result<String, SpecError> {
        let look = Look::from_module(manifest)?;
        self.insert(manifest.id.clone(), look);
        Ok(manifest.id.clone())
    }

    /// Every module of a published `render-bundle/v2`, by the id the bundle keys it under.
    pub fn from_bundle(bundle: &schema::PublishedBundle) -> Result<Self, SpecError> {
        Self::from_modules(&bundle.modules)
    }

    /// Every module of a `.dotwork` skin, by the id the skin keys it under.
    pub fn from_skin(skin: &schema::Skin) -> Result<Self, SpecError> {
        Self::from_modules(&skin.modules)
    }

    fn from_modules<'a>(
        modules: impl IntoIterator<Item = (&'a String, &'a schema::ModuleManifest)>,
    ) -> Result<Self, SpecError> {
        let mut set = Self::new();
        for (id, manifest) in modules {
            let look = Look::from_module(manifest).map_err(|e| SpecError::new(format!("module {id}: {}", e.message)))?;
            set.insert(id.clone(), look);
        }
        Ok(set)
    }
}

#[cfg(feature = "legacy-codecs")]
impl SequenceItem {
    /// A typed project sequence item.
    pub fn from_schema(item: &schema::SequenceItem) -> Result<Self, SpecError> {
        Self::from_value(&wire(serde_json::to_value(item), "the sequence item")?)
    }

    /// Every item of a typed project sequence.
    pub fn list_from_schema(sequence: &schema::ProjectSequence) -> Result<Vec<Self>, SpecError> {
        sequence.items.iter().map(Self::from_schema).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn whole_floats_are_written_as_integers_at_any_depth() {
        let mut v = json!({"min": 6.0, "ends": [0.0, 14.0, 0.15], "deep": {"x": -3.0, "big": 1e300, "n": 7, "s": "6.0"}});
        whole_floats_as_integers(&mut v);
        assert_eq!(v, json!({"min": 6, "ends": [0, 14, 0.15], "deep": {"x": -3, "big": 1e300, "n": 7, "s": "6.0"}}));
        assert_eq!(v["min"].to_string(), "6");
        assert!(v["deep"]["big"].is_f64(), "beyond 2^53 stays a float");
    }
}
