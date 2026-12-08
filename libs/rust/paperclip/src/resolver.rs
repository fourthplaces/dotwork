//! Target-agnostic Paperclip module & package resolver (`PackageFileLoader`).
//!
//! Resolves:
//! 1. Relative imports (`./foo.pc`, `../tokens.pc`, or extensionless `./foo`) with symlink canonicalization.
//! 2. Explicit package mounts declared in `dotwork.toml` (`[paperclip.packages]` / `[[paperclip.packages]]`)
//!    or `.dotproj/project.json` (`"packages"`).
//! 3. Zero-config `node_modules` packages (`@scope/pkg/subpath` or `pkg/subpath`) declaring either
//!    `[paperclip.package]` in `dotwork.toml` or `"paperclip"` in `package.json`.
//!
//! Every package-owned file receives a machine-independent logical [`ModuleId`] (`pkg:<name>/<rel>`)
//! so `source_id`s and scoped CSS class hashes stay byte-identical across laptops, CI, and symlinks.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{
    DotworkProjectConfig, PackageMountConfig, PackageSelfConfig, DOTWORK_CONFIG_FILENAME,
};
use crate::semantic::{normalize_path, resolve_relative_path, FileLoader};
use crate::suggest::{did_you_mean_suffix, format_available_list};

/// Mutability policy for files resolved inside an external Paperclip package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackageAccess {
    /// Local monorepo / workspace-linked package (editable with cross-package impact awareness).
    WorkspaceLink,
    /// Third-party / installed `node_modules` dependency (read-only in Studio & `graph_mutate`).
    ReadOnly,
}

/// Resolved metadata for a Paperclip package (self-package, explicit mount, or `node_modules` dep).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageMeta {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub root_dir: PathBuf,
    pub pc_dir: PathBuf,
    /// Relative path from `root_dir` to `pc_dir` (e.g. `"pc"`, or `""` when `pc_dir == root_dir`).
    pub pc_dir_rel: String,
    /// Default entry file inside `pc_dir` (e.g. `"index.pc"`).
    pub entry: String,
    /// Owner-scoped CSS custom property prefix (never overwritten by consumer `token_prefix`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_prefix: Option<String>,
    /// Compiled output directory for published packages (e.g. `"dist/pc"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swift_module: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kotlin_package: Option<String>,
    pub access: PackageAccess,
    /// Raw `package.json#exports` value (if present) for validating emitted JS/CSS subpaths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exports: Option<Value>,
}

impl PackageMeta {
    pub fn is_read_only(&self) -> bool {
        self.access == PackageAccess::ReadOnly
    }

    /// Compute the canonical machine-independent `ModuleId` for a file inside this package.
    /// Includes the semver compatibility band (`@1` for `1.x.y`, `@0.2` for `0.2.x`) when
    /// versioned so diamond dependencies (`@ui/kit@1` + `@ui/kit@2`) are 100% deterministic
    /// regardless of import order, while patch bumps never churn CSS class hashes or `source_id`s.
    pub fn module_id_for_file(&self, canonical_file: &Path) -> String {
        let rel = canonical_file
            .strip_prefix(&self.pc_dir)
            .or_else(|_| canonical_file.strip_prefix(&self.root_dir))
            .map(|p| normalize_path(&p.to_string_lossy()))
            .unwrap_or_else(|_| {
                canonical_file
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("module.pc")
                    .to_string()
            });
        let rel_clean = rel.trim_start_matches('/');
        if let Some(band) = self.version.as_deref().and_then(semver_compat_band) {
            return format!("pkg:{}@{band}/{rel_clean}", self.name);
        }
        format!("pkg:{}/{rel_clean}", self.name)
    }

    /// Build the package-relative subpath string (e.g. `"./pc/buttons.pc.tsx"`) and bare import
    /// specifier (e.g. `"@mothership/kit/pc/buttons.pc.tsx"` or `"@mothership/kit/dist/pc/buttons.pc.js"`)
    /// for a `.pc` file located at `rel_in_pc_dir` (e.g. `"buttons.pc"`).
    pub fn emitted_import_specifiers(
        &self,
        rel_in_pc_dir: &str,
    ) -> (String, String, Option<String>) {
        let rel_clean = rel_in_pc_dir.trim_start_matches('/');
        let (tsx_subpath, css_subpath) = match (self.access, self.out_dir.as_deref()) {
            (PackageAccess::ReadOnly, Some(out)) if !out.trim().is_empty() => {
                let out_clean = out.trim().trim_matches('/');
                let stem_rel = rel_clean.strip_suffix(".pc").unwrap_or(rel_clean);
                (
                    format!("./{out_clean}/{stem_rel}.pc.js"),
                    format!("./{out_clean}/{stem_rel}.pc.css"),
                )
            }
            _ => {
                let prefix = self.pc_dir_rel.trim_matches('/');
                if prefix.is_empty() {
                    (format!("./{rel_clean}.tsx"), format!("./{rel_clean}.css"))
                } else {
                    (
                        format!("./{prefix}/{rel_clean}.tsx"),
                        format!("./{prefix}/{rel_clean}.css"),
                    )
                }
            }
        };

        let react_spec = format!("{}/{}", self.name, tsx_subpath.trim_start_matches("./"));
        let css_spec = format!("{}/{}", self.name, css_subpath.trim_start_matches("./"));
        let exports_warning = self.exports.as_ref().and_then(|exp| {
            validate_package_exports(exp, &self.name, &tsx_subpath)
                .or_else(|| validate_package_exports(exp, &self.name, &css_subpath))
        });

        (react_spec, css_spec, exports_warning)
    }
}

