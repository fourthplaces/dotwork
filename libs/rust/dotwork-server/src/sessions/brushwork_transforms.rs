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
const BOOK_ALLOWED_KEYS: &[&str] = &["bookLook", "bookStyle", "resetBookStyle"];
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
    let has_book_edit = params.get("bookLook").is_some()
        || params.get("bookStyle").is_some()
        || params.get("resetBookStyle").is_some();
    let has_backplate = params.get("backplateId").is_some();
    let has_hold = params.get("holdId").is_some() || params.get("elementId").is_some();

    let target_count =
        usize::from(has_scene_op) + usize::from(has_book_edit) + usize::from(has_backplate) + usize::from(has_hold);
    if target_count == 0 {
        return Err(format!(
            "{CMD}: requires a target (\"holdId\", \"elementId\", \"backplateId\", \"bookLook\"/\"bookStyle\"/\"resetBookStyle\", or \"sceneOp\")."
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
    let mut pc_ops = Vec::new();
    let label_target = match kind {
        "add" => {
            let requested = sop
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .unwrap_or("Scene");
            let from_idx = sop
                .get("fromSceneIndex")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .unwrap_or(0);
            let src_scene_id = lowered
                .scene_source_ids
                .get(from_idx)
                .or_else(|| lowered.scene_source_ids.last())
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
            let unique_label =
                dedupe_scene_label(workspace, path, requested, Some(src_scene_id.as_str()))?;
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
            pc_ops.push(paperclip::MutationOp::DeleteNode {
                node_id: src_scene_id.clone(),
            });
            format!("scene-{scene_idx}")
        }
        other => {
            return Err(format!("{CMD}: unsupported sceneOp kind \"{other}\"."));
        }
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
    let book_look = params
        .get("bookLook")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let book_style = params.get("bookStyle").and_then(Value::as_object);
    let reset_book_style = params.get("resetBookStyle").and_then(Value::as_bool) == Some(true);

    let lowered = lower_source(workspace, path)?;
    let root_id = lowered.book_source_id.clone();
    let mut pc_ops = Vec::new();
    if let Some(look_name) = book_look {
        pc_ops.push(paperclip::MutationOp::SetElementArg {
            element_id: root_id.clone(),
            arg: "look".to_string(),
            path: Vec::new(),
            value: paperclip::Expr::Str(look_name.to_string()),
        });
    }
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
            if v.is_null() {
                pc_ops.push(paperclip::MutationOp::RemoveElementStyleDecl {
                    element_id: root_id.clone(),
                    variant_combo: Vec::new(),
                    property: k.clone(),
                });
            } else {
                let expr = if k == "ground" {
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
    if pc_ops.is_empty() {
        return Err(format!(
            "{CMD}: book edit requires \"bookLook\", \"bookStyle\", or \"resetBookStyle\"."
        ));
    }
    Ok(BrushworkTransformPlan {
        label: format!("Set look {}", book_look.unwrap_or("style")),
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
    let delete_requested = params.get("delete").and_then(Value::as_bool) == Some(true);
    let visible_param = params.get("visible").and_then(Value::as_bool);
    let lowered = lower_source(workspace, path)?;

    let (element_id, authored_size) = if let Some(size_val) = params.get("size") {
        let size = size_val
            .as_f64()
            .ok_or_else(|| format!("{CMD}: \"backplateId\" requires a numeric \"size\"."))?;
        let (src, authored) = backplate_resize(&lowered, path, bp_id, size)?;
        (src, Some(authored))
    } else if params.get("depth").is_some() || visible_param.is_some() || delete_requested {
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
        if let Some(depth) = params.get("depth").and_then(Value::as_f64) {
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
    Direct { element_id: String, scene_extends: bool },
    /// Hold exists in `scene_idx` via `Scene extends` inheritance and has no local AST node yet.
    Inherited {
        scene_idx: usize,
        scene_source_id: String,
    },
}

fn plan_hold_edit<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    params: &Value,
) -> Result<BrushworkTransformPlan, String> {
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
    let delete_requested = params.get("delete").and_then(Value::as_bool) == Some(true);
    let visible_param = params.get("visible").and_then(Value::as_bool);

    let is_stable_hold = params.get("holdId").and_then(Value::as_str).is_some() && !raw_id.contains('/');
    let resolution = if is_stable_hold {
        let lowered = lower_source(workspace, path)?;
        resolve_brushwork_hold(workspace, &lowered, path, scene_param, raw_id)?
    } else {
        let element_id = match scene_param {
            Some(scene) if !raw_id.contains('/') => format!("{scene}/{raw_id}"),
            _ => raw_id.to_string(),
        };
        HoldResolution::Direct {
            element_id,
            scene_extends: false,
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
                let override_el = build_inherited_hold_override(
                    workspace,
                    path,
                    scene_idx,
                    raw_id,
                    params,
                    visible_param,
                )?;
                pc_ops.push(paperclip::MutationOp::InsertChildElement {
                    parent_id: scene_source_id,
                    index: None,
                    element: Box::new(override_el),
                });
            }
        }
        HoldResolution::Direct {
            element_id,
            scene_extends,
        } => {
            if delete_requested {
                pc_ops.push(paperclip::MutationOp::DeleteNode {
                    node_id: element_id,
                });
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

fn scene_has_lowered_hold(scene: &dotwork_runtime::schema::BookScene, hold_id: &str) -> bool {
    fn search(holds: &[(String, dotwork_runtime::schema::BookHold)], hold_id: &str) -> bool {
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
        return Ok(HoldResolution::Direct {
            element_id: el_id.clone(),
            scene_extends,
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

fn find_element_by_id<'a>(
    el: &'a paperclip::ast::ElementNode,
    id: &str,
) -> Option<&'a paperclip::ast::ElementNode> {
    if el.id == id {
        return Some(el);
    }
    for ch in &el.children {
        if let paperclip::ast::ChildNode::Element(sub) = ch {
            if let Some(found) = find_element_by_id(sub, id) {
                return Some(found);
            }
        }
    }
    None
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
    hold_id: &str,
    params: &Value,
    visible_param: Option<bool>,
) -> Result<paperclip::ast::ElementNode, String> {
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

    // Walk backwards through the `Scene extends` ancestor chain to locate the source AST element.
    let mut cur_scene_id = lowered
        .scene_source_ids
        .get(scene_idx)
        .ok_or_else(|| format!("{CMD}: scene #{scene_idx} not found in `{path}`."))?
        .clone();
    let mut ancestor_el: Option<&paperclip::ast::ElementNode> = None;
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
            ancestor_el = find_element_by_id(root, src_el_id);
            if ancestor_el.is_some() {
                break;
            }
        }
        if let Some(next_id) = lowered.scene_source_ids.get(base_idx) {
            cur_scene_id = next_id.clone();
        } else {
            break;
        }
    }

    let src = ancestor_el.ok_or_else(|| {
        format!(
            "{CMD}: inherited hold `{hold_id}` in scene #{scene_idx} of `{path}` has no resolvable ancestor element."
        )
    })?;

    let mut args: Vec<(String, paperclip::Expr)> = Vec::new();
    if let Some((_, id_expr)) = src.args.iter().find(|(k, _)| k == "id") {
        args.push(("id".to_string(), id_expr.clone()));
    }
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
    let mut override_el = paperclip::ast::ElementNode {
        id: format!("{}_ovr", src.id),
        namespace: src.namespace.clone(),
        tag: src.tag.clone(),
        name: src.name.clone(),
        extends: None,
        args,
        styles,
        overrides: Vec::new(),
        children: Vec::new(),
        doc: None,
        span: Default::default(),
    };
    paperclip::reid_element_subtree(&mut override_el, "ovr", &mut used);
    Ok(override_el)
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

fn dedupe_scene_label<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    requested: &str,
    exclude_scene_id: Option<&str>,
) -> Result<String, String> {
    let graph = load_entry_graph(workspace, path)?;
    let entry_doc = graph
        .entry_doc()
        .map_err(|e| format!("{CMD}: entry document `{path}` not found: {e}"))?;
    let root = entry_doc
        .components
        .iter()
        .rev()
        .find_map(|c| c.render.as_ref().filter(|r| r.tag == "Book"))
        .ok_or_else(|| format!("{CMD}: no root `Book` element found in `{path}`."))?;
    Ok(dedupe_scene_label_in_book(root, requested, exclude_scene_id))
}

fn dedupe_scene_label_in_book(
    root: &paperclip::ast::ElementNode,
    requested: &str,
    exclude_scene_id: Option<&str>,
) -> String {
    let existing: HashSet<String> = root
        .children
        .iter()
        .filter_map(|ch| match ch {
            paperclip::ast::ChildNode::Element(el)
                if el.tag == "Scene" && exclude_scene_id != Some(el.id.as_str()) =>
            {
                el.args
                    .iter()
                    .find(|(k, _)| k == "name")
                    .and_then(|(_, v)| v.as_str_like())
                    .map(|s| s.trim().to_string())
            }
            _ => None,
        })
        .collect();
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
/// scene state, rewriting its `name` argument (deduplicated against existing scenes) and assigning
/// guaranteed-unique AST node IDs across all node kinds in the entire document.
pub(super) fn clone_scene_element<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
    scene_source_id: &str,
    new_label: &str,
    suffix: &str,
) -> Result<(paperclip::ast::ElementNode, String), String> {
    let graph = load_entry_graph(workspace, path)?;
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
    let unique_label = dedupe_scene_label_in_book(root, new_label, None);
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
