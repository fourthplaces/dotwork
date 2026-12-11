//! Target-agnostic Paperclip `override` resolution & part-surface discovery.
//!
//! Every target backend (HTML/CSS, React TSX, SwiftUI, Jetpack Compose, Brushwork,
//! Skin, or custom engines) uses this module so `override path.to.part { ... }` has
//! identical matching, merging, variant-group resolution, and N-hop nested component
//! forwarding semantics across all frameworks.

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::{ChildNode, ComponentDecl, ElementNode, Expr, OverrideNode, StyleBlock, VariantKind};
use crate::eval::override_path_matches;
use crate::semantic::PcGraph;

/// Classification of an overridable named node inside a component's render tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverridablePartKind {
    /// A named host/primitive element (e.g. `h2 heading`, `VStack body`, `Flow hull`).
    Element { tag: String },
    /// A named child component instance (e.g. `Badge badge`, `ui.Header header`).
    Component {
        target_file: String,
        target_component: String,
        namespace: Option<String>,
    },
}

/// One named, overridable part exposed by a component's render tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverridablePart {
    /// Unique identifier within this component's override surface.
    /// Uses the element's own name (`heading`) when unique across the component, or a
    /// disambiguated camel/underscore path (`header_title`) if two elements share a name.
    pub field_name: String,
    /// Canonical named ancestor path inside this component (e.g. `["root", "body", "heading"]`).
    pub name_path: Vec<String>,
    /// AST element id (`el.id`).
    pub element_id: String,
    /// Whether this part is a primitive element or a nested component instance.
    pub kind: OverridablePartKind,
}

/// Merged overrides targeting a single host element or component instance root.
#[derive(Debug, Clone, Default)]
pub struct ResolvedNodeOverride {
    pub styles: Vec<StyleBlock>,
    pub attrs: BTreeMap<String, Expr>,
    pub variants: Vec<String>,
    pub text: Option<Expr>,
}

impl ResolvedNodeOverride {
    pub fn is_empty(&self) -> bool {
        self.styles.is_empty()
            && self.attrs.is_empty()
            && self.variants.is_empty()
            && self.text.is_none()
    }

    pub fn merge_from(&mut self, ov: &OverrideNode) {
        self.styles.extend(ov.styles.iter().cloned());
        for (k, v) in &ov.attrs {
            self.attrs.insert(k.clone(), v.clone());
        }
        for v in &ov.variants {
            if !self.variants.contains(v) {
                self.variants.push(v.clone());
            }
        }
        if let Some(ref txt) = ov.text {
            self.text = Some(txt.clone());
        }
    }
}

/// Overrides targeting a named child component instance AND recursively forwarded
/// overrides targeting parts inside that child component's shadow tree.
#[derive(Debug, Clone, Default)]
pub struct ResolvedChildComponentOverride {
    pub target_file: String,
    pub target_component: String,
    /// Direct overrides targeting the child component instance itself (attrs, variants, styles, text).
    pub direct: ResolvedNodeOverride,
    /// Recursively resolved overrides targeting parts inside the child component.
    pub nested: Box<ResolvedInstanceOverrides>,
}

impl ResolvedChildComponentOverride {
    pub fn is_empty(&self) -> bool {
        self.direct.is_empty() && self.nested.is_empty()
    }
}

/// Resolved boolean and exclusive variant activations for a target component.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResolvedVariantActivations {
    /// Boolean variants turned on (`variant hovered` -> `hovered = true`).
    pub bool_variants: BTreeMap<String, bool>,
    /// Exclusive variant groups selected (`variant lg` -> `size = "lg"`).
    pub exclusive_variants: BTreeMap<String, String>,
    /// Variant names that did not match a declared component variant (e.g. inherited or raw flags).
    pub raw_variants: Vec<String>,
}

impl ResolvedVariantActivations {
    pub fn is_empty(&self) -> bool {
        self.bool_variants.is_empty()
            && self.exclusive_variants.is_empty()
            && self.raw_variants.is_empty()
    }
}

