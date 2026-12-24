//! Symlink-free host-disk path containment for `dotwork-workspace-store`.

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::error::StoreError;

/// Safely resolve `rel_host_path` inside `canonical_root`, rejecting `..`, absolute paths, and
/// symlinks at every path segment (both existing parents and leaf).
pub fn resolve_safe_host_path(
    canonical_root: &Path,
    rel_host_path: &str,
) -> Result<PathBuf, StoreError> {
    let trimmed = rel_host_path.trim().replace('\\', "/");
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return Err(StoreError::PathEscape {
            path: rel_host_path.to_string(),
            root: canonical_root.to_path_buf(),
        });
    }
    let rel = Path::new(&trimmed);
    let mut cur = canonical_root.to_path_buf();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => {
                cur.push(seg);
                if let Ok(meta) = fs::symlink_metadata(&cur) {
                    if meta.file_type().is_symlink() {
                        return Err(StoreError::PathEscape {
                            path: rel_host_path.to_string(),
                            root: canonical_root.to_path_buf(),
                        });
                    }
                }
            }
            _ => {
                return Err(StoreError::PathEscape {
                    path: rel_host_path.to_string(),
                    root: canonical_root.to_path_buf(),
                });
            }
        }
    }
    if !cur.starts_with(canonical_root) {
        return Err(StoreError::PathEscape {
            path: rel_host_path.to_string(),
            root: canonical_root.to_path_buf(),
        });
    }
    Ok(cur)
}
