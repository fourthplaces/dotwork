//! Typed projects: what `workspace.open` loads, checks and the [`Studio`](crate::Studio) keeps open,
//! and the two services a host injects into the [`WorkspaceHost`](crate::WorkspaceHost) for
//! `.dotwork` files: a [`DotworkLoader`] (read and verify a bundle) and a [`CompileService`] (the
//! remix compiler).
//!
//! This module is portable: [`JsonDotworkLoader`] reads the JSON form of a `.dotwork` with dotwork-schema
//! and checks every asset against its hash and size, which is all a wasm build has. Native builds inject
//! `ExportLoader` and `ExportCompiler` (dotwork-export: ZIP bundles, the progressive reader, the
//! four-stage compiler), which [`WorkspaceHost::local`](crate::WorkspaceHost::local) does by itself.
//!
//! A progressive `.dotwork` is a JSON manifest whose heavy assets are content-hashed chunk files in a
//! sibling folder (`book.dotwork` keeps them in `book.dotwork.assets/<sha256>.<ext>`). Loaders reach
//! chunks only through a [`StoreChunks`]: the workspace's store, relative to the manifest's folder,
//! so a chunk is read under the same roots, grants and policy as the manifest, never from the disk
//! directly. [`manifest_chunks`] checks every chunk a manifest names before anything is read.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine as _;
use dotwork_runtime::schema::{Board, BookDocument, DotworkBundle, DOTWORK_FORMAT};
use serde_json::{json, Value};

use crate::canvas::LoadedLook;
use crate::sha256::{content_hash, HASH_PREFIX};
use crate::store::{normalize, ProjectStore, Rev};
use crate::workspace::ProjectKind;

/// The file that makes a folder a Brushwork project: a `BookDocument` (dotwork-schema's `book`
/// module, libs/stage-protocol's `BookDocument`). Beside it go the book's pictures (`plates/...`),
/// the way a look folder holds `look.json` and its outputs.
pub const BOOK_FILE: &str = "book.json";

const ZIP_MAGIC: &[u8] = b"PK\x03\x04";
const EMPTY_ZIP_MAGIC: &[u8] = b"PK\x05\x06";

/// Whether bytes are a ZIP (the binary `.dotwork` container) rather than JSON.
pub fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(ZIP_MAGIC) || bytes.starts_with(EMPTY_ZIP_MAGIC)
}

/// Which container a `.dotwork` was read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundleContainer {
    /// One JSON file, every asset inline.
    Json,
    /// A JSON manifest with some assets in content-hashed chunk files beside it.
    Progressive,
    Zip,
}

impl BundleContainer {
    /// ZIP or JSON, from the first bytes. Whether a JSON file is progressive takes reading it.
    pub fn of(bytes: &[u8]) -> BundleContainer {
        if is_zip(bytes) {
            BundleContainer::Zip
        } else {
            BundleContainer::Json
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            BundleContainer::Json => "json",
            BundleContainer::Progressive => "progressive",
            BundleContainer::Zip => "zip",
        }
    }
}

/// A `.dotwork` as read and verified: the bundle (its assets' `dataBase64` and `chunk` cleared) and
/// each asset's bytes by key, the same split as dotwork-export's `PackedBundle`.
#[derive(Clone, Debug, PartialEq)]
pub struct DotworkProject {
    pub container: BundleContainer,
    pub bundle: DotworkBundle,
    pub assets: BTreeMap<String, Vec<u8>>,
    /// The chunk files read for a progressive manifest, as it names them (relative to its folder),
    /// each once. Empty for the other containers.
    pub chunks: Vec<String>,
}

impl DotworkProject {
    /// The poster's media type and bytes, when the bundle has one.
    pub fn poster(&self) -> Option<(&str, &[u8])> {
        let key = self.bundle.baked.poster.as_ref()?;
        let asset = self.bundle.baked.assets.get(key)?;
        Some((asset.mime_type.as_str(), self.assets.get(key)?.as_slice()))
    }

