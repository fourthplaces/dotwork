//! Organ 4 — Complete 27-Surface Authorization & Projection Boundary (Contract 4.2, Wall 30).
//!
//! Every external read surface (HTTP snapshot, LiveViews, `/events`, `/channel`, legacy WS,
//! MCP observation/resources/push, designer brief, contact sheets, captures, draft manifest/file/
//! source-map/compile, DAG/tape/element previews, historical blobs, exploration events/variations/
//! artifacts, channel blobs, mutation `refs`/`takes_updated`, and audience-partitioned
//! `live_html_cache`) projects through [`SessionProjection`] + [`ReaderAuthorizedGraphView`].

use std::collections::BTreeMap;

use dotwork_workspace_core::{ReaderAuth, ReaderContext};
use serde_json::{Value, json};

use crate::history_engine::store::HistoryBeat;
use crate::observe::StagingSet;
use crate::sessions::Session;

use super::ReaderAuthorizedGraphView;

/// Canonical audience partition key for public/anonymous HTML streaming overlays (Surface #27).
pub const PUBLIC_AUDIENCE_KEY: &str = "public";

/// Complete enumeration of all 27 enforced projection surfaces (Contract 4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjectionSurface {
    HttpSessionSnapshot,
    PublicStagingLiveView,
    PublicEventsSse,
    ChannelDurableDelivery,
    ChannelVolatileDelivery,
    DurableReplay,
    LegacySessionWs,
    LegacyBridgeWs,
    McpObserveForWindow,
    McpResourceReads,
    McpStdioBridge,
    McpPush,
    DesignerBrief,
    ContactSheets,
    LiveAndCachedCapture,
    DraftManifestAndLiveView,
    DraftFileSourceMapCompile,
    DagTapeElementPreviews,
    HistoricalBlobRead,
    ExplorationEvents,
    SynthesizedVariations,
    RoomPersistenceAndExports,
    StreamingCompositor,
    ExplorationArtifactStore,
    ChannelBlobStore,
    MutationCommandResponses,
    AudiencePartitionedLiveHtmlCache,
}

impl ProjectionSurface {
    pub const ALL: [ProjectionSurface; 27] = [
        Self::HttpSessionSnapshot,
        Self::PublicStagingLiveView,
        Self::PublicEventsSse,
        Self::ChannelDurableDelivery,
        Self::ChannelVolatileDelivery,
        Self::DurableReplay,
        Self::LegacySessionWs,
        Self::LegacyBridgeWs,
        Self::McpObserveForWindow,
        Self::McpResourceReads,
        Self::McpStdioBridge,
        Self::McpPush,
        Self::DesignerBrief,
        Self::ContactSheets,
        Self::LiveAndCachedCapture,
        Self::DraftManifestAndLiveView,
        Self::DraftFileSourceMapCompile,
        Self::DagTapeElementPreviews,
        Self::HistoricalBlobRead,
        Self::ExplorationEvents,
        Self::SynthesizedVariations,
        Self::RoomPersistenceAndExports,
        Self::StreamingCompositor,
        Self::ExplorationArtifactStore,
        Self::ChannelBlobStore,
        Self::MutationCommandResponses,
        Self::AudiencePartitionedLiveHtmlCache,
    ];
}

/// Return the canonical HTTP `Cache-Control` header for an artifact or blob response.
/// Non-public exploration/channel/private artifacts ALWAYS emit `"private, no-store"` (Surface #24/#25).
pub fn cache_control_for_artifact(is_public: bool) -> &'static str {
    if is_public {
        "public, max-age=31536000, immutable"
    } else {
        "private, no-store"
    }
}

/// Canonical reader-scoped projection wrapper over a [`Session`].
pub struct SessionProjection<'a> {
    session: &'a Session,
    reader: &'a ReaderContext,
}

impl<'a> SessionProjection<'a> {
    pub fn new(session: &'a Session, reader: &'a ReaderContext) -> Self {
        Self { session, reader }
    }

