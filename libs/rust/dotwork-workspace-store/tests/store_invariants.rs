//! Invariant tests for `dotwork-workspace-store`:
//! - Exclusive OS `ProjectRootLock` keyed strictly by canonical project root
//! - Symlink-free host path containment via `resolve_safe_host_path`

use std::fs;

use dotwork_workspace_store::{resolve_safe_host_path, ProjectRootLock, StoreError};
use tempfile::TempDir;

#[test]
fn single_owner_project_root_lock_rejects_second_holder_and_releases_on_drop() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("proj");
    let state_1 = tmp.path().join("state-1");
    let state_2 = tmp.path().join("state-2");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&state_1).unwrap();
    fs::create_dir_all(&state_2).unwrap();

    let lock1 = ProjectRootLock::acquire(&root, &state_1, 1_000).unwrap();
    // Even a different state_dir targeting the SAME canonical project root MUST be rejected!
    let err = ProjectRootLock::acquire(&root, &state_2, 1_001).unwrap_err();
    assert!(
        matches!(err, StoreError::AlreadyLocked { .. }),
        "second holder for same canonical root MUST fail with AlreadyLocked, got {err:?}"
    );
    drop(lock1);

    let _lock2 = ProjectRootLock::acquire(&root, &state_2, 1_002).unwrap();
}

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
