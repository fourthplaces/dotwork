use crate::cancellation::{decide_selection_unwind, EscapeContext, SelectionUnwindAction};
use crate::identity::{canonical_match_index, remap_node_ref, remap_scoped_id, NodeRef};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditingScopeKind {
    Document,
    Mount,
    Component,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkshopViewMode {
    Context,
    Isolated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SelectionMode {
    Replace,
    Toggle,
}

impl Default for SelectionMode {
    fn default() -> Self {
        Self::Replace
    }
}

/// One level in Studio's unified editing scope stack.
/// Mirrors `libs/studio/src/domains/selection/state.ts` (`EditingScope`) 1:1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditingScope {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<EditingScopeKind>,
    pub instance_virt_id: Option<String>,
    pub artifact_key: Option<String>,
    pub target_id: String,
    pub label: String,
    pub source_file: String,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub usage_count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_virt_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_source_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_entity_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_instance_entity_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_mode: Option<WorkshopViewMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_variants: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_site_args: Option<BTreeMap<String, serde_json::Value>>,
}

impl EditingScope {
    fn is_component(&self) -> bool {
        self.kind == Some(EditingScopeKind::Component)
    }

    fn return_target_id(&self) -> Option<String> {
        self.return_entity_id
            .clone()
            .or_else(|| self.live_instance_entity_id.clone())
    }
}

/// Pre-marquee selection snapshot owned by `SelectionState` for live additive shrink
/// and document-aware Escape/blur cancellation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarqueeOriginSnapshot {
    pub entity_ids: Vec<String>,
    pub selected_ref: Option<NodeRef>,
}

/// Canonical selection state mirroring `libs/studio/src/domains/selection/state.ts`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionState {
    pub entity_id: Option<String>,
    #[serde(default)]
    pub entity_ids: Vec<String>,
    pub selected_ref: Option<NodeRef>,
    pub marquee_origin: Option<MarqueeOriginSnapshot>,
    #[serde(default)]
    pub scope_stack: Vec<EditingScope>,
    pub focused_entity_id: Option<String>,
    pub hovered_entity_id: Option<String>,
    pub pin_id: Option<String>,
    pub draft_pin: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarqueeResolvedHit {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#ref: Option<NodeRef>,
}

