//! Pure, zero-I/O reader authorization, replay cursor safety, and closed invalidation algebra.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::contracts::{BeatVisibility, EdgeDisclosure, RefVisibility};
use crate::paths::{PcRelPath, WorkspaceDocKey};

/// Canonical participant authorization role (matches `dotwork-server::channel::ChannelPolicy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChannelPolicy {
    Owner,
    Editor,
    Commenter,
    Viewer,
}

/// Authenticated reader identity carrying connection generation (`channel_id`), delegation
/// (`on_behalf_of`, `badge`), and authorization generation (`auth_gen`) so same-role resume,
/// delegation change, role downgrade, or reopen immediately retires stale streams and captures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ReaderAuth {
    PublicAnonymous,
    ChannelParticipant {
        principal_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_behalf_of: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        badge: Option<String>,
        channel_session_id: String,
        channel_id: String,
        auth_gen: u64,
        policy: ChannelPolicy,
        #[serde(default)]
        include_private_admin: bool,
    },
    VerifiedHttpPrincipal {
        principal_id: String,
        policy: ChannelPolicy,
    },
    McpSession {
        mcp_session_id: String,
        principal_id: String,
        policy: ChannelPolicy,
    },
    TrustedLocalCaller,
}

/// Complete reader authorization context bound to a specific server boot (`authority_instance_id`)
/// and session incarnation (`workspace_incarnation`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReaderContext {
    pub authority_instance_id: String,
    pub workspace_incarnation: u64,
    pub auth: ReaderAuth,
}

impl ReaderContext {
    pub fn public(authority_instance_id: impl Into<String>, workspace_incarnation: u64) -> Self {
        Self {
            authority_instance_id: authority_instance_id.into(),
            workspace_incarnation,
            auth: ReaderAuth::PublicAnonymous,
        }
    }

    pub fn principal_id(&self) -> Option<&str> {
        match &self.auth {
            ReaderAuth::PublicAnonymous | ReaderAuth::TrustedLocalCaller => None,
            ReaderAuth::ChannelParticipant { principal_id, .. }
            | ReaderAuth::VerifiedHttpPrincipal { principal_id, .. }
            | ReaderAuth::McpSession { principal_id, .. } => Some(principal_id.as_str()),
        }
    }

    pub fn is_private_admin(&self) -> bool {
        match &self.auth {
            ReaderAuth::TrustedLocalCaller => true,
            ReaderAuth::ChannelParticipant {
                policy: ChannelPolicy::Owner,
                include_private_admin: true,
                ..
            } => true,
            _ => false,
        }
    }

    /// Deterministic audience partition key for `PreviewCache`, audience-partitioned
    /// `live_html_cache`, and replay cursors (zero cross-audience cache reuse!).
    pub fn audience_key(&self) -> String {
        match &self.auth {
            ReaderAuth::PublicAnonymous => "public".to_string(),
            ReaderAuth::TrustedLocalCaller => "local-trusted".to_string(),
            ReaderAuth::ChannelParticipant {
                principal_id,
                channel_session_id,
                include_private_admin,
                policy,
                ..
            } => format!(
                "ch:{principal_id}:{channel_session_id}:{policy:?}:admin={include_private_admin}"
            ),
            ReaderAuth::VerifiedHttpPrincipal {
                principal_id,
                policy,
            } => format!("http:{principal_id}:{policy:?}"),
            ReaderAuth::McpSession {
                mcp_session_id,
                principal_id,
                policy,
            } => format!("mcp:{principal_id}:{mcp_session_id}:{policy:?}"),
        }
    }

    pub fn can_view_ref(&self, vis: &RefVisibility) -> bool {
        match vis {
            RefVisibility::Public => true,
            RefVisibility::SystemHidden => self.is_private_admin(),
            RefVisibility::ActorPrivate { owner } => {
                self.is_private_admin() || self.principal_id() == Some(owner.as_str())
            }
            RefVisibility::SessionScoped {
                owner,
                channel_session_id,
            } => {
                if self.is_private_admin() {
                    return true;
                }
                matches!(
                    &self.auth,
                    ReaderAuth::ChannelParticipant {
                        principal_id,
                        channel_session_id: sid,
                        ..
                    } if principal_id == owner && sid == channel_session_id
                )
            }
        }
    }

