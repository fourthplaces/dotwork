//! `dotwork-compiler-ffi`: tiny stateless C ABI for macOS native consumers (`DotworkCompiler`).
//!
//! Never linked into iOS apps (`DotworkPlayer` links only `dotwork-player-ffi`).

#![deny(unsafe_code)]

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use dotwork_export::{
    bundle_from_module_dir, bundle_from_skin_source_with_remix, compile, kotlin, parse_platforms, swift, typescript,
    write_atomic, BuildOptions, Container, ExportError, PackedBundle, Remix, Runners, SlotFill,
};
use dotwork_schema::skin::{Skin, Validation, SKIN_FILE};
use dotwork_schema::{Platform, LOOK_FILE};
use serde_json::{json, Map, Value};

#[allow(unsafe_code)]
pub mod cabi;

/// Parse a CLI or JSON scalar value into `serde_json::Value`.
pub fn parse_override_value(raw: &str) -> Value {
    serde_json::from_str::<Value>(raw).unwrap_or_else(|_| Value::String(raw.to_string()))
}

fn infer_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(OsStr::to_str)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

fn parse_slot_fill(v: &Value) -> Result<SlotFill, String> {
    if v.is_null() {
        return Ok(SlotFill::Clear);
    }
    if let Some(s) = v.as_str() {
        if let Some(file) = s.strip_prefix('@') {
            let path = Path::new(file);
            let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
            return Ok(SlotFill::Asset { mime_type: infer_mime(path).to_string(), bytes });
        }
        return Ok(SlotFill::Text(s.to_string()));
    }
    if let Some(obj) = v.as_object() {
        if let Some(file) = obj.get("file").and_then(Value::as_str) {
            let path = Path::new(file);
            let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
            let mime = obj
                .get("mimeType")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| infer_mime(path).to_string());
            return Ok(SlotFill::Asset { mime_type: mime, bytes });
        }
        if let Some(text) = obj.get("text").and_then(Value::as_str) {
            return Ok(SlotFill::Text(text.to_string()));
        }
        if let Some(data) = obj.get("json") {
            return Ok(SlotFill::Json(data.clone()));
        }
    }
    Ok(SlotFill::Json(v.clone()))
}

fn parse_targets(req: &Map<String, Value>) -> Result<Option<Vec<Platform>>, String> {
    let Some(val) = req.get("targets") else {
        return Ok(None);
    };
    if val.is_null() {
        return Ok(None);
    }
    if let Some(s) = val.as_str() {
        return parse_platforms(s).map(Some).map_err(|e| e.to_string());
    }
    if let Some(arr) = val.as_array() {
        let joined: Vec<&str> = arr.iter().filter_map(Value::as_str).collect();
        if joined.is_empty() {
            return Ok(None);
        }
        return parse_platforms(&joined.join(",")).map(Some).map_err(|e| e.to_string());
    }
    Err("targets must be a comma-separated string or array of platform names.".to_string())
}

fn parse_container(req: &Map<String, Value>) -> Result<Container, String> {
    match req.get("container").and_then(Value::as_str) {
        None | Some("auto") => Ok(Container::Auto),
        Some("json") => Ok(Container::Json),
        Some("zip") => Ok(Container::Zip),
        Some(other) => Err(format!("Unknown container \"{other}\". Use auto, json, or zip.")),
    }
}

fn discover_spices(input_dir: &Path, explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    let mut cur = Some(input_dir);
    while let Some(dir) = cur {
        let candidate = dir.join("libs/spices");
        if candidate.is_dir() {
            return Some(candidate);
        }
        let sibling = dir.join("spices");
        if sibling.is_dir() {
            return Some(sibling);
        }
        cur = dir.parent();
    }
    None
}

fn derive_type_name(req: &Map<String, Value>, packed: &PackedBundle, input: &Path) -> String {
    if let Some(name) = req.get("name").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        return name.to_string();
    }
    if !packed.bundle.skin.document.id.is_empty() {
        return packed
            .bundle
            .skin
            .document
            .id
            .strip_prefix("doc-")
            .unwrap_or(&packed.bundle.skin.document.id)
            .to_string();
    }
    input
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or("Dotwork")
        .to_string()
}

/// Compile a skin folder, module folder, or remix an existing `.dotwork` file.
pub fn compile_request(req: &Value) -> Value {
    match try_compile_request(req) {
        Ok(val) => val,
        Err(msg) => json!({ "ok": false, "error": msg }),
    }
}

