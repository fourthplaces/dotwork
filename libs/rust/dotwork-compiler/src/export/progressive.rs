//! The progressive `.dotwork` (docs/export-and-player-api.md, §7 case 1 and §8.7): a small JSON
//! manifest whose heavy assets are content-hashed sibling chunks, and a reader that takes the
//! manifest first and fetches only the chunks a host asks for.
//!
//! [`publish_progressive`] writes `book.dotwork` and `book.dotwork.assets/<hex digest>.<ext>`:
//! - Every asset is a chunk named by its content hash, so identical bytes are one file, except
//!   initial assets of at most [`ProgressiveOptions::inline_initial_up_to`] bytes (a small poster),
//!   which ride inline so frame zero needs no second request.
//! - Chunks are immutable. One already there with exactly its bytes is kept; a missing or damaged
//!   one is written atomically (temporary file, flush, rename). Only when every chunk the manifest
//!   names is complete (and, on Unix, the folder synced) is the manifest renamed into place, so a
//!   reader sees the old manifest or the new one, never one naming a chunk that isn't there.
//! - Publishing never deletes a chunk: a manifest published earlier, or at the same time by another
//!   process, keeps every chunk it names, and a retry after a crash reuses what was finished.
//!
//! [`ProgressiveBundle`] reads the manifest first, bounded by [`ReadLimits::max_manifest_bytes`], and
//! checks all of it without touching a chunk: paths, declared hashes and sizes, inline assets, the
//! bundle's problems. Its [`LoadingPlan`] sorts the assets into what frame zero needs, what loads
//! right after, and what loads with each scene. A chunk's bytes are read only when
//! [`ProgressiveBundle::load`] asks for them, and are checked against the asset's record like every
//! asset ([`check_asset`]). A ZIP `.dotwork` opens the same way: its directory and `bundle.json`
//! first, each entry when asked. [`ProgressiveBundle::load_all`] reads everything, as
//! [`PackedBundle::read_file`] does for editing.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use dotwork_runtime::schema::{BundleAsset, DotworkBundle, Preload};
use zip::ZipArchive;

use crate::export::assets::{check_asset, decode_base64, encode_base64, extension_for};
use crate::export::container::{
    declared, declared_hash, directory, is_safe_entry_path, read_chunk, read_entry, too_much, zip_chunks, zip_error,
    PackedBundle, ReadLimits, BUNDLE_ENTRY, EMPTY_ZIP_MAGIC, ZIP_MAGIC,
};
use crate::export::error::{ExportError, Result};
use crate::export::files::{is_symlink, parent_of, write_atomic};
use crate::export::hash::hash_hex;

/// The chunk folder's suffix: `book.dotwork` keeps its chunks in `book.dotwork.assets/`.
pub const ASSETS_SUFFIX: &str = ".assets";

/// When an asset is needed. The rule, which a host without this crate applies to the manifest the
/// same way: the poster and `preload: "initial"` assets are initial; `preload: "all"` loads right
/// after; `preload: "lazy"` loads with its scene. Without `preload`, an asset of no scene or of the
/// first scene is initial, and one of another scene loads with that scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Initial,
    Eager,
    Lazy,
}

fn phase(key: &str, asset: &BundleAsset, poster: Option<&str>, first_scene: Option<&str>) -> Phase {
    if poster == Some(key) {
        return Phase::Initial;
    }
    match &asset.preload {
        Some(Preload::Initial) => Phase::Initial,
        Some(Preload::All) => Phase::Eager,
        Some(Preload::Lazy) => Phase::Lazy,
        _ => match asset.scene.as_deref() {
            None => Phase::Initial,
            Some(scene) if Some(scene) == first_scene => Phase::Initial,
            Some(_) => Phase::Lazy,
        },
    }
}

/// Which assets load when, by asset key. Every asset is in exactly one list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadingPlan {
    /// The scene frame zero shows: `config.scene`, else the skin's first scene.
    pub first_scene: Option<String>,
    /// The skin's scenes in order: what "the next scene" means.
    pub scenes: Vec<String>,
    /// Needed before frame zero: the poster first, then the rest by key.
    pub initial: Vec<String>,
    /// `preload: "all"`: loaded right after the initial assets.
    pub eager: Vec<String>,
    /// Loaded with their scene, by scene id.
    pub by_scene: BTreeMap<String, Vec<String>>,
    /// Lazy assets of no scene the skin has: loaded only when everything is.
    pub unscened: Vec<String>,
}

