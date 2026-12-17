//! Multi-file `.pc` dependency graph (`PcGraph`), import resolution, recursive `var(...)`
//! token resolution, and explicit zero-cascade `style extends` flattening.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::parser::parse_document;

/// Pluggable file loader so `paperclip` works both on disk (`FsFileLoader` / `PackageFileLoader`)
/// and in-memory (`MemoryFileLoader` for tests, WASM, or virtual editors).
pub trait FileLoader {
    fn load_source(&self, canonical_path: &str) -> Result<String, String>;
    fn resolve_import(&self, from_file: &str, import_path: &str) -> String {
        resolve_relative_path(from_file, import_path)
    }
    /// Fallible import resolution used by [`PcGraph`] to report actionable diagnostics (e.g.
    /// `"Did you mean ..."` for typoed package or module names). Defaults to `Ok(resolve_import)`.
    fn resolve_import_checked(
        &self,
        from_file: &str,
        import_path: &str,
    ) -> Result<String, String> {
        Ok(self.resolve_import(from_file, import_path))
    }
    /// Logical, machine-independent module identifier used as `file_id` for deterministic AST /
    /// CSS hashing (e.g. `pkg:@mothership/kit/buttons.pc`). Defaults to `normalize_path(canonical_path)`.
    fn module_id(&self, canonical_path: &str) -> String {
        normalize_path(canonical_path)
    }
    /// Optional owning package metadata when `canonical_path` belongs to a Paperclip package.
    fn package_meta(&self, _canonical_path: &str) -> Option<crate::resolver::PackageMeta> {
        None
    }
    /// Optional full resolution details (module ID, owning package, emitted JS/CSS specifiers,
    /// `package.json#exports` warnings) for an import edge.
    fn resolve_import_target(
        &self,
        _from_file: &str,
        _import_path: &str,
    ) -> Option<crate::resolver::ResolvedImportTarget> {
        None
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
    module_id: String,
    doc: Arc<Document>,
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

    /// Return the parsed [`Document`] for `canonical_path`, reusing the cached `Arc<Document>` AST
    /// when the source fingerprint `(fnv1a_64, byte_len)` matches.
    pub fn parse_cached(
        &mut self,
        canonical_path: &str,
        source: &str,
        loader: &dyn FileLoader,
    ) -> Result<&Document, String> {
        let key = normalize_path(canonical_path);
        let module_id = loader.module_id(&key);
        let fp = fnv1a_fingerprint(source);
        if self
            .entries
            .get(&key)
            .is_some_and(|e| e.fingerprint == fp && e.module_id == module_id)
        {
            self.parse_hits += 1;
            return Ok(self.entries.get(&key).expect("checked").doc.as_ref());
        }
        self.parse_misses += 1;
        let doc = Arc::new(parse_document(source, &module_id).map_err(|e| format!("{key}: {e}"))?);
        let imports: Vec<String> = doc
            .imports
            .iter()
            .map(|imp| normalize_path(&loader.resolve_import(&key, &imp.path)))
            .collect();
        self.entries.insert(
            key.clone(),
            CachedDocEntry {
                fingerprint: fp,
                module_id,
                doc,
                imports,
            },
        );
        Ok(self.entries.get(&key).expect("inserted").doc.as_ref())
    }

    /// Zero-clone `Arc<Document>` variant of [`Self::parse_cached`].
    pub fn parse_cached_arc(
        &mut self,
        canonical_path: &str,
        source: &str,
        loader: &dyn FileLoader,
    ) -> Result<Arc<Document>, String> {
        let key = normalize_path(canonical_path);
        let _ = self.parse_cached(&key, source, loader)?;
        Ok(self.entries.get(&key).expect("cached").doc.clone())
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

#[derive(Debug, Clone)]
struct TokenLoc {
    ns_indices: Vec<usize>,
    tok_idx: usize,
}

#[derive(Debug, Default)]
struct FileTokenIndex {
    all: HashMap<String, TokenLoc>,
    public: HashMap<String, TokenLoc>,
}

#[derive(Debug, Default)]
struct TokenGraphIndex {
    per_file: HashMap<String, FileTokenIndex>,
    non_pkg_declarer_counts: HashMap<String, usize>,
}

fn index_ns_tokens(
    ns: &NamespaceDecl,
    ns_path: &mut Vec<usize>,
    seg_prefix: &str,
    parent_public: bool,
    out: &mut FileTokenIndex,
) {
    let ns_public = parent_public && ns.is_public;
    for (ti, tok) in ns.tokens.iter().enumerate() {
        let key = format!("{seg_prefix}\0{}", tok.name);
        out.all.entry(key.clone()).or_insert_with(|| TokenLoc {
            ns_indices: ns_path.clone(),
            tok_idx: ti,
        });
        if ns_public && tok.is_public {
            out.public.entry(key).or_insert_with(|| TokenLoc {
                ns_indices: ns_path.clone(),
                tok_idx: ti,
            });
        }
    }
    for (ci, child) in ns.namespaces.iter().enumerate() {
        ns_path.push(ci);
        let next_prefix = format!("{seg_prefix}\0{}", child.name);
        index_ns_tokens(child, ns_path, &next_prefix, ns_public, out);
        ns_path.pop();
    }
}

fn index_doc_tokens(doc: &Document) -> FileTokenIndex {
    let mut out = FileTokenIndex::default();
    for (ti, tok) in doc.tokens.iter().enumerate() {
        out.all.entry(tok.name.clone()).or_insert(TokenLoc {
            ns_indices: Vec::new(),
            tok_idx: ti,
        });
        if tok.is_public {
            out.public.entry(tok.name.clone()).or_insert(TokenLoc {
                ns_indices: Vec::new(),
                tok_idx: ti,
            });
        }
    }
    let mut ns_path = Vec::new();
    for (ni, ns) in doc.namespaces.iter().enumerate() {
        ns_path.push(ni);
        index_ns_tokens(ns, &mut ns_path, &ns.name, true, &mut out);
        ns_path.pop();
    }
    out
}

fn resolve_token_loc<'a>(doc: &'a Document, loc: &TokenLoc) -> Option<&'a TokenDecl> {
    if loc.ns_indices.is_empty() {
        return doc.tokens.get(loc.tok_idx);
    }
    let mut ns = doc.namespaces.get(loc.ns_indices[0])?;
    for &idx in &loc.ns_indices[1..] {
        ns = ns.namespaces.get(idx)?;
    }
    ns.tokens.get(loc.tok_idx)
}

fn token_index_key(segs: &[String]) -> String {
    segs.join("\0")
}

/// Lazy, immutable derived lookup indexes attached to a [`PcGraph`].
///
/// Built on first demand via `OnceLock` and reset automatically on `Clone` or `doc_mut()` so
/// graphs stay cheap to construct while repeated token, mode, and inspection queries run in O(1).
#[derive(Debug, Default)]
pub struct GraphDerivedCache {
    token_index: OnceLock<TokenGraphIndex>,
    token_backed_variants: OnceLock<BTreeSet<(String, String)>>,
    permissive_diagnostics: OnceLock<Arc<Vec<crate::schema::Diagnostic>>>,
}

impl Clone for GraphDerivedCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

/// Multi-file parsed `.pc` dependency graph.
#[derive(Debug, Clone, Default)]
pub struct PcGraph {
    pub entry: String,
    pub documents: BTreeMap<String, Arc<Document>>,
    /// Loader-resolved import map: `(from_file_norm, import_namespace) -> target_file_norm`.
    /// Populated by `load_recursive_cached` so custom `FileLoader::resolve_import` implementations
    /// are honored by `resolve_import_doc` instead of falling back solely to relative paths.
    pub resolved_imports: BTreeMap<(String, String), String>,
    /// Full package/import resolution metadata per `(from_file_norm, import_namespace)` edge.
    pub resolved_import_targets: BTreeMap<(String, String), crate::resolver::ResolvedImportTarget>,
    /// Owning package metadata per loaded canonical file path (populated when loaded via `PackageFileLoader`).
    pub file_packages: BTreeMap<String, crate::resolver::PackageMeta>,
    /// Logical machine-independent `ModuleId` per loaded canonical file path.
    pub file_module_ids: BTreeMap<String, String>,
    #[doc(hidden)]
    pub derived: GraphDerivedCache,
}

impl PcGraph {
    /// Clone this graph pointing at a different `entry` path without deep-cloning any ASTs
    /// (shares `Arc<Document>` pointers across all loaded files).
    pub fn with_entry(&self, entry: impl Into<String>) -> Self {
        Self {
            entry: normalize_path(&entry.into()),
            documents: self.documents.clone(),
            resolved_imports: self.resolved_imports.clone(),
            resolved_import_targets: self.resolved_import_targets.clone(),
            file_packages: self.file_packages.clone(),
            file_module_ids: self.file_module_ids.clone(),
            derived: GraphDerivedCache::default(),
        }
    }

