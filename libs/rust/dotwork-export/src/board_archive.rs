//! Single-file cross-platform `.layerthing` ZIP project archive (`BoardArchive`).
//!
//! One extension (`*.layerthing`), two containers — mirroring `.dotwork` (`crate::container`):
//! - **Plain JSON**: existing lightweight `layerthing.board` v1 JSON referencing external look folders.
//! - **ZIP archive**: one self-contained file that double-clicks cleanly on macOS, Windows, Linux,
//!   iOS Files, and drag-and-drops into Dotwork Web:
//!   ```text
//!   MyProject.layerthing   (ZIP container)
//!   ├── preview.png        (optional PNG thumbnail — STORE for instant QuickLook/Web seek)
//!   ├── board.json         (layerthing.board v1 JSON — DEFLATE)
//!   ├── skins/<id>/...     (optional embedded looks referenced as "bundle:<id>")
//!   └── assets/...         (optional embedded textures/media — STORE for binary media)
//!   ```
//!
//! Unpacked folders use the exact same layout (`board.json`, optional `preview.png`, `skins/`,
//! `assets/`), so [`BoardArchive::pack_folder`] and [`BoardArchive::unpack_to_folder`] convert
//! losslessly between a single-file `.layerthing` archive and a Git-friendly directory.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use dotwork_schema::{Board, LOOK_FILE};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::container::{is_safe_entry_path, ReadLimits, EMPTY_ZIP_MAGIC, ZIP_MAGIC};
use crate::error::{ExportError, Result};
use crate::files::{parent_of, write_atomic};

/// Board manifest entry inside a ZIP `.layerthing` project archive.
pub const BOARD_ARCHIVE_ENTRY: &str = "board.json";
/// Optional preview thumbnail entry inside a ZIP `.layerthing` project archive.
pub const BOARD_PREVIEW_ENTRY: &str = "preview.png";
/// Folder prefix for embedded looks/skins inside a `.layerthing` archive.
pub const BOARD_SKINS_DIR: &str = "skins";
/// Folder prefix for embedded media/textures inside a `.layerthing` archive.
pub const BOARD_ASSETS_DIR: &str = "assets";

/// Fixed DOS timestamp (1980-01-01 00:00) for reproducible ZIP bytes.
fn fixed_time() -> DateTime {
    DateTime::default()
}

/// Binary media and the root preview thumbnail are stored uncompressed (`STORE`) so QuickLook/Web
/// thumbnail reads take a single seek and saves never re-compress already-compressed images.
fn should_store_uncompressed(entry_path: &str) -> bool {
    if entry_path == BOARD_PREVIEW_ENTRY {
        return true;
    }
    let ext = Path::new(entry_path)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase());
    matches!(
        ext.as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp" | "avif" | "gif" | "mp4" | "mov" | "wasm" | "bin")
    )
}

fn entry_options(entry_path: &str) -> SimpleFileOptions {
    let method = if should_store_uncompressed(entry_path) {
        CompressionMethod::Stored
    } else {
        CompressionMethod::Deflated
    };
    SimpleFileOptions::default()
        .compression_method(method)
        .unix_permissions(0o644)
        .last_modified_time(fixed_time())
}

/// Returns `true` when `bytes` is a ZIP archive whose central directory contains `board.json`
/// (distinguishing a `.layerthing` project archive from a `.dotwork` deliverable containing `bundle.json`).
pub fn is_board_archive(bytes: &[u8]) -> bool {
    if !(bytes.starts_with(ZIP_MAGIC) || bytes.starts_with(EMPTY_ZIP_MAGIC)) {
        return false;
    }
    let Ok(mut archive) = ZipArchive::new(Cursor::new(bytes)) else {
        return false;
    };
    let found = archive.by_name(BOARD_ARCHIVE_ENTRY).is_ok();
    found
}

