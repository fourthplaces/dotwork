//! In-process Rust TypeScript/TSX/JS bundler powered by `oxc` (zero Node.js / esbuild subprocess).
//!
//! Compiles `.dotproj/code/*`, `.dotproj/engines/*`, portable `behavior.js`, and `portable-gpu`
//! engine scripts into either:
//! - [`BundleTarget::WebEsm`]: Browser ESM module with inline sourcemap and `@dotwork/engine-kit`
//!   virtual runtime resolution (`globalThis.__dotworkEngineKit`).
//! - [`BundleTarget::PortableBehavior`]: Zero-DOM ES2020 IIFE (`var __dotworkBehavior = ...`)
//!   suitable for both Web Workers and Apple `JavaScriptCore` (`JSContext`).
//! - [`BundleTarget::PortableGpuEngine`]: Zero-DOM ES2020 IIFE (`var __dotworkGpuEngine = ...`)
//!   suitable for both WebGPU/WebGL2 hosts and Apple `JavaScriptCore` driving Metal.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use base64::Engine as _;
use sha2::{Digest, Sha256};
use oxc::allocator::Allocator;
use oxc::ast::ast::{
    Declaration, ExportDefaultDeclarationKind, ImportDeclarationSpecifier, ModuleExportName,
    Statement,
};
use oxc::codegen::{Codegen, CodegenOptions};
use oxc::parser::Parser;
use oxc::semantic::SemanticBuilder;
use oxc::span::{GetSpan, SourceType};
use oxc::transformer::{JsxOptions, JsxRuntime, TransformOptions, Transformer};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BundleTarget {
    /// Browser ESM module (`export default ...` + named exports) for `@dotwork/code-runtime`.
    WebEsm,
    /// Portable zero-DOM ES2020 IIFE (`var __dotworkBehavior = ...`) for Web Workers & Apple JSC.
    PortableBehavior,
    /// Portable zero-DOM ES2020 IIFE (`var __dotworkGpuEngine = ...`) for Metal/WebGPU/WebGL2.
    PortableGpuEngine,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeDiagnostic {
    pub severity: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleOutput {
    pub ok: bool,
    pub js: String,
    pub bundler: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<CodeDiagnostic>,
}

/// Sanitize a relative path under `code/` or `engines/` against path traversal.
pub fn normalize_code_path(raw: &str) -> Result<String, String> {
    let mut trimmed = raw.trim();
    loop {
        let next = trimmed.trim_start_matches('/').trim_start_matches("./");
        let next = next.strip_prefix("code/").unwrap_or(next);
        if next == trimmed {
            break;
        }
        trimmed = next;
    }
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.contains('\\')
        || Path::new(trimmed)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(format!("invalid code path \"{raw}\""));
    }
    Ok(trimmed.to_string())
}

fn is_virtual_engine_kit_specifier(spec: &str) -> bool {
    matches!(
        spec,
        "@dotwork/engine-kit" | "@dotwork/code-runtime" | "@dotwork/stage-protocol"
    ) || spec.ends_with("/libs/stage-protocol/src/index.ts")
        || spec.ends_with("/libs/code-runtime/src/index.ts")
}

fn offset_to_line_col(src: &str, byte_offset: usize) -> (u32, u32) {
    let clamped = byte_offset.min(src.len());
    let mut line = 1u32;
    let mut col = 1u32;
    for b in src.as_bytes().iter().take(clamped) {
        if *b == b'\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn oxc_errors_to_diagnostics(
    file: &str,
    src: &str,
    errors: &[oxc::diagnostics::OxcDiagnostic],
) -> Vec<CodeDiagnostic> {
    errors
        .iter()
        .map(|err| {
            let (line, column) = err
                .labels
                .as_ref()
                .and_then(|labels| labels.first())
                .map(|lbl| {
                    let (l, c) = offset_to_line_col(src, lbl.offset());
                    (Some(l), Some(c))
                })
                .unwrap_or((None, None));
            CodeDiagnostic {
                severity: "error".to_string(),
                message: err.message.to_string(),
                file: Some(file.to_string()),
                line,
                column,
            }
        })
        .collect()
}

fn normalize_rel_join(from_file: &str, spec: &str) -> Option<String> {
    let base_dir = Path::new(from_file).parent().unwrap_or_else(|| Path::new(""));
    let joined = base_dir.join(spec);
    let mut parts: Vec<String> = Vec::new();
    for comp in joined.components() {
        match comp {
            Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn resolve_local_module(
    code_files: &BTreeMap<String, String>,
    from_file: &str,
    spec: &str,
) -> Option<String> {
    let base = normalize_rel_join(from_file, spec)?;
    if code_files.contains_key(&base) {
        return Some(base);
    }
    for ext in [".ts", ".tsx", ".js", ".mjs", ".json"] {
        let cand = format!("{base}{ext}");
        if code_files.contains_key(&cand) {
            return Some(cand);
        }
    }
    for idx in ["index.ts", "index.tsx", "index.js", "index.mjs"] {
        let cand = format!("{base}/{idx}");
        if code_files.contains_key(&cand) {
            return Some(cand);
        }
    }
    None
}

struct CompiledModule {
    id: String,
    factory_body: String,
    exported_names: Vec<String>,
    has_default_export: bool,
    sourcemap_json: Option<String>,
}

fn module_export_name_str(name: &ModuleExportName<'_>) -> String {
    match name {
        ModuleExportName::IdentifierName(id) => id.name.to_string(),
        ModuleExportName::IdentifierReference(id) => id.name.to_string(),
        ModuleExportName::StringLiteral(s) => s.value.to_string(),
    }
}

fn transpile_single_file(
    rel_path: &str,
    src: &str,
) -> Result<(String, Option<String>), Vec<CodeDiagnostic>> {
    if rel_path.ends_with(".json") {
        let parsed: serde_json::Value = serde_json::from_str(src).map_err(|e| {
            vec![CodeDiagnostic {
                severity: "error".to_string(),
                message: format!("invalid JSON in {rel_path}: {e}"),
                file: Some(rel_path.to_string()),
                line: Some(e.line() as u32),
                column: Some(e.column() as u32),
            }]
        })?;
        let serialized = serde_json::to_string(&parsed).unwrap_or_else(|_| "{}".to_string());
        return Ok((format!("export default {serialized};\n"), None));
    }

    let allocator = Allocator::default();
    let source_type = SourceType::from_path(rel_path).unwrap_or_else(|_| SourceType::ts());
    let ret = Parser::new(&allocator, src, source_type).parse();
    if !ret.errors.is_empty() {
        return Err(oxc_errors_to_diagnostics(rel_path, src, &ret.errors));
    }

    let mut program = ret.program;
    let semantic_ret = SemanticBuilder::new().build(&program);
    if !semantic_ret.errors.is_empty() {
        return Err(oxc_errors_to_diagnostics(rel_path, src, &semantic_ret.errors));
    }
    let scoping = semantic_ret.semantic.into_scoping();
    let transform_opts = TransformOptions::default();
    let trans_ret = Transformer::new(&allocator, Path::new(rel_path), &transform_opts)
        .build_with_scoping(scoping, &mut program);
    if !trans_ret.errors.is_empty() {
        return Err(oxc_errors_to_diagnostics(rel_path, src, &trans_ret.errors));
    }

    let codegen_ret = Codegen::new()
        .with_options(CodegenOptions {
            source_map_path: Some(PathBuf::from(rel_path)),
            ..CodegenOptions::default()
        })
        .build(&program);
    let map_json = codegen_ret.map.map(|m| m.to_json_string());
    Ok((codegen_ret.code, map_json))
}

/// Transpile a single TypeScript/TSX module to publishable ESM JavaScript (`React.createElement`
/// classic JSX runtime, TypeScript types stripped, ES module `import`/`export` preserved).
///
/// Used by `dotwork build --package` so published npm Paperclip packages ship precompiled
/// `.pc.js` + `.pc.d.ts` + `.pc.css` modules that work in every bundler and Node/Vite/Next host
/// without requiring downstream TSX transpilation of `node_modules`.
pub fn transpile_tsx_to_esm(rel_path: &str, tsx_src: &str) -> Result<String, String> {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(rel_path).unwrap_or_else(|_| SourceType::tsx());
    let ret = Parser::new(&allocator, tsx_src, source_type).parse();
    if !ret.errors.is_empty() {
        let msg = oxc_errors_to_diagnostics(rel_path, tsx_src, &ret.errors)
            .into_iter()
            .map(|d| d.message)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("TSX parse failed for {rel_path}: {msg}"));
    }

    let mut program = ret.program;
    let semantic_ret = SemanticBuilder::new().build(&program);
    if !semantic_ret.errors.is_empty() {
        let msg = oxc_errors_to_diagnostics(rel_path, tsx_src, &semantic_ret.errors)
            .into_iter()
            .map(|d| d.message)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("TSX semantic analysis failed for {rel_path}: {msg}"));
    }
    let scoping = semantic_ret.semantic.into_scoping();
    let transform_opts = TransformOptions {
        jsx: JsxOptions {
            runtime: JsxRuntime::Classic,
            ..JsxOptions::default()
        },
        ..TransformOptions::default()
    };
    let trans_ret = Transformer::new(&allocator, Path::new(rel_path), &transform_opts)
        .build_with_scoping(scoping, &mut program);
    if !trans_ret.errors.is_empty() {
        let msg = oxc_errors_to_diagnostics(rel_path, tsx_src, &trans_ret.errors)
            .into_iter()
            .map(|d| d.message)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("TSX transform failed for {rel_path}: {msg}"));
    }

    let codegen_ret = Codegen::new().build(&program);
    Ok(codegen_ret.code)
}

fn link_module_js(
    rel_path: &str,
    js: &str,
    code_files: &BTreeMap<String, String>,
    deps_out: &mut Vec<String>,
) -> Result<(String, Vec<String>, bool), Vec<CodeDiagnostic>> {
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, js, SourceType::mjs()).parse();
    if !ret.errors.is_empty() {
        return Err(oxc_errors_to_diagnostics(rel_path, js, &ret.errors));
    }

    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    let mut exported_names: Vec<String> = Vec::new();
    let mut has_default_export = false;
    let mut tmp_counter = 0usize;

    let mut resolve_spec = |spec: &str, span_start: usize| -> Result<String, CodeDiagnostic> {
        if is_virtual_engine_kit_specifier(spec) {
            return Ok("@dotwork/engine-kit".to_string());
        }
        if spec.starts_with("./") || spec.starts_with("../") {
            if let Some(resolved) = resolve_local_module(code_files, rel_path, spec) {
                deps_out.push(resolved.clone());
                return Ok(resolved);
            }
            let (line, col) = offset_to_line_col(js, span_start);
            return Err(CodeDiagnostic {
                severity: "error".to_string(),
                message: format!("cannot resolve local import \"{spec}\" from \"{rel_path}\""),
                file: Some(rel_path.to_string()),
                line: Some(line),
                column: Some(col),
            });
        }
        let (line, col) = offset_to_line_col(js, span_start);
        Err(CodeDiagnostic {
            severity: "error".to_string(),
            message: format!(
                "unsupported bare import \"{spec}\" in \"{rel_path}\" (use \"@dotwork/engine-kit\" or a relative \"./...\" path)"
            ),
            file: Some(rel_path.to_string()),
            line: Some(line),
            column: Some(col),
        })
    };

    for stmt in &ret.program.body {
        match stmt {
            Statement::ImportDeclaration(decl) => {
                let spec = decl.source.value.as_str();
                let resolved = match resolve_spec(spec, decl.span.start as usize) {
                    Ok(r) => r,
                    Err(diag) => return Err(vec![diag]),
                };
                let key_lit = serde_json::to_string(&resolved).unwrap_or_else(|_| "\"\"".to_string());
                let mut lines = Vec::new();
                if let Some(specifiers) = &decl.specifiers {
                    if specifiers.is_empty() {
                        lines.push(format!("__dw_require({key_lit});"));
                    } else {
                        tmp_counter += 1;
                        let mod_var = format!("__dw_m{tmp_counter}");
                        lines.push(format!("const {mod_var} = __dw_require({key_lit});"));
                        for s in specifiers {
                            match s {
                                ImportDeclarationSpecifier::ImportDefaultSpecifier(d) => {
                                    let local = d.local.name.as_str();
                                    lines.push(format!(
                                        "const {local} = ({mod_var} && \"default\" in {mod_var} ? {mod_var}.default : {mod_var});"
                                    ));
                                }
                                ImportDeclarationSpecifier::ImportNamespaceSpecifier(ns) => {
                                    let local = ns.local.name.as_str();
                                    lines.push(format!("const {local} = {mod_var};"));
                                }
                                ImportDeclarationSpecifier::ImportSpecifier(named) => {
                                    let imported = module_export_name_str(&named.imported);
                                    let local = named.local.name.as_str();
                                    let prop = serde_json::to_string(&imported)
                                        .unwrap_or_else(|_| format!("\"{imported}\""));
                                    lines.push(format!("const {local} = {mod_var}[{prop}];"));
                                }
                            }
                        }
                    }
                } else {
                    lines.push(format!("__dw_require({key_lit});"));
                }
                replacements.push((
                    decl.span.start as usize,
                    decl.span.end as usize,
                    lines.join("\n"),
                ));
            }
            Statement::ExportDefaultDeclaration(decl) => {
                has_default_export = true;
                let expr_src = match &decl.declaration {
                    ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
                        let s = f.span();
                        let raw = &js[s.start as usize..s.end as usize];
                        if let Some(id) = &f.id {
                            format!("{raw}\n__dw_exports.default = {};", id.name)
                        } else {
                            format!("__dw_exports.default = ({raw});")
                        }
                    }
                    ExportDefaultDeclarationKind::ClassDeclaration(c) => {
                        let s = c.span();
                        let raw = &js[s.start as usize..s.end as usize];
                        if let Some(id) = &c.id {
                            format!("{raw}\n__dw_exports.default = {};", id.name)
                        } else {
                            format!("__dw_exports.default = ({raw});")
                        }
                    }
                    other => {
                        let s = other.span();
                        let raw = js[s.start as usize..s.end as usize].trim_end_matches(';');
                        format!("__dw_exports.default = ({raw});")
                    }
                };
                replacements.push((decl.span.start as usize, decl.span.end as usize, expr_src));
            }
            Statement::ExportNamedDeclaration(decl) => {
                if let Some(source) = &decl.source {
                    let resolved = match resolve_spec(source.value.as_str(), decl.span.start as usize) {
                        Ok(r) => r,
                        Err(diag) => return Err(vec![diag]),
                    };
                    let key_lit =
                        serde_json::to_string(&resolved).unwrap_or_else(|_| "\"\"".to_string());
                    tmp_counter += 1;
                    let mod_var = format!("__dw_re{tmp_counter}");
                    let mut lines = vec![format!("const {mod_var} = __dw_require({key_lit});")];
                    for spec in &decl.specifiers {
                        let local = module_export_name_str(&spec.local);
                        let exported = module_export_name_str(&spec.exported);
                        if exported == "default" {
                            has_default_export = true;
                        } else if !exported_names.contains(&exported) {
                            exported_names.push(exported.clone());
                        }
                        lines.push(format!(
                            "__dw_exports[{exp}] = {mod_var}[{loc}];",
                            exp = serde_json::to_string(&exported).unwrap(),
                            loc = serde_json::to_string(&local).unwrap()
                        ));
                    }
                    replacements.push((
                        decl.span.start as usize,
                        decl.span.end as usize,
                        lines.join("\n"),
                    ));
                } else if let Some(inner_decl) = &decl.declaration {
                    let s = inner_decl.span();
                    let raw = &js[s.start as usize..s.end as usize];
                    let mut bound_names = Vec::new();
                    match inner_decl {
                        Declaration::VariableDeclaration(v) => {
                            for d in &v.declarations {
                                collect_binding_names(&d.id, &mut bound_names);
                            }
                        }
                        Declaration::FunctionDeclaration(f) => {
                            if let Some(id) = &f.id {
                                bound_names.push(id.name.to_string());
                            }
                        }
                        Declaration::ClassDeclaration(c) => {
                            if let Some(id) = &c.id {
                                bound_names.push(id.name.to_string());
                            }
                        }
                        _ => {}
                    }
                    let mut lines = vec![raw.to_string()];
                    for n in bound_names {
                        if !exported_names.contains(&n) {
                            exported_names.push(n.clone());
                        }
                        lines.push(format!("__dw_exports.{n} = {n};"));
                    }
                    replacements.push((
                        decl.span.start as usize,
                        decl.span.end as usize,
                        lines.join("\n"),
                    ));
                } else {
                    let mut lines = Vec::new();
                    for spec in &decl.specifiers {
                        let local = module_export_name_str(&spec.local);
                        let exported = module_export_name_str(&spec.exported);
                        if exported == "default" {
                            has_default_export = true;
                        } else if !exported_names.contains(&exported) {
                            exported_names.push(exported.clone());
                        }
                        lines.push(format!(
                            "__dw_exports[{exp}] = {local};",
                            exp = serde_json::to_string(&exported).unwrap()
                        ));
                    }
                    replacements.push((
                        decl.span.start as usize,
                        decl.span.end as usize,
                        lines.join("\n"),
                    ));
                }
            }
            Statement::ExportAllDeclaration(decl) => {
                let resolved = match resolve_spec(decl.source.value.as_str(), decl.span.start as usize) {
                    Ok(r) => r,
                    Err(diag) => return Err(vec![diag]),
                };
                let key_lit =
                    serde_json::to_string(&resolved).unwrap_or_else(|_| "\"\"".to_string());
                replacements.push((
                    decl.span.start as usize,
                    decl.span.end as usize,
                    format!("Object.assign(__dw_exports, __dw_require({key_lit}));"),
                ));
            }
            _ => {}
        }
    }

    replacements.sort_by(|a, b| b.0.cmp(&a.0));
    let mut linked = js.to_string();
    for (start, end, rep) in replacements {
        linked.replace_range(start..end, &rep);
    }

    Ok((linked, exported_names, has_default_export))
}

