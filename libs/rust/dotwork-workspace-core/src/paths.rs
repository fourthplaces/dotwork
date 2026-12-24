//! Typed path and per-file incarnation algebra for `dotwork-workspace-core`.
//!
//! All raw client strings are validated and converted ONCE at the API edge into
//! [`WorkspacePath`] or [`PcRelPath`]. Internal state machines never re-strip `"pc/"`
//! prefixes heuristically.
//!
//! [`PcIncarnationHistory`] tracks every `.pc` document by monotonically increasing
//! [`IncarnationId`], recording explicit deletion tombstones (`None`) so **every**
//! ancestor consumer (3-way AST merge, external disk merge, HTML lens merge) stops
//! immediately at the newest deletion boundary and never merges across a delete-and-recreate!

use std::collections::{BTreeMap, VecDeque};
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum retained per-file revisions in [`PcIncarnationHistory`].
pub const MAX_PC_REV_HISTORY: usize = 32;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PathError {
    #[error("path must not be empty")]
    Empty,
    #[error("path `{0}` contains forbidden control or NUL byte")]
    ControlByte(String),
    #[error("path `{0}` contains traversal or invalid segment")]
    Traversal(String),
}

/// Canonical, validated workspace-relative path (e.g. `"pc/card.pc"`, `"pc/pc/card.pc"`, `"code/app.ts"`).
/// Guaranteed: non-empty, forward slashes only, no leading/trailing `/`, no `.` or `..` segments, no NUL.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct WorkspacePath(String);

