//! The `.dotwork` file (docs/export-and-player-api.md, sections 1.3, 6 (decision 1) and 8.5): one extension, two
//! containers, the same pure data. [`Container::Auto`] (the default) writes ZIP when the bundle holds
//! binary media and JSON when it doesn't.
//!
//! - **JSON**: the [`DotworkBundle`] with every asset inline (`dataBase64`). For shader-only bundles.
//!   A JSON bundle read from a file may also point at content-hashed sibling chunks
//!   (`<name>.dotwork.assets/<hash>.webp`), resolved next to the file: the progressive form
//!   [`crate::export::publish_progressive`] writes and [`crate::export::ProgressiveBundle`] reads manifest first.
//! - **ZIP**: `bundle.json` (the same bundle, each asset a `chunk`), the poster as the literal entry
//!   [`POSTER_ENTRY`] (`poster.webp`) so a reader can show frame zero before parsing anything else,
//!   and every other asset at `assets/<hex digest>.<ext>`. Entries are sorted, stored (not deflated)
//!   and stamped 1980-01-01 00:00 with mode 0644, so the same bundle always makes the same bytes.
//!   Bundles from before WebP posters keep their PNG poster at `assets/<hex digest>.png`; they read
//!   the same way.
//!
//! Reading checks everything before handing a bundle over, and reads no asset's bytes before it is
//! known what they must be. The ZIP's directory is checked first (entry paths relative and inside, no
//! entry repeated, encrypted or larger than [`ReadLimits`] allow), then `bundle.json` is read and
//! parsed; every entry must be one an asset names (nothing rides along), and each asset must declare a
//! `sha256:` hash and a byte count equal to its entry's size. Only then are its bytes read (the `zip`
//! crate checks each entry's CRC as it reads), hashed and checked to be what their media type says.
//! Finally the bundle may have no [`DotworkBundle::problems`]. No player or engine code is ever
//! written into a bundle: only a `web-frame` bundle may carry scripts at all.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Seek, Write};
use std::path::Path;

use dotwork_runtime::schema::{BundleAsset, DotworkBundle, Preload, RuntimeClass, ScriptArtifact, ScriptRole};
use serde_json::{json, Map, Value};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::export::assets::{check_asset, decode_base64, encode_base64, extension_for, is_binary_media};
use crate::export::error::{ExportError, Result};
use crate::export::files::{parent_of, write_atomic};
use crate::export::hash::{content_hash, hash_hex, stable_value_hash, value_hash};

/// The bundle's entry in a ZIP `.dotwork`.
pub const BUNDLE_ENTRY: &str = "bundle.json";
/// Optional portable zero-DOM ES2020 behavior script inside a ZIP `.dotwork` (executed in Web
/// Workers / sandboxed runner on web and Apple `JavaScriptCore` on iOS Metal).
pub const BEHAVIOR_ENTRY: &str = "behavior.js";
/// Where a ZIP `.dotwork` keeps its assets.
pub const ASSET_FOLDER: &str = "assets";
/// The poster's entry in a ZIP `.dotwork` when it is WebP: frame zero, findable by name.
pub const POSTER_ENTRY: &str = "poster.webp";
/// The poster's media type.
pub const POSTER_MIME_TYPE: &str = "image/webp";
pub(crate) const ZIP_MAGIC: &[u8] = b"PK\x03\x04";
pub(crate) const EMPTY_ZIP_MAGIC: &[u8] = b"PK\x05\x06";

/// Which container a `.dotwork` is written as. [`Container::Auto`], the default, picks one per
/// bundle ([`Container::resolve`]): ZIP when any asset is binary media (an image such as the poster,
/// SPIR-V, a model: anything that isn't JSON or text), JSON otherwise. So a shader-only web bundle
/// stays one readable JSON file, and media are never inflated by base64.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Container {
    #[default]
    Auto,
    Json,
    Zip,
}

impl Container {
    /// The container this bundle is written as: [`Container::Json`] or [`Container::Zip`], never
    /// [`Container::Auto`].
    pub fn resolve(self, packed: &PackedBundle) -> Container {
        match self {
            Container::Auto => {
                if packed.behavior_js.is_some()
                    || !packed.scripts.is_empty()
                    || !packed.bundle.scripts.is_empty()
                    || packed.bundle.baked.assets.values().any(|asset| is_binary_media(&asset.mime_type))
                {
                    Container::Zip
                } else {
                    Container::Json
                }
            }
            chosen => chosen,
        }
    }
}