/// Complete, target-agnostic resolved override tree for one component instantiation.
#[derive(Debug, Clone, Default)]
pub struct ResolvedInstanceOverrides {
    /// Direct overrides targeting named primitive/host elements inside the target component,
    /// keyed by `OverridablePart.field_name`.
    pub elements: BTreeMap<String, ResolvedNodeOverride>,
    /// Overrides targeting named child component instances inside the target component,
    /// keyed by `OverridablePart.field_name`.
    pub children: BTreeMap<String, ResolvedChildComponentOverride>,
    /// Raw override blocks targeting the target component's own root (if any).
    pub root_variants: Vec<String>,
}

impl ResolvedInstanceOverrides {
    pub fn is_empty(&self) -> bool {
        self.elements.is_empty() && self.children.is_empty() && self.root_variants.is_empty()
    }
}

/// Discover every named overridable part directly owned by `comp`'s render tree.
///
/// Stops descent at child component instances (they expose their own parts recursively),
/// while descending into named/unnamed host containers and `slot` fallbacks.
pub fn collect_overridable_parts(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
) -> Vec<OverridablePart> {
    let Some(ref render) = comp.render else {
        return Vec::new();
    };
    let mut raw: Vec<(Vec<String>, String, OverridablePartKind)> = Vec::new();
    let mut path = Vec::new();
    walk_parts(graph, file, render, &mut path, &mut raw);

    // Count how often each leaf name appears so unique leaf names keep their short field name
    // while colliding leaf names (`header.title` vs `footer.title`) get disambiguated cleanly.
    let mut leaf_counts: BTreeMap<String, usize> = BTreeMap::new();
    for (p, _, _) in &raw {
        if let Some(leaf) = p.last() {
            *leaf_counts.entry(leaf.clone()).or_insert(0) += 1;
        }
    }

    let mut used_fields: BTreeSet<String> = BTreeSet::new();
    let mut parts = Vec::with_capacity(raw.len());
    for (name_path, element_id, kind) in raw {
        let leaf = name_path.last().cloned().unwrap_or_default();
        let candidate = if leaf_counts.get(&leaf).copied().unwrap_or(0) <= 1 {
            leaf.clone()
        } else {
            // Drop leading `root` when disambiguating if present and non-sole.
            let trimmed: &[String] =
                if name_path.len() > 2 && name_path.first().map(String::as_str) == Some("root") {
                    &name_path[1..]
                } else {
                    &name_path
                };
            trimmed.join("_")
        };
        let mut field_name = candidate;
        let mut suffix = 2usize;
        while !used_fields.insert(field_name.clone()) {
            field_name = format!("{leaf}_{suffix}");
            suffix += 1;
        }
        parts.push(OverridablePart {
            field_name,
            name_path,
            element_id,
            kind,
        });
    }
    parts
}

fn walk_parts(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    path: &mut Vec<String>,
    out: &mut Vec<(Vec<String>, String, OverridablePartKind)>,
) {
    let pushed = if let Some(ref n) = el.name {
        path.push(n.clone());
        true
    } else {
        false
    };

    let resolved_child = graph.resolve_component(file, el.namespace.as_deref(), &el.tag);
    if let Some((target_file, target_comp)) = resolved_child {
        if pushed {
            out.push((
                path.clone(),
                el.id.clone(),
                OverridablePartKind::Component {
                    target_file,
                    target_component: target_comp.name.clone(),
                    namespace: el.namespace.clone(),
                },
            ));
        }
        // Still inspect slot `insert` children written in the caller's own lexical scope!
        for ch in &el.children {
            if let ChildNode::Insert { children, .. } = ch {
                for ic in children {
                    walk_child_parts(graph, file, ic, path, out);
                }
            }
        }
        if pushed {
            path.pop();
        }
        return;
    }

    if pushed {
        out.push((
            path.clone(),
            el.id.clone(),
            OverridablePartKind::Element {
                tag: el.tag.clone(),
            },
        ));
    }

    for ch in &el.children {
        walk_child_parts(graph, file, ch, path, out);
    }

    if pushed {
        path.pop();
    }
}

fn walk_child_parts(
    graph: &PcGraph,
    file: &str,
    child: &ChildNode,
    path: &mut Vec<String>,
    out: &mut Vec<(Vec<String>, String, OverridablePartKind)>,
) {
    match child {
        ChildNode::Element(el) => walk_parts(graph, file, el, path, out),
        ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
            for c in children {
                walk_child_parts(graph, file, c, path, out);
            }
        }
        ChildNode::Text { .. } => {}
    }
}

