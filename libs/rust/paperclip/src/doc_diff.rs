//! Semantic `Old AST ↔ New AST` differ for raw source text edits (`PcReplace`, VS Code saves,
//! AI raw writes, git checkouts).
//!
//! Detects high-confidence symbol renames, deletions, and visibility narrowing inside a single
//! `.pc` file, evaluates their cross-file [`ImpactReport`] against the surrounding [`PcGraph`],
//! and produces 1-click [`RefactorSuggestion`]s backed by exact [`GraphMutationOp`]s — without
//! ever silently rewriting other files mid-keystroke.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::graph_mutate::{
    apply_graph_op, DeletePolicy, GraphMutationError, GraphMutationOp, GraphMutationOutcome,
    ImpactReport,
};
use crate::semantic::{normalize_path, PcGraph};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SemanticChange {
    ComponentRenamed {
        old_name: String,
        new_name: String,
        confidence: f64,
    },
    ComponentDeleted {
        name: String,
        was_public: bool,
    },
    ComponentVisibilityNarrowed {
        name: String,
    },
    TokenRenamed {
        namespace_path: Vec<String>,
        old_name: String,
        new_name: String,
        confidence: f64,
    },
    TokenDeleted {
        namespace_path: Vec<String>,
        name: String,
        was_public: bool,
    },
    MixinRenamed {
        namespace_path: Vec<String>,
        old_name: String,
        new_name: String,
        confidence: f64,
    },
    MixinDeleted {
        namespace_path: Vec<String>,
        name: String,
        was_public: bool,
    },
    PropRenamed {
        component: String,
        namespace: Option<String>,
        old_name: String,
        new_name: String,
        confidence: f64,
    },
    SlotRenamed {
        component: String,
        old_name: String,
        new_name: String,
        confidence: f64,
    },
    VariantRenamed {
        component: String,
        old_name: String,
        new_name: String,
        confidence: f64,
    },
    NamedElementRenamed {
        component: String,
        old_name: String,
        new_name: String,
        confidence: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefactorSuggestion {
    pub id: String,
    pub title: String,
    pub confidence: f64,
    pub change: SemanticChange,
    pub impact: ImpactReport,
    pub suggested_op: GraphMutationOp,
}

/// Compare two versions of the same `.pc` [`Document`] and extract high-confidence semantic
/// symbol changes (renames, deletions, visibility narrowing).
pub fn diff_documents(old_doc: &Document, new_doc: &Document) -> Vec<SemanticChange> {
    let mut changes = Vec::new();

    // 1. Components
    diff_components(old_doc, new_doc, &mut changes);

    // 2. Tokens & Mixins (root + nested namespaces)
    diff_tokens_and_mixins(&[], &old_doc.tokens, &new_doc.tokens, &old_doc.styles, &new_doc.styles, &mut changes);
    diff_namespaces(&[], &old_doc.namespaces, &new_doc.namespaces, &mut changes);

    changes
}

fn component_signature_tokens(comp: &ComponentDecl) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for p in &comp.props {
        out.insert(format!("prop:{}", p.name));
    }
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                out.insert(format!("var:{name}"));
            }
            VariantKind::Exclusive { group, states, .. } => {
                out.insert(format!("var:{group}"));
                for s in states {
                    out.insert(format!("state:{s}"));
                }
            }
        }
    }
    fn walk_el(el: &ElementNode, out: &mut BTreeSet<String>) {
        out.insert(format!("tag:{}", el.tag));
        if let Some(ref n) = el.name {
            out.insert(format!("name:{n}"));
        }
        for (k, _) in &el.args {
            out.insert(format!("arg:{k}"));
        }
        for st in &el.styles {
            for d in &st.declarations {
                out.insert(format!("css:{}", d.name));
            }
        }
        for ch in &el.children {
            match ch {
                ChildNode::Element(c) => walk_el(c, out),
                ChildNode::Slot { name, .. } => {
                    out.insert(format!("slot:{name}"));
                }
                ChildNode::Insert { name, .. } => {
                    out.insert(format!("ins:{name}"));
                }
                ChildNode::Text { value, .. } => {
                    if let Expr::Str(s) = value {
                        out.insert(format!("txt:{s}"));
                    }
                }
            }
        }
    }
    if let Some(ref root) = comp.render {
        walk_el(root, &mut out);
    }
    out
}

