//! `p:filesystem` Disk Participant AST-diff lowering, duplicate ID remapping, and epoch-bump ingestion.

use super::*;

pub(in crate::sessions) fn collect_doc_source_ids(doc: &paperclip::Document) -> HashSet<String> {
    fn walk_el(el: &paperclip::ElementNode, out: &mut HashSet<String>) {
        if !el.id.is_empty() {
            out.insert(el.id.clone());
        }
        if let Some(ref name) = el.name {
            if !name.is_empty() {
                out.insert(name.clone());
            }
        }
        for child in &el.children {
            match child {
                paperclip::ChildNode::Element(c) => walk_el(c, out),
                paperclip::ChildNode::Text { id, name, .. } => {
                    if !id.is_empty() {
                        out.insert(id.clone());
                    }
                    if let Some(n) = name {
                        if !n.is_empty() {
                            out.insert(n.clone());
                        }
                    }
                }
                paperclip::ChildNode::Slot { id, children, .. }
                | paperclip::ChildNode::Insert { id, children, .. } => {
                    if !id.is_empty() {
                        out.insert(id.clone());
                    }
                    for c in children {
                        if let paperclip::ChildNode::Element(e) = c {
                            walk_el(e, out);
                        }
                    }
                }
            }
        }
    }
    let mut ids = HashSet::new();
    for comp in &doc.components {
        if !comp.id.is_empty() {
            ids.insert(comp.id.clone());
        }
        if let Some(ref root) = comp.render {
            walk_el(root, &mut ids);
        }
    }
    ids
}

/// Detect and deterministically reassign duplicate element names/IDs within a parsed `.pc` document,
/// returning an `idRemap` table (`old -> new`) for reassigned duplicates (Blueprint §6 & L7).
pub(in crate::sessions) fn dedupe_element_names(doc: &mut paperclip::Document) -> BTreeMap<String, String> {
    fn walk_el(
        el: &mut paperclip::ElementNode,
        seen_names: &mut HashSet<String>,
        remap: &mut BTreeMap<String, String>,
    ) {
        if let Some(ref name) = el.name {
            if !name.is_empty() && !seen_names.insert(name.clone()) {
                let mut n = 2usize;
                loop {
                    let cand = format!("{name}_{n}");
                    if seen_names.insert(cand.clone()) {
                        remap.insert(format!("{name}#dup{n}"), cand.clone());
                        el.name = Some(cand);
                        break;
                    }
                    n += 1;
                }
            }
        }
        for child in &mut el.children {
            if let paperclip::ChildNode::Element(c) = child {
                walk_el(c, seen_names, remap);
            }
        }
    }

    let mut seen_names = HashSet::new();
    let mut remap = BTreeMap::new();
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            walk_el(root, &mut seen_names, &mut remap);
        }
    }
    remap
}

