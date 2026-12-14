//! `dotwork export <in>... --target web --to <folder>`
//!
//! Compiles or loads one or more skins, modules, `.dotwork` bundles, or `dotwork/skin` `.pc`
//! files and exports a standalone static web player folder (`index.html`, `dotwork-player.js`,
//! and `<name>.dotwork`) atomically via `dotwork_compiler::export::web_player`.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use dotwork_compiler::code_bundler::{bundle_code_entry, BundleTarget};
use dotwork_compiler::export::{
    bundle_for_book, bundle_from_module_dir, bundle_from_skin_source_with_remix,
    compile as compile_bundle, typescript, web_player, write_atomic, Artwork, BuildOptions,
    Container, ExportError, PackedBundle, Remix, Runners, SlotFill,
};
use dotwork_runtime::schema::skin::SKIN_FILE;
use dotwork_runtime::schema::Platform;
use serde_json::{json, Value};

use crate::config::DotworkConfig;
use crate::{discover_spices, infer_mime, parse_kv, parse_scalar};

pub struct ExportArgs {
    pub inputs: Vec<PathBuf>,
    pub target: String,
    pub to: PathBuf,
    pub title: Option<String>,
    pub name: Option<String>,
    pub player_js: Option<PathBuf>,
    pub spices: Option<PathBuf>,
    pub container: Container,
    pub remix: Remix,
}

/// Sanitize an arbitrary document id or file stem into a valid `web_player` artwork stem:
/// letters, digits, `-`, `_`, `.`, not starting with `.`.
pub fn sanitize_artwork_stem(raw: &str) -> String {
    let mut out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    while out.starts_with('.') {
        out.remove(0);
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "artwork".to_string()
    } else {
        trimmed
    }
}

/// Load or compile any supported input (`.dotwork`, `skin.json`/dir, `module.json`/dir, or `.pc`
/// skin) into a `PackedBundle` targeting `platforms`.
pub fn load_or_compile_bundle(
    input_path: &Path,
    platforms: Vec<Platform>,
    spices_arg: Option<&Path>,
    remix: &Remix,
) -> Result<PackedBundle, String> {
    let is_skin_file =
        input_path.is_file() && input_path.file_name() == Some(OsStr::new(SKIN_FILE));
    let is_module_file =
        input_path.is_file() && input_path.file_name() == Some(OsStr::new("module.json"));
    let is_pc_file =
        input_path.is_file() && input_path.extension().and_then(OsStr::to_str) == Some("pc");

    let mut effective_remix = remix.clone();
    if effective_remix.platforms.is_none() {
        effective_remix.platforms = Some(platforms.clone());
    }

    if is_pc_file {
        let graph = paperclip::PcGraph::load_fs(input_path)
            .map_err(|e| format!("failed to load {}: {e}", input_path.display()))?;
        let target = graph
            .entry_doc()
            .map(|d| d.effective_target().to_string())
            .unwrap_or_else(|_| "html".to_string());
        let dir = input_path.parent().unwrap_or(Path::new("."));
        let options = BuildOptions { platforms, ..BuildOptions::default() };

        if target == "dotwork/brushwork" {
            let paintings = dotwork_paperclip::load_brushwork_paintings(
                dir.parent().filter(|p| p.join("assets").is_dir()).or(Some(dir)),
                None,
            );
            let lowered = if paintings.is_empty() {
                dotwork_paperclip::lower_book(&graph, None)
            } else {
                dotwork_paperclip::lower_book_with_paintings(&graph, None, &paintings)
            }
            .map_err(|e| {
                format!("failed to lower {} as dotwork/brushwork: {e}", input_path.display())
            })?;
            let stem = input_path
                .file_stem()
                .and_then(OsStr::to_str)
                .unwrap_or("brushwork");
            let packed = bundle_for_book(&lowered, &sanitize_artwork_stem(stem), &options)
                .map_err(|e| format!("brushwork bundle build failed: {e}"))?;
            return Ok(packed);
        }

        if target != "dotwork/skin" {
            return Err(format!(
                "{} targets \"{target}\", not a standalone .dotwork skin or brushwork book (use `--target react` for `target html`).",
                input_path.display()
            ));
        }

        let lowered = dotwork_paperclip::lower_skin(&graph, None)
            .map_err(|e| format!("failed to lower {} as dotwork/skin: {e}", input_path.display()))?;
        let (virtual_skin, remapped) = dotwork_paperclip::prepare_virtual_skin_entries(dir, &lowered);
        let skin_json = serde_json::to_vec(&virtual_skin)
            .map_err(|e| format!("serialize lowered skin: {e}"))?;
        let virtual_skin_path = dir.join(SKIN_FILE);
        let spices = discover_spices(dir, spices_arg);
        let read = |path: &Path| {
            if path == virtual_skin_path {
                Ok(skin_json.clone())
            } else {
                let target_path = remapped.get(path).map(PathBuf::as_path).unwrap_or(path);
                std::fs::read(target_path).map_err(|e| ExportError::Io {
                    path: target_path.to_path_buf(),
                    message: e.to_string(),
                })
            }
        };
        let (packed, _) = bundle_from_skin_source_with_remix(
            dir,
            &read,
            spices.as_deref(),
            &options,
            &effective_remix,
            Runners::new(),
        )
        .map_err(|e| format!("skin compile failed: {e}"))?;
        return Ok(packed);
    }

    if input_path.is_file() && !is_skin_file && !is_module_file {
        let base = PackedBundle::read_file(input_path)
            .map_err(|e| format!("read {}: {e}", input_path.display()))?;
        let has_remix = !effective_remix.params.is_empty()
            || !effective_remix.roles.is_empty()
            || !effective_remix.slots.is_empty()
            || effective_remix.scene.is_some()
            || effective_remix.seed.is_some();
        if has_remix {
            let (remixed, _) = compile_bundle(&base, &effective_remix, &Runners::new())
                .map_err(|e| format!("compile failed: {e}"))?;
            return Ok(remixed);
        }
        return Ok(base);
    }

    let dir = if input_path.is_dir() {
        input_path.to_path_buf()
    } else {
        input_path.parent().unwrap_or(Path::new(".")).to_path_buf()
    };
    let spices = discover_spices(&dir, spices_arg);
    let options = BuildOptions { platforms, ..BuildOptions::default() };

    if dir.join(SKIN_FILE).is_file() {
        let read = |path: &Path| {
            std::fs::read(path)
                .map_err(|e| ExportError::Io { path: path.to_path_buf(), message: e.to_string() })
        };
        let (packed, _) = bundle_from_skin_source_with_remix(
            &dir,
            &read,
            spices.as_deref(),
            &options,
            &effective_remix,
            Runners::new(),
        )
        .map_err(|e| format!("skin compile failed: {e}"))?;
        Ok(packed)
    } else if dir.join("module.json").is_file() {
        let (base, _) = bundle_from_module_dir(&dir, spices.as_deref(), &options, Runners::new())
            .map_err(|e| format!("module compile failed: {e}"))?;
        let has_remix = !effective_remix.params.is_empty()
            || !effective_remix.roles.is_empty()
            || !effective_remix.slots.is_empty()
            || effective_remix.scene.is_some()
            || effective_remix.seed.is_some();
        if has_remix {
            let (remixed, _) = compile_bundle(&base, &effective_remix, &Runners::new())
                .map_err(|e| format!("remix failed: {e}"))?;
            Ok(remixed)
        } else {
            Ok(base)
        }
    } else {
        Err(format!(
            "{} is neither a .dotwork bundle, a skin folder (skin.json), a module folder (module.json), nor a .pc file.",
            input_path.display()
        ))
    }
}

