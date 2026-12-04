//! The workspace: configured project folders (roots), the gallery of projects in them, and opening,
//! creating and compiling projects, all through one [`ProjectStore`] (docs/studio-host-and-swift-ffi.md).
//!
//! Access: under [`AccessPolicy::RootsOnly`] (a server, the browser) only the roots are reachable and
//! only the host sets them. Under [`AccessPolicy::LocalDesktop`] (the Mac app, the CLI) the designer
//! may add and remove roots, and may open a document outside them on purpose; that grants the
//! document (a board's folder and the look folders the board names, a look or Brushwork folder, a
//! skin folder (its own sub-skins inside it, never a folder a skin names elsewhere), a `.dotwork` file and, for a progressive
//! manifest, each content-addressed chunk file it names in its sibling `<name>.assets` folder) and
//! nothing else, and an open that fails takes back every grant it added. Each open holds its own grants (counted, so a path two open documents need stays
//! reachable until both let go of it); the configured roots are never grants.
//! Creating and compiling write only inside the configured roots, through the store.
//!
//! What a path is comes from what is there, not from its name alone: `workspace.open` reads the
//! project, decodes it to its typed form ([`ProjectData`]) and refuses anything that isn't one, with
//! the reason.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dotwork_schema::skin::{Skin as AuthoredSkin, SKIN_FILE, SKIN_FORMAT};
use dotwork_schema::{
    detect_unknown_keys, Board, BookDocument, Look, LookValidator, BOARD_EXTENSION, BOARD_FORMAT, DOTWORK_EXTENSION,
    DOTWORK_FORMAT, GRAPH_FILE, LOOK_FILE, LOOK_FORMAT,
};
use serde_json::{json, Map, Value};

use crate::board::{decode_board_bytes, BoardSession};
use crate::canvas::LoadedLook;
use crate::clock::Clock;
use crate::error::CommandError;
use crate::project::{
    is_zip, manifest_chunks, BrushworkProject, CompileOutput, CompileProgress, CompileService, DotworkLoader,
    DotworkProject, EmbeddedBoardPackage, JsonDotworkLoader, LookProject, OpenedProject, ProjectData, SkinProject,
    StoreChunks, BOOK_FILE,
};
use crate::store::{normalize, AccessPolicy, ExpectedRev, ProjectStore, Rev, Roots, StoreEntry, StoreError, Stored};

/// How deep `workspace.list` looks below a root.
const MAX_DEPTH: usize = 8;
/// File names a look or Brushwork folder's gallery picture may have, best first.
const THUMBNAILS: [&str; 3] = ["thumbnail.png", "preview.png", "cover.png"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ProjectKind {
    Board,
    Look,
    Dotwork,
    Brushwork,
    /// An authored skin folder: `skin.json` (`dotwork.skin/v1`) and the files its passes name.
    Skin,
}

impl ProjectKind {
    pub const ALL: [ProjectKind; 5] =
        [ProjectKind::Board, ProjectKind::Look, ProjectKind::Dotwork, ProjectKind::Brushwork, ProjectKind::Skin];

    pub fn as_str(self) -> &'static str {
        match self {
            ProjectKind::Board => "board",
            ProjectKind::Look => "look",
            ProjectKind::Dotwork => "dotwork",
            ProjectKind::Brushwork => "brushwork",
            ProjectKind::Skin => "skin",
        }
    }

    pub fn parse(text: &str) -> Option<ProjectKind> {
        ProjectKind::ALL.into_iter().find(|kind| kind.as_str() == text)
    }
}

/// The keys of a gallery card, in the order the spec lists them. Every card has every key.
pub const CARD_KEYS: [&str; 7] = ["id", "title", "kind", "path", "updatedAt", "thumbnailPath", "tags"];

/// One project in the gallery.
///
/// The card contract (`workspace.list`, decoded as `[ProjectCard]` by Swift and the web designer):
/// - `id`: the project's absolute path as text; stable while the project stays where it is, and the
///   value `workspace.open` takes back.
/// - `title`: the look's, book's or skin's own name, else the file or folder name without extension.
/// - `kind`: `board`, `look`, `dotwork`, `brushwork` or `skin`.
/// - `path`: the board or `.dotwork` file, or the look, Brushwork or skin folder (the same text as
///   `id`).
/// - `updatedAt`: seconds since the Unix epoch of the project's file (`look.json`, `book.json`,
///   `skin.json`, the board, the `.dotwork`), or `null` when the store doesn't know.
/// - `thumbnailPath`: a `thumbnail.png`, `preview.png` or `cover.png` in a look, Brushwork or skin
///   folder, or `null`. It is a path inside the same roots, read through the same store.
/// - `tags`: text; a look's output kinds (`metal`, `web`, ...), a skin's pass kinds (`wgsl`, `skin`,
///   ...), empty for the other kinds.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectCard {
    pub id: String,
    pub title: String,
    pub kind: ProjectKind,
    pub path: PathBuf,
    /// Seconds since the Unix epoch, when the store knows.
    pub updated_at: Option<f64>,
    pub thumbnail_path: Option<PathBuf>,
    pub tags: Vec<String>,
}

impl ProjectCard {
    /// `{id, title, kind, path, updatedAt, thumbnailPath, tags}`.
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "title": self.title,
            "kind": self.kind.as_str(),
            "path": self.path.display().to_string(),
            "updatedAt": self.updated_at,
            "thumbnailPath": self.thumbnail_path.as_ref().map(|path| path.display().to_string()),
            "tags": self.tags,
        })
    }
}

/// How a host sets up a workspace.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkspaceConfig {
    pub roots: Vec<PathBuf>,
    pub policy: AccessPolicy,
    /// Where content-addressed blobs live. Default: `dotwork-blobs` in the system temp folder.
    pub blob_root: Option<PathBuf>,
}

/// The grants one open holds, so a failed open can let go of exactly those, and a closed one later.
/// Grants are counted: a path two open documents need (a look two boards name, a chunk two manifests
/// share, the same `.dotwork` opened twice) stays reachable until both let go of it.
struct Grants<'a> {
    roots: &'a Roots,
    enabled: bool,
    added: Vec<PathBuf>,
}

impl Grants<'_> {
    /// Holds a path outside the configured roots, once per open, when the policy allows. Paths
    /// inside the roots need no grant.
    fn grant(&mut self, path: &Path) {
        let Some(path) = normalize(path) else { return };
        if self.enabled && !self.added.contains(&path) && !self.roots.admits(&path, false) {
            self.roots.grant(&path);
            self.added.push(path);
        }
    }

    /// Grants a path only if `keep` holds once it is reachable; otherwise takes the grant back.
    fn grant_if(&mut self, path: &Path, keep: impl FnOnce(&Path) -> bool) {
        let before = self.added.len();
        self.grant(path);
        if self.added.len() > before {
            let added = self.added[before].clone();
            if !keep(&added) {
                self.roots.revoke(&added);
                self.added.truncate(before);
            }
        }
    }

    fn revoke(self) {
        for path in &self.added {
            self.roots.revoke(path);
        }
    }
}

/// What reading a path found, before it becomes an [`OpenedProject`].
struct Loaded {
    kind: ProjectKind,
    file: PathBuf,
    rev: Rev,
    data: ProjectData,
    board_package: Option<EmbeddedBoardPackage>,
}

/// The shared spice drawer (`libs/spices`) a skin's `lt::` spices come from when its own folder
/// doesn't have them: a folder, read through its own store (never the disk directly).
#[derive(Clone)]
struct SpiceDrawer {
    dir: PathBuf,
    store: Arc<dyn ProjectStore>,
}

