//! Reconciled `.pc` writes, graph & AST mutations, canvas creation, and disk path resolution.

use super::*;

impl SessionStore {
    /// Write or update a `.pc` source file inside the session's `pc/` directory via the unified
    /// [`SessionReconciler`] + [`WorkspaceDocumentStore`] pipeline (enforcing locks, active leases,
    /// `base_rev` conflict checks, algebraic inverse undo, and matching [`WorkspaceReactor`]s).
    pub fn write_pc_file(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
        author: &str,
    ) -> Result<WritePcOutcome, String> {
        self.write_pc_file_reconciled(
            session_id,
            rel_path,
            content,
            Actor::from_origin(author),
            None,
            ConflictPolicy::LastWriteWins,
        )
    }

    pub fn write_pc_file_reconciled(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
        actor: Actor,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
    ) -> Result<WritePcOutcome, String> {
        let typed_rel = self.parse_session_pc_rel(session_id, rel_path);
        self.write_pc_file_reconciled_typed(session_id, &typed_rel, content, actor, base_rev, policy)
    }

    /// M31 (`P0-04`): Typed internal entry point receiving an already-normalized [`crate::sessions::PcRelPath`]
    /// so streaming commits and internal writers NEVER double-strip a real nested `pc/` directory!
    pub(crate) fn write_pc_file_reconciled_typed(
        &self,
        session_id: &str,
        rel_path: &crate::sessions::PcRelPath,
        content: &str,
        actor: Actor,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
    ) -> Result<WritePcOutcome, String> {
        let clean = rel_path.as_str();
        if clean.is_empty() || clean.contains("..") {
            return Err(format!("Invalid .pc path \"{}\".", rel_path.as_str()));
        }
        // Validate syntax up-front before touching the reconciler.
        let new_doc = paperclip::parse_document(content, clean).map_err(|e| e.to_string())?;
        // Compute non-destructive cross-file refactor suggestions from Old AST <-> New AST diff
        // before committing the raw file replace (never silently rewrites other files!).
        // Fast path: parse ONLY the edited file's previous version first; 99%+ of edits (styles,
        // text, layout) have zero symbol-level `diff_documents` changes and skip parsing sibling files!
        let refactor_suggestions = {
            self.try_read_session(session_id)
                .map(|s| {
                    let old_src = s.workspace.read_text(&format!("pc/{clean}"));
                    let Some(old_src) = old_src else {
                        return Vec::new();
                    };
                    let Ok(old_doc) = paperclip::parse_document(&old_src, clean) else {
                        return Vec::new();
                    };
                    if paperclip::diff_documents(&old_doc, &new_doc).is_empty() {
                        return Vec::new();
                    }
                    let pc_files = s.workspace.text_map_under("pc/");
                    let mut docs = BTreeMap::new();
                    let norm_clean = paperclip::semantic::normalize_path(clean);
                    docs.insert(norm_clean.clone(), std::sync::Arc::new(old_doc));
                    for (rel, src) in &pc_files {
                        let norm_rel = paperclip::semantic::normalize_path(rel);
                        if norm_rel == norm_clean {
                            continue;
                        }
                        if let Ok(d) = paperclip::parse_document(src, rel) {
                            docs.insert(norm_rel, std::sync::Arc::new(d));
                        }
                    }
                    let graph_before = paperclip::PcGraph {
                        entry: norm_clean,
                        documents: docs,
                        ..Default::default()
                    };
                    paperclip::suggest_graph_refactors(&graph_before, clean, &new_doc)
                })
                .unwrap_or_default()
        };
        let label = format!("Edited pc/{clean}");
        let outcome = self.reconcile_batch_core_inner(
            session_id,
            actor,
            &label,
            base_rev,
            vec![StateOp::PcReplace {
                path: clean.to_string(),
                content: content.to_string(),
            }],
            policy,
            None,
            None,
            true,
            refactor_suggestions,
            true,
        )?;
        match outcome.status {
            ReconcileStatus::Committed { .. } => {
                let write_out = outcome.write_outcome.ok_or_else(|| {
                    format!("Reconciler did not produce WritePcOutcome for pc/{clean}.")
                })?;
                Ok(write_out)
            }
            ReconcileStatus::Blocked { conflicts } => {
                let first = conflicts
                    .first()
                    .map(|c| format!("{} ({:?})", c.path, c.detail))
                    .unwrap_or_else(|| "conflict".to_string());
                Err(format!("Write blocked by reconciler conflict on {first}."))
            }
            ReconcileStatus::Deferred { holder, lease_id, .. } => Err(format!(
                "Write deferred: path pc/{clean} is currently leased by {holder} ({lease_id})."
            )),
        }
    }

