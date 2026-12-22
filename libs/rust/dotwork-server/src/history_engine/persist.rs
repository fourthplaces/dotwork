//! Git-clean local disk persistence (`blobs/`, `trees/`, `journal.jsonl`, `head.json`)
//! for [`GraphHistoryStore`].
//!
//! Strictly separated so `store.rs` stays 100% pure zero-I/O memory (WASM-ready!).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::workspace_store::BlobStore;

use super::store::{GraphHistoryStore, HistoryBeat, TreeSnapshot, MAIN_REF};

fn write_file_atomic(dst: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if let Some(parent) = dst.parent() {
        let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = parent.join(format!(".dotwork-hist-tmp-{}-{seq}", std::process::id()));
        fs::write(&tmp, bytes)?;
        if let Err(err) = fs::rename(&tmp, dst) {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        return Ok(());
    }
    fs::write(dst, bytes)
}

impl GraphHistoryStore {
    // ── Git-clean Local Disk Persistence (`blobs/`, `trees/`, `journal.jsonl`, `head.json`) ──

    pub fn save_to_dir(&self, dir: &Path) -> Result<(), String> {
        let blobs_dir = dir.join("blobs");
        let trees_dir = dir.join("trees");
        fs::create_dir_all(&blobs_dir).map_err(|e| format!("create blobs dir: {e}"))?;
        fs::create_dir_all(&trees_dir).map_err(|e| format!("create trees dir: {e}"))?;

        for sha in self.blobs.all_hashes() {
            let p = blobs_dir.join(&sha);
            if !p.exists() {
                if let Some(bytes) = self.blobs.get(&sha) {
                    write_file_atomic(&p, bytes.as_ref())
                        .map_err(|e| format!("write blob {sha}: {e}"))?;
                }
            }
        }
        for (sha, tree) in &self.trees {
            let p = trees_dir.join(format!("{sha}.json"));
            if !p.exists() {
                let raw = serde_json::to_vec(tree.as_ref())
                    .map_err(|e| format!("serialize tree {sha}: {e}"))?;
                write_file_atomic(&p, &raw).map_err(|e| format!("write tree {sha}: {e}"))?;
            }
        }
        let mut journal = String::new();
        for beat in &self.beats {
            let line = serde_json::to_string(beat)
                .map_err(|e| format!("serialize beat {}: {e}", beat.id))?;
            journal.push_str(&line);
            journal.push('\n');
        }
        write_file_atomic(&dir.join("journal.jsonl"), journal.as_bytes())
            .map_err(|e| format!("write journal: {e}"))?;
        let committed_journal_bytes = journal.len() as u64;

        #[derive(Serialize)]
        struct HeadMeta<'a> {
            live_beat_id: &'a str,
            live_tree_sha256: &'a str,
            refs: &'a BTreeMap<String, String>,
            undo_stack: &'a [String],
            undo_cursor: usize,
            rev: u64,
            next_seq: u64,
            committed_journal_bytes: u64,
        }
        let head_json = serde_json::to_vec_pretty(&HeadMeta {
            live_beat_id: &self.live_beat_id,
            live_tree_sha256: &self.live_tree_sha256,
            refs: &self.refs,
            undo_stack: &self.undo_stack,
            undo_cursor: self.undo_cursor,
            rev: self.rev,
            next_seq: self.next_seq,
            committed_journal_bytes,
        })
        .map_err(|e| format!("serialize head.json: {e}"))?;
        write_file_atomic(&dir.join("head.json"), &head_json)
            .map_err(|e| format!("write head.json: {e}"))?;
        Ok(())
    }

    /// Incremental persistence: writes newly added blobs/trees for the latest beat and referenced
    /// trees before atomically updating `head.json`. When `main` or other takes advanced by more
    /// than a single beat since the last persist (e.g. a collaborator committed onto `main`), falls
    /// back to `save_to_dir` so `journal.jsonl` never drops DAG ancestors needed for LCA 3-way
    /// merge across restarts.
    pub fn append_latest_beat_to_dir(&self, dir: &Path) -> Result<(), String> {
        use std::io::Write as _;
        let blobs_dir = dir.join("blobs");
        let trees_dir = dir.join("trees");
        if !dir.join("journal.jsonl").exists() || !dir.join("head.json").exists() {
            return self.save_to_dir(dir);
        }
        #[derive(Deserialize)]
        struct PrevHeadCheck {
            live_beat_id: String,
            live_tree_sha256: String,
            next_seq: u64,
        }
        let needs_full_sync = match fs::read(dir.join("head.json"))
            .ok()
            .and_then(|raw| serde_json::from_slice::<PrevHeadCheck>(&raw).ok())
        {
            Some(prev) => {
                prev.live_beat_id != self.live_beat_id
                    || prev.live_tree_sha256 != self.live_tree_sha256
                    || prev.next_seq + 1 != self.next_seq
            }
            None => true,
        };
        if needs_full_sync {
            return self.save_to_dir(dir);
        }
        let Some(latest) = self.beats.last() else {
            return Ok(());
        };
        let mut required_trees: Vec<&str> = vec![&latest.tree_sha256, &self.live_tree_sha256];
        for beat_id in self.refs.values() {
            if let Some(b) = self.get_beat(beat_id) {
                if !required_trees.contains(&b.tree_sha256.as_str()) {
                    required_trees.push(&b.tree_sha256);
                }
            }
        }
        for tree_sha in required_trees {
            if let Some(tree) = self.trees.get(tree_sha) {
                for doc in tree.docs.values() {
                    let bp = blobs_dir.join(&doc.sha256);
                    if !bp.exists() {
                        if let Some(bytes) = self.blobs.get(&doc.sha256) {
                            write_file_atomic(&bp, bytes.as_ref())
                                .map_err(|e| format!("write blob {}: {e}", doc.sha256))?;
                        }
                    }
                }
                let tp = trees_dir.join(format!("{tree_sha}.json"));
                if !tp.exists() {
                    let raw = serde_json::to_vec(tree.as_ref())
                        .map_err(|e| format!("serialize tree {tree_sha}: {e}"))?;
                    write_file_atomic(&tp, &raw)
                        .map_err(|e| format!("write tree {tree_sha}: {e}"))?;
                }
            }
        }
        for snap in &latest.surface_snaps {
            for sha in std::iter::once(&snap.png_sha256).chain(snap.rects_sha256.iter()) {
                let bp = blobs_dir.join(sha);
                if !bp.exists() {
                    if let Some(bytes) = self.blobs.get(sha) {
                        write_file_atomic(&bp, bytes.as_ref())
                            .map_err(|e| format!("write snap blob {sha}: {e}"))?;
                    }
                }
            }
        }
        let mut line = serde_json::to_string(latest)
            .map_err(|e| format!("serialize beat {}: {e}", latest.id))?;
        line.push('\n');
        let mut f = fs::OpenOptions::new()
            .append(true)
            .open(dir.join("journal.jsonl"))
            .map_err(|e| format!("open journal for append: {e}"))?;
        f.write_all(line.as_bytes())
            .map_err(|e| format!("append journal: {e}"))?;
        let committed_journal_bytes = f
            .metadata()
            .map_err(|e| format!("stat journal: {e}"))?
            .len();

        #[derive(Serialize)]
        struct HeadMeta<'a> {
            live_beat_id: &'a str,
            live_tree_sha256: &'a str,
            refs: &'a BTreeMap<String, String>,
            undo_stack: &'a [String],
            undo_cursor: usize,
            rev: u64,
            next_seq: u64,
            committed_journal_bytes: u64,
        }
        let head_json = serde_json::to_vec_pretty(&HeadMeta {
            live_beat_id: &self.live_beat_id,
            live_tree_sha256: &self.live_tree_sha256,
            refs: &self.refs,
            undo_stack: &self.undo_stack,
            undo_cursor: self.undo_cursor,
            rev: self.rev,
            next_seq: self.next_seq,
            committed_journal_bytes,
        })
        .map_err(|e| format!("serialize head.json: {e}"))?;
        write_file_atomic(&dir.join("head.json"), &head_json)
            .map_err(|e| format!("write head.json: {e}"))?;
        Ok(())
    }

    pub fn load_from_dir(dir: &Path) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct HeadMeta {
            live_beat_id: String,
            live_tree_sha256: String,
            #[serde(default)]
            refs: BTreeMap<String, String>,
            undo_stack: Vec<String>,
            undo_cursor: usize,
            rev: u64,
            next_seq: u64,
            #[serde(default)]
            committed_journal_bytes: Option<u64>,
        }
        let head_raw = fs::read(dir.join("head.json")).map_err(|e| format!("read head.json: {e}"))?;
        let mut head: HeadMeta =
            serde_json::from_slice(&head_raw).map_err(|e| format!("parse head.json: {e}"))?;
        head.refs
            .entry(MAIN_REF.to_string())
            .or_insert_with(|| head.live_beat_id.clone());

        let mut journal_bytes =
            fs::read(dir.join("journal.jsonl")).map_err(|e| format!("read journal: {e}"))?;
        if let Some(committed_len) = head.committed_journal_bytes {
            let max_len = committed_len as usize;
            if journal_bytes.len() > max_len {
                // Truncate any torn/uncommitted tail appended after the last atomic `head.json`.
                journal_bytes.truncate(max_len);
            }
        }
        let journal_raw = String::from_utf8(journal_bytes)
            .map_err(|e| format!("decode journal utf8: {e}"))?;
        let mut beats = Vec::new();
        let mut beat_index = HashMap::new();
        for (line_no, line) in journal_raw.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let beat: HistoryBeat = serde_json::from_str(line)
                .map_err(|e| format!("parse journal line {}: {e}", line_no + 1))?;
            beat_index.insert(beat.id.clone(), beats.len());
            beats.push(beat);
        }

        let mut trees = HashMap::new();
        let mut needed_blobs = BTreeSet::new();
        let mut load_tree = |sha: &str, blobs_out: &mut BTreeSet<String>| -> Result<(), String> {
            if trees.contains_key(sha) {
                return Ok(());
            }
            let raw = fs::read(dir.join("trees").join(format!("{sha}.json")))
                .map_err(|e| format!("read tree {sha}: {e}"))?;
            let tree: TreeSnapshot =
                serde_json::from_slice(&raw).map_err(|e| format!("parse tree {sha}: {e}"))?;
            for doc in tree.docs.values() {
                blobs_out.insert(doc.sha256.clone());
            }
            trees.insert(sha.to_string(), Arc::new(tree));
            Ok(())
        };

        load_tree(&head.live_tree_sha256, &mut needed_blobs)?;
        for beat in &beats {
            load_tree(&beat.tree_sha256, &mut needed_blobs)?;
            for snap in &beat.surface_snaps {
                needed_blobs.insert(snap.png_sha256.clone());
                if let Some(ref r) = snap.rects_sha256 {
                    needed_blobs.insert(r.clone());
                }
            }
        }

        let live_tree = trees
            .get(&head.live_tree_sha256)
            .ok_or_else(|| "Missing live tree after reload".to_string())?
            .clone();
        let live_text_shas: std::collections::HashSet<&str> = live_tree
            .docs
            .values()
            .filter(|d| d.kind == crate::workspace_store::DocKind::Text)
            .map(|d| d.sha256.as_str())
            .collect();

        let mut blobs = BlobStore::default();
        for sha in needed_blobs {
            let bytes = fs::read(dir.join("blobs").join(&sha))
                .map_err(|e| format!("read blob {sha}: {e}"))?;
            if live_text_shas.contains(sha.as_str()) {
                blobs.put_resident_with_hash(sha, bytes);
            } else {
                blobs.put_with_hash(sha, bytes);
            }
        }

        Ok(Self {
            blobs,
            trees,
            beats,
            beat_index,
            live_docs: live_tree.docs.clone(),
            live_meta: live_tree.meta.clone(),
            live_beat_id: head.live_beat_id,
            live_tree_sha256: head.live_tree_sha256,
            refs: head.refs,
            undo_stack: head.undo_stack,
            undo_cursor: head.undo_cursor,
            rev: head.rev,
            next_seq: head.next_seq,
            last_coalesce_key: None,
        })
    }
}