    /// What a host shows of a bundle before playing it.
    pub fn to_json(&self) -> Value {
        let bundle = &self.bundle;
        let skin = &bundle.skin;
        let asset_bytes: u64 = self.assets.values().map(|bytes| bytes.len() as u64).sum();
        json!({
            "container": self.container.as_str(),
            "format": bundle.format,
            "version": bundle.version,
            "runtimeClass": bundle.runtime_class.as_str(),
            "skinHash": bundle.skin_hash,
            "document": skin.document.id,
            "modules": skin.modules.keys().collect::<Vec<_>>(),
            "params": skin.document.interface.params.iter().map(|param| param.id.as_str()).collect::<Vec<_>>(),
            "slots": skin
                .slots
                .iter()
                .map(|slot| json!({ "id": slot.id, "kind": slot.kind, "label": slot.label }))
                .collect::<Vec<_>>(),
            "scenes": skin.document.scenes.iter().map(|scene| scene.id.as_str()).collect::<Vec<_>>(),
            "stages": skin
                .stages
                .iter()
                .map(|stage| json!({ "id": stage.id, "tier": stage.tier, "run": stage.run }))
                .collect::<Vec<_>>(),
            "platforms": bundle.baked.platforms,
            "shaders": bundle.baked.shaders.keys().collect::<Vec<_>>(),
            "assets": { "count": self.assets.len(), "bytes": asset_bytes },
            "chunks": self.chunks.len(),
            "poster": self.poster().map(|(mime_type, _)| mime_type),
            "config": { "scene": bundle.config.scene, "seed": bundle.config.seed },
            "receipt": bundle.receipt.is_some(),
        })
    }
}

// MARK: - Progressive chunks

/// A progressive manifest's chunk folder is named after it with this suffix: `book.dotwork` keeps its
/// chunks in `book.dotwork.assets/` (dotwork-export's `ASSETS_SUFFIX`).
pub const CHUNK_FOLDER_SUFFIX: &str = ".assets";

/// Chunk files read through the workspace's store, relative to a manifest's folder. It owns what it
/// needs (the store handle and the folder), so a reader may keep it, as dotwork-export's progressive
/// reader keeps its chunk source. Every read goes through the store, under its roots, grants and
/// policy; a chunk path that is absolute or climbs out of the folder is refused before any read.
#[derive(Clone)]
pub struct StoreChunks {
    store: Arc<dyn ProjectStore>,
    folder: PathBuf,
}

impl fmt::Debug for StoreChunks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoreChunks").field("folder", &self.folder).finish_non_exhaustive()
    }
}

impl StoreChunks {
    /// Chunks of a manifest in `folder` (absolute), read through `store`.
    pub fn new(store: Arc<dyn ProjectStore>, folder: impl Into<PathBuf>) -> StoreChunks {
        let folder = folder.into();
        let folder = normalize(&folder).unwrap_or(folder);
        StoreChunks { store, folder }
    }

    /// The manifest's folder.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Where a chunk is: `/`-separated, relative, with no empty, `.` or `..` part and no `\`, `:` or
    /// NUL, inside the folder.
    pub fn resolve(&self, chunk: &str) -> Result<PathBuf, String> {
        let refuse = || format!("\"{}\" isn't a chunk path: a chunk is a relative path inside the manifest's folder.", chunk.escape_debug());
        if chunk.is_empty() || chunk.starts_with('/') || chunk.chars().any(|c| matches!(c, '\\' | ':' | '\0')) {
            return Err(refuse());
        }
        let mut path = self.folder.clone();
        for part in chunk.split('/') {
            if part.is_empty() || part == "." || part == ".." {
                return Err(refuse());
            }
            path.push(part);
        }
        match normalize(&path) {
            Some(path) if path.starts_with(&self.folder) && path != self.folder => Ok(path),
            _ => Err(refuse()),
        }
    }

    /// Exactly `size` bytes of a chunk, read through the store. The caller checks them against the
    /// asset's hash.
    pub fn read(&self, chunk: &str, size: u64) -> Result<Vec<u8>, String> {
        let path = self.resolve(chunk)?;
        let stored = self.store.read(&path).map_err(|error| format!("Chunk \"{chunk}\": {error}"))?;
        if stored.bytes.len() as u64 != size {
            return Err(format!("Chunk \"{chunk}\" holds {} bytes; the manifest declares {size}.", stored.bytes.len()));
        }
        Ok(stored.bytes)
    }
}

/// One chunk a progressive manifest names, checked by [`manifest_chunks`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestChunk {
    /// The asset's key.
    pub key: String,
    /// The chunk as the manifest names it, relative to the manifest's folder.
    pub chunk: String,
    /// Where it is.
    pub path: PathBuf,
    /// Its declared size.
    pub size: u64,
}