/// Locate the built `@dotwork/player` JS bundle (`--player`, `dotwork.toml`, or walking upward).
pub fn discover_player_js(explicit: Option<&Path>, start_dir: &Path) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
        return Err(format!("Player bundle not found at {}.", p.display()));
    }

    let cfg = DotworkConfig::load(start_dir);
    let configured = cfg.resolve_path(&cfg.export.player_js);
    if configured.is_file() {
        return Ok(configured);
    }

    let mut cur = Some(start_dir);
    while let Some(dir) = cur {
        for rel in [
            "libs/player/dist/dotwork-player.js",
            "libs/player/dist/dotwork-player-shader.js",
        ] {
            let candidate = dir.join(rel);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
        cur = dir.parent();
    }

    Err(format!(
        "Could not find built dotwork-player.js (checked {} and libs/player/dist/dotwork-player.js). \
         Build it with `pnpm --filter @dotwork/player build` or pass `--player <path/to/dotwork-player.js>`.",
        configured.display()
    ))
}

fn collect_html_mounted_files(node: &paperclip_html::HtmlNode, out: &mut Vec<(String, String)>) {
    match node {
        paperclip_html::HtmlNode::MountedTarget {
            source_file,
            component_name,
            ..
        } => {
            if !out.iter().any(|(f, c)| f == source_file && c == component_name) {
                out.push((source_file.clone(), component_name.clone()));
            }
        }
        paperclip_html::HtmlNode::Element { children, .. } => {
            for ch in children {
                collect_html_mounted_files(ch, out);
            }
        }
        paperclip_html::HtmlNode::SlotStart { .. }
        | paperclip_html::HtmlNode::SlotEnd { .. }
        | paperclip_html::HtmlNode::Text { .. } => {}
    }
}

fn execute_react_export(args: &ExportArgs) -> Result<Value, String> {
    if args.inputs.is_empty() {
        return Err("React export needs at least one `target html` `.pc` input.".to_string());
    }
    std::fs::create_dir_all(&args.to)
        .map_err(|e| format!("create output dir {}: {e}", args.to.display()))?;

    let mut written_files: Vec<String> = Vec::new();
    let mut compiled_bundles: Vec<String> = Vec::new();

    for input_path in &args.inputs {
        let graph = paperclip::PcGraph::load_fs(input_path)
            .map_err(|e| format!("failed to load {}: {e}", input_path.display()))?;
        let lowered = paperclip_html::lower_html_css(&graph)
            .map_err(|e| format!("failed to lower {}: {e}", input_path.display()))?;
        let mc = dotwork_paperclip::dotwork_mount_codegen_for_graph(&graph);

        let stem = sanitize_artwork_stem(
            args.name
                .as_deref()
                .filter(|_| args.inputs.len() == 1)
                .or_else(|| input_path.file_stem().and_then(OsStr::to_str))
                .unwrap_or("component"),
        );
        let css_name = format!("{stem}.css");
        let tsx_name = format!("{stem}.tsx");
        let tsx = paperclip_html::emit_react_tsx_with(&lowered, &format!("./{css_name}"), &mc);

        // Scope default `:root { ... }` token declarations with zero-specificity `:where(:root)`
        // so exported React components work standalone while never overriding a host app's `:root` theme.
        let scoped_css = if lowered.css.starts_with(":root {") {
            lowered.css.replacen(":root {", ":where(:root) {", 1)
        } else {
            lowered.css.replace("\n:root {", "\n:where(:root) {")
        };

        let css_path = args.to.join(&css_name);
        let tsx_path = args.to.join(&tsx_name);
        write_atomic(&css_path, scoped_css.as_bytes())
            .map_err(|e| format!("write {}: {e}", css_path.display()))?;
        write_atomic(&tsx_path, tsx.as_bytes())
            .map_err(|e| format!("write {}: {e}", tsx_path.display()))?;
        written_files.push(tsx_name);
        written_files.push(css_name);

        // Compile every cross-target child `.pc` mounted by this HTML file into a sibling `.dotwork` + `.d.ts`!
        let mut mounts = Vec::new();
        for comp in &lowered.components {
            collect_html_mounted_files(&comp.root, &mut mounts);
        }
        for (_, frame_node) in &lowered.frames {
            collect_html_mounted_files(frame_node, &mut mounts);
        }
        for (source_file, component_name) in mounts {
            let child_path = PathBuf::from(&source_file);
            if !child_path.is_file() {
                continue;
            }
            let child_stem = sanitize_artwork_stem(
                child_path
                    .file_stem()
                    .and_then(OsStr::to_str)
                    .unwrap_or(&component_name),
            );
            let bundle_file = format!("{child_stem}.dotwork");
            if compiled_bundles.contains(&bundle_file) {
                continue;
            }
            let child_target = graph
                .documents
                .get(&source_file)
                .map(|d| d.effective_target())
                .unwrap_or("");
            if !matches!(child_target, "dotwork/brushwork" | "dotwork/skin") {
                let child_graph = paperclip::PcGraph {
                    entry: source_file.clone(),
                    documents: graph.documents.clone(),
                    resolved_imports: graph.resolved_imports.clone(),
                    resolved_import_targets: graph.resolved_import_targets.clone(),
                    file_packages: graph.file_packages.clone(),
                    file_module_ids: graph.file_module_ids.clone(),
                };
                if let Some(bytes) = dotwork_paperclip::compile_portable_gpu_pc_bundle(
                    &child_graph,
                    child_target,
                    Some(&component_name),
                    input_path.parent(),
                    None,
                )? {
                    let out_bundle = args.to.join(&bundle_file);
                    write_atomic(&out_bundle, &bytes)
                        .map_err(|e| format!("write {}: {e}", out_bundle.display()))?;
                    compiled_bundles.push(bundle_file.clone());
                    written_files.push(bundle_file);
                }
                continue;
            }
            let packed = load_or_compile_bundle(
                &child_path,
                vec![Platform::Web],
                args.spices.as_deref(),
                &args.remix,
            )?;
            let out_bundle = args.to.join(&bundle_file);
            packed
                .write_file(&out_bundle, args.container)
                .map_err(|e| format!("write {}: {e}", out_bundle.display()))?;
            compiled_bundles.push(bundle_file.clone());
            written_files.push(bundle_file);

            if let Ok(dts) = typescript(&packed.bundle, &component_name) {
                let dts_name = format!("{child_stem}.dotwork.d.ts");
                let dts_path = args.to.join(&dts_name);
                let _ = write_atomic(&dts_path, dts.as_bytes());
                written_files.push(dts_name);
            }
        }
    }

    Ok(json!({
        "ok": true,
        "target": "react",
        "to": args.to.display().to_string(),
        "files": written_files,
        "bundles": compiled_bundles,
    }))
}

struct HtmlWebExportInput {
    pc_path: PathBuf,
    project_root: PathBuf,
    title_default: String,
    existing_paintings: serde_json::Map<String, Value>,
}

fn load_dotproj_paintings(project_root: &Path) -> serde_json::Map<String, Value> {
    let mut paintings = serde_json::Map::new();
    if let Ok(bytes) = std::fs::read(project_root.join("assets").join("book.json")) {
        if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
            if let Some(map) = val.get("paintings").and_then(Value::as_object) {
                for (k, v) in map {
                    paintings.insert(k.clone(), v.clone());
                }
            }
        }
    }
    let paintings_dir = project_root.join("assets").join("paintings");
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
    paintings
}

