//! An open board (LayerThing's BoardModel and BoardActions): its pages, canvases, selection, view,
//! undo/redo and activity, read and written through a [`ProjectStore`].
//!
//! - Canvas ids are `c<n>`, never one the board has used this session, even for a canvas closed
//!   since; page ids are `p<n>` on the same rule.
//! - Undo and Revert act on canvas *instances* ([`CanvasInstanceId`]), so neither ever touches a
//!   different canvas that later took a closed one's id. Closed canvases are kept while an undo step
//!   or an activity entry can still bring them back, and dropped after.
//! - [`BoardSession::save`] writes at the revision the board was read at
//!   ([`ExpectedRev`](crate::ExpectedRev)): a file changed by someone else since is a conflict, never
//!   overwritten.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use dotwork_schema::{Board, CanvasSpec, OutputKind, PageSpec, SizePreset, Viewport, GRAPH_FILE, LOOK_FILE};
use serde_json::{json, Map, Value};

use crate::activity::{revertible, ActivityInverse, ActivityKind, ActivityLog, ActivityRecord};
use crate::canvas::{check_values_against, CanvasSession, CanvasStatus, Journal, LoadedLook, RollOutcome, Take};
use crate::clock::Clock;
use crate::error::CommandError;
use crate::ids::CanvasInstanceId;
use crate::origin::EditOrigin;
use crate::project::{is_zip, EmbeddedBoardPackage};
use crate::store::{normalize, ExpectedRev, ProjectStore, Rev, StoreError};
use crate::undo::{UndoAction, UndoStack};

/// Default size for a `url` canvas: a laptop browser window.
pub const WEB_PAGE_SIZE: [f64; 2] = [1440.0, 900.0];
/// Default size for a look canvas whose look prefers no size preset (LayerThing's setting default).
pub const NEW_CANVAS_SIZE: [f64; 2] = [1080.0, 1080.0];
/// Gap between a new canvas and the rightmost one on its page.
pub const GAP: f64 = 100.0;

fn default_viewport() -> Viewport {
    Viewport::new(vec![0.0, 0.0], 0.5)
}

/// What `canvas.spawn` (or the designer's New Canvas) asks for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpawnRequest {
    /// Look folder (or its look.json), absolute or relative to the board file.
    pub look: Option<String>,
    pub url: Option<String>,
    pub output: Option<String>,
    pub preset: Option<String>,
    pub size: Option<Vec<f64>>,
    pub position: Option<Vec<f64>>,
    pub dials: Option<Map<String, Value>>,
    /// Page id or name. Missing means the showing page.
    pub page: Option<String>,
    /// Select the new canvas and show its page; otherwise it's marked new (Claude's spawns).
    pub select: bool,
}

/// One open board.
pub struct BoardSession {
    store: Arc<dyn ProjectStore>,
    clock: Arc<dyn Clock>,
    path: Option<PathBuf>,
    rev: Option<Rev>,
    pages: Vec<PageSpec>,
    page_id: String,
    viewport: Viewport,
    needs_fit: bool,
    unknown: Map<String, Value>,
    canvases: Vec<CanvasSession>,
    closed: HashMap<CanvasInstanceId, CanvasSession>,
    selected: Option<String>,
    used_ids: HashSet<String>,
    used_page_ids: HashSet<String>,
    activity: ActivityLog,
    undo: UndoStack,
    dirty: bool,
    /// `true` when this board was opened as (or carries) a single-file ZIP `.layerthing` archive.
    is_archive: bool,
    /// Optional root `preview.png` stored inside a ZIP `.layerthing` archive.
    preview_png: Option<Vec<u8>>,
    /// Embedded `skins/<id>/...` and `assets/...` files carried by a ZIP `.layerthing` archive.
    embedded_files: BTreeMap<String, Vec<u8>>,
}

impl BoardSession {
    /// Reads a board file (plain JSON or single-file ZIP `.layerthing` archive) through the store.
    pub fn open(store: Arc<dyn ProjectStore>, clock: Arc<dyn Clock>, path: &Path) -> Result<BoardSession, CommandError> {
        let path = normalize(path)
            .ok_or_else(|| CommandError::new(format!("A board path must be absolute, not {}", path.display())))?;
        let stored = store.read(&path).map_err(|error| CommandError::new(error.to_string()))?;
        let (board, package) = decode_board_bytes(&stored.bytes)
            .map_err(|error| CommandError::new(format!("Can't read {}: {error}", path.display())))?;
        Ok(BoardSession::from_board_package(store, clock, Some(path), Some(stored.rev), board, package))
    }

    /// A new board with no file yet.
    pub fn untitled(store: Arc<dyn ProjectStore>, clock: Arc<dyn Clock>) -> BoardSession {
        BoardSession::from_board(store, clock, None, None, Board::new(Vec::new(), None))
    }

    /// A session over a board already read (and parsed) at `rev`.
    pub(crate) fn from_board(
        store: Arc<dyn ProjectStore>,
        clock: Arc<dyn Clock>,
        path: Option<PathBuf>,
        rev: Option<Rev>,
        board: Board,
    ) -> BoardSession {
        BoardSession::from_board_package(store, clock, path, rev, board, None)
    }

    /// A session over a board and optional embedded ZIP `.layerthing` package already read at `rev`.
    pub(crate) fn from_board_package(
        store: Arc<dyn ProjectStore>,
        clock: Arc<dyn Clock>,
        path: Option<PathBuf>,
        rev: Option<Rev>,
        board: Board,
        package: Option<EmbeddedBoardPackage>,
    ) -> BoardSession {
        let pages = pages_of(&board);
        let showing = pages.iter().find(|page| Some(&page.id) == board.page.as_ref()).unwrap_or(&pages[0]).clone();
        let is_archive = package.is_some();
        let (preview_png, embedded_files) = match package {
            Some(pkg) => (pkg.preview_png, pkg.entries),
            None => (None, BTreeMap::new()),
        };
        let mut session = BoardSession {
            store,
            clock,
            path,
            rev,
            used_page_ids: pages.iter().map(|page| page.id.clone()).collect(),
            page_id: showing.id.clone(),
            viewport: showing.viewport.clone().unwrap_or_else(default_viewport),
            needs_fit: showing.viewport.is_none(),
            pages,
            unknown: board.unknown.clone(),
            canvases: Vec::new(),
            closed: HashMap::new(),
            selected: None,
            used_ids: HashSet::new(),
            activity: ActivityLog::new(),
            undo: UndoStack::default(),
            dirty: false,
            is_archive,
            preview_png,
            embedded_files,
        };
        for spec in board.canvases {
            let canvas = session.make_canvas(spec);
            session.canvases.push(canvas);
        }
        session.dirty = false;
        session
    }

    // MARK: - Reading

    /// The board file, `None` while untitled.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The revision the board was last read or written at.
    pub fn rev(&self) -> Option<&Rev> {
        self.rev.as_ref()
    }

    /// The board file's folder: look paths in the file are relative to it.
    pub fn folder(&self) -> Option<PathBuf> {
        self.path.as_ref().and_then(|path| path.parent()).map(Path::to_path_buf)
    }

