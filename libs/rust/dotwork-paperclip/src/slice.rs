//! Pure, zero-I/O, target-agnostic Paperclip UI Slice Authoring Primitive (`Write` side of the
//! `dotwork-paperclip` Read · Write · Verify triad).
//!
//! - **Universal native input:** [`UiSliceSource::Pc`] works identically across EVERY Paperclip
//!   target (`html`, `swiftui`, `compose`, `dotwork/brushwork`, `dotwork/skin`, all `custom/*`
//!   engines, and mixed-media wrapper mounts).
//! - **Isolated optional foreign dialect:** [`UiSliceSource::Html`] lowers HTML+Tailwind via
//!   `paperclip_html::import` inside a single private adapter (zero `paperclip_html` types leak
//!   into this module's public signatures) while automatically wiring workspace `tokens.pc`,
//!   `styles.pc` mixins, and existing public components.
//! - **Zero LLM / zero NDJSON / zero async / zero I/O:** Reusable identically by `dotwork-cli`,
//!   `dotwork-server` (`sessions/ui_slices.rs`), external agents, and parallel fan-out.

use std::collections::BTreeMap;

use paperclip::ast::{CallArg, ComponentDecl, DocAnnotation, DocComment, Expr, ImportDecl};
use paperclip::{
    graft::merge_pc_documents, normalize_llm_pc_draft, parse_document, parse_document_streaming,
    serialize_document, Document, MutationOp,
};
use serde::{Deserialize, Serialize};

/// Declarative `.pc` file import (`import "<path>" as <alias>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiImportSpec {
    pub path: String,
    pub alias: String,
}

/// Pure, target-agnostic token / dark-theme / import foundation spec.
///
/// Shared token files default to `target any` so Web (`html`), Apple (`swiftui`), Android
/// (`compose`), `dotwork/brushwork`, and `dotwork/skin` can all import the same canonical file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiFoundationSpec {
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub theme_tokens: BTreeMap<String, String>,
    #[serde(default)]
    pub dark_overrides: BTreeMap<String, String>,
    #[serde(default)]
    pub imports: Vec<UiImportSpec>,
}

/// Input source for a single UI component slice.
///
/// - [`Self::Pc`] is the universal native representation supporting every target & custom engine.
/// - [`Self::Html`] is an optional foreign-syntax lens projected to strict `.pc` privately.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "dialect", content = "source", rename_all = "camelCase")]
pub enum UiSliceSource {
    Pc(String),
    Html(String),
}

/// Pure target-agnostic specification for compiling one component slice into a
/// [`MutationOp::UpsertComponentSource`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiSliceSpec {
    pub name: String,
    #[serde(default)]
    pub target: String,
    pub source: UiSliceSource,
    #[serde(default)]
    pub frame: Option<[f64; 4]>,
    #[serde(default)]
    pub implements: Option<String>,
    #[serde(default)]
    pub props: BTreeMap<String, String>,
    #[serde(default)]
    pub variants: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub imports: Vec<UiImportSpec>,
}

/// Compiled, verified component slice ready for atomic live or offline commit.
#[derive(Debug, Clone)]
pub struct CompiledUiSlice {
    pub name: String,
    pub op: MutationOp,
    pub warnings: Vec<String>,
    /// File-level imports discovered while compiling this slice (e.g. mounted sibling components
    /// or `styles.pc` mixins lowered from HTML dialect) so the caller can merge them cleanly.
    pub required_imports: Vec<UiImportSpec>,
}

pub fn sanitize_component_name(raw: &str, fallback_idx: usize) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap_next {
                out.push(ch.to_ascii_uppercase());
                cap_next = false;
            } else {
                out.push(ch);
            }
        } else {
            cap_next = true;
        }
    }
    if out.is_empty() || !out.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        format!("Slice{}", fallback_idx + 1)
    } else {
        out
    }
}

pub fn strip_code_fences(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        let after_lang = rest.find('\n').map(|i| &rest[i + 1..]).unwrap_or(rest);
        if let Some(end) = after_lang.rfind("```") {
            return after_lang[..end].trim().to_string();
        }
        return after_lang.trim().to_string();
    }
    trimmed.to_string()
}

/// Auto-detect whether a raw text snippet is native Paperclip (`.pc`) or optional HTML+Tailwind.
pub fn infer_slice_source(raw: &str, explicit_dialect: Option<&str>) -> UiSliceSource {
    let cleaned = strip_code_fences(raw);
    match explicit_dialect.map(|d| d.trim().to_ascii_lowercase()).as_deref() {
        Some("pc" | "paperclip") => UiSliceSource::Pc(cleaned),
        Some("html" | "tailwind" | "jsx") => UiSliceSource::Html(cleaned),
        _ => {
            if looks_like_pc(&cleaned) {
                UiSliceSource::Pc(cleaned)
            } else {
                UiSliceSource::Html(cleaned)
            }
        }
    }
}

