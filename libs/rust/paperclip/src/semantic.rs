//! Multi-file `.pc` dependency graph (`PcGraph`), import resolution, recursive `var(...)`
//! token resolution, and explicit zero-cascade `style extends` flattening.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use crate::ast::*;
use crate::parser::parse_document;

/// Pluggable file loader so `paperclip` works both on disk (`FsFileLoader`) and in-memory
/// (`MemoryFileLoader` for tests, WASM, or virtual editors).
pub trait FileLoader {
    fn load_source(&self, canonical_path: &str) -> Result<String, String>;
    fn resolve_import(&self, from_file: &str, import_path: &str) -> String {
        resolve_relative_path(from_file, import_path)
    }
}

pub struct FsFileLoader;

impl FileLoader for FsFileLoader {
    fn load_source(&self, canonical_path: &str) -> Result<String, String> {
        std::fs::read_to_string(canonical_path)
            .map_err(|e| format!("failed to read `{canonical_path}`: {e}"))
    }
}

#[derive(Default)]
pub struct MemoryFileLoader {
    pub files: BTreeMap<String, String>,
}

impl MemoryFileLoader {
    pub fn with_file(mut self, path: impl Into<String>, source: impl Into<String>) -> Self {
        self.files.insert(normalize_path(&path.into()), source.into());
        self
    }
}

impl FileLoader for MemoryFileLoader {
    fn load_source(&self, canonical_path: &str) -> Result<String, String> {
        let key = normalize_path(canonical_path);
        self.files
            .get(&key)
            .cloned()
            .ok_or_else(|| format!("missing virtual `.pc` file `{key}`"))
    }
}

/// Content-hashed parsed AST cache so multi-file `PcGraph` loads and workspace reactors never
/// redundantly re-parse unchanged `.pc` files across dependent canvases.
#[derive(Debug, Clone, Default)]
pub struct ParsedDocCache {
    entries: BTreeMap<String, CachedDocEntry>,
    parse_misses: usize,
    parse_hits: usize,
}

#[derive(Debug, Clone)]
struct CachedDocEntry {
    fingerprint: (u64, usize),
    doc: Document,
    imports: Vec<String>,
}

fn fnv1a_fingerprint(source: &str) -> (u64, usize) {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in source.as_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    (hash, source.len())
}

impl ParsedDocCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn parse_hits(&self) -> usize {
        self.parse_hits
    }

    pub fn parse_misses(&self) -> usize {
        self.parse_misses
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Return the parsed [`Document`] for `canonical_path`, reusing the cached AST when the
    /// source fingerprint `(fnv1a_64, byte_len)` matches.
    pub fn parse_cached(
        &mut self,
        canonical_path: &str,
        source: &str,
        loader: &dyn FileLoader,
    ) -> Result<&Document, String> {
        let key = normalize_path(canonical_path);
        let fp = fnv1a_fingerprint(source);
        if self.entries.get(&key).is_some_and(|e| e.fingerprint == fp) {
            self.parse_hits += 1;
            return Ok(&self.entries.get(&key).expect("checked").doc);
        }
        self.parse_misses += 1;
        let doc = parse_document(source, &key).map_err(|e| format!("{key}: {e}"))?;
        let imports: Vec<String> = doc
            .imports
            .iter()
            .map(|imp| normalize_path(&loader.resolve_import(&key, &imp.path)))
            .collect();
        self.entries.insert(
            key.clone(),
            CachedDocEntry {
                fingerprint: fp,
                doc,
                imports,
            },
        );
        Ok(&self.entries.get(&key).expect("inserted").doc)
    }

    /// Return the subset of `candidate_entries` that are either directly in `changed_files` or
    /// transitively import at least one file in `changed_files` (preserving candidate order).
    pub fn affected_entries(
        &mut self,
        changed_files: &[String],
        candidate_entries: &[String],
        loader: &dyn FileLoader,
    ) -> Vec<String> {
        self.affected_entries_with_overlays(
            changed_files,
            candidate_entries,
            loader,
            &BTreeMap::new(),
        )
    }

    /// Dependency-pruned affected entry lookup honoring already-parsed ephemeral [`Document`]
    /// overlays (zero re-parse / zero re-serialize during live streaming!).
    pub fn affected_entries_with_overlays(
        &mut self,
        changed_files: &[String],
        candidate_entries: &[String],
        loader: &dyn FileLoader,
        overlays: &BTreeMap<String, Document>,
    ) -> Vec<String> {
        if changed_files.is_empty() || candidate_entries.is_empty() {
            return Vec::new();
        }
        let changed_set: BTreeSet<String> =
            changed_files.iter().map(|p| normalize_path(p)).collect();
        let mut out = Vec::new();
        for cand in candidate_entries {
            let norm = normalize_path(cand);
            if changed_set.contains(&norm)
                || self.transitively_imports_any(&norm, &changed_set, loader, overlays)
            {
                out.push(cand.clone());
            }
        }
        out
    }

    fn transitively_imports_any(
        &mut self,
        start: &str,
        targets: &BTreeSet<String>,
        loader: &dyn FileLoader,
        overlays: &BTreeMap<String, Document>,
    ) -> bool {
        let mut visited = BTreeSet::new();
        let mut stack = vec![normalize_path(start)];
        while let Some(cur) = stack.pop() {
            if !visited.insert(cur.clone()) {
                continue;
            }
            if targets.contains(&cur) {
                return true;
            }
            if let Some(ov_doc) = overlays.get(&cur) {
                for imp in &ov_doc.imports {
                    let resolved = normalize_path(&loader.resolve_import(&cur, &imp.path));
                    if !visited.contains(&resolved) {
                        stack.push(resolved);
                    }
                }
                continue;
            }
            let Ok(source) = loader.load_source(&cur) else {
                continue;
            };
            if self.parse_cached(&cur, &source, loader).is_err() {
                continue;
            }
            if let Some(entry) = self.entries.get(&cur) {
                for imp in &entry.imports {
                    if !visited.contains(imp) {
                        stack.push(imp.clone());
                    }
                }
            }
        }
        false
    }
}

