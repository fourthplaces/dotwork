use serde::{Deserialize, Serialize};

/// Immutable pre-event snapshot of every layer that participates in Escape unwinding.
/// Computed ONCE before any domain reducer mutates state so all owning reducers stay Wall 8 compliant
/// and one Escape press can never dismiss two layers simultaneously.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EscapeContext {
    #[serde(default)]
    pub active_gesture: bool,
    #[serde(default)]
    pub shortcuts_open: bool,
    #[serde(default)]
    pub history_active: bool,
    #[serde(default)]
    pub history_prepared: bool,
    #[serde(default)]
    pub modal_doodle: bool,
    #[serde(default)]
    pub modal_new_project: bool,
    #[serde(default)]
    pub placing_comment: bool,
    #[serde(default)]
    pub preview_mode: bool,
    #[serde(default)]
    pub has_design_popover: bool,
    #[serde(default)]
    pub doodle_mode_active: bool,
    #[serde(default)]
    pub has_selected_timeline_item: bool,
    #[serde(default)]
    pub has_active_dock_lens: bool,
    #[serde(default)]
    pub has_selected_style_mixin: bool,
    #[serde(default)]
    pub has_draft_pin: bool,
    #[serde(default)]
    pub has_pin_selected: bool,
    #[serde(default)]
    pub top_scope_is_component: bool,
    #[serde(default)]
    pub top_scope_is_isolated: bool,
    #[serde(default)]
    pub has_focused_entity: bool,
    #[serde(default)]
    pub selection_count: usize,
    #[serde(default)]
    pub top_component_virt_id_matches_selection: bool,
    #[serde(default)]
    pub scope_stack_len: usize,
    #[serde(default)]
    pub follow_mode_active: bool,
}

/// Specific single-layer selection/scope unwind step (reused by both `ui/escapePressed` and `ui/scopeBackPressed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SelectionUnwindAction {
    ClearDraftPin,
    ClearPinSelection,
    ExitComponentIsolation,
    ClearFocusedEntity,
    ClearMultiSelection,
    SelectWorkshopComponentRoot,
    PopComponentScope,
    ClearSingleSelection,
    PopMountScope,
    None,
}

/// Authoritative single decision produced by `decide_escape` for one `ui/escapePressed` event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EscapeDecision {
    CancelActiveGesture,
    CloseShortcutsModal,
    DismissHistoryPrepared,
    ExitHistoryMode,
    CloseBlockingModal,
    ExitCommentPlacement,
    ExitPreviewMode,
    CloseDesignPopover,
    ExitDoodleMode,
    ClearTimelineSelection,
    CloseDockLens,
    ClearStyleMixin,
    UnwindSelection { action: SelectionUnwindAction },
    ExitFollowMode,
    Noop,
}

/// Computes the exact single selection/scope unwind step for `ui/scopeBackPressed` or selection-phase Escape.
pub fn decide_selection_unwind(ctx: &EscapeContext) -> SelectionUnwindAction {
    if ctx.has_draft_pin {
        SelectionUnwindAction::ClearDraftPin
    } else if ctx.has_pin_selected {
        SelectionUnwindAction::ClearPinSelection
    } else if ctx.top_scope_is_component && ctx.top_scope_is_isolated {
        SelectionUnwindAction::ExitComponentIsolation
    } else if ctx.has_focused_entity {
        SelectionUnwindAction::ClearFocusedEntity
    } else if ctx.selection_count > 1 {
        SelectionUnwindAction::ClearMultiSelection
    } else if ctx.top_scope_is_component {
        if ctx.selection_count == 1 && !ctx.top_component_virt_id_matches_selection {
            SelectionUnwindAction::SelectWorkshopComponentRoot
        } else {
            SelectionUnwindAction::PopComponentScope
        }
    } else if ctx.selection_count == 1 {
        SelectionUnwindAction::ClearSingleSelection
    } else if ctx.scope_stack_len > 1 {
        SelectionUnwindAction::PopMountScope
    } else {
        SelectionUnwindAction::None
    }
}

/// Computes the single authoritative layer dismissed by one `ui/escapePressed` event.
///
/// Authoritative priority table (strictly one layer per press):
/// 1. Active pointer gesture / ephemeral drag (`CancelActiveGesture`)
/// 2. Blocking modal (`modals.doodle || modals.newProject` — matches `reducer.test.ts:168-203`)
/// 3. Canvas comment placement mode (`canvas.placingComment`)
/// 4. Preview mode (`workspace.previewMode`)
/// 5. Design popover (`workspace.designPopover` — fixes double-dismissal with `activeDockLens`!)
/// 6. Doodle pen mode (`session.doodleMode !== 'off'`)
/// 7. Timeline item selection (`stage.selectedTimelineItem`)
/// 8. Active dock lens (`stage.activeDockLens`)
/// 9. Selected style mixin (`stage.selectedStyleMixin`)
/// 10. Selection / focus / Component Workshop / mount scope unwind (`UnwindSelection`)
/// 11. Multiplayer follow mode (`session.followMode` / `followingPeerId`)
pub fn decide_escape(ctx: &EscapeContext) -> EscapeDecision {
    if ctx.active_gesture {
        return EscapeDecision::CancelActiveGesture;
    }
    if ctx.shortcuts_open {
        return EscapeDecision::CloseShortcutsModal;
    }
    if ctx.history_active {
        return if ctx.history_prepared {
            EscapeDecision::DismissHistoryPrepared
        } else {
            EscapeDecision::ExitHistoryMode
        };
    }
    if ctx.modal_doodle || ctx.modal_new_project {
        return EscapeDecision::CloseBlockingModal;
    }
    if ctx.placing_comment {
        return EscapeDecision::ExitCommentPlacement;
    }
    if ctx.preview_mode {
        return EscapeDecision::ExitPreviewMode;
    }
    if ctx.has_design_popover {
        return EscapeDecision::CloseDesignPopover;
    }
    if ctx.doodle_mode_active {
        return EscapeDecision::ExitDoodleMode;
    }
    if ctx.has_selected_timeline_item {
        return EscapeDecision::ClearTimelineSelection;
    }
    if ctx.has_active_dock_lens {
        return EscapeDecision::CloseDockLens;
    }
    let sel_action = decide_selection_unwind(ctx);
    if sel_action != SelectionUnwindAction::None {
        return EscapeDecision::UnwindSelection { action: sel_action };
    }
    if ctx.has_selected_style_mixin {
        return EscapeDecision::ClearStyleMixin;
    }
    if ctx.follow_mode_active {
        return EscapeDecision::ExitFollowMode;
    }
    EscapeDecision::Noop
}
