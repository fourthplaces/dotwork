//! Organ 6 (`dotwork-server::streaming`): Audience-scoped ephemeral runtime `PreviewCache`
//! (Contract 1.3 — Two-Class Preview Separation, Gates A5 & B7).
//!
//! Class B ephemeral runtime viewport captures (Studio heartbeats, live captures, `preview.set`,
//! `context.sync`) live 100% inside [`PreviewCache`], keyed by
//! `(workspace_incarnation, audience_key, ref_name, tree_sha256)`. They NEVER mutate `live_docs`,
//! `live_tree_sha256`, or `main_rev`!
//!
//! Class A authored/imported `preview.png` attachments remain versioned inside `WorkspaceDocumentStore`.

use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::Mutex;

const MAX_PREVIEW_CACHE_ENTRIES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PreviewCacheKey {
    pub workspace_incarnation: u64,
    pub audience_key: String,
    pub ref_name: String,
    pub tree_sha256: String,
}

#[derive(Debug, Clone)]
struct PreviewEntry {
    bytes: Arc<[u8]>,
    seq: u64,
}

/// Thread-safe, bounded, audience-scoped cache of Class B ephemeral runtime viewport captures.
#[derive(Debug)]
pub struct PreviewCache {
    inner: Mutex<(u64, BTreeMap<PreviewCacheKey, PreviewEntry>)>,
}

impl Default for PreviewCache {
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for PreviewCache {
    fn clone(&self) -> Self {
        let g = self.inner.lock();
        Self {
            inner: Mutex::new((g.0, g.1.clone())),
        }
    }
}

impl PreviewCache {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new((0, BTreeMap::new())),
        }
    }

    /// Store a Class B ephemeral runtime PNG capture for `(incarnation, audience, ref, tree_sha)`
    /// WITHOUT mutating any Merkle tree or `main_rev`!
    pub fn put(
        &self,
        workspace_incarnation: u64,
        audience_key: impl Into<String>,
        ref_name: impl Into<String>,
        tree_sha256: impl Into<String>,
        bytes: &[u8],
    ) {
        let mut g = self.inner.lock();
        g.0 = g.0.saturating_add(1);
        let seq = g.0;
        let key = PreviewCacheKey {
            workspace_incarnation,
            audience_key: audience_key.into(),
            ref_name: ref_name.into(),
            tree_sha256: tree_sha256.into(),
        };
        g.1.insert(
            key,
            PreviewEntry {
                bytes: Arc::from(bytes.to_vec().into_boxed_slice()),
                seq,
            },
        );
        while g.1.len() > MAX_PREVIEW_CACHE_ENTRIES {
            if let Some(oldest_key) = g
                .1
                .iter()
                .min_by_key(|(_, v)| v.seq)
                .map(|(k, _)| k.clone())
            {
                g.1.remove(&oldest_key);
            } else {
                break;
            }
        }
    }

    /// Fetch the cached runtime preview for the exact `(incarnation, audience, ref, tree_sha)` tuple.
    pub fn get(
        &self,
        workspace_incarnation: u64,
        audience_key: &str,
        ref_name: &str,
        tree_sha256: &str,
    ) -> Option<Vec<u8>> {
        let key = PreviewCacheKey {
            workspace_incarnation,
            audience_key: audience_key.to_string(),
            ref_name: ref_name.to_string(),
            tree_sha256: tree_sha256.to_string(),
        };
        self.inner.lock().1.get(&key).map(|e| e.bytes.to_vec())
    }

    /// Fetch the most recent cached runtime preview for `(incarnation, audience, ref)` (fallback
    /// for offline/headless capture when no exact tree match was uploaded yet).
    pub fn get_latest_for_audience(
        &self,
        workspace_incarnation: u64,
        audience_key: &str,
        ref_name: &str,
    ) -> Option<Vec<u8>> {
        self.inner
            .lock()
            .1
            .iter()
            .filter(|(k, _)| {
                k.workspace_incarnation == workspace_incarnation
                    && k.audience_key == audience_key
                    && k.ref_name == ref_name
            })
            .max_by_key(|(_, v)| v.seq)
            .map(|(_, v)| v.bytes.to_vec())
    }

    /// Evict all cached previews for a specific audience (e.g. on reader downgrade/revocation).
    pub fn evict_audience(&self, audience_key: &str) {
        self.inner
            .lock()
            .1
            .retain(|k, _| k.audience_key != audience_key);
    }

    pub fn len(&self) -> usize {
        self.inner.lock().1.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.lock().1.is_empty()
    }
}
