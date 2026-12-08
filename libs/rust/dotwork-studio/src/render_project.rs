//! [`ProjectSession`]: a `render-project/v2` project being edited, the state behind the web
//! designer's `WasmStudioProject` (dotwork-wasm). It answers the original runtime's project commands
//! with the original wire shapes (libs/render-host/test/fixtures/wasm-contract.golden.json):
//!
//! - a command is `{"cmd": "<name>", ...}`, one of [`COMMAND_NAMES`];
//! - the reply is a [`ProjectOutcome`]: `{"outcome": "applied", "revision"}`,
//!   `{"outcome": "no_op", "reason"}` or `{"outcome": "rejected", "code", "message"}`;
//! - the snapshot is `{revision, selected_canvas, can_undo, can_redo, project}`.
//!
//! The project starts at revision 1 with its first canvas selected. Every edit that changes the
//! project is one undo step and one revision; undo and redo are revisions too. Selecting changes no
//! revision and is not an undo step. Keys this build doesn't know, on the project, its canvases,
//! documents and sequence, are kept as written.
//!
//! A project with no `sequence` plays every canvas in order, [`DEFAULT_HOLD_SECS`] each with a
//! [`DEFAULT_TRANSITION_SECS`] `auto` transition on the [`DEFAULT_TRANSITION_CURVE`] curve. That
//! default is never written into the project;
//! only a command that edits the sequence (`set_sequence_transition_defaults`, `add_canvas` with a
//! `sequence_item`) makes it the project's own first. The timeline is
//! [`dotwork_runtime::eval::evaluate_project_timeline`].
//!
//! No IO: the host passes JSON text in and gets JSON text back.

use std::borrow::Cow;

use serde_json::{json, Map, Value};

use dotwork_runtime::eval::timeline::{self as tl, TransitionMode};
use dotwork_runtime::eval::SequenceFrame;
use dotwork_runtime::schema::{
    project_wire_value, upgrade_project, CanvasTransition, ProjectCanvas, ProjectSequence, RenderDocument, RenderProject,
    SceneTransitionMode, SequenceItem, BOARD_FORMAT, RENDER_DOCUMENT_SCHEMA, RENDER_PROJECT_SCHEMA,
};

/// How long a canvas holds in a project with no sequence of its own.
pub const DEFAULT_HOLD_SECS: f64 = 4.0;
/// The `auto` transition after each canvas in a project with no sequence of its own.
pub const DEFAULT_TRANSITION_SECS: f64 = 2.0;
/// Undo steps kept; the oldest go first.
pub const HISTORY_LIMIT: usize = 200;
/// The curve of every transition in the default sequence, as the original runtime wrote it when it
/// made the default the project's own.
pub const DEFAULT_TRANSITION_CURVE: &str = "easeInOut";

/// `rejected` codes.
pub const UNKNOWN_CANVAS: &str = "project.unknown_canvas";
pub const DUPLICATE_CANVAS: &str = "project.duplicate_canvas";
pub const INDEX_OUT_OF_BOUNDS: &str = "project.index_out_of_bounds";

/// `no_op` reasons.
pub const TITLE_UNCHANGED: &str = "Title unchanged";
pub const ALREADY_AT_INDEX: &str = "Canvas already at target index";
pub const NOTHING_TO_UNDO: &str = "Nothing to undo";
pub const NOTHING_TO_REDO: &str = "Nothing to redo";

/// What the constructor's errors start with.
pub const INVALID_PROJECT: &str = "Invalid RenderProject JSON: ";
/// What `execute_json`'s errors start with.
pub const INVALID_COMMAND: &str = "Invalid ProjectCommand JSON: ";

/// Every command, in the original runtime's order.
pub const COMMAND_NAMES: &[&str] = &[
    "select_canvas",
    "add_canvas",
    "remove_canvas",
    "reorder_canvas",
    "rename_canvas",
    "move_canvas",
    "resize_canvas",
    "update_canvas_document",
    "set_sequence",
    "set_sequence_transition_defaults",
    "undo",
    "redo",
];

/// A project command (`{"cmd": ...}`).
#[derive(Clone, Debug, PartialEq)]
pub enum ProjectCommand {
    /// `canvas_id`: a canvas, or `null` (or left out) for none.
    SelectCanvas { canvas_id: Option<String> },
    /// `canvas` at `at_index` (the end when left out or past it), selected. With a `sequence_item`
    /// it also plays in the sequence, at `at_index` there too; the item's `canvas_id` is the
    /// canvas's, and a missing `hold_secs` / `transition_out` is the default.
    AddCanvas { canvas: Box<ProjectCanvas>, at_index: Option<usize>, sequence_item: Option<Box<SequenceItem>> },
    /// Also drops the canvas from the sequence. Removing the selected canvas selects its neighbour:
    /// the canvas now at its index, else the one before it, else none.
    RemoveCanvas { canvas_id: String },
    ReorderCanvas { from_index: usize, to_index: usize },
    RenameCanvas { canvas_id: String, title: String },
    MoveCanvas { canvas_id: String, position: [f64; 2] },
    ResizeCanvas { canvas_id: String, size: [f64; 2] },
    UpdateCanvasDocument { canvas_id: String, document: Box<RenderDocument> },
    /// `sequence`: a `ProjectSequence`, a bare list of items, or `null` (or left out) for the default.
    SetSequence { sequence: Option<ProjectSequence> },
    SetSequenceTransitionDefaults(TransitionDefaults),
    Undo,
    Redo,
}

/// `set_sequence_transition_defaults`: every sequence item's transition `mode` and `duration_secs`,
/// both required at the top level of the command. Each item keeps its own curve and hold; any other
/// key on the command is ignored.
#[derive(Clone, Debug, PartialEq)]
pub struct TransitionDefaults {
    pub mode: SceneTransitionMode,
    pub duration_secs: f64,
}

/// What a command did.
#[derive(Clone, Debug, PartialEq)]
pub enum ProjectOutcome {
    /// The revision now (unchanged by a selection).
    Applied { revision: u64 },
    NoOp { reason: String },
    Rejected { code: String, message: String },
}