    pub fn can_view_beat(&self, vis: &BeatVisibility) -> bool {
        match vis {
            BeatVisibility::Public => true,
            BeatVisibility::SystemHidden => self.is_private_admin(),
            BeatVisibility::ActorPrivate { owner } => {
                self.is_private_admin() || self.principal_id() == Some(owner.as_str())
            }
            BeatVisibility::SessionScoped {
                owner,
                channel_session_id,
            } => {
                if self.is_private_admin() {
                    return true;
                }
                matches!(
                    &self.auth,
                    ReaderAuth::ChannelParticipant {
                        principal_id,
                        channel_session_id: sid,
                        ..
                    } if principal_id == owner && sid == channel_session_id
                )
            }
        }
    }

    pub fn can_traverse_edge(&self, disclosure: &EdgeDisclosure) -> bool {
        match disclosure {
            EdgeDisclosure::PublicAncestry => true,
            EdgeDisclosure::SystemHiddenProvenance => self.is_private_admin(),
            EdgeDisclosure::PrivateProvenance { owner } => {
                self.is_private_admin() || self.principal_id() == Some(owner.as_str())
            }
        }
    }
}

/// Incarnation-bound, audience-bound replay cursor preventing post-reopen high-sequence
/// suppression (`Gate B17`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayCursor {
    pub authority_instance_id: String,
    pub workspace_incarnation: u64,
    pub durable_seq: u64,
    pub epoch: u64,
    pub audience_hash: String,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub topic_scope: BTreeSet<String>,
}

impl ReplayCursor {
    /// True if the caller MUST perform a full resync instead of incremental replay.
    pub fn requires_resync(
        &self,
        current_authority_instance_id: &str,
        current_incarnation: u64,
        current_durable_seq: u64,
        current_epoch: u64,
        current_audience_hash: &str,
    ) -> bool {
        self.authority_instance_id != current_authority_instance_id
            || self.workspace_incarnation != current_incarnation
            || self.epoch != current_epoch
            || self.audience_hash != current_audience_hash
            || self.durable_seq > current_durable_seq
    }
}

/// Union of BEFORE and AFTER visibility scopes for actor-specific LiveView invalidations,
/// ensuring public->private and private->public transitions ALWAYS wake affected viewers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisibilityUnion {
    pub include_public: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub actor_ids: BTreeSet<String>,
}

impl VisibilityUnion {
    pub fn public() -> Self {
        Self {
            include_public: true,
            actor_ids: BTreeSet::new(),
        }
    }

    pub fn actor_only(actor_id: impl Into<String>) -> Self {
        let mut actor_ids = BTreeSet::new();
        actor_ids.insert(actor_id.into());
        Self {
            include_public: false,
            actor_ids,
        }
    }

    pub fn merge(&self, other: &Self) -> Self {
        let mut actor_ids = self.actor_ids.clone();
        actor_ids.extend(other.actor_ids.iter().cloned());
        Self {
            include_public: self.include_public || other.include_public,
            actor_ids,
        }
    }

    pub fn matches_reader(&self, reader: &ReaderContext) -> bool {
        if self.include_public || reader.is_private_admin() {
            return true;
        }
        reader
            .principal_id()
            .is_some_and(|pid| self.actor_ids.contains(pid))
    }
}

/// Closed, exhaustive invalidation algebra replacing string-predicate LiveView wakeups.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Invalidation {
    MainCommitted {
        paths: BTreeSet<WorkspaceDocKey>,
    },
    RefChanged {
        ref_name: String,
        visibility_union: VisibilityUnion,
    },
    StagingChanged {
        visibility_union: VisibilityUnion,
    },
    RoomChanged {
        thread_ids: BTreeSet<String>,
    },
    RoomClaimChanged {
        thread_ids: BTreeSet<String>,
    },
    ConversationChanged,
    DesignerTurnChanged,
    TasteMemoryUpdated {
        visibility_union: VisibilityUnion,
    },
    AnnotationChanged {
        beat_id: String,
        visibility_union: VisibilityUnion,
    },
    AnchorRemapped {
        paths: BTreeSet<PcRelPath>,
    },
    LeaseChanged,
    LeaseExpired,
    LockChanged,
    RosterChanged,
    RoleOrDelegationChanged {
        principal_id: String,
    },
    StreamPreviewChanged {
        audience_key: String,
    },
    StreamExpired {
        audience_key: String,
    },
    VolatileSignalExpired,
    ConfigChanged,
    ProjectionInputsChanged,
    DraftRetired {
        ref_name: String,
    },
    PreviewUpdated {
        audience_key: String,
    },
    SessionClosed,
}