/// The chunks a JSON `.dotwork` manifest at `manifest` names, each checked before anything is read:
/// a file in a sibling chunk folder (`<name>.assets/`) named by the asset's own SHA-256 (`<hex>` or
/// `<hex>.<ext>`), with a declared size. So a manifest can point only at content-addressed files
/// beside it, never at another file or folder. A ZIP, or bytes that don't read as a manifest, name
/// none here; the loader says what is wrong with them.
pub fn manifest_chunks(manifest: &Path, bytes: &[u8]) -> Result<Vec<ManifestChunk>, String> {
    if is_zip(bytes) {
        return Ok(Vec::new());
    }
    let Ok(text) = std::str::from_utf8(bytes) else { return Ok(Vec::new()) };
    let Ok(raw) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return Ok(Vec::new()) };
    let Some(assets) = raw.pointer("/baked/assets").and_then(Value::as_object) else { return Ok(Vec::new()) };
    let folder = manifest
        .parent()
        .and_then(normalize)
        .ok_or_else(|| format!("{} isn't a file in a folder.", manifest.display()))?;
    let mut out = Vec::new();
    for (key, asset) in assets {
        let chunk = match asset.get("chunk") {
            None | Some(Value::Null) => continue,
            Some(Value::String(chunk)) => chunk,
            Some(_) => return Err(format!("Asset \"{key}\" has a chunk that isn't a path.")),
        };
        let refuse = || {
            format!(
                "Asset \"{key}\" names the chunk \"{}\"; a chunk is <name>{CHUNK_FOLDER_SUFFIX}/<its sha256>.<ext> beside the manifest.",
                chunk.escape_debug()
            )
        };
        let digest = asset
            .get("hash")
            .and_then(Value::as_str)
            .and_then(|hash| hash.strip_prefix(HASH_PREFIX))
            .filter(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
            .ok_or_else(|| format!("Asset \"{key}\" has no sha256 hash to name its chunk by."))?;
        let mut parts = chunk.split('/');
        let (Some(dir), Some(file), None) = (parts.next(), parts.next(), parts.next()) else { return Err(refuse()) };
        let plain = |part: &str| !part.chars().any(|c| matches!(c, '\\' | ':' | '\0'));
        let sibling = dir.len() > CHUNK_FOLDER_SUFFIX.len() && dir.ends_with(CHUNK_FOLDER_SUFFIX) && plain(dir);
        let named = file == digest
            || file
                .strip_prefix(digest)
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(|ext| !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric()));
        if !sibling || !named {
            return Err(refuse());
        }
        let size = asset
            .get("bytes")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("Asset \"{key}\" is the chunk \"{chunk}\" but declares no size."))?;
        let path = folder.join(dir).join(file);
        if normalize(&path).as_ref() != Some(&path) || !path.starts_with(&folder) {
            return Err(refuse());
        }
        out.push(ManifestChunk { key: key.clone(), chunk: chunk.clone(), path, size });
    }
    Ok(out)
}

// MARK: - Loaders

/// Reads and verifies a `.dotwork` from its bytes (already read through the store); a progressive
/// manifest's chunks come from `chunks`, never from anywhere else. It must refuse anything that
/// isn't a closed, playable bundle whose every asset matches its declared hash and size.
pub trait DotworkLoader: Send + Sync {
    /// A word for replies and logs (`"json"`, `"dotwork-export"`).
    fn name(&self) -> &'static str;
    fn load(&self, bytes: &[u8], chunks: &StoreChunks) -> Result<DotworkProject, String>;
}

/// The portable loader: the JSON container, inline assets (`dataBase64`) and a progressive
/// manifest's chunks (through [`StoreChunks`]), each checked against its declared hash and size
/// after the bundle's own problems. It reads every chunk when it opens a bundle, deferring none, and
/// accepts no bytes it hasn't checked. ZIP bundles need a native loader.
#[derive(Clone, Copy, Debug, Default)]
pub struct JsonDotworkLoader;