impl ProjectOutcome {
    /// `applied`, `no_op` or `rejected`.
    pub fn outcome(&self) -> &'static str {
        match self {
            Self::Applied { .. } => "applied",
            Self::NoOp { .. } => "no_op",
            Self::Rejected { .. } => "rejected",
        }
    }

    pub fn to_value(&self) -> Value {
        match self {
            Self::Applied { revision } => json!({ "outcome": "applied", "revision": revision }),
            Self::NoOp { reason } => json!({ "outcome": "no_op", "reason": reason }),
            Self::Rejected { code, message } => json!({ "outcome": "rejected", "code": code, "message": message }),
        }
    }

    fn no_op(reason: &str) -> Self {
        Self::NoOp { reason: reason.to_string() }
    }

    fn unknown_canvas(id: &str) -> Self {
        Self::Rejected { code: UNKNOWN_CANVAS.to_string(), message: format!("Unknown canvas '{id}'") }
    }
}

/// One undo or redo step: the project and selection before it.
#[derive(Clone, Debug)]
struct HistoryEntry {
    project: RenderProject,
    selected: Option<String>,
}

/// A project being edited: the project, the selection, the revision and the undo / redo stacks.
#[derive(Clone, Debug)]
pub struct ProjectSession {
    project: RenderProject,
    selected: Option<String>,
    revision: u64,
    undo: Vec<HistoryEntry>,
    redo: Vec<HistoryEntry>,
}

impl ProjectSession {
    /// At revision 1, the first canvas selected, nothing to undo.
    pub fn new(project: RenderProject) -> Self {
        let selected = project.canvases.first().map(|canvas| canvas.id.clone());
        Self { project, selected, revision: 1, undo: Vec::new(), redo: Vec::new() }
    }

    /// A `render-project/v2` project or a Dotwork `dotwork.board`, through the typed upgrade
    /// ([`dotwork_runtime::schema::upgrade_project`]). A project that names no schema, as older ones may, is
    /// read as a project, as the original runtime read every project, and gets the current schema.
    /// Errors start with [`INVALID_PROJECT`].
    pub fn from_json(raw: &str) -> Result<Self, String> {
        let invalid = |error: &dyn std::fmt::Display| format!("{INVALID_PROJECT}{error}");
        let value: Value = serde_json::from_str(raw).map_err(|error| invalid(&error))?;
        let schema = value.get("schema").and_then(Value::as_str);
        let format = value.get("format").and_then(Value::as_str);
        let upgradable = schema == Some(RENDER_PROJECT_SCHEMA) || (schema.is_none() && format == Some(BOARD_FORMAT));
        let project = if upgradable {
            upgrade_project(raw).map_err(|error| invalid(&error))?
        } else {
            let mut project: RenderProject = serde_json::from_value(value).map_err(|error| invalid(&error))?;
            if project.schema.is_empty() {
                project.schema = RENDER_PROJECT_SCHEMA.to_string();
            }
            for canvas in &mut project.canvases {
                fill_document_schema(&mut canvas.document);
            }
            project
        };
        Ok(Self::new(project))
    }