/// Complete resolution details for a single `import "<spec>" as <ns>` edge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedImportTarget {
    /// Canonicalized normalized filesystem path used as the `PcGraph` document key.
    pub canonical_path: String,
    /// Machine-independent logical ID used for AST/CSS hashing.
    pub module_id: String,
    /// Owning package metadata when resolved inside an external/workspace package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<PackageMeta>,
    /// File path relative to the package's `pc_dir` (e.g. `"buttons.pc"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subpath: Option<String>,
    /// Emitted JS/TSX module specifier for `paperclip-html` React codegen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub react_import: Option<String>,
    /// Emitted CSS import specifier for `paperclip-html` React codegen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub css_import: Option<String>,
    /// Actionable warning when the target package's `package.json#exports` blocks the emitted subpath.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exports_warning: Option<String>,
}

/// Returns `true` when `spec` is a bare package specifier (e.g. `"@mothership/kit/buttons"`),
/// as opposed to a relative (`./`, `../`), absolute (`/`), Windows drive (`C:\`), or URL path.
pub fn is_bare_specifier(spec: &str) -> bool {
    let s = spec.trim();
    if s.is_empty()
        || s.starts_with('.')
        || s.starts_with('/')
        || s.starts_with('\\')
        || s.contains("://")
    {
        return false;
    }
    if s.len() >= 2 && s.as_bytes()[1] == b':' {
        return false;
    }
    true
}

/// Split a bare specifier into `(package_name, subpath)`:
/// - `"@mothership/kit/buttons.pc"` -> `("@mothership/kit", "buttons.pc")`
/// - `"@mothership/kit"` -> `("@mothership/kit", "")`
/// - `"ui-kit/theme"` -> `("ui-kit", "theme")`
/// - `"ui-kit"` -> `("ui-kit", "")`
pub fn split_package_specifier(spec: &str) -> Option<(String, String)> {
    let s = spec.trim();
    if !is_bare_specifier(s) {
        return None;
    }
    if s.starts_with('@') {
        let mut parts = s.splitn(3, '/');
        let scope = parts.next()?;
        let name = parts.next()?;
        if scope.len() <= 1 || name.is_empty() {
            return None;
        }
        let pkg = format!("{scope}/{name}");
        let sub = parts.next().unwrap_or("").trim_start_matches('/').to_string();
        Some((pkg, sub))
    } else {
        match s.split_once('/') {
            Some((pkg, sub)) if !pkg.is_empty() => {
                Some((pkg.to_string(), sub.trim_start_matches('/').to_string()))
            }
            None => Some((s.to_string(), String::new())),
            _ => None,
        }
    }
}

/// Check whether `subpath` (like `"./pc/buttons.pc.tsx"`) is permitted by a Node `package.json#exports`
/// field. Returns `None` if allowed, or an actionable fix hint if blocked.
pub fn validate_package_exports(exports: &Value, pkg_name: &str, subpath: &str) -> Option<String> {
    let want = if subpath.starts_with("./") {
        subpath.to_string()
    } else {
        format!("./{}", subpath.trim_start_matches('/'))
    };
    if exports_allows_subpath(exports, &want) {
        return None;
    }
    let dir_prefix = want
        .rsplit_once('/')
        .map(|(dir, _)| format!("{dir}/*"))
        .unwrap_or_else(|| "./*".to_string());
    Some(format!(
        "Package `{pkg_name}` defines `exports` in `package.json` which does not export `{want}`. Add `\"{dir_prefix}\": \"{dir_prefix}\"` to `{pkg_name}/package.json#exports`."
    ))
}

fn exports_allows_subpath(exports: &Value, want: &str) -> bool {
    match exports {
        Value::String(_) => want == ".",
        Value::Object(map) => {
            // Conditional root object (e.g. `{ "import": "./dist/index.js" }`) only exposes `"."`
            let has_subpath_keys = map.keys().any(|k| k.starts_with('.'));
            if !has_subpath_keys {
                return want == ".";
            }
            for (pattern, target) in map {
                if target.is_null() {
                    if pattern_matches(pattern, want) {
                        return false;
                    }
                    continue;
                }
                if pattern_matches(pattern, want) {
                    return true;
                }
            }
            false
        }
        _ => true,
    }
}

fn pattern_matches(pattern: &str, candidate: &str) -> bool {
    if pattern == candidate {
        return true;
    }
    if let Some((prefix, suffix)) = pattern.split_once('*') {
        return candidate.starts_with(prefix)
            && candidate.ends_with(suffix)
            && candidate.len() >= prefix.len() + suffix.len();
    }
    false
}