/// Contextual document facts supplied by the host without pulling Paperclip's AST into this crate.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionContext {
    /// Maps runtime/source alias IDs -> canonical `virtId` for the active document/scene.
    #[serde(default)]
    pub canonical_aliases: BTreeMap<String, String>,
    /// When the top scope is a Component Workshop and a `pcTree` exists, the set of IDs
    /// belonging to that component subtree. `None` means no `pcTree` filter (treat as inside).
    #[serde(default)]
    pub component_scope_members: Option<Vec<String>>,
    /// Optional authoritative set of currently live/valid entity IDs in the document.
    /// Used on marquee cancellation to prevent resurrecting concurrently deleted entities.
    #[serde(default)]
    pub valid_entity_ids: Option<Vec<String>>,
    /// Fallback `NodeRef` lookup for single-item batch selections when `resolvedHits` lacks a ref.
    #[serde(default)]
    pub fallback_node_refs: BTreeMap<String, NodeRef>,
    /// Call-site args from the currently inspected mount node (snapshotted on `ScopePushed`).
    #[serde(default)]
    pub inspected_mount_args: Option<BTreeMap<String, serde_json::Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SelectionEvent {
    ResetAll,
    ResetActivePath,
    EntityHovered {
        #[serde(rename = "entityId")]
        entity_id: Option<String>,
    },
    EntitySelected {
        #[serde(rename = "entityId")]
        entity_id: Option<String>,
        #[serde(default, rename = "ref")]
        node_ref: Option<NodeRef>,
        #[serde(default)]
        mode: SelectionMode,
    },
    MarqueeStarted {
        additive: bool,
        hits: Vec<MarqueeResolvedHit>,
    },
    MarqueeUpdated {
        additive: bool,
        hits: Vec<MarqueeResolvedHit>,
    },
    MarqueeCommitted {
        additive: bool,
        hits: Vec<MarqueeResolvedHit>,
    },
    MarqueeCancelled,
    BatchSelected {
        additive: bool,
        hits: Vec<MarqueeResolvedHit>,
    },
    EntitySelectionRemoved {
        #[serde(rename = "entityId")]
        entity_id: String,
    },
    EntityDeleted {
        #[serde(rename = "entityId")]
        entity_id: String,
    },
    CanvasSelected,
    ScopePushed {
        scope: EditingScope,
    },
    ScopePopped,
    ScopeReset {
        #[serde(default)]
        root: Option<EditingScope>,
    },
    ScopeRemapped {
        #[serde(rename = "idRemap")]
        id_remap: BTreeMap<String, String>,
        #[serde(default, rename = "validVirtIds")]
        valid_virt_ids: Option<Vec<String>>,
    },
    ComponentScopeEntered {
        #[serde(default)]
        root: Option<EditingScope>,
        scope: EditingScope,
    },
    ComponentScopeViewModeChanged {
        #[serde(rename = "viewMode")]
        view_mode: WorkshopViewMode,
    },
    ComponentVariantToggled {
        name: String,
        #[serde(default, rename = "exclusiveGroupStates")]
        exclusive_group_states: Option<Vec<String>>,
        #[serde(default)]
        stack: bool,
    },
    ComponentVariantsReset,
    EntityFocusToggled {
        #[serde(rename = "entityId")]
        entity_id: String,
        #[serde(default, rename = "preserveSelection")]
        preserve_selection: bool,
    },
    EntityFocusExited,
    EntityIsolateStarted,
    EntityIsolateEnded,
    DraftPinDismissed,
    UnwindOneLayer,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionTransitionResult {
    pub state: SelectionState,
    pub changed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unwind_action: Option<SelectionUnwindAction>,
}

fn current_ids(sel: &SelectionState) -> Vec<String> {
    if !sel.entity_ids.is_empty() {
        sel.entity_ids.clone()
    } else if let Some(ref id) = sel.entity_id {
        vec![id.clone()]
    } else {
        Vec::new()
    }
}

fn set_single(sel: &mut SelectionState, id: Option<String>, node_ref: Option<NodeRef>) {
    match id {
        Some(id_val) => {
            sel.entity_id = Some(id_val.clone());
            sel.entity_ids = vec![id_val];
            sel.selected_ref = node_ref;
        }
        None => {
            sel.entity_id = None;
            sel.entity_ids.clear();
            sel.selected_ref = None;
        }
    }
}

fn is_target_inside_component_scope(
    scope: &EditingScope,
    target_id: &str,
    ctx: &SelectionContext,
) -> bool {
    if scope.component_virt_id.as_deref() == Some(target_id)
        || scope.component_source_id.as_deref() == Some(target_id)
        || scope.instance_virt_id.as_deref() == Some(target_id)
        || scope.live_instance_entity_id.as_deref() == Some(target_id)
    {
        return true;
    }
    match &ctx.component_scope_members {
        None => true,
        Some(members) => {
            if members.iter().any(|m| m == target_id) {
                return true;
            }
            if let Some(canon) = ctx.canonical_aliases.get(target_id) {
                return members.iter().any(|m| m == canon);
            }
            false
        }
    }
}

fn toggle_selection_id(
    sel: &mut SelectionState,
    next_id: Option<String>,
    next_ref: Option<NodeRef>,
    ctx: &SelectionContext,
) {
    let Some(target_id) = next_id else {
        return;
    };
    let mut ids = current_ids(sel);
    if let Some(existing_idx) = canonical_match_index(&ids, &target_id, &ctx.canonical_aliases) {
        ids.remove(existing_idx);
        sel.entity_id = ids.first().cloned();
        if existing_idx == 0 || ids.is_empty() {
            sel.selected_ref = None;
        }
        sel.entity_ids = ids;
    } else {
        ids.push(target_id);
        sel.entity_id = ids.first().cloned();
        if ids.len() == 1 {
            sel.selected_ref = next_ref;
        }
        sel.entity_ids = ids;
    }
}

fn apply_batch_selection(
    sel: &mut SelectionState,
    hits: &[MarqueeResolvedHit],
    additive: bool,
    base_ids: Option<&[String]>,
    ctx: &SelectionContext,
) -> bool {
    let mut merged: Vec<String> = if additive {
        match base_ids {
            Some(ids) => ids.to_vec(),
            None => current_ids(sel),
        }
    } else {
        Vec::new()
    };

    let mut resolved_refs: BTreeMap<&str, &NodeRef> = BTreeMap::new();
    for hit in hits {
        if hit.id.is_empty() {
            continue;
        }
        if let Some(ref r) = hit.r#ref {
            resolved_refs.insert(&hit.id, r);
        }
        if canonical_match_index(&merged, &hit.id, &ctx.canonical_aliases).is_none() {
            merged.push(hit.id.clone());
        }
    }

    let next_ref = if merged.len() == 1 {
        let single_id = merged[0].as_str();
        resolved_refs
            .get(single_id)
            .map(|r| (*r).clone())
            .or_else(|| ctx.fallback_node_refs.get(single_id).cloned())
    } else {
        None
    };

    let next_entity_id = merged.first().cloned();
    let unchanged = sel.entity_ids == merged
        && sel.entity_id == next_entity_id
        && sel.selected_ref.as_ref().map(|r| r.runtime_id.as_str())
            == next_ref.as_ref().map(|r| r.runtime_id.as_str())
        && sel.pin_id.is_none()
        && sel.draft_pin.is_none();
    if unchanged {
        return false;
    }

    let should_pop_workshop = sel
        .scope_stack
        .last()
        .map(|top| {
            top.is_component()
                && !additive
                && !merged.is_empty()
                && merged
                    .iter()
                    .all(|id| !is_target_inside_component_scope(top, id, ctx))
        })
        .unwrap_or(false);
    if should_pop_workshop {
        sel.scope_stack.pop();
        sel.focused_entity_id = None;
    }

    sel.entity_ids = merged;
    sel.entity_id = next_entity_id;
    sel.selected_ref = next_ref;
    sel.pin_id = None;
    sel.draft_pin = None;
    true
}

