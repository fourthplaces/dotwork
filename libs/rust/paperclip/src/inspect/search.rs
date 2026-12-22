use std::collections::{BTreeMap, BTreeSet};

use crate::ast::*;
use crate::eval::{
    apply_derived_variants_from_bindings, build_prop_bindings, substitute_expr, PropBinding,
};
use crate::expand::{
    collect_declared_slots, make_virt_id, partition_instance_slots, resolve_instance_component,
    CycleStack, SlotFillWarning, SlotState,
};
use crate::overrides::{forward_scoped_overrides, ScopedOverride};
use crate::provenance::{OriginCause, PropHop};
use crate::semantic::PcGraph;
use crate::tree::PcLayerKind;

#[allow(unused_imports)]
use super::{
    apply_element_mode_variants, eval_node::*, extract_element_modes, inheritance::*,
    materialize::*, styles::*, InspectedNode, InspectedSlotInfo, ScopeCtx,
};

/// Zero-allocation check matching `make_virt_id(source_id, instance_stack) == target`.
pub(super) fn virt_id_matches(source_id: &str, instance_stack: &[String], target: &str) -> bool {
    let mut rest = target;
    for seg in instance_stack {
        let Some(after) = rest.strip_prefix(seg.as_str()) else {
            return false;
        };
        let Some(after_dot) = after.strip_prefix('.') else {
            return false;
        };
        rest = after_dot;
    }
    rest == source_id
}

/// Zero-allocation check matching whether `target` lies strictly inside an instance's shadow
/// namespace (`"{make_virt_id(inst_id, instance_stack)}."`).
pub(super) fn virt_id_has_inst_prefix(inst_id: &str, instance_stack: &[String], target: &str) -> bool {
    let mut rest = target;
    for seg in instance_stack {
        let Some(after) = rest.strip_prefix(seg.as_str()) else {
            return false;
        };
        let Some(after_dot) = after.strip_prefix('.') else {
            return false;
        };
        rest = after_dot;
    }
    rest.strip_prefix(inst_id)
        .is_some_and(|after| after.starts_with('.'))
}

/// Pure structural pre-check (zero style evaluation, zero provenance/inheritance cloning)
/// answering whether `target_virt_id` can exist anywhere under `el`.
pub(super) fn structural_element_contains(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    instance_stack: &[String],
    target_virt_id: &str,
    cycles: &mut CycleStack,
) -> bool {
    if virt_id_matches(&el.id, instance_stack, target_virt_id) {
        return true;
    }
    if let Some((target_file, target_comp)) = resolve_instance_component(graph, file, el) {
        if virt_id_has_inst_prefix(&el.id, instance_stack, target_virt_id) {
            let mut inner_stack = Vec::with_capacity(instance_stack.len() + 1);
            inner_stack.extend(instance_stack.iter().cloned());
            inner_stack.push(el.id.clone());
            let declared = collect_declared_slots(target_comp);
            for d in &declared {
                if virt_id_matches(d.id, &inner_stack, target_virt_id) {
                    return true;
                }
            }
            if let Some(ref def_root) = target_comp.render {
                if cycles.enter(&target_file, &target_comp.name) {
                    let hit = def_root.children.iter().any(|ch| {
                        structural_child_contains(
                            graph,
                            &target_file,
                            ch,
                            &inner_stack,
                            target_virt_id,
                            cycles,
                        )
                    });
                    cycles.exit();
                    if hit {
                        return true;
                    }
                }
            }
        }
        // Caller-supplied slot fills and unmatched inserts live in the caller's `instance_stack`.
        return el.children.iter().any(|ch| {
            structural_child_contains(graph, file, ch, instance_stack, target_virt_id, cycles)
        });
    }
    el.children.iter().any(|ch| {
        structural_child_contains(graph, file, ch, instance_stack, target_virt_id, cycles)
    })
}

