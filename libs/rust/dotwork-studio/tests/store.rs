//! The file store against a real disk: expected-revision writes under threads racing for one
//! revision, retried increments that never lose one, content-addressed blobs that are checked on
//! every read, and paths that can't leave the roots (by `..`, by a link, or into the blob store).
//! The memory store keeps the same rules.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};

use common::TempDir;
use dotwork_studio::{
    write_with_retry, AccessPolicy, BlobId, ExpectedRev, FileSystemStore, MemoryStore, ProjectStore, Rev, Roots,
    StoreError,
};

fn store_in(dir: &TempDir, policy: AccessPolicy) -> (FileSystemStore, PathBuf) {
    let root = dir.join("root");
    std::fs::create_dir_all(&root).unwrap();
    let store = FileSystemStore::new(Roots::new([root.clone()]), dir.join("blobs"), policy);
    (store, root)
}

#[test]
fn writers_racing_for_one_revision_land_exactly_once() {
    let dir = TempDir::new("race");
    let (store, root) = store_in(&dir, AccessPolicy::RootsOnly);
    let store = Arc::new(store);
    let path = root.join("board.dotwork-board");
    let first = store.write(&path, b"0", &ExpectedRev::Absent).unwrap();
    let writers = 12;
    let barrier = Arc::new(Barrier::new(writers));
    let handles: Vec<_> = (0..writers)
        .map(|n| {
            let (store, barrier, path, first) = (Arc::clone(&store), Arc::clone(&barrier), path.clone(), first.clone());
            std::thread::spawn(move || {
                barrier.wait();
                store.write(&path, format!("writer {n}").as_bytes(), &ExpectedRev::Is(first))
            })
        })
        .collect();
    let results: Vec<Result<Rev, StoreError>> = handles.into_iter().map(|handle| handle.join().unwrap()).collect();
    let won: Vec<&Rev> = results.iter().filter_map(|result| result.as_ref().ok()).collect();
    assert_eq!(won.len(), 1, "{results:?}");
    for result in &results {
        if let Err(error) = result {
            match error {
                StoreError::Conflict { actual, .. } => assert_eq!(actual.as_ref(), Some(won[0])),
                other => panic!("a loser gets a conflict naming the winner, not {other}"),
            }
        }
    }
    assert_eq!(&store.read(&path).unwrap().rev, won[0]);
}