fn unwind_one_scope_layer(sel: &mut SelectionState) -> SelectionUnwindAction {
    let top = sel.scope_stack.last();
    let ctx = EscapeContext {
        has_draft_pin: sel.draft_pin.is_some(),
        has_pin_selected: sel.pin_id.is_some(),
        top_scope_is_component: top.map(|s| s.is_component()).unwrap_or(false),
        top_scope_is_isolated: top
            .map(|s| s.view_mode == Some(WorkshopViewMode::Isolated))
            .unwrap_or(false),
        has_focused_entity: sel.focused_entity_id.is_some(),
        selection_count: if !sel.entity_ids.is_empty() {
            sel.entity_ids.len()
        } else if sel.entity_id.is_some() {
            1
        } else {
            0
        },
        top_component_virt_id_matches_selection: match (top, sel.entity_id.as_deref()) {
            (Some(t), Some(eid)) => t.component_virt_id.as_deref() == Some(eid),
            _ => false,
        },
        scope_stack_len: sel.scope_stack.len(),
        ..EscapeContext::default()
    };

    let action = decide_selection_unwind(&ctx);
    match action {
        SelectionUnwindAction::ClearDraftPin => {
            sel.draft_pin = None;
        }
        SelectionUnwindAction::ClearPinSelection => {
            sel.pin_id = None;
        }
        SelectionUnwindAction::ExitComponentIsolation => {
            if let Some(top_mut) = sel.scope_stack.last_mut() {
                top_mut.view_mode = Some(WorkshopViewMode::Context);
            }
            sel.focused_entity_id = None;
        }
        SelectionUnwindAction::ClearFocusedEntity => {
            sel.focused_entity_id = None;
        }
        SelectionUnwindAction::ClearMultiSelection | SelectionUnwindAction::ClearSingleSelection => {
            set_single(sel, None, None);
        }
        SelectionUnwindAction::SelectWorkshopComponentRoot => {
            let root_id = sel
                .scope_stack
                .last()
                .and_then(|t| t.component_virt_id.clone());
            set_single(sel, root_id, None);
        }
        SelectionUnwindAction::PopComponentScope => {
            let popped = sel.scope_stack.pop();
            let ret = popped.as_ref().and_then(EditingScope::return_target_id);
            set_single(sel, ret, None);
        }
        SelectionUnwindAction::PopMountScope => {
            let popped = sel.scope_stack.pop();
            let ret = popped.and_then(|p| p.instance_virt_id);
            set_single(sel, ret, None);
        }
        SelectionUnwindAction::None => {}
    }
    action
}