impl LoadingPlan {
    pub fn new(bundle: &DotworkBundle) -> LoadingPlan {
        let scenes: Vec<String> = bundle.skin.document.scenes.iter().map(|scene| scene.id.clone()).collect();
        let first_scene = bundle.config.scene.clone().or_else(|| scenes.first().cloned());
        let poster = bundle.baked.poster.as_deref();
        let mut plan = LoadingPlan { first_scene, scenes, ..LoadingPlan::default() };
        for (key, asset) in &bundle.baked.assets {
            match phase(key, asset, poster, plan.first_scene.as_deref()) {
                Phase::Initial if poster == Some(key.as_str()) => plan.initial.insert(0, key.clone()),
                Phase::Initial => plan.initial.push(key.clone()),
                Phase::Eager => plan.eager.push(key.clone()),
                Phase::Lazy => {
                    let scene = asset.scene.as_deref().filter(|scene| plan.scenes.iter().any(|known| known == scene));
                    match scene {
                        Some(scene) => plan.by_scene.entry(scene.to_string()).or_default().push(key.clone()),
                        None => plan.unscened.push(key.clone()),
                    }
                }
            }
        }
        plan
    }

    /// The assets that load with a scene (none for an unknown scene).
    pub fn scene(&self, id: &str) -> &[String] {
        self.by_scene.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    /// The scene after `id`, in the skin's order.
    pub fn next_scene(&self, id: &str) -> Option<&str> {
        let index = self.scenes.iter().position(|scene| scene == id)?;
        self.scenes.get(index + 1).map(String::as_str)
    }

    /// What to prefetch while `id` plays: the next scene's assets.
    pub fn prefetch_after(&self, id: &str) -> &[String] {
        match self.next_scene(id) {
            Some(next) => self.scene(next),
            None => &[],
        }
    }

    /// What a host loads under its policy, in order:
    /// - `initial`: the initial assets.
    /// - `lazy`: those, the `all` ones, the current scene's (`at`, else the first scene) and the
    ///   next scene's (the prefetch).
    /// - `all` (or any other word): every asset.
    pub fn keys_for(&self, policy: &Preload, at: Option<&str>) -> Vec<String> {
        let mut keys = self.initial.clone();
        match policy {
            Preload::Initial => {}
            Preload::Lazy => {
                keys.extend(self.eager.iter().cloned());
                if let Some(current) = at.or(self.first_scene.as_deref()) {
                    keys.extend(self.scene(current).iter().cloned());
                    keys.extend(self.prefetch_after(current).iter().cloned());
                }
            }
            _ => return self.all(),
        }
        keys
    }

    /// Every asset: initial, `all`, each scene's in order, then the unscened.
    pub fn all(&self) -> Vec<String> {
        let mut keys = self.initial.clone();
        keys.extend(self.eager.iter().cloned());
        for scene in &self.scenes {
            keys.extend(self.scene(scene).iter().cloned());
        }
        keys.extend(self.unscened.iter().cloned());
        keys
    }
}

/// How [`publish_progressive`] lays a bundle out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressiveOptions {
    /// Initial assets of at most this many bytes ride inside the manifest (`dataBase64`); 0 inlines
    /// nothing. Default 8 KiB.
    pub inline_initial_up_to: u64,
}

impl Default for ProgressiveOptions {
    fn default() -> ProgressiveOptions {
        ProgressiveOptions { inline_initial_up_to: 8 * 1024 }
    }
}

/// What a publish did. Chunk paths are relative to the manifest's folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublishReport {
    pub manifest_bytes: u64,
    /// The manifest plus every initial chunk: what a host reads before frame zero.
    pub initial_bytes: u64,
    /// Chunks that weren't there.
    pub written: Vec<String>,
    /// Chunks already there with exactly their bytes, kept as they were.
    pub reused: Vec<String>,
    /// Chunks there with other bytes (a torn copy), written again.
    pub replaced: Vec<String>,
}

enum ChunkState {
    Complete,
    Missing,
    Damaged,
}

fn chunk_state(path: &Path, bytes: &[u8]) -> Result<ChunkState> {
    let meta = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(ChunkState::Missing),
        Err(error) => return Err(ExportError::io(path, error)),
        Ok(meta) => meta,
    };
    if !meta.file_type().is_file() {
        return Err(ExportError::Refused(format!("{} is in the way of a chunk, which is a plain file.", path.display())));
    }
    if meta.len() != bytes.len() as u64 {
        return Ok(ChunkState::Damaged);
    }
    let existing = fs::read(path).map_err(|error| ExportError::io(path, error))?;
    Ok(if existing == bytes { ChunkState::Complete } else { ChunkState::Damaged })
}

