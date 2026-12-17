//! Source-authoritative Paperclip AST mutations for `brushwork.entity.transform`.
//!
//! Ownership is expressed directly in Paperclip AST nesting (`Backplate` children for attached
//! planes and nested scene holds for attached entities), never via shadow `editGroup` tables in
//! `assets/book.json`. Resizing a parent `Backplate` edits only the parent's `size` (1 AST op);
//! resizing a nested child divides by its parent's effective `size` so authored relative scale
//! matches the requested world size.
//!
//! Every command target (`SceneOp`, `Book`, `Backplate`, `Hold`) is validated against a strict
//! mutually-exclusive parameter allowlist so foreign or conflicting fields fail closed.

use std::collections::HashSet;

use dotwork_paperclip::LoweredBook;
use serde_json::Value;

use super::helpers::json_value_to_pc_expr;
use crate::workspace_store::WorkspaceReader;

const CMD: &str = "brushwork.entity.transform";

const COMMON_META_KEYS: &[&str] = &[
    "path",
    "expectedRev",
    "conflictPolicy",
    "conflict_policy",
    "coalesceKey",
    "coalesce_key",
    "gesturePhase",
    "gesture_phase",
];

const SCENE_OP_ALLOWED_KEYS: &[&str] = &["sceneOp"];
const BOOK_ALLOWED_KEYS: &[&str] = &["bookStyle", "resetBookStyle"];
const BACKPLATE_ALLOWED_KEYS: &[&str] = &["backplateId", "size", "depth", "visible", "delete"];
const HOLD_ALLOWED_KEYS: &[&str] = &[
    "holdId",
    "elementId",
    "scene",
    "at",
    "size",
    "depth",
    "dots",
    "brush",
    "as",
    "palette",
    "visible",
    "delete",
    "style",
];

pub(super) struct BrushworkTransformPlan {
    pub label: String,
    pub pc_ops: Vec<paperclip::MutationOp>,
}

fn load_entry_graph<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
) -> Result<paperclip::PcGraph, String> {
    let mem = workspace
        .text_map_under("pc/")
        .into_iter()
        .fold(paperclip::MemoryFileLoader::default(), |m, (rel, src)| m.with_file(rel, src));
    paperclip::PcGraph::load(path, &mem)
        .map_err(|e| format!("{CMD}: cannot load `{path}`: {e}"))
}

/// Lower `pc/<path>` from the workspace with its AST provenance (no paintings).
pub(super) fn lower_source<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
) -> Result<LoweredBook, String> {
    let graph = load_entry_graph(workspace, path)?;
    dotwork_paperclip::lower_book_with_source_map(&graph, None, &serde_json::Map::new())
        .map_err(|e| format!("{CMD}: cannot lower `{path}`: {e}"))
}

fn validate_allowed_keys(params: &Value, target_name: &str, allowed: &[&str]) -> Result<(), String> {
    let Some(obj) = params.as_object() else {
        return Ok(());
    };
    for key in obj.keys() {
        if !COMMON_META_KEYS.contains(&key.as_str()) && !allowed.contains(&key.as_str()) {
            let list = allowed
                .iter()
                .map(|k| format!("\"{k}\""))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!(
                "{CMD}: {target_name} accepts only {list}, not \"{key}\"."
            ));
        }
    }
    Ok(())
}

/// Build the Paperclip AST mutations and history label for a `brushwork.entity.transform` command.
pub(super) fn build_transform_plan<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    params: &Value,
) -> Result<BrushworkTransformPlan, String> {
    let has_scene_op = params.get("sceneOp").is_some();
    let has_book_edit =
        params.get("bookStyle").is_some() || params.get("resetBookStyle").is_some();
    let has_backplate = params.get("backplateId").is_some();
    let has_hold = params.get("holdId").is_some() || params.get("elementId").is_some();

    let target_count =
        usize::from(has_scene_op) + usize::from(has_book_edit) + usize::from(has_backplate) + usize::from(has_hold);
    if target_count == 0 {
        return Err(format!(
            "{CMD}: requires a target (\"holdId\", \"elementId\", \"backplateId\", \"bookStyle\"/\"resetBookStyle\", or \"sceneOp\")."
        ));
    }
    if target_count > 1 {
        return Err(format!(
            "{CMD}: cannot combine multiple target kinds (sceneOp, book, backplateId, holdId) in one command."
        ));
    }

    if has_scene_op {
        validate_allowed_keys(params, "\"sceneOp\"", SCENE_OP_ALLOWED_KEYS)?;
        return plan_scene_op(workspace, path, params);
    }
    if has_book_edit {
        validate_allowed_keys(params, "book edits", BOOK_ALLOWED_KEYS)?;
        return plan_book_edit(workspace, path, params);
    }
    if has_backplate {
        validate_allowed_keys(params, "\"backplateId\"", BACKPLATE_ALLOWED_KEYS)?;
        return plan_backplate_edit(workspace, path, params);
    }
    validate_allowed_keys(params, "hold edits", HOLD_ALLOWED_KEYS)?;
    plan_hold_edit(workspace, path, params)
}

