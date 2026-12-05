//! Multi-file `.pc` dependency graph (`PcGraph`), import resolution, recursive `var(...)`
//! token resolution, and explicit zero-cascade `style extends` flattening.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use crate::ast::*;
use crate::parser::parse_document;

/// Pluggable file loader so `dotwork-pc` works both on disk (`FsFileLoader`) and in-memory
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
        let entry_norm = normalize_path(entry);
        let mut graph = PcGraph {
            entry: entry_norm.clone(),
            documents: BTreeMap::new(),
        };
        let mut visiting = BTreeSet::new();
        graph.load_recursive(&entry_norm, loader, &mut visiting)?;
        Ok(graph)
    }

    fn load_recursive(
        &mut self,
        file_path: &str,
        loader: &dyn FileLoader,
        visiting: &mut BTreeSet<String>,
    ) -> Result<(), String> {
        let key = normalize_path(file_path);
        if self.documents.contains_key(&key) {
            return Ok(());
        }
        if !visiting.insert(key.clone()) {
            return Err(format!("circular `.pc` import involving `{key}`"));
        }
        let source = loader.load_source(&key)?;
        let doc = parse_document(&source, &key)
            .map_err(|e| format!("{key}: {e}"))?;
        let imports: Vec<String> = doc
            .imports
            .iter()
            .map(|imp| loader.resolve_import(&key, &imp.path))
            .collect();
        self.documents.insert(key.clone(), doc);
        for target in imports {
            self.load_recursive(&target, loader, visiting)?;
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

    /// Resolve a token `RefPath` (`ink` or `midnight.ink`) from `from_file`.
    pub fn resolve_token(&self, from_file: &str, path: &RefPath) -> Option<(String, &TokenDecl)> {
        match path.segments.as_slice() {
            [name] => {
                let doc = self.documents.get(from_file)?;
                doc.tokens
                    .iter()
                    .find(|t| t.name == *name)
                    .map(|t| (from_file.to_string(), t))
            }
            [ns, name] => {
                let (target_file, target_doc) = self.resolve_import_doc(from_file, ns)?;
                target_doc
                    .tokens
                    .iter()
                    .find(|t| t.is_public && t.name == *name)
                    .map(|t| (target_file, t))
            }
            _ => None,
        }
    }

    /// Resolve a named `style` mixin (`baseCard` or `midnight.panelSurface`).
    pub fn resolve_style_mixin(
        &self,
        from_file: &str,
        path: &RefPath,
    ) -> Option<(String, &StyleBlock)> {
        match path.segments.as_slice() {
            [name] => {
                let doc = self.documents.get(from_file)?;
                doc.styles
                    .iter()
                    .find(|s| s.name.as_deref() == Some(name.as_str()))
                    .map(|s| (from_file.to_string(), s))
            }
            [ns, name] => {
                let (target_file, target_doc) = self.resolve_import_doc(from_file, ns)?;
                target_doc
                    .styles
                    .iter()
                    .find(|s| s.is_public && s.name.as_deref() == Some(name.as_str()))
                    .map(|s| (target_file, s))
            }
            _ => None,
        }
    }

    /// Resolve a named `trigger` (`hover` or `midnight.tap`).
    pub fn resolve_trigger(
        &self,
        from_file: &str,
        path: &RefPath,
    ) -> Option<(String, &TriggerDecl)> {
        match path.segments.as_slice() {
            [name] => {
                let doc = self.documents.get(from_file)?;
                doc.triggers
                    .iter()
                    .find(|t| t.name == *name)
                    .map(|t| (from_file.to_string(), t))
            }
            [ns, name] => {
                let (target_file, target_doc) = self.resolve_import_doc(from_file, ns)?;
                target_doc
                    .triggers
                    .iter()
                    .find(|t| t.is_public && t.name == *name)
                    .map(|t| (target_file, t))
            }
            _ => None,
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
            Expr::Var(path) => {
                if let Some((tok_file, tok)) = self.resolve_token(from_file, path) {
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