#[cfg(unix)]
fn sync_folder(folder: &Path) -> Result<()> {
    File::open(folder).and_then(|dir| dir.sync_all()).map_err(|error| ExportError::io(folder, error))
}

#[cfg(not(unix))]
fn sync_folder(_: &Path) -> Result<()> {
    Ok(())
}

/// Publishes `packed` as a progressive manifest at `manifest` with its chunks beside it. See the
/// module docs.
pub fn publish_progressive(packed: &PackedBundle, manifest: &Path, options: &ProgressiveOptions) -> Result<PublishReport> {
    packed.check()?;
    let name = manifest
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| ExportError::Refused(format!("{} doesn't name a file.", manifest.display())))?;
    let folder = format!("{name}{ASSETS_SUFFIX}");
    if !is_safe_entry_path(&folder) {
        return Err(ExportError::Refused(format!("\"{}\" can't name a chunk folder.", folder.escape_debug())));
    }
    // Refused up front, before any chunk is written, rather than by the final rename.
    if is_symlink(manifest)? || manifest.is_dir() {
        return Err(ExportError::Refused(format!("{} isn't a plain file to publish to.", manifest.display())));
    }
    let parent = parent_of(manifest);
    let chunk_dir = parent.join(&folder);
    if is_symlink(&chunk_dir)? {
        return Err(ExportError::Refused(format!("{} is a symbolic link; chunks go in a real folder.", chunk_dir.display())));
    }
    fs::create_dir_all(&chunk_dir).map_err(|error| ExportError::io(&chunk_dir, error))?;

    let plan = LoadingPlan::new(&packed.bundle);
    let initial: BTreeSet<&str> = plan.initial.iter().map(String::as_str).collect();
    let mut sealed = packed.bundle.clone();
    let mut chunks: BTreeMap<String, &[u8]> = BTreeMap::new();
    for (key, asset) in &mut sealed.baked.assets {
        let bytes = packed.assets[key].as_slice();
        asset.bytes = Some(bytes.len() as u64);
        if initial.contains(key.as_str()) && bytes.len() as u64 <= options.inline_initial_up_to {
            asset.data_base64 = Some(encode_base64(bytes));
            asset.chunk = None;
        } else {
            let digest = hash_hex(&asset.hash)
                .ok_or_else(|| ExportError::Container(format!("Asset \"{key}\" has no content hash to name its chunk.")))?;
            let path = format!("{folder}/{digest}.{}", extension_for(&asset.mime_type));
            asset.data_base64 = None;
            asset.chunk = Some(path.clone());
            chunks.insert(path, bytes);
        }
    }
    let problems = sealed.problems();
    if !problems.is_empty() {
        return Err(ExportError::Bundle(problems));
    }

    let mut report = PublishReport::default();
    for (path, bytes) in &chunks {
        let target = parent.join(path);
        match chunk_state(&target, bytes)? {
            ChunkState::Complete => report.reused.push(path.clone()),
            ChunkState::Missing => {
                write_atomic(&target, bytes)?;
                report.written.push(path.clone());
            }
            ChunkState::Damaged => {
                write_atomic(&target, bytes)?;
                report.replaced.push(path.clone());
            }
        }
    }
    sync_folder(&chunk_dir)?;
    let text = format!("{}\n", sealed.to_json());
    write_atomic(manifest, text.as_bytes())?;

    let initial_chunks: BTreeSet<&str> =
        plan.initial.iter().filter_map(|key| sealed.baked.assets[key].chunk.as_deref()).collect();
    report.manifest_bytes = text.len() as u64;
    report.initial_bytes =
        report.manifest_bytes + initial_chunks.iter().map(|path| chunks[*path].len() as u64).sum::<u64>();
    Ok(report)
}

/// Where a progressive reader gets a chunk's bytes: files beside the manifest, a ZIP's entries, or
/// whatever a host fetches over (Phase 2's HTTP).
pub trait ChunkSource: Send + Sync {
    /// Exactly `size` bytes of the chunk at `path`, a relative path inside the bundle. Called only
    /// for a chunk a host asked for.
    fn fetch(&self, path: &str, size: u64) -> Result<Vec<u8>>;
}

/// Chunks as files under a folder (the manifest's): each must resolve inside it, symbolic links
/// included, and be exactly its declared size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiblingChunks {
    root: PathBuf,
}

impl SiblingChunks {
    pub fn new(root: impl Into<PathBuf>) -> SiblingChunks {
        SiblingChunks { root: root.into() }
    }
}

