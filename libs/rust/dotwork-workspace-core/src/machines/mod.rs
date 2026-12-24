//! Compiled Tinkertank Rust state machines for Take and Staged Draft lifecycles,
//! complete with pure transition handlers and exhaustive `bfs_verify` model-checking support.

pub mod staged_draft_gen;
pub mod take_lifecycle_gen;

use staged_draft_gen::{
    StagedDraftData, StagedDraftEvent, StagedDraftPure, StagedDraftState,
};
use take_lifecycle_gen::{
    TakeLifecycleData, TakeLifecycleEvent, TakeLifecyclePure, TakeLifecycleState,
};

/// Canonical pure implementation of [`TakeLifecyclePure`].
#[derive(Debug, Default, Clone, Copy)]
pub struct TakeLifecycleRules;

impl TakeLifecyclePure for TakeLifecycleRules {
    fn on_active_prepare_ready(
        &self,
        _state: &mut TakeLifecycleState,
        data: &mut TakeLifecycleData,
        beat_id: &str,
        review_sha: &str,
    ) {
        data.prepared_beat_id = beat_id.to_string();
        data.prepared_review_sha = review_sha.to_string();
        data.unresolved_conflicts = 0;
    }

    fn on_active_prepare_conflicted(
        &self,
        _state: &mut TakeLifecycleState,
        data: &mut TakeLifecycleData,
        beat_id: &str,
        review_sha: &str,
        unresolved_conflicts: u64,
    ) {
        data.prepared_beat_id = beat_id.to_string();
        data.prepared_review_sha = review_sha.to_string();
        data.unresolved_conflicts = unresolved_conflicts.max(1);
    }

    fn on_prepared_invalidate_on_edit(
        &self,
        _state: &mut TakeLifecycleState,
        data: &mut TakeLifecycleData,
    ) {
        data.prepared_beat_id.clear();
        data.prepared_review_sha.clear();
        data.unresolved_conflicts = 0;
    }

    fn on_conflicted_invalidate_on_edit(
        &self,
        _state: &mut TakeLifecycleState,
        data: &mut TakeLifecycleData,
    ) {
        data.prepared_beat_id.clear();
        data.prepared_review_sha.clear();
    }

    fn on_confirming_confirm_committed(
        &self,
        _state: &mut TakeLifecycleState,
        data: &mut TakeLifecycleData,
        new_beat_id: &str,
        new_review_sha: &str,
    ) {
        data.prepared_beat_id = new_beat_id.to_string();
        data.prepared_review_sha = new_review_sha.to_string();
        data.unresolved_conflicts = 0;
    }

    fn on_confirming_invalidate_on_edit(
        &self,
        _state: &mut TakeLifecycleState,
        data: &mut TakeLifecycleData,
    ) {
        data.prepared_beat_id.clear();
        data.prepared_review_sha.clear();
    }

    fn on_keeping_keep_committed(
        &self,
        _state: &mut TakeLifecycleState,
        data: &mut TakeLifecycleData,
    ) {
        data.kept = true;
        data.discarded = false;
    }

    fn on_keeping_keep_failed(
        &self,
        _state: &mut TakeLifecycleState,
        data: &mut TakeLifecycleData,
    ) {
        data.prepared_beat_id.clear();
        data.prepared_review_sha.clear();
    }

    fn on_active_discard(
        &self,
        _state: &mut TakeLifecycleState,
        data: &mut TakeLifecycleData,
    ) {
        data.discarded = true;
        data.kept = false;
    }

    fn on_prepared_discard(
        &self,
        _state: &mut TakeLifecycleState,
        data: &mut TakeLifecycleData,
    ) {
        data.discarded = true;
        data.kept = false;
    }

    fn on_conflicted_discard(
        &self,
        _state: &mut TakeLifecycleState,
        data: &mut TakeLifecycleData,
    ) {
        data.discarded = true;
        data.kept = false;
    }

    fn on_confirming_discard(
        &self,
        _state: &mut TakeLifecycleState,
        data: &mut TakeLifecycleData,
    ) {
        data.discarded = true;
        data.kept = false;
    }

