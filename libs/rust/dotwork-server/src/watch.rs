//! Lightweight polling filesystem watcher for `.pc` files owned by active [`SessionStore`]
//! sessions. Uses SHA-256 self-echo and ABA suppression so Studio's own writes never bounce back.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::sessions::SessionStore;

const MAX_DEPTH: usize = 6;
const MAX_ENTRIES: usize = 5_000;

#[derive(Clone, Debug, PartialEq, Eq)]
struct DiskSig {
    size: u64,
    modified_nanos: Option<u128>,
    #[cfg(unix)]
    ino: u64,
    #[cfg(unix)]
    ctime_nanos: Option<i128>,
}

fn disk_sig(path: &Path) -> Option<DiskSig> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos());
    #[cfg(unix)]
    let (ino, ctime_nanos) = {
        use std::os::unix::fs::MetadataExt as _;
        (
            meta.ino(),
            Some((meta.ctime() as i128) * 1_000_000_000 + (meta.ctime_nsec() as i128)),
        )
    };
    Some(DiskSig {
        size: meta.len(),
        modified_nanos,
        #[cfg(unix)]
        ino,
        #[cfg(unix)]
        ctime_nanos,
    })
}

#[derive(Clone, Debug)]
struct CachedDirScan {
    dir_mtimes: Vec<(PathBuf, Option<u128>)>,
    pc_files: Vec<(String, PathBuf)>,
    companion_files: Vec<(String, PathBuf)>,
    code_files: Vec<(String, PathBuf)>,
}

fn dir_mtime_nanos(path: &Path) -> Option<u128> {
    std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_nanos())
}

fn dir_cache_is_fresh(cached: &CachedDirScan) -> bool {
    if cached.dir_mtimes.is_empty() {
        return false;
    }
    let now_nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    // Guard against coarse filesystem mtime granularity on freshly modified directories:
    // only skip `read_dir` when every directory's mtime is identical AND settled (> 2s old).
    const SETTLE_WINDOW_NANOS: u128 = 2_000_000_000;
    cached.dir_mtimes.iter().all(|(dir, prev_mtime)| {
        let Some(prev) = *prev_mtime else {
            return false;
        };
        if now_nanos.saturating_sub(prev) < SETTLE_WINDOW_NANOS {
            return false;
        }
        dir_mtime_nanos(dir) == Some(prev)
    })
}

/// Single-pass walk collecting `.pc` files (up to `max_depth`) and sibling native companion
/// controllers (`*.swift`, `*.kt`, up to depth 2) together with directory mtimes for idle skipping.
fn scan_pc_and_companions(
    root: &Path,
    max_depth: usize,
    budget: usize,
) -> CachedDirScan {
    let mut out = CachedDirScan {
        dir_mtimes: Vec::new(),
        pc_files: Vec::new(),
        companion_files: Vec::new(),
        code_files: Vec::new(),
    };
    if !root.is_dir() {
        return out;
    }
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    while let Some((dir, prefix, level)) = stack.pop() {
        if out.pc_files.len() >= budget {
            break;
        }
        out.dir_mtimes.push((dir.clone(), dir_mtime_nanos(&dir)));
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name_os = entry.file_name();
            let name = name_os.to_string_lossy();
            if name.starts_with('.')
                || matches!(
                    name.as_ref(),
                    "node_modules" | "target" | "dist" | "dist-embed" | "build"
                )
            {
                continue;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let rel = if prefix.is_empty() {
                name.into_owned()
            } else {
                format!("{prefix}/{name}")
            };
            if ft.is_dir() {
                if level < max_depth {
                    stack.push((path, rel, level + 1));
                }
            } else if ft.is_file() {
                let ext = path.extension().and_then(OsStr::to_str);
                if ext == Some("pc") {
                    out.pc_files.push((rel, path));
                    if out.pc_files.len() >= budget {
                        break;
                    }
                } else if level <= 2
                    && out.companion_files.len() < 200
                    && is_companion_controller_ext(ext)
                {
                    out.companion_files.push((rel, path));
                }
            }
        }
    }
    out
}

fn is_watched_code_ext(ext: Option<&str>) -> bool {
    matches!(
        ext,
        Some("ts" | "tsx" | "js" | "mjs" | "json" | "wgsl" | "css" | "swift" | "kt")
    )
}

fn is_companion_controller_ext(ext: Option<&str>) -> bool {
    matches!(ext, Some("swift" | "kt"))
}

fn scan_code_dir(root: &Path, max_depth: usize, budget: usize) -> CachedDirScan {
    let mut out = CachedDirScan {
        dir_mtimes: Vec::new(),
        pc_files: Vec::new(),
        companion_files: Vec::new(),
        code_files: Vec::new(),
    };
    if !root.is_dir() {
        return out;
    }
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    while let Some((dir, prefix, level)) = stack.pop() {
        if out.code_files.len() >= budget {
            break;
        }
        out.dir_mtimes.push((dir.clone(), dir_mtime_nanos(&dir)));
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name_os = entry.file_name();
            let name = name_os.to_string_lossy();
            if name.starts_with('.')
                || matches!(
                    name.as_ref(),
                    "node_modules" | "target" | "dist" | "dist-embed" | "build"
                )
            {
                continue;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let rel = if prefix.is_empty() {
                name.into_owned()
            } else {
                format!("{prefix}/{name}")
            };
            if ft.is_dir() {
                if level < max_depth {
                    stack.push((path, rel, level + 1));
                }
            } else if ft.is_file() && is_watched_code_ext(path.extension().and_then(OsStr::to_str))
            {
                out.code_files.push((rel, path));
                if out.code_files.len() >= budget {
                    break;
                }
            }
        }
    }
    out
}

/// Polls filesystem-backed sessions in [`SessionStore`] for external `.pc`, `code/*`, and
/// `engines/*` edits so live compilers and hot-reload reactors stay warm.
#[derive(Default)]
pub(crate) struct SessionPcWatcher {
    sigs: HashMap<(String, String), DiskSig>,
    dir_scans: HashMap<(String, PathBuf), CachedDirScan>,
    seeded_sessions: HashSet<String>,
    seeded_code_sessions: HashSet<String>,
    /// Tracks files that just dropped from non-empty to 0 bytes so a mid-write `O_TRUNC`
    /// from a non-atomic writer does not get ingested as a destructive rewrite before `write()`.
    pending_zero: HashSet<(String, String)>,
    /// Monotonic poll counter driving periodic bounded content-hash verification sweeps (`P2-02`).
    poll_tick: u64,
}

