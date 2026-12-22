use crate::ast::*;

use super::apply::apply_mutation_with_inverse;
use super::components::{patch_expr_path_with_prev, remove_expr_path, sanitize_ident};
use super::elements::find_element_mut;
use super::ops::MutationOp;

pub(super) fn apply_style_mutation(doc: &mut Document, op: &MutationOp) -> Option<MutationOp> {
    match op {
        MutationOp::SetElementStyleDecl {
            element_id,
            variant_combo,
            property,
            value,
        } => {
            let target_combos = combos_for(variant_combo);
            let (node_id, styles) = find_styled_node_styles_mut(doc, element_id)?;
            if let Some(style) = styles
                .iter_mut()
                .find(|s| s.variant_combos == target_combos && s.pseudo.is_none())
            {
                if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                    let old = std::mem::replace(&mut decl.value, value.clone());
                    return Some(MutationOp::SetElementStyleDecl {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        value: old,
                    });
                }
                style.declarations.push(Decl {
                    id: format!("{}:decl:{property}", style.id),
                    name: property.clone(),
                    value: value.clone(),
                    span: Span::default(),
                });
            } else {
                let block_id = next_unique_style_id(&node_id, styles);
                styles.push(StyleBlock {
                    id: block_id,
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: None,
                    global_target: None,
                    extends: Vec::new(),
                    declarations: vec![Decl {
                        id: format!("{node_id}:decl:{property}"),
                        name: property.clone(),
                        value: value.clone(),
                        span: Span::default(),
                    }],
                    nested_styles: Vec::new(),
                    span: Span::default(),
                });
            }
            Some(MutationOp::RemoveElementStyleDecl {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
            })
        }
        MutationOp::SetElementStyleSubKey {
            element_id,
            variant_combo,
            property,
            path,
            value,
        } => {
            if path.is_empty() {
                return apply_mutation_with_inverse(
                    doc,
                    &MutationOp::SetElementStyleDecl {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        value: value.clone(),
                    },
                );
            }
            let target_combos = combos_for(variant_combo);
            let (node_id, styles) = find_styled_node_styles_mut(doc, element_id)?;
            let style = if let Some(existing) = styles
                .iter_mut()
                .find(|s| s.variant_combos == target_combos && s.pseudo.is_none())
            {
                existing
            } else {
                let block_id = next_unique_style_id(&node_id, styles);
                styles.push(StyleBlock {
                    id: block_id,
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: None,
                    global_target: None,
                    extends: Vec::new(),
                    declarations: Vec::new(),
                    nested_styles: Vec::new(),
                    span: Span::default(),
                });
                styles.last_mut().unwrap()
            };
            if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                return match patch_expr_path_with_prev(&mut decl.value, path, value)? {
                    Some(old) => Some(MutationOp::SetElementStyleSubKey {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        path: path.clone(),
                        value: old,
                    }),
                    None => Some(MutationOp::RemoveElementStyleSubKey {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        path: path.clone(),
                    }),
                };
            }
            let mut root = Expr::Map(Vec::new());
            patch_expr_path_with_prev(&mut root, path, value)?;
            style.declarations.push(Decl {
                id: format!("{}:decl:{property}", style.id),
                name: property.clone(),
                value: root,
                span: Span::default(),
            });
            Some(MutationOp::RemoveElementStyleDecl {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
            })
        }
        MutationOp::RemoveElementStyleSubKey {
            element_id,
            variant_combo,
            property,
            path,
        } => {
            if path.is_empty() {
                return apply_mutation_with_inverse(
                    doc,
                    &MutationOp::RemoveElementStyleDecl {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                    },
                );
            }
            let target_combos = combos_for(variant_combo);
            let (_, styles) = find_styled_node_styles_mut(doc, element_id)?;
            let style = styles
                .iter_mut()
                .find(|s| s.variant_combos == target_combos && s.pseudo.is_none())?;
            let decl = style.declarations.iter_mut().find(|d| d.name == *property)?;
            let removed = remove_expr_path(&mut decl.value, path)?;
            Some(MutationOp::SetElementStyleSubKey {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
                path: path.clone(),
                value: removed,
            })
        }
        MutationOp::RemoveElementStyleDecl {
            element_id,
            variant_combo,
            property,
        } => {
            let target_combos = combos_for(variant_combo);
            let (_, styles) = find_styled_node_styles_mut(doc, element_id)?;
            let style_idx = styles
                .iter()
                .position(|s| s.variant_combos == target_combos && s.pseudo.is_none())?;
            let idx = styles[style_idx]
                .declarations
                .iter()
                .position(|d| d.name == *property)?;
            let removed = styles[style_idx].declarations.remove(idx);
            // Only prune an empty style block when it is the sole/last block so multi-block
            // ordering and deterministic style IDs are never perturbed on undo.
            if styles[style_idx].declarations.is_empty()
                && styles[style_idx].extends.is_empty()
                && style_idx + 1 == styles.len()
            {
                styles.remove(style_idx);
            }
            Some(MutationOp::SetElementStyleDecl {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
                value: removed.value,
            })
        }
        MutationOp::SetOverrideStyleDecl {
            instance_id,
            path,
            variant_combo,
            property,
            value,
        } => {
            if path.is_empty() {
                return None;
            }
            let target_combos = combos_for(variant_combo);
            let inst = find_element_mut(doc, instance_id)?;
            let inst_id_str = inst.id.clone();
            let ov_idx = if let Some(idx) = inst.overrides.iter().position(|o| o.path == *path) {
                idx
            } else {
                inst.overrides.push(OverrideNode {
                    id: format!("{inst_id_str}:ov:{}", path.join(".")),
                    path: path.clone(),
                    styles: Vec::new(),
                    attrs: Vec::new(),
                    variants: Vec::new(),
                    text: None,
                    span: Span::default(),
                });
                inst.overrides.len() - 1
            };
            let ov = &mut inst.overrides[ov_idx];
            let ov_id = ov.id.clone();
            if let Some(style) = ov
                .styles
                .iter_mut()
                .find(|s| s.variant_combos == target_combos && s.pseudo.is_none())
            {
                if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                    let old = std::mem::replace(&mut decl.value, value.clone());
                    return Some(MutationOp::SetOverrideStyleDecl {
                        instance_id: instance_id.clone(),
                        path: path.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        value: old,
                    });
                }
                style.declarations.push(Decl {
                    id: format!("{}:decl:{property}", style.id),
                    name: property.clone(),
                    value: value.clone(),
                    span: Span::default(),
                });
            } else {
                let block_id = next_unique_style_id(&ov_id, &ov.styles);
                ov.styles.push(StyleBlock {
                    id: block_id,
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: None,
                    global_target: None,
                    extends: Vec::new(),
                    declarations: vec![Decl {
                        id: format!("{ov_id}:decl:{property}"),
                        name: property.clone(),
                        value: value.clone(),
                        span: Span::default(),
                    }],
                    nested_styles: Vec::new(),
                    span: Span::default(),
                });
            }
            Some(MutationOp::RemoveOverrideStyleDecl {
                instance_id: instance_id.clone(),
                path: path.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
            })
        }
        MutationOp::RemoveOverrideStyleDecl {
            instance_id,
            path,
            variant_combo,
            property,
        } => {
            let target_combos = combos_for(variant_combo);
            let inst = find_element_mut(doc, instance_id)?;
            let ov_idx = inst.overrides.iter().position(|o| o.path == *path)?;
            let style_idx = inst.overrides[ov_idx]
                .styles
                .iter()
                .position(|s| s.variant_combos == target_combos && s.pseudo.is_none())?;
            let decl_idx = inst.overrides[ov_idx].styles[style_idx]
                .declarations
                .iter()
                .position(|d| d.name == *property)?;
            let removed = inst.overrides[ov_idx].styles[style_idx]
                .declarations
                .remove(decl_idx);
            if inst.overrides[ov_idx].styles[style_idx].declarations.is_empty()
                && inst.overrides[ov_idx].styles[style_idx].extends.is_empty()
            {
                inst.overrides[ov_idx].styles.remove(style_idx);
            }
            if is_override_empty(&inst.overrides[ov_idx]) {
                inst.overrides.remove(ov_idx);
            }
            Some(MutationOp::SetOverrideStyleDecl {
                instance_id: instance_id.clone(),
                path: path.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
                value: removed.value,
            })
        }
        MutationOp::SetOverrideAttr {
            instance_id,
            path,
            attr,
            value,
        } => {
            if path.is_empty() {
                return None;
            }
            let inst = find_element_mut(doc, instance_id)?;
            let inst_id_str = inst.id.clone();
            let ov_idx = if let Some(idx) = inst.overrides.iter().position(|o| o.path == *path) {
                idx
            } else {
                inst.overrides.push(OverrideNode {
                    id: format!("{inst_id_str}:ov:{}", path.join(".")),
                    path: path.clone(),
                    styles: Vec::new(),
                    attrs: Vec::new(),
                    variants: Vec::new(),
                    text: None,
                    span: Span::default(),
                });
                inst.overrides.len() - 1
            };
            let ov = &mut inst.overrides[ov_idx];
            if let Some((_, existing)) = ov.attrs.iter_mut().find(|(k, _)| k == attr) {
                let old = std::mem::replace(existing, value.clone());
                return Some(MutationOp::SetOverrideAttr {
                    instance_id: instance_id.clone(),
                    path: path.clone(),
                    attr: attr.clone(),
                    value: old,
                });
            }
            ov.attrs.push((attr.clone(), value.clone()));
            Some(MutationOp::RemoveOverrideAttr {
                instance_id: instance_id.clone(),
                path: path.clone(),
                attr: attr.clone(),
            })
        }
        MutationOp::RemoveOverrideAttr {
            instance_id,
            path,
            attr,
        } => {
            let inst = find_element_mut(doc, instance_id)?;
            let ov_idx = inst.overrides.iter().position(|o| o.path == *path)?;
            let attr_idx = inst.overrides[ov_idx]
                .attrs
                .iter()
                .position(|(k, _)| k == attr)?;
            let (_, removed) = inst.overrides[ov_idx].attrs.remove(attr_idx);
            if is_override_empty(&inst.overrides[ov_idx]) {
                inst.overrides.remove(ov_idx);
            }
            Some(MutationOp::SetOverrideAttr {
                instance_id: instance_id.clone(),
                path: path.clone(),
                attr: attr.clone(),
                value: removed,
            })
        }
        MutationOp::SetOverrideVariants {
            instance_id,
            path,
            variants,
        } => {
            if path.is_empty() {
                return None;
            }
            let inst = find_element_mut(doc, instance_id)?;
            let inst_id_str = inst.id.clone();
            let mut deduped = Vec::new();
            for v in variants {
                let clean = v.trim();
                if !clean.is_empty() && !deduped.iter().any(|x| x == clean) {
                    deduped.push(clean.to_string());
                }
            }
            if let Some(ov_idx) = inst.overrides.iter().position(|o| o.path == *path) {
                let prev = std::mem::replace(&mut inst.overrides[ov_idx].variants, deduped);
                if is_override_empty(&inst.overrides[ov_idx]) {
                    inst.overrides.remove(ov_idx);
                }
                return Some(MutationOp::SetOverrideVariants {
                    instance_id: instance_id.clone(),
                    path: path.clone(),
                    variants: prev,
                });
            }
            if deduped.is_empty() {
                return Some(MutationOp::SetOverrideVariants {
                    instance_id: instance_id.clone(),
                    path: path.clone(),
                    variants: Vec::new(),
                });
            }
            inst.overrides.push(OverrideNode {
                id: format!("{inst_id_str}:ov:{}", path.join(".")),
                path: path.clone(),
                styles: Vec::new(),
                attrs: Vec::new(),
                variants: deduped,
                text: None,
                span: Span::default(),
            });
            Some(MutationOp::SetOverrideVariants {
                instance_id: instance_id.clone(),
                path: path.clone(),
                variants: Vec::new(),
            })
        }
        MutationOp::SetStyleExtends {
            element_id,
            variant_combo,
            mixins,
        } => {
            let target_combos = combos_for(variant_combo);
            let (node_id, styles) = find_styled_node_styles_mut(doc, element_id)?;
            let next_refs: Vec<RefPath> = mixins
                .iter()
                .map(|m| m.trim())
                .filter(|m| !m.is_empty())
                .map(|m| RefPath {
                    segments: m.split('.').map(str::to_string).collect(),
                })
                .collect();
            let prev_mixins: Vec<String> = if let Some(style_idx) = styles
                .iter()
                .position(|s| s.variant_combos == target_combos && s.pseudo.is_none())
            {
                let old = std::mem::replace(&mut styles[style_idx].extends, next_refs);
                if styles[style_idx].declarations.is_empty()
                    && styles[style_idx].extends.is_empty()
                    && style_idx + 1 == styles.len()
                {
                    styles.remove(style_idx);
                }
                old.into_iter().map(|r| r.display()).collect()
            } else {
                if !next_refs.is_empty() {
                    let next_id = next_unique_style_id(&node_id, styles);
                    styles.push(StyleBlock {
                        id: next_id,
                        is_public: false,
                        name: None,
                        variant_combos: target_combos,
                        pseudo: None,
                        global_target: None,
                        extends: next_refs,
                        declarations: Vec::new(),
                        nested_styles: Vec::new(),
                        span: Span::default(),
                    });
                }
                Vec::new()
            };
            Some(MutationOp::SetStyleExtends {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                mixins: prev_mixins,
            })
        }
        MutationOp::SetElementPseudoStyleDecl {
            element_id,
            variant_combo,
            pseudo,
            property,
            value,
        } => {
            let clean_pseudo = pseudo.trim().to_string();
            if validate_style_pseudo(&clean_pseudo).is_err() {
                return None;
            }
            let target_combos = combos_for(variant_combo);
            let el = find_element_mut(doc, element_id)?;
            if let Some(style) = el
                .styles
                .iter_mut()
                .find(|s| s.variant_combos == target_combos && s.pseudo.as_deref() == Some(clean_pseudo.as_str()))
            {
                if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                    let old = std::mem::replace(&mut decl.value, value.clone());
                    return Some(MutationOp::SetElementPseudoStyleDecl {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        pseudo: clean_pseudo,
                        property: property.clone(),
                        value: old,
                    });
                }
                style.declarations.push(Decl {
                    id: format!("{}:decl:{property}", style.id),
                    name: property.clone(),
                    value: value.clone(),
                    span: Span::default(),
                });
            } else {
                el.styles.push(StyleBlock {
                    id: format!("{}:pseudo:{}", el.id, el.styles.len()),
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: Some(clean_pseudo.clone()),
                    global_target: None,
                    extends: Vec::new(),
                    declarations: vec![Decl {
                        id: format!("{}:decl:{property}", el.id),
                        name: property.clone(),
                        value: value.clone(),
                        span: Span::default(),
                    }],
                    nested_styles: Vec::new(),
                    span: Span::default(),
                });
            }
            Some(MutationOp::RemoveElementPseudoStyleDecl {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                pseudo: clean_pseudo,
                property: property.clone(),
            })
        }
        MutationOp::RemoveElementPseudoStyleDecl {
            element_id,
            variant_combo,
            pseudo,
            property,
        } => {
            let clean_pseudo = pseudo.trim().to_string();
            let target_combos = combos_for(variant_combo);
            let el = find_element_mut(doc, element_id)?;
            let style_idx = el
                .styles
                .iter()
                .position(|s| s.variant_combos == target_combos && s.pseudo.as_deref() == Some(clean_pseudo.as_str()))?;
            let decl_idx = el.styles[style_idx]
                .declarations
                .iter()
                .position(|d| d.name == *property)?;
            let removed = el.styles[style_idx].declarations.remove(decl_idx);
            if el.styles[style_idx].declarations.is_empty() && el.styles[style_idx].extends.is_empty() {
                el.styles.remove(style_idx);
            }
            Some(MutationOp::SetElementPseudoStyleDecl {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                pseudo: clean_pseudo,
                property: property.clone(),
                value: removed.value,
            })
        }
        MutationOp::SetSlotStyleDecl {
            slot_id,
            variant_combo,
            property,
            value,
            style_index,
        } => {
            let target_combos = combos_for(variant_combo);
            let styles = find_slot_styles_mut(doc, slot_id)?;
            if let Some(style) = styles.iter_mut().find(|s| {
                s.variant_combos == target_combos
                    && s.pseudo.is_none()
                    && s.global_target.is_none()
            }) {
                if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                    let old = std::mem::replace(&mut decl.value, value.clone());
                    return Some(MutationOp::SetSlotStyleDecl {
                        slot_id: slot_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        value: old,
                        style_index: None,
                    });
                }
                style.declarations.push(Decl {
                    id: format!("{}:decl:{property}", style.id),
                    name: property.clone(),
                    value: value.clone(),
                    span: Span::default(),
                });
            } else {
                let idx = styles.len();
                let block = StyleBlock {
                    id: format!("{slot_id}:style:{idx}"),
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: None,
                    global_target: None,
                    extends: Vec::new(),
                    declarations: vec![Decl {
                        id: format!("{slot_id}:decl:{property}"),
                        name: property.clone(),
                        value: value.clone(),
                        span: Span::default(),
                    }],
                    nested_styles: Vec::new(),
                    span: Span::default(),
                };
                if let Some(pos) = style_index.filter(|&p| p <= styles.len()) {
                    styles.insert(pos, block);
                } else {
                    styles.push(block);
                }
            }
            Some(MutationOp::RemoveSlotStyleDecl {
                slot_id: slot_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
            })
        }
        MutationOp::RemoveSlotStyleDecl {
            slot_id,
            variant_combo,
            property,
        } => {
            let target_combos = combos_for(variant_combo);
            let styles = find_slot_styles_mut(doc, slot_id)?;
            let style_idx = styles.iter().position(|s| {
                s.variant_combos == target_combos
                    && s.pseudo.is_none()
                    && s.global_target.is_none()
            })?;
            let decl_idx = styles[style_idx]
                .declarations
                .iter()
                .position(|d| d.name == *property)?;
            let removed = styles[style_idx].declarations.remove(decl_idx);
            let removed_block_idx =
                if styles[style_idx].declarations.is_empty() && styles[style_idx].extends.is_empty() {
                    styles.remove(style_idx);
                    Some(style_idx)
                } else {
                    None
                };
            Some(MutationOp::SetSlotStyleDecl {
                slot_id: slot_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
                value: removed.value,
                style_index: removed_block_idx,
            })
        }
        MutationOp::SetNodeGlobalStyleDecl {
            node_id,
            variant_combo,
            global_target,
            property,
            value,
            style_index,
        } => {
            let clean_target = crate::ast::validate_global_style_target(global_target)
                .ok()?
                .to_string();
            let target_combos = combos_for(variant_combo);
            let styles = find_node_styles_mut(doc, node_id)?;
            if let Some(style) = styles.iter_mut().find(|s| {
                s.variant_combos == target_combos
                    && s.pseudo.is_none()
                    && s.global_target.as_deref() == Some(clean_target.as_str())
            }) {
                if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                    let old = std::mem::replace(&mut decl.value, value.clone());
                    return Some(MutationOp::SetNodeGlobalStyleDecl {
                        node_id: node_id.clone(),
                        variant_combo: variant_combo.clone(),
                        global_target: clean_target,
                        property: property.clone(),
                        value: old,
                        style_index: None,
                    });
                }
                style.declarations.push(Decl {
                    id: format!("{}:decl:{property}", style.id),
                    name: property.clone(),
                    value: value.clone(),
                    span: Span::default(),
                });
            } else {
                let idx = styles.len();
                let block = StyleBlock {
                    id: format!("{node_id}:global:{idx}"),
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: None,
                    global_target: Some(clean_target.clone()),
                    extends: Vec::new(),
                    declarations: vec![Decl {
                        id: format!("{node_id}:decl:{property}"),
                        name: property.clone(),
                        value: value.clone(),
                        span: Span::default(),
                    }],
                    nested_styles: Vec::new(),
                    span: Span::default(),
                };
                if let Some(pos) = style_index.filter(|&p| p <= styles.len()) {
                    styles.insert(pos, block);
                } else {
                    styles.push(block);
                }
            }
            Some(MutationOp::RemoveNodeGlobalStyleDecl {
                node_id: node_id.clone(),
                variant_combo: variant_combo.clone(),
                global_target: clean_target,
                property: property.clone(),
            })
        }
        MutationOp::RemoveNodeGlobalStyleDecl {
            node_id,
            variant_combo,
            global_target,
            property,
        } => {
            let clean_target = global_target.trim().to_string();
            let target_combos = combos_for(variant_combo);
            let styles = find_node_styles_mut(doc, node_id)?;
            let style_idx = styles.iter().position(|s| {
                s.variant_combos == target_combos
                    && s.pseudo.is_none()
                    && s.global_target.as_deref() == Some(clean_target.as_str())
            })?;
            let decl_idx = styles[style_idx]
                .declarations
                .iter()
                .position(|d| d.name == *property)?;
            let removed = styles[style_idx].declarations.remove(decl_idx);
            let removed_block_idx =
                if styles[style_idx].declarations.is_empty() && styles[style_idx].extends.is_empty() {
                    styles.remove(style_idx);
                    Some(style_idx)
                } else {
                    None
                };
            Some(MutationOp::SetNodeGlobalStyleDecl {
                node_id: node_id.clone(),
                variant_combo: variant_combo.clone(),
                global_target: clean_target,
                property: property.clone(),
                value: removed.value,
                style_index: removed_block_idx,
            })
        }
        MutationOp::SetStyleMixinNestedDecl {
            mixin_name,
            variant_combo,
            pseudo,
            global_target,
            property,
            value,
            style_index,
        } => {
            let clean_pseudo = pseudo
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if let Some(ref p) = clean_pseudo {
                if validate_style_pseudo(p).is_err() {
                    return None;
                }
            }
            let clean_global = match global_target.as_deref() {
                Some(raw) if !raw.trim().is_empty() => {
                    Some(crate::ast::validate_global_style_target(raw).ok()?.to_string())
                }
                _ => None,
            };
            let target_combos = combos_for(variant_combo);
            if target_combos.is_empty() && clean_pseudo.is_none() && clean_global.is_none() {
                return None;
            }
            let mixin = doc
                .styles
                .iter_mut()
                .find(|s| s.name.as_deref() == Some(mixin_name.as_str()))?;
            if let Some(nested) = mixin.nested_styles.iter_mut().find(|s| {
                s.variant_combos == target_combos
                    && s.pseudo == clean_pseudo
                    && s.global_target == clean_global
            }) {
                if let Some(decl) = nested.declarations.iter_mut().find(|d| d.name == *property) {
                    let old = std::mem::replace(&mut decl.value, value.clone());
                    return Some(MutationOp::SetStyleMixinNestedDecl {
                        mixin_name: mixin_name.clone(),
                        variant_combo: variant_combo.clone(),
                        pseudo: clean_pseudo,
                        global_target: clean_global,
                        property: property.clone(),
                        value: old,
                        style_index: None,
                    });
                }
                nested.declarations.push(Decl {
                    id: format!("{}:decl:{property}", nested.id),
                    name: property.clone(),
                    value: value.clone(),
                    span: Span::default(),
                });
            } else {
                let idx = mixin.nested_styles.len();
                let block = StyleBlock {
                    id: format!("{}:nested:{idx}", mixin.id),
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: clean_pseudo.clone(),
                    global_target: clean_global.clone(),
                    extends: Vec::new(),
                    declarations: vec![Decl {
                        id: format!("{}:decl:{property}", mixin.id),
                        name: property.clone(),
                        value: value.clone(),
                        span: Span::default(),
                    }],
                    nested_styles: Vec::new(),
                    span: Span::default(),
                };
                if let Some(pos) = style_index.filter(|&p| p <= mixin.nested_styles.len()) {
                    mixin.nested_styles.insert(pos, block);
                } else {
                    mixin.nested_styles.push(block);
                }
            }
            Some(MutationOp::RemoveStyleMixinNestedDecl {
                mixin_name: mixin_name.clone(),
                variant_combo: variant_combo.clone(),
                pseudo: clean_pseudo,
                global_target: clean_global,
                property: property.clone(),
            })
        }
        MutationOp::RemoveStyleMixinNestedDecl {
            mixin_name,
            variant_combo,
            pseudo,
            global_target,
            property,
        } => {
            let clean_pseudo = pseudo
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let clean_global = global_target
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let target_combos = combos_for(variant_combo);
            let mixin = doc
                .styles
                .iter_mut()
                .find(|s| s.name.as_deref() == Some(mixin_name.as_str()))?;
            let nested_idx = mixin.nested_styles.iter().position(|s| {
                s.variant_combos == target_combos
                    && s.pseudo == clean_pseudo
                    && s.global_target == clean_global
            })?;
            let decl_idx = mixin.nested_styles[nested_idx]
                .declarations
                .iter()
                .position(|d| d.name == *property)?;
            let removed = mixin.nested_styles[nested_idx].declarations.remove(decl_idx);
            let removed_block_idx = if mixin.nested_styles[nested_idx].declarations.is_empty()
                && mixin.nested_styles[nested_idx].extends.is_empty()
            {
                mixin.nested_styles.remove(nested_idx);
                Some(nested_idx)
            } else {
                None
            };
            Some(MutationOp::SetStyleMixinNestedDecl {
                mixin_name: mixin_name.clone(),
                variant_combo: variant_combo.clone(),
                pseudo: clean_pseudo,
                global_target: clean_global,
                property: property.clone(),
                value: removed.value,
                style_index: removed_block_idx,
            })
        }
        MutationOp::AddStyleMixin {
            name,
            is_public,
            declarations,
        } => {
            let clean = sanitize_ident(name);
            if clean.is_empty() {
                return None;
            }
            if doc
                .styles
                .iter()
                .any(|s| s.name.as_deref() == Some(clean.as_str()))
            {
                return None;
            }
            let decls = declarations
                .iter()
                .map(|(prop, val)| Decl {
                    id: format!("style:{clean}:decl:{prop}"),
                    name: prop.clone(),
                    value: val.clone(),
                    span: Span::default(),
                })
                .collect();
            doc.styles.push(StyleBlock {
                id: format!("style:{clean}"),
                is_public: *is_public,
                name: Some(clean.clone()),
                variant_combos: Vec::new(),
                pseudo: None,
                global_target: None,
                extends: Vec::new(),
                declarations: decls,
                nested_styles: Vec::new(),
                span: Span::default(),
            });
            Some(MutationOp::RemoveStyleMixin { name: clean })
        }
        MutationOp::RemoveStyleMixin { name } => {
            let idx = doc
                .styles
                .iter()
                .position(|s| s.name.as_deref() == Some(name.as_str()))?;
            let removed = doc.styles.remove(idx);
            Some(MutationOp::RestoreStyleMixin {
                index: idx,
                block: Box::new(removed),
            })
        }
        MutationOp::RestoreStyleMixin { index, block } => {
            let name = block.name.clone().unwrap_or_default();
            let pos = (*index).min(doc.styles.len());
            doc.styles.insert(pos, (**block).clone());
            Some(MutationOp::RemoveStyleMixin { name })
        }
        _ => unreachable!("non-style op routed to apply_style_mutation"),
    }
}

