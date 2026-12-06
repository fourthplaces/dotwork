//! `paperclip-live`: 100% target-agnostic, zero-I/O Paperclip Live HMR engine.
//!
//! Owns the hot [`ParsedDocCache`], reverse-dependency invalidation, monotonic per-file
//! revision state machine (`base_rev` / `rev` / `content_hash`), last-known-good error
//! recovery, and sound byte-identity tier classification via [`LiveTarget`].
//!
//! Knows **nothing** about HTML, CSS, React, SwiftUI, Compose, sockets, or the filesystem.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use paperclip::semantic::normalize_path;
use paperclip::{Diagnostic, FileLoader, ParsedDocCache, PcGraph};
use serde::{Deserialize, Serialize};

pub const LIVE_PROTOCOL_VERSION: u32 = 1;

/// Deterministic 128-bit content hash (dual-seed FNV-1a, 32 lowercase hex chars).
/// Zero external crate dependencies, stable across platforms and WASM.
pub fn content_hash_hex(bytes: &[u8]) -> String {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for &b in bytes {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 = h2.wrapping_mul(0x100000001b3);
        h2 ^= u64::from(b).wrapping_add(0x9e);
    }
    format!("{h1:016x}{h2:016x}")
}

/// Soundness-by-construction HMR patch classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PatchTier {
    /// Neither structural output nor style output changed.
    NoOp,
    /// Structural output is **byte-identical** (`new.structural_fingerprint == old.structural_fingerprint`).
    /// Safe for atomic whole-sheet style replacement with zero component remount.
    StyleOnly,
    /// Structural output changed (or first compilation). Must trigger structural codegen / refresh.
    Structural,
}

/// Output produced by a target compiler implementing [`LiveTarget`].
#[derive(Debug, Clone, PartialEq)]
pub struct LiveTargetOutput {
    /// Deterministic hash of the target's structural codegen (e.g. exact emitted `.pc.tsx` bytes).
    /// Tier 1 (`StyleOnly`) is emitted iff this fingerprint is byte-identical to the prior revision.
    pub structural_fingerprint: String,
    /// Deterministic hash of `style_payload`.
    pub style_hash: String,
    /// Complete per-file style/token sheet for atomic whole-sheet replacement (`replaceSync`).
    pub style_payload: String,
    /// Generated target artifacts keyed by suffix or relative path (e.g. `".tsx"`, `".css"`).
    pub artifacts: BTreeMap<String, String>,
    /// Compiler & lint diagnostics for this entry.
    pub diagnostics: Vec<Diagnostic>,
}

/// Target compiler adapter trait. Implemented externally by `paperclip-html`, future
/// SwiftUI/Compose targets, GPU targets, etc.
pub trait LiveTarget {
    fn target_id(&self) -> &str;
    fn compile_entry(&self, graph: &PcGraph, entry: &str) -> Result<LiveTargetOutput, String>;
}

/// Wire envelope emitted by [`LiveSession`] for every affected entry file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePatchEnvelope {
    pub protocol_version: u32,
    pub target: String,
    pub file: String,
    /// Previous revision the client must hold to apply cleanly (0 on initial/resync snapshot).
    pub base_rev: u64,
    /// New monotonic revision for `file`.
    pub rev: u64,
    /// Optional actor/writer identifier used to suppress save/watch echo loops.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor_id: Option<String>,
    pub tier: PatchTier,
    pub structural_fingerprint: String,
    pub style_hash: String,
    /// Complete per-file style sheet for atomic whole-sheet replacement (never additive/indexed).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style_payload: Option<String>,
    /// Generated target artifacts (emitted on `Structural` changes or when explicitly requested).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub artifacts: BTreeMap<String, String>,
    /// `false` on parse/compile error — clients MUST keep their last-known-good sheet mounted.
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

/// Inbound client control messages (App -> Live Server / Studio).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LiveClientMessage {
    /// Request a full resync snapshot for one file (e.g. after `baseRev` mismatch or reconnect).
    Resync { file: String },
    /// Acknowledge that the host bundler (e.g. Vite) applied a disk revision matching `style_hash`.
    ConfirmBundlerHash { file: String, style_hash: String },
    /// Reverse element picker (`⌥`-click in running app -> focus node in Studio).
    FocusNode {
        file: String,
        component: String,
        source_id: String,
    },
    /// Toggle active document-level global variants (e.g. `["light", "compact"]`).
    SetDocVariants { variants: Vec<String> },
}

#[derive(Debug, Clone)]
struct EntryState {
    rev: u64,
    structural_fingerprint: String,
    style_hash: String,
    style_payload: String,
    imported_files: BTreeSet<String>,
}

struct OverlayLoader<'a> {
    overlays: &'a BTreeMap<String, String>,
    fallback: &'a dyn FileLoader,
}

