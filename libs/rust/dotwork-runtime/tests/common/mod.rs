//! Shared by the integration tests: fixture paths relative to this crate, and a JSON comparison that
//! treats `3` and `3.0` as the same number.

#![allow(dead_code)]

use std::path::PathBuf;

use serde_json::Value;

/// The repository root: this crate is libs/rust/dotwork-schema.
pub fn repo() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

pub fn examples() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/workspace"))
}

pub fn modules_dir() -> PathBuf {
    repo().join("libs/render-host/assets/modules")
}

pub fn read(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

pub fn read_value(path: &std::path::Path) -> Value {
    serde_json::from_str(&read(path)).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The example look folders (each holds a look.json), sorted.
pub fn example_looks() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(examples())
        .expect("examples folder")
        .filter_map(Result::ok)
        .filter(|entry| entry.path().join("look.json").is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Every `*.dotwork-board` board under the workspace fixture, at any depth up to one folder down.
pub fn example_boards() -> Vec<PathBuf> {
    let mut boards = Vec::new();
    let mut folders = vec![examples()];
    folders.extend(example_looks().iter().map(|name| examples().join(name)));
    for folder in folders {
        for entry in std::fs::read_dir(&folder).expect("folder").filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("dotwork-board") {
                boards.push(path);
            }
        }
    }
    boards.sort();
    boards
}

/// Every module.json under libs/render-host/assets/modules, sorted by folder.
pub fn module_files() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(modules_dir())
        .expect("modules folder")
        .filter_map(Result::ok)
        .map(|entry| entry.path().join("module.json"))
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    files
}

/// Equal as JSON, where an integer and a decimal with the same value are the same number (a typed
/// `f64` field writes `3` back as `3.0`). Integers on both sides must match exactly.
pub fn same_json(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            if (x.is_f64() || y.is_f64()) && !(x.is_f64() && y.is_f64()) {
                x.as_f64() == y.as_f64()
            } else {
                x == y
            }
        }
        (Value::Array(xs), Value::Array(ys)) => xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| same_json(x, y)),
        (Value::Object(xs), Value::Object(ys)) => {
            xs.len() == ys.len() && xs.iter().all(|(key, x)| ys.get(key).is_some_and(|y| same_json(x, y)))
        }
        _ => a == b,
    }
}

#[track_caller]
pub fn assert_same_json(a: &Value, b: &Value) {
    assert!(same_json(a, b), "JSON differs:\n{}\n---\n{}", pretty(a), pretty(b));
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

pub fn load_board(path: &std::path::Path) -> Result<dotwork_runtime::schema::Board, dotwork_runtime::schema::SchemaError> {
    let text = std::fs::read_to_string(path).map_err(|e| dotwork_runtime::schema::SchemaError::Io(e.to_string()))?;
    dotwork_runtime::schema::Board::from_json(&text)
}

pub fn load_look(folder: &std::path::Path) -> Result<dotwork_runtime::schema::Look, dotwork_runtime::schema::SchemaError> {
    let text = std::fs::read_to_string(folder.join(dotwork_runtime::schema::LOOK_FILE))
        .map_err(|e| dotwork_runtime::schema::SchemaError::Io(e.to_string()))?;
    dotwork_runtime::schema::Look::from_json(&text)
}

pub fn load_graph(folder: &std::path::Path) -> Result<Option<dotwork_runtime::schema::GraphSpec>, dotwork_runtime::schema::SchemaError> {
    let path = folder.join(dotwork_runtime::schema::GRAPH_FILE);
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path).map_err(|e| dotwork_runtime::schema::SchemaError::Io(e.to_string()))?;
    dotwork_runtime::schema::GraphSpec::from_json(&text).map(Some)
}

pub fn load_skin(folder: &std::path::Path) -> Result<dotwork_runtime::schema::skin::Skin, dotwork_runtime::schema::SchemaError> {
    let text = std::fs::read_to_string(folder.join(dotwork_runtime::schema::skin::SKIN_FILE))
        .map_err(|e| dotwork_runtime::schema::SchemaError::Io(e.to_string()))?;
    dotwork_runtime::schema::skin::Skin::from_json(&text)
}

pub fn load_upgrade_project(path: &std::path::Path) -> Result<dotwork_runtime::schema::RenderProject, dotwork_runtime::schema::SchemaError> {
    let text = std::fs::read_to_string(path).map_err(|e| dotwork_runtime::schema::SchemaError::Io(e.to_string()))?;
    dotwork_runtime::schema::upgrade_project(&text)
}