/// Multi-file parsed `.pc` dependency graph.
#[derive(Debug, Clone, Default)]
pub struct PcGraph {
    pub entry: String,
    pub documents: BTreeMap<String, Document>,
}

impl PcGraph {
    pub fn load_fs(entry: &Path) -> Result<Self, String> {
        let canonical = entry
            .canonicalize()
            .unwrap_or_else(|_| entry.to_path_buf());
        Self::load(&canonical.to_string_lossy(), &FsFileLoader)
    }

    pub fn load(entry: &str, loader: &dyn FileLoader) -> Result<Self, String> {
        let mut cache = ParsedDocCache::new();
        Self::load_cached(entry, loader, &mut cache)
    }

    pub fn load_cached(
        entry: &str,
        loader: &dyn FileLoader,
        cache: &mut ParsedDocCache,
    ) -> Result<Self, String> {
        Self::load_cached_with_overlays(entry, loader, cache, &BTreeMap::new())
    }

    /// Load a multi-file dependency graph using pre-parsed in-memory [`Document`] overlays when
    /// present (single-parse streaming path — never re-serializes or re-parses streaming buffers).
    pub fn load_cached_with_overlays(
        entry: &str,
        loader: &dyn FileLoader,
        cache: &mut ParsedDocCache,
        overlays: &BTreeMap<String, Document>,
    ) -> Result<Self, String> {
        let entry_norm = normalize_path(entry);
        let mut graph = PcGraph {
            entry: entry_norm.clone(),
            documents: BTreeMap::new(),
        };
        let mut visiting = BTreeSet::new();
        graph.load_recursive_cached(&entry_norm, loader, cache, overlays, &mut visiting)?;
        Ok(graph)
    }

    fn load_recursive_cached(
        &mut self,
        file_path: &str,
        loader: &dyn FileLoader,
        cache: &mut ParsedDocCache,
        overlays: &BTreeMap<String, Document>,
        visiting: &mut BTreeSet<String>,
    ) -> Result<(), String> {
        let key = normalize_path(file_path);
        if self.documents.contains_key(&key) {
            return Ok(());
        }
        if !visiting.insert(key.clone()) {
            return Err(format!("circular `.pc` import involving `{key}`"));
        }
        let doc = if let Some(ov) = overlays.get(&key) {
            ov.clone()
        } else {
            let source = loader.load_source(&key)?;
            cache.parse_cached(&key, &source, loader)?.clone()
        };
        let imports: Vec<String> = doc
            .imports
            .iter()
            .map(|imp| loader.resolve_import(&key, &imp.path))
            .collect();
        self.documents.insert(key.clone(), doc);
        for target in imports {
            self.load_recursive_cached(&target, loader, cache, overlays, visiting)?;
        }
        visiting.remove(&key);
        Ok(())
    }

    pub fn entry_doc(&self) -> Result<&Document, String> {
        self.documents
            .get(&self.entry)
            .ok_or_else(|| format!("entry document `{}` not loaded", self.entry))
    }

    pub fn resolve_import_doc(&self, from_file: &str, namespace: &str) -> Option<(String, &Document)> {
        let doc = self.documents.get(from_file)?;
        let imp = doc.imports.iter().find(|i| i.namespace == namespace)?;
        let resolved = normalize_path(&resolve_relative_path(from_file, &imp.path));
        self.documents.get(&resolved).map(|d| (resolved, d))
    }

    /// Resolve a token `RefPath` (`ink`, `cyan.ink`, `midnight.ink`, `midnight.cyan.ink`).
    pub fn resolve_token(&self, from_file: &str, path: &RefPath) -> Option<(String, &TokenDecl)> {
        self.resolve_token_canonical(from_file, path)
            .map(|(file, _, tok)| (file, tok))
    }