/// Reads only `preview.png` from a ZIP `.layerthing` archive without reading or decompressing any other entry.
pub fn read_board_preview(bytes: &[u8], limits: ReadLimits) -> Result<Option<Vec<u8>>> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| ExportError::Container(format!("not a readable ZIP .layerthing archive: {e}")))?;
    let result = match archive.by_name(BOARD_PREVIEW_ENTRY) {
        Ok(mut entry) => {
            if entry.encrypted() {
                return Err(ExportError::Container("preview.png is encrypted".into()));
            }
            if entry.size() > limits.max_entry_bytes {
                return Err(ExportError::Container(format!(
                    "preview.png is {} bytes, over the {} byte limit",
                    entry.size(),
                    limits.max_entry_bytes
                )));
            }
            let mut out = Vec::with_capacity(entry.size().min(16 * 1024 * 1024) as usize);
            entry
                .read_to_end(&mut out)
                .map_err(|e| ExportError::Container(format!("couldn't read preview.png: {e}")))?;
            Ok(Some(out))
        }
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(e) => Err(ExportError::Container(format!("couldn't open preview.png: {e}"))),
    };
    result
}

/// Self-contained `.layerthing` project archive: pages & canvases (`board.json`), optional
/// `preview.png`, and embedded `skins/<id>/...` + `assets/...` files.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardArchive {
    pub board: Board,
    pub preview_png: Option<Vec<u8>>,
    /// Additional archive entries keyed by normalized relative POSIX path (`skins/...`, `assets/...`).
    pub entries: BTreeMap<String, Vec<u8>>,
}

impl BoardArchive {
    pub fn new(board: Board) -> Self {
        Self {
            board,
            preview_png: None,
            entries: BTreeMap::new(),
        }
    }

    /// Inserts a validated entry (`skins/...` or `assets/...`), refusing reserved root files and unsafe paths.
    pub fn insert_entry(&mut self, path: &str, bytes: Vec<u8>) -> Result<()> {
        if !is_safe_entry_path(path) {
            return Err(ExportError::Container(format!("unsafe archive entry path: {path:?}")));
        }
        if path == BOARD_ARCHIVE_ENTRY || path == BOARD_PREVIEW_ENTRY {
            return Err(ExportError::Container(format!(
                "`{path}` is managed directly on BoardArchive"
            )));
        }
        self.entries.insert(path.to_string(), bytes);
        Ok(())
    }

    /// Inserts a file for an embedded look at `skins/<skin_id>/<rel_path>`.
    pub fn insert_skin_file(&mut self, skin_id: &str, rel_path: &str, bytes: Vec<u8>) -> Result<()> {
        if skin_id.contains('/') || !is_safe_entry_path(skin_id) {
            return Err(ExportError::Container(format!(
                "embedded skin id must be a single safe path segment: {skin_id:?}"
            )));
        }
        if !is_safe_entry_path(rel_path) {
            return Err(ExportError::Container(format!("unsafe skin file path: {rel_path:?}")));
        }
        self.entries
            .insert(format!("{BOARD_SKINS_DIR}/{skin_id}/{rel_path}"), bytes);
        Ok(())
    }

    /// Inserts an asset file at `assets/<rel_path>`.
    pub fn insert_asset(&mut self, rel_path: &str, bytes: Vec<u8>) -> Result<()> {
        if !is_safe_entry_path(rel_path) {
            return Err(ExportError::Container(format!("unsafe asset path: {rel_path:?}")));
        }
        self.entries
            .insert(format!("{BOARD_ASSETS_DIR}/{rel_path}"), bytes);
        Ok(())
    }

    /// Returns all files belonging to an embedded skin (`skins/<skin_id>/...`).
    pub fn skin_files(&self, skin_id: &str) -> BTreeMap<&str, &[u8]> {
        let prefix = format!("{BOARD_SKINS_DIR}/{skin_id}/");
        self.entries
            .iter()
            .filter_map(|(k, v)| k.strip_prefix(&prefix).map(|rel| (rel, v.as_slice())))
            .collect()
    }