pub(super) fn next_unique_style_id(node_id: &str, styles: &[StyleBlock]) -> String {
    let mut idx = styles.len();
    loop {
        let candidate = format!("{node_id}:style:{idx}");
        if !styles.iter().any(|s| s.id == candidate) {
            return candidate;
        }
        idx += 1;
    }
}

pub(super) fn count_text_by_id(children: &[ChildNode], text_id: &str) -> usize {
    let mut count = 0;
    for child in children {
        match child {
            ChildNode::Text { id, .. } if id == text_id => count += 1,
            ChildNode::Element(ce) => count += count_text_by_id(&ce.children, text_id),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                count += count_text_by_id(children, text_id);
            }
            _ => {}
        }
    }
    count
}

pub(super) fn count_text_by_name(children: &[ChildNode], target_name: &str) -> usize {
    let mut count = 0;
    for child in children {
        match child {
            ChildNode::Text { name, .. } if name.as_deref() == Some(target_name) => count += 1,
            ChildNode::Element(ce) => count += count_text_by_name(&ce.children, target_name),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                count += count_text_by_name(children, target_name);
            }
            _ => {}
        }
    }
    count
}

pub(super) fn find_text_styles_mut<'a>(
    doc: &'a mut Document,
    text_id: &str,
) -> Option<(String, &'a mut Vec<StyleBlock>)> {
    fn walk_by_id<'a>(
        children: &'a mut [ChildNode],
        text_id: &str,
    ) -> Option<(String, &'a mut Vec<StyleBlock>)> {
        for child in children {
            match child {
                ChildNode::Text { id, styles, .. } if id == text_id => {
                    return Some((id.clone(), styles));
                }
                ChildNode::Element(ce) => {
                    if let Some(found) = walk_by_id(&mut ce.children, text_id) {
                        return Some(found);
                    }
                }
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    if let Some(found) = walk_by_id(children, text_id) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn walk_by_name<'a>(
        children: &'a mut [ChildNode],
        target_name: &str,
    ) -> Option<(String, &'a mut Vec<StyleBlock>)> {
        for child in children {
            match child {
                ChildNode::Text {
                    id, name, styles, ..
                } if name.as_deref() == Some(target_name) => {
                    return Some((id.clone(), styles));
                }
                ChildNode::Element(ce) => {
                    if let Some(found) = walk_by_name(&mut ce.children, target_name) {
                        return Some(found);
                    }
                }
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    if let Some(found) = walk_by_name(children, target_name) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }

    // Pass 1: exact AST `id` match (recursing cleanly through Elements, Slots, and Inserts).
    let has_id = doc.components.iter().any(|c| {
        c.render
            .as_ref()
            .is_some_and(|r| count_text_by_id(&r.children, text_id) > 0)
    }) || doc
        .frames
        .iter()
        .any(|f| count_text_by_id(&f.children, text_id) > 0);
    if has_id {
        for comp in &mut doc.components {
            if let Some(ref mut root) = comp.render {
                if let Some(found) = walk_by_id(&mut root.children, text_id) {
                    return Some(found);
                }
            }
        }
        for frame in &mut doc.frames {
            if let Some(found) = walk_by_id(&mut frame.children, text_id) {
                return Some(found);
            }
        }
        return None;
    }

    // Pass 2: allow `name` lookup ONLY when unambiguous across the entire document.
    let name_matches: usize = doc
        .components
        .iter()
        .filter_map(|c| c.render.as_ref())
        .map(|r| count_text_by_name(&r.children, text_id))
        .sum::<usize>()
        + doc
            .frames
            .iter()
            .map(|f| count_text_by_name(&f.children, text_id))
            .sum::<usize>();
    if name_matches != 1 {
        return None;
    }
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if let Some(found) = walk_by_name(&mut root.children, text_id) {
                return Some(found);
            }
        }
    }
    for frame in &mut doc.frames {
        if let Some(found) = walk_by_name(&mut frame.children, text_id) {
            return Some(found);
        }
    }
    None
}

/// Find the mutable `styles` vector for either an `ElementNode` OR a `ChildNode::Text` by ID.
pub(super) fn find_styled_node_styles_mut<'a>(
    doc: &'a mut Document,
    node_id: &str,
) -> Option<(String, &'a mut Vec<StyleBlock>)> {
    let has_el = find_element_mut(doc, node_id).is_some();
    if has_el {
        let el = find_element_mut(doc, node_id)?;
        let id = el.id.clone();
        return Some((id, &mut el.styles));
    }
    find_text_styles_mut(doc, node_id)
}

