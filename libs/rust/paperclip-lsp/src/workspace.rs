//! Workspace state, in-memory open-document overlays, `OverlayFileLoader`, and `.pc` graph loading.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use paperclip::{
    parse_document, parse_document_streaming, resolve_configured_targets, Document,
    DotworkProjectConfig, FileLoader, LintConfig, LinterRegistry, PackageFileLoader, PackageMeta,
    ParseError, ParsedDocCache, PcGraph, ResolvedImportTarget, TargetEmitConfig,
    TargetSchemaRegistry,
};

use crate::protocol::Range;
use crate::text_index::{normalize_path, path_to_uri, uri_to_path, LineIndex};

#[derive(Debug, Clone)]
pub struct OpenDocument {
    pub uri: String,
    pub path: String,
    pub version: i64,
    pub text: String,
    pub index: LineIndex,
}

impl OpenDocument {
    pub fn new(uri: String, version: i64, text: String) -> Self {
        let path = uri_to_path(&uri);
        let index = LineIndex::new(&text);
        Self {
            uri,
            path,
            version,
            text,
            index,
        }
    }

    pub fn update_full(&mut self, version: i64, text: String) {
        self.version = version;
        self.index = LineIndex::new(&text);
        self.text = text;
    }

    pub fn apply_range_edit(&mut self, version: i64, range: Range, replacement: &str) {
        let raw_start = self.index.offset_at(&self.text, range.start);
        let raw_end = self.index.offset_at(&self.text, range.end);
        let (start, end) = if raw_start <= raw_end {
            (raw_start, raw_end)
        } else {
            (raw_end, raw_start)
        };
        let mut next = String::with_capacity(self.text.len() + replacement.len());
        next.push_str(&self.text[..start]);
        next.push_str(replacement);
        next.push_str(&self.text[end..]);
        self.update_full(version, next);
    }
}

/// FileLoader that serves unsaved in-memory editor overlays first and falls back to disk,
/// resolving both relative imports and external Paperclip packages (`PackageFileLoader`).
pub struct OverlayFileLoader<'a> {
    overlays: &'a BTreeMap<String, OpenDocument>,
    packages: PackageFileLoader,
}

impl<'a> OverlayFileLoader<'a> {
    pub fn new(overlays: &'a BTreeMap<String, OpenDocument>, anchor: &Path) -> Self {
        Self {
            overlays,
            packages: PackageFileLoader::for_path(anchor),
        }
    }
}

impl<'a> FileLoader for OverlayFileLoader<'a> {
    fn load_source(&self, canonical_path: &str) -> Result<String, String> {
        let key = normalize_path(canonical_path);
        if let Some(doc) = self.overlays.get(&key) {
            return Ok(doc.text.clone());
        }
        fs::read_to_string(&key).map_err(|e| format!("failed to read `{key}`: {e}"))
    }

    fn resolve_import(&self, from_file: &str, import_path: &str) -> String {
        self.packages.resolve_import(from_file, import_path)
    }

    fn resolve_import_checked(
        &self,
        from_file: &str,
        import_path: &str,
    ) -> Result<String, String> {
        self.packages.resolve_import_checked(from_file, import_path)
    }

    fn module_id(&self, canonical_path: &str) -> String {
        self.packages.module_id(canonical_path)
    }

    fn package_meta(&self, canonical_path: &str) -> Option<PackageMeta> {
        self.packages.package_meta(canonical_path)
    }

    fn resolve_import_target(
        &self,
        from_file: &str,
        import_path: &str,
    ) -> Option<ResolvedImportTarget> {
        self.packages.resolve_import_target(from_file, import_path)
    }
}

pub struct Workspace {
    /// Keyed by normalized path.
    pub open_docs: BTreeMap<String, OpenDocument>,
    pub workspace_roots: Vec<PathBuf>,
    pub registry: TargetSchemaRegistry,
    pub linters: LinterRegistry,
    pub lint_config: LintConfig,
    pub target_configs: Vec<TargetEmitConfig>,
    pub cache: ParsedDocCache,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    pub fn new() -> Self {
        Self::with_registry(TargetSchemaRegistry::new())
    }