    /// Apply a cross-file [`paperclip::GraphMutationOp`] atomically through the unified
    /// [`SessionReconciler`] — updating all affected `.pc` files, Room comment anchors,
    /// and `pc_entries` in a single per-actor undoable transaction!
    pub fn apply_pc_graph_op(
        &self,
        session_id: &str,
        op: paperclip::GraphMutationOp,
        actor: Actor,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
    ) -> Result<Value, String> {
        self.apply_pc_graph_op_with_options(
            session_id,
            op,
            actor,
            base_rev,
            policy,
            false,
            true,
        )
    }

    /// Apply (or dry-run preview) a cross-file [`paperclip::GraphMutationOp`] atomically
    /// through the unified [`SessionReconciler`].
    #[allow(clippy::too_many_arguments)]
    pub fn apply_pc_graph_op_with_options(
        &self,
        session_id: &str,
        op: paperclip::GraphMutationOp,
        actor: Actor,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
        dry_run: bool,
        include_snapshot: bool,
    ) -> Result<Value, String> {
        let (mut graph, current_rev, current_snap) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let pc_files = s.workspace.text_map_under("pc/");
            let mut docs = BTreeMap::new();
            for (rel, src) in &pc_files {
                // Skip non-Paperclip companion files (e.g. `.ts`/`.js`/`.css` inside `pc/`).
                if !rel.ends_with(".pc") {
                    continue;
                }
                let doc = paperclip::parse_document(src, rel)
                    .map_err(|e| format!("Failed to parse `{rel}`: {e}"))?;
                docs.insert(
                    paperclip::semantic::normalize_path(rel),
                    std::sync::Arc::new(doc),
                );
            }
            let entry = s
                .pc_entries
                .iter()
                .find(|e| e.active)
                .map(|e| paperclip::semantic::normalize_path(&e.path))
                .unwrap_or_else(|| op.primary_file());
            let snap = if dry_run && include_snapshot {
                Some(s.snapshot_json())
            } else {
                None
            };
            (
                paperclip::PcGraph {
                    entry,
                    documents: docs,
                    ..Default::default()
                },
                s.rev,
                snap,
            )
        };

        let graph_outcome =
            paperclip::apply_graph_op(&mut graph, &op).map_err(|e| e.to_string())?;

        if dry_run {
            let mut resp = json!({
                "ok": true,
                "dryRun": true,
                "rev": current_rev,
                "changedFiles": graph_outcome.changed_files,
                "addedFiles": graph_outcome.added_files,
                "removedFiles": graph_outcome.removed_files,
                "impact": graph_outcome.impact,
                "externalApiImpacts": graph_outcome.external_api_impacts,
                "anchorRewrites": graph_outcome.anchor_rewrites,
            });
            if let Some(snap) = current_snap {
                resp["snapshot"] = snap;
            }
            return Ok(resp);
        }

        // Translate the multi-file graph diff into ONE atomic StateOp batch for SessionReconciler
        let mut state_ops: Vec<StateOp> = Vec::new();
        for p in graph_outcome
            .changed_files
            .iter()
            .chain(graph_outcome.added_files.iter())
        {
            if let Some(doc) = graph.documents.get(p) {
                state_ops.push(StateOp::PcReplace {
                    path: p.clone(),
                    content: paperclip::serialize_document(doc),
                });
            }
        }
        for p in &graph_outcome.removed_files {
            state_ops.push(StateOp::PcRemove { path: p.clone() });
        }

