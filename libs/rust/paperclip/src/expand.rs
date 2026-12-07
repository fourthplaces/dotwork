//! Target-agnostic canonical component & slot expansion primitives (`paperclip::expand`).
//!
//! Single source of truth shared by:
//! - `paperclip::tree` (Tier 1 Designer / Layers tree projection),
//! - `paperclip-html` (HTML/CSS VDOM + `SlotStart`/`SlotEnd` comment anchors),
//! - `paperclip::eval` / Tier 2 on-demand node inspection.
//!
//! Owns:
//! - Canonical opaque `virt_id` generation ([`make_virt_id`]),
//! - Per-branch component recursion / cycle detection ([`CycleStack`]),
//! - Strict component slot declaration collection ([`collect_declared_slots`]) — never leaks slots
//!   from nested component definitions or fallback instances,
//! - Canonical instance slot partitioning ([`partition_instance_slots`]) matching the exact
//!   precedence rules of the live renderer (`explicit insert` > `direct children` for `"children"`,
//!   last-wins for duplicate `insert` with diagnostics, unknown slot diagnostics).

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::ast::{ChildNode, ComponentDecl, ElementNode};
use crate::semantic::PcGraph;

/// Hard upper bound on nested component expansion depth across all evaluators.
pub const MAX_EXPANSION_DEPTH: usize = 16;

/// Canonical virtual identity generator shared by DesignerTree, HTML VDOM, and Inspector.
///
/// Format: `source_id` at root scope (`instance_stack` empty), or
/// `"{inst1}.{inst2}.{source_id}"` inside nested component instances.
/// Callers MUST treat the returned `virt_id` as opaque (never parse or split it).
pub fn make_virt_id(source_id: &str, instance_stack: &[String]) -> String {
    if instance_stack.is_empty() {
        source_id.to_string()
    } else {
        format!("{}.{source_id}", instance_stack.join("."))
    }
}

/// Lifecycle state of an exposed slot on a component instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SlotState {
    /// Caller supplied an explicit `insert <name> { ... }` or direct children (for `"children"`).
    Filled,
    /// Unfilled; rendering the defining component's default fallback preview children.
    Fallback,
    /// Unfilled and the defining component declared no fallback children.
    Empty,
    /// Slot was declared inside another slot's fallback branch that was replaced by an enclosing fill.
    Unrendered,
}

/// A `slot <name> { ... }` declaration authored directly inside a component's own `render` body.
#[derive(Debug, Clone)]
pub struct DeclaredSlot<'a> {
    pub id: &'a str,
    pub name: &'a str,
    /// If this slot was declared inside another slot's fallback branch, holds the enclosing slot's name.
    pub enclosing_slot: Option<&'a str>,
    pub fallback_children: &'a [ChildNode],
}

/// Warning emitted when an instance's slot fills are ambiguous or target an undeclared slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SlotFillWarning {
    /// Multiple `insert <name>` blocks on the same instance (renderer keeps the last one).
    DuplicateInsert { slot_name: String, insert_id: String },
    /// Both an explicit `insert children` and direct children were supplied (explicit wins).
    ShadowedDirectChildren { instance_id: String },
    /// An `insert <name>` targets a slot not declared on the defining component.
    UnknownSlot { slot_name: String, insert_id: String },
}

/// Resolved state of a single declared slot on a component instance.
#[derive(Debug, Clone)]
pub struct ResolvedInstanceSlot<'a> {
    pub slot_def_id: &'a str,
    pub slot_name: &'a str,
    /// Canonical `virt_id` matching the live renderer's `SlotStart`/`SlotEnd` anchor (`{inst_virt}.{slot_def_id}`).
    pub virt_id: String,
    /// Explicit `insert` AST node ID if caller wrote `insert <name> { ... }`; `None` otherwise (never `instance.id`).
    pub explicit_insert_id: Option<&'a str>,
    /// Resolved state (`Filled`, `Fallback`, `Empty`, or `Unrendered`).
    pub state: SlotState,
    /// Caller-supplied children when `state == SlotState::Filled`.
    pub inserted_children: Vec<&'a ChildNode>,
    /// Defining component's fallback children (rendered when `state == SlotState::Fallback`).
    pub fallback_children: &'a [ChildNode],
}

/// Extra `insert <unknown>` or orphan child attached to an instance that does not map to a declared slot.
#[derive(Debug, Clone)]
pub enum UnmatchedInstanceChild<'a> {
    UnknownInsert {
        id: &'a str,
        name: &'a str,
        children: &'a [ChildNode],
    },
    OrphanChild(&'a ChildNode),
}

/// Complete canonical slot partition for a component instance.
#[derive(Debug, Clone)]
pub struct InstanceSlotPartition<'a> {
    pub owner_instance_virt_id: String,
    pub inner_instance_stack: Vec<String>,
    pub slots: Vec<ResolvedInstanceSlot<'a>>,
    pub unmatched: Vec<UnmatchedInstanceChild<'a>>,
    pub warnings: Vec<SlotFillWarning>,
}