#[test]
fn retried_increments_never_lose_one() {
    let dir = TempDir::new("retry");
    let (store, root) = store_in(&dir, AccessPolicy::RootsOnly);
    let store = Arc::new(store);
    let path = root.join("count.txt");
    let (threads, each) = (8, 20);
    let handles: Vec<_> = (0..threads)
        .map(|_| {
            let (store, path) = (Arc::clone(&store), path.clone());
            std::thread::spawn(move || {
                for _ in 0..each {
                    write_with_retry(store.as_ref(), &path, 10_000, |current| {
                        let n: u64 = current.map_or(0, |bytes| std::str::from_utf8(bytes).unwrap().parse().unwrap());
                        Ok((n + 1).to_string().into_bytes())
                    })
                    .unwrap();
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(store.read(&path).unwrap().bytes, (threads * each).to_string().into_bytes());
    // The store's lock and temporary files never show, and can't be written as documents.
    let names: Vec<String> = store.list(&root).unwrap().into_iter().map(|entry| entry.name).collect();
    assert_eq!(names, ["count.txt"]);
    let lock = root.join(".count.txt.lock");
    assert!(lock.exists(), "the lock file stays, so a waiting writer never loses it");
    assert_eq!(store.write(&lock, b"x", &ExpectedRev::Any).unwrap_err().kind(), "denied");
}

#[test]
fn blobs_are_kept_once_and_checked_on_every_read() {
    let dir = TempDir::new("blobs");
    let (store, _) = store_in(&dir, AccessPolicy::RootsOnly);
    let id = store.put_blob(b"poster bytes").unwrap();
    assert_eq!(store.put_blob(b"poster bytes").unwrap(), id);
    assert_eq!(id, BlobId::of(b"poster bytes"));
    let stored = store.blob_path(&id);
    let siblings = std::fs::read_dir(stored.parent().unwrap()).unwrap().count();
    assert_eq!(siblings, 1, "the same bytes are one file");
    assert_eq!(store.get_blob(&id).unwrap(), b"poster bytes");

    std::fs::write(&stored, b"poster bytez").unwrap();
    assert_eq!(store.get_blob(&id).unwrap_err().kind(), "corrupt");
    // Putting the right bytes again repairs it.
    store.put_blob(b"poster bytes").unwrap();
    assert_eq!(store.get_blob(&id).unwrap(), b"poster bytes");

    let upper = format!("sha256:{}", "A".repeat(64));
    for bad in ["sha256:../../etc/passwd", "SHA256:00", "md5:abc", upper.as_str()] {
        assert_eq!(BlobId::parse(bad).unwrap_err().kind(), "bad_blob_id", "{bad}");
    }
    let missing = BlobId::of(b"never stored");
    assert_eq!(store.get_blob(&missing).unwrap_err().kind(), "not_found");
}

#[test]
fn paths_never_leave_the_roots() {
    let dir = TempDir::new("escape");
    let (store, root) = store_in(&dir, AccessPolicy::RootsOnly);
    std::fs::write(dir.join("secret.txt"), b"secret").unwrap();
    store.write(&root.join("a/b.txt"), b"inside", &ExpectedRev::Absent).unwrap();

    let dotdot = root.join("a/../../secret.txt");
    assert_eq!(store.read(&dotdot).unwrap_err().kind(), "denied");
    assert_eq!(store.write(&dotdot, b"x", &ExpectedRev::Any).unwrap_err().kind(), "denied");
    assert_eq!(store.read(Path::new("relative/path")).unwrap_err().kind(), "denied");
    assert_eq!(std::fs::read(dir.join("secret.txt")).unwrap(), b"secret");

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.path(), root.join("out")).unwrap();
        std::os::unix::fs::symlink(dir.join("secret.txt"), root.join("secret-link")).unwrap();
        assert_eq!(store.read(&root.join("out/secret.txt")).unwrap_err().kind(), "denied");
        assert_eq!(store.read(&root.join("secret-link")).unwrap_err().kind(), "denied");
        assert_eq!(store.write(&root.join("out/new.txt"), b"x", &ExpectedRev::Any).unwrap_err().kind(), "denied");
        assert!(!dir.join("new.txt").exists());
        assert_eq!(store.list(&root.join("out")).unwrap_err().kind(), "denied");
    }
}

#[test]
fn the_blob_store_is_reached_only_by_id_even_inside_a_root() {
    let dir = TempDir::new("blobroot");
    let root = dir.join("root");
    std::fs::create_dir_all(&root).unwrap();
    let blob_root = root.join("blobs");
    let store = FileSystemStore::new(Roots::new([root.clone()]), &blob_root, AccessPolicy::RootsOnly);
    let id = store.put_blob(b"asset").unwrap();
    let path = store.blob_path(&id);
    assert!(path.starts_with(&blob_root));
    assert_eq!(store.read(&path).unwrap_err().kind(), "denied");
    assert_eq!(store.write(&path, b"other", &ExpectedRev::Any).unwrap_err().kind(), "denied");
    assert_eq!(store.list(&blob_root).unwrap_err().kind(), "denied");
    let names: Vec<String> = store.list(&root).unwrap().into_iter().map(|entry| entry.name).collect();
    assert!(!names.contains(&"blobs".to_string()), "{names:?}");
    assert_eq!(store.get_blob(&id).unwrap(), b"asset");
}

#[test]
fn opened_documents_count_only_on_the_desktop() {
    let dir = TempDir::new("policy");
    let outside = dir.join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("doc.dotwork-board"), b"{}").unwrap();
    let doc = outside.join("doc.dotwork-board");

    let (roots_only, _) = store_in(&dir, AccessPolicy::RootsOnly);
    let desktop = FileSystemStore::new(roots_only.roots().clone(), dir.join("blobs"), AccessPolicy::LocalDesktop);
    assert_eq!(desktop.read(&doc).unwrap_err().kind(), "denied", "nothing outside the roots before an open");
    // Only the workspace grants, on an open that succeeds (more in workspace.rs).
    let host = dotwork_studio::WorkspaceHost::new(
        Arc::new(desktop),
        roots_only.roots().clone(),
        AccessPolicy::LocalDesktop,
        Arc::new(dotwork_studio::ManualClock::new(0.0)),
    );
    assert!(host.open(&doc).is_err(), "{{}} isn't a board: the open fails and grants nothing");
    assert!(host.roots().opened().is_empty());
    assert_eq!(roots_only.read(&doc).unwrap_err().kind(), "denied");
}

#[test]
fn the_memory_store_keeps_the_same_rules() {
    let dir = TempDir::new("parity");
    let (disk, root) = store_in(&dir, AccessPolicy::RootsOnly);
    let memory = MemoryStore::new(Roots::new([root.clone()]), AccessPolicy::RootsOnly);
    let stores: [&dyn ProjectStore; 2] = [&disk, &memory];
    let path = root.join("x/board.dotwork-board");
    let mut revs = Vec::new();
    for store in stores {
        let first = store.write(&path, b"one", &ExpectedRev::Absent).unwrap();
        assert_eq!(store.write(&path, b"two", &ExpectedRev::Absent).unwrap_err().kind(), "conflict");
        let second = store.write(&path, b"two", &ExpectedRev::Is(first.clone())).unwrap();
        assert_eq!(store.write(&path, b"three", &ExpectedRev::Is(first)).unwrap_err().kind(), "conflict");
        assert_eq!(store.read(&path).unwrap().rev, second);
        assert_eq!(store.read(&root.join("../escape")).unwrap_err().kind(), "denied");
        assert_eq!(store.read(&root.join("missing")).unwrap_err().kind(), "not_found");
        let listed = store.list(&root).unwrap();
        assert_eq!((listed.len(), listed[0].name.as_str(), listed[0].is_dir), (1, "x", true));
        let blob = store.put_blob(b"same").unwrap();
        assert_eq!(store.get_blob(&blob).unwrap(), b"same");
        revs.push(second);
    }
    assert_eq!(revs[0], revs[1], "a revision is the bytes' hash, the same on every store");
    assert_eq!(revs[0], Rev::of(b"two"));
    assert_eq!(revs[0].as_str(), dotwork_studio::content_hash(b"two"));
}