impl SessionPcWatcher {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn poll(&mut self, sessions: &SessionStore) -> usize {
        self.poll_tick = self.poll_tick.wrapping_add(1);
        let open_incarnations = sessions.open_session_incarnations();
        let open_inc_keys: HashSet<String> = open_incarnations
            .iter()
            .map(|(sid, inc)| format!("{sid}#{inc}"))
            .collect();
        if open_inc_keys.is_empty() {
            if !self.sigs.is_empty() || !self.seeded_sessions.is_empty() {
                self.sigs.clear();
                self.dir_scans.clear();
                self.seeded_sessions.clear();
                self.seeded_code_sessions.clear();
                self.pending_zero.clear();
            }
            return 0;
        }
        let root_dir_reconcile_healthy = |root: &Path| -> bool {
            match std::fs::symlink_metadata(root) {
                Ok(m) => m.is_dir(),
                // M29 (`P1-09`): Confirmed `NotFound` means the watched root directory itself was
                // deleted on disk, so previously loaded files under it MUST be reconciled as
                // deleted (unlike `PermissionDenied` / transient I/O errors which pause deletion).
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            }
        };
        // Cache each open session's disk-loaded inventory once per poll so BOTH explicit deep-file
        // probing (`P1-11`) and initial-seed deletion reconciliation reuse the exact same list!
        let mut inventories: HashMap<String, (Vec<String>, Vec<String>, Vec<String>)> =
            HashMap::new();
        for (sid, _) in &open_incarnations {
            if let Some(inv) = sessions.loaded_disk_watch_inventory(sid) {
                inventories.insert(sid.clone(), inv);
            }
        }
        let targets = sessions.watched_pc_targets();
        let mut keep: HashMap<(String, String), DiskSig> = HashMap::new();
        let mut healthy_pc_sessions: HashSet<String> = HashSet::new();
        let mut healthy_code_namespaces: HashSet<(String, &'static str)> = HashSet::new();
        let mut initial_seed_pc_sessions: HashSet<String> = HashSet::new();
        let mut initial_seed_code_namespaces: HashSet<(String, &'static str)> = HashSet::new();
        let mut inc_key_to_sid: HashMap<String, String> = HashMap::new();
        let mut ingested = 0usize;
        const CONTENT_SWEEP_STRIDE: usize = 16;

        for target in targets {
            let inc_sid = format!("{}#{}", target.session_id, target.incarnation);
            inc_key_to_sid.insert(inc_sid.clone(), target.session_id.clone());
            let target_seed_key = format!("{inc_sid}:{}", target.root_dir.display());
            let is_initial_seed = !self.seeded_sessions.contains(&target_seed_key);
            self.seeded_sessions.insert(target_seed_key);
            if is_initial_seed {
                initial_seed_pc_sessions.insert(inc_sid.clone());
            }
            if root_dir_reconcile_healthy(&target.root_dir) {
                healthy_pc_sessions.insert(inc_sid.clone());
            }

            let scan_key = (inc_sid.clone(), target.root_dir.clone());
            let (raw_files, companions): (Vec<(String, PathBuf)>, Vec<(String, PathBuf)>) =
                match target.only_rel_paths {
                    Some(rels) => {
                        let pc_files = rels
                            .into_iter()
                            .map(|rel| {
                                let full = target.root_dir.join(&rel);
                                (rel, full)
                            })
                            .collect();
                        let comp = if self
                            .dir_scans
                            .get(&scan_key)
                            .is_some_and(dir_cache_is_fresh)
                        {
                            self.dir_scans[&scan_key].companion_files.clone()
                        } else {
                            let scanned = scan_pc_and_companions(&target.root_dir, 2, 200);
                            let comp = scanned.companion_files.clone();
                            self.dir_scans.insert(scan_key.clone(), scanned);
                            comp
                        };
                        (pc_files, comp)
                    }
                    None => {
                        if self
                            .dir_scans
                            .get(&scan_key)
                            .is_some_and(dir_cache_is_fresh)
                        {
                            let c = &self.dir_scans[&scan_key];
                            (c.pc_files.clone(), c.companion_files.clone())
                        } else {
                            let scanned =
                                scan_pc_and_companions(&target.root_dir, MAX_DEPTH, MAX_ENTRIES);
                            let pair = (scanned.pc_files.clone(), scanned.companion_files.clone());
                            self.dir_scans.insert(scan_key.clone(), scanned);
                            pair
                        }
                    }
                };
            let mut files: Vec<(String, PathBuf)> = match target.rel_prefix.as_deref() {
                Some(prefix) if !prefix.is_empty() => raw_files
                    .into_iter()
                    .map(|(r, p)| (format!("{prefix}/{r}"), p))
                    .collect(),
                _ => raw_files,
            };
            // M30 (`P1-11`) + M31 (`P1-07`): Always explicitly probe BOTH live loaded `.pc` files
            // AND durable admitted deep-file subscriptions (surviving deletion) so recreating a
            // depth->MAX_DEPTH file at the same path is immediately detected!
            {
                let mut seen_rels: HashSet<String> =
                    files.iter().map(|(r, _)| r.clone()).collect();
                let mut probe_rels: Vec<String> = Vec::new();
                if let Some((loaded_pc_rels, _, _)) = inventories.get(&target.session_id) {
                    probe_rels.extend(loaded_pc_rels.iter().cloned());
                }
                if let Some((durable_pc_rels, _, _)) =
                    sessions.durable_disk_probe_paths(&target.session_id)
                {
                    probe_rels.extend(durable_pc_rels);
                }
                for loaded_rel in probe_rels {
                    if seen_rels.contains(&loaded_rel) {
                        continue;
                    }
                    let maybe_sub = match target.rel_prefix.as_deref() {
                        Some(prefix) if !prefix.is_empty() => loaded_rel
                            .strip_prefix(&format!("{prefix}/"))
                            .map(str::to_string),
                        _ => Some(loaded_rel.clone()),
                    };
                    if let Some(sub_rel) = maybe_sub {
                        let full = target.root_dir.join(&sub_rel);
                        seen_rels.insert(loaded_rel.clone());
                        files.push((loaded_rel, full));
                    }
                }
            }

            for (file_idx, (rel, full)) in files.into_iter().enumerate() {
                let Some(sig) = disk_sig(&full) else {
                    continue;
                };
                let key = (inc_sid.clone(), rel.clone());
                let periodic_sweep =
                    (file_idx % CONTENT_SWEEP_STRIDE) == (self.poll_tick as usize % CONTENT_SWEEP_STRIDE);
                if !is_initial_seed && !periodic_sweep && self.sigs.get(&key) == Some(&sig) {
                    self.pending_zero.remove(&key);
                    keep.insert(key, sig);
                    continue;
                }
                match std::fs::read_to_string(&full) {
                    Ok(content) => {
                        let post_sig = disk_sig(&full);
                        let torn = post_sig.as_ref() != Some(&sig);
                        let prev_non_empty = self.sigs.get(&key).is_some_and(|prev| prev.size > 0);
                        if torn || (content.is_empty() && prev_non_empty && self.pending_zero.insert(key.clone())) {
                            if let Some(prev) = self.sigs.get(&key).cloned() {
                                keep.insert(key, prev);
                            }
                            continue;
                        }
                        self.pending_zero.remove(&key);
                        match sessions.ingest_external_pc_change(&target.session_id, &rel, &content)
                        {
                            Ok(Some(_outcome)) => {
                                ingested += 1;
                                keep.insert(key, sig);
                            }
                            Ok(None) => {
                                keep.insert(key, sig);
                            }
                            Err(_) => {
                                if let Some(prev) = self.sigs.get(&key).cloned() {
                                    keep.insert(key, prev);
                                }
                            }
                        }
                    }
                    Err(_) => {
                        if let Some(prev) = self.sigs.get(&key).cloned() {
                            keep.insert(key, prev);
                        }
                    }
                }
            }

            // Watch sibling native companion controllers (`*.swift`, `*.kt`) next to watched `.pc`
            // files so live surface runners hot-reload seamlessly when controllers change on disk.
            for (rel, full) in companions {
                let Some(sig) = disk_sig(&full) else {
                    continue;
                };
                let key = (inc_sid.clone(), format!("companion:{rel}"));
                if is_initial_seed {
                    keep.insert(key, sig);
                    continue;
                }
                if self.sigs.get(&key) == Some(&sig) {
                    keep.insert(key, sig);
                    continue;
                }
                if sessions.notify_companion_source_changed(&target.session_id, &rel) {
                    ingested += 1;
                }
                keep.insert(key, sig);
            }
        }

        for target in sessions.watched_code_targets() {
            let inc_sid = format!("{}#{}", target.session_id, target.incarnation);
            inc_key_to_sid.insert(inc_sid.clone(), target.session_id.clone());
            let seed_key = format!("{inc_sid}:{}", target.namespace);
            let is_initial_seed = !self.seeded_code_sessions.contains(&seed_key);
            self.seeded_code_sessions.insert(seed_key);
            if is_initial_seed {
                initial_seed_code_namespaces.insert((inc_sid.clone(), target.namespace));
            }
            if root_dir_reconcile_healthy(&target.root_dir) {
                healthy_code_namespaces.insert((inc_sid.clone(), target.namespace));
            }

            let scan_key = (
                format!("{inc_sid}:code:{}", target.namespace),
                target.root_dir.clone(),
            );
            let mut files = if self
                .dir_scans
                .get(&scan_key)
                .is_some_and(dir_cache_is_fresh)
            {
                self.dir_scans[&scan_key].code_files.clone()
            } else {
                let scanned = scan_code_dir(&target.root_dir, MAX_DEPTH, MAX_ENTRIES);
                let out = scanned.code_files.clone();
                self.dir_scans.insert(scan_key, scanned);
                out
            };
            // M30 (`P1-11`) + M31 (`P1-07`): Always explicitly probe BOTH live loaded code/engine
            // files AND durable admitted deep-file subscriptions (surviving deletion) so recreating
            // a deep or custom-extension file at the same path is immediately detected!
            {
                let mut seen_rels: HashSet<String> =
                    files.iter().map(|(r, _)| r.clone()).collect();
                let mut probe_list: Vec<String> = Vec::new();
                if let Some((_, loaded_code_rels, loaded_eng_rels)) =
                    inventories.get(&target.session_id)
                {
                    let loaded_list = match target.namespace {
                        "code" => loaded_code_rels,
                        "engines" => loaded_eng_rels,
                        _ => loaded_code_rels,
                    };
                    probe_list.extend(loaded_list.iter().cloned());
                }
                if let Some((_, durable_code_rels, durable_eng_rels)) =
                    sessions.durable_disk_probe_paths(&target.session_id)
                {
                    let durable_list = match target.namespace {
                        "code" => durable_code_rels,
                        "engines" => durable_eng_rels,
                        _ => durable_code_rels,
                    };
                    probe_list.extend(durable_list);
                }
                for loaded_rel in probe_list {
                    if seen_rels.insert(loaded_rel.clone()) {
                        let full = target.root_dir.join(&loaded_rel);
                        files.push((loaded_rel, full));
                    }
                }
            }
            for (file_idx, (rel, full)) in files.into_iter().enumerate() {
                let Some(sig) = disk_sig(&full) else {
                    continue;
                };
                let key = (
                    inc_sid.clone(),
                    format!("{}:{}", target.namespace, rel),
                );
                let periodic_sweep =
                    (file_idx % CONTENT_SWEEP_STRIDE) == (self.poll_tick as usize % CONTENT_SWEEP_STRIDE);
                if !is_initial_seed && !periodic_sweep && self.sigs.get(&key) == Some(&sig) {
                    keep.insert(key, sig);
                    continue;
                }
                match std::fs::read_to_string(&full) {
                    Ok(content) => {
                        match sessions.ingest_external_code_change(
                            &target.session_id,
                            target.namespace,
                            &rel,
                            &content,
                        ) {
                            Ok(true) => {
                                ingested += 1;
                                keep.insert(key, sig);
                            }
                            Ok(false) => {
                                keep.insert(key, sig);
                            }
                            Err(_) => {
                                if let Some(prev) = self.sigs.get(&key).cloned() {
                                    keep.insert(key, prev);
                                }
                            }
                        }
                    }
                    Err(_) => {
                        if let Some(prev) = self.sigs.get(&key).cloned() {
                            keep.insert(key, prev);
                        }
                    }
                }
            }
        }

        // M28/M29/M30 (`P1-04`, `P1-09`, `P1-10`, `P2-03`): Reconcile disappeared files from BOTH
        // previously observed `self.sigs` AND initial-seed disk-loaded inventory (keyed by
        // `(session_id, incarnation)`!).
        let mut missing_candidates: Vec<(String, String, DiskSig)> = self
            .sigs
            .iter()
            .filter(|((inc_sid, raw_key), _)| {
                open_inc_keys.contains(inc_sid)
                    && !raw_key.starts_with("companion:")
                    && !keep.contains_key(&(inc_sid.clone(), raw_key.clone()))
            })
            .map(|((inc_sid, raw_key), sig)| (inc_sid.clone(), raw_key.clone(), sig.clone()))
            .collect();
        let mut seen_missing: HashSet<(String, String)> = missing_candidates
            .iter()
            .map(|(s, k, _)| (s.clone(), k.clone()))
            .collect();
        let synthetic_sig = DiskSig {
            modified_nanos: None,
            size: 0,
            #[cfg(unix)]
            ino: 0,
            #[cfg(unix)]
            ctime_nanos: None,
        };
        // M33 (`P1-07`): Reconcile missing observed inventory entries on EVERY healthy poll (not
        // just initial seeding!) so files newly published internally between polls and deleted
        // externally before the next poll are immediately reconciled via the locked absence check!
        for inc_sid in &open_inc_keys {
            let Some(sid) = inc_key_to_sid
                .get(inc_sid)
                .cloned()
                .or_else(|| inc_sid.rsplit_once('#').map(|(s, _)| s.to_string()))
            else {
                continue;
            };
            if let Some((pc_rels, code_rels, eng_rels)) = inventories.get(&sid) {
                if initial_seed_pc_sessions.contains(inc_sid)
                    || healthy_pc_sessions.contains(inc_sid)
                {
                    for rel in pc_rels {
                        let pair = (inc_sid.clone(), rel.clone());
                        if !keep.contains_key(&pair) && seen_missing.insert(pair) {
                            missing_candidates.push((
                                inc_sid.clone(),
                                rel.clone(),
                                synthetic_sig.clone(),
                            ));
                        }
                    }
                }
                if initial_seed_code_namespaces.contains(&(inc_sid.clone(), "code"))
                    || healthy_code_namespaces.contains(&(inc_sid.clone(), "code"))
                {
                    for rel in code_rels {
                        let raw_key = format!("code:{rel}");
                        let pair = (inc_sid.clone(), raw_key.clone());
                        if !keep.contains_key(&pair) && seen_missing.insert(pair) {
                            missing_candidates.push((
                                inc_sid.clone(),
                                raw_key,
                                synthetic_sig.clone(),
                            ));
                        }
                    }
                }
                if initial_seed_code_namespaces.contains(&(inc_sid.clone(), "engines"))
                    || healthy_code_namespaces.contains(&(inc_sid.clone(), "engines"))
                {
                    for rel in eng_rels {
                        let raw_key = format!("engines:{rel}");
                        let pair = (inc_sid.clone(), raw_key.clone());
                        if !keep.contains_key(&pair) && seen_missing.insert(pair) {
                            missing_candidates.push((
                                inc_sid.clone(),
                                raw_key,
                                synthetic_sig.clone(),
                            ));
                        }
                    }
                }
            }
        }
        for (inc_sid, raw_key, prev_sig) in missing_candidates {
            let Some(sid) = inc_key_to_sid
                .get(&inc_sid)
                .cloned()
                .or_else(|| inc_sid.rsplit_once('#').map(|(s, _)| s.to_string()))
            else {
                continue;
            };
            if let Some(rel) = raw_key.strip_prefix("code:") {
                if !healthy_code_namespaces.contains(&(inc_sid.clone(), "code")) {
                    keep.insert((inc_sid, raw_key), prev_sig);
                    continue;
                }
                match sessions.ingest_external_code_deletion(&sid, "code", rel) {
                    Ok(true) => ingested += 1,
                    Ok(false) => {}
                    Err(_) => {
                        keep.insert((inc_sid, raw_key), prev_sig);
                    }
                }
            } else if let Some(rel) = raw_key.strip_prefix("engines:") {
                if !healthy_code_namespaces.contains(&(inc_sid.clone(), "engines")) {
                    keep.insert((inc_sid, raw_key), prev_sig);
                    continue;
                }
                match sessions.ingest_external_code_deletion(&sid, "engines", rel) {
                    Ok(true) => ingested += 1,
                    Ok(false) => {}
                    Err(_) => {
                        keep.insert((inc_sid, raw_key), prev_sig);
                    }
                }
            } else {
                if !healthy_pc_sessions.contains(&inc_sid) {
                    keep.insert((inc_sid, raw_key), prev_sig);
                    continue;
                }
                match sessions.ingest_external_pc_deletion(&sid, &raw_key) {
                    Ok(true) => ingested += 1,
                    Ok(false) => {}
                    Err(_) => {
                        keep.insert((inc_sid, raw_key), prev_sig);
                    }
                }
            }
        }

        self.sigs = keep;
        self.dir_scans.retain(|(k, _), _| {
            let inc_sid = k.split(':').next().unwrap_or(k.as_str());
            open_inc_keys.contains(inc_sid)
        });
        self.seeded_sessions.retain(|k| {
            k.split_once(':')
                .is_some_and(|(inc_sid, _)| open_inc_keys.contains(inc_sid))
        });
        self.seeded_code_sessions.retain(|k| {
            k.split_once(':')
                .is_some_and(|(inc_sid, _)| open_inc_keys.contains(inc_sid))
        });
        self.pending_zero
            .retain(|(inc_sid, _)| open_inc_keys.contains(inc_sid));
        ingested
    }
}

/// Handle on the watcher thread. Dropping wakes the thread immediately and joins it cleanly.
pub(crate) struct Watching {
    stop: Arc<AtomicBool>,
    wake_tx: Option<mpsc::SyncSender<()>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.wake_tx.take();
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

pub(crate) fn start_session_pc_watcher_with_ticks(
    sessions: Arc<SessionStore>,
    interval: Duration,
    ticks: Arc<AtomicU64>,
) -> Watching {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let (wake_tx, wake_rx) = mpsc::sync_channel::<()>(0);
    let thread = thread::Builder::new()
        .name("dotwork-pc-watcher".into())
        .spawn(move || {
            let mut watcher = SessionPcWatcher::new();
            while !flag.load(Ordering::Relaxed) {
                match wake_rx.recv_timeout(interval) {
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                watcher.poll(&sessions);
                ticks.fetch_add(1, Ordering::Relaxed);
            }
        })
        .expect("pc watcher thread");
    Watching {
        stop,
        wake_tx: Some(wake_tx),
        thread: Some(thread),
    }
}

pub(crate) fn start_session_pc_watcher(
    sessions: Arc<SessionStore>,
    interval: Duration,
) -> Watching {
    start_session_pc_watcher_with_ticks(sessions, interval, Arc::new(AtomicU64::new(0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::designer::LlmDesignerProvider;
    use crate::dotproj::{DotprojArchive, PcEntrypoint};
    use crate::sessions::OpenSessionInput;
    use crate::vision::AutoVisionProvider;

    fn test_store() -> Arc<SessionStore> {
        SessionStore::new(
            LlmDesignerProvider::from_env(),
            AutoVisionProvider::from_env(),
            false,
        )
    }

    #[test]
    fn session_pc_watcher_ingests_external_edit_emits_refactor_suggestions_and_suppresses_echo() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("demo.dotproj");

        let ui_v1 = "target html\n\npublic component Badge {\n  render span { text \"ok\" }\n}\n";
        let page_v1 =
            "target html\nimport \"./ui.pc\" as ui\n\npublic component Page {\n  render div { ui.Badge() }\n}\n";

        let mut archive = DotprojArchive::new("demo", "Demo");
        archive.manifest.engine = Some("html".to_string());
        archive.manifest.pc_entries = vec![
            PcEntrypoint {
                id: "page".into(),
                path: "page.pc".into(),
                target: "html".into(),
                label: "Page".into(),
                active: true,
            },
            PcEntrypoint {
                id: "ui".into(),
                path: "ui.pc".into(),
                target: "html".into(),
                label: "UI".into(),
                active: false,
            },
        ];
        archive.pc_files.insert("ui.pc".into(), ui_v1.into());
        archive.pc_files.insert("page.pc".into(), page_v1.into());
        archive.write_dir(&proj_dir).unwrap();

        let store = test_store();
        let (sid, initial_rev, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj_dir.clone()),
                ..Default::default()
            })
            .unwrap();
        let mut rx = store.subscribe();
        let mut watcher = SessionPcWatcher::new();

        assert_eq!(watcher.poll(&store), 0);
        let rev_after_seed = store.snapshot(&sid).unwrap().0;
        assert_eq!(rev_after_seed, initial_rev);

        let ui_studio =
            "target html\n\npublic component Badge {\n  render span { text \"studio\" }\n}\n";
        store
            .write_pc_file(&sid, "ui.pc", ui_studio, "designer")
            .unwrap();
        let rev_after_studio = store.snapshot(&sid).unwrap().0;
        while rx.try_recv().is_ok() {}
        std::fs::write(proj_dir.join("pc").join("ui.pc"), ui_studio).unwrap();
        assert_eq!(watcher.poll(&store), 0, "self-echo write must be suppressed");
        let rev_after_echo = store.snapshot(&sid).unwrap().0;
        assert_eq!(rev_after_echo, rev_after_studio);
        assert!(rx.try_recv().is_err(), "self-echo must emit zero session events");

        let ui_external =
            "target html\n\npublic component Pill {\n  render span { text \"external\" }\n}\n";
        std::fs::write(proj_dir.join("pc").join("ui.pc"), ui_external).unwrap();
        assert_eq!(watcher.poll(&store), 1);

        let mut saw_suggestions = false;
        while let Ok(ev) = rx.try_recv() {
            if ev.session_id == sid && ev.event_type == "pc_updated" {
                if let Some(arr) = ev
                    .payload
                    .get("refactorSuggestions")
                    .and_then(|v| v.as_array())
                {
                    if !arr.is_empty() {
                        saw_suggestions = true;
                    }
                }
            }
        }
        assert!(saw_suggestions);
    }

    #[test]
    fn single_file_session_ignores_unrelated_sibling_pc_files() {
        let tmp = tempfile::tempdir().unwrap();
        let main_pc = tmp.path().join("main.pc");
        let sibling_pc = tmp.path().join("unrelated.pc");
        std::fs::write(
            &main_pc,
            "target html\n\npublic component Main {\n  render div { text \"hi\" }\n}\n",
        )
        .unwrap();
        std::fs::write(
            &sibling_pc,
            "target html\n\npublic component Other {\n  render div { text \"other\" }\n}\n",
        )
        .unwrap();

        let store = test_store();
        let (_sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(main_pc.clone()),
                ..Default::default()
            })
            .unwrap();
        let mut watcher = SessionPcWatcher::new();
        assert_eq!(watcher.poll(&store), 0);

        std::fs::write(
            &sibling_pc,
            "target html\n\npublic component Other {\n  render div { text \"changed\" }\n}\n",
        )
        .unwrap();
        assert_eq!(watcher.poll(&store), 0);
        assert!(!store.ingest_external_pc_path(&sibling_pc).unwrap());

        std::fs::write(
            &main_pc,
            "target html\n\npublic component Main {\n  render div { text \"updated\" }\n}\n",
        )
        .unwrap();
        assert_eq!(watcher.poll(&store), 1);
        assert!(store.ingest_external_pc_path(&main_pc).unwrap());
    }

    #[test]
    fn watcher_never_overwrites_unsaved_studio_state_on_seed_or_stale_disk_aba() {
        let tmp = tempfile::tempdir().unwrap();
        let main_pc = tmp.path().join("main.pc");
        let v0 = "target html\n\npublic component Main {\n  render div { text \"v0\" }\n}\n";
        let v_a = "target html\n\npublic component Main {\n  render div { text \"studio-A\" }\n}\n";
        let v_b = "target html\n\npublic component Main {\n  render div { text \"studio-B\" }\n}\n";
        let v_ext = "target html\n\npublic component Main {\n  render div { text \"external-C\" }\n}\n";
        std::fs::write(&main_pc, v0).unwrap();

        let store = test_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(main_pc.clone()),
                ..Default::default()
            })
            .unwrap();