/// Lower simple external token/style edits between two parsed `.pc` documents into fine-grained
/// `MutationOp`s so concurrent disjoint edits survive cleanly (Blueprint §6 & PT-03).
/// Returns `None` when structural changes exceed fine-grained lowering (indicating a gross rewrite).
fn lower_ast_diff_to_ops(
    rel_file: &str,
    old_doc: &paperclip::Document,
    new_doc: &paperclip::Document,
) -> Option<Vec<StateOp>> {
    // Component set must match by name for fine-grained lowering; otherwise treat as structural/gross.
    let old_comp_names: Vec<&str> = old_doc.components.iter().map(|c| c.name.as_str()).collect();
    let new_comp_names: Vec<&str> = new_doc.components.iter().map(|c| c.name.as_str()).collect();
    if old_comp_names != new_comp_names {
        return None;
    }

    // M34 (`P1-01`): Reject fine-grained lowering immediately whenever non-component declarations
    // changed or any existing token was deleted, so deleted tokens can never be omitted from ops!
    if non_component_shell_fp(old_doc) != non_component_shell_fp(new_doc) {
        return None;
    }
    let new_tok_names: HashSet<&str> = new_doc.tokens.iter().map(|t| t.name.as_str()).collect();
    if old_doc
        .tokens
        .iter()
        .any(|old_tok| !new_tok_names.contains(old_tok.name.as_str()))
    {
        return None;
    }

    let mut ops = Vec::new();
    // 1. Token changes
    let old_tokens: BTreeMap<&str, &paperclip::Expr> = old_doc
        .tokens
        .iter()
        .map(|t| (t.name.as_str(), &t.value))
        .collect();
    for nt in &new_doc.tokens {
        if old_tokens.get(nt.name.as_str()) != Some(&&nt.value) {
            ops.push(StateOp::Pc {
                path: rel_file.to_string(),
                op: paperclip::MutationOp::SetToken {
                    name: nt.name.clone(),
                    value: nt.value.clone(),
                },
            });
        }
    }

    // 2. Root/named element style declaration changes per component
    fn diff_element(
        rel_file: &str,
        old_el: &paperclip::ElementNode,
        new_el: &paperclip::ElementNode,
        ops: &mut Vec<StateOp>,
    ) -> bool {
        if old_el.tag != new_el.tag || old_el.children.len() != new_el.children.len() {
            return false;
        }
        let target_id = if !old_el.id.is_empty() {
            old_el.id.clone()
        } else if let Some(ref name) = old_el.name {
            name.clone()
        } else {
            return old_el == new_el;
        };
        // Compare base style block declarations
        if old_el.styles != new_el.styles {
            if old_el.styles.len() != new_el.styles.len() {
                return false;
            }
            for (os, ns) in old_el.styles.iter().zip(new_el.styles.iter()) {
                if os.variant_combos != ns.variant_combos
                    || os.extends != ns.extends
                    || os.variant_combos.len() > 1
                {
                    return false;
                }
                let combo = ns.variant_combos.first().cloned().unwrap_or_default();
                let old_decls: BTreeMap<&str, &paperclip::Expr> = os
                    .declarations
                    .iter()
                    .map(|d| (d.name.as_str(), &d.value))
                    .collect();
                let new_decls: BTreeMap<&str, &paperclip::Expr> = ns
                    .declarations
                    .iter()
                    .map(|d| (d.name.as_str(), &d.value))
                    .collect();
                for (k, v) in &new_decls {
                    if old_decls.get(k) != Some(v) {
                        ops.push(StateOp::Pc {
                            path: rel_file.to_string(),
                            op: paperclip::MutationOp::SetElementStyleDecl {
                                element_id: target_id.clone(),
                                variant_combo: combo.clone(),
                                property: (*k).to_string(),
                                value: (*v).clone(),
                            },
                        });
                    }
                }
                for k in old_decls.keys() {
                    if !new_decls.contains_key(k) {
                        ops.push(StateOp::Pc {
                            path: rel_file.to_string(),
                            op: paperclip::MutationOp::RemoveElementStyleDecl {
                                element_id: target_id.clone(),
                                variant_combo: combo.clone(),
                                property: (*k).to_string(),
                            },
                        });
                    }
                }
            }
        }
        if old_el.args != new_el.args {
            return false;
        }
        for (oc, nc) in old_el.children.iter().zip(new_el.children.iter()) {
            match (oc, nc) {
                (paperclip::ChildNode::Element(oe), paperclip::ChildNode::Element(ne)) => {
                    if !diff_element(rel_file, oe, ne, ops) {
                        return false;
                    }
                }
                (a, b) if a == b => {}
                _ => return false,
            }
        }
        true
    }

    for (oc, nc) in old_doc.components.iter().zip(new_doc.components.iter()) {
        match (&oc.render, &nc.render) {
            (Some(or), Some(nr)) => {
                if !diff_element(rel_file, or, nr, &mut ops) {
                    return None;
                }
            }
            (None, None) => {}
            _ => return None,
        }
    }

    if ops.is_empty() || !lowered_ops_reproduce_document(old_doc, new_doc, &ops) {
        None
    } else {
        Some(ops)
    }
}

/// M34 (`P1-01`): Completeness oracle verifying that replaying lowered `StateOp::Pc` ops on a
/// clone of `old_doc` reproduces `new_doc` verbatim (zero omitted deletions or structural edits)
/// before trusting `ops` for fine-grained channel lease authorization!
fn lowered_ops_reproduce_document(
    old_doc: &paperclip::Document,
    new_doc: &paperclip::Document,
    ops: &[StateOp],
) -> bool {
    let mut probe = old_doc.clone();
    for sop in ops {
        let StateOp::Pc { op, .. } = sop else {
            return false;
        };
        if !paperclip::apply_mutation(&mut probe, op) {
            return false;
        }
    }
    paperclip::serialize_document(&probe).trim() == paperclip::serialize_document(new_doc).trim()
}

