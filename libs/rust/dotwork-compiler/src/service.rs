//! `dotwork-compiler-ffi`: tiny stateless C ABI for macOS native consumers (`DotworkCompiler`).
//!
//! Never linked into iOS apps (`DotworkPlayer` links only `dotwork-player-ffi`).


use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::export::{
    bundle_from_module_dir, bundle_from_skin_source_with_remix, compile, kotlin, parse_platforms, swift, typescript,
    write_atomic, BuildOptions, Container, ExportError, PackedBundle, Remix, Runners, SlotFill,
};
use dotwork_runtime::schema::bundle::Skin as PackageSkin;
use dotwork_runtime::schema::module::{ParamSpec, PressKind};
use dotwork_runtime::schema::skin::{decode_skin, Skin, Stage, Validation, RECIPE_KEY, SKIN_FILE};
use dotwork_runtime::schema::{Platform, LOOK_FILE};
use serde_json::{json, Map, Value};


/// Parse a CLI or JSON scalar value into `serde_json::Value`.
pub fn parse_override_value(raw: &str) -> Value {
    serde_json::from_str::<Value>(raw).unwrap_or_else(|_| Value::String(raw.to_string()))
}

/// Filesystem wrapper around pure [`dotwork_runtime::schema::look_check_with`].
pub fn look_check(folder: &Path) -> Value {
    let absolute = if folder.is_absolute() {
        folder.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|dir| dir.join(folder))
            .unwrap_or_else(|_| folder.to_path_buf())
    };
    dotwork_runtime::schema::look_check_with(&absolute, &|p| std::fs::read(p).ok())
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
            let look_res = look_check(&look);
            let ok = result["ok"] == true && look_res["ok"] == true;
            result["look"] = look_res;
            result["ok"] = Value::Bool(ok);
        }
        return result;
    }

    look_check(path)
}

fn sweet_from_param(spec: &ParamSpec) -> Option<Vec<Value>> {
    let press = spec.press.as_ref()?;
    match press.policy {
        PressKind::SweetRange => match (press.min, press.max) {
            (Some(lo), Some(hi)) => Some(vec![json!(lo), json!(hi)]),
            _ => None,
        },
        PressKind::SweetPalette => press
            .colors
            .as_ref()
            .map(|c| c.iter().cloned().map(Value::String).collect()),
        PressKind::SweetOptions => press
            .options
            .as_ref()
            .map(|o| o.iter().cloned().map(Value::String).collect()),
        _ => None,
    }
}