fn plan_scene_op<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    params: &Value,
) -> Result<BrushworkTransformPlan, String> {
    let sop = params
        .get("sceneOp")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("{CMD}: \"sceneOp\" must be an object."))?;
    let lowered = lower_source(workspace, path)?;
    let kind = sop.get("kind").and_then(Value::as_str).unwrap_or("");
    let allowed_inner: &[&str] = match kind {
        "add" => &["kind", "label", "fromSceneIndex"],
        "rename" => &["kind", "sceneIndex", "label"],
        "remove" => &["kind", "sceneIndex"],
        other => {
            return Err(format!("{CMD}: unsupported sceneOp kind \"{other}\"."));
        }
    };
    for key in sop.keys() {
        if !allowed_inner.contains(&key.as_str()) {
            let list = allowed_inner
                .iter()
                .map(|k| format!("\"{k}\""))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!(
                "{CMD}: sceneOp \"{kind}\" accepts only {list}, not \"{key}\"."
            ));
        }
    }
    let mut pc_ops = Vec::new();
    let label_target = match kind {
        "add" => {
            let requested = match sop.get("label") {
                None => "Scene",
                Some(v) => v
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("{CMD}: sceneOp add \"label\" must be a non-empty string."))?,
            };
            let from_idx = match sop.get("fromSceneIndex") {
                None => 0usize,
                Some(v) => {
                    let idx = v
                        .as_u64()
                        .ok_or_else(|| {
                            format!("{CMD}: sceneOp add \"fromSceneIndex\" must be a non-negative integer.")
                        })? as usize;
                    if idx >= lowered.scene_source_ids.len() {
                        return Err(format!(
                            "{CMD}: sceneOp add \"fromSceneIndex\" {idx} out of bounds in `{path}`."
                        ));
                    }
                    idx
                }
            };
            let src_scene_id = lowered
                .scene_source_ids
                .get(from_idx)
                .ok_or_else(|| format!("{CMD}: no scenes found in `{path}`."))?;
            let suffix = format!("s{}", lowered.scene_source_ids.len() + 1);
            let (cloned, unique_label) =
                clone_scene_element(workspace, path, src_scene_id, requested, &suffix)?;
            pc_ops.push(paperclip::MutationOp::InsertChildElement {
                parent_id: lowered.book_source_id.clone(),
                index: None,
                element: Box::new(cloned),
            });
            unique_label
        }
        "rename" => {
            let scene_idx = sop
                .get("sceneIndex")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .ok_or_else(|| format!("{CMD}: sceneOp rename requires \"sceneIndex\"."))?;
            let requested = sop
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| format!("{CMD}: sceneOp rename requires non-empty \"label\"."))?;
            let src_scene_id = lowered.scene_source_ids.get(scene_idx).ok_or_else(|| {
                format!("{CMD}: scene index {scene_idx} out of bounds in `{path}`.")
            })?;
            let unique_label = dedupe_scene_label(&lowered, requested, Some(scene_idx));
            pc_ops.push(paperclip::MutationOp::SetElementArg {
                element_id: src_scene_id.clone(),
                arg: "name".to_string(),
                path: Vec::new(),
                value: paperclip::Expr::Str(unique_label.clone()),
            });
            unique_label
        }
        "remove" => {
            if lowered.scene_source_ids.len() <= 1 {
                return Err(format!("{CMD}: cannot delete the last remaining Scene."));
            }
            let scene_idx = sop
                .get("sceneIndex")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .ok_or_else(|| format!("{CMD}: sceneOp remove requires \"sceneIndex\"."))?;
            let src_scene_id = lowered.scene_source_ids.get(scene_idx).ok_or_else(|| {
                format!("{CMD}: scene index {scene_idx} out of bounds in `{path}`.")
            })?;
            if let Some(target_alias) = lowered
                .scene_aliases
                .get(scene_idx)
                .and_then(Option::as_deref)
            {
                if let Some(child_scene) =
                    scene_extended_by(workspace, path, src_scene_id, target_alias)?
                {
                    return Err(format!(
                        "{CMD}: cannot delete Scene `{target_alias}` because Scene `{child_scene}` extends it."
                    ));
                }
            }
            pc_ops.push(paperclip::MutationOp::DeleteNode {
                node_id: src_scene_id.clone(),
            });
            format!("scene-{scene_idx}")
        }
        _ => unreachable!(),
    };
    Ok(BrushworkTransformPlan {
        label: format!("Scene {label_target}"),
        pc_ops,
    })
}

fn plan_book_edit<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    params: &Value,
) -> Result<BrushworkTransformPlan, String> {
    let book_style = params.get("bookStyle").and_then(Value::as_object);
    let reset_book_style = match params.get("resetBookStyle") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("{CMD}: \"resetBookStyle\" must be a boolean."))?,
    };
    if reset_book_style && book_style.is_some() {
        return Err(format!(
            "{CMD}: cannot combine \"resetBookStyle\" and \"bookStyle\" in one command."
        ));
    }

    let lowered = lower_source(workspace, path)?;
    let root_id = lowered.book_source_id.clone();
    let mut pc_ops = Vec::new();
    if reset_book_style {
        for prop in book_base_style_keys(workspace, path)? {
            pc_ops.push(paperclip::MutationOp::RemoveElementStyleDecl {
                element_id: root_id.clone(),
                variant_combo: Vec::new(),
                property: prop,
            });
        }
    }
    if let Some(style_map) = book_style {
        for (k, v) in style_map {
            dotwork_brushwork::validate_native_book_style_entry(k, v)
                .map_err(|e| format!("{CMD}: {e}."))?;
            if v.is_null() {
                pc_ops.push(paperclip::MutationOp::RemoveElementStyleDecl {
                    element_id: root_id.clone(),
                    variant_combo: Vec::new(),
                    property: k.clone(),
                });
            } else {
                let expr = if k == "ground" || k == "bg" {
                    if let Some(arr) = v.as_array().filter(|a| a.len() == 3) {
                        let r = arr[0].as_f64().unwrap_or(0.0).clamp(0.0, 255.0).round() as u8;
                        let g = arr[1].as_f64().unwrap_or(0.0).clamp(0.0, 255.0).round() as u8;
                        let b = arr[2].as_f64().unwrap_or(0.0).clamp(0.0, 255.0).round() as u8;
                        paperclip::Expr::HexColor(format!("#{r:02x}{g:02x}{b:02x}"))
                    } else {
                        json_value_to_pc_expr(v)
                    }
                } else {
                    json_value_to_pc_expr(v)
                };
                pc_ops.push(paperclip::MutationOp::SetElementStyleDecl {
                    element_id: root_id.clone(),
                    variant_combo: Vec::new(),
                    property: k.clone(),
                    value: expr,
                });
            }
        }
    }
    if pc_ops.is_empty() && !reset_book_style {
        return Err(format!(
            "{CMD}: book edit requires \"bookStyle\" or \"resetBookStyle\"."
        ));
    }
    Ok(BrushworkTransformPlan {
        label: if reset_book_style {
            "Reset book style".to_string()
        } else {
            "Update book style".to_string()
        },
        pc_ops,
    })
}