fn collect_binding_names(pat: &oxc::ast::ast::BindingPattern<'_>, out: &mut Vec<String>) {
    match pat {
        oxc::ast::ast::BindingPattern::BindingIdentifier(id) => out.push(id.name.to_string()),
        oxc::ast::ast::BindingPattern::ObjectPattern(obj) => {
            for prop in &obj.properties {
                collect_binding_names(&prop.value, out);
            }
            if let Some(rest) = &obj.rest {
                collect_binding_names(&rest.argument, out);
            }
        }
        oxc::ast::ast::BindingPattern::ArrayPattern(arr) => {
            for elem in arr.elements.iter().flatten() {
                collect_binding_names(elem, out);
            }
            if let Some(rest) = &arr.rest {
                collect_binding_names(&rest.argument, out);
            }
        }
        oxc::ast::ast::BindingPattern::AssignmentPattern(assign) => {
            collect_binding_names(&assign.left, out);
        }
    }
}

const MAX_BUNDLE_CACHE_ENTRIES: usize = 128;

#[derive(Default)]
struct BundleLruCache {
    order: VecDeque<[u8; 32]>,
    entries: HashMap<[u8; 32], BundleOutput>,
}

impl BundleLruCache {
    fn get(&mut self, key: &[u8; 32]) -> Option<BundleOutput> {
        let val = self.entries.get(key)?.clone();
        if let Some(pos) = self.order.iter().position(|k| k == key) {
            self.order.remove(pos);
            self.order.push_back(*key);
        }
        Some(val)
    }

