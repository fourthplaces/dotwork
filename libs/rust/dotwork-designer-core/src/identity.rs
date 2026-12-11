use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Defining component metadata when a `NodeRef` points at a component instance root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentRef {
    pub file: String,
    pub name: String,
}

/// Lifecycle state for a `slot` target in Paperclip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SlotState {
    Filled,
    Fallback,
    Empty,
    Unrendered,
}

/// Scoped identity for any rendered node across surfaces, repeated instances, and nested `<Mount>`s.
/// Mirrors `libs/stage-protocol/src/interaction.ts` (`NodeRef`) 1:1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeRef {
    pub target_id: String,
    pub surface_id: String,
    /// Source IDs of nested `<Mount>` boundaries from root to leaf. Empty at top level.
    #[serde(default)]
    pub mount_path: Vec<String>,
    /// Unique runtime identity within the surface (disambiguates repeated instances).
    pub runtime_id: String,
    /// Canonical opaque virtual ID shared with Rust DesignerTree & HTML VDOM (never parse/split).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub virt_id: Option<String>,
    /// Optional `.pc` AST provenance (non-unique across multiple instances).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    /// Optional `.pc` file path owning `source_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
    /// Optional call-site chain for instance-scoped override edits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_path: Option<Vec<String>>,
    /// Optional defining component metadata when this node is a component instance root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_ref: Option<ComponentRef>,
    /// For `slot` targets: declared slot name, lifecycle state, and owning instance `virtId`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_state: Option<SlotState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_virt_id: Option<String>,
}

impl NodeRef {
    /// Primary canonical string identifier used for legacy `SelectionState.entityId` interop.
    pub fn primary_id(&self) -> &str {
        self.virt_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.runtime_id)
    }
}

/// 5-tuple async hit-test validation fence preventing stale responses across
/// document switches, surface swaps, new pointer gestures, layout revisions, and request order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HitFence {
    pub doc_generation: u64,
    pub surface_id: String,
    pub gesture_generation: u64,
    pub layout_revision: u64,
    pub request_seq: u64,
}

/// Validates an incoming async hit-test response fence against the currently expected fence.
///
/// Rules:
/// - `doc_generation`, `surface_id`, `gesture_generation`, and `request_seq` must match exactly.
/// - `incoming.layout_revision` must be >= `expected.layout_revision` (never accept an older layout).
pub fn validate_hit_fence(expected: &HitFence, incoming: &HitFence) -> bool {
    expected.doc_generation == incoming.doc_generation
        && expected.surface_id == incoming.surface_id
        && expected.gesture_generation == incoming.gesture_generation
        && expected.request_seq == incoming.request_seq
        && incoming.layout_revision >= expected.layout_revision
}

/// Canonical equality between two `NodeRef`s across surfaces, nested mounts, and repeated instances.
///
/// Repeated component instances that share a `source_id` are NOT equal unless they also match
/// on `target_id`, `surface_id`, `mount_path`, `instance_path`, and canonical `virt_id`/`runtime_id`.
pub fn canonical_node_eq(a: &NodeRef, b: &NodeRef) -> bool {
    if a.target_id != b.target_id
        || a.surface_id != b.surface_id
        || a.mount_path != b.mount_path
        || a.slot_name != b.slot_name
    {
        return false;
    }
    if let (Some(av), Some(bv)) = (a.virt_id.as_deref(), b.virt_id.as_deref()) {
        if !av.is_empty() && !bv.is_empty() {
            return av == bv;
        }
    }
    if a.instance_path != b.instance_path {
        return false;
    }
    a.runtime_id == b.runtime_id
}

/// Resolves an opaque ID to its canonical representative via `canonical_aliases` (if mapped).
pub fn resolve_canonical_id<'a>(
    id: &'a str,
    canonical_aliases: &'a BTreeMap<String, String>,
) -> &'a str {
    canonical_aliases
        .get(id)
        .map(String::as_str)
        .unwrap_or(id)
}

/// Finds the index of `target_id` inside `ids` using exact match first, then canonical alias match.
pub fn canonical_match_index(
    ids: &[String],
    target_id: &str,
    canonical_aliases: &BTreeMap<String, String>,
) -> Option<usize> {
    if let Some(exact) = ids.iter().position(|id| id == target_id) {
        return Some(exact);
    }
    if canonical_aliases.is_empty() {
        return None;
    }
    let target_canon = resolve_canonical_id(target_id, canonical_aliases);
    ids.iter().position(|existing| {
        existing == target_canon || resolve_canonical_id(existing, canonical_aliases) == target_canon
    })
}

/// Remaps a scoped ID such as `scope::base@2` or plain `base` through `id_remap`.
/// Returns `Some(remapped)` only when a mapping was actually found.
pub fn remap_scoped_id(id: &str, id_remap: &BTreeMap<String, String>) -> Option<String> {
    if id.is_empty() {
        return None;
    }
    if let Some(direct) = id_remap.get(id) {
        return Some(direct.clone());
    }
    let (prefix, rest) = match id.find("::") {
        Some(idx) => (&id[..idx + 2], &id[idx + 2..]),
        None => ("", id),
    };
    let (base, suffix) = split_at_numeric_suffix(rest);
    let mapped_base = id_remap.get(base)?;
    Some(format!("{prefix}{mapped_base}{suffix}"))
}

fn split_at_numeric_suffix(rest: &str) -> (&str, &str) {
    if let Some(at_idx) = rest.rfind('@') {
        let digits = &rest[at_idx + 1..];
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return (&rest[..at_idx], &rest[at_idx..]);
        }
    }
    (rest, "")
}

/// Remaps all ID fields of a `NodeRef` (including `mount_path` and `instance_path`) via `id_remap`.
pub fn remap_node_ref(node_ref: &NodeRef, id_remap: &BTreeMap<String, String>) -> NodeRef {
    let mut next = node_ref.clone();
    if let Some(mapped) = remap_scoped_id(&node_ref.runtime_id, id_remap) {
        next.runtime_id = mapped;
    }
    if let Some(ref virt) = node_ref.virt_id {
        if let Some(mapped) = remap_scoped_id(virt, id_remap) {
            next.virt_id = Some(mapped);
        }
    }
    if let Some(ref src) = node_ref.source_id {
        if let Some(mapped) = remap_scoped_id(src, id_remap) {
            next.source_id = Some(mapped);
        }
    }
    if let Some(ref owner) = node_ref.owner_virt_id {
        if let Some(mapped) = remap_scoped_id(owner, id_remap) {
            next.owner_virt_id = Some(mapped);
        }
    }
    next.mount_path = node_ref
        .mount_path
        .iter()
        .map(|seg| remap_scoped_id(seg, id_remap).unwrap_or_else(|| seg.clone()))
        .collect();
    if let Some(ref inst_path) = node_ref.instance_path {
        next.instance_path = Some(
            inst_path
                .iter()
                .map(|seg| remap_scoped_id(seg, id_remap).unwrap_or_else(|| seg.clone()))
                .collect(),
        );
    }
    next
}