fn jaccard(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = a.union(b).count() as f64;
    if union == 0.0 {
        0.0
    } else {
        inter / union
    }
}

fn spans_close(a: Span, b: Span) -> bool {
    if a.line == 0 || b.line == 0 {
        return false;
    }
    a.line.abs_diff(b.line) <= 3
}

fn diff_components(old_doc: &Document, new_doc: &Document, changes: &mut Vec<SemanticChange>) {
    let old_by_name: BTreeMap<&str, &ComponentDecl> =
        old_doc.components.iter().map(|c| (c.name.as_str(), c)).collect();
    let new_by_name: BTreeMap<&str, &ComponentDecl> =
        new_doc.components.iter().map(|c| (c.name.as_str(), c)).collect();

    // Check matched components for visibility narrowing + internal prop/slot/variant/named-node renames
    for (name, old_c) in &old_by_name {
        if let Some(new_c) = new_by_name.get(name) {
            if old_c.is_public && !new_c.is_public {
                changes.push(SemanticChange::ComponentVisibilityNarrowed {
                    name: (*name).to_string(),
                });
            }
            diff_component_members(old_c, new_c, changes);
        }
    }

    let mut removed: Vec<&ComponentDecl> = old_doc
        .components
        .iter()
        .filter(|c| !new_by_name.contains_key(c.name.as_str()))
        .collect();
    let mut added: Vec<&ComponentDecl> = new_doc
        .components
        .iter()
        .filter(|c| !old_by_name.contains_key(c.name.as_str()))
        .collect();

    // Match highest-similarity removed/added pairs as renames
    let mut used_added = BTreeSet::new();
    let mut matched_removed = BTreeSet::new();
    let single_pair = removed.len() == 1 && added.len() == 1;
    for (ri, r) in removed.iter().enumerate() {
        let r_sig = component_signature_tokens(r);
        let r_root_tag = r.render.as_ref().map(|el| el.tag.as_str());
        let mut best: Option<(usize, f64)> = None;
        for (ai, a) in added.iter().enumerate() {
            if used_added.contains(&ai) {
                continue;
            }
            let sim = jaccard(&r_sig, &component_signature_tokens(a));
            let line_bonus = if spans_close(r.span, a.span) { 0.25 } else { 0.0 };
            let root_tag_bonus = if r_root_tag.is_some()
                && r_root_tag == a.render.as_ref().map(|el| el.tag.as_str())
            {
                if single_pair { 0.25 } else { 0.1 }
            } else {
                0.0
            };
            let score = (sim + line_bonus + root_tag_bonus).min(1.0);
            if score >= 0.65 && best.map_or(true, |(_, bs)| score > bs) {
                best = Some((ai, score));
            }
        }
        if let Some((ai, score)) = best {
            used_added.insert(ai);
            matched_removed.insert(ri);
            changes.push(SemanticChange::ComponentRenamed {
                old_name: r.name.clone(),
                new_name: added[ai].name.clone(),
                confidence: score,
            });
            // Also diff members across the renamed component pair (keyed by old_c.name so
            // pre-edit graph resolution finds the callers!)
            diff_component_members(r, added[ai], changes);
        }
    }
    for (ri, r) in removed.drain(..).enumerate() {
        if !matched_removed.contains(&ri) {
            changes.push(SemanticChange::ComponentDeleted {
                name: r.name.clone(),
                was_public: r.is_public,
            });
        }
    }
    let _ = added.drain(..);
}