fn serialize_single_component(base_doc: &paperclip::Document, comp: &paperclip::ComponentDecl) -> String {
    let mut single = base_doc.clone();
    single.imports.clear();
    single.namespaces.clear();
    single.types.clear();
    single.tokens.clear();
    single.fonts.clear();
    single.variants.clear();
    single.token_variants.clear();
    single.styles.clear();
    single.triggers.clear();
    single.transitions.clear();
    single.frames.clear();
    single.lint_allows.clear();
    single.components = vec![comp.clone()];
    paperclip::serialize_document(&single)
}

fn non_component_shell_fp(doc: &paperclip::Document) -> String {
    let mut shell = doc.clone();
    shell.tokens.clear();
    shell.components.clear();
    paperclip::serialize_document(&shell)
}

/// Non-destructive component-level fallback lowering for external disk edits (e.g. Claude Code
/// adding a new `public component Card` or editing a component's children/props/variants in a
/// multi-component `.pc` file): lowers into `SetToken` + `MutationOp::UpsertComponentSource` so
/// unrelated Designer leases and undo stacks survive without a spurious epoch bump.
///
/// Still returns `None` (triggering an epoch bump) whenever existing components are deleted/renamed
/// or top-level non-component declarations are rewritten (preserving Litmus L7 branch-switch safety).
fn lower_component_upserts_to_ops(
    rel_file: &str,
    old_doc: &paperclip::Document,
    new_doc: &paperclip::Document,
) -> Option<Vec<StateOp>> {
    if non_component_shell_fp(old_doc) != non_component_shell_fp(new_doc) {
        return None;
    }
    let old_by_name: BTreeMap<&str, &paperclip::ComponentDecl> = old_doc
        .components
        .iter()
        .map(|c| (c.name.as_str(), c))
        .collect();
    let new_by_name: BTreeMap<&str, &paperclip::ComponentDecl> = new_doc
        .components
        .iter()
        .map(|c| (c.name.as_str(), c))
        .collect();

    // Any deleted or renamed component is a structural/branch rewrite -> epoch bump.
    for old_name in old_by_name.keys() {
        if !new_by_name.contains_key(old_name) {
            return None;
        }
    }
    // Any deleted token -> epoch bump.
    let new_tok_names: HashSet<&str> = new_doc.tokens.iter().map(|t| t.name.as_str()).collect();
    for old_tok in &old_doc.tokens {
        if !new_tok_names.contains(old_tok.name.as_str()) {
            return None;
        }
    }

    // M34 (`P1-01`): Reject fine-grained lowering immediately whenever non-component declarations
    // changed or any existing token was deleted, so deleted tokens can never be omitted from ops!
    if non_component_shell_fp(old_doc) != non_component_shell_fp(new_doc) {
        return None;
    }
    let new_tok_names: HashSet<&str> = new_doc.tokens.iter().map(|t| t.name.as_str()).collect();
    if old_doc
        .tokens
        .iter()
        .any(|old_tok| !new_tok_names.contains(old_tok.name.as_str()))
    {
        return None;
    }

    let mut ops = Vec::new();
    let old_tokens: BTreeMap<&str, &paperclip::Expr> = old_doc
        .tokens
        .iter()
        .map(|t| (t.name.as_str(), &t.value))
        .collect();
    for nt in &new_doc.tokens {
        if old_tokens.get(nt.name.as_str()) != Some(&&nt.value) {
            ops.push(StateOp::Pc {
                path: rel_file.to_string(),
                op: paperclip::MutationOp::SetToken {
                    name: nt.name.clone(),
                    value: nt.value.clone(),
                },
            });
        }
    }
    for nc in &new_doc.components {
        let new_src = serialize_single_component(new_doc, nc);
        let changed = match old_by_name.get(nc.name.as_str()) {
            Some(oc) => serialize_single_component(old_doc, oc) != new_src,
            None => true,
        };
        if changed {
            ops.push(StateOp::Pc {
                path: rel_file.to_string(),
                op: paperclip::MutationOp::UpsertComponentSource {
                    name: nc.name.clone(),
                    source: new_src,
                },
            });
        }
    }

    if ops.is_empty() || !lowered_ops_reproduce_document(old_doc, new_doc, &ops) {
        None
    } else {
        Some(ops)
    }
}


