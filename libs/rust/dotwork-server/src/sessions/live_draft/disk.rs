//! Live-draft disk path resolution, baselines, companions, and two-phase main flush
//! extracted from `sessions/live_draft.rs`.

use super::*;

/// Shared canonical resolver for both `pc/*` and non-`.pc` (`code/*`, `assets/*`) workspace keys.
/// For `code/<rel>`, distinguishes real `project.json` / `<root>/code/` projects from Vite/React
/// host files mapped under `code/src/...`, and fails closed if both `<root>/code/<rel>` and
/// `<root>/<rel>` exist simultaneously on disk!
pub(crate) fn resolve_ws_path_on_disk_checked(
    s: &crate::sessions::Session,
    ws_path: &str,
) -> Result<Option<PathBuf>, String> {
    // Packed archive files (`.dotproj`, `.dotwork`) NEVER map workspace keys to loose files in
    // their parent directory or ancestor repo!
    if s.is_archive_session() {
        return Ok(None);
    }
    if let Some(rel) = ws_path.strip_prefix("pc/") {
        let Some(base) = s.pc_disk_base_dir() else {
            return Ok(None);
        };
        return Ok(Some(base.join(rel)));
    }
    let Some(root) = s.project_root.as_ref().or(s.source_path.as_ref()) else {
        return Ok(None);
    };
    if let Some(rel) = ws_path.strip_prefix("code/") {
        let p = Path::new(rel);
        if rel.is_empty()
            || p.is_absolute()
            || p.components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(format!("Unsafe non-.pc workspace path `{ws_path}`."));
        }
        // Single-file `.pc` sessions resolve `code/*` EXCLUSIVELY under their recorded sibling
        // `code_root_dir` (`<src_dir>/code`), NEVER falling back to an unrelated ancestor repo file!
        if s.pc_root_dir.is_some() {
            return Ok(s.code_root_dir.as_ref().map(|r| r.join(rel)));
        }
        // Fail closed when both `<project>/code/<rel>` and `<project>/<rel>` exist simultaneously.
        let cand_code = root.join("code").join(rel);
        let cand_root = root.join(rel);
        if cand_code.exists() && cand_root.exists() {
            return Err(format!(
                "Ambiguous host file path `{ws_path}`: both `{}` and `{}` exist on disk.",
                cand_code.display(),
                cand_root.display()
            ));
        }
        if let Some(ref code_root) = s.code_root_dir {
            // Plain Vite/React folder (`code_root == root`): prefer an existing `<root>/code/<rel>`
            // over `<root>/<rel>` so folders that happen to have a real `code/` subdir write to it!
            if code_root == root {
                if cand_code.exists() {
                    return Ok(Some(cand_code));
                }
                return Ok(Some(cand_root));
            }
            // `project.json` project (`code_root == <root>/code`): prefer `<root>/code/<rel>`,
            // falling back to `<root>/<rel>` only when `<root>/<rel>` already exists (hybrid repo).
            let canonical = code_root.join(rel);
            if canonical.exists() || !cand_root.exists() {
                return Ok(Some(canonical));
            }
            return Ok(Some(cand_root));
        }
        if cand_code.exists() || root.join("project.json").is_file() {
            return Ok(Some(cand_code));
        }
        return Ok(Some(cand_root));
    }
    if let Some(rel) = ws_path.strip_prefix("engines/") {
        let p = Path::new(rel);
        if rel.is_empty()
            || p.is_absolute()
            || p.components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(format!("Unsafe non-.pc workspace path `{ws_path}`."));
        }
        if let Some(ref eng_root) = s.engines_root_dir {
            return Ok(Some(eng_root.join(rel)));
        }
        return Ok(Some(root.join("engines").join(rel)));
    }
    let p = Path::new(ws_path);
    if ws_path.is_empty()
        || p.is_absolute()
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!("Unsafe workspace path `{ws_path}`."));
    }
    Ok(Some(root.join(ws_path)))
}

pub(super) fn resolve_ws_path_on_disk(s: &crate::sessions::Session, ws_path: &str) -> Option<PathBuf> {
    resolve_ws_path_on_disk_checked(s, ws_path).ok().flatten()
}

pub(super) const MISSING_BASELINE_SENTINEL: &str = "__MISSING__";

