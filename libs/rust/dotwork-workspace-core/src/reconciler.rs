//! Pure, zero-I/O concurrency reconciler owning locks, leases, stale-base conflict history,
//! AND [`PcIncarnationHistory`] in one single authority.
//!
//! Because every publication path routes through `record_publication`, **NO** commit path
//! (`/tx`, reconciler, Keep, `history_apply`, watcher) can ever skip concurrency recording or
//! leave `.pc` incarnation tombstones stale!

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::paths::{IncarnationId, PcIncarnationHistory, PcRelPath, WorkspacePath};

pub const MAX_RETAINED_RECONCILE_ENTRIES: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Actor {
    pub id: String,
    pub name: String,
}

impl Actor {
    pub fn from_origin(id: impl Into<String>) -> Self {
        let id = id.into();
        Self {
            name: id.clone(),
            id,
        }
    }
}

/// Hierarchical dotwork field path (`pc/card.pc`, `pc/card.pc/token/accent`, `design/meta/activePcEntry`, etc.).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FieldPath(pub Vec<String>);

impl FieldPath {
    pub fn parse(raw: &str) -> Self {
        let segs: Vec<String> = raw
            .trim()
            .trim_matches('/')
            .split('/')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        Self(segs)
    }

    pub fn from_workspace_path(path: &WorkspacePath) -> Self {
        Self::parse(path.as_str())
    }

    pub fn display(&self) -> String {
        self.0.join("/")
    }

