use std::collections::{HashMap, VecDeque};

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

use super::types::{Principal, MAX_CHANNEL_GRANTS, MAX_RATE_BUCKETS};

/// Localhost threat-model security configuration (Blueprint §5).
#[derive(Debug, Clone)]
pub struct ChannelSecurityConfig {
    /// Optional per-launch bearer token required for non-browser clients when set.
    pub bearer_token: Option<String>,
    /// Allowed `Host` hostnames (port stripped). Defaults to loopback (`localhost`, `127.0.0.1`, `[::1]`).
    pub allowed_hosts: Vec<String>,
    /// Extra explicitly allowed WS `Origin` prefixes (in addition to loopback origins and `tauri://localhost`).
    pub allowed_origins: Vec<String>,
}

impl Default for ChannelSecurityConfig {
    fn default() -> Self {
        Self {
            bearer_token: std::env::var("DOTWORK_AUTH_TOKEN")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    std::env::var("DOTWORK_SERVER_TOKEN")
                        .ok()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                }),
            allowed_hosts: vec![
                "127.0.0.1".to_string(),
                "localhost".to_string(),
                "[::1]".to_string(),
            ],
            allowed_origins: vec![
                "tauri://localhost".to_string(),
                "https://tauri.localhost".to_string(),
            ],
        }
    }
}

impl ChannelSecurityConfig {
    fn to_guard(&self) -> collab_guard::LocalhostGuard {
        let bearer = self
            .bearer_token
            .as_deref()
            .and_then(|s| collab_guard::NonEmptySecret::new(s).ok());
        let mut guard = collab_guard::LocalhostGuard::local_only(bearer);
        for host in &self.allowed_hosts {
            guard = guard.allow_host(host);
        }
        for origin in &self.allowed_origins {
            guard = guard.allow_origin(origin);
        }
        guard
    }

    /// Reject DNS rebinding by ensuring the HTTP `Host` header matches an allowlisted host.
    pub fn validate_host(&self, host_header: Option<&str>) -> Result<(), String> {
        let Some(raw) = host_header.map(str::trim).filter(|s| !s.is_empty()) else {
            return Err("Rejected missing or empty Host header.".to_string());
        };
        crate::config::parse_authority_host(raw)
            .map_err(|e| format!("Rejected malformed Host header: {e}"))?;
        self.to_guard()
            .validate_host(Some(raw))
            .map_err(|e| format!("Rejected disallowed Host header: {e}"))
    }

    /// Block cross-origin WebSocket hijacks from arbitrary browser tabs.
    /// Non-browser clients omit `Origin` and authenticate via bearer token (when configured).
    pub fn validate_ws_origin(&self, origin_header: Option<&str>) -> Result<(), String> {
        if let Some(raw) = origin_header {
            crate::config::parse_origin_host(raw)
                .map_err(|e| format!("Rejected malformed WebSocket Origin: {e}"))?;
        }
        self.to_guard()
            .validate_origin(origin_header)
            .map_err(|e| format!("Rejected cross-origin WebSocket Origin: {e}"))
    }