impl DotworkLoader for JsonDotworkLoader {
    fn name(&self) -> &'static str {
        "json"
    }

    fn load(&self, bytes: &[u8], chunks: &StoreChunks) -> Result<DotworkProject, String> {
        if is_zip(bytes) {
            return Err("This .dotwork is a ZIP. This build reads only the JSON form; the ZIP form needs the native loader (dotwork-export).".to_string());
        }
        let text = std::str::from_utf8(bytes).map_err(|_| "A .dotwork is a ZIP or UTF-8 JSON; this is neither.".to_string())?;
        let mut bundle = DotworkBundle::from_json(text.trim_start_matches('\u{feff}')).map_err(|error| error.to_string())?;
        if bundle.format != DOTWORK_FORMAT {
            return Err(format!("This is a \"{}\" file, not a .dotwork bundle ({DOTWORK_FORMAT}).", bundle.format));
        }
        // The manifest first: nothing is fetched for a bundle that can't play.
        let problems = bundle.problems();
        if !problems.is_empty() {
            return Err(format!("The bundle isn't playable:\n{}", problems.join("\n")));
        }
        let mut assets = BTreeMap::new();
        let mut read = Vec::new();
        for (key, asset) in &bundle.baked.assets {
            let bytes = match (asset.data_base64.as_deref(), asset.chunk.as_deref()) {
                (Some(data), None) => base64::engine::general_purpose::STANDARD
                    .decode(data.trim())
                    .map_err(|error| format!("Asset \"{key}\" isn't base64: {error}."))?,
                (None, Some(chunk)) => {
                    let size = asset
                        .bytes
                        .ok_or_else(|| format!("Asset \"{key}\" is the chunk \"{chunk}\" but declares no size."))?;
                    read.push(chunk.to_string());
                    chunks.read(chunk, size)?
                }
                _ => return Err(format!("Asset \"{key}\" needs exactly one of dataBase64 or chunk.")),
            };
            let actual = content_hash(&bytes);
            if actual != asset.hash {
                return Err(format!("Asset \"{key}\" declares {}, but its bytes hash to {actual}.", asset.hash));
            }
            if let Some(declared) = asset.bytes {
                if declared != bytes.len() as u64 {
                    return Err(format!("Asset \"{key}\" declares {declared} bytes; it holds {}.", bytes.len()));
                }
            }
            assets.insert(key.clone(), bytes);
        }
        for asset in bundle.baked.assets.values_mut() {
            asset.data_base64 = None;
            asset.chunk = None;
        }
        read.sort();
        read.dedup();
        let container = if read.is_empty() { BundleContainer::Json } else { BundleContainer::Progressive };
        Ok(DotworkProject { container, bundle, assets, chunks: read })
    }
}

/// A look folder as opened: the typed look and graph (what a canvas runs) and what `look.check`
/// would say about it (`problems` includes a graph.json that doesn't read). Problems don't stop an
/// open, as they don't stop the app showing a look.
#[derive(Clone, Debug)]
pub struct LookProject {
    pub loaded: LoadedLook,
    pub problems: Vec<String>,
    pub unknown_keys: Vec<String>,
}

/// A Brushwork book as opened.
#[derive(Clone, Debug, PartialEq)]
pub struct BrushworkProject {
    pub book: BookDocument,
}

/// A skin folder as opened: its authored `skin.json` (`dotwork.skin/v1`), read strictly, and what
/// [`Skin::validate`](dotwork_runtime::schema::skin::Skin::validate) says of it. Problems don't stop an open,
/// as they don't stop a look opening; the compiler refuses a skin that has them. Sub-skins (`skin`
/// passes) are resolved and inlined only by the exporter when the skin is compiled, read through the
/// workspace's store; opening a skin grants nothing for them.
#[derive(Clone, Debug, PartialEq)]
pub struct SkinProject {
    pub skin: dotwork_runtime::schema::skin::Skin,
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
}

impl SkinProject {
    /// The skin and its validation.
    pub fn new(skin: dotwork_runtime::schema::skin::Skin) -> SkinProject {
        let validation = skin.validate();
        SkinProject { skin, problems: validation.problems, warnings: validation.warnings }
    }