    pub fn with_registry(registry: TargetSchemaRegistry) -> Self {
        Self::with_registries(registry, LinterRegistry::new())
    }

    pub fn with_registries(registry: TargetSchemaRegistry, linters: LinterRegistry) -> Self {
        Self {
            open_docs: BTreeMap::new(),
            workspace_roots: Vec::new(),
            registry,
            linters,
            lint_config: LintConfig::default(),
            target_configs: Vec::new(),
            cache: ParsedDocCache::new(),
        }
    }

    pub fn add_root(&mut self, root: PathBuf) {
        let norm = PathBuf::from(normalize_path(&root.to_string_lossy()));
        if !self.workspace_roots.contains(&norm) {
            self.load_engine_schemas_under(&norm);
            let cfg = DotworkProjectConfig::load(&norm);
            if cfg.config_path.is_some() {
                self.lint_config = cfg.paperclip.lint;
                self.target_configs = cfg.paperclip.targets;
            }
            self.workspace_roots.push(norm);
        }
    }

    /// Resolve configured `[[paperclip.targets]]` for `focus_path` (from loaded workspace root
    /// config or upward `dotwork.toml` discovery).
    pub fn configured_target_parity(
        &self,
        focus_path: &str,
    ) -> (Vec<String>, BTreeMap<String, Vec<String>>) {
        if !self.target_configs.is_empty() {
            return resolve_configured_targets(&self.target_configs, &[]);
        }
        let cfg = DotworkProjectConfig::load(Path::new(focus_path));
        if !cfg.paperclip.targets.is_empty() {
            return resolve_configured_targets(&cfg.paperclip.targets, &[]);
        }
        (Vec::new(), BTreeMap::new())
    }

    /// Discover project-local engine plugin schemas under `<root>/engines/*/schema.json`
    /// so custom vibe-coded engines immediately get full LSP validation, hover, and completions.
    pub fn load_engine_schemas_under(&mut self, root: &Path) {
        let engines_dir = root.join("engines");
        let Ok(entries) = fs::read_dir(&engines_dir) else {
            return;
        };
        for entry in entries.flatten() {
            let schema_path = entry.path().join("schema.json");
            if let Ok(raw) = fs::read_to_string(&schema_path) {
                let _ = self.registry.register_json(&raw);
            }
        }
    }

    pub fn open(&mut self, uri: String, version: i64, text: String) -> String {
        let doc = OpenDocument::new(uri, version, text);
        let path = doc.path.clone();
        self.open_docs.insert(path.clone(), doc);
        path
    }

    pub fn close(&mut self, uri: &str) -> Option<String> {
        let path = uri_to_path(uri);
        self.open_docs.remove(&path).map(|d| d.uri)
    }

    pub fn get_by_uri(&self, uri: &str) -> Option<&OpenDocument> {
        let path = uri_to_path(uri);
        self.open_docs.get(&path)
    }

    pub fn get_by_uri_mut(&mut self, uri: &str) -> Option<&mut OpenDocument> {
        let path = uri_to_path(uri);
        self.open_docs.get_mut(&path)
    }

    /// Read text for any normalized file path (overlay first, disk fallback).
    pub fn read_source(&self, path: &str) -> Result<String, String> {
        let key = normalize_path(path);
        if let Some(doc) = self.open_docs.get(&key) {
            return Ok(doc.text.clone());
        }
        fs::read_to_string(&key).map_err(|e| format!("failed to read `{key}`: {e}"))
    }

    pub fn uri_for_path(&self, path: &str) -> String {
        let key = normalize_path(path);
        if let Some(doc) = self.open_docs.get(&key) {
            doc.uri.clone()
        } else {
            path_to_uri(&key)
        }
    }

