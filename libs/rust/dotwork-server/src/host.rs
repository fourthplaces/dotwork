//! The studio on its own thread: one [`Studio`] over a [`WorkspaceHost`] whose store is a
//! [`FileSystemStore`] under [`AccessPolicy::RootsOnly`], answering one job at a time. Everything
//! here is synchronous; the HTTP routes call it from Tokio's blocking pool, and the watcher from its
//! own thread.
//!
//! - Commands go through the shared catalog ([`Studio::call`]). The board commands the catalog
//!   doesn't have yet ([`ADAPTER_COMMANDS`]) are answered over the same [`BoardSession`].
//! - `board.save` writes only over the revision expected ([`ExpectedRev`]): the one the session
//!   read, or the one the caller names.
//! - A board's file changed on disk: reloaded when it has no unsaved edits, otherwise left as it is
//!   and the disk revision kept as its `external` revision until a save over it or a reload.
//! - Files are read through the store only, so a path outside the roots (by `..` or a link) is
//!   refused, and a hidden name below a root isn't served.

use std::collections::HashMap;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::thread;

use dotwork_runtime::schema::{GRAPH_FILE, LOOK_FILE};
use dotwork_studio::catalog::{self, CommandKind};
use dotwork_studio::{
    normalize, AccessPolicy, BoardSession, CanvasInstanceId, CanvasSession, CommandEffect, CommandError, EditOrigin,
    ExpectedRev, FileSystemStore, ProjectStore, Rev, Roots, StoreError, Stored, Studio, SystemClock, Take, WorkspaceHost,
};
use serde_json::{json, Map, Value};

use crate::config::ServerConfig;
use crate::events::Hub;

/// Board commands this server answers that the shared catalog doesn't have (yet): name, summary,
/// read-only. A catalog command of the same name always wins.
pub const ADAPTER_COMMANDS: [(&str, &str, bool); 5] = [
    ("board.undo", "Undo the board's last step. Returns its name (undone) and the next undo and redo names.", false),
    ("board.redo", "Redo the board's last undone step. Returns its name (redone) and the next undo and redo names.", false),
    (
        "board.reload",
        "Read the board file again, dropping unsaved edits: after a conflict, to take the change on disk.",
        false,
    ),
    (
        "activity.revert",
        "Revert one activity entry (id) as the designer's own edit. Refused when the canvas it changed is gone or was replaced.",
        false,
    ),
    ("board.snapshot", "The board as GET /api/dotwork/snapshot answers it.", true),
];

fn adapter_command(name: &str) -> Option<(&'static str, &'static str, bool)> {
    ADAPTER_COMMANDS.iter().copied().find(|(known, _, _)| *known == name)
}

// MARK: - Calls and replies

/// A command call: `{command, params?, origin?, expectedRev?}` on the wire.
#[derive(Clone, Debug, PartialEq)]
pub struct CallRequest {
    pub command: String,
    /// Always an object.
    pub params: Value,
    pub origin: EditOrigin,
    /// `sha256:<hex>` or `"absent"`: see the crate's contract.
    pub expected_rev: Option<String>,
}

impl CallRequest {
    pub fn new(command: impl Into<String>, params: Value, origin: EditOrigin) -> CallRequest {
        CallRequest { command: command.into(), params, origin, expected_rev: None }
    }

    /// Reads the wire form. `origin` defaults to the designer; `params` to `{}`.
    pub fn from_json(body: &Value) -> Result<CallRequest, CallError> {
        let fields = body
            .as_object()
            .ok_or_else(|| CallError::bad_request("Send {command, params, origin}, like {\"command\": \"workspace.list\"}."))?;
        let command = fields
            .get("command")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|command| !command.is_empty())
            .ok_or_else(|| CallError::bad_request("Give command, like \"workspace.list\". app.commands lists them."))?
            .to_string();
        let params = match fields.get("params") {
            None | Some(Value::Null) => Value::Object(Map::new()),
            Some(params @ Value::Object(_)) => params.clone(),
            Some(_) => return Err(CallError::bad_request("params must be an object.")),
        };
        let origin = match fields.get("origin") {
            None | Some(Value::Null) => EditOrigin::Designer,
            Some(Value::String(word)) => EditOrigin::parse(word)
                .ok_or_else(|| CallError::bad_request(format!("origin must be designer or claude, not {word}.")))?,
            Some(_) => return Err(CallError::bad_request("origin must be designer or claude.")),
        };
        let expected_rev = match fields.get("expectedRev") {
            None | Some(Value::Null) => None,
            Some(Value::String(rev)) => Some(rev.clone()),
            Some(_) => return Err(CallError::bad_request("expectedRev must be a revision (sha256:...) or \"absent\".")),
        };
        Ok(CallRequest { command, params, origin, expected_rev })
    }
}

/// A refusal: `{ok: false, error, code}` on the wire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallError {
    /// `refused`, `conflict`, `not_found`, `denied`, `unreadable`, `bad_request` or `unavailable`.
    pub code: &'static str,
    pub message: String,
}