    pub fn project(&self) -> &RenderProject {
        &self.project
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn selected_canvas(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// `{revision, selected_canvas, can_undo, can_redo, project}`, the project as
    /// `upgradeProjectJson` writes it ([`project_wire_value`]).
    pub fn snapshot(&self) -> Value {
        json!({
            "revision": self.revision,
            "selected_canvas": self.selected,
            "can_undo": self.can_undo(),
            "can_redo": self.can_redo(),
            "project": project_wire_value(&self.project),
        })
    }

    pub fn snapshot_json(&self) -> String {
        self.snapshot().to_string()
    }

    /// A command as JSON to its outcome as JSON. JSON that isn't a known command is an error
    /// starting with [`INVALID_COMMAND`]; a command that can't apply is a `rejected` outcome.
    pub fn execute_json(&mut self, raw: &str) -> Result<String, String> {
        let command = ProjectCommand::from_json(raw).map_err(|error| format!("{INVALID_COMMAND}{error}"))?;
        Ok(self.execute(command).to_value().to_string())
    }

    pub fn execute(&mut self, command: ProjectCommand) -> ProjectOutcome {
        match command {
            ProjectCommand::SelectCanvas { canvas_id: None } => {
                self.selected = None;
                ProjectOutcome::Applied { revision: self.revision }
            }
            ProjectCommand::SelectCanvas { canvas_id: Some(id) } => {
                if self.index_of(&id).is_none() {
                    return ProjectOutcome::unknown_canvas(&id);
                }
                self.selected = Some(id);
                ProjectOutcome::Applied { revision: self.revision }
            }
            ProjectCommand::AddCanvas { mut canvas, at_index, sequence_item } => {
                if self.index_of(&canvas.id).is_some() {
                    return ProjectOutcome::Rejected {
                        code: DUPLICATE_CANVAS.to_string(),
                        message: format!("Canvas '{}' already exists", canvas.id),
                    };
                }
                fill_document_schema(&mut canvas.document);
                self.record();
                if let Some(mut item) = sequence_item {
                    item.canvas_id = canvas.id.clone();
                    // The default sequence is made the project's own before the canvas joins it.
                    let items = &mut self.sequence_mut().items;
                    let at = at_index.map_or(items.len(), |index| index.min(items.len()));
                    items.insert(at, *item);
                }
                let canvases = &mut self.project.canvases;
                let at = at_index.map_or(canvases.len(), |index| index.min(canvases.len()));
                self.selected = Some(canvas.id.clone());
                canvases.insert(at, *canvas);
                self.applied()
            }
            ProjectCommand::RemoveCanvas { canvas_id } => {
                let Some(index) = self.index_of(&canvas_id) else {
                    return ProjectOutcome::unknown_canvas(&canvas_id);
                };
                self.record();
                self.project.canvases.remove(index);
                if let Some(sequence) = &mut self.project.sequence {
                    sequence.items.retain(|item| item.canvas_id != canvas_id);
                }
                if self.selected.as_deref() == Some(canvas_id.as_str()) {
                    let canvases = &self.project.canvases;
                    self.selected = canvases.get(index).or_else(|| canvases.last()).map(|canvas| canvas.id.clone());
                }
                self.applied()
            }
            ProjectCommand::ReorderCanvas { from_index, to_index } => {
                if from_index == to_index {
                    return ProjectOutcome::no_op(ALREADY_AT_INDEX);
                }
                let count = self.project.canvases.len();
                if from_index >= count || to_index >= count {
                    return ProjectOutcome::Rejected {
                        code: INDEX_OUT_OF_BOUNDS.to_string(),
                        message: format!("Reorder indices ({from_index} -> {to_index}) out of bounds for {count} canvases"),
                    };
                }
                self.record();
                let canvas = self.project.canvases.remove(from_index);
                self.project.canvases.insert(to_index, canvas);
                self.applied()
            }
            ProjectCommand::RenameCanvas { canvas_id, title } => {
                let Some(index) = self.index_of(&canvas_id) else {
                    return ProjectOutcome::unknown_canvas(&canvas_id);
                };
                if self.project.canvases[index].title == title {
                    return ProjectOutcome::no_op(TITLE_UNCHANGED);
                }
                self.record();
                self.project.canvases[index].title = title;
                self.applied()
            }
            ProjectCommand::MoveCanvas { canvas_id, position } => {
                let Some(index) = self.index_of(&canvas_id) else {
                    return ProjectOutcome::unknown_canvas(&canvas_id);
                };
                self.record();
                self.project.canvases[index].position = position;
                self.applied()
            }
            ProjectCommand::ResizeCanvas { canvas_id, size } => {
                let Some(index) = self.index_of(&canvas_id) else {
                    return ProjectOutcome::unknown_canvas(&canvas_id);
                };
                self.record();
                self.project.canvases[index].size = size;
                self.applied()
            }
            ProjectCommand::UpdateCanvasDocument { canvas_id, mut document } => {
                let Some(index) = self.index_of(&canvas_id) else {
                    return ProjectOutcome::unknown_canvas(&canvas_id);
                };
                fill_document_schema(&mut document);
                self.record();
                self.project.canvases[index].document = *document;
                self.applied()
            }
            ProjectCommand::SetSequence { sequence } => {
                let missing = sequence
                    .iter()
                    .flat_map(|sequence| sequence.items.iter())
                    .find(|item| self.index_of(&item.canvas_id).is_none());
                if let Some(item) = missing {
                    return ProjectOutcome::unknown_canvas(&item.canvas_id);
                }
                self.record();
                self.project.sequence = sequence;
                self.applied()
            }
            ProjectCommand::SetSequenceTransitionDefaults(defaults) => {
                self.record();
                for item in &mut self.sequence_mut().items {
                    defaults.apply(item);
                }
                self.applied()
            }
            ProjectCommand::Undo => match self.undo.pop() {
                None => ProjectOutcome::no_op(NOTHING_TO_UNDO),
                Some(entry) => {
                    let current = self.restore(entry);
                    self.redo.push(current);
                    self.applied()
                }
            },
            ProjectCommand::Redo => match self.redo.pop() {
                None => ProjectOutcome::no_op(NOTHING_TO_REDO),
                Some(entry) => {
                    let current = self.restore(entry);
                    self.undo.push(current);
                    self.applied()
                }
            },
        }
    }

    /// The sequence the timeline plays: the project's own, else every canvas with the defaults.
    pub fn sequence_items(&self) -> Cow<'_, [SequenceItem]> {
        match &self.project.sequence {
            Some(sequence) => Cow::Borrowed(&sequence.items),
            None => Cow::Owned(default_items(&self.project.canvases)),
        }
    }

    /// [`Self::sequence_items`] as the timeline reads them, each titled with its canvas's title.
    pub fn timeline_items(&self) -> Vec<tl::SequenceItem> {
        self.sequence_items()
            .iter()
            .map(|item| tl::SequenceItem {
                canvas_id: item.canvas_id.clone(),
                title: self.project.canvases.iter().find(|canvas| canvas.id == item.canvas_id).map(|c| c.title.clone()),
                hold_secs: item.hold_secs,
                transition_out: tl::CanvasTransition {
                    duration_secs: item.transition_out.duration_secs,
                    mode: TransitionMode::parse(item.transition_out.mode.as_str()).unwrap_or_default(),
                    curve: item.transition_out.curve.clone(),
                },
                parts: item
                    .parts
                    .iter()
                    .map(|part| tl::CanvasPart { id: part.id.clone(), label: part.label.clone(), at_fraction: part.at_fraction })
                    .collect(),
            })
            .collect()
    }

    pub fn evaluate_timeline(&self, t_secs: f64) -> SequenceFrame {
        dotwork_runtime::eval::evaluate_project_timeline(&self.timeline_items(), t_secs)
    }

    /// `evaluateTimelineJson`: the `SequenceFrame` at `t_secs` as JSON.
    pub fn evaluate_timeline_json(&self, t_secs: f64) -> String {
        self.evaluate_timeline(t_secs).to_value().to_string()
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.project.canvases.iter().position(|canvas| canvas.id == id)
    }

    /// The project's own sequence, made from the defaults first when it has none.
    fn sequence_mut(&mut self) -> &mut ProjectSequence {
        let canvases = &self.project.canvases;
        self.project
            .sequence
            .get_or_insert_with(|| ProjectSequence { items: default_items(canvases), unknown: Map::new() })
    }

    /// One undo step before an edit; a new edit forgets what could be redone.
    fn record(&mut self) {
        self.undo.push(HistoryEntry { project: self.project.clone(), selected: self.selected.clone() });
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn applied(&mut self) -> ProjectOutcome {
        self.revision += 1;
        ProjectOutcome::Applied { revision: self.revision }
    }

    /// Puts a step's project back and returns what it replaced. The selection stays when its canvas
    /// is still there; otherwise it is the step's own (when that canvas is there), else none.
    fn restore(&mut self, entry: HistoryEntry) -> HistoryEntry {
        let current = HistoryEntry {
            project: std::mem::replace(&mut self.project, entry.project),
            selected: self.selected.take(),
        };
        let exists = |id: &Option<String>| id.as_deref().is_some_and(|id| self.index_of(id).is_some());
        self.selected = if exists(&current.selected) {
            current.selected.clone()
        } else if exists(&entry.selected) {
            entry.selected
        } else {
            None
        };
        current
    }
}

impl TransitionDefaults {
    fn apply(&self, item: &mut SequenceItem) {
        item.transition_out.mode = self.mode.clone();
        item.transition_out.duration_secs = self.duration_secs;
    }

    /// `mode` is asked for first, as the original runtime did.
    fn from_object(o: &Map<String, Value>) -> Result<Self, String> {
        let mode = SceneTransitionMode::from(string(o, "mode")?.as_str());
        Ok(Self { mode, duration_secs: number(o, "duration_secs")? })
    }
}

impl ProjectCommand {
    pub fn from_json(raw: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(raw).map_err(|error| error.to_string())?;
        Self::from_value(&value)
    }

    pub fn from_value(value: &Value) -> Result<Self, String> {
        let o = value
            .as_object()
            .ok_or_else(|| format!("invalid type: {}, expected internally tagged enum ProjectCommand", kind(value)))?;
        let cmd = match o.get("cmd") {
            Some(Value::String(cmd)) => cmd.as_str(),
            Some(other) => return Err(format!("invalid type: {}, expected variant identifier", kind(other))),
            None => return Err("missing field `cmd`".to_string()),
        };
        Ok(match cmd {
            "select_canvas" => Self::SelectCanvas { canvas_id: opt_string(o, "canvas_id")? },
            "add_canvas" => {
                let canvas: ProjectCanvas =
                    serde_json::from_value(field(o, "canvas")?.clone()).map_err(|error| format!("canvas: {error}"))?;
                let sequence_item = match o.get("sequence_item") {
                    None | Some(Value::Null) => None,
                    Some(item) => Some(Box::new(sequence_item_for(&canvas.id, item)?)),
                };
                Self::AddCanvas { at_index: opt_index(o, "at_index")?, sequence_item, canvas: Box::new(canvas) }
            }
            "remove_canvas" => Self::RemoveCanvas { canvas_id: string(o, "canvas_id")? },
            "reorder_canvas" => {
                Self::ReorderCanvas { from_index: index(o, "from_index")?, to_index: index(o, "to_index")? }
            }
            "rename_canvas" => Self::RenameCanvas { canvas_id: string(o, "canvas_id")?, title: string(o, "title")? },
            "move_canvas" => Self::MoveCanvas { canvas_id: string(o, "canvas_id")?, position: pair(o, "position")? },
            "resize_canvas" => Self::ResizeCanvas { canvas_id: string(o, "canvas_id")?, size: pair(o, "size")? },
            "update_canvas_document" => {
                let document: RenderDocument = serde_json::from_value(field(o, "document")?.clone())
                    .map_err(|error| format!("document: {error}"))?;
                Self::UpdateCanvasDocument { canvas_id: string(o, "canvas_id")?, document: Box::new(document) }
            }
            "set_sequence" => Self::SetSequence { sequence: sequence(o.get("sequence"))? },
            "set_sequence_transition_defaults" => Self::SetSequenceTransitionDefaults(TransitionDefaults::from_object(o)?),
            "undo" => Self::Undo,
            "redo" => Self::Redo,
            other => {
                let expected: Vec<String> = COMMAND_NAMES.iter().map(|name| format!("`{name}`")).collect();
                return Err(format!("unknown variant `{other}`, expected one of {}", expected.join(", ")));
            }
        })
    }
}

/// Every canvas in order, each with the default hold and transition.
fn default_items(canvases: &[ProjectCanvas]) -> Vec<SequenceItem> {
    canvases
        .iter()
        .map(|canvas| SequenceItem {
            canvas_id: canvas.id.clone(),
            hold_secs: DEFAULT_HOLD_SECS,
            transition_out: default_transition(),
            parts: Vec::new(),
            unknown: Map::new(),
        })
        .collect()
}

fn default_transition() -> CanvasTransition {
    CanvasTransition {
        duration_secs: DEFAULT_TRANSITION_SECS,
        mode: SceneTransitionMode::Auto,
        curve: Some(DEFAULT_TRANSITION_CURVE.to_string()),
        unknown: Map::new(),
    }
}

/// A document with no `schema` is a `render-document/v2`, as the upgrade reads it.
fn fill_document_schema(document: &mut RenderDocument) {
    if document.schema.is_empty() {
        document.schema = RENDER_DOCUMENT_SCHEMA.to_string();
    }
}

/// `add_canvas`'s `sequence_item`, for that canvas, with the defaults for what it leaves out.
fn sequence_item_for(canvas_id: &str, value: &Value) -> Result<SequenceItem, String> {
    let Value::Object(item) = value else {
        return Err(format!("sequence_item: invalid type: {}, expected struct SequenceItem", kind(value)));
    };
    let mut item = item.clone();
    item.insert("canvas_id".to_string(), Value::from(canvas_id));
    item.entry("hold_secs".to_string()).or_insert_with(|| Value::from(DEFAULT_HOLD_SECS));
    item.entry("transition_out".to_string())
        .or_insert_with(|| json!({ "duration_secs": DEFAULT_TRANSITION_SECS, "mode": "auto" }));
    serde_json::from_value(Value::Object(item)).map_err(|error| format!("sequence_item: {error}"))
}

/// `set_sequence`'s `sequence`: an object with `items`, a bare list of items, or none.
fn sequence(value: Option<&Value>) -> Result<Option<ProjectSequence>, String> {
    let parsed = match value {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Array(items)) => serde_json::from_value(json!({ "items": items })),
        Some(sequence) => serde_json::from_value(sequence.clone()),
    };
    parsed.map(Some).map_err(|error| format!("sequence: {error}"))
}

fn field<'a>(o: &'a Map<String, Value>, key: &str) -> Result<&'a Value, String> {
    o.get(key).ok_or_else(|| format!("missing field `{key}`"))
}