fn collect_code_dir_files(dir: &Path, prefix: &str, out: &mut BTreeMap<String, String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if p.is_dir() {
            collect_code_dir_files(&p, &rel, out);
        } else if matches!(
            p.extension().and_then(OsStr::to_str),
            Some("ts" | "tsx" | "js" | "mjs" | "jsx")
        ) {
            if let Ok(text) = std::fs::read_to_string(&p) {
                out.insert(rel, text);
            }
        }
    }
}

fn resolve_html_web_export_input(input_path: &Path) -> Option<HtmlWebExportInput> {
    if input_path.is_dir() && input_path.join("project.json").is_file() {
        let raw = std::fs::read_to_string(input_path.join("project.json")).ok()?;
        let val = serde_json::from_str::<Value>(&raw).ok()?;
        let entries = val.get("pcEntries").and_then(Value::as_array)?;
        let active = entries
            .iter()
            .find(|e| e.get("active").and_then(Value::as_bool) == Some(true))
            .or_else(|| entries.first())?;
        if active.get("target").and_then(Value::as_str) != Some("html") {
            return None;
        }
        let rel = active.get("path").and_then(Value::as_str)?;
        let pc_path = input_path.join("pc").join(rel.trim_start_matches("pc/"));
        if !pc_path.is_file() {
            return None;
        }
        let title_default = val
            .get("title")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Dotwork App")
            .to_string();
        let existing_paintings = load_dotproj_paintings(input_path);
        return Some(HtmlWebExportInput {
            pc_path,
            project_root: input_path.to_path_buf(),
            title_default,
            existing_paintings,
        });
    }

    if input_path.is_file() && input_path.extension().and_then(OsStr::to_str) == Some("pc") {
        let graph = paperclip::PcGraph::load_fs(input_path).ok()?;
        let target = graph.entry_doc().ok()?.effective_target().to_string();
        if target != "html" {
            return None;
        }
        let project_root = input_path.parent().unwrap_or(Path::new(".")).to_path_buf();
        let title_default = input_path
            .file_stem()
            .and_then(OsStr::to_str)
            .unwrap_or("Dotwork App")
            .to_string();
        return Some(HtmlWebExportInput {
            pc_path: input_path.to_path_buf(),
            project_root,
            title_default,
            existing_paintings: serde_json::Map::new(),
        });
    }

    None
}

fn escape_export_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn is_void_html_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "param" | "source" | "track" | "wbr"
    )
}

fn render_export_html_node(
    out: &mut String,
    node: &paperclip_html::HtmlNode,
    bundle_by_mount: &BTreeMap<(String, String), String>,
) {
    match node {
        paperclip_html::HtmlNode::Element {
            tag,
            class_name,
            attrs,
            children,
            source_id,
            virt_id,
            ..
        } => {
            let safe_tag = if tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !tag.is_empty() {
                tag.as_str()
            } else {
                "div"
            };
            out.push('<');
            out.push_str(safe_tag);
            if !class_name.is_empty() {
                out.push_str(&format!(" class=\"{}\"", escape_export_html(class_name)));
            }
            if !virt_id.is_empty() {
                out.push_str(&format!(" data-pc-virt-id=\"{}\"", escape_export_html(virt_id)));
            }
            if !source_id.is_empty() {
                out.push_str(&format!(" data-pc-source-id=\"{}\"", escape_export_html(source_id)));
            }
            for (k, v) in attrs {
                let lower = k.to_ascii_lowercase();
                if lower.starts_with("on") || lower == "srcdoc" {
                    continue;
                }
                out.push_str(&format!(" {k}=\"{}\"", escape_export_html(v)));
            }
            out.push('>');
            if !is_void_html_tag(safe_tag) {
                for ch in children {
                    render_export_html_node(out, ch, bundle_by_mount);
                }
                out.push_str(&format!("</{safe_tag}>"));
            }
        }
        paperclip_html::HtmlNode::Text { value, class_name, .. } => {
            if let Some(cls) = class_name.as_deref().filter(|s| !s.is_empty()) {
                out.push_str(&format!(
                    "<span class=\"{}\">{}</span>",
                    escape_export_html(cls),
                    escape_export_html(value)
                ));
            } else {
                out.push_str(&escape_export_html(value));
            }
        }
        paperclip_html::HtmlNode::SlotStart { name, .. } => {
            out.push_str(&format!("<!-- pc-slot:{} -->", escape_export_html(name)));
        }
        paperclip_html::HtmlNode::SlotEnd { .. } => {}
        paperclip_html::HtmlNode::MountedTarget {
            virt_id,
            source_id,
            target,
            component_name,
            source_file,
            class_name,
            params,
            ..
        } => {
            let bundle_src = bundle_by_mount
                .get(&(source_file.clone(), component_name.clone()))
                .cloned()
                .unwrap_or_default();
            out.push_str("<dotwork-canvas");
            if !class_name.is_empty() {
                out.push_str(&format!(" class=\"{}\"", escape_export_html(class_name)));
            }
            if !bundle_src.is_empty() {
                out.push_str(&format!(" src=\"./{}\"", escape_export_html(&bundle_src)));
            }
            out.push_str(&format!(
                " data-pc-mount=\"{}\" data-pc-target=\"{}\" data-pc-virt-id=\"{}\" data-pc-source-id=\"{}\"",
                escape_export_html(component_name),
                escape_export_html(target),
                escape_export_html(virt_id),
                escape_export_html(source_id),
            ));
            if let Some(scene) = params.get("scene").and_then(Value::as_str) {
                out.push_str(&format!(" scene=\"{}\"", escape_export_html(scene)));
            }
            if !params.is_empty() {
                if let Ok(params_json) = serde_json::to_string(params) {
                    out.push_str(&format!(" data-pc-params=\"{}\"", escape_export_html(&params_json)));
                }
            }
            out.push_str("></dotwork-canvas>");
        }
    }
}

