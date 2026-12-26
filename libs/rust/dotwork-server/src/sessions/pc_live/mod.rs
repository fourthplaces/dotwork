//! Live Paperclip (`.pc`) session operations split by domain:
//! - `mod.rs`: `SessionPcLoader`, entry path resolution, element lookup, and layer-tree ID remapping.
//! - `disk_watch.rs`: watched disk target discovery and external `.pc`/code change & deletion ingestion.
//! - `graph_ops.rs`: reconciled `.pc` writes, graph/AST mutations, canvas creation, and disk path resolution.
//! - `compile.rs`: target/engine compilation, surface HTML rendering, and outline/interface/node inspection.
//! - `streaming.rs`: live `.pc` chunk streaming, tolerant preview overlays, and generation-fenced aborts.
//! - `engines_and_code.rs`: `code/*` & `engines/*` files, JS/TS bundling, workspace validation, and portable-GPU preludes.

mod compile;
mod disk_watch;
mod engines_and_code;
mod graph_ops;
mod streaming;
mod token_origins;

pub(super) use engines_and_code::custom_engines_summary;

use super::*;

/// Hybrid session Paperclip loader: serves live in-memory `.pc` workspace files first and
/// resolves bare external package imports (e.g. `@mothership/kit/buttons`) via
/// [`paperclip::PackageFileLoader`] bounded by the server's configured `allowed_roots`.
pub(super) struct SessionPcLoader {
    memory: paperclip::MemoryFileLoader,
    packages: Option<paperclip::PackageFileLoader>,
    anchor_dir: Option<PathBuf>,
}

impl SessionPcLoader {
    pub(super) fn for_session(
        session: &Session,
        files: &BTreeMap<String, String>,
        allowed_roots: Vec<PathBuf>,
    ) -> Self {
        let mut memory = paperclip::MemoryFileLoader::default();
        for (k, v) in files {
            memory = memory.with_file(k.clone(), v.clone());
        }
        let anchor_dir = session
            .project_root
            .clone()
            .or_else(|| {
                session.source_path.as_ref().map(|p| {
                    if p.is_file() {
                        p.parent().unwrap_or(p).to_path_buf()
                    } else {
                        p.clone()
                    }
                })
            });
        let packages = anchor_dir.as_ref().map(|dir| {
            let loader = paperclip::PackageFileLoader::for_path(dir);
            if allowed_roots.is_empty() {
                loader
            } else {
                loader.with_allowed_roots(allowed_roots)
            }
        });
        Self {
            memory,
            packages,
            anchor_dir,
        }
    }

    fn resolve_anchor_path(&self, from_file: &str) -> String {
        if Path::new(from_file).is_absolute() {
            return from_file.to_string();
        }
        if let Some(ref dir) = self.anchor_dir {
            return dir.join("pc").join(from_file).to_string_lossy().into_owned();
        }
        from_file.to_string()
    }
}

impl paperclip::FileLoader for SessionPcLoader {
    fn load_source(&self, canonical_path: &str) -> Result<String, String> {
        if let Ok(src) = self.memory.load_source(canonical_path) {
            return Ok(src);
        }
        if let Some(ref pkgs) = self.packages {
            return pkgs.load_source(canonical_path);
        }
        self.memory.load_source(canonical_path)
    }

    fn resolve_import(&self, from_file: &str, import_path: &str) -> String {
        if paperclip::is_bare_specifier(import_path) || Path::new(from_file).is_absolute() {
            if let Some(ref pkgs) = self.packages {
                let anchor = self.resolve_anchor_path(from_file);
                return pkgs.resolve_import(&anchor, import_path);
            }
        }
        self.memory.resolve_import(from_file, import_path)
    }

    fn resolve_import_checked(
        &self,
        from_file: &str,
        import_path: &str,
    ) -> Result<String, String> {
        if paperclip::is_bare_specifier(import_path) || Path::new(from_file).is_absolute() {
            if let Some(ref pkgs) = self.packages {
                let anchor = self.resolve_anchor_path(from_file);
                return pkgs.resolve_import_checked(&anchor, import_path);
            }
        }
        Ok(self.memory.resolve_import(from_file, import_path))
    }