fn string(o: &Map<String, Value>, key: &str) -> Result<String, String> {
    match field(o, key)? {
        Value::String(text) => Ok(text.clone()),
        other => Err(format!("{key}: invalid type: {}, expected a string", kind(other))),
    }
}

fn opt_string(o: &Map<String, Value>, key: &str) -> Result<Option<String>, String> {
    match o.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => string(o, key).map(Some),
    }
}

fn number(o: &Map<String, Value>, key: &str) -> Result<f64, String> {
    let value = field(o, key)?;
    value.as_f64().ok_or_else(|| format!("{key}: invalid type: {}, expected f64", kind(value)))
}

fn index(o: &Map<String, Value>, key: &str) -> Result<usize, String> {
    let value = field(o, key)?;
    value
        .as_u64()
        .and_then(|index| usize::try_from(index).ok())
        .ok_or_else(|| format!("{key}: invalid type: {}, expected usize", kind(value)))
}

fn opt_index(o: &Map<String, Value>, key: &str) -> Result<Option<usize>, String> {
    match o.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => index(o, key).map(Some),
    }
}

fn pair(o: &Map<String, Value>, key: &str) -> Result<[f64; 2], String> {
    let value = field(o, key)?;
    match value.as_array().map(Vec::as_slice) {
        Some([x, y]) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => Ok([x, y]),
            _ => Err(format!("{key}: expected two numbers")),
        },
        _ => Err(format!("{key}: invalid type: {}, expected an array of length 2", kind(value))),
    }
}