    fn insert(&mut self, key: [u8; 32], value: BundleOutput) {
        if let Some(pos) = self.order.iter().position(|k| k == &key) {
            self.order.remove(pos);
        }
        self.order.push_back(key);
        self.entries.insert(key, value);
        while self.order.len() > MAX_BUNDLE_CACHE_ENTRIES {
            if let Some(old) = self.order.pop_front() {
                self.entries.remove(&old);
            }
        }
    }
}

fn bundle_cache() -> &'static Mutex<BundleLruCache> {
    static CACHE: OnceLock<Mutex<BundleLruCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(BundleLruCache::default()))
}

fn compute_bundle_cache_key(
    code_files: &BTreeMap<String, String>,
    clean_entry: &str,
    target: BundleTarget,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    let target_tag: u8 = match target {
        BundleTarget::WebEsm => 1,
        BundleTarget::PortableBehavior => 2,
        BundleTarget::PortableGpuEngine => 3,
    };
    hasher.update([target_tag]);
    hasher.update((clean_entry.len() as u64).to_le_bytes());
    hasher.update(clean_entry.as_bytes());
    for (k, v) in code_files {
        hasher.update((k.len() as u64).to_le_bytes());
        hasher.update(k.as_bytes());
        hasher.update((v.len() as u64).to_le_bytes());
        hasher.update(v.as_bytes());
    }
    hasher.finalize().into()
}