    /// Strict parse for diagnostics & formatting.
    pub fn parse_strict(&self, path: &str, text: &str) -> Result<Document, ParseError> {
        parse_document(text, path)
    }

    /// Fault-tolerant parse for IDE features on half-typed buffers: tries strict parse first,
    /// then falls back to `parse_document_streaming`, and finally handles mid-file partial edits
    /// by blanking the cursor line or streaming the prefix up to the cursor.
    pub fn parse_tolerant(&self, path: &str, text: &str) -> Option<Document> {
        self.parse_tolerant_at(path, text, None)
    }

    pub fn parse_tolerant_at(
        &self,
        path: &str,
        text: &str,
        cursor_offset: Option<usize>,
    ) -> Option<Document> {
        if let Ok(doc) = parse_document(text, path) {
            return Some(doc);
        }
        if let Ok((doc, _)) = parse_document_streaming(text, path) {
            return Some(doc);
        }
        if let Some(offset) = cursor_offset {
            let idx = LineIndex::new(text);
            let pos = idx.position_at(text, offset);
            let (ls, le) = idx.line_byte_range(text, pos.line as usize);
            // Strategy A: blank just the incomplete line (preserving byte offsets for the rest of the file)
            let mut blanked = String::with_capacity(text.len());
            blanked.push_str(&text[..ls]);
            for _ in ls..le {
                blanked.push(' ');
            }
            blanked.push_str(&text[le..]);
            if let Ok(doc) = parse_document(&blanked, path) {
                return Some(doc);
            }
            if let Ok((doc, _)) = parse_document_streaming(&blanked, path) {
                return Some(doc);
            }
            // Strategy B: stream-parse everything strictly before the incomplete line
            if ls > 0 {
                if let Ok((doc, _)) = parse_document_streaming(&text[..ls], path) {
                    return Some(doc);
                }
            }
        }
        // Strategy C: ultra-resilient fallback extracting at least `import` directives so cross-file completions still work
        extract_imports_fallback_doc(text, path)
    }

    /// Load a multi-file `PcGraph` for `entry_path` using overlays + disk fallback.
    /// If `entry_path` has a syntax error, falls back to streaming/partial parse + import loading
    /// so completions, hover, colors, and navigation keep working mid-edit!
    pub fn load_graph_tolerant(&mut self, entry_path: &str) -> Option<PcGraph> {
        self.load_graph_tolerant_at(entry_path, None)
    }

    /// Resolve an import specifier from `from_file` honoring `[paperclip.packages]` and `node_modules`.
    pub fn resolve_import_path(&self, from_file: &str, import_path: &str) -> String {
        let loader = PackageFileLoader::for_path(Path::new(from_file));
        normalize_path(&loader.resolve_import(from_file, import_path))
    }

    pub fn load_graph_tolerant_at(
        &mut self,
        entry_path: &str,
        cursor_offset: Option<usize>,
    ) -> Option<PcGraph> {
        let key = normalize_path(entry_path);
        let loader = OverlayFileLoader::new(&self.open_docs, Path::new(&key));
        if let Ok(graph) = PcGraph::load_cached(&key, &loader, &mut self.cache) {
            return Some(graph);
        }

        // Tolerant partial graph build: parse entry resiliently, load every valid import.
        let source = self.read_source(&key).ok()?;
        let entry_doc = self.parse_tolerant_at(&key, &source, cursor_offset)?;
        let mut graph = PcGraph {
            entry: key.clone(),
            documents: BTreeMap::new(),
            ..Default::default()
        };
        let mut queue: Vec<String> = Vec::new();
        for imp in &entry_doc.imports {
            let resolved = normalize_path(&loader.resolve_import(&key, &imp.path));
            graph
                .resolved_imports
                .insert((key.clone(), imp.namespace.clone()), resolved.clone());
            queue.push(resolved);
        }
        graph.documents.insert(key, std::sync::Arc::new(entry_doc));

        let mut visited = BTreeSet::new();
        while let Some(next_path) = queue.pop() {
            let norm = normalize_path(&next_path);
            if graph.documents.contains_key(&norm) || !visited.insert(norm.clone()) {
                continue;
            }
            let Ok(src) = self.read_source(&norm) else {
                continue;
            };
            let Some(doc) = self.parse_tolerant(&norm, &src) else {
                continue;
            };
            for imp in &doc.imports {
                let resolved = normalize_path(&loader.resolve_import(&norm, &imp.path));
                graph
                    .resolved_imports
                    .insert((norm.clone(), imp.namespace.clone()), resolved.clone());
                queue.push(resolved);
            }
            graph.documents.insert(norm, std::sync::Arc::new(doc));
        }

        Some(graph)
    }