    /// Resolve a token `RefPath` and also return its canonical file-owned CSS custom property name
    /// (independent of the consumer's local import alias, e.g. `surface` or `cyan-ink`).
    pub fn resolve_token_canonical(
        &self,
        from_file: &str,
        path: &RefPath,
    ) -> Option<(String, String, &TokenDecl)> {
        let segs = path.segments.as_slice();
        if segs.is_empty() {
            return None;
        }
        // Try imported file first when len >= 2
        if segs.len() >= 2 {
            if let Some((target_file, target_doc)) = self.resolve_import_doc(from_file, &segs[0]) {
                if let Some(tok) = find_token_in_doc(target_doc, &segs[1..], true) {
                    let ns_prefix = &segs[1..segs.len() - 1];
                    let canonical =
                        self.canonical_token_css_var(&target_file, ns_prefix, &tok.name);
                    return Some((target_file, canonical, tok));
                }
            }
        }
        // Otherwise look up in local file (top-level or local namespace)
        let doc = self.documents.get(from_file)?;
        find_token_in_doc(doc, segs, false).map(|t| {
            let ns_prefix = &segs[..segs.len() - 1];
            let canonical = self.canonical_token_css_var(from_file, ns_prefix, &t.name);
            (from_file.to_string(), canonical, t)
        })
    }

    /// Canonical CSS variable name (without leading `--`) for a token declared in `owner_file`.
    /// Uses `<ns>-<name>` (or `<name>` at top-level) whenever unambiguous across loaded docs, and
    /// disambiguates with the declaring file stem only if two distinct files declare the same key.
    pub fn canonical_token_css_var(
        &self,
        owner_file: &str,
        ns_prefix: &[String],
        tok_name: &str,
    ) -> String {
        let base = if ns_prefix.is_empty() {
            tok_name.to_string()
        } else {
            format!("{}-{tok_name}", ns_prefix.join("-"))
        };
        let mut full_segs: Vec<String> = ns_prefix.to_vec();
        full_segs.push(tok_name.to_string());
        let mut declarer_count = 0usize;
        for doc in self.documents.values() {
            if find_token_in_doc(doc, &full_segs, false).is_some() {
                declarer_count += 1;
                if declarer_count > 1 {
                    break;
                }
            }
        }
        if declarer_count <= 1 {
            base
        } else {
            let stem = Path::new(owner_file)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("tokens");
            format!("{stem}-{base}")
        }
    }

    /// Resolve a document-level `variant` (`light`, `theme.light`, `theme.modes.light`).
    pub fn resolve_doc_variant(
        &self,
        from_file: &str,
        path: &RefPath,
    ) -> Option<(String, &DocVariantDecl)> {
        let segs = path.segments.as_slice();
        if segs.is_empty() {
            return None;
        }
        if segs.len() >= 2 {
            if let Some((target_file, target_doc)) = self.resolve_import_doc(from_file, &segs[0]) {
                if let Some(dv) = find_doc_variant_in_doc(target_doc, &segs[1..], true) {
                    return Some((target_file, dv));
                }
            }
        }
        let doc = self.documents.get(from_file)?;
        find_doc_variant_in_doc(doc, segs, false).map(|dv| (from_file.to_string(), dv))
    }