/// How much a reader takes in before refusing a bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadLimits {
    pub max_entries: usize,
    pub max_entry_bytes: u64,
    pub max_total_bytes: u64,
    /// The most a manifest read first ([`crate::export::ProgressiveBundle`]: a JSON `.dotwork`, or a ZIP's
    /// `bundle.json`) may be.
    pub max_manifest_bytes: u64,
}

impl Default for ReadLimits {
    fn default() -> ReadLimits {
        ReadLimits { max_entries: 10_000, max_entry_bytes: 1 << 30, max_total_bytes: 4 << 30, max_manifest_bytes: 16 << 20 }
    }
}

/// A bundle and the bytes of each of its assets, by asset key. In memory an asset's `dataBase64` and
/// `chunk` mean nothing: the bytes are here, and the writer sets whichever the container uses.
#[derive(Debug, Clone, PartialEq)]
pub struct PackedBundle {
    pub bundle: DotworkBundle,
    pub assets: BTreeMap<String, Vec<u8>>,
    /// Content-hashed script sources keyed by their `ScriptArtifact.entry` path.
    pub scripts: BTreeMap<String, String>,
    /// Legacy convenience slot for `behavior.js` (also represented in `scripts` / `bundle.scripts`).
    pub behavior_js: Option<String>,
}

impl PackedBundle {
    pub fn new(bundle: DotworkBundle) -> PackedBundle {
        PackedBundle { bundle, assets: BTreeMap::new(), scripts: BTreeMap::new(), behavior_js: None }
    }

    /// Registers a content-hashed script artifact (`behavior`, `gpu-engine`, or `web-engine`),
    /// computing its SHA-256 digest and replacing any existing entry with the same path.
    pub fn add_script(
        &mut self,
        role: ScriptRole,
        entry: impl Into<String>,
        source: impl Into<String>,
        bundler_version: Option<String>,
    ) -> String {
        let entry = entry.into();
        let source = source.into();
        let sha256 = content_hash(source.as_bytes());
        self.bundle.scripts.retain(|s| s.entry != entry);
        self.bundle.scripts.push(ScriptArtifact {
            role: role.clone(),
            entry: entry.clone(),
            sha256: sha256.clone(),
            bundler_version,
            source: None,
            unknown: Map::new(),
        });
        if role == ScriptRole::Behavior && entry == BEHAVIOR_ENTRY {
            self.behavior_js = Some(source.clone());
        }
        self.scripts.insert(entry, source);
        sha256
    }

    /// Adds bytes as a content-addressed asset (its key is its hash) and returns the key. Adding the
    /// same bytes and type again changes nothing.
    pub fn add_asset(&mut self, mime_type: &str, bytes: Vec<u8>, preload: Option<Preload>, scene: Option<String>) -> String {
        let hash = content_hash(&bytes);
        let key = hash.clone();
        let asset = BundleAsset {
            mime_type: mime_type.to_string(),
            hash,
            data_base64: None,
            chunk: None,
            bytes: Some(bytes.len() as u64),
            preload,
            scene,
            unknown: Default::default(),
        };
        self.bundle.baked.assets.insert(key.clone(), asset);
        self.assets.insert(key.clone(), bytes);
        key
    }

    /// Recomputes `skinHash` ([`skin_hash`]).
    pub fn rehash_skin(&mut self) {
        self.bundle.skin_hash = skin_hash(&self.bundle);
    }

    /// The bundle as a container writes it: each asset inline (JSON) or a chunk (ZIP), with its
    /// byte count. [`Container::Auto`] is resolved first.
    pub fn sealed(&self, container: Container) -> Result<DotworkBundle> {
        let zip = container.resolve(self) == Container::Zip;
        let mut bundle = self.bundle.clone();
        let poster = bundle.baked.poster.clone();
        for (key, asset) in &mut bundle.baked.assets {
            let bytes = self.assets.get(key).ok_or_else(|| {
                ExportError::Container(format!("Asset \"{key}\" is in the bundle without its bytes."))
            })?;
            asset.bytes = Some(bytes.len() as u64);
            if zip {
                asset.data_base64 = None;
                let is_poster = poster.as_deref() == Some(key.as_str()) && asset.mime_type == POSTER_MIME_TYPE;
                asset.chunk = Some(if is_poster { POSTER_ENTRY.to_string() } else { chunk_path(asset) });
            } else {
                asset.data_base64 = Some(encode_base64(bytes));
                asset.chunk = None;
            }
        }
        for key in self.assets.keys() {
            if !bundle.baked.assets.contains_key(key) {
                return Err(ExportError::Container(format!(
                    "Bytes for asset \"{key}\" have no record in baked.assets."
                )));
            }
        }
        bundle.scripts.sort_by(|a, b| a.entry.cmp(&b.entry));
        for script in &mut bundle.scripts {
            let src = self
                .scripts
                .get(&script.entry)
                .or_else(|| {
                    (script.entry == BEHAVIOR_ENTRY)
                        .then_some(self.behavior_js.as_ref())
                        .flatten()
                })
                .or(script.source.as_ref())
                .ok_or_else(|| {
                    ExportError::Container(format!(
                        "Script \"{}\" is declared in bundle.scripts without its source bytes.",
                        script.entry
                    ))
                })?;
            if zip {
                script.source = None;
            } else {
                script.source = Some(src.clone());
            }
        }
        Ok(bundle)
    }