/// Partition an override's path against a child component instance's `cur_path`:
/// - `Some(vec![])` -> targets the child component instance itself
/// - `Some(tail)`   -> forwards `tail` into the child component's shadow tree
/// - `None`         -> does not target this child component instance
pub fn strip_prefix_for_part(ov_path: &[String], part_path: &[String]) -> Option<Vec<String>> {
    if ov_path.is_empty() || part_path.is_empty() {
        return None;
    }
    if override_path_matches(ov_path, part_path) {
        return Some(Vec::new());
    }
    // Try splitting `ov_path` at `k` (1..ov_path.len()) where `ov_path[..k]` matches `part_path`.
    // Prefer the longest matching prefix so `shell.hero.body.heading` strips `shell.hero`.
    for k in (1..ov_path.len()).rev() {
        if override_path_matches(&ov_path[..k], part_path) {
            return Some(ov_path[k..].to_vec());
        }
    }
    None
}

/// Resolve a list of variant names (from an `override` block) against `target_comp.variants`,
/// splitting boolean variants, exclusive group states (e.g. `lg` -> `size = "lg"`), and
/// unrecognized raw variant names.
pub fn resolve_variant_activations(
    target_comp: &ComponentDecl,
    variants: &[String],
) -> ResolvedVariantActivations {
    let mut out = ResolvedVariantActivations::default();
    for vname in variants {
        let mut matched = false;
        for vd in &target_comp.variants {
            match &vd.kind {
                VariantKind::Boolean { name, .. } if name == vname => {
                    out.bool_variants.insert(name.clone(), true);
                    matched = true;
                    break;
                }
                VariantKind::Exclusive { group, states, .. }
                    if states.iter().any(|s| s == vname) =>
                {
                    out.exclusive_variants.insert(group.clone(), vname.clone());
                    matched = true;
                    break;
                }
                _ => {}
            }
        }
        if !matched && !out.raw_variants.contains(vname) {
            out.raw_variants.push(vname.clone());
        }
    }
    out
}

/// Resolve a set of `OverrideNode`s passed to an instance of `target_comp` into a structured,
/// recursively nested [`ResolvedInstanceOverrides`] tree.
pub fn resolve_instance_overrides(
    graph: &PcGraph,
    target_file: &str,
    target_comp: &ComponentDecl,
    overrides: &[OverrideNode],
) -> ResolvedInstanceOverrides {
    resolve_instance_overrides_inner(graph, target_file, target_comp, overrides, 0)
}

fn resolve_instance_overrides_inner(
    graph: &PcGraph,
    target_file: &str,
    target_comp: &ComponentDecl,
    overrides: &[OverrideNode],
    depth: usize,
) -> ResolvedInstanceOverrides {
    let mut resolved = ResolvedInstanceOverrides::default();
    if overrides.is_empty() || depth > 12 {
        return resolved;
    }

    let parts = collect_overridable_parts(graph, target_file, target_comp);
    let root_name = target_comp
        .render
        .as_ref()
        .and_then(|r| r.name.as_deref());

    for part in &parts {
        match &part.kind {
            OverridablePartKind::Element { .. } => {
                let mut node_ov = ResolvedNodeOverride::default();
                for ov in overrides {
                    if override_path_matches(&ov.path, &part.name_path) {
                        node_ov.merge_from(ov);
                    }
                }
                if !node_ov.is_empty() {
                    if root_name.is_some() && part.name_path.len() == 1 {
                        for v in &node_ov.variants {
                            if !resolved.root_variants.contains(v) {
                                resolved.root_variants.push(v.clone());
                            }
                        }
                    }
                    resolved.elements.insert(part.field_name.clone(), node_ov);
                }
            }
            OverridablePartKind::Component {
                target_file: child_file,
                target_component: child_comp_name,
                ..
            } => {
                let mut direct = ResolvedNodeOverride::default();
                let mut forwarded: Vec<OverrideNode> = Vec::new();
                for ov in overrides {
                    if let Some(tail) = strip_prefix_for_part(&ov.path, &part.name_path) {
                        if tail.is_empty() {
                            direct.merge_from(ov);
                        } else {
                            forwarded.push(OverrideNode {
                                id: ov.id.clone(),
                                path: tail,
                                styles: ov.styles.clone(),
                                attrs: ov.attrs.clone(),
                                variants: ov.variants.clone(),
                                text: ov.text.clone(),
                                span: ov.span,
                            });
                        }
                    }
                }

                let nested = if !forwarded.is_empty() {
                    if let Some((_, child_comp)) =
                        graph.resolve_component(child_file, None, child_comp_name)
                    {
                        resolve_instance_overrides_inner(
                            graph,
                            child_file,
                            child_comp,
                            &forwarded,
                            depth + 1,
                        )
                    } else {
                        ResolvedInstanceOverrides::default()
                    }
                } else {
                    ResolvedInstanceOverrides::default()
                };

                let entry = ResolvedChildComponentOverride {
                    target_file: child_file.clone(),
                    target_component: child_comp_name.clone(),
                    direct,
                    nested: Box::new(nested),
                };
                if !entry.is_empty() {
                    resolved.children.insert(part.field_name.clone(), entry);
                }
            }
        }
    }

    resolved
}