/// Bundle `entry_rel` from an in-memory `code/` or `engines/` file map using in-process `oxc`.
/// Results are memoized in a bounded content-addressed SHA-256 LRU cache.
pub fn bundle_code_entry(
    code_files: &BTreeMap<String, String>,
    entry_rel: &str,
    target: BundleTarget,
) -> BundleOutput {
    let clean_entry = match normalize_code_path(entry_rel) {
        Ok(p) => p,
        Err(e) => {
            return BundleOutput {
                ok: false,
                js: String::new(),
                bundler: "oxc".to_string(),
                diagnostics: vec![CodeDiagnostic {
                    severity: "error".to_string(),
                    message: e,
                    file: Some(entry_rel.to_string()),
                    line: None,
                    column: None,
                }],
            };
        }
    };

    if !code_files.contains_key(&clean_entry) {
        return BundleOutput {
            ok: false,
            js: String::new(),
            bundler: "oxc".to_string(),
            diagnostics: vec![CodeDiagnostic {
                severity: "error".to_string(),
                message: format!("code file \"code/{clean_entry}\" not found"),
                file: Some(clean_entry),
                line: None,
                column: None,
            }],
        };
    }

    let cache_key = compute_bundle_cache_key(code_files, &clean_entry, target);
    if let Ok(mut guard) = bundle_cache().lock() {
        if let Some(hit) = guard.get(&cache_key) {
            return hit;
        }
    }

    let result = bundle_code_entry_uncached(code_files, &clean_entry, target);
    if result.ok {
        if let Ok(mut guard) = bundle_cache().lock() {
            guard.insert(cache_key, result.clone());
        }
    }
    result
}

