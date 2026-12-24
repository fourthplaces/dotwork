//! Invariant tests for `dotwork-workspace-store`:
//! - Symlink-free host path containment via `resolve_safe_host_path`

use std::fs;

use dotwork_workspace_store::{resolve_safe_host_path, StoreError};
use tempfile::TempDir;

#[test]
fn resolve_safe_host_path_blocks_traversal_absolute_and_symlink_escapes() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("proj");
    let outside = tmp.path().join("outside");
    fs::create_dir_all(root.join("pc")).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.txt"), "top-secret").unwrap();

    let canon_root = fs::canonicalize(&root).unwrap();

    assert!(resolve_safe_host_path(&canon_root, "pc/card.pc").is_ok());
    assert!(matches!(
        resolve_safe_host_path(&canon_root, "../outside/secret.txt"),
        Err(StoreError::PathEscape { .. })
    ));
    assert!(matches!(
        resolve_safe_host_path(&canon_root, "/etc/passwd"),
        Err(StoreError::PathEscape { .. })
    ));
    assert!(matches!(
        resolve_safe_host_path(&canon_root, ""),
        Err(StoreError::PathEscape { .. })
    ));

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, root.join("link_dir")).unwrap();
        assert!(matches!(
            resolve_safe_host_path(&canon_root, "link_dir/secret.txt"),
            Err(StoreError::PathEscape { .. })
        ));
        std::os::unix::fs::symlink(outside.join("secret.txt"), root.join("pc/leaf.pc")).unwrap();
        assert!(matches!(
            resolve_safe_host_path(&canon_root, "pc/leaf.pc"),
            Err(StoreError::PathEscape { .. })
        ));
    }
}