/// Pure, synchronous, deterministic selection state transition.
pub fn transition_selection(
    current: &SelectionState,
    event: SelectionEvent,
    ctx: &SelectionContext,
) -> SelectionTransitionResult {
    let mut sel = current.clone();
    let mut unwind_action = None;

    match event {
        SelectionEvent::ResetAll => {
            set_single(&mut sel, None, None);
            sel.marquee_origin = None;
            sel.scope_stack.clear();
            sel.focused_entity_id = None;
            sel.hovered_entity_id = None;
            sel.pin_id = None;
            sel.draft_pin = None;
        }
        SelectionEvent::ResetActivePath => {
            sel.scope_stack.clear();
            sel.marquee_origin = None;
            set_single(&mut sel, None, None);
            sel.focused_entity_id = None;
        }
        SelectionEvent::EntityHovered { entity_id } => {
            sel.hovered_entity_id = entity_id;
        }
        SelectionEvent::EntitySelected {
            entity_id,
            node_ref,
            mode,
        } => {
            let resolved_id = entity_id.or_else(|| {
                node_ref
                    .as_ref()
                    .map(|r| r.primary_id().to_string())
            });
            let top_is_comp_outside = sel.scope_stack.last().map(|top| {
                if !top.is_component() {
                    return false;
                }
                match resolved_id.as_deref() {
                    Some(id) => !is_target_inside_component_scope(top, id, ctx),
                    None => true,
                }
            });

            match mode {
                SelectionMode::Toggle => {
                    if let Some(target_id) = resolved_id {
                        if top_is_comp_outside == Some(true) {
                            sel.scope_stack.pop();
                            sel.focused_entity_id = None;
                            set_single(&mut sel, Some(target_id), node_ref);
                        } else {
                            toggle_selection_id(&mut sel, Some(target_id), node_ref, ctx);
                        }
                    } else {
                        // Shift-click on empty background preserves multi-selection cleanly!
                        return SelectionTransitionResult {
                            state: current.clone(),
                            changed: false,
                            unwind_action: None,
                        };
                    }
                }
                SelectionMode::Replace => {
                    if top_is_comp_outside == Some(true) {
                        sel.scope_stack.pop();
                        sel.focused_entity_id = None;
                    }
                    set_single(&mut sel, resolved_id, node_ref);
                }
            }

            if sel.focused_entity_id.is_some() && sel.focused_entity_id != sel.entity_id {
                let top_isolated = sel
                    .scope_stack
                    .last()
                    .map(|t| t.is_component() && t.view_mode == Some(WorkshopViewMode::Isolated))
                    .unwrap_or(false);
                if !top_isolated {
                    sel.focused_entity_id = None;
                }
            }
            sel.pin_id = None;
            sel.draft_pin = None;
        }
        SelectionEvent::MarqueeStarted { additive, hits } => {
            let base_ids = current_ids(&sel);
            sel.marquee_origin = Some(MarqueeOriginSnapshot {
                entity_ids: base_ids.clone(),
                selected_ref: sel.selected_ref.clone(),
            });
            apply_batch_selection(&mut sel, &hits, additive, Some(&base_ids), ctx);
        }
        SelectionEvent::MarqueeUpdated { additive, hits } => {
            let base_ids = sel
                .marquee_origin
                .as_ref()
                .map(|o| o.entity_ids.clone())
                .unwrap_or_default();
            apply_batch_selection(&mut sel, &hits, additive, Some(&base_ids), ctx);
        }
        SelectionEvent::MarqueeCommitted { additive, hits } => {
            let base_ids = sel
                .marquee_origin
                .as_ref()
                .map(|o| o.entity_ids.clone())
                .unwrap_or_default();
            sel.marquee_origin = None;
            apply_batch_selection(&mut sel, &hits, additive, Some(&base_ids), ctx);
        }
        SelectionEvent::MarqueeCancelled => {
            if let Some(origin) = sel.marquee_origin.take() {
                // Reconcile restored origin against latest valid document so concurrently
                // deleted entities are NEVER resurrected!
                let valid_set: Option<BTreeSet<&str>> = ctx
                    .valid_entity_ids
                    .as_ref()
                    .map(|ids| ids.iter().map(String::as_str).collect());

                let restored_ids: Vec<String> = match valid_set {
                    Some(ref valid) => origin
                        .entity_ids
                        .into_iter()
                        .filter(|id| valid.contains(id.as_str()))
                        .collect(),
                    None => origin.entity_ids,
                };

                let restored_ref = if restored_ids.len() == 1 {
                    origin.selected_ref.filter(|r| {
                        let pid = r.primary_id();
                        pid == restored_ids[0] || r.runtime_id == restored_ids[0]
                    })
                } else {
                    None
                };

                sel.entity_id = restored_ids.first().cloned();
                sel.entity_ids = restored_ids;
                sel.selected_ref = restored_ref;
                sel.pin_id = None;
                sel.draft_pin = None;
            }
        }
        SelectionEvent::BatchSelected { additive, hits } => {
            sel.marquee_origin = None;
            if !hits.is_empty() {
                apply_batch_selection(&mut sel, &hits, additive, None, ctx);
            }
        }
        SelectionEvent::EntitySelectionRemoved { entity_id } => {
            let mut ids = current_ids(&sel);
            if let Some(idx) = canonical_match_index(&ids, &entity_id, &ctx.canonical_aliases) {
                ids.remove(idx);
                sel.entity_id = ids.first().cloned();
                if idx == 0 || ids.is_empty() {
                    sel.selected_ref = None;
                }
                sel.entity_ids = ids;
            }
        }
        SelectionEvent::EntityDeleted { entity_id } => {
            let mut ids = current_ids(&sel);
            if let Some(idx) = canonical_match_index(&ids, &entity_id, &ctx.canonical_aliases) {
                ids.remove(idx);
                sel.entity_id = ids.first().cloned();
                if idx == 0 || ids.is_empty() {
                    sel.selected_ref = None;
                }
                sel.entity_ids = ids;
            } else if sel.entity_id.as_deref() == Some(entity_id.as_str()) {
                set_single(&mut sel, None, None);
            }

            // Document-aware marqueeOrigin pruning: a deleted entity must also be pruned
            // from any active marquee origin so cancelling the marquee never resurrects it!
            if let Some(ref mut origin) = sel.marquee_origin {
                if let Some(idx) =
                    canonical_match_index(&origin.entity_ids, &entity_id, &ctx.canonical_aliases)
                {
                    origin.entity_ids.remove(idx);
                    if idx == 0 || origin.entity_ids.is_empty() {
                        origin.selected_ref = None;
                    }
                }
            }

            if sel.focused_entity_id.as_deref() == Some(entity_id.as_str()) {
                sel.focused_entity_id = None;
            }
            if sel.hovered_entity_id.as_deref() == Some(entity_id.as_str()) {
                sel.hovered_entity_id = None;
            }
            if let Some(scope_idx) = sel
                .scope_stack
                .iter()
                .position(|s| s.instance_virt_id.as_deref() == Some(entity_id.as_str()))
            {
                if scope_idx > 0 {
                    sel.scope_stack.truncate(scope_idx);
                }
            }
        }
        SelectionEvent::CanvasSelected => {
            while sel
                .scope_stack
                .last()
                .map(EditingScope::is_component)
                .unwrap_or(false)
            {
                sel.scope_stack.pop();
            }
            set_single(&mut sel, None, None);
            sel.focused_entity_id = None;
            sel.pin_id = None;
            sel.draft_pin = None;
        }
        SelectionEvent::ScopePushed { scope } => {
            let same_top = sel.scope_stack.last().map(|top| {
                top.instance_virt_id == scope.instance_virt_id
                    && top.source_file == scope.source_file
            });
            if same_top != Some(true) {
                let mut next_scope = scope;
                if next_scope.kind.is_none() {
                    next_scope.kind = Some(if next_scope.artifact_key.is_some() {
                        EditingScopeKind::Mount
                    } else {
                        EditingScopeKind::Document
                    });
                }
                if next_scope.kind == Some(EditingScopeKind::Mount)
                    && next_scope.call_site_args.is_none()
                {
                    if let Some(ref args) = ctx.inspected_mount_args {
                        if !args.is_empty() {
                            next_scope.call_site_args = Some(args.clone());
                        }
                    }
                }
                sel.scope_stack.push(next_scope);
            }
            set_single(&mut sel, None, None);
            sel.focused_entity_id = None;
            sel.pin_id = None;
            sel.draft_pin = None;
        }
        SelectionEvent::ScopePopped => {
            if sel.scope_stack.len() > 1 {
                let popped = sel.scope_stack.pop();
                let next_id = popped.as_ref().and_then(|p| {
                    if p.is_component() {
                        p.return_target_id()
                    } else {
                        p.instance_virt_id.clone()
                    }
                });
                set_single(&mut sel, next_id, None);
                sel.focused_entity_id = None;
            } else if sel.scope_stack.len() == 1 && sel.scope_stack[0].is_component() {
                let popped = sel.scope_stack.pop();
                let next_id = popped.as_ref().and_then(EditingScope::return_target_id);
                set_single(&mut sel, next_id, None);
                sel.focused_entity_id = None;
            }
        }
        SelectionEvent::ScopeReset { root } => {
            sel.scope_stack = match root {
                Some(mut r) => {
                    r.kind = Some(EditingScopeKind::Document);
                    vec![r]
                }
                None => Vec::new(),
            };
        }
        SelectionEvent::ScopeRemapped {
            id_remap,
            valid_virt_ids,
        } => {
            let valid_set: Option<BTreeSet<&str>> = valid_virt_ids
                .as_ref()
                .map(|ids| ids.iter().map(String::as_str).collect());

            for i in 0..sel.scope_stack.len() {
                let sc = &mut sel.scope_stack[i];
                if let Some(ref cv) = sc.component_virt_id {
                    if let Some(mapped) = id_remap.get(cv) {
                        sc.component_virt_id = Some(mapped.clone());
                    }
                }
                if let Some(ref iv) = sc.instance_virt_id {
                    if let Some(mapped) = id_remap.get(iv) {
                        sc.instance_virt_id = Some(mapped.clone());
                    }
                }
                if let (Some(ref valid), Some(ref iv)) = (&valid_set, &sc.instance_virt_id) {
                    let iv_ok = valid.contains(iv.as_str());
                    let cv_ok = sc
                        .component_virt_id
                        .as_deref()
                        .map(|c| valid.contains(c))
                        .unwrap_or(false);
                    if !iv_ok && !cv_ok {
                        sel.scope_stack.truncate(i);
                        set_single(&mut sel, None, None);
                        sel.focused_entity_id = None;
                        break;
                    }
                }
            }

            let prev_ids = current_ids(&sel);
            if !prev_ids.is_empty() {
                let mut next_ids: Vec<String> = Vec::new();
                for raw_id in &prev_ids {
                    let mapped = remap_scoped_id(raw_id, &id_remap).unwrap_or_else(|| raw_id.clone());
                    if let Some(ref valid) = valid_set {
                        if !valid.contains(mapped.as_str()) {
                            continue;
                        }
                    }
                    if !next_ids.contains(&mapped) {
                        next_ids.push(mapped);
                    }
                }
                sel.entity_id = next_ids.first().cloned();
                sel.entity_ids = next_ids;
                if sel.entity_id.is_none() {
                    sel.selected_ref = None;
                }
            }

            if let Some(ref focused) = sel.focused_entity_id {
                if let Some(mapped) = remap_scoped_id(focused, &id_remap) {
                    sel.focused_entity_id = Some(mapped);
                }
            }

            if let Some(ref cur_ref) = sel.selected_ref {
                sel.selected_ref = Some(remap_node_ref(cur_ref, &id_remap));
            }

            // Remap & prune marqueeOrigin identically so active marquee cancellation stays valid!
            if let Some(ref mut origin) = sel.marquee_origin {
                let mut next_origin_ids: Vec<String> = Vec::new();
                for raw_id in &origin.entity_ids {
                    let mapped = remap_scoped_id(raw_id, &id_remap).unwrap_or_else(|| raw_id.clone());
                    if let Some(ref valid) = valid_set {
                        if !valid.contains(mapped.as_str()) {
                            continue;
                        }
                    }
                    if !next_origin_ids.contains(&mapped) {
                        next_origin_ids.push(mapped);
                    }
                }
                origin.entity_ids = next_origin_ids;
                if origin.entity_ids.len() == 1 {
                    if let Some(ref oref) = origin.selected_ref {
                        origin.selected_ref = Some(remap_node_ref(oref, &id_remap));
                    }
                } else {
                    origin.selected_ref = None;
                }
            }
        }
        SelectionEvent::ComponentScopeEntered { root, scope } => {
            if sel.scope_stack.is_empty() {
                if let Some(mut r) = root {
                    r.kind = Some(EditingScopeKind::Document);
                    sel.scope_stack.push(r);
                }
            }
            let mut next_scope = scope;
            next_scope.kind = Some(EditingScopeKind::Component);
            if next_scope.view_mode.is_none() {
                next_scope.view_mode = Some(WorkshopViewMode::Context);
            }
            if next_scope.active_variants.is_none() {
                next_scope.active_variants = Some(Vec::new());
            }
            let selected_id = next_scope
                .component_virt_id
                .clone()
                .or_else(|| next_scope.instance_virt_id.clone());

            if sel
                .scope_stack
                .last()
                .map(EditingScope::is_component)
                .unwrap_or(false)
            {
                if let Some(last) = sel.scope_stack.last_mut() {
                    *last = next_scope;
                }
            } else {
                sel.scope_stack.push(next_scope);
            }
            set_single(&mut sel, selected_id, None);
            sel.focused_entity_id = None;
            sel.pin_id = None;
            sel.draft_pin = None;
        }
        SelectionEvent::ComponentScopeViewModeChanged { view_mode } => {
            if let Some(top) = sel.scope_stack.last_mut() {
                if top.is_component() {
                    top.view_mode = Some(view_mode);
                    let live = top.live_instance_entity_id.clone();
                    if view_mode == WorkshopViewMode::Isolated {
                        sel.focused_entity_id = live;
                    } else {
                        sel.focused_entity_id = None;
                    }
                }
            }
        }
        SelectionEvent::ComponentVariantToggled {
            name,
            exclusive_group_states,
            stack,
        } => {
            let trimmed = name.trim().to_string();
            if !trimmed.is_empty() {
                if let Some(top) = sel.scope_stack.last_mut() {
                    if top.is_component() {
                        let mut cur = top.active_variants.clone().unwrap_or_default();
                        if let Some(ref group) = exclusive_group_states {
                            if !group.is_empty() {
                                let group_set: BTreeSet<&str> =
                                    group.iter().map(String::as_str).collect();
                                let was_active = cur.iter().any(|v| v == &trimmed);
                                let mut filtered: Vec<String> = cur
                                    .into_iter()
                                    .filter(|v| !group_set.contains(v.as_str()))
                                    .collect();
                                if !was_active || group[0] != trimmed {
                                    filtered.push(trimmed);
                                }
                                top.active_variants = Some(filtered);
                            }
                        } else if stack {
                            if let Some(idx) = cur.iter().position(|v| v == &trimmed) {
                                cur.remove(idx);
                            } else {
                                cur.push(trimmed);
                            }
                            top.active_variants = Some(cur);
                        } else if cur.len() == 1 && cur[0] == trimmed {
                            top.active_variants = Some(Vec::new());
                        } else {
                            top.active_variants = Some(vec![trimmed]);
                        }
                    }
                }
            }
        }
        SelectionEvent::ComponentVariantsReset => {
            if let Some(top) = sel.scope_stack.last_mut() {
                if top.is_component() {
                    top.active_variants = Some(Vec::new());
                }
            }
        }
        SelectionEvent::EntityFocusToggled {
            entity_id,
            preserve_selection,
        } => {
            let next = if sel.focused_entity_id.as_deref() == Some(entity_id.as_str()) {
                None
            } else {
                Some(entity_id)
            };
            sel.focused_entity_id = next.clone();
            if let Some(ref id) = next {
                if !preserve_selection {
                    set_single(&mut sel, Some(id.clone()), None);
                }
            }
            sel.pin_id = None;
            sel.draft_pin = None;
        }
        SelectionEvent::EntityFocusExited => {
            sel.focused_entity_id = None;
        }
        SelectionEvent::EntityIsolateStarted => {
            if let Some(ref eid) = sel.entity_id {
                sel.focused_entity_id = Some(eid.clone());
            }
        }
        SelectionEvent::EntityIsolateEnded => {
            sel.focused_entity_id = None;
        }
        SelectionEvent::DraftPinDismissed => {
            sel.draft_pin = None;
        }
        SelectionEvent::UnwindOneLayer => {
            unwind_action = Some(unwind_one_scope_layer(&mut sel));
        }
    }

    let changed = sel != *current;
    SelectionTransitionResult {
        state: sel,
        changed,
        unwind_action,
    }
}