        store.write_pc_file(&sid, "main.pc", v_a, "studio").unwrap();
        let mut watcher = SessionPcWatcher::new();
        assert_eq!(watcher.poll(&store), 0);
        assert_eq!(store.read_pc_file(&sid, "main.pc").unwrap().as_deref(), Some(v_a));

        store.write_pc_file(&sid, "main.pc", v_b, "studio").unwrap();
        // Stale pre-flush observation of `v_a` while disk holds `v_b` MUST be discarded cleanly!
        assert!(store.ingest_external_pc_change(&sid, "main.pc", v_a).unwrap().is_none());
        assert_eq!(store.read_pc_file(&sid, "main.pc").unwrap().as_deref(), Some(v_b));

        // M27 (`P1-6`): Because `write_pc_file` flushed `v_b` synchronously under
        // `PhysicalDestLocks`, a real external disk revert back to `v_a` (e.g. `git checkout` or
        // IDE undo) MUST be ingested on the very next poll instead of being swallowed as echo!
        std::fs::write(&main_pc, v_a).unwrap();
        assert_eq!(watcher.poll(&store), 1);
        assert_eq!(store.read_pc_file(&sid, "main.pc").unwrap().as_deref(), Some(v_a));

        std::fs::write(&main_pc, v_ext).unwrap();
        assert_eq!(watcher.poll(&store), 1);
        assert_eq!(store.read_pc_file(&sid, "main.pc").unwrap().as_deref(), Some(v_ext));
    }