/// Per-branch cycle detector for component expansion.
///
/// Unlike a shared `HashSet`, siblings that instantiate the same component do NOT block each other;
/// only true ancestor-to-descendant recursion (or exceeding [`MAX_EXPANSION_DEPTH`]) trips the guard.
#[derive(Debug, Clone, Default)]
pub struct CycleStack {
    active: Vec<(String, String)>,
}

impl CycleStack {
    pub fn new() -> Self {
        Self { active: Vec::new() }
    }

    pub fn depth(&self) -> usize {
        self.active.len()
    }

    /// Attempt to enter `(file, component_name)`. Returns `false` if already on the active branch
    /// or if [`MAX_EXPANSION_DEPTH`] would be exceeded.
    pub fn enter(&mut self, file: &str, component_name: &str) -> bool {
        if self.active.len() >= MAX_EXPANSION_DEPTH {
            return false;
        }
        if self
            .active
            .iter()
            .any(|(f, c)| f == file && c == component_name)
        {
            return false;
        }
        self.active
            .push((file.to_string(), component_name.to_string()));
        true
    }

    pub fn exit(&mut self) {
        self.active.pop();
    }
}

/// Resolve a component instance reference `(file, el)` using the canonical `PcGraph` resolver.
pub fn resolve_instance_component<'a>(
    graph: &'a PcGraph,
    file: &str,
    el: &ElementNode,
) -> Option<(String, &'a ComponentDecl)> {
    graph.resolve_component(file, el.namespace.as_deref(), &el.tag)
}

/// Collect all `ChildNode::Slot` declarations authored directly inside `comp.render`.
///
/// Strictly stops at nested component definitions: never hoists slots from child component
/// instances (neither regular children nor fallback preview instances). Slots authored directly
/// inside another slot's fallback branch ARE collected with `enclosing_slot = Some(parent_name)`
/// so they match `paperclip-html`'s runtime resolution and receive `SlotState::Unrendered` when
/// the enclosing slot is filled.
pub fn collect_declared_slots<'a>(comp: &'a ComponentDecl) -> Vec<DeclaredSlot<'a>> {
    let mut out = Vec::new();
    let mut seen: HashSet<&'a str> = HashSet::new();
    if let Some(ref render) = comp.render {
        collect_slots_in_authored_element(render, None, &mut seen, &mut out);
    }
    out
}

fn collect_slots_in_authored_element<'a>(
    el: &'a ElementNode,
    enclosing_slot: Option<&'a str>,
    seen: &mut HashSet<&'a str>,
    out: &mut Vec<DeclaredSlot<'a>>,
) {
    for child in &el.children {
        collect_slots_in_authored_child(child, enclosing_slot, seen, out);
    }
}

fn collect_slots_in_authored_child<'a>(
    child: &'a ChildNode,
    enclosing_slot: Option<&'a str>,
    seen: &mut HashSet<&'a str>,
    out: &mut Vec<DeclaredSlot<'a>>,
) {
    match child {
        ChildNode::Element(el) => {
            // Walk only the call-site authored children inside this component (e.g. `insert body { slot content }`),
            // NEVER into the referenced component's definition!
            collect_slots_in_authored_element(el, enclosing_slot, seen, out);
        }
        ChildNode::Slot {
            id, name, children, ..
        } => {
            if seen.insert(name.as_str()) {
                out.push(DeclaredSlot {
                    id: id.as_str(),
                    name: name.as_str(),
                    enclosing_slot,
                    fallback_children: children.as_slice(),
                });
            }
            for nested in children {
                collect_slots_in_authored_child(nested, Some(name.as_str()), seen, out);
            }
        }
        ChildNode::Insert { children, .. } => {
            for nested in children {
                collect_slots_in_authored_child(nested, enclosing_slot, seen, out);
            }
        }
        ChildNode::Text { .. } => {}
    }
}