impl WorkspacePath {
    pub fn parse(raw: &str) -> Result<Self, PathError> {
        let trimmed = raw.trim().replace('\\', "/");
        let trimmed = trimmed.trim_start_matches('/').trim_end_matches('/');
        if trimmed.is_empty() {
            return Err(PathError::Empty);
        }
        if trimmed.bytes().any(|b| b == 0 || b < 0x20) {
            return Err(PathError::ControlByte(raw.to_string()));
        }
        let mut segments = Vec::new();
        for seg in trimmed.split('/') {
            if seg.is_empty() || seg == "." || seg == ".." {
                return Err(PathError::Traversal(raw.to_string()));
            }
            segments.push(seg);
        }
        Ok(Self(segments.join("/")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }

    pub fn is_pc(&self) -> bool {
        self.0.starts_with("pc/")
    }

    /// Strip EXACTLY ONE leading `"pc/"` workspace namespace prefix without heuristic guessing.
    pub fn to_pc_rel(&self) -> Option<PcRelPath> {
        self.0
            .strip_prefix("pc/")
            .map(|rest| PcRelPath(rest.to_string()))
    }
}

impl TryFrom<String> for WorkspacePath {
    type Error = PathError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<WorkspacePath> for String {
    fn from(p: WorkspacePath) -> Self {
        p.0
    }
}

impl fmt::Display for WorkspacePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Typed canonical `.pc`-relative path (e.g. `"card.pc"`, `"pc/card.pc"`, `"ui/button.pc"`).
/// Distinct from [`WorkspacePath`] (`"pc/<PcRelPath>"`) so internal code never confuses a real
/// nested `"pc/"` directory with the workspace `"pc/"` namespace prefix.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PcRelPath(String);

impl PcRelPath {
    /// Construct from an already-canonical relative path (validates path safety without stripping `"pc/"`).
    pub fn from_canonical(raw: &str) -> Result<Self, PathError> {
        let wp = WorkspacePath::parse(raw)?;
        Ok(Self(wp.0))
    }

    /// Resolve an untrusted client API path ONCE at the API edge using explicit workspace directory
    /// configuration and a read-only existence oracle for nested `pc/<clean>`.
    pub fn parse_client_input(
        raw: &str,
        config: &PcPathConfig,
        exists_at_workspace_path: impl Fn(&WorkspacePath) -> bool,
    ) -> Result<Self, PathError> {
        let wp = WorkspacePath::parse(raw)?;
        let clean = wp.as_str();
        if let Some(stripped) = clean.strip_prefix("pc/") {
            match config {
                PcPathConfig::SingleDir => {
                    let nested_ws = WorkspacePath(format!("pc/{clean}"));
                    if exists_at_workspace_path(&nested_ws) {
                        return Ok(Self(clean.to_string()));
                    }
                    return Ok(Self(stripped.to_string()));
                }
                PcPathConfig::MultiDir { allowed_prefixes } => {
                    let has_pc_dir = allowed_prefixes.iter().any(|p| p == "pc");
                    if has_pc_dir {
                        // Only strip double-prefix `"pc/pc/..."` if `pc/<clean>` does NOT exist
                        // and `pc/<stripped>` DOES exist.
                        let as_clean_ws = WorkspacePath(format!("pc/{clean}"));
                        let as_stripped_ws = WorkspacePath(format!("pc/{stripped}"));
                        if clean.starts_with("pc/pc/")
                            && !exists_at_workspace_path(&as_clean_ws)
                            && exists_at_workspace_path(&as_stripped_ws)
                        {
                            return Ok(Self(stripped.to_string()));
                        }
                        return Ok(Self(clean.to_string()));
                    }
                    let stripped_matches_prefix = allowed_prefixes
                        .iter()
                        .any(|p| stripped == p || stripped.starts_with(&format!("{p}/")));
                    if stripped_matches_prefix {
                        return Ok(Self(stripped.to_string()));
                    }
                    return Ok(Self(clean.to_string()));
                }
            }
        }
        Ok(Self(clean.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }

    /// Lift into its canonical workspace path `"pc/<rel>"`.
    pub fn to_workspace_path(&self) -> WorkspacePath {
        WorkspacePath(format!("pc/{}", self.0))
    }
}

impl TryFrom<String> for PcRelPath {
    type Error = PathError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::from_canonical(&value)
    }
}

impl From<PcRelPath> for String {
    fn from(p: PcRelPath) -> Self {
        p.0
    }
}

impl fmt::Display for PcRelPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Workspace `.pc` directory layout configuration used ONLY at the API edge by [`PcRelPath::parse_client_input`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PcPathConfig {
    SingleDir,
    MultiDir { allowed_prefixes: Vec<String> },
}

/// Monotonically increasing file incarnation identifier. Deleting a file and later recreating a file
/// at the same [`PcRelPath`] allocates a strictly new `IncarnationId`, making delete-and-recreate
/// boundaries unambiguous across staging receipts, 3-way AST merges, disk merges, and HTML lens merges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct IncarnationId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcRevEntry {
    pub rev: u64,
    pub state: Option<(IncarnationId, String)>,
}

/// Single authoritative per-file `.pc` revision and incarnation ring buffer.
///
/// Every publication path updates this through [`Self::record_present`],
/// [`Self::record_deleted`], or [`Self::record_incarnation_break`]. Every ancestor consumer
/// queries it through [`Self::source_at_rev`], [`Self::had_absence_between`], or
/// [`Self::find_in_current_incarnation`], guaranteeing that NO merge path ever crosses an
/// intervening deletion or gross-rewrite incarnation boundary — even after > [`MAX_PC_REV_HISTORY`]
/// subsequent edits evict old source snapshots from the bounded ring!
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PcIncarnationHistory {
    next_incarnation: u64,
    current_incarnation: BTreeMap<PcRelPath, Option<IncarnationId>>,
    /// Permanent O(1)-per-file revision at which the currently active incarnation began (created
    /// or recreated). Never evicted by [`MAX_PC_REV_HISTORY`], so stale operations from before
    /// the current incarnation are always detected even after hundreds of same-owner edits.
    #[serde(default)]
    incarnation_start_rev: BTreeMap<PcRelPath, u64>,
    /// Permanent O(1)-per-file watermark of the newest deletion or incarnation-break revision.
    /// Never evicted by [`MAX_PC_REV_HISTORY`].
    #[serde(default)]
    last_deletion_rev: BTreeMap<PcRelPath, u64>,
    rings: BTreeMap<PcRelPath, VecDeque<PcRevEntry>>,
}

impl PcIncarnationHistory {
    pub fn new() -> Self {
        Self::default()
    }

    fn alloc_incarnation(&mut self) -> IncarnationId {
        self.next_incarnation += 1;
        IncarnationId(self.next_incarnation)
    }

    /// Return the live incarnation ID of `path` if the file currently exists, or `None` if absent/deleted.
    pub fn current_incarnation(&self, path: &PcRelPath) -> Option<IncarnationId> {
        self.current_incarnation.get(path).copied().flatten()
    }

    /// Record that `path` exists with `content` at post-commit workspace revision `rev`.
    /// Reuses the active [`IncarnationId`] if currently present; allocates a fresh [`IncarnationId`]
    /// if the file is newly created or recreated after deletion.
    pub fn record_present(
        &mut self,
        path: &PcRelPath,
        rev: u64,
        content: String,
    ) -> IncarnationId {
        let inc = match self.current_incarnation.get(path).copied().flatten() {
            Some(existing) => {
                self.incarnation_start_rev
                    .entry(path.clone())
                    .or_insert(rev);
                existing
            }
            None => {
                let fresh = self.alloc_incarnation();
                self.current_incarnation.insert(path.clone(), Some(fresh));
                self.incarnation_start_rev.insert(path.clone(), rev);
                fresh
            }
        };
        self.push_entry(
            path,
            PcRevEntry {
                rev,
                state: Some((inc, content)),
            },
        );
        inc
    }

    /// Record an explicit deletion tombstone at post-commit workspace revision `rev`, closing
    /// any active incarnation for `path`.
    pub fn record_deleted(&mut self, path: &PcRelPath, rev: u64) {
        self.current_incarnation.insert(path.clone(), None);
        self.incarnation_start_rev.remove(path);
        let prev = self.last_deletion_rev.get(path).copied().unwrap_or(0);
        if rev >= prev {
            self.last_deletion_rev.insert(path.clone(), rev);
        }
        self.push_entry(path, PcRevEntry { rev, state: None });
    }

    /// Record an explicit incarnation break at `rev` (e.g. a structurally incompatible gross disk
    /// rewrite or branch switch) so any guarded operation based before `rev` fails closed.
    pub fn record_incarnation_break(
        &mut self,
        path: &PcRelPath,
        rev: u64,
        content: String,
    ) -> IncarnationId {
        self.record_deleted(path, rev);
        self.record_present(path, rev, content)
    }

    fn push_entry(&mut self, path: &PcRelPath, entry: PcRevEntry) {
        let ring = self.rings.entry(path.clone()).or_default();
        if let Some(last) = ring.back_mut() {
            // Only coalesce same-rev entries when BOTH are present with the SAME incarnation or
            // BOTH are tombstones. NEVER overwrite a deletion tombstone (`None`) with a newly
            // created incarnation (`Some`) at the same rev — a delete+recreate inside ONE
            // transaction MUST preserve the tombstone so `had_absence_between` &
            // `find_in_current_incarnation` refuse cross-incarnation ancestors!
            let same_kind = match (&last.state, &entry.state) {
                (None, None) => true,
                (Some((inc_a, _)), Some((inc_b, _))) => inc_a == inc_b,
                _ => false,
            };
            if last.rev == entry.rev && same_kind {
                last.state = entry.state;
                return;
            }
        }
        ring.push_back(entry);
        while ring.len() > MAX_PC_REV_HISTORY {
            ring.pop_front();
        }
    }

    /// Look up the recorded source and incarnation at or before `target_rev`.
    /// Returns `None` if the latest entry at or before `target_rev` was a deletion tombstone!
    pub fn source_at_rev(&self, path: &PcRelPath, target_rev: u64) -> Option<(IncarnationId, &str)> {
        let ring = self.rings.get(path)?;
        ring.iter()
            .rev()
            .find(|e| e.rev <= target_rev)
            .and_then(|e| e.state.as_ref().map(|(inc, src)| (*inc, src.as_str())))
    }

    /// True if `path` recorded an explicit deletion tombstone or incarnation break strictly after
    /// `after_rev` and at or before `up_to_rev`, OR transitioned to a different [`IncarnationId`]
    /// across `(after_rev, up_to_rev]`.
    ///
    /// Uses permanent O(1)-per-file watermarks (`last_deletion_rev` & `incarnation_start_rev`) in
    /// addition to the bounded source ring, so protection NEVER expires after `MAX_PC_REV_HISTORY`
    /// subsequent edits!
    pub fn had_absence_between(&self, path: &PcRelPath, after_rev: u64, up_to_rev: u64) -> bool {
        if up_to_rev <= after_rev {
            return false;
        }
        if let Some(&del_rev) = self.last_deletion_rev.get(path) {
            if del_rev > after_rev && del_rev <= up_to_rev {
                return true;
            }
        }
        if let Some(&start_rev) = self.incarnation_start_rev.get(path) {
            if start_rev > after_rev && start_rev <= up_to_rev {
                return true;
            }
        }
        let Some(ring) = self.rings.get(path) else {
            return false;
        };
        if ring
            .iter()
            .any(|e| e.rev > after_rev && e.rev <= up_to_rev && e.state.is_none())
        {
            return true;
        }
        let inc_at_after = self.source_at_rev(path, after_rev).map(|(inc, _)| inc);
        let inc_at_end = self.source_at_rev(path, up_to_rev).map(|(inc, _)| inc);
        match (inc_at_after, inc_at_end) {
            (Some(a), Some(b)) => a != b,
            _ => false,
        }
    }

    /// Centralized incarnation-bounded ancestor lookup shared by 3-way AST merge, cooperating disk
    /// merge, and HTML lens merge: scans backwards from newest and **STOPS IMMEDIATELY** at the
    /// newest deletion tombstone (`None`) OR any earlier [`IncarnationId`] so a previous
    /// incarnation can NEVER match!
    pub fn find_in_current_incarnation<F>(&self, path: &PcRelPath, mut predicate: F) -> Option<&str>
    where
        F: FnMut(u64, &str) -> bool,
    {
        let cur_inc = self.current_incarnation(path)?;
        let ring = self.rings.get(path)?;
        for entry in ring.iter().rev() {
            match &entry.state {
                None => break,
                Some((inc, src)) => {
                    if *inc != cur_inc {
                        break;
                    }
                    if predicate(entry.rev, src.as_str()) {
                        return Some(src.as_str());
                    }
                }
            }
        }
        None
    }
}
