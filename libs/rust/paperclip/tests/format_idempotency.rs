//! Idempotency & roundtrip verification for `paperclip::format_source` across every real `.pc`
//! file in the repository (`studio-ui.dotproj`, `examples/paperclip`, GPU skins, Brushwork).

use std::fs;
use std::path::{Path, PathBuf};

fn walk_pc(dir: &Path, out: &mut Vec<PathBuf>) {
    if !dir.exists() {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            walk_pc(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("pc") {
            out.push(p);
        }
    }
}

#[test]
fn format_source_is_strictly_idempotent_across_all_repo_pc_files() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("repo root");

    let mut files = Vec::new();
    walk_pc(&repo_root.join("libs/ui/src"), &mut files);
    walk_pc(&repo_root.join("examples/paperclip"), &mut files);
    walk_pc(&repo_root.join("libs/render-host/assets/modules"), &mut files);
    files.sort();
    assert!(
        files.len() >= 25,
        "expected >=25 real .pc files across repo, found {}",
        files.len()
    );

    for file in &files {
        let raw = fs::read_to_string(file).expect("read .pc");
        let path_str = file.to_string_lossy();
        let once = paperclip::format_source(&raw, &path_str)
            .unwrap_or_else(|e| panic!("first format failed for {path_str}: {e}"));
        let twice = paperclip::format_source(&once, &path_str)
            .unwrap_or_else(|e| panic!("second format failed for {path_str}: {e}"));
        assert_eq!(
            once, twice,
            "format_source was not idempotent on {path_str}"
        );
    }
}
