//! Minimal Phase 4 `ReaderAuthorizedGraphView` (Contract 4.1 & 4.2, Gates C1 & F2).
//!
//! Wraps `(&GraphHistoryStore, &ReaderContext)` and provides the single canonical authorized
//! projection boundary over refs, beats, and blobs. Phase 6 expands this module to cover all
//! 27 surfaces behind Wall 30.

use std::collections::BTreeMap;

use dotwork_workspace_core::{AuthorizedReachability, ReaderContext};

use crate::history_engine::store::{GraphHistoryStore, HistoryBeat};

/// Reader-scoped authorized projection over a [`GraphHistoryStore`].
pub struct ReaderAuthorizedGraphView<'a> {
    store: &'a GraphHistoryStore,
    reader: &'a ReaderContext,
}

impl<'a> ReaderAuthorizedGraphView<'a> {
    pub fn new(store: &'a GraphHistoryStore, reader: &'a ReaderContext) -> Self {
        Self { store, reader }
    }

    pub fn reader(&self) -> &'a ReaderContext {
        self.reader
    }

    /// Return ONLY the ref entries (`ref_name -> beat_id`) visible to `self.reader`, excluding
    /// unauthorized `ActorPrivate`, `SessionScoped`, and ownerless `SystemHidden` (`explore/*`)
    /// refs unless `TrustedLocalCaller` / private admin.
    pub fn authorized_refs(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for (name, beat_id) in self.store.refs() {
            let vis = self.store.ref_visibility(name);
            if self.reader.can_view_ref(&vis) {
                out.insert(name.clone(), beat_id.clone());
            }
        }
        out
    }

    pub fn is_ref_visible(&self, ref_name: &str) -> bool {
        let vis = self.store.ref_visibility(ref_name);
        self.reader.can_view_ref(&vis)
    }

    /// Authorize reading `ref_name`, failing closed if the ref exists with unauthorized visibility.
    pub fn authorize_ref(&self, ref_name: &str) -> Result<(), String> {
        if !self.is_ref_visible(ref_name) {
            return Err(format!(
                "Unauthorized ref `{ref_name}` for reader audience `{}`.",
                self.reader.audience_key()
            ));
        }
        Ok(())
    }

    /// Return all beats visible to `self.reader`, each projected through
    /// [`HistoryBeat::projected_for_reader`] (enforcing Gate C1 compaction split + Gate F2
    /// `ops[].before`, `meta_before`, and `authored_meta_before` redaction!).
    pub fn authorized_beats(&self) -> Vec<HistoryBeat> {
        self.store.authorized_beats(self.reader)
    }

    /// Project a single beat by ID for `self.reader`, returning `None` if hidden or missing.
    pub fn project_beat(&self, beat_id: &str) -> Option<HistoryBeat> {
        self.store
            .get_beat(beat_id)
            .and_then(|b| b.projected_for_reader(self.reader))
    }

    /// True iff `sha256` is reachable from any beat/tree authorized for `self.reader`.
    pub fn is_blob_authorized(&self, sha256: &str) -> bool {
        self.store.is_blob_authorized(self.reader, sha256)
    }
}