    /// Collect all document-level variants visible from `from_file` (local + public imported).
    /// Returns `(qualified_display_name, owner_file, &DocVariantDecl)`.
    pub fn collect_visible_doc_variants(
        &self,
        from_file: &str,
    ) -> Vec<(String, String, &DocVariantDecl)> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        if let Some(doc) = self.documents.get(from_file) {
            for dv in &doc.variants {
                if seen.insert((from_file.to_string(), dv.name.clone())) {
                    out.push((dv.name.clone(), from_file.to_string(), dv));
                }
            }
            for ns in &doc.namespaces {
                collect_ns_doc_variants(from_file, ns, &ns.name, false, &mut seen, &mut out);
            }
            for imp in &doc.imports {
                if let Some((imp_file, imp_doc)) = self.resolve_import_doc(from_file, &imp.namespace)
                {
                    for dv in &imp_doc.variants {
                        if dv.is_public && seen.insert((imp_file.clone(), dv.name.clone())) {
                            out.push((format!("{}.{}", imp.namespace, dv.name), imp_file.clone(), dv));
                        }
                    }
                    for ns in &imp_doc.namespaces {
                        if ns.is_public {
                            let prefix = format!("{}.{}", imp.namespace, ns.name);
                            collect_ns_doc_variants(&imp_file, ns, &prefix, true, &mut seen, &mut out);
                        }
                    }
                }
            }
        }
        out
    }

    /// Collect all declared tokens across the loaded graph with their canonical file-owned CSS
    /// variable names `(owner_file, canonical_var_name, resolved_expr)` in deterministic order
    /// (imported dependencies first, entry document last).
    pub fn collect_canonical_tokens(&self) -> Vec<(String, String, Expr)> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        for (file, doc) in &self.documents {
            if file == &self.entry {
                continue;
            }
            self.collect_doc_canonical_tokens(file, doc, true, &mut seen, &mut out);
        }
        if let Some(entry_doc) = self.documents.get(&self.entry) {
            self.collect_doc_canonical_tokens(&self.entry, entry_doc, false, &mut seen, &mut out);
        }
        out
    }

    fn collect_doc_canonical_tokens(
        &self,
        file: &str,
        doc: &Document,
        require_public: bool,
        seen: &mut BTreeSet<String>,
        out: &mut Vec<(String, String, Expr)>,
    ) {
        for tok in &doc.tokens {
            if !require_public || tok.is_public {
                let var_name = self.canonical_token_css_var(file, &[], &tok.name);
                if seen.insert(var_name.clone()) {
                    out.push((file.to_string(), var_name, self.resolve_expr(file, &tok.value)));
                }
            }
        }
        for ns in &doc.namespaces {
            if !require_public || ns.is_public {
                self.collect_ns_canonical_tokens(
                    file,
                    ns,
                    std::slice::from_ref(&ns.name),
                    require_public,
                    seen,
                    out,
                );
            }
        }
    }

    fn collect_ns_canonical_tokens(
        &self,
        file: &str,
        ns: &NamespaceDecl,
        prefix: &[String],
        require_public: bool,
        seen: &mut BTreeSet<String>,
        out: &mut Vec<(String, String, Expr)>,
    ) {
        for tok in &ns.tokens {
            if !require_public || tok.is_public {
                let var_name = self.canonical_token_css_var(file, prefix, &tok.name);
                if seen.insert(var_name.clone()) {
                    out.push((file.to_string(), var_name, self.resolve_expr(file, &tok.value)));
                }
            }
        }
        for child in &ns.namespaces {
            if !require_public || child.is_public {
                let mut next = prefix.to_vec();
                next.push(child.name.clone());
                self.collect_ns_canonical_tokens(file, child, &next, require_public, seen, out);
            }
        }
    }

    /// Collect all `token variant <combo> { ... }` blocks across the graph (dependencies first,
    /// entry document last so local overrides win cleanly in cascade order).
    pub fn collect_all_token_variants(&self) -> Vec<(String, &TokenVariantBlock)> {
        let mut out = Vec::new();
        for (file, doc) in &self.documents {
            if file == &self.entry {
                continue;
            }
            for tv in &doc.token_variants {
                out.push((file.clone(), tv));
            }
            collect_ns_token_variants(file, &doc.namespaces, &mut out);
        }
        if let Some(entry_doc) = self.documents.get(&self.entry) {
            for tv in &entry_doc.token_variants {
                out.push((self.entry.clone(), tv));
            }
            collect_ns_token_variants(&self.entry, &entry_doc.namespaces, &mut out);
        }
        out
    }

    /// Evaluate canonical tokens with a set of active global variant names applied (used by
    /// non-HTML renderers like WGSL, Brushwork, and multi-format token export).
    pub fn collect_canonical_tokens_for_variants(
        &self,
        active_variants: &BTreeSet<String>,
    ) -> Vec<(String, Expr)> {
        let mut ordered_keys: Vec<String> = Vec::new();
        let mut values: BTreeMap<String, Expr> = BTreeMap::new();
        for (_, var_name, expr) in self.collect_canonical_tokens() {
            ordered_keys.push(var_name.clone());
            values.insert(var_name, expr);
        }
        if !active_variants.is_empty() {
            for (owner_file, block) in self.collect_all_token_variants() {
                let matches = block.variant_combos.iter().any(|and_group| {
                    and_group.iter().all(|vpath| {
                        let resolved_name = self
                            .resolve_doc_variant(&owner_file, vpath)
                            .map(|(_, dv)| dv.name.as_str())
                            .unwrap_or_else(|| {
                                vpath.segments.last().map(String::as_str).unwrap_or("")
                            });
                        active_variants.contains(resolved_name)
                            || active_variants.contains(&vpath.display())
                    })
                });
                if matches {
                    for ov in &block.overrides {
                        if let Some((_, canonical_var, _)) =
                            self.resolve_token_canonical(&owner_file, &ov.target)
                        {
                            let val = self.resolve_expr(&owner_file, &ov.value);
                            if !values.contains_key(&canonical_var) {
                                ordered_keys.push(canonical_var.clone());
                            }
                            values.insert(canonical_var, val);
                        }
                    }
                }
            }
        }
        ordered_keys
            .into_iter()
            .filter_map(|k| values.remove(&k).map(|v| (k, v)))
            .collect()
    }

    /// Resolve a named `style` mixin (`baseCard`, `cyan.card`, `midnight.panelSurface`, `midnight.cyan.card`).
    pub fn resolve_style_mixin(
        &self,
        from_file: &str,
        path: &RefPath,
    ) -> Option<(String, &StyleBlock)> {
        let segs = path.segments.as_slice();
        if segs.is_empty() {
            return None;
        }
        if segs.len() >= 2 {
            if let Some((target_file, target_doc)) = self.resolve_import_doc(from_file, &segs[0]) {
                if let Some(st) = find_style_in_doc(target_doc, &segs[1..], true) {
                    return Some((target_file, st));
                }
            }
        }
        let doc = self.documents.get(from_file)?;
        find_style_in_doc(doc, segs, false).map(|s| (from_file.to_string(), s))
    }

    /// Resolve a named `trigger` (`hover`, `midnight.hovered`, `midnight.responsive.narrow`).
    pub fn resolve_trigger(
        &self,
        from_file: &str,
        path: &RefPath,
    ) -> Option<(String, &TriggerDecl)> {
        let segs = path.segments.as_slice();
        if segs.is_empty() {
            return None;
        }
        if segs.len() >= 2 {
            if let Some((target_file, target_doc)) = self.resolve_import_doc(from_file, &segs[0]) {
                if let Some(tr) = find_trigger_in_doc(target_doc, &segs[1..], true) {
                    return Some((target_file, tr));
                }
            }
        }
        let doc = self.documents.get(from_file)?;
        find_trigger_in_doc(doc, segs, false).map(|t| (from_file.to_string(), t))
    }

    /// Resolve a named `transition` preset (`wind`, `motion.wind`, `shared.motion.wind`).
    pub fn resolve_transition(
        &self,
        from_file: &str,
        path: &RefPath,
    ) -> Option<(String, &NamedTransitionDecl)> {
        let segs = path.segments.as_slice();
        if segs.is_empty() {
            return None;
        }
        if segs.len() >= 2 {
            if let Some((target_file, target_doc)) = self.resolve_import_doc(from_file, &segs[0]) {
                if let Some(tr) = find_transition_in_doc(target_doc, &segs[1..], true) {
                    return Some((target_file, tr));
                }
            }
        }
        let doc = self.documents.get(from_file)?;
        find_transition_in_doc(doc, segs, false).map(|t| (from_file.to_string(), t))
    }

    /// Collect all named transitions declared in `from_file` (top-level + local namespaces)
    /// as `(qualified_name, decl)` pairs.
    pub fn collect_local_transitions(&self, from_file: &str) -> Vec<(String, &NamedTransitionDecl)> {
        let mut out = Vec::new();
        if let Some(doc) = self.documents.get(from_file) {
            for tr in &doc.transitions {
                out.push((tr.name.clone(), tr));
            }
            for ns in &doc.namespaces {
                collect_ns_transitions(ns, &ns.name, false, &mut out);
            }
        }
        out
    }

    /// Deterministically infer a [`PropDecl`]'s type when `: type` is omitted.
    pub fn infer_prop_type(&self, from_file: &str, prop: &PropDecl) -> String {
        if let Some(ref explicit) = prop.prop_type {
            return explicit.clone();
        }
        if prop.constraint("options").is_some() {
            return "enum".to_string();
        }
        let Some(ref raw_default) = prop.default else {
            return "string".to_string();
        };
        let resolved = self.resolve_expr(from_file, raw_default);
        match resolved {
            Expr::HexColor(_) => "color".to_string(),
            Expr::Bool(_) => "bool".to_string(),
            Expr::Number(_) => "number".to_string(),
            Expr::Measurement { ref unit, .. } => {
                if unit == "deg" || unit == "rad" {
                    "angle".to_string()
                } else {
                    "number".to_string()
                }
            }
            Expr::List(ref items) if items.iter().all(|i| i.as_f64().is_some()) => {
                match items.len() {
                    2 => "vec2".to_string(),
                    3 => "vec3".to_string(),
                    _ => "list".to_string(),
                }
            }
            _ => "string".to_string(),
        }
    }

    /// Collect all tokens visible from `from_file` (local + imported public tokens, including nested namespaces)
    /// as `(css_var_name, resolved_expr)` pairs for `:root` CSS custom property emission.
    pub fn collect_visible_tokens(&self, from_file: &str) -> Vec<(String, Expr)> {
        let mut out = Vec::new();
        if let Some(doc) = self.documents.get(from_file) {
            for tok in &doc.tokens {
                out.push((tok.name.clone(), self.resolve_expr(from_file, &tok.value)));
            }
            for ns in &doc.namespaces {
                self.collect_ns_tokens(from_file, ns, &ns.name, false, &mut out);
            }
            for imp in &doc.imports {
                if let Some((imp_file, imp_doc)) = self.resolve_import_doc(from_file, &imp.namespace)
                {
                    for tok in &imp_doc.tokens {
                        if tok.is_public {
                            out.push((
                                format!("{}-{}", imp.namespace, tok.name),
                                self.resolve_expr(&imp_file, &tok.value),
                            ));
                        }
                    }
                    for ns in &imp_doc.namespaces {
                        if ns.is_public {
                            let prefix = format!("{}-{}", imp.namespace, ns.name);
                            self.collect_ns_tokens(&imp_file, ns, &prefix, true, &mut out);
                        }
                    }
                }
            }
        }
        out
    }

    fn collect_ns_tokens(
        &self,
        from_file: &str,
        ns: &NamespaceDecl,
        prefix: &str,
        require_public: bool,
        out: &mut Vec<(String, Expr)>,
    ) {
        for tok in &ns.tokens {
            if !require_public || tok.is_public {
                out.push((
                    format!("{prefix}-{}", tok.name),
                    self.resolve_expr(from_file, &tok.value),
                ));
            }
        }
        for child in &ns.namespaces {
            if !require_public || child.is_public {
                let next = format!("{prefix}-{}", child.name);
                self.collect_ns_tokens(from_file, child, &next, require_public, out);
            }
        }
    }

    /// Resolve a `component` by optional namespace + name.
    pub fn resolve_component(
        &self,
        from_file: &str,
        namespace: Option<&str>,
        name: &str,
    ) -> Option<(String, &ComponentDecl)> {
        match namespace {
            None => {
                let doc = self.documents.get(from_file)?;
                doc.components
                    .iter()
                    .find(|c| c.name == name)
                    .map(|c| (from_file.to_string(), c))
            }
            Some(ns) => {
                let (target_file, target_doc) = self.resolve_import_doc(from_file, ns)?;
                target_doc
                    .components
                    .iter()
                    .find(|c| c.is_public && c.name == name)
                    .map(|c| (target_file, c))
            }
        }
    }

    /// Recursively resolve `var(...)` references inside an [`Expr`] using `from_file`'s scope.
    pub fn resolve_expr(&self, from_file: &str, expr: &Expr) -> Expr {
        let mut depth = 0;
        self.resolve_expr_inner(from_file, expr, &mut depth)
    }

    fn resolve_expr_inner(&self, from_file: &str, expr: &Expr, depth: &mut usize) -> Expr {
        if *depth > 16 {
            return expr.clone();
        }
        match expr {
            Expr::Var(path) | Expr::Reference(path) => {
                if let Some((tok_file, tok)) = self.resolve_token(from_file, path) {
                    *depth += 1;
                    let resolved = self.resolve_expr_inner(&tok_file, &tok.value, depth);
                    *depth -= 1;
                    resolved
                } else {
                    expr.clone()
                }
            }
            Expr::Keyword(word) => {
                let path = RefPath::single(word.as_str());
                if let Some((tok_file, tok)) = self.resolve_token(from_file, &path) {
                    *depth += 1;
                    let resolved = self.resolve_expr_inner(&tok_file, &tok.value, depth);
                    *depth -= 1;
                    resolved
                } else {
                    expr.clone()
                }
            }
            Expr::FunctionCall { name, args } => Expr::FunctionCall {
                name: name.clone(),
                args: args
                    .iter()
                    .map(|a| CallArg {
                        name: a.name.clone(),
                        value: self.resolve_expr_inner(from_file, &a.value, depth),
                    })
                    .collect(),
            },
            Expr::List(items) => Expr::List(
                items
                    .iter()
                    .map(|i| self.resolve_expr_inner(from_file, i, depth))
                    .collect(),
            ),
            Expr::Map(entries) => Expr::Map(
                entries
                    .iter()
                    .map(|(k, v)| (k.clone(), self.resolve_expr_inner(from_file, v, depth)))
                    .collect(),
            ),
            Expr::Spaced(items) => Expr::Spaced(
                items
                    .iter()
                    .map(|i| self.resolve_expr_inner(from_file, i, depth))
                    .collect(),
            ),
            Expr::Comma(items) => Expr::Comma(
                items
                    .iter()
                    .map(|i| self.resolve_expr_inner(from_file, i, depth))
                    .collect(),
            ),
            Expr::Range { min, max } => Expr::Range {
                min: Box::new(self.resolve_expr_inner(from_file, min, depth)),
                max: Box::new(self.resolve_expr_inner(from_file, max, depth)),
            },
            other => other.clone(),
        }
    }

    /// Deterministically flatten a [`StyleBlock`]'s explicit `extends` chain + own declarations
    /// (zero implicit cascading — later mixins and own declarations win explicitly).
    pub fn flatten_style_block(
        &self,
        from_file: &str,
        style: &StyleBlock,
    ) -> BTreeMap<String, Expr> {
        let mut out = BTreeMap::new();
        let mut visited = BTreeSet::new();
        self.flatten_style_inner(from_file, style, &mut out, &mut visited);
        out
    }

    fn flatten_style_inner(
        &self,
        from_file: &str,
        style: &StyleBlock,
        out: &mut BTreeMap<String, Expr>,
        visited: &mut BTreeSet<String>,
    ) {
        for ext in &style.extends {
            let key = format!("{from_file}::{}", ext.display());
            if !visited.insert(key) {
                continue;
            }
            if let Some((target_file, mixin)) = self.resolve_style_mixin(from_file, ext) {
                self.flatten_style_inner(&target_file, mixin, out, visited);
            }
        }
        for decl in &style.declarations {
            out.insert(decl.name.clone(), self.resolve_expr(from_file, &decl.value));
        }
    }
}