fn diff_component_members(
    old_c: &ComponentDecl,
    new_c: &ComponentDecl,
    changes: &mut Vec<SemanticChange>,
) {
    // 1. Top-level props: single unmatched pair with matching type/default -> PropRenamed
    let old_props: BTreeMap<&str, &PropDecl> =
        old_c.props.iter().map(|p| (p.name.as_str(), p)).collect();
    let new_props: BTreeMap<&str, &PropDecl> =
        new_c.props.iter().map(|p| (p.name.as_str(), p)).collect();
    let rem_p: Vec<&PropDecl> = old_c
        .props
        .iter()
        .filter(|p| !new_props.contains_key(p.name.as_str()))
        .collect();
    let add_p: Vec<&PropDecl> = new_c
        .props
        .iter()
        .filter(|p| !old_props.contains_key(p.name.as_str()))
        .collect();
    if rem_p.len() == 1 && add_p.len() == 1 {
        let same_shape = rem_p[0].default == add_p[0].default
            || (rem_p[0].prop_type.is_some() && rem_p[0].prop_type == add_p[0].prop_type)
            || spans_close(rem_p[0].span, add_p[0].span);
        if same_shape {
            changes.push(SemanticChange::PropRenamed {
                component: old_c.name.clone(),
                namespace: None,
                old_name: rem_p[0].name.clone(),
                new_name: add_p[0].name.clone(),
                confidence: if rem_p[0].default == add_p[0].default { 0.95 } else { 0.8 },
            });
        }
    }

    // 2. Slots
    let old_slots = collect_slot_names(old_c.render.as_ref());
    let new_slots = collect_slot_names(new_c.render.as_ref());
    let rem_s: Vec<&String> = old_slots.difference(&new_slots).collect();
    let add_s: Vec<&String> = new_slots.difference(&old_slots).collect();
    if rem_s.len() == 1 && add_s.len() == 1 {
        changes.push(SemanticChange::SlotRenamed {
            component: old_c.name.clone(),
            old_name: rem_s[0].clone(),
            new_name: add_s[0].clone(),
            confidence: 0.9,
        });
    }

    // 3. Named elements (override targets)
    let old_named = collect_named_elements(old_c.render.as_ref());
    let new_named = collect_named_elements(new_c.render.as_ref());
    let rem_n: Vec<(&String, &String)> = old_named
        .iter()
        .filter(|(k, _)| !new_named.contains_key(*k))
        .collect();
    let add_n: Vec<(&String, &String)> = new_named
        .iter()
        .filter(|(k, _)| !old_named.contains_key(*k))
        .collect();
    if rem_n.len() == 1 && add_n.len() == 1 && rem_n[0].1 == add_n[0].1 {
        changes.push(SemanticChange::NamedElementRenamed {
            component: old_c.name.clone(),
            old_name: rem_n[0].0.clone(),
            new_name: add_n[0].0.clone(),
            confidence: 0.9,
        });
    }

    // 4. Component variants (boolean names & exclusive state names)
    let old_vars = collect_variant_names(old_c);
    let new_vars = collect_variant_names(new_c);
    let rem_v: Vec<&String> = old_vars.difference(&new_vars).collect();
    let add_v: Vec<&String> = new_vars.difference(&old_vars).collect();
    if rem_v.len() == 1 && add_v.len() == 1 {
        changes.push(SemanticChange::VariantRenamed {
            component: old_c.name.clone(),
            old_name: rem_v[0].clone(),
            new_name: add_v[0].clone(),
            confidence: 0.85,
        });
    }
}

fn collect_slot_names(root: Option<&ElementNode>) -> BTreeSet<String> {
    fn walk(el: &ElementNode, out: &mut BTreeSet<String>) {
        for ch in &el.children {
            match ch {
                ChildNode::Slot { name, children, .. } => {
                    out.insert(name.clone());
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            walk(c, out);
                        }
                    }
                }
                ChildNode::Element(c) => walk(c, out),
                ChildNode::Insert { children, .. } => {
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            walk(c, out);
                        }
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
    }
    let mut out = BTreeSet::new();
    if let Some(r) = root {
        walk(r, &mut out);
    }
    out
}