fn try_compile_request(req: &Value) -> Result<Value, String> {
    let obj = req
        .as_object()
        .ok_or_else(|| "Compile request must be a JSON object.".to_string())?;
    let input_str = obj
        .get("input")
        .and_then(Value::as_str)
        .ok_or_else(|| "Compile request requires \"input\" path.".to_string())?;
    let input_path = PathBuf::from(input_str);

    let platforms = parse_targets(obj)?;
    let container = parse_container(obj)?;

    let mut remix = Remix {
        platforms: platforms.clone(),
        scene: obj.get("scene").and_then(Value::as_str).map(str::to_string),
        seed: obj.get("seed").and_then(Value::as_str).map(str::to_string),
        ..Remix::default()
    };

    if let Some(params) = obj.get("set").or_else(|| obj.get("params")).and_then(Value::as_object) {
        for (k, v) in params {
            remix.params.insert(k.clone(), v.clone());
        }
    }
    if let Some(roles) = obj.get("roles").and_then(Value::as_object) {
        for (k, v) in roles {
            if let Some(hex) = v.as_str() {
                remix.roles.insert(k.clone(), hex.to_string());
            }
        }
    }
    if let Some(slots) = obj.get("slots").and_then(Value::as_object) {
        for (k, v) in slots {
            remix.slots.insert(k.clone(), parse_slot_fill(v)?);
        }
    }
    if let Some(states) = obj.get("states").and_then(Value::as_object) {
        for (node, layers) in states {
            if let Some(lmap) = layers.as_object() {
                let mut map = BTreeMap::new();
                for (layer, state) in lmap {
                    if let Some(st) = state.as_str() {
                        map.insert(layer.clone(), st.to_string());
                    }
                }
                remix.states.insert(node.clone(), map);
            }
        }
    }

    let explicit_spices = obj.get("spicesDir").and_then(Value::as_str).map(PathBuf::from);
    let is_skin_file = input_path.is_file() && input_path.file_name() == Some(OsStr::new(SKIN_FILE));
    let is_module_file = input_path.is_file() && input_path.file_name() == Some(OsStr::new("module.json"));

    let (packed, report) = if input_path.is_file() && !is_skin_file && !is_module_file {
        // Remix an existing .dotwork bundle!
        let base = PackedBundle::read_file(&input_path).map_err(|e| e.to_string())?;
        compile(&base, &remix, &Runners::new()).map_err(|e| e.to_string())?
    } else {
        let dir = if input_path.is_dir() {
            input_path.clone()
        } else {
            input_path.parent().unwrap_or(Path::new(".")).to_path_buf()
        };
        let spices = discover_spices(&dir, explicit_spices.as_deref());
        let build_platforms = platforms.unwrap_or_else(|| vec![Platform::Web, Platform::Ios, Platform::Android]);
        let options = BuildOptions {
            platforms: build_platforms,
            ..BuildOptions::default()
        };
        let has_skin = dir.join(SKIN_FILE).is_file();
        if has_skin {
            let read = |path: &Path| {
                std::fs::read(path).map_err(|e| ExportError::Io { path: path.to_path_buf(), message: e.to_string() })
            };
            bundle_from_skin_source_with_remix(&dir, &read, spices.as_deref(), &options, &remix, Runners::new())
                .map_err(|e| e.to_string())?
        } else {
            let (base, mut report) =
                bundle_from_module_dir(&dir, spices.as_deref(), &options, Runners::new()).map_err(|e| e.to_string())?;
            if !remix.params.is_empty()
                || !remix.roles.is_empty()
                || !remix.slots.is_empty()
                || remix.scene.is_some()
                || !remix.states.is_empty()
                || remix.seed.is_some()
            {
                let (remixed, r2) = compile(&base, &remix, &Runners::new()).map_err(|e| e.to_string())?;
                report.ran.extend(r2.ran);
                report.kept.extend(r2.kept);
                (remixed, report)
            } else {
                (base, report)
            }
        }
    };

    let out_path = obj.get("outPath").and_then(Value::as_str).map(PathBuf::from);
    let mut written_container = None;
    let mut written_bytes = None;
    if let Some(ref dst) = out_path {
        packed.write_file(dst, container).map_err(|e| e.to_string())?;
        let raw_bytes = std::fs::read(dst).map_err(|e| e.to_string())?;
        written_container = Some(if raw_bytes.starts_with(b"PK\x03\x04") { "zip" } else { "json" }.to_string());
        written_bytes = Some(raw_bytes.len());
    }

    let type_name = derive_type_name(obj, &packed, &input_path);
    let mut generated = Map::new();
    if let Some(ts_path) = obj.get("typesPath").and_then(Value::as_str) {
        let code = typescript(&packed.bundle, &type_name).map_err(|e| e.to_string())?;
        write_atomic(Path::new(ts_path), code.as_bytes()).map_err(|e| e.to_string())?;
        generated.insert("types".to_string(), json!(ts_path));
    }
    if let Some(swift_path) = obj.get("swiftPath").and_then(Value::as_str) {
        let code = swift(&packed.bundle, &type_name).map_err(|e| e.to_string())?;
        write_atomic(Path::new(swift_path), code.as_bytes()).map_err(|e| e.to_string())?;
        generated.insert("swift".to_string(), json!(swift_path));
    }
    if let Some(kt_path) = obj.get("kotlinPath").and_then(Value::as_str) {
        let pkg = obj.get("kotlinPackage").and_then(Value::as_str);
        let code = kotlin(&packed.bundle, &type_name, pkg).map_err(|e| e.to_string())?;
        write_atomic(Path::new(kt_path), code.as_bytes()).map_err(|e| e.to_string())?;
        generated.insert("kotlin".to_string(), json!(kt_path));
    }

    let include_bundle_json = obj
        .get("includeBundleJson")
        .and_then(Value::as_bool)
        .unwrap_or(out_path.is_none());

    let bundle_json = if include_bundle_json {
        let bytes = packed.to_bytes(Container::Json).map_err(|e| e.to_string())?;
        Some(String::from_utf8(bytes).map_err(|e| e.to_string())?)
    } else {
        None
    };

    Ok(json!({
        "ok": true,
        "outPath": out_path.as_ref().map(|p| p.display().to_string()),
        "container": written_container,
        "bytes": written_bytes,
        "skinHash": packed.bundle.skin_hash,
        "ran": report.ran,
        "kept": report.kept,
        "receipt": packed.bundle.receipt,
        "generated": generated,
        "bundleJson": bundle_json,
    }))
}