fn looks_like_pc(src: &str) -> bool {
    let t = src.trim_start();
    t.starts_with("target ")
        || t.starts_with("public component ")
        || t.starts_with("component ")
        || t.starts_with("/**")
        || t.contains("\npublic component ")
        || t.contains("\ncomponent ")
}

/// Parse an optional `themeTokens` map from MCP tool arguments into a [`UiFoundationSpec`].
/// Shared by both `dotwork-cli` and `dotwork-server` so offline and live slice tools parse
/// foundation tokens identically.
pub fn parse_ui_foundation_tokens_json(
    args: &serde_json::Value,
    default_target: Option<&str>,
) -> Option<UiFoundationSpec> {
    let map = args.get("themeTokens").and_then(serde_json::Value::as_object)?;
    let mut theme_tokens = BTreeMap::new();
    for (k, v) in map {
        if let Some(s) = v.as_str() {
            theme_tokens.insert(k.clone(), s.to_string());
        }
    }
    if theme_tokens.is_empty() {
        return None;
    }
    Some(UiFoundationSpec {
        target: default_target.map(str::to_string),
        theme_tokens,
        dark_overrides: BTreeMap::new(),
        imports: Vec::new(),
    })
}

/// Parse one JSON item from `dotwork_apply_slices`'s `slices` array into a [`UiSliceSpec`].
/// Shared by both `dotwork-cli` and `dotwork-server` so slice metadata (`name`, `target`,
/// `source`/`format`, `frame`, `implements`) never diverges across modes.
pub fn parse_ui_slice_spec_json(
    item: &serde_json::Value,
    default_target: &str,
) -> Result<UiSliceSpec, String> {
    let name = item
        .get("name")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "Each slice requires `name`.".to_string())?
        .to_string();
    let source_raw = item
        .get("source")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("Slice \"{name}\" requires `source`."))?;
    let fmt = item.get("format").and_then(serde_json::Value::as_str);
    let target = item
        .get("target")
        .and_then(serde_json::Value::as_str)
        .unwrap_or(default_target)
        .to_string();
    let frame = item
        .get("frame")
        .and_then(serde_json::Value::as_array)
        .and_then(|a| {
            if a.len() == 4 {
                Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?, a[3].as_f64()?])
            } else {
                None
            }
        });
    Ok(UiSliceSpec {
        name,
        target,
        source: infer_slice_source(source_raw, fmt),
        frame,
        implements: item
            .get("implements")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
        props: BTreeMap::new(),
        variants: BTreeMap::new(),
        imports: Vec::new(),
    })
}

/// Non-destructively merge blueprint tokens & `dark` overrides into a shared token file.
///
/// - Defaults brand-new token files to **`target any`** (compatible with `html`, `swiftui`,
///   `compose`, `dotwork/brushwork`, `dotwork/skin`, and `custom/*`).
/// - Preserves the existing file's `target`, namespaces, and Designer token values on ties
///   (left = existing Designer doc, right = incoming foundation).
pub fn merge_ui_foundation(
    existing_src: Option<&str>,
    tokens_file: &str,
    foundation: &UiFoundationSpec,
) -> Result<Option<String>, String> {
    if foundation.theme_tokens.is_empty() && foundation.dark_overrides.is_empty() {
        return Ok(None);
    }

    let existing_doc = match existing_src {
        Some(src) => Some(parse_document(src, tokens_file).map_err(|e| e.to_string())?),
        None => None,
    };
    let target_kw = existing_doc
        .as_ref()
        .and_then(|d| d.target.as_deref())
        .or(foundation.target.as_deref())
        .unwrap_or("any");

    let mut incoming_src = format!("target {target_kw}\n\n");
    let mut emitted_any = false;
    for (name, val) in &foundation.theme_tokens {
        // Never flatten dotted namespaced keys (e.g. `palette.parchment` -> `paletteparchment`).
        let Some(safe) = sanitize_token_name(name) else {
            continue;
        };
        if !val.trim().is_empty() {
            incoming_src.push_str(&format!("public token {safe} = {}\n", val.trim()));
            emitted_any = true;
        }
    }
    let valid_dark: Vec<(String, &str)> = foundation
        .dark_overrides
        .iter()
        .filter_map(|(name, val)| {
            let safe = sanitize_token_name(name)?;
            if !val.trim().is_empty() {
                Some((safe, val.trim()))
            } else {
                None
            }
        })
        .collect();
    if !valid_dark.is_empty() {
        incoming_src.push_str("\npublic variant dark\ntoken variant dark {\n");
        for (safe, val) in valid_dark {
            incoming_src.push_str(&format!("  {safe}: {val}\n"));
            emitted_any = true;
        }
        incoming_src.push_str("}\n");
    }
    if !emitted_any {
        return Ok(None);
    }

    let incoming_doc = parse_document(&incoming_src, tokens_file)
        .map_err(|e| format!("Invalid foundation token syntax: {e}"))?;

    let merged_src = match existing_doc {
        Some(existing) => {
            let empty_base = Document {
                target: existing.target.clone(),
                ..Default::default()
            };
            let mres = merge_pc_documents(&empty_base, &existing, &incoming_doc);
            serialize_document(&mres.merged)
        }
        None => serialize_document(&incoming_doc),
    };

    if existing_src.is_some_and(|old| old == merged_src) {
        Ok(None)
    } else {
        Ok(Some(merged_src))
    }
}

