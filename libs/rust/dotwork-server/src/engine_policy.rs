//! Centralized server-side target-ID policy, workspace write-boundary checks,
//! and incremental [`MountDependencyIndex`] for multi-target Paperclip composition.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use paperclip::{semantic::normalize_path, PcGraph};
use paperclip::engine::{CompiledMountArtifact, EngineCompileOutput};

pub const TARGET_HTML: &str = "html";
pub const TARGET_SWIFTUI: &str = "swiftui";
pub const TARGET_SKIN: &str = "dotwork/skin";
pub const TARGET_BRUSHWORK: &str = "dotwork/brushwork";
pub const TARGET_ANY: &str = "any";

pub fn is_html_target(target: &str) -> bool {
    target == TARGET_HTML
}

pub fn is_swiftui_target(target: &str) -> bool {
    target == TARGET_SWIFTUI
}

pub fn is_brushwork_target(target: &str) -> bool {
    target == TARGET_BRUSHWORK
}

pub fn is_skin_target(target: &str) -> bool {
    target == TARGET_SKIN
}

pub fn is_token_only_target(target: &str) -> bool {
    target == TARGET_ANY
}

/// Returns `true` when `rel_path` should be treated as read-only for Studio drill-in mutations:
/// - the file is not present in the opened session's writable `pc/` workspace map, OR
/// - the path traverses outside the root (`..`) or is an absolute path outside `project_root`.
pub fn is_path_read_only_for_workspace(
    rel_path: &str,
    workspace_pc_files: &BTreeMap<String, String>,
    project_root: Option<&Path>,
) -> bool {
    let clean = rel_path.trim_start_matches('/').trim_start_matches("pc/");
    if clean.is_empty() || clean.contains("..") {
        return true;
    }
    if Path::new(rel_path).is_absolute() {
        let Some(root) = project_root else {
            return true;
        };
        let canonical_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let canonical_target =
            std::fs::canonicalize(rel_path).unwrap_or_else(|_| Path::new(rel_path).to_path_buf());
        if !canonical_target.starts_with(&canonical_root) {
            return true;
        }
    }
    !workspace_pc_files.contains_key(clean) && !workspace_pc_files.contains_key(rel_path)
}

/// Marks `read_only` on every [`CompiledMountArtifact`] in `artifacts` based on workspace boundaries.
pub fn stamp_mount_read_only(
    artifacts: &mut BTreeMap<String, CompiledMountArtifact>,
    workspace_pc_files: &BTreeMap<String, String>,
    project_root: Option<&Path>,
) {
    for artifact in artifacts.values_mut() {
        artifact.read_only = is_path_read_only_for_workspace(
            &artifact.artifact_key.source_file,
            workspace_pc_files,
            project_root,
        );
    }
}

/// Collect the transitive `.pc` file closure reachable from `start_file` in `graph`,
/// including shared untargeted (`target any`) token files imported by either the entry
/// canvas or the mounted child itself.
fn collect_transitive_file_deps(graph: &PcGraph, start_file: &str) -> BTreeSet<String> {
    let mut deps = BTreeSet::new();
    let mut stack = vec![normalize_path(start_file)];
    while let Some(file) = stack.pop() {
        if !deps.insert(file.clone()) {
            continue;
        }
        if let Some(doc) = graph.documents.get(&file) {
            let dir = Path::new(&file).parent().unwrap_or(Path::new(""));
            for imp in &doc.imports {
                let resolved = normalize_path(&dir.join(&imp.path).to_string_lossy());
                if !deps.contains(&resolved) {
                    stack.push(resolved);
                }
            }
        }
    }
    // Include any untargeted token files (`target any`) loaded in the parent graph so theme
    // token edits also refresh every mounted artifact's `tokenMatrix`.
    for (file, doc) in &graph.documents {
        if is_token_only_target(doc.effective_target()) {
            deps.insert(file.clone());
        }
    }
    deps
}