    /// Everything that keeps the packed bundle from being written: the bundle's problems, its
    /// `skinHash`, then each asset's bytes and each script's SHA-256 against its record.
    pub fn check(&self) -> Result<()> {
        let sealed = self.sealed(Container::Zip)?;
        let problems = sealed.problems();
        if !problems.is_empty() {
            return Err(ExportError::Bundle(problems));
        }
        // The stable hash this build writes, or the exact, unversioned one a bundle from before stable
        // hashing carries ([`legacy_skin_hash`]): either is the hash of this skin.
        let expected = skin_hash(&sealed);
        if sealed.skin_hash != expected && sealed.skin_hash != legacy_skin_hash(&sealed) {
            return Err(ExportError::Container(format!(
                "The bundle's skinHash {} isn't the hash of its skin ({expected}).",
                sealed.skin_hash
            )));
        }
        for (key, asset) in &sealed.baked.assets {
            check_asset(key, asset, &self.assets[key], &sealed.runtime_class)?;
        }
        let mut seen_scripts = std::collections::BTreeSet::new();
        for script in &sealed.scripts {
            if !is_safe_entry_path(&script.entry) {
                return Err(ExportError::Container(format!(
                    "Script entry path \"{}\" isn't a safe relative path.",
                    script.entry
                )));
            }
            if !seen_scripts.insert(script.entry.as_str()) {
                return Err(ExportError::Container(format!(
                    "Duplicate script entry \"{}\" in bundle.scripts.",
                    script.entry
                )));
            }
            let src = self
                .scripts
                .get(&script.entry)
                .or_else(|| {
                    (script.entry == BEHAVIOR_ENTRY)
                        .then_some(self.behavior_js.as_ref())
                        .flatten()
                })
                .or_else(|| {
                    self.bundle
                        .scripts
                        .iter()
                        .find(|s| s.entry == script.entry)
                        .and_then(|s| s.source.as_ref())
                })
                .ok_or_else(|| {
                    ExportError::Container(format!("Script \"{}\" has no source.", script.entry))
                })?;
            let actual = content_hash(src.as_bytes());
            if script.sha256 != actual {
                return Err(ExportError::Container(format!(
                    "Script \"{}\" sha256 {} doesn't match its bytes ({actual}).",
                    script.entry, script.sha256
                )));
            }
        }
        if self.behavior_js.is_some()
            && !seen_scripts.contains(BEHAVIOR_ENTRY)
            && sealed.runtime_class != RuntimeClass::WebFrame
        {
            return Err(ExportError::Container(format!(
                "Undeclared legacy \"{BEHAVIOR_ENTRY}\" is only supported for web-frame bundles; declare it in bundle.scripts with sha256."
            )));
        }
        Ok(())
    }

    /// The JSON container: pretty JSON, every asset inline.
    pub fn to_json(&self) -> Result<String> {
        self.check()?;
        let bundle = self.sealed(Container::Json)?;
        Ok(format!("{}\n", bundle.to_json()))
    }