fn sanitize_token_name(raw: &str) -> Option<String> {
    if raw.contains('.') {
        return None;
    }
    let mut out = String::new();
    let mut upper_next = false;
    for ch in raw.chars() {
        if ch == '-' || ch == ' ' {
            if !out.is_empty() {
                upper_next = true;
            }
        } else if ch.is_ascii_alphanumeric() || ch == '_' {
            if upper_next {
                out.push(ch.to_ascii_uppercase());
                upper_next = false;
            } else {
                out.push(ch);
            }
        }
    }
    if out.is_empty() || !out.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') {
        None
    } else {
        Some(out)
    }
}

fn normalize_local_import_path(raw: &str) -> String {
    let trimmed = raw.trim().replace('"', "");
    if trimmed.is_empty() {
        return trimmed;
    }
    if trimmed.ends_with(".pc")
        && !trimmed.starts_with("./")
        && !trimmed.starts_with("../")
        && !trimmed.starts_with('/')
        && !trimmed.starts_with('@')
    {
        format!("./{trimmed}")
    } else {
        trimmed
    }
}

/// Ensure `target_file` exists with the right `target <t>` header and non-destructively merge
/// any required cross-file/cross-target `import "<path>" as <alias>` declarations (e.g.
/// `import "./brushwork.pc" as ocean`, `import "../engines/liquid-glass/scene.pc" as fx`).
pub fn merge_doc_imports(
    existing_src: Option<&str>,
    target_file: &str,
    target_kw: &str,
    imports: &[UiImportSpec],
) -> Result<Option<String>, String> {
    let existing_doc = match existing_src {
        Some(src) => Some(parse_document(src, target_file).map_err(|e| e.to_string())?),
        None => None,
    };

    let norm_target = paperclip::semantic::normalize_path(target_file);
    let mut normalized_imports: Vec<(String, String)> = Vec::new();
    for imp in imports {
        let alias: String = imp
            .alias
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let path = normalize_local_import_path(&imp.path);
        if alias.is_empty() || path.is_empty() {
            continue;
        }
        let norm_imp = paperclip::semantic::normalize_path(&path);
        // Never allow self-imports (e.g. `web.pc` importing `./web.pc`)!
        if norm_imp == norm_target {
            continue;
        }
        // Deduplicate within the incoming batch by alias OR normalized path.
        if normalized_imports
            .iter()
            .any(|(a, p)| *a == alias || paperclip::semantic::normalize_path(p) == norm_imp)
        {
            continue;
        }
        normalized_imports.push((alias, path));
    }

    // If the file already exists and every valid import is already present (by alias or normalized
    // path), no-op!
    if let Some(ref doc) = existing_doc {
        let all_present = normalized_imports.iter().all(|(alias, path)| {
            let norm_imp = paperclip::semantic::normalize_path(path);
            doc.imports.iter().any(|existing| {
                existing.namespace == *alias
                    || paperclip::semantic::normalize_path(&existing.path) == norm_imp
            })
        });
        if all_present {
            return Ok(None);
        }
    }

    let eff_target = existing_doc
        .as_ref()
        .and_then(|d| d.target.as_deref())
        .unwrap_or(if target_kw.trim().is_empty() {
            "html"
        } else {
            target_kw.trim()
        });

    let mut incoming_src = format!("target {eff_target}\n");
    for (alias, path) in &normalized_imports {
        let already_in_existing = existing_doc.as_ref().is_some_and(|doc| {
            let norm_imp = paperclip::semantic::normalize_path(path);
            doc.imports.iter().any(|existing| {
                existing.namespace == *alias
                    || paperclip::semantic::normalize_path(&existing.path) == norm_imp
            })
        });
        if !already_in_existing {
            incoming_src.push_str(&format!("import \"{path}\" as {alias}\n"));
        }
    }
    let incoming_doc = parse_document(&incoming_src, target_file)
        .map_err(|e| format!("Invalid import header: {e}"))?;

    let merged_src = match existing_doc {
        Some(existing) => {
            let empty_base = Document {
                target: existing.target.clone(),
                ..Default::default()
            };
            let mres = merge_pc_documents(&empty_base, &existing, &incoming_doc);
            serialize_document(&mres.merged)
        }
        None => serialize_document(&incoming_doc),
    };

    Ok(Some(merged_src))
}