    /// Validates archive integrity: every entry path is safe and every `bundle:<id>` canvas has
    /// `skins/<id>/look.json` present inside the archive.
    pub fn check(&self) -> Result<()> {
        for key in self.entries.keys() {
            if !is_safe_entry_path(key) || key == BOARD_ARCHIVE_ENTRY || key == BOARD_PREVIEW_ENTRY {
                return Err(ExportError::Container(format!("invalid archive entry `{key}`")));
            }
        }
        for canvas in &self.board.canvases {
            if let Some(id) = canvas.embedded_look_id() {
                if id.is_empty() || id.contains('/') || !is_safe_entry_path(id) {
                    return Err(ExportError::Container(format!(
                        "canvas `{}` has an invalid embedded look id `bundle:{id}`",
                        canvas.id
                    )));
                }
                let look_entry = format!("{BOARD_SKINS_DIR}/{id}/{LOOK_FILE}");
                if !self.entries.contains_key(&look_entry) {
                    return Err(ExportError::Container(format!(
                        "canvas `{}` references embedded look `bundle:{id}`, but `{look_entry}` is missing from the archive",
                        canvas.id
                    )));
                }
            }
        }
        Ok(())
    }

    /// Serializes this archive to deterministic ZIP bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        self.check()?;
        let board_bytes = self.board.to_json().into_bytes();
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = ZipWriter::new(&mut cursor);

            if let Some(preview) = &self.preview_png {
                writer
                    .start_file(BOARD_PREVIEW_ENTRY, entry_options(BOARD_PREVIEW_ENTRY))
                    .map_err(|e| ExportError::Container(e.to_string()))?;
                writer
                    .write_all(preview)
                    .map_err(|e| ExportError::Container(e.to_string()))?;
            }

            writer
                .start_file(BOARD_ARCHIVE_ENTRY, entry_options(BOARD_ARCHIVE_ENTRY))
                .map_err(|e| ExportError::Container(e.to_string()))?;
            writer
                .write_all(&board_bytes)
                .map_err(|e| ExportError::Container(e.to_string()))?;

            for (path, bytes) in &self.entries {
                writer
                    .start_file(path, entry_options(path))
                    .map_err(|e| ExportError::Container(e.to_string()))?;
                writer
                    .write_all(bytes)
                    .map_err(|e| ExportError::Container(e.to_string()))?;
            }