pub fn resolve_relative_path(from_file: &str, import_path: &str) -> String {
    let base = Path::new(from_file)
        .parent()
        .unwrap_or_else(|| Path::new(""));
    normalize_path(&base.join(import_path).to_string_lossy())
}

fn find_doc_variant_in_doc<'a>(
    doc: &'a Document,
    segs: &[String],
    require_public: bool,
) -> Option<&'a DocVariantDecl> {
    if segs.len() == 1 {
        return doc
            .variants
            .iter()
            .find(|v| (!require_public || v.is_public) && v.name == segs[0]);
    }
    let ns = doc
        .namespaces
        .iter()
        .find(|n| (!require_public || n.is_public) && n.name == segs[0])?;
    find_doc_variant_in_ns(ns, &segs[1..], require_public)
}

fn find_doc_variant_in_ns<'a>(
    ns: &'a NamespaceDecl,
    segs: &[String],
    require_public: bool,
) -> Option<&'a DocVariantDecl> {
    if segs.len() == 1 {
        return ns
            .variants
            .iter()
            .find(|v| (!require_public || v.is_public) && v.name == segs[0]);
    }
    let child = ns
        .namespaces
        .iter()
        .find(|n| (!require_public || n.is_public) && n.name == segs[0])?;
    find_doc_variant_in_ns(child, &segs[1..], require_public)
}