/// Compile one UI slice (native `.pc` OR isolated optional HTML+Tailwind dialect) into a verified
/// [`MutationOp::UpsertComponentSource`].
pub fn compile_ui_slice(
    spec: &UiSliceSpec,
    tokens_file: Option<&str>,
    target_file: &str,
    workspace_files: &BTreeMap<String, String>,
) -> Result<CompiledUiSlice, String> {
    let comp_name = sanitize_component_name(&spec.name, 0);
    let (pc_doc_src, warnings) = match &spec.source {
        UiSliceSource::Pc(raw) => {
            let cleaned = strip_code_fences(raw);
            let normalized = normalize_llm_pc_draft(&cleaned);
            (normalized.text, Vec::new())
        }
        UiSliceSource::Html(raw) => {
            project_html_dialect(spec, &comp_name, raw, tokens_file, target_file, workspace_files)
        }
    };

    let doc = parse_document(&pc_doc_src, target_file)
        .map_err(|e| format!("Slice `{comp_name}` failed to parse as valid .pc: {e}"))?;
    let mut comp = doc
        .components
        .iter()
        .find(|c| c.name == comp_name)
        .or_else(|| doc.components.first())
        .cloned()
        .ok_or_else(|| format!("Slice `{comp_name}` contained no `component` declaration."))?;

    comp.name = comp_name.clone();
    if let Some([x, y, w, h]) = spec.frame {
        stamp_frame_if_missing(&mut comp, x, y, w, h);
    }

    let required_imports: Vec<UiImportSpec> = doc
        .imports
        .iter()
        .filter(|imp| !imp.path.trim().is_empty() && !imp.namespace.trim().is_empty())
        .map(|imp| UiImportSpec {
            path: imp.path.clone(),
            alias: imp.namespace.clone(),
        })
        .collect();
    let single_src = serialize_single_component(&doc, &comp);
    Ok(CompiledUiSlice {
        name: comp_name.clone(),
        op: MutationOp::UpsertComponentSource {
            name: comp_name,
            source: single_src,
        },
        warnings,
        required_imports,
    })
}

/// Tolerant streaming variant of [`compile_ui_slice`] for live intra-slice canvas previews.
///
/// - `UiSliceSource::Pc`: uses `paperclip::parse_document_streaming` so partial `.pc` components
///   recover cleanly across every Dotwork target (`html`, `swiftui`, `compose`,
///   `dotwork/brushwork`, `dotwork/skin`, `custom/*`).
/// - `UiSliceSource::Html`: trims any incomplete trailing `<tag...` (before its closing `>`) and
///   reuses `project_html_dialect`, whose parser (`parse_html_nodes`) automatically unwinds open
///   elements at EOF — zero hand-rolled HTML tag closers!
///
/// Returns `Some(Document)` containing the single normalized partial `ComponentDecl` (plus any
/// slice imports) ready for per-slice overlay composition, or `None` when not enough tokens have
/// arrived yet to render a meaningful element.
pub fn compile_ui_slice_streaming(
    spec: &UiSliceSpec,
    tokens_file: Option<&str>,
    target_file: &str,
    workspace_files: &BTreeMap<String, String>,
) -> Option<Document> {
    let comp_name = sanitize_component_name(&spec.name, 0);
    let pc_doc_src = match &spec.source {
        UiSliceSource::Pc(raw) => {
            let cleaned = strip_code_fences(raw);
            if !cleaned.contains("render ") && !cleaned.contains("render\t") {
                return None;
            }
            normalize_llm_pc_draft(&cleaned).text
        }
        UiSliceSource::Html(raw) => {
            let cleaned = strip_code_fences(raw);
            let safe_html = trim_incomplete_trailing_tag(&cleaned);
            if !safe_html.contains('>') {
                return None;
            }
            let (pc_src, _) = project_html_dialect(
                spec,
                &comp_name,
                safe_html,
                tokens_file,
                target_file,
                workspace_files,
            );
            pc_src
        }
    };

    let (doc, _) = parse_document_streaming(&pc_doc_src, target_file).ok()?;
    let mut comp = doc
        .components
        .iter()
        .find(|c| c.name == comp_name)
        .or_else(|| doc.components.first())
        .cloned()?;
    comp.render.as_ref()?;

    comp.name = comp_name;
    if let Some([x, y, w, h]) = spec.frame {
        stamp_frame_if_missing(&mut comp, x, y, w, h);
    }

    let mut imports = doc.imports.clone();
    for imp in &spec.imports {
        let alias: String = imp
            .alias
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let path = imp.path.trim().replace('"', "");
        if !alias.is_empty()
            && !path.is_empty()
            && !imports.iter().any(|e| e.namespace == alias || e.path == path)
        {
            imports.push(ImportDecl {
                id: String::new(),
                path,
                namespace: alias,
                span: Default::default(),
            });
        }
    }

    Some(Document {
        target: doc.target.clone().or_else(|| {
            let t = spec.target.trim();
            if t.is_empty() { None } else { Some(t.to_string()) }
        }),
        imports,
        components: vec![comp],
        ..Default::default()
    })
}