            writer
                .finish()
                .map_err(|e| ExportError::Container(e.to_string()))?;
        }
        Ok(cursor.into_inner())
    }

    /// Reads and verifies a ZIP `.layerthing` archive from bytes, enforcing `limits` before reading payloads.
    pub fn from_bytes(bytes: &[u8], limits: ReadLimits) -> Result<Self> {
        let mut archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| ExportError::Container(format!("not a readable ZIP .layerthing archive: {e}")))?;

        if archive.len() > limits.max_entries {
            return Err(ExportError::Container(format!(
                "archive has {} entries, over the {} limit",
                archive.len(),
                limits.max_entries
            )));
        }

        // First pass: check every entry's path, uniqueness, encryption, and declared size.
        let mut seen = BTreeSet::new();
        let mut total_bytes: u64 = 0;
        for i in 0..archive.len() {
            let entry = archive
                .by_index_raw(i)
                .map_err(|e| ExportError::Container(format!("unreadable ZIP directory entry {i}: {e}")))?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name();
            if !is_safe_entry_path(name) {
                return Err(ExportError::Container(format!("unsafe archive entry path: {name:?}")));
            }
            if !seen.insert(name.to_string()) {
                return Err(ExportError::Container(format!("duplicate archive entry `{name}`")));
            }
            if entry.encrypted() {
                return Err(ExportError::Container(format!("archive entry `{name}` is encrypted")));
            }
            let max_allowed = if name == BOARD_ARCHIVE_ENTRY {
                limits.max_manifest_bytes.min(limits.max_entry_bytes)
            } else {
                limits.max_entry_bytes
            };
            if entry.size() > max_allowed {
                return Err(ExportError::Container(format!(
                    "archive entry `{name}` is {} bytes, over the {} byte limit",
                    entry.size(),
                    max_allowed
                )));
            }
            total_bytes = total_bytes.saturating_add(entry.size());
            if total_bytes > limits.max_total_bytes {
                return Err(ExportError::Container(format!(
                    "archive unpacked size exceeds the {} byte limit",
                    limits.max_total_bytes
                )));
            }
        }

        // Second pass: read verified entries (zip checks CRC-32 per entry).
        let mut board_json: Option<String> = None;
        let mut preview_png: Option<Vec<u8>> = None;
        let mut entries = BTreeMap::new();

        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| ExportError::Container(format!("couldn't read archive entry {i}: {e}")))?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_string();
            let mut payload = Vec::with_capacity(entry.size().min(16 * 1024 * 1024) as usize);
            entry
                .read_to_end(&mut payload)
                .map_err(|e| ExportError::Container(format!("couldn't extract `{name}`: {e}")))?;

            if name == BOARD_ARCHIVE_ENTRY {
                let text = String::from_utf8(payload).map_err(|e| {
                    ExportError::Container(format!("{BOARD_ARCHIVE_ENTRY} isn't UTF-8 text: {e}"))
                })?;
                board_json = Some(text);
            } else if name == BOARD_PREVIEW_ENTRY {
                preview_png = Some(payload);
            } else {
                entries.insert(name, payload);
            }
        }

        let json_text = board_json.ok_or_else(|| {
            ExportError::Container(format!("ZIP .layerthing archive is missing `{BOARD_ARCHIVE_ENTRY}`"))
        })?;
        let board = Board::from_json(&json_text)
            .map_err(|e| ExportError::Container(format!("invalid `{BOARD_ARCHIVE_ENTRY}`: {e}")))?;

        let result = Self {
            board,
            preview_png,
            entries,
        };
        result.check()?;
        Ok(result)
    }

    /// Writes this `.layerthing` ZIP archive atomically to `path`.
    pub fn save_to_path(&self, path: &Path) -> Result<()> {
        let bytes = self.to_bytes()?;
        write_atomic(path, &bytes)
    }

    /// Loads and verifies a `.layerthing` ZIP archive from `path`.
    pub fn load_from_path(path: &Path, limits: ReadLimits) -> Result<Self> {
        let bytes = fs::read(path).map_err(|e| ExportError::io(path, e))?;
        Self::from_bytes(&bytes, limits)
    }

    /// Loads an unpacked Git-friendly project folder (`board.json`, optional `preview.png`, `skins/`, `assets/`).
    pub fn load_folder(dir: &Path) -> Result<Self> {
        let board_path = dir.join(BOARD_ARCHIVE_ENTRY);
        let text = fs::read_to_string(&board_path).map_err(|e| ExportError::io(&board_path, e))?;
        let board = Board::from_json(&text)
            .map_err(|e| ExportError::Container(format!("invalid `{BOARD_ARCHIVE_ENTRY}`: {e}")))?;

        let preview_path = dir.join(BOARD_PREVIEW_ENTRY);
        let preview_png = if preview_path.is_file() {
            Some(fs::read(&preview_path).map_err(|e| ExportError::io(&preview_path, e))?)
        } else {
            None
        };

        let mut archive = Self {
            board,
            preview_png,
            entries: BTreeMap::new(),
        };
        for managed in [BOARD_SKINS_DIR, BOARD_ASSETS_DIR] {
            let root = dir.join(managed);
            if root.is_dir() {
                collect_dir_entries(dir, &root, &mut archive)?;
            }
        }
        archive.check()?;
        Ok(archive)
    }

    /// Writes this archive unpacked into `dir` (`board.json`, optional `preview.png`, `skins/`, `assets/`).
    pub fn save_folder(&self, dir: &Path) -> Result<()> {
        self.check()?;
        fs::create_dir_all(dir).map_err(|e| ExportError::io(dir, e))?;
        write_atomic(&dir.join(BOARD_ARCHIVE_ENTRY), self.board.to_json().as_bytes())?;

        let preview_path = dir.join(BOARD_PREVIEW_ENTRY);
        if let Some(preview) = &self.preview_png {
            write_atomic(&preview_path, preview)?;
        } else if preview_path.exists() {
            fs::remove_file(&preview_path).map_err(|e| ExportError::io(&preview_path, e))?;
        }

        for (rel_path, bytes) in &self.entries {
            let target = dir.join(rel_path);
            let parent = parent_of(&target);
            fs::create_dir_all(parent).map_err(|e| ExportError::io(parent, e))?;
            write_atomic(&target, bytes)?;
        }
        Ok(())
    }

    /// Packs an unpacked project folder into a single cross-platform `.layerthing` ZIP file.
    pub fn pack_folder(src_dir: &Path, dst_layerthing: &Path) -> Result<Self> {
        let archive = Self::load_folder(src_dir)?;
        archive.save_to_path(dst_layerthing)?;
        Ok(archive)
    }

    /// Unpacks a single-file `.layerthing` ZIP archive into a Git-friendly folder.
    pub fn unpack_to_folder(src_layerthing: &Path, dst_dir: &Path, limits: ReadLimits) -> Result<Self> {
        let archive = Self::load_from_path(src_layerthing, limits)?;
        archive.save_folder(dst_dir)?;
        Ok(archive)
    }
}