fn build_inspect_payload(
    name: String,
    about: Option<String>,
    runtime_class: String,
    skin_hash: Option<String>,
    pkg: &PackageSkin,
    recipe: Option<&Skin>,
    config_roles: Option<&BTreeMap<String, String>>,
) -> Value {
    let doc = &pkg.document;
    let public = &doc.interface;

    let find_param = |node_id: &str, param_id: &str| -> Option<&ParamSpec> {
        let node = doc.nodes.iter().find(|n| n.id == node_id)?;
        let module = pkg.modules.get(&node.module)?;
        module.params.iter().find(|p| p.id == param_id)
    };

    let params: Vec<Value> = public
        .params
        .iter()
        .filter_map(|p| {
            let spec = find_param(&p.target.node, &p.target.param)?;
            Some(json!({
                "id": p.id,
                "label": p.label.as_deref().or(spec.label.as_deref()),
                "group": spec.group,
                "node": p.target.node,
                "param": p.target.param,
                "kind": spec.kind.as_str(),
                "default": spec.default,
                "min": spec.min,
                "max": spec.max,
                "step": spec.step,
                "sweet": sweet_from_param(spec),
                "options": spec.options,
                "hidden": spec.hidden,
            }))
        })
        .collect();

    let mut default_roles: BTreeMap<String, String> = BTreeMap::new();
    let roles: Vec<Value> = public
        .roles
        .iter()
        .map(|r| {
            if let Some(hex) = config_roles.and_then(|m| m.get(&r.role)) {
                default_roles.insert(r.role.clone(), hex.clone());
            } else if let Some(first) = r.targets.first() {
                if let Some(hex) = find_param(&first.node, &first.param).and_then(|s| s.default.as_str()) {
                    default_roles.insert(r.role.clone(), hex.to_string());
                }
            }
            json!({
                "role": r.role,
                "targets": r.targets.iter().map(|t| json!({ "node": t.node, "param": t.param })).collect::<Vec<_>>(),
            })
        })
        .collect();

    let normalize_slot_kind = |node_id: &str, port_id: &str, raw_kind: &str| -> String {
        if raw_kind != "surface" {
            return raw_kind.to_string();
        }
        if let Some(node) = doc.nodes.iter().find(|n| n.id == node_id) {
            if let Some(module) = pkg.modules.get(&node.module) {
                if let Some(input) = module.inputs.iter().flatten().find(|i| i.id == port_id) {
                    if let Some(k) = input.kind.as_deref() {
                        if matches!(k, "image" | "mask") {
                            return k.to_string();
                        }
                    }
                }
            }
        }
        if port_id == "mask" {
            "mask".to_string()
        } else {
            "image".to_string()
        }
    };

    let mut slots: Vec<Value> = public
        .slots
        .iter()
        .map(|s| {
            let kind = normalize_slot_kind(&s.target.node, &s.target.port, s.kind.as_str());
            json!({
                "id": s.id,
                "label": s.label,
                "kind": kind,
                "node": s.target.node,
                "port": s.target.port,
            })
        })
        .collect();
    for spec in &pkg.slots {
        if !public.slots.iter().any(|s| s.id == spec.id) {
            if let Some(target) = &spec.target {
                let kind = normalize_slot_kind(&target.node, &target.port, spec.kind.as_str());
                slots.push(json!({
                    "id": spec.id,
                    "label": spec.label,
                    "kind": kind,
                    "node": target.node,
                    "port": target.port,
                    "fallback": spec.fallback,
                }));
            }
        }
    }

    let cues: Vec<Value> = public
        .cues
        .iter()
        .map(|c| json!({ "id": c.id, "label": c.label }))
        .collect();
    let drivers: Vec<Value> = public
        .drivers
        .iter()
        .map(|d| json!({ "id": d.id, "label": d.label, "kind": d.kind }))
        .collect();
    let scenes: Vec<Value> = doc
        .scenes
        .iter()
        .map(|s| json!({ "id": s.id, "label": s.label }))
        .collect();

    let mut layers: Vec<Value> = Vec::new();
    if let Some(skin) = recipe {
        for layer in &skin.layers {
            let state_ids: Vec<&str> = skin
                .states
                .iter()
                .filter(|st| st.layer.as_deref() == Some(layer.id.as_str()) || (st.layer.is_none() && skin.layers.len() == 1))
                .map(|st| st.id.as_str())
                .collect();
            layers.push(json!({
                "id": layer.id,
                "label": layer.label,
                "states": state_ids,
                "initial": layer.initial,
            }));
        }
    }

    let passes: Vec<Value> = if let Some(skin) = recipe {
        skin.passes
            .iter()
            .filter(|p| matches!(p.stage.as_ref().unwrap_or(&Stage::Live), Stage::Live))
            .map(|p| {
                json!({
                    "id": p.id,
                    "kind": p.kind.as_str(),
                    "stage": p.stage.as_ref().unwrap_or(&Stage::Live).as_str(),
                    "output": p.output.as_ref().and_then(|o| o.id.as_deref()).unwrap_or("out"),
                })
            })
            .collect()
    } else {
        doc.nodes
            .iter()
            .map(|n| {
                json!({
                    "id": n.id,
                    "kind": "wgsl",
                    "stage": "live",
                    "output": "out",
                })
            })
            .collect()
    };

    json!({
        "ok": true,
        "name": name,
        "about": about,
        "runtimeClass": runtime_class,
        "skinHash": skin_hash,
        "defaultRoles": default_roles,
        "passes": passes,
        "interface": {
            "runtimeClass": runtime_class,
            "skinHash": skin_hash,
            "params": params,
            "roles": roles,
            "slots": slots,
            "scenes": scenes,
            "drivers": drivers,
            "cues": cues,
            "layers": if layers.is_empty() { Value::Null } else { Value::Array(layers) },
        }
    })
}