fn plan_backplate_edit<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    params: &Value,
) -> Result<BrushworkTransformPlan, String> {
    let bp_id = params
        .get("backplateId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("{CMD}: \"backplateId\" must be a non-empty string."))?;
    let delete_requested = match params.get("delete") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("{CMD}: \"delete\" must be a boolean."))?,
    };
    let visible_param = match params.get("visible") {
        None => None,
        Some(v) => Some(
            v.as_bool()
                .ok_or_else(|| format!("{CMD}: \"visible\" must be a boolean."))?,
        ),
    };
    if delete_requested
        && (params.get("size").is_some()
            || params.get("depth").is_some()
            || params.get("visible").is_some())
    {
        return Err(format!(
            "{CMD}: cannot combine \"delete\" with \"size\", \"depth\", or \"visible\"."
        ));
    }
    let depth_param = match params.get("depth") {
        None => None,
        Some(v) => Some(
            v.as_f64()
                .filter(|n| n.is_finite())
                .ok_or_else(|| format!("{CMD}: backplate \"depth\" must be a finite number."))?,
        ),
    };
    let lowered = lower_source(workspace, path)?;

    let (element_id, authored_size) = if let Some(size_val) = params.get("size") {
        let size = size_val
            .as_f64()
            .ok_or_else(|| format!("{CMD}: \"backplateId\" requires a numeric \"size\"."))?;
        let (src, authored) = backplate_resize(&lowered, path, bp_id, size)?;
        (src, Some(authored))
    } else if depth_param.is_some() || visible_param.is_some() || delete_requested {
        let (_idx, src) = backplate_source_id(&lowered, path, bp_id)?;
        (src, None)
    } else {
        return Err(format!(
            "{CMD}: \"backplateId\" requires one of \"size\", \"depth\", \"visible\", or \"delete\"."
        ));
    };

    let mut pc_ops = Vec::new();
    if delete_requested {
        pc_ops.push(paperclip::MutationOp::DeleteNode {
            node_id: element_id,
        });
    } else {
        if let Some(size) = authored_size {
            pc_ops.push(paperclip::MutationOp::SetElementArg {
                element_id: element_id.clone(),
                arg: "size".to_string(),
                path: Vec::new(),
                value: paperclip::Expr::Number(size),
            });
        }
        if let Some(depth) = depth_param {
            pc_ops.push(paperclip::MutationOp::SetElementArg {
                element_id: element_id.clone(),
                arg: "depth".to_string(),
                path: Vec::new(),
                value: paperclip::Expr::Number(depth),
            });
        }
        if let Some(visible) = visible_param {
            if visible {
                pc_ops.push(paperclip::MutationOp::RemoveElementArg {
                    element_id: element_id.clone(),
                    arg: "visible".to_string(),
                    path: Vec::new(),
                });
            } else {
                pc_ops.push(paperclip::MutationOp::SetElementArg {
                    element_id: element_id.clone(),
                    arg: "visible".to_string(),
                    path: Vec::new(),
                    value: paperclip::Expr::Bool(false),
                });
            }
        }
    }
    if pc_ops.is_empty() {
        return Err(format!(
            "{CMD}: \"backplateId\" produced no valid mutation."
        ));
    }

    let label = if delete_requested {
        format!("Delete {bp_id}")
    } else if let Some(visible) = visible_param {
        format!("{} {bp_id}", if visible { "Show" } else { "Hide" })
    } else {
        format!("Transform {bp_id}")
    };
    Ok(BrushworkTransformPlan { label, pc_ops })
}

enum HoldResolution {
    /// Hold is directly authored in the target scene (or legacy `elementId` path).
    Direct {
        element_id: String,
        scene_extends: bool,
        scene_source_id: Option<String>,
        inherited_from_ancestor: bool,
    },
    /// Hold exists in `scene_idx` via `Scene extends` inheritance and has no local AST node yet.
    Inherited {
        scene_idx: usize,
        scene_source_id: String,
    },
}

fn validate_hold_edit_values(params: &Value, delete_requested: bool) -> Result<(), String> {
    if delete_requested {
        for key in [
            "at", "size", "depth", "dots", "brush", "as", "palette", "visible", "style",
        ] {
            if params.get(key).is_some() {
                return Err(format!(
                    "{CMD}: cannot combine \"delete\" with \"{key}\" in one command."
                ));
            }
        }
        return Ok(());
    }
    if let Some(at_val) = params.get("at") {
        let valid_at = at_val
            .as_array()
            .is_some_and(|a| a.len() == 2 && a.iter().all(|v| v.as_f64().is_some_and(f64::is_finite)));
        if !valid_at {
            return Err(format!("{CMD}: hold \"at\" must be a [x, y] pair of finite numbers."));
        }
    }
    if let Some(depth_val) = params.get("depth") {
        depth_val
            .as_f64()
            .filter(|n| n.is_finite())
            .ok_or_else(|| format!("{CMD}: hold \"depth\" must be a finite number."))?;
    }
    if let Some(as_val) = params.get("as") {
        as_val
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("{CMD}: hold \"as\" must be a non-empty string."))?;
    }
    if let Some(size_val) = params.get("size") {
        size_val
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.0)
            .ok_or_else(|| format!("{CMD}: hold \"size\" must be a positive finite number."))?;
    }
    if let Some(brush_val) = params.get("brush") {
        brush_val
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.0)
            .ok_or_else(|| format!("{CMD}: hold \"brush\" must be a positive finite number."))?;
    }
    if let Some(dots_val) = params.get("dots") {
        dots_val
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 1.0 && n.fract() == 0.0)
            .ok_or_else(|| format!("{CMD}: hold \"dots\" must be a positive integer."))?;
    }
    Ok(())
}