    pub fn reader(&self) -> &'a ReaderContext {
        self.reader
    }

    pub fn graph_view(&self) -> ReaderAuthorizedGraphView<'a> {
        ReaderAuthorizedGraphView::new(self.session.workspace.history(), self.reader)
    }

    /// Project staged variations strictly for `self.reader` (Surfaces #1, #2, #9, #10, #14, #21).
    ///
    /// - `PublicAnonymous`: public proposals only.
    /// - `ChannelParticipant` / `VerifiedHttpPrincipal` / `McpSession`: public proposals + caller-owned
    ///   private proposals (or all proposals if `include_private_admin` is true).
    /// - `TrustedLocalCaller`: all proposals.
    pub fn staging(&self) -> StagingSet {
        let can_view_private_owner = |owner: &str| -> bool {
            match &self.reader.auth {
                ReaderAuth::PublicAnonymous => false,
                ReaderAuth::TrustedLocalCaller => true,
                ReaderAuth::ChannelParticipant {
                    principal_id,
                    include_private_admin,
                    ..
                } => *include_private_admin || owner == principal_id,
                ReaderAuth::VerifiedHttpPrincipal { principal_id, .. }
                | ReaderAuth::McpSession { principal_id, .. } => owner == principal_id,
            }
        };
        let proposals: Vec<_> = self
            .session
            .staging
            .proposals
            .iter()
            .filter(|p| !p.private || can_view_private_owner(&p.origin))
            .cloned()
            .collect();
        let previewing_id = self
            .session
            .staging
            .previewing_id
            .as_ref()
            .filter(|id| proposals.iter().any(|p| &p.id == *id))
            .cloned();
        StagingSet {
            proposals,
            previewing_id,
            next_staged_seq: self.session.staging.next_staged_seq,
            staged_seqs: BTreeMap::new(),
            staged_receipts: BTreeMap::new(),
        }
    }

    /// Authorized `refs` map (Surfaces #16, #18, #26).
    pub fn authorized_refs(&self) -> BTreeMap<String, String> {
        self.graph_view().authorized_refs()
    }

    /// Authorized `beats` list with Gate C1 compaction split and Gate F2 `before` redaction (Surface #18).
    pub fn authorized_beats(&self) -> Vec<HistoryBeat> {
        self.graph_view().authorized_beats()
    }

    /// Project a single beat if authorized for `self.reader` (Surfaces #17, #18).
    pub fn project_beat(&self, beat_id: &str) -> Option<HistoryBeat> {
        self.graph_view().project_beat(beat_id)
    }

    /// True iff `sha256` is reachable from any beat/tree authorized for `self.reader` (Surface #19).
    pub fn is_blob_authorized(&self, sha256: &str) -> bool {
        self.graph_view().is_blob_authorized(sha256)
    }

    /// Project the full DAG history payload for `self.reader` (Surface #18).
    pub fn history_beats_json(&self) -> Value {
        let h = self.session.workspace.history();
        let gv = self.graph_view();
        let refs = gv.authorized_refs();
        let beats = gv.authorized_beats();
        json!({
            "rev": self.session.rev,
            "liveBeatId": h.live_beat_id(),
            "liveTreeSha256": h.live_tree_sha256(),
            "undoCursor": h.undo_cursor(),
            "canUndo": h.can_undo(),
            "canRedo": h.can_redo(),
            "refs": refs,
            "beats": beats,
            "blobCount": h.blob_count(),
            "treeCount": h.tree_count(),
        })
    }

    /// Project active Takes & authorized refs for `takes_updated` / command responses (Surface #26).
    pub fn active_takes_and_refs(&self) -> (Vec<Value>, BTreeMap<String, String>) {
        let h = self.session.workspace.history();
        let gv = self.graph_view();
        let refs = gv.authorized_refs();
        let mut active_takes = Vec::new();
        for (ref_name, beat_id) in &refs {
            if ref_name == "main" {
                continue;
            }
            if let Some(beat) = gv.project_beat(beat_id) {
                active_takes.push(json!({
                    "refName": ref_name,
                    "beatId": beat.id,
                    "label": beat.label,
                    "author": beat.author,
                }));
            } else if h.get_beat(beat_id).is_some() {
                // Fail closed: never surface a ref whose head beat is hidden from this reader.
            }
        }
        (active_takes, refs)
    }

    /// Project the audience-partitioned `live_html_cache` slice visible to `self.reader` (Surface #27).
    ///
    /// Non-public audiences look up their dedicated partition first and fall back to `"public"`
    /// ONLY for public baseline streams; public readers NEVER see private audience partitions!
    pub fn live_html_cache_for_audience(
        &self,
    ) -> Option<&'a BTreeMap<String, paperclip_html::HtmlCssOutput>> {
        let key = self.reader.audience_key();
        if let Some(part) = self.session.live_html_cache.get(&key) {
            return Some(part);
        }
        self.session.live_html_cache.get(PUBLIC_AUDIENCE_KEY)
    }

    /// Project a durable/volatile event payload for `self.reader` (Surfaces #3–#8, #12, #20, #26).
    /// Returns `None` if the entire event must be suppressed for this reader.
    pub fn project_event_payload(&self, event_type: &str, payload: &Value) -> Option<Value> {
        match event_type {
            "staging_updated" => {
                // Always serve a clean, reader-authorized staging snapshot (including public->private
                // replacement snapshots without ever leaking private proposals!).
                let projected = self.staging();
                Some(json!({ "staging": projected }))
            }
            "takes_updated" => {
                let (takes, refs) = self.active_takes_and_refs();
                Some(json!({
                    "activeTakes": takes,
                    "refs": refs,
                }))
            }
            "live_draft_updated" | "live_draft_saved" | "live_draft_discarded" => {
                if let Some(ref_name) = payload
                    .get("refName")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if self.session.workspace.history().resolve_ref(ref_name).is_some() {
                        if self.graph_view().authorize_ref(ref_name).is_err() {
                            return None;
                        }
                    } else if ref_name.starts_with("explore/")
                        && !matches!(self.reader.auth, ReaderAuth::TrustedLocalCaller)
                    {
                        return None;
                    }
                }
                Some(payload.clone())
            }
            "exploration_event" | "exploration_updated" | "exploration_candidate" => {
                // Exploration events are private to authorized non-anonymous readers or local caller.
                if matches!(self.reader.auth, ReaderAuth::PublicAnonymous) {
                    return None;
                }
                Some(payload.clone())
            }
            _ => {
                // Strip any private staging or unauthorized refs embedded in generic payloads.
                let mut out = payload.clone();
                if let Some(obj) = out.as_object_mut() {
                    if let Some(ref_name) = obj
                        .get("refName")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        if self.session.workspace.history().resolve_ref(ref_name).is_some()
                            && self.graph_view().authorize_ref(ref_name).is_err()
                        {
                            return None;
                        }
                    }
                    if obj.contains_key("refs") {
                        obj.insert("refs".to_string(), json!(self.authorized_refs()));
                    }
                    if obj.contains_key("staging") {
                        obj.insert("staging".to_string(), json!(self.staging()));
                    }
                }
                Some(out)
            }
        }
    }

    /// Revalidate whether a `ChannelParticipant` reader's connection is still active in the live roster
    /// (Gate B8 — before live frames, cached previews, capture deliveries, or deferred replays).
    pub fn is_connection_still_authorized(&self) -> bool {
        match &self.reader.auth {
            ReaderAuth::ChannelParticipant {
                channel_session_id,
                channel_id,
                ..
            } => self
                .session
                .roster
                .read()
                .is_channel_active(channel_session_id, channel_id),
            _ => true,
        }
    }
}