    /// True if `self` and `other` overlap hierarchically (either is a prefix of the other).
    pub fn conflicts_with(&self, other: &Self) -> bool {
        if self.0.is_empty() || other.0.is_empty() {
            return false;
        }
        let n = self.0.len().min(other.0.len());
        self.0[..n] == other.0[..n]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictPolicy {
    RejectOnConflict,
    LastWriteWins,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ConflictReason {
    Locked {
        lock_path: String,
        owner: Option<String>,
    },
    HeldByLease {
        lease_id: String,
        lease_path: String,
        holder: String,
    },
    ConcurrentWrite {
        conflicting_rev: u64,
        by_actor: String,
        conflicting_path: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldConflict {
    pub path: String,
    pub detail: ConflictReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldLock {
    pub path: FieldPath,
    pub owner: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldLease {
    pub id: String,
    pub path: FieldPath,
    pub holder: String,
    pub session_id: Option<String>,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConcurrencyEntry {
    pub id: String,
    pub rev: u64,
    pub at_ms: u64,
    pub actor: Actor,
    pub session_id: Option<String>,
    pub tx_group_id: Option<String>,
    pub label: String,
    pub touched_paths: Vec<FieldPath>,
}

/// Pure concurrency authority combining hard locks, time-bounded leases, stale-`base_rev`
/// detection, and per-file [`PcIncarnationHistory`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Reconciler {
    locks: BTreeMap<String, FieldLock>,
    leases: BTreeMap<String, FieldLease>,
    entries: Vec<ConcurrencyEntry>,
    retained_floor_rev: u64,
    next_seq: u64,
    incarnations: PcIncarnationHistory,
}

/// Canonical `baseRev` validation shared by `dotwork-workspace-core`, `dotwork-workspace-store`,
/// and `dotwork-server` (`C6 P1-09`):
/// - `None` -> no base revision constraint
/// - `Some(0)` -> invalid (`baseRev` must be >= 1)
/// - `Some(r)` when `r > current_rev` -> invalid (future revision ahead of workspace)
/// - `Some(r)` when `1 <= r <= current_rev` -> valid
pub fn validate_base_rev(base_rev: Option<u64>, current_rev: u64) -> Result<Option<u64>, String> {
    match base_rev {
        None => Ok(None),
        Some(0) => Err("Invalid baseRev: must be >= 1.".to_string()),
        Some(r) if r > current_rev => Err(format!(
            "Invalid baseRev {r}: exceeds current workspace rev {current_rev}."
        )),
        Some(r) => Ok(Some(r)),
    }
}

impl Reconciler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn incarnations(&self) -> &PcIncarnationHistory {
        &self.incarnations
    }

    pub fn set_lock(&mut self, path: FieldPath, owner: Option<String>, locked: bool) {
        let key = path.display();
        if locked {
            self.locks.insert(key, FieldLock { path, owner });
        } else {
            self.locks.remove(&key);
        }
    }

    pub fn acquire_lease(
        &mut self,
        holder: impl Into<String>,
        session_id: Option<String>,
        path: FieldPath,
        ttl_ms: u64,
        now_ms: u64,
    ) -> Result<FieldLease, Vec<FieldConflict>> {
        let holder = holder.into();
        let actor = Actor::from_origin(&holder);
        self.check_locks_and_leases(&actor, session_id.as_deref(), std::slice::from_ref(&path), now_ms)?;
        self.next_seq += 1;
        let lease = FieldLease {
            id: format!("lease-{}", self.next_seq),
            path,
            holder,
            session_id,
            expires_at_ms: now_ms.saturating_add(ttl_ms),
        };
        self.leases.insert(lease.id.clone(), lease.clone());
        Ok(lease)
    }

    pub fn release_lease(&mut self, lease_id: &str) -> bool {
        self.leases.remove(lease_id).is_some()
    }

    pub fn prune_expired_leases(&mut self, now_ms: u64) {
        self.leases.retain(|_, l| l.expires_at_ms > now_ms);
    }

    /// Check hard locks and active leases for ALL paths (direct + induced + reactor metadata) in one pass.
    pub fn check_locks_and_leases(
        &mut self,
        actor: &Actor,
        session_id: Option<&str>,
        paths: &[FieldPath],
        now_ms: u64,
    ) -> Result<(), Vec<FieldConflict>> {
        self.prune_expired_leases(now_ms);
        let mut conflicts = Vec::new();
        for p in paths {
            for lock in self.locks.values() {
                if lock.path.conflicts_with(p)
                    && lock.owner.as_deref() != Some(actor.id.as_str())
                {
                    conflicts.push(FieldConflict {
                        path: p.display(),
                        detail: ConflictReason::Locked {
                            lock_path: lock.path.display(),
                            owner: lock.owner.clone(),
                        },
                    });
                }
            }
            for lease in self.leases.values() {
                let same_owner = match (session_id, lease.session_id.as_deref()) {
                    (Some(a), Some(b)) => a == b,
                    _ => lease.holder == actor.id,
                };
                if !same_owner && lease.path.conflicts_with(p) {
                    conflicts.push(FieldConflict {
                        path: p.display(),
                        detail: ConflictReason::HeldByLease {
                            lease_id: lease.id.clone(),
                            lease_path: lease.path.display(),
                            holder: lease.holder.clone(),
                        },
                    });
                }
            }
        }
        if conflicts.is_empty() {
            Ok(())
        } else {
            Err(conflicts)
        }
    }

    /// Full pre-commit authorization: locks + leases + stale `base_rev` conflict check over the
    /// complete union of direct AND induced/reactor [`FieldPath`]s!
    #[allow(clippy::too_many_arguments)]
    pub fn authorize_commit(
        &mut self,
        actor: &Actor,
        session_id: Option<&str>,
        direct_paths: &[FieldPath],
        induced_paths: &[FieldPath],
        base_rev: Option<u64>,
        current_rev: u64,
        policy: ConflictPolicy,
        now_ms: u64,
    ) -> Result<u64, Vec<FieldConflict>> {
        let mut all_paths = direct_paths.to_vec();
        for ip in induced_paths {
            if !all_paths.contains(ip) {
                all_paths.push(ip.clone());
            }
        }
        self.check_locks_and_leases(actor, session_id, &all_paths, now_ms)?;

        // C6 (`P1-09`): Uniformly reject `baseRev == 0` and future `baseRev > current_rev`
        // across core, store, and server!
        let validated_base = match validate_base_rev(base_rev, current_rev) {
            Ok(v) => v,
            Err(reason) => {
                let target_paths = if all_paths.is_empty() {
                    vec![FieldPath::parse("workspace")]
                } else {
                    all_paths
                };
                return Err(target_paths
                    .into_iter()
                    .map(|p| FieldConflict {
                        path: p.display(),
                        detail: ConflictReason::ConcurrentWrite {
                            conflicting_rev: current_rev,
                            by_actor: "system:reconciler-rev".to_string(),
                            conflicting_path: reason.clone(),
                        },
                    })
                    .collect());
            }
        };
        let Some(base) = validated_base.filter(|&r| r < current_rev) else {
            return Ok(0);
        };
        if policy == ConflictPolicy::LastWriteWins {
            return Ok(current_rev - base);
        }
        let mut conflicts = Vec::new();
        if self.retained_floor_rev > 0 && base < self.retained_floor_rev {
            for p in &all_paths {
                conflicts.push(FieldConflict {
                    path: p.display(),
                    detail: ConflictReason::ConcurrentWrite {
                        conflicting_rev: self.retained_floor_rev,
                        by_actor: "system:reconciler-floor".to_string(),
                        conflicting_path: format!(
                            "base_rev {base} precedes retained floor rev {}",
                            self.retained_floor_rev
                        ),
                    },
                });
            }
            return Err(conflicts);
        }
        for entry in self.entries.iter().filter(|e| e.rev > base) {
            let same_owner = match (session_id, entry.session_id.as_deref()) {
                (Some(a), Some(b)) => a == b,
                _ => entry.actor.id == actor.id,
            };
            if same_owner {
                continue;
            }
            for p in &all_paths {
                for touched in &entry.touched_paths {
                    if touched.conflicts_with(p) {
                        conflicts.push(FieldConflict {
                            path: p.display(),
                            detail: ConflictReason::ConcurrentWrite {
                                conflicting_rev: entry.rev,
                                by_actor: entry.actor.id.clone(),
                                conflicting_path: touched.display(),
                            },
                        });
                    }
                }
            }
        }
        if !conflicts.is_empty() {
            return Err(conflicts);
        }
        Ok(current_rev - base)
    }

    /// THE single publication finalizer called by `WorkspaceCommitKernel` after EVERY irreversible
    /// commit (`ReconcileBatch`, `GenericTx`, `KeepTake`, `ApplyHistory`, `ExternalDiskIngest`,
    /// `Navigate`): atomically records concurrency touches AND `.pc` incarnation snapshots/tombstones!
    #[allow(clippy::too_many_arguments)]
    pub fn record_publication(
        &mut self,
        rev: u64,
        at_ms: u64,
        actor: Actor,
        session_id: Option<String>,
        tx_group_id: Option<String>,
        label: impl Into<String>,
        touched_paths: Vec<FieldPath>,
        pc_snapshots: &[(PcRelPath, Option<String>)],
    ) -> BTreeMap<PcRelPath, Option<IncarnationId>> {
        let mut updated_incarnations = BTreeMap::new();
        for (rel, content_opt) in pc_snapshots {
            match content_opt {
                Some(src) => {
                    let inc = self.incarnations.record_present(rel, rev, src.clone());
                    updated_incarnations.insert(rel.clone(), Some(inc));
                }
                None => {
                    self.incarnations.record_deleted(rel, rev);
                    updated_incarnations.insert(rel.clone(), None);
                }
            }
        }
        if !touched_paths.is_empty() {
            self.next_seq += 1;
            self.entries.push(ConcurrencyEntry {
                id: format!("pub-{}", self.next_seq),
                rev,
                at_ms,
                actor,
                session_id,
                tx_group_id,
                label: label.into(),
                touched_paths,
            });
            if self.entries.len() > MAX_RETAINED_RECONCILE_ENTRIES {
                let drop_count = self.entries.len() - MAX_RETAINED_RECONCILE_ENTRIES;
                if let Some(last_dropped) = self.entries.get(drop_count.saturating_sub(1)) {
                    self.retained_floor_rev = self.retained_floor_rev.max(last_dropped.rev);
                }
                self.entries.drain(..drop_count);
            }
        }
        updated_incarnations
    }

    /// Conservative floor advance used on global navigation (Undo/Redo/Restore) so stale batches
    /// authored before a history jump cannot silently overwrite restored state.
    pub fn advance_floor_after_navigation(&mut self, new_rev: u64) {
        self.retained_floor_rev = self.retained_floor_rev.max(new_rev);
    }

    pub fn entries(&self) -> &[ConcurrencyEntry] {
        &self.entries
    }
}