/// Projects in the roots, through a store, with an injected `.dotwork` loader and compiler.
pub struct WorkspaceHost {
    store: Arc<dyn ProjectStore>,
    roots: Roots,
    policy: AccessPolicy,
    clock: Arc<dyn Clock>,
    loader: Arc<dyn DotworkLoader>,
    compiler: Option<Arc<dyn CompileService>>,
    spices: Option<SpiceDrawer>,
}

impl WorkspaceHost {
    /// `roots` must be the handle the store checks paths against (clones share their lists). The
    /// host starts with the portable JSON `.dotwork` loader, no compiler and no spice drawer; native
    /// hosts add dotwork-export's with [`WorkspaceHost::with_native_export`] and the drawer with
    /// [`WorkspaceHost::with_spice_drawer`] (or `with_spices_dir`).
    pub fn new(store: Arc<dyn ProjectStore>, roots: Roots, policy: AccessPolicy, clock: Arc<dyn Clock>) -> WorkspaceHost {
        WorkspaceHost { store, roots, policy, clock, loader: Arc::new(JsonDotworkLoader), compiler: None, spices: None }
    }

    /// Links skins' shared spices (`lt::hash`) from the drawer folder `dir` (`<dir>/wgsl/<name>.wgsl`),
    /// read through `store`. Without a drawer a skin builds only with the spices in its own folder.
    pub fn with_spice_drawer(mut self, store: Arc<dyn ProjectStore>, dir: impl Into<PathBuf>) -> WorkspaceHost {
        let dir = dir.into();
        let dir = normalize(&dir).unwrap_or(dir);
        self.spices = Some(SpiceDrawer { dir, store });
        self
    }

