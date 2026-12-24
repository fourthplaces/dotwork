//! Symlink-free host path resolution with Absolute Canonical Store-Root Reservation (Contract 3.3).
//!
//! Rejects raw-document host writes ONLY when the resolved canonical absolute path falls inside
//! an active configured store root:
//! 1. `<project_root>/project.json`
//! 2. `<project_root>/room/*` & `<project_root>/blobs/*` (when `.dotproj` directory layout is active)
//! 3. `<persist_dir>/*`
//! 4. `<exploration_dir>/*` (incl. `blobs/`, `explorations/`, `taste/`)
//! 5. Paired `.pc.{tsx,css,d.ts}` companions at host publication time (`forbid_companions == true`),
//!    while permitting user files like `artifacts/foo.ts` in plain Vite folders (Gate A25)!

use std::path::{Path, PathBuf};

use crate::error::StoreError;
use crate::fs_durable::canonical_or_absolute;
use crate::path_guard::resolve_safe_host_path;

/// Configured active store roots that raw workspace document writes MUST NOT target.
#[derive(Debug, Clone, Default)]
pub struct ReservedStoreRoots {
    /// `<project_root>/project.json` when project-manifest backed.
    pub manifest_file: Option<PathBuf>,
    /// `<project_root>/room` and `<project_root>/blobs` when `.dotproj` directory layout is active.
    pub dotproj_internal_dirs: Vec<PathBuf>,
    /// `<persist_dir>` (e.g. `~/.dotwork/history/<hash>/live-draft`).
    pub persist_dir: Option<PathBuf>,
    /// `<DOTWORK_EXPLORATION_DIR>` (e.g. `~/.dotwork/explorations`).
    pub exploration_dir: Option<PathBuf>,
}

impl ReservedStoreRoots {
    pub fn for_project(
        project_root: Option<&Path>,
        is_dotproj_dir_layout: bool,
        persist_dir: Option<&Path>,
        exploration_dir: Option<&Path>,
    ) -> Self {
        let mut dotproj_internal_dirs = Vec::new();
        let manifest_file = project_root.map(|root| canonical_or_absolute(&root.join("project.json")));
        if is_dotproj_dir_layout {
            if let Some(root) = project_root {
                dotproj_internal_dirs.push(canonical_or_absolute(&root.join("room")));
                dotproj_internal_dirs.push(canonical_or_absolute(&root.join("blobs")));
            }
        }
        Self {
            manifest_file,
            dotproj_internal_dirs,
            persist_dir: persist_dir.map(canonical_or_absolute),
            exploration_dir: exploration_dir.map(canonical_or_absolute),
        }
    }
}

/// Canonical physical destination resolver enforcing containment inside `allowed_roots` +
/// symlink-free resolution + active absolute store-root reservation.
#[derive(Debug, Clone)]
pub struct PhysicalPathResolver {
    allowed_roots: Vec<PathBuf>,
    reserved: ReservedStoreRoots,
}

impl PhysicalPathResolver {
    pub fn new(allowed_roots: Vec<PathBuf>, reserved: ReservedStoreRoots) -> Self {
        let allowed_roots = allowed_roots
            .into_iter()
            .map(|r| canonical_or_absolute(&r))
            .collect();
        Self {
            allowed_roots,
            reserved,
        }
    }

    pub fn is_companion_path(path: &Path) -> bool {
        let s = path.to_string_lossy();
        s.ends_with(".pc.tsx") || s.ends_with(".pc.css") || s.ends_with(".pc.d.ts")
    }

    /// Resolve a relative path under `base_root`, verify it stays inside `allowed_roots` without
    /// crossing symlinks, and enforce absolute canonical store-root reservation.
    pub fn resolve_raw_host_dest(
        &self,
        base_root: &Path,
        rel: &str,
        forbid_companions: bool,
    ) -> Result<PathBuf, StoreError> {
        let resolved = resolve_safe_host_path(base_root, rel)?;
        self.validate_canonical_dest(&resolved, forbid_companions)?;
        Ok(resolved)
    }

    /// Validate an already-resolved physical destination against `allowed_roots` and reserved
    /// store roots.
    pub fn validate_canonical_dest(
        &self,
        dest: &Path,
        forbid_companions: bool,
    ) -> Result<PathBuf, StoreError> {
        let canon = canonical_or_absolute(dest);
        if !self.allowed_roots.is_empty()
            && !self.allowed_roots.iter().any(|root| canon.starts_with(root))
        {
            return Err(StoreError::PathEscape {
                path: canon.display().to_string(),
                root: self.allowed_roots[0].clone(),
            });
        }
        if forbid_companions && Self::is_companion_path(&canon) {
            return Err(StoreError::ReservedCompanionPath { path: canon });
        }
        if let Some(ref mf) = self.reserved.manifest_file {
            if canon == *mf {
                return Err(StoreError::ReservedStorePath {
                    path: canon,
                    reserved_root: mf.clone(),
                });
            }
        }
        for dir in &self.reserved.dotproj_internal_dirs {
            if canon == *dir || canon.starts_with(dir) {
                return Err(StoreError::ReservedStorePath {
                    path: canon,
                    reserved_root: dir.clone(),
                });
            }
        }
        if let Some(ref pdir) = self.reserved.persist_dir {
            if canon == *pdir || canon.starts_with(pdir) {
                return Err(StoreError::ReservedStorePath {
                    path: canon,
                    reserved_root: pdir.clone(),
                });
            }
        }
        if let Some(ref edir) = self.reserved.exploration_dir {
            if canon == *edir || canon.starts_with(edir) {
                return Err(StoreError::ReservedStorePath {
                    path: canon,
                    reserved_root: edir.clone(),
                });
            }
        }
        Ok(canon)
    }
}