    /// Copy-on-write mutable access to a single document inside this graph, automatically
    /// invalidating lazy derived indexes so cached lookups can never go stale.
    pub fn doc_mut(&mut self, path: &str) -> Option<&mut Document> {
        self.derived = GraphDerivedCache::default();
        self.documents.get_mut(path).map(Arc::make_mut)
    }

    /// Reset lazy derived caches after direct mutations to `self.documents`.
    pub fn invalidate_derived(&mut self) {
        self.derived = GraphDerivedCache::default();
    }

    fn token_index(&self) -> &TokenGraphIndex {
        self.derived.token_index.get_or_init(|| {
            let mut per_file = HashMap::with_capacity(self.documents.len());
            let mut non_pkg_declarer_counts: HashMap<String, usize> = HashMap::new();
            for (file, doc) in &self.documents {
                let idx = index_doc_tokens(doc);
                if !self.file_packages.contains_key(file) {
                    for key in idx.all.keys() {
                        *non_pkg_declarer_counts.entry(key.clone()).or_insert(0) += 1;
                    }
                }
                per_file.insert(file.clone(), idx);
            }
            TokenGraphIndex {
                per_file,
                non_pkg_declarer_counts,
            }
        })
    }

    pub(crate) fn cached_token_backed_variants(&self) -> &BTreeSet<(String, String)> {
        self.derived.token_backed_variants.get_or_init(|| {
            let mut token_backed = BTreeSet::new();
            for (owner_file, tv) in self.collect_all_token_variants() {
                for combo in &tv.variant_combos {
                    for vpath in combo {
                        if let Some(last) = vpath.segments.last() {
                            token_backed.insert((owner_file.clone(), last.clone()));
                        }
                    }
                }
            }
            token_backed
        })
    }

    pub(crate) fn cached_permissive_diagnostics(
        &self,
        build_fn: impl FnOnce(&PcGraph) -> Vec<crate::schema::Diagnostic>,
    ) -> &Arc<Vec<crate::schema::Diagnostic>> {
        self.derived
            .permissive_diagnostics
            .get_or_init(|| Arc::new(build_fn(self)))
    }
    pub fn load_fs(entry: &Path) -> Result<Self, String> {
        let canonical = entry
            .canonicalize()
            .unwrap_or_else(|_| entry.to_path_buf());
        let loader = crate::resolver::PackageFileLoader::for_path(&canonical);
        Self::load(&canonical.to_string_lossy(), &loader)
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
            resolved_imports: BTreeMap::new(),
            resolved_import_targets: BTreeMap::new(),
            file_packages: BTreeMap::new(),
            file_module_ids: BTreeMap::new(),
            derived: GraphDerivedCache::default(),
        };
        let mut visiting = BTreeSet::new();
        graph.load_recursive_cached(&entry_norm, loader, cache, overlays, &mut visiting)?;
        Ok(graph)
    }

    /// Load multiple entry `.pc` files into a single unified [`PcGraph`], reading and parsing
    /// each file and shared transitive import at most once ($O(N)$).
    ///
    /// Returns `(graph, load_errors)` where `load_errors` holds `(entry_path, message)` for any
    /// entry that failed to load/parse, while all valid files remain present in `graph`.
    pub fn load_workspace_with(
        entries: &[String],
        loader: &dyn FileLoader,
    ) -> (Self, Vec<(String, String)>) {
        let mut cache = ParsedDocCache::new();
        Self::load_workspace_cached(entries, loader, &mut cache)
    }

    /// Cached variant of [`PcGraph::load_workspace_with`] that reuses an existing
    /// [`ParsedDocCache`] (e.g. inside `paperclip-lsp` across live editor keystrokes).
    pub fn load_workspace_cached(
        entries: &[String],
        loader: &dyn FileLoader,
        cache: &mut ParsedDocCache,
    ) -> (Self, Vec<(String, String)>) {
        let overlays = BTreeMap::new();
        let mut graph = PcGraph {
            entry: entries
                .first()
                .map(|e| normalize_path(e))
                .unwrap_or_default(),
            documents: BTreeMap::new(),
            resolved_imports: BTreeMap::new(),
            resolved_import_targets: BTreeMap::new(),
            file_packages: BTreeMap::new(),
            file_module_ids: BTreeMap::new(),
            derived: GraphDerivedCache::default(),
        };
        let mut errors = Vec::new();
        for entry in entries {
            let entry_norm = normalize_path(entry);
            let mut visiting = BTreeSet::new();
            if let Err(err) =
                graph.load_recursive_cached(&entry_norm, loader, cache, &overlays, &mut visiting)
            {
                errors.push((entry_norm, err));
            }
        }
        (graph, errors)
    }

    /// Filesystem convenience wrapper around [`PcGraph::load_workspace_with`] that anchors
    /// workspace package resolution at `project_root` and reads/parses every `.pc` file at most once.
    pub fn load_workspace_fs(
        project_root: &Path,
        entries: &[PathBuf],
    ) -> (Self, Vec<(String, String)>) {
        let canonical: Vec<PathBuf> = entries
            .iter()
            .map(|p| p.canonicalize().unwrap_or_else(|_| p.to_path_buf()))
            .collect();
        let root_canon = project_root
            .canonicalize()
            .unwrap_or_else(|_| project_root.to_path_buf());
        let loader = crate::resolver::PackageFileLoader::for_path(&root_canon);
        let entry_strs: Vec<String> = canonical
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        Self::load_workspace_with(&entry_strs, &loader)
    }

    /// Extract the reachable subgraph rooted at `entry` without touching disk or re-parsing.
    pub fn subgraph_for(&self, entry: &str) -> Option<Self> {
        let root = normalize_path(entry);
        if !self.documents.contains_key(&root) {
            return None;
        }
        let mut sub = PcGraph {
            entry: root.clone(),
            documents: BTreeMap::new(),
            resolved_imports: BTreeMap::new(),
            resolved_import_targets: BTreeMap::new(),
            file_packages: BTreeMap::new(),
            file_module_ids: BTreeMap::new(),
            derived: GraphDerivedCache::default(),
        };
        let mut stack = vec![root];
        while let Some(cur) = stack.pop() {
            if sub.documents.contains_key(&cur) {
                continue;
            }
            let Some(doc) = self.documents.get(&cur) else {
                continue;
            };
            sub.documents.insert(cur.clone(), doc.clone());
            if let Some(mid) = self.file_module_ids.get(&cur) {
                sub.file_module_ids.insert(cur.clone(), mid.clone());
            }
            if let Some(pkg) = self.file_packages.get(&cur) {
                sub.file_packages.insert(cur.clone(), pkg.clone());
            }
            for imp in &doc.imports {
                let edge = (cur.clone(), imp.namespace.clone());
                let target = if let Some(t) = self.resolved_imports.get(&edge) {
                    sub.resolved_imports.insert(edge.clone(), t.clone());
                    t.clone()
                } else {
                    normalize_path(&resolve_relative_path(&cur, &imp.path))
                };
                if let Some(info) = self.resolved_import_targets.get(&edge) {
                    sub.resolved_import_targets.insert(edge, info.clone());
                }
                if !sub.documents.contains_key(&target) {
                    stack.push(target);
                }
            }
        }
        Some(sub)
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
        if visiting.contains(&key) {
            return Err(format!("circular `.pc` import involving `{key}`"));
        }
        if self.documents.contains_key(&key) {
            return Ok(());
        }
        visiting.insert(key.clone());
        let doc = if let Some(ov) = overlays.get(&key) {
            Arc::new(ov.clone())
        } else {
            let source = loader.load_source(&key)?;
            cache.parse_cached_arc(&key, &source, loader)?
        };
        self.file_module_ids
            .insert(key.clone(), loader.module_id(&key));
        if let Some(pkg) = loader.package_meta(&key) {
            self.file_packages.insert(key.clone(), pkg);
        }
        let mut imports: Vec<(String, String, Option<crate::resolver::ResolvedImportTarget>)> =
            Vec::with_capacity(doc.imports.len());
        for imp in &doc.imports {
            let target_info = loader.resolve_import_target(&key, &imp.path);
            let target = match target_info.as_ref() {
                Some(t) => t.canonical_path.clone(),
                None => normalize_path(&loader.resolve_import_checked(&key, &imp.path)?),
            };
            imports.push((imp.namespace.clone(), target, target_info));
        }
        for (ns, target, target_info) in &imports {
            self.resolved_imports
                .insert((key.clone(), ns.clone()), target.clone());
            if let Some(info) = target_info {
                if let Some(ref pkg) = info.package {
                    self.file_packages.insert(target.clone(), pkg.clone());
                }
                self.resolved_import_targets
                    .insert((key.clone(), ns.clone()), info.clone());
            }
        }
        self.documents.insert(key.clone(), doc);
        for (_, target, _) in imports {
            self.load_recursive_cached(&target, loader, cache, overlays, visiting)?;
        }
        visiting.remove(&key);
        Ok(())
    }