fn plan_hold_edit<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    params: &Value,
) -> Result<BrushworkTransformPlan, String> {
    if params.get("holdId").is_some() && params.get("elementId").is_some() {
        return Err(format!("{CMD}: cannot pass both \"holdId\" and \"elementId\" in one command."));
    }
    let raw_id = params
        .get("holdId")
        .or_else(|| params.get("elementId"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("{CMD} requires \"holdId\" (or \"elementId\")."))?;
    let scene_param = params
        .get("scene")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let delete_requested = match params.get("delete") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("{CMD}: \"delete\" must be a boolean."))?,
    };
    let visible_param = match params.get("visible") {
        None => None,
        Some(v) => Some(
            v.as_bool()
                .ok_or_else(|| format!("{CMD}: \"visible\" must be a boolean."))?,
        ),
    };
    validate_hold_edit_values(params, delete_requested)?;

    let is_stable_hold = params.get("holdId").and_then(Value::as_str).is_some() && !raw_id.contains('/');
    let lowered_for_guard = if delete_requested || is_stable_hold {
        Some(lower_source(workspace, path)?)
    } else {
        None
    };
    let resolution = if is_stable_hold {
        let lowered = lowered_for_guard.as_ref().expect("lowered for stable hold");
        resolve_brushwork_hold(workspace, lowered, path, scene_param, raw_id)?
    } else {
        let element_id = match scene_param {
            Some(scene) if !raw_id.contains('/') => format!("{scene}/{raw_id}"),
            _ => raw_id.to_string(),
        };
        if delete_requested {
            if let Some(lowered) = lowered_for_guard.as_ref() {
                // Never allow `{ elementId: ..., delete: true }` to wipe the Book root, a top-level
                // component (matched by `DeleteNode` on `c.id || c.name`), or an unnamed Scene via
                // bare tag `"Scene"` (which would bypass last-scene and `Scene extends` guards).
                if element_id == lowered.book_source_id || element_id == "Book" {
                    return Err(format!("{CMD}: cannot delete the Book root element."));
                }
                if element_id == "Scene" {
                    return Err(format!(
                        "{CMD}: cannot delete a Scene by bare tag `Scene`; use `sceneOp` or a specific Scene id."
                    ));
                }
                let graph = load_entry_graph(workspace, path)?;
                if let Ok(entry_doc) = graph.entry_doc() {
                    if entry_doc
                        .components
                        .iter()
                        .any(|c| c.id == element_id || c.name == element_id)
                    {
                        return Err(format!(
                            "{CMD}: cannot delete top-level component `{element_id}` via hold delete."
                        ));
                    }
                }
                // Guard both AST element IDs AND scene aliases/names so `{ elementId: "dawn", delete: true }`
                // can never bypass the last-scene or `Scene extends` protection.
                let matched_scene_idx = lowered.scene_source_ids.iter().enumerate().position(|(i, sid)| {
                    sid == &element_id
                        || lowered.scene_aliases.get(i).and_then(Option::as_deref)
                            == Some(element_id.as_str())
                        || lowered
                            .book
                            .scenes
                            .get(i)
                            .and_then(|s| s.name.as_deref())
                            == Some(element_id.as_str())
                });
                if let Some(scene_idx) = matched_scene_idx {
                    if lowered.scene_source_ids.len() <= 1 {
                        return Err(format!("{CMD}: cannot delete the last remaining Scene."));
                    }
                    let target_sid = &lowered.scene_source_ids[scene_idx];
                    if let Some(target_alias) = lowered
                        .scene_aliases
                        .get(scene_idx)
                        .and_then(Option::as_deref)
                    {
                        if let Some(child_scene) =
                            scene_extended_by(workspace, path, target_sid, target_alias)?
                        {
                            return Err(format!(
                                "{CMD}: cannot delete Scene `{target_alias}` because Scene `{child_scene}` extends it."
                            ));
                        }
                    }
                }
            }
        }
        HoldResolution::Direct {
            element_id,
            scene_extends: false,
            scene_source_id: None,
            inherited_from_ancestor: false,
        }
    };

    let mut pc_ops = Vec::new();
    match resolution {
        HoldResolution::Inherited {
            scene_idx,
            scene_source_id,
        } => {
            if delete_requested {
                let remove_el = build_remove_hold_element(workspace, path, raw_id)?;
                pc_ops.push(paperclip::MutationOp::InsertChildElement {
                    parent_id: scene_source_id,
                    index: None,
                    element: Box::new(remove_el),
                });
            } else {
                let (insert_parent_id, override_el) = build_inherited_hold_override(
                    workspace,
                    path,
                    scene_idx,
                    &scene_source_id,
                    raw_id,
                    params,
                    visible_param,
                )?;
                pc_ops.push(paperclip::MutationOp::InsertChildElement {
                    parent_id: insert_parent_id,
                    index: None,
                    element: Box::new(override_el),
                });
            }
        }
        HoldResolution::Direct {
            element_id,
            scene_extends,
            scene_source_id,
            inherited_from_ancestor,
        } => {
            if delete_requested {
                pc_ops.push(paperclip::MutationOp::DeleteNode {
                    node_id: element_id,
                });
                // If this derived-scene node was overriding an inherited base hold, deleting only
                // the override would resurrect the base hold; insert `<Remove id: .../>` atomically.
                if inherited_from_ancestor {
                    if let Some(sc_src) = scene_source_id {
                        let remove_el = build_remove_hold_element(workspace, path, raw_id)?;
                        pc_ops.push(paperclip::MutationOp::InsertChildElement {
                            parent_id: sc_src,
                            index: None,
                            element: Box::new(remove_el),
                        });
                    }
                }
            } else {
                append_direct_hold_ops(&mut pc_ops, &element_id, params, visible_param, scene_extends);
            }
        }
    }

    if pc_ops.is_empty() {
        return Err(format!(
            "{CMD} requires at least one of \"at\", \"size\", \"depth\", \"dots\", \"brush\", \"as\", \"palette\", \"visible\", \"delete\", or \"style\"."
        ));
    }

    let label = if delete_requested {
        format!("Delete {raw_id}")
    } else if let Some(visible) = visible_param {
        format!("{} {raw_id}", if visible { "Show" } else { "Hide" })
    } else {
        format!("Transform {raw_id}")
    };
    Ok(BrushworkTransformPlan { label, pc_ops })
}