    /// The ZIP container, byte for byte the same for the same bundle. A brushwork bundle's
    /// `bundle.json` is compact JSON (its book is large), refused if a default reader couldn't take it.
    pub fn to_zip(&self) -> Result<Vec<u8>> {
        self.check()?;
        let bundle = self.sealed(Container::Zip)?;
        let manifest = if bundle.runtime_class == RuntimeClass::Brushwork {
            let mut bytes = serde_json::to_vec(&bundle)
                .map_err(|error| ExportError::Container(format!("Couldn't write {BUNDLE_ENTRY}: {error}.")))?;
            bytes.push(b'\n');
            bytes
        } else {
            format!("{}\n", bundle.to_json()).into_bytes()
        };
        let max_manifest = ReadLimits::default().max_manifest_bytes;
        if manifest.len() as u64 > max_manifest {
            return Err(ExportError::Container(format!(
                "{BUNDLE_ENTRY} would be {} bytes; a reader takes at most {max_manifest}.",
                manifest.len()
            )));
        }
        let mut entries: BTreeMap<String, &[u8]> = BTreeMap::new();
        for (key, asset) in &bundle.baked.assets {
            let path = asset.chunk.clone().unwrap_or_default();
            if path == BUNDLE_ENTRY {
                return Err(ExportError::Container(format!("Asset \"{key}\" collides with \"{BUNDLE_ENTRY}\".")));
            }
            if entries.insert(path.clone(), &self.assets[key]).is_some() {
                return Err(ExportError::Container(format!("Two assets would both be the entry \"{path}\".")));
            }
        }
        // Sort script entries deterministically and check for path collisions against manifest & assets.
        let mut script_entries: BTreeMap<String, &[u8]> = BTreeMap::new();
        for script in &bundle.scripts {
            if let Some(src) = self
                .scripts
                .get(&script.entry)
                .or_else(|| {
                    (script.entry == BEHAVIOR_ENTRY)
                        .then_some(self.behavior_js.as_ref())
                        .flatten()
                })
                .or_else(|| {
                    self.bundle
                        .scripts
                        .iter()
                        .find(|s| s.entry == script.entry)
                        .and_then(|s| s.source.as_ref())
                })
            {
                if script.entry == BUNDLE_ENTRY || entries.contains_key(&script.entry) {
                    return Err(ExportError::Container(format!(
                        "Script entry \"{}\" collides with another ZIP entry.",
                        script.entry
                    )));
                }
                if script_entries
                    .insert(script.entry.clone(), src.as_bytes())
                    .is_some()
                {
                    return Err(ExportError::Container(format!(
                        "Duplicate script entry \"{}\".",
                        script.entry
                    )));
                }
            }
        }
        if !script_entries.contains_key(BEHAVIOR_ENTRY) && bundle.runtime_class == RuntimeClass::WebFrame {
            if let Some(ref js) = self.behavior_js {
                if entries.contains_key(BEHAVIOR_ENTRY) {
                    return Err(ExportError::Container(format!(
                        "Script entry \"{BEHAVIOR_ENTRY}\" collides with an asset entry."
                    )));
                }
                script_entries.insert(BEHAVIOR_ENTRY.to_string(), js.as_bytes());
            }
        }
        let zipped = (|| -> zip::result::ZipResult<Vec<u8>> {
            let stored = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Stored)
                .last_modified_time(zip::DateTime::default())
                .unix_permissions(0o644);
            let deflated = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .compression_level(Some(6))
                .last_modified_time(zip::DateTime::default())
                .unix_permissions(0o644);
            let options_for = |path: &str| {
                let lower = path.to_ascii_lowercase();
                if lower.ends_with(".png")
                    || lower.ends_with(".webp")
                    || lower.ends_with(".jpg")
                    || lower.ends_with(".jpeg")
                    || lower.ends_with(".gif")
                    || lower.ends_with(".avif")
                {
                    stored
                } else {
                    deflated
                }
            };
            let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
            zip.start_file(BUNDLE_ENTRY, deflated)?;
            zip.write_all(&manifest)?;
            for (path, bytes) in script_entries {
                zip.start_file(path.as_str(), deflated)?;
                zip.write_all(bytes)?;
            }
            for (path, bytes) in entries {
                zip.start_file(path.as_str(), options_for(&path))?;
                zip.write_all(bytes)?;
            }
            Ok(zip.finish()?.into_inner())
        })();
        zipped.map_err(|error| ExportError::Container(format!("Couldn't write the ZIP: {error}.")))
    }

    /// Either container; [`Container::Auto`] picks one ([`Container::resolve`]).
    pub fn to_bytes(&self, container: Container) -> Result<Vec<u8>> {
        match container.resolve(self) {
            Container::Zip => self.to_zip(),
            _ => self.to_json().map(String::into_bytes),
        }
    }

    /// Writes the file atomically: a reader sees the old file or the whole new one.
    pub fn write_file(&self, path: &Path, container: Container) -> Result<()> {
        write_atomic(path, &self.to_bytes(container)?)
    }

    /// Reads either container, telling them apart by their first bytes. A JSON bundle's chunks, if
    /// any, are looked for under `chunk_root`.
    pub fn from_bytes(bytes: &[u8], chunk_root: Option<&Path>, limits: ReadLimits) -> Result<PackedBundle> {
        if bytes.starts_with(ZIP_MAGIC) || bytes.starts_with(EMPTY_ZIP_MAGIC) {
            return PackedBundle::from_zip(bytes, limits);
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| ExportError::Container("A .dotwork is a ZIP or UTF-8 JSON; this is neither.".to_string()))?;
        PackedBundle::from_json(text.trim_start_matches('\u{feff}'), chunk_root, limits)
    }

    /// Reads a `.dotwork` file, every asset at once (for editing; a player reads progressively with
    /// [`crate::export::ProgressiveBundle`]). A JSON bundle's chunks are looked for beside it.
    pub fn read_file(path: &Path) -> Result<PackedBundle> {
        let bytes = std::fs::read(path).map_err(|error| ExportError::io(path, error))?;
        PackedBundle::from_bytes(&bytes, Some(parent_of(path)), ReadLimits::default())
    }

    pub fn from_json(text: &str, chunk_root: Option<&Path>, limits: ReadLimits) -> Result<PackedBundle> {
        if (text.len() as u64) > limits.max_manifest_bytes {
            return Err(ExportError::Container(format!(
                "JSON bundle manifest is {} bytes; this reader takes at most {}.",
                text.len(),
                limits.max_manifest_bytes
            )));
        }
        let bundle = DotworkBundle::from_json(text)?;
        let mut assets = BTreeMap::new();
        let mut total = 0u64;
        for (key, asset) in &bundle.baked.assets {
            let bytes = match (&asset.data_base64, &asset.chunk) {
                (Some(data), None) => {
                    declared_hash(key, asset)?;
                    decode_base64(key, data)?
                }
                (None, Some(chunk)) => {
                    let size = declared(key, asset, limits)?;
                    read_chunk(key, chunk, size, chunk_root)?
                }
                _ => {
                    return Err(ExportError::Container(format!(
                        "Asset \"{key}\" needs exactly one of dataBase64 or chunk."
                    )))
                }
            };
            total += bytes.len() as u64;
            if total > limits.max_total_bytes {
                return Err(too_much(limits));
            }
            assets.insert(key.clone(), bytes);
        }
        PackedBundle::verified(bundle, assets)
    }

    pub fn from_zip(bytes: &[u8], limits: ReadLimits) -> Result<PackedBundle> {
        let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(zip_error)?;
        let entries = directory(&mut archive, limits)?;
        let (index, size) = *entries
            .get(BUNDLE_ENTRY)
            .ok_or_else(|| ExportError::Container(format!("The ZIP has no {BUNDLE_ENTRY}.")))?;
        if size > limits.max_manifest_bytes {
            return Err(ExportError::Container(format!(
                "{BUNDLE_ENTRY} is {size} bytes; this reader takes at most {}.",
                limits.max_manifest_bytes
            )));
        }
        let text = String::from_utf8(read_entry(&mut archive, BUNDLE_ENTRY, index, size)?)
            .map_err(|_| ExportError::Container(format!("{BUNDLE_ENTRY} isn't UTF-8.")))?;
        let bundle = DotworkBundle::from_json(&text)?;

        // Which entry each asset is, all checked before any asset's bytes are read.
        let chunks = zip_chunks(&bundle, &entries, limits)?;
        let mut assets = BTreeMap::new();
        for (key, asset) in &bundle.baked.assets {
            let data = match (chunks.get(key), &asset.data_base64) {
                (Some(&(_, index, size)), _) => read_entry(&mut archive, key, index, size)?,
                (None, Some(data)) => decode_base64(key, data)?,
                (None, None) => unreachable!("every asset is checked to be a chunk or inline"),
            };
            assets.insert(key.clone(), data);
        }
        let mut packed = PackedBundle::verified(bundle, assets)?;
        for script in &packed.bundle.scripts {
            if let Some(&(s_index, s_size)) = entries.get(script.entry.as_str()) {
                if s_size > limits.max_manifest_bytes {
                    return Err(ExportError::Container(format!(
                        "{} is {s_size} bytes; this reader takes at most {}.",
                        script.entry, limits.max_manifest_bytes
                    )));
                }
                let js = String::from_utf8(read_entry(&mut archive, &script.entry, s_index, s_size)?)
                    .map_err(|_| ExportError::Container(format!("{} isn't UTF-8.", script.entry)))?;
                let actual = content_hash(js.as_bytes());
                if script.sha256 != actual {
                    return Err(ExportError::Container(format!(
                        "Script \"{}\" sha256 {} doesn't match its ZIP entry ({actual}).",
                        script.entry, script.sha256
                    )));
                }
                if script.role == ScriptRole::Behavior && script.entry == BEHAVIOR_ENTRY {
                    packed.behavior_js = Some(js.clone());
                }
                packed.scripts.insert(script.entry.clone(), js);
            } else if packed.scripts.contains_key(&script.entry) {
                // Already verified & extracted from inline `script.source` in `PackedBundle::verified`.
            } else if let Some(ref inline_js) = script.source {
                let actual = content_hash(inline_js.as_bytes());
                if script.sha256 != actual {
                    return Err(ExportError::Container(format!(
                        "Inline script \"{}\" sha256 {} doesn't match its source ({actual}).",
                        script.entry, script.sha256
                    )));
                }
                packed.scripts.insert(script.entry.clone(), inline_js.clone());
            } else {
                return Err(ExportError::Container(format!(
                    "Script \"{}\" is declared in bundle.scripts but missing from the ZIP.",
                    script.entry
                )));
            }
        }
        if packed.behavior_js.is_none() && packed.bundle.runtime_class == RuntimeClass::WebFrame {
            if let Some(&(b_index, b_size)) = entries.get(BEHAVIOR_ENTRY) {
                if b_size > limits.max_manifest_bytes {
                    return Err(ExportError::Container(format!(
                        "{BEHAVIOR_ENTRY} is {b_size} bytes; this reader takes at most {}.",
                        limits.max_manifest_bytes
                    )));
                }
                let js = String::from_utf8(read_entry(&mut archive, BEHAVIOR_ENTRY, b_index, b_size)?)
                    .map_err(|_| ExportError::Container(format!("{BEHAVIOR_ENTRY} isn't UTF-8.")))?;
                packed.behavior_js = Some(js);
            }
        }
        Ok(packed)
    }

    /// The read bundle, checked, with its assets' `dataBase64` and `chunk` cleared (the bytes are in
    /// `assets`).
    pub(crate) fn verified(mut bundle: DotworkBundle, assets: BTreeMap<String, Vec<u8>>) -> Result<PackedBundle> {
        for (key, asset) in &bundle.baked.assets {
            check_asset(key, asset, &assets[key], &bundle.runtime_class)?;
        }
        let problems = bundle.problems();
        if !problems.is_empty() {
            return Err(ExportError::Bundle(problems));
        }
        for asset in bundle.baked.assets.values_mut() {
            asset.data_base64 = None;
            asset.chunk = None;
        }
        let mut scripts = BTreeMap::new();
        let mut behavior_js = None;
        bundle.scripts.sort_by(|a, b| a.entry.cmp(&b.entry));
        for script in &mut bundle.scripts {
            if let Some(src) = script.source.take() {
                let actual = content_hash(src.as_bytes());
                if script.sha256 != actual {
                    return Err(ExportError::Container(format!(
                        "Script \"{}\" sha256 {} doesn't match its bytes ({actual}).",
                        script.entry, script.sha256
                    )));
                }
                if script.role == ScriptRole::Behavior && script.entry == BEHAVIOR_ENTRY {
                    behavior_js = Some(src.clone());
                }
                scripts.insert(script.entry.clone(), src);
            }
        }
        Ok(PackedBundle { bundle, assets, scripts, behavior_js })
    }

    /// The poster's bytes and media type, when the bundle has one.
    pub fn poster(&self) -> Option<(&str, &[u8])> {
        let key = self.bundle.baked.poster.as_ref()?;
        let asset = self.bundle.baked.assets.get(key)?;
        Some((asset.mime_type.as_str(), self.assets.get(key)?.as_slice()))
    }
}