impl CallError {
    pub fn new(code: &'static str, message: impl Into<String>) -> CallError {
        CallError { code, message: message.into() }
    }

    /// The studio refused the command (its own sentence).
    pub fn refused(error: CommandError) -> CallError {
        CallError::new("refused", error.message)
    }

    pub fn refusal(message: impl Into<String>) -> CallError {
        CallError::new("refused", message)
    }

    pub fn bad_request(message: impl Into<String>) -> CallError {
        CallError::new("bad_request", message)
    }

    pub fn conflict(message: impl Into<String>) -> CallError {
        CallError::new("conflict", message)
    }

    pub fn not_found(message: impl Into<String>) -> CallError {
        CallError::new("not_found", message)
    }

    pub fn denied(message: impl Into<String>) -> CallError {
        CallError::new("denied", message)
    }

    pub fn unavailable(message: impl Into<String>) -> CallError {
        CallError::new("unavailable", message)
    }

    pub fn from_store(error: StoreError) -> CallError {
        let code = match &error {
            StoreError::NotFound(_) => "not_found",
            StoreError::Denied { .. } => "denied",
            StoreError::Conflict { .. } => "conflict",
            StoreError::BadRev(_) | StoreError::BadBlobId(_) => "bad_request",
            StoreError::Io { .. } => "unreadable",
            _ => "refused",
        };
        CallError::new(code, error.to_string())
    }

    pub fn to_json(&self) -> Value {
        json!({ "ok": false, "error": self.message, "code": self.code })
    }
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.code)
    }
}

impl std::error::Error for CallError {}

/// The board a call acted on, after it.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardState {
    pub path: PathBuf,
    pub rev: Option<String>,
    pub dirty: bool,
}

/// A command's answer: `{ok: true, result, effects, board?, rev?, dirty?}` on the wire.
#[derive(Clone, Debug, PartialEq)]
pub struct CallReply {
    pub result: Value,
    /// What the host (the browser's renderer) still has to do: `{effect: load_canvas, ...}`.
    pub effects: Vec<Value>,
    pub board: Option<BoardState>,
}

impl CallReply {
    pub fn to_json(&self) -> Value {
        let mut out = Map::new();
        out.insert("ok".into(), Value::Bool(true));
        out.insert("result".into(), self.result.clone());
        out.insert("effects".into(), Value::from(self.effects.clone()));
        if let Some(board) = &self.board {
            out.insert("board".into(), path_text(&board.path));
            out.insert("rev".into(), json!(board.rev));
            out.insert("dirty".into(), Value::Bool(board.dirty));
        }
        Value::Object(out)
    }
}

// MARK: - The host

type Job = Box<dyn FnOnce(&mut HostState) + Send + 'static>;

/// A handle on the studio thread. Clones share the one studio; the thread ends when the last
/// handle goes.
#[derive(Clone)]
pub struct StudioHost {
    jobs: mpsc::Sender<Job>,
    store: Arc<FileSystemStore>,
    roots: Roots,
    hub: Hub,
}

impl StudioHost {
    /// Starts the studio over `config`'s roots (roots only: nothing else is reachable), with
    /// dotwork-export's `.dotwork` loader and compiler, and the spice drawer when one is set.
    pub fn start(config: &ServerConfig, hub: Hub) -> Result<StudioHost, String> {
        let roots = Roots::new(config.roots.iter().cloned());
        let blob_root = config.blob_root.clone().unwrap_or_else(|| std::env::temp_dir().join("dotwork-blobs"));
        let store = Arc::new(FileSystemStore::new(roots.clone(), blob_root, AccessPolicy::RootsOnly));
        let (jobs, inbox) = mpsc::channel::<Job>();
        let (ready, started) = mpsc::sync_channel::<()>(1);
        let (actor_store, actor_roots, actor_hub) = (Arc::clone(&store), roots.clone(), hub.clone());
        let spices = config.spices_dir.clone();
        thread::Builder::new()
            .name("dotwork-studio".into())
            .spawn(move || {
                let shared: Arc<dyn ProjectStore> = actor_store.clone();
                let mut workspace =
                    WorkspaceHost::new(shared, actor_roots, AccessPolicy::RootsOnly, Arc::new(SystemClock)).with_native_export();
                if let Some(dir) = spices {
                    workspace = workspace.with_spices_dir(dir);
                }
                let mut state =
                    HostState { studio: Studio::new(workspace), store: actor_store, hub: actor_hub, external: HashMap::new() };
                let _ = ready.send(());
                for job in inbox {
                    // A job that panics loses only its own reply; the studio keeps answering.
                    let _ = panic::catch_unwind(AssertUnwindSafe(|| job(&mut state)));
                }
            })
            .map_err(|error| format!("Can't start the studio thread: {error}"))?;
        started.recv().map_err(|_| "The studio thread stopped while starting.".to_string())?;
        Ok(StudioHost { jobs, store, roots, hub })
    }