fn append_direct_hold_ops(
    pc_ops: &mut Vec<paperclip::MutationOp>,
    element_id: &str,
    params: &Value,
    visible_param: Option<bool>,
    scene_extends: bool,
) {
    if let Some(at) = params.get("at") {
        pc_ops.push(paperclip::MutationOp::SetElementArg {
            element_id: element_id.to_string(),
            arg: "at".to_string(),
            path: Vec::new(),
            value: json_value_to_pc_expr(at),
        });
    }
    if let Some(size) = params.get("size").and_then(Value::as_f64) {
        pc_ops.push(paperclip::MutationOp::SetElementArg {
            element_id: element_id.to_string(),
            arg: "size".to_string(),
            path: Vec::new(),
            value: paperclip::Expr::Number(size),
        });
    }
    if let Some(depth) = params.get("depth").and_then(Value::as_f64) {
        pc_ops.push(paperclip::MutationOp::SetElementArg {
            element_id: element_id.to_string(),
            arg: "depth".to_string(),
            path: Vec::new(),
            value: paperclip::Expr::Number(depth),
        });
    }
    if let Some(dots) = params.get("dots").and_then(Value::as_f64) {
        pc_ops.push(paperclip::MutationOp::SetElementArg {
            element_id: element_id.to_string(),
            arg: "dots".to_string(),
            path: Vec::new(),
            value: paperclip::Expr::Number(dots.max(1.0).round()),
        });
    }
    if let Some(brush) = params.get("brush").and_then(Value::as_f64) {
        pc_ops.push(paperclip::MutationOp::SetElementArg {
            element_id: element_id.to_string(),
            arg: "brush".to_string(),
            path: Vec::new(),
            value: paperclip::Expr::Number(brush),
        });
    }
    if let Some(form_name) = params
        .get("as")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        pc_ops.push(paperclip::MutationOp::SetElementArg {
            element_id: element_id.to_string(),
            arg: "as".to_string(),
            path: Vec::new(),
            value: paperclip::Expr::Str(form_name.to_string()),
        });
    }
    if let Some(palette_val) = params.get("palette") {
        let expr = if let Some(hex) = palette_val.as_str().filter(|s| s.starts_with('#')) {
            paperclip::Expr::HexColor(hex.to_string())
        } else {
            json_value_to_pc_expr(palette_val)
        };
        pc_ops.push(paperclip::MutationOp::SetElementArg {
            element_id: element_id.to_string(),
            arg: "palette".to_string(),
            path: Vec::new(),
            value: expr,
        });
    }
    if let Some(visible) = visible_param {
        if visible && !scene_extends {
            pc_ops.push(paperclip::MutationOp::RemoveElementArg {
                element_id: element_id.to_string(),
                arg: "visible".to_string(),
                path: Vec::new(),
            });
        } else {
            pc_ops.push(paperclip::MutationOp::SetElementArg {
                element_id: element_id.to_string(),
                arg: "visible".to_string(),
                path: Vec::new(),
                value: paperclip::Expr::Bool(visible),
            });
        }
    }
    if let Some(style_obj) = params.get("style").and_then(Value::as_object) {
        for (k, v) in style_obj {
            if let Some((prop, rest)) = k.split_once('.') {
                let sub_path: Vec<String> = rest.split('.').map(str::to_string).collect();
                pc_ops.push(paperclip::MutationOp::SetElementStyleSubKey {
                    element_id: element_id.to_string(),
                    variant_combo: Vec::new(),
                    property: prop.to_string(),
                    path: sub_path,
                    value: json_value_to_pc_expr(v),
                });
            } else {
                pc_ops.push(paperclip::MutationOp::SetElementStyleDecl {
                    element_id: element_id.to_string(),
                    variant_combo: Vec::new(),
                    property: k.clone(),
                    value: json_value_to_pc_expr(v),
                });
            }
        }
    }
}

fn scene_has_lowered_hold(scene: &dotwork_brushwork::BookScene, hold_id: &str) -> bool {
    fn search(holds: &[(String, dotwork_brushwork::BookHold)], hold_id: &str) -> bool {
        for (id, h) in holds {
            if id == hold_id {
                return true;
            }
            if let Some(ref ch) = h.children {
                if search(&ch.0, hold_id) {
                    return true;
                }
            }
        }
        false
    }
    scene
        .holds
        .as_ref()
        .is_some_and(|kl| search(&kl.0, hold_id))
}