impl ChunkSource for SiblingChunks {
    fn fetch(&self, path: &str, size: u64) -> Result<Vec<u8>> {
        read_chunk(path, path, size, Some(&self.root))
    }
}

/// A ZIP `.dotwork`'s entries, each read only when asked.
struct ZipChunks {
    archive: Mutex<ZipArchive<File>>,
    entries: BTreeMap<String, (usize, u64)>,
}

impl ChunkSource for ZipChunks {
    fn fetch(&self, path: &str, size: u64) -> Result<Vec<u8>> {
        let &(index, entry_size) = self
            .entries
            .get(path)
            .ok_or_else(|| ExportError::Container(format!("The ZIP has no chunk \"{path}\".")))?;
        if entry_size != size {
            return Err(ExportError::Container(format!("Chunk \"{path}\" holds {entry_size} bytes, not {size}.")));
        }
        let mut archive =
            self.archive.lock().map_err(|_| ExportError::Container("The ZIP reader failed earlier.".to_string()))?;
        read_entry(&mut archive, path, index, size)
    }
}

/// A `.dotwork` read manifest first. See the module docs.
pub struct ProgressiveBundle {
    bundle: DotworkBundle,
    inline: BTreeMap<String, Vec<u8>>,
    plan: LoadingPlan,
    manifest_bytes: u64,
    source: Box<dyn ChunkSource>,
}

impl fmt::Debug for ProgressiveBundle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProgressiveBundle")
            .field("manifest_bytes", &self.manifest_bytes)
            .field("plan", &self.plan)
            .finish_non_exhaustive()
    }
}

impl ProgressiveBundle {
    /// Opens a `.dotwork` file: a JSON manifest (its chunks beside it) or a ZIP (its entries).
    /// Reads the manifest only.
    pub fn open(path: &Path, limits: ReadLimits) -> Result<ProgressiveBundle> {
        let io = |error: std::io::Error| ExportError::io(path, error);
        let mut file = File::open(path).map_err(io)?;
        let mut head = Vec::with_capacity(4);
        (&mut file).take(4).read_to_end(&mut head).map_err(io)?;
        file.rewind().map_err(io)?;
        if head.starts_with(ZIP_MAGIC) || head.starts_with(EMPTY_ZIP_MAGIC) {
            return ProgressiveBundle::open_zip(file, limits);
        }
        let size = file.metadata().map_err(io)?.len();
        if size > limits.max_manifest_bytes {
            return Err(manifest_too_big(size, limits));
        }
        let mut bytes = Vec::new();
        file.take(limits.max_manifest_bytes.saturating_add(1)).read_to_end(&mut bytes).map_err(io)?;
        ProgressiveBundle::from_manifest(&bytes, Box::new(SiblingChunks::new(parent_of(path))), limits)
    }

    /// A JSON manifest's bytes, with where its chunks come from.
    pub fn from_manifest(bytes: &[u8], source: Box<dyn ChunkSource>, limits: ReadLimits) -> Result<ProgressiveBundle> {
        if bytes.len() as u64 > limits.max_manifest_bytes {
            return Err(manifest_too_big(bytes.len() as u64, limits));
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| ExportError::Container("A .dotwork manifest is UTF-8 JSON; this isn't.".to_string()))?;
        let bundle = DotworkBundle::from_json(text.trim_start_matches('\u{feff}'))?;
        ProgressiveBundle::from_bundle(bundle, bytes.len() as u64, source, limits)
    }

    fn open_zip(file: File, limits: ReadLimits) -> Result<ProgressiveBundle> {
        let mut archive = ZipArchive::new(file).map_err(zip_error)?;
        let entries = directory(&mut archive, limits)?;
        let &(index, size) = entries
            .get(BUNDLE_ENTRY)
            .ok_or_else(|| ExportError::Container(format!("The ZIP has no {BUNDLE_ENTRY}.")))?;
        if size > limits.max_manifest_bytes {
            return Err(manifest_too_big(size, limits));
        }
        let text = String::from_utf8(read_entry(&mut archive, BUNDLE_ENTRY, index, size)?)
            .map_err(|_| ExportError::Container(format!("{BUNDLE_ENTRY} isn't UTF-8.")))?;
        let bundle = DotworkBundle::from_json(&text)?;
        let chunks = zip_chunks(&bundle, &entries, limits)?;
        let entries = chunks.into_values().map(|(path, index, size)| (path, (index, size))).collect();
        let source = ZipChunks { archive: Mutex::new(archive), entries };
        ProgressiveBundle::from_bundle(bundle, size, Box::new(source), limits)
    }