/// One `override` block carrying its full lexical call-site provenance across N-hop nested
/// component forwarding (`Page › Hero › Card › Badge`).
#[derive(Debug, Clone)]
pub struct ScopedOverride {
    pub node: OverrideNode,
    /// File where this `override` was authored.
    pub author_file: String,
    /// Enclosing component name at the call site (or `None` for top-level frames).
    pub author_component: Option<String>,
    /// Canonical `virt_id` of the calling component instance that owns this `override`.
    pub author_instance_virt_id: String,
    /// AST `source_id` of the calling component instance.
    pub author_instance_source_id: String,
    /// Full override path originally written by the author (e.g. `["hero", "card", "badge", "pill"]`).
    pub original_path: Vec<String>,
    /// Remaining unconsumed path tail at the current component nesting depth.
    pub remaining_path: Vec<String>,
    /// Nesting depth of the caller (`0` = outermost page/frame; outer callers sort after inner
    /// callers so outer overrides always win in precedence order).
    pub caller_depth: usize,
    /// Active variants at the lexical call site where this override was authored.
    pub caller_variants: BTreeSet<String>,
}

/// Forward outer [`ScopedOverride`]s and local `el.overrides` across a component instance boundary.
///
/// Returns `(direct_on_instance, inner_for_shadow_tree)` where:
/// - `direct_on_instance` contains outer overrides targeting this component instance directly
///   (`strip_prefix_for_part == Some([])`, e.g. `override hero.btn { variant danger; style { ... } }`).
/// - `inner_for_shadow_tree` places this instance's own `local_overrides` first, followed by
///   forwarded outer override tails (preserving their original author metadata & path!) so outer
///   call sites always win over inner call sites — matching `eval.rs` and every target compiler.
#[allow(clippy::too_many_arguments)]
pub fn forward_scoped_overrides(
    outer_overrides: &[ScopedOverride],
    instance_cur_path: &[String],
    local_overrides: &[OverrideNode],
    author_file: &str,
    author_component: Option<&str>,
    author_instance_virt_id: &str,
    author_instance_source_id: &str,
    caller_depth: usize,
    caller_variants: &BTreeSet<String>,
) -> (Vec<ScopedOverride>, Vec<ScopedOverride>) {
    let mut direct = Vec::new();
    let mut inner = Vec::with_capacity(local_overrides.len() + outer_overrides.len());

    // 1. Local overrides authored directly on this component instantiation (innermost precedence).
    for ov in local_overrides {
        inner.push(ScopedOverride {
            node: ov.clone(),
            author_file: author_file.to_string(),
            author_component: author_component.map(str::to_string),
            author_instance_virt_id: author_instance_virt_id.to_string(),
            author_instance_source_id: author_instance_source_id.to_string(),
            original_path: ov.path.clone(),
            remaining_path: ov.path.clone(),
            caller_depth,
            caller_variants: caller_variants.clone(),
        });
    }

    // 2. Outer caller overrides targeting either this instance directly or forwarding inside it
    //    (appended AFTER local overrides so outer call sites deterministically outrank inner ones!).
    if !instance_cur_path.is_empty() {
        for ov in outer_overrides {
            if let Some(tail) = strip_prefix_for_part(&ov.remaining_path, instance_cur_path) {
                if tail.is_empty() {
                    direct.push(ov.clone());
                } else {
                    let mut forwarded = ov.clone();
                    forwarded.remaining_path = tail;
                    inner.push(forwarded);
                }
            }
        }
    }

    (direct, inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::MemoryFileLoader;

    fn single_file_graph(src: &str) -> PcGraph {
        let loader = MemoryFileLoader::default().with_file("test.pc", src);
        PcGraph::load("test.pc", &loader).expect("load")
    }

    #[test]
    fn resolves_three_hop_nested_overrides_and_exclusive_variants() {
        let src = r##"
target html

public component Badge {
  variant active
  variant size = sm | md | lg
  render span pill {
    text "0"
  }
}

public component Header {
  render header bar {
    h2 heading { text "Default" }
    Badge badge()
  }
}

public component Card {
  render article root {
    Header top()
  }
}

Card() {
  override top.heading {
    text "Hello"
    data-role: "hero"
    style { color: #ff4488 }
  }
  override top.badge {
    variant active
    variant lg
  }
  override top.badge.pill {
    text "99+"
    style { opacity: 0.9 }
  }
}
"##;
        let graph = single_file_graph(src);
        let doc = graph.entry_doc().unwrap();
        let card = doc.components.iter().find(|c| c.name == "Card").unwrap();
        let badge = doc.components.iter().find(|c| c.name == "Badge").unwrap();
        let inst = &doc.frames[0];

        let resolved = resolve_instance_overrides(&graph, "test.pc", card, &inst.overrides);
        let top = resolved.children.get("top").expect("top child override");
        let heading = top
            .nested
            .elements
            .get("heading")
            .expect("top.heading element override");
        assert_eq!(heading.text, Some(Expr::Str("Hello".into())));
        assert_eq!(heading.attrs.get("data-role"), Some(&Expr::Str("hero".into())));
        assert_eq!(heading.styles.len(), 1);

        let badge_ov = top
            .nested
            .children
            .get("badge")
            .expect("top.badge child override");
        let acts = resolve_variant_activations(badge, &badge_ov.direct.variants);
        assert_eq!(acts.bool_variants.get("active"), Some(&true));
        assert_eq!(acts.exclusive_variants.get("size").map(String::as_str), Some("lg"));

        let pill = badge_ov
            .nested
            .elements
            .get("pill")
            .expect("top.badge.pill element override");
        assert_eq!(pill.text, Some(Expr::Str("99+".into())));
        assert_eq!(pill.styles.len(), 1);
    }

    #[test]
    fn disambiguates_duplicate_leaf_names_deterministically() {
        let src = r#"
target html

public component SplitCard {
  render div root {
    div header {
      h3 title { text "Top" }
    }
    div footer {
      span title { text "Bottom" }
    }
  }
}

SplitCard() {
  override header.title { text "New Top" }
  override footer.title { text "New Bottom" }
}
"#;
        let graph = single_file_graph(src);
        let doc = graph.entry_doc().unwrap();
        let comp = doc.components.iter().find(|c| c.name == "SplitCard").unwrap();
        let parts = collect_overridable_parts(&graph, "test.pc", comp);
        let field_names: Vec<&str> = parts.iter().map(|p| p.field_name.as_str()).collect();
        assert!(field_names.contains(&"header_title"), "{field_names:?}");
        assert!(field_names.contains(&"footer_title"), "{field_names:?}");

        let resolved = resolve_instance_overrides(&graph, "test.pc", comp, &doc.frames[0].overrides);
        assert_eq!(
            resolved.elements.get("header_title").and_then(|o| o.text.clone()),
            Some(Expr::Str("New Top".into()))
        );
        assert_eq!(
            resolved.elements.get("footer_title").and_then(|o| o.text.clone()),
            Some(Expr::Str("New Bottom".into()))
        );
    }
}