fn collect_named_elements(root: Option<&ElementNode>) -> BTreeMap<String, String> {
    fn walk(el: &ElementNode, out: &mut BTreeMap<String, String>) {
        if let Some(ref n) = el.name {
            out.insert(n.clone(), el.tag.clone());
        }
        for ch in &el.children {
            match ch {
                ChildNode::Element(c) => walk(c, out),
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            walk(c, out);
                        }
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
    }
    let mut out = BTreeMap::new();
    if let Some(r) = root {
        walk(r, &mut out);
    }
    out
}

fn collect_variant_names(comp: &ComponentDecl) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                out.insert(name.clone());
            }
            VariantKind::Exclusive { group, states, .. } => {
                out.insert(group.clone());
                for s in states {
                    out.insert(s.clone());
                }
            }
        }
    }
    out
}

fn diff_tokens_and_mixins(
    ns_path: &[String],
    old_tokens: &[TokenDecl],
    new_tokens: &[TokenDecl],
    old_styles: &[StyleBlock],
    new_styles: &[StyleBlock],
    changes: &mut Vec<SemanticChange>,
) {
    // Tokens
    let old_t: BTreeMap<&str, &TokenDecl> =
        old_tokens.iter().map(|t| (t.name.as_str(), t)).collect();
    let new_t: BTreeMap<&str, &TokenDecl> =
        new_tokens.iter().map(|t| (t.name.as_str(), t)).collect();
    let rem_t: Vec<&TokenDecl> = old_tokens
        .iter()
        .filter(|t| !new_t.contains_key(t.name.as_str()))
        .collect();
    let add_t: Vec<&TokenDecl> = new_tokens
        .iter()
        .filter(|t| !old_t.contains_key(t.name.as_str()))
        .collect();
    let mut used_a = BTreeSet::new();
    for r in rem_t {
        let matched = add_t
            .iter()
            .enumerate()
            .find(|(ai, a)| !used_a.contains(ai) && (a.value == r.value || spans_close(r.span, a.span)));
        if let Some((ai, a)) = matched {
            used_a.insert(ai);
            changes.push(SemanticChange::TokenRenamed {
                namespace_path: ns_path.to_vec(),
                old_name: r.name.clone(),
                new_name: a.name.clone(),
                confidence: if a.value == r.value { 0.95 } else { 0.8 },
            });
        } else {
            changes.push(SemanticChange::TokenDeleted {
                namespace_path: ns_path.to_vec(),
                name: r.name.clone(),
                was_public: r.is_public,
            });
        }
    }

    // Named style mixins
    let old_m: BTreeMap<&str, &StyleBlock> = old_styles
        .iter()
        .filter_map(|s| s.name.as_deref().map(|n| (n, s)))
        .collect();
    let new_m: BTreeMap<&str, &StyleBlock> = new_styles
        .iter()
        .filter_map(|s| s.name.as_deref().map(|n| (n, s)))
        .collect();
    let rem_m: Vec<(&str, &StyleBlock)> = old_m
        .iter()
        .filter(|(n, _)| !new_m.contains_key(*n))
        .map(|(k, v)| (*k, *v))
        .collect();
    let add_m: Vec<(&str, &StyleBlock)> = new_m
        .iter()
        .filter(|(n, _)| !old_m.contains_key(*n))
        .map(|(k, v)| (*k, *v))
        .collect();
    let mut used_ma = BTreeSet::new();
    for (rname, rstyle) in rem_m {
        let rkeys: BTreeSet<String> = rstyle.declarations.iter().map(|d| d.name.clone()).collect();
        let matched = add_m.iter().enumerate().find(|(ai, (_, astyle))| {
            if used_ma.contains(ai) {
                return false;
            }
            let akeys: BTreeSet<String> = astyle.declarations.iter().map(|d| d.name.clone()).collect();
            jaccard(&rkeys, &akeys) >= 0.65 || spans_close(rstyle.span, astyle.span)
        });
        if let Some((ai, (aname, _))) = matched {
            used_ma.insert(ai);
            changes.push(SemanticChange::MixinRenamed {
                namespace_path: ns_path.to_vec(),
                old_name: rname.to_string(),
                new_name: (*aname).to_string(),
                confidence: 0.85,
            });
        } else {
            changes.push(SemanticChange::MixinDeleted {
                namespace_path: ns_path.to_vec(),
                name: rname.to_string(),
                was_public: rstyle.is_public,
            });
        }
    }
}