fn resolve_brushwork_hold<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    lowered: &LoweredBook,
    path: &str,
    scene: Option<&str>,
    hold_id: &str,
) -> Result<HoldResolution, String> {
    let fail = |why: String| format!("{CMD}: {why}");
    let scene_count = lowered.scene_source_ids.len();
    let key = |i: usize| (i, hold_id.to_string());

    let scene_idx = match scene {
        Some(sc) => {
            let matches: Vec<usize> = (0..scene_count)
                .filter(|&i| {
                    lowered.scene_aliases[i].as_deref() == Some(sc)
                        || lowered.book.scenes[i].name.as_deref() == Some(sc)
                })
                .collect();
            match matches.as_slice() {
                [i] => *i,
                [] => return Err(fail(format!("scene `{sc}` not found in `{path}`."))),
                _ => return Err(fail(format!("scene `{sc}` is ambiguous in `{path}`."))),
            }
        }
        None if scene_count == 1 => 0,
        None => {
            let matches: Vec<usize> = (0..scene_count)
                .filter(|&i| {
                    lowered.hold_source_ids.contains_key(&key(i))
                        || lowered
                            .book
                            .scenes
                            .get(i)
                            .is_some_and(|s| scene_has_lowered_hold(s, hold_id))
                })
                .collect();
            match matches.as_slice() {
                [i] => *i,
                [] => return Err(fail(format!("hold `{hold_id}` not found in `{path}`."))),
                _ => {
                    return Err(fail(format!(
                        "hold `{hold_id}` appears in several scenes of `{path}`; pass \"scene\"."
                    )))
                }
            }
        }
    };

    let scene_source_id = lowered
        .scene_source_ids
        .get(scene_idx)
        .cloned()
        .ok_or_else(|| fail(format!("scene #{scene_idx} has no AST source id in `{path}`.")))?;

    if let Some(el_id) = lowered.hold_source_ids.get(&key(scene_idx)) {
        let scene_extends = scene_element_has_extends(workspace, path, &scene_source_id).unwrap_or(false);
        let inherited_from_ancestor = if scene_extends {
            ancestor_scene_has_hold(workspace, lowered, path, scene_idx, hold_id)
        } else {
            false
        };
        return Ok(HoldResolution::Direct {
            element_id: el_id.clone(),
            scene_extends,
            scene_source_id: Some(scene_source_id),
            inherited_from_ancestor,
        });
    }

    if lowered
        .book
        .scenes
        .get(scene_idx)
        .is_some_and(|s| scene_has_lowered_hold(s, hold_id))
    {
        return Ok(HoldResolution::Inherited {
            scene_idx,
            scene_source_id,
        });
    }

    Err(fail(format!(
        "hold `{hold_id}` not found in scene #{scene_idx} of `{path}`."
    )))
}

fn scene_extended_by<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    target_scene_id: &str,
    target_alias: &str,
) -> Result<Option<String>, String> {
    let graph = load_entry_graph(workspace, path)?;
    let entry_doc = graph
        .entry_doc()
        .map_err(|e| format!("{CMD}: entry document `{path}` not found: {e}"))?;
    let Some(root) = entry_doc
        .components
        .iter()
        .rev()
        .find_map(|c| c.render.as_ref().filter(|r| r.tag == "Book"))
    else {
        return Ok(None);
    };
    for ch in &root.children {
        if let paperclip::ast::ChildNode::Element(el) = ch {
            if el.tag == "Scene"
                && el.id != target_scene_id
                && el.extends.as_deref() == Some(target_alias)
            {
                let child_label = el
                    .name
                    .clone()
                    .or_else(|| {
                        el.args
                            .iter()
                            .find(|(k, _)| k == "name")
                            .and_then(|(_, v)| v.as_str_like())
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| el.id.clone());
                return Ok(Some(child_label));
            }
        }
    }
    Ok(None)
}

fn scene_element_has_extends<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    scene_source_id: &str,
) -> Result<bool, String> {
    let graph = load_entry_graph(workspace, path)?;
    let entry_doc = graph
        .entry_doc()
        .map_err(|e| format!("{CMD}: entry document `{path}` not found: {e}"))?;
    let Some(root) = entry_doc
        .components
        .iter()
        .rev()
        .find_map(|c| c.render.as_ref().filter(|r| r.tag == "Book"))
    else {
        return Ok(false);
    };
    Ok(root.children.iter().any(|ch| {
        matches!(ch, paperclip::ast::ChildNode::Element(el) if el.id == scene_source_id && el.extends.is_some())
    }))
}

fn ancestor_scene_has_hold<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    lowered: &LoweredBook,
    path: &str,
    scene_idx: usize,
    hold_id: &str,
) -> bool {
    let Ok(graph) = load_entry_graph(workspace, path) else {
        return false;
    };
    let Ok(entry_doc) = graph.entry_doc() else {
        return false;
    };
    let Some(root) = entry_doc
        .components
        .iter()
        .rev()
        .find_map(|c| c.render.as_ref().filter(|r| r.tag == "Book"))
    else {
        return false;
    };
    let Some(mut cur_scene_id) = lowered.scene_source_ids.get(scene_idx).cloned() else {
        return false;
    };
    let mut visited = HashSet::new();
    while visited.insert(cur_scene_id.clone()) {
        let Some(scene_el) = root.children.iter().find_map(|ch| match ch {
            paperclip::ast::ChildNode::Element(el) if el.id == cur_scene_id => Some(el),
            _ => None,
        }) else {
            break;
        };
        let Some(ref base_alias) = scene_el.extends else {
            break;
        };
        let Some(base_idx) = lowered
            .scene_aliases
            .iter()
            .position(|a| a.as_deref() == Some(base_alias.as_str()))
        else {
            break;
        };
        if lowered
            .book
            .scenes
            .get(base_idx)
            .is_some_and(|s| scene_has_lowered_hold(s, hold_id))
        {
            return true;
        }
        if let Some(next_id) = lowered.scene_source_ids.get(base_idx) {
            cur_scene_id = next_id.clone();
        } else {
            break;
        }
    }
    false
}

fn find_element_path_in_scene<'a>(
    container: &'a paperclip::ast::ElementNode,
    target_id: &str,
) -> Option<Vec<&'a paperclip::ast::ElementNode>> {
    for ch in &container.children {
        if let paperclip::ast::ChildNode::Element(sub) = ch {
            if sub.id == target_id {
                return Some(vec![sub]);
            }
            if let Some(mut rest) = find_element_path_in_scene(sub, target_id) {
                rest.insert(0, sub);
                return Some(rest);
            }
        }
    }
    None
}