/// Config- and `node_modules`-aware [`FileLoader`] for Paperclip graphs, CLI builds, LSP, and Studio.
#[derive(Debug)]
pub struct PackageFileLoader {
    pub root_dir: PathBuf,
    pub resolve_node_modules: bool,
    pub module_dirs: Vec<String>,
    pub explicit_mounts: BTreeMap<String, PackageMeta>,
    pub self_package: Option<PackageMeta>,
    /// Optional security boundary: when set, resolved external packages must canonicalize inside
    /// at least one allowed root.
    pub allowed_roots: Option<Vec<PathBuf>>,
    /// Cache of canonicalized package roots -> `PackageMeta`.
    pkg_cache: RwLock<BTreeMap<PathBuf, PackageMeta>>,
    /// Tracks distinct canonical roots seen per package name to detect diamond versions.
    roots_by_name: RwLock<BTreeMap<String, BTreeSet<PathBuf>>>,
}

impl PackageFileLoader {
    /// Build a loader from a resolved [`DotworkProjectConfig`].
    pub fn from_config(cfg: &DotworkProjectConfig) -> Self {
        let root_dir = canonicalize_or_normalize(&cfg.root_dir);
        let resolve_node_modules = cfg.paperclip.resolve_node_modules.unwrap_or(true);
        let module_dirs = if cfg.paperclip.module_dirs.is_empty() {
            vec!["node_modules".to_string()]
        } else {
            cfg.paperclip.module_dirs.clone()
        };

        let mut explicit_mounts = BTreeMap::new();
        let mut pkg_cache_init = BTreeMap::new();
        let mut roots_by_name_init: BTreeMap<String, BTreeSet<PathBuf>> = BTreeMap::new();

        for mount in &cfg.paperclip.packages {
            if mount.name.trim().is_empty() || mount.path.trim().is_empty() {
                continue;
            }
            let raw_root = cfg.resolve_path(&mount.path);
            let pkg_root = canonicalize_or_normalize(&raw_root);
            if let Some(meta) =
                load_package_meta_from_dir(&pkg_root, Some(mount), PackageAccess::WorkspaceLink)
            {
                roots_by_name_init
                    .entry(meta.name.clone())
                    .or_default()
                    .insert(meta.root_dir.clone());
                pkg_cache_init.insert(meta.root_dir.clone(), meta.clone());
                explicit_mounts.insert(meta.name.clone(), meta);
            }
        }

        let self_package = load_self_package_meta(&root_dir, cfg.paperclip.package.as_ref());
        if let Some(ref sp) = self_package {
            roots_by_name_init
                .entry(sp.name.clone())
                .or_default()
                .insert(sp.root_dir.clone());
            pkg_cache_init.insert(sp.root_dir.clone(), sp.clone());
        }

        Self {
            root_dir,
            resolve_node_modules,
            module_dirs,
            explicit_mounts,
            self_package,
            allowed_roots: None,
            pkg_cache: RwLock::new(pkg_cache_init),
            roots_by_name: RwLock::new(roots_by_name_init),
        }
    }

    /// Convenience constructor: locates `dotwork.toml` (or nearest `package.json`) upward from `start`.
    pub fn for_path(start: &Path) -> Self {
        let cfg = DotworkProjectConfig::load(start);
        Self::from_config(&cfg)
    }

    /// Restrict package resolution to canonicalized paths inside `roots` (used by `dotwork-server --root`).
    pub fn with_allowed_roots(mut self, roots: Vec<PathBuf>) -> Self {
        let canon: Vec<PathBuf> = roots.iter().map(|r| canonicalize_or_normalize(r)).collect();
        self.allowed_roots = Some(canon);
        self
    }

    /// Deterministic logical module ID for a non-package file: strips `self.root_dir` from
    /// absolute paths so relative CLI invocations (`pnpm pc:check`) and absolute invocations
    /// (Vite HMR, `dotwork build`, IDE/CI) always hash identically across machines.
    fn local_module_id(&self, path_str: &str) -> String {
        let p = Path::new(path_str);
        if p.is_absolute() {
            let canon = canonicalize_or_normalize(p);
            if let Ok(rel) = canon.strip_prefix(&self.root_dir) {
                let rel_str = normalize_path(&rel.to_string_lossy());
                if !rel_str.is_empty() {
                    return rel_str;
                }
            }
        }
        normalize_path(path_str)
    }

    fn is_path_allowed(&self, canonical_path: &Path) -> bool {
        let Some(ref roots) = self.allowed_roots else {
            return true;
        };
        roots.iter().any(|r| canonical_path.starts_with(r))
    }

    fn register_package(&self, meta: &PackageMeta) {
        if let Ok(mut cache) = self.pkg_cache.write() {
            cache.insert(meta.root_dir.clone(), meta.clone());
        }
        if let Ok(mut by_name) = self.roots_by_name.write() {
            by_name
                .entry(meta.name.clone())
                .or_default()
                .insert(meta.root_dir.clone());
        }
    }