impl SessionStore {
    /// `p:filesystem` Disk Participant ingestion (Blueprint §6 & Litmus L7):
    /// 1. Parses incoming `.pc` file, detects & deterministically reassigns duplicate IDs (`idRemap`).
    /// 2. Attempts AST tree-diff lowering into fine-grained `MutationOp`s (preserving disjoint edits!).
    /// 3. On gross external rewrites (`force_epoch_bump` or structural/branch switch), bumps workspace
    ///    `epoch`, revokes active leases, invalidates prior-epoch undo stacks, and re-resolves/orphans
    ///    comment anchors cleanly.
    pub fn ingest_disk_pc_change(
        &self,
        workspace_id: &str,
        rel_path: &str,
        content: &str,
        force_epoch_bump: bool,
    ) -> Result<DiskIngestOutcome, String> {
        self.ingest_disk_pc_change_with_base(workspace_id, rel_path, content, force_epoch_bump, None)
    }

    /// Cooperating disk-ingestion entry point accepting an optional proven ancestor hash
    /// (`explicit_base_sha256`).
    /// - P0.4: When `explicit_base_sha256` is `None` (unattributed OS file-watcher event), Dotwork
    ///   NEVER guesses a stale ancestor or silently overwrites the developer's disk file!
    /// - When `explicit_base_sha256` matches a verified historical snapshot for `rel_path`, performs
    ///   a conflict-free 3-way AST merge against that proven ancestor (failing closed to verbatim
    ///   disk preservation on any same-property collision).
    pub fn ingest_disk_pc_change_with_base(
        &self,
        workspace_id: &str,
        rel_path: &str,
        content: &str,
        force_epoch_bump: bool,
        explicit_base_sha256: Option<&str>,
    ) -> Result<DiskIngestOutcome, String> {
        let clean = rel_path.trim_start_matches('/').trim_start_matches("pc/");
        if clean.is_empty() || has_parent_dir_component(Path::new(clean)) {
            return Err(format!("Invalid .pc path \"{rel_path}\"."));
        }

        let (outcome, epoch_bumped, reactor_events, durability_warning, lock_override_warnings) = {
            let mut guard = self.write_session(workspace_id)?;
            self.ingest_disk_pc_change_with_base_in_session(
                &mut *guard,
                clean,
                content,
                force_epoch_bump,
                explicit_base_sha256,
            )?
        };
        self.emit_disk_pc_ingest_events(
            workspace_id,
            &outcome,
            epoch_bumped,
            reactor_events,
            durability_warning,
            lock_override_warnings,
        );
        Ok(outcome)
    }