fn hold_id_of_element(el: &paperclip::ast::ElementNode) -> String {
    el.args
        .iter()
        .find(|(k, _)| k == "id")
        .and_then(|(_, v)| v.as_str_like())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| el.name.clone())
        .unwrap_or_else(|| el.tag.to_lowercase())
}

const HOLD_PLACEMENT_ARG_KEYS: &[&str] = &[
    "at", "size", "depth", "order", "alpha", "visible", "dots", "brush", "as", "palette", "tint",
    "on", "enter", "exit", "change",
];

fn preserve_component_args(src: &paperclip::ast::ElementNode) -> Vec<(String, paperclip::Expr)> {
    if src.tag == "Entity" {
        // Inline `Entity` overrides in `Scene extends` must stay placement-only so lowering
        // reuses the ancestor hold's entity instead of minting a stripped duplicate.
        return src
            .args
            .iter()
            .filter(|(k, _)| k == "id")
            .cloned()
            .collect();
    }
    src.args
        .iter()
        .filter(|(k, _)| !HOLD_PLACEMENT_ARG_KEYS.contains(&k.as_str()))
        .cloned()
        .collect()
}

fn build_remove_hold_element<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    hold_id: &str,
) -> Result<paperclip::ast::ElementNode, String> {
    let graph = load_entry_graph(workspace, path)?;
    let entry_doc = graph
        .entry_doc()
        .map_err(|e| format!("{CMD}: entry document `{path}` not found: {e}"))?;
    let mut used = paperclip::collect_document_ids(entry_doc);
    let mut el = paperclip::ast::ElementNode {
        id: "rem".to_string(),
        namespace: None,
        tag: "Remove".to_string(),
        name: None,
        extends: None,
        args: vec![("id".to_string(), paperclip::Expr::Str(hold_id.to_string()))],
        styles: Vec::new(),
        signals: Vec::new(),
        overrides: Vec::new(),
        children: Vec::new(),
        doc: None,
        span: Default::default(),
    };
    paperclip::reid_element_subtree(&mut el, "rm", &mut used);
    Ok(el)
}

fn build_inherited_hold_override<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    scene_idx: usize,
    scene_source_id: &str,
    hold_id: &str,
    params: &Value,
    visible_param: Option<bool>,
) -> Result<(String, paperclip::ast::ElementNode), String> {
    let graph = load_entry_graph(workspace, path)?;
    let lowered = dotwork_paperclip::lower_book_with_source_map(&graph, None, &serde_json::Map::new())
        .map_err(|e| format!("{CMD}: cannot lower `{path}`: {e}"))?;
    let entry_doc = graph
        .entry_doc()
        .map_err(|e| format!("{CMD}: entry document `{path}` not found: {e}"))?;
    let root = entry_doc
        .components
        .iter()
        .rev()
        .find_map(|c| c.render.as_ref().filter(|r| r.tag == "Book"))
        .ok_or_else(|| format!("{CMD}: no root `Book` element found in `{path}`."))?;

    // Walk backwards through the `Scene extends` ancestor chain to locate the source AST element
    // AND its parent nesting chain inside that ancestor scene.
    let mut cur_scene_id = scene_source_id.to_string();
    let mut ancestor_chain: Option<Vec<&paperclip::ast::ElementNode>> = None;
    let mut visited = HashSet::new();
    while visited.insert(cur_scene_id.clone()) {
        let Some(scene_el) = root.children.iter().find_map(|ch| match ch {
            paperclip::ast::ChildNode::Element(el) if el.id == cur_scene_id => Some(el),
            _ => None,
        }) else {
            break;
        };
        let Some(ref base_alias) = scene_el.extends else {
            break;
        };
        let Some(base_idx) = lowered
            .scene_aliases
            .iter()
            .position(|a| a.as_deref() == Some(base_alias.as_str()))
        else {
            break;
        };
        if let Some(src_el_id) = lowered.hold_source_ids.get(&(base_idx, hold_id.to_string())) {
            if let Some(base_scene_id) = lowered.scene_source_ids.get(base_idx) {
                if let Some(base_scene_el) = root.children.iter().find_map(|ch| match ch {
                    paperclip::ast::ChildNode::Element(el) if el.id == *base_scene_id => Some(el),
                    _ => None,
                }) {
                    if let Some(chain) = find_element_path_in_scene(base_scene_el, src_el_id) {
                        ancestor_chain = Some(chain);
                        break;
                    }
                }
            }
        }
        if let Some(next_id) = lowered.scene_source_ids.get(base_idx) {
            cur_scene_id = next_id.clone();
        } else {
            break;
        }
    }

    let chain = ancestor_chain.ok_or_else(|| {
        format!(
            "{CMD}: inherited hold `{hold_id}` in scene #{scene_idx} of `{path}` has no resolvable ancestor element."
        )
    })?;
    let src = *chain.last().expect("non-empty ancestor chain");

    // Preserve component prop bindings, `id:`, and `overrides` so customized component instances
    // retain their exact entity identity when materialized into the derived scene.
    let mut args = preserve_component_args(src);
    if let Some(at) = params.get("at") {
        args.push(("at".to_string(), json_value_to_pc_expr(at)));
    }
    if let Some(size) = params.get("size").and_then(Value::as_f64) {
        args.push(("size".to_string(), paperclip::Expr::Number(size)));
    }
    if let Some(depth) = params.get("depth").and_then(Value::as_f64) {
        args.push(("depth".to_string(), paperclip::Expr::Number(depth)));
    }
    if let Some(dots) = params.get("dots").and_then(Value::as_f64) {
        args.push(("dots".to_string(), paperclip::Expr::Number(dots.max(1.0).round())));
    }
    if let Some(brush) = params.get("brush").and_then(Value::as_f64) {
        args.push(("brush".to_string(), paperclip::Expr::Number(brush)));
    }
    if let Some(form_name) = params
        .get("as")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        args.push(("as".to_string(), paperclip::Expr::Str(form_name.to_string())));
    }
    if let Some(palette_val) = params.get("palette") {
        let expr = if let Some(hex) = palette_val.as_str().filter(|s| s.starts_with('#')) {
            paperclip::Expr::HexColor(hex.to_string())
        } else {
            json_value_to_pc_expr(palette_val)
        };
        args.push(("palette".to_string(), expr));
    }
    if let Some(visible) = visible_param {
        args.push(("visible".to_string(), paperclip::Expr::Bool(visible)));
    }

    let mut styles: Vec<paperclip::ast::StyleBlock> = Vec::new();
    if let Some(style_obj) = params.get("style").and_then(Value::as_object) {
        let mut decls = Vec::new();
        for (k, v) in style_obj {
            decls.push(paperclip::ast::Decl {
                id: "decl".to_string(),
                name: k.clone(),
                value: json_value_to_pc_expr(v),
                span: Default::default(),
            });
        }
        if !decls.is_empty() {
            styles.push(paperclip::ast::StyleBlock {
                id: "sb".to_string(),
                is_public: false,
                name: None,
                variant_combos: Vec::new(),
                pseudo: None,
                global_target: None,
                extends: Vec::new(),
                declarations: decls,
                nested_styles: Vec::new(),
                span: Default::default(),
            });
        }
    }

    let mut used = paperclip::collect_document_ids(entry_doc);
    let mut node = paperclip::ast::ElementNode {
        id: format!("{}_ovr", src.id),
        namespace: src.namespace.clone(),
        tag: src.tag.clone(),
        name: src.name.clone(),
        extends: None,
        args,
        styles,
        signals: src.signals.clone(),
        overrides: src.overrides.clone(),
        children: Vec::new(),
        doc: None,
        span: Default::default(),
    };

    // If `src` is a nested child inside its ancestor scene, insert beneath the deepest ancestor
    // already materialized in the derived scene, wrapping any unmaterialized intermediate parents
    // as minimal identity-preserving shells so lowering merges into `parent.children` cleanly.
    let mut insert_parent_id = scene_source_id.to_string();
    for ancestor in chain[..chain.len() - 1].iter().rev() {
        let anc_hold_id = hold_id_of_element(ancestor);
        if let Some(existing_parent_id) = lowered.hold_source_ids.get(&(scene_idx, anc_hold_id)) {
            insert_parent_id = existing_parent_id.clone();
            break;
        }
        node = paperclip::ast::ElementNode {
            id: format!("{}_ovr", ancestor.id),
            namespace: ancestor.namespace.clone(),
            tag: ancestor.tag.clone(),
            name: ancestor.name.clone(),
            extends: None,
            args: preserve_component_args(ancestor),
            styles: Vec::new(),
            signals: ancestor.signals.clone(),
            overrides: ancestor.overrides.clone(),
            children: vec![paperclip::ast::ChildNode::Element(node)],
            doc: None,
            span: Default::default(),
        };
    }

    paperclip::reid_element_subtree(&mut node, "ovr", &mut used);
    Ok((insert_parent_id, node))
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
    let graph = load_entry_graph(workspace, path)?;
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