        if state_ops.is_empty() {
            let (rev, snap) = {
                let s = self.try_read_session(session_id);
                (
                    s.as_ref().map(|x| x.rev).unwrap_or(0),
                    if include_snapshot {
                        s.map(|x| x.snapshot_json())
                    } else {
                        None
                    },
                )
            };
            let mut resp = json!({
                "ok": true,
                "dryRun": false,
                "rev": rev,
                "changedFiles": [],
                "addedFiles": [],
                "removedFiles": [],
                "impact": graph_outcome.impact,
                "externalApiImpacts": graph_outcome.external_api_impacts,
                "anchorRewrites": graph_outcome.anchor_rewrites,
            });
            if let Some(snap) = snap {
                resp["snapshot"] = snap;
            }
            return Ok(resp);
        }

        let label = format!("Graph refactor ({})", op.primary_file());
        // M34 (`P1-05`): `graph.documents` keys are already canonical PC-relative paths — route
        // directly through `pc_paths_normalized: true` so newly added nested `pc/card.pc` files
        // never re-enter client normalization and collapse onto root `card.pc`!
        let rec = self.reconcile_batch_core_inner(
            session_id,
            actor,
            &label,
            base_rev.or_else(|| (current_rev > 0).then_some(current_rev)),
            state_ops,
            policy,
            None,
            None,
            true,
            Vec::new(),
            true,
        )?;
        match rec.status {
            ReconcileStatus::Committed { .. } => {
                // Rewrite Room comment anchors atomically so pins survive file/component renames
                if !graph_outcome.anchor_rewrites.is_empty() {
                    if let Some(mut s) = self.try_write_session(session_id) {
                        for rw in &graph_outcome.anchor_rewrites {
                            for thread in s.room.threads.values_mut() {
                                if let Some(ThreadAnchor::Html {
                                    file,
                                    component,
                                    orphaned,
                                    ..
                                }) = &mut thread.anchor
                                {
                                    let norm_file = paperclip::semantic::normalize_path(file);
                                    if norm_file == rw.old_file {
                                        let comp_matches = match &rw.old_component {
                                            None => true,
                                            Some(old_c) => component.as_str() == old_c.as_str(),
                                        };
                                        if comp_matches {
                                            *file = rw.new_file.clone();
                                            if let Some(ref new_c) = rw.new_component {
                                                *component = new_c.clone();
                                            }
                                            *orphaned = false;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let wo = rec.write_outcome;
                let mut resp = json!({
                    "ok": true,
                    "dryRun": false,
                    "rev": rec.rev,
                    "changedFiles": graph_outcome.changed_files,
                    "addedFiles": graph_outcome.added_files,
                    "removedFiles": graph_outcome.removed_files,
                    "impact": graph_outcome.impact,
                    "externalApiImpacts": graph_outcome.external_api_impacts,
                    "anchorRewrites": graph_outcome.anchor_rewrites,
                    "hotReloaded": wo.as_ref().map(|w| w.hot_reloaded).unwrap_or(false),
                    "diagnostics": wo.as_ref().map(|w| &w.diagnostics),
                    "htmlPatchesByCanvas": wo.as_ref().map(|w| &w.html_patches_by_canvas),
                });
                if include_snapshot {
                    resp["snapshot"] = rec.snapshot;
                }
                Ok(resp)
            }
            ReconcileStatus::Blocked { conflicts } => Err(format!(
                "Graph refactor blocked by reconciler conflicts: {conflicts:?}"
            )),
            ReconcileStatus::Deferred { holder, lease_id, .. } => Err(format!(
                "Graph refactor deferred while \"{holder}\" holds lease \"{lease_id}\"."
            )),
        }
    }


    /// Thin convenience wrapper over [`SessionStore::reconcile_batch`] for single-file `.pc` AST
    /// mutations.
    pub fn mutate_pc_file(
        &self,
        session_id: &str,
        rel_path: &str,
        ops: &[paperclip::MutationOp],
        author: &str,
        label: Option<&str>,
    ) -> Result<(u64, WritePcOutcome), String> {
        let state_ops: Vec<StateOp> = ops
            .iter()
            .cloned()
            .map(|op| StateOp::Pc {
                path: rel_path.to_string(),
                op,
            })
            .collect();
        let tx_label = label
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Mutated pc/{rel_path}"));
        let outcome = self.reconcile_batch(
            session_id,
            Actor::from_origin(author),
            &tx_label,
            None,
            state_ops,
            ConflictPolicy::RejectOnConflict,
        )?;
        match outcome.status {
            ReconcileStatus::Committed { .. } => Ok((
                outcome.rev,
                outcome.write_outcome.unwrap_or(WritePcOutcome {
                    snapshot: outcome.snapshot,
                    diagnostics: Vec::new(),
                    hot_reloaded: false,
                    html_output: None,
                    html_patches: None,
                    html_patches_by_canvas: BTreeMap::new(),
                    mounted_artifacts_updated: BTreeMap::new(),
                    nodes: None,
                    refactor_suggestions: Vec::new(),
                }),
            )),
            ReconcileStatus::Deferred {
                lease_id, holder, ..
            } => Err(format!(
                "Mutation deferred while \"{holder}\" holds lease \"{lease_id}\"."
            )),
            ReconcileStatus::Blocked { conflicts } => {
                Err(format!("Mutation blocked by conflicts: {conflicts:?}"))
            }
        }
    }

    /// Build the Project Graph Index classifying every `pc/*.pc` file cleanly into:
    /// - `tokenFiles` (pure untargeted tokens shared across EVERY engine)
    /// - `styleLibraries` (engine-scoped reusable styles & triggers)
    /// - `canvases` (engine-scoped renderable canvases with declarative `EngineCapabilities`)
    /// - `embeddableWidgets` (public components mountable inside engines with `supportsChildMounts`)
    /// - `allTokens` (merged map of universal token values across all Token Files)
    pub fn project_pc_index(&self, session_id: &str) -> Result<Value, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;

        let pc_files = s.effective_pc_files();
        let engine_files = s.workspace.text_map_under("engines/");
        let reg = session_engine_registry(&engine_files);
        let caps_by_target: BTreeMap<String, paperclip::engine::EngineCapabilities> = reg
            .capabilities_list()
            .into_iter()
            .map(|c| (c.target_id.clone(), c))
            .collect();

        let mut token_files = Vec::new();
        let mut style_libraries = Vec::new();
        let mut canvases = Vec::new();
        let mut embeddable_widgets = Vec::new();
        let mut all_tokens = Map::new();
        let mut importers_by_file: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut component_used_by: BTreeMap<String, Vec<Value>> = BTreeMap::new();

        let pc_loader = SessionPcLoader::for_session(s, &pc_files, self.allowed_roots());
        for (path, src) in &pc_files {
            if !path.ends_with(".pc") {
                continue;
            }
            let Ok(doc) = paperclip::parse_document(src, path) else {
                continue;
            };
            let mut ns_to_file: BTreeMap<String, String> = BTreeMap::new();
            for imp in &doc.imports {
                let resolved = paperclip::semantic::normalize_path(
                    &paperclip::FileLoader::resolve_import(&pc_loader, path, &imp.path),
                );
                ns_to_file.insert(imp.namespace.clone(), resolved.clone());
                let list = importers_by_file.entry(resolved).or_default();
                if !list.contains(path) {
                    list.push(path.clone());
                }
            }
            fn walk_used_components(
                owner_file: &str,
                owner_comp: &str,
                el: &paperclip::ElementNode,
                ns_to_file: &BTreeMap<String, String>,
                out: &mut BTreeMap<String, Vec<Value>>,
            ) {
                let target_file = match el.namespace.as_deref() {
                    Some(ns) => ns_to_file.get(ns).cloned(),
                    None => Some(owner_file.to_string()),
                };
                if let Some(tf) = target_file {
                    if el.tag.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                        let key = format!("{tf}::{}", el.tag);
                        let list = out.entry(key).or_default();
                        let entry = json!({
                            "file": owner_file,
                            "component": owner_comp,
                            "nodeId": el.id,
                        });
                        if !list.iter().any(|v| {
                            v.get("file").and_then(Value::as_str) == Some(owner_file)
                                && v.get("component").and_then(Value::as_str) == Some(owner_comp)
                        }) {
                            list.push(entry);
                        }
                    }
                }
                for child in &el.children {
                    match child {
                        paperclip::ChildNode::Element(c) => {
                            walk_used_components(owner_file, owner_comp, c, ns_to_file, out);
                        }
                        paperclip::ChildNode::Slot { children, .. }
                        | paperclip::ChildNode::Insert { children, .. } => {
                            for sc in children {
                                if let paperclip::ChildNode::Element(c) = sc {
                                    walk_used_components(owner_file, owner_comp, c, ns_to_file, out);
                                }
                            }
                        }
                        paperclip::ChildNode::Text { .. } => {}
                    }
                }
            }
            for comp in &doc.components {
                if let Some(ref root) = comp.render {
                    walk_used_components(path, &comp.name, root, &ns_to_file, &mut component_used_by);
                }
            }
            for frame in &doc.frames {
                walk_used_components(path, "Frame", frame, &ns_to_file, &mut component_used_by);
            }
            match doc.classify_kind() {
                paperclip::PcFileKind::TokenFile => {
                    let mut file_tokens = Map::new();
                    for tok in &doc.tokens {
                        if tok.is_public {
                            let val = paperclip::expr_to_json_value(&tok.value);
                            file_tokens.insert(tok.name.clone(), val.clone());
                            all_tokens.insert(tok.name.clone(), val);
                        }
                    }
                    collect_ns_tokens("", &doc.namespaces, &mut file_tokens, &mut all_tokens);
                    token_files.push(json!({
                        "path": path,
                        "tokens": file_tokens,
                    }));
                }
                paperclip::PcFileKind::StyleLibrary { target } => {
                    let styles: Vec<String> = doc
                        .styles
                        .iter()
                        .filter(|st| st.is_public)
                        .filter_map(|st| st.name.clone())
                        .collect();
                    let triggers: Vec<String> = doc
                        .triggers
                        .iter()
                        .filter(|tr| tr.is_public)
                        .map(|tr| tr.name.clone())
                        .collect();
                    style_libraries.push(json!({
                        "path": path,
                        "target": target,
                        "styles": styles,
                        "triggers": triggers,
                    }));
                }
                paperclip::PcFileKind::Canvas { target } => {
                    let components: Vec<String> =
                        doc.components.iter().map(|c| c.name.clone()).collect();
                    for comp in &doc.components {
                        if comp.is_public {
                            embeddable_widgets.push(json!({
                                "path": path,
                                "target": target,
                                "component": comp.name,
                            }));
                        }
                    }
                    let label = s
                        .pc_entries
                        .iter()
                        .find(|e| e.path == *path)
                        .map(|e| e.label.clone())
                        .unwrap_or_else(|| path.trim_end_matches(".pc").to_string());
                    let capabilities = caps_by_target.get(&target).cloned();
                    canvases.push(json!({
                        "path": path,
                        "target": target,
                        "label": label,
                        "components": components,
                        "capabilities": capabilities,
                    }));
                }
            }
        }

        Ok(json!({
            "tokenFiles": token_files,
            "styleLibraries": style_libraries,
            "canvases": canvases,
            "embeddableWidgets": embeddable_widgets,
            "allTokens": all_tokens,
            "importersByFile": importers_by_file,
            "componentUsedBy": component_used_by,
        }))
    }

    /// Create a new sibling `.pc` Canvas targeting a specific rendering engine (`html`,
    /// `dotwork/skin`, or `dotwork/brushwork`), automatically ensuring a pure `pc/theme.pc`
    /// Token File exists in the project.
    pub fn create_canvas_pc(
        &self,
        session_id: &str,
        target: &str,
        name: Option<&str>,
        author: &str,
    ) -> Result<(String, WritePcOutcome), String> {
        let (title, sources, existing_files) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            (
                s.title.clone(),
                s.sources.clone(),
                s.workspace.text_map_under("pc/").keys().cloned().collect::<Vec<_>>(),
            )
        };

        // Ensure pure `theme.pc` Token File exists first
        if !existing_files.iter().any(|k| k == "theme.pc") {
            let theme_pc = crate::ingest::build_theme_pc(&title, &sources);
            let _ = self.write_pc_file(session_id, "theme.pc", &theme_pc, author)?;
        }

        let base_stem = name
            .map(|n| {
                n.trim()
                    .trim_end_matches(".pc")
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| match target {
                "html" => "card".to_string(),
                "dotwork/skin" => "skin".to_string(),
                "dotwork/brushwork" => "brushwork".to_string(),
                other => other.replace('/', "-"),
            });

        let mut candidate = format!("{base_stem}.pc");
        let mut idx = 2usize;
        while existing_files.contains(&candidate) {
            candidate = format!("{base_stem}-{idx}.pc");
            idx += 1;
        }

        let comp_name = base_stem
            .split(['-', '_'])
            .filter(|s| !s.is_empty())
            .map(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<String>();
        let comp_name = if comp_name.is_empty() {
            "Canvas".to_string()
        } else {
            comp_name
        };

        let content = match target {
            "html" => format!(
                "target html\n\n\
import \"./theme.pc\" as theme\n\n\
public style cardSurface {{\n\
  background: var(theme.surface)\n\
  color: var(theme.ink)\n\
  border: 1px solid var(theme.border)\n\
  border-radius: var(theme.radius)\n\
}}\n\n\
/** @frame(x: 40, y: 40, width: 480, height: 260) */\n\
public component {comp_name} {{\n\
  prop title = \"{}\"\n\
  variant hovered trigger {{ \":hover\", \":focus-visible\" }}\n\
  render article root {{\n\
    style extends cardSurface {{\n\
      padding: 24px\n\
      display: flex\n\
      flex-direction: column\n\
      gap: 12px\n\
    }}\n\
    style variant hovered {{\n\
      border-color: var(theme.hot2)\n\
    }}\n\
    h2 heading {{\n\
      style {{ margin: 0; color: var(theme.ink) }}\n\
      text title\n\
    }}\n\
    slot children\n\
  }}\n\
}}\n",
                title.replace('"', "'")
            ),
            "dotwork/skin" => format!(
                "target dotwork/skin\n\n\
import \"./theme.pc\" as theme\n\n\
public component {comp_name} {{\n\
  namespace ink {{\n\
    prop lines = var(theme.ink) {{ bind: \"ink\", label: \"Lines\", role: ink }}\n\
    prop deep  = var(theme.deep) {{ label: \"Deep\" }}\n\
    prop far   = var(theme.far) {{ label: \"Far\" }}\n\
    prop gap   = var(theme.gap) {{ label: \"Gap\", role: paper }}\n\
  }}\n\
  namespace stream {{\n\
    prop hot1 = var(theme.hot1) {{ label: \"Accent 1\", role: accent }}\n\
    prop hot2 = var(theme.hot2) {{ label: \"Accent 2\" }}\n\
    prop hot3 = var(theme.hot3) {{ label: \"Accent 3\" }}\n\
  }}\n\
  variant calm trigger {{ tap }}\n\
  render Skin(temporal: continuous, mixSpace: oklab) {{\n\
    Pass main(kind: wgsl, entry: \"shaders/main.wgsl\")\n\
  }}\n\
}}\n"
            ),
            "dotwork/brushwork" => format!(
                "target dotwork/brushwork\n\n\
import \"./theme.pc\" as theme\n\n\
public component {comp_name} {{\n\
  render Book(title: \"{}\") {{\n\
    Scene opening(bg: var(theme.gap)) {{\n\
      Entity subject(dots: 6000) {{\n\
        style {{\n\
          color: var(theme.ink)\n\
        }}\n\
        Flow drift(kind: \"wander\", far: 0.03, duration: 9s)\n\
      }}\n\
    }}\n\
  }}\n\
}}\n",
                title.replace('"', "'")
            ),
            other => format!(
                "target {other}\n\n\
import \"./theme.pc\" as theme\n\n\
public component {comp_name} {{\n\
  prop accent = var(theme.ink)\n\
  render Stage root {{\n\
    style {{ color: var(theme.ink) }}\n\
  }}\n\
}}\n"
            ),
        };

        let outcome = self.write_pc_file(session_id, &candidate, &content, author)?;
        Ok((candidate, outcome))
    }

    /// Compile any `.pc` file in the session through [`dotwork_paperclip::dotwork_engine_registry`]
    /// (returning `targetId`, `capabilities`, `nodes`, `payload`, and `diagnostics`).
    /// Notify Studio that a sibling native companion controller (e.g. `PulseController.swift`
    /// or `AppController.kt`) changed on disk so active live surface runners hot-reload cleanly.
    pub fn notify_companion_source_changed(&self, session_id: &str, rel_path: &str) -> bool {
        let allowed_roots = self.allowed_roots();
        let info = {
            let Some(mut s) = self.try_write_session(session_id) else {
                return false;
            };
            // M29 (`P1-10`): Confine companion notifications to sessions within `allowed_roots`.
            if !allowed_roots.is_empty() {
                let Some(base) = s.pc_disk_base_dir() else {
                    return false;
                };
                let canon_base = Self::canonical_or_absolute(&base);
                if !allowed_roots
                    .iter()
                    .any(|r| canon_base.starts_with(&Self::canonical_or_absolute(r)))
                {
                    return false;
                }
            }
            let active_pc = s
                .focus
                .active_pc_path
                .clone()
                .or_else(|| s.effective_pc_files().keys().next().cloned());
            let Some(path) = active_pc else {
                return false;
            };
            s.rev += 1;
            Some((s.rev, path))
        };
        if let Some((rev, path)) = info {
            self.emit(
                session_id,
                "pc_updated",
                rev,
                json!({
                    "path": path,
                    "companionChanged": rel_path,
                }),
            );
            true
        } else {
            false
        }
    }

    /// Resolve a session-relative `.pc` path to its real canonicalized disk location (if backed by disk).
    /// Rejects `..`/absolute/backslash traversal and enforces containment inside the session's
    /// `project_root` / `source_path` and any configured `allowed_roots`.
    pub fn resolve_pc_disk_path(&self, session_id: &str, pc_path: &str) -> Option<PathBuf> {
        let raw = pc_path.trim();
        if raw.is_empty() || raw.contains('\\') || raw.contains('\0') {
            return None;
        }
        // Reject explicit leading absolute paths (e.g. `//etc/passwd` or `/etc/passwd` outside session)
        // while still stripping a single URL route-prefix `/` or `pc/`.
        let trimmed = raw.strip_prefix('/').unwrap_or(raw);
        let clean = trimmed.strip_prefix("pc/").unwrap_or(trimmed);
        if clean.is_empty() {
            return None;
        }
        let rel_path = Path::new(clean);
        if rel_path.is_absolute()
            || !rel_path
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir))
        {
            return None;
        }

        let allowed_canon: Vec<PathBuf> = self
            .allowed_roots()
            .iter()
            .filter_map(|r| std::fs::canonicalize(r).ok())
            .collect();
        let within_allowed = |canon: &Path| -> bool {
            allowed_canon.is_empty() || allowed_canon.iter().any(|root| canon.starts_with(root))
        };

        let s = self.try_read_session(session_id)?;

        if let Some(ref root) = s.project_root {
            if let Ok(root_canon) = std::fs::canonicalize(root) {
                for cand_rel in [rel_path, Path::new(trimmed)] {
                    if !cand_rel.is_absolute()
                        && cand_rel.components().all(|c| {
                            matches!(
                                c,
                                std::path::Component::Normal(_) | std::path::Component::CurDir
                            )
                        })
                    {
                        if let Ok(cand_canon) = std::fs::canonicalize(root_canon.join(cand_rel)) {
                            if cand_canon.starts_with(&root_canon)
                                && cand_canon.is_file()
                                && within_allowed(&cand_canon)
                            {
                                return Some(cand_canon);
                            }
                        }
                    }
                }
            }
        }

        if let Some(ref src) = s.source_path {
            if let Ok(src_canon) = std::fs::canonicalize(src) {
                if src_canon.is_file() {
                    // Only return `source_path` when it actually matches the requested `.pc` file,
                    // or a real file inside `source_path.parent()` matching `rel_path`.
                    if let Some(parent_canon) = src_canon.parent() {
                        if let Ok(cand_canon) = std::fs::canonicalize(parent_canon.join(rel_path)) {
                            if cand_canon.starts_with(parent_canon)
                                && cand_canon.is_file()
                                && within_allowed(&cand_canon)
                            {
                                return Some(cand_canon);
                            }
                        }
                    }
                    if src_canon.file_name().and_then(|n| n.to_str()) == Some(clean)
                        && within_allowed(&src_canon)
                    {
                        return Some(src_canon);
                    }
                    return None;
                }
                if src_canon.is_dir() {
                    for cand_rel in [rel_path, Path::new(trimmed)] {
                        if !cand_rel.is_absolute()
                            && cand_rel.components().all(|c| {
                                matches!(
                                    c,
                                    std::path::Component::Normal(_) | std::path::Component::CurDir
                                )
                            })
                        {
                            if let Ok(cand_canon) = std::fs::canonicalize(src_canon.join(cand_rel))
                            {
                                if cand_canon.starts_with(&src_canon)
                                    && cand_canon.is_file()
                                    && within_allowed(&cand_canon)
                                {
                                    return Some(cand_canon);
                                }
                            }
                        }
                    }
                }
            }
        }
        None
    }

    /// Copy-on-Write *Override in this instance*: materializes the defining component's fallback
    /// children for `(instance_id, slot_name)` (substituting props and qualifying/inlining
    /// cross-file tokens, mixins, and components) into an explicit `insert <slot_name> { ... }`
    /// on the instance via an undoable `MutationOp::OverrideSlot`, returning `(rev, outcome, id_remap)`
    /// so Studio selection follows the newly editable node.
    pub fn pc_override_slot_with_fallback(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        instance_id: &str,
        slot_name: &str,
        author: &str,
    ) -> Result<(u64, WritePcOutcome, BTreeMap<String, String>), String> {
        let (entry, old_tree, fallback_children) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let files = s.effective_pc_files();
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, entry_path)?;
            let loader = SessionPcLoader::for_session(s, &files, self.allowed_roots());
            let graph = {
                let mut ast_cache = s.pc_ast_cache.lock();
                paperclip::PcGraph::load_cached(&entry, &loader, &mut ast_cache)?
            };
            let old_tree = paperclip::project_layer_tree(&graph);
            let doc = graph.entry_doc()?;

            // Locate the target instance element in the entry document
            let inst_el = find_element_in_doc_by_id(doc, instance_id).ok_or_else(|| {
                format!("Instance \"{instance_id}\" not found in pc/{entry}.")
            })?;
            let (def_file, def_comp) =
                paperclip::expand::resolve_instance_component(&graph, &entry, inst_el)
                    .ok_or_else(|| {
                        format!("Could not resolve component definition for \"{}\".", inst_el.tag)
                    })?;

            let materialized = paperclip::materialize_slot_fallback(
                &graph, &entry, inst_el, &def_file, def_comp, slot_name,
            )?;
            let cloned: Vec<paperclip::ChildNode> = if materialized.is_empty() {
                vec![paperclip::ChildNode::Text {
                    id: String::new(),
                    name: None,
                    value: paperclip::Expr::Str(slot_name.to_string()),
                    styles: Vec::new(),
                    span: paperclip::Span::default(),
                }]
            } else {
                materialized
            };
            (entry, old_tree, cloned)
        };

        let op = paperclip::MutationOp::OverrideSlot {
            instance_id: instance_id.to_string(),
            slot_name: slot_name.to_string(),
            children: fallback_children,
        };
        let (rev, outcome) = self.mutate_pc_file(
            session_id,
            &entry,
            &[op],
            author,
            Some(&format!("Override slot \"{slot_name}\"")),
        )?;
        let new_tree = self.pc_layer_tree(session_id, Some(&entry))?;
        let id_remap = compute_layer_tree_id_remap(&old_tree, &new_tree);
        Ok((rev, outcome, id_remap))
    }
}