    /// [`WorkspaceHost::with_spice_drawer`] for a drawer folder on this disk: a file store whose only
    /// root is `dir`, which a skin compile uses only to read spices.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_spices_dir(self, dir: impl Into<PathBuf>) -> WorkspaceHost {
        let dir = dir.into();
        let dir = normalize(&dir).unwrap_or(dir);
        let blobs = std::env::temp_dir().join("dotwork-blobs");
        let store = crate::fs_store::FileSystemStore::new(Roots::new([dir.clone()]), blobs, AccessPolicy::RootsOnly);
        self.with_spice_drawer(Arc::new(store), dir)
    }

    /// The spice drawer folder, when one is set.
    pub fn spices_dir(&self) -> Option<&Path> {
        self.spices.as_ref().map(|drawer| drawer.dir.as_path())
    }

    /// The local disk, with the wall clock and dotwork-export's loader and compiler.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn local(config: WorkspaceConfig) -> WorkspaceHost {
        let roots = Roots::new(config.roots);
        let blob_root = config.blob_root.unwrap_or_else(|| std::env::temp_dir().join("dotwork-blobs"));
        let store = crate::fs_store::FileSystemStore::new(roots.clone(), blob_root, config.policy);
        WorkspaceHost::new(Arc::new(store), roots, config.policy, Arc::new(crate::clock::SystemClock)).with_native_export()
    }

    /// Reads `.dotwork` files with this loader.
    pub fn with_loader(mut self, loader: Arc<dyn DotworkLoader>) -> WorkspaceHost {
        self.loader = loader;
        self
    }

    /// Answers `workspace.compile` with this compiler.
    pub fn with_compiler(mut self, compiler: Arc<dyn CompileService>) -> WorkspaceHost {
        self.compiler = Some(compiler);
        self
    }

    /// dotwork-export's loader (both containers) and remix compiler.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_native_export(self) -> WorkspaceHost {
        self.with_loader(Arc::new(crate::native::ExportLoader::default()))
            .with_compiler(Arc::new(crate::native::ExportCompiler))
    }

    pub fn store(&self) -> Arc<dyn ProjectStore> {
        Arc::clone(&self.store)
    }

    pub fn clock(&self) -> Arc<dyn Clock> {
        Arc::clone(&self.clock)
    }

    pub fn roots(&self) -> &Roots {
        &self.roots
    }

    pub fn policy(&self) -> AccessPolicy {
        self.policy
    }

    pub fn loader(&self) -> &dyn DotworkLoader {
        self.loader.as_ref()
    }

    pub fn compiler(&self) -> Option<&dyn CompileService> {
        self.compiler.as_deref()
    }

    // MARK: - Gallery

    /// The projects in the configured roots: boards, `.dotwork` files, skin folders (a folder with
    /// skin.json, which wins over a look.json or module.json beside it), look folders (a folder with
    /// look.json) and Brushwork folders (a folder with book.json). Nothing inside a project folder is
    /// listed (a skin's sub-skins aren't cards of their own). Names starting with `.` are skipped.
    /// `query` keeps projects whose title or file name holds it, ignoring case. Every read goes
    /// through the store.
    pub fn list(&self, kind: Option<ProjectKind>, query: Option<&str>) -> Result<Vec<ProjectCard>, StoreError> {
        let mut cards = Vec::new();
        for root in self.roots.configured() {
            self.scan(&root, 0, &mut cards)?;
        }
        cards.sort_by(|a, b| a.path.cmp(&b.path));
        cards.dedup_by(|a, b| a.path == b.path);
        let query = query.map(str::to_lowercase).filter(|query| !query.is_empty());
        cards.retain(|card| {
            kind.is_none_or(|kind| card.kind == kind)
                && query.as_ref().is_none_or(|query| {
                    card.title.to_lowercase().contains(query)
                        || card.path.file_name().is_some_and(|name| name.to_string_lossy().to_lowercase().contains(query))
                })
        });
        Ok(cards)
    }

    fn scan(&self, dir: &Path, depth: usize, out: &mut Vec<ProjectCard>) -> Result<(), StoreError> {
        if depth > MAX_DEPTH {
            return Ok(());
        }
        let entries = match self.store.list(dir) {
            Ok(entries) => entries,
            Err(StoreError::NotFound(_) | StoreError::Denied { .. }) => return Ok(()),
            Err(error) => return Err(error),
        };
        if let Some(skin) = entries.iter().find(|entry| !entry.is_dir && entry.name == SKIN_FILE) {
            out.push(self.skin_card(dir, skin, &entries));
            return Ok(());
        }
        if let Some(look) = entries.iter().find(|entry| !entry.is_dir && entry.name == LOOK_FILE) {
            out.push(self.look_card(dir, look, &entries));
            return Ok(());
        }
        if let Some(book) = entries.iter().find(|entry| !entry.is_dir && entry.name == BOOK_FILE) {
            out.push(self.book_card(dir, book, &entries));
            return Ok(());
        }
        for entry in &entries {
            if entry.name.starts_with('.') {
                continue;
            }
            if entry.is_dir {
                self.scan(&entry.path, depth + 1, out)?;
                continue;
            }
            let kind = match entry.path.extension().and_then(|ext| ext.to_str()) {
                Some(BOARD_EXTENSION) => ProjectKind::Board,
                Some(DOTWORK_EXTENSION) => ProjectKind::Dotwork,
                _ => continue,
            };
            out.push(file_card(kind, entry));
        }
        Ok(())
    }

    fn look_card(&self, dir: &Path, look_file: &StoreEntry, entries: &[StoreEntry]) -> ProjectCard {
        let look = self.store.read(&look_file.path).ok().and_then(|stored| stored.text().ok().and_then(|text| Look::from_json(text).ok()));
        let tags = look
            .as_ref()
            .map(|look| look.outputs.iter().map(|output| output.kind.as_str().to_string()).collect())
            .unwrap_or_default();
        folder_card(ProjectKind::Look, dir, look_file, entries, look.map(|look| look.name), tags)
    }

    fn book_card(&self, dir: &Path, book_file: &StoreEntry, entries: &[StoreEntry]) -> ProjectCard {
        let book = self.store.read(&book_file.path).ok().and_then(|stored| stored.text().ok().and_then(|text| BookDocument::from_json(text).ok()));
        folder_card(ProjectKind::Brushwork, dir, book_file, entries, book.and_then(|book| book.name), Vec::new())
    }

    /// A skin folder's card: titled by the skin's name, tagged with its pass kinds in pass order. A
    /// skin.json that doesn't read still lists, by its folder's name, so the designer can open it and
    /// see why.
    fn skin_card(&self, dir: &Path, skin_file: &StoreEntry, entries: &[StoreEntry]) -> ProjectCard {
        let skin = self
            .store
            .read(&skin_file.path)
            .ok()
            .and_then(|stored| stored.text().ok().and_then(|text| AuthoredSkin::from_json(text).ok()));
        let mut tags: Vec<String> = Vec::new();
        for pass in skin.iter().flat_map(|skin| skin.passes.iter()) {
            let kind = pass.kind.as_str().to_string();
            if !tags.contains(&kind) {
                tags.push(kind);
            }
        }
        folder_card(ProjectKind::Skin, dir, skin_file, entries, skin.map(|skin| skin.name), tags)
    }

    // MARK: - Roots

    /// The roots, the documents opened outside them and the policy.
    pub fn roots_json(&self) -> Value {
        let show = |paths: Vec<PathBuf>| -> Vec<String> { paths.iter().map(|path| path.display().to_string()).collect() };
        json!({
            "roots": show(self.roots.configured()),
            "opened": show(self.roots.opened()),
            "policy": self.policy.as_str(),
            "editable": self.policy == AccessPolicy::LocalDesktop,
        })
    }

    /// Adds a root: an existing folder (checked through the store once added; refused and taken
    /// back when it isn't one). Only under the desktop policy: elsewhere the host sets the roots, and
    /// a client that could add `/` would reach everything. `false` when it was already a root.
    pub fn add_root(&self, path: &Path) -> Result<bool, CommandError> {
        if self.policy != AccessPolicy::LocalDesktop {
            return Err(CommandError::new(
                "This workspace's folders are set by its host. workspace.roots can remove one here, not add one.",
            ));
        }
        let folder = normalize(path)
            .ok_or_else(|| CommandError::new(format!("A root must be an absolute folder, not {}", path.display())))?;
        if self.roots.configured().contains(&folder) {
            return Ok(false);
        }
        self.roots.add(&folder);
        match self.store.list(&folder) {
            Ok(_) => Ok(true),
            Err(error) => {
                self.roots.remove(&folder);
                Err(CommandError::new(match error {
                    StoreError::NotFound(_) => format!("No folder at {}.", folder.display()),
                    StoreError::Io { .. } => format!("{} isn't a folder.", folder.display()),
                    other => other.to_string(),
                }))
            }
        }
    }

    /// Removes a root. Documents opened from it stay open.
    pub fn remove_root(&self, path: &Path) -> Result<(), CommandError> {
        let folder = normalize(path)
            .ok_or_else(|| CommandError::new(format!("A root must be an absolute folder, not {}", path.display())))?;
        if self.roots.remove(&folder) {
            return Ok(());
        }
        let roots: Vec<String> = self.roots.configured().iter().map(|root| root.display().to_string()).collect();
        Err(CommandError::new(format!(
            "{} isn't a root. Roots: {}",
            folder.display(),
            if roots.is_empty() { "none".to_string() } else { roots.join(", ") }
        )))
    }

    // MARK: - Opening

    /// `workspace.open`: reads and decodes the project at `path` (a board file; a skin folder or its
    /// skin.json; a look folder or its look.json; a Brushwork folder or its book.json, or a book file;
    /// a `.dotwork` in either container), after making it reachable when the policy allows. A board
    /// also grants its folder and the look folders it names; a skin grants only its own folder (a
    /// sub-skin it mounts from elsewhere stays out of reach unless the roots or another open admit
    /// it). Anything that doesn't decode is refused with the reason, and every grant this open added
    /// is taken back.
    pub fn open(&self, path: &Path) -> Result<OpenedProject, CommandError> {
        let normal = normalize(path).ok_or_else(|| CommandError::new(format!("Give an absolute path, not {}", path.display())))?;
        let named = normal
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| matches!(*name, LOOK_FILE | BOOK_FILE | SKIN_FILE))
            .map(str::to_string);
        let target = if named.is_some() { normal.parent().map_or_else(|| normal.clone(), Path::to_path_buf) } else { normal };
        let mut grants = Grants { roots: &self.roots, enabled: self.policy == AccessPolicy::LocalDesktop, added: Vec::new() };
        grants.grant(&target);
        match self.load(&target, named.as_deref(), &mut grants) {
            Ok(loaded) => Ok(OpenedProject {
                kind: loaded.kind,
                path: target,
                file: loaded.file,
                rev: loaded.rev,
                data: loaded.data,
                board_package: loaded.board_package,
                granted: grants.added,
            }),
            Err(error) => {
                grants.revoke();
                Err(error)
            }
        }
    }

    /// Lets go of what opening a project granted (closing it, or an open the caller then refused):
    /// call it once per open. A path another open still holds stays reachable.
    pub fn forget(&self, opened: &OpenedProject) {
        self.release(&opened.granted);
    }

    /// Lets go of one open's grants.
    pub(crate) fn release(&self, granted: &[PathBuf]) {
        for path in granted {
            self.roots.revoke(path);
        }
    }

    fn not_a_project(target: &Path) -> CommandError {
        CommandError::new(format!(
            "Can't open {}: it isn't a board (.layerthing), a look folder (look.json), a Brushwork folder (book.json), a skin folder (skin.json) or a .dotwork file.",
            target.display()
        ))
    }

    /// `named`: the project file the caller named (`look.json`, `book.json`, `skin.json`), which
    /// decides when a folder holds more than one; otherwise a skin.json wins, then look.json, then
    /// book.json.
    fn load(&self, target: &Path, named: Option<&str>, grants: &mut Grants<'_>) -> Result<Loaded, CommandError> {
        let read_error = match self.store.read(target) {
            Ok(stored) => return self.load_file(target, stored, grants),
            Err(error @ StoreError::Denied { .. }) => return Err(CommandError::new(error.to_string())),
            Err(error) => error,
        };
        // Not a file that reads: a project folder?
        match self.store.list(target) {
            Ok(entries) => {
                let has = |name: &str| entries.iter().any(|entry| !entry.is_dir && entry.name == name);
                let asked = |name: &str| named == Some(name) && has(name);
                if asked(LOOK_FILE) {
                    self.load_look(target)
                } else if asked(BOOK_FILE) {
                    self.load_book(target, &target.join(BOOK_FILE))
                } else if has(SKIN_FILE) {
                    self.load_skin(target)
                } else if has(LOOK_FILE) {
                    self.load_look(target)
                } else if has(BOOK_FILE) {
                    self.load_book(target, &target.join(BOOK_FILE))
                } else {
                    Err(WorkspaceHost::not_a_project(target))
                }
            }
            Err(StoreError::NotFound(_)) => Err(CommandError::new(format!("Nothing at {}.", target.display()))),
            Err(_) => Err(CommandError::new(format!("Can't open {}: {read_error}", target.display()))),
        }
    }

    fn load_file(&self, target: &Path, stored: Stored, grants: &mut Grants<'_>) -> Result<Loaded, CommandError> {
        let cant = |message: &dyn std::fmt::Display| CommandError::new(format!("Can't open {}: {message}", target.display()));
        let extension = target.extension().and_then(|ext| ext.to_str());
        let dotwork = |stored: &Stored, grants: &mut Grants<'_>| -> Result<Loaded, CommandError> {
            let project = self.read_dotwork(target, &stored.bytes, Some(grants)).map_err(|error| cant(&error))?;
            Ok(Loaded {
                kind: ProjectKind::Dotwork,
                file: target.to_path_buf(),
                rev: stored.rev.clone(),
                data: ProjectData::Dotwork(Box::new(project)),
                board_package: None,
            })
        };
        let grant_board_looks = |board: &Board, grants: &mut Grants<'_>| {
            // Looks beside the board and saves reach its folder; looks elsewhere, their own folders,
            // and only folders that really are looks: a board can't widen access to anything else.
            // Embedded looks (`bundle:<id>`) live inside the `.layerthing` archive and need no folder grant.
            let folder = target.parent().map_or_else(|| target.to_path_buf(), Path::to_path_buf);
            grants.grant(&folder);
            for spec in &board.canvases {
                if spec.embedded_look_id().is_some() {
                    continue;
                }
                let Some(look) = &spec.look else { continue };
                let look = Path::new(look);
                let joined = if look.is_absolute() { look.to_path_buf() } else { folder.join(look) };
                let joined = if joined.file_name().is_some_and(|name| name == LOOK_FILE) {
                    joined.parent().map_or_else(|| joined.clone(), Path::to_path_buf)
                } else {
                    joined
                };
                grants.grant_if(&joined, |granted| self.store.read(&granted.join(LOOK_FILE)).is_ok());
            }
        };
        if is_zip(&stored.bytes) {
            let zip_board = extension == Some(BOARD_EXTENSION) || is_zip_board_archive(&stored.bytes);
            if zip_board {
                let (board, package) = decode_board_bytes(&stored.bytes).map_err(|error| cant(&error))?;
                grant_board_looks(&board, grants);
                return Ok(Loaded {
                    kind: ProjectKind::Board,
                    file: target.to_path_buf(),
                    rev: stored.rev.clone(),
                    data: ProjectData::Board(Box::new(board)),
                    board_package: package,
                });
            }
            return dotwork(&stored, grants);
        }
        if extension == Some(DOTWORK_EXTENSION) {
            return dotwork(&stored, grants);
        }
        let text = stored.text().map_err(|_| cant(&"it isn't a ZIP .layerthing/.dotwork or UTF-8 JSON."))?;
        let raw: Value = serde_json::from_str(text).map_err(|error| cant(&format!("it isn't JSON ({error}).")))?;
        let format = raw.get("format").and_then(Value::as_str);
        if extension == Some(BOARD_EXTENSION) || format == Some(BOARD_FORMAT) {
            if let Some(other) = format.filter(|format| *format != BOARD_FORMAT) {
                return Err(cant(&format!("it is a \"{other}\" file, not a board ({BOARD_FORMAT}).")));
            }
            let board = Board::from_json(text).map_err(|error| cant(&error))?;
            grant_board_looks(&board, grants);
            return Ok(Loaded {
                kind: ProjectKind::Board,
                file: target.to_path_buf(),
                rev: stored.rev.clone(),
                data: ProjectData::Board(Box::new(board)),
                board_package: None,
            });
        }
        if format == Some(DOTWORK_FORMAT) {
            return dotwork(&stored, grants);
        }
        if format == Some(LOOK_FORMAT) {
            return Err(cant(&"a look is its folder: open the folder that holds look.json."));
        }
        if format == Some(SKIN_FORMAT) {
            return Err(cant(&"a skin is its folder: open the folder that holds skin.json."));
        }
        if raw.get("entities").is_some() && raw.get("scenes").is_some() {
            let book = BookDocument::from_json(text).map_err(|error| cant(&error))?;
            return Ok(Loaded {
                kind: ProjectKind::Brushwork,
                file: target.to_path_buf(),
                rev: stored.rev.clone(),
                data: ProjectData::Brushwork(Box::new(BrushworkProject { book })),
                board_package: None,
            });
        }
        Err(WorkspaceHost::not_a_project(target))
    }

    /// A `.dotwork` at `file`, read by the loader. A progressive manifest's chunks are read through
    /// the store from its folder, and only chunks [`manifest_chunks`] allows: content-addressed files
    /// in a sibling `<name>.assets` folder, each verified by size and hash as it is read. With
    /// `grants` (a designer opening the file outside the roots), each of those chunk files, and
    /// nothing else beside the manifest, becomes reachable; without, only what the roots and earlier
    /// grants reach can be read.
    fn read_dotwork(&self, file: &Path, bytes: &[u8], grants: Option<&mut Grants<'_>>) -> Result<DotworkProject, String> {
        let named = manifest_chunks(file, bytes)?;
        if let Some(grants) = grants {
            for chunk in &named {
                grants.grant(&chunk.path);
            }
        }
        let folder = file.parent().map_or_else(|| file.to_path_buf(), Path::to_path_buf);
        self.loader.load(bytes, &StoreChunks::new(self.store(), folder))
    }

    /// A look folder: the typed look and graph a canvas runs, and what `look.check` says of it.
    fn load_look(&self, folder: &Path) -> Result<Loaded, CommandError> {
        let file = folder.join(LOOK_FILE);
        let cant = |message: &dyn std::fmt::Display| CommandError::new(format!("Can't open {}: {message}", folder.display()));
        let stored = self.store.read(&file).map_err(|error| cant(&error))?;
        let text = stored.text().map_err(|_| cant(&"look.json isn't UTF-8 text."))?;
        let mut problems = Vec::new();
        let graph_text = match self.store.read(&folder.join(GRAPH_FILE)) {
            Ok(graph) => match String::from_utf8(graph.bytes) {
                Ok(text) => Some(text),
                Err(_) => {
                    problems.push("graph.json: The file isn't UTF-8 text.".to_string());
                    None
                }
            },
            Err(StoreError::NotFound(_)) => None,
            Err(error) => {
                problems.push(format!("graph.json: {error}"));
                None
            }
        };
        let loaded = LoadedLook::from_texts(text, graph_text.as_deref()).map_err(|error| cant(&format!("look.json: {error}")))?;
        let mut unknown_keys = detect_unknown_keys(text, LOOK_FILE);
        if let (Some(graph_text), Some(_)) = (&graph_text, &loaded.graph) {
            unknown_keys.extend(detect_unknown_keys(graph_text, GRAPH_FILE));
        }
        problems.extend(loaded.warnings.iter().cloned());
        problems.extend(LookValidator::problems(&loaded.look, loaded.graph.as_ref()));
        Ok(Loaded {
            kind: ProjectKind::Look,
            file,
            rev: stored.rev.clone(),
            data: ProjectData::Look(Box::new(LookProject { loaded, problems, unknown_keys })),
            board_package: None,
        })
    }

    fn load_book(&self, folder: &Path, file: &Path) -> Result<Loaded, CommandError> {
        let cant = |message: &dyn std::fmt::Display| CommandError::new(format!("Can't open {}: {message}", folder.display()));
        let stored = self.store.read(file).map_err(|error| cant(&error))?;
        let text = stored.text().map_err(|_| cant(&"book.json isn't UTF-8 text."))?;
        let book = BookDocument::from_json(text).map_err(|error| cant(&format!("book.json: {error}")))?;
        Ok(Loaded {
            kind: ProjectKind::Brushwork,
            file: file.to_path_buf(),
            rev: stored.rev.clone(),
            data: ProjectData::Brushwork(Box::new(BrushworkProject { book })),
            board_package: None,
        })
    }

    /// A skin folder: its skin.json read strictly and validated. A skin.json that doesn't read
    /// refuses the open; validation problems are listed and don't. Opening a skin grants nothing
    /// beyond the folder the caller named (`open` grants that on the desktop): its sub-skins in that
    /// folder (`skins/tint`) are read through that grant, and a ref outside it (`../shared`, an
    /// absolute path) reaches only what the roots and earlier opens already admit. What a skin
    /// says never widens access.
    fn load_skin(&self, folder: &Path) -> Result<Loaded, CommandError> {
        let file = folder.join(SKIN_FILE);
        let cant = |message: &dyn std::fmt::Display| CommandError::new(format!("Can't open {}: {message}", folder.display()));
        let stored = self.store.read(&file).map_err(|error| cant(&error))?;
        let text = stored.text().map_err(|_| cant(&"skin.json isn't UTF-8 text."))?;
        let skin = AuthoredSkin::from_json(text).map_err(|error| cant(&format!("skin.json: {error}")))?;
        Ok(Loaded {
            kind: ProjectKind::Skin,
            file,
            rev: stored.rev.clone(),
            data: ProjectData::Skin(Box::new(SkinProject::new(skin))),
            board_package: None,
        })
    }

    /// Opens a board file as a session, from the board `open` already read and decoded.
    pub fn open_board(&self, path: &Path) -> Result<BoardSession, CommandError> {
        let opened = self.open(path)?;
        match opened.data {
            ProjectData::Board(board) => Ok(BoardSession::from_board_package(
                self.store(),
                self.clock(),
                Some(opened.path),
                Some(opened.rev),
                *board,
                opened.board_package,
            )),
            _ => {
                self.release(&opened.granted);
                Err(CommandError::new(format!("{} isn't a board (.layerthing).", opened.path.display())))
            }
        }
    }

    // MARK: - Creating

    /// `workspace.create`, inside a root: an empty board; a look copied from `template` (a look
    /// folder) or started from a small Metal scaffold; or a Brushwork book copied from `template` (a
    /// Brushwork folder) or started from a two-orb starter. The new project is named after `title`.
    /// Never replaces anything: something already there is a conflict.
    pub fn create(&self, kind: ProjectKind, template: Option<&Path>, title: &str, folder: &Path) -> Result<ProjectCard, CommandError> {
        let folder = normalize(folder)
            .ok_or_else(|| CommandError::new(format!("Give an absolute folder, not {}", folder.display())))?;
        if !self.roots.admits(&folder, false) {
            return Err(CommandError::new(format!(
                "Can't create in {}: it is outside the workspace's roots.",
                folder.display()
            )));
        }
        let title = title.trim();
        let name: String = title.chars().map(|c| if matches!(c, '/' | '\\' | ':') || c.is_control() { '-' } else { c }).collect();
        if name.is_empty() || name.starts_with('.') {
            return Err(CommandError::new("Give a title, like \"Specks\"."));
        }
        let fail = |error: StoreError| match error {
            StoreError::Conflict { path, .. } => CommandError::new(format!("{} already exists.", path.display())),
            other => CommandError::new(other.to_string()),
        };
        let project_file = match kind {
            ProjectKind::Board => {
                let path = folder.join(format!("{name}.{BOARD_EXTENSION}"));
                let text = Board::new(Vec::new(), None).to_json();
                self.store.write(&path, text.as_bytes(), &ExpectedRev::Absent).map_err(fail)?;
                let modified = self.store.list(&folder).ok().and_then(|entries| {
                    entries.into_iter().find(|entry| entry.path == path).and_then(|entry| entry.modified)
                });
                let modified = modified.or_else(|| Some(self.clock.now()));
                let entry = StoreEntry { path: path.clone(), name: String::new(), is_dir: false, size: 0, modified };
                return Ok(file_card(ProjectKind::Board, &entry));
            }
            ProjectKind::Look => LOOK_FILE,
            ProjectKind::Brushwork => BOOK_FILE,
            ProjectKind::Dotwork => {
                return Err(CommandError::new(
                    "A .dotwork is made by workspace.compile (a remix of another .dotwork) or exported from a designer; workspace.create makes boards, looks and Brushwork books.",
                ))
            }
            ProjectKind::Skin => {
                return Err(CommandError::new(
                    "A skin is a folder with an authored skin.json (dotwork.skin/v1); workspace.create makes boards, looks and Brushwork books. workspace.compile builds a skin folder into a .dotwork.",
                ))
            }
        };
        let dir = folder.join(&name);
        if self.store.list(&dir).is_ok_and(|entries| !entries.is_empty()) || self.store.read(&dir).is_ok() {
            return Err(CommandError::new(format!("{} already exists.", dir.display())));
        }
        match (kind, template) {
            (_, Some(template)) => self.copy_project(template, &dir, title, project_file)?,
            (ProjectKind::Look, None) => self.scaffold_look(&dir, title).map_err(fail)?,
            _ => self.scaffold_book(&dir, title).map_err(fail)?,
        }
        let entries = self.store.list(&dir).map_err(fail)?;
        let file = entries
            .iter()
            .find(|entry| entry.name == project_file)
            .cloned()
            .ok_or_else(|| CommandError::new(format!("No {project_file} in {}", dir.display())))?;
        Ok(match kind {
            ProjectKind::Look => self.look_card(&dir, &file, &entries),
            _ => self.book_card(&dir, &file, &entries),
        })
    }

    /// A look.json with three dials and a Metal output that reads them.
    fn scaffold_look(&self, dir: &Path, title: &str) -> Result<(), StoreError> {
        let look = json!({
            "format": LOOK_FORMAT,
            "version": 1,
            "name": title,
            "outputs": [{ "kind": "metal", "entry": "outputs/metal/look.metal" }],
            "dials": [
                { "id": "paper", "label": "Paper", "type": "color", "default": "#f4f1ea", "sweet": ["#f4f1ea", "#1b1a1f"] },
                { "id": "ink", "label": "Ink", "type": "color", "default": "#2a5cd8", "sweet": ["#e8452c", "#2a5cd8", "#2fb56a"] },
                { "id": "scale", "label": "Scale", "type": "number", "min": 1, "max": 40, "step": 1, "default": 8, "sweet": [4, 16] }
            ],
            "sizes": ["1:1"]
        });
        let text = serde_json::to_string_pretty(&look).unwrap_or_default() + "\n";
        let comment: String = title.chars().filter(|c| !c.is_control()).collect();
        let metal = format!(
            "// {comment}: a starting point.\n\
             //\n\
             // The app pastes the prelude (LTVertexOut, LTFrame), the generated LTDials\n\
             // struct and any spices above this file. Every dial is a float4: a number\n\
             // or a bool is in .x, a colour in .rgb, a seed in all four.\n\
             \n\
             fragment float4 look_main(LTVertexOut in [[stage_in]],\n\
             \x20                         constant LTFrame& frame [[buffer(0)]],\n\
             \x20                         constant LTDials& d [[buffer(1)]]) {{\n\
             \x20   float2 g = in.uv * frame.size / frame.size.y * d.scale.x;\n\
             \x20   float stripe = step(0.5, fract(g.x + g.y));\n\
             \x20   return float4(mix(d.paper.rgb, d.ink.rgb, stripe), 1.0);\n\
             }}\n"
        );
        self.store.write(&dir.join(LOOK_FILE), text.as_bytes(), &ExpectedRev::Absent)?;
        self.store.write(&dir.join("outputs/metal/look.metal"), metal.as_bytes(), &ExpectedRev::Absent)?;
        Ok(())
    }

    /// A book.json: the web designer's two-orb starter book (a dark field and two orbiting spheres
    /// of dots), named `title`.
    fn scaffold_book(&self, dir: &Path, title: &str) -> Result<(), StoreError> {
        let book = json!({
            "name": title,
            "entities": {
                "sky": { "forms": { "main": { "painting": {
                    "shape": "field", "dots": 4000,
                    "colours": ["#0b0d14", "#101420", "#161b2a", "#232c42", "#35415e"]
                } } } },
                "warm_orb": { "forms": { "main": {
                    "painting": { "shape": "sphere", "dots": 5000, "colours": ["#6b4f1d", "#b88a36", "#f2ca4e", "#fae18e", "#fff7d6"] },
                    "flows": [{ "kind": "orbit", "duration": 24, "far": 0.12 }]
                } } },
                "cool_orb": { "forms": { "main": {
                    "painting": { "shape": "sphere", "dots": 5000, "colours": ["#1c2b48", "#3c5c8e", "#6fb7ff", "#a8d3ff", "#e4f2ff"] },
                    "flows": [{ "kind": "orbit", "duration": 28, "far": 0.12 }]
                } } }
            },
            "scenes": [{
                "name": "Scene 1",
                "holds": {
                    "sky": { "as": "main", "at": [0, 0], "size": 1.0 },
                    "warm_orb": { "as": "main", "at": [-0.18, -0.02], "size": 0.42 },
                    "cool_orb": { "as": "main", "at": [0.18, 0.04], "size": 0.42 }
                }
            }]
        });
        let text = serde_json::to_string_pretty(&book).unwrap_or_default() + "\n";
        self.store.write(&dir.join(BOOK_FILE), text.as_bytes(), &ExpectedRev::Absent)?;
        Ok(())
    }

    /// Copies a project folder (every file, every depth, through the store) and names the copy
    /// `title` in its `project_file` (look.json or book.json).
    fn copy_project(&self, template: &Path, dir: &Path, title: &str, project_file: &str) -> Result<(), CommandError> {
        let fail = |error: StoreError| match error {
            StoreError::Conflict { path, .. } => CommandError::new(format!("{} already exists.", path.display())),
            other => CommandError::new(other.to_string()),
        };
        let mut source = normalize(template)
            .ok_or_else(|| CommandError::new(format!("template must be an absolute folder, not {}", template.display())))?;
        if source.file_name().is_some_and(|name| name == project_file) {
            source.pop();
        }
        if dir.starts_with(&source) {
            return Err(CommandError::new(format!("Can't copy {} into itself.", source.display())));
        }
        let project = match self.store.read(&source.join(project_file)) {
            Ok(stored) => stored,
            Err(StoreError::NotFound(_)) => {
                return Err(CommandError::new(format!(
                    "template {} isn't a {} folder: it has no {project_file}.",
                    source.display(),
                    if project_file == LOOK_FILE { "look" } else { "Brushwork" }
                )))
            }
            Err(error) => return Err(fail(error)),
        };
        let mut raw: Value = project
            .text()
            .map_err(fail)
            .and_then(|text| serde_json::from_str(text).map_err(|error| CommandError::new(format!("{project_file}: {error}"))))?;
        if let Value::Object(fields) = &mut raw {
            fields.insert("name".to_string(), Value::from(title));
        }
        let mut pending = vec![(source.clone(), dir.to_path_buf(), 0usize)];
        while let Some((from, to, depth)) = pending.pop() {
            for entry in self.store.list(&from).map_err(fail)? {
                let target = to.join(&entry.name);
                if entry.is_dir {
                    if depth < MAX_DEPTH {
                        pending.push((entry.path, target, depth + 1));
                    }
                } else if from == source && entry.name == project_file {
                    let text = serde_json::to_string_pretty(&raw).unwrap_or_default() + "\n";
                    self.store.write(&target, text.as_bytes(), &ExpectedRev::Absent).map_err(fail)?;
                } else {
                    let bytes = self.store.read(&entry.path).map_err(fail)?.bytes;
                    self.store.write(&target, &bytes, &ExpectedRev::Absent).map_err(fail)?;
                }
            }
        }
        Ok(())
    }

    // MARK: - Compiling

    /// `workspace.compile`: makes a `.dotwork` at `out` (inside the roots, written through the store
    /// at `expected`) from `input`, through the injected compiler, which writes nothing itself:
    ///
    /// - A `.dotwork`: remixed with `overrides`. It is read the way `workspace.open` reads it (a
    ///   progressive manifest's chunks through the store, every asset verified).
    /// - A skin folder, or its skin.json: built by the compiler's skin route (sub-skins inlined,
    ///   each `wgsl` pass compiled), then remixed with `overrides`. Every file the build reads
    ///   (skin.json, sub-skins, shaders, spices) comes through the workspace's store, or the spice
    ///   drawer's ([`WorkspaceHost::with_spice_drawer`]); each is checked again before writing, and a
    ///   file that changed while the build ran leaves `out` untouched.
    ///
    /// Anything else the compiler reads (a slot's picture) goes through the store too. The output is
    /// one self-contained file (JSON or ZIP), never a manifest with chunks. `progress` hears each step
    /// as it happens.
    pub fn compile(
        &self,
        input: &Path,
        overrides: &Value,
        out: &Path,
        expected: &ExpectedRev,
        progress: &mut dyn FnMut(&CompileProgress),
    ) -> Result<Value, CommandError> {
        self.compile_at(input, None, overrides, out, expected, progress)
    }

    /// [`WorkspaceHost::compile`], refusing (before anything is built) when the input file (the
    /// `.dotwork`, or the skin's skin.json) is no longer at `input_rev`, the revision the caller
    /// opened. The reply's `inputRev` is the revision that was built from.
    pub fn compile_at(
        &self,
        input: &Path,
        input_rev: Option<&Rev>,
        overrides: &Value,
        out: &Path,
        expected: &ExpectedRev,
        progress: &mut dyn FnMut(&CompileProgress),
    ) -> Result<Value, CommandError> {
        let compiler = self.compiler.clone().ok_or_else(|| {
            CommandError::new(
                "workspace.compile needs a compiler, and this build has none: the browser build compiles through a server; the Mac app and the CLI use dotwork-export.",
            )
        })?;
        let absolute = |path: &Path, what: &str| {
            normalize(path).ok_or_else(|| CommandError::new(format!("Give {what}, an absolute path, not {}", path.display())))
        };
        let input = absolute(input, "input")?;
        let out = absolute(out, "out")?;
        let is_dotwork = |path: &Path| path.extension().and_then(|ext| ext.to_str()) == Some(DOTWORK_EXTENSION);
        let skin = if is_dotwork(&input) { None } else { Some(self.skin_input(&input)?) };
        if !is_dotwork(&out) {
            return Err(CommandError::new(format!("out must be a .dotwork file, not {}", out.display())));
        }
        if out == input {
            return Err(CommandError::new("out must be another file than input: a remix never replaces the bundle it came from."));
        }
        if !self.roots.admits(&out, false) {
            return Err(CommandError::new(format!(
                "Can't write {}: compile output goes inside the workspace's roots.",
                out.display()
            )));
        }
        match skin {
            Some((folder, stored)) => {
                self.build_skin(compiler.as_ref(), &folder, stored, input_rev, overrides, &out, expected, progress)
            }
            None => self.remix(compiler.as_ref(), &input, input_rev, overrides, &out, expected, progress),
        }
    }

    /// The skin folder `input` names (the folder, or its skin.json) and its skin.json as read now.
    fn skin_input(&self, input: &Path) -> Result<(PathBuf, Stored), CommandError> {
        let folder = if input.file_name().is_some_and(|name| name == SKIN_FILE) {
            input.parent().map_or_else(|| input.to_path_buf(), Path::to_path_buf)
        } else {
            input.to_path_buf()
        };
        match self.store.read(&folder.join(SKIN_FILE)) {
            Ok(stored) => Ok((folder, stored)),
            Err(error @ StoreError::Denied { .. }) => {
                Err(CommandError::new(format!("Can't compile {}: {error}", input.display())))
            }
            Err(_) => Err(CommandError::new(format!(
                "workspace.compile builds a skin folder (one holding skin.json) or remixes a .dotwork, and {} is neither. A look or module folder becomes a .dotwork with `dotwork compile <folder>`.",
                input.display()
            ))),
        }
    }

    /// `input_rev` against the revision just read.
    fn check_input_rev(input: &Path, file: &Path, actual: &Rev, input_rev: Option<&Rev>) -> Result<(), CommandError> {
        match input_rev {
            Some(wanted) if wanted != actual => Err(CommandError::new(format!(
                "Can't compile {}: {} is at {actual}, not inputRev {wanted}; it changed since it was read. Nothing was written.",
                input.display(),
                file.display()
            ))),
            _ => Ok(()),
        }
    }

    /// Writes a compile's bytes over `expected`, with the reasons callers rely on.
    fn write_output(&self, out: &Path, bytes: &[u8], expected: &ExpectedRev) -> Result<Rev, CommandError> {
        self.store.write(out, bytes, expected).map_err(|error| match error {
            StoreError::Conflict { actual: Some(_), .. } if *expected == ExpectedRev::Absent => {
                CommandError::new(format!("{} already exists. Nothing was written.", out.display()))
            }
            other => CommandError::new(format!("{other} Nothing was written.")),
        })
    }

    /// Reads a file for a compiler: a file inside the spice drawer folder, as configured, through the
    /// drawer's store; any other file through the workspace's store alone, so a drawer store that
    /// admits more than its folder never widens what a compile reads. Never the disk directly, and
    /// each store admits only its own roots. Every file read is noted with its revision in `seen`, so
    /// the compile can check nothing it read changed before it writes.
    fn compile_reader<'a>(&'a self, seen: &'a RefCell<Vec<(PathBuf, Rev, bool)>>) -> impl Fn(&Path) -> Result<Vec<u8>, String> + 'a {
        move |path: &Path| {
            let path = normalize(path).ok_or_else(|| format!("Give an absolute path, not {}", path.display()))?;
            let (read, in_drawer) = match self.spices.as_ref().filter(|drawer| path.starts_with(&drawer.dir)) {
                Some(drawer) => (drawer.store.read(&path), true),
                None => (self.store.read(&path), false),
            };
            let stored = read.map_err(|error| error.to_string())?;
            let mut seen = seen.borrow_mut();
            if !seen.iter().any(|(known, _, _)| *known == path) {
                seen.push((path, stored.rev.clone(), in_drawer));
            }
            Ok(stored.bytes)
        }
    }

    /// Each file a compile read, read again: an error naming the first that changed.
    fn check_unchanged(&self, seen: &[(PathBuf, Rev, bool)]) -> Result<(), String> {
        for (path, rev, in_drawer) in seen {
            let store = match (in_drawer, &self.spices) {
                (true, Some(drawer)) => drawer.store.as_ref(),
                _ => self.store.as_ref(),
            };
            match store.read(path) {
                Ok(now) if now.rev == *rev => {}
                _ => {
                    return Err(format!(
                        "{} changed while it compiled, so the build may not match it. Nothing was written; compile again.",
                        path.display()
                    ))
                }
            }
        }
        Ok(())
    }

    /// A `.dotwork` remixed with `overrides`.
    #[allow(clippy::too_many_arguments)]
    fn remix(
        &self,
        compiler: &dyn CompileService,
        input: &Path,
        input_rev: Option<&Rev>,
        overrides: &Value,
        out: &Path,
        expected: &ExpectedRev,
        progress: &mut dyn FnMut(&CompileProgress),
    ) -> Result<Value, CommandError> {
        let stored = self.store.read(input).map_err(|error| CommandError::new(error.to_string()))?;
        WorkspaceHost::check_input_rev(input, input, &stored.rev, input_rev)?;
        let seen = RefCell::new(Vec::new());
        let read = self.compile_reader(&seen);
        let mut events: Vec<Value> = Vec::new();
        let mut step = |event: CompileProgress| {
            progress(&event);
            events.push(event.to_json());
        };
        let cant = |error: String| CommandError::new(format!("Can't compile {}: {error}", input.display()));
        // The input as `workspace.open` reads it: a progressive manifest's chunks through the store,
        // granting nothing new, every asset verified before the compiler sees it.
        step(CompileProgress::new("read", "Reading and verifying the bundle", 0.1));
        let project = self.read_dotwork(input, &stored.bytes, None).map_err(cant)?;
        let output = compiler.compile(&project, overrides, &read, &mut step).map_err(cant)?;
        let rev = self.write_output(out, &output.bytes, expected)?;
        step(CompileProgress::new("write", format!("Wrote {}", out.display()), 1.0));
        Ok(json!({
            "input": input.display().to_string(),
            "source": "dotwork",
            "inputRev": stored.rev.as_str(),
            "path": out.display().to_string(),
            "rev": rev.as_str(),
            "container": output.container.as_str(),
            "bytes": output.bytes.len(),
            "ran": output.ran,
            "kept": output.kept,
            "skinHash": output.skin_hash,
            "receipt": output.receipt,
            "compiler": compiler.name(),
            "progress": events,
        }))
    }

    /// A skin folder built through the compiler's skin route, then remixed with `overrides`.
    #[allow(clippy::too_many_arguments)]
    fn build_skin(
        &self,
        compiler: &dyn CompileService,
        folder: &Path,
        stored: Stored,
        input_rev: Option<&Rev>,
        overrides: &Value,
        out: &Path,
        expected: &ExpectedRev,
        progress: &mut dyn FnMut(&CompileProgress),
    ) -> Result<Value, CommandError> {
        let file = folder.join(SKIN_FILE);
        WorkspaceHost::check_input_rev(folder, &file, &stored.rev, input_rev)?;
        let seen = RefCell::new(vec![(file, stored.rev.clone(), false)]);
        let read = self.compile_reader(&seen);
        let mut events: Vec<Value> = Vec::new();
        let mut step = |event: CompileProgress| {
            progress(&event);
            events.push(event.to_json());
        };
        let cant = |error: String| CommandError::new(format!("Can't compile {}: {error}", folder.display()));
        step(CompileProgress::new("read", "Reading the skin through the workspace", 0.1));
        let output: CompileOutput =
            compiler.compile_skin(folder, self.spices_dir(), overrides, &read, &mut step).map_err(cant)?;
        // Whatever the build read must still be there as it was read.
        self.check_unchanged(&seen.borrow()).map_err(cant)?;
        let rev = self.write_output(out, &output.bytes, expected)?;
        step(CompileProgress::new("write", format!("Wrote {}", out.display()), 1.0));
        let sources: Vec<Value> = seen
            .borrow()
            .iter()
            .map(|(path, rev, in_drawer)| {
                json!({ "path": path.display().to_string(), "rev": rev.as_str(), "drawer": in_drawer })
            })
            .collect();
        Ok(json!({
            "input": folder.display().to_string(),
            "source": "skin",
            "inputRev": stored.rev.as_str(),
            "path": out.display().to_string(),
            "rev": rev.as_str(),
            "container": output.container.as_str(),
            "bytes": output.bytes.len(),
            "ran": output.ran,
            "kept": output.kept,
            "skinHash": output.skin_hash,
            "receipt": output.receipt,
            "compiler": compiler.name(),
            "sources": sources,
            "progress": events,
        }))
    }

    // MARK: - Checking

    /// `look.check` through the store: `{folder, name?, ok, problems, unknownKeys}`, the same result
    /// and messages as [`dotwork_schema::look_check`], which reads the disk directly.
    pub fn look_check(&self, path: &Path) -> Value {
        let Some(mut folder) = normalize(path) else {
            return check_result(Map::new(), vec![format!("Give an absolute path, not {}", path.display())], Vec::new());
        };
        if folder.file_name().is_some_and(|name| name == LOOK_FILE) {
            folder.pop();
        }
        let shown = folder.display().to_string();
        let mut fields = Map::new();
        fields.insert("folder".into(), Value::from(shown.clone()));
        let stored = match self.store.read(&folder.join(LOOK_FILE)) {
            Ok(stored) => stored,
            Err(StoreError::NotFound(_)) => return check_result(fields, vec![format!("No look.json in {shown}")], Vec::new()),
            Err(error) => return check_result(fields, vec![error.to_string()], Vec::new()),
        };
        let Ok(text) = stored.text() else {
            return check_result(fields, vec!["look.json: The file isn't UTF-8 text.".to_string()], Vec::new());
        };
        let look = match Look::from_json(text) {
            Ok(look) => look,
            Err(error) => return check_result(fields, vec![format!("look.json: {error}")], Vec::new()),
        };
        fields.insert("name".into(), Value::from(look.name.clone()));
        let mut unknown = detect_unknown_keys(text, LOOK_FILE);
        let mut problems = Vec::new();
        let mut graph = None;
        if let Ok(stored) = self.store.read(&folder.join(GRAPH_FILE)) {
            let decoded = stored
                .text()
                .map_err(|_| "The file isn't UTF-8 text.".to_string())
                .and_then(|text| dotwork_schema::GraphSpec::from_json(text).map(|graph| (graph, text)).map_err(|error| error.to_string()));
            match decoded {
                Ok((decoded, text)) => {
                    graph = Some(decoded);
                    unknown.extend(detect_unknown_keys(text, GRAPH_FILE));
                }
                Err(message) => problems.push(format!("graph.json: {message}")),
            }
        }
        problems.extend(LookValidator::problems(&look, graph.as_ref()));
        check_result(fields, problems, unknown)
    }

    // MARK: - Commands

    /// Answers a `workspace.*` command.
    pub fn dispatch(&self, command: &str, params: &Value) -> Result<Value, CommandError> {
        let text = |key: &str| params.get(key).and_then(Value::as_str);
        let path = |key: &str| -> Result<PathBuf, CommandError> {
            text(key).map(PathBuf::from).ok_or_else(|| CommandError::new(format!("Give {key}, an absolute path.")))
        };
        match command {
            "workspace.roots" => {
                let mut result = self.roots_json();
                if let Some(add) = text("add") {
                    let added = self.add_root(Path::new(add))?;
                    result = self.roots_json();
                    result["added"] = Value::Bool(added);
                }
                if let Some(remove) = text("remove") {
                    self.remove_root(Path::new(remove))?;
                    let added = result.get("added").cloned();
                    result = self.roots_json();
                    if let Some(added) = added {
                        result["added"] = added;
                    }
                    result["removed"] = Value::Bool(true);
                }
                Ok(result)
            }
            "workspace.list" => {
                let kind = match text("kind") {
                    None => None,
                    Some(word) => Some(ProjectKind::parse(word).ok_or_else(|| {
                        CommandError::new(format!("No kind {word}. Kinds: board, look, dotwork, brushwork, skin"))
                    })?),
                };
                let cards = self.list(kind, text("query")).map_err(|error| CommandError::new(error.to_string()))?;
                Ok(json!({ "projects": cards.iter().map(ProjectCard::to_json).collect::<Vec<_>>() }))
            }
            "workspace.open" => Ok(self.open(&path("path")?)?.to_json()),
            "workspace.create" => {
                let kind = text("kind")
                    .and_then(ProjectKind::parse)
                    .ok_or_else(|| CommandError::new("Give a kind: board, look or brushwork."))?;
                let title = text("title").ok_or_else(|| CommandError::new("Give a title, like \"Specks\"."))?;
                let template = text("template").map(PathBuf::from);
                let card = self.create(kind, template.as_deref(), title, &path("folder")?)?;
                Ok(card.to_json())
            }
            "workspace.compile" => {
                let expected = ExpectedRev::parse(text("expectedRev")).map_err(|error| CommandError::new(error.to_string()))?;
                let input_rev = match text("inputRev") {
                    None => None,
                    Some(rev) => Some(Rev::parse(rev).ok_or_else(|| {
                        CommandError::new(StoreError::BadRev(rev.to_string()).to_string())
                    })?),
                };
                let overrides = params.get("overrides").cloned().unwrap_or(Value::Null);
                self.compile_at(
                    &path("input")?,
                    input_rev.as_ref(),
                    &overrides,
                    &path("out")?,
                    &expected,
                    &mut |_: &CompileProgress| {},
                )
            }
            other => Err(CommandError::new(format!("No workspace command {other}."))),
        }
    }
}