pub(super) fn structural_child_contains(
    graph: &PcGraph,
    file: &str,
    child: &ChildNode,
    instance_stack: &[String],
    target_virt_id: &str,
    cycles: &mut CycleStack,
) -> bool {
    match child {
        ChildNode::Element(ce) => {
            structural_element_contains(graph, file, ce, instance_stack, target_virt_id, cycles)
        }
        ChildNode::Text { id, .. } => virt_id_matches(id, instance_stack, target_virt_id),
        ChildNode::Slot { id, children, .. } | ChildNode::Insert { id, children, .. } => {
            virt_id_matches(id, instance_stack, target_virt_id)
                || children.iter().any(|sub| {
                    structural_child_contains(
                        graph,
                        file,
                        sub,
                        instance_stack,
                        target_virt_id,
                        cycles,
                    )
                })
        }
    }
}

pub(super) fn search_element(
    graph: &PcGraph,
    el: &ElementNode,
    ctx: &ScopeCtx<'_>,
    target_virt_id: &str,
    cycles: &mut CycleStack,
) -> Option<InspectedNode> {
    // Fast O(1)-prefix-pruned structural guard: skip non-matching subtrees without running any
    // style provenance, prop binding, or ancestor inheritance work.
    if !structural_element_contains(
        graph,
        ctx.file,
        el,
        &ctx.instance_stack,
        target_virt_id,
        cycles,
    ) {
        return None;
    }
    let el_virt = make_virt_id(&el.id, &ctx.instance_stack);

    // Propagate typed `mode: t.block` / `mode: [t.dark, t.block]` into active variants for this
    // element and its entire subtree so Studio Inspector displays live remapped token values!
    let mut mode_ctx_owned: Option<ScopeCtx<'_>> = None;
    if el.args.iter().any(|(k, _)| k == "mode") {
        let mut next = ctx.clone();
        apply_element_mode_variants(graph, ctx.file, el, &mut next.active_variants);
        for m in extract_element_modes(el) {
            next.enclosing_modes.push((m, el_virt.clone()));
        }
        mode_ctx_owned = Some(next);
    }
    let ctx = mode_ctx_owned.as_ref().unwrap_or(ctx);

    let resolved_comp = resolve_instance_component(graph, ctx.file, el);
    let is_scene = resolved_comp.is_none() && el.namespace.is_none() && {
        let target = graph
            .documents
            .get(ctx.file)
            .map(|d| d.effective_target())
            .unwrap_or("html");
        match ctx.registry.and_then(|reg| reg.get(target)) {
            Some(schema) => schema
                .elements
                .iter()
                .any(|s| s.tag == el.tag && s.role == crate::schema::ElementRole::Scene),
            None => el.tag.eq_ignore_ascii_case("scene"),
        }
    };
    let kind = if resolved_comp.is_some() {
        PcLayerKind::Instance
    } else if is_scene {
        PcLayerKind::Scene
    } else {
        PcLayerKind::Element
    };

    // 1. Direct match on this element or component instance
    if el_virt == target_virt_id {
        if let Some((ref target_file, target_comp)) = resolved_comp {
            return Some(eval_instance_node(
                graph,
                el,
                ctx,
                target_file,
                target_comp,
                el_virt,
            ));
        }
        return Some(eval_single_element(graph, el, ctx, kind));
    }

    // 2. If this element is a component instance, search its exposed slots, caller fills,
    //    fallback previews, AND shadow descendants using canonical `paperclip::expand` rules!
    if let Some((target_file, target_comp)) = resolved_comp {
        let partition = partition_instance_slots(el, target_comp, &ctx.instance_stack);
        let mut inst_cur_path = ctx.name_path.clone();
        if let Some(ref n) = el.name {
            inst_cur_path.push(n.clone());
        }
        let (direct_overrides, inner_overrides) = forward_scoped_overrides(
            &ctx.overrides,
            &inst_cur_path,
            &el.overrides,
            ctx.file,
            ctx.enclosing_component.as_deref(),
            &el_virt,
            &el.id,
            ctx.caller_depth,
            &ctx.active_variants,
        );
        let def_root_path: Vec<String> = target_comp
            .render
            .as_ref()
            .and_then(|r| r.name.clone())
            .into_iter()
            .collect();
        let mut all_root_direct_overrides = direct_overrides.clone();
        if !def_root_path.is_empty() {
            for ov in &inner_overrides {
                if crate::eval::override_path_matches(&ov.remaining_path, &def_root_path) {
                    all_root_direct_overrides.push(ov.clone());
                }
            }
        }
        let (inst_bindings, inst_variants, inst_variant_causes, inst_prop_hops) =
            build_instance_scope(
                graph,
                ctx,
                el,
                &el_virt,
                &target_file,
                target_comp,
                &all_root_direct_overrides,
            );

        // Build ancestor inheritance state passing THROUGH this component instance's root
        // (combining defining component root styles + instance styles + direct overrides,
        // without running expensive diagnostics/mode collection on intermediate ancestors!).
        let mut inner_ctx = ScopeCtx {
            file: &target_file,
            registry: ctx.registry,
            style_models: ctx.style_models,
            precomputed_diagnostics: ctx.precomputed_diagnostics,
            environment: ctx.environment.clone(),
            enclosing_component: Some(target_comp.name.clone()),
            instance_stack: partition.inner_instance_stack.clone(),
            active_variants: inst_variants.clone(),
            bindings: inst_bindings.clone(),
            overrides: inner_overrides.clone(),
            caller_depth: ctx.caller_depth + 1,
            variant_causes: inst_variant_causes.clone(),
            prop_hops: inst_prop_hops.clone(),
            inherited_env: ctx.inherited_env.clone(),
            ancestor_all_styles: ctx.ancestor_all_styles.clone(),
            inherited_vars: ctx.inherited_vars.clone(),
            parent_resolved_props: ctx.parent_resolved_props.clone(),
            enclosing_modes: ctx.enclosing_modes.clone(),
            name_path: Vec::new(),
            is_read_only: true,
            is_fallback_preview: false,
            owner_instance_virt_id: Some(el_virt.clone()),
            owner_instance_source_id: Some(el.id.clone()),
            enclosing_slot_info: None,
        };
        // Propagate defining component root + instance root styles into `inner_ctx` inheritance!
        if let Some(ref def_root) = target_comp.render {
            let has_any_styles = !def_root.styles.is_empty()
                || !el.styles.is_empty()
                || !all_root_direct_overrides.is_empty();
            if has_any_styles {
                let root_stacks = eval_ancestor_instance_stacks(
                    graph,
                    el,
                    ctx,
                    &target_file,
                    target_comp,
                    def_root,
                    &inst_bindings,
                    &inst_variants,
                    &inst_variant_causes,
                    &inst_prop_hops,
                    &inst_cur_path,
                    &def_root_path,
                    &inner_overrides,
                );
                propagate_node_inheritance(
                    graph,
                    &target_file,
                    &el_virt,
                    Some(&def_root.id),
                    &def_root.tag,
                    def_root.name.as_deref(),
                    &root_stacks,
                    &mut inner_ctx,
                );
            }
        }

        // 2a. Check exposed InstanceSlots (`{inst_virt}.{slot_def_id}`), their caller fills, and fallback previews
        for slot in &partition.slots {
            let slot_info = InspectedSlotInfo {
                slot_name: slot.slot_name.to_string(),
                slot_def_id: slot.slot_def_id.to_string(),
                state: slot.state,
                owner_instance_virt_id: el_virt.clone(),
                owner_instance_source_id: el.id.clone(),
                owner_component_name: target_comp.name.clone(),
                explicit_insert_id: slot.explicit_insert_id.map(str::to_string),
                can_override_in_instance: !ctx.is_read_only
                    && matches!(slot.state, SlotState::Fallback | SlotState::Empty),
                can_clear_slot: !ctx.is_read_only
                    && slot.state == SlotState::Filled
                    && slot.explicit_insert_id.is_some(),
            };

            if slot.virt_id == target_virt_id {
                let slot_warnings: Vec<SlotFillWarning> = partition
                    .warnings
                    .iter()
                    .filter(|w| match w {
                        SlotFillWarning::DuplicateInsert { slot_name, .. }
                        | SlotFillWarning::UnknownSlot { slot_name, .. } => {
                            slot_name == slot.slot_name
                        }
                        SlotFillWarning::ShadowedDirectChildren { .. } => {
                            slot.slot_name == "children"
                        }
                    })
                    .cloned()
                    .collect();
                let target_id = graph
                    .documents
                    .get(&target_file)
                    .map(|d| d.effective_target().to_string());

                return Some(InspectedNode {
                    virt_id: slot.virt_id.clone(),
                    source_id: slot.explicit_insert_id.map(str::to_string),
                    source_file: if slot.explicit_insert_id.is_some() {
                        ctx.file.to_string()
                    } else {
                        target_file.clone()
                    },
                    kind: PcLayerKind::Insert,
                    tag: "slot".to_string(),
                    name: Some(slot.slot_name.to_string()),
                    revision: 0,
                    is_read_only: ctx.is_read_only || slot.state != SlotState::Filled,
                    is_fallback_preview: ctx.is_fallback_preview,
                    is_external: false,
                    external_source: None,
                    editable_style_groups: Vec::new(),
                    owner_instance_virt_id: Some(el_virt.clone()),
                    owner_instance_source_id: Some(el.id.clone()),
                    component_ref: Some(target_comp.name.clone()),
                    component_file: Some(target_file.clone()),
                    implements_contract: None,
                    slot_info: Some(slot_info),
                    modes: Vec::new(),
                    available_modes: Vec::new(),
                    args: BTreeMap::new(),
                    styles: BTreeMap::new(),
                    pseudo_styles: BTreeMap::new(),
                    global_styles: BTreeMap::new(),
                    style_extends: Vec::new(),
                    text: None,
                    active_variants: inst_variants.iter().cloned().collect(),
                    resolved_tokens: BTreeMap::new(),
                    warnings: slot_warnings,
                    diagnostics: Vec::new(),
                    target: target_id,
                    environment: Some(inner_ctx.effective_environment()),
                    property_stacks: BTreeMap::new(),
                    pseudo_property_stacks: BTreeMap::new(),
                });
            }

            // Collect ambient slot styles (if the slot declaration inside `target_comp` carries `style {}`)
            let slot_ambient_styles = find_slot_ambient_styles(target_comp, slot.slot_def_id);

            // Search caller-inserted children in CALLER scope (inheriting both caller ancestors
            // AND any ambient styles declared on the target `slot`!)
            if slot.state == SlotState::Filled {
                let mut caller_slot_ctx = ctx.clone();
                if let Some(amb) = slot_ambient_styles {
                    propagate_slot_ambient_inheritance(
                        graph,
                        &target_file,
                        slot.slot_name,
                        &slot.virt_id,
                        amb,
                        &inner_ctx,
                        &mut caller_slot_ctx,
                    );
                }
                for ch in &slot.inserted_children {
                    if let Some(hit) =
                        search_child(graph, ch, &caller_slot_ctx, target_virt_id, cycles)
                    {
                        return Some(hit);
                    }
                }
            }

            // Search rendered fallback preview children in DEFINING COMPONENT scope (`is_fallback_preview = true`)
            if slot.state == SlotState::Fallback && cycles.enter(&target_file, &target_comp.name) {
                let mut fb_ctx = ScopeCtx {
                    is_read_only: true,
                    is_fallback_preview: true,
                    enclosing_slot_info: Some(slot_info),
                    ..inner_ctx.clone()
                };
                if let Some(amb) = slot_ambient_styles {
                    propagate_slot_ambient_inheritance(
                        graph,
                        &target_file,
                        slot.slot_name,
                        &slot.virt_id,
                        amb,
                        &inner_ctx,
                        &mut fb_ctx,
                    );
                }
                for ch in slot.fallback_children {
                    if let Some(hit) = search_child(graph, ch, &fb_ctx, target_virt_id, cycles) {
                        cycles.exit();
                        return Some(hit);
                    }
                }
                cycles.exit();
            }
        }

        // 2b. Check unmatched caller children (e.g. unknown inserts) in caller scope
        for um in &partition.unmatched {
            match um {
                crate::expand::UnmatchedInstanceChild::UnknownInsert { id, name, children } => {
                    let um_virt = make_virt_id(id, &ctx.instance_stack);
                    if um_virt == target_virt_id {
                        let target_id = graph
                            .documents
                            .get(ctx.file)
                            .map(|d| d.effective_target().to_string());
                        return Some(InspectedNode {
                            virt_id: um_virt,
                            source_id: Some((*id).to_string()),
                            source_file: ctx.file.to_string(),
                            kind: PcLayerKind::Insert,
                            tag: "insert".to_string(),
                            name: Some((*name).to_string()),
                            revision: 0,
                            is_read_only: ctx.is_read_only,
                            is_fallback_preview: false,
                            is_external: false,
                            external_source: None,
                            editable_style_groups: Vec::new(),
                            owner_instance_virt_id: Some(el_virt.clone()),
                            owner_instance_source_id: Some(el.id.clone()),
                            component_ref: Some(target_comp.name.clone()),
                            component_file: Some(target_file.clone()),
                            implements_contract: None,
                            slot_info: None,
                            modes: Vec::new(),
                            available_modes: Vec::new(),
                            args: BTreeMap::new(),
                            styles: BTreeMap::new(),
                            pseudo_styles: BTreeMap::new(),
                            global_styles: BTreeMap::new(),
                            style_extends: Vec::new(),
                            text: None,
                            active_variants: ctx.active_variants.iter().cloned().collect(),
                            resolved_tokens: BTreeMap::new(),
                            warnings: partition
                                .warnings
                                .iter()
                                .filter(|w| matches!(w, SlotFillWarning::UnknownSlot { insert_id, .. } if insert_id == id))
                                .cloned()
                                .collect(),
                            diagnostics: Vec::new(),
                            target: target_id,
                            environment: Some(ctx.effective_environment()),
                            property_stacks: BTreeMap::new(),
                            pseudo_property_stacks: BTreeMap::new(),
                        });
                    }
                    for ch in *children {
                        if let Some(hit) = search_child(graph, ch, ctx, target_virt_id, cycles) {
                            return Some(hit);
                        }
                    }
                }
                crate::expand::UnmatchedInstanceChild::OrphanChild(ch) => {
                    if let Some(hit) = search_child(graph, ch, ctx, target_virt_id, cycles) {
                        return Some(hit);
                    }
                }
            }
        }

        // 2c. Drilled-in shadow descendants inside the defining component's render tree
        if let Some(ref def_root) = target_comp.render {
            if cycles.enter(&target_file, &target_comp.name) {
                let mut shadow_root_ctx = inner_ctx;
                if let Some(ref root_name) = def_root.name {
                    shadow_root_ctx.name_path.push(root_name.clone());
                }
                for ch in &def_root.children {
                    if let Some(hit) =
                        search_child(graph, ch, &shadow_root_ctx, target_virt_id, cycles)
                    {
                        cycles.exit();
                        return Some(hit);
                    }
                }
                cycles.exit();
            }
        }
        return None;
    }

    // 3. Regular element (div, span, Scene, Book, etc.): evaluate ONLY its styles (zero diagnostics
    //    or mode scanning!) for ancestor inheritance propagation and search its children.
    let mut child_ctx = ctx.clone();
    if let Some(ref n) = el.name {
        child_ctx.name_path.push(n.clone());
    }
    if !el.children.is_empty() && (!el.styles.is_empty() || !ctx.overrides.is_empty()) {
        let cur_path = child_ctx.name_path.clone();
        let self_stacks = eval_ancestor_element_stacks(graph, el, ctx, &cur_path);
        propagate_node_inheritance(
            graph,
            ctx.file,
            &el_virt,
            Some(&el.id),
            &el.tag,
            el.name.as_deref(),
            &self_stacks,
            &mut child_ctx,
        );
    }
    for ch in &el.children {
        if let Some(hit) = search_child(graph, ch, &child_ctx, target_virt_id, cycles) {
            return Some(hit);
        }
    }
    None
}