    fn module_id(&self, canonical_path: &str) -> String {
        if self.memory.load_source(canonical_path).is_ok() {
            return paperclip::semantic::normalize_path(canonical_path);
        }
        if let Some(ref pkgs) = self.packages {
            return pkgs.module_id(canonical_path);
        }
        paperclip::semantic::normalize_path(canonical_path)
    }

    fn package_meta(&self, canonical_path: &str) -> Option<paperclip::PackageMeta> {
        if self.memory.load_source(canonical_path).is_ok() {
            return None;
        }
        self.packages
            .as_ref()
            .and_then(|p| p.package_meta(canonical_path))
    }

    fn resolve_import_target(
        &self,
        from_file: &str,
        import_path: &str,
    ) -> Option<paperclip::ResolvedImportTarget> {
        if paperclip::is_bare_specifier(import_path) || Path::new(from_file).is_absolute() {
            if let Some(ref pkgs) = self.packages {
                let anchor = self.resolve_anchor_path(from_file);
                return pkgs.resolve_import_target(&anchor, import_path);
            }
        }
        None
    }
}

pub(super) fn resolve_pc_entry_path_from_paths(
    entries: &[PcEntrypoint],
    paths: &[String],
    requested: Option<&str>,
) -> Result<String, String> {
    let has = |p: &str| paths.iter().any(|k| k == p);
    if let Some(req) = requested {
        let trimmed = req.trim().trim_start_matches('/');
        if has(trimmed) {
            return Ok(trimmed.to_string());
        }
        let clean = trimmed.strip_prefix("pc/").unwrap_or(trimmed);
        if has(clean) {
            return Ok(clean.to_string());
        }
        return Err(format!("Paperclip entry `{clean}` not found in session."));
    }
    if let Some(ep) = entries
        .iter()
        .find(|e| e.active && e.target != "any" && has(&e.path))
        .or_else(|| entries.iter().find(|e| e.target != "any" && has(&e.path)))
        .or_else(|| entries.iter().find(|e| has(&e.path)))
    {
        return Ok(ep.path.clone());
    }
    paths
        .first()
        .cloned()
        .ok_or_else(|| "Session has no `.pc` files.".to_string())
}

pub(super) fn resolve_pc_entry_path(
    entries: &[PcEntrypoint],
    files: &BTreeMap<String, String>,
    requested: Option<&str>,
) -> Result<String, String> {
    if let Some(req) = requested {
        let trimmed = req.trim().trim_start_matches('/');
        if files.contains_key(trimmed) {
            return Ok(trimmed.to_string());
        }
        let stripped = trimmed.strip_prefix("pc/").unwrap_or(trimmed);
        if files.contains_key(stripped) {
            return Ok(stripped.to_string());
        }
        return Err(format!("Paperclip entry `{trimmed}` not found in session."));
    }
    if let Some(ep) = entries
        .iter()
        .find(|e| e.active && e.target != "any" && files.contains_key(&e.path))
        .or_else(|| entries.iter().find(|e| e.target != "any" && files.contains_key(&e.path)))
        .or_else(|| entries.iter().find(|e| files.contains_key(&e.path)))
    {
        return Ok(ep.path.clone());
    }
    files
        .keys()
        .next()
        .cloned()
        .ok_or_else(|| "Session has no `.pc` files.".to_string())
}


pub(super) fn find_element_in_doc_by_id<'a>(
    doc: &'a paperclip::Document,
    target_id: &str,
) -> Option<&'a paperclip::ElementNode> {
    fn walk<'a>(el: &'a paperclip::ElementNode, target_id: &str) -> Option<&'a paperclip::ElementNode> {
        if el.id == target_id {
            return Some(el);
        }
        for ch in &el.children {
            match ch {
                paperclip::ChildNode::Element(ce) => {
                    if let Some(hit) = walk(ce, target_id) {
                        return Some(hit);
                    }
                }
                paperclip::ChildNode::Slot { children, .. }
                | paperclip::ChildNode::Insert { children, .. } => {
                    for sub in children {
                        if let paperclip::ChildNode::Element(ce) = sub {
                            if let Some(hit) = walk(ce, target_id) {
                                return Some(hit);
                            }
                        }
                    }
                }
                paperclip::ChildNode::Text { .. } => {}
            }
        }
        None
    }
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            if let Some(hit) = walk(root, target_id) {
                return Some(hit);
            }
        }
    }
    for frame in &doc.frames {
        if let Some(hit) = walk(frame, target_id) {
            return Some(hit);
        }
    }
    None
}

