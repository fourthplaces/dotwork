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

const LEGACY_JOURNAL_FILE: &str = "journal.jsonl";

pub fn read_head_generation(dir: &Path) -> Option<u64> {
    #[derive(Deserialize)]
    struct GenOnly {
        #[serde(default)]
        generation: u64,
    }
    let raw = fs::read(dir.join("head.json")).ok()?;
    serde_json::from_slice::<GenOnly>(&raw)
        .ok()
        .map(|g| g.generation)
}

fn next_head_generation(dir: &Path) -> u64 {
    read_head_generation(dir).unwrap_or(0).saturating_add(1)
}

fn prune_old_journals(dir: &Path, keep_name: &str) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str != keep_name
            && (name_str == LEGACY_JOURNAL_FILE
                || (name_str.starts_with("journal-g") && name_str.ends_with(".jsonl")))
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

impl GraphHistoryStore {
    // ── Git-clean Local Disk Persistence (`blobs/`, `trees/`, `journal-gN.jsonl`, `head.json`) ──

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
        let generation = next_head_generation(dir);
        let journal_file = format!("journal-g{generation}.jsonl");
        write_file_atomic(&dir.join(&journal_file), journal.as_bytes())
            .map_err(|e| format!("write journal: {e}"))?;
        let committed_journal_bytes = journal.len() as u64;

        #[derive(Serialize)]
        struct HeadMeta<'a> {
            generation: u64,
            journal_file: &'a str,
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
            generation,
            journal_file: &journal_file,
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
        prune_old_journals(dir, &journal_file);
        Ok(())
    }

    /// Incremental persistence: writes newly added blobs/trees for the latest beat and referenced
    /// trees before atomically updating `head.json`. Falls back to a fresh generation `save_to_dir`
    /// whenever `main` changed, sibling refs diverged (e.g. post-hydration beat-ID reassignment),
    /// or the physical journal length differs from `committed_journal_bytes` (e.g. a torn tail
    /// from an interrupted prior append).
    pub fn append_latest_beat_to_dir(&self, dir: &Path) -> Result<(), String> {
        use std::io::Write as _;
        let blobs_dir = dir.join("blobs");
        let trees_dir = dir.join("trees");
        if !dir.join("head.json").exists() {
            return self.save_to_dir(dir);
        }
        let Some(latest) = self.beats.last() else {
            return Ok(());
        };
        #[derive(Deserialize)]
        struct PrevHeadCheck {
            #[serde(default)]
            generation: u64,
            #[serde(default)]
            journal_file: Option<String>,
            live_beat_id: String,
            live_tree_sha256: String,
            #[serde(default)]
            refs: BTreeMap<String, String>,
            next_seq: u64,
            #[serde(default)]
            committed_journal_bytes: Option<u64>,
        }
        let prev = match fs::read(dir.join("head.json"))
            .ok()
            .and_then(|raw| serde_json::from_slice::<PrevHeadCheck>(&raw).ok())
        {
            Some(p) => p,
            None => return self.save_to_dir(dir),
        };
        let journal_file = prev
            .journal_file
            .clone()
            .unwrap_or_else(|| LEGACY_JOURNAL_FILE.to_string());
        let journal_path = dir.join(&journal_file);
        let physical_len = match fs::metadata(&journal_path) {
            Ok(m) => m.len(),
            Err(_) => return self.save_to_dir(dir),
        };
        // Every ref other than the single ref pointing to `latest.id` must match `prev.refs`
        // exactly; otherwise beat IDs or sibling refs diverged and require a clean generation.
        let mut refs_compatible = true;
        for (k, prev_beat) in &prev.refs {
            match self.refs.get(k) {
                Some(cur_beat) if cur_beat == prev_beat || cur_beat == &latest.id => {}
                _ => {
                    refs_compatible = false;
                    break;
                }
            }
        }
        if refs_compatible {
            for (k, cur_beat) in &self.refs {
                if !prev.refs.contains_key(k) && cur_beat != &latest.id {
                    refs_compatible = false;
                    break;
                }
            }
        }
        let needs_full_sync = prev.live_beat_id != self.live_beat_id
            || prev.live_tree_sha256 != self.live_tree_sha256
            || prev.next_seq + 1 != self.next_seq
            || !refs_compatible
            || prev.committed_journal_bytes != Some(physical_len);
        if needs_full_sync {
            return self.save_to_dir(dir);
        }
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
            .open(&journal_path)
            .map_err(|e| format!("open journal for append: {e}"))?;
        f.write_all(line.as_bytes())
            .map_err(|e| format!("append journal: {e}"))?;
        let committed_journal_bytes = f
            .metadata()
            .map_err(|e| format!("stat journal: {e}"))?
            .len();

        #[derive(Serialize)]
        struct HeadMeta<'a> {
            generation: u64,
            journal_file: &'a str,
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
            generation: prev.generation.saturating_add(1),
            journal_file: &journal_file,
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
            #[serde(default)]
            journal_file: Option<String>,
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

        let journal_name = head
            .journal_file
            .as_deref()
            .filter(|s| !s.is_empty() && !s.contains('/') && !s.contains('\\'))
            .unwrap_or(LEGACY_JOURNAL_FILE);
        let mut journal_bytes =
            fs::read(dir.join(journal_name)).map_err(|e| format!("read {journal_name}: {e}"))?;
        if let Some(committed_len) = head.committed_journal_bytes {
            let max_len = committed_len as usize;
            if journal_bytes.len() < max_len {
                return Err(format!(
                    "journal `{journal_name}` truncated ({} bytes < committed {max_len} bytes)",
                    journal_bytes.len()
                ));
            }
            if journal_bytes.len() > max_len {
                // Trim any torn/uncommitted tail appended after the last atomic `head.json`.
                // Subsequent persistence sees `physical_len != committed_journal_bytes` and writes
                // a brand-new clean generation file instead of appending onto the torn tail.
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