    /// Runs `job` on the studio thread and waits for its answer.
    fn run<R, F>(&self, job: F) -> Result<R, CallError>
    where
        R: Send + 'static,
        F: FnOnce(&mut HostState) -> R + Send + 'static,
    {
        let (answer, answered) = mpsc::sync_channel(1);
        self.jobs
            .send(Box::new(move |state: &mut HostState| {
                let _ = answer.send(job(state));
            }))
            .map_err(|_| CallError::unavailable("The studio has stopped."))?;
        answered.recv().map_err(|_| CallError::unavailable("The studio failed while answering; see the server's log."))
    }

    /// Answers one command (see the crate's contract).
    pub fn call(&self, request: CallRequest) -> Result<CallReply, CallError> {
        self.run(move |state| state.call(request))?
    }

    /// `GET /api/dotwork/snapshot`: the board (opened on first use) as it is in the studio now.
    pub fn snapshot(&self, board: &str) -> Result<Value, CallError> {
        let board = board.to_string();
        self.run(move |state| state.snapshot(&board))?
    }

    /// `POST /api/dotwork/revert`: puts back what one activity entry changed, as the designer.
    pub fn revert(&self, board: &str, id: &str) -> Result<CallReply, CallError> {
        self.call(CallRequest::new("activity.revert", json!({ "board": board, "id": id }), EditOrigin::Designer))
    }

    /// An entry inside a ZIP `.dotwork-board` (`skins/<id>/look.json`, `assets/...`, `preview.png`).
    pub fn embedded(&self, board: &str, entry: &str) -> Result<Vec<u8>, CallError> {
        let (board, entry) = (board.to_string(), entry.to_string());
        self.run(move |state| state.embedded(&board, &entry))?
    }

    /// A file for `GET /api/dotwork/file`, read through the store (inside the roots only). A
    /// hidden name below a root (`.git`, `.env`, `.workspace`) isn't served.
    pub fn read_file(&self, path: &str) -> Result<(PathBuf, Stored), CallError> {
        let path = absolute(path, "path")?;
        if hidden_below_root(&path, &self.roots.configured()) {
            return Err(CallError::denied(format!(
                "{} has a hidden name (starting with \".\") inside the workspace, and hidden files aren't served.",
                path.display()
            )));
        }
        let stored = self.store.read(&path).map_err(CallError::from_store)?;
        Ok((path, stored))
    }

    /// The configured roots.
    pub fn roots(&self) -> Vec<PathBuf> {
        self.roots.configured()
    }

    pub fn store(&self) -> Arc<FileSystemStore> {
        Arc::clone(&self.store)
    }

    pub fn hub(&self) -> &Hub {
        &self.hub
    }

    /// What the watcher should look at now.
    pub(crate) fn watch_set(&self) -> Result<WatchSet, CallError> {
        self.run(|state| state.watch_set())
    }

    /// What the watcher saw change.
    pub(crate) fn external_change(&self, change: ExternalChange) -> Result<(), CallError> {
        self.run(move |state| state.external_change(change))
    }
}

/// An open board, as the watcher checks it.
#[derive(Clone, Debug)]
pub(crate) struct WatchedBoard {
    pub path: PathBuf,
    /// The revision the session read or wrote.
    pub rev: Option<Rev>,
    /// A disk revision already reported and kept out (unsaved edits); `Some(None)`: deleted.
    pub external: Option<Option<Rev>>,
}

/// What the watcher looks at: open boards' files, the look folders their canvases show, and the
/// other projects open (folders, or single `.dotwork` files).
#[derive(Clone, Debug, Default)]
pub(crate) struct WatchSet {
    pub boards: Vec<WatchedBoard>,
    pub folders: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
}

impl WatchSet {
    /// Whether a changed path is already one of these (so the gallery doesn't report it twice).
    pub fn covers(&self, path: &Path) -> bool {
        self.boards.iter().any(|board| board.path == path)
            || self.files.iter().any(|file| file == path)
            || self.folders.iter().any(|folder| path.starts_with(folder))
    }
}

/// What changed on disk since the watcher last looked.
#[derive(Clone, Debug, Default)]
pub(crate) struct ExternalChange {
    /// Board files whose revision isn't the session's.
    pub boards: Vec<PathBuf>,
    /// Files inside watched folders, and watched single files.
    pub files: Vec<PathBuf>,
    /// Anything else in the roots (new, removed or changed).
    pub gallery: Vec<PathBuf>,
}

impl ExternalChange {
    pub fn is_empty(&self) -> bool {
        self.boards.is_empty() && self.files.is_empty() && self.gallery.is_empty()
    }
}

// MARK: - Helpers

fn path_text(path: &Path) -> Value {
    Value::from(path.display().to_string())
}

/// An absolute, lexically normal path from the wire.
fn absolute(text: &str, what: &str) -> Result<PathBuf, CallError> {
    let path = Path::new(text);
    if !path.is_absolute() {
        return Err(CallError::bad_request(format!("Give {what}, an absolute path, not {text:?}.")));
    }
    normalize(path).ok_or_else(|| CallError::bad_request(format!("Give {what}, an absolute path, not {text:?}.")))
}