/// Incremental dependency index mapping compiled cross-target child artifacts to their
/// transitive `.pc` file closures and parent canvases.
///
/// Enables atomic emission of `htmlPatchesByCanvas` + `mountedArtifactsUpdated` inside one
/// `pc_updated` envelope whenever a child `.pc` file or shared `theme.pc` changes.
#[derive(Debug, Clone, Default)]
pub struct MountDependencyIndex {
    /// `ArtifactKey::lookup_key` (`source_file::component_name`) -> transitive `.pc` file closure.
    pub artifact_deps: BTreeMap<String, BTreeSet<String>>,
    /// `canvas_file` (parent `.pc` path) -> mounted `ArtifactKey::lookup_key` set.
    pub canvas_mounts: BTreeMap<String, BTreeSet<String>>,
    /// Latest compiled artifact per `ArtifactKey::lookup_key`.
    pub artifacts: BTreeMap<String, CompiledMountArtifact>,
}

impl MountDependencyIndex {
    pub fn clear_canvas(&mut self, canvas_path: &str) {
        let canvas_key = normalize_path(canvas_path);
        self.canvas_mounts.remove(&canvas_key);
    }

    pub fn record_canvas_compile(
        &mut self,
        canvas_path: &str,
        compiled: &EngineCompileOutput,
        graph: &PcGraph,
    ) -> BTreeMap<String, CompiledMountArtifact> {
        let mut changed = BTreeMap::new();
        let canvas_key = normalize_path(canvas_path);
        let mut mount_keys = BTreeSet::new();
        for (lookup, artifact) in &compiled.mounted_artifacts {
            mount_keys.insert(lookup.clone());
            let deps = collect_transitive_file_deps(graph, &artifact.artifact_key.source_file);
            self.artifact_deps.insert(lookup.clone(), deps);
            let hash_changed = self
                .artifacts
                .get(lookup)
                .map(|prev| {
                    prev.artifact_key.content_hash != artifact.artifact_key.content_hash
                        || prev.token_matrix != artifact.token_matrix
                        || prev.read_only != artifact.read_only
                        || prev.error != artifact.error
                })
                .unwrap_or(true);
            if hash_changed {
                changed.insert(lookup.clone(), artifact.clone());
            }
            self.artifacts.insert(lookup.clone(), artifact.clone());
        }
        if mount_keys.is_empty() {
            self.canvas_mounts.remove(&canvas_key);
        } else {
            self.canvas_mounts.insert(canvas_key, mount_keys);
        }
        changed
    }

    /// Returns every indexed parent canvas that mounts an artifact depending on any file in `changed_rels`.
    pub fn affected_canvases_for_files(&self, changed_rels: &[String]) -> Vec<String> {
        let normalized: BTreeSet<String> = changed_rels.iter().map(|p| normalize_path(p)).collect();
        let affected_keys = self.affected_artifact_keys_normalized(&normalized);
        let mut canvases = Vec::new();
        for (canvas, mounts) in &self.canvas_mounts {
            if normalized.contains(canvas) || mounts.iter().any(|k| affected_keys.contains(k)) {
                canvases.push(canvas.clone());
            }
        }
        canvases
    }

    /// Returns every indexed `ArtifactKey::lookup_key` whose transitive closure touches `changed_rels`.
    pub fn affected_artifact_keys_for_files(&self, changed_rels: &[String]) -> BTreeSet<String> {
        let normalized: BTreeSet<String> = changed_rels.iter().map(|p| normalize_path(p)).collect();
        self.affected_artifact_keys_normalized(&normalized)
    }

    fn affected_artifact_keys_normalized(&self, normalized: &BTreeSet<String>) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for (key, deps) in &self.artifact_deps {
            if deps.iter().any(|d| normalized.contains(d)) {
                out.insert(key.clone());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_check_enforces_workspace_boundary() {
        let mut ws = BTreeMap::new();
        ws.insert("stage.pc".to_string(), "target html".to_string());
        ws.insert("bg.pc".to_string(), "target dotwork/brushwork".to_string());

        assert!(!is_path_read_only_for_workspace("bg.pc", &ws, None));
        assert!(is_path_read_only_for_workspace("../shared/theme.pc", &ws, None));
        assert!(is_path_read_only_for_workspace("missing.pc", &ws, None));
        assert!(is_path_read_only_for_workspace(
            "/etc/passwd",
            &ws,
            Some(Path::new("/tmp/workspace"))
        ));
    }
}
