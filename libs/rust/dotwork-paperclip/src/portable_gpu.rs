//! Portable-GPU custom engine bundling & Brushwork painting hydration for Apple Metal / SwiftUI.
//!
//! Bridges any `runtime: "portable-gpu"` custom engine (`engines/<slug>/schema.json` +
//! `engine.ts` + `passes/*.wgsl`, such as `custom/watercolor` and `custom/marker`) and any
//! `dotwork/brushwork` sampled paintings (`assets/book.json`, `assets/paintings/*.json`) into
//! self-contained `.dotwork` bundles playable natively on iOS/macOS (`DotworkPlayer` + Metal).

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use dotwork_compiler::shader::{attach_portable_gpu_scene, compile_portable_gpu_engine_files};
use dotwork_runtime::schema::book::BookDocument;
use paperclip::engine::lower_generic_json;
use paperclip::PcGraph;
use serde_json::{Map, Value};

/// Loads sampled Brushwork dot-paintings from both on-disk `project_root` (`assets/book.json`
/// and `assets/paintings/*.json`) and optional in-memory workspace `extra_files`.
///
/// In-memory entries win over on-disk files so live Studio edits/uploads are immediately reflected.
pub fn load_brushwork_paintings(
    project_root: Option<&Path>,
    extra_files: Option<&BTreeMap<String, Vec<u8>>>,
) -> Map<String, Value> {
    let mut paintings = Map::new();

    if let Some(root) = project_root {
        if let Ok(bytes) = std::fs::read(root.join("assets").join("book.json")) {
            if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
                if let Some(map) = val.get("paintings").and_then(Value::as_object) {
                    for (k, v) in map {
                        paintings.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        let paintings_dir = root.join("assets").join("paintings");
        if let Ok(entries) = std::fs::read_dir(paintings_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(OsStr::to_str) != Some("json") {
                    continue;
                }
                if let Some(stem) = p.file_stem().and_then(OsStr::to_str) {
                    if let Ok(bytes) = std::fs::read(&p) {
                        if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
                            paintings.insert(stem.to_string(), val);
                        }
                    }
                }
            }
        }
    }

    if let Some(extra) = extra_files {
        for book_key in ["assets/book.json", "book.json"] {
            if let Some(bytes) = extra.get(book_key) {
                if let Ok(val) = serde_json::from_slice::<Value>(bytes) {
                    if let Some(map) = val.get("paintings").and_then(Value::as_object) {
                        for (k, v) in map {
                            paintings.insert(k.clone(), v.clone());
                        }
                    }
                }
            }
        }
        for (rel, bytes) in extra {
            let clean = rel.trim_start_matches('/').trim_start_matches("./");
            let painting_file = clean
                .strip_prefix("assets/paintings/")
                .or_else(|| clean.strip_prefix("paintings/"));
            if let Some(name) = painting_file {
                if let Some(stem) = name.strip_suffix(".json") {
                    if !stem.contains('/') && !stem.is_empty() {
                        if let Ok(val) = serde_json::from_slice::<Value>(bytes) {
                            paintings.insert(stem.to_string(), val);
                        }
                    }
                }
            }
        }
    }

    paintings
}

/// Merges any missing sampled paintings into `book.unknown["paintings"]`.
pub fn hydrate_book_paintings(book: &mut BookDocument, paintings: &Map<String, Value>) {
    if paintings.is_empty() {
        return;
    }
    let entry = book
        .unknown
        .entry("paintings".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if let Some(target_map) = entry.as_object_mut() {
        for (k, v) in paintings {
            target_map.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
}

fn schema_matches_portable_gpu_target(schema_raw: &str, target_id: &str) -> bool {
    let Ok(val) = serde_json::from_str::<Value>(schema_raw) else {
        return false;
    };
    let runtime = val.get("runtime").and_then(Value::as_str).unwrap_or("");
    if runtime != "portable-gpu" {
        return false;
    }
    let id_match = val.get("id").and_then(Value::as_str) == Some(target_id);
    let target_match = val.get("target").and_then(Value::as_str) == Some(target_id);
    id_match || target_match
}

fn read_engine_dir_files(engine_dir: &Path) -> BTreeMap<String, String> {
    fn collect_recursive(root: &Path, dir: &Path, files: &mut BTreeMap<String, String>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let Some(name) = p.file_name().and_then(OsStr::to_str) else {
                continue;
            };
            if name.starts_with('.') || matches!(name, "node_modules" | "dist" | "target") {
                continue;
            }
            if p.is_dir() {
                collect_recursive(root, &p, files);
            } else if p.is_file() {
                let ext = p.extension().and_then(OsStr::to_str).unwrap_or("");
                if matches!(ext, "ts" | "tsx" | "js" | "mjs" | "json" | "wgsl") {
                    if let (Ok(rel), Ok(content)) =
                        (p.strip_prefix(root), std::fs::read_to_string(&p))
                    {
                        files.insert(rel.to_string_lossy().replace('\\', "/"), content);
                    }
                }
            }
        }
    }
    let mut files = BTreeMap::new();
    collect_recursive(engine_dir, engine_dir, &mut files);
    files
}

fn find_portable_gpu_engine_in_dir(
    engines_parent: &Path,
    target_id: &str,
) -> Option<BTreeMap<String, String>> {
    // Direct engine folder match (e.g. `engines/watercolor-sim/schema.json` itself).
    let direct_schema = engines_parent.join("schema.json");
    if let Ok(schema_raw) = std::fs::read_to_string(&direct_schema) {
        if schema_matches_portable_gpu_target(&schema_raw, target_id) {
            return Some(read_engine_dir_files(engines_parent));
        }
    }
    let rd = std::fs::read_dir(engines_parent).ok()?;
    let mut subdirs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    subdirs.sort();
    for dir in subdirs {
        let schema_path = dir.join("schema.json");
        if let Ok(schema_raw) = std::fs::read_to_string(&schema_path) {
            if schema_matches_portable_gpu_target(&schema_raw, target_id) {
                return Some(read_engine_dir_files(&dir));
            }
        }
    }
    None
}

/// Discovers the `schema.json` + `engine.ts` + nested modules + `passes/*.wgsl` source files for
/// a custom `runtime: "portable-gpu"` engine matching `target_id`.
///
/// Checks in-memory `extra_files` (`engines/<slug>/*`) first, then walks upward from
/// `project_root` (up to 4 ancestor directories) checking the directory itself, `engines/*`, and
/// `examples/paperclip/engines/*`.
pub fn discover_portable_gpu_engine_files(
    target_id: &str,
    project_root: Option<&Path>,
    extra_files: Option<&BTreeMap<String, Vec<u8>>>,
) -> Option<BTreeMap<String, String>> {
    // 1. Check virtual/in-memory workspace `engines/<slug>/*` first.
    if let Some(extra) = extra_files {
        let mut by_slug: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for (raw_key, bytes) in extra {
            let clean = raw_key.trim_start_matches('/').trim_start_matches("./");
            let Some(rest) = clean.strip_prefix("engines/") else {
                continue;
            };
            let Some((slug, rel)) = rest.split_once('/') else {
                continue;
            };
            if slug.is_empty() || rel.is_empty() {
                continue;
            }
            if let Ok(text) = std::str::from_utf8(bytes) {
                by_slug
                    .entry(slug.to_string())
                    .or_default()
                    .insert(rel.to_string(), text.to_string());
            }
        }
        for files in by_slug.into_values() {
            if let Some(schema_raw) = files.get("schema.json") {
                if schema_matches_portable_gpu_target(schema_raw, target_id) {
                    return Some(files);
                }
            }
        }
    }

    // 2. Scan on-disk `project_root` (direct engine dir, `engines/*`, and ancestor `examples/paperclip/engines/*`).
    let mut cur = project_root;
    let mut depth = 0usize;
    while let Some(dir) = cur {
        let direct_schema = dir.join("schema.json");
        if let Ok(schema_raw) = std::fs::read_to_string(&direct_schema) {
            if schema_matches_portable_gpu_target(&schema_raw, target_id) {
                return Some(read_engine_dir_files(dir));
            }
        }
        for rel_parent in ["engines", "examples/paperclip/engines"] {
            let cand = dir.join(rel_parent);
            if cand.is_dir() {
                if let Some(files) = find_portable_gpu_engine_in_dir(&cand, target_id) {
                    return Some(files);
                }
            }
        }
        depth += 1;
        if depth > 4 {
            break;
        }
        cur = dir.parent();
    }

    None
}

/// Compiles a custom `portable-gpu` `.pc` graph into a self-contained `.dotwork` bundle JSON
/// (`runtimeClass: "portable-gpu"` + Naga Apple Metal MSL + bundled `engine.js` + embedded
/// lowered `.pc` scene `nodes` / `tokens` / `params`).
///
/// Returns `Ok(None)` if `target_id` is not a discovered `portable-gpu` engine.
pub fn compile_portable_gpu_pc_bundle(
    child_graph: &PcGraph,
    target_id: &str,
    component_name: Option<&str>,
    project_root: Option<&Path>,
    extra_files: Option<&BTreeMap<String, Vec<u8>>>,
) -> Result<Option<Vec<u8>>, String> {
    let Some(engine_files) =
        discover_portable_gpu_engine_files(target_id, project_root, extra_files)
    else {
        return Ok(None);
    };
    let mut bundle = compile_portable_gpu_engine_files(&engine_files).map_err(|diags| {
        diags
            .into_iter()
            .map(|d| format!("[{}] {}: {}", d.code, d.file, d.message))
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    let generic = lower_generic_json(child_graph)?;
    attach_portable_gpu_scene(&mut bundle, &generic.payload, component_name);
    let bytes = serde_json::to_vec(&bundle)
        .map_err(|e| format!("serialize portable-gpu bundle for {target_id}: {e}"))?;
    Ok(Some(bytes))
}