/// Whether a name below the root that holds `path` starts with `.`. Lexically first, then where
/// both really are (a root reached through a link).
fn hidden_below_root(path: &Path, roots: &[PathBuf]) -> bool {
    let hidden = |rest: &Path| rest.components().any(|part| part.as_os_str().to_string_lossy().starts_with('.'));
    if let Some(rest) = roots.iter().find_map(|root| path.strip_prefix(root).ok()) {
        return hidden(rest);
    }
    let Ok(real) = std::fs::canonicalize(path) else { return false };
    roots
        .iter()
        .filter_map(|root| std::fs::canonicalize(root).ok())
        .find_map(|root| real.strip_prefix(&root).ok().map(Path::to_path_buf))
        .is_some_and(|rest| hidden(&rest))
}

fn find_board<'a>(studio: &'a Studio, path: &Path) -> Result<&'a BoardSession, CallError> {
    studio
        .boards()
        .iter()
        .find(|board| board.path() == Some(path))
        .ok_or_else(|| CallError::not_found(format!("{} isn't open.", path.display())))
}

fn board_in<'a>(studio: &'a mut Studio, path: &Path) -> Result<&'a mut BoardSession, CallError> {
    let wanted = path.display().to_string();
    studio.board_mut(Some(wanted.as_str())).map_err(CallError::refused)
}

/// What a file holds now: its revision, or `None` when there is no file.
fn read_rev(store: &dyn ProjectStore, path: &Path) -> Result<Option<Rev>, CallError> {
    match store.read(path) {
        Ok(stored) => Ok(Some(stored.rev)),
        Err(StoreError::NotFound(_)) => Ok(None),
        Err(error) => Err(CallError::from_store(error)),
    }
}

fn instances(board: &BoardSession) -> Vec<(String, CanvasInstanceId)> {
    board.canvases().iter().map(|canvas| (canvas.id().to_string(), canvas.instance())).collect()
}

/// What a host must do after canvases came or went (undo, redo, revert, reload): close the ones
/// gone, load the ones new (by instance, so a canvas replaced under the same id is both).
fn canvas_effects(name: &str, before: &[(String, CanvasInstanceId)], board: &BoardSession) -> Vec<Value> {
    let after = instances(board);
    let mut effects = Vec::new();
    for (id, instance) in before {
        if !after.iter().any(|(_, now)| now == instance) {
            effects.push(CommandEffect::CloseCanvas { board: name.to_string(), canvas: id.clone() }.to_json());
        }
    }
    for (id, instance) in &after {
        if !before.iter().any(|(_, then)| then == instance) {
            effects.push(CommandEffect::LoadCanvas { board: name.to_string(), canvas: id.clone(), wait: false }.to_json());
        }
    }
    effects
}

/// Publishes `{type: "changed", ...}` with the fields that aren't null.
fn changed(hub: &Hub, fields: Vec<(&str, Value)>) {
    let mut event = Map::new();
    event.insert("type".to_string(), Value::from("changed"));
    for (key, value) in fields {
        if !value.is_null() {
            event.insert(key.to_string(), value);
        }
    }
    hub.publish(Value::Object(event));
}

/// Commands that act on one board (and so take `board`).
fn board_scoped(command: &str) -> bool {
    match catalog::named(command) {
        Some(spec) => {
            matches!(spec.kind, CommandKind::Board | CommandKind::Studio)
                && !matches!(command, "app.status" | "app.commands" | "board.open" | "look.check")
        }
        None => adapter_command(command).is_some(),
    }
}

/// The file a command wrote or opened, for the change event.
fn changed_file(command: &str, result: &Value, board: Option<&Path>) -> Option<String> {
    match command {
        "board.save" | "board.reload" => board.map(|path| path.display().to_string()),
        "workspace.create" | "workspace.compile" | "workspace.open" | "board.open" => {
            result.get("path").and_then(Value::as_str).map(str::to_string)
        }
        _ => None,
    }
}

// MARK: - The studio thread's state

pub(crate) struct HostState {
    studio: Studio,
    store: Arc<FileSystemStore>,
    hub: Hub,
    /// Disk revisions an external edit left on boards with unsaved edits (`None`: deleted), kept
    /// out so nothing the designer did is lost.
    external: HashMap<PathBuf, Option<Rev>>,
}