fn collect_ns_doc_variants<'a>(
    file: &str,
    ns: &'a NamespaceDecl,
    prefix: &str,
    require_public: bool,
    seen: &mut BTreeSet<(String, String)>,
    out: &mut Vec<(String, String, &'a DocVariantDecl)>,
) {
    for dv in &ns.variants {
        if (!require_public || dv.is_public) && seen.insert((file.to_string(), dv.name.clone())) {
            out.push((format!("{prefix}.{}", dv.name), file.to_string(), dv));
        }
    }
    for child in &ns.namespaces {
        if !require_public || child.is_public {
            let next = format!("{prefix}.{}", child.name);
            collect_ns_doc_variants(file, child, &next, require_public, seen, out);
        }
    }
}

fn collect_ns_token_variants<'a>(
    file: &str,
    namespaces: &'a [NamespaceDecl],
    out: &mut Vec<(String, &'a TokenVariantBlock)>,
) {
    for ns in namespaces {
        for tv in &ns.token_variants {
            out.push((file.to_string(), tv));
        }
        collect_ns_token_variants(file, &ns.namespaces, out);
    }
}

fn find_token_in_doc<'a>(
    doc: &'a Document,
    segs: &[String],
    require_public: bool,
) -> Option<&'a TokenDecl> {
    if segs.len() == 1 {
        return doc
            .tokens
            .iter()
            .find(|t| (!require_public || t.is_public) && t.name == segs[0]);
    }
    let ns = doc
        .namespaces
        .iter()
        .find(|n| (!require_public || n.is_public) && n.name == segs[0])?;
    find_token_in_ns(ns, &segs[1..], require_public)
}