    /// The file name without its extension, or "Untitled".
    pub fn name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|path| path.file_stem())
            .map_or_else(|| "Untitled".to_string(), |stem| stem.to_string_lossy().into_owned())
    }

    pub fn canvases(&self) -> &[CanvasSession] {
        &self.canvases
    }

    pub fn canvas(&self, id: &str) -> Option<&CanvasSession> {
        self.canvases.iter().find(|canvas| canvas.id() == id)
    }

    pub fn pages(&self) -> &[PageSpec] {
        &self.pages
    }

    /// The page that's showing.
    pub fn page_id(&self) -> &str {
        &self.page_id
    }

    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn activity(&self) -> &ActivityLog {
        &self.activity
    }

    /// Something the board file stores changed since it was read or saved.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Whether this board is stored as a single-file ZIP `.layerthing` archive.
    pub fn is_archive(&self) -> bool {
        self.is_archive || !self.embedded_files.is_empty() || self.preview_png.is_some()
    }

    /// Root `preview.png` bytes carried by a ZIP `.layerthing` archive, when present.
    pub fn preview_png(&self) -> Option<&[u8]> {
        self.preview_png.as_deref()
    }

    /// Updates or clears the root `preview.png` thumbnail (enabling ZIP archive saving when set).
    pub fn set_preview_png(&mut self, png: Option<Vec<u8>>) {
        self.preview_png = png;
        if self.preview_png.is_some() {
            self.is_archive = true;
        }
        self.dirty = true;
    }

    /// Embedded `skins/<id>/...` and `assets/...` entries carried by a ZIP `.layerthing` archive.
    pub fn embedded_files(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.embedded_files
    }

    /// Embeds a skin file at `skins/<skin_id>/<rel_path>` inside this `.layerthing` project archive.
    pub fn embed_skin_file(&mut self, skin_id: &str, rel_path: &str, bytes: Vec<u8>) {
        self.embedded_files
            .insert(format!("skins/{skin_id}/{rel_path}"), bytes);
        self.is_archive = true;
        self.dirty = true;
    }

    /// Embeds an asset file at `assets/<rel_path>` inside this `.layerthing` project archive.
    pub fn embed_asset(&mut self, rel_path: &str, bytes: Vec<u8>) {
        self.embedded_files
            .insert(format!("assets/{rel_path}"), bytes);
        self.is_archive = true;
        self.dirty = true;
    }

    pub fn undo_name(&self) -> Option<&str> {
        self.undo.undo_name()
    }

    pub fn redo_name(&self) -> Option<&str> {
        self.undo.redo_name()
    }

    pub(crate) fn now(&self) -> f64 {
        self.clock.now()
    }

    /// How many closed canvases the board still keeps for undo and Revert.
    pub fn closed_count(&self) -> usize {
        self.closed.len()
    }

    /// A page by id, or by name when no id matches.
    pub fn find_page(&self, wanted: &str) -> Option<&PageSpec> {
        self.pages.iter().find(|page| page.id == wanted).or_else(|| self.pages.iter().find(|page| page.name == wanted))
    }

    /// `No page x. Pages: p1 (Looks), p2 (Rolls)`.
    pub fn no_page(&self, wanted: &str) -> CommandError {
        let pages: Vec<String> = self.pages.iter().map(|page| format!("{} ({})", page.id, page.name)).collect();
        CommandError::new(format!("No page {wanted}. Pages: {}", pages.join(", ")))
    }

    fn canvas_ids(&self) -> String {
        let ids: Vec<&str> = self.canvases.iter().map(CanvasSession::id).collect();
        if ids.is_empty() {
            "none".to_string()
        } else {
            ids.join(", ")
        }
    }

    /// `Give a canvas id. Canvases: c1, c2`.
    pub fn give_canvas(&self) -> CommandError {
        CommandError::new(format!("Give a canvas id. Canvases: {}", self.canvas_ids()))
    }

    fn index(&self, id: &str) -> Result<usize, CommandError> {
        self.canvases
            .iter()
            .position(|canvas| canvas.id() == id)
            .ok_or_else(|| CommandError::new(format!("No canvas {id}. Canvases: {}", self.canvas_ids())))
    }

    /// The canvas, or `No canvas x. Canvases: ...`.
    pub fn require(&self, id: &str) -> Result<&CanvasSession, CommandError> {
        self.index(id).map(|index| &self.canvases[index])
    }

    fn canvases_on(&self, page: &str) -> impl Iterator<Item = &CanvasSession> + '_ {
        let page = page.to_string();
        self.canvases.iter().filter(move |canvas| canvas.spec().page.as_deref() == Some(page.as_str()))
    }

    // MARK: - Canvases from specs

    /// Where a look path in the board file points.
    fn resolve_look(&self, path: &str) -> Option<PathBuf> {
        let given = Path::new(path);
        let joined = if given.is_absolute() { given.to_path_buf() } else { self.folder()?.join(given) };
        normalize(&joined)
    }

    /// A board entry as a canvas: its page checked, its look read through the store. A look that
    /// doesn't read makes a failed canvas, logged.
    fn make_canvas(&mut self, mut spec: CanvasSpec) -> CanvasSession {
        if !spec.page.as_ref().is_some_and(|page| self.pages.iter().any(|known| &known.id == page)) {
            spec.page = Some(self.pages[0].id.clone());
        }
        let (folder, loaded) = if let Some(skin_id) = spec.embedded_look_id() {
            (None, Some(load_embedded_look(&self.embedded_files, skin_id)))
        } else {
            match spec.look.clone() {
                None => (None, None),
                Some(path) => match self.resolve_look(&path) {
                    Some(folder) => {
                        let loaded = load_look(self.store.as_ref(), &folder);
                        (Some(folder), Some(loaded))
                    }
                    None => (None, Some(Err(format!("Can't read {path}/{LOOK_FILE}: the board has no folder yet.")))),
                },
            }
        };
        self.used_ids.insert(spec.id.clone());
        let mut journal = Journal::new(self.clock.now());
        let canvas = CanvasSession::new(spec, folder, loaded, &mut journal);
        self.commit(journal, canvas.id(), canvas.instance());
        canvas
    }

    /// An id no canvas on this board has had, even ones closed since.
    pub fn next_canvas_id(&self) -> String {
        let mut n = self.canvases.len() + 1;
        while self.used_ids.contains(&format!("c{n}")) || self.canvases.iter().any(|canvas| canvas.id() == format!("c{n}")) {
            n += 1;
        }
        format!("c{n}")
    }

    /// Right of the rightmost canvas on a page (the showing one unless named), top-aligned with it.
    pub fn next_position(&self, page: Option<&str>) -> Vec<f64> {
        let page = page.unwrap_or(&self.page_id);
        let right = self.canvases_on(page).max_by(|a, b| {
            (a.spec().x() + a.spec().width()).total_cmp(&(b.spec().x() + b.spec().width()))
        });
        match right {
            Some(canvas) => vec![canvas.spec().x() + canvas.spec().width() + GAP, canvas.spec().y()],
            None => vec![0.0, 0.0],
        }
    }

    // MARK: - Journal

    /// Registers and logs what a canvas edit asked for.
    fn commit(&mut self, journal: Journal, canvas_id: &str, instance: CanvasInstanceId) {
        for pending in journal.undo {
            let coalescing = pending.coalesce.map(|keys| (instance, keys));
            self.undo.register_canvas(pending.name, pending.action, coalescing, journal.now);
        }
        for record in journal.activity {
            let can_revert = record.inverse.is_some();
            let replaying = self.undo.is_replaying();
            self.activity.record(record, canvas_id, Some(instance), journal.now, can_revert, replaying);
        }
        if journal.dirty {
            self.dirty = true;
        }
    }

    /// Runs an edit on one canvas and commits what it asked for.
    pub(crate) fn with_canvas<R>(
        &mut self,
        id: &str,
        edit: impl FnOnce(&mut CanvasSession, &mut Journal) -> R,
    ) -> Result<R, CommandError> {
        let index = self.index(id)?;
        let mut journal = Journal::new(self.clock.now());
        let result = edit(&mut self.canvases[index], &mut journal);
        let (canvas_id, instance) = (self.canvases[index].id().to_string(), self.canvases[index].instance());
        self.commit(journal, &canvas_id, instance);
        Ok(result)
    }

    /// An undo step's edit on a canvas instance, on the board or closed. Shows it when on the board.
    fn with_instance(&mut self, instance: CanvasInstanceId, edit: impl FnOnce(&mut CanvasSession, &mut Journal)) {
        let mut journal = Journal::new(self.clock.now());
        let (id, on_board) = if let Some(canvas) = self.canvases.iter_mut().find(|canvas| canvas.instance() == instance) {
            edit(canvas, &mut journal);
            (canvas.id().to_string(), true)
        } else if let Some(canvas) = self.closed.get_mut(&instance) {
            edit(canvas, &mut journal);
            (canvas.id().to_string(), false)
        } else {
            return;
        };
        self.commit(journal, &id, instance);
        if on_board {
            self.reveal(&id);
        }
    }

    /// Canvases came or went: recompute Revert, and drop closed canvases nothing can bring back.
    fn after_change(&mut self) {
        let on_board: HashMap<String, CanvasInstanceId> =
            self.canvases.iter().map(|canvas| (canvas.id().to_string(), canvas.instance())).collect();
        let closed: HashSet<CanvasInstanceId> = self.closed.keys().copied().collect();
        self.activity.refresh_revertability(|inverse, canvas_id, target| {
            revertible(inverse, target, on_board.get(canvas_id).copied(), target.is_some_and(|t| closed.contains(&t)))
        });
        let keep: HashSet<CanvasInstanceId> =
            self.undo.referenced_instances().chain(self.activity.referenced_instances()).collect();
        self.closed.retain(|instance, _| keep.contains(instance));
    }

    // MARK: - Pages

    /// Show another page. The page being left keeps its view; a canvas selected there is deselected.
    /// Looking around isn't an edit, so this isn't undoable.
    pub fn show_page(&mut self, id: &str) {
        if id == self.page_id {
            return;
        }
        let Some(next) = self.pages.iter().find(|page| page.id == id).cloned() else { return };
        self.stash_viewport();
        self.page_id = next.id.clone();
        self.viewport = next.viewport.clone().unwrap_or_else(default_viewport);
        self.needs_fit = next.viewport.is_none();
        if let Some(selected) = self.selected.clone() {
            if self.canvas(&selected).is_none_or(|canvas| canvas.spec().page.as_deref() != Some(id)) {
                self.selected = None;
            }
        }
    }

    fn stash_viewport(&mut self) {
        let viewport = (!self.needs_fit).then(|| self.viewport.clone());
        if let Some(page) = self.pages.iter_mut().find(|page| page.id == self.page_id) {
            page.viewport = viewport;
        }
    }

    /// The view settled somewhere new. Not an edit (no undo, not dirty), but the file keeps it.
    pub fn set_viewport(&mut self, viewport: Viewport) {
        self.viewport = viewport;
        self.needs_fit = false;
    }

    /// Add a page after the others: "Page 2", "Page 3" unless named. Undo deletes it again.
    pub fn add_page(&mut self, name: Option<&str>, show: bool, origin: EditOrigin) -> PageSpec {
        let mut n = self.pages.len() + 1;
        while self.used_page_ids.contains(&format!("p{n}")) {
            n += 1;
        }
        let id = format!("p{n}");
        self.used_page_ids.insert(id.clone());
        let mut title = name.map(|name| name.trim().to_string()).unwrap_or_default();
        if title.is_empty() {
            let mut k = self.pages.len() + 1;
            while self.pages.iter().any(|page| page.name == format!("Page {k}")) {
                k += 1;
            }
            title = format!("Page {k}");
        }
        let page = PageSpec::new(id.clone(), title);
        self.pages.push(page.clone());
        self.undo.register_board(origin.undo_name("Add Page"), UndoAction::RemovePage { page: id.clone(), origin });
        if show {
            self.show_page(&id);
        }
        self.dirty = true;
        page
    }

    /// Delete a page and close its canvases. The last page stays. Undo puts both back.
    pub fn remove_page(&mut self, id: &str, origin: EditOrigin) -> bool {
        let Some(index) = self.pages.iter().position(|page| page.id == id) else { return false };
        if self.pages.len() < 2 {
            return false;
        }
        let was_showing = self.page_id == id;
        if was_showing {
            self.stash_viewport();
        }
        let ids: Vec<String> = self.canvases_on(id).map(|canvas| canvas.id().to_string()).collect();
        for canvas_id in &ids {
            let _ = self.with_canvas(canvas_id, |canvas, journal| {
                canvas.end_move(true, journal);
                canvas.end_all_holds(journal);
            });
        }
        let mut closed = Vec::new();
        let mut kept = Vec::new();
        for (i, canvas) in std::mem::take(&mut self.canvases).into_iter().enumerate() {
            if canvas.spec().page.as_deref() == Some(id) {
                closed.push((canvas.instance(), i));
                self.closed.insert(canvas.instance(), canvas);
            } else {
                kept.push(canvas);
            }
        }
        self.canvases = kept;
        let page = self.pages.remove(index);
        if was_showing {
            let next = self.pages[index.min(self.pages.len() - 1)].clone();
            self.page_id = next.id.clone();
            self.viewport = next.viewport.clone().unwrap_or_else(default_viewport);
            self.needs_fit = next.viewport.is_none();
            self.selected = None;
        }
        self.undo.register_board(
            origin.undo_name("Delete Page"),
            UndoAction::RestorePage { page, index, canvases: closed, show: was_showing, origin },
        );
        self.after_change();
        self.dirty = true;
        true
    }

    fn restore_page(
        &mut self,
        page: PageSpec,
        index: usize,
        canvases: Vec<(CanvasInstanceId, usize)>,
        show: bool,
        origin: EditOrigin,
    ) {
        if self.pages.iter().any(|known| known.id == page.id) {
            return;
        }
        let id = page.id.clone();
        self.pages.insert(index.min(self.pages.len()), page);
        for (instance, i) in canvases {
            let Some(canvas) = self.closed.remove(&instance) else { continue };
            if self.canvas(canvas.id()).is_some() {
                self.closed.insert(instance, canvas);
                continue;
            }
            self.canvases.insert(i.min(self.canvases.len()), canvas);
        }
        self.undo.register_board(origin.undo_name("Delete Page"), UndoAction::RemovePage { page: id.clone(), origin });
        if show {
            self.show_page(&id);
        }
        self.after_change();
        self.dirty = true;
    }

    /// Rename a page. An empty name or the same name changes nothing.
    pub fn rename_page(&mut self, id: &str, name: &str, origin: EditOrigin) -> bool {
        let name = name.trim();
        let Some(page) = self.pages.iter_mut().find(|page| page.id == id) else { return false };
        if name.is_empty() || page.name == name {
            return false;
        }
        let old = std::mem::replace(&mut page.name, name.to_string());
        self.undo.register_board(
            origin.undo_name("Rename Page"),
            UndoAction::RenamePage { page: id.to_string(), name: old, origin },
        );
        self.dirty = true;
        true
    }

    /// Put a canvas on another page, at the same place on it.
    pub fn move_to_page(&mut self, canvas_id: &str, page: &str, origin: EditOrigin) -> Result<(), CommandError> {
        let index = self.index(canvas_id)?;
        if !self.pages.iter().any(|known| known.id == page) {
            return Err(self.no_page(page));
        }
        let old = self.canvases[index].spec().page.clone().unwrap_or_else(|| self.pages[0].id.clone());
        if old == page || (origin == EditOrigin::Claude && self.canvases[index].is_moving()) {
            return Ok(());
        }
        self.with_canvas(canvas_id, |canvas, journal| {
            canvas.end_move(true, journal);
            canvas.end_all_holds(journal);
            canvas.spec_mut().page = Some(page.to_string());
        })?;
        if self.selected.as_deref() == Some(canvas_id) && page != self.page_id {
            self.selected = None;
        }
        let instance = self.canvases[index].instance();
        self.undo.register_board(
            origin.undo_name("Move Canvas to Page"),
            UndoAction::CanvasToPage { canvas: instance, page: old, origin },
        );
        self.dirty = true;
        Ok(())
    }

    // MARK: - Adding and closing canvases

    /// Where a look path given to spawn points: absolute, or relative to the board's folder; a path
    /// to look.json means its folder. The folder must hold a look.json the store can read.
    pub fn look_folder(&self, path: &str) -> Result<PathBuf, CommandError> {
        let given = Path::new(path);
        let joined = if given.is_absolute() {
            given.to_path_buf()
        } else {
            let folder = self.folder().ok_or_else(|| {
                CommandError::new(format!("{} isn't saved yet, so look needs an absolute path, not {path}", self.name()))
            })?;
            folder.join(given)
        };
        let mut folder = normalize(&joined).unwrap_or(joined);
        if folder.file_name().is_some_and(|name| name == LOOK_FILE) {
            folder.pop();
        }
        match self.store.read(&folder.join(LOOK_FILE)) {
            Ok(_) => Ok(folder),
            Err(StoreError::NotFound(_)) => Err(CommandError::new(format!("No look.json in {}", folder.display()))),
            Err(error) => Err(CommandError::new(error.to_string())),
        }
    }

    /// The size a spawn or resize asks for: a preset wins; then an exact size (1 to 16384 a side,
    /// rounded); then the look's first preferred preset; then the URL or new-canvas default.
    pub fn size_for(preset: Option<&str>, size: Option<&[f64]>, look: Option<&dotwork_schema::Look>) -> Result<Vec<f64>, CommandError> {
        if let Some(preset) = preset {
            let found = SizePreset::named(preset).ok_or_else(|| {
                let ids: Vec<&str> = SizePreset::ALL.iter().map(|preset| preset.id).collect();
                CommandError::new(format!("No size preset {preset}. Presets: {}", ids.join(", ")))
            })?;
            return Ok(vec![found.width, found.height]);
        }
        if let Some(size) = size {
            if size.len() != 2 || !size.iter().all(|side| (1.0..=CanvasSession::MAX_SIDE).contains(side)) {
                return Err(CommandError::new("size must be [width, height] in pixels, each 1 to 16384"));
            }
            return Ok(size.iter().map(|side| side.round()).collect());
        }
        let Some(look) = look else { return Ok(WEB_PAGE_SIZE.to_vec()) };
        if let Some(found) = look.sizes.as_ref().and_then(|sizes| sizes.first()).and_then(|id| SizePreset::named(id)) {
            return Ok(vec![found.width, found.height]);
        }
        Ok(NEW_CANVAS_SIZE.to_vec())
    }

    /// Adds a canvas showing a look folder or a URL (`BoardActions.spawn`). Returns its id.
    pub fn spawn(&mut self, request: SpawnRequest, origin: EditOrigin) -> Result<String, CommandError> {
        let page = match &request.page {
            Some(page) => Some(self.find_page(page).ok_or_else(|| self.no_page(page))?.id.clone()),
            None => None,
        };
        let id = self.next_canvas_id();
        let (mut spec, folder, loaded) = if let Some(path) = &request.look {
            let folder = self.look_folder(path)?;
            let loaded = load_look(self.store.as_ref(), &folder).map_err(CommandError::new)?;
            if let Some(dials) = &request.dials {
                check_values_against(dials, &loaded.runtime.dials)?;
            }
            let look = &loaded.look;
            let mut kind = None;
            if let Some(output) = &request.output {
                let parsed: OutputKind = serde_json::from_value(Value::from(output.clone())).map_err(|_| {
                    let kinds: Vec<&str> = OutputKind::ALL.iter().map(|kind| kind.as_str()).collect();
                    CommandError::new(format!("No output kind {output}. Kinds: {}", kinds.join(", ")))
                })?;
                if look.output(Some(parsed)).is_none() {
                    let kinds: Vec<&str> = look.outputs.iter().map(|out| out.kind.as_str()).collect();
                    return Err(CommandError::new(format!(
                        "{} has no {output} output. Outputs: {}",
                        look.name,
                        kinds.join(", ")
                    )));
                }
                kind = Some(parsed);
            }
            let chosen = look
                .output(kind)
                .ok_or_else(|| CommandError::new(format!("{} has no outputs", look.name)))?
                .kind;
            let size = BoardSession::size_for(request.preset.as_deref(), request.size.as_deref(), Some(look))?;
            let mut spec = CanvasSpec::new(id.clone(), size, vec![0.0, 0.0]);
            spec.look = Some(look_path(&folder, self.folder().as_deref()));
            spec.output = Some(chosen);
            (spec, Some(folder), Some(Ok(loaded)))
        } else if let Some(url) = &request.url {
            let scheme = url.split_once(':').map(|(scheme, _)| scheme.to_ascii_lowercase());
            if !matches!(scheme.as_deref(), Some("http" | "https" | "file")) {
                return Err(CommandError::new(format!("Not a web URL: {url}")));
            }
            let size = BoardSession::size_for(request.preset.as_deref(), request.size.as_deref(), None)?;
            let mut spec = CanvasSpec::new(id.clone(), size, vec![0.0, 0.0]);
            spec.url = Some(url.clone());
            (spec, None, None)
        } else {
            return Err(CommandError::new("Give a look (a folder with look.json) or a url"));
        };
        spec.position = match &request.position {
            Some(position) if position.len() == 2 => position.clone(),
            Some(_) => return Err(CommandError::new("position must be [x, y]")),
            None => self.next_position(page.as_deref()),
        };
        if let Some(dials) = request.dials.filter(|dials| !dials.is_empty()) {
            spec.dials = Some(dials);
        }
        spec.page = page;
        self.add(spec, folder, loaded, origin);
        if request.select {
            self.reveal(&id);
        } else if let Ok(index) = self.index(&id) {
            self.canvases[index].set_new_from_claude(origin == EditOrigin::Claude);
        }
        Ok(id)
    }

    /// Adds a canvas on top, on the showing page unless the spec names another. Undo closes it.
    fn add(&mut self, mut spec: CanvasSpec, folder: Option<PathBuf>, loaded: Option<Result<LoadedLook, String>>, origin: EditOrigin) {
        if spec.page.is_none() {
            spec.page = Some(self.page_id.clone());
        }
        self.used_ids.insert(spec.id.clone());
        let mut journal = Journal::new(self.clock.now());
        let canvas = CanvasSession::new(spec, folder, loaded, &mut journal);
        let (id, instance, title) = (canvas.id().to_string(), canvas.instance(), canvas.title());
        self.commit(journal, &id, instance);
        self.canvases.push(canvas);
        self.undo.register_board(origin.undo_name("Add Canvas"), UndoAction::Close { canvas: instance, origin });
        let record = ActivityRecord::new(ActivityKind::Spawn, Some(origin), format!("Added {title}"))
            .with_inverse(ActivityInverse::Remove);
        self.activity.record(record, &id, Some(instance), self.clock.now(), true, self.undo.is_replaying());
        self.after_change();
        self.dirty = true;
    }

    /// Closes a canvas. Undo puts the same canvas back, with its id, its place in the stack, its dials
    /// and its selection. A drag of it is cancelled and its held dials let go first. Claude's close
    /// of a canvas the designer is dragging is dropped (check [`CanvasSession::check_not_moving`]).
    pub fn close(&mut self, id: &str, origin: EditOrigin) -> Result<(), CommandError> {
        let index = self.index(id)?;
        if origin == EditOrigin::Claude && self.canvases[index].is_moving() {
            return Ok(());
        }
        self.close_at(index, origin);
        Ok(())
    }

    fn close_at(&mut self, index: usize, origin: EditOrigin) {
        let id = self.canvases[index].id().to_string();
        let _ = self.with_canvas(&id, |canvas, journal| {
            canvas.end_move(true, journal);
            canvas.end_all_holds(journal);
        });
        let canvas = self.canvases.remove(index);
        let selected = self.selected.as_deref() == Some(id.as_str());
        if selected {
            self.selected = None;
        }
        let (instance, title) = (canvas.instance(), canvas.title());
        self.closed.insert(instance, canvas);
        self.undo.register_board(
            origin.undo_name("Close Canvas"),
            UndoAction::Restore { canvas: instance, index, selected, origin },
        );
        let record = ActivityRecord::new(ActivityKind::Close, Some(origin), format!("Closed {title}"))
            .with_inverse(ActivityInverse::PutBack { index, selected });
        self.activity.record(record, &id, Some(instance), self.clock.now(), true, self.undo.is_replaying());
        self.after_change();
        self.dirty = true;
    }

    /// Puts a closed canvas back where it was. As the undo of a close it keeps that step's name; from
    /// Revert it's "Restore Canvas", and logged.
    fn restore(&mut self, instance: CanvasInstanceId, index: usize, selected: bool, origin: EditOrigin) {
        let Some(mut canvas) = self.closed.remove(&instance) else { return };
        if self.canvas(canvas.id()).is_some() {
            self.closed.insert(instance, canvas);
            return;
        }
        if !canvas.spec().page.as_ref().is_some_and(|page| self.pages.iter().any(|known| &known.id == page)) {
            canvas.spec_mut().page = Some(self.page_id.clone());
        }
        let (id, title, page) = (canvas.id().to_string(), canvas.title(), canvas.spec().page.clone());
        self.canvases.insert(index.min(self.canvases.len()), canvas);
        self.undo.register_board(origin.undo_name("Restore Canvas"), UndoAction::Close { canvas: instance, origin });
        let record = ActivityRecord::new(ActivityKind::Spawn, Some(origin), format!("Restored {title}"))
            .with_inverse(ActivityInverse::Remove);
        self.activity.record(record, &id, Some(instance), self.clock.now(), true, self.undo.is_replaying());
        if let Some(page) = page {
            self.show_page(&page);
        }
        if selected {
            self.selected = Some(id);
        }
        self.after_change();
        self.dirty = true;
    }

    // MARK: - Selection

    /// Select a canvas and show its page.
    pub fn reveal(&mut self, id: &str) {
        let Some(page) = self.canvas(id).map(|canvas| canvas.spec().page.clone()) else { return };
        if let Some(page) = page {
            self.show_page(&page);
        }
        self.selected = Some(id.to_string());
    }

    /// Select a canvas (or none). A selected canvas is no longer new.
    pub fn select(&mut self, id: Option<&str>) -> Result<(), CommandError> {
        match id {
            None => self.selected = None,
            Some(id) => {
                let index = self.index(id)?;
                self.canvases[index].set_new_from_claude(false);
                self.reveal(id);
            }
        }
        Ok(())
    }

    // MARK: - Canvas edits

    /// Sets dials (checked first, so a wrong type changes nothing). Returns the clamped values set
    /// now; Claude's values for held dials wait in the canvas's `deferred`.
    pub fn set_dials(&mut self, id: &str, values: &Map<String, Value>, origin: EditOrigin) -> Result<Map<String, Value>, CommandError> {
        self.require(id)?.check_values(values)?;
        self.with_canvas(id, |canvas, journal| canvas.set(values, origin, journal))
    }

    /// Rolls dials; `seed` makes the roll repeatable. Returns the rolled values and what was skipped.
    pub fn roll_dials(
        &mut self,
        id: &str,
        named: Option<&[String]>,
        mode: dotwork_eval::RollMode,
        seed: Option<&str>,
        origin: EditOrigin,
    ) -> Result<RollOutcome, CommandError> {
        if let Some(named) = named {
            self.require(id)?.check_dials(named)?;
        }
        let mut rng = match seed {
            Some(seed) => dotwork_eval::Rng::from_seed_str(seed),
            None => dotwork_eval::Rng::from_u64(crate::ids::random_u64()),
        };
        self.with_canvas(id, |canvas, journal| canvas.roll(named, origin, mode, &mut rng, journal))
    }

    /// Resets dials to their defaults. Returns what was skipped with why.
    pub fn reset_dials(
        &mut self,
        id: &str,
        named: Option<&[String]>,
        origin: EditOrigin,
    ) -> Result<std::collections::BTreeMap<String, String>, CommandError> {
        if let Some(named) = named {
            self.require(id)?.check_dials(named)?;
        }
        self.with_canvas(id, |canvas, journal| canvas.reset(named, origin, journal))
    }

    pub fn lock_dials(&mut self, id: &str, dials: &[String], lock: bool, origin: EditOrigin) -> Result<(), CommandError> {
        self.require(id)?.check_dials(dials)?;
        self.with_canvas(id, |canvas, journal| {
            for dial in dials {
                canvas.set_lock(dial, lock, origin, journal);
            }
        })
    }

    /// Keeps the canvas's current values as a take, named `name` or "Take <n>". Takes live with the
    /// session, not in the board file; saving one changes nothing on the canvas and isn't an edit.
    pub fn save_take(&mut self, id: &str, name: Option<&str>) -> Result<Take, CommandError> {
        let now = self.clock.now();
        self.with_canvas(id, |canvas, _| canvas.save_take(name, now))
    }

    /// Puts a take's values back as one undoable edit ("Apply Take", logged "Applied <name>").
    /// Returns the values set.
    pub fn apply_take(&mut self, id: &str, take: &str, origin: EditOrigin) -> Result<Map<String, Value>, CommandError> {
        self.with_canvas(id, |canvas, journal| canvas.apply_take(take, origin, journal))?
    }

    /// Forgets a take. Returns it.
    pub fn delete_take(&mut self, id: &str, take: &str) -> Result<Take, CommandError> {
        self.with_canvas(id, |canvas, _| canvas.delete_take(take))?
    }

    /// The designer grabs a dial: Claude's sets to it wait until [`BoardSession::end_hold`].
    pub fn begin_hold(&mut self, id: &str, dial: &str) -> Result<(), CommandError> {
        self.with_canvas(id, |canvas, _| canvas.begin_hold(dial))
    }

    /// The designer lets go. `true` when Claude's waiting value landed.
    pub fn end_hold(&mut self, id: &str, dial: &str) -> Result<bool, CommandError> {
        self.with_canvas(id, |canvas, journal| canvas.end_hold(dial, journal))
    }

    pub fn move_canvas(&mut self, id: &str, position: Vec<f64>, origin: EditOrigin) -> Result<(), CommandError> {
        self.with_canvas(id, |canvas, journal| canvas.move_to(position, origin, journal))
    }

    pub fn begin_move(&mut self, id: &str) -> Result<(), CommandError> {
        self.with_canvas(id, |canvas, _| canvas.begin_move())
    }

    pub fn end_move(&mut self, id: &str, cancel: bool) -> Result<(), CommandError> {
        self.with_canvas(id, |canvas, journal| canvas.end_move(cancel, journal))
    }

    pub fn resize_canvas(&mut self, id: &str, size: Vec<f64>, origin: EditOrigin) -> Result<(), CommandError> {
        self.with_canvas(id, |canvas, journal| canvas.resize(size, origin, journal))
    }

    /// The host's report on a canvas's renderer.
    pub fn set_canvas_status(&mut self, id: &str, status: CanvasStatus) -> Result<(), CommandError> {
        self.with_canvas(id, |canvas, journal| canvas.set_status(status, journal))
    }

    /// A line the canvas's page logged.
    pub fn log_canvas(&mut self, id: &str, level: &str, text: &str) -> Result<(), CommandError> {
        let now = self.clock.now();
        self.with_canvas(id, |canvas, _| canvas.log(level, text, now))
    }

    /// Reads a canvas's look again through the store (`canvas.reload`, or the file watcher with the
    /// changed names, which are logged).
    pub fn reload_canvas(&mut self, id: &str, changed: &[String]) -> Result<(), CommandError> {
        let canvas = self.require(id)?;
        let embedded = canvas.spec().embedded_look_id().map(str::to_string);
        let folder = canvas.look_folder().map(Path::to_path_buf);
        let loaded = if let Some(skin_id) = embedded {
            Some(load_embedded_look(&self.embedded_files, &skin_id))
        } else {
            folder.as_ref().map(|folder| load_look(self.store.as_ref(), folder))
        };
        self.with_canvas(id, |canvas, journal| {
            canvas.note_file_change(changed, journal);
            match loaded {
                Some(loaded) => canvas.replace_look(loaded, journal),
                None => canvas.set_status(CanvasStatus::Loading, journal),
            }
        })
    }

    // MARK: - Undo, redo, revert

    /// Undoes the last step. Returns its name.
    pub fn undo(&mut self) -> Option<String> {
        let step = self.undo.begin_undo()?;
        for action in step.actions.iter().rev() {
            self.perform(action.clone());
        }
        self.undo.end(step.name.clone());
        self.after_change();
        Some(step.name)
    }

    /// Redoes the last undone step. Returns its name.
    pub fn redo(&mut self) -> Option<String> {
        let step = self.undo.begin_redo()?;
        for action in step.actions.iter().rev() {
            self.perform(action.clone());
        }
        self.undo.end(step.name.clone());
        self.after_change();
        Some(step.name)
    }

    fn perform(&mut self, action: UndoAction) {
        match action {
            UndoAction::Dials { canvas, previous } => {
                self.with_instance(canvas, |canvas, journal| canvas.restore_dials(&previous, journal));
            }
            UndoAction::Lock { canvas, dial, lock, origin } => {
                self.with_instance(canvas, |canvas, journal| canvas.set_lock(&dial, lock, origin, journal));
            }
            UndoAction::Position { canvas, position, origin } => {
                self.with_instance(canvas, |canvas, journal| canvas.move_to(position, origin, journal));
            }
            UndoAction::Size { canvas, size, origin } => {
                self.with_instance(canvas, |canvas, journal| canvas.resize(size, origin, journal));
            }
            UndoAction::Close { canvas, origin } => {
                if let Some(index) = self.canvases.iter().position(|on| on.instance() == canvas) {
                    self.close_at(index, origin);
                }
            }
            UndoAction::Restore { canvas, index, selected, origin } => self.restore(canvas, index, selected, origin),
            UndoAction::RemovePage { page, origin } => {
                self.remove_page(&page, origin);
            }
            UndoAction::RestorePage { page, index, canvases, show, origin } => {
                self.restore_page(page, index, canvases, show, origin);
            }
            UndoAction::RenamePage { page, name, origin } => {
                self.rename_page(&page, &name, origin);
            }
            UndoAction::CanvasToPage { canvas, page, origin } => {
                if let Some(id) = self.canvases.iter().find(|on| on.instance() == canvas).map(|on| on.id().to_string()) {
                    let _ = self.move_to_page(&id, &page, origin);
                }
            }
        }
    }

    /// Activity's Revert: puts back what an entry changed, as the designer's own edit. Refused when
    /// the canvas the entry is about is gone or another canvas has taken its id.
    pub fn revert(&mut self, entry_id: &str) -> Result<(), CommandError> {
        let entry = self
            .activity
            .entry(entry_id)
            .cloned()
            .ok_or_else(|| CommandError::new(format!("No activity entry {entry_id}.")))?;
        let inverse = self.activity.inverse(entry_id).cloned();
        let target = self.activity.target(entry_id);
        let on_board = self.canvas(&entry.canvas_id).map(CanvasSession::instance);
        let closed = target.is_some_and(|target| self.closed.contains_key(&target));
        let Some(inverse) = inverse.filter(|inverse| revertible(Some(inverse), target, on_board, closed)) else {
            return Err(CommandError::new(format!(
                "Can't revert \"{}\": the canvas it changed is gone or was replaced.",
                entry.summary
            )));
        };
        let id = entry.canvas_id;
        match inverse {
            ActivityInverse::Dials(before) => {
                let values: Map<String, Value> =
                    before.into_iter().filter_map(|(dial, value)| value.map(|value| (dial, value))).collect();
                self.with_canvas(&id, |canvas, journal| {
                    canvas.set(&values, EditOrigin::Designer, journal);
                })?;
            }
            ActivityInverse::Position(position) => self.move_canvas(&id, position, EditOrigin::Designer)?,
            ActivityInverse::Size(size) => self.resize_canvas(&id, size, EditOrigin::Designer)?,
            ActivityInverse::Remove => self.close(&id, EditOrigin::Designer)?,
            ActivityInverse::PutBack { index, selected } => {
                if let Some(target) = target {
                    self.restore(target, index, selected, EditOrigin::Designer);
                }
            }
        }
        Ok(())
    }

    // MARK: - The board file

    /// The board as it should be written: look paths relative to the board's folder (absolute while
    /// untitled), the showing page's view, and the old one-page shape when it is one "Page 1".
    pub fn to_board(&self) -> Board {
        let folder = self.folder();
        let specs: Vec<CanvasSpec> = self
            .canvases
            .iter()
            .map(|canvas| {
                let mut spec = canvas.spec().clone();
                if let Some(look) = canvas.look_folder() {
                    spec.look = Some(look_path(look, folder.as_deref()));
                }
                spec
            })
            .collect();
        let mut pages = self.pages.clone();
        if let Some(page) = pages.iter_mut().find(|page| page.id == self.page_id) {
            page.viewport = (!self.needs_fit).then(|| self.viewport.clone());
        }
        let one_page = pages.len() == 1
            && pages[0].id == PageSpec::FIRST_ID
            && pages[0].name == PageSpec::FIRST_NAME
            && pages[0].unknown.is_empty();
        let mut board = if one_page {
            let specs = specs.into_iter().map(|mut spec| {
                spec.page = None;
                spec
            });
            Board::new(specs.collect(), pages[0].viewport.clone())
        } else {
            let mut board = Board::new(specs, None);
            board.pages = Some(pages);
            board.page = Some(self.page_id.clone());
            board
        };
        board.unknown = self.unknown.clone();
        board
    }

    /// The board file's text, as the app writes it.
    pub fn to_json(&self) -> String {
        self.to_board().to_json()
    }

    /// Writes the board to its file, only if the file is still at the revision it was read at.
    /// Returns the path.
    pub fn save(&mut self) -> Result<PathBuf, CommandError> {
        let Some(path) = self.path.clone() else {
            return Err(CommandError::new(format!(
                "{} isn't saved yet. Save it once in LayerThing to give it a file.",
                self.name()
            )));
        };
        let expected = ExpectedRev::from_read(self.rev.clone());
        self.write_to(path, expected)
    }

    /// Gives the board a file (or a new one) and writes it there. Look paths are written relative to
    /// the new folder. `expected` is usually [`ExpectedRev::Absent`]: never replace another file.
    pub fn save_as(&mut self, path: &Path, expected: ExpectedRev) -> Result<PathBuf, CommandError> {
        let path = normalize(path)
            .ok_or_else(|| CommandError::new(format!("A board path must be absolute, not {}", path.display())))?;
        let previous = self.path.replace(path.clone());
        let result = self.write_to(path, expected);
        if result.is_err() {
            self.path = previous;
        }
        result
    }

    fn write_to(&mut self, path: PathBuf, expected: ExpectedRev) -> Result<PathBuf, CommandError> {
        let bytes = if self.is_archive() {
            encode_board_archive_bytes(self.to_board(), self.preview_png.clone(), self.embedded_files.clone())
                .map_err(CommandError::new)?
        } else {
            self.to_json().into_bytes()
        };
        match self.store.write(&path, &bytes, &expected) {
            Ok(rev) => {
                let folder = self.folder();
                for canvas in &mut self.canvases {
                    if let Some(look) = canvas.look_folder().map(Path::to_path_buf) {
                        canvas.spec_mut().look = Some(look_path(&look, folder.as_deref()));
                    }
                }
                self.rev = Some(rev);
                self.dirty = false;
                Ok(path)
            }
            Err(error @ StoreError::Conflict { .. }) => Err(CommandError::new(format!(
                "{error} Nothing was written; reload the board to take the other change."
            ))),
            Err(error) => Err(CommandError::new(error.to_string())),
        }
    }

    /// The board file changed on disk (or Revert To): take its pages and canvases, keep each page's
    /// view and the selection when its canvas is still showing. Activity from before stays listed but
    /// can't be reverted, and undo steps go: both point at canvases that were replaced.
    pub fn reload(&mut self) -> Result<(), CommandError> {
        let Some(path) = self.path.clone() else { return Ok(()) };
        let stored = self.store.read(&path).map_err(|error| CommandError::new(error.to_string()))?;
        let (board, package) = decode_board_bytes(&stored.bytes)
            .map_err(|error| CommandError::new(format!("Can't read {}: {error}", path.display())))?;
        let selection = self.selected.clone();
        self.stash_viewport();
        self.is_archive = package.is_some();
        match package {
            Some(pkg) => {
                self.preview_png = pkg.preview_png;
                self.embedded_files = pkg.entries;
            }
            None => {
                self.preview_png = None;
                self.embedded_files.clear();
            }
        }
        let kept: HashMap<String, Option<Viewport>> =
            self.pages.iter().map(|page| (page.id.clone(), page.viewport.clone())).collect();
        self.pages = pages_of(&board)
            .into_iter()
            .map(|mut page| {
                if let Some(Some(viewport)) = kept.get(&page.id) {
                    page.viewport = Some(viewport.clone());
                }
                page
            })
            .collect();
        self.used_page_ids.extend(self.pages.iter().map(|page| page.id.clone()));
        if !self.pages.iter().any(|page| page.id == self.page_id) {
            self.page_id = self.pages[0].id.clone();
            self.viewport = self.pages[0].viewport.clone().unwrap_or_else(default_viewport);
            self.needs_fit = self.pages[0].viewport.is_none();
        } else if let Some(page) = self.pages.iter().find(|page| page.id == self.page_id) {
            self.needs_fit = page.viewport.is_none();
            self.viewport = page.viewport.clone().unwrap_or_else(default_viewport);
        }
        self.canvases.clear();
        self.closed.clear();
        for spec in board.canvases {
            let canvas = self.make_canvas(spec);
            self.canvases.push(canvas);
        }
        self.unknown = board.unknown;
        self.selected = selection.filter(|id| {
            self.canvas(id).is_some_and(|canvas| canvas.spec().page.as_deref() == Some(self.page_id.as_str()))
        });
        self.activity.forget_inverses();
        self.undo.clear();
        self.after_change();
        self.rev = Some(stored.rev);
        self.dirty = false;
        Ok(())
    }

    // MARK: - JSON

    /// Each page with whether it's showing and how many canvases it holds.
    pub fn pages_json(&self) -> Vec<Value> {
        self.pages
            .iter()
            .map(|page| {
                json!({
                    "id": page.id,
                    "name": page.name,
                    "showing": page.id == self.page_id,
                    "canvases": self.canvases_on(&page.id).count(),
                })
            })
            .collect()
    }

    /// `board.list`: the board, its pages and every canvas.
    pub fn summary(&self) -> Value {
        let selected = self.selected.as_deref();
        json!({
            "board": self.name(),
            "path": self.path.as_ref().map(|path| path.display().to_string()),
            "selected": selected,
            "showing": self.page_id,
            "pages": self.pages_json(),
            "canvases": self.canvases.iter().map(|canvas| canvas.describe(selected)).collect::<Vec<_>>(),
        })
    }

    /// Failed canvases and the error lines canvases logged since they last started loading:
    /// `"<board> <id>: <message>"`, then at most five `"<board> <id> page log: <text>"` lines each.
    pub fn errors(&self) -> Vec<String> {
        let name = self.name();
        let mut out = Vec::new();
        for canvas in &self.canvases {
            if let CanvasStatus::Failed(message) = canvas.status() {
                out.push(format!("{name} {}: {message}", canvas.id()));
            }
            for line in canvas.errors_since_load().iter().take(5) {
                out.push(format!("{name} {} page log: {}", canvas.id(), line.text));
            }
        }
        out
    }
}

