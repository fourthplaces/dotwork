//! The one error every codec returns, and the edge rules the LayerThing files share.
//!
//! Decoding itself is serde: typed structs with `#[serde(flatten)] unknown` maps. What lives here is
//! the part serde can't say in an attribute: a hand-written `look.json`, board or `graph.json` may
//! leave out `format` and `version`, or write them as `null`, and they read as the current ones
//! (`LookFile.withHeader` in Board.swift).

use std::fmt;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde_json::Value;

/// Why a file couldn't be read or a value couldn't be converted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaError {
    /// The text isn't JSON, or a value doesn't have the shape its format needs. The message is serde's,
    /// with a missing key written the way LayerThing writes it (`missing "name"`).
    Decode(String),
    /// A board saved by a newer build; `version` is written as LayerThing writes numbers.
    NewerBoard { version: String },
    /// A file that couldn't be read from disk.
    Io(String),
    /// A value that the format can hold but this conversion can't use.
    Invalid(String),
}

impl fmt::Display for SchemaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SchemaError::Decode(message) | SchemaError::Io(message) | SchemaError::Invalid(message) => {
                f.write_str(message)
            }
            SchemaError::NewerBoard { version } => write!(
                f,
                "This board was saved by a newer LayerThing (board version {version}). This build reads version {}.",
                crate::board::BOARD_VERSION
            ),
        }
    }
}

impl std::error::Error for SchemaError {}

impl From<serde_json::Error> for SchemaError {
    fn from(error: serde_json::Error) -> Self {
        let text = error.to_string();
        // serde says "missing field `name`"; LayerThing says `missing "name"`.
        if let Some(rest) = text.strip_prefix("missing field `") {
            if let Some((key, tail)) = rest.split_once('`') {
                return SchemaError::Decode(format!("missing \"{key}\"{tail}"));
            }
        }
        SchemaError::Decode(text)
    }
}

/// The version every LayerThing format starts at, and what a file that leaves it out means.
pub(crate) fn first_version() -> i64 {
    1
}

pub(crate) fn parse(text: &str) -> Result<Value, SchemaError> {
    Ok(serde_json::from_str(text)?)
}

pub(crate) fn typed<T: DeserializeOwned>(value: Value) -> Result<T, SchemaError> {
    Ok(serde_json::from_value(value)?)
}

pub(crate) fn read_text(path: &Path) -> Result<String, SchemaError> {
    std::fs::read_to_string(path).map_err(|error| SchemaError::Io(format!("{}: {error}", path.display())))
}

/// Fills in `format` and `version` when an object leaves them out or writes `null`.
pub(crate) fn with_header(value: &mut Value, format: &str) {
    if let Value::Object(fields) = value {
        if fields.get("format").map_or(true, Value::is_null) {
            fields.insert("format".to_string(), Value::from(format));
        }
        if fields.get("version").map_or(true, Value::is_null) {
            fields.insert("version".to_string(), Value::from(first_version()));
        }
    }
}