    /// Strict graph load (used by diagnostics so broken imports surface as explicit diagnostics).
    pub fn load_graph_strict(&mut self, entry_path: &str) -> Result<PcGraph, String> {
        let key = normalize_path(entry_path);
        let loader = OverlayFileLoader::new(&self.open_docs, Path::new(&key));
        PcGraph::load_cached(&key, &loader, &mut self.cache)
    }

    /// Discover all `.pc` files across workspace roots, open document directories, and open overlays.
    /// Used by cross-file rename to update every importer across the project.
    pub fn discover_workspace_pc_files(&self, focus_path: &str) -> Vec<String> {
        let mut files = BTreeSet::new();

        for path in self.open_docs.keys() {
            files.insert(path.clone());
        }
        files.insert(normalize_path(focus_path));

        let mut roots: Vec<PathBuf> = self.workspace_roots.clone();
        if roots.is_empty() {
            if let Some(parent) = Path::new(focus_path).parent() {
                roots.push(parent.to_path_buf());
                if let Some(grand) = parent.parent() {
                    // Only climb one level if it contains `.pc` files (e.g. `examples/paperclip/themes` -> `examples/paperclip`).
                    if dir_has_pc_files(grand) {
                        roots.push(grand.to_path_buf());
                    }
                }
            }
        }

        for root in roots {
            collect_pc_files_bounded(&root, &mut files, 0);
        }

        files.into_iter().collect()
    }
}

fn extract_imports_fallback_doc(text: &str, path: &str) -> Option<Document> {
    let mut header_lines = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("target ") || trimmed.starts_with("import ") {
            header_lines.push_str(line);
            header_lines.push('\n');
        }
    }
    if header_lines.is_empty() {
        return None;
    }
    parse_document(&header_lines, path).ok()
}

fn dir_has_pc_files(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries
        .filter_map(Result::ok)
        .any(|e| e.path().extension().and_then(|s| s.to_str()) == Some("pc"))
}

fn collect_pc_files_bounded(dir: &Path, out: &mut BTreeSet<String>, depth: usize) {
    if depth > 8 || out.len() > 2000 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.')
            || matches!(
                name_str.as_ref(),
                "node_modules" | "target" | "dist" | "build" | ".git"
            )
        {
            continue;
        }
        if path.is_dir() {
            collect_pc_files_bounded(&path, out, depth + 1);
        } else if path.extension().and_then(|e| e.to_str()) == Some("pc") {
            out.insert(normalize_path(&path.to_string_lossy()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Position;

    #[test]
    fn apply_range_edit_normalizes_inverted_ranges_without_panicking() {
        let mut doc = OpenDocument::new(
            "file:///test.pc".to_string(),
            1,
            "hello world".to_string(),
        );
        doc.apply_range_edit(
            2,
            Range {
                start: Position { line: 0, character: 11 },
                end: Position { line: 0, character: 6 },
            },
            "dotwork",
        );
        assert_eq!(doc.text, "hello dotwork");
        assert_eq!(doc.version, 2);
    }
}