pub(super) fn combos_for(variant_combo: &[String]) -> Vec<Vec<String>> {
    if variant_combo.is_empty() {
        Vec::new()
    } else {
        vec![variant_combo.to_vec()]
    }
}

pub(super) fn element_matches_segment(el: &ElementNode, seg: &str) -> bool {
    if el.id == seg || el.name.as_deref() == Some(seg) || (el.name.is_none() && el.tag == seg) {
        return true;
    }
    if let Some(ref doc) = el.doc {
        if let Some(ann) = doc.annotations.iter().find(|a| a.name == "id") {
            if let Some(first) = ann.args.first() {
                if let Expr::Str(s) = &first.value {
                    if s == seg {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub(super) fn is_override_empty(ov: &OverrideNode) -> bool {
    ov.styles.is_empty() && ov.attrs.is_empty() && ov.variants.is_empty() && ov.text.is_none()
}

pub(super) fn find_slot_styles_in_el_mut<'a>(
    el: &'a mut ElementNode,
    slot_id: &str,
) -> Option<&'a mut Vec<StyleBlock>> {
    for ch in &mut el.children {
        match ch {
            ChildNode::Slot {
                id,
                styles,
                children,
                ..
            } => {
                if id == slot_id {
                    return Some(styles);
                }
                for sub in children {
                    if let ChildNode::Element(cel) = sub {
                        if let Some(found) = find_slot_styles_in_el_mut(cel, slot_id) {
                            return Some(found);
                        }
                    }
                }
            }
            ChildNode::Element(cel) => {
                if let Some(found) = find_slot_styles_in_el_mut(cel, slot_id) {
                    return Some(found);
                }
            }
            ChildNode::Insert { children, .. } => {
                for sub in children {
                    if let ChildNode::Element(cel) = sub {
                        if let Some(found) = find_slot_styles_in_el_mut(cel, slot_id) {
                            return Some(found);
                        }
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
    None
}

pub(super) fn find_slot_styles_mut<'a>(doc: &'a mut Document, slot_id: &str) -> Option<&'a mut Vec<StyleBlock>> {
    for comp in &mut doc.components {
        if let Some(ref mut render) = comp.render {
            if let Some(found) = find_slot_styles_in_el_mut(render, slot_id) {
                return Some(found);
            }
        }
    }
    for frame in &mut doc.frames {
        if let Some(found) = find_slot_styles_in_el_mut(frame, slot_id) {
            return Some(found);
        }
    }
    None
}

pub(super) fn find_node_styles_mut<'a>(doc: &'a mut Document, node_id: &str) -> Option<&'a mut Vec<StyleBlock>> {
    // Check elements first; if not found, check slots.
    let is_element = find_element_mut(doc, node_id).is_some();
    if is_element {
        return find_element_mut(doc, node_id).map(|el| &mut el.styles);
    }
    find_slot_styles_mut(doc, node_id)
}