    pub fn to_json(&self) -> Value {
        let skin = &self.skin;
        let mut kinds: Vec<&str> = Vec::new();
        for pass in &skin.passes {
            if !kinds.contains(&pass.kind.as_str()) {
                kinds.push(pass.kind.as_str());
            }
        }
        json!({
            "id": skin.id,
            "name": skin.name,
            "about": skin.about,
            "runtimeClass": skin.effective_runtime_class().as_str(),
            "passes": skin
                .passes
                .iter()
                .map(|pass| json!({ "id": pass.id, "kind": pass.kind.as_str(), "stage": pass.effective_stage().to_string(), "ref": pass.reference }))
                .collect::<Vec<_>>(),
            "passKinds": kinds,
            "params": skin.params.iter().map(|param| param.id.as_str()).collect::<Vec<_>>(),
            "slots": skin
                .slots
                .iter()
                .map(|slot| json!({ "id": slot.id, "kind": slot.kind.as_str(), "label": slot.label }))
                .collect::<Vec<_>>(),
            "signals": skin.signals.iter().map(|signal| signal.id.as_str()).collect::<Vec<_>>(),
            "scenes": skin.scenes.iter().map(|scene| scene.id.as_str()).collect::<Vec<_>>(),
            "output": skin.output_port().map(|(pass, port)| format!("{pass}.{port}")),
            "ok": self.problems.is_empty(),
            "problems": self.problems,
            "warnings": self.warnings,
        })
    }
}

/// The typed content of an opened project. Each kind is boxed: a look or a bundle is large, and a
/// project moves between the workspace, the studio and the bridges.
#[derive(Clone, Debug)]
pub enum ProjectData {
    Board(Box<Board>),
    Look(Box<LookProject>),
    Dotwork(Box<DotworkProject>),
    Brushwork(Box<BrushworkProject>),
    Skin(Box<SkinProject>),
}

impl ProjectData {
    pub fn kind(&self) -> ProjectKind {
        match self {
            ProjectData::Board(_) => ProjectKind::Board,
            ProjectData::Look(_) => ProjectKind::Look,
            ProjectData::Dotwork(_) => ProjectKind::Dotwork,
            ProjectData::Brushwork(_) => ProjectKind::Brushwork,
            ProjectData::Skin(_) => ProjectKind::Skin,
        }
    }

    /// The project's own name, when its file gives one.
    pub fn title(&self) -> Option<String> {
        match self {
            ProjectData::Board(_) => None,
            ProjectData::Look(look) => Some(look.loaded.look.name.clone()),
            ProjectData::Dotwork(dotwork) => Some(dotwork.bundle.skin.document.id.clone()).filter(|id| !id.is_empty()),
            ProjectData::Brushwork(brushwork) => brushwork.book.name.clone(),
            ProjectData::Skin(skin) => Some(skin.skin.name.clone()).filter(|name| !name.trim().is_empty()),
        }
    }

    /// A summary of what was loaded, by kind.
    pub fn to_json(&self) -> Value {
        match self {
            ProjectData::Board(board) => {
                let pages: Vec<Value> = match &board.pages {
                    Some(pages) => pages.iter().map(|page| json!({ "id": page.id, "name": page.name })).collect(),
                    None => vec![json!({ "id": "p1", "name": "Page 1" })],
                };
                json!({
                    "pages": pages,
                    "canvases": board
                        .canvases
                        .iter()
                        .map(|canvas| json!({ "id": canvas.id, "look": canvas.look, "url": canvas.url, "page": canvas.page }))
                        .collect::<Vec<_>>(),
                })
            }
            ProjectData::Look(project) => {
                let look = &project.loaded.look;
                json!({
                    "name": look.name,
                    "outputs": look.outputs.iter().map(|output| output.kind.as_str()).collect::<Vec<_>>(),
                    "dials": look.dials.iter().map(|dial| dial.id.as_str()).collect::<Vec<_>>(),
                    "graph": project.loaded.graph.is_some(),
                    "ok": project.problems.is_empty() && project.unknown_keys.is_empty(),
                    "problems": project.problems,
                    "unknownKeys": project.unknown_keys,
                })
            }
            ProjectData::Dotwork(dotwork) => dotwork.to_json(),
            ProjectData::Brushwork(brushwork) => {
                let book = &brushwork.book;
                json!({
                    "name": book.name,
                    "entities": book.entities.keys().collect::<Vec<_>>(),
                    "scenes": book.scenes.iter().map(|scene| scene.name.clone()).collect::<Vec<_>>(),
                    "backplates": book.backplates.as_ref().map_or(0, Vec::len),
                })
            }
            ProjectData::Skin(skin) => skin.to_json(),
        }
    }
}

/// Optional embedded payload carried by a single-file ZIP `.dotwork-board` archive
/// (`preview.png`, `skins/<id>/...`, `assets/...`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EmbeddedBoardPackage {
    pub preview_png: Option<Vec<u8>>,
    pub entries: BTreeMap<String, Vec<u8>>,
}