/// `skinHash`: the stable hash ([`stable_value_hash`]) of `{ "skin": <skin>, "sources": { <module>:
/// <hash of its compiled-from WGSL> } }`. The skin alone doesn't hold shader source, so two skins
/// with the same manifests and different WGSL or spices hash differently; `--upgrade-skin` tells them
/// apart. A skin's floating values (defaults, ranges, preset values) are quantized to twelve
/// significant digits, so a value one ULP off on another machine hashes the same; integers, strings
/// and the WGSL source hashes are exact.
pub fn skin_hash(bundle: &DotworkBundle) -> String {
    stable_value_hash(&skin_hash_input(bundle))
}

/// The `skinHash` a bundle written before stable hashing carries: the exact, unversioned
/// [`value_hash`] of the same document as [`skin_hash`]. [`PackedBundle::check`] accepts it, so an
/// older bundle still writes and reads; [`PackedBundle::rehash_skin`] (and so a remix) restamps it
/// with [`skin_hash`].
pub fn legacy_skin_hash(bundle: &DotworkBundle) -> String {
    value_hash(&skin_hash_input(bundle))
}

/// The document `skinHash` hashes.
fn skin_hash_input(bundle: &DotworkBundle) -> Value {
    let sources: Map<String, Value> = bundle
        .baked
        .shaders
        .iter()
        .filter_map(|(module, shader)| {
            let wgsl = shader.targets.wgsl.as_deref()?;
            Some((module.clone(), Value::from(content_hash(wgsl.as_bytes()))))
        })
        .collect();
    json!({
        "skin": serde_json::to_value(&bundle.skin).unwrap_or(Value::Null),
        "sources": sources,
    })
}