/// A board's pages as the session keeps them: at least one, ids unique, and the first takes the
/// board's own viewport when it has none (a board saved before pages).
fn pages_of(board: &Board) -> Vec<PageSpec> {
    let mut seen = HashSet::new();
    let mut pages: Vec<PageSpec> =
        board.pages.iter().flatten().filter(|page| seen.insert(page.id.clone())).cloned().collect();
    if pages.is_empty() {
        pages.push(PageSpec::new(PageSpec::FIRST_ID, PageSpec::FIRST_NAME));
    }
    if pages[0].viewport.is_none() {
        pages[0].viewport = board.viewport.clone();
    }
    pages
}

/// Reads a look folder's look.json (and graph.json, when there is one) through the store.
pub(crate) fn load_look(store: &dyn ProjectStore, folder: &Path) -> Result<LoadedLook, String> {
    let look_path = folder.join(LOOK_FILE);
    let failed = |error: &dyn std::fmt::Display| format!("Can't read {}: {error}", look_path.display());
    let stored = store.read(&look_path).map_err(|error| failed(&error))?;
    let text = stored.text().map_err(|error| failed(&error))?;
    let mut warnings = Vec::new();
    let graph = match store.read(&folder.join(GRAPH_FILE)) {
        Ok(stored) => Some(stored),
        Err(StoreError::NotFound(_)) => None,
        Err(error) => {
            warnings.push(format!("graph.json: {error}"));
            None
        }
    };
    let graph_text = match &graph {
        Some(stored) => match stored.text() {
            Ok(text) => Some(text),
            Err(error) => {
                warnings.push(format!("graph.json: {error}"));
                None
            }
        },
        None => None,
    };
    let mut loaded = LoadedLook::from_texts(text, graph_text).map_err(|error| failed(&error))?;
    loaded.warnings.extend(warnings);
    Ok(loaded)
}