    /// Resolve an import declaration to its canonical loaded file key, honoring loader-resolved
    /// package imports before falling back to relative paths.
    pub fn resolve_import_path(&self, from_file: &str, imp: &ImportDecl) -> String {
        let from_norm = normalize_path(from_file);
        if let Some(resolved) = self
            .resolved_imports
            .get(&(from_norm, imp.namespace.clone()))
        {
            return resolved.clone();
        }
        normalize_path(&resolve_relative_path(from_file, &imp.path))
    }

    /// Returns `true` when `file` belongs to a read-only external package (`node_modules`).
    pub fn is_read_only_file(&self, file: &str) -> bool {
        let norm = normalize_path(file);
        self.file_packages
            .get(&norm)
            .or_else(|| self.file_packages.get(file))
            .is_some_and(|p| p.is_read_only())
    }

    /// Effective CSS token prefix for a token owned by `owner_file`:
    /// - If `owner_file` belongs to a Paperclip package, ALWAYS use that package's own `token_prefix`
    ///   (never overwritten by the downstream consumer's `consumer_prefix`).
    /// - Otherwise, use `consumer_prefix`.
    pub fn effective_token_prefix<'a>(
        &'a self,
        owner_file: &str,
        consumer_prefix: Option<&'a str>,
    ) -> Option<&'a str> {
        let norm = normalize_path(owner_file);
        if let Some(pkg) = self
            .file_packages
            .get(&norm)
            .or_else(|| self.file_packages.get(owner_file))
        {
            return pkg.token_prefix.as_deref();
        }
        consumer_prefix
    }

    pub fn entry_doc(&self) -> Result<&Document, String> {
        self.documents
            .get(&self.entry)
            .map(Arc::as_ref)
            .ok_or_else(|| format!("entry document `{}` not loaded", self.entry))
    }

    pub fn resolve_import_doc(&self, from_file: &str, namespace: &str) -> Option<(String, &Document)> {
        let from_norm = normalize_path(from_file);
        if let Some(resolved) = self
            .resolved_imports
            .get(&(from_norm.clone(), namespace.to_string()))
        {
            if let Some(d) = self.documents.get(resolved) {
                return Some((resolved.clone(), d.as_ref()));
            }
        }
        let doc = self.documents.get(from_file).or_else(|| self.documents.get(&from_norm))?;
        let imp = doc.imports.iter().find(|i| i.namespace == namespace)?;
        let resolved = normalize_path(&resolve_relative_path(from_file, &imp.path));
        self.documents.get(&resolved).map(|d| (resolved, d.as_ref()))
    }

    /// Resolve a token `RefPath` (`ink`, `cyan.ink`, `midnight.ink`, `midnight.cyan.ink`).
    pub fn resolve_token(&self, from_file: &str, path: &RefPath) -> Option<(String, &TokenDecl)> {
        self.resolve_token_canonical(from_file, path)
            .map(|(file, _, tok)| (file, tok))
    }

    /// Resolve a reusable `type` declaration (`Border`, `ui.Border`, `t.Border`, `t.ui.Border`).
    pub fn resolve_type(&self, from_file: &str, path: &RefPath) -> Option<(String, &TypeDecl)> {
        self.resolve_type_canonical(from_file, path)
            .map(|(file, _, td)| (file, td))
    }

    /// Resolve a `type` declaration along with its canonical qualified name inside the owning file.
    pub fn resolve_type_canonical(
        &self,
        from_file: &str,
        path: &RefPath,
    ) -> Option<(String, String, &TypeDecl)> {
        let segs = path.segments.as_slice();
        if segs.is_empty() {
            return None;
        }
        if segs.len() >= 2 {
            if let Some((target_file, target_doc)) = self.resolve_import_doc(from_file, &segs[0]) {
                if let Some(td) = find_type_in_doc(target_doc, &segs[1..], true) {
                    return Some((target_file, segs[1..].join("."), td));
                }
            }
        }
        let doc = self.documents.get(from_file)?;
        find_type_in_doc(doc, segs, false).map(|td| (from_file.to_string(), segs.join("."), td))
    }

    /// Dereference top-level `TypeExpr::Named` aliases (and `Optional(Named)` unwrapping stays intact)
    /// with cycle protection, returning `(owner_file, resolved_type)`. Returns `None` on cycle or
    /// unresolved named reference.
    pub fn resolve_type_expr(&self, from_file: &str, ty: &TypeExpr) -> Option<(String, TypeExpr)> {
        let mut cur_file = from_file.to_string();
        let mut cur_ty = ty.clone();
        let mut visited: BTreeSet<(String, String)> = BTreeSet::new();
        for _ in 0..32 {
            match cur_ty {
                TypeExpr::Named { ref path } => {
                    let (owner, qname, decl) = self.resolve_type_canonical(&cur_file, path)?;
                    if !visited.insert((owner.clone(), qname)) {
                        return None;
                    }
                    cur_file = owner;
                    cur_ty = decl.ty.clone();
                }
                other => return Some((cur_file, other)),
            }
        }
        None
    }

    /// List all type paths visible from `from_file` (local, namespaced, and public imported)
    /// for "Did you mean...?" diagnostics.
    pub fn list_visible_types(&self, from_file: &str) -> Vec<String> {
        let mut out = Vec::new();
        let Some(doc) = self.documents.get(from_file) else {
            return out;
        };
        collect_types_in_doc(doc, "", false, &mut out);
        for imp in &doc.imports {
            if let Some((_, target_doc)) = self.resolve_import_doc(from_file, &imp.namespace) {
                collect_types_in_doc(target_doc, &imp.namespace, true, &mut out);
            }
        }
        out.sort();
        out.dedup();
        out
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
        let idx = self.token_index();
        // Try imported file first when len >= 2
        if segs.len() >= 2 {
            if let Some((target_file, target_doc)) = self.resolve_import_doc(from_file, &segs[0]) {
                let key = token_index_key(&segs[1..]);
                let tok = idx
                    .per_file
                    .get(&target_file)
                    .and_then(|fi| fi.public.get(&key))
                    .and_then(|loc| resolve_token_loc(target_doc, loc));
                if let Some(tok) = tok {
                    let ns_prefix = &segs[1..segs.len() - 1];
                    let canonical =
                        self.canonical_token_css_var(&target_file, ns_prefix, &tok.name);
                    return Some((target_file, canonical, tok));
                }
            }
        }
        // Otherwise look up in local file (top-level or local namespace)
        let doc = self.documents.get(from_file)?;
        let key = token_index_key(segs);
        let tok = idx
            .per_file
            .get(from_file)
            .and_then(|fi| fi.all.get(&key))
            .and_then(|loc| resolve_token_loc(doc, loc))
            .or_else(|| find_token_in_doc(doc, segs, false))?;
        let ns_prefix = &segs[..segs.len() - 1];
        let canonical = self.canonical_token_css_var(from_file, ns_prefix, &tok.name);
        Some((from_file.to_string(), canonical, tok))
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
        // Package-owned tokens must NEVER be context-dependently renamed based on what other
        // files a downstream consumer happens to load (would break parity with precompiled CSS).
        let owner_norm = normalize_path(owner_file);
        if self.file_packages.contains_key(&owner_norm)
            || self.file_packages.contains_key(owner_file)
        {
            return base;
        }
        let key = if ns_prefix.is_empty() {
            tok_name.to_string()
        } else {
            format!("{}\0{tok_name}", ns_prefix.join("\0"))
        };
        let declarer_count = self
            .token_index()
            .non_pkg_declarer_counts
            .get(&key)
            .copied()
            .unwrap_or(0);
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
        self.resolve_doc_variant_canonical(from_file, path)
            .map(|(file, _, dv)| (file, dv))
    }

    /// Resolve a `mode:` element argument (`mode: t.block` or `mode: [t.dark, t.block]`) into
    /// `(canonical_variant_id, variant_name)` pairs, returning `Err(display_path)` for any
    /// unresolved entry so schema validation can report `pc.unknown_mode`.
    pub fn resolve_mode_arg(
        &self,
        from_file: &str,
        expr: &Expr,
    ) -> Vec<Result<(String, String), String>> {
        let items: Vec<&Expr> = match expr {
            Expr::List(list) => list.iter().collect(),
            single => vec![single],
        };
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            match item {
                Expr::Reference(path) | Expr::Var(path) => {
                    if let Some((_, canonical, dv)) =
                        self.resolve_doc_variant_canonical(from_file, path)
                    {
                        out.push(Ok((canonical, dv.name.clone())));
                    } else if path.segments.len() == 1
                        && is_portable_trigger_name(&path.segments[0])
                    {
                        let n = path.segments[0].clone();
                        out.push(Ok((n.clone(), n)));
                    } else {
                        out.push(Err(path.display()));
                    }
                }
                Expr::Str(s) => {
                    let trimmed = s.trim();
                    let path = RefPath::single(trimmed);
                    if let Some((_, canonical, dv)) =
                        self.resolve_doc_variant_canonical(from_file, &path)
                    {
                        out.push(Ok((canonical, dv.name.clone())));
                    } else if !trimmed.is_empty() {
                        // Also search imported docs for a unique matching public variant name
                        let mut found = None;
                        if let Some(doc) = self.documents.get(from_file) {
                            for imp in &doc.imports {
                                let p = RefPath {
                                    segments: vec![imp.namespace.clone(), trimmed.to_string()],
                                };
                                if let Some((_, canonical, dv)) =
                                    self.resolve_doc_variant_canonical(from_file, &p)
                                {
                                    found = Some((canonical, dv.name.clone()));
                                    break;
                                }
                            }
                        }
                        if let Some(pair) = found {
                            out.push(Ok(pair));
                        } else {
                            out.push(Err(format!("\"{trimmed}\"")));
                        }
                    } else {
                        out.push(Err("\"\"".to_string()));
                    }
                }
                other => out.push(Err(format!("{other:?}"))),
            }
        }
        out
    }

    /// Resolve a document-level `variant` along with its collision-free canonical identifier
    /// `(owner_file, canonical_variant_id, &DocVariantDecl)`.
    pub fn resolve_doc_variant_canonical(
        &self,
        from_file: &str,
        path: &RefPath,
    ) -> Option<(String, String, &DocVariantDecl)> {
        let segs = path.segments.as_slice();
        if segs.is_empty() {
            return None;
        }
        if segs.len() >= 2 {
            if let Some((target_file, target_doc)) = self.resolve_import_doc(from_file, &segs[0]) {
                if let Some(dv) = find_doc_variant_in_doc(target_doc, &segs[1..], true) {
                    let ns_prefix = &segs[1..segs.len() - 1];
                    let canonical = self.canonical_doc_variant_id(&target_file, ns_prefix, &dv.name);
                    return Some((target_file, canonical, dv));
                }
            }
        }
        let doc = self.documents.get(from_file)?;
        find_doc_variant_in_doc(doc, segs, false).map(|dv| {
            let ns_prefix = &segs[..segs.len() - 1];
            let canonical = self.canonical_doc_variant_id(from_file, ns_prefix, &dv.name);
            (from_file.to_string(), canonical, dv)
        })
    }

    /// Collision-free canonical identifier for a document-level `variant` declared in `owner_file`.
    /// Uses `<ns>-<name>` (or `<name>` at top-level) whenever unambiguous across loaded docs, and
    /// disambiguates with the declaring file stem (and short path hash if stems also collide) when
    /// multiple files declare the same variant path (e.g. `theme.pc` and `density.pc` both declaring `light`).
    pub fn canonical_doc_variant_id(
        &self,
        owner_file: &str,
        ns_prefix: &[String],
        variant_name: &str,
    ) -> String {
        let base = if ns_prefix.is_empty() {
            variant_name.to_string()
        } else {
            format!("{}-{variant_name}", ns_prefix.join("-"))
        };
        let mut full_segs: Vec<String> = ns_prefix.to_vec();
        full_segs.push(variant_name.to_string());
        let mut declarers: Vec<&String> = Vec::new();
        for (file, doc) in &self.documents {
            if find_doc_variant_in_doc(doc, &full_segs, false).is_some() {
                declarers.push(file);
            }
        }
        if declarers.len() <= 1 {
            return base;
        }
        let stem = Path::new(owner_file)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("variants");
        let same_stem_count = declarers
            .iter()
            .filter(|f| {
                Path::new(f.as_str())
                    .file_stem()
                    .and_then(|s| s.to_str())
                    == Some(stem)
            })
            .count();
        if same_stem_count <= 1 {
            format!("{stem}-{base}")
        } else {
            // Deterministic FNV-1a 32-bit suffix when even file stems collide (e.g. a/theme.pc vs b/theme.pc)
            let mut h: u32 = 0x811c_9dc5;
            for b in owner_file.as_bytes() {
                h ^= u32::from(*b);
                h = h.wrapping_mul(0x0100_0193);
            }
            format!("{stem}-{h:08x}-{base}")
        }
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
        let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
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
        seen: &mut BTreeSet<(String, String)>,
        out: &mut Vec<(String, String, Expr)>,
    ) {
        for tok in &doc.tokens {
            if !require_public || tok.is_public {
                let var_name = self.canonical_token_css_var(file, &[], &tok.name);
                if seen.insert((file.to_string(), var_name.clone())) {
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
        seen: &mut BTreeSet<(String, String)>,
        out: &mut Vec<(String, String, Expr)>,
    ) {
        for tok in &ns.tokens {
            if !require_public || tok.is_public {
                let var_name = self.canonical_token_css_var(file, prefix, &tok.name);
                if seen.insert((file.to_string(), var_name.clone())) {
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

    /// Resolve a single token's value under `active_variants` (applying matching `token variant`
    /// overrides in declaration order so Studio Inspector and evaluators see live mode-remapped values).
    pub fn resolve_token_value_for_variants(
        &self,
        from_file: &str,
        path: &RefPath,
        active_variants: &BTreeSet<String>,
    ) -> Option<(String, Expr)> {
        let (tok_file, canonical_var, tok) = self.resolve_token_canonical(from_file, path)?;
        if active_variants.is_empty() {
            return Some((tok_file, tok.value.clone()));
        }
        let mut resolved: (String, Expr) = (tok_file, tok.value.clone());
        for (owner_file, block) in self.collect_all_token_variants() {
            let matches = block.variant_combos.iter().any(|and_group| {
                and_group.iter().all(|vpath| {
                    if let Some((_, canonical_id, dv)) =
                        self.resolve_doc_variant_canonical(&owner_file, vpath)
                    {
                        active_variants.contains(&canonical_id)
                            || (canonical_id == dv.name && active_variants.contains(&dv.name))
                            || active_variants.contains(&vpath.display())
                    } else {
                        let fallback = vpath.segments.last().map(String::as_str).unwrap_or("");
                        active_variants.contains(fallback)
                            || active_variants.contains(&vpath.display())
                    }
                })
            });
            if matches {
                for ov in &block.overrides {
                    if let Some((_, ov_var, _)) =
                        self.resolve_token_canonical(&owner_file, &ov.target)
                    {
                        if ov_var == canonical_var {
                            resolved = (owner_file.clone(), ov.value.clone());
                        }
                    }
                }
            }
        }
        Some(resolved)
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
                        if let Some((_, canonical_id, dv)) =
                            self.resolve_doc_variant_canonical(&owner_file, vpath)
                        {
                            active_variants.contains(&canonical_id)
                                || (canonical_id == dv.name && active_variants.contains(&dv.name))
                                || active_variants.contains(&vpath.display())
                        } else {
                            let fallback = vpath.segments.last().map(String::as_str).unwrap_or("");
                            active_variants.contains(fallback)
                                || active_variants.contains(&vpath.display())
                        }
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
        if let Some(ref te) = prop.type_expr {
            if let Some((_, resolved)) = self.resolve_type_expr(from_file, te) {
                return legacy_name_for_resolved_type(&resolved);
            }
        }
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
    /// as `(css_var_name, pc_ref_path, resolved_expr)` tuples.
    ///
    /// `css_var_name` uses `-` separators for CSS custom properties (`theme-body`), whereas
    /// `pc_ref_path` preserves dot-separated Paperclip reference paths (`theme.body`) so Designer
    /// token pickers emit valid `var(theme.body)` expressions.
    pub fn collect_visible_token_entries(&self, from_file: &str) -> Vec<(String, String, Expr)> {
        let mut out = Vec::new();
        if let Some(doc) = self.documents.get(from_file) {
            for tok in &doc.tokens {
                out.push((
                    tok.name.clone(),
                    tok.name.clone(),
                    self.resolve_expr(from_file, &tok.value),
                ));
            }
            for ns in &doc.namespaces {
                self.collect_ns_token_entries(from_file, ns, &ns.name, &ns.name, false, &mut out);
            }
            for imp in &doc.imports {
                if let Some((imp_file, imp_doc)) = self.resolve_import_doc(from_file, &imp.namespace)
                {
                    for tok in &imp_doc.tokens {
                        if tok.is_public {
                            out.push((
                                format!("{}-{}", imp.namespace, tok.name),
                                format!("{}.{}", imp.namespace, tok.name),
                                self.resolve_expr(&imp_file, &tok.value),
                            ));
                        }
                    }
                    for ns in &imp_doc.namespaces {
                        if ns.is_public {
                            let css_prefix = format!("{}-{}", imp.namespace, ns.name);
                            let ref_prefix = format!("{}.{}", imp.namespace, ns.name);
                            self.collect_ns_token_entries(
                                &imp_file,
                                ns,
                                &css_prefix,
                                &ref_prefix,
                                true,
                                &mut out,
                            );
                        }
                    }
                }
            }
        }
        out
    }

    /// Collect all tokens visible from `from_file` (local + imported public tokens, including nested namespaces)
    /// as `(css_var_name, resolved_expr)` pairs for `:root` CSS custom property emission.
    pub fn collect_visible_tokens(&self, from_file: &str) -> Vec<(String, Expr)> {
        self.collect_visible_token_entries(from_file)
            .into_iter()
            .map(|(css_name, _, expr)| (css_name, expr))
            .collect()
    }

    fn collect_ns_token_entries(
        &self,
        from_file: &str,
        ns: &NamespaceDecl,
        css_prefix: &str,
        ref_prefix: &str,
        require_public: bool,
        out: &mut Vec<(String, String, Expr)>,
    ) {
        for tok in &ns.tokens {
            if !require_public || tok.is_public {
                out.push((
                    format!("{css_prefix}-{}", tok.name),
                    format!("{ref_prefix}.{}", tok.name),
                    self.resolve_expr(from_file, &tok.value),
                ));
            }
        }
        for child in &ns.namespaces {
            if !require_public || child.is_public {
                let next_css = format!("{css_prefix}-{}", child.name);
                let next_ref = format!("{ref_prefix}.{}", child.name);
                self.collect_ns_token_entries(
                    from_file,
                    child,
                    &next_css,
                    &next_ref,
                    require_public,
                    out,
                );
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

    /// Audit Layer 2 shared `public type ...Props` contract coverage across target build profiles
    /// and their explicit `fallback` chains. Enforces the cross-paradigm wall: native UI targets
    /// (`swiftui`, `compose`) can never silently fall back to `html` / web implementations.
    pub fn check_contract_coverage(
        &self,
        target_fallbacks: &BTreeMap<String, Vec<String>>,
    ) -> Vec<ContractCoverageEntry> {
        // Index all `implements <Type>` implementations: (type_file, type_name, impl_target) -> (file, comp_name)
        let mut impls: BTreeMap<(String, String, String), (String, String)> = BTreeMap::new();
        let mut implemented_types: BTreeSet<(String, String)> = BTreeSet::new();
        for (file, doc) in &self.documents {
            let target = doc.effective_target().to_string();
            for comp in &doc.components {
                if let Some(ref c_ref) = comp.implements {
                    if let Some((t_file, td)) = self.resolve_type(file, c_ref) {
                        implemented_types.insert((t_file.clone(), td.name.clone()));
                        impls
                            .entry((t_file, td.name.clone(), target.clone()))
                            .or_insert_with(|| (file.clone(), comp.name.clone()));
                    }
                }
            }
        }

        let is_slot_field = |ty: &TypeExpr| -> bool {
            match ty {
                TypeExpr::Primitive {
                    primitive: PrimitiveType::Slot,
                } => true,
                TypeExpr::Optional { inner } => matches!(
                    inner.as_ref(),
                    TypeExpr::Primitive {
                        primitive: PrimitiveType::Slot
                    }
                ),
                _ => false,
            }
        };

        let mut report = Vec::new();
        for (t_file, doc) in &self.documents {
            for td in &doc.types {
                let TypeExpr::Record { ref fields } = td.ty else {
                    continue;
                };
                let is_contract_type = implemented_types.contains(&(t_file.clone(), td.name.clone()))
                    || td.name.ends_with("Props")
                    || fields.iter().any(|f| is_slot_field(&f.ty));
                if !is_contract_type {
                    continue;
                }
                let mut targets = BTreeMap::new();
                for (target, fallbacks) in target_fallbacks {
                    let status = if let Some((ifile, icomp)) =
                        impls.get(&(t_file.clone(), td.name.clone(), target.clone()))
                    {
                        ContractTargetStatus::Implemented {
                            file: ifile.clone(),
                            component: icomp.clone(),
                        }
                    } else if let Some((ifile, icomp)) =
                        impls.get(&(t_file.clone(), td.name.clone(), "any".to_string()))
                    {
                        ContractTargetStatus::InheritedFallback {
                            from_target: "any".to_string(),
                            file: ifile.clone(),
                            component: icomp.clone(),
                        }
                    } else {
                        let mut resolved = ContractTargetStatus::Missing;
                        let mut visited = BTreeSet::new();
                        visited.insert(target.clone());
                        let mut queue: std::collections::VecDeque<String> =
                            fallbacks.iter().cloned().collect();
                        while let Some(fb) = queue.pop_front() {
                            if is_cross_paradigm_fallback(target, &fb) {
                                resolved = ContractTargetStatus::ForbiddenFallback {
                                    attempted_fallback: fb,
                                };
                                break;
                            }
                            if !visited.insert(fb.clone()) {
                                continue;
                            }
                            if let Some((ifile, icomp)) =
                                impls.get(&(t_file.clone(), td.name.clone(), fb.clone()))
                            {
                                resolved = ContractTargetStatus::InheritedFallback {
                                    from_target: fb,
                                    file: ifile.clone(),
                                    component: icomp.clone(),
                                };
                                break;
                            }
                            if let Some(next_chain) = target_fallbacks.get(&fb) {
                                for n in next_chain {
                                    if !visited.contains(n) {
                                        queue.push_back(n.clone());
                                    }
                                }
                            }
                        }
                        resolved
                    };
                    targets.insert(target.clone(), status);
                }
                report.push(ContractCoverageEntry {
                    contract_file: t_file.clone(),
                    contract_name: td.name.clone(),
                    targets,
                });
            }
        }
        report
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

    /// Collect every [`FontDecl`] reachable from `self.entry` in deterministic import-graph order
    /// (imported files first, entry file last, deduplicated by `(owner_file, font.id)`).
    /// Non-entry files contribute their `public font` declarations; the entry file contributes all
    /// of its own `font` declarations.
    pub fn collect_fonts(&self) -> Vec<(String, &FontDecl)> {
        fn collect_ns_fonts<'a>(
            file: &str,
            namespaces: &'a [NamespaceDecl],
            require_public: bool,
            out: &mut Vec<(String, &'a FontDecl)>,
        ) {
            for ns in namespaces {
                if require_public && !ns.is_public {
                    continue;
                }
                for f in &ns.fonts {
                    if !require_public || f.is_public {
                        out.push((file.to_string(), f));
                    }
                }
                collect_ns_fonts(file, &ns.namespaces, require_public, out);
            }
        }

        fn visit<'a>(
            graph: &'a PcGraph,
            file: &str,
            is_entry: bool,
            visited: &mut BTreeSet<String>,
            out: &mut Vec<(String, &'a FontDecl)>,
        ) {
            if !visited.insert(file.to_string()) {
                return;
            }
            let Some(doc) = graph.documents.get(file) else {
                return;
            };
            for imp in &doc.imports {
                let resolved = graph.resolve_import_path(file, imp);
                visit(graph, &resolved, false, visited, out);
            }
            let require_public = !is_entry;
            for f in &doc.fonts {
                if !require_public || f.is_public {
                    out.push((file.to_string(), f));
                }
            }
            collect_ns_fonts(file, &doc.namespaces, require_public, out);
        }

        let mut visited = BTreeSet::new();
        let mut out = Vec::new();
        visit(self, &self.entry, true, &mut visited, &mut out);
        out
    }

    /// Return all import aliases declared in `from_file` in deterministic sorted order.
    pub fn imported_aliases(&self, from_file: &str) -> Vec<String> {
        let Some(doc) = self.documents.get(from_file) else {
            return Vec::new();
        };
        let mut set = BTreeSet::new();
        for imp in &doc.imports {
            set.insert(imp.namespace.clone());
        }
        set.into_iter().collect()
    }

    /// Return all top-level local namespaces declared in `from_file` in sorted order.
    pub fn local_namespaces(&self, from_file: &str) -> Vec<String> {
        let Some(doc) = self.documents.get(from_file) else {
            return Vec::new();
        };
        let mut set = BTreeSet::new();
        for ns in &doc.namespaces {
            set.insert(ns.name.clone());
        }
        set.into_iter().collect()
    }

    /// Return `true` if `name` is either an import alias or a local top-level namespace in `from_file`.
    pub fn has_namespace_or_import(&self, from_file: &str, name: &str) -> bool {
        let Some(doc) = self.documents.get(from_file) else {
            return false;
        };
        doc.imports.iter().any(|i| i.namespace == name)
            || doc.namespaces.iter().any(|ns| ns.name == name)
    }

    /// Return all visible token reference paths from `from_file` (e.g. `ink`, `cyan.ink`, `t.accent`).
    /// When `namespace_filter` is `Some(ns)`, restricts to tokens under that import alias or local namespace.
    pub fn available_tokens(&self, from_file: &str, namespace_filter: Option<&str>) -> Vec<String> {
        let Some(doc) = self.documents.get(from_file) else {
            return Vec::new();
        };
        let mut out = BTreeSet::new();
        match namespace_filter {
            Some(ns_name) => {
                if let Some((_, imp_doc)) = self.resolve_import_doc(from_file, ns_name) {
                    collect_doc_token_paths(imp_doc, Some(ns_name), true, &mut out);
                }
                if let Some(local_ns) = doc.namespaces.iter().find(|n| n.name == ns_name) {
                    collect_ns_token_paths(local_ns, ns_name, false, &mut out);
                }
            }
            None => {
                collect_doc_token_paths(doc, None, false, &mut out);
                for imp in &doc.imports {
                    if let Some((_, imp_doc)) = self.resolve_import_doc(from_file, &imp.namespace) {
                        collect_doc_token_paths(imp_doc, Some(&imp.namespace), true, &mut out);
                    }
                }
            }
        }
        out.into_iter().collect()
    }

    /// Return `true` if `path` matches a private (non-`public`) token in an imported document.
    pub fn has_private_token(&self, from_file: &str, path: &RefPath) -> bool {
        let segs = path.segments.as_slice();
        if segs.len() < 2 {
            return false;
        }
        let Some((_, target_doc)) = self.resolve_import_doc(from_file, &segs[0]) else {
            return false;
        };
        find_token_in_doc(target_doc, &segs[1..], true).is_none()
            && find_token_in_doc(target_doc, &segs[1..], false).is_some()
    }

    /// Return all visible named `style` mixin paths from `from_file`.
    /// When `namespace_filter` is `Some(ns)`, restricts to mixins under that import alias or local namespace.
    pub fn available_style_mixins(
        &self,
        from_file: &str,
        namespace_filter: Option<&str>,
    ) -> Vec<String> {
        let Some(doc) = self.documents.get(from_file) else {
            return Vec::new();
        };
        let mut out = BTreeSet::new();
        match namespace_filter {
            Some(ns_name) => {
                if let Some((_, imp_doc)) = self.resolve_import_doc(from_file, ns_name) {
                    collect_doc_style_paths(imp_doc, Some(ns_name), true, &mut out);
                }
                if let Some(local_ns) = doc.namespaces.iter().find(|n| n.name == ns_name) {
                    collect_ns_style_paths(local_ns, ns_name, false, &mut out);
                }
            }
            None => {
                collect_doc_style_paths(doc, None, false, &mut out);
                for imp in &doc.imports {
                    if let Some((_, imp_doc)) = self.resolve_import_doc(from_file, &imp.namespace) {
                        collect_doc_style_paths(imp_doc, Some(&imp.namespace), true, &mut out);
                    }
                }
            }
        }
        out.into_iter().collect()
    }

    /// Return `true` if `path` matches a private (non-`public`) style mixin in an imported document.
    pub fn has_private_style_mixin(&self, from_file: &str, path: &RefPath) -> bool {
        let segs = path.segments.as_slice();
        if segs.len() < 2 {
            return false;
        }
        let Some((_, target_doc)) = self.resolve_import_doc(from_file, &segs[0]) else {
            return false;
        };
        find_style_in_doc(target_doc, &segs[1..], true).is_none()
            && find_style_in_doc(target_doc, &segs[1..], false).is_some()
    }

    /// Return all visible component names from `from_file` (local `Comp` and imported `alias.Comp`).
    /// When `namespace_filter` is `Some(alias)`, restricts to public components from that alias.
    pub fn available_components(
        &self,
        from_file: &str,
        namespace_filter: Option<&str>,
    ) -> Vec<String> {
        let Some(doc) = self.documents.get(from_file) else {
            return Vec::new();
        };
        let mut out = BTreeSet::new();
        match namespace_filter {
            Some(alias) => {
                if let Some((_, imp_doc)) = self.resolve_import_doc(from_file, alias) {
                    for comp in &imp_doc.components {
                        if comp.is_public {
                            out.insert(format!("{alias}.{}", comp.name));
                        }
                    }
                }
            }
            None => {
                for comp in &doc.components {
                    out.insert(comp.name.clone());
                }
                for imp in &doc.imports {
                    if let Some((_, imp_doc)) = self.resolve_import_doc(from_file, &imp.namespace) {
                        for comp in &imp_doc.components {
                            if comp.is_public {
                                out.insert(format!("{}.{}", imp.namespace, comp.name));
                            }
                        }
                    }
                }
            }
        }
        out.into_iter().collect()
    }

    /// Return `true` if `name` exists in imported `alias` as a private (non-`public`) component.
    pub fn has_private_component(&self, from_file: &str, alias: &str, name: &str) -> bool {
        let Some((_, imp_doc)) = self.resolve_import_doc(from_file, alias) else {
            return false;
        };
        imp_doc
            .components
            .iter()
            .any(|c| c.name == name && !c.is_public)
    }

    /// Return all visible document-level variants from `from_file`, optionally filtered by namespace/alias.
    pub fn available_doc_variants(
        &self,
        from_file: &str,
        namespace_filter: Option<&str>,
    ) -> Vec<String> {
        let mut out = BTreeSet::new();
        for (name, _, _) in self.collect_visible_doc_variants(from_file) {
            if let Some(ns) = namespace_filter {
                if name.starts_with(&format!("{ns}.")) {
                    out.insert(name);
                }
            } else {
                out.insert(name);
            }
        }
        out.into_iter().collect()
    }

    /// Return `true` if an `override a.b.c` target path resolves to a named element or text node
    /// inside `comp`'s render tree (including nested component instances up to depth 8).
    pub fn resolve_override_path(
        &self,
        comp_file: &str,
        comp: &ComponentDecl,
        path: &[String],
    ) -> bool {
        if path.is_empty() {
            return false;
        }
        let Some(ref render) = comp.render else {
            return false;
        };
        self.match_override_in_element(comp_file, render, path, 0)
    }

    fn match_override_in_element(
        &self,
        file: &str,
        el: &ElementNode,
        remaining: &[String],
        depth: usize,
    ) -> bool {
        if remaining.is_empty() || depth > 8 {
            return false;
        }
        let mut next_slices: Vec<&[String]> = vec![remaining];
        if el.name.as_deref() == Some(remaining[0].as_str()) {
            if remaining.len() == 1 {
                return true;
            }
            next_slices.push(&remaining[1..]);
        }

        // Check nested component instance if this element resolves to a component
        if let Some((target_file, target_comp)) =
            self.resolve_component(file, el.namespace.as_deref(), &el.tag)
        {
            if let Some(ref target_root) = target_comp.render {
                for slice in &next_slices {
                    if self.match_override_in_element(&target_file, target_root, slice, depth + 1) {
                        return true;
                    }
                }
            }
        }

        for ch in &el.children {
            match ch {
                ChildNode::Element(cel) => {
                    for slice in &next_slices {
                        if self.match_override_in_element(file, cel, slice, depth) {
                            return true;
                        }
                    }
                }
                ChildNode::Text { name: Some(n), .. } => {
                    for slice in &next_slices {
                        if slice.len() == 1 && slice[0] == *n {
                            return true;
                        }
                    }
                }
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for nested in children {
                        if let ChildNode::Element(nel) = nested {
                            for slice in &next_slices {
                                if self.match_override_in_element(file, nel, slice, depth) {
                                    return true;
                                }
                            }
                        } else if let ChildNode::Text { name: Some(n), .. } = nested {
                            for slice in &next_slices {
                                if slice.len() == 1 && slice[0] == *n {
                                    return true;
                                }
                            }
                        }
                    }
                }
                ChildNode::Text { name: None, .. } => {}
            }
        }
        false
    }

    /// Collect all canonical named descendant paths inside `comp` that can be targeted by
    /// `override <path> { ... }` (e.g. `header`, `header.title`, `icon`).
    pub fn available_override_paths(&self, comp_file: &str, comp: &ComponentDecl) -> Vec<String> {
        let Some(ref render) = comp.render else {
            return Vec::new();
        };
        let mut out = BTreeSet::new();
        if let Some(ref root_name) = render.name {
            out.insert(root_name.clone());
        }
        self.collect_override_paths_in_children(comp_file, render, &[], &mut out, 0);
        out.into_iter().collect()
    }

    fn collect_override_paths_in_children(
        &self,
        file: &str,
        el: &ElementNode,
        prefix: &[String],
        out: &mut BTreeSet<String>,
        depth: usize,
    ) {
        if depth > 8 {
            return;
        }
        if let Some((target_file, target_comp)) =
            self.resolve_component(file, el.namespace.as_deref(), &el.tag)
        {
            if let Some(ref target_root) = target_comp.render {
                self.collect_override_paths_in_children(
                    &target_file,
                    target_root,
                    prefix,
                    out,
                    depth + 1,
                );
            }
        }
        for ch in &el.children {
            self.collect_override_paths_in_child(file, ch, prefix, out, depth);
        }
    }

    fn collect_override_paths_in_child(
        &self,
        file: &str,
        ch: &ChildNode,
        prefix: &[String],
        out: &mut BTreeSet<String>,
        depth: usize,
    ) {
        match ch {
            ChildNode::Element(cel) => {
                let mut next_prefix = prefix.to_vec();
                if let Some(ref n) = cel.name {
                    next_prefix.push(n.clone());
                    out.insert(next_prefix.join("."));
                }
                self.collect_override_paths_in_children(file, cel, &next_prefix, out, depth);
            }
            ChildNode::Text { name: Some(n), .. } => {
                let mut next_prefix = prefix.to_vec();
                next_prefix.push(n.clone());
                out.insert(next_prefix.join("."));
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    self.collect_override_paths_in_child(file, nested, prefix, out, depth);
                }
            }
            ChildNode::Text { name: None, .. } => {}
        }
    }

    /// Suggest the closest import alias for a misspelled `alias` in `from_file`, along with all
    /// imported aliases in scope.
    pub fn suggest_import_alias(&self, from_file: &str, alias: &str) -> (Option<String>, Vec<String>) {
        let aliases = self.imported_aliases(from_file);
        let best = crate::suggest::suggest_closest(alias, aliases.iter().map(String::as_str))
            .map(str::to_string);
        (best, aliases)
    }

    /// Suggest the closest visible token for an unresolved token `RefPath`, along with the relevant
    /// available tokens (scoped to the requested namespace/alias when known).
    pub fn suggest_token(&self, from_file: &str, path: &RefPath) -> (Option<String>, Vec<String>) {
        let query = path.display();
        let scoped = if path.segments.len() >= 2
            && self.has_namespace_or_import(from_file, &path.segments[0])
        {
            self.available_tokens(from_file, Some(&path.segments[0]))
        } else {
            self.available_tokens(from_file, None)
        };
        let best = crate::suggest::suggest_closest(&query, scoped.iter().map(String::as_str))
            .map(str::to_string);
        (best, scoped)
    }

    /// Suggest the closest visible style mixin for an unresolved `extends` path, along with the
    /// relevant available mixins.
    pub fn suggest_style_mixin(
        &self,
        from_file: &str,
        path: &RefPath,
    ) -> (Option<String>, Vec<String>) {
        let query = path.display();
        let scoped = if path.segments.len() >= 2
            && self.has_namespace_or_import(from_file, &path.segments[0])
        {
            let list = self.available_style_mixins(from_file, Some(&path.segments[0]));
            if list.is_empty() {
                self.available_style_mixins(from_file, None)
            } else {
                list
            }
        } else {
            self.available_style_mixins(from_file, None)
        };
        let best = crate::suggest::suggest_closest(&query, scoped.iter().map(String::as_str))
            .map(str::to_string);
        (best, scoped)
    }

    /// Suggest the closest visible component for an unresolved component reference, along with
    /// available components (scoped to `namespace` when it is a valid import alias).
    pub fn suggest_component(
        &self,
        from_file: &str,
        namespace: Option<&str>,
        name: &str,
    ) -> (Option<String>, Vec<String>) {
        let (query, candidates) = match namespace {
            Some(ns) if self.resolve_import_doc(from_file, ns).is_some() => (
                format!("{ns}.{name}"),
                self.available_components(from_file, Some(ns)),
            ),
            Some(ns) => (
                format!("{ns}.{name}"),
                self.available_components(from_file, None),
            ),
            None => (name.to_string(), self.available_components(from_file, None)),
        };
        let best = crate::suggest::suggest_closest(&query, candidates.iter().map(String::as_str))
            .map(str::to_string);
        (best, candidates)
    }

    /// Suggest the closest valid `override` target path on `comp`, along with all available named
    /// descendant paths.
    pub fn suggest_override_target(
        &self,
        comp_file: &str,
        comp: &ComponentDecl,
        path: &[String],
    ) -> (Option<String>, Vec<String>) {
        let available = self.available_override_paths(comp_file, comp);
        if available.is_empty() || path.is_empty() {
            return (None, available);
        }
        let query = path.join(".");
        // Direct match against canonical paths first
        if let Some(best) =
            crate::suggest::suggest_closest(&query, available.iter().map(String::as_str))
        {
            return (Some(best.to_string()), available);
        }
        // For single-segment queries like `override titl`, also match against leaf segment names
        // and map back to the canonical dotted path (e.g. `header.title`).
        if path.len() == 1 {
            let mut leaf_to_full: BTreeMap<&str, &str> = BTreeMap::new();
            for full in &available {
                let leaf = full.rsplit('.').next().unwrap_or(full.as_str());
                leaf_to_full.entry(leaf).or_insert(full.as_str());
            }
            if let Some(best_leaf) =
                crate::suggest::suggest_closest(&query, leaf_to_full.keys().copied())
            {
                if let Some(&full) = leaf_to_full.get(best_leaf) {
                    return (Some(full.to_string()), available);
                }
            }
        }
        (None, available)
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

/// Coverage status for one shared Layer 2 `contract` on one build target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ContractTargetStatus {
    /// Target has a dedicated platform-specialized component implementing the contract.
    Implemented { file: String, component: String },
    /// Target explicitly inherits a compatible fallback target's implementation (e.g. `mobile-web` → `html`).
    InheritedFallback {
        from_target: String,
        file: String,
        component: String,
    },
    /// Target attempted an illegal cross-paradigm fallback (e.g. `swiftui` → `html`).
    ForbiddenFallback { attempted_fallback: String },
    /// No specialization and no permitted fallback satisfies this contract on this target.
    Missing,
}

/// Per-contract multi-target coverage summary returned by [`PcGraph::check_contract_coverage`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractCoverageEntry {
    pub contract_file: String,
    pub contract_name: String,
    pub targets: BTreeMap<String, ContractTargetStatus>,
}

/// Returns `true` when falling back from `target` to `fallback` crosses incompatible UI paradigms
/// (e.g. `swiftui` or `compose` falling back to `html`/web, or `swiftui` ↔ `compose`).
pub fn is_cross_paradigm_fallback(target: &str, fallback: &str) -> bool {
    fn paradigm(t: &str) -> &str {
        match t {
            "html" | "web" | "desktop-web" | "mobile-web" | "react" => "web",
            "swiftui" | "ios" | "macos" => "swiftui",
            "compose" | "android" => "compose",
            other => other,
        }
    }
    paradigm(target) != paradigm(fallback)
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

fn find_type_in_doc<'a>(
    doc: &'a Document,
    segs: &[String],
    require_public: bool,
) -> Option<&'a TypeDecl> {
    if segs.len() == 1 {
        return doc
            .types
            .iter()
            .find(|t| (!require_public || t.is_public) && t.name == segs[0]);
    }
    let ns = doc
        .namespaces
        .iter()
        .find(|n| (!require_public || n.is_public) && n.name == segs[0])?;
    find_type_in_ns(ns, &segs[1..], require_public)
}

fn find_type_in_ns<'a>(
    ns: &'a NamespaceDecl,
    segs: &[String],
    require_public: bool,
) -> Option<&'a TypeDecl> {
    if segs.len() == 1 {
        return ns
            .types
            .iter()
            .find(|t| (!require_public || t.is_public) && t.name == segs[0]);
    }
    let child = ns
        .namespaces
        .iter()
        .find(|n| (!require_public || n.is_public) && n.name == segs[0])?;
    find_type_in_ns(child, &segs[1..], require_public)
}

fn collect_types_in_doc(doc: &Document, prefix: &str, require_public: bool, out: &mut Vec<String>) {
    for td in &doc.types {
        if !require_public || td.is_public {
            if prefix.is_empty() {
                out.push(td.name.clone());
            } else {
                out.push(format!("{prefix}.{}", td.name));
            }
        }
    }
    for ns in &doc.namespaces {
        if !require_public || ns.is_public {
            let next_prefix = if prefix.is_empty() {
                ns.name.clone()
            } else {
                format!("{prefix}.{}", ns.name)
            };
            collect_types_in_ns(ns, &next_prefix, require_public, out);
        }
    }
}

fn collect_types_in_ns(
    ns: &NamespaceDecl,
    prefix: &str,
    require_public: bool,
    out: &mut Vec<String>,
) {
    for td in &ns.types {
        if !require_public || td.is_public {
            out.push(format!("{prefix}.{}", td.name));
        }
    }
    for child in &ns.namespaces {
        if !require_public || child.is_public {
            let next = format!("{prefix}.{}", child.name);
            collect_types_in_ns(child, &next, require_public, out);
        }
    }
}

fn legacy_name_for_resolved_type(ty: &TypeExpr) -> String {
    match ty {
        TypeExpr::Primitive { primitive } => primitive.as_str().to_string(),
        TypeExpr::Literal { value } => match value {
            TypeLiteral::Str(_) => "string".to_string(),
            TypeLiteral::Int(_) => "int".to_string(),
            TypeLiteral::Number(_) => "number".to_string(),
            TypeLiteral::Bool(_) => "bool".to_string(),
        },
        TypeExpr::Record { .. } => "object".to_string(),
        TypeExpr::Array { .. } => "list".to_string(),
        TypeExpr::Tuple { elements } => match elements.len() {
            2 => "vec2".to_string(),
            3 => "vec3".to_string(),
            _ => "list".to_string(),
        },
        TypeExpr::Union { variants } => {
            if variants
                .iter()
                .all(|v| matches!(v, TypeExpr::Literal { value: TypeLiteral::Str(_) }))
            {
                "enum".to_string()
            } else {
                "object".to_string()
            }
        }
        TypeExpr::Optional { inner } => legacy_name_for_resolved_type(inner),
        TypeExpr::Named { path } => path.display(),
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

fn collect_doc_token_paths(
    doc: &Document,
    prefix: Option<&str>,
    require_public: bool,
    out: &mut BTreeSet<String>,
) {
    for tok in &doc.tokens {
        if !require_public || tok.is_public {
            match prefix {
                Some(p) => {
                    out.insert(format!("{p}.{}", tok.name));
                }
                None => {
                    out.insert(tok.name.clone());
                }
            }
        }
    }
    for ns in &doc.namespaces {
        if !require_public || ns.is_public {
            let ns_prefix = match prefix {
                Some(p) => format!("{p}.{}", ns.name),
                None => ns.name.clone(),
            };
            collect_ns_token_paths(ns, &ns_prefix, require_public, out);
        }
    }
}

fn collect_ns_token_paths(
    ns: &NamespaceDecl,
    prefix: &str,
    require_public: bool,
    out: &mut BTreeSet<String>,
) {
    for tok in &ns.tokens {
        if !require_public || tok.is_public {
            out.insert(format!("{prefix}.{}", tok.name));
        }
    }
    for child in &ns.namespaces {
        if !require_public || child.is_public {
            let next = format!("{prefix}.{}", child.name);
            collect_ns_token_paths(child, &next, require_public, out);
        }
    }
}

fn collect_doc_style_paths(
    doc: &Document,
    prefix: Option<&str>,
    require_public: bool,
    out: &mut BTreeSet<String>,
) {
    for st in &doc.styles {
        if !require_public || st.is_public {
            if let Some(ref name) = st.name {
                match prefix {
                    Some(p) => {
                        out.insert(format!("{p}.{name}"));
                    }
                    None => {
                        out.insert(name.clone());
                    }
                }
            }
        }
    }
    for ns in &doc.namespaces {
        if !require_public || ns.is_public {
            let ns_prefix = match prefix {
                Some(p) => format!("{p}.{}", ns.name),
                None => ns.name.clone(),
            };
            collect_ns_style_paths(ns, &ns_prefix, require_public, out);
        }
    }
}

fn collect_ns_style_paths(
    ns: &NamespaceDecl,
    prefix: &str,
    require_public: bool,
    out: &mut BTreeSet<String>,
) {
    for st in &ns.styles {
        if !require_public || st.is_public {
            if let Some(ref name) = st.name {
                out.insert(format!("{prefix}.{name}"));
            }
        }
    }
    for child in &ns.namespaces {
        if !require_public || child.is_public {
            let next = format!("{prefix}.{}", child.name);
            collect_ns_style_paths(child, &next, require_public, out);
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

    #[test]
    fn resolve_import_doc_honors_custom_file_loader_aliases() {
        struct AliasLoader(MemoryFileLoader);
        impl FileLoader for AliasLoader {
            fn load_source(&self, path: &str) -> Result<String, String> {
                self.0.load_source(path)
            }
            fn resolve_import(&self, from_file: &str, import_path: &str) -> String {
                if let Some(rest) = import_path.strip_prefix("@design/") {
                    format!("shared/{rest}")
                } else {
                    self.0.resolve_import(from_file, import_path)
                }
            }
        }

        let loader = AliasLoader(
            MemoryFileLoader::default()
                .with_file("shared/tokens.pc", "target any\npublic token accent = #6366f1\n")
                .with_file(
                    "app/page.pc",
                    "target html\nimport \"@design/tokens.pc\" as t\npublic component Page { render div { style { color: var(t.accent) } } }\n",
                ),
        );
        let graph = PcGraph::load("app/page.pc", &loader).expect("load with alias");
        let (path, doc) = graph
            .resolve_import_doc("app/page.pc", "t")
            .expect("resolve custom loader alias");
        assert_eq!(path, "shared/tokens.pc");
        assert_eq!(doc.tokens.len(), 1);
    }
}