fn execute_html_web_export(args: &ExportArgs, input: HtmlWebExportInput) -> Result<Value, String> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let player_path = discover_player_js(args.player_js.as_deref(), &cwd)?;
    let player_js = std::fs::read(&player_path)
        .map_err(|e| format!("failed to read {}: {e}", player_path.display()))?;

    let graph = paperclip::PcGraph::load_fs(&input.pc_path)
        .map_err(|e| format!("failed to load {}: {e}", input.pc_path.display()))?;
    let lowered = paperclip_html::lower_html_css(&graph)
        .map_err(|e| format!("failed to lower {}: {e}", input.pc_path.display()))?;

    std::fs::create_dir_all(&args.to)
        .map_err(|e| format!("create output dir {}: {e}", args.to.display()))?;

    let mut written_files: Vec<String> = Vec::new();
    let mut compiled_bundles: Vec<String> = Vec::new();
    let mut bundle_by_mount: BTreeMap<(String, String), String> = BTreeMap::new();

    // 1. Copy dotwork-player.js + sibling WASM binaries (`player_wasm_bg.wasm`, `brushwork_wasm_bg.wasm`)
    write_atomic(&args.to.join("dotwork-player.js"), &player_js)
        .map_err(|e| format!("write dotwork-player.js: {e}"))?;
    written_files.push("dotwork-player.js".to_string());
    if let Some(player_dir) = player_path.parent() {
        for wasm_file in ["player_wasm_bg.wasm", "brushwork_wasm_bg.wasm"] {
            let wasm_src = player_dir.join(wasm_file);
            if wasm_src.is_file() {
                let wasm_bytes = std::fs::read(&wasm_src)
                    .map_err(|e| format!("failed to read {}: {e}", wasm_src.display()))?;
                write_atomic(&args.to.join(wasm_file), &wasm_bytes)
                    .map_err(|e| format!("write {wasm_file}: {e}"))?;
                written_files.push(wasm_file.to_string());
            }
        }
    }

    // 2. Compile every mounted cross-target child (.pc) into a standalone `.dotwork` bundle
    let mut mounts = Vec::new();
    for comp in &lowered.components {
        collect_html_mounted_files(&comp.root, &mut mounts);
    }
    for (_, frame_node) in &lowered.frames {
        collect_html_mounted_files(frame_node, &mut mounts);
    }
    let build_opts = BuildOptions {
        platforms: vec![Platform::Web],
        ..BuildOptions::default()
    };
    for (source_file, component_name) in mounts {
        let child_path = PathBuf::from(&source_file);
        if !child_path.is_file() {
            continue;
        }
        let child_stem = sanitize_artwork_stem(
            child_path
                .file_stem()
                .and_then(OsStr::to_str)
                .unwrap_or(&component_name),
        );
        let bundle_file = format!("{child_stem}.dotwork");
        bundle_by_mount.insert((source_file.clone(), component_name.clone()), bundle_file.clone());
        if compiled_bundles.contains(&bundle_file) {
            continue;
        }
        let child_graph = paperclip::PcGraph::load_fs(&child_path)
            .map_err(|e| format!("failed to load mounted {}: {e}", child_path.display()))?;
        let child_target = child_graph
            .entry_doc()
            .map(|d| d.effective_target().to_string())
            .unwrap_or_default();
        let packed = if child_target == "dotwork/brushwork" {
            let lowered_book = dotwork_paperclip::lower_book_with_paintings(
                &child_graph,
                None,
                &input.existing_paintings,
            )
            .map_err(|e| format!("failed to lower mounted {}: {e}", child_path.display()))?;
            bundle_for_book(&lowered_book, &child_stem, &build_opts)
                .map_err(|e| format!("brushwork bundle build failed: {e}"))?
        } else {
            load_or_compile_bundle(
                &child_path,
                vec![Platform::Web],
                args.spices.as_deref(),
                &args.remix,
            )?
        };
        let bundle_container =
            if matches!(args.container, Container::Auto) && child_target == "dotwork/brushwork" {
                Container::Zip
            } else {
                args.container
            };
        packed
            .write_file(&args.to.join(&bundle_file), bundle_container)
            .map_err(|e| format!("write {bundle_file}: {e}"))?;
        compiled_bundles.push(bundle_file.clone());
        written_files.push(bundle_file);
    }

    // 3. Bundle all `script(target: "web")` backing modules via in-process `oxc`
    let mut code_files = BTreeMap::new();
    collect_code_dir_files(&input.project_root.join("code"), "", &mut code_files);
    if let Some(pc_dir) = input.pc_path.parent() {
        if pc_dir != input.project_root {
            collect_code_dir_files(&pc_dir.join("code"), "", &mut code_files);
        }
    }
    let mut exported_scripts: Vec<(String, String)> = Vec::new();
    for comp in &lowered.components {
        for script in &comp.scripts {
            if script.target != "web" {
                continue;
            }
            let clean = script
                .src
                .trim()
                .trim_start_matches("./")
                .trim_start_matches("code/");
            let bundled = bundle_code_entry(&code_files, clean, BundleTarget::WebEsm);
            if !bundled.ok {
                let msg = bundled
                    .diagnostics
                    .first()
                    .map(|d| d.message.as_str())
                    .unwrap_or("unknown bundling error");
                return Err(format!("failed to bundle web script \"{}\": {msg}", script.src));
            }
            let stem = sanitize_artwork_stem(
                Path::new(clean)
                    .file_stem()
                    .and_then(OsStr::to_str)
                    .unwrap_or("app-script"),
            );
            let out_rel = format!("code/{stem}.js");
            let out_path = args.to.join(&out_rel);
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("create code dir {}: {e}", parent.display()))?;
            }
            write_atomic(&out_path, bundled.js.as_bytes())
                .map_err(|e| format!("write {out_rel}: {e}"))?;
            written_files.push(out_rel.clone());
            exported_scripts.push((comp.name.clone(), out_rel));
        }
    }

    // 4. Write styles.css
    let css = format!(
        "html, body, #dw-app {{ margin: 0; padding: 0; width: 100%; height: 100%; }}\n\
         dotwork-canvas {{ display: block; width: 100%; height: 100%; }}\n\n{}",
        lowered.css
    );
    write_atomic(&args.to.join("styles.css"), css.as_bytes())
        .map_err(|e| format!("write styles.css: {e}"))?;
    written_files.push("styles.css".to_string());

    // 5. Render body HTML
    let mut body_html = String::new();
    if !lowered.frames.is_empty() {
        for (_, node) in &lowered.frames {
            render_export_html_node(&mut body_html, node, &bundle_by_mount);
        }
    } else if let Some(comp) = lowered.components.first() {
        render_export_html_node(&mut body_html, &comp.root, &bundle_by_mount);
    }

    // 6. Write app.js (zero inline JS in index.html!) connecting backing scripts to `<dotwork-canvas>`
    let mut app_js = String::from(
        "import './dotwork-player.js';\n\n\
         function dispatchMountControl(target, control) {\n\
           const mounts = Array.from(document.querySelectorAll('dotwork-canvas'));\n\
           const el = typeof target === 'string'\n\
             ? mounts.find((m) => target === '*' || m.getAttribute('data-pc-mount') === target || m.getAttribute('data-pc-virt-id') === target || m.id === target)\n\
             : target;\n\
           if (!el) return false;\n\
           switch (control?.kind) {\n\
             case 'scene': el.goToScene?.(control.id, control.request ?? null); return true;\n\
             case 'driver': el.setDriver?.(control.id, Number(control.value)); return true;\n\
             case 'param': el.setParam?.(control.id, control.value); return true;\n\
             case 'role': el.setRole?.(control.role, control.colour ?? control.color); return true;\n\
             case 'cue': el.fireCue?.(control.id); return true;\n\
             case 'playing': el.getPlayer?.()?.setCalm?.(!control.playing); return true;\n\
             case 'calm': el.getPlayer?.()?.setCalm?.(Boolean(control.calm)); return true;\n\
             default: return false;\n\
           }\n\
         }\n\n\
         // Apply declarative Paperclip mount param overrides (`data-pc-params`) once `<dotwork-canvas>` boots.\n\
         for (const el of document.querySelectorAll('dotwork-canvas[data-pc-params]')) {\n\
           let parsed = null;\n\
           try { parsed = JSON.parse(el.getAttribute('data-pc-params') || 'null'); } catch {}\n\
           if (!parsed || typeof parsed !== 'object') continue;\n\
           const applyParams = () => {\n\
             for (const [k, v] of Object.entries(parsed)) {\n\
               if (k === 'scene' && typeof v === 'string') el.goToScene?.(v);\n\
               else if (k === 'calm') el.getPlayer?.()?.setCalm?.(Boolean(v));\n\
               else el.setParam?.(k, v);\n\
             }\n\
           };\n\
           el.addEventListener('dotwork:ready', applyParams, { once: true });\n\
           applyParams();\n\
         }\n\n",
    );
    for (idx, (_, rel_js)) in exported_scripts.iter().enumerate() {
        app_js.push_str(&format!("import * as mod{idx} from './{rel_js}';\n"));
    }
    if !exported_scripts.is_empty() {
        app_js.push_str("\nconst rootEl = document.getElementById('dw-app') || document.body;\n");
        for idx in 0..exported_scripts.len() {
            app_js.push_str(&format!(
                "if (typeof mod{idx}.mount === 'function') {{\n\
                   const inst = mod{idx}.mount({{\n\
                     el: rootEl,\n\
                     renderMode: 'export',\n\
                     mountSlot: () => () => {{}},\n\
                     emit: () => {{}},\n\
                     setVariant: () => {{}},\n\
                     getSiblingRects: () => [],\n\
                     controlMount: dispatchMountControl,\n\
                   }}, {{}}, {{}});\n\
                   if (inst && typeof inst.update === 'function') inst.update({{}}, {{}}, 'export');\n\
                 }}\n"
            ));
        }
    }
    write_atomic(&args.to.join("app.js"), app_js.as_bytes())
        .map_err(|e| format!("write app.js: {e}"))?;
    written_files.push("app.js".to_string());

    // 7. Write index.html
    let title = args.title.clone().unwrap_or(input.title_default);
    let index_html = format!(
        "<!doctype html>\n\
         <html lang=\"en\">\n\
           <head>\n\
             <meta charset=\"utf-8\" />\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n\
             <title>{}</title>\n\
             <link rel=\"stylesheet\" href=\"./styles.css\" />\n\
           </head>\n\
           <body>\n\
             <div id=\"dw-app\">{}</div>\n\
             <script type=\"module\" src=\"./app.js\"></script>\n\
           </body>\n\
         </html>\n",
        escape_export_html(&title),
        body_html
    );
    write_atomic(&args.to.join("index.html"), index_html.as_bytes())
        .map_err(|e| format!("write index.html: {e}"))?;
    written_files.push("index.html".to_string());

    Ok(json!({
        "ok": true,
        "target": "web",
        "mode": "html-spa",
        "to": args.to.display().to_string(),
        "title": title,
        "files": written_files,
        "bundles": compiled_bundles,
        "scripts": exported_scripts.into_iter().map(|(_, p)| p).collect::<Vec<_>>(),
        "playerSource": player_path.display().to_string(),
    }))
}