/// Single canonical ancestor-walking disk baseline resolver shared by Fork (`history_create_take`),
/// Keep (`live_draft_save`), and `history_apply(main)`:
/// walks `beat_id` and its non-`main` ancestors (stopping at `lca(main, beat_id)`), collecting
/// per-path baselines from both `s.beat_disk_baselines` and any non-`main` ref currently pointing
/// at each visited beat so advancing a Take tip or forking a historical beat NEVER drops freshness
/// obligations.
pub(crate) fn resolve_beat_disk_baselines(
    s: &crate::sessions::Session,
    beat_id: &str,
) -> BTreeMap<String, String> {
    let h = s.workspace.history();
    let stop_lca = h.lca_beat(h.live_beat_id(), beat_id);
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut cur = Some(beat_id.to_string());
    let mut seen: BTreeSet<String> = BTreeSet::new();
    while let Some(bid) = cur {
        if !seen.insert(bid.clone()) {
            break;
        }
        if stop_lca.as_deref() == Some(bid.as_str()) {
            break;
        }
        if let Some(map) = s.beat_disk_baselines.get(&bid) {
            for (k, v) in map {
                out.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        for (ref_name, ref_beat) in h.refs() {
            if ref_name.as_str() != MAIN_REF && ref_beat.as_str() == bid.as_str() {
                if let Some(map) = s.draft_disk_baselines.get(ref_name) {
                    for (k, v) in map {
                        out.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                }
            }
        }
        cur = h.get_beat(&bid).and_then(|b| b.parent_id.clone());
    }
    out
}

/// Verify disk freshness for `history_apply(..., "main", ...)` using the SAME safety contract as
/// Keep:
/// 1. Every disk file in `changed_paths` must still match `main`'s current tree (blocks dirty
///    uncommitted IDE edits), EXCEPT unloaded Vite host files not in `main` whose disk fingerprint
///    matches a recorded Take/beat first-touch baseline!
/// 2. If any pick has recorded first-touch baselines along its non-`main` ancestry (including
///    restarted Takes, advanced tips, historical forks, and cross-Take compositions), disk must
///    still match that recorded baseline — UNLESS all picks are `FullGraph` `.pc` merges with a
///    real diverged DAG LCA whose fingerprint equals the baseline AND disk matches `main`!
/// 3. If any pick is element-scoped (`!FullGraph`) and has diverged from `main` via an LCA, disk
///    must still match the fork-point LCA (never silently overwrite a collaborator's newer element!).
pub(crate) fn verify_history_apply_main_freshness(
    s: &crate::sessions::Session,
    picks: &[DraftPick],
    changed_paths: &[String],
) -> Result<BTreeMap<PathBuf, String>, String> {
    let h = s.workspace.history();
    let main_view = h.live_view();
    let all_full_graph = picks
        .iter()
        .all(|p| matches!(p.scope, CommitScope::FullGraph));

    let pick_baselines: Vec<(String, BTreeMap<String, String>)> = picks
        .iter()
        .map(|p| (p.beat_id.clone(), resolve_beat_disk_baselines(s, &p.beat_id)))
        .collect();
    let mut verified_fps: BTreeMap<PathBuf, String> = BTreeMap::new();

    for ws_path in changed_paths {
        let Some(dst) = resolve_ws_path_on_disk_checked(s, ws_path)? else {
            continue;
        };
        let actual_fp = disk_baseline_fingerprint(&dst).map_err(|e| {
            format!("Optimistic concurrency check failed for `{ws_path}`: {e}")
        })?;
        let main_fp = match main_view.read_bytes(ws_path) {
            Some(b) => super::super::sha256_hex(b.as_ref()),
            None => MISSING_BASELINE_SENTINEL.to_string(),
        };
        let rel_label = ws_path
            .strip_prefix("code/")
            .unwrap_or(ws_path.as_str());

        let mut matched_recorded_baseline = false;
        for (bid, map) in &pick_baselines {
            let Some(expected_fp) = map.get(ws_path) else {
                continue;
            };
            if actual_fp == *expected_fp {
                matched_recorded_baseline = true;
            } else {
                // Only allow a diverged-`main` FullGraph 3-way `.pc` merge when THIS SPECIFIC
                // originating pick `bid`'s own fork-point LCA matches `expected_fp` AND disk
                // matches `main` (NEVER let an unrelated sibling pick's LCA excuse a stale pick!).
                let lca_matches = all_full_graph
                    && ws_path.starts_with("pc/")
                    && actual_fp == main_fp
                    && h.lca_beat(h.live_beat_id(), bid)
                        .filter(|lca| lca != h.live_beat_id() && lca != bid)
                        .and_then(|lca| h.project_beat(&lca))
                        .map(|lv| match lv.read_bytes(ws_path) {
                            Some(b) => super::super::sha256_hex(b.as_ref()),
                            None => MISSING_BASELINE_SENTINEL.to_string(),
                        })
                        .as_deref()
                        == Some(expected_fp.as_str());
                if !lca_matches {
                    return Err(format!(
                        "Optimistic concurrency conflict: `{rel_label}` changed on disk since beat `{bid}` started (expected {}, found {}). Pass allowDiskOverwrite: true to overwrite.",
                        short_hash_prefix(expected_fp),
                        short_hash_prefix(&actual_fp)
                    ));
                }
            }
        }

        // Check uncommitted / uningested disk edits relative to current `main` (allowing unloaded
        // host files whose disk state matches a recorded Take/beat baseline).
        let unloaded_host_with_matching_baseline =
            !ws_path.starts_with("pc/") && main_fp == MISSING_BASELINE_SENTINEL && matched_recorded_baseline;
        if actual_fp != main_fp && !unloaded_host_with_matching_baseline {
            return Err(format!(
                "Optimistic concurrency conflict: `{rel_label}` has uncommitted or newer edits on disk (expected {}, found {}). Pass allowDiskOverwrite: true to overwrite.",
                short_hash_prefix(&main_fp),
                short_hash_prefix(&actual_fp)
            ));
        }

        // For any element-scoped pick diverged from `main`, compare the fork-point LCA against
        // disk so scoped `history_apply` never overwrites a collaborator's newer element!
        for pick in picks {
            if matches!(pick.scope, CommitScope::FullGraph) {
                continue;
            }
            if let Some(lca) = h
                .lca_beat(h.live_beat_id(), &pick.beat_id)
                .filter(|lca| lca != h.live_beat_id() && lca != &pick.beat_id)
            {
                if let Some(lca_view) = h.project_beat(&lca) {
                    let lca_fp = match lca_view.read_bytes(ws_path) {
                        Some(b) => super::super::sha256_hex(b.as_ref()),
                        None => MISSING_BASELINE_SENTINEL.to_string(),
                    };
                    if actual_fp != lca_fp {
                        return Err(format!(
                            "Optimistic concurrency conflict: `{rel_label}` changed on `main`/disk since fork point `{lca}` (expected {}, found {}). Pass allowDiskOverwrite: true to overwrite.",
                            short_hash_prefix(&lca_fp),
                            short_hash_prefix(&actual_fp)
                        ));
                    }
                }
            }
        }
        verified_fps.insert(SessionStore::canonical_or_absolute(&dst), actual_fp);
    }
    Ok(verified_fps)
}

/// Safe UTF-8 char-boundary hash prefix (never panics on non-ASCII persisted baseline strings).
pub(super) fn short_hash_prefix(raw: &str) -> String {
    raw.chars().take(12).collect()
}

/// Canonical list of rehydrated host-file pending deletions applicable to `picks` (FullGraph only).
pub(super) fn pending_deletes_for_picks(
    s: &crate::sessions::Session,
    ref_key: &str,
    picks: &[DraftPick],
) -> Vec<String> {
    if picks
        .iter()
        .all(|p| matches!(p.scope, CommitScope::FullGraph))
    {
        s.draft_pending_deletes
            .get(ref_key)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    }
}

/// Canonical review identity hash for a Draft Take: equals the raw tree SHA-256 when there are
/// no out-of-graph rehydrated pending deletions, and folds sorted pending deletion paths in
/// identically across Prepare and Keep whenever pending deletions exist!
/// P1.14: Single canonical effective revision hash for any ref across manifest, source-map,
/// compile-pc, and `live_draft_updated` events (incorporates pending host deletions for non-`main`
/// refs so flight CSS, Vite HMR, overlay cache, and Live Bar always compare the exact same hash).
pub(crate) fn effective_ref_revision_hash(
    s: &crate::sessions::Session,
    ref_name: &str,
    raw_tree_sha: &str,
) -> String {
    if ref_name == MAIN_REF {
        return raw_tree_sha.to_string();
    }
    let pending_dels: Vec<String> = s
        .draft_pending_deletes
        .get(ref_name)
        .map(|set| set.iter().cloned().collect())
        .unwrap_or_default();
    compute_review_draft_hash(raw_tree_sha, &pending_dels)
}

pub(crate) fn compute_review_draft_hash(tree_sha: &str, pending_deletes: &[String]) -> String {
    if pending_deletes.is_empty() {
        return tree_sha.to_string();
    }
    let mut material = format!("draft:{tree_sha}");
    for p in pending_deletes {
        material.push('\0');
        material.push_str("delete:");
        material.push_str(p);
    }
    super::super::sha256_hex(material.as_bytes())
}

/// Single canonical owner for reconciling `draft_pending_deletes` after ANY Take write/compose
/// (`live_draft_stage_files`, `history_commit_on_take`, `history_apply(take)`):
/// - Any write, patch, or Move destination clears a stale pending deletion for that normalized
///   path so a Take can NEVER simultaneously carry live content and an unresolved tombstone!
/// - P1-4: Any Delete (or Move source) of a non-`.pc` path that is NOT materialized in `main`
///   (`live_view`) yet exists on disk (or was tracked in `initial_host_disk_fps` /
///   `last_disk_flushed_non_pc`) records a pending tombstone so write-then-delete on a restarted
///   host deletion stays closed and NEVER silently drops the deletion!
pub(crate) fn reconcile_take_pending_deletes_after_ops(
    s: &mut crate::sessions::Session,
    ref_key: &str,
    ops: &[DocOp],
) {
    let mut to_remove: Vec<String> = Vec::new();
    let mut to_add: Vec<String> = Vec::new();
    let is_unmaterialized_disk_host_file = |s: &crate::sessions::Session, norm: &str| -> bool {
        if norm.starts_with("pc/") || !is_publishable_non_pc_path(norm) {
            return false;
        }
        if s.workspace.history().live_view().effective_doc_ref(norm).is_some() {
            return false;
        }
        if s.last_disk_flushed_non_pc
            .get(norm)
            .is_some_and(|fp| fp != MISSING_BASELINE_SENTINEL)
        {
            return true;
        }
        if let Some(dst) = resolve_ws_path_on_disk(s, norm) {
            let canon = SessionStore::canonical_or_absolute(&dst);
            if dst.is_file()
                || s.initial_host_disk_fps
                    .get(&canon)
                    .is_some_and(|fp| fp != MISSING_BASELINE_SENTINEL)
            {
                return true;
            }
        }
        false
    };
    for op in ops {
        match op {
            DocOp::PutText { path, .. }
            | DocOp::PutBlob { path, .. }
            | DocOp::PatchText { path, .. } => {
                if let Ok(norm) = crate::workspace_store::normalize_doc_path(path) {
                    to_add.retain(|p| p != &norm);
                    to_remove.push(norm);
                }
            }
            DocOp::Move { from, to } => {
                if let Ok(norm_from) = crate::workspace_store::normalize_doc_path(from) {
                    if is_unmaterialized_disk_host_file(s, &norm_from) {
                        to_remove.retain(|p| p != &norm_from);
                        to_add.push(norm_from);
                    }
                }
                if let Ok(norm_to) = crate::workspace_store::normalize_doc_path(to) {
                    to_add.retain(|p| p != &norm_to);
                    to_remove.push(norm_to);
                }
            }
            DocOp::Delete { path } => {
                if let Ok(norm) = crate::workspace_store::normalize_doc_path(path) {
                    if is_unmaterialized_disk_host_file(s, &norm) {
                        to_remove.retain(|p| p != &norm);
                        to_add.push(norm);
                    }
                }
            }
        }
    }
    if !to_remove.is_empty() {
        if let Some(del_set) = s.draft_pending_deletes.get_mut(ref_key) {
            for p in &to_remove {
                del_set.remove(p);
            }
            if del_set.is_empty() {
                s.draft_pending_deletes.remove(ref_key);
            }
        }
    }
    if !to_add.is_empty() {
        let del_set = s
            .draft_pending_deletes
            .entry(ref_key.to_string())
            .or_default();
        for p in to_add {
            del_set.insert(p);
        }
    }
}

/// Verify that every disk-mapped path in `changed_paths` still matches what Dotwork last
/// persisted to disk (for `pc/*`, `expected_fps`; for publishable non-`.pc` paths,
/// `s.last_disk_flushed_non_pc` so memory-only edits like `write_code_file` never touch disk or
/// falsely block Undo, while post-Keep IDE edits STILL fail closed!).
/// Returns the exact canonical destination -> verified fingerprint map for checked publication!
pub(crate) fn verify_disk_matches_snapshot_fps(
    s: &crate::sessions::Session,
    changed_paths: &[String],
    expected_fps: &BTreeMap<String, String>,
) -> Result<BTreeMap<PathBuf, String>, String> {
    let mut verified_fps: BTreeMap<PathBuf, String> = BTreeMap::new();
    for ws_path in changed_paths {
        if !(ws_path.starts_with("pc/") || is_publishable_non_pc_path(ws_path)) {
            continue;
        }
        let Some(dst) = resolve_ws_path_on_disk_checked(s, ws_path)? else {
            continue;
        };
        let expected_fp = if ws_path.starts_with("pc/") {
            expected_fps
                .get(ws_path)
                .map(String::as_str)
                .unwrap_or(MISSING_BASELINE_SENTINEL)
        } else {
            // Only enforce disk-freshness (and disk persistence) for non-`.pc` paths Dotwork
            // actually flushed to disk!
            let Some(flushed_fp) = s.last_disk_flushed_non_pc.get(ws_path) else {
                continue;
            };
            flushed_fp.as_str()
        };
        let actual_fp = disk_baseline_fingerprint(&dst).map_err(|e| {
            format!("Optimistic concurrency check failed for `{ws_path}`: {e}")
        })?;
        if actual_fp != expected_fp {
            let rel_label = ws_path
                .strip_prefix("code/")
                .unwrap_or(ws_path.as_str());
            return Err(format!(
                "Optimistic concurrency conflict: `{rel_label}` has newer uningested edits on disk (expected {}, found {}). Save or revert disk changes first.",
                short_hash_prefix(expected_fp),
                short_hash_prefix(&actual_fp)
            ));
        }
        verified_fps.insert(SessionStore::canonical_or_absolute(&dst), actual_fp);
    }
    Ok(verified_fps)
}

/// Commit per-beat published disk images ONLY AFTER `flush_main_commit_to_disk` has succeeded:
/// - Always overwrites `prev_main_beat_id`'s entry with the exact `(dst, bytes)` observed
///   immediately before this publish (preserving both intervening IDE edits and
///   `allowDiskOverwrite` bytes!).
/// - Backfills ALL earlier beats on `main`'s undo stack that do not yet have an entry for
///   `ws_path` (recording the earlier beat's own tree bytes if loaded, OR `orig_opt` if unloaded!)
///   so direct `Restore` to `b0` works for both unloaded Vite files AND loaded `project.json` files!
/// - Records `new_main_beat_id`'s exact post-publish `(dst, Some(bytes)|None)`, inheriting prior
///   published non-`.pc` entries for untouched paths so intentional deletions stay deleted on
///   Redo/Restore and never resurrect V1 or drift destinations.
pub(crate) fn commit_post_publish_disk_images(
    s: &mut crate::sessions::Session,
    prev_main_beat_id: &str,
    new_main_beat_id: &str,
    prev_disk_images: BTreeMap<String, (PathBuf, Option<Vec<u8>>)>,
    written_non_pc: &[(String, PathBuf, Option<Vec<u8>>)],
) {
    if prev_disk_images.is_empty() && written_non_pc.is_empty() {
        return;
    }
    let stack: Vec<String> = s.workspace.history().undo_stack().to_vec();
    let prev_pos = stack.iter().rposition(|id| id == prev_main_beat_id);

    // M35 (`P1-03`): Step 1 — Materialize `prev_main_beat_id`'s direct memory-only non-`.pc`
    // edits as `MemoryOnly` BEFORE seeding inherited `carried` images or `prev_disk_images`, so
    // an adjacent Keep NEVER overwrites a memory-only checkpoint's nonpublication status!
    let prev_direct_non_pc: Vec<String> = s
        .workspace
        .history()
        .get_beat(prev_main_beat_id)
        .map(|beat| {
            beat.ops
                .iter()
                .flat_map(|op| op.touched_paths())
                .filter(|p| !p.starts_with("pc/"))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if !prev_direct_non_pc.is_empty() {
        let prev_entry = s
            .beat_host_disk_images
            .entry(prev_main_beat_id.to_string())
            .or_default();
        for ws_path in prev_direct_non_pc {
            prev_entry
                .entry(ws_path)
                .or_insert(crate::sessions::HostDiskProvenance::MemoryOnly);
        }
    }

    // Seed `prev_main_beat_id` with any already-published non-`.pc` entries from the nearest
    // earlier beat on the undo stack (in case an intervening `.pc`-only beat sat between Keeps).
    if let Some(p_pos) = prev_pos {
        let mut carried: BTreeMap<String, crate::sessions::HostDiskProvenance> = BTreeMap::new();
        for earlier_id in stack[..p_pos].iter().rev() {
            if let Some(m) = s.beat_host_disk_images.get(earlier_id) {
                for (k, v) in m {
                    if !matches!(v, crate::sessions::HostDiskProvenance::MemoryOnly) {
                        carried.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                }
            }
        }
        let prev_entry = s
            .beat_host_disk_images
            .entry(prev_main_beat_id.to_string())
            .or_default();
        for (k, v) in carried {
            prev_entry.entry(k).or_insert(v);
        }
    }

    let make_prov = |dst: &PathBuf, bytes_opt: Option<std::sync::Arc<[u8]>>| -> crate::sessions::HostDiskProvenance {
        match bytes_opt {
            Some(bytes) => crate::sessions::HostDiskProvenance::Published {
                dst: dst.clone(),
                bytes,
            },
            None => crate::sessions::HostDiskProvenance::PublishedDeleted { dst: dst.clone() },
        }
    };

    for (ws_path, (dst, orig_opt)) in &prev_disk_images {
        let orig_arc: Option<std::sync::Arc<[u8]>> =
            orig_opt.as_ref().map(|v| std::sync::Arc::from(v.as_slice()));
        let orig_prov = make_prov(dst, orig_arc);
        let prev_is_mem_only = s
            .beat_host_disk_images
            .get(prev_main_beat_id)
            .and_then(|m| m.get(ws_path))
            .is_some_and(|p| matches!(p, crate::sessions::HostDiskProvenance::MemoryOnly));
        if !prev_is_mem_only {
            s.beat_host_disk_images
                .entry(prev_main_beat_id.to_string())
                .or_default()
                .insert(ws_path.clone(), orig_prov.clone());
        }
        if let Some(p_pos) = prev_pos {
            for earlier_id in &stack[..p_pos] {
                let already = s
                    .beat_host_disk_images
                    .get(earlier_id)
                    .is_some_and(|m| m.contains_key(ws_path));
                if !already {
                    // M35 (`P1-03`): Explicitly stamp `MemoryOnly` on beats that directly mutated
                    // `ws_path` in memory (`write_code_file`) without publishing to disk so
                    // navigation sync and compaction preserve their nonpublication status!
                    let is_memory_only_edit = s
                        .workspace
                        .history()
                        .get_beat(earlier_id)
                        .is_some_and(|beat| {
                            beat.ops
                                .iter()
                                .any(|op| op.touched_paths().iter().any(|p| *p == ws_path))
                        });
                    if is_memory_only_edit {
                        s.beat_host_disk_images
                            .entry(earlier_id.clone())
                            .or_default()
                            .insert(ws_path.clone(), crate::sessions::HostDiskProvenance::MemoryOnly);
                        continue;
                    }
                    // For all non-memory-only earlier beats (including `b0` loaded from disk and
                    // intervening `.pc`-only beats), disk held `orig_prov` prior to this publish!
                    s.beat_host_disk_images
                        .entry(earlier_id.clone())
                        .or_default()
                        .insert(ws_path.clone(), orig_prov.clone());
                }
            }
        }
    }

    let mut new_map = s
        .beat_host_disk_images
        .get(prev_main_beat_id)
        .cloned()
        .unwrap_or_default();
    for (ws_path, dst, new_opt) in written_non_pc {
        let new_arc: Option<std::sync::Arc<[u8]>> =
            new_opt.as_ref().map(|v| std::sync::Arc::from(v.as_slice()));
        new_map.insert(ws_path.clone(), make_prov(&dst, new_arc));
    }
    if !new_map.is_empty() {
        s.beat_host_disk_images
            .insert(new_main_beat_id.to_string(), new_map);
    }
}

/// Build `DiskBatchOp::Write` / `DiskBatchOp::Remove` operations for any existing (or recently
/// deleted-by-Dotwork) paired `.pc.tsx` / `.pc.css` companions of `written_pc` and `removed_pc`
/// so Keep, `history_apply(main)`, AND Undo/Redo/Restore regenerate, restore, or remove companions
/// atomically inside the SAME journaled disk batch as the `.pc` source files, failing closed on
/// compilation errors!
///
/// - P1-2: Compiles companions from a **prospective `TreeView`** overlaid with `written_pc` and
///   `removed_pc` so callers flushing BEFORE `s.workspace.commit` (such as S1 3-way disk merges)
///   NEVER regenerate stale companions from the pre-merge workspace!
/// - P0-3: Returns `companion_expected_fps` populated from `s.tracked_companion_disk_fps`
///   (defaulting to `__MISSING__` for untracked companions) so every companion op carries a strict
///   optimistic-concurrency expectation into `apply_disk_batch_atomic_two_phase`!
pub(crate) fn prepare_companion_disk_ops(
    s: &crate::sessions::Session,
    written_pc: &[(String, String)],
    removed_pc: &[String],
    pre_existing_companions: Option<&BTreeSet<PathBuf>>,
    allowed_roots: &[PathBuf],
    pre_mutation_tree_sha: &str,
) -> Result<
    (
        Vec<crate::sessions::DiskBatchOp>,
        Vec<(String, String)>,
        Vec<(String, String)>,
        BTreeMap<PathBuf, String>,
    ),
    String,
> {
    let mut ops = Vec::new();
    let mut removed_companions: Vec<(String, String)> = Vec::new();
    let mut restored_companions: Vec<(String, String)> = Vec::new();
    let mut companion_expected_fps: BTreeMap<PathBuf, String> = BTreeMap::new();
    if (written_pc.is_empty() && removed_pc.is_empty()) || s.is_archive_session() {
        return Ok((ops, removed_companions, restored_companions, companion_expected_fps));
    }
    let Some(pc_base) = s.pc_disk_base_dir() else {
        return Ok((ops, removed_companions, restored_companions, companion_expected_fps));
    };
    let allowed_ok = |canon: &Path| {
        allowed_roots.is_empty()
            || allowed_roots
                .iter()
                .any(|r| canon.starts_with(&SessionStore::canonical_or_absolute(r)))
    };
    // Build prospective view containing the exact `.pc` sources being written/removed in this batch!
    // P1.4: Project immutable `pre_mutation_tree_sha` (captured BEFORE `apply_prepared_commit` /
    // `workspace.commit` / `undo`) so unscanned companion fallback compiles the TRUE pre-mutation
    // `.pc` source even when `record_history = false` updates a beat's `tree_sha256` in place!
    let pre_mutation_view = s.workspace.history().project_tree(pre_mutation_tree_sha);
    let mut prospective_view = s.workspace.history().live_view();
    for (rel, text) in written_pc {
        prospective_view = prospective_view.with_text_overlay(&format!("pc/{rel}"), text)?;
    }
    for rel in removed_pc {
        prospective_view = prospective_view.with_delete_overlay(&format!("pc/{rel}"))?;
    }
    // P1.14 + P1.2: For companions outside the startup scan cap, verify whether the on-disk
    // companion matches the exact compiled output of `pre_mutation_view` (proving it is an
    // unmodified generated companion); hand-edited companions still fail closed!
    let expected_companion_fp = |rel: &str, ext: &str, abs: &Path, canon: &Path| -> String {
        if let Some(tracked) = s.tracked_companion_disk_fps.get(canon) {
            return tracked.clone();
        }
        if abs.is_file() {
            if let Some(ref pre_view) = pre_mutation_view {
                if let Ok(disk_bytes) = std::fs::read(abs) {
                    if let Ok(pre_compiled) = compile_pc_from_view(
                        pre_view,
                        rel,
                        None,
                        false,
                        None,
                        &s.project_fonts,
                        &s.project_global_styles,
                    ) {
                        if let Some(expected_str) = pre_compiled.get(ext).and_then(Value::as_str) {
                            if disk_bytes == expected_str.as_bytes() {
                                return super::super::sha256_hex(&disk_bytes);
                            }
                        }
                    }
                }
            }
        }
        MISSING_BASELINE_SENTINEL.to_string()
    };
    for (rel, _) in written_pc {
        let pc_abs = pc_base.join(rel);
        let tsx_abs = PathBuf::from(format!("{}.tsx", pc_abs.display()));
        let css_abs = PathBuf::from(format!("{}.css", pc_abs.display()));
        let canon_tsx = SessionStore::canonical_or_absolute(&tsx_abs);
        let canon_css = SessionStore::canonical_or_absolute(&css_abs);
        let was_removed_tsx = s
            .removed_pc_companions
            .get(rel)
            .is_some_and(|exts| exts.contains("tsx"));
        let was_removed_css = s
            .removed_pc_companions
            .get(rel)
            .is_some_and(|exts| exts.contains("css"));
        let regen_tsx = allowed_ok(&canon_tsx)
            && pre_existing_companions
                .map(|set| set.contains(&canon_tsx) || was_removed_tsx)
                .unwrap_or_else(|| tsx_abs.is_file() || was_removed_tsx);
        let regen_css = allowed_ok(&canon_css)
            && pre_existing_companions
                .map(|set| set.contains(&canon_css) || was_removed_css)
                .unwrap_or_else(|| css_abs.is_file() || was_removed_css);
        if !(regen_tsx || regen_css) {
            continue;
        }
        let compiled = compile_pc_from_view(
            &prospective_view,
            rel,
            None,
            false,
            None,
            &s.project_fonts,
            &s.project_global_styles,
        )
        .map_err(|err| format!("Failed to regenerate compiled companion for `{rel}`: {err}"))?;
        if regen_tsx {
            let tsx = compiled
                .get("tsx")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("Compiled output for `{rel}` missing `tsx` payload."))?;
            companion_expected_fps.insert(
                canon_tsx.clone(),
                expected_companion_fp(rel, "tsx", &tsx_abs, &canon_tsx),
            );
            ops.push(crate::sessions::DiskBatchOp::Write {
                dst: tsx_abs,
                bytes: tsx.as_bytes().to_vec(),
            });
            if was_removed_tsx {
                restored_companions.push((rel.clone(), "tsx".to_string()));
            }
        }
        if regen_css {
            let css = compiled
                .get("css")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("Compiled output for `{rel}` missing `css` payload."))?;
            companion_expected_fps.insert(
                canon_css.clone(),
                expected_companion_fp(rel, "css", &css_abs, &canon_css),
            );
            ops.push(crate::sessions::DiskBatchOp::Write {
                dst: css_abs,
                bytes: css.as_bytes().to_vec(),
            });
            if was_removed_css {
                restored_companions.push((rel.clone(), "css".to_string()));
            }
        }
    }
    for rel in removed_pc {
        let pc_abs = pc_base.join(rel);
        for ext in ["tsx", "css"] {
            let comp_abs = PathBuf::from(format!("{}.{ext}", pc_abs.display()));
            let canon_comp = SessionStore::canonical_or_absolute(&comp_abs);
            let exists_on_disk = match std::fs::symlink_metadata(&comp_abs) {
                Ok(m) if m.is_file() => true,
                Ok(_) => {
                    return Err(format!(
                        "Refusing to remove non-regular companion path: {}",
                        comp_abs.display()
                    ));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
                Err(e) => {
                    return Err(format!(
                        "Failed to inspect companion {} before removal: {e}",
                        comp_abs.display()
                    ));
                }
            };
            let should_remove = allowed_ok(&canon_comp)
                && pre_existing_companions
                    .map(|set| set.contains(&canon_comp))
                    .unwrap_or(exists_on_disk);
            if should_remove && exists_on_disk {
                companion_expected_fps.insert(
                    canon_comp.clone(),
                    expected_companion_fp(rel, ext, &comp_abs, &canon_comp),
                );
                ops.push(crate::sessions::DiskBatchOp::Remove { dst: comp_abs });
                removed_companions.push((rel.clone(), ext.to_string()));
            }
        }
    }
    Ok((ops, removed_companions, restored_companions, companion_expected_fps))
}

/// Record per-Take first-touch baseline fingerprints (`Missing` or `sha256`) for any workspace
/// paths touched by either Live Bar staging (`live_draft_stage_files`) or generic history Take
/// commits (`history_commit_on_take`):
/// - When `ref_key` already exists and has diverged from `main` via an earlier LCA, `.pc` (and
///   fallback non-`.pc`) first-touch baselines anchor on the Take's **fork-point LCA** rather
///   than newer `main`, so scoped grafts cannot bypass a collaborator's newer edit on `main`!
/// - When `ref_key` is brand-new or still at `main`, `.pc` anchors on `main_view` and non-`.pc`
///   prefers `expected_disk_fps` -> live disk fingerprint.
pub(crate) fn record_take_first_touch_baselines(
    s: &mut crate::sessions::Session,
    ref_key: &str,
    touched_paths: &[String],
    expected_disk_fps: Option<&BTreeMap<String, String>>,
) -> Result<(), String> {
    let mut disk_fps: Vec<(String, String)> = Vec::new();
    {
        let h = s.workspace.history();
        let main_view = h.live_view();
        let lca_view = h
            .resolve_ref(ref_key)
            .and_then(|draft_beat| {
                h.lca_beat(h.live_beat_id(), draft_beat)
                    .filter(|lca| lca != h.live_beat_id())
            })
            .and_then(|lca| h.project_beat(&lca));
        for ws_path in touched_paths {
            let already = s
                .draft_disk_baselines
                .get(ref_key)
                .is_some_and(|m| m.contains_key(ws_path));
            if already {
                continue;
            }
            if ws_path.starts_with("pc/") {
                let anchor_view = lca_view.as_ref().unwrap_or(&main_view);
                let fp = match anchor_view.read_bytes(ws_path) {
                    Some(b) => super::super::sha256_hex(b.as_ref()),
                    None => MISSING_BASELINE_SENTINEL.to_string(),
                };
                disk_fps.push((ws_path.clone(), fp));
            } else if let Some(orig_fp) = expected_disk_fps.and_then(|m| m.get(ws_path)) {
                disk_fps.push((ws_path.clone(), orig_fp.clone()));
            } else if let Some(ref lv) = lca_view {
                let fp = match lv.read_bytes_strict(ws_path)? {
                    Some(b) => super::super::sha256_hex(b.as_ref()),
                    None => MISSING_BASELINE_SENTINEL.to_string(),
                };
                disk_fps.push((ws_path.clone(), fp));
            } else if let Some(last_fp) = s.last_disk_flushed_non_pc.get(ws_path) {
                disk_fps.push((ws_path.clone(), last_fp.clone()));
            } else if let Some(dst) = resolve_ws_path_on_disk_checked(s, ws_path)? {
                // P0.5 + P1-3 + P2.1: Anchor on the session-open disk fingerprint
                // (`initial_host_disk_fps`) and distinguish known-missing paths from specifically
                // unscanned files/directories or budget-truncated scans!
                let canon = SessionStore::canonical_or_absolute(&dst);
                let path_unscanned = s.initial_host_unscanned_files.contains(&canon)
                    || s.initial_host_unscanned_dirs
                        .iter()
                        .any(|d| canon == *d || canon.starts_with(d))
                    || !s.initial_host_scan_complete;
                if let Some(open_fp) = s.initial_host_disk_fps.get(&canon) {
                    disk_fps.push((ws_path.clone(), open_fp.clone()));
                } else if !path_unscanned {
                    disk_fps.push((ws_path.clone(), MISSING_BASELINE_SENTINEL.to_string()));
                } else if dst.exists() {
                    return Err(format!(
                        "Cannot establish first-touch baseline for `{ws_path}` without explicit `expectedDiskFps`: file was outside startup scan coverage."
                    ));
                } else {
                    disk_fps.push((ws_path.clone(), MISSING_BASELINE_SENTINEL.to_string()));
                }
            }
        }
    }
    if !disk_fps.is_empty() {
        let entry = s.draft_disk_baselines.entry(ref_key.to_string()).or_default();
        for (ws_path, fp) in disk_fps {
            entry.entry(ws_path).or_insert(fp);
        }
    }
    Ok(())
}

/// Expose checked workspace-to-disk path resolution to sibling session modules (Undo/Redo/Restore).
/// Single canonical pre-validation planner shared by Keep AND `history_apply(main)`:
/// enforces `is_publishable_non_pc_path`, root containment, allowed roots, duplicate canonical
/// disk target collisions across logical keys, AND prospective `.pc.tsx`/`.pc.css` companion
/// collisions BEFORE `apply_prepared_commit` mutates `main`!
pub(crate) fn prevalidate_main_disk_destinations(
    s: &crate::sessions::Session,
    changed_paths: &[String],
    allowed_roots: &[PathBuf],
    check_companions: bool,
) -> Result<(BTreeMap<String, PathBuf>, BTreeSet<PathBuf>), String> {
    let mut validated_non_pc_dsts: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut seen_disk_dsts: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut pre_existing_companions: BTreeSet<PathBuf> = BTreeSet::new();
    let mut prospective_companions: BTreeMap<PathBuf, String> = BTreeMap::new();
    if let Some(_pc_base) = s.pc_disk_base_dir() {
        for ws_path in changed_paths {
            if let Some(rel) = ws_path.strip_prefix("pc/") {
                // M28 (`P1-03`): Route every `.pc` publication path through the single canonical
                // disk admission gate (`.pc` extension, traversal, `paperclip.dirs`, `allowed_roots`).
                let Some(canon_dst) = s.validate_pc_disk_admission(rel, allowed_roots)? else {
                    continue;
                };
                if let Some(prev) = seen_disk_dsts.insert(canon_dst.clone(), ws_path.clone()) {
                    return Err(format!(
                        "Duplicate disk destination `{}` mapped from both `{prev}` and `{ws_path}`.",
                        canon_dst.display()
                    ));
                }
                if check_companions {
                    for ext in ["tsx", "css"] {
                        let comp = PathBuf::from(format!("{}.{ext}", canon_dst.display()));
                        let canon_comp = SessionStore::canonical_or_absolute(&comp);
                        let was_removed = s
                            .removed_pc_companions
                            .get(rel)
                            .is_some_and(|exts| exts.contains(ext));
                        if comp.is_file() || was_removed {
                            pre_existing_companions.insert(canon_comp.clone());
                        }
                        prospective_companions.insert(canon_comp, ws_path.clone());
                    }
                }
            }
        }
    }
    if let Some(ref root) = s.project_root {
        let canon_root = SessionStore::canonical_or_absolute(root);
        for ws_path in changed_paths {
            if ws_path.starts_with("pc/") {
                continue;
            }
            if !is_publishable_non_pc_path(ws_path) {
                return Err(format!(
                    "Refusing to persist non-publishable workspace path `{ws_path}` to disk."
                ));
            }
            let Some(dst) = resolve_ws_path_on_disk_checked(s, ws_path)? else {
                return Err(format!(
                    "Refusing to persist unmapped non-.pc path `{ws_path}`."
                ));
            };
            let canon_dst = SessionStore::canonical_or_absolute(&dst);
            // C6 (`P1-01`): Enforce symlink- and traversal-safe host destination checks through
            // `dotwork-workspace-store`'s canonical `resolve_safe_host_path` gate when inside `root`.
            if let Ok(rel_in_root) = dst.strip_prefix(root).or_else(|_| canon_dst.strip_prefix(&canon_root)) {
                let rel_str = rel_in_root.to_string_lossy().replace('\\', "/");
                if !rel_str.is_empty() {
                    if let Err(err) = dotwork_workspace_store::resolve_safe_host_path(&canon_root, &rel_str) {
                        return Err(format!(
                            "Refusing unsafe host destination for `{ws_path}`: {err}"
                        ));
                    }
                }
            }
            let inside_root = canon_dst.starts_with(&canon_root)
                || (ws_path.starts_with("engines/")
                    && s.engines_root_dir.as_ref().is_some_and(|er| {
                        canon_dst.starts_with(&SessionStore::canonical_or_absolute(er))
                    }));
            let allowed = inside_root
                && (allowed_roots.is_empty()
                    || allowed_roots
                        .iter()
                        .any(|r| canon_dst.starts_with(&SessionStore::canonical_or_absolute(r))));
            if !allowed {
                return Err(format!(
                    "Refusing to persist `{ws_path}` outside project/allowed roots."
                ));
            }
            if let Some(prev) = seen_disk_dsts.insert(canon_dst.clone(), ws_path.clone()) {
                return Err(format!(
                    "Duplicate disk destination `{}` mapped from both `{prev}` and `{ws_path}`.",
                    canon_dst.display()
                ));
            }
            if let Some(pc_owner) = prospective_companions.get(&canon_dst) {
                return Err(format!(
                    "Duplicate disk destination `{}`: `{ws_path}` collides with regenerated compiled companion of `{pc_owner}`.",
                    canon_dst.display()
                ));
            }
            validated_non_pc_dsts.insert(ws_path.clone(), dst);
        }
    }
    Ok((validated_non_pc_dsts, pre_existing_companions))
}

pub(crate) struct PreparedMainDiskCommit {
    pub written_pc: Vec<(String, String)>,
    pub removed_pc: Vec<String>,
    pub persisted_pc_written: Vec<(String, String)>,
    pub persisted_pc_removed: Vec<String>,
    pub persisted_pc_paths: Vec<String>,
    pub non_pc_writes: Vec<(String, PathBuf, Option<Vec<u8>>)>,
    pub batch_ops: Vec<crate::sessions::DiskBatchOp>,
    pub removed_companions: Vec<(String, String)>,
    pub restored_companions: Vec<(String, String)>,
    pub flushed_project_manifest: Option<(crate::dotproj::DotprojManifest, String)>,
}

impl PreparedMainDiskCommit {
    pub(crate) fn commit_session_trackers(
        self,
        s: &mut crate::sessions::Session,
    ) -> (
        Vec<(String, String)>,
        Vec<String>,
        Vec<String>,
        Vec<(String, PathBuf, Option<Vec<u8>>)>,
    ) {
        s.record_persisted_companion_fps(&self.batch_ops);
        for (rel, ext) in self.removed_companions {
            s.removed_pc_companions.entry(rel).or_default().insert(ext);
        }
        for (rel, ext) in self.restored_companions {
            if let Some(set) = s.removed_pc_companions.get_mut(&rel) {
                set.remove(&ext);
                if set.is_empty() {
                    s.removed_pc_companions.remove(&rel);
                }
            }
        }
        s.record_persisted_pc_flush(&self.persisted_pc_written, &self.persisted_pc_removed);
        // M32 (`P1-08`): Advance watcher `.pc` baselines & durable probe paths on internal publish!
        if !s.is_archive_session() {
            for (rel, _) in &self.persisted_pc_written {
                s.watched_disk_pc_rels.insert(rel.clone());
                s.admitted_deep_disk_pc_rels.insert(rel.clone());
            }
            for rel in &self.persisted_pc_removed {
                s.watched_disk_pc_rels.remove(rel);
            }
        }
        let mut disk_written_paths = Vec::new();
        for rel in &self.persisted_pc_paths {
            disk_written_paths.push(format!("pc/{rel}"));
        }
        let mut written_non_pc_images = Vec::with_capacity(self.non_pc_writes.len());
        for (ws_path, dst, maybe_bytes) in self.non_pc_writes {
            let fp = match maybe_bytes {
                Some(ref bytes) => super::super::sha256_hex(bytes),
                None => MISSING_BASELINE_SENTINEL.to_string(),
            };
            s.last_disk_flushed_non_pc
                .insert(ws_path.clone(), fp.clone());
            s.initial_host_disk_fps
                .insert(SessionStore::canonical_or_absolute(&dst), fp.clone());
            // M32 (`P1-08`): Advance watcher code/engine baselines & durable probe paths on
            // internal disk publication so a subsequent unpublished Studio edit before the next
            // watcher poll is never overwritten!
            if !s.is_archive_session()
                && (ws_path.starts_with("code/") || ws_path.starts_with("engines/"))
            {
                if maybe_bytes.is_some() {
                    s.watched_disk_code_fps.insert(ws_path.clone(), fp);
                    s.admitted_deep_disk_code_paths.insert(ws_path.clone());
                } else {
                    s.watched_disk_code_fps.remove(&ws_path);
                }
            }
            disk_written_paths.push(ws_path.clone());
            written_non_pc_images.push((ws_path, dst, maybe_bytes));
        }
        if let Some(updated_manifest) = self.flushed_project_manifest {
            s.observed_project_manifest = Some(updated_manifest);
            s.restore_session_meta_from_workspace();
        }
        (
            self.written_pc,
            self.removed_pc,
            disk_written_paths,
            written_non_pc_images,
        )
    }
}

/// M26 (`P0-5`, `P0-6`): Single shared helper computing residual Take metadata after a scoped
/// Keep (used by BOTH mutating and no-op scoped Keep paths so metadata-only residuals are never
/// dropped and unrelated `main` edits are never reverted!).
pub(super) fn compute_residual_take_meta(
    pre_keep_lca_meta: Option<&crate::workspace_store::ProjectMetaState>,
    pre_keep_draft_meta: Option<&crate::workspace_store::ProjectMetaState>,
    new_main_meta: &crate::workspace_store::ProjectMetaState,
    ref_key: &str,
) -> Option<crate::workspace_store::ProjectMetaState> {
    match (pre_keep_lca_meta, pre_keep_draft_meta) {
        (Some(lca_m), Some(draft_m)) if lca_m != draft_m => {
            let candidate =
                crate::history_engine::compose::three_way_merge_project_meta_preserving_take_conflicts(
                    lca_m,
                    new_main_meta,
                    draft_m,
                    ref_key,
                    MAIN_REF,
                );
            if &candidate != new_main_meta {
                Some(candidate)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// M27 (`P0-3`, `P1-11`): Convert a `DotprojManifest` into its comparable `ProjectMetaState`
/// projection so manifest publication applies ONLY the transaction's authored metadata delta
/// against the observed manifest baseline (3-way merging with concurrent disk changes and
/// supporting explicit field/collection clearing!).
pub(crate) fn manifest_to_meta_projection(
    m: &crate::dotproj::DotprojManifest,
) -> crate::workspace_store::ProjectMetaState {
    crate::workspace_store::ProjectMetaState {
        engine: m.engine.clone(),
        render_module_id: m.render_module_id.clone(),
        active_design_id: m.active_design_id.clone().unwrap_or_default(),
        pc_entries: m.pc_entries.clone(),
        design_states: m.design_states.clone(),
        last_style_id: None,
        design_membership: Default::default(),
    }
}

/// M26 (`P0-8`) + M27 (`P0-1`, `P0-3`, `P1-11`): For directory `.dotproj` projects (`project.json`
/// present), prepare ONE atomic `DiskBatchOp::Write` updating `project.json` (paired with its
/// verified prior disk fingerprint and resulting manifest snapshot) ONLY when `pre_meta != post_meta`:
/// - Zero authored metadata delta (`pre_meta == post_meta`) -> returns `Ok(None)` immediately so
///   unrelated document commits NEVER touch `project.json` or revert another session's metadata!
/// - When disk `project.json` changed since `s.observed_project_manifest`, runs a strict 3-way
///   merge against the observed baseline and fails closed on overlapping metadata conflicts!
/// - Applies explicit clearing (`None`, empty `pc_entries`, removed `design_states`) faithfully.
/// M32 (`P1-05`): Planned project manifest synchronization separating whether a disk write is
/// needed (`disk_op`) from whether in-memory `observed_project_manifest` & `workspace.meta` must
/// synchronize (e.g. when 3-way merge yields a result already identical to disk!).
pub(crate) struct PlannedProjectManifestMeta {
    pub disk_op: Option<(crate::sessions::DiskBatchOp, PathBuf, String)>,
    pub next_manifest: crate::dotproj::DotprojManifest,
    pub next_fp: String,
}

pub(crate) fn prepare_project_json_meta_disk_op(
    s: &crate::sessions::Session,
    pre_meta: &crate::workspace_store::ProjectMetaState,
    post_meta: &crate::workspace_store::ProjectMetaState,
    allowed_roots: &[PathBuf],
) -> Result<Option<PlannedProjectManifestMeta>, String> {
    prepare_project_json_meta_disk_op_with_mode(s, pre_meta, post_meta, allowed_roots, false)
}

/// M34 (`P0-01`): Mode-aware `project.json` 3-way metadata planner. When `is_navigation == true`
/// (global Undo / Redo / Restore), BOTH fingerprint branches apply the authored historical
/// navigation delta (`pre_meta -> post_meta`) against live `disk_meta`, preserving disjoint peer
/// edits from any number of cooperating sessions even if another session edited `project.json`
/// between Undo and Redo!
pub(crate) fn prepare_project_json_meta_disk_op_with_mode(
    s: &crate::sessions::Session,
    pre_meta: &crate::workspace_store::ProjectMetaState,
    post_meta: &crate::workspace_store::ProjectMetaState,
    allowed_roots: &[PathBuf],
    is_navigation: bool,
) -> Result<Option<PlannedProjectManifestMeta>, String> {
    if s.is_archive_session() {
        return Ok(None);
    }
    let Some(sp) = s.source_path.as_deref() else {
        return Ok(None);
    };
    if !sp.is_dir() {
        return Ok(None);
    }
    // Strip `last_style_id` (not stored in `project.json`) before checking disk manifest state so
    // non-manifest metadata changes stay no-ops while any real manifest change fails closed if
    // a previously observed `project.json` disappeared or became non-regular (`P0-02`)!
    let mut pre_proj = pre_meta.clone();
    pre_proj.last_style_id = None;
    let mut post_proj = post_meta.clone();
    post_proj.last_style_id = None;
    if pre_proj == post_proj {
        // M35: On document-only navigation (`is_navigation == true`), `project.json` on disk needs
        // no write, BUT if a cooperating session updated `project.json` on disk (so disk differs
        // from the navigated checkpoint's old `meta_after`), return a read-only projection plan
        // (`disk_op: None`) so the live workspace retains the effective merged manifest projection!
        if is_navigation {
            let manifest_path = sp.join("project.json");
            if let Ok(meta) = std::fs::symlink_metadata(&manifest_path) {
                if !meta.file_type().is_symlink() && meta.file_type().is_file() {
                    let canon_manifest = SessionStore::canonical_or_absolute(&manifest_path);
                    let in_roots = allowed_roots.is_empty()
                        || allowed_roots
                            .iter()
                            .any(|r| canon_manifest.starts_with(&SessionStore::canonical_or_absolute(r)));
                    if in_roots {
                        if let Ok(existing_bytes) = std::fs::read(&manifest_path) {
                            let existing_fp = super::super::sha256_hex(&existing_bytes);
                            if let Ok(existing_manifest) =
                                serde_json::from_slice::<crate::dotproj::DotprojManifest>(&existing_bytes)
                            {
                                let mut disk_proj = manifest_to_meta_projection(&existing_manifest);
                                disk_proj.last_style_id = None;
                                let mut live_proj = s.workspace.meta().clone();
                                live_proj.last_style_id = None;
                                // M35 (`P1-01`): 3-way merge `(lca = obs_proj, head = pre_proj, take = disk_proj)`
                                // so BOTH (a) already-synced peer changes on `pre_proj` carry across
                                // doc-only navigation AND (b) locally induced metadata absent from
                                // `project.json` is NEVER overwritten by an older manifest!
                                if let Some((ref obs_manifest, _)) = s.observed_project_manifest {
                                    let mut obs_proj = manifest_to_meta_projection(obs_manifest);
                                    obs_proj.last_style_id = None;
                                    let (merged_live, _) =
                                        crate::history_engine::compose::three_way_merge_project_meta(
                                            &obs_proj,
                                            &pre_proj,
                                            &disk_proj,
                                            "disk-meta",
                                            "observed-manifest",
                                        );
                                    if merged_live != live_proj {
                                        let mut merged_manifest = existing_manifest.clone();
                                        merged_manifest.engine = merged_live.engine;
                                        merged_manifest.render_module_id =
                                            merged_live.render_module_id;
                                        merged_manifest.active_design_id =
                                            if merged_live.active_design_id.is_empty() {
                                                None
                                            } else {
                                                Some(merged_live.active_design_id)
                                            };
                                        merged_manifest.pc_entries = merged_live.pc_entries;
                                        merged_manifest.design_states = merged_live.design_states;
                                        return Ok(Some(PlannedProjectManifestMeta {
                                            disk_op: None,
                                            next_manifest: merged_manifest,
                                            next_fp: existing_fp,
                                        }));
                                    }
                                } else if disk_proj != live_proj {
                                    return Ok(Some(PlannedProjectManifestMeta {
                                        disk_op: None,
                                        next_manifest: existing_manifest,
                                        next_fp: existing_fp,
                                    }));
                                }
                            }
                        }
                    }
                }
            }
        }
        return Ok(None);
    }

    let manifest_path = sp.join("project.json");
    match std::fs::symlink_metadata(&manifest_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "Refusing to write project manifest through symlink {}.",
                    manifest_path.display()
                ));
            }
            if !meta.file_type().is_file() {
                return Err(format!(
                    "Project manifest {} is not a regular file; refusing to publish metadata changes.",
                    manifest_path.display()
                ));
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            if s.observed_project_manifest.is_some() {
                return Err(format!(
                    "Project manifest {} is missing on disk after being observed at session open; refusing to retire Take without persisting project metadata.",
                    manifest_path.display()
                ));
            }
            return Ok(None);
        }
        Err(err) => {
            return Err(format!(
                "Failed to inspect project manifest {}: {err}",
                manifest_path.display()
            ));
        }
    }
    let canon_manifest = SessionStore::canonical_or_absolute(&manifest_path);
    if !allowed_roots.is_empty()
        && !allowed_roots
            .iter()
            .any(|r| canon_manifest.starts_with(&SessionStore::canonical_or_absolute(r)))
    {
        return Err(format!(
            "Project manifest {} is outside allowed workspace roots.",
            manifest_path.display()
        ));
    }
    let existing_bytes = std::fs::read(&manifest_path)
        .map_err(|e| format!("Failed to read {}: {e}", manifest_path.display()))?;
    let existing_fp = super::super::sha256_hex(&existing_bytes);
    let existing_manifest: crate::dotproj::DotprojManifest = serde_json::from_slice(&existing_bytes)
        .map_err(|e| format!("Invalid project.json {}: {e}", manifest_path.display()))?;
    let disk_meta = manifest_to_meta_projection(&existing_manifest);

    // M27 (`P0-3`) + M31 (`P0-05`) + M34 (`P0-01`): Never discard 3-way metadata merge conflicts
    // in ANY branch! For global Undo/Redo/Restore (`is_navigation == true`), ALWAYS merge the
    // exact authored historical delta (`pre_proj -> post_proj`) onto `disk_meta` regardless of
    // whether `observed_project_manifest` drifted, so intervening peer edits are NEVER reverted!
    let merged_meta = if is_navigation {
        let (merged, conflicts) = crate::history_engine::compose::three_way_merge_project_meta(
            &pre_proj,
            &disk_meta,
            &post_proj,
            "local-meta",
            "nav-historical",
        );
        if !conflicts.is_empty() {
            let paths: Vec<&str> = conflicts.iter().map(|c| c.path.as_str()).collect();
            return Err(format!(
                "Optimistic concurrency conflict on project.json metadata ({}): disk manifest changed concurrently on a field reverted by navigation.",
                paths.join(", ")
            ));
        }
        merged
    } else if let Some((ref obs_manifest, ref obs_fp)) = s.observed_project_manifest {
        if obs_fp != &existing_fp {
            let obs_meta = manifest_to_meta_projection(obs_manifest);
            let (merged, conflicts) =
                crate::history_engine::compose::three_way_merge_project_meta(
                    &obs_meta,
                    &disk_meta,
                    &post_proj,
                    "local-meta",
                    "observed-manifest",
                );
            if !conflicts.is_empty() {
                let paths: Vec<&str> = conflicts.iter().map(|c| c.path.as_str()).collect();
                return Err(format!(
                    "Optimistic concurrency conflict on project.json metadata ({}): disk manifest changed concurrently since session opened.",
                    paths.join(", ")
                ));
            }
            merged
        } else {
            let (merged, conflicts) =
                crate::history_engine::compose::three_way_merge_project_meta(
                    &pre_proj,
                    &disk_meta,
                    &post_proj,
                    "local-meta",
                    "pre-tx",
                );
            if !conflicts.is_empty() {
                let paths: Vec<&str> = conflicts.iter().map(|c| c.path.as_str()).collect();
                return Err(format!(
                    "Optimistic concurrency conflict on project.json metadata ({}): local preimage diverged from observed disk manifest.",
                    paths.join(", ")
                ));
            }
            merged
        }
    } else {
        let (merged, conflicts) = crate::history_engine::compose::three_way_merge_project_meta(
            &pre_proj,
            &disk_meta,
            &post_proj,
            "local-meta",
            "pre-tx",
        );
        if !conflicts.is_empty() {
            let paths: Vec<&str> = conflicts.iter().map(|c| c.path.as_str()).collect();
            return Err(format!(
                "Optimistic concurrency conflict on project.json metadata ({}): local preimage diverged from disk manifest.",
                paths.join(", ")
            ));
        }
        merged
    };

    let mut next_manifest = existing_manifest.clone();
    next_manifest.engine = merged_meta.engine;
    next_manifest.render_module_id = merged_meta.render_module_id;
    next_manifest.active_design_id = if merged_meta.active_design_id.is_empty() {
        None
    } else {
        Some(merged_meta.active_design_id)
    };
    next_manifest.pc_entries = merged_meta.pc_entries;
    next_manifest.design_states = merged_meta.design_states;
    if next_manifest == existing_manifest {
        // M32 (`P1-05`): Even when the clean 3-way merge already equals `existing_manifest` on
        // disk (no redundant disk write needed), STILL return the observed manifest snapshot so
        // the session advances `observed_project_manifest` and synchronizes its live metadata!
        return Ok(Some(PlannedProjectManifestMeta {
            disk_op: None,
            next_manifest: existing_manifest,
            next_fp: existing_fp,
        }));
    }
    let next_bytes = serde_json::to_vec_pretty(&next_manifest)
        .map_err(|e| format!("Serialize project.json metadata: {e}"))?;
    let next_fp = super::super::sha256_hex(&next_bytes);
    Ok(Some(PlannedProjectManifestMeta {
        disk_op: Some((
            crate::sessions::DiskBatchOp::Write {
                dst: manifest_path,
                bytes: next_bytes,
            },
            canon_manifest,
            existing_fp,
        )),
        next_manifest,
        next_fp,
    }))
}

/// Phase-1 two-store publication helper: executes complete fingerprint verification, journaled
/// disk renames/removals, and parent-dir fsyncs while keeping `disk-tx/pending.json` (with
/// optional `cas_commit` generation marker) intact so paired CAS head persistence can atomically
/// commit or roll back BOTH stores (P1-1)!
#[allow(clippy::too_many_arguments)]
pub(crate) fn flush_main_commit_to_disk_two_phase(
    s: &mut crate::sessions::Session,
    changed_paths: &[String],
    validated_non_pc_dsts: &BTreeMap<String, PathBuf>,
    allowed_roots: &[PathBuf],
    regenerate_compiled: bool,
    pre_existing_companions: Option<&BTreeSet<PathBuf>>,
    explicit_deletes: &BTreeSet<String>,
    expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
    cas_commit: Option<crate::sessions::DiskTxCasCommitMarker>,
    pre_mutation_tree_sha: &str,
    pre_meta: &crate::workspace_store::ProjectMetaState,
    held_persist_lock: Option<&crate::history_engine::persist::PersistDirLock>,
) -> Result<(PreparedMainDiskCommit, crate::sessions::PreparedDiskTxCommit), String> {
    let mut written_pc: Vec<(String, String)> = Vec::new();
    let mut removed_pc: Vec<String> = Vec::new();
    let mut non_pc_writes: Vec<(String, PathBuf, Option<Vec<u8>>)> = Vec::new();
    {
        let live_view = s.workspace.history().live_view();
        for ws_path in changed_paths {
            if let Ok(rel) = s.pc_rel_from_workspace_path(ws_path) {
                let rel_str = rel.into_string();
                if explicit_deletes.contains(ws_path)
                    || live_view.effective_doc_ref(ws_path).is_none()
                {
                    removed_pc.push(rel_str);
                } else if let Some(text) = live_view.read_text_strict(ws_path)? {
                    written_pc.push((rel_str, text));
                } else {
                    removed_pc.push(rel_str);
                }
            } else if let Some(dst) = validated_non_pc_dsts.get(ws_path).cloned() {
                if explicit_deletes.contains(ws_path) {
                    // Explicit deletion ALWAYS removes on disk and NEVER infers Write from a
                    // memory-only document!
                    non_pc_writes.push((ws_path.clone(), dst, None));
                } else {
                    // P0-8: Strictly distinguish absent document (`Ok(None)`) from unreadable/
                    // corrupt spilled blob (`Err(...)`) so a missing spill file NEVER becomes a
                    // disk deletion!
                    match live_view.read_bytes_strict(ws_path)? {
                        Some(bytes) => {
                            non_pc_writes.push((ws_path.clone(), dst, Some(bytes.as_ref().to_vec())));
                        }
                        None => {
                            non_pc_writes.push((ws_path.clone(), dst, None));
                        }
                    }
                }
            }
        }
    }

    let (mut batch_ops, persisted_pc_written, persisted_pc_removed, persisted_pc_paths) = s
        .prepare_pc_disk_ops(&written_pc, &removed_pc, allowed_roots)
        .map_err(|err| format!("Failed to prepare saved draft .pc files for disk: {err}"))?;
    let (removed_companions, restored_companions, companion_expected_fps) = if regenerate_compiled {
        let (companion_ops, rem_comp, res_comp, comp_fps) = prepare_companion_disk_ops(
            s,
            &written_pc,
            &removed_pc,
            pre_existing_companions,
            allowed_roots,
            pre_mutation_tree_sha,
        )?;
        batch_ops.extend(companion_ops);
        (rem_comp, res_comp, comp_fps)
    } else {
        (Vec::new(), Vec::new(), BTreeMap::new())
    };
    for (_, dst, maybe_bytes) in &non_pc_writes {
        match maybe_bytes {
            Some(bytes) => batch_ops.push(crate::sessions::DiskBatchOp::Write {
                dst: dst.clone(),
                bytes: bytes.clone(),
            }),
            None => batch_ops.push(crate::sessions::DiskBatchOp::Remove { dst: dst.clone() }),
        }
    }
    // M26 (`P0-8`) + M27 (`P0-3`, `P1-11`): Plan delta-based `project.json` metadata update inside
    // the EXACT SAME physical disk batch (skipping manifest write on zero metadata delta!).
    let mut proj_meta_prior_fp: Option<(PathBuf, String)> = None;
    let mut flushed_project_manifest: Option<(crate::dotproj::DotprojManifest, String)> = None;
    let post_meta = s.workspace.history().live_view().tree_snapshot().meta.clone();
    if let Some(planned) =
        prepare_project_json_meta_disk_op(s, pre_meta, &post_meta, allowed_roots)?
    {
        // M31/M32 (`P0-05`, `P0-02`, `P1-05`): Synchronize ONLY `s.workspace` live metadata BEFORE
        // `cas_commit` runs (never mutating `Session` mirror fields until disk + CAS succeed!), so
        // disk, CAS, and workspace agree 100% AND any disk/CAS failure rolls back cleanly!
        s.sync_workspace_meta_from_manifest(&planned.next_manifest);
        if let Some((proj_meta_op, canon_manifest, prior_fp)) = planned.disk_op {
            batch_ops.push(proj_meta_op);
            proj_meta_prior_fp = Some((canon_manifest, prior_fp));
        }
        flushed_project_manifest = Some((planned.next_manifest, planned.next_fp));
    }
    let merged_expected_fps = expected_prior_fps.map(|base| {
        let mut m = base.clone();
        for (k, v) in &companion_expected_fps {
            m.entry(k.clone()).or_insert_with(|| v.clone());
        }
        if let Some((canon_manifest, prior_fp)) = &proj_meta_prior_fp {
            m.entry(canon_manifest.clone())
                .or_insert_with(|| prior_fp.clone());
        }
        m
    });
    let tx_dir = s
        .draft_persist_anchor()
        .map(|root| live_draft_persist_dir(root).join("disk-tx"));
    let tx_journal = match (tx_dir.as_deref(), held_persist_lock) {
        (Some(dir), Some(lock)) => Some((dir, lock)),
        (Some(_), None) if !batch_ops.is_empty() => {
            return Err(
                "Internal error: journaled disk publication requires a held PersistDirLock."
                    .to_string(),
            );
        }
        _ => None,
    };
    let disk_guard = crate::sessions::apply_disk_batch_atomic_two_phase(
        &batch_ops,
        tx_journal,
        merged_expected_fps.as_ref(),
        cas_commit,
    )
    .map_err(|err| format!("Failed to persist saved draft files to disk: {err}"))?;
    Ok((
        PreparedMainDiskCommit {
            written_pc,
            removed_pc,
            persisted_pc_written,
            persisted_pc_removed,
            persisted_pc_paths,
            non_pc_writes,
            batch_ops,
            removed_companions,
            restored_companions,
            flushed_project_manifest,
        },
        disk_guard,
    ))
}


pub(super) fn disk_baseline_fingerprint(dst: &Path) -> Result<String, String> {
    match std::fs::read(dst) {
        Ok(bytes) => Ok(super::super::sha256_hex(&bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(MISSING_BASELINE_SENTINEL.to_string())
        }
        Err(e) => Err(format!("read {}: {e}", dst.display())),
    }
}