fn bundle_code_entry_uncached(
    code_files: &BTreeMap<String, String>,
    clean_entry: &str,
    target: BundleTarget,
) -> BundleOutput {
    let clean_entry = clean_entry.to_string();

    // BFS/DFS compile all reachable local modules
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut queue: Vec<String> = vec![clean_entry.clone()];
    let mut modules: Vec<CompiledModule> = Vec::new();
    let mut all_diagnostics: Vec<CodeDiagnostic> = Vec::new();

    while let Some(mod_id) = queue.pop() {
        if !visited.insert(mod_id.clone()) {
            continue;
        }
        let Some(src) = code_files.get(&mod_id) else {
            all_diagnostics.push(CodeDiagnostic {
                severity: "error".to_string(),
                message: format!("imported module \"{mod_id}\" not found"),
                file: Some(mod_id),
                line: None,
                column: None,
            });
            continue;
        };
        let (js, map_json) = match transpile_single_file(&mod_id, src) {
            Ok(pair) => pair,
            Err(diags) => {
                all_diagnostics.extend(diags);
                continue;
            }
        };
        let mut deps = Vec::new();
        match link_module_js(&mod_id, &js, code_files, &mut deps) {
            Ok((factory_body, exported_names, has_default_export)) => {
                for d in deps {
                    if !visited.contains(&d) {
                        queue.push(d);
                    }
                }
                modules.push(CompiledModule {
                    id: mod_id,
                    factory_body,
                    exported_names,
                    has_default_export,
                    sourcemap_json: map_json,
                });
            }
            Err(diags) => {
                all_diagnostics.extend(diags);
            }
        }
    }

    if !all_diagnostics.is_empty() {
        return BundleOutput {
            ok: false,
            js: String::new(),
            bundler: "oxc".to_string(),
            diagnostics: all_diagnostics,
        };
    }

    let entry_mod = modules
        .iter()
        .find(|m| m.id == clean_entry)
        .expect("entry module compiled");

    let mut out = String::new();
    out.push_str("// Bundled in-process by dotwork-compiler (oxc)\n");
    out.push_str("const __dw_factories = Object.create(null);\n");
    out.push_str("const __dw_cache = Object.create(null);\n");
    out.push_str(
        "function __dw_require(id) {\n\
           if (id === \"@dotwork/engine-kit\") return globalThis.__dotworkEngineKit || {};\n\
           if (__dw_cache[id]) return __dw_cache[id];\n\
           const fn = __dw_factories[id];\n\
           if (!fn) throw new Error(\"Unknown Dotwork module: \" + id);\n\
           const exports = {};\n\
           __dw_cache[id] = exports;\n\
           fn(__dw_require, exports);\n\
           return exports;\n\
         }\n",
    );

    for m in &modules {
        let key_lit = serde_json::to_string(&m.id).unwrap();
        out.push_str(&format!(
            "__dw_factories[{key_lit}] = function(__dw_require, __dw_exports) {{\n{}\n}};\n",
            m.factory_body
        ));
    }

    let entry_key = serde_json::to_string(&clean_entry).unwrap();
    match target {
        BundleTarget::WebEsm => {
            out.push_str(&format!("const __dw_entry = __dw_require({entry_key});\n"));
            for name in &entry_mod.exported_names {
                if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$') {
                    out.push_str(&format!("export const {name} = __dw_entry.{name};\n"));
                }
            }
            if entry_mod.has_default_export {
                out.push_str("export default __dw_entry.default;\n");
            } else {
                out.push_str("export default __dw_entry;\n");
            }
        }
        BundleTarget::PortableBehavior => {
            out = format!(
                "var __dotworkBehavior = (function() {{\n{}\n  return __dw_require({entry_key});\n}})();\n",
                out
            );
        }
        BundleTarget::PortableGpuEngine => {
            out = format!(
                "var __dotworkGpuEngine = (function() {{\n\
                   if (!globalThis.__dotworkEngineKit) {{\n\
                     globalThis.__dotworkEngineKit = {{\n\
                       defineGpuEngine: function(spec) {{ return spec; }},\n\
                       defineWebEngine: function(spec) {{ return spec; }}\n\
                     }};\n\
                   }}\n\
                   {}\n\
                   var __mod = __dw_require({entry_key});\n\
                   return (__mod && (__mod.default || __mod.plugin)) || __mod;\n\
                 }})();\n",
                out
            );
        }
    }

    // Attach inline sourcemap from entry module for crisp file:line diagnostics in DevTools / JSC
    if let Some(ref map_json) = entry_mod.sourcemap_json {
        let b64 = base64::engine::general_purpose::STANDARD.encode(map_json.as_bytes());
        out.push_str(&format!(
            "//# sourceMappingURL=data:application/json;charset=utf-8;base64,{b64}\n"
        ));
    }

    BundleOutput {
        ok: true,
        js: out,
        bundler: "oxc".to_string(),
        diagnostics: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundles_typescript_to_esm_portable_behavior_and_engine_kit_in_process() {
        let mut files = BTreeMap::new();
        files.insert(
            "math.ts".to_string(),
            "export const clamp01 = (v: number): number => Math.max(0, Math.min(1, v));\n"
                .to_string(),
        );
        files.insert(
            "schema.json".to_string(),
            r#"{"id":"custom/demo","label":"Demo"}"#.to_string(),
        );
        files.insert(
            "orb-snap.ts".to_string(),
            r#"import { clamp01 } from "./math";
export function onTick(world: { setParam: (k: string, v: number) => void }, input: { pointerX?: number }) {
  world.setParam("energy", clamp01(input.pointerX ?? 0.5));
}
"#
            .to_string(),
        );
        files.insert(
            "engine.ts".to_string(),
            r#"import { defineWebEngine } from "@dotwork/engine-kit";
import schema from "./schema.json";
export const plugin = defineWebEngine({
  schema,
  render({ ctx2d, width, height }) {
    ctx2d?.clearRect(0, 0, width, height);
  },
});
export default plugin;
"#
            .to_string(),
        );

        let esm = bundle_code_entry(&files, "orb-snap.ts", BundleTarget::WebEsm);
        assert!(esm.ok, "esm bundle failed: {:?}", esm.diagnostics);
        assert_eq!(esm.bundler, "oxc");
        assert!(esm.js.contains("export const onTick"));
        assert!(esm.js.contains("sourceMappingURL=data:application/json"));
        assert!(!esm.js.contains(": number"));

        let behavior = bundle_code_entry(&files, "orb-snap.ts", BundleTarget::PortableBehavior);
        assert!(behavior.ok, "behavior bundle failed: {:?}", behavior.diagnostics);
        assert!(behavior.js.contains("var __dotworkBehavior"));
        assert!(behavior.js.contains("onTick"));

        let engine = bundle_code_entry(&files, "engine.ts", BundleTarget::WebEsm);
        assert!(engine.ok, "engine bundle failed: {:?}", engine.diagnostics);
        assert!(engine.js.contains("@dotwork/engine-kit"));
        assert!(engine.js.contains("custom/demo"));
        assert!(engine.js.contains("export const plugin"));
        assert!(engine.js.contains("export default __dw_entry.default"));

        // Broken syntax surfaces structured file:line:col diagnostic
        files.insert("broken.ts".to_string(), "export function oops( {\n".to_string());
        let bad = bundle_code_entry(&files, "broken.ts", BundleTarget::WebEsm);
        assert!(!bad.ok);
        assert!(!bad.diagnostics.is_empty());
        assert_eq!(bad.diagnostics[0].file.as_deref(), Some("broken.ts"));
        assert!(bad.diagnostics[0].line.is_some());
    }

    #[test]
    fn transpiles_tsx_to_publishable_esm_js() {
        let tsx = r#"import React from "react";
import "./buttons.pc.css";
import type * as tokens from "./tokens.pc.js";

export type BaseButtonProps = {
  label?: string;
  size?: tokens.Size;
};

export const Button = React.forwardRef<HTMLButtonElement, BaseButtonProps>(
  ({ label = "Click" }, ref) => (
    <button ref={ref} className="ms-btn">{label}</button>
  )
);
"#;
        let js = transpile_tsx_to_esm("buttons.pc.tsx", tsx).expect("transpile tsx");
        assert!(js.contains("import React from \"react\""), "js:\n{js}");
        assert!(js.contains("import \"./buttons.pc.css\""), "js:\n{js}");
        assert!(js.contains("React.createElement"), "expected classic JSX transform:\n{js}");
        assert!(!js.contains("export type BaseButtonProps"), "types must be stripped:\n{js}");
        assert!(!js.contains("import type"), "type-only imports must be stripped:\n{js}");
        assert!(!js.contains("<button"), "JSX tags must be transformed:\n{js}");
    }
}