    /// Look up the owning [`PackageMeta`] for any canonical file path (checking explicit mounts,
    /// self-package, previously resolved packages, and ancestor `dotwork.toml`/`package.json`).
    pub fn owning_package_for_path(&self, canonical_path: &Path) -> Option<PackageMeta> {
        let canon = canonicalize_or_normalize(canonical_path);
        // Prefer the most specific (deepest) cached package root containing `canon`.
        if let Ok(cache) = self.pkg_cache.read() {
            let mut best: Option<&PackageMeta> = None;
            for (root, meta) in cache.iter() {
                if canon.starts_with(root)
                    && best.is_none_or(|b| root.as_os_str().len() > b.root_dir.as_os_str().len())
                {
                    best = Some(meta);
                }
            }
            if let Some(meta) = best {
                return Some(meta.clone());
            }
        }
        // Walk upward to see if `canon` lives inside a self-declared Paperclip package.
        let mut dir = if canon.is_file() {
            canon.parent()?.to_path_buf()
        } else {
            canon.clone()
        };
        loop {
            if dir.join("package.json").is_file() || dir.join(DOTWORK_CONFIG_FILENAME).is_file() {
                let in_node_modules = dir
                    .components()
                    .any(|c| c.as_os_str() == "node_modules");
                let access = if in_node_modules {
                    PackageAccess::ReadOnly
                } else {
                    PackageAccess::WorkspaceLink
                };
                if let Some(meta) = load_package_meta_if_paperclip(&dir, access) {
                    self.register_package(&meta);
                    return Some(meta);
                }
                // Stop at package boundary when inside node_modules.
                if in_node_modules {
                    return None;
                }
            }
            if !dir.pop() {
                break;
            }
        }
        None
    }

    /// Resolve a package by bare name starting from `from_file`'s directory.
    pub fn resolve_package(&self, from_file: &str, pkg_name: &str) -> Option<PackageMeta> {
        // 1. Explicit `[paperclip.packages]` mount
        if let Some(meta) = self.explicit_mounts.get(pkg_name) {
            if self.is_path_allowed(&meta.root_dir) {
                return Some(meta.clone());
            }
            return None;
        }
        // 2. Self-package import (e.g. a kit's own showcase/test importing its own package name)
        if let Some(ref sp) = self.self_package {
            if sp.name == pkg_name && self.is_path_allowed(&sp.root_dir) {
                return Some(sp.clone());
            }
        }
        // 3. Importer-relative `node_modules` walk
        if !self.resolve_node_modules {
            return None;
        }
        let start_dir = Path::new(from_file)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.root_dir.clone());