pub(super) fn search_child(
    graph: &PcGraph,
    child: &ChildNode,
    ctx: &ScopeCtx<'_>,
    target_virt_id: &str,
    cycles: &mut CycleStack,
) -> Option<InspectedNode> {
    match child {
        ChildNode::Element(ce) => search_element(graph, ce, ctx, target_virt_id, cycles),
        ChildNode::Text {
            id,
            name,
            value,
            styles,
            span,
            ..
        } => {
            let text_virt = make_virt_id(id, &ctx.instance_stack);
            if text_virt == target_virt_id {
                return Some(eval_text_node(
                    graph,
                    id,
                    name,
                    value,
                    styles,
                    span,
                    ctx,
                    text_virt,
                ));
            }
            None
        }
        ChildNode::Slot {
            id,
            name,
            styles: slot_styles,
            children,
            span,
        } => {
            let slot_virt = make_virt_id(id, &ctx.instance_stack);
            if slot_virt == target_virt_id {
                let mut resolved_tokens = BTreeMap::new();
                let mut styles = BTreeMap::new();
                let mut pseudo_styles = BTreeMap::new();
                let mut global_styles = BTreeMap::new();
                let mut property_stacks = BTreeMap::new();
                let mut pseudo_property_stacks = BTreeMap::new();
                let style_model = ctx.resolve_style_model(graph, ctx.file);
                let shorthand_map = style_model
                    .as_deref()
                    .map(|m| m.shorthand_map())
                    .unwrap_or(&[]);
                eval_element_styles(
                    graph,
                    ctx.file,
                    slot_styles,
                    &ctx.active_variants,
                    &ctx.bindings,
                    &mut styles,
                    &mut resolved_tokens,
                );
                eval_style_blocks_into_stacks(
                    graph,
                    ctx.file,
                    slot_styles,
                    &ctx.active_variants,
                    &ctx.bindings,
                    &ctx.variant_causes,
                    &ctx.prop_hops,
                    &ctx.inherited_vars,
                    &ctx.enclosing_modes,
                    &ctx.ancestor_all_styles,
                    shorthand_map,
                    None,
                    false,
                    &mut property_stacks,
                    &mut pseudo_property_stacks,
                    &mut resolved_tokens,
                );
                eval_pseudo_styles(
                    graph,
                    ctx.file,
                    slot_styles,
                    &ctx.active_variants,
                    &ctx.bindings,
                    &mut pseudo_styles,
                    &mut resolved_tokens,
                );
                eval_global_styles(
                    graph,
                    ctx.file,
                    slot_styles,
                    &ctx.active_variants,
                    &ctx.bindings,
                    &mut global_styles,
                    &mut resolved_tokens,
                );
                let style_extends =
                    collect_active_style_extends(slot_styles, &ctx.active_variants);
                let lines = collect_element_lines(span, slot_styles);
                let target_id = graph
                    .documents
                    .get(ctx.file)
                    .map(|d| d.effective_target().to_string());
                return Some(InspectedNode {
                    virt_id: slot_virt,
                    source_id: Some(id.clone()),
                    source_file: ctx.file.to_string(),
                    kind: PcLayerKind::Slot,
                    tag: "slot".to_string(),
                    name: Some(name.clone()),
                    revision: 0,
                    is_read_only: ctx.is_read_only,
                    is_fallback_preview: ctx.is_fallback_preview,
                    is_external: false,
                    external_source: None,
                    editable_style_groups: Vec::new(),
                    owner_instance_virt_id: ctx.owner_instance_virt_id.clone(),
                    owner_instance_source_id: ctx.owner_instance_source_id.clone(),
                    component_ref: None,
                    component_file: None,
                    implements_contract: None,
                    slot_info: ctx.enclosing_slot_info.clone(),
                    modes: Vec::new(),
                    available_modes: Vec::new(),
                    args: BTreeMap::new(),
                    styles,
                    pseudo_styles,
                    global_styles,
                    style_extends,
                    text: None,
                    active_variants: ctx.active_variants.iter().cloned().collect(),
                    resolved_tokens,
                    warnings: Vec::new(),
                    diagnostics: collect_node_diagnostics(
                        graph,
                        ctx.file,
                        &lines,
                        ctx.registry,
                        ctx.precomputed_diagnostics,
                    ),
                    target: target_id,
                    environment: Some(ctx.effective_environment()),
                    property_stacks,
                    pseudo_property_stacks,
                });
            }
            let mut slot_child_ctx = ctx.clone();
            if !slot_styles.is_empty() {
                propagate_slot_ambient_inheritance(
                    graph,
                    ctx.file,
                    name,
                    &slot_virt,
                    slot_styles,
                    ctx,
                    &mut slot_child_ctx,
                );
            }
            for sub in children {
                if let Some(hit) = search_child(graph, sub, &slot_child_ctx, target_virt_id, cycles)
                {
                    return Some(hit);
                }
            }
            None
        }
        ChildNode::Insert {
            id,
            name,
            children,
            span,
            ..
        } => {
            let ins_virt = make_virt_id(id, &ctx.instance_stack);
            if ins_virt == target_virt_id {
                let mut lines = BTreeSet::new();
                if span.line > 0 {
                    lines.insert(span.line);
                }
                let target_id = graph
                    .documents
                    .get(ctx.file)
                    .map(|d| d.effective_target().to_string());
                return Some(InspectedNode {
                    virt_id: ins_virt,
                    source_id: Some(id.clone()),
                    source_file: ctx.file.to_string(),
                    kind: PcLayerKind::Insert,
                    tag: "insert".to_string(),
                    name: Some(name.clone()),
                    revision: 0,
                    is_read_only: ctx.is_read_only,
                    is_fallback_preview: ctx.is_fallback_preview,
                    is_external: false,
                    external_source: None,
                    editable_style_groups: Vec::new(),
                    owner_instance_virt_id: ctx.owner_instance_virt_id.clone(),
                    owner_instance_source_id: ctx.owner_instance_source_id.clone(),
                    component_ref: None,
                    component_file: None,
                    implements_contract: None,
                    slot_info: ctx.enclosing_slot_info.clone(),
                    modes: Vec::new(),
                    available_modes: Vec::new(),
                    args: BTreeMap::new(),
                    styles: BTreeMap::new(),
                    pseudo_styles: BTreeMap::new(),
                    global_styles: BTreeMap::new(),
                    style_extends: Vec::new(),
                    text: None,
                    active_variants: ctx.active_variants.iter().cloned().collect(),
                    resolved_tokens: BTreeMap::new(),
                    warnings: Vec::new(),
                    diagnostics: collect_node_diagnostics(
                        graph,
                        ctx.file,
                        &lines,
                        ctx.registry,
                        ctx.precomputed_diagnostics,
                    ),
                    target: target_id,
                    environment: Some(ctx.effective_environment()),
                    property_stacks: BTreeMap::new(),
                    pseudo_property_stacks: BTreeMap::new(),
                });
            }
            for sub in children {
                if let Some(hit) = search_child(graph, sub, ctx, target_virt_id, cycles) {
                    return Some(hit);
                }
            }
            None
        }
    }
}