fn find_token_in_ns<'a>(
    ns: &'a NamespaceDecl,
    segs: &[String],
    require_public: bool,
) -> Option<&'a TokenDecl> {
    if segs.len() == 1 {
        return ns
            .tokens
            .iter()
            .find(|t| (!require_public || t.is_public) && t.name == segs[0]);
    }
    let child = ns
        .namespaces
        .iter()
        .find(|n| (!require_public || n.is_public) && n.name == segs[0])?;
    find_token_in_ns(child, &segs[1..], require_public)
}

fn find_style_in_doc<'a>(
    doc: &'a Document,
    segs: &[String],
    require_public: bool,
) -> Option<&'a StyleBlock> {
    if segs.len() == 1 {
        return doc
            .styles
            .iter()
            .find(|s| (!require_public || s.is_public) && s.name.as_deref() == Some(segs[0].as_str()));
    }
    let ns = doc
        .namespaces
        .iter()
        .find(|n| (!require_public || n.is_public) && n.name == segs[0])?;
    find_style_in_ns(ns, &segs[1..], require_public)
}

fn find_style_in_ns<'a>(
    ns: &'a NamespaceDecl,
    segs: &[String],
    require_public: bool,
) -> Option<&'a StyleBlock> {
    if segs.len() == 1 {
        return ns
            .styles
            .iter()
            .find(|s| (!require_public || s.is_public) && s.name.as_deref() == Some(segs[0].as_str()));
    }
    let child = ns
        .namespaces
        .iter()
        .find(|n| (!require_public || n.is_public) && n.name == segs[0])?;
    find_style_in_ns(child, &segs[1..], require_public)
}

fn find_trigger_in_doc<'a>(
    doc: &'a Document,
    segs: &[String],
    require_public: bool,
) -> Option<&'a TriggerDecl> {
    if segs.len() == 1 {
        return doc
            .triggers
            .iter()
            .find(|t| (!require_public || t.is_public) && t.name == segs[0]);
    }
    let ns = doc
        .namespaces
        .iter()
        .find(|n| (!require_public || n.is_public) && n.name == segs[0])?;
    find_trigger_in_ns(ns, &segs[1..], require_public)
}

fn find_trigger_in_ns<'a>(
    ns: &'a NamespaceDecl,
    segs: &[String],
    require_public: bool,
) -> Option<&'a TriggerDecl> {
    if segs.len() == 1 {
        return ns
            .triggers
            .iter()
            .find(|t| (!require_public || t.is_public) && t.name == segs[0]);
    }
    let child = ns
        .namespaces
        .iter()
        .find(|n| (!require_public || n.is_public) && n.name == segs[0])?;
    find_trigger_in_ns(child, &segs[1..], require_public)
}

