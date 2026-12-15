//! Single-source typed `serde` schemas for Brushwork `BookDocument` JSON decoding and validation.
//!
//! Both [`super::loader`] (runtime book loading) and [`super::looks::native_gaps`] (closed-world
//! native capability checking) deserialize through these structs so decoder keys and validator
//! allowlists can **never** drift apart. Any key outside the declared struct fields lands in
//! `extra` and is reported as a structured [`super::NativeGap`].

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value};

/// Returns all non-null unknown keys captured by `#[serde(flatten)] extra`.
pub(super) fn unknown_non_null_keys(extra: &BTreeMap<String, Value>) -> impl Iterator<Item = &str> {
    extra
        .iter()
        .filter(|(_, v)| !v.is_null())
        .map(|(k, _)| k.as_str())
}

/// Deserializes a JSON object map into a typed schema struct.
pub(super) fn from_map<T: for<'de> Deserialize<'de>>(map: &Map<String, Value>) -> Option<T> {
    serde_json::from_value(Value::Object(map.clone())).ok()
}

/// Canonical root `BookDocument` JSON schema shared by `loader.rs` and `looks.rs`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawBook {
    pub name: Option<Value>,
    pub title: Option<Value>,
    pub id: Option<Value>,
    pub version: Option<Value>,
    pub format: Option<Value>,
    pub description: Option<Value>,
    pub author: Option<Value>,
    pub palette: Option<Value>,
    pub ground: Option<Value>,
    pub bg: Option<Value>,
    pub transparent: Option<Value>,
    pub look: Option<Value>,
    pub style: Option<Value>,
    pub interface: Option<Value>,
    pub role_defaults: Option<Value>,
    pub token_bindings: Option<Value>,
    pub paintings: Option<Value>,
    pub entities: Option<Value>,
    pub scenes: Option<Value>,
    pub backplates: Option<Value>,
    pub changes: Option<Value>,
    pub change: Option<Value>,
    pub layered_manifest: Option<Value>,
    pub cast: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Canonical `BookScene` JSON schema shared by `loader.rs` and `looks.rs`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawScene {
    pub name: Option<Value>,
    pub id: Option<Value>,
    pub label: Option<Value>,
    pub ground: Option<Value>,
    pub bg: Option<Value>,
    pub holds: Option<Value>,
    pub change: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Canonical `BookHold` JSON schema shared by `loader.rs` and `looks.rs`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawHold {
    pub of: Option<Value>,
    #[serde(rename = "as")]
    pub as_form: Option<Value>,
    pub at: Option<Value>,
    pub size: Option<Value>,
    pub depth: Option<Value>,
    pub order: Option<Value>,
    pub alpha: Option<Value>,
    pub visible: Option<Value>,
    pub dots: Option<Value>,
    pub brush: Option<Value>,
    pub palette: Option<Value>,
    pub turn: Option<Value>,
    pub effects: Option<Value>,
    pub follows: Option<Value>,
    pub children: Option<Value>,
    pub transition: Option<Value>,
    pub id: Option<Value>,
    pub name: Option<Value>,
    pub label: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Canonical `BookEntity` JSON schema shared by `loader.rs`, `fields.rs`, and `looks.rs`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawEntity {
    pub forms: Option<Value>,
    pub brush: Option<Value>,
    pub dots: Option<Value>,
    pub palette: Option<Value>,
    pub flows: Option<Value>,
    pub material: Option<Value>,
    pub solid: Option<Value>,
    pub pin_bottom: Option<Value>,
    pub transition: Option<Value>,
    pub id: Option<Value>,
    pub name: Option<Value>,
    pub label: Option<Value>,
    pub kind: Option<Value>,
    pub say: Option<Value>,
    pub role: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Canonical `BookForm` JSON schema shared by `loader.rs`, `fields.rs`, and `looks.rs`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawForm {
    pub painting: Option<Value>,
    pub thread: Option<Value>,
    pub swing: Option<Value>,
    pub runs: Option<Value>,
    pub arrows: Option<Value>,
    pub flows: Option<Value>,
    pub palette: Option<Value>,
    pub material: Option<Value>,
    pub solid: Option<Value>,
    pub pin_bottom: Option<Value>,
    pub name: Option<Value>,
    pub label: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Canonical `form.runs` JSON schema shared by `loader.rs` and `looks.rs`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawRuns {
    pub by: Option<Value>,
    pub speed: Option<Value>,
    pub round: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Canonical `form.swing[]` JSON schema shared by `bones.rs` and `looks.rs`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawSwing {
    pub part: Option<Value>,
    pub about: Option<Value>,
    pub angle: Option<Value>,
    pub duration: Option<Value>,
    pub phase: Option<Value>,
    pub lag: Option<Value>,
    pub hinge: Option<Value>,
    pub set: Option<Value>,
    pub power: Option<Value>,
    pub joints: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Canonical `form.thread` JSON schema shared by `fields.rs` and `looks.rs`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawThread {
    pub speed: Option<Value>,
    pub shimmer: Option<Value>,
    pub width: Option<Value>,
    pub sparks: Option<Value>,
    pub color: Option<Value>,
    pub colour: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Canonical `form.arrows[]` JSON schema shared by `path.rs`, `stream.rs`, and `looks.rs`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawArrow {
    pub path: Option<Value>,
    pub speed: Option<Value>,
    pub reach: Option<Value>,
    pub returns: Option<Value>,
    pub swirl: Option<Value>,
    pub size: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Canonical `form.arrows[].swirl` JSON schema shared by `stream.rs` and `looks.rs`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RawSwirl {
    pub at: Option<Value>,
    pub size: Option<Value>,
    pub turns: Option<Value>,
    pub inward: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