impl<'a> FileLoader for OverlayLoader<'a> {
    fn load_source(&self, path: &str) -> Result<String, String> {
        let norm = normalize_path(path);
        if let Some(src) = self.overlays.get(&norm) {
            return Ok(src.clone());
        }
        if let Some(src) = self.overlays.get(path) {
            return Ok(src.clone());
        }
        self.fallback.load_source(path)
    }
}

/// Stateful, hot in-memory Paperclip Live HMR session.
///
/// Tracks parsed ASTs, reverse dependencies, monotonic revisions, and last-known-good state
/// across any set of registered workspace entry `.pc` files.
pub struct LiveSession<T: LiveTarget> {
    target: T,
    cache: ParsedDocCache,
    overlays: BTreeMap<String, String>,
    entries: BTreeMap<String, EntryState>,
    /// `dependency_file -> set of registered entry files that transitively import it`.
    reverse_deps: BTreeMap<String, BTreeSet<String>>,
}

impl<T: LiveTarget> LiveSession<T> {
    pub fn new(target: T) -> Self {
        Self {
            target,
            cache: ParsedDocCache::default(),
            overlays: BTreeMap::new(),
            entries: BTreeMap::new(),
            reverse_deps: BTreeMap::new(),
        }
    }

    pub fn target(&self) -> &T {
        &self.target
    }

    /// Register and compile an entry `.pc` file, populating the hot cache and reverse-dependency graph.
    pub fn register_entry(
        &mut self,
        entry: &str,
        loader: &dyn FileLoader,
    ) -> LivePatchEnvelope {
        let norm = normalize_path(entry);
        self.compile_one(&norm, None, loader, true)
    }

    /// Update a `.pc` file's source in memory (unsaved edit, disk save, or AI stream) and
    /// recompile ONLY that file and its registered reverse dependents.
    pub fn update_file(
        &mut self,
        file: &str,
        source: String,
        actor_id: Option<String>,
        loader: &dyn FileLoader,
    ) -> Vec<LivePatchEnvelope> {
        let norm = normalize_path(file);
        self.overlays.insert(norm.clone(), source);

        let affected = self.affected_entries(&norm);
        let mut envelopes = Vec::with_capacity(affected.len());
        for entry in affected {
            let env = self.compile_one(&entry, actor_id.clone(), loader, false);
            envelopes.push(env);
        }
        envelopes
    }

    /// Clear an in-memory overlay for `file` (e.g. after disk save confirmation).
    pub fn clear_overlay(&mut self, file: &str) {
        let norm = normalize_path(file);
        self.overlays.remove(&norm);
    }

    /// Return the set of registered entry files affected by a change to `file` (always deterministic order).
    pub fn affected_entries(&self, file: &str) -> Vec<String> {
        let norm = normalize_path(file);
        let mut out = BTreeSet::new();
        let mut queue = VecDeque::new();
        queue.push_back(norm.clone());
        let mut visited = BTreeSet::new();
        visited.insert(norm.clone());

        if self.entries.contains_key(&norm) {
            out.insert(norm.clone());
        }

        while let Some(cur) = queue.pop_front() {
            if let Some(deps) = self.reverse_deps.get(&cur) {
                for dep in deps {
                    if self.entries.contains_key(dep) {
                        out.insert(dep.clone());
                    }
                    if visited.insert(dep.clone()) {
                        queue.push_back(dep.clone());
                    }
                }
            }
        }

        // If the updated file wasn't registered yet, compile it directly as an entry.
        if out.is_empty() {
            out.insert(norm);
        }
        out.into_iter().collect()
    }

    /// Produce a full resync snapshot (`base_rev: 0`) for a client whose revision drifted or reconnected.
    pub fn resync_entry(&self, file: &str) -> Option<LivePatchEnvelope> {
        let norm = normalize_path(file);
        let st = self.entries.get(&norm)?;
        Some(LivePatchEnvelope {
            protocol_version: LIVE_PROTOCOL_VERSION,
            target: self.target.target_id().to_string(),
            file: norm,
            base_rev: 0,
            rev: st.rev,
            actor_id: None,
            tier: PatchTier::StyleOnly,
            structural_fingerprint: st.structural_fingerprint.clone(),
            style_hash: st.style_hash.clone(),
            style_payload: Some(st.style_payload.clone()),
            artifacts: BTreeMap::new(),
            ok: true,
            error: None,
            diagnostics: Vec::new(),
        })
    }

    /// Current revision number for a registered entry, if any.
    pub fn entry_rev(&self, file: &str) -> Option<u64> {
        self.entries.get(&normalize_path(file)).map(|s| s.rev)
    }