/// What `workspace.open` found and loaded.
#[derive(Clone, Debug)]
pub struct OpenedProject {
    pub kind: ProjectKind,
    /// The board file, the look, Brushwork or skin folder, or the `.dotwork` file.
    pub path: PathBuf,
    /// The file that was read: the board, `look.json`, `book.json`, `skin.json` or the `.dotwork`.
    pub file: PathBuf,
    /// That file's revision when it was read.
    pub rev: Rev,
    pub data: ProjectData,
    /// Embedded skins, assets, and preview thumbnail when `path` was a ZIP `.dotwork-board` archive.
    pub board_package: Option<EmbeddedBoardPackage>,
    /// What this open made reachable outside the roots (desktop policy only); empty inside them.
    pub granted: Vec<PathBuf>,
}

impl OpenedProject {
    /// `{kind, path, file, rev, title, granted, project}`.
    pub fn to_json(&self) -> Value {
        json!({
            "kind": self.kind.as_str(),
            "path": self.path.display().to_string(),
            "file": self.file.display().to_string(),
            "rev": self.rev.as_str(),
            "title": self.data.title(),
            "granted": self.granted.iter().map(|path| path.display().to_string()).collect::<Vec<_>>(),
            "project": self.data.to_json(),
        })
    }
}

// MARK: - Compiling

/// One step of a compile, as it happens. `fraction` runs from 0 to 1. Phase 1 hands these to the
/// caller's callback while the call runs and lists them in the reply; Phase 3 delivers them as
/// events through the FFI's subscription.
#[derive(Clone, Debug, PartialEq)]
pub struct CompileProgress {
    pub step: &'static str,
    pub detail: String,
    pub fraction: f64,
}

impl CompileProgress {
    pub fn new(step: &'static str, detail: impl Into<String>, fraction: f64) -> CompileProgress {
        CompileProgress { step, detail: detail.into(), fraction }
    }

    pub fn to_json(&self) -> Value {
        json!({ "step": self.step, "detail": self.detail, "fraction": self.fraction })
    }
}

/// What a compiler made. The bytes are written by the workspace, through its store; a compiler never
/// writes anywhere itself.
#[derive(Clone, Debug, PartialEq)]
pub struct CompileOutput {
    pub bytes: Vec<u8>,
    pub container: BundleContainer,
    /// Stages that ran and stages whose baked output was kept.
    pub ran: Vec<String>,
    pub kept: Vec<String>,
    pub skin_hash: String,
    pub receipt: Option<Value>,
}

/// Reads a file an override names (a picture for a slot), through the workspace's store.
pub type ReadFile<'a> = &'a dyn Fn(&Path) -> Result<Vec<u8>, String>;

/// The remix compiler behind `workspace.compile`: a `.dotwork` the workspace has read and verified
/// through its loader (every asset in memory, chunks included) and the overrides in, the new
/// bundle's bytes out. Everything else it reads (a slot's picture) goes through `read`.
pub trait CompileService: Send + Sync {
    fn name(&self) -> &'static str;
    fn compile(
        &self,
        input: &DotworkProject,
        overrides: &Value,
        read: ReadFile<'_>,
        progress: &mut dyn FnMut(CompileProgress),
    ) -> Result<CompileOutput, String>;