fn is_zip_board_archive(bytes: &[u8]) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        dotwork_export::is_board_archive(bytes)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = bytes;
        false
    }
}

fn file_card(kind: ProjectKind, entry: &StoreEntry) -> ProjectCard {
    let title = entry.path.file_stem().map_or_else(|| entry.name.clone(), |stem| stem.to_string_lossy().into_owned());
    ProjectCard {
        id: entry.path.display().to_string(),
        title,
        kind,
        path: entry.path.clone(),
        updated_at: entry.modified,
        thumbnail_path: None,
        tags: Vec::new(),
    }
}

/// A look, Brushwork or skin folder's card: titled by the project's own name, else the folder's.
fn folder_card(
    kind: ProjectKind,
    dir: &Path,
    project_file: &StoreEntry,
    entries: &[StoreEntry],
    name: Option<String>,
    tags: Vec<String>,
) -> ProjectCard {
    let folder_name = dir.file_name().map_or_else(|| dir.display().to_string(), |name| name.to_string_lossy().into_owned());
    let thumbnail = THUMBNAILS
        .iter()
        .find_map(|name| entries.iter().find(|entry| !entry.is_dir && entry.name == *name))
        .map(|entry| entry.path.clone());
    ProjectCard {
        id: dir.display().to_string(),
        title: name.filter(|name| !name.trim().is_empty()).unwrap_or(folder_name),
        kind,
        path: dir.to_path_buf(),
        updated_at: project_file.modified,
        thumbnail_path: thumbnail,
        tags,
    }
}

fn check_result(mut fields: Map<String, Value>, problems: Vec<String>, unknown: Vec<String>) -> Value {
    fields.insert("ok".into(), Value::Bool(problems.is_empty() && unknown.is_empty()));
    fields.insert("problems".into(), Value::from(problems));
    fields.insert("unknownKeys".into(), Value::from(unknown));
    Value::Object(fields)
}
