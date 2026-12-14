//! Source-authoritative placement resolution for `brushwork.entity.transform`.
//!
//! Ownership is expressed directly in Paperclip AST nesting (`Backplate` children for attached
//! planes and nested scene holds for attached entities), never via shadow `editGroup` tables in
//! `assets/book.json`. Resizing a parent `Backplate` edits only the parent's `size` (1 AST op);
//! resizing a nested child divides by its parent's effective `size` so authored relative scale
//! matches the requested world size.

use dotwork_paperclip::LoweredBook;

use crate::workspace_store::WorkspaceReader;

const CMD: &str = "brushwork.entity.transform";

/// Lower `pc/<path>` from the workspace with its AST provenance (no paintings).
pub(super) fn lower_source<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
) -> Result<LoweredBook, String> {
    let mem = workspace
        .text_map_under("pc/")
        .into_iter()
        .fold(paperclip::MemoryFileLoader::default(), |m, (rel, src)| m.with_file(rel, src));
    let graph = paperclip::PcGraph::load(path, &mem)
        .map_err(|e| format!("{CMD}: cannot load `{path}`: {e}"))?;
    dotwork_paperclip::lower_book_with_source_map(&graph, None, &serde_json::Map::new())
        .map_err(|e| format!("{CMD}: cannot lower `{path}`: {e}"))
}

/// Resolve book-level `Backplate` `id` to its unique AST element id in `pc/<path>`.
pub(super) fn backplate_source_id(
    lowered: &LoweredBook,
    path: &str,
    id: &str,
) -> Result<(usize, String), String> {
    let plates = lowered.book.backplates.as_deref().unwrap_or_default();
    let mut hits = plates.iter().enumerate().filter(|(_, bp)| bp.id == id);
    let (idx, _) = match (hits.next(), hits.next()) {
        (Some(hit), None) => hit,
        (None, _) => return Err(format!("{CMD}: backplate `{id}` not found in `{path}`.")),
        _ => return Err(format!("{CMD}: backplate `{id}` is ambiguous in `{path}`.")),
    };
    let src = lowered
        .backplate_source_ids
        .get(idx)
        .cloned()
        .ok_or_else(|| format!("{CMD}: backplate `{id}` has no AST source id in `{path}`."))?;
    Ok((idx, src))
}

/// Return base style declaration property names currently authored on the root `Book` element.
pub(super) fn book_base_style_keys<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
) -> Result<Vec<String>, String> {
    let mem = workspace
        .text_map_under("pc/")
        .into_iter()
        .fold(paperclip::MemoryFileLoader::default(), |m, (rel, src)| m.with_file(rel, src));
    let graph = paperclip::PcGraph::load(path, &mem)
        .map_err(|e| format!("{CMD}: cannot load `{path}`: {e}"))?;
    let entry_doc = graph
        .entry_doc()
        .map_err(|e| format!("{CMD}: entry document `{path}` not found: {e}"))?;
    let Some(root) = entry_doc
        .components
        .iter()
        .rev()
        .find_map(|c| c.render.as_ref().filter(|r| r.tag == "Book"))
    else {
        return Ok(Vec::new());
    };
    let mut keys: Vec<String> = Vec::new();
    for sb in &root.styles {
        if sb.is_base() {
            for d in &sb.declarations {
                if !keys.contains(&d.name) {
                    keys.push(d.name.clone());
                }
            }
        }
    }
    Ok(keys)
}

/// Clone an existing `Scene` element (by `scene_source_id`) in `pc/<path>` for inserting a new
/// scene state, rewriting its `name` argument and assigning fresh unique AST node IDs across the
/// cloned subtree so it never collides with the source scene.
pub(super) fn clone_scene_element<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    scene_source_id: &str,
    new_label: &str,
    suffix: &str,
) -> Result<paperclip::ast::ElementNode, String> {
    fn reid_element(el: &mut paperclip::ast::ElementNode, suffix: &str, counter: &mut usize) {
        *counter += 1;
        el.id = format!("{}_{}_{}", el.id, suffix, *counter);
        for child in &mut el.children {
            match child {
                paperclip::ast::ChildNode::Element(sub) => reid_element(sub, suffix, counter),
                paperclip::ast::ChildNode::Text { id, .. } => {
                    *counter += 1;
                    *id = format!("{}_{}_{}", id, suffix, *counter);
                }
                _ => {}
            }
        }
    }

    let mem = workspace
        .text_map_under("pc/")
        .into_iter()
        .fold(paperclip::MemoryFileLoader::default(), |m, (rel, src)| m.with_file(rel, src));
    let graph = paperclip::PcGraph::load(path, &mem)
        .map_err(|e| format!("{CMD}: cannot load `{path}`: {e}"))?;
    let entry_doc = graph
        .entry_doc()
        .map_err(|e| format!("{CMD}: entry document `{path}` not found: {e}"))?;
    let root = entry_doc
        .components
        .iter()
        .rev()
        .find_map(|c| c.render.as_ref().filter(|r| r.tag == "Book"))
        .ok_or_else(|| format!("{CMD}: no root `Book` element found in `{path}`."))?;
    let source_scene = root
        .children
        .iter()
        .find_map(|ch| match ch {
            paperclip::ast::ChildNode::Element(el) if el.id == scene_source_id => Some(el),
            _ => None,
        })
        .ok_or_else(|| format!("{CMD}: scene `{scene_source_id}` not found in `{path}`."))?;

    let mut cloned = source_scene.clone();
    // Clear alias so two Scene elements never duplicate an instance alias in `Book`.
    cloned.name = None;
    let mut counter = 0usize;
    reid_element(&mut cloned, suffix, &mut counter);
    if let Some((_, val)) = cloned.args.iter_mut().find(|(k, _)| k == "name") {
        *val = paperclip::Expr::Str(new_label.to_string());
    } else {
        cloned
            .args
            .insert(0, ("name".to_string(), paperclip::Expr::Str(new_label.to_string())));
    }
    Ok(cloned)
}

/// Resolve book-level `Backplate` `id` to `(ast_element_id, authored_size)` using native `.pc`
/// nesting (`LoweredBook::backplate_parent_ids`).
///
/// - For a top-level `Backplate`, `authored_size == size` (nested children scale automatically via
///   `parent.size * child.size` during lowering).
/// - For a nested child `Backplate`, `authored_size == size / parent_effective_size`, keeping the
///   parent untouched while producing the exact requested effective size on the child.
pub(super) fn backplate_resize(
    lowered: &LoweredBook,
    path: &str,
    id: &str,
    size: f64,
) -> Result<(String, f64), String> {
    if !(size.is_finite() && size > 0.0) {
        return Err(format!("{CMD}: backplate \"size\" must be a positive number."));
    }
    let plates = lowered.book.backplates.as_deref().unwrap_or_default();
    let (idx, src) = backplate_source_id(lowered, path, id)?;
    let authored_size = match lowered.backplate_parent_ids.get(idx).and_then(Option::as_deref) {
        Some(parent_id) => {
            let parent_eff = plates
                .iter()
                .find(|bp| bp.id == parent_id)
                .map(|bp| bp.size)
                .filter(|s| s.is_finite() && *s > 0.0)
                .unwrap_or(1.0);
            round(size / parent_eff)
        }
        None => round(size),
    };
    Ok((src, authored_size))
}

/// Keep written source readable (`1.4`, not `1.4000000000000001`).
fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}