/// Fast, zero-compile metadata inspection for a `skin.json` folder, `module.json` folder,
/// or `.dotwork` bundle (JSON or ZIP). Never runs Naga or writes temporary files.
pub fn inspect_path(path: &Path) -> Value {
    match try_inspect_path(path) {
        Ok(val) => val,
        Err(msg) => json!({ "ok": false, "error": msg }),
    }
}

fn try_inspect_path(path: &Path) -> Result<Value, String> {
    if path.is_file() && path.extension().and_then(OsStr::to_str) == Some("dotwork") {
        let packed = PackedBundle::read_file(path).map_err(|e| e.to_string())?;
        let bundle = &packed.bundle;
        let recipe = bundle
            .skin
            .recipe
            .as_ref()
            .or_else(|| bundle.skin.unknown.get(RECIPE_KEY))
            .and_then(|v| Skin::from_value(v.clone()).ok());
        let name = recipe
            .as_ref()
            .map(|s| s.name.clone())
            .or_else(|| bundle.skin.modules.values().next().map(|m| m.name.clone()))
            .unwrap_or_else(|| {
                path.file_stem()
                    .and_then(OsStr::to_str)
                    .unwrap_or("Dotwork")
                    .to_string()
            });
        let about = recipe
            .as_ref()
            .and_then(|s| s.about.clone())
            .or_else(|| bundle.skin.modules.values().next().and_then(|m| m.description.clone()));
        return Ok(build_inspect_payload(
            name,
            about,
            bundle.runtime_class.as_str().to_string(),
            Some(bundle.skin_hash.clone()),
            &bundle.skin,
            recipe.as_ref(),
            Some(&bundle.config.roles),
        ));
    }

    let manifest_file = if path.is_dir() {
        let skin = path.join(SKIN_FILE);
        let module = path.join("module.json");
        if skin.is_file() {
            skin
        } else if module.is_file() {
            module
        } else {
            return Err(format!("No {SKIN_FILE} or module.json in {}", path.display()));
        }
    } else {
        path.to_path_buf()
    };

    let raw = std::fs::read_to_string(&manifest_file)
        .map_err(|e| format!("read {}: {e}", manifest_file.display()))?;
    let skin = decode_skin(&raw).map_err(|e| format!("{}: {e}", manifest_file.display()))?;
    let pkg = skin.lower().map_err(|e| format!("{}: {e}", manifest_file.display()))?;
    let runtime_class = skin.effective_runtime_class().as_str().to_string();
    Ok(build_inspect_payload(
        skin.name.clone(),
        skin.about.clone(),
        runtime_class,
        None,
        &pkg,
        Some(&skin),
        None,
    ))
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

    #[test]
    fn inspects_currents_and_omono_without_compiling() {
        let currents = repo().join("libs/render-host/assets/modules/currents-wgsl");
        let res = inspect_path(&currents);
        assert_eq!(res["ok"], true, "{res}");
        assert!(res["name"].as_str().unwrap().contains("Currents"));
        let params = res["interface"]["params"].as_array().unwrap();
        assert!(params.len() >= 20, "expected Currents params, got {}", params.len());
        assert!(!res["interface"]["roles"].as_array().unwrap().is_empty());
        assert!(!res["interface"]["scenes"].as_array().unwrap().is_empty());
        assert!(!res["interface"]["cues"].as_array().unwrap().is_empty());
        assert!(!res["passes"].as_array().unwrap().is_empty());
        assert!(res["defaultRoles"].as_object().unwrap().contains_key("ink"));

        let omono = repo().join("libs/render-host/assets/modules/omono-icon-wgsl");
        let omono_res = inspect_path(&omono);
        assert_eq!(omono_res["ok"], true, "{omono_res}");
        let slots = omono_res["interface"]["slots"].as_array().unwrap();
        assert!(slots.iter().any(|s| s["id"] == "source" && s["kind"] == "image"));
    }
}