fn trim_incomplete_trailing_tag(html: &str) -> &str {
    match (html.rfind('<'), html.rfind('>')) {
        (Some(lt), Some(gt)) if lt > gt => &html[..lt],
        (Some(lt), None) => &html[..lt],
        _ => html,
    }
}

fn stamp_frame_if_missing(comp: &mut ComponentDecl, x: f64, y: f64, w: f64, h: f64) {
    let has_frame = comp
        .doc
        .as_ref()
        .is_some_and(|d| d.annotation("frame").is_some());
    if has_frame {
        return;
    }
    let ann = DocAnnotation {
        name: "frame".to_string(),
        args: vec![
            CallArg { name: Some("x".into()), value: Expr::Number(x.round()) },
            CallArg { name: Some("y".into()), value: Expr::Number(y.round()) },
            CallArg { name: Some("width".into()), value: Expr::Number(w.max(120.0).round()) },
            CallArg { name: Some("height".into()), value: Expr::Number(h.max(80.0).round()) },
        ],
    };
    match comp.doc.as_mut() {
        Some(doc) => doc.annotations.push(ann),
        None => {
            comp.doc = Some(DocComment {
                text: String::new(),
                annotations: vec![ann],
            });
        }
    }
}

fn serialize_single_component(base_doc: &Document, comp: &ComponentDecl) -> String {
    let mut single = base_doc.clone();
    single.imports.clear();
    single.namespaces.clear();
    single.types.clear();
    single.tokens.clear();
    single.fonts.clear();
    single.variants.clear();
    single.token_variants.clear();
    single.styles.clear();
    single.triggers.clear();
    single.transitions.clear();
    single.frames.clear();
    single.lint_allows.clear();
    single.components = vec![comp.clone()];
    serialize_document(&single)
}