/// How serde_json names a JSON value's type in its errors.
fn kind(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(b) => format!("boolean `{b}`"),
        Value::Number(n) => format!("number `{n}`"),
        Value::String(s) => format!("string {s:?}"),
        Value::Array(_) => "sequence".to_string(),
        Value::Object(_) => "map".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The upgraded examples board the WASM contract golden drives (11 canvases, no sequence).
    const EXAMPLES: &str = include_str!("../../dotwork-runtime/tests/golden/project/examples.json");

    fn session() -> ProjectSession {
        ProjectSession::from_json(EXAMPLES).expect("examples load")
    }

    fn run(session: &mut ProjectSession, command: Value) -> Value {
        serde_json::from_str(&session.execute_json(&command.to_string()).expect("a command")).unwrap()
    }

    fn titles(session: &ProjectSession) -> Vec<String> {
        session.project().canvases.iter().map(|c| format!("{}:{}", c.id, c.title)).collect()
    }

    #[test]
    fn starts_at_revision_one_with_the_first_canvas_selected() {
        let session = session();
        let snapshot = session.snapshot();
        let keys: Vec<&str> = snapshot.as_object().unwrap().keys().map(String::as_str).collect();
        for key in ["revision", "selected_canvas", "can_undo", "can_redo", "project"] {
            assert!(keys.contains(&key), "{key} missing from {keys:?}");
        }
        assert_eq!(keys.len(), 5, "{keys:?}");
        assert_eq!(snapshot["revision"], json!(1));
        assert_eq!(snapshot["selected_canvas"], json!("pop"));
        assert_eq!((snapshot["can_undo"].clone(), snapshot["can_redo"].clone()), (json!(false), json!(false)));
        assert_eq!(snapshot["project"]["canvases"].as_array().unwrap().len(), 11);
        assert!(snapshot["project"].get("sequence").is_none(), "the default sequence is not written");
    }

    #[test]
    fn the_snapshot_project_is_the_upgrade_output() {
        let expected: Value = serde_json::from_str(&dotwork_runtime::schema::upgrade_project_json(EXAMPLES).unwrap()).unwrap();
        assert_eq!(session().snapshot()["project"], expected);
    }

    #[test]
    fn rename_undo_redo_and_rejection_follow_the_golden() {
        let mut session = session();
        assert_eq!(
            run(&mut session, json!({"cmd": "rename_canvas", "canvas_id": "pop", "title": "Draft"})),
            json!({"outcome": "applied", "revision": 2})
        );
        assert_eq!(titles(&session)[0], "pop:Draft");
        assert!(session.can_undo() && !session.can_redo());

        assert_eq!(run(&mut session, json!({"cmd": "undo"})), json!({"outcome": "applied", "revision": 3}));
        assert_eq!(titles(&session)[0], "pop:pop");
        assert!(!session.can_undo() && session.can_redo());

        assert_eq!(run(&mut session, json!({"cmd": "redo"})), json!({"outcome": "applied", "revision": 4}));
        assert_eq!(titles(&session)[0], "pop:Draft");
        assert!(session.can_undo() && !session.can_redo());

        let before = session.snapshot();
        assert_eq!(
            run(&mut session, json!({"cmd": "rename_canvas", "canvas_id": "missing-canvas", "title": "Nope"})),
            json!({"outcome": "rejected", "code": "project.unknown_canvas", "message": "Unknown canvas 'missing-canvas'"})
        );
        assert_eq!(session.snapshot(), before, "a rejection changes nothing");
        assert_eq!(session.selected_canvas(), Some("pop"));
    }

    #[test]
    fn selection_is_no_revision_and_no_undo_step() {
        let mut session = session();
        assert_eq!(
            run(&mut session, json!({"cmd": "select_canvas", "canvas_id": "tide"})),
            json!({"outcome": "applied", "revision": 1})
        );
        assert_eq!(session.selected_canvas(), Some("tide"));
        assert!(!session.can_undo());
        assert_eq!(run(&mut session, json!({"cmd": "select_canvas", "canvas_id": null}))["revision"], json!(1));
        assert_eq!(session.selected_canvas(), None);
        assert_eq!(run(&mut session, json!({"cmd": "select_canvas", "canvas_id": "absent"}))["outcome"], json!("rejected"));
    }

    #[test]
    fn no_ops_and_rejections() {
        let mut session = session();
        assert_eq!(
            run(&mut session, json!({"cmd": "rename_canvas", "canvas_id": "pop", "title": "pop"})),
            json!({"outcome": "no_op", "reason": "Title unchanged"})
        );
        assert_eq!(
            run(&mut session, json!({"cmd": "remove_canvas", "canvas_id": "absent"})),
            json!({"outcome": "rejected", "code": "project.unknown_canvas", "message": "Unknown canvas 'absent'"})
        );
        assert_eq!(run(&mut session, json!({"cmd": "undo"})), json!({"outcome": "no_op", "reason": "Nothing to undo"}));
        assert_eq!(run(&mut session, json!({"cmd": "redo"})), json!({"outcome": "no_op", "reason": "Nothing to redo"}));
        assert_eq!(
            run(&mut session, json!({"cmd": "reorder_canvas", "from_index": 2, "to_index": 2})),
            json!({"outcome": "no_op", "reason": "Canvas already at target index"})
        );
        assert_eq!(
            run(&mut session, json!({"cmd": "reorder_canvas", "from_index": 0, "to_index": 11})),
            json!({
                "outcome": "rejected",
                "code": "project.index_out_of_bounds",
                "message": "Reorder indices (0 -> 11) out of bounds for 11 canvases"
            })
        );
        let canvas = session.project().canvases[1].clone();
        let duplicate = run(&mut session, json!({"cmd": "add_canvas", "canvas": serde_json::to_value(&canvas).unwrap()}));
        assert_eq!(duplicate["code"], json!("project.duplicate_canvas"));
        assert_eq!(duplicate["message"], json!("Canvas 'specks' already exists"));
        assert_eq!(session.revision(), 1);
        assert!(!session.can_undo());
    }

    #[test]
    fn bad_json_and_unknown_commands_are_errors() {
        let mut session = session();
        let error = session.execute_json("{nope").unwrap_err();
        assert!(error.starts_with(INVALID_COMMAND), "{error}");
        let error = session.execute_json(r#"{"cmd": "explode"}"#).unwrap_err();
        assert!(error.starts_with(INVALID_COMMAND) && error.contains("unknown variant `explode`"), "{error}");
        let error = session.execute_json(r#"{"canvas_id": "pop"}"#).unwrap_err();
        assert!(error.contains("missing field `cmd`"), "{error}");
        let error = session.execute_json(r#"{"cmd": "rename_canvas", "canvas_id": "pop"}"#).unwrap_err();
        assert!(error.contains("missing field `title`"), "{error}");
        let error = session.execute_json(r#"{"cmd": "reorder_canvas", "from_index": -1, "to_index": 0}"#).unwrap_err();
        assert!(error.contains("from_index"), "{error}");
        assert_eq!(session.revision(), 1);

        assert!(ProjectSession::from_json("not json").unwrap_err().starts_with(INVALID_PROJECT));
        assert!(ProjectSession::from_json("[]").unwrap_err().starts_with(INVALID_PROJECT));
        assert!(ProjectSession::from_json(r#"{"schema": "render-project/v2"}"#).unwrap_err().starts_with(INVALID_PROJECT));
    }

    #[test]
    fn the_default_timeline_plays_every_canvas() {
        let session = session();
        let frame: Value = serde_json::from_str(&session.evaluate_timeline_json(0.0)).unwrap();
        assert_eq!(frame["total_secs"], json!(64));
        assert_eq!(frame["segments"].as_array().unwrap().len(), 11);
        assert_eq!(frame["segments"][0]["title"], json!("pop"));
        assert_eq!(
            frame["active"],
            json!({"phase": "hold", "canvas_index": 0, "canvas_id": "pop", "local_secs": 0, "remaining_secs": 4,
                   "progress": 0, "active_part": null})
        );
        let at = |t: f64| -> Value { serde_json::from_str::<Value>(&session.evaluate_timeline_json(t)).unwrap()["active"].clone() };
        assert_eq!(at(2.5)["progress"], json!(0.625));
        assert_eq!((at(6.0)["canvas_index"].clone(), at(6.0)["local_secs"].clone()), (json!(1), json!(0)));
        assert_eq!(at(5.0)["phase"], json!("transition"));
        assert_eq!(
            (at(100.0)["canvas_id"].clone(), at(100.0)["local_secs"].clone(), at(100.0)["progress"].clone()),
            (json!("roll6"), json!(4), json!(1))
        );
    }

    #[test]
    fn the_timeline_follows_renames_and_the_project_sequence() {
        let mut session = session();
        run(&mut session, json!({"cmd": "rename_canvas", "canvas_id": "pop", "title": "Draft"}));
        let frame: Value = serde_json::from_str(&session.evaluate_timeline_json(0.0)).unwrap();
        assert_eq!(frame["segments"][0]["title"], json!("Draft"));

        let sequence = json!({"items": [
            {"canvas_id": "tide", "hold_secs": 1, "transition_out": {"duration_secs": 0.5, "mode": "cut"}, "parts": []},
            {"canvas_id": "pop", "hold_secs": 2, "transition_out": {"duration_secs": 1, "mode": "cross_dissolve"}, "parts": []}
        ], "note": "kept"});
        assert_eq!(run(&mut session, json!({"cmd": "set_sequence", "sequence": sequence}))["outcome"], json!("applied"));
        let frame: Value = serde_json::from_str(&session.evaluate_timeline_json(1.5)).unwrap();
        assert_eq!(frame["total_secs"], json!(3), "a cut plays no transition time");
        assert_eq!(frame["active"]["canvas_id"], json!("pop"));
        assert_eq!(session.snapshot()["project"]["sequence"]["note"], json!("kept"));

        let missing = json!({"cmd": "set_sequence", "sequence": [{"canvas_id": "ghost", "hold_secs": 1,
            "transition_out": {"duration_secs": 0, "mode": "auto"}}]});
        assert_eq!(run(&mut session, missing)["message"], json!("Unknown canvas 'ghost'"));

        assert_eq!(run(&mut session, json!({"cmd": "set_sequence", "sequence": null}))["outcome"], json!("applied"));
        assert!(session.project().sequence.is_none());
        let frame: Value = serde_json::from_str(&session.evaluate_timeline_json(0.0)).unwrap();
        assert_eq!(frame["total_secs"], json!(64));
    }

    #[test]
    fn transition_defaults_set_only_mode_and_duration() {
        let mut session = session();
        // No sequence: the default one (hold 4, easeInOut) is written first, then mode and duration.
        let reply = run(&mut session, json!({"cmd": "set_sequence_transition_defaults", "mode": "cut", "duration_secs": 0.42}));
        assert_eq!(reply, json!({"outcome": "applied", "revision": 2}));
        let items = &session.project().sequence.as_ref().expect("written").items;
        assert_eq!(items.len(), 11);
        assert!(items.iter().all(|i| i.hold_secs == DEFAULT_HOLD_SECS
            && i.transition_out.mode == SceneTransitionMode::Cut
            && i.transition_out.duration_secs == 0.42
            && i.transition_out.curve.as_deref() == Some(DEFAULT_TRANSITION_CURVE)));
        let snapshot = session.snapshot();
        for item in snapshot["project"]["sequence"]["items"].as_array().unwrap() {
            assert_eq!(item["transition_out"]["curve"], json!("easeInOut"));
        }
        assert_eq!(session.evaluate_timeline(0.0).total_secs, 44.0, "cuts play no transition time");

        // A curve, a hold or a nested transition on the command is ignored.
        run(&mut session, json!({"cmd": "set_sequence_transition_defaults", "mode": "cross_dissolve", "duration_secs": 1,
            "curve": "linear", "hold_secs": 9, "transition": {"mode": "auto", "duration_secs": 5, "curve": "linear"}}));
        let items = &session.project().sequence.as_ref().unwrap().items;
        assert!(items.iter().all(|i| i.hold_secs == DEFAULT_HOLD_SECS
            && i.transition_out.mode == SceneTransitionMode::CrossDissolve
            && i.transition_out.duration_secs == 1.0
            && i.transition_out.curve.as_deref() == Some(DEFAULT_TRANSITION_CURVE)));

        // An existing sequence keeps each item's own curve (linear or none) and hold.
        let sequence = json!({"items": [
            {"canvas_id": "tide", "hold_secs": 2, "transition_out": {"duration_secs": 1, "mode": "cut", "curve": "linear"}},
            {"canvas_id": "pop", "hold_secs": 3, "transition_out": {"duration_secs": 1, "mode": "cross_dissolve", "curve": null}}
        ]});
        run(&mut session, json!({"cmd": "set_sequence", "sequence": sequence}));
        run(&mut session, json!({"cmd": "set_sequence_transition_defaults", "mode": "auto", "duration_secs": 0.5}));
        let items = &session.project().sequence.as_ref().unwrap().items;
        let seen: Vec<(f64, Option<&str>, f64, &str)> = items
            .iter()
            .map(|i| (i.hold_secs, i.transition_out.curve.as_deref(), i.transition_out.duration_secs, i.transition_out.mode.as_str()))
            .collect();
        assert_eq!(seen, vec![(2.0, Some("linear"), 0.5, "auto"), (3.0, None, 0.5, "auto")]);

        // Both are required at the top level, mode first.
        let revision = session.revision();
        for (command, missing) in [
            (json!({"cmd": "set_sequence_transition_defaults"}), "missing field `mode`"),
            (json!({"cmd": "set_sequence_transition_defaults", "curve": "linear"}), "missing field `mode`"),
            (json!({"cmd": "set_sequence_transition_defaults", "transition": {"mode": "cut", "duration_secs": 1}}),
             "missing field `mode`"),
            (json!({"cmd": "set_sequence_transition_defaults", "duration_secs": 1}), "missing field `mode`"),
            (json!({"cmd": "set_sequence_transition_defaults", "mode": "cut"}), "missing field `duration_secs`"),
        ] {
            let error = session.execute_json(&command.to_string()).unwrap_err();
            assert!(error.starts_with(INVALID_COMMAND) && error.contains(missing), "{command}: {error}");
        }
        assert_eq!(session.revision(), revision);

        for _ in 0..4 {
            run(&mut session, json!({"cmd": "undo"}));
        }
        assert!(session.project().sequence.is_none(), "undo puts the default back");
    }

    #[test]
    fn removing_the_selected_canvas_selects_its_neighbour() {
        let mut session = session();
        // The original runtime's replay: select, add `qa` at the end (selected), remove it: roll6.
        run(&mut session, json!({"cmd": "select_canvas", "canvas_id": "tide"}));
        let mut canvas = serde_json::to_value(&session.project().canvases[0]).unwrap();
        canvas["id"] = json!("qa");
        canvas["title"] = json!("QA");
        run(&mut session, json!({"cmd": "add_canvas", "canvas": canvas}));
        assert_eq!(session.selected_canvas(), Some("qa"));
        run(&mut session, json!({"cmd": "remove_canvas", "canvas_id": "qa"}));
        assert_eq!(session.selected_canvas(), Some("roll6"), "the last canvas goes to the one before it");

        // The first and a middle canvas go to the canvas that takes their place.
        run(&mut session, json!({"cmd": "select_canvas", "canvas_id": "pop"}));
        run(&mut session, json!({"cmd": "remove_canvas", "canvas_id": "pop"}));
        assert_eq!(session.selected_canvas(), Some("specks"));
        run(&mut session, json!({"cmd": "select_canvas", "canvas_id": "screen"}));
        run(&mut session, json!({"cmd": "remove_canvas", "canvas_id": "screen"}));
        assert_eq!(session.selected_canvas(), Some("poster"));

        // Removing another canvas keeps the selection.
        run(&mut session, json!({"cmd": "remove_canvas", "canvas_id": "tide"}));
        assert_eq!(session.selected_canvas(), Some("poster"));

        // Undo keeps a selection that still exists.
        run(&mut session, json!({"cmd": "undo"}));
        assert_eq!(session.selected_canvas(), Some("poster"));

        let only = r#"{"schema": "render-project/v2", "id": "o", "title": "O", "canvases": [
            {"id": "a", "title": "A", "position": [0, 0], "size": [1, 1],
             "document": {"id": "a", "nodes": [], "output": {"node": "main", "port": "out"}}}]}"#;
        let mut session = ProjectSession::from_json(only).unwrap();
        run(&mut session, json!({"cmd": "remove_canvas", "canvas_id": "a"}));
        assert_eq!(session.selected_canvas(), None, "no canvas left, no selection");
    }

    #[test]
    fn add_remove_reorder_move_resize_and_update() {
        let mut session = session();
        let mut canvas = serde_json::to_value(&session.project().canvases[0]).unwrap();
        canvas["id"] = json!("extra");
        canvas["title"] = json!("Extra");
        canvas["document"].as_object_mut().unwrap().remove("schema");
        canvas["custom"] = json!({"kept": true});
        let reply = run(&mut session, json!({"cmd": "add_canvas", "canvas": canvas, "at_index": 1,
            "sequence_item": {"hold_secs": 1.5}}));
        assert_eq!(reply, json!({"outcome": "applied", "revision": 2}));
        assert_eq!(session.project().canvases[1].id, "extra");
        assert_eq!(session.project().canvases[1].document.schema, RENDER_DOCUMENT_SCHEMA);
        assert_eq!(session.selected_canvas(), Some("extra"), "a new canvas is selected");
        let items = &session.project().sequence.as_ref().unwrap().items;
        assert_eq!((items.len(), items[1].canvas_id.as_str(), items[1].hold_secs), (12, "extra", 1.5));
        assert_eq!(session.snapshot()["project"]["canvases"][1]["custom"], json!({"kept": true}));

        run(&mut session, json!({"cmd": "remove_canvas", "canvas_id": "extra"}));
        assert_eq!(session.selected_canvas(), Some("specks"), "the canvas that takes its place is selected");
        assert_eq!(session.project().sequence.as_ref().unwrap().items.len(), 11);
        run(&mut session, json!({"cmd": "undo"}));
        assert_eq!(session.selected_canvas(), Some("specks"), "undo keeps a selection that still exists");
        run(&mut session, json!({"cmd": "select_canvas", "canvas_id": "extra"}));
        run(&mut session, json!({"cmd": "undo"}));
        assert_eq!(session.selected_canvas(), Some("pop"), "undoing the add selects what was selected before");
        assert!(session.project().sequence.is_none());

        run(&mut session, json!({"cmd": "reorder_canvas", "from_index": 0, "to_index": 2}));
        assert_eq!(&titles(&session)[..3], ["specks:specks", "tide:tide", "pop:pop"]);
        let frame = session.evaluate_timeline(0.0);
        assert_eq!(frame.segments[0].canvas_id, "specks", "the default sequence follows the canvas order");

        run(&mut session, json!({"cmd": "move_canvas", "canvas_id": "pop", "position": [10, -20.5]}));
        run(&mut session, json!({"cmd": "resize_canvas", "canvas_id": "pop", "size": [640, 400]}));
        let pop = session.project().canvases.iter().find(|c| c.id == "pop").unwrap();
        assert_eq!((pop.position, pop.size), ([10.0, -20.5], [640.0, 400.0]));

        let mut document = serde_json::to_value(&pop.document).unwrap();
        document["nodes"][0]["preset"] = json!("midnight");
        run(&mut session, json!({"cmd": "update_canvas_document", "canvas_id": "pop", "document": document}));
        let pop = session.project().canvases.iter().find(|c| c.id == "pop").unwrap();
        assert_eq!(pop.document.nodes[0].preset.as_deref(), Some("midnight"));
        assert_eq!(session.revision(), 9);
    }

    #[test]
    fn a_new_edit_forgets_the_redo_and_extras_survive_history() {
        let mut session = session();
        run(&mut session, json!({"cmd": "rename_canvas", "canvas_id": "pop", "title": "A"}));
        run(&mut session, json!({"cmd": "undo"}));
        assert!(session.can_redo());
        run(&mut session, json!({"cmd": "rename_canvas", "canvas_id": "pop", "title": "B"}));
        assert!(!session.can_redo());
        let project = &session.snapshot()["project"];
        assert_eq!(project["pages"][1]["name"], json!("One look, six rolls"));
        assert_eq!(project["legacy_format"], json!("dotwork.board"));
        assert_eq!(project["canvases"][10]["locked"], json!(["ink1", "ink2"]));
    }

    #[test]
    fn the_history_is_bounded() {
        let mut session = session();
        for n in 0..HISTORY_LIMIT + 5 {
            run(&mut session, json!({"cmd": "rename_canvas", "canvas_id": "pop", "title": format!("t{n}")}));
        }
        let mut undone = 0;
        while run(&mut session, json!({"cmd": "undo"}))["outcome"] == json!("applied") {
            undone += 1;
        }
        assert_eq!(undone, HISTORY_LIMIT);
    }

    #[test]
    fn boards_and_schemaless_projects_load() {
        let board = r#"{"format": "dotwork.board", "version": 1, "title": "Two Looks", "canvases": [
            {"id": "a", "look": "looks/a", "size": [100, 100], "position": [0, 0]},
            {"id": "b", "name": "Bee", "look": "looks/b", "size": [100, 100], "position": [200, 0], "dials": {"x": 1}}
        ]}"#;
        let session = ProjectSession::from_json(board).expect("a board is upgraded");
        assert_eq!(session.project().schema, RENDER_PROJECT_SCHEMA);
        assert_eq!(titles(&session), ["a:a", "b:Bee"]);
        assert_eq!(session.selected_canvas(), Some("a"));
        assert_eq!(session.snapshot()["project"]["canvases"][1]["dials"], json!({"x": 1}));

        let mut old: Value = serde_json::from_str(EXAMPLES).unwrap();
        old.as_object_mut().unwrap().remove("schema");
        old["canvases"][0]["document"].as_object_mut().unwrap().remove("schema");
        let session = ProjectSession::from_json(&old.to_string()).expect("an older project");
        assert_eq!(session.project().schema, RENDER_PROJECT_SCHEMA);
        assert_eq!(session.project().canvases[0].document.schema, RENDER_DOCUMENT_SCHEMA);

        let newer = r#"{"format": "dotwork.board", "version": 99, "canvases": []}"#;
        assert!(ProjectSession::from_json(newer).unwrap_err().starts_with(INVALID_PROJECT));
    }

    #[test]
    fn an_empty_project_has_no_selection_and_an_empty_timeline() {
        let session = ProjectSession::from_json(r#"{"schema": "render-project/v2", "id": "e", "title": "E"}"#).unwrap();
        assert_eq!(session.snapshot()["selected_canvas"], Value::Null);
        assert_eq!(session.evaluate_timeline(3.0).active, tl::SequenceActive::Empty);
    }
}