    /// Execute disk `.pc` ingestion while the caller ALREADY holds `write_session(workspace_id)`
    /// (preventing lock-order inversion deadlocks when watcher admission holds `write_session ->
    /// PhysicalDestLocks` — `P1-1`).
    pub(crate) fn ingest_disk_pc_change_with_base_in_session(
        &self,
        s: &mut Session,
        clean: &str,
        content: &str,
        force_epoch_bump: bool,
        explicit_base_sha256: Option<&str>,
    ) -> Result<
        (
            DiskIngestOutcome,
            bool,
            Vec<crate::workspace_reactors::ReactorEvent>,
            Option<String>,
            Vec<String>,
        ),
        String,
    > {
        let now_ms = now_epoch_ms();
        let disk_actor = Actor::new("p:filesystem", ParticipantKind::Tool, "Disk");
        {
            let full = format!("pc/{clean}");
            let old_src = s.workspace.read_text(&full);
            let mut new_doc = paperclip::parse_document(content, clean)
                .map_err(|e| format!("Disk parse error in pc/{clean}: {e}"))?;
            // Compute non-destructive cross-file refactor suggestions (e.g. Card -> PanelCard)
            // from Old AST <-> New AST before committing the disk edit.
            let refactor_suggestions = {
                let pc_files = s.workspace.text_map_under("pc/");
                let mut docs = BTreeMap::new();
                for (rel, src) in &pc_files {
                    if let Ok(d) = paperclip::parse_document(src, rel) {
                        docs.insert(
                            paperclip::semantic::normalize_path(rel),
                            std::sync::Arc::new(d),
                        );
                    }
                }
                let graph_before = paperclip::PcGraph {
                    entry: paperclip::semantic::normalize_path(clean),
                    documents: docs,
                    ..Default::default()
                };
                paperclip::suggest_graph_refactors(&graph_before, clean, &new_doc)
            };
            let id_remap = dedupe_element_names(&mut new_doc);
            let mut normalized_text = if id_remap.is_empty() {
                content.to_string()
            } else {
                paperclip::serialize_document(&new_doc)
            };

            // Stage 1 — Litmus L7 guard: check `.git/HEAD` changes first (branch switch / checkout).
            let current_git_head = read_git_head_for_path(
                s.source_path.as_deref().or(s.project_root.as_deref()),
            );
            let git_head_changed = match (&s.last_git_head, &current_git_head) {
                (Some(prev), Some(curr)) => prev != curr,
                _ => false,
            };
            if git_head_changed {
                s.last_git_head = current_git_head;
            }

            let old_doc = old_src
                .as_deref()
                .and_then(|src| paperclip::parse_document(src, clean).ok());
            let mut lowered_ops = if force_epoch_bump || git_head_changed {
                None
            } else {
                old_doc.as_ref().and_then(|od| {
                    lower_ast_diff_to_ops(clean, od, &new_doc)
                        .or_else(|| lower_component_upserts_to_ops(clean, od, &new_doc))
                })
            };

            let mut is_gross_rewrite =
                force_epoch_bump || git_head_changed || (old_src.is_some() && lowered_ops.is_none());

            // Stage 2 — Intentional revert guard: search ONLY within the active file incarnation
            // (stopping at the newest deletion tombstone!) so delete+recreate never confuses an
            // earlier incarnation with an intentional revert (`M35 P1-06`).
            let is_intentional_revert = !is_gross_rewrite && {
                let trimmed_inc = normalized_text.trim();
                s.find_pc_in_current_incarnation(clean, |r, src| {
                    r < s.rev && src.trim() == trimmed_inc
                })
                .is_some()
            };

            // Stage 3 — Proven-base S1 concurrent-edit 3-way merge (P0.4):
            // NEVER guess a stale ancestor from wall-clock timing or leases for unattributed file
            // watcher saves (which could silently reverse an intentional external revert + edit!).
            // Perform a conflict-free 3-way AST merge ONLY when the caller explicitly proves the
            // exact ancestor snapshot (`explicit_base_sha256`) it edited from!
            let mut merged_with_studio_head = false;
            if !is_gross_rewrite && !is_intentional_revert {
                if let (Some(base_sha), Some(head_doc), Some(head_src)) = (
                    explicit_base_sha256.map(str::trim).filter(|h| !h.is_empty()),
                    old_doc.as_ref(),
                    old_src.as_deref(),
                ) {
                    // M35 (`P1-06`): Search ONLY within the active file incarnation (stopping at
                    // the newest deletion tombstone!) so disk 3-way merge NEVER crosses a deletion!
                    let proven_base: Option<String> = s
                        .find_pc_in_current_incarnation(clean, |_, src| {
                            sha256_hex(src.as_bytes()) == base_sha
                        })
                        .or_else(|| {
                            s.last_flushed_disk_pc.get(clean).and_then(|snap| {
                                if snap.sha256 == base_sha {
                                    Some(snap.source.clone())
                                } else {
                                    snap.prev_source
                                        .as_ref()
                                        .filter(|ps| sha256_hex(ps.as_bytes()) == base_sha)
                                        .cloned()
                                }
                            })
                        });
                    if let Some(base_src) = proven_base.as_deref() {
                        if base_src.trim() != head_src.trim()
                            && base_src.trim() != normalized_text.trim()
                            && head_src.trim() != normalized_text.trim()
                        {
                            if let Ok(base_doc) = paperclip::parse_document(base_src, clean) {
                                let mres = paperclip::graft::merge_pc_documents(
                                    &base_doc, head_doc, &new_doc,
                                );
                                // P0-1: NEVER silently overwrite a conflicting external edit on the
                                // same property with left-winning Studio HEAD! Only auto-merge when
                                // `mres.conflicts` is empty (true disjoint changes). On a genuine
                                // same-property collision, preserve the developer's disk file and
                                // treat as an epoch-bumping external update so Studio converges.
                                if mres.conflicts.is_empty() {
                                    let merged_text = paperclip::serialize_document(&mres.merged);
                                    if merged_text.trim() != normalized_text.trim() {
                                        new_doc = mres.merged;
                                        normalized_text = merged_text;
                                        lowered_ops = lower_ast_diff_to_ops(clean, head_doc, &new_doc)
                                            .or_else(|| {
                                                lower_component_upserts_to_ops(clean, head_doc, &new_doc)
                                            });
                                        merged_with_studio_head = true;
                                    }
                                } else {
                                    is_gross_rewrite = true;
                                }
                            }
                        }
                    }
                }
            }

            let present_ids = collect_doc_source_ids(&new_doc);
            let lowered_count = lowered_ops.as_ref().map(|v| v.len()).unwrap_or(0);
            let forward_ops = lowered_ops.unwrap_or_else(|| {
                vec![StateOp::PcReplace {
                    path: clean.to_string(),
                    content: normalized_text.clone(),
                }]
            });

            let disk_label = if is_gross_rewrite {
                format!("Disk rewrite: {clean}")
            } else if merged_with_studio_head {
                format!("Disk 3-way merge: {clean}")
            } else {
                format!("Disk edit: {clean}")
            };
            let mut disk_tx =
                WorkspaceTransaction::new(disk_actor.id.clone(), disk_actor.history_by(), disk_label);
            disk_tx.ops = vec![DocOp::PutText {
                path: full.clone(),
                content: normalized_text.clone(),
                media_type: None,
                retention: Some(RetentionPolicy::Versioned),
            }];
            disk_tx.next_meta = Some(s.capture_meta());

            // P1-12: Explicit semantics separating Dotwork-generated 3-way merge publications
            // from authoritative external disk observations:
            // - Dotwork-generated merge (`merged_with_studio_head == true`): enforce foreign
            //   FieldLocks BEFORE mutating anything, stage & commit `disk_tx` in-memory FIRST with
            //   deferred compaction, then flush merged bytes to disk — rolling back `s.workspace`
            //   cleanly if disk publication fails so disk and memory NEVER diverge!
            // - Authoritative external disk observation (`merged_with_studio_head == false`): disk
            //   already changed outside Dotwork, so record the observation and emit explicit
            //   `lock_override_warnings` for any active FieldLocks affected by the external write.
            // M33 (`P1-01`): Enforce active foreign channel leases uniformly BEFORE either
            // observation branch (`merged_with_studio_head == true` OR `false`) against the exact
            // lowered `forward_ops` `FieldPath`s (so disjoint property edits commute cleanly while
            // overlapping property edits or whole-file rewrites NEVER override or revoke active
            // leases; explicit `force_epoch_bump` branch switches retain lease revocation semantics).
            if !force_epoch_bump {
                let active_foreign_leases = s
                    .reconciler
                    .active_lease_paths_for_actor(Some(disk_actor.id.as_str()), now_ms);
                let mut lease_hits: Vec<String> = Vec::new();
                for op in &forward_ops {
                    let op_path = op.field_path();
                    for lease_path in &active_foreign_leases {
                        if op_path.conflicts_with(lease_path) {
                            let disp = lease_path.display();
                            if !lease_hits.contains(&disp) {
                                lease_hits.push(disp);
                            }
                        }
                    }
                }
                if !lease_hits.is_empty() {
                    return Err(format!(
                        "External disk edit to `{full}` blocked by active channel lease(s): {}",
                        lease_hits.join(", ")
                    ));
                }
            }
            // Keep intentional hard-FieldLock policy separate: Dotwork-generated 3-way merge
            // publications fail closed on hard locks, while authoritative external disk
            // observations record explicit `lock_override_warnings` for affected hard locks.
            let active_foreign_hard_locks: Vec<FieldPath> = s
                .reconciler
                .active_locks()
                .into_iter()
                .filter(|lock| lock.owner.as_deref() != Some(disk_actor.id.as_str()))
                .map(|lock| lock.path)
                .collect();
            let lock_hits = crate::history_engine::compose::find_locked_path_conflicts(
                std::slice::from_ref(&full),
                &active_foreign_hard_locks,
            );
            let mut durability_warning: Option<String> = None;
            let lock_override_warnings: Vec<String> = if merged_with_studio_head {
                if !lock_hits.is_empty() {
                    return Err(format!(
                        "Disk 3-way merge publication blocked by active FieldLock(s): {}",
                        lock_hits.join(", ")
                    ));
                }
                Vec::new()
            } else {
                lock_hits
            };

            let commit = if merged_with_studio_head {
                let held_persist_lock = if let Some(root) =
                    s.draft_persist_anchor().map(std::path::Path::to_path_buf)
                {
                    let dir = super::super::live_draft::live_draft_persist_dir(&root);
                    Some(crate::history_engine::persist::acquire_persist_lock(&dir)?)
                } else {
                    None
                };
                let expected_disk_fps = s.pc_disk_base_dir().map(|base| {
                    let mut m = std::collections::BTreeMap::new();
                    m.insert(
                        SessionStore::canonical_or_absolute(&base.join(clean)),
                        sha256_hex(content.as_bytes()),
                    );
                    m
                });
                let allowed = self.allowed_roots();
                let prev_rev = s.workspace.history().rev();
                let prev_undo = s.workspace.history().undo_snapshot();
                let pre_mutation_tree_sha = s.workspace.history().live_tree_sha256().to_string();
                s.workspace.history_mut().begin_deferred_compaction();
                let commit = match s.workspace.commit(disk_tx) {
                    Ok(c) => c,
                    Err(err) => {
                        s.maybe_auto_compact_and_prune();
                        return Err(err);
                    }
                };
                let merged_hash = sha256_hex(normalized_text.as_bytes());
                let hist = s
                    .recent_studio_pc_hashes
                    .entry(clean.to_string())
                    .or_default();
                hist.push_back(merged_hash.clone());
                while hist.len() > 16 {
                    hist.pop_front();
                }
                match s.persist_pc_changes_to_disk_checked(
                    &[(clean.to_string(), normalized_text.clone())],
                    &[],
                    &allowed,
                    expected_disk_fps.as_ref(),
                    &pre_mutation_tree_sha,
                    held_persist_lock.as_ref(),
                ) {
                    Ok((_, warn)) => {
                        durability_warning = warn;
                        s.maybe_auto_compact_and_prune();
                        commit
                    }
                    Err(err) => {
                        if let Some(h) = s.recent_studio_pc_hashes.get_mut(clean) {
                            if h.back().is_some_and(|x| x == &merged_hash) {
                                h.pop_back();
                            }
                        }
                        let _ = s
                            .workspace
                            .history_mut()
                            .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                        s.maybe_auto_compact_and_prune();
                        return Err(err);
                    }
                }
            } else {
                s.commit_workspace_preserving_provenance(disk_tx)?
            };
            let _ = &durability_warning;
            // P1.7: Apply epoch bump, lease revocation, roster/reconciler ID remaps, and anchor
            // reattachment strictly AFTER both disk publication AND workspace commit succeed!
            let mut revoked_lease_count = 0usize;
            if is_gross_rewrite {
                s.epoch = s.epoch.saturating_add(1);
                let (revoked_leases, dropped_deferred) = s.reconciler.invalidate_for_epoch_bump();
                revoked_lease_count = revoked_leases.len();
                for batch in dropped_deferred {
                    s.outbox.enqueue_event(
                        "deferred_batch_rejected",
                        commit.rev,
                        json!({
                            "actor": batch.actor,
                            "label": batch.label,
                            "baseRev": batch.base_rev,
                            "reason": "workspace epoch bumped (gross external rewrite / branch switch)",
                        }),
                    );
                }
            }
            if !id_remap.is_empty() {
                s.roster.get_mut().apply_id_remap(clean, &id_remap);
                s.reconciler.remap_paths_for_file(clean, &id_remap);
            }
            s.room
                .reattach_or_remap_anchors(clean, &present_ids, &id_remap, now_ms);
            s.rev = commit.rev;
            let rev = s.rev;
            let epoch = s.epoch;
            if is_gross_rewrite {
                // C9 (`P0-04`): A gross disk rewrite / branch switch MUST establish a conservative
                // concurrency barrier for legacy `baseRev`-only callers too: advance
                // `retained_rev_floor` AND break the file's incarnation so delayed pre-rewrite
                // operations (including `PcRemove`) can NEVER silently clobber the rewritten doc!
                s.reconciler.invalidate_undo_entries_after_global_restore(rev);
                s.record_pc_rev_incarnation_break(clean, rev, normalized_text.clone());
            } else {
                s.record_pc_rev_snapshot(clean, rev, normalized_text.clone());
            }

            if merged_with_studio_head {
                if let Some(flushed) = s.last_flushed_disk_pc.get_mut(clean) {
                    flushed.rev = rev;
                }
            } else {
                // External disk edit caught up cleanly: clear pending self-echo frontier and
                // record the ACTUAL observed disk bytes (`content`) — NOT unpublished in-memory
                // `normalized_text` — so subsequent Studio freshness checks compare against what
                // truly resides on disk (P1.8)!
                s.recent_studio_pc_hashes.remove(clean);
                s.last_flushed_disk_pc.insert(
                    clean.to_string(),
                    DiskFlushedSnapshot {
                        rev,
                        sha256: sha256_hex(content.as_bytes()),
                        source: content.to_string(),
                        flushed_at_ms: 0,
                        prev_source: None,
                    },
                );
            }

            // Recompile HTML cache & compute live HMR patches for connected Studio tabs,
            // capturing any reactor-induced metadata changes for concurrency accounting (`C7 P1-07`)!
            let pre_reactor_meta = s.workspace.meta().clone();
            let full_for_touch = format!("pc/{clean}");
            let reactor_report = s.run_reactors(
                &self.reactors,
                &[full],
                WorkspaceChangeReason::Commit,
            );
            let induced_meta_fps: Vec<FieldPath> =
                crate::history_engine::compose::collect_meta_changed_field_paths(
                    &pre_reactor_meta,
                    s.workspace.meta(),
                )
                .into_iter()
                .map(|p| FieldPath::parse(&p))
                .collect();

            if is_gross_rewrite {
                let mut barrier_paths = vec![FieldPath::from_workspace_path(&full_for_touch)];
                barrier_paths.extend(induced_meta_fps);
                s.reconciler.record_concurrency_touch(
                    rev,
                    now_ms,
                    disk_actor,
                    format!("Gross disk rewrite: {clean}"),
                    barrier_paths,
                );
            } else {
                let entry = s.reconciler.record_committed_with_meta(
                    rev,
                    now_ms,
                    disk_actor,
                    Some("p:filesystem".to_string()),
                    None,
                    format!("Disk edit: {clean}"),
                    forward_ops,
                    Vec::new(),
                    None,
                );
                if !induced_meta_fps.is_empty() {
                    s.reconciler
                        .extend_entry_touched_paths(&entry.id, induced_meta_fps);
                }
            }

            let affected_files = compute_affected_pc_files(s, &[clean.to_string()]);
            Ok((
                DiskIngestOutcome {
                    epoch,
                    rev,
                    epoch_bumped: is_gross_rewrite,
                    lowered_op_count: lowered_count,
                    id_remap,
                    affected_files,
                    revoked_lease_count,
                    merged_with_studio_head,
                    refactor_suggestions,
                },
                is_gross_rewrite,
                reactor_report.events,
                durability_warning,
                lock_override_warnings,
            ))
        }
    }