    /// Builds the authored skin folder `root` (absolute, holding `skin.json`) into a bundle, then
    /// applies `overrides` as a remix. Every file it needs (skin.json, sub-skins, shaders, the
    /// folder's own spices, a slot's picture) comes through `read`, which reads through the
    /// workspace's stores; `spices` is the shared spice drawer the host configured, when there is
    /// one, and is reached through `read` too. A compiler that can't build skins says so.
    fn compile_skin(
        &self,
        root: &Path,
        spices: Option<&Path>,
        overrides: &Value,
        read: ReadFile<'_>,
        progress: &mut dyn FnMut(CompileProgress),
    ) -> Result<CompileOutput, String> {
        let _ = (spices, overrides, read, progress);
        Err(format!(
            "{} remixes .dotwork files and can't build the skin folder {}; the Mac app and the CLI build skins with dotwork-export.",
            self.name(),
            root.display()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{AccessPolicy, MemoryStore, Roots};

    fn chunks_in(folder: &str, files: &[(&str, &[u8])]) -> StoreChunks {
        let store = MemoryStore::new(Roots::new([PathBuf::from("/work")]), AccessPolicy::RootsOnly);
        for (path, bytes) in files {
            store.insert(*path, bytes.to_vec());
        }
        StoreChunks::new(Arc::new(store), folder)
    }

    #[test]
    fn zips_are_told_from_json_by_their_first_bytes() {
        let none = chunks_in("/work", &[]);
        assert!(is_zip(b"PK\x03\x04rest"));
        assert!(is_zip(b"PK\x05\x06"));
        assert!(!is_zip(b"{\"format\":\"dotwork.bundle\"}"));
        assert_eq!(BundleContainer::of(b"PK\x03\x04").as_str(), "zip");
        let refused = JsonDotworkLoader.load(b"PK\x03\x04", &none).unwrap_err();
        assert!(refused.contains("native loader"), "{refused}");
        assert!(JsonDotworkLoader.load(&[0xff, 0xfe], &none).unwrap_err().contains("neither"));
        assert!(JsonDotworkLoader.load(b"{\"skin\": 1}", &none).is_err());
    }

    #[test]
    fn chunks_resolve_inside_the_manifests_folder_through_the_store() {
        let files: [(&str, &[u8]); 2] = [("/work/pub/b.dotwork.assets/x.bin", b"abc"), ("/work/secret", b"s")];
        let chunks = chunks_in("/work/pub/./", &files);
        assert_eq!(chunks.folder(), Path::new("/work/pub"));
        assert_eq!(chunks.resolve("b.dotwork.assets/x.bin").unwrap(), PathBuf::from("/work/pub/b.dotwork.assets/x.bin"));
        for bad in ["", "/work/secret", "../secret", "a/../../secret", "a//b", "./a", "a\\..\\b", "c:x", "a/.", "a\0b"] {
            assert!(chunks.resolve(bad).is_err(), "{bad:?}");
        }
        assert_eq!(chunks.read("b.dotwork.assets/x.bin", 3).unwrap(), b"abc");
        assert!(chunks.read("b.dotwork.assets/x.bin", 4).unwrap_err().contains("holds 3 bytes"));
        assert!(chunks.read("b.dotwork.assets/missing.bin", 1).is_err());
    }

    #[test]
    fn a_manifest_may_name_only_content_addressed_sibling_chunks() {
        let digest = crate::sha256::sha256_hex(b"chunk");
        let manifest = |chunk: &str, hash: &str| {
            serde_json::to_vec(&json!({ "baked": { "assets": {
                "a": { "hash": hash, "bytes": 5, "chunk": chunk, "mimeType": "application/octet-stream" },
                "inline": { "hash": hash, "dataBase64": "Y2h1bms=" }
            } } }))
            .unwrap()
        };
        let hash = format!("{HASH_PREFIX}{digest}");
        let at = Path::new("/far/away/book.dotwork");
        let good = format!("book.dotwork.assets/{digest}.bin");
        let found = manifest_chunks(at, &manifest(&good, &hash)).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].key.as_str(), found[0].size), ("a", 5));
        assert_eq!(found[0].path, PathBuf::from(format!("/far/away/book.dotwork.assets/{digest}.bin")));
        assert_eq!(manifest_chunks(at, &manifest(&format!("renamed.dotwork.assets/{digest}"), &hash)).unwrap().len(), 1);

        let other = crate::sha256::sha256_hex(b"other");
        for bad in [
            format!("../{digest}.bin"),
            format!("/etc/{digest}.bin"),
            format!("book.dotwork.assets/../{digest}.bin"),
            format!("book.dotwork.assets/{other}.bin"),
            format!("book.dotwork.assets/{digest}.b/n"),
            format!("book.dotwork.assets/{digest}.b-n"),
            format!("plates/{digest}.bin"),
            format!(".assets/{digest}.bin"),
            format!("{digest}.bin"),
            format!("a.assets/b.assets/{digest}.bin"),
        ] {
            let error = manifest_chunks(at, &manifest(&bad, &hash)).unwrap_err();
            assert!(error.contains("a chunk is <name>.assets/"), "{bad}: {error}");
        }
        assert!(manifest_chunks(at, &manifest(&good, "md5:00")).unwrap_err().contains("no sha256"));
        assert!(manifest_chunks(at, b"PK\x03\x04").unwrap().is_empty());
        assert!(manifest_chunks(at, b"not json").unwrap().is_empty());
    }
}
