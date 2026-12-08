//! The native `.dotwork` services, backed by dotwork-export (native targets only; wasm builds leave
//! this module and that dependency out).
//!
//! - [`ExportLoader`] reads every container with dotwork-export, all of it verified (paths, CRCs,
//!   sizes, content hashes, media types, the bundle's problems): a ZIP with
//!   `PackedBundle::from_bytes`, and a JSON `.dotwork`, progressive or not, with
//!   `ProgressiveBundle::from_manifest` and `load_all`, its chunks fetched through the workspace's
//!   [`StoreChunks`]. It is given only bytes the workspace read through its store, so it never opens
//!   a file itself.
//! - [`ExportCompiler`] is the remix compiler (`dotwork_compiler::export::compile`): overrides go into
//!   `config`, a stage runs again only when its input hash changed (shaders are recompiled by the
//!   built-in shader runner; any other stage that has to run fails with "nothing that can run it",
//!   never faked), and the result carries a `RenderReceipt`. It takes the bundle the workspace
//!   loaded (chunks already read through the store) and checks it again with
//!   `PackedBundle::check`; it returns bytes, which the workspace writes through its store. For a
//!   skin folder it builds once with `dotwork_compiler::export::bundle_from_skin_source_with_remix`, which
//!   resolves and inlines the sub-skins, applies the overrides before any stage is hashed or run,
//!   and compiles the passes, reading every file through the workspace's reader (its stores), never
//!   the disk.

use std::collections::BTreeMap;
use std::path::Path;

use dotwork_compiler::export::{
    bundle_from_skin_source_with_remix, compile, parse_platforms, BuildOptions, ChunkSource, CompileReport, Container,
    ExportError, PackedBundle, ProgressiveBundle, ReadLimits, Remix, Runners, SlotFill,
};
use serde_json::{Map, Value};

use crate::project::{
    is_zip, BundleContainer, CompileOutput, CompileProgress, CompileService, DotworkLoader, DotworkProject, ReadFile,
    StoreChunks,
};

/// dotwork-export's progressive reader fetches chunks through the workspace's store.
impl ChunkSource for StoreChunks {
    fn fetch(&self, path: &str, size: u64) -> dotwork_compiler::export::Result<Vec<u8>> {
        self.read(path, size).map_err(ExportError::Container)
    }
}

/// Reads every `.dotwork` container with dotwork-export.
#[derive(Clone, Copy, Debug, Default)]
pub struct ExportLoader {
    pub limits: ReadLimits,
}

impl DotworkLoader for ExportLoader {
    fn name(&self) -> &'static str {
        "dotwork-export"
    }

    fn load(&self, bytes: &[u8], chunks: &StoreChunks) -> Result<DotworkProject, String> {
        let text = |error: ExportError| error.to_string();
        if is_zip(bytes) || bytes.len() as u64 > self.limits.max_manifest_bytes {
            // A ZIP holds its own chunks; a JSON file too big to be a manifest must carry every
            // asset inline, and `from_bytes` refuses one that names a chunk.
            let packed = PackedBundle::from_bytes(bytes, None, self.limits).map_err(text)?;
            let container = BundleContainer::of(bytes);
            return Ok(DotworkProject { container, bundle: packed.bundle, assets: packed.assets, chunks: Vec::new() });
        }
        let reader = ProgressiveBundle::from_manifest(bytes, Box::new(chunks.clone()), self.limits).map_err(text)?;
        let mut named: Vec<String> = reader.bundle().baked.assets.values().filter_map(|asset| asset.chunk.clone()).collect();
        named.sort();
        named.dedup();
        // Every asset, each checked against its record; `dataBase64` and `chunk` come back cleared.
        let packed = reader.load_all().map_err(text)?;
        let container = if named.is_empty() { BundleContainer::Json } else { BundleContainer::Progressive };
        Ok(DotworkProject { container, bundle: packed.bundle, assets: packed.assets, chunks: named })
    }
}

/// The remix compiler, with dotwork-export's built-in runners only.
#[derive(Clone, Copy, Debug, Default)]
pub struct ExportCompiler;

/// Override keys `workspace.compile` takes, in the order its errors list them.
pub const OVERRIDE_KEYS: [&str; 7] = ["params", "slots", "roles", "scene", "states", "seed", "targets"];