impl HostState {
    fn call(&mut self, request: CallRequest) -> Result<CallReply, CallError> {
        let CallRequest { command, mut params, origin, expected_rev } = request;
        let expected = match expected_rev.as_deref() {
            None => None,
            Some(text) => Some(ExpectedRev::parse(Some(text)).map_err(|error| CallError::bad_request(error.to_string()))?),
        };
        let mut effects: Vec<Value> = Vec::new();
        let mut board_path = if board_scoped(&command) { self.target_board(&mut params, &mut effects)? } else { None };
        if let Some(expected) = &expected {
            let path = board_path.clone().ok_or_else(|| {
                CallError::bad_request("expectedRev is checked against a board: name it with params.board (its absolute path).")
            })?;
            if command != "board.save" {
                let session = find_board(&self.studio, &path)?;
                if !expected.admits(session.rev()) {
                    return Err(CallError::conflict(format!(
                        "{} is at {}, not expectedRev {expected}: it was saved or reloaded since you read it. Read /api/dotwork/snapshot again.",
                        path.display(),
                        session.rev().map_or("no revision", Rev::as_str)
                    )));
                }
            }
        }
        let in_catalog = catalog::named(&command).is_some();
        let save_path = board_path.clone().filter(|_| in_catalog && command == "board.save");
        let result = if let Some(path) = save_path {
            self.save(&path, expected)?
        } else if in_catalog || adapter_command(&command).is_none() {
            let reply = self.studio.call(origin, &command, &params).map_err(CallError::refused)?;
            effects.extend(reply.effects.iter().map(CommandEffect::to_json));
            reply.result
        } else {
            self.adapter(&command, &params, board_path.as_deref(), &mut effects)?
        };
        if matches!(command.as_str(), "board.open" | "workspace.open") {
            let is_board = command == "board.open" || result.get("kind").and_then(Value::as_str) == Some("board");
            if is_board {
                board_path = result.get("path").and_then(Value::as_str).map(PathBuf::from);
            }
        }
        let board = board_path.as_deref().and_then(|path| find_board(&self.studio, path).ok()).map(|session| BoardState {
            path: session.path().map(Path::to_path_buf).unwrap_or_default(),
            rev: session.rev().map(|rev| rev.as_str().to_string()),
            dirty: session.is_dirty(),
        });
        let read_only = match catalog::named(&command) {
            Some(spec) => spec.read_only,
            None => adapter_command(&command).is_some_and(|(_, _, read_only)| read_only),
        };
        if !read_only {
            changed(
                &self.hub,
                vec![
                    ("command", Value::from(command.as_str())),
                    ("origin", Value::from(origin.as_str())),
                    ("board", board_path.as_deref().map_or(Value::Null, path_text)),
                    ("canvas", params.get("canvas").cloned().unwrap_or(Value::Null)),
                    ("path", changed_file(&command, &result, board_path.as_deref()).map_or(Value::Null, Value::from)),
                    ("effects", if effects.is_empty() { Value::Null } else { Value::from(effects.clone()) }),
                ],
            );
        }
        Ok(CallReply { result, effects, board })
    }

    /// The board a board command acts on: `params.board` as an absolute path (normalized in
    /// `params`, and opened through the store on first use), as a name or file name of an open
    /// board, or the only open board.
    fn target_board(&mut self, params: &mut Value, effects: &mut Vec<Value>) -> Result<Option<PathBuf>, CallError> {
        let wanted = match params.get("board") {
            None | Some(Value::Null) => {
                let boards = self.studio.boards();
                return Ok(if boards.len() == 1 { boards[0].path().map(Path::to_path_buf) } else { None });
            }
            Some(Value::String(text)) => text.clone(),
            Some(_) => return Err(CallError::bad_request("board must be the board file's absolute path (or an open board's name).")),
        };
        if !Path::new(&wanted).is_absolute() {
            let found = self.studio.boards().iter().find(|board| {
                board.name() == wanted
                    || board.path().and_then(Path::file_name).is_some_and(|name| name.to_string_lossy() == wanted.as_str())
            });
            return Ok(found.and_then(|board| board.path().map(Path::to_path_buf)));
        }
        let path = absolute(&wanted, "board")?;
        params["board"] = path_text(&path);
        self.ensure_open(&path, effects)?;
        Ok(Some(path))
    }

    /// Opens a board through the store (inside the roots only) unless it is open. `true` when it
    /// opened now.
    fn ensure_open(&mut self, path: &Path, effects: &mut Vec<Value>) -> Result<bool, CallError> {
        if find_board(&self.studio, path).is_ok() {
            return Ok(false);
        }
        if read_rev(&*self.store, path)?.is_none() {
            return Err(CallError::not_found(format!("Nothing at {}.", path.display())));
        }
        self.studio.open_board(path).map_err(CallError::refused)?;
        effects.push(CommandEffect::OpenBoard { path: path.to_path_buf() }.to_json());
        Ok(true)
    }

    /// `board.save` over the revision expected: by default the one the session read, so a file
    /// someone else changed since is a conflict and nothing is written.
    fn save(&mut self, path: &Path, expected: Option<ExpectedRev>) -> Result<Value, CallError> {
        let session = board_in(&mut self.studio, path)?;
        let wanted = expected.unwrap_or_else(|| ExpectedRev::from_read(session.rev().cloned()));
        let disk = read_rev(&*self.store, path)?;
        if !wanted.admits(disk.as_ref()) {
            let found = disk.as_ref().map_or_else(|| "no file".to_string(), Rev::to_string);
            let over = disk.as_ref().map_or_else(|| "absent".to_string(), Rev::to_string);
            return Err(CallError::conflict(format!(
                "{} changed on disk since this board read it (found {found}, expected {wanted}). Nothing was written: reload the board (board.reload) to take that change, or save over it with expectedRev {over}.",
                path.display()
            )));
        }
        let saved = session.save_as(path, wanted).map_err(CallError::refused)?;
        let rev = session.rev().map(|rev| rev.as_str().to_string());
        self.external.remove(path);
        Ok(json!({ "path": saved.display().to_string(), "rev": rev }))
    }