fn find_transition_in_doc<'a>(
    doc: &'a Document,
    segs: &[String],
    require_public: bool,
) -> Option<&'a NamedTransitionDecl> {
    if segs.len() == 1 {
        return doc
            .transitions
            .iter()
            .find(|t| (!require_public || t.is_public) && t.name == segs[0]);
    }
    let ns = doc
        .namespaces
        .iter()
        .find(|n| (!require_public || n.is_public) && n.name == segs[0])?;
    find_transition_in_ns(ns, &segs[1..], require_public)
}

fn find_transition_in_ns<'a>(
    ns: &'a NamespaceDecl,
    segs: &[String],
    require_public: bool,
) -> Option<&'a NamedTransitionDecl> {
    if segs.len() == 1 {
        return ns
            .transitions
            .iter()
            .find(|t| (!require_public || t.is_public) && t.name == segs[0]);
    }
    let child = ns
        .namespaces
        .iter()
        .find(|n| (!require_public || n.is_public) && n.name == segs[0])?;
    find_transition_in_ns(child, &segs[1..], require_public)
}

fn collect_ns_transitions<'a>(
    ns: &'a NamespaceDecl,
    prefix: &str,
    require_public: bool,
    out: &mut Vec<(String, &'a NamedTransitionDecl)>,
) {
    for tr in &ns.transitions {
        if !require_public || tr.is_public {
            out.push((format!("{prefix}.{}", tr.name), tr));
        }
    }
    for child in &ns.namespaces {
        if !require_public || child.is_public {
            let next = format!("{prefix}.{}", child.name);
            collect_ns_transitions(child, &next, require_public, out);
        }
    }
}

pub fn normalize_path(path: &str) -> String {
    let mut stack: Vec<String> = Vec::new();
    let p = Path::new(path);
    let mut is_abs = false;
    for comp in p.components() {
        match comp {
            Component::RootDir => is_abs = true,
            Component::CurDir => {}
            Component::ParentDir => {
                if let Some(last) = stack.last() {
                    if last != ".." {
                        stack.pop();
                        continue;
                    }
                }
                if !is_abs {
                    stack.push("..".to_string());
                }
            }
            Component::Normal(s) => stack.push(s.to_string_lossy().to_string()),
            Component::Prefix(pre) => stack.push(pre.as_os_str().to_string_lossy().to_string()),
        }
    }
    let joined = PathBuf::from(stack.join("/")).to_string_lossy().to_string();
    if is_abs {
        format!("/{joined}")
    } else {
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsed_doc_cache_reuses_unchanged_asts_and_prunes_unrelated_entries() {
        let tokens = "public token ink = #ffffff\n";
        let leaf_a = "target html\nimport \"./tokens.pc\" as t\npublic component A { render div { text \"A\" } }\n";
        let leaf_b = "target html\nimport \"./tokens.pc\" as t\npublic component B { render div { text \"B\" } }\n";
        let showcase = "target html\nimport \"./a.pc\" as a\npublic component Showcase { render a.A }\n";

        let loader = MemoryFileLoader::default()
            .with_file("tokens.pc", tokens)
            .with_file("a.pc", leaf_a)
            .with_file("b.pc", leaf_b)
            .with_file("showcase.pc", showcase);

        let mut cache = ParsedDocCache::new();
        let candidates = vec![
            "a.pc".to_string(),
            "b.pc".to_string(),
            "showcase.pc".to_string(),
        ];

        // Editing a.pc only affects a.pc and showcase.pc (NOT b.pc!)
        let affected_a = cache.affected_entries(&["a.pc".to_string()], &candidates, &loader);
        assert_eq!(affected_a, vec!["a.pc", "showcase.pc"]);

        // Editing tokens.pc affects all 3 (showcase.pc transitively imports tokens.pc via a.pc)
        let affected_tok = cache.affected_entries(&["tokens.pc".to_string()], &candidates, &loader);
        assert_eq!(affected_tok, vec!["a.pc", "b.pc", "showcase.pc"]);

        // Loading showcase.pc now hits cache for every single file (0 new misses)
        let misses_before = cache.parse_misses();
        let g = PcGraph::load_cached("showcase.pc", &loader, &mut cache).expect("load cached");
        assert_eq!(g.documents.len(), 3);
        assert_eq!(cache.parse_misses(), misses_before);
        assert!(cache.parse_hits() >= 3);

        // Changing a.pc invalidates ONLY a.pc (1 parse miss, tokens.pc + showcase.pc hit!)
        let loader2 = MemoryFileLoader::default()
            .with_file("tokens.pc", tokens)
            .with_file(
                "a.pc",
                "target html\nimport \"./tokens.pc\" as t\npublic component A { render div { text \"A2\" } }\n",
            )
            .with_file("b.pc", leaf_b)
            .with_file("showcase.pc", showcase);
        let misses_before_edit = cache.parse_misses();
        let _ = PcGraph::load_cached("showcase.pc", &loader2, &mut cache).expect("reload");
        assert_eq!(cache.parse_misses(), misses_before_edit + 1);
    }
}