impl CompileService for ExportCompiler {
    fn name(&self) -> &'static str {
        "dotwork-export"
    }

    fn compile(
        &self,
        input: &DotworkProject,
        overrides: &Value,
        read: ReadFile<'_>,
        progress: &mut dyn FnMut(CompileProgress),
    ) -> Result<CompileOutput, String> {
        let base = PackedBundle { bundle: input.bundle.clone(), assets: input.assets.clone(), scripts: Default::default(), behavior_js: None };
        base.check().map_err(|error| error.to_string())?;
        let remix = remix_from_json(overrides, read)?;
        progress(CompileProgress::new("compile", "Applying the overrides and running the stages they changed", 0.3));
        let (packed, report) = compile(&base, &remix, &Runners::new()).map_err(|error| error.to_string())?;
        packed_output(packed, report, progress)
    }

    /// `dotwork_compiler::export::bundle_from_skin_source_with_remix` on the skin folder `root`, every file
    /// read through `read` (the workspace's stores), in one build: the overrides go into the built
    /// bundle's `config` before its stages are hashed and run, so the report is that build's own.
    /// `targets` chooses the platforms the build compiles for.
    fn compile_skin(
        &self,
        root: &Path,
        spices: Option<&Path>,
        overrides: &Value,
        read: ReadFile<'_>,
        progress: &mut dyn FnMut(CompileProgress),
    ) -> Result<CompileOutput, String> {
        let mut remix = remix_from_json(overrides, read)?;
        let mut options = BuildOptions::default();
        if let Some(platforms) = remix.platforms.take() {
            options.platforms = platforms;
        }
        progress(CompileProgress::new("compile", "Building the skin with the overrides: sub-skins inlined, wgsl passes compiled", 0.3));
        let reader = |path: &Path| -> dotwork_compiler::export::Result<Vec<u8>> {
            read(path).map_err(|message| ExportError::Io { path: path.to_path_buf(), message })
        };
        let (packed, report) = bundle_from_skin_source_with_remix(root, &reader, spices, &options, &remix, Runners::new())
            .map_err(|error| error.to_string())?;
        packed_output(packed, report, progress)
    }
}

/// What a compile hands the workspace: the bundle packed (`Container::Auto`), what ran and was
/// kept, its skin hash and receipt.
fn packed_output(
    packed: PackedBundle,
    report: CompileReport,
    progress: &mut dyn FnMut(CompileProgress),
) -> Result<CompileOutput, String> {
    let container = match Container::Auto.resolve(&packed) {
        Container::Zip => BundleContainer::Zip,
        _ => BundleContainer::Json,
    };
    progress(CompileProgress::new("pack", format!("Packing the {} container", container.as_str()), 0.8));
    let bytes = packed.to_bytes(Container::Auto).map_err(|error| error.to_string())?;
    let receipt = packed.bundle.receipt.as_ref().and_then(|receipt| serde_json::to_value(receipt).ok());
    Ok(CompileOutput {
        bytes,
        container,
        ran: report.ran,
        kept: report.kept,
        skin_hash: packed.bundle.skin_hash.clone(),
        receipt,
    })
}

/// `workspace.compile`'s `overrides` as a [`Remix`]:
///
/// ```json
/// { "params": { "gain": 1.2, "main/tint": 0.5 },
///   "slots": { "headline": "Harbor", "photo": { "path": "/abs/photo.png", "mimeType": "image/png" },
///              "data": { "json": { ... } }, "old": null },
///   "roles": { "ink": "#2a5cd8" }, "scene": "dusk", "states": { "main": { "sky": "night" } },
///   "seed": "press-7", "targets": "web,ios" }
/// ```
///
/// A slot's `path` is read through the workspace's store (`read`), never straight from disk.
pub fn remix_from_json(overrides: &Value, read: ReadFile<'_>) -> Result<Remix, String> {
    let empty = Map::new();
    let fields = match overrides {
        Value::Null => &empty,
        Value::Object(fields) => fields,
        _ => return Err("overrides must be an object, like {\"params\": {\"gain\": 1.2}}.".to_string()),
    };
    if let Some(unknown) = fields.keys().find(|key| !OVERRIDE_KEYS.contains(&key.as_str())) {
        return Err(format!("No override \"{unknown}\". Overrides: {}.", OVERRIDE_KEYS.join(", ")));
    }
    let object = |key: &str| -> Result<Option<&Map<String, Value>>, String> {
        match fields.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Object(map)) => Ok(Some(map)),
            Some(_) => Err(format!("overrides.{key} must be an object.")),
        }
    };
    let words = |key: &str, map: &Map<String, Value>| -> Result<BTreeMap<String, String>, String> {
        map.iter()
            .map(|(name, value)| match value.as_str() {
                Some(text) => Ok((name.clone(), text.to_string())),
                None => Err(format!("overrides.{key}.{name} must be text.")),
            })
            .collect()
    };
    let text = |key: &str| -> Result<Option<String>, String> {
        match fields.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.clone())),
            Some(_) => Err(format!("overrides.{key} must be text.")),
        }
    };

    let mut remix = Remix::default();
    if let Some(params) = object("params")? {
        remix.params = params.iter().map(|(id, value)| (id.clone(), value.clone())).collect();
    }
    if let Some(slots) = object("slots")? {
        for (slot, value) in slots {
            remix.slots.insert(slot.clone(), slot_fill(slot, value, read)?);
        }
    }
    if let Some(roles) = object("roles")? {
        remix.roles = words("roles", roles)?;
    }
    remix.scene = text("scene")?;
    if let Some(states) = object("states")? {
        for (node, layers) in states {
            let layers = layers.as_object().ok_or_else(|| format!("overrides.states.{node} must be an object of layer states."))?;
            remix.states.insert(node.clone(), words(&format!("states.{node}"), layers)?);
        }
    }
    remix.seed = text("seed")?;
    remix.platforms = match fields.get("targets") {
        None | Some(Value::Null) => None,
        Some(Value::String(list)) => Some(parse_platforms(list).map_err(|error| error.to_string())?),
        Some(Value::Array(items)) => {
            let names: Option<Vec<&str>> = items.iter().map(Value::as_str).collect();
            let names = names.ok_or_else(|| "overrides.targets must be platform names, like [\"web\", \"ios\"].".to_string())?;
            Some(parse_platforms(&names.join(",")).map_err(|error| error.to_string())?)
        }
        Some(_) => return Err("overrides.targets must be \"web,ios\" or a list of platform names.".to_string()),
    };
    Ok(remix)
}