/// Partition an instance's children against its defining component's declared slots using the
/// exact precedence rules of `paperclip-html`:
/// - Explicit `insert <name> { ... }` fills `<name>` (if repeated, last wins + warning).
/// - Direct non-insert children fill `"children"` ONLY when no explicit `insert children` exists
///   (if both exist, explicit wins + warning).
/// - Slots declared inside a filled enclosing slot's fallback become [`SlotState::Unrendered`].
pub fn partition_instance_slots<'a>(
    instance: &'a ElementNode,
    def_comp: &'a ComponentDecl,
    caller_stack: &[String],
) -> InstanceSlotPartition<'a> {
    let owner_instance_virt_id = make_virt_id(&instance.id, caller_stack);
    let mut inner_instance_stack = caller_stack.to_vec();
    inner_instance_stack.push(instance.id.clone());

    let declared = collect_declared_slots(def_comp);
    let declared_names: HashSet<&str> = declared.iter().map(|s| s.name).collect();

    let mut explicit_inserts: BTreeMap<&'a str, (&'a str, Vec<&'a ChildNode>)> = BTreeMap::new();
    let mut direct_children: Vec<&'a ChildNode> = Vec::new();
    let mut unmatched: Vec<UnmatchedInstanceChild<'a>> = Vec::new();
    let mut warnings: Vec<SlotFillWarning> = Vec::new();

    for ch in &instance.children {
        match ch {
            ChildNode::Insert {
                id, name, children, ..
            } => {
                if declared_names.contains(name.as_str()) {
                    if explicit_inserts.contains_key(name.as_str()) {
                        warnings.push(SlotFillWarning::DuplicateInsert {
                            slot_name: name.clone(),
                            insert_id: id.clone(),
                        });
                    }
                    // Last-wins matches `css.rs:1277`.
                    explicit_inserts.insert(name.as_str(), (id.as_str(), children.iter().collect()));
                } else {
                    warnings.push(SlotFillWarning::UnknownSlot {
                        slot_name: name.clone(),
                        insert_id: id.clone(),
                    });
                    unmatched.push(UnmatchedInstanceChild::UnknownInsert {
                        id: id.as_str(),
                        name: name.as_str(),
                        children: children.as_slice(),
                    });
                }
            }
            other => {
                direct_children.push(other);
            }
        }
    }

    let has_children_slot = declared_names.contains("children");
    let has_explicit_children_insert = explicit_inserts.contains_key("children");

    if !direct_children.is_empty() {
        if has_explicit_children_insert {
            // Explicit `insert children` wins (matches `css.rs:1293`).
            warnings.push(SlotFillWarning::ShadowedDirectChildren {
                instance_id: instance.id.clone(),
            });
        } else if !has_children_slot {
            for ch in direct_children.drain(..) {
                unmatched.push(UnmatchedInstanceChild::OrphanChild(ch));
            }
        }
    }

    // Track which slots are filled so nested slots declared inside a filled slot's fallback
    // are accurately classified as `SlotState::Unrendered`.
    let mut filled_slot_names: HashSet<&str> = HashSet::new();
    for name in explicit_inserts.keys() {
        filled_slot_names.insert(*name);
    }
    if has_children_slot && !has_explicit_children_insert && !direct_children.is_empty() {
        filled_slot_names.insert("children");
    }

    let mut slots = Vec::with_capacity(declared.len());
    for decl in declared {
        let virt_id = make_virt_id(decl.id, &inner_instance_stack);

        // If declared inside an enclosing slot that was filled (or itself unrendered), it is never rendered.
        if let Some(enc) = decl.enclosing_slot {
            if filled_slot_names.contains(enc) {
                slots.push(ResolvedInstanceSlot {
                    slot_def_id: decl.id,
                    slot_name: decl.name,
                    virt_id,
                    explicit_insert_id: explicit_inserts.get(decl.name).map(|(id, _)| *id),
                    state: SlotState::Unrendered,
                    inserted_children: Vec::new(),
                    fallback_children: decl.fallback_children,
                });
                continue;
            }
        }

        if let Some((insert_id, inserted)) = explicit_inserts.remove(decl.name) {
            slots.push(ResolvedInstanceSlot {
                slot_def_id: decl.id,
                slot_name: decl.name,
                virt_id,
                explicit_insert_id: Some(insert_id),
                state: SlotState::Filled,
                inserted_children: inserted,
                fallback_children: decl.fallback_children,
            });
        } else if decl.name == "children" && !direct_children.is_empty() {
            let inserted = std::mem::take(&mut direct_children);
            slots.push(ResolvedInstanceSlot {
                slot_def_id: decl.id,
                slot_name: decl.name,
                virt_id,
                explicit_insert_id: None,
                state: SlotState::Filled,
                inserted_children: inserted,
                fallback_children: decl.fallback_children,
            });
        } else if !decl.fallback_children.is_empty() {
            slots.push(ResolvedInstanceSlot {
                slot_def_id: decl.id,
                slot_name: decl.name,
                virt_id,
                explicit_insert_id: None,
                state: SlotState::Fallback,
                inserted_children: Vec::new(),
                fallback_children: decl.fallback_children,
            });
        } else {
            slots.push(ResolvedInstanceSlot {
                slot_def_id: decl.id,
                slot_name: decl.name,
                virt_id,
                explicit_insert_id: None,
                state: SlotState::Empty,
                inserted_children: Vec::new(),
                fallback_children: decl.fallback_children,
            });
        }
    }

    InstanceSlotPartition {
        owner_instance_virt_id,
        inner_instance_stack,
        slots,
        unmatched,
        warnings,
    }
}