/// Strictly isolated optional foreign-input adapter (`HTML + Tailwind -> .pc`).
///
/// Zero `paperclip_html` types appear in `slice.rs`'s public API; if `paperclip_html::import`
/// moves to a dedicated `paperclip-import` crate in the future, ONLY this private function changes.
fn project_html_dialect(
    spec: &UiSliceSpec,
    comp_name: &str,
    raw_html: &str,
    tokens_file: Option<&str>,
    target_file: &str,
    workspace_files: &BTreeMap<String, String>,
) -> (String, Vec<String>) {
    use paperclip_html::import::{
        import_html_to_pc, ComponentImportEntry, ContractBinding, ImportOptions, ImportTarget,
        StyleMixinCatalog, TokenCatalog,
    };

    let target = match spec.target.trim().to_ascii_lowercase().as_str() {
        "swiftui" | "swift" | "ios" | "macos" => ImportTarget::SwiftUi,
        "compose" | "kotlin" | "android" => ImportTarget::Compose,
        _ => ImportTarget::Html,
    };

    let tokens = tokens_file
        .and_then(|tf| workspace_files.get(tf))
        .or_else(|| {
            workspace_files
                .iter()
                .find(|(k, _)| k.contains("token") || k.contains("theme"))
                .map(|(_, v)| v)
        })
        .map(|src| TokenCatalog::from_tokens_pc(src))
        .unwrap_or_default();

    // Load brownfield `styles.pc` mixins so slices automatically emit `style extends s.<mixin>`!
    let style_mixins = workspace_files
        .iter()
        .find(|(k, _)| k.ends_with("styles.pc") && k.as_str() != target_file)
        .map(|(k, src)| StyleMixinCatalog::from_styles_pc(src, "s", &format!("./{k}")))
        .unwrap_or_default();

    // Load existing public workspace components for cross-component composition.
    let mut components: BTreeMap<String, ComponentImportEntry> = BTreeMap::new();
    for (rel, src) in workspace_files {
        if let Ok(doc) = parse_document(src, rel) {
            let ns = rel
                .trim_end_matches(".pc")
                .rsplit('/')
                .next()
                .unwrap_or("ui")
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect::<String>();
            for c in &doc.components {
                if !c.is_public || c.name == comp_name || rel == target_file {
                    continue;
                }
                components.insert(
                    c.name.clone(),
                    ComponentImportEntry {
                        import_path: format!("./{rel}"),
                        namespace: ns.clone(),
                        component_name: c.name.clone(),
                    },
                );
            }
        }
    }

    let token_import = tokens_file
        .filter(|tf| *tf != target_file && workspace_files.contains_key(*tf))
        .map(|tf| format!("./{tf}"));

    let frame = spec.frame.map(|[x, y, w, h]| {
        (
            x.round() as i32,
            y.round() as i32,
            w.max(120.0).round() as u32,
            h.max(80.0).round() as u32,
        )
    });

    let contract = if !spec.props.is_empty() || !spec.variants.is_empty() {
        Some(ContractBinding {
            import_path: String::new(),
            namespace: String::new(),
            contract_name: spec.implements.clone().unwrap_or_default(),
            required_props: spec.props.clone(),
            variants: spec.variants.clone(),
        })
    } else {
        None
    };

    let opts = ImportOptions {
        target,
        component_name: Some(comp_name.to_string()),
        token_import,
        token_alias: "t".to_string(),
        tokens,
        components,
        style_mixins,
        contract,
        frame,
        strict_tokens: false,
        auto_a11y: true,
        // Single-component slices serialize without file-level local `style` declarations,
        // so keep shared workspace `style_mixins` (`styles.pc`) without emitting orphan local mixins.
        auto_dedupe: false,
        ..ImportOptions::default()
    };

    let cleaned = strip_code_fences(raw_html);
    let imported = import_html_to_pc(&cleaned, &opts);
    let warnings = imported
        .diagnostics
        .into_iter()
        .map(|d| d.message)
        .collect();
    (imported.pc_source, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthesize_live_ast_map;
    use paperclip::apply_mutation_with_inverse;

    #[test]
    fn foundation_defaults_to_target_any_and_preserves_designer_tokens_and_namespaces() {
        // Brand-new token file defaults to `target any` (multi-target compatible!)
        let mut f = UiFoundationSpec::default();
        f.theme_tokens.insert("accent".into(), "#b83724".into());
        f.dark_overrides.insert("accent".into(), "#e05a47".into());
        let created = merge_ui_foundation(None, "tokens.pc", &f)
            .unwrap()
            .expect("created");
        assert!(created.starts_with("target any"), "{created}");
        assert!(created.contains("public token accent = #b83724"), "{created}");
        assert!(created.contains("token variant dark"), "{created}");

        // Existing `boat-voyage/pc/theme.pc` (`target any` + `public namespace palette`) survives intact!
        let existing = "target any\n\npublic namespace palette {\n  token ink = #f6f1e6\n  token deep = #1d2230\n}\npublic token accent = #111111\n";
        let merged = merge_ui_foundation(Some(existing), "theme.pc", &f)
            .unwrap()
            .expect("merged");
        assert!(merged.starts_with("target any"), "{merged}");
        assert!(merged.contains("namespace palette"), "{merged}");
        assert!(merged.contains("token ink = #f6f1e6"), "{merged}");
        // Existing Designer token `#111111` wins tie over incoming `#b83724`!
        assert!(merged.contains("public token accent = #111111"), "{merged}");

        // Verify `LiveAstMap` sees namespaced `palette.ink`!
        let mut files = BTreeMap::new();
        files.insert("theme.pc".into(), merged);
        let map = synthesize_live_ast_map(&files);
        let all_tokens: Vec<&String> = map.tokens_by_role.values().flatten().collect();
        assert!(
            all_tokens.iter().any(|t| t.as_str() == "palette.ink"),
            "LiveAstMap must include namespaced tokens like `palette.ink`, got {all_tokens:?}"
        );
    }

    #[test]
    fn compiles_slices_across_all_dotwork_targets_and_mixed_media_wrappers() {
        let mut ws = BTreeMap::new();
        ws.insert(
            "tokens.pc".into(),
            "target any\npublic token surface = #f6f2ea\npublic token accent = #b83724\n".into(),
        );
        ws.insert(
            "styles.pc".into(),
            "target html\npublic style cardShell {\n  padding: 24px\n  borderRadius: 12px\n  background: #f6f2ea\n  display: flex\n  flexDirection: column\n}\n".into(),
        );

        // 1. HTML via optional HTML+Tailwind dialect (reusing workspace tokens!)
        let html_slice = compile_ui_slice(
            &UiSliceSpec {
                name: "MetricCard".into(),
                target: "html".into(),
                source: UiSliceSource::Html(
                    "<div class=\"flex flex-col p-6 rounded-xl bg-[#f6f2ea]\"><span>KPI</span></div>".into(),
                ),
                frame: Some([40.0, 40.0, 360.0, 180.0]),
                implements: None,
                props: BTreeMap::new(),
                variants: BTreeMap::new(),
                imports: vec![],
            },
            Some("tokens.pc"),
            "app.pc",
            &ws,
        )
        .expect("html slice");
        assert_eq!(html_slice.name, "MetricCard");

        // 2. Native SwiftUI mounting Brushwork (`ocean.TheBoatAndTheGull`) + import header merge!
        let ios_imports = merge_doc_imports(
            None,
            "ios.pc",
            "swiftui",
            &[
                UiImportSpec { path: "./theme.pc".into(), alias: "theme".into() },
                UiImportSpec { path: "./brushwork.pc".into(), alias: "ocean".into() },
            ],
        )
        .unwrap()
        .expect("ios seed");
        let mut ios_doc = parse_document(&ios_imports, "ios.pc").unwrap();
        let ios_slice = compile_ui_slice(
            &UiSliceSpec {
                name: "VoyageIOSApp".into(),
                target: "swiftui".into(),
                source: UiSliceSource::Pc(
                    "public component VoyageIOSApp {\n  render ZStack {\n    ocean.TheBoatAndTheGull shipStage()\n    Text heading { text \"Voyage\" }\n  }\n}\n".into(),
                ),
                frame: Some([40.0, 40.0, 393.0, 852.0]),
                implements: None,
                props: BTreeMap::new(),
                variants: BTreeMap::new(),
                imports: vec![],
            },
            None,
            "ios.pc",
            &ws,
        )
        .expect("swiftui native slice");
        assert!(apply_mutation_with_inverse(&mut ios_doc, &ios_slice.op).is_some());
        let ios_out = serialize_document(&ios_doc);
        assert!(ios_out.contains("import \"./brushwork.pc\" as ocean"), "{ios_out}");
        assert!(ios_out.contains("ocean.TheBoatAndTheGull shipStage"), "{ios_out}");
        assert!(ios_out.contains("@frame(x: 40, y: 40, width: 393, height: 852)"), "{ios_out}");

        // 3. `target dotwork/brushwork` preserving top-level `public namespace motion` transitions!
        let bw_base = "target dotwork/brushwork\n\npublic namespace motion {\n  public transition burst {\n    duration: 3.6\n    river: \"burst\"\n  }\n}\n";
        let mut bw_doc = parse_document(bw_base, "brushwork.pc").unwrap();
        let bw_slice = compile_ui_slice(
            &UiSliceSpec {
                name: "HarborStudy".into(),
                target: "dotwork/brushwork".into(),
                source: UiSliceSource::Pc(
                    "public component HarborStudy {\n  render Book {\n    Scene dusk { }\n  }\n}\n".into(),
                ),
                frame: None,
                implements: None,
                props: BTreeMap::new(),
                variants: BTreeMap::new(),
                imports: vec![],
            },
            None,
            "brushwork.pc",
            &ws,
        )
        .expect("brushwork slice");
        assert!(apply_mutation_with_inverse(&mut bw_doc, &bw_slice.op).is_some());
        let bw_out = serialize_document(&bw_doc);
        assert!(bw_out.contains("public namespace motion"), "{bw_out}");
        assert!(bw_out.contains("public component HarborStudy"), "{bw_out}");

        // 4. `target dotwork/skin` preserving namespaced params & ranges!
        let skin_slice = compile_ui_slice(
            &UiSliceSpec {
                name: "CurrentsMini".into(),
                target: "dotwork/skin".into(),
                source: UiSliceSource::Pc(
                    "public component CurrentsMini {\n  namespace camera {\n    prop tilt = 47 { range: 25..80, step: 0.5 }\n  }\n  render Skin(temporal: continuous) { }\n}\n".into(),
                ),
                frame: None,
                implements: None,
                props: BTreeMap::new(),
                variants: BTreeMap::new(),
                imports: vec![],
            },
            None,
            "skin.pc",
            &ws,
        )
        .expect("skin slice");
        assert_eq!(skin_slice.name, "CurrentsMini");

        // 5. Mixed-Media Custom Engine Wrapper Mount (`fx.LiquidSurface { button ... }`)!
        let mm_seed = merge_doc_imports(
            None,
            "liquid.pc",
            "html",
            &[UiImportSpec {
                path: "../engines/liquid-glass/scene.pc".into(),
                alias: "fx".into(),
            }],
        )
        .unwrap()
        .expect("mm seed");
        let mut mm_doc = parse_document(&mm_seed, "liquid.pc").unwrap();
        let mm_slice = compile_ui_slice(
            &UiSliceSpec {
                name: "LiquidButton".into(),
                target: "html".into(),
                source: UiSliceSource::Pc(
                    "public component LiquidButton {\n  prop label: string = \"Launch\"\n  render fx.LiquidSurface shell(viscosity: 0.45) {\n    button trigger(type: \"button\") { text label }\n  }\n}\n".into(),
                ),
                frame: Some([40.0, 40.0, 220.0, 64.0]),
                implements: None,
                props: BTreeMap::new(),
                variants: BTreeMap::new(),
                imports: vec![],
            },
            None,
            "liquid.pc",
            &ws,
        )
        .expect("mixed-media wrapper slice");
        assert!(apply_mutation_with_inverse(&mut mm_doc, &mm_slice.op).is_some());
        let mm_out = serialize_document(&mm_doc);
        assert!(mm_out.contains("import \"../engines/liquid-glass/scene.pc\" as fx"), "{mm_out}");
        assert!(mm_out.contains("fx.LiquidSurface shell"), "{mm_out}");
    }

    #[test]
    fn streaming_slice_compiler_recovers_partial_html_and_partial_pc_cleanly() {
        let mut ws = BTreeMap::new();
        ws.insert(
            "tokens.pc".to_string(),
            "target any\npublic token accent = #b83724\npublic token surface = #f6f2ea\n".into(),
        );

        // 1. Mid-stream HTML+Tailwind with unclosed outer tags AND half-written trailing `<span class="text-xs`
        let partial_html = UiSliceSpec {
            name: "MetricStrip".into(),
            target: "html".into(),
            source: UiSliceSource::Html(
                "<section class=\"flex flex-col gap-2 p-6 bg-[#f6f2ea]\"><h2 class=\"text-2xl text-[#b83724]\">$48.2K</h2><span class=\"text-xs".into(),
            ),
            frame: Some([40.0, 400.0, 420.0, 140.0]),
            implements: None,
            props: BTreeMap::new(),
            variants: BTreeMap::new(),
            imports: vec![],
        };
        let doc_html = compile_ui_slice_streaming(&partial_html, Some("tokens.pc"), "app.pc", &ws)
            .expect("partial HTML must compile cleanly via parse_html_nodes stack unwind");
        assert_eq!(doc_html.components.len(), 1);
        assert_eq!(doc_html.components[0].name, "MetricStrip");
        assert!(doc_html.components[0].render.is_some());
        let html_pc = serialize_document(&doc_html);
        assert!(html_pc.contains("$48.2K"), "{html_pc}");
        assert!(!html_pc.contains("span class"), "incomplete trailing tag must be trimmed: {html_pc}");

        // 2. Mid-stream native `.pc` (SwiftUI / custom engine) with unclosed braces & string
        let partial_pc = UiSliceSpec {
            name: "LiquidCard".into(),
            target: "swiftui".into(),
            source: UiSliceSource::Pc(
                "public component LiquidCard {\n  render VStack {\n    Text title { text \"Streaming live".into(),
            ),
            frame: Some([40.0, 40.0, 320.0, 180.0]),
            implements: None,
            props: BTreeMap::new(),
            variants: BTreeMap::new(),
            imports: vec![UiImportSpec {
                path: "./brushwork.pc".into(),
                alias: "ocean".into(),
            }],
        };
        let doc_pc = compile_ui_slice_streaming(&partial_pc, Some("tokens.pc"), "ios.pc", &ws)
            .expect("partial native .pc must recover cleanly via parse_document_streaming");
        assert_eq!(doc_pc.components.len(), 1);
        assert_eq!(doc_pc.components[0].name, "LiquidCard");
        assert!(doc_pc.imports.iter().any(|i| i.namespace == "ocean"));
    }

    #[test]
    fn foundation_and_imports_harden_against_real_llm_slips() {
        // 1. Dotted namespace keys are skipped (never flattened to `paletteparchment`);
        //    kebab-case keys convert cleanly to camelCase (`color-parchment` -> `colorParchment`).
        let mut f = UiFoundationSpec::default();
        f.theme_tokens.insert("palette.parchment".into(), "#f6f2ea".into());
        f.theme_tokens.insert("color-parchment".into(), "#f6f2ea".into());
        let created = merge_ui_foundation(None, "tokens.pc", &f)
            .unwrap()
            .expect("created");
        assert!(created.contains("public token colorParchment = #f6f2ea"), "{created}");
        assert!(!created.contains("paletteparchment"), "{created}");

        // 2. Self-imports (`web.pc` importing `web.pc`) and duplicate unprefixed imports
        //    (`tokens.pc` when `./tokens.pc` already exists) are rejected/deduplicated!
        let existing = "target html\nimport \"./tokens.pc\" as t\n";
        let noop = merge_doc_imports(
            Some(existing),
            "web.pc",
            "html",
            &[
                UiImportSpec { path: "tokens.pc".into(), alias: "tokens".into() },
                UiImportSpec { path: "web.pc".into(), alias: "web".into() },
            ],
        )
        .unwrap();
        assert!(noop.is_none(), "duplicate & self-imports must be a no-op: {noop:?}");

        // 3. Bare sibling `.pc` import gets normalized to `./other.pc`.
        let added = merge_doc_imports(
            Some(existing),
            "web.pc",
            "html",
            &[UiImportSpec { path: "brushwork.pc".into(), alias: "ocean".into() }],
        )
        .unwrap()
        .expect("added");
        assert!(added.contains("import \"./brushwork.pc\" as ocean"), "{added}");
    }
}