/// `assets/<hex digest>.<ext>`.
fn chunk_path(asset: &BundleAsset) -> String {
    let digest = hash_hex(&asset.hash).unwrap_or("unhashed");
    format!("{ASSET_FOLDER}/{digest}.{}", extension_for(&asset.mime_type))
}

/// A path inside a bundle: relative, `/`-separated, no empty, `.` or `..` steps, no backslashes, drive
/// letters or control characters.
pub fn is_safe_entry_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains(':')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

pub(crate) fn zip_error(error: zip::result::ZipError) -> ExportError {
    ExportError::Container(format!("The ZIP doesn't read: {error}."))
}

/// Which ZIP entry each chunked asset is, by asset key (its entry, index and size), checked against
/// the directory before any asset's bytes are read: each chunk is an entry of exactly its declared
/// size and `sha256:` hash, no entry is two assets, and every entry is the bundle or an asset (nothing
/// rides along). Inline assets need a declared hash too.
pub(crate) fn zip_chunks(
    bundle: &DotworkBundle,
    entries: &BTreeMap<String, (usize, u64)>,
    limits: ReadLimits,
) -> Result<BTreeMap<String, (String, usize, u64)>> {
    let mut chunks = BTreeMap::new();
    let mut used: BTreeSet<&str> = BTreeSet::from([BUNDLE_ENTRY]);
    if bundle.runtime_class == RuntimeClass::WebFrame && entries.contains_key(BEHAVIOR_ENTRY) {
        used.insert(BEHAVIOR_ENTRY);
    }
    for script in &bundle.scripts {
        if let Some((path, _)) = entries.get_key_value(script.entry.as_str()) {
            used.insert(path.as_str());
        }
    }
    for (key, asset) in &bundle.baked.assets {
        match (&asset.data_base64, &asset.chunk) {
            (Some(_), None) => declared_hash(key, asset)?,
            (None, Some(chunk)) => {
                let (path, &(index, size)) = entries.get_key_value(chunk.as_str()).ok_or_else(|| {
                    ExportError::Container(format!("Asset \"{key}\" is chunk \"{chunk}\", which isn't in the ZIP."))
                })?;
                let wanted = declared(key, asset, limits)?;
                if wanted != size {
                    return Err(ExportError::Container(format!(
                        "Asset \"{key}\" declares {wanted} bytes; its entry \"{chunk}\" holds {size}."
                    )));
                }
                if !used.insert(path.as_str()) {
                    return Err(ExportError::Container(format!("Two assets are both the entry \"{chunk}\".")));
                }
                chunks.insert(key.clone(), (chunk.clone(), index, size));
            }
            _ => {
                return Err(ExportError::Container(format!(
                    "Asset \"{key}\" needs exactly one of dataBase64 or chunk."
                )))
            }
        }
    }
    let extra: Vec<&str> = entries.keys().map(String::as_str).filter(|path| !used.contains(path)).collect();
    if !extra.is_empty() {
        return Err(ExportError::Container(format!(
            "The ZIP holds entries no asset names: {}. A .dotwork carries only its bundle and its assets.",
            extra.join(", ")
        )));
    }
    Ok(chunks)
}