fn execute_swiftui_export(args: &ExportArgs) -> Result<Value, String> {
    if args.inputs.is_empty() {
        return Err("SwiftUI / iOS export needs a `target swiftui` `.pc` file or `.dotproj` directory.".to_string());
    }
    let input = &args.inputs[0];
    let (pc_path, project_root) = if input.is_dir() && input.join("project.json").is_file() {
        let raw = std::fs::read_to_string(input.join("project.json"))
            .map_err(|e| format!("read project.json: {e}"))?;
        let val: Value =
            serde_json::from_str(&raw).map_err(|e| format!("parse project.json: {e}"))?;
        let entries = val
            .get("pcEntries")
            .and_then(Value::as_array)
            .ok_or_else(|| "project.json missing pcEntries".to_string())?;
        let active = entries
            .iter()
            .find(|e| e.get("active").and_then(Value::as_bool) == Some(true))
            .or_else(|| {
                entries
                    .iter()
                    .find(|e| e.get("target").and_then(Value::as_str) == Some("swiftui"))
            })
            .or_else(|| entries.first())
            .ok_or_else(|| "project.json has no pcEntries".to_string())?;
        let rel = active
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| "project.json entry missing path".to_string())?;
        (
            input.join("pc").join(rel.trim_start_matches("pc/")),
            input.to_path_buf(),
        )
    } else {
        let root = input
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        (input.to_path_buf(), root)
    };

    let graph = paperclip::PcGraph::load_fs(&pc_path)
        .map_err(|e| format!("failed to load {}: {e}", pc_path.display()))?;
    let registry = crate::load_project_schema_registry(&project_root);
    let sw_opts = paperclip_native::SwiftUiOptions {
        platform_bindings: paperclip_native::collect_platform_bindings(&registry, "swiftui"),
        ..Default::default()
    };
    let entry_str = pc_path.to_string_lossy().into_owned();
    let app = paperclip_native::compile_swiftui_app_with_options(&graph, &entry_str, &sw_opts)?;

    std::fs::create_dir_all(&args.to)
        .map_err(|e| format!("create output dir {}: {e}", args.to.display()))?;

    let mut written_files: Vec<String> = Vec::new();
    let mut compiled_bundles: Vec<String> = Vec::new();
    let mut baked_lotties: Vec<String> = Vec::new();

    let res_rel_dir = format!("Sources/{}/Resources", app.app_name);
    let res_abs_dir = args.to.join(&res_rel_dir);
    let project_paintings =
        dotwork_paperclip::load_brushwork_paintings(Some(&project_root), None);

    for (file, doc) in &graph.documents {
        if file == &graph.entry {
            continue;
        }
        let child_target = doc.effective_target();
        if matches!(child_target, "any" | "html" | "swiftui" | "compose") {
            continue;
        }
        let child_path = PathBuf::from(file);
        let stem = sanitize_artwork_stem(
            child_path
                .file_stem()
                .and_then(OsStr::to_str)
                .unwrap_or("asset"),
        );
        let child_graph = paperclip::PcGraph {
            entry: file.clone(),
            documents: graph.documents.clone(),
            resolved_imports: graph.resolved_imports.clone(),
            resolved_import_targets: graph.resolved_import_targets.clone(),
            file_packages: graph.file_packages.clone(),
            file_module_ids: graph.file_module_ids.clone(),
        };

        match child_target {
            "custom/lottie" => {
                std::fs::create_dir_all(&res_abs_dir)
                    .map_err(|e| format!("create resources dir {}: {e}", res_abs_dir.display()))?;
                let baked = dotwork_paperclip::bake_lottie_json(
                    &child_graph,
                    &dotwork_paperclip::LottieBakeOptions {
                        asset_stem: Some(&stem),
                        base_dir: Some(&project_root),
                        ..Default::default()
                    },
                )?;
                let rel_file = format!("{res_rel_dir}/{}", baked.filename);
                write_atomic(
                    &args.to.join(&rel_file),
                    (baked.json_string + "\n").as_bytes(),
                )
                .map_err(|e| format!("write {rel_file}: {e}"))?;
                baked_lotties.push(baked.filename);
                written_files.push(rel_file);
            }
            "dotwork/brushwork" => {
                let bundle_name = format!("{stem}.dotwork");
                if compiled_bundles.contains(&bundle_name) {
                    continue;
                }
                std::fs::create_dir_all(&res_abs_dir)
                    .map_err(|e| format!("create resources dir {}: {e}", res_abs_dir.display()))?;
                let lowered = if project_paintings.is_empty() {
                    dotwork_paperclip::lower_book(&child_graph, None)
                } else {
                    dotwork_paperclip::lower_book_with_paintings(
                        &child_graph,
                        None,
                        &project_paintings,
                    )
                }
                .map_err(|e| format!("failed to lower {file} as dotwork/brushwork: {e}"))?;
                let build_opts = BuildOptions {
                    platforms: vec![Platform::Ios],
                    ..BuildOptions::default()
                };
                let packed = bundle_for_book(&lowered, &stem, &build_opts)
                    .map_err(|e| format!("brushwork bundle build failed for {file}: {e}"))?;
                let rel_file = format!("{res_rel_dir}/{bundle_name}");
                let container = if matches!(args.container, Container::Auto) {
                    Container::Zip
                } else {
                    args.container
                };
                packed
                    .write_file(&args.to.join(&rel_file), container)
                    .map_err(|e| format!("write {rel_file}: {e}"))?;
                compiled_bundles.push(bundle_name);
                written_files.push(rel_file);
            }
            "dotwork/skin" => {
                let bundle_name = format!("{stem}.dotwork");
                if compiled_bundles.contains(&bundle_name) {
                    continue;
                }
                std::fs::create_dir_all(&res_abs_dir)
                    .map_err(|e| format!("create resources dir {}: {e}", res_abs_dir.display()))?;
                let packed = load_or_compile_bundle(
                    &child_path,
                    vec![Platform::Ios],
                    args.spices.as_deref(),
                    &args.remix,
                )?;
                let rel_file = format!("{res_rel_dir}/{bundle_name}");
                packed
                    .write_file(&args.to.join(&rel_file), args.container)
                    .map_err(|e| format!("write {rel_file}: {e}"))?;
                compiled_bundles.push(bundle_name);
                written_files.push(rel_file);
            }
            other => {
                let bundle_name = format!("{stem}.dotwork");
                if compiled_bundles.contains(&bundle_name) {
                    continue;
                }
                if let Some(bytes) = dotwork_paperclip::compile_portable_gpu_pc_bundle(
                    &child_graph,
                    other,
                    None,
                    Some(&project_root),
                    None,
                )? {
                    std::fs::create_dir_all(&res_abs_dir).map_err(|e| {
                        format!("create resources dir {}: {e}", res_abs_dir.display())
                    })?;
                    let rel_file = format!("{res_rel_dir}/{bundle_name}");
                    write_atomic(&args.to.join(&rel_file), &bytes)
                        .map_err(|e| format!("write {rel_file}: {e}"))?;
                    compiled_bundles.push(bundle_name);
                    written_files.push(rel_file);
                }
            }
        }
    }

    let has_resources = !compiled_bundles.is_empty() || !baked_lotties.is_empty();
    for f in app.files {
        let code = if has_resources && f.filename == "Package.swift" {
            f.code.replace(
                &format!("path: \"Sources/{}\"", app.app_name),
                &format!(
                    "path: \"Sources/{}\",\n            resources: [.process(\"Resources\")]",
                    app.app_name
                ),
            )
        } else {
            f.code
        };
        let out_path = args.to.join(&f.filename);
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create dir {}: {e}", parent.display()))?;
        }
        write_atomic(&out_path, code.as_bytes())
            .map_err(|e| format!("write {}: {e}", f.filename))?;
        written_files.push(f.filename);
    }

    Ok(json!({
        "ok": true,
        "target": "swiftui",
        "appName": app.app_name,
        "to": args.to.display().to_string(),
        "files": written_files,
        "bundles": compiled_bundles,
        "lotties": baked_lotties,
    }))
}