    /// Verify optional per-launch bearer token (supplied via `Authorization: Bearer ...` or legacy `?token=...`).
    pub fn verify_bearer(
        &self,
        auth_header: Option<&str>,
        query_token: Option<&str>,
    ) -> Result<(), String> {
        let Some(expected) = self.bearer_token.as_deref() else {
            return Ok(());
        };
        let presented = collab_guard::LocalhostGuard::extract_bearer(auth_header)
            .or_else(|| query_token.map(str::trim).filter(|s| !s.is_empty()));
        match presented {
            Some(tok) if collab_guard::constant_time_eq(tok.as_bytes(), expected.as_bytes()) => {
                Ok(())
            }
            _ => Err("Unauthorized: missing or invalid Dotwork bearer token.".to_string()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RateBucketKind {
    DocMutate,
    ThreadPost,
    VolatilePresence,
    PointerShow,
}

/// Simple per-principal sliding-window rate limiter enforced server-side with bounded memory.
#[derive(Debug, Default)]
pub struct RateLimiter {
    windows: HashMap<(String, RateBucketKind), VecDeque<u64>>,
    ops_since_prune: u64,
}

impl RateLimiter {
    pub fn check_and_record(
        &mut self,
        principal_id: &str,
        kind: RateBucketKind,
        now_ms: u64,
    ) -> Result<(), String> {
        self.ops_since_prune = self.ops_since_prune.saturating_add(1);
        if self.ops_since_prune >= 256 || self.windows.len() > MAX_RATE_BUCKETS {
            self.prune_expired(now_ms);
            self.ops_since_prune = 0;
        }
        let (window_ms, limit) = match kind {
            RateBucketKind::DocMutate => (1_000, 60usize),
            RateBucketKind::ThreadPost => (60_000, 120usize),
            RateBucketKind::VolatilePresence => (1_000, 60usize),
            RateBucketKind::PointerShow => (10_000, 6usize),
        };
        let queue = self
            .windows
            .entry((principal_id.to_string(), kind))
            .or_default();
        while let Some(&ts) = queue.front() {
            if now_ms.saturating_sub(ts) > window_ms {
                queue.pop_front();
            } else {
                break;
            }
        }
        if queue.len() >= limit {
            return Err(format!(
                "Rate limit exceeded for principal \"{principal_id}\" on {:?} (max {limit}/{window_ms}ms).",
                kind
            ));
        }
        queue.push_back(now_ms);
        Ok(())
    }

    pub fn prune_expired(&mut self, now_ms: u64) {
        self.windows.retain(|(_, kind), queue| {
            let window_ms = match kind {
                RateBucketKind::DocMutate | RateBucketKind::VolatilePresence => 1_000,
                RateBucketKind::PointerShow => 10_000,
                RateBucketKind::ThreadPost => 60_000,
            };
            while let Some(&ts) = queue.front() {
                if now_ms.saturating_sub(ts) > window_ms {
                    queue.pop_front();
                } else {
                    break;
                }
            }
            !queue.is_empty()
        });
        while self.windows.len() > MAX_RATE_BUCKETS {
            if let Some(oldest_key) = self
                .windows
                .iter()
                .min_by_key(|(_, q)| q.back().copied().unwrap_or(0))
                .map(|(k, _)| k.clone())
            {
                self.windows.remove(&oldest_key);
            } else {
                break;
            }
        }
    }

    pub fn bucket_count(&self) -> usize {
        self.windows.len()
    }
}

/// Server-minted capability/delegation grant binding an opaque token to a workspace and [`Principal`].
/// Prevents clients from self-declaring `principal`, `policy`, or `onBehalfOf` on untrusted WS upgrades.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelGrant {
    pub token: String,
    pub workspace_id: String,
    /// Monotonic workspace session incarnation so closing and reopening a session under the same
    /// `workspace_id` invalidates all previously issued capability grants (`P1-02`).
    #[serde(default)]
    pub workspace_incarnation: u64,
    pub principal: Principal,
    pub issued_at_ms: u64,
    pub expires_at_ms: u64,
}

#[derive(Debug, Default)]
pub struct ChannelGrantRegistry {
    grants: RwLock<HashMap<String, ChannelGrant>>,
    order: RwLock<VecDeque<String>>,
}

impl ChannelGrantRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn issue(
        &self,
        workspace_id: impl Into<String>,
        workspace_incarnation: u64,
        principal: Principal,
        ttl_ms: u64,
        now_ms: u64,
    ) -> ChannelGrant {
        let workspace_id = workspace_id.into();
        let token = collab_guard::random_hex_token("dwg_", 24)
            .expect("OS CSPRNG unavailable for channel grant token");
        let grant = ChannelGrant {
            token: token.clone(),
            workspace_id,
            workspace_incarnation,
            principal,
            issued_at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(ttl_ms.max(1_000)),
        };
        let mut map = self.grants.write();
        let mut order = self.order.write();
        map.retain(|_, g| g.expires_at_ms > now_ms);
        order.retain(|tok| map.contains_key(tok));
        while map.len() >= MAX_CHANNEL_GRANTS {
            if let Some(evict) = order.pop_front() {
                map.remove(&evict);
            } else {
                break;
            }
        }
        map.insert(token.clone(), grant.clone());
        order.push_back(token);
        grant
    }

    pub fn resolve(
        &self,
        workspace_id: &str,
        workspace_incarnation: u64,
        token: &str,
        now_ms: u64,
    ) -> Option<Principal> {
        let map = self.grants.read();
        let grant = map.get(token)?;
        if grant.workspace_id != workspace_id
            || grant.workspace_incarnation != workspace_incarnation
            || grant.expires_at_ms <= now_ms
        {
            return None;
        }
        Some(grant.principal.clone())
    }

    pub fn revoke(&self, token: &str) -> bool {
        self.grants
            .write()
            .remove(token)
            .is_some()
    }

    /// Revoke every grant issued for `workspace_id` (called on `close_session` so closed/reopened
    /// workspaces can never inherit stale grants).
    pub fn revoke_workspace(&self, workspace_id: &str) -> usize {
        let mut map = self.grants.write();
        let mut order = self.order.write();
        let before = map.len();
        map.retain(|_, g| g.workspace_id != workspace_id);
        order.retain(|tok| map.contains_key(tok));
        before.saturating_sub(map.len())
    }
}