    pub(crate) fn emit_disk_pc_ingest_events(
        &self,
        workspace_id: &str,
        outcome: &DiskIngestOutcome,
        epoch_bumped: bool,
        reactor_events: Vec<crate::workspace_reactors::ReactorEvent>,
        durability_warning: Option<String>,
        lock_override_warnings: Vec<String>,
    ) {
        if let Some(warn) = durability_warning {
            self.emit(
                workspace_id,
                "durability_warning",
                outcome.rev,
                json!({ "warning": warn, "source": "disk_ingest_merge" }),
            );
        }
        if !lock_override_warnings.is_empty() {
            self.emit(
                workspace_id,
                "disk_lock_override",
                outcome.rev,
                json!({
                    "rev": outcome.rev,
                    "source": "external_disk_observation",
                    "lockedPaths": lock_override_warnings,
                }),
            );
        }

        if epoch_bumped {
            self.emit(
                workspace_id,
                "epoch_bumped",
                outcome.rev,
                json!({
                    "epoch": outcome.epoch,
                    "rev": outcome.rev,
                    "reason": "external_disk_rewrite",
                    "affectedFiles": outcome.affected_files,
                    "idRemap": outcome.id_remap,
                    "revokedLeaseCount": outcome.revoked_lease_count,
                }),
            );
        }
        let mut emitted_pc_updated = false;
        for ev in reactor_events {
            let mut payload = ev.payload;
            if ev.event_type == "pc_updated" {
                emitted_pc_updated = true;
                if !outcome.refactor_suggestions.is_empty() {
                    if let Some(obj) = payload.as_object_mut() {
                        obj.insert(
                            "refactorSuggestions".to_string(),
                            json!(&outcome.refactor_suggestions),
                        );
                    }
                }
            }
            self.emit(workspace_id, &ev.event_type, outcome.rev, payload);
        }
        if !emitted_pc_updated {
            let mut payload = json!({
                "epoch": outcome.epoch,
                "rev": outcome.rev,
                "origin": "p:filesystem",
                "affectedFiles": outcome.affected_files,
                "idRemap": outcome.id_remap,
            });
            if !outcome.refactor_suggestions.is_empty() {
                payload["refactorSuggestions"] = json!(&outcome.refactor_suggestions);
            }
            self.emit(workspace_id, "pc_updated", outcome.rev, payload);
        }
    }

}
