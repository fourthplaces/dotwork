use crate::identity::NodeRef;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Active live interactive edit transaction (slider scrub, canvas drag, color drag, Metal param scrub).
/// Guarantees 1 committed workspace transaction on dirty release, 0 on no-op or cancel,
/// and deterministic host-override rollback across Web HTML/Canvas and native Metal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveEditSession {
    pub edit_id: String,
    pub tx_group_id: String,
    pub doc_generation: u64,
    pub surface_id: String,
    pub target: NodeRef,
    #[serde(default)]
    pub origin_values: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub preview_values: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub preview_count: u64,
    #[serde(default)]
    pub dirty: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditSessionState {
    #[serde(default)]
    pub active: Option<ActiveEditSession>,
    #[serde(default)]
    pub next_seq: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum EditSessionEvent {
    Begin {
        #[serde(rename = "docGeneration")]
        doc_generation: u64,
        #[serde(rename = "surfaceId")]
        surface_id: String,
        target: NodeRef,
        #[serde(default, rename = "originValues")]
        origin_values: BTreeMap<String, serde_json::Value>,
        #[serde(default, rename = "txGroupId")]
        tx_group_id: Option<String>,
    },
    Preview {
        #[serde(rename = "editId")]
        edit_id: String,
        #[serde(rename = "docGeneration")]
        doc_generation: u64,
        values: BTreeMap<String, serde_json::Value>,
    },
    Commit {
        #[serde(rename = "editId")]
        edit_id: String,
        #[serde(rename = "docGeneration")]
        doc_generation: u64,
    },
    Cancel {
        #[serde(default, rename = "editId")]
        edit_id: Option<String>,
    },
    DocumentChanged {
        #[serde(rename = "docGeneration")]
        doc_generation: u64,
    },
    TargetDeleted {
        #[serde(rename = "targetId")]
        target_id: String,
    },
}

/// Pure, declarative side-effect commands emitted by `transition_edit_session` for the host
/// side-effect engine (Web `stageEngine`/`workspaceService` or Swift `BrushworkAuthoringAdapter`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EditSessionEffect {
    ApplyHostOverride {
        #[serde(rename = "editId")]
        edit_id: String,
        #[serde(rename = "surfaceId")]
        surface_id: String,
        target: NodeRef,
        values: BTreeMap<String, serde_json::Value>,
    },
    RevertHostOverride {
        #[serde(rename = "editId")]
        edit_id: String,
        #[serde(rename = "surfaceId")]
        surface_id: String,
        target: NodeRef,
    },
    ReleaseHostOverride {
        #[serde(rename = "editId")]
        edit_id: String,
        #[serde(rename = "surfaceId")]
        surface_id: String,
        target: NodeRef,
    },
    CommitWorkspaceTransaction {
        #[serde(rename = "editId")]
        edit_id: String,
        #[serde(rename = "txGroupId")]
        tx_group_id: String,
        #[serde(rename = "docGeneration")]
        doc_generation: u64,
        #[serde(rename = "surfaceId")]
        surface_id: String,
        target: NodeRef,
        #[serde(rename = "originValues")]
        origin_values: BTreeMap<String, serde_json::Value>,
        #[serde(rename = "committedValues")]
        committed_values: BTreeMap<String, serde_json::Value>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditSessionTransitionResult {
    pub state: EditSessionState,
    pub changed: bool,
    pub effects: Vec<EditSessionEffect>,
}

fn values_differ(
    origin: &BTreeMap<String, serde_json::Value>,
    preview: &BTreeMap<String, serde_json::Value>,
) -> bool {
    for (k, v) in preview {
        match origin.get(k) {
            Some(ov) if ov == v => {}
            _ => return true,
        }
    }
    false
}

/// Pure, synchronous edit-session statechart (`Begin` → `Preview`* → `Commit` | `Cancel`).
pub fn transition_edit_session(
    current: &EditSessionState,
    event: EditSessionEvent,
) -> EditSessionTransitionResult {
    let mut next = current.clone();
    let mut effects: Vec<EditSessionEffect> = Vec::new();

    match event {
        EditSessionEvent::Begin {
            doc_generation,
            surface_id,
            target,
            origin_values,
            tx_group_id,
        } => {
            // If an edit was already active, cleanly revert its live host override before superseding.
            if let Some(prev) = next.active.take() {
                effects.push(EditSessionEffect::RevertHostOverride {
                    edit_id: prev.edit_id,
                    surface_id: prev.surface_id,
                    target: prev.target,
                });
            }
            next.next_seq = next.next_seq.saturating_add(1);
            let seq = next.next_seq;
            let edit_id = format!("edit-{seq}");
            let tx_group = tx_group_id
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("tx-edit-{seq}"));
            next.active = Some(ActiveEditSession {
                edit_id,
                tx_group_id: tx_group,
                doc_generation,
                surface_id,
                target,
                preview_values: origin_values.clone(),
                origin_values,
                preview_count: 0,
                dirty: false,
            });
            EditSessionTransitionResult {
                state: next,
                changed: true,
                effects,
            }
        }
        EditSessionEvent::Preview {
            edit_id,
            doc_generation,
            values,
        } => {
            let Some(active) = next.active.as_mut() else {
                return EditSessionTransitionResult {
                    state: current.clone(),
                    changed: false,
                    effects,
                };
            };
            // Strict fence: ignore previews targeting a stale edit_id or document generation.
            if active.edit_id != edit_id || active.doc_generation != doc_generation {
                return EditSessionTransitionResult {
                    state: current.clone(),
                    changed: false,
                    effects,
                };
            }
            for (k, v) in values {
                active.preview_values.insert(k, v);
            }
            active.preview_count = active.preview_count.saturating_add(1);
            active.dirty = values_differ(&active.origin_values, &active.preview_values);
            effects.push(EditSessionEffect::ApplyHostOverride {
                edit_id: active.edit_id.clone(),
                surface_id: active.surface_id.clone(),
                target: active.target.clone(),
                values: active.preview_values.clone(),
            });
            EditSessionTransitionResult {
                state: next,
                changed: true,
                effects,
            }
        }
        EditSessionEvent::Commit {
            edit_id,
            doc_generation,
        } => {
            let Some(ref active) = next.active else {
                return EditSessionTransitionResult {
                    state: current.clone(),
                    changed: false,
                    effects,
                };
            };
            if active.edit_id != edit_id || active.doc_generation != doc_generation {
                return EditSessionTransitionResult {
                    state: current.clone(),
                    changed: false,
                    effects,
                };
            }
            let finished = next.active.take().unwrap();
            if finished.dirty {
                effects.push(EditSessionEffect::CommitWorkspaceTransaction {
                    edit_id: finished.edit_id.clone(),
                    tx_group_id: finished.tx_group_id,
                    doc_generation: finished.doc_generation,
                    surface_id: finished.surface_id.clone(),
                    target: finished.target.clone(),
                    origin_values: finished.origin_values,
                    committed_values: finished.preview_values,
                });
                effects.push(EditSessionEffect::ReleaseHostOverride {
                    edit_id: finished.edit_id,
                    surface_id: finished.surface_id,
                    target: finished.target,
                });
            } else {
                // Zero-delta release: 0 workspace commits, clean host rollback.
                effects.push(EditSessionEffect::RevertHostOverride {
                    edit_id: finished.edit_id,
                    surface_id: finished.surface_id,
                    target: finished.target,
                });
            }
            EditSessionTransitionResult {
                state: next,
                changed: true,
                effects,
            }
        }
        EditSessionEvent::Cancel { edit_id } => {
            let Some(ref active) = next.active else {
                return EditSessionTransitionResult {
                    state: current.clone(),
                    changed: false,
                    effects,
                };
            };
            if let Some(expected_id) = edit_id {
                if active.edit_id != expected_id {
                    return EditSessionTransitionResult {
                        state: current.clone(),
                        changed: false,
                        effects,
                    };
                }
            }
            let cancelled = next.active.take().unwrap();
            effects.push(EditSessionEffect::RevertHostOverride {
                edit_id: cancelled.edit_id,
                surface_id: cancelled.surface_id,
                target: cancelled.target,
            });
            EditSessionTransitionResult {
                state: next,
                changed: true,
                effects,
            }
        }
        EditSessionEvent::DocumentChanged { doc_generation } => {
            let should_abort = next
                .active
                .as_ref()
                .map(|a| a.doc_generation != doc_generation)
                .unwrap_or(false);
            if !should_abort {
                return EditSessionTransitionResult {
                    state: current.clone(),
                    changed: false,
                    effects,
                };
            }
            let aborted = next.active.take().unwrap();
            effects.push(EditSessionEffect::RevertHostOverride {
                edit_id: aborted.edit_id,
                surface_id: aborted.surface_id,
                target: aborted.target,
            });
            EditSessionTransitionResult {
                state: next,
                changed: true,
                effects,
            }
        }
        EditSessionEvent::TargetDeleted { target_id } => {
            let matches_target = next
                .active
                .as_ref()
                .map(|a| {
                    a.target.primary_id() == target_id
                        || a.target.runtime_id == target_id
                        || a.target.source_id.as_deref() == Some(target_id.as_str())
                })
                .unwrap_or(false);
            if !matches_target {
                return EditSessionTransitionResult {
                    state: current.clone(),
                    changed: false,
                    effects,
                };
            }
            let aborted = next.active.take().unwrap();
            effects.push(EditSessionEffect::RevertHostOverride {
                edit_id: aborted.edit_id,
                surface_id: aborted.surface_id,
                target: aborted.target,
            });
            EditSessionTransitionResult {
                state: next,
                changed: true,
                effects,
            }
        }
    }
}