pub fn execute_export(args: &ExportArgs) -> Result<Value, String> {
    if args.target == "react" {
        return execute_react_export(args);
    }
    if matches!(args.target.as_str(), "swiftui" | "ios" | "macos") {
        return execute_swiftui_export(args);
    }
    if args.target != "web" {
        return Err(format!(
            "Unsupported export target \"{}\". Currently supported: web, react, swiftui, ios.",
            args.target
        ));
    }
    if args.inputs.is_empty() {
        return Err("Export needs at least one input (.dotwork, skin folder, module folder, .dotproj, or .pc).".to_string());
    }
    if args.inputs.len() == 1 {
        if let Some(html_input) = resolve_html_web_export_input(&args.inputs[0]) {
            return execute_html_web_export(args, html_input);
        }
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let player_path = discover_player_js(args.player_js.as_deref(), &cwd)?;
    let player_js = std::fs::read(&player_path)
        .map_err(|e| format!("failed to read {}: {e}", player_path.display()))?;

    let mut bundles: Vec<(String, PackedBundle)> = Vec::with_capacity(args.inputs.len());
    for (idx, input_path) in args.inputs.iter().enumerate() {
        let packed = load_or_compile_bundle(
            input_path,
            vec![Platform::Web],
            args.spices.as_deref(),
            &args.remix,
        )?;
        let raw_stem = if args.inputs.len() == 1 {
            args.name.clone()
        } else {
            None
        }
        .or_else(|| {
            let id = packed
                .bundle
                .skin
                .document
                .id
                .strip_prefix("doc-")
                .unwrap_or(&packed.bundle.skin.document.id);
            (!id.is_empty()).then(|| id.to_string())
        })
        .or_else(|| {
            input_path
                .file_stem()
                .and_then(OsStr::to_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| format!("artwork-{}", idx + 1));

        let mut stem = sanitize_artwork_stem(&raw_stem);
        let base_stem = stem.clone();
        let mut suffix = 2usize;
        while bundles.iter().any(|(existing, _)| existing == &stem) {
            stem = format!("{base_stem}-{suffix}");
            suffix += 1;
        }
        bundles.push((stem, packed));
    }

    let title = args.title.clone().unwrap_or_else(|| {
        bundles
            .first()
            .map(|(stem, _)| stem.clone())
            .unwrap_or_else(|| "Dotwork".to_string())
    });

    let artworks: Vec<Artwork<'_>> = bundles
        .iter()
        .map(|(stem, packed)| Artwork {
            name: stem.as_str(),
            bundle: packed,
            container: args.container,
        })
        .collect();

    let files = web_player(&args.to, &title, &player_js, &artworks)
        .map_err(|e| format!("web export failed: {e}"))?;

    Ok(json!({
        "ok": true,
        "target": "web",
        "to": args.to.display().to_string(),
        "title": title,
        "artworks": bundles.iter().map(|(s, p)| json!({
            "name": s,
            "file": format!("{s}.dotwork"),
            "skinHash": p.bundle.skin_hash,
        })).collect::<Vec<Value>>(),
        "files": files,
        "playerSource": player_path.display().to_string(),
    }))
}

pub fn run_export_cli(arguments: &[String]) -> u8 {
    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut target = "web".to_string();
    let mut to: Option<PathBuf> = None;
    let mut title: Option<String> = None;
    let mut name: Option<String> = None;
    let mut player_js: Option<PathBuf> = None;
    let mut spices: Option<PathBuf> = None;
    let mut container = Container::Auto;
    let mut remix = Remix::default();

    let mut i = 0;
    while i < arguments.len() {
        let arg = arguments[i].as_str();
        let next = |idx: &mut usize, flag: &str| -> Result<&str, u8> {
            *idx += 1;
            arguments.get(*idx).map(String::as_str).ok_or_else(|| {
                eprintln!("{flag} requires a value.");
                2
            })
        };
        match arg {
            "--target" | "-t" => match next(&mut i, arg) {
                Ok(v) => target = v.to_string(),
                Err(c) => return c,
            },
            "--to" | "--out" | "-o" => match next(&mut i, arg) {
                Ok(v) => to = Some(PathBuf::from(v)),
                Err(c) => return c,
            },
            "--title" => match next(&mut i, arg) {
                Ok(v) => title = Some(v.to_string()),
                Err(c) => return c,
            },
            "--name" => match next(&mut i, arg) {
                Ok(v) => name = Some(v.to_string()),
                Err(c) => return c,
            },
            "--player" => match next(&mut i, arg) {
                Ok(v) => player_js = Some(PathBuf::from(v)),
                Err(c) => return c,
            },
            "--spices" => match next(&mut i, arg) {
                Ok(v) => spices = Some(PathBuf::from(v)),
                Err(c) => return c,
            },
            "--scene" => match next(&mut i, arg) {
                Ok(v) => remix.scene = Some(v.to_string()),
                Err(c) => return c,
            },
            "--seed" => match next(&mut i, arg) {
                Ok(v) => remix.seed = Some(v.to_string()),
                Err(c) => return c,
            },
            "--container" => match next(&mut i, arg) {
                Ok("auto") => container = Container::Auto,
                Ok("json") => container = Container::Json,
                Ok("zip") => container = Container::Zip,
                Ok(other) => {
                    eprintln!("Unknown container \"{other}\". Use auto, json, or zip.");
                    return 2;
                }
                Err(c) => return c,
            },
            "--set" => {
                let raw = match next(&mut i, arg) {
                    Ok(v) => v,
                    Err(c) => return c,
                };
                match parse_kv(raw) {
                    Ok((k, v)) => {
                        remix.params.insert(k.to_string(), parse_scalar(v));
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        return 2;
                    }
                }
            }
            "--role" => {
                let raw = match next(&mut i, arg) {
                    Ok(v) => v,
                    Err(c) => return c,
                };
                match parse_kv(raw) {
                    Ok((k, v)) => {
                        remix.roles.insert(k.to_string(), v.to_string());
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        return 2;
                    }
                }
            }
            "--slot" => {
                let raw = match next(&mut i, arg) {
                    Ok(v) => v,
                    Err(c) => return c,
                };
                match parse_kv(raw) {
                    Ok((k, v)) => {
                        let p = Path::new(v);
                        let fill = if p.is_file() {
                            match std::fs::read(p) {
                                Ok(bytes) => SlotFill::Asset {
                                    mime_type: infer_mime(p).to_string(),
                                    bytes,
                                },
                                Err(e) => {
                                    eprintln!("read {}: {e}", p.display());
                                    return 1;
                                }
                            }
                        } else {
                            SlotFill::Text(v.to_string())
                        };
                        remix.slots.insert(k.to_string(), fill);
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        return 2;
                    }
                }
            }
            "-h" | "--help" => {
                println!(
                    "Usage: dotwork export <in>... --target web --to <folder> \
                     [--title <Title>] [--name <stem>] [--player <dotwork-player.js>] \
                     [--spices <dir>] [--container auto|json|zip] \
                     [--scene <id>] [--seed <seed>] [--set k=v] [--role r=#hex] [--slot k=v]"
                );
                return 0;
            }
            flag if flag.starts_with('-') => {
                eprintln!("Unknown flag \"{flag}\".");
                return 2;
            }
            positional => inputs.push(PathBuf::from(positional)),
        }
        i += 1;
    }

    let Some(to) = to else {
        eprintln!("Missing required --to <folder>.\nUsage: dotwork export <in> --target web --to <folder>");
        return 2;
    };
    if inputs.is_empty() {
        eprintln!("Usage: dotwork export <in> --target web --to <folder>");
        return 2;
    }

    let export_args = ExportArgs {
        inputs,
        target,
        to,
        title,
        name,
        player_js,
        spices,
        container,
        remix,
    };

    match execute_export(&export_args) {
        Ok(summary) => {
            println!("{}", serde_json::to_string_pretty(&summary).unwrap_or_default());
            0
        }
        Err(err) => {
            eprintln!("Export failed: {err}");
            1
        }
    }
}

#[cfg(test)]
mod html_web_export_tests {
    use super::*;

    #[test]
    fn html_spa_web_export_bundles_mounted_brushwork_and_web_scripts() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let app_pc = repo_root.join("examples/paperclip/scroll-stage/app.pc");
        let player_js = repo_root.join("libs/player/dist/dotwork-player.js");
        if !app_pc.is_file() || !player_js.is_file() {
            return;
        }
        let tmp = tempfile::tempdir().expect("tempdir");
        let args = ExportArgs {
            inputs: vec![app_pc],
            target: "web".to_string(),
            to: tmp.path().to_path_buf(),
            title: Some("Scroll Stage Export Test".to_string()),
            name: None,
            player_js: Some(player_js),
            spices: None,
            container: Container::Auto,
            remix: Remix::default(),
        };
        let summary = execute_export(&args).expect("html spa export succeeds");
        assert_eq!(summary["ok"], true);
        assert_eq!(summary["mode"], "html-spa");
        assert!(tmp.path().join("index.html").is_file());
        assert!(tmp.path().join("styles.css").is_file());
        assert!(tmp.path().join("app.js").is_file());
        assert!(tmp.path().join("dotwork-player.js").is_file());
        assert!(tmp.path().join("groove-bot.dotwork").is_file());
        assert!(tmp.path().join("code/scroll-stage.js").is_file());
        let html = std::fs::read_to_string(tmp.path().join("index.html")).unwrap();
        assert!(html.contains("<dotwork-canvas"));
        assert!(html.contains("src=\"./groove-bot.dotwork\""));
        assert!(html.contains("<script type=\"module\" src=\"./app.js\"></script>"));
    }

    #[test]
    fn swiftui_export_bundles_apple_dotwork_and_baked_procedural_lottie_json() {
        let lottie_schema =
            include_str!("../../../../examples/paperclip/engines/lottie/schema.json");
        let src_dir = tempfile::tempdir().expect("src tempdir");
        let out_dir = tempfile::tempdir().expect("out tempdir");

        std::fs::create_dir_all(src_dir.path().join("engines/lottie")).unwrap();
        std::fs::create_dir_all(src_dir.path().join("lottie")).unwrap();
        std::fs::create_dir_all(src_dir.path().join("brushwork")).unwrap();
        std::fs::write(
            src_dir.path().join("engines/lottie/schema.json"),
            lottie_schema,
        )
        .unwrap();
        std::fs::write(
            src_dir.path().join("tokens.pc"),
            "public token accent = #52ffd8\npublic token ground = #0b1020\n",
        )
        .unwrap();
        std::fs::write(
            src_dir.path().join("lottie/breathing-dot.pc"),
            r#"target custom/lottie
import "../tokens.pc" as theme

public component BreathingDot {
  render Lottie comp(src: "procedural", width: 128, height: 128, fps: 60, duration: 1.5) {
    Ellipse core(x: 64, y: 64, width: 44, height: 44, fill: var(theme.accent), motion: "pulse")
  }
}
"#,
        )
        .unwrap();
        std::fs::write(
            src_dir.path().join("brushwork/alien-orb.pc"),
            r#"target dotwork/brushwork
import "../tokens.pc" as theme

public component AlienOrb {
  render Book b(ground: var(theme.ground)) {
    Entity orb(shape: "sphere", color: var(theme.accent))
    Scene main {
      Hold orb(at: 0.5 0.5, size: 0.4)
    }
  }
}
"#,
        )
        .unwrap();
        let app_pc = src_dir.path().join("app.pc");
        std::fs::write(
            &app_pc,
            r##"target swiftui
import "./lottie/breathing-dot.pc" as spinner
import "./brushwork/alien-orb.pc" as orb

public component HomeScreen {
  render VStack {
    spinner.BreathingDot loader(speed: 1.2)
    orb.AlienOrb hero(accentRole: "#52ffd8")
  }
}
"##,
        )
        .unwrap();

        let args = ExportArgs {
            inputs: vec![app_pc],
            target: "swiftui".to_string(),
            to: out_dir.path().to_path_buf(),
            title: None,
            name: None,
            player_js: None,
            spices: None,
            container: Container::Auto,
            remix: Remix::default(),
        };
        let summary = execute_export(&args).expect("swiftui export succeeds");
        assert_eq!(summary["ok"], true);
        assert_eq!(summary["target"], "swiftui");
        let app_name = summary["appName"].as_str().unwrap();

        let pkg_swift = std::fs::read_to_string(out_dir.path().join("Package.swift")).unwrap();
        assert!(pkg_swift.contains("resources: [.process(\"Resources\")]"), "{pkg_swift}");

        let views_swift = std::fs::read_to_string(
            out_dir.path().join(format!("Sources/{app_name}/Views.swift")),
        )
        .unwrap();
        assert!(
            views_swift.contains("DotworkLottieView(name: \"breathing-dot\", speed: 1.2)"),
            "{views_swift}"
        );
        assert!(views_swift.contains("DotworkView(\"alien-orb\")"), "{views_swift}");

        let baked_lottie_path = out_dir
            .path()
            .join(format!("Sources/{app_name}/Resources/breathing-dot.json"));
        assert!(baked_lottie_path.is_file());
        let lottie_val: Value =
            serde_json::from_str(&std::fs::read_to_string(&baked_lottie_path).unwrap()).unwrap();
        assert_eq!(lottie_val["v"], "5.12.2");
        assert_eq!(lottie_val["layers"].as_array().unwrap().len(), 1);

        let bundle_path = out_dir
            .path()
            .join(format!("Sources/{app_name}/Resources/alien-orb.dotwork"));
        assert!(bundle_path.is_file());
    }

    #[test]
    fn swiftui_export_bundles_brushwork_paintings_and_portable_gpu_custom_engines() {
        let lottie_schema =
            include_str!("../../../../examples/paperclip/engines/lottie/schema.json");
        let wc_schema =
            include_str!("../../../../examples/paperclip/engines/watercolor-sim/schema.json");
        let wc_engine =
            include_str!("../../../../examples/paperclip/engines/watercolor-sim/engine.ts");
        let wc_wash =
            include_str!("../../../../examples/paperclip/engines/watercolor-sim/passes/wash.wgsl");
        let wc_present =
            include_str!("../../../../examples/paperclip/engines/watercolor-sim/passes/present.wgsl");

        let src_dir = tempfile::tempdir().expect("src tempdir");
        let out_dir = tempfile::tempdir().expect("out tempdir");

        std::fs::create_dir_all(src_dir.path().join("engines/lottie")).unwrap();
        std::fs::create_dir_all(src_dir.path().join("engines/watercolor-sim/passes")).unwrap();
        std::fs::create_dir_all(src_dir.path().join("assets/paintings")).unwrap();
        std::fs::create_dir_all(src_dir.path().join("lottie")).unwrap();
        std::fs::create_dir_all(src_dir.path().join("brushwork")).unwrap();
        std::fs::create_dir_all(src_dir.path().join("watercolor")).unwrap();

        std::fs::write(src_dir.path().join("engines/lottie/schema.json"), lottie_schema).unwrap();
        std::fs::write(
            src_dir.path().join("engines/watercolor-sim/schema.json"),
            wc_schema,
        )
        .unwrap();
        std::fs::write(
            src_dir.path().join("engines/watercolor-sim/engine.ts"),
            wc_engine,
        )
        .unwrap();
        std::fs::write(
            src_dir.path().join("engines/watercolor-sim/passes/wash.wgsl"),
            wc_wash,
        )
        .unwrap();
        std::fs::write(
            src_dir.path().join("engines/watercolor-sim/passes/present.wgsl"),
            wc_present,
        )
        .unwrap();
        std::fs::write(
            src_dir.path().join("assets/paintings/orb-dots.json"),
            r##"{"dots":[{"x":0.5,"y":0.5,"r":0.1,"c":"#52ffd8"}]}"##,
        )
        .unwrap();
        std::fs::write(
            src_dir.path().join("tokens.pc"),
            "public token accent = #52ffd8\npublic token ground = #0b1020\n",
        )
        .unwrap();
        std::fs::write(
            src_dir.path().join("lottie/pulse.pc"),
            r#"target custom/lottie
import "../tokens.pc" as theme
public component Pulse {
  render Lottie comp(src: "procedural", width: 64, height: 64, fps: 60, duration: 1.0) {
    Ellipse core(x: 32, y: 32, width: 24, height: 24, fill: var(theme.accent), motion: "pulse")
  }
}
"#,
        )
        .unwrap();
        std::fs::write(
            src_dir.path().join("brushwork/orb.pc"),
            r#"target dotwork/brushwork
import "../tokens.pc" as theme
public component Orb {
  render Book b(ground: var(theme.ground)) {
    Entity orb(shape: "sphere", color: var(theme.accent))
    Scene idle {
      Hold orb(at: 0.5 0.5, size: 0.4)
    }
  }
}
"#,
        )
        .unwrap();
        std::fs::write(
            src_dir.path().join("watercolor/lagoon.pc"),
            r##"target custom/watercolor
import "../tokens.pc" as theme
public component Lagoon {
  render Paper sheet(tint: "#f5f0e6", wetness: 0.72) {
    Wash bloom(color: var(theme.accent), x: 0.5, y: 0.5, radius: 0.25, opacity: 0.48)
  }
}
"##,
        )
        .unwrap();
        let app_pc = src_dir.path().join("app.pc");
        std::fs::write(
            &app_pc,
            r##"target swiftui
import "./tokens.pc" as theme
import "./lottie/pulse.pc" as lottie
import "./brushwork/orb.pc" as bw
import "./watercolor/lagoon.pc" as wc

public component ShowcaseScreen {
  render VStack {
    lottie.Pulse dot(playing: true)
    bw.Orb orb(accentRole: var(theme.accent), scene: "idle", playing: true, storyboard: 0.4)
    wc.Lagoon wash(accentRole: var(theme.accent), wetness: 0.8)
  }
}
"##,
        )
        .unwrap();

        let args = ExportArgs {
            inputs: vec![app_pc],
            target: "swiftui".to_string(),
            to: out_dir.path().to_path_buf(),
            title: None,
            name: None,
            player_js: None,
            spices: None,
            container: Container::Auto,
            remix: Remix::default(),
        };
        let summary = execute_export(&args).expect("all-engines swiftui export succeeds");
        assert_eq!(summary["ok"], true);
        let app_name = summary["appName"].as_str().unwrap();
        let res_dir = out_dir.path().join(format!("Sources/{app_name}/Resources"));
        assert!(res_dir.join("pulse.json").is_file());
        assert!(res_dir.join("orb.dotwork").is_file());
        assert!(res_dir.join("lagoon.dotwork").is_file());

        let lagoon_val: Value =
            serde_json::from_str(&std::fs::read_to_string(res_dir.join("lagoon.dotwork")).unwrap())
                .unwrap();
        assert_eq!(lagoon_val["runtimeClass"], "portable-gpu");
        assert_eq!(lagoon_val["portableGpu"]["scene"]["nodes"][0]["tag"], "Paper");
        assert!(lagoon_val["portableGpu"]["passes"][0]["metalMsl"]
            .as_str()
            .unwrap()
            .contains("vs_main"));

        // Verify Brushwork bundle hydrated `orb-dots` from `assets/paintings/orb-dots.json`!
        let packed_orb = PackedBundle::read_file(&res_dir.join("orb.dotwork"))
            .expect("read exported brushwork bundle");
        let orb_json = serde_json::to_string(&packed_orb.bundle).unwrap();
        assert!(
            orb_json.contains("orb-dots"),
            "Brushwork bundle must hydrate sampled paintings from assets/paintings/*.json"
        );
    }
}