fn diff_namespaces(
    parent_path: &[String],
    old_nss: &[NamespaceDecl],
    new_nss: &[NamespaceDecl],
    changes: &mut Vec<SemanticChange>,
) {
    let new_by_name: BTreeMap<&str, &NamespaceDecl> =
        new_nss.iter().map(|n| (n.name.as_str(), n)).collect();
    for old_ns in old_nss {
        if let Some(new_ns) = new_by_name.get(old_ns.name.as_str()) {
            let mut next_path = parent_path.to_vec();
            next_path.push(old_ns.name.clone());
            diff_tokens_and_mixins(
                &next_path,
                &old_ns.tokens,
                &new_ns.tokens,
                &old_ns.styles,
                &new_ns.styles,
                changes,
            );
            diff_namespaces(&next_path, &old_ns.namespaces, &new_ns.namespaces, changes);
        }
    }
}

/// Analyze a raw-text edit (`edited_file` replaced by `new_doc`) against `graph_before` and
/// return actionable 1-click [`RefactorSuggestion`]s for every semantic change that has real
/// downstream usages in the project.
pub fn suggest_graph_refactors(
    graph_before: &PcGraph,
    edited_file: &str,
    new_doc: &Document,
) -> Vec<RefactorSuggestion> {
    let norm = normalize_path(edited_file);
    let Some(old_doc) = graph_before.documents.get(&norm) else {
        return Vec::new();
    };
    let changes = diff_documents(old_doc, new_doc);
    let mut suggestions = Vec::new();

    for (idx, change) in changes.into_iter().enumerate() {
        let (title_prefix, confidence, op) = match &change {
            SemanticChange::ComponentRenamed {
                old_name,
                new_name,
                confidence,
            } => (
                format!("Rename component `{old_name}` -> `{new_name}`"),
                *confidence,
                GraphMutationOp::RenameComponent {
                    file: norm.clone(),
                    old_name: old_name.clone(),
                    new_name: new_name.clone(),
                },
            ),
            SemanticChange::ComponentDeleted { name, .. } => (
                format!("Detach instances of deleted component `{name}`"),
                0.9,
                GraphMutationOp::DeleteComponent {
                    file: norm.clone(),
                    name: name.clone(),
                    policy: DeletePolicy::DetachAndInline,
                },
            ),
            SemanticChange::ComponentVisibilityNarrowed { name } => (
                format!("Detach external instances of private component `{name}`"),
                0.9,
                GraphMutationOp::SetComponentVisibility {
                    file: norm.clone(),
                    name: name.clone(),
                    is_public: false,
                    policy: DeletePolicy::DetachAndInline,
                },
            ),
            SemanticChange::TokenRenamed {
                namespace_path,
                old_name,
                new_name,
                confidence,
            } => (
                format!("Rename token `{old_name}` -> `{new_name}`"),
                *confidence,
                GraphMutationOp::RenameToken {
                    file: norm.clone(),
                    namespace_path: namespace_path.clone(),
                    old_name: old_name.clone(),
                    new_name: new_name.clone(),
                },
            ),
            SemanticChange::TokenDeleted {
                namespace_path,
                name,
                ..
            } => (
                format!("Inline resolved value of deleted token `{name}`"),
                0.85,
                GraphMutationOp::DeleteToken {
                    file: norm.clone(),
                    namespace_path: namespace_path.clone(),
                    name: name.clone(),
                    policy: DeletePolicy::DetachAndInline,
                },
            ),
            SemanticChange::MixinRenamed {
                namespace_path,
                old_name,
                new_name,
                confidence,
            } => (
                format!("Rename style mixin `{old_name}` -> `{new_name}`"),
                *confidence,
                GraphMutationOp::RenameMixin {
                    file: norm.clone(),
                    namespace_path: namespace_path.clone(),
                    old_name: old_name.clone(),
                    new_name: new_name.clone(),
                },
            ),
            SemanticChange::MixinDeleted {
                namespace_path,
                name,
                ..
            } => (
                format!("Inline declarations of deleted mixin `{name}`"),
                0.85,
                GraphMutationOp::DeleteMixin {
                    file: norm.clone(),
                    namespace_path: namespace_path.clone(),
                    name: name.clone(),
                    policy: DeletePolicy::DetachAndInline,
                },
            ),
            SemanticChange::PropRenamed {
                component,
                namespace,
                old_name,
                new_name,
                confidence,
            } => (
                format!("Rename prop `{component}.{old_name}` -> `{new_name}`"),
                *confidence,
                GraphMutationOp::RenameProp {
                    file: norm.clone(),
                    component: component.clone(),
                    namespace: namespace.clone(),
                    old_name: old_name.clone(),
                    new_name: new_name.clone(),
                },
            ),
            SemanticChange::SlotRenamed {
                component,
                old_name,
                new_name,
                confidence,
            } => (
                format!("Rename slot `{component}.{old_name}` -> `{new_name}`"),
                *confidence,
                GraphMutationOp::RenameSlot {
                    file: norm.clone(),
                    component: component.clone(),
                    old_name: old_name.clone(),
                    new_name: new_name.clone(),
                },
            ),
            SemanticChange::VariantRenamed {
                component,
                old_name,
                new_name,
                confidence,
            } => (
                format!("Rename variant `{component}.{old_name}` -> `{new_name}`"),
                *confidence,
                GraphMutationOp::RenameVariant {
                    file: norm.clone(),
                    component: component.clone(),
                    old_name: old_name.clone(),
                    new_name: new_name.clone(),
                },
            ),
            SemanticChange::NamedElementRenamed {
                component,
                old_name,
                new_name,
                confidence,
            } => (
                format!("Update overrides for `{component}.{old_name}` -> `{new_name}`"),
                *confidence,
                GraphMutationOp::RenameNamedElement {
                    file: norm.clone(),
                    component: component.clone(),
                    old_name: old_name.clone(),
                    new_name: new_name.clone(),
                },
            ),
        };

        // Dry-run the op on a clone of `graph_before` to measure exact real cross-file impact!
        let mut dry = graph_before.clone();
        if let Ok(outcome) = apply_graph_op(&mut dry, &op) {
            if !outcome.impact.is_empty() {
                let touched_files: BTreeSet<&str> = outcome
                    .impact
                    .sites
                    .iter()
                    .map(|s| s.file.as_str())
                    .collect();
                suggestions.push(RefactorSuggestion {
                    id: format!("refactor:{norm}:{idx}"),
                    title: format!(
                        "{title_prefix} ({} ref(s) across {} file(s))",
                        outcome.impact.len(),
                        touched_files.len()
                    ),
                    confidence,
                    change,
                    impact: outcome.impact,
                    suggested_op: op,
                });
            }
        }
    }

    suggestions
}