    /// The board commands the catalog doesn't have.
    fn adapter(&mut self, command: &str, params: &Value, board: Option<&Path>, effects: &mut Vec<Value>) -> Result<Value, CallError> {
        let Some(path) = board.map(Path::to_path_buf) else {
            return Err(CallError::refusal(if self.studio.boards().is_empty() {
                "No board is open. Name one with board, its absolute path."
            } else {
                "Say which board with board, its absolute path."
            }));
        };
        if command == "board.snapshot" {
            let session = find_board(&self.studio, &path)?;
            return Ok(snapshot_json(session, &*self.store, self.external.get(&path)));
        }
        let session = board_in(&mut self.studio, &path)?;
        let name = session.name();
        let before = instances(session);
        let result = match command {
            "board.undo" => {
                let undone = session.undo();
                json!({ "undone": undone, "undo": session.undo_name(), "redo": session.redo_name() })
            }
            "board.redo" => {
                let redone = session.redo();
                json!({ "redone": redone, "undo": session.undo_name(), "redo": session.redo_name() })
            }
            "board.reload" => {
                session.reload().map_err(CallError::refused)?;
                json!({ "path": path.display().to_string(), "rev": session.rev().map(Rev::as_str) })
            }
            "activity.revert" => {
                let id = params
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| CallError::bad_request("Give id, the activity entry to revert."))?;
                session.revert(id).map_err(CallError::refused)?;
                json!({ "reverted": id })
            }
            other => return Err(CallError::refusal(format!("No command {other}. app.commands lists them."))),
        };
        effects.extend(canvas_effects(&name, &before, session));
        if command == "board.reload" {
            self.external.remove(&path);
        }
        Ok(result)
    }

    fn snapshot(&mut self, board: &str) -> Result<Value, CallError> {
        let path = absolute(board, "board")?;
        let opened = self.ensure_open(&path, &mut Vec::new())?;
        let session = find_board(&self.studio, &path)?;
        let mut out = snapshot_json(session, &*self.store, self.external.get(&path));
        out["opened"] = Value::Bool(opened);
        Ok(out)
    }

    fn embedded(&mut self, board: &str, entry: &str) -> Result<Vec<u8>, CallError> {
        let path = absolute(board, "board")?;
        self.ensure_open(&path, &mut Vec::new())?;
        let session = find_board(&self.studio, &path)?;
        let bytes = if entry == "preview.png" {
            session.preview_png().map(<[u8]>::to_vec)
        } else {
            session.embedded_files().get(entry).cloned()
        };
        bytes.ok_or_else(|| CallError::not_found(format!("{} holds no {entry}.", path.display())))
    }

    // MARK: Watching

    fn watch_set(&self) -> WatchSet {
        let mut set = WatchSet::default();
        for board in self.studio.boards() {
            if let Some(path) = board.path() {
                set.boards.push(WatchedBoard {
                    path: path.to_path_buf(),
                    rev: board.rev().cloned(),
                    external: self.external.get(path).cloned(),
                });
            }
            for canvas in board.canvases() {
                if let Some(folder) = canvas.look_folder() {
                    if !set.folders.iter().any(|known| known.as_path() == folder) {
                        set.folders.push(folder.to_path_buf());
                    }
                }
            }
        }
        for project in self.studio.projects() {
            if project.file == project.path {
                set.files.push(project.path.clone());
            } else if !set.folders.contains(&project.path) {
                set.folders.push(project.path.clone());
            }
        }
        set
    }

    fn external_change(&mut self, change: ExternalChange) {
        // Board files: reload a clean board; keep a board with unsaved edits as it is.
        for path in &change.boards {
            let Ok(disk) = read_rev(&*self.store, path) else { continue };
            let Ok(session) = board_in(&mut self.studio, path) else { continue };
            if disk.as_ref() == session.rev() {
                self.external.remove(path);
                continue;
            }
            if self.external.get(path) == Some(&disk) {
                continue;
            }
            let name = session.name();
            if session.is_dirty() || disk.is_none() {
                changed(
                    &self.hub,
                    vec![
                        ("board", path_text(path)),
                        ("path", path_text(path)),
                        ("external", Value::Bool(true)),
                        ("conflict", Value::Bool(true)),
                        ("deleted", Value::Bool(disk.is_none())),
                        ("diskRev", json!(disk.as_ref().map(Rev::as_str))),
                    ],
                );
                self.external.insert(path.clone(), disk);
                continue;
            }
            let before = instances(session);
            match session.reload() {
                Ok(()) => {
                    let effects = canvas_effects(&name, &before, session);
                    let rev = session.rev().map(|rev| rev.as_str().to_string());
                    self.external.remove(path);
                    changed(
                        &self.hub,
                        vec![
                            ("command", Value::from("board.reload")),
                            ("board", path_text(path)),
                            ("path", path_text(path)),
                            ("external", Value::Bool(true)),
                            ("rev", json!(rev)),
                            ("effects", Value::from(effects)),
                        ],
                    );
                }
                Err(error) => changed(
                    &self.hub,
                    vec![
                        ("board", path_text(path)),
                        ("path", path_text(path)),
                        ("external", Value::Bool(true)),
                        ("error", Value::from(error.message)),
                    ],
                ),
            }
        }
        // Look folders: reload the canvases showing them, keeping their dial values.
        if !change.files.is_empty() {
            let boards: Vec<PathBuf> = self.studio.boards().iter().filter_map(|board| board.path().map(Path::to_path_buf)).collect();
            for board_path in boards {
                let Ok(session) = board_in(&mut self.studio, &board_path) else { continue };
                let name = session.name();
                let hits: Vec<(String, Vec<String>, PathBuf)> = session
                    .canvases()
                    .iter()
                    .filter_map(|canvas| {
                        let folder = canvas.look_folder()?;
                        let inside: Vec<&PathBuf> = change.files.iter().filter(|file| file.starts_with(folder)).collect();
                        let first = (*inside.first()?).clone();
                        let names = inside
                            .iter()
                            .filter_map(|file| file.strip_prefix(folder).ok())
                            .map(|rest| rest.display().to_string())
                            .collect();
                        Some((canvas.id().to_string(), names, first))
                    })
                    .collect();
                for (canvas, names, first) in hits {
                    if session.reload_canvas(&canvas, &names).is_err() {
                        continue;
                    }
                    let effect = CommandEffect::ReloadCanvas { board: name.clone(), canvas: canvas.clone(), wait: false }.to_json();
                    changed(
                        &self.hub,
                        vec![
                            ("board", path_text(&board_path)),
                            ("canvas", Value::from(canvas)),
                            ("path", path_text(&first)),
                            ("files", json!(names)),
                            ("external", Value::Bool(true)),
                            ("effects", Value::from(vec![effect])),
                        ],
                    );
                }
            }
            // Other projects open (looks, skins, books, .dotwork): read them again.
            let reopen: Vec<PathBuf> = self
                .studio
                .projects()
                .iter()
                .filter(|project| change.files.iter().any(|file| file.starts_with(&project.path)))
                .map(|project| project.path.clone())
                .collect();
            for path in reopen {
                let outcome = self.studio.call(EditOrigin::Designer, "workspace.open", &json!({ "path": path.display().to_string() }));
                changed(
                    &self.hub,
                    vec![
                        ("command", Value::from("workspace.open")),
                        ("path", path_text(&path)),
                        ("external", Value::Bool(true)),
                        ("error", outcome.err().map_or(Value::Null, |error| Value::from(error.message))),
                    ],
                );
            }
        }
        // Anything else in the roots: the gallery changed.
        if let Some(first) = change.gallery.first() {
            let paths: Vec<String> = change.gallery.iter().take(20).map(|path| path.display().to_string()).collect();
            changed(
                &self.hub,
                vec![
                    ("path", path_text(first)),
                    ("paths", json!(paths)),
                    ("gallery", Value::Bool(true)),
                    ("external", Value::Bool(true)),
                ],
            );
        }
    }
}