/// Structurally diff two `PcLayerTree`s before and after an AST mutation (such as `RenameNode`,
/// `OverrideSlot`, or clearing a filled slot) to produce an explicit `old_virt_id -> new_virt_id`
/// remap table so Studio's selection follows edited/materialized/reset nodes deterministically.
pub(super) fn compute_layer_tree_id_remap(
    old_tree: &paperclip::PcLayerTree,
    new_tree: &paperclip::PcLayerTree,
) -> BTreeMap<String, String> {
    fn remap_subtree_to(
        nodes: &[paperclip::PcLayerNode],
        target_virt_id: &str,
        out: &mut BTreeMap<String, String>,
    ) {
        for node in nodes {
            out.insert(node.virt_id.clone(), target_virt_id.to_string());
            remap_subtree_to(&node.children, target_virt_id, out);
        }
    }

    fn diff_lists(
        old_nodes: &[paperclip::PcLayerNode],
        new_nodes: &[paperclip::PcLayerNode],
        out: &mut BTreeMap<String, String>,
    ) {
        if old_nodes.len() == new_nodes.len() {
            for (o, n) in old_nodes.iter().zip(new_nodes.iter()) {
                if o.kind == n.kind {
                    if o.virt_id != n.virt_id {
                        out.insert(o.virt_id.clone(), n.virt_id.clone());
                    }
                    if let (Some(os), Some(ns)) = (o.source_id.as_deref(), n.source_id.as_deref()) {
                        if os != ns && !os.is_empty() && !ns.is_empty() {
                            out.insert(os.to_string(), ns.to_string());
                        }
                    }
                    // When an InstanceSlot transitions from Empty -> Filled, remap the slot
                    // itself to its first materialized child so CoW selection lands on editable content.
                    if o.kind == paperclip::PcLayerKind::Insert
                        && o.slot_state == Some(paperclip::SlotState::Empty)
                        && n.slot_state == Some(paperclip::SlotState::Filled)
                    {
                        if let Some(first) = n.children.first() {
                            out.insert(o.virt_id.clone(), first.virt_id.clone());
                        }
                    }
                    // When an InstanceSlot transitions Filled -> Fallback/Empty (cleared/reset),
                    // remap any removed caller-inserted descendant back to the owning InstanceSlot!
                    if o.kind == paperclip::PcLayerKind::Insert
                        && o.slot_state == Some(paperclip::SlotState::Filled)
                        && matches!(
                            n.slot_state,
                            Some(paperclip::SlotState::Fallback | paperclip::SlotState::Empty)
                        )
                    {
                        remap_subtree_to(&o.children, &n.virt_id, out);
                        continue;
                    }
                    // When an InstanceSlot transitions Fallback -> Filled with differing child counts,
                    // pair by index for overlapping children and remap any extras to the slot/first child.
                    if o.kind == paperclip::PcLayerKind::Insert
                        && o.slot_state == Some(paperclip::SlotState::Fallback)
                        && n.slot_state == Some(paperclip::SlotState::Filled)
                        && o.children.len() != n.children.len()
                    {
                        let paired = o.children.len().min(n.children.len());
                        diff_lists(&o.children[..paired], &n.children[..paired], out);
                        if o.children.len() > paired {
                            let fallback_target = n
                                .children
                                .first()
                                .map(|c| c.virt_id.as_str())
                                .unwrap_or(n.virt_id.as_str());
                            remap_subtree_to(&o.children[paired..], fallback_target, out);
                        }
                        continue;
                    }
                    diff_lists(&o.children, &n.children, out);
                }
            }
        } else {
            // Best-effort matching by unchanged `virt_id` so nested remaps still propagate
            let new_by_id: std::collections::HashMap<&str, &paperclip::PcLayerNode> = new_nodes
                .iter()
                .map(|n| (n.virt_id.as_str(), n))
                .collect();
            for o in old_nodes {
                if let Some(n) = new_by_id.get(o.virt_id.as_str()) {
                    diff_lists(&o.children, &n.children, out);
                }
            }
        }
    }

    let mut remap = BTreeMap::new();
    diff_lists(&old_tree.nodes, &new_tree.nodes, &mut remap);
    remap
}
