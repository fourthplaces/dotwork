//! `*.layerthing` boards: which canvases, at what size and place, on which pages (`Board.swift`).
//!
//! [`format_board_json`] writes a board exactly as the macOS app does (`LookFile.encodeBoard`), so a
//! board saved by either one diffs cleanly against the other.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::decode::{self, SchemaError};
use crate::json::{self, ELEMENT};
use crate::look::OutputKind;

pub const BOARD_FORMAT: &str = "layerthing.board";
pub const BOARD_EXTENSION: &str = "layerthing";
/// Prefix on `CanvasSpec.look` naming a look embedded inside a ZIP `.layerthing` archive (`skins/<id>/`).
pub const BUNDLE_LOOK_PREFIX: &str = "bundle:";
/// The newest board version this build reads and writes.
pub const BOARD_VERSION: i64 = 1;

fn board_format() -> String {
    BOARD_FORMAT.to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Board {
    #[serde(default = "board_format")]
    pub format: String,
    #[serde(default = "decode::first_version")]
    pub version: i64,
    pub canvases: Vec<CanvasSpec>,
    /// The view of a board with no `pages`. With pages, each page keeps its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport: Option<Viewport>,
    /// Named groups of canvases; one shows at a time. `None` means one page that holds every canvas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<Vec<PageSpec>>,
    /// The id of the page that was showing. `None` means the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Board {
    pub fn new(canvases: Vec<CanvasSpec>, viewport: Option<Viewport>) -> Board {
        Board {
            format: board_format(),
            version: BOARD_VERSION,
            canvases,
            viewport,
            pages: None,
            page: None,
            unknown: Map::new(),
        }
    }

    /// `LookFile.decodeBoard`: refuses a board saved by a newer build before reading anything else from it.
    pub fn from_json(text: &str) -> Result<Board, SchemaError> {
        Board::from_value(decode::parse(text)?)
    }

    pub fn from_value(mut value: Value) -> Result<Board, SchemaError> {
        if let Some(version) = value.get("version").and_then(Value::as_f64) {
            if version > BOARD_VERSION as f64 {
                return Err(SchemaError::NewerBoard { version: json::format_number(version) });
            }
        }
        decode::with_header(&mut value, BOARD_FORMAT);
        decode::typed(value)
    }

    /// Reads a `*.layerthing` file (`LookFile.loadBoard`).
    pub fn load(path: &Path) -> Result<Board, SchemaError> {
        Board::from_json(&decode::read_text(path)?)
    }

    /// The board as the app writes it: see [`format_board_json`].
    pub fn to_json(&self) -> String {
        format_board_json(self)
    }
}

/// A page: a named group of canvases on a board. Only one page shows at a time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "PageFile")]
pub struct PageSpec {
    pub id: String,
    /// Defaults to the id.
    pub name: String,
    /// Where this page was last looked at. `None` means fit its canvases on first show.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewport: Option<Viewport>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl PageSpec {
    /// The page a board has when its file lists none.
    pub const FIRST_ID: &'static str = "p1";
    pub const FIRST_NAME: &'static str = "Page 1";

    pub fn new(id: impl Into<String>, name: impl Into<String>) -> PageSpec {
        PageSpec { id: id.into(), name: name.into(), viewport: None, unknown: Map::new() }
    }
}

/// A page as a file may write it: `name` can be left out.
#[derive(Deserialize)]
struct PageFile {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    viewport: Option<Viewport>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

impl From<PageFile> for PageSpec {
    fn from(file: PageFile) -> PageSpec {
        let name = file.name.unwrap_or_else(|| file.id.clone());
        PageSpec { id: file.id, name, viewport: file.viewport, unknown: file.unknown }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasSpec {
    pub id: String,
    /// The canvas's own name, when it has one. `None` means it goes by its look's name or URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The id of the page this canvas is on. `None` means the first page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// Look folder, relative to the board file. `None` for a plain `url` canvas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<OutputKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub size: Vec<f64>,
    pub position: Vec<f64>,
    /// Only values that differ from the look's defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dials: Option<Map<String, Value>>,
    /// Dials a roll skips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<Vec<String>>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl CanvasSpec {
    pub fn new(id: impl Into<String>, size: Vec<f64>, position: Vec<f64>) -> CanvasSpec {
        CanvasSpec {
            id: id.into(),
            name: None,
            page: None,
            look: None,
            output: None,
            url: None,
            size,
            position,
            dials: None,
            locked: None,
            unknown: Map::new(),
        }
    }

    pub fn width(&self) -> f64 {
        self.size.first().copied().unwrap_or(0.0)
    }

    pub fn height(&self) -> f64 {
        self.size.get(1).copied().unwrap_or(0.0)
    }

    pub fn x(&self) -> f64 {
        self.position.first().copied().unwrap_or(0.0)
    }

    pub fn y(&self) -> f64 {
        self.position.get(1).copied().unwrap_or(0.0)
    }

    /// When `look` is `"bundle:<id>"`, returns `<id>` (embedded under `skins/<id>/` in a `.layerthing` archive).
    pub fn embedded_look_id(&self) -> Option<&str> {
        self.look.as_deref().and_then(|raw| raw.strip_prefix(BUNDLE_LOOK_PREFIX))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Viewport {
    pub center: Vec<f64>,
    pub zoom: f64,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Viewport {
    pub fn new(center: Vec<f64>, zoom: f64) -> Viewport {
        Viewport { center, zoom, unknown: Map::new() }
    }
}

/// A board as stable, readable text (`LookFile.encodeBoard`): `format` and `version` first, then the
/// other keys in a fixed order (unknown keys last, sorted), flat objects and short lists on one line,
/// numbers without float noise, and a trailing newline. Writing the same board twice gives the same
/// bytes. Integers read from the file (dial values, unknown keys) are written exactly as read.
pub fn format_board_json(board: &Board) -> String {
    let value = serde_json::to_value(board).unwrap_or(Value::Null);
    let mut text = json::stable_text(&value, board_key_order);
    text.push('\n');
    text
}

fn board_key_order(path: &[&str]) -> &'static [&'static str] {
    match path {
        [] => &["format", "version", "pages", "page", "canvases", "viewport"],
        ["pages", element] if *element == ELEMENT => &["id", "name", "viewport"],
        ["pages", element, "viewport"] if *element == ELEMENT => &["center", "zoom"],
        ["canvases", element] if *element == ELEMENT => {
            &["id", "name", "page", "look", "output", "url", "size", "position", "dials", "locked"]
        }
        ["viewport"] => &["center", "zoom"],
        _ => &[],
    }
}