// MARK: - Snapshots

/// The board as the studio holds it now (see the crate's contract).
fn snapshot_json(session: &BoardSession, store: &dyn ProjectStore, external: Option<&Option<Rev>>) -> Value {
    let board: Value = serde_json::from_str(&session.to_json()).unwrap_or(Value::Null);
    let mut activity = session.activity().list(None).unwrap_or_else(|_| json!({ "entries": [], "cursor": "0" }));
    if let Some(entries) = activity.get_mut("entries").and_then(Value::as_array_mut) {
        for entry in entries.iter_mut() {
            let facts = entry
                .get("id")
                .and_then(Value::as_str)
                .and_then(|id| session.activity().entry(id))
                .map(|known| (known.can_revert, known.date));
            if let Some((can_revert, date)) = facts {
                entry["canRevert"] = Value::Bool(can_revert);
                entry["date"] = json!(date);
            }
        }
    }
    let external = match external {
        None => Value::Null,
        Some(rev) => json!({ "rev": rev.as_ref().map(Rev::as_str), "deleted": rev.is_none() }),
    };
    let canvases: Vec<Value> = session.canvases().iter().map(|canvas| canvas_json(session, canvas, store)).collect();
    let embedded: Vec<String> = session.embedded_files().keys().cloned().collect();
    let mut out = Map::new();
    out.insert("ok".into(), Value::Bool(true));
    out.insert("board".into(), board);
    out.insert("path".into(), json!(session.path().map(|path| path.display().to_string())));
    out.insert("name".into(), Value::from(session.name()));
    out.insert("rev".into(), json!(session.rev().map(Rev::as_str)));
    out.insert("dirty".into(), Value::Bool(session.is_dirty()));
    out.insert("archive".into(), Value::Bool(session.is_archive()));
    out.insert("embedded".into(), json!(embedded));
    out.insert("preview".into(), Value::Bool(session.preview_png().is_some()));
    out.insert("external".into(), external);
    out.insert("showing".into(), Value::from(session.page_id()));
    out.insert("selected".into(), json!(session.selected()));
    out.insert("pages".into(), Value::from(session.pages_json()));
    out.insert("undo".into(), json!(session.undo_name()));
    out.insert("redo".into(), json!(session.redo_name()));
    out.insert("activity".into(), activity.get("entries").cloned().unwrap_or_else(|| json!([])));
    out.insert("activityCursor".into(), activity.get("cursor").cloned().unwrap_or(Value::Null));
    out.insert("canvases".into(), Value::from(canvases));
    out.insert("errors".into(), json!(session.errors()));
    Value::Object(out)
}