    fn compile_one(
        &mut self,
        entry: &str,
        actor_id: Option<String>,
        loader: &dyn FileLoader,
        include_artifacts: bool,
    ) -> LivePatchEnvelope {
        let overlay_loader = OverlayLoader {
            overlays: &self.overlays,
            fallback: loader,
        };

        let graph = match PcGraph::load_cached(entry, &overlay_loader, &mut self.cache) {
            Ok(g) => g,
            Err(err) => return self.error_envelope(entry, actor_id, err),
        };

        let compiled = match self.target.compile_entry(&graph, entry) {
            Ok(out) => out,
            Err(err) => return self.error_envelope(entry, actor_id, err),
        };

        // Collect all files transitively imported by this entry for reverse-dependency invalidation.
        let imported: BTreeSet<String> = graph
            .documents
            .keys()
            .filter(|k| k.as_str() != entry)
            .cloned()
            .collect();

        // Determine soundness-by-construction tier against last-known-good EntryState.
        let (base_rev, next_rev, tier) = match self.entries.get(entry) {
            None => (0, 1, PatchTier::Structural),
            Some(prev) => {
                if prev.structural_fingerprint == compiled.structural_fingerprint {
                    if prev.style_hash == compiled.style_hash {
                        (prev.rev, prev.rev, PatchTier::NoOp)
                    } else {
                        (prev.rev, prev.rev + 1, PatchTier::StyleOnly)
                    }
                } else {
                    (prev.rev, prev.rev + 1, PatchTier::Structural)
                }
            }
        };

        // Update reverse dependency edges cleanly (remove stale edges, add new ones).
        if let Some(prev) = self.entries.get(entry) {
            for old_dep in &prev.imported_files {
                if !imported.contains(old_dep) {
                    if let Some(set) = self.reverse_deps.get_mut(old_dep) {
                        set.remove(entry);
                    }
                }
            }
        }
        for dep in &imported {
            self.reverse_deps
                .entry(dep.clone())
                .or_default()
                .insert(entry.to_string());
        }

        // Persist last-known-good state.
        self.entries.insert(
            entry.to_string(),
            EntryState {
                rev: next_rev,
                structural_fingerprint: compiled.structural_fingerprint.clone(),
                style_hash: compiled.style_hash.clone(),
                style_payload: compiled.style_payload.clone(),
                imported_files: imported,
            },
        );

        let emit_artifacts = include_artifacts || tier == PatchTier::Structural;
        LivePatchEnvelope {
            protocol_version: LIVE_PROTOCOL_VERSION,
            target: self.target.target_id().to_string(),
            file: entry.to_string(),
            base_rev,
            rev: next_rev,
            actor_id,
            tier,
            structural_fingerprint: compiled.structural_fingerprint,
            style_hash: compiled.style_hash,
            style_payload: if tier == PatchTier::NoOp {
                None
            } else {
                Some(compiled.style_payload)
            },
            artifacts: if emit_artifacts {
                compiled.artifacts
            } else {
                BTreeMap::new()
            },
            ok: true,
            error: None,
            diagnostics: compiled.diagnostics,
        }
    }