/// Reads an embedded look (`skins/<skin_id>/look.json` and optional `graph.json`) from a ZIP `.layerthing` archive.
fn load_embedded_look(entries: &BTreeMap<String, Vec<u8>>, skin_id: &str) -> Result<LoadedLook, String> {
    let look_key = format!("skins/{skin_id}/{LOOK_FILE}");
    let failed = |error: &dyn std::fmt::Display| format!("Can't read {look_key}: {error}");
    let look_bytes = entries
        .get(&look_key)
        .ok_or_else(|| format!("Can't read {look_key}: missing from .layerthing archive."))?;
    let text = std::str::from_utf8(look_bytes).map_err(|error| failed(&error))?;
    let mut warnings = Vec::new();
    let graph_key = format!("skins/{skin_id}/{GRAPH_FILE}");
    let graph_text = match entries.get(&graph_key) {
        Some(bytes) => match std::str::from_utf8(bytes) {
            Ok(text) => Some(text),
            Err(error) => {
                warnings.push(format!("graph.json: {error}"));
                None
            }
        },
        None => None,
    };
    let mut loaded = LoadedLook::from_texts(text, graph_text).map_err(|error| failed(&error))?;
    loaded.warnings.extend(warnings);
    Ok(loaded)
}

/// Decodes either a plain-JSON `.layerthing` board or a single-file ZIP `.layerthing` archive.
pub(crate) fn decode_board_bytes(bytes: &[u8]) -> Result<(Board, Option<EmbeddedBoardPackage>), String> {
    if is_zip(bytes) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let archive = dotwork_export::BoardArchive::from_bytes(bytes, dotwork_export::ReadLimits::default())
                .map_err(|error| error.to_string())?;
            return Ok((
                archive.board,
                Some(EmbeddedBoardPackage {
                    preview_png: archive.preview_png,
                    entries: archive.entries,
                }),
            ));
        }
        #[cfg(target_arch = "wasm32")]
        {
            return Err("ZIP .layerthing archives require a native build or host unzipper.".to_string());
        }
    }
    let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    let board = Board::from_json(text).map_err(|error| error.to_string())?;
    Ok((board, None))
}