/// Apply a [`RefactorSuggestion`]'s [`GraphMutationOp`] *after* the user has already saved the raw
/// edit in `edited_file`: resolves downstream usages against `old_doc`, updates all other files,
/// and preserves the user's saved `new_doc` in `edited_file`!
pub fn apply_refactor_after_raw_edit(
    graph_after_raw_edit: &mut PcGraph,
    edited_file: &str,
    old_doc: &Document,
    op: &GraphMutationOp,
) -> Result<GraphMutationOutcome, GraphMutationError> {
    let norm = normalize_path(edited_file);
    let saved_new_doc = graph_after_raw_edit.documents.get(&norm).cloned();
    let mut temp = graph_after_raw_edit.clone();
    temp.documents.insert(norm.clone(), std::sync::Arc::new(old_doc.clone()));
    temp.invalidate_derived();
    let outcome = apply_graph_op(&mut temp, op)?;
    // Apply only the updated OTHER files onto `graph_after_raw_edit`, keeping the user's saved `edited_file`
    for (k, v) in temp.documents {
        if k != norm {
            graph_after_raw_edit.documents.insert(k, v);
        }
    }
    if let Some(saved) = saved_new_doc {
        graph_after_raw_edit.documents.insert(norm, saved);
    }
    Ok(outcome)
}