    fn property_0(
        &self,
        before: &TakeLifecycleState,
        after: &TakeLifecycleState,
        _event: &TakeLifecycleEvent,
    ) -> bool {
        !matches!(
            (before, after),
            (TakeLifecycleState::Retired, TakeLifecycleState::Discarded)
                | (TakeLifecycleState::Discarded, TakeLifecycleState::Retired)
        )
    }

    fn property_1(
        &self,
        before: &TakeLifecycleState,
        after: &TakeLifecycleState,
        _event: &TakeLifecycleEvent,
    ) -> bool {
        !matches!(
            (before, after),
            (
                TakeLifecycleState::Conflicted | TakeLifecycleState::Confirming,
                TakeLifecycleState::Keeping
            )
        )
    }

    fn property_2(
        &self,
        before: &TakeLifecycleState,
        after: &TakeLifecycleState,
        _event: &TakeLifecycleEvent,
    ) -> bool {
        match before {
            TakeLifecycleState::Retired => *after == TakeLifecycleState::Retired,
            TakeLifecycleState::Discarded => *after == TakeLifecycleState::Discarded,
            _ => true,
        }
    }

    fn view_status(&self, state: &TakeLifecycleState, data: &TakeLifecycleData) -> String {
        format!(
            "{}:conflicts={}:kept={}:discarded={}",
            state.path(),
            data.unresolved_conflicts,
            data.kept,
            data.discarded
        )
    }
}

/// Canonical pure implementation of [`StagedDraftPure`].
#[derive(Debug, Default, Clone, Copy)]
pub struct StagedDraftRules;

impl StagedDraftPure for StagedDraftRules {
    fn on_staged_verify_pass(
        &self,
        _state: &mut StagedDraftState,
        data: &mut StagedDraftData,
        base_rev: u64,
        incarnation_digest: &str,
    ) {
        data.base_rev = base_rev;
        data.incarnation_digest = incarnation_digest.to_string();
        data.verified = true;
    }

    fn on_staged_verify_drift(
        &self,
        _state: &mut StagedDraftState,
        data: &mut StagedDraftData,
    ) {
        data.verified = false;
    }

    fn on_staged_invalidate_on_external_change(
        &self,
        _state: &mut StagedDraftState,
        data: &mut StagedDraftData,
    ) {
        data.verified = false;
    }

    fn on_verified_verify_drift(
        &self,
        _state: &mut StagedDraftState,
        data: &mut StagedDraftData,
    ) {
        data.verified = false;
    }

    fn on_verified_invalidate_on_external_change(
        &self,
        _state: &mut StagedDraftState,
        data: &mut StagedDraftData,
    ) {
        data.verified = false;
    }

    fn on_applying_apply_committed(
        &self,
        _state: &mut StagedDraftState,
        data: &mut StagedDraftData,
    ) {
        data.committed = true;
    }

    fn on_applying_apply_failed(
        &self,
        _state: &mut StagedDraftState,
        data: &mut StagedDraftData,
    ) {
        data.verified = false;
        data.committed = false;
    }

    fn property_0(
        &self,
        before: &StagedDraftState,
        after: &StagedDraftState,
        _event: &StagedDraftEvent,
    ) -> bool {
        if *after == StagedDraftState::Committed {
            *before == StagedDraftState::Applying
        } else {
            true
        }
    }

    fn property_1(
        &self,
        before: &StagedDraftState,
        after: &StagedDraftState,
        _event: &StagedDraftEvent,
    ) -> bool {
        !(*before == StagedDraftState::Invalidated && *after == StagedDraftState::Committed)
    }

    fn property_2(
        &self,
        before: &StagedDraftState,
        after: &StagedDraftState,
        _event: &StagedDraftEvent,
    ) -> bool {
        !(*before == StagedDraftState::Rejected && *after == StagedDraftState::Applying)
    }

    fn view_status(&self, state: &StagedDraftState, data: &StagedDraftData) -> String {
        format!(
            "{}:rev={}:verified={}:committed={}",
            state.path(),
            data.base_rev,
            data.verified,
            data.committed
        )
    }
}