fn collect_dir_entries(base: &Path, current: &Path, archive: &mut BoardArchive) -> Result<()> {
    let mut children: Vec<PathBuf> = fs::read_dir(current)
        .map_err(|e| ExportError::io(current, e))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    children.sort();

    for path in children {
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        // Ignore OS metadata and VCS dotfiles inside unpacked folders.
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect_dir_entries(base, &path, archive)?;
        } else if path.is_file() {
            let rel = path.strip_prefix(base).map_err(|_| {
                ExportError::Container(format!("entry outside folder root: {}", path.display()))
            })?;
            let posix = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            let bytes = fs::read(&path).map_err(|e| ExportError::io(&path, e))?;
            archive.insert_entry(&posix, bytes)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dotwork_schema::{CanvasSpec, OutputKind, PageSpec, Viewport};
    use serde_json::{json, Map};
    use tempfile::tempdir;

    fn sample_archive() -> BoardArchive {
        let mut c1 = CanvasSpec::new("c1", vec![1080.0, 1080.0], vec![0.0, 0.0]);
        c1.name = Some("Currents Hero".into());
        c1.page = Some("p1".into());
        c1.look = Some("bundle:currents".into());
        c1.output = Some(OutputKind::Metal);
        let mut dials = Map::new();
        dials.insert("flow".into(), json!(31));
        c1.dials = Some(dials);

        let mut c2 = CanvasSpec::new("c2", vec![800.0, 600.0], vec![1200.0, 0.0]);
        c2.page = Some("p2".into());
        c2.look = Some("../shared/tide".into());

        let mut p1 = PageSpec::new("p1", "Hero");
        p1.viewport = Some(Viewport::new(vec![540.0, 540.0], 0.75));
        let p2 = PageSpec::new("p2", "Explorations");

        let mut board = Board::new(vec![c1, c2], None);
        board.pages = Some(vec![p1, p2]);
        board.page = Some("p1".into());

        let mut archive = BoardArchive::new(board);
        archive.preview_png = Some(vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 7]);
        archive
            .insert_skin_file(
                "currents",
                "look.json",
                br#"{"name":"Currents","outputs":[{"kind":"metal","entry":"look.metal"}],"dials":[]}"#.to_vec(),
            )
            .unwrap();
        archive
            .insert_skin_file(
                "currents",
                "look.metal",
                b"fragment float4 look_main() { return float4(1); }".to_vec(),
            )
            .unwrap();
        archive
            .insert_asset("textures/paper.png", vec![1, 2, 3, 4])
            .unwrap();
        archive
    }

    #[test]
    fn layerthing_zip_roundtrips_deterministically_with_store_for_media_and_deflate_for_text() {
        let archive = sample_archive();
        let bytes1 = archive.to_bytes().unwrap();
        let bytes2 = archive.to_bytes().unwrap();
        assert_eq!(bytes1, bytes2, "ZIP output must be deterministic");
        assert!(is_board_archive(&bytes1));

        // Verify compression choices inside the archive.
        {
            let mut zip = ZipArchive::new(Cursor::new(&bytes1)).unwrap();
            assert_eq!(
                zip.by_name(BOARD_PREVIEW_ENTRY).unwrap().compression(),
                CompressionMethod::Stored
            );
            assert_eq!(
                zip.by_name("assets/textures/paper.png").unwrap().compression(),
                CompressionMethod::Stored
            );
            assert_eq!(
                zip.by_name(BOARD_ARCHIVE_ENTRY).unwrap().compression(),
                CompressionMethod::Deflated
            );
            assert_eq!(
                zip.by_name("skins/currents/look.metal").unwrap().compression(),
                CompressionMethod::Deflated
            );
        }

        // Fast preview seek reads preview.png directly.
        assert_eq!(
            read_board_preview(&bytes1, ReadLimits::default()).unwrap(),
            archive.preview_png
        );

        let decoded = BoardArchive::from_bytes(&bytes1, ReadLimits::default()).unwrap();
        assert_eq!(decoded, archive);
    }

    #[test]
    fn pack_and_unpack_roundtrips_losslessly_and_skips_dotfiles() {
        let dir = tempdir().unwrap();
        let d_file = dir.path().join("Studio.layerthing");
        let unpacked = dir.path().join("Studio-folder");
        let repacked = dir.path().join("Studio-repacked.layerthing");

        let archive = sample_archive();
        archive.save_to_path(&d_file).unwrap();

        let from_unpack = BoardArchive::unpack_to_folder(&d_file, &unpacked, ReadLimits::default()).unwrap();
        assert_eq!(from_unpack, archive);
        assert!(unpacked.join("board.json").is_file());
        assert!(unpacked.join("preview.png").is_file());
        assert!(unpacked.join("skins/currents/look.json").is_file());
        assert!(unpacked.join("assets/textures/paper.png").is_file());

        fs::write(unpacked.join("assets/.DS_Store"), b"ignored").unwrap();
        let from_pack = BoardArchive::pack_folder(&unpacked, &repacked).unwrap();
        assert_eq!(from_pack, archive);
        assert_eq!(
            BoardArchive::load_from_path(&repacked, ReadLimits::default()).unwrap(),
            archive
        );
    }

    #[test]
    fn rejects_zip_slip_and_missing_embedded_skin() {
        // Missing embedded skin is refused by check().
        let mut c = CanvasSpec::new("c1", vec![512.0, 512.0], vec![0.0, 0.0]);
        c.look = Some("bundle:ghost".into());
        let bad = BoardArchive::new(Board::new(vec![c], None));
        assert!(bad.to_bytes().is_err());

        // Malicious zip-slip entry is refused on read.
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            writer.start_file(BOARD_ARCHIVE_ENTRY, opts).unwrap();
            writer
                .write_all(Board::new(Vec::new(), None).to_json().as_bytes())
                .unwrap();
            writer.start_file("../escape.txt", opts).unwrap();
            writer.write_all(b"evil").unwrap();
            writer.finish().unwrap();
        }
        assert!(BoardArchive::from_bytes(&cursor.into_inner(), ReadLimits::default()).is_err());
    }
}