    #[test]
    fn session_watcher_hot_reloads_external_engine_and_code_edits() {
        let tmp = tempfile::tempdir().unwrap();
        let eng_dir = tmp.path().join("engines").join("demo-game");
        let code_dir = eng_dir.join("code");
        std::fs::create_dir_all(&code_dir).unwrap();

        let schema_json = r#"{"id":"custom/demo-game","label":"Demo Game","elements":[{"tag":"Box","args":[{"name":"x","type":"number"}]}]}"#;
        let engine_v1 = "export const version = 1;\n";
        let engine_v2 = "export const version = 2;\n";
        let ctrl_v1 = "export const speed = 10;\n";
        let ctrl_v2 = "export const speed = 42;\n";
        let scene_pc = "target custom/demo-game\n\npublic component Scene {\n  render Box b(x: 10)\n}\n";

        let scene_path = eng_dir.join("scene.pc");
        let engine_path = eng_dir.join("engine.ts");
        let ctrl_path = code_dir.join("controller.ts");
        std::fs::write(eng_dir.join("schema.json"), schema_json).unwrap();
        std::fs::write(&engine_path, engine_v1).unwrap();
        std::fs::write(&ctrl_path, ctrl_v1).unwrap();
        std::fs::write(&scene_path, scene_pc).unwrap();

        let store = test_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(scene_path),
                ..Default::default()
            })
            .unwrap();