fn dedupe_scene_label(
    lowered: &LoweredBook,
    requested: &str,
    exclude_scene_idx: Option<usize>,
) -> String {
    let mut existing: HashSet<String> = HashSet::new();
    for (idx, sc) in lowered.book.scenes.iter().enumerate() {
        if exclude_scene_idx == Some(idx) {
            continue;
        }
        if let Some(ref name) = sc.name {
            existing.insert(name.trim().to_string());
        }
        if let Some(Some(ref alias)) = lowered.scene_aliases.get(idx) {
            existing.insert(alias.trim().to_string());
        }
    }
    let mut unique = requested.trim().to_string();
    if existing.contains(&unique) {
        let mut n = 2usize;
        loop {
            let cand = format!("{unique} {n}");
            if !existing.contains(&cand) {
                unique = cand;
                break;
            }
            n += 1;
        }
    }
    unique
}

/// Clone an existing `Scene` element (by `scene_source_id`) in `pc/<path>` for inserting a new
/// scene state, rewriting its `name` argument (deduplicated against existing scene names AND
/// aliases) and assigning guaranteed-unique AST node IDs across all node kinds in the document.
pub(super) fn clone_scene_element<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    scene_source_id: &str,
    new_label: &str,
    suffix: &str,
) -> Result<(paperclip::ast::ElementNode, String), String> {
    let graph = load_entry_graph(workspace, path)?;
    let lowered = dotwork_paperclip::lower_book_with_source_map(&graph, None, &serde_json::Map::new())
        .map_err(|e| format!("{CMD}: cannot lower `{path}`: {e}"))?;
    let entry_doc = graph
        .entry_doc()
        .map_err(|e| format!("{CMD}: entry document `{path}` not found: {e}"))?;
    let mut used_ids = paperclip::collect_document_ids(entry_doc);
    let root = entry_doc
        .components
        .iter()
        .rev()
        .find_map(|c| c.render.as_ref().filter(|r| r.tag == "Book"))
        .ok_or_else(|| format!("{CMD}: no root `Book` element found in `{path}`."))?;
    let unique_label = dedupe_scene_label(&lowered, new_label, None);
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
    paperclip::reid_element_subtree(&mut cloned, suffix, &mut used_ids);
    if let Some((_, val)) = cloned.args.iter_mut().find(|(k, _)| k == "name") {
        *val = paperclip::Expr::Str(unique_label.clone());
    } else {
        cloned
            .args
            .insert(0, ("name".to_string(), paperclip::Expr::Str(unique_label.clone())));
    }
    Ok((cloned, unique_label))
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