/// Build the inner `(PropBindings, ActiveVariants, VariantCauses, PropHops)` for a component
/// instance, matching `paperclip-html/src/css.rs` per-instance boolean & exclusive variant rules
/// while preserving upstream override & prop-forwarding causality!
#[allow(clippy::type_complexity)]
pub(super) fn build_instance_scope(
    graph: &PcGraph,
    caller_ctx: &ScopeCtx<'_>,
    instance: &ElementNode,
    instance_virt_id: &str,
    target_file: &str,
    target_comp: &ComponentDecl,
    direct_overrides: &[ScopedOverride],
) -> (
    BTreeMap<String, PropBinding>,
    BTreeSet<String>,
    BTreeMap<String, OriginCause>,
    BTreeMap<String, Vec<PropHop>>,
) {
    let mut inst_args = BTreeMap::new();
    let mut inst_prop_hops: BTreeMap<String, Vec<PropHop>> = BTreeMap::new();
    for (k, v) in &instance.args {
        // Track forwarded prop chains (`HomePage -> Toolbar -> Button`)
        let mut hops = match v {
            Expr::Reference(path) | Expr::Var(path) => caller_ctx
                .prop_hops
                .get(&path.display())
                .cloned()
                .unwrap_or_default(),
            Expr::Keyword(word) => caller_ctx
                .prop_hops
                .get(word.strip_prefix('$').unwrap_or(word))
                .cloned()
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        hops.push(PropHop {
            file: caller_ctx.file.to_string(),
            component: caller_ctx.enclosing_component.clone(),
            instance_virt_id: instance_virt_id.to_string(),
            arg_name: k.clone(),
        });
        inst_prop_hops.insert(k.clone(), hops);

        let subst = substitute_expr(graph, caller_ctx.file, v, &caller_ctx.bindings, 0);
        inst_args.insert(k.clone(), subst);
    }
    // Also apply any outer `override <inst> { attr: val }` direct attribute overrides!
    for ov in direct_overrides {
        for (k, v) in &ov.node.attrs {
            let subst = substitute_expr(graph, &ov.author_file, v, &caller_ctx.bindings, 0);
            inst_args.insert(k.clone(), subst);
            inst_prop_hops.insert(
                k.clone(),
                vec![PropHop {
                    file: ov.author_file.clone(),
                    component: ov.author_component.clone(),
                    instance_virt_id: ov.author_instance_virt_id.clone(),
                    arg_name: k.clone(),
                }],
            );
        }
    }
    let inst_bindings = build_prop_bindings(target_comp, &inst_args);

    // Start from global/caller document variants, then layer per-instance component variants
    let mut inst_variants = caller_ctx.active_variants.clone();
    let mut variant_causes: BTreeMap<String, OriginCause> = BTreeMap::new();
    for v in &target_comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                if crate::typecheck::is_prop_derived_variant(target_comp, v) {
                    continue;
                }
                if let Some(val) = inst_args.get(name) {
                    let resolved = graph.resolve_expr(caller_ctx.file, val);
                    if matches!(resolved, Expr::Bool(true)) {
                        inst_variants.insert(name.clone());
                        if let Some(hops) = inst_prop_hops.get(name) {
                            variant_causes.insert(
                                name.clone(),
                                OriginCause::PropChain {
                                    prop_name: name.clone(),
                                    hops: hops.clone(),
                                },
                            );
                        }
                    } else if matches!(resolved, Expr::Bool(false)) {
                        inst_variants.remove(name);
                    }
                }
            }
            VariantKind::Exclusive { group, states, .. } => {
                if let Some(val) = inst_args.get(group) {
                    let resolved = graph.resolve_expr(caller_ctx.file, val);
                    let chosen = expr_to_variant_name(&resolved);
                    if let Some(ch) = chosen {
                        if states.iter().any(|s| s == &ch) {
                            for st in states {
                                inst_variants.remove(st);
                            }
                            inst_variants.insert(ch.clone());
                            if let Some(hops) = inst_prop_hops.get(group) {
                                variant_causes.insert(
                                    ch,
                                    OriginCause::PropChain {
                                        prop_name: group.clone(),
                                        hops: hops.clone(),
                                    },
                                );
                            }
                        }
                    }
                }
                for st in states {
                    if let Some(val) = inst_args.get(st) {
                        if matches!(graph.resolve_expr(caller_ctx.file, val), Expr::Bool(true)) {
                            for other in states {
                                inst_variants.remove(other);
                            }
                            inst_variants.insert(st.clone());
                            if let Some(hops) = inst_prop_hops.get(st) {
                                variant_causes.insert(
                                    st.clone(),
                                    OriginCause::PropChain {
                                        prop_name: st.clone(),
                                        hops: hops.clone(),
                                    },
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    // Apply any caller `override <instanceName> { variant foo }` variant overrides targeting this instance
    for ov in direct_overrides {
        for vname in &ov.node.variants {
            for v in &target_comp.variants {
                if let VariantKind::Exclusive { states, .. } = &v.kind {
                    if states.iter().any(|s| s == vname) {
                        for other in states {
                            inst_variants.remove(other);
                        }
                    }
                }
            }
            inst_variants.insert(vname.clone());
            variant_causes.insert(
                vname.clone(),
                OriginCause::OverrideVariant {
                    variant: vname.clone(),
                    author_file: ov.author_file.clone(),
                    author_component: ov.author_component.clone(),
                    author_instance_virt_id: ov.author_instance_virt_id.clone(),
                    original_path: ov.original_path.clone(),
                    override_id: ov.node.id.clone(),
                },
            );
        }
    }

    let before_derived = inst_variants.clone();
    apply_derived_variants_from_bindings(
        graph,
        target_file,
        target_comp,
        &inst_bindings,
        &mut inst_variants,
    );
    // Attach prop-chain causality to newly activated derived variants!
    for added in inst_variants.difference(&before_derived) {
        if let Some((prop_name, hops)) = inst_prop_hops.iter().next() {
            variant_causes
                .entry(added.clone())
                .or_insert_with(|| OriginCause::PropChain {
                    prop_name: prop_name.clone(),
                    hops: hops.clone(),
                });
        }
    }

    (inst_bindings, inst_variants, variant_causes, inst_prop_hops)
}

pub(super) fn expr_to_variant_name(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Str(s) => Some(s.clone()),
        Expr::Var(p) => Some(p.display()),
        _ => None,
    }
}