pub(crate) fn too_much(limits: ReadLimits) -> ExportError {
    ExportError::Container(format!(
        "The bundle's assets come to more than {} bytes, the most this reader takes.",
        limits.max_total_bytes
    ))
}

/// The asset's hash is a `sha256:` content hash.
pub(crate) fn declared_hash(key: &str, asset: &BundleAsset) -> Result<()> {
    if hash_hex(&asset.hash).is_none() {
        return Err(ExportError::Container(format!(
            "Asset \"{key}\" has hash \"{}\"; a content hash is \"sha256:\" and 64 lower-case hex digits.",
            asset.hash
        )));
    }
    Ok(())
}

/// A chunk's declared size, after its hash; both are required before its bytes are read.
pub(crate) fn declared(key: &str, asset: &BundleAsset, limits: ReadLimits) -> Result<u64> {
    declared_hash(key, asset)?;
    let size = asset.bytes.ok_or_else(|| {
        ExportError::Container(format!("Asset \"{key}\" is a chunk and doesn't declare its bytes."))
    })?;
    if size > limits.max_entry_bytes {
        return Err(ExportError::Container(format!(
            "Asset \"{key}\" is {size} bytes; this reader takes at most {} per asset.",
            limits.max_entry_bytes
        )));
    }
    Ok(size)
}