    fn error_envelope(
        &self,
        entry: &str,
        actor_id: Option<String>,
        err: String,
    ) -> LivePatchEnvelope {
        let prev = self.entries.get(entry);
        let rev = prev.map(|s| s.rev).unwrap_or(0);
        LivePatchEnvelope {
            protocol_version: LIVE_PROTOCOL_VERSION,
            target: self.target.target_id().to_string(),
            file: entry.to_string(),
            base_rev: rev,
            rev,
            actor_id,
            tier: PatchTier::NoOp,
            structural_fingerprint: prev
                .map(|s| s.structural_fingerprint.clone())
                .unwrap_or_default(),
            style_hash: prev.map(|s| s.style_hash.clone()).unwrap_or_default(),
            style_payload: None,
            artifacts: BTreeMap::new(),
            ok: false,
            error: Some(err),
            diagnostics: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paperclip::MemoryFileLoader;

    /// Minimal target-agnostic test compiler that hashes component structure separately from styles/tokens.
    struct MockTarget;

    impl LiveTarget for MockTarget {
        fn target_id(&self) -> &str {
            "mock"
        }

        fn compile_entry(&self, graph: &PcGraph, entry: &str) -> Result<LiveTargetOutput, String> {
            let doc = graph
                .documents
                .get(entry)
                .ok_or_else(|| format!("missing entry {entry}"))?;

            // Structural fingerprint depends on component names, props, element tags/ids/text — NOT style decls or token values.
            let mut structural = String::new();
            for c in &doc.components {
                structural.push_str(&format!("comp:{}:{};", c.name, c.props.len()));
                if let Some(ref r) = c.render {
                    fn walk_el(el: &paperclip::ElementNode, out: &mut String) {
                        out.push_str(&format!("el:{}:{};", el.tag, el.id));
                        for ch in &el.children {
                            match ch {
                                paperclip::ChildNode::Element(sub) => walk_el(sub, out),
                                paperclip::ChildNode::Text { value, .. } => {
                                    out.push_str(&format!("txt:{value:?};"));
                                }
                                paperclip::ChildNode::Slot { name, .. } => {
                                    out.push_str(&format!("slot:{name};"));
                                }
                                paperclip::ChildNode::Insert { name, .. } => {
                                    out.push_str(&format!("ins:{name};"));
                                }
                            }
                        }
                    }
                    walk_el(r, &mut structural);
                }
            }

            // Style payload includes all canonical tokens + component style decls.
            let mut style = String::new();
            for (_file, k, v) in graph.collect_canonical_tokens() {
                style.push_str(&format!("--{k}={v:?};"));
            }
            for c in &doc.components {
                if let Some(ref r) = c.render {
                    for sb in &r.styles {
                        for d in &sb.declarations {
                            style.push_str(&format!("{}:{:?};", d.name, d.value));
                        }
                    }
                }
            }

            let sf = content_hash_hex(structural.as_bytes());
            let sh = content_hash_hex(style.as_bytes());
            let mut artifacts = BTreeMap::new();
            artifacts.insert(".mock".to_string(), structural);
            Ok(LiveTargetOutput {
                structural_fingerprint: sf,
                style_hash: sh,
                style_payload: style,
                artifacts,
                diagnostics: Vec::new(),
            })
        }
    }

    #[test]
    fn byte_identity_tier_classification_reverse_deps_resync_and_error_recovery() {
        let tokens = "target any\npublic token { bg: #0a0a0d\n space05: 16px }\n";
        let card = r#"
target any
import "./tokens.pc" as theme
public component Card {
  render div root {
    style { background: theme.bg; padding: theme.space05 }
    text "Hello"
  }
}
"#;
        let loader = MemoryFileLoader::default()
            .with_file("tokens.pc", tokens)
            .with_file("card.pc", card);

        let mut session = LiveSession::new(MockTarget);
        let init_tok = session.register_entry("tokens.pc", &loader);
        let init_card = session.register_entry("card.pc", &loader);
        assert_eq!(init_tok.tier, PatchTier::Structural);
        assert_eq!(init_card.tier, PatchTier::Structural);
        assert_eq!(init_card.rev, 1);

        // 1. Editing tokens.pc invalidates BOTH tokens.pc AND card.pc via reverse_deps,
        //    and BOTH classify cleanly as StyleOnly (byte-identical structural fingerprint)!
        let envs = session.update_file(
            "tokens.pc",
            "target any\npublic token { bg: #ffffff\n space05: 20px }\n".to_string(),
            Some("studio".to_string()),
            &loader,
        );
        assert_eq!(envs.len(), 2);
        let card_env = envs.iter().find(|e| e.file == "card.pc").unwrap();
        assert_eq!(card_env.tier, PatchTier::StyleOnly);
        assert_eq!(card_env.base_rev, 1);
        assert_eq!(card_env.rev, 2);
        assert_eq!(card_env.actor_id.as_deref(), Some("studio"));
        assert!(card_env.style_payload.is_some());
        assert!(card_env.artifacts.is_empty(), "StyleOnly must not emit structural artifacts");

        // 2. Identical save emits NoOp without bumping rev
        let noop_envs = session.update_file(
            "tokens.pc",
            "target any\npublic token { bg: #ffffff\n space05: 20px }\n".to_string(),
            None,
            &loader,
        );
        let card_noop = noop_envs.iter().find(|e| e.file == "card.pc").unwrap();
        assert_eq!(card_noop.tier, PatchTier::NoOp);
        assert_eq!(card_noop.rev, 2);

        // 3. Structural edit (changing default text) MUST escalate to Structural!
        let struct_envs = session.update_file(
            "card.pc",
            card.replace("Hello", "World"),
            None,
            &loader,
        );
        assert_eq!(struct_envs.len(), 1);
        assert_eq!(struct_envs[0].tier, PatchTier::Structural);
        assert_eq!(struct_envs[0].base_rev, 2);
        assert_eq!(struct_envs[0].rev, 3);
        assert!(!struct_envs[0].artifacts.is_empty());

        // 4. Parse error keeps last-known-good state untouched (ok: false, rev unchanged)
        let err_envs = session.update_file("card.pc", "component Broken { {{{".to_string(), None, &loader);
        assert!(!err_envs[0].ok);
        assert!(err_envs[0].error.is_some());
        assert_eq!(err_envs[0].rev, 3);

        // 5. Resync returns last-known-good rev 3 snapshot (`base_rev: 0`)
        let resync = session.resync_entry("card.pc").unwrap();
        assert_eq!(resync.base_rev, 0);
        assert_eq!(resync.rev, 3);
        assert!(resync.ok);
    }
}