fn encode_board_archive_bytes(
    board: Board,
    preview_png: Option<Vec<u8>>,
    entries: BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let archive = dotwork_export::BoardArchive { board, preview_png, entries };
        archive.to_bytes().map_err(|error| error.to_string())
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (board, preview_png, entries);
        Err("Writing ZIP .layerthing archives requires a native build.".to_string())
    }
}

/// How a board in `folder` names a look folder: relative when the board has a folder, else absolute.
pub fn look_path(look: &Path, folder: Option<&Path>) -> String {
    match folder {
        None => look.display().to_string(),
        Some(folder) => relative_path(folder, look),
    }
}

/// `..` up from `base` to the shared part, then down to `target`; `.` when they're the same.
pub fn relative_path(base: &Path, target: &Path) -> String {
    let parts = |path: &Path| -> Vec<String> {
        path.components()
            .filter(|component| !matches!(component, Component::CurDir))
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect()
    };
    let (base, target) = (parts(base), parts(target));
    let common = base.iter().zip(target.iter()).take_while(|(a, b)| a == b).count();
    let mut out: Vec<String> = vec!["..".to_string(); base.len() - common];
    out.extend(target[common..].iter().cloned());
    if out.is_empty() {
        ".".to_string()
    } else {
        out.join("/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_look_paths() {
        assert_eq!(relative_path(Path::new("/a/b"), Path::new("/a/b/pop")), "pop");
        assert_eq!(relative_path(Path::new("/a/b"), Path::new("/a/b")), ".");
        assert_eq!(relative_path(Path::new("/a/b/c"), Path::new("/a/x")), "../../x");
        assert_eq!(look_path(Path::new("/a/pop"), None), "/a/pop");
    }

    #[test]
    fn sizes_follow_the_rules() {
        assert_eq!(BoardSession::size_for(Some("16:9"), Some(&[5.0, 5.0][..]), None).unwrap().len(), 2);
        assert_eq!(BoardSession::size_for(None, Some(&[100.4, 200.6][..]), None).unwrap(), vec![100.0, 201.0]);
        assert_eq!(
            BoardSession::size_for(None, Some(&[0.0, 10.0][..]), None).unwrap_err().message,
            "size must be [width, height] in pixels, each 1 to 16384"
        );
        assert!(BoardSession::size_for(Some("huge"), None, None).unwrap_err().message.starts_with("No size preset huge. Presets: 1:1,"));
        assert_eq!(BoardSession::size_for(None, None, None).unwrap(), WEB_PAGE_SIZE.to_vec());
    }
}