fn slot_fill(slot: &str, value: &Value, read: ReadFile<'_>) -> Result<SlotFill, String> {
    match value {
        Value::Null => Ok(SlotFill::Clear),
        Value::String(text) => Ok(SlotFill::Text(text.clone())),
        Value::Object(fields) => {
            if fields.get("clear") == Some(&Value::Bool(true)) {
                return Ok(SlotFill::Clear);
            }
            if let Some(text) = fields.get("text") {
                let text = text.as_str().ok_or_else(|| format!("overrides.slots.{slot}.text must be text."))?;
                return Ok(SlotFill::Text(text.to_string()));
            }
            if let Some(json) = fields.get("json") {
                return Ok(SlotFill::Json(json.clone()));
            }
            if let Some(path) = fields.get("path") {
                let path = path.as_str().ok_or_else(|| format!("overrides.slots.{slot}.path must be an absolute path."))?;
                let mime_type = fields
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("overrides.slots.{slot} needs mimeType, like \"image/png\", beside its path."))?;
                let bytes = read(Path::new(path))?;
                return Ok(SlotFill::Asset { mime_type: mime_type.to_string(), bytes });
            }
            Err(format!("overrides.slots.{slot} must be text, null, or an object with text, json, path or clear."))
        }
        _ => Ok(SlotFill::Json(value.clone())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn no_files(path: &Path) -> Result<Vec<u8>, String> {
        Err(format!("no file {}", path.display()))
    }

    #[test]
    fn overrides_read_as_a_remix() {
        let read = |path: &Path| -> Result<Vec<u8>, String> {
            assert_eq!(path, Path::new("/work/photo.png"));
            Ok(vec![1, 2, 3])
        };
        let remix = remix_from_json(
            &json!({
                "params": { "gain": 1.2 },
                "slots": { "headline": "Harbor", "photo": { "path": "/work/photo.png", "mimeType": "image/png" }, "old": null },
                "roles": { "ink": "#2a5cd8" },
                "scene": "dusk",
                "states": { "main": { "sky": "night" } },
                "seed": "press-7",
                "targets": ["web", "ios"],
            }),
            &read,
        )
        .unwrap();
        assert_eq!(remix.params["gain"], json!(1.2));
        assert_eq!(remix.slots["headline"], SlotFill::Text("Harbor".into()));
        assert_eq!(remix.slots["photo"], SlotFill::Asset { mime_type: "image/png".into(), bytes: vec![1, 2, 3] });
        assert_eq!(remix.slots["old"], SlotFill::Clear);
        assert_eq!(remix.roles["ink"], "#2a5cd8");
        assert_eq!((remix.scene.as_deref(), remix.seed.as_deref()), (Some("dusk"), Some("press-7")));
        assert_eq!(remix.states["main"]["sky"], "night");
        assert_eq!(remix.platforms.unwrap().len(), 2);
        assert_eq!(remix_from_json(&Value::Null, &no_files).unwrap(), Remix::default());
    }

    #[test]
    fn bad_overrides_say_what_is_wrong() {
        let error = remix_from_json(&json!({ "colour": 1 }), &no_files).unwrap_err();
        assert!(error.contains("No override \"colour\""), "{error}");
        assert!(remix_from_json(&json!([1]), &no_files).unwrap_err().contains("must be an object"));
        assert!(remix_from_json(&json!({ "targets": "web,tvos" }), &no_files).unwrap_err().contains("tvos"));
        let missing = remix_from_json(&json!({ "slots": { "photo": { "path": "/work/x.png" } } }), &no_files).unwrap_err();
        assert!(missing.contains("mimeType"), "{missing}");
        let unread = remix_from_json(&json!({ "slots": { "photo": { "path": "/x.png", "mimeType": "image/png" } } }), &no_files);
        assert!(unread.unwrap_err().contains("no file /x.png"));
    }

    #[test]
    fn garbage_is_not_a_bundle() {
        use crate::store::{AccessPolicy, MemoryStore, Roots};
        use std::path::PathBuf;
        use std::sync::Arc;
        let store = MemoryStore::new(Roots::new([PathBuf::from("/work")]), AccessPolicy::RootsOnly);
        let chunks = StoreChunks::new(Arc::new(store), "/work");
        assert!(ExportLoader::default().load(b"not a bundle", &chunks).is_err());
        assert!(ExportLoader::default().load(b"PK\x03\x04broken", &chunks).is_err());
        assert!(chunks.fetch("../escape", 1).is_err());
    }
}