    /// Checks everything the manifest says, reading no chunk.
    fn from_bundle(
        bundle: DotworkBundle,
        manifest_bytes: u64,
        source: Box<dyn ChunkSource>,
        limits: ReadLimits,
    ) -> Result<ProgressiveBundle> {
        let mut inline = BTreeMap::new();
        let mut total = 0u64;
        for (key, asset) in &bundle.baked.assets {
            let size = match (&asset.data_base64, &asset.chunk) {
                (Some(data), None) => {
                    declared_hash(key, asset)?;
                    let bytes = decode_base64(key, data)?;
                    check_asset(key, asset, &bytes, &bundle.runtime_class)?;
                    let size = bytes.len() as u64;
                    inline.insert(key.clone(), bytes);
                    size
                }
                (None, Some(chunk)) => {
                    if !is_safe_entry_path(chunk) {
                        return Err(ExportError::Container(format!(
                            "Asset \"{key}\" has chunk \"{}\"; a chunk is a relative path inside the bundle.",
                            chunk.escape_debug()
                        )));
                    }
                    declared(key, asset, limits)?
                }
                _ => {
                    return Err(ExportError::Container(format!(
                        "Asset \"{key}\" needs exactly one of dataBase64 or chunk."
                    )))
                }
            };
            total = total.saturating_add(size);
            if total > limits.max_total_bytes {
                return Err(too_much(limits));
            }
        }
        let problems = bundle.problems();
        if !problems.is_empty() {
            return Err(ExportError::Bundle(problems));
        }
        let plan = LoadingPlan::new(&bundle);
        Ok(ProgressiveBundle { bundle, inline, plan, manifest_bytes, source })
    }

    /// The manifest as read: each asset still says whether it is inline or which chunk it is.
    pub fn bundle(&self) -> &DotworkBundle {
        &self.bundle
    }

    pub fn plan(&self) -> &LoadingPlan {
        &self.plan
    }

    /// The manifest's size in bytes.
    pub fn manifest_bytes(&self) -> u64 {
        self.manifest_bytes
    }

    /// The asset's chunk path, or `None` when it is inline (or unknown).
    pub fn chunk(&self, key: &str) -> Option<&str> {
        self.bundle.baked.assets.get(key)?.chunk.as_deref()
    }

    /// What loading these assets reads beyond the manifest: their chunks' declared bytes, each chunk
    /// once.
    pub fn chunk_bytes(&self, keys: &[String]) -> u64 {
        let mut seen = BTreeSet::new();
        keys.iter()
            .filter_map(|key| self.bundle.baked.assets.get(key))
            .filter_map(|asset| Some((asset.chunk.as_deref()?, asset.bytes?)))
            .filter(|(chunk, _)| seen.insert(*chunk))
            .map(|(_, size)| size)
            .sum()
    }

    /// One asset's bytes: inline ones from the manifest, a chunk fetched now, then checked against
    /// its record (hash, size, media type).
    pub fn load(&self, key: &str) -> Result<Vec<u8>> {
        let asset = self
            .bundle
            .baked
            .assets
            .get(key)
            .ok_or_else(|| ExportError::Container(format!("The bundle has no asset \"{key}\".")))?;
        if let Some(bytes) = self.inline.get(key) {
            return Ok(bytes.clone());
        }
        let (Some(chunk), Some(size)) = (asset.chunk.as_deref(), asset.bytes) else {
            return Err(ExportError::Container(format!("Asset \"{key}\" is neither inline nor a chunk.")));
        };
        let bytes = self.source.fetch(chunk, size)?;
        if bytes.len() as u64 != size {
            return Err(ExportError::Container(format!(
                "Chunk \"{chunk}\" gave {} bytes; asset \"{key}\" declares {size}.",
                bytes.len()
            )));
        }
        check_asset(key, asset, &bytes, &self.bundle.runtime_class)?;
        Ok(bytes)
    }

    /// Several assets' bytes, by key.
    pub fn load_keys(&self, keys: &[String]) -> Result<BTreeMap<String, Vec<u8>>> {
        keys.iter().map(|key| Ok((key.clone(), self.load(key)?))).collect()
    }

    /// Every asset, as a [`PackedBundle`] for editing: the same as reading the whole file.
    pub fn load_all(&self) -> Result<PackedBundle> {
        let assets = self.load_keys(&self.plan.all())?;
        PackedBundle::verified(self.bundle.clone(), assets)
    }
}

fn manifest_too_big(size: u64, limits: ReadLimits) -> ExportError {
    ExportError::Container(format!(
        "The manifest is {size} bytes; this reader takes at most {}.",
        limits.max_manifest_bytes
    ))
}