/// The ZIP's directory, read without reading any entry's data: each file's index and size, by name.
pub(crate) fn directory<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    limits: ReadLimits,
) -> Result<BTreeMap<String, (usize, u64)>> {
    if archive.len() > limits.max_entries {
        return Err(ExportError::Container(format!(
            "The ZIP has {} entries; this reader takes at most {}.",
            archive.len(),
            limits.max_entries
        )));
    }
    let mut entries = BTreeMap::new();
    let mut total = 0u64;
    for index in 0..archive.len() {
        let file = archive.by_index_raw(index).map_err(zip_error)?;
        let name = file.name().to_string();
        let shown = name.escape_debug().to_string();
        if !is_safe_entry_path(name.trim_end_matches('/')) {
            return Err(ExportError::Container(format!("ZIP entry \"{shown}\" isn't a path inside the bundle.")));
        }
        if file.is_dir() {
            continue;
        }
        if file.encrypted() {
            return Err(ExportError::Container(format!("ZIP entry \"{shown}\" is encrypted.")));
        }
        let size = file.size();
        if size > limits.max_entry_bytes {
            return Err(ExportError::Container(format!(
                "ZIP entry \"{shown}\" is {size} bytes; this reader takes at most {} per entry.",
                limits.max_entry_bytes
            )));
        }
        total = total.saturating_add(size);
        if total > limits.max_total_bytes {
            return Err(too_much(limits));
        }
        if entries.insert(name, (index, size)).is_some() {
            return Err(ExportError::Container(format!("ZIP entry \"{shown}\" appears twice.")));
        }
    }
    Ok(entries)
}

/// Exactly `size` bytes of one entry; reading to its end makes the zip crate check its CRC-32.
pub(crate) fn read_entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    index: usize,
    size: u64,
) -> Result<Vec<u8>> {
    let mut file = archive.by_index(index).map_err(zip_error)?;
    let mut data = Vec::with_capacity(usize::try_from(size.min(1 << 24)).unwrap_or(0));
    (&mut file)
        .take(size + 1)
        .read_to_end(&mut data)
        .map_err(|error| ExportError::Container(format!("ZIP entry for \"{name}\" doesn't read: {error}.")))?;
    if data.len() as u64 != size {
        return Err(ExportError::Container(format!(
            "ZIP entry for \"{name}\" says {size} bytes and holds {}.",
            data.len()
        )));
    }
    Ok(data)
}

/// A JSON bundle's chunk: a file under `root`, which it may not step out of, of exactly its declared
/// size.
pub(crate) fn read_chunk(key: &str, chunk: &str, size: u64, root: Option<&Path>) -> Result<Vec<u8>> {
    if !is_safe_entry_path(chunk) {
        return Err(ExportError::Container(format!(
            "Asset \"{key}\" has chunk \"{chunk}\"; a chunk is a relative path inside the bundle."
        )));
    }
    let root = root.ok_or_else(|| {
        ExportError::Container(format!(
            "Asset \"{key}\" is the chunk \"{chunk}\"; read the bundle from its file so its chunks can be found."
        ))
    })?;
    let base = std::fs::canonicalize(root).map_err(|error| ExportError::io(root, error))?;
    let path = base.join(chunk);
    let real = std::fs::canonicalize(&path).map_err(|error| ExportError::io(&path, error))?;
    if !real.starts_with(&base) {
        return Err(ExportError::Container(format!("Asset \"{key}\"'s chunk \"{chunk}\" leads outside the bundle's folder.")));
    }
    let actual = std::fs::metadata(&real).map_err(|error| ExportError::io(&real, error))?.len();
    if actual != size {
        return Err(ExportError::Container(format!(
            "Asset \"{key}\" declares {size} bytes; its chunk \"{chunk}\" holds {actual}."
        )));
    }
    let mut data = Vec::with_capacity(usize::try_from(size.min(1 << 24)).unwrap_or(0));
    std::fs::File::open(&real)
        .and_then(|file| file.take(size + 1).read_to_end(&mut data))
        .map_err(|error| ExportError::io(&real, error))?;
    if data.len() as u64 != size {
        return Err(ExportError::Container(format!("Asset \"{key}\"'s chunk changed size while it was read.")));
    }
    Ok(data)
}