        let mut dir = canonicalize_or_normalize(&start_dir);
        loop {
            for mod_dir_name in &self.module_dirs {
                let candidate = dir.join(mod_dir_name).join(pkg_name);
                if candidate.exists() {
                    let canon = canonicalize_or_normalize(&candidate);
                    if !self.is_path_allowed(&canon) {
                        continue;
                    }
                    // Detect workspace/file symlink pointing outside `node_modules` -> WorkspaceLink!
                    let access = detect_package_access(&candidate, &canon);
                    if let Some(meta) = load_package_meta_from_dir(&canon, None, access) {
                        self.register_package(&meta);
                        return Some(meta);
                    }
                }
            }
            if !dir.pop() {
                break;
            }
        }
        None
    }

    /// Resolve an import specifier from `from_file` into full [`ResolvedImportTarget`] metadata.
    pub fn resolve_import_full(
        &self,
        from_file: &str,
        import_path: &str,
    ) -> Option<ResolvedImportTarget> {
        let trimmed = import_path.trim();
        if trimmed.is_empty() {
            return None;
        }

        if let Some((pkg_name, subpath)) = split_package_specifier(trimmed) {
            let pkg = self.resolve_package(from_file, &pkg_name)?;
            let target_file = resolve_subpath_in_package(&pkg, &subpath)?;
            let canon = canonicalize_or_normalize(&target_file);
            if !self.is_path_allowed(&canon) {
                return None;
            }
            let rel_in_pc_dir = canon
                .strip_prefix(&pkg.pc_dir)
                .or_else(|_| canon.strip_prefix(&pkg.root_dir))
                .map(|p| normalize_path(&p.to_string_lossy()))
                .unwrap_or_else(|_| subpath.clone());
            let (react_import, css_import, exports_warning) =
                pkg.emitted_import_specifiers(&rel_in_pc_dir);
            let module_id = pkg.module_id_for_file(&canon);
            return Some(ResolvedImportTarget {
                canonical_path: normalize_path(&canon.to_string_lossy()),
                module_id,
                package: Some(pkg),
                subpath: Some(rel_in_pc_dir),
                react_import: Some(react_import),
                css_import: Some(css_import),
                exports_warning,
            });
        }

        // Relative or absolute local import (with optional extensionless fallback).
        // Canonicalize symlinks when inside a Paperclip package so relative imports inside a kit
        // deduplicate with bare `@scope/pkg` symlink imports, while preserving caller URI prefixes
        // (e.g. macOS `/var/folders/...` in LSP clients) for non-package relative imports.
        let raw_resolved = resolve_relative_path(from_file, trimmed);
        let target_path = resolve_local_pc_file(Path::new(&raw_resolved))
            .unwrap_or_else(|| PathBuf::from(&raw_resolved));
        if self.allowed_roots.is_some() {
            let check_canon = canonicalize_or_normalize(&target_path);
            if !self.is_path_allowed(&check_canon) {
                return None;
            }
        }
        let owning_pkg = if target_path.exists() {
            self.owning_package_for_path(&target_path)
        } else {
            None
        };
        let canon = if owning_pkg.is_some() && target_path.exists() {
            canonicalize_or_normalize(&target_path)
        } else {
            PathBuf::from(normalize_path(&target_path.to_string_lossy()))
        };
        let canon_str = normalize_path(&canon.to_string_lossy());
        let module_id = match &owning_pkg {
            Some(pkg) => pkg.module_id_for_file(&canon),
            None => self.local_module_id(&canon_str),
        };
        Some(ResolvedImportTarget {
            canonical_path: canon_str,
            module_id,
            package: owning_pkg,
            subpath: None,
            react_import: None,
            css_import: None,
            exports_warning: None,
        })
    }

    /// O(direct dependencies) discovery of all Paperclip packages available to this project:
    /// explicit `[paperclip.packages]` mounts + direct `dependencies`/`devDependencies` in the
    /// nearest `package.json` that declare `dotwork.toml` or `package.json#paperclip`.
    pub fn discover_direct_packages(&self) -> Vec<PackageMeta> {
        let mut out: BTreeMap<String, PackageMeta> = BTreeMap::new();
        for (name, meta) in &self.explicit_mounts {
            if self.is_path_allowed(&meta.root_dir) {
                out.insert(name.clone(), meta.clone());
            }
        }
        if !self.resolve_node_modules {
            return out.into_values().collect();
        }
        if let Some(pkg_json_path) = find_nearest_package_json(&self.root_dir) {
            if let Ok(text) = fs::read_to_string(&pkg_json_path) {
                if let Ok(val) = serde_json::from_str::<Value>(&text) {
                    let from_anchor = pkg_json_path.to_string_lossy().into_owned();
                    for section in ["dependencies", "devDependencies", "peerDependencies"] {
                        if let Some(obj) = val.get(section).and_then(Value::as_object) {
                            for dep_name in obj.keys() {
                                if out.contains_key(dep_name) {
                                    continue;
                                }
                                if let Some(meta) = self.resolve_package(&from_anchor, dep_name) {
                                    // Only include deps that explicitly opt in as Paperclip packages
                                    // (have `dotwork.toml` or `package.json#paperclip`).
                                    if is_opt_in_paperclip_package(&meta.root_dir) {
                                        out.insert(dep_name.clone(), meta);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        out.into_values().collect()
    }

    /// List all `.pc` files inside a discovered package's `pc_dir` along with their bare import
    /// specifier (e.g. `"@mothership/kit/buttons"`).
    pub fn list_package_pc_files(pkg: &PackageMeta) -> Vec<(PathBuf, String)> {
        let mut files = Vec::new();
        collect_pc_files_rec(&pkg.pc_dir, &mut files);
        files.sort();
        files
            .into_iter()
            .filter_map(|abs| {
                let rel = abs.strip_prefix(&pkg.pc_dir).ok()?;
                let rel_str = normalize_path(&rel.to_string_lossy());
                let stem_spec = rel_str.strip_suffix(".pc").unwrap_or(&rel_str);
                let import_spec = format!("{}/{}", pkg.name, stem_spec.trim_start_matches('/'));
                Some((abs, import_spec))
            })
            .collect()
    }
}

impl FileLoader for PackageFileLoader {
    fn load_source(&self, canonical_path: &str) -> Result<String, String> {
        if self.allowed_roots.is_some() {
            let canon = canonicalize_or_normalize(Path::new(canonical_path));
            if !self.is_path_allowed(&canon) {
                return Err(format!(
                    "import path `{canonical_path}` is outside allowed workspace roots"
                ));
            }
        }
        fs::read_to_string(canonical_path)
            .map_err(|e| format!("failed to read `{canonical_path}`: {e}"))
    }

    fn resolve_import(&self, from_file: &str, import_path: &str) -> String {
        if let Some(target) = self.resolve_import_full(from_file, import_path) {
            return target.canonical_path;
        }
        resolve_relative_path(from_file, import_path)
    }

    fn resolve_import_checked(
        &self,
        from_file: &str,
        import_path: &str,
    ) -> Result<String, String> {
        if let Some(target) = self.resolve_import_full(from_file, import_path) {
            return Ok(target.canonical_path);
        }
        if self.allowed_roots.is_some() && split_package_specifier(import_path).is_none() {
            let raw_resolved = resolve_relative_path(from_file, import_path.trim());
            let target_path = resolve_local_pc_file(Path::new(&raw_resolved))
                .unwrap_or_else(|| PathBuf::from(&raw_resolved));
            let check_canon = canonicalize_or_normalize(&target_path);
            if !self.is_path_allowed(&check_canon) {
                return Err(format!(
                    "import `{import_path}` resolves outside allowed workspace roots"
                ));
            }
        }
        if let Some((pkg_name, subpath)) = split_package_specifier(import_path) {
            if let Some(pkg) = self.resolve_package(from_file, &pkg_name) {
                if !is_opt_in_paperclip_package(&pkg.root_dir)
                    && !self.explicit_mounts.contains_key(&pkg_name)
                {
                    return Err(format!(
                        "Package `{pkg_name}` has no Paperclip module `{subpath}` (missing `dotwork.toml` `[paperclip.package]` or `package.json` `\"paperclip\"` config)."
                    ));
                }
                let available: Vec<String> = Self::list_package_pc_files(&pkg)
                    .into_iter()
                    .filter_map(|(_, spec)| {
                        spec.strip_prefix(&format!("{pkg_name}/"))
                            .map(str::to_string)
                    })
                    .collect();
                let want = if subpath.is_empty() {
                    pkg.entry.clone()
                } else {
                    subpath.strip_suffix(".pc").unwrap_or(&subpath).to_string()
                };
                let suggestion = did_you_mean_suffix(&want, &available);
                let avail_str = if available.is_empty() {
                    String::new()
                } else {
                    format!(" Available modules: {}.", format_available_list(&available, 8))
                };
                return Err(format!(
                    "Module `{want}` not found in Paperclip package `{pkg_name}` (imported by `{from_file}`).{suggestion}{avail_str}"
                ));
            }
            let available_pkgs: Vec<String> = self
                .discover_direct_packages()
                .into_iter()
                .map(|p| p.name)
                .collect();
            let suggestion = did_you_mean_suffix(&pkg_name, &available_pkgs);
            let avail_str = if available_pkgs.is_empty() {
                String::new()
            } else {
                format!(
                    " Available Paperclip packages: {}.",
                    format_available_list(&available_pkgs, 8)
                )
            };
            return Err(format!(
                "Cannot resolve Paperclip package `{pkg_name}` (imported by `{from_file}`).{suggestion}{avail_str}"
            ));
        }
        Ok(resolve_relative_path(from_file, import_path))
    }

    fn module_id(&self, canonical_path: &str) -> String {
        let p = Path::new(canonical_path);
        if let Some(pkg) = self.owning_package_for_path(p) {
            let canon = canonicalize_or_normalize(p);
            return pkg.module_id_for_file(&canon);
        }
        self.local_module_id(canonical_path)
    }

    fn package_meta(&self, canonical_path: &str) -> Option<PackageMeta> {
        self.owning_package_for_path(Path::new(canonical_path))
    }

    fn resolve_import_target(
        &self,
        from_file: &str,
        import_path: &str,
    ) -> Option<ResolvedImportTarget> {
        self.resolve_import_full(from_file, import_path)
    }
}

/// Extract the semver compatibility band from a package version (`"1.2.3"` -> `"1"`,
/// `"2.0.0-rc.1"` -> `"2"`, `"0.2.4"` -> `"0.2"`, `"0.0.3"` -> `"0.0.3"`).
fn semver_compat_band(version: &str) -> Option<String> {
    let core = version
        .trim()
        .trim_start_matches('v')
        .split(['-', '+'])
        .next()?
        .trim();
    if core.is_empty() {
        return None;
    }
    let mut parts = core.split('.');
    let major = parts.next()?.trim();
    if major.is_empty() || !major.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if major != "0" {
        return Some(major.to_string());
    }
    let minor = parts.next().map(str::trim).filter(|s| !s.is_empty());
    let patch = parts.next().map(str::trim).filter(|s| !s.is_empty());
    match (minor, patch) {
        (Some("0"), Some(p)) => Some(format!("0.0.{p}")),
        (Some(m), _) => Some(format!("0.{m}")),
        (None, _) => Some("0".to_string()),
    }
}

fn canonicalize_or_normalize(p: &Path) -> PathBuf {
    fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(normalize_path(&p.to_string_lossy())))
}

fn detect_package_access(link_path: &Path, canonical_path: &Path) -> PackageAccess {
    let is_symlink = fs::symlink_metadata(link_path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    let canon_in_node_modules = canonical_path
        .components()
        .any(|c| c.as_os_str() == "node_modules");
    if is_symlink && !canon_in_node_modules {
        PackageAccess::WorkspaceLink
    } else if !canon_in_node_modules {
        PackageAccess::WorkspaceLink
    } else {
        PackageAccess::ReadOnly
    }
}

fn resolve_local_pc_file(base: &Path) -> Option<PathBuf> {
    if base.is_file() {
        return Some(base.to_path_buf());
    }
    if base.extension().is_none() {
        let with_ext = base.with_extension("pc");
        if with_ext.is_file() {
            return Some(with_ext);
        }
        let idx = base.join("index.pc");
        if idx.is_file() {
            return Some(idx);
        }
    }
    None
}

fn resolve_subpath_in_package(pkg: &PackageMeta, subpath: &str) -> Option<PathBuf> {
    let clean = subpath.trim().trim_start_matches('/');
    if clean.is_empty() {
        let entry = pkg.pc_dir.join(&pkg.entry);
        return entry.is_file().then_some(entry);
    }
    // 1. Inside `pkg.pc_dir` (exact, + `.pc`, + `/index.pc`)
    let in_pc = pkg.pc_dir.join(clean);
    if let Some(found) = resolve_local_pc_file(&in_pc) {
        return Some(found);
    }
    // 2. Fallback relative to `pkg.root_dir` (supports `@mothership/kit/pc/buttons.pc` as well as `@mothership/kit/buttons`)
    let in_root = pkg.root_dir.join(clean);
    if let Some(found) = resolve_local_pc_file(&in_root) {
        return Some(found);
    }
    None
}

fn find_nearest_package_json(start: &Path) -> Option<PathBuf> {
    let mut dir = if start.is_file() {
        start.parent()?.to_path_buf()
    } else {
        start.to_path_buf()
    };
    loop {
        let cand = dir.join("package.json");
        if cand.is_file() {
            return Some(cand);
        }
        if !dir.pop() {
            return None;
        }
    }
}

fn is_opt_in_paperclip_package(pkg_root: &Path) -> bool {
    let toml_path = pkg_root.join(DOTWORK_CONFIG_FILENAME);
    if toml_path.is_file() {
        let cfg = DotworkProjectConfig::load(&toml_path);
        if cfg.paperclip.package.is_some() {
            return true;
        }
    }
    if let Ok(text) = fs::read_to_string(pkg_root.join("package.json")) {
        if let Ok(val) = serde_json::from_str::<Value>(&text) {
            if val.get("paperclip").is_some_and(|v| !v.is_null()) {
                return true;
            }
        }
    }
    false
}

fn load_self_package_meta(
    root_dir: &Path,
    toml_self: Option<&PackageSelfConfig>,
) -> Option<PackageMeta> {
    if toml_self.is_some() {
        return load_package_meta_from_dir(root_dir, None, PackageAccess::WorkspaceLink);
    }
    // Also check if `root_dir/package.json` explicitly declares `"paperclip"`
    let pkg_json = root_dir.join("package.json");
    if let Ok(text) = fs::read_to_string(&pkg_json) {
        if let Ok(val) = serde_json::from_str::<Value>(&text) {
            if val.get("paperclip").is_some_and(|v| !v.is_null()) {
                return load_package_meta_from_dir(root_dir, None, PackageAccess::WorkspaceLink);
            }
        }
    }
    None
}

fn load_package_meta_if_paperclip(pkg_root: &Path, access: PackageAccess) -> Option<PackageMeta> {
    if !is_opt_in_paperclip_package(pkg_root) {
        return None;
    }
    load_package_meta_from_dir(pkg_root, None, access)
}

fn load_package_meta_from_dir(
    pkg_root: &Path,
    mount_override: Option<&PackageMountConfig>,
    default_access: PackageAccess,
) -> Option<PackageMeta> {
    if !pkg_root.is_dir() {
        return None;
    }
    let canon_root = canonicalize_or_normalize(pkg_root);

    // 1. Read package.json if present
    let mut pkg_json_name: Option<String> = None;
    let mut version: Option<String> = None;
    let mut exports: Option<Value> = None;
    let mut json_pc: PackageSelfConfig = PackageSelfConfig::default();

    if let Ok(text) = fs::read_to_string(canon_root.join("package.json")) {
        if let Ok(val) = serde_json::from_str::<Value>(&text) {
            pkg_json_name = val.get("name").and_then(Value::as_str).map(str::to_string);
            version = val
                .get("version")
                .and_then(Value::as_str)
                .map(str::to_string);
            exports = val.get("exports").cloned();
            if let Some(pc_val) = val.get("paperclip") {
                if let Ok(parsed) = serde_json::from_value::<PackageSelfConfig>(pc_val.clone()) {
                    json_pc = parsed;
                }
            }
        }
    }

    // 2. Read dotwork.toml if present in package root
    let mut toml_pc = PackageSelfConfig::default();
    let mut toml_top_token_prefix: Option<String> = None;
    let mut toml_first_dir: Option<String> = None;
    let toml_path = canon_root.join(DOTWORK_CONFIG_FILENAME);
    if toml_path.is_file() {
        let cfg = DotworkProjectConfig::load(&toml_path);
        toml_top_token_prefix = cfg.paperclip.token_prefix.clone();
        toml_first_dir = cfg.paperclip.dirs.first().cloned();
        if let Some(p) = cfg.paperclip.package {
            toml_pc = p;
        }
    }

    let name = mount_override
        .map(|m| m.name.clone())
        .or(toml_pc.name)
        .or(json_pc.name)
        .or(pkg_json_name)
        .or_else(|| {
            canon_root
                .file_name()
                .and_then(|s| s.to_str())
                .map(str::to_string)
        })?;

    let dir_rel_opt = mount_override
        .and_then(|m| m.dir.clone())
        .or(toml_pc.dir)
        .or(json_pc.dir)
        .or(toml_first_dir)
        .or_else(|| {
            if canon_root.join("pc").is_dir() {
                Some("pc".to_string())
            } else {
                None
            }
        });

    let pc_dir_rel = dir_rel_opt
        .as_deref()
        .map(|s| s.trim().trim_matches('/').to_string())
        .filter(|s| !s.is_empty() && s != ".")
        .unwrap_or_default();

    let pc_dir = if pc_dir_rel.is_empty() {
        canon_root.clone()
    } else {
        canonicalize_or_normalize(&canon_root.join(&pc_dir_rel))
    };

    let entry = toml_pc
        .entry
        .or(json_pc.entry)
        .unwrap_or_else(|| "index.pc".to_string());

    let token_prefix = mount_override
        .and_then(|m| m.token_prefix.clone())
        .or(toml_pc.token_prefix)
        .or(json_pc.token_prefix)
        .or(toml_top_token_prefix);

    let out_dir = mount_override
        .and_then(|m| m.out_dir.clone())
        .or(toml_pc.out_dir)
        .or(json_pc.out_dir);

    let swift_module = mount_override
        .and_then(|m| m.swift_module.clone())
        .or(toml_pc.swift_module)
        .or(json_pc.swift_module);

    let kotlin_package = mount_override
        .and_then(|m| m.kotlin_package.clone())
        .or(toml_pc.kotlin_package)
        .or(json_pc.kotlin_package);

    let access = match mount_override.and_then(|m| m.read_only) {
        Some(true) => PackageAccess::ReadOnly,
        Some(false) => PackageAccess::WorkspaceLink,
        None => default_access,
    };

    Some(PackageMeta {
        name,
        version,
        root_dir: canon_root,
        pc_dir,
        pc_dir_rel,
        entry,
        token_prefix,
        out_dir,
        swift_module,
        kotlin_package,
        access,
        exports,
    })
}

fn collect_pc_files_rec(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for ent in entries.flatten() {
        let p = ent.path();
        if p.is_dir() {
            if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                if name == "node_modules" || name.starts_with('.') {
                    continue;
                }
            }
            collect_pc_files_rec(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("pc") {
            out.push(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn splits_scoped_and_unscoped_package_specifiers() {
        assert_eq!(
            split_package_specifier("@mothership/kit/buttons.pc"),
            Some(("@mothership/kit".to_string(), "buttons.pc".to_string()))
        );
        assert_eq!(
            split_package_specifier("@mothership/kit/nested/buttons"),
            Some((
                "@mothership/kit".to_string(),
                "nested/buttons".to_string()
            ))
        );
        assert_eq!(
            split_package_specifier("@mothership/kit"),
            Some(("@mothership/kit".to_string(), String::new()))
        );
        assert_eq!(
            split_package_specifier("ui-kit/theme"),
            Some(("ui-kit".to_string(), "theme".to_string()))
        );
        assert_eq!(split_package_specifier("./buttons.pc"), None);
        assert_eq!(split_package_specifier("../theme.pc"), None);
        assert_eq!(split_package_specifier("/abs/path.pc"), None);
    }

    #[test]
    fn validates_package_json_exports_patterns() {
        let strict = json!({
            ".": "./src/index.ts",
            "./theme.css": "./pc/theme.pc.css"
        });
        assert!(validate_package_exports(&strict, "@mothership/kit", "./pc/buttons.pc.tsx").is_some());
        assert!(validate_package_exports(&strict, "@mothership/kit", "./theme.css").is_none());

        let wildcard = json!({
            ".": "./src/index.ts",
            "./pc/*": "./pc/*"
        });
        assert!(
            validate_package_exports(&wildcard, "@mothership/kit", "./pc/buttons.pc.tsx").is_none()
        );
        assert!(
            validate_package_exports(&wildcard, "@mothership/kit", "./pc/theme.pc.css").is_none()
        );
    }

    #[test]
    fn absolute_and_relative_project_paths_share_identical_module_id() {
        let tmp = std::env::temp_dir().join(format!(
            "pc_mod_id_parity_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let ui_dir = tmp.join("libs/ui/pc");
        fs::create_dir_all(&ui_dir).unwrap();
        fs::write(tmp.join("dotwork.toml"), "[paperclip]\ndirs = [\"libs/ui/pc\"]\n").unwrap();
        let abs_file = ui_dir.join("window.pc");
        fs::write(&abs_file, "target html\n").unwrap();

        let cfg = DotworkProjectConfig::load(&tmp);
        let loader = PackageFileLoader::from_config(&cfg);
        let from_abs = loader.module_id(&abs_file.to_string_lossy());
        let from_rel = loader.module_id("libs/ui/pc/window.pc");
        assert_eq!(from_abs, "libs/ui/pc/window.pc");
        assert_eq!(from_abs, from_rel);

        let _ = fs::remove_dir_all(&tmp);
    }
}