        let mut watcher = SessionPcWatcher::new();
        assert_eq!(watcher.poll(&store), 0);

        // External edit to engine.ts updates live workspace & bundle_engine_file automatically
        std::fs::write(&engine_path, engine_v2).unwrap();
        assert_eq!(watcher.poll(&store), 1);
        let eng_bundle = store.bundle_engine_file(&sid, "demo-game/engine.ts").unwrap();
        assert!(eng_bundle.ok);
        assert!(eng_bundle.js.contains("version = 2"));

        // External edit to sibling code/controller.ts updates live workspace & bundle_code_file
        std::fs::write(&ctrl_path, ctrl_v2).unwrap();
        assert!(watcher.poll(&store) >= 1);
        assert_eq!(watcher.poll(&store), 0); // zero echo on steady state
        let code_bundle = store
            .bundle_code_file(&sid, "controller.ts", crate::code_bundler::BundleTarget::WebEsm)
            .unwrap();
        assert!(code_bundle.ok);
        assert!(code_bundle.js.contains("speed = 42"));
    }

    #[test]
    fn m29_watcher_first_poll_deletes_single_file_delete_and_allowed_roots_confinement() {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("proj");
        let pc_dir = proj.join("pc");
        std::fs::create_dir_all(&pc_dir).unwrap();
        let a_pc = pc_dir.join("a.pc");
        let b_pc = pc_dir.join("b.pc");
        std::fs::write(
            &a_pc,
            "target html\npublic component A { render div { text \"a1\" } }\n",
        )
        .unwrap();
        std::fs::write(
            &b_pc,
            "target html\npublic component B { render div { text \"b1\" } }\n",
        )
        .unwrap();

        let store = test_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                ..Default::default()
            })
            .unwrap();
        assert!(store.read_pc_file(&sid, "b.pc").unwrap().is_some());

        // M29 (`P1-09`): Delete `b.pc` AND edit `a.pc` BEFORE the VERY FIRST watcher poll!
        std::fs::remove_file(&b_pc).unwrap();
        std::fs::write(
            &a_pc,
            "target html\npublic component A { render div { text \"a2-before-first-poll\" } }\n",
        )
        .unwrap();
        let mut watcher = SessionPcWatcher::new();
        let ingested = watcher.poll(&store);
        assert!(
            ingested >= 2,
            "P1-09: first poll MUST reconcile both pre-poll edit and pre-poll delete (got {ingested})"
        );
        assert!(
            store.read_pc_file(&sid, "b.pc").unwrap().is_none(),
            "P1-09: file deleted before first poll MUST be removed from session!"
        );
        assert!(
            store
                .read_pc_file(&sid, "a.pc")
                .unwrap()
                .unwrap()
                .contains("a2-before-first-poll"),
            "P1-09: file edited before first poll MUST be ingested!"
        );

        // Delete the entire watched `pc/` directory -> confirmed NotFound reconciles `a.pc` deletion!
        std::fs::remove_dir_all(&pc_dir).unwrap();
        assert!(
            watcher.poll(&store) >= 1,
            "P1-09: deleting watched pc/ root dir MUST reconcile file deletions!"
        );
        assert!(
            store.read_pc_file(&sid, "a.pc").unwrap().is_none(),
            "P1-09: a.pc must be removed after pc/ root dir is deleted!"
        );

        // Single-file `.pc` session deletion MUST still emit a watched target and reconcile deletion!
        let single_dir = tmp.path().join("single");
        std::fs::create_dir_all(&single_dir).unwrap();
        let solo_pc = single_dir.join("solo.pc");
        std::fs::write(
            &solo_pc,
            "target html\npublic component Solo { render div { text \"solo\" } }\n",
        )
        .unwrap();
        let (solo_sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(solo_pc.clone()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(watcher.poll(&store), 0);
        std::fs::remove_file(&solo_pc).unwrap();
        assert!(
            watcher.poll(&store) >= 1,
            "P1-09: deleting single-file session's .pc entry MUST reconcile deletion!"
        );
        assert!(
            store.read_pc_file(&solo_sid, "solo.pc").unwrap().is_none(),
            "P1-09: single-file solo.pc must be removed from session after disk delete!"
        );
        // M30 (`P1-09`): Recreating deleted `solo.pc` MUST still be watched and re-ingested!
        std::fs::write(
            &solo_pc,
            "target html\npublic component Solo { render div { text \"solo-recreated\" } }\n",
        )
        .unwrap();
        assert!(
            watcher.poll(&store) >= 1,
            "M30 P1-09: recreating deleted single-file solo.pc MUST be re-ingested!"
        );
        assert!(
            store
                .read_pc_file(&solo_sid, "solo.pc")
                .unwrap()
                .unwrap()
                .contains("solo-recreated"),
            "M30 P1-09: recreated solo.pc contents must appear in workspace!"
        );

        // M29 (`P1-10`): Tightening `allowed_roots` excludes out-of-root sessions from
        // `watched_pc_targets()` AND blocks `notify_companion_source_changed`!
        let other_root = tmp.path().join("only-this-root");
        std::fs::create_dir_all(&other_root).unwrap();
        store.set_allowed_roots(vec![other_root]);
        assert!(
            store.watched_pc_targets().is_empty(),
            "P1-10: out-of-root sessions MUST be excluded from watched_pc_targets()"
        );
        assert!(
            !store.notify_companion_source_changed(&solo_sid, "App.swift"),
            "P1-10: notify_companion_source_changed MUST reject out-of-root session!"
        );
    }

    #[test]
    fn m30_watcher_unpublished_code_deep_files_incarnation_reuse_and_equal_mtime() {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("proj-m30");
        let pc_dir = proj.join("pc");
        let deep_dir = pc_dir.join("d1/d2/d3/d4/d5/d6/d7");
        let code_dir = proj.join("code");
        std::fs::create_dir_all(&deep_dir).unwrap();
        std::fs::create_dir_all(&code_dir).unwrap();
        std::fs::write(
            proj.join("project.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "format": "dotwork.project",
                "version": 1,
                "id": "m30-watcher",
                "title": "M30 Watcher",
                "engine": "html",
                "designs": [],
                "pcEntries": []
            }))
            .unwrap(),
        )
        .unwrap();
        let deep_pc = deep_dir.join("deep.pc");
        let eq_pc = pc_dir.join("eq.pc");
        let app_ts = code_dir.join("app.ts");
        std::fs::write(
            &deep_pc,
            "target html\npublic component Deep { render div { text \"deep-v1\" } }\n",
        )
        .unwrap();
        std::fs::write(
            &eq_pc,
            "target html\npublic component Eq { render div { text \"alpha1\" } }\n",
        )
        .unwrap();
        std::fs::write(&app_ts, "export const v = 'disk-A';\n").unwrap();

        let store = test_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                session_id: Some("ws-m30-reuse".to_string()),
                source_path: Some(proj.clone()),
                ..Default::default()
            })
            .unwrap();
        assert!(
            store
                .read_pc_file(&sid, "d1/d2/d3/d4/d5/d6/d7/deep.pc")
                .unwrap()
                .is_some(),
            "M30 P1-11: depth-7 .pc file must load at startup"
        );

        // 1. M30 (`P1-10`): Before first poll, write unpublished in-memory edits to `app.ts` AND
        //    create a brand-new memory-only `mem_only.ts` via `write_code_file`. First poll MUST
        //    NOT overwrite `app.ts` with unchanged disk-A and MUST NOT delete `mem_only.ts`!
        store
            .write_code_file(&sid, "app.ts", "export const v = 'studio-B';\n")
            .unwrap();
        store
            .write_code_file(&sid, "mem_only.ts", "export const mem = 1;\n")
            .unwrap();
        let mut watcher = SessionPcWatcher::new();
        let _ = watcher.poll(&store);
        assert_eq!(
            store.read_code_file(&sid, "app.ts").unwrap().as_deref(),
            Some("export const v = 'studio-B';\n"),
            "M30 P1-10: first poll MUST NOT overwrite unpublished Studio code edit when disk is unchanged!"
        );
        assert_eq!(
            store.read_code_file(&sid, "mem_only.ts").unwrap().as_deref(),
            Some("export const mem = 1;\n"),
            "M30 P1-10: first poll MUST NOT delete memory-only code file that never existed on disk!"
        );
        // Once disk ACTUALLY changes to disk-C, watcher ingests it!
        std::fs::write(&app_ts, "export const v = 'disk-C';\n").unwrap();
        assert!(watcher.poll(&store) >= 1);
        assert_eq!(
            store.read_code_file(&sid, "app.ts").unwrap().as_deref(),
            Some("export const v = 'disk-C';\n"),
            "M30 P1-10: genuine external edit on disk MUST still be ingested!"
        );

        // 2. M30 (`P1-11`): Depth-7 loaded `.pc` file edits are observed even beyond MAX_DEPTH=6!
        std::fs::write(
            &deep_pc,
            "target html\npublic component Deep { render div { text \"deep-v2\" } }\n",
        )
        .unwrap();
        assert!(
            watcher.poll(&store) >= 1,
            "M30 P1-11: depth-7 loaded .pc file edit MUST be ingested!"
        );
        assert!(
            store
                .read_pc_file(&sid, "d1/d2/d3/d4/d5/d6/d7/deep.pc")
                .unwrap()
                .unwrap()
                .contains("deep-v2")
        );

        // 3. M30 (`P2-02`): Equal-size replacement preserving exact mtime MUST be detected!
        let orig_mtime = std::fs::metadata(&eq_pc).unwrap().modified().unwrap();
        let replacement = "target html\npublic component Eq { render div { text \"omega9\" } }\n";
        assert_eq!(
            replacement.len(),
            "target html\npublic component Eq { render div { text \"alpha1\" } }\n".len()
        );
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&eq_pc)
            .unwrap();
        use std::io::Write as _;
        f.write_all(replacement.as_bytes()).unwrap();
        let _ = f.set_modified(orig_mtime);
        drop(f);
        let mut saw_eq = false;
        for _ in 0..17 {
            let _ = watcher.poll(&store);
            if store
                .read_pc_file(&sid, "eq.pc")
                .unwrap()
                .unwrap()
                .contains("omega9")
            {
                saw_eq = true;
                break;
            }
        }
        assert!(
            saw_eq,
            "M30 P2-02: equal-size equal-mtime edit MUST be detected via ctime/ino or periodic content sweep!"
        );

        // 4. M30 (`P2-03`): Close and reopen under the EXACT SAME workspace ID, delete `eq.pc`
        //    before the replacement session's first poll -> fresh seed MUST reconcile deletion!
        let _ = store.close_session(&sid);
        let (sid2, _, _) = store
            .open_session(OpenSessionInput {
                session_id: Some("ws-m30-reuse".to_string()),
                source_path: Some(proj.clone()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(sid2, sid);
        assert!(store.read_pc_file(&sid2, "eq.pc").unwrap().is_some());
        std::fs::remove_file(&eq_pc).unwrap();
        assert!(
            watcher.poll(&store) >= 1,
            "M30 P2-03: reopened workspace reusing same ID MUST perform fresh initial seed reconciliation!"
        );
        assert!(
            store.read_pc_file(&sid2, "eq.pc").unwrap().is_none(),
            "M30 P2-03: eq.pc deleted before replacement session's first poll MUST be removed!"
        );
    }

    #[test]
    fn m31_watcher_retained_code_baseline_channel_leases_and_deep_delete_recreate() {
        use crate::channel::{ChannelPolicy, HelloRequest, Principal, PrincipalBadge};
        use crate::reconciler::FieldPath;

        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("m31-watch");
        let pc_dir = proj.join("pc");
        let code_dir = proj.join("code");
        let deep_dir = pc_dir.join("d1/d2/d3/d4/d5/d6/d7");
        std::fs::create_dir_all(&deep_dir).unwrap();
        std::fs::create_dir_all(&code_dir).unwrap();
        std::fs::write(
            proj.join("project.json"),
            serde_json::json!({
                "format": "dotwork.project",
                "version": 1,
                "id": "m31-watch",
                "title": "M31Watch",
                "engine": "html",
                "designs": [],
                "pcEntries": [{ "id": "card", "path": "card.pc", "target": "html", "label": "Card", "active": true }]
            })
            .to_string(),
        )
        .unwrap();
        let card_pc = pc_dir.join("card.pc");
        let deep_pc = deep_dir.join("deep.pc");
        let app_ts = code_dir.join("app.ts");
        std::fs::write(&card_pc, "target html\npublic component Card { render div { text \"v1\" } }\n").unwrap();
        std::fs::write(&deep_pc, "target html\npublic component Deep { render div { text \"deep-v1\" } }\n").unwrap();
        std::fs::write(&app_ts, "export const v = 'A';\n").unwrap();

        let store = test_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                ..Default::default()
            })
            .unwrap();
        let mut watcher = SessionPcWatcher::new();
        let _ = watcher.poll(&store);

        // 1. M31 (`P0-02` Repro A): External edit A -> B ingested, then unpublished Studio edit B -> C,
        //    then 20 periodic content-sweep ticks with disk STILL at B -> MUST preserve C!
        std::fs::write(&app_ts, "export const v = 'B';\n").unwrap();
        assert!(watcher.poll(&store) >= 1);
        assert_eq!(store.read_code_file(&sid, "app.ts").unwrap().as_deref(), Some("export const v = 'B';\n"));

        store.write_code_file(&sid, "app.ts", "export const v = 'C-unpublished';\n").unwrap();
        for _ in 0..20 {
            let _ = watcher.poll(&store);
        }
        assert_eq!(
            store.read_code_file(&sid, "app.ts").unwrap().as_deref(),
            Some("export const v = 'C-unpublished';\n"),
            "M31 P0-02: periodic content sweep MUST NOT clobber unpublished Studio edit C back to unchanged disk B!"
        );

        // 2. M31 (`P1-04`): Active channel lease (NO hard FieldLock!) blocks BOTH external code
        //    edit AND external deletions of `.pc` and `code/*`!
        let alice_p = Principal {
            id: "u:alice-w".to_string(),
            policy: ChannelPolicy::Editor,
            on_behalf_of: None,
            badge: PrincipalBadge::Guest,
        };
        let hello: HelloRequest = serde_json::from_value(serde_json::json!({
            "protocolVersion": 1,
            "profile": { "name": "Alice" }
        }))
        .unwrap();
        let w = store.join_channel(&sid, alice_p, &hello).unwrap();
        let pc_lease = store
            .acquire_channel_lease(&sid, &w.session_id, FieldPath::parse("pc/card.pc"), 60_000)
            .unwrap();
        let code_lease = store
            .acquire_channel_lease(&sid, &w.session_id, FieldPath::parse("code/app.ts"), 60_000)
            .unwrap();

        std::fs::write(&app_ts, "export const v = 'D-blocked-by-lease';\n").unwrap();
        std::fs::remove_file(&card_pc).unwrap();
        let _ = watcher.poll(&store);
        assert_eq!(
            store.read_code_file(&sid, "app.ts").unwrap().as_deref(),
            Some("export const v = 'C-unpublished';\n"),
            "M31 P1-04: active channel lease MUST block watcher code replacement!"
        );
        assert!(
            store.read_pc_file(&sid, "card.pc").unwrap().is_some(),
            "M31 P1-04: active channel lease MUST block watcher .pc deletion!"
        );

        // Release both leases -> watcher immediately reconciles `app.ts` edit and `card.pc` delete!
        store.release_lease(&sid, &pc_lease.id).unwrap();
        store.release_lease(&sid, &code_lease.id).unwrap();
        assert!(watcher.poll(&store) >= 2);
        assert_eq!(
            store.read_code_file(&sid, "app.ts").unwrap().as_deref(),
            Some("export const v = 'D-blocked-by-lease';\n")
        );
        assert!(store.read_pc_file(&sid, "card.pc").unwrap().is_none());

        // 3. M31 (`P0-02` Repro B): Delete `app.ts` immediately after external ingestion -> MUST
        //    remove `app.ts` from workspace (no ghost document)!
        std::fs::remove_file(&app_ts).unwrap();
        assert!(watcher.poll(&store) >= 1);
        assert!(
            store.read_code_file(&sid, "app.ts").unwrap().is_none(),
            "M31 P0-02: deleting code file right after external edit MUST NOT leave ghost document!"
        );

        // 4. M31 (`P1-07`): Delete depth-7 `.pc` file, confirm watcher removes it, then RECREATE it
        //    at the exact same depth-7 path -> watcher MUST immediately re-ingest it!
        std::fs::remove_file(&deep_pc).unwrap();
        assert!(watcher.poll(&store) >= 1);
        assert!(store.read_pc_file(&sid, "d1/d2/d3/d4/d5/d6/d7/deep.pc").unwrap().is_none());

        std::fs::write(
            &deep_pc,
            "target html\npublic component Deep { render div { text \"deep-recreated\" } }\n",
        )
        .unwrap();
        assert!(
            watcher.poll(&store) >= 1,
            "M31 P1-07: recreating a deleted depth-7 admitted .pc file MUST be detected by watcher!"
        );
        assert!(
            store
                .read_pc_file(&sid, "d1/d2/d3/d4/d5/d6/d7/deep.pc")
                .unwrap()
                .unwrap()
                .contains("deep-recreated")
        );
    }

    #[test]
    fn m32_watcher_internal_publish_baseline_and_pc_invalid_lease() {
        use crate::channel::{ChannelPolicy, HelloRequest, Principal, PrincipalBadge};
        use crate::reconciler::FieldPath;

        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("m32-watch");
        let pc_dir = proj.join("pc");
        let code_dir = proj.join("code");
        std::fs::create_dir_all(&pc_dir).unwrap();
        std::fs::create_dir_all(&code_dir).unwrap();
        std::fs::write(
            proj.join("project.json"),
            serde_json::json!({
                "format": "dotwork.project",
                "version": 1,
                "id": "m32-watch",
                "title": "M32Watch",
                "engine": "html",
                "designs": [],
                "pcEntries": [{ "id": "card", "path": "card.pc", "target": "html", "label": "Card", "active": true }]
            })
            .to_string(),
        )
        .unwrap();
        let card_pc = pc_dir.join("card.pc");
        let app_ts = code_dir.join("app.ts");
        std::fs::write(&card_pc, "target html\npublic component Card { render div { text \"v1\" } }\n").unwrap();
        std::fs::write(&app_ts, "export const v = 'A';\n").unwrap();

        let store = test_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                ..Default::default()
            })
            .unwrap();
        let mut watcher = SessionPcWatcher::new();

        // 1. M32 (`P1-08`): Publish code B internally via live-draft Keep (`live_draft_save`)
        //    BEFORE any watcher poll, then author unpublished Studio edit C -> watcher MUST
        //    advance baseline to B on publish and NEVER clobber C back to B!
        let staged = store
            .live_draft_stage_files(
                &sid,
                None,
                vec![(
                    "code/app.ts".to_string(),
                    "export const v = 'B-published';\n".to_string(),
                )],
                vec![],
                "u",
                "stage B",
                None,
            )
            .unwrap();
        assert_eq!(staged["ok"], true, "stage B should succeed: {staged}");
        let saved = store
            .live_draft_save(&sid, None, None, true, false, "u", "keep B")
            .unwrap();
        assert_eq!(saved["ok"], true, "keep B should succeed: {saved}");
        assert_eq!(std::fs::read_to_string(&app_ts).unwrap(), "export const v = 'B-published';\n");

        store
            .write_code_file(&sid, "app.ts", "export const v = 'C-unpublished-after-publish';\n")
            .unwrap();
        for _ in 0..20 {
            let _ = watcher.poll(&store);
        }
        assert_eq!(
            store.read_code_file(&sid, "app.ts").unwrap().as_deref(),
            Some("export const v = 'C-unpublished-after-publish';\n"),
            "M32 P1-08: internal disk publication MUST advance watched_disk_code_fps so watcher never clobbers subsequent unpublished edit C!"
        );

        // 2. M32 (`P1-07`): Active channel lease blocks invalid-syntax external `.pc` overwrite!
        let alice_p = Principal {
            id: "u:alice-m32".to_string(),
            policy: ChannelPolicy::Editor,
            on_behalf_of: None,
            badge: PrincipalBadge::Guest,
        };
        let hello: HelloRequest = serde_json::from_value(serde_json::json!({
            "protocolVersion": 1,
            "profile": { "name": "Alice" }
        }))
        .unwrap();
        let w = store.join_channel(&sid, alice_p, &hello).unwrap();
        let pc_lease = store
            .acquire_channel_lease(&sid, &w.session_id, FieldPath::parse("pc/card.pc"), 60_000)
            .unwrap();
        std::fs::write(&card_pc, "target html\npublic component BROKEN {{{{").unwrap();
        let _ = watcher.poll(&store);
        assert!(
            store.read_pc_file(&sid, "card.pc").unwrap().unwrap().contains("\"v1\""),
            "M32 P1-07: active channel lease MUST block invalid-syntax external .pc overwrite!"
        );
        store.release_lease(&sid, &pc_lease.id).unwrap();
        assert!(watcher.poll(&store) >= 1);
        assert!(store.read_pc_file(&sid, "card.pc").unwrap().unwrap().contains("BROKEN"));
    }

    #[test]
    fn m33_watcher_valid_pc_lease_and_interpoll_delete() {
        use crate::channel::{ChannelPolicy, HelloRequest, Principal, PrincipalBadge};
        use crate::reconciler::FieldPath;

        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("m33-watch");
        let pc_dir = proj.join("pc");
        let code_dir = proj.join("code");
        std::fs::create_dir_all(&pc_dir).unwrap();
        std::fs::create_dir_all(&code_dir).unwrap();
        std::fs::write(
            proj.join("project.json"),
            serde_json::json!({
                "format": "dotwork.project",
                "version": 1,
                "id": "m33-watch",
                "title": "M33Watch",
                "engine": "html",
                "designs": [],
                "pcEntries": [{ "id": "card", "path": "card.pc", "target": "html", "label": "Card", "active": true }]
            })
            .to_string(),
        )
        .unwrap();
        let card_pc = pc_dir.join("card.pc");
        std::fs::write(&card_pc, "target html\npublic component Card { render div { text \"v1\" } }\n").unwrap();
        std::fs::write(code_dir.join("base.ts"), "export const base = 1;\n").unwrap();

        let store = test_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(proj.clone()),
                ..Default::default()
            })
            .unwrap();
        let mut watcher = SessionPcWatcher::new();
        // Complete initial watcher seeding first!
        let _ = watcher.poll(&store);

        // 1. M33 (`P1-01`): Active channel lease MUST block VALID-syntax external `.pc` edits
        //    (including gross rewrites) and MUST NOT revoke the active lease!
        let alice_p = Principal {
            id: "u:alice-m33".to_string(),
            policy: ChannelPolicy::Editor,
            on_behalf_of: None,
            badge: PrincipalBadge::Guest,
        };
        let hello: HelloRequest = serde_json::from_value(serde_json::json!({
            "protocolVersion": 1,
            "profile": { "name": "Alice" }
        }))
        .unwrap();
        let w = store.join_channel(&sid, alice_p, &hello).unwrap();
        let pc_lease = store
            .acquire_channel_lease(&sid, &w.session_id, FieldPath::parse("pc/card.pc"), 60_000)
            .unwrap();
        std::fs::write(
            &card_pc,
            "target html\npublic component CompletelyRewritten { render section { span { text \"v2-valid-leased\" } } }\n",
        )
        .unwrap();
        let _ = watcher.poll(&store);
        assert!(
            store.read_pc_file(&sid, "card.pc").unwrap().unwrap().contains("\"v1\""),
            "M33 P1-01: active channel lease MUST block valid-syntax external .pc overwrite!"
        );
        // Releasing the lease must succeed (proving the lease was NOT revoked by gross rewrite!)
        // and the next poll must ingest the valid external edit.
        store.release_lease(&sid, &pc_lease.id).unwrap();
        assert!(watcher.poll(&store) >= 1);
        assert!(
            store
                .read_pc_file(&sid, "card.pc")
                .unwrap()
                .unwrap()
                .contains("v2-valid-leased"),
            "M33 P1-01: external .pc edit must ingest cleanly once lease is released!"
        );

        // 2. M33 (`P1-07`): After initial seeding, publish a brand-new `code/ephemeral.ts`
        //    internally via Keep, then delete it externally BEFORE the next watcher poll ->
        //    next healthy poll MUST detect and reconcile the deletion!
        let staged = store
            .live_draft_stage_files(
                &sid,
                None,
                vec![("code/ephemeral.ts".to_string(), "export const e = 42;\n".to_string())],
                vec![],
                "u",
                "stage ephemeral",
                None,
            )
            .unwrap();
        assert_eq!(staged["ok"], true);
        let saved = store
            .live_draft_save(&sid, None, None, true, false, "u", "keep ephemeral")
            .unwrap();
        assert_eq!(saved["ok"], true);
        let eph_path = code_dir.join("ephemeral.ts");
        assert!(eph_path.exists());
        assert_eq!(
            store.read_code_file(&sid, "ephemeral.ts").unwrap().as_deref(),
            Some("export const e = 42;\n")
        );
        // External delete BEFORE the watcher has ever observed `ephemeral.ts`!
        std::fs::remove_file(&eph_path).unwrap();
        let ingested = watcher.poll(&store);
        assert!(
            ingested >= 1,
            "M33 P1-07: healthy poll MUST reconcile deletion of newly published file deleted between polls!"
        );
        assert_eq!(
            store.read_code_file(&sid, "ephemeral.ts").unwrap(),
            None,
            "M33 P1-07: deleted newly published code file MUST be removed from workspace!"
        );
    }
}