/// Validate a `skin.json`, skin folder, `.dotwork` bundle, or `look.json`.
pub fn check_path(path: &Path) -> Value {
    if path.is_file() && path.extension().and_then(OsStr::to_str) == Some("dotwork") {
        return match PackedBundle::read_file(path) {
            Ok(packed) => json!({
                "path": path.display().to_string(),
                "kind": "dotwork",
                "ok": true,
                "skinHash": packed.bundle.skin_hash,
                "problems": [],
                "warnings": [],
            }),
            Err(err) => json!({
                "path": path.display().to_string(),
                "kind": "dotwork",
                "ok": false,
                "problems": [err.to_string()],
                "warnings": [],
            }),
        };
    }

    let skin_file = if path.file_name() == Some(OsStr::new(SKIN_FILE)) {
        Some(path.to_path_buf())
    } else {
        let f = path.join(SKIN_FILE);
        f.is_file().then_some(f)
    };

    if let Some(file) = skin_file {
        let folder = file.parent().unwrap_or(Path::new("."));
        let mut fields = Map::new();
        fields.insert("folder".to_string(), Value::from(folder.to_string_lossy().into_owned()));
        let finish = |mut fields: Map<String, Value>, problems: Vec<String>, warnings: Vec<String>| {
            fields.insert("ok".to_string(), Value::Bool(problems.is_empty()));
            fields.insert("problems".to_string(), Value::from(problems));
            fields.insert("warnings".to_string(), Value::from(warnings));
            Value::Object(fields)
        };
        let raw = match std::fs::read(&file) {
            Err(_) => return finish(fields, vec![format!("No {SKIN_FILE} in {}", folder.display())], Vec::new()),
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(_) => return finish(fields, vec![format!("{SKIN_FILE}: The file isn't UTF-8 text.")], Vec::new()),
            },
        };
        let skin = match Skin::from_json(&raw) {
            Ok(skin) => skin,
            Err(error) => return finish(fields, vec![format!("{SKIN_FILE}: {error}")], Vec::new()),
        };
        fields.insert("name".to_string(), Value::from(skin.name.clone()));
        let Validation { mut problems, warnings } = skin.validate();
        if problems.is_empty() {
            if let Err(error) = skin.lower() {
                problems.push(format!("{SKIN_FILE}: {error}"));
            }
        }
        let mut result = finish(fields, problems, warnings);
        let look = file.with_file_name(LOOK_FILE);
        if look.is_file() {
            let look_res = dotwork_schema::look_check(&look);
            let ok = result["ok"] == true && look_res["ok"] == true;
            result["look"] = look_res;
            result["ok"] = Value::Bool(ok);
        }
        return result;
    }

    dotwork_schema::look_check(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> PathBuf {
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
    }

    #[test]
    fn compiles_currents_skin_in_memory_and_to_disk() {
        let currents = repo().join("libs/render-host/assets/modules/currents-wgsl");
        let res = compile_request(&json!({
            "input": currents.display().to_string(),
            "targets": ["web", "ios"],
            "includeBundleJson": true,
        }));
        assert_eq!(res["ok"], true, "{res}");
        assert!(res["bundleJson"].as_str().unwrap().contains("metal_msl"));
        assert!(res["bundleJson"].as_str().unwrap().contains("glsl_es300"));
    }

    #[test]
    fn checks_currents_skin_folder() {
        let currents = repo().join("libs/render-host/assets/modules/currents-wgsl");
        let res = check_path(&currents);
        assert_eq!(res["ok"], true, "{res}");
    }
}