/// One canvas: how `board.list` describes it, plus what it reads (`lookFolder`,
/// `referencedPaths`, or `embedded` for a `bundle:` look), its logs, node graph, dials, layers,
/// holds and takes.
fn canvas_json(session: &BoardSession, canvas: &CanvasSession, store: &dyn ProjectStore) -> Value {
    let mut out = match canvas.describe(session.selected()) {
        Value::Object(fields) => fields,
        _ => Map::new(),
    };
    let mut referenced: Vec<String> = Vec::new();
    if let Some(id) = canvas.spec().embedded_look_id() {
        out.insert(
            "embedded".into(),
            json!({ "id": id, "look": format!("skins/{id}/{LOOK_FILE}"), "graph": format!("skins/{id}/{GRAPH_FILE}") }),
        );
    } else if let Some(folder) = canvas.look_folder() {
        out.insert("lookFolder".into(), path_text(folder));
        let present: Vec<String> = store
            .list(folder)
            .map(|entries| entries.into_iter().filter(|entry| !entry.is_dir).map(|entry| entry.name).collect())
            .unwrap_or_default();
        referenced.push(folder.join(LOOK_FILE).display().to_string());
        if present.iter().any(|name| name == GRAPH_FILE) {
            referenced.push(folder.join(GRAPH_FILE).display().to_string());
        }
        for output in canvas.look().map(|look| look.outputs.as_slice()).unwrap_or_default() {
            if let Some(entry) = normalize(&folder.join(&output.entry)).filter(|entry| entry.starts_with(folder)) {
                let text = entry.display().to_string();
                if !referenced.contains(&text) {
                    referenced.push(text);
                }
            }
        }
    }
    out.insert("referencedPaths".into(), json!(referenced));
    out.insert("logs".into(), canvas.logs_json(None, 100).get("lines").cloned().unwrap_or_else(|| json!([])));
    out.insert("graph".into(), canvas.graph_json().unwrap_or(Value::Null));
    out.insert("dials".into(), canvas.dials_json());
    out.insert("layers".into(), canvas.layers_json());
    out.insert("held".into(), json!(canvas.held()));
    out.insert("deferred".into(), Value::Object(canvas.deferred().clone()));
    out.insert("takes".into(), Value::from(canvas.takes().iter().map(Take::to_json).collect::<Vec<_>>()));
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_read_from_the_wire() {
        let call = CallRequest::from_json(&json!({ "command": "dials.set", "params": { "canvas": "c1" }, "origin": "claude" })).unwrap();
        assert_eq!((call.command.as_str(), call.origin), ("dials.set", EditOrigin::Claude));
        let bare = CallRequest::from_json(&json!({ "command": "app.status" })).unwrap();
        assert_eq!((bare.params, bare.origin, bare.expected_rev), (json!({}), EditOrigin::Designer, None));
        for bad in [json!([]), json!({}), json!({ "command": "" }), json!({ "command": "x", "params": [] }), json!({ "command": "x", "origin": "robot" })] {
            assert_eq!(CallRequest::from_json(&bad).unwrap_err().code, "bad_request", "{bad}");
        }
    }

    #[test]
    fn hidden_names_count_only_below_a_root() {
        let roots = vec![PathBuf::from("/work/.cache/root")];
        assert!(!hidden_below_root(Path::new("/work/.cache/root/look/look.json"), &roots));
        assert!(hidden_below_root(Path::new("/work/.cache/root/.git/config"), &roots));
        assert!(hidden_below_root(Path::new("/work/.cache/root/look/.env"), &roots));
    }

    #[test]
    fn adapter_commands_never_shadow_the_catalog() {
        for (name, _, _) in ADAPTER_COMMANDS {
            assert!(catalog::named(name).is_none(), "{name} is in the catalog now: drop it here");
            assert!(board_scoped(name));
        }
        assert!(board_scoped("dials.set") && board_scoped("apply_mutations"));
        assert!(!board_scoped("workspace.list") && !board_scoped("board.open") && !board_scoped("app.status"));
    }
}
