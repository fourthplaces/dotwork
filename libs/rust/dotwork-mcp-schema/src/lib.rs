//! Pure, zero-I/O canonical MCP contract shared by `dotwork-cli` (synchronous stdio)
//! and `dotwork-server` (async HTTP/WS).
//!
//! Single source of truth for:
//! - The 13 flat, permission-aligned `--profile coding` tools (default)
//! - Explicit MCP annotations (`readOnlyHint`, `destructiveHint`, `idempotentHint`, `openWorldHint`)
//! - Pure capability classification (`ToolCapability`) for single-allowlist policy enforcement
//! - Canonical wire-surface lockfile rendering (`--dump-schema`) & SHA-256 digest
//! - Content-hashed [`VerificationReceipt`] & 2-strike [`StallBreaker`]

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

/// Active MCP wire profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolProfile {
    /// Focused 13-tool coding-agent surface (~3.1k tokens, zero redundant edit paths).
    #[default]
    Coding,
    /// Full Studio/media/canvas/session suite (opt-in via `--profile studio`).
    Studio,
}

impl ToolProfile {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "coding" | "code" => Some(Self::Coding),
            "studio" | "full" | "all" => Some(Self::Studio),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Coding => "coding",
            Self::Studio => "studio",
        }
    }
}

/// Pure permission tier assigned to each MCP tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolCapability {
    Read,
    Comment,
    EditUi,
    EditCode,
    Admin,
}

/// The exact 13 flat, permission-aligned default coding tools.
pub const CODING_TOOL_NAMES: &[&str] = &[
    "dotwork_context",
    "dotwork_inspect",
    "dotwork_verify",
    "dotwork_apply_slices",
    "dotwork_project_html",
    "dotwork_shotgun",
    "dotwork_refactor",
    "dotwork_take",
    "dotwork_kit",
    "dotwork_scaffold_engine",
    "dotwork_import_html",
    "dotwork_point",
    "dotwork_reply",
];

/// Returns `true` when `name` is one of the 13 canonical coding-profile tools.
pub fn is_coding_tool(name: &str) -> bool {
    CODING_TOOL_NAMES.contains(&name)
}

/// Single-source capability classification for canonical coding tools.
pub fn coding_tool_capability(name: &str) -> Option<ToolCapability> {
    match name {
        "dotwork_context" | "dotwork_inspect" | "dotwork_verify" | "dotwork_project_html" => {
            Some(ToolCapability::Read)
        }
        "dotwork_point" | "dotwork_reply" => Some(ToolCapability::Comment),
        "dotwork_apply_slices"
        | "dotwork_shotgun"
        | "dotwork_refactor"
        | "dotwork_take"
        | "dotwork_kit"
        | "dotwork_import_html" => Some(ToolCapability::EditUi),
        "dotwork_scaffold_engine" => Some(ToolCapability::EditCode),
        _ => None,
    }
}

fn annotations(read_only: bool, destructive: bool, idempotent: bool, open_world: bool) -> Value {
    json!({
        "readOnlyHint": read_only,
        "destructiveHint": destructive,
        "idempotentHint": idempotent,
        "openWorldHint": open_world
    })
}

/// Canonical 13 flat-schema tool definitions for `--profile coding`.
pub fn coding_tools_list() -> Vec<Value> {
    vec![
        json!({
            "name": "dotwork_context",
            "description": "Compact project brief: role-grouped tokens, reusable styles/contracts, Zoom-0 component map, target-filtered custom engine schemas, and live selection/pins/doodles/runtime errors.",
            "annotations": annotations(true, false, true, false),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "dir": { "type": "string" },
                    "target": { "type": "string" },
                    "includeMap": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "dotwork_inspect",
            "description": "Progressive AST outline (`focus` collapses siblings), Tier-2 `PropertyStack` provenance (`nodeId`), bounded source slice (`includeSource`), and live diagnostics.",
            "annotations": annotations(true, false, true, false),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "path": { "type": "string" },
                    "focus": { "type": "string" },
                    "nodeId": { "type": "string" },
                    "includeSource": { "type": "boolean" },
                    "startLine": { "type": "integer" },
                    "endLine": { "type": "integer" }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "dotwork_verify",
            "description": "Read-only compile, multi-target parity, script check, 83-rule lint, candidate visual/sentinel audit, and optional `autoFix`/`computeHeal` patches (never returns stale pre-edit pixels). Emits `verificationReceipt`.",
            "annotations": annotations(true, false, true, false),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "path": { "type": "string" },
                    "source": { "type": "string" },
                    "files": { "type": "object" },
                    "preset": { "type": "string", "enum": ["off", "relaxed", "recommended", "strict"] },
                    "autoFix": { "type": "boolean" },
                    "visual": { "type": "boolean" },
                    "computeHeal": { "type": "boolean" },
                    "variants": { "type": "array", "items": { "type": "string" } },
                    "times": { "type": "array", "items": { "type": "number" } }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "dotwork_apply_slices",
            "description": "Zero-LLM atomic committer for 1..N UI slices (`format: \"pc\"` universal or `\"html\"` Tailwind lens) with `baseRev` 3-way merge, `EnsureImport` wiring, and optional `takeId` draft staging.",
            "annotations": annotations(false, false, true, false),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "file": { "type": "string" },
                    "target": { "type": "string" },
                    "tokensFile": { "type": "string" },
                    "themeTokens": { "type": "object" },
                    "slices": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string" },
                                "file": { "type": "string" },
                                "target": { "type": "string" },
                                "format": { "type": "string", "enum": ["pc", "html"] },
                                "source": { "type": "string" },
                                "frame": { "type": "array", "items": { "type": "number" } }
                            },
                            "required": ["name", "source"]
                        }
                    },
                    "takeId": { "type": "string" },
                    "baseRev": { "type": "integer" },
                    "strict": { "type": "boolean" },
                    "includeSnapshot": { "type": "boolean" }
                },
                "required": ["slices"]
            }
        }),
        json!({
            "name": "dotwork_project_html",
            "description": "Project a `.pc` component into constrained HTML+Tailwind with `data-pc-id` anchors and 3-way `base-hash` header (zero attrition of `@frame`, mixins, contracts, scripts, mounts).",
            "annotations": annotations(true, false, true, false),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "path": { "type": "string" },
                    "component": { "type": "string" },
                    "tokensFile": { "type": "string" }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "dotwork_shotgun",
            "description": "Dual-tier pipelined NDJSON parallel UI synthesis streaming fast-tier workers live with 30fps ghost artboards, zero-overlap frames, and mixed-media sibling mounts.",
            "annotations": annotations(false, false, true, false),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "prompt": { "type": "string" },
                    "target": { "type": "string" },
                    "file": { "type": "string" },
                    "tokensFile": { "type": "string" },
                    "maxWorkers": { "type": "integer" },
                    "planOnly": { "type": "boolean" }
                },
                "required": ["sessionId", "prompt"]
            }
        }),
        json!({
            "name": "dotwork_refactor",
            "description": "Atomic cross-file Paperclip graph refactor across `.pc` files and Room anchors (offline or live), returning impacted `.tsx`/`.swift`/`.kt` host call sites.",
            "annotations": annotations(false, true, false, false),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "dir": { "type": "string" },
                    "op": {
                        "type": "string",
                        "enum": [
                            "renameFile", "deleteFile", "renameImportAlias", "pruneUnusedImports",
                            "renameComponent", "deleteComponent", "moveComponent", "setComponentVisibility",
                            "renameProp", "deleteProp", "renameSlot", "deleteSlot",
                            "renameNamedElement", "renameVariant", "deleteVariant",
                            "renameToken", "deleteToken", "renameMixin", "deleteMixin"
                        ]
                    },
                    "file": { "type": "string" },
                    "targetFile": { "type": "string" },
                    "component": { "type": "string" },
                    "oldName": { "type": "string" },
                    "newName": { "type": "string" },
                    "dryRun": { "type": "boolean" },
                    "baseRev": { "type": "integer" },
                    "policy": { "type": "string", "enum": ["rejectOnConflict", "deferOnLease", "lastWriteWins"] }
                },
                "required": ["op", "file"]
            }
        }),
        json!({
            "name": "dotwork_take",
            "description": "Manage Merkle DAG Takes and Live Design Bar drafts (`create`, `inspect_impact`, `commit`, `discard`, `status`).",
            "annotations": annotations(false, true, false, false),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "action": { "type": "string", "enum": ["create", "inspect_impact", "commit", "discard", "status"] },
                    "refName": { "type": "string" },
                    "fromRef": { "type": "string" },
                    "message": { "type": "string" },
                    "strategy": { "type": "string", "enum": ["upstream", "detach", "fork"] },
                    "file": { "type": "string" },
                    "elementId": { "type": "string" },
                    "includeSharedTokens": { "type": "boolean" },
                    "allowWarnings": { "type": "boolean" },
                    "allowDiskOverwrite": { "type": "boolean" },
                    "expectedBeatId": { "type": "string" },
                    "expectedTreeSha256": { "type": "string" },
                    "expectedMainTreeSha256": { "type": "string" }
                },
                "required": ["sessionId", "action"]
            }
        }),
        json!({
            "name": "dotwork_kit",
            "description": "List or install strict-lint, canonical-token-bound starter UI primitives (`button`, `dialog`, `tabs`, `sheet`, etc.) for `html`, `swiftui`, `compose`, or `all`.",
            "annotations": annotations(false, false, true, false),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "add"] },
                    "sessionId": { "type": "string" },
                    "name": { "type": "string" },
                    "target": { "type": "string", "enum": ["html", "swiftui", "compose", "all"] },
                    "dir": { "type": "string" },
                    "dryRun": { "type": "boolean" }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "dotwork_scaffold_engine",
            "description": "Scaffold a custom mixed-media rendering engine (`engines/<name>/{schema.json,engine.ts,scene.pc}`) with `defineShaderEngine`, `webgl2`/`webgpu`/`2d`/`dom`/`portable-gpu`, wrapper `.pc`, and bleed.",
            "annotations": annotations(false, false, true, false),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "name": { "type": "string" },
                    "label": { "type": "string" },
                    "description": { "type": "string" },
                    "surface": { "type": "string", "enum": ["2d", "webgl2", "webgpu", "dom", "custom", "portable-gpu"] },
                    "wrapper": { "type": "boolean" },
                    "bleed": { "type": "integer" },
                    "dir": { "type": "string" }
                },
                "required": ["name"]
            }
        }),
        json!({
            "name": "dotwork_import_html",
            "description": "One-way import of raw HTML+Tailwind or CSS into canonical tokenized `.pc` with role-safe color snapping and auto-DRY mixins.",
            "annotations": annotations(false, false, true, false),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "html": { "type": "string" },
                    "component": { "type": "string" },
                    "outPath": { "type": "string" },
                    "tokensFile": { "type": "string" },
                    "strict": { "type": "boolean" }
                },
                "required": ["html"]
            }
        }),
        json!({
            "name": "dotwork_point",
            "description": "Guide human attention in Studio to `.pc` nodes/components (smart-framed camera pan, beacon pulse, or multi-stop tour) while respecting Auto-Follow.",
            "annotations": annotations(false, false, true, false),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "file": { "type": "string" },
                    "nodeId": { "type": "string" },
                    "component": { "type": "string" },
                    "label": { "type": "string" },
                    "stops": { "type": "array", "items": { "type": "object" } }
                },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "dotwork_reply",
            "description": "List unread human Room/pin threads, post a reply (never auto-resolves pins), or short-wait (`waitMs <= 18000`) for a new human message.",
            "annotations": annotations(false, false, false, false),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "action": { "type": "string", "enum": ["list", "post", "wait"] },
                    "threadId": { "type": "string" },
                    "text": { "type": "string" },
                    "sinceMessageId": { "type": "string" },
                    "waitMs": { "type": "integer" }
                },
                "required": ["sessionId"]
            }
        }),
    ]
}

fn canonicalize_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut sorted: BTreeMap<String, Value> = BTreeMap::new();
            for (k, v) in map {
                sorted.insert(k.clone(), canonicalize_json(v));
            }
            let mut out = Map::new();
            for (k, v) in sorted {
                out.insert(k, v);
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(canonicalize_json).collect()),
        other => other.clone(),
    }
}

/// Deterministic SHA-256 hex digest of a tool list's canonical JSON wire surface.
pub fn tools_surface_digest(tools: &[Value]) -> String {
    let canonical = canonicalize_json(&Value::Array(tools.to_vec()));
    let bytes = serde_json::to_vec(&canonical).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    format!("{:x}", hasher.finalize())
}

/// Render a deterministic, key-sorted JSON lockfile for an explicit profile and tool list.
pub fn render_schema_lockfile_for_tools(profile: ToolProfile, tools: &[Value]) -> String {
    let digest = tools_surface_digest(tools);
    let wire_bytes = serde_json::to_vec(tools).map(|v| v.len()).unwrap_or(0);
    let doc = canonicalize_json(&json!({
        "schemaVersion": 1,
        "profile": profile.as_str(),
        "toolCount": tools.len(),
        "wireBytes": wire_bytes,
        "estimatedTokens": (wire_bytes + 3) / 4,
        "surfaceDigest": digest,
        "tools": tools,
    }));
    format!(
        "{}\n",
        serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".to_string())
    )
}

/// Render a deterministic, key-sorted JSON lockfile for `--dump-schema` and CI verification.
pub fn render_schema_lockfile(profile: ToolProfile) -> String {
    let tools = coding_tools_list();
    render_schema_lockfile_for_tools(profile, &tools)
}

/// Content-hashed verification receipt proving exact candidate bytes were verified.
/// Any subsequent edit changes `content_sha256`, invalidating stale green claims.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationReceipt {
    pub path: String,
    pub target: String,
    pub content_sha256: String,
    pub valid: bool,
    pub error_count: usize,
    pub warning_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visual_passed: Option<bool>,
}

impl VerificationReceipt {
    pub fn for_source(
        path: impl Into<String>,
        target: impl Into<String>,
        source: &str,
        valid: bool,
        error_count: usize,
        warning_count: usize,
        visual_passed: Option<bool>,
    ) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(source.as_bytes());
        Self {
            path: path.into(),
            target: target.into(),
            content_sha256: format!("{:x}", hasher.finalize()),
            valid,
            error_count,
            warning_count,
            visual_passed,
        }
    }
}

/// Bounded 2-strike root-cause circuit breaker for repeated identical verification failures.
#[derive(Debug, Default)]
pub struct StallBreaker {
    recent: VecDeque<(String, String)>,
}

impl StallBreaker {
    const MAX_ENTRIES: usize = 24;

    /// Record a `(scope_key, diagnostic_signature)` verification failure.
    /// Returns `Some(directive)` once the exact same failure repeats twice in a row for `scope_key`.
    pub fn record_failure(&mut self, scope_key: &str, diagnostic_sig: &str) -> Option<String> {
        if diagnostic_sig.trim().is_empty() {
            return None;
        }
        let repeat_count = self
            .recent
            .iter()
            .rev()
            .take(6)
            .filter(|(k, sig)| k == scope_key && sig == diagnostic_sig)
            .count();
        self.recent
            .push_back((scope_key.to_string(), diagnostic_sig.to_string()));
        while self.recent.len() > Self::MAX_ENTRIES {
            self.recent.pop_front();
        }
        if repeat_count >= 1 {
            Some(format!(
                "Stall circuit-breaker triggered for `{scope_key}`: identical error repeated {} times. Stop retrying the same patch; inspect the full file outline (`dotwork_inspect`) or project brief (`dotwork_context`) to diagnose the root cause.",
                repeat_count + 1
            ))
        } else {
            None
        }
    }

    pub fn record_success(&mut self, scope_key: &str) {
        self.recent.retain(|(k, _)| k != scope_key);
    }

    pub fn clear_prefix(&mut self, prefix: &str) {
        self.recent.retain(|(k, _)| !k.starts_with(prefix));
    }
}

/// Convert flat `dotwork_refactor` tool arguments (`op`, `file`, `targetFile`, `component`,
/// `oldName`, `newName`, ...) into a tagged `paperclip::GraphMutationOp` JSON object.
/// Also accepts a pre-built `op` object for direct callers.
pub fn build_graph_mutation_op_json(args: &Value) -> Result<Value, String> {
    if let Some(obj) = args.get("op").filter(|v| v.is_object()) {
        return Ok(obj.clone());
    }
    let op = args
        .get("op")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "dotwork_refactor requires \"op\".".to_string())?;
    let req = |k: &str| -> Result<String, String> {
        args.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .ok_or_else(|| format!("dotwork_refactor op \"{op}\" requires \"{k}\"."))
    };
    let name_or_old = || -> Result<String, String> {
        args.get("name")
            .or_else(|| args.get("oldName"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .ok_or_else(|| format!("dotwork_refactor op \"{op}\" requires \"oldName\" (or \"name\")."))
    };
    let file = req("file")?;
    let val = match op {
        "renameFile" => json!({ "op": "renameFile", "fromFile": file, "toFile": req("targetFile")? }),
        "deleteFile" => json!({ "op": "deleteFile", "file": file }),
        "renameImportAlias" => json!({
            "op": "renameImportAlias",
            "file": file,
            "oldAlias": req("oldName")?,
            "newAlias": req("newName")?,
        }),
        "pruneUnusedImports" => json!({ "op": "pruneUnusedImports", "file": file }),
        "renameComponent" => json!({
            "op": "renameComponent",
            "file": file,
            "oldName": req("oldName")?,
            "newName": req("newName")?,
        }),
        "deleteComponent" => json!({ "op": "deleteComponent", "file": file, "name": name_or_old()? }),
        "moveComponent" => json!({
            "op": "moveComponent",
            "fromFile": file,
            "toFile": req("targetFile")?,
            "name": args.get("component").or_else(|| args.get("oldName")).and_then(Value::as_str).ok_or_else(|| "moveComponent requires \"component\" or \"oldName\".".to_string())?,
        }),
        "setComponentVisibility" => json!({
            "op": "setComponentVisibility",
            "file": file,
            "name": args.get("component").or_else(|| args.get("oldName")).and_then(Value::as_str).ok_or_else(|| "setComponentVisibility requires \"component\" or \"oldName\".".to_string())?,
            "isPublic": args.get("isPublic").and_then(Value::as_bool).unwrap_or(true),
        }),
        "renameProp" => json!({
            "op": "renameProp",
            "file": file,
            "component": req("component")?,
            "oldName": req("oldName")?,
            "newName": req("newName")?,
        }),
        "deleteProp" => json!({
            "op": "deleteProp",
            "file": file,
            "component": req("component")?,
            "name": name_or_old()?,
        }),
        "renameSlot" => json!({
            "op": "renameSlot",
            "file": file,
            "component": req("component")?,
            "oldName": req("oldName")?,
            "newName": req("newName")?,
        }),
        "deleteSlot" => json!({
            "op": "deleteSlot",
            "file": file,
            "component": req("component")?,
            "name": name_or_old()?,
        }),
        "renameNamedElement" => json!({
            "op": "renameNamedElement",
            "file": file,
            "component": req("component")?,
            "oldName": req("oldName")?,
            "newName": req("newName")?,
        }),
        "renameVariant" => json!({
            "op": "renameVariant",
            "file": file,
            "component": req("component")?,
            "oldName": req("oldName")?,
            "newName": req("newName")?,
        }),
        "deleteVariant" => json!({
            "op": "deleteVariant",
            "file": file,
            "component": req("component")?,
            "name": name_or_old()?,
        }),
        "renameToken" => json!({
            "op": "renameToken",
            "file": file,
            "oldName": req("oldName")?,
            "newName": req("newName")?,
        }),
        "deleteToken" => json!({ "op": "deleteToken", "file": file, "name": name_or_old()? }),
        "renameMixin" => json!({
            "op": "renameMixin",
            "file": file,
            "oldName": req("oldName")?,
            "newName": req("newName")?,
        }),
        "deleteMixin" => json!({ "op": "deleteMixin", "file": file, "name": name_or_old()? }),
        other => return Err(format!("Unsupported dotwork_refactor op \"{other}\".")),
    };
    Ok(val)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coding_profile_has_exact_13_flat_annotated_tools_under_token_budget() {
        let tools = coding_tools_list();
        assert_eq!(tools.len(), 13);
        assert_eq!(CODING_TOOL_NAMES.len(), 13);

        let wire = serde_json::to_string(&tools).unwrap();
        assert!(
            wire.len() < 10_000,
            "13-tool coding surface exceeded 10KB (~2.5k token) budget ({} bytes)",
            wire.len()
        );
        assert!(
            !wire.contains("\"oneOf\""),
            "coding tools must remain flat without polymorphic oneOf union traps"
        );

        for (tool, expected_name) in tools.iter().zip(CODING_TOOL_NAMES.iter()) {
            let name = tool["name"].as_str().unwrap();
            assert_eq!(name, *expected_name);
            assert!(name.len() <= 64, "tool name exceeds 64-char API limit: {name}");
            assert!(
                coding_tool_capability(name).is_some(),
                "missing capability mapping for {name}"
            );
            assert!(
                tool["annotations"]["readOnlyHint"].is_boolean()
                    && tool["annotations"]["destructiveHint"].is_boolean()
                    && tool["annotations"]["idempotentHint"].is_boolean(),
                "missing MCP annotations on {name}"
            );
        }
    }

    #[test]
    fn lockfile_and_digest_are_deterministic() {
        let a = render_schema_lockfile(ToolProfile::Coding);
        let b = render_schema_lockfile(ToolProfile::Coding);
        assert_eq!(a, b);
        assert_eq!(
            tools_surface_digest(&coding_tools_list()),
            tools_surface_digest(&coding_tools_list())
        );
    }

    #[test]
    fn stall_breaker_triggers_on_second_identical_failure_and_clears_on_success() {
        let mut sb = StallBreaker::default();
        assert!(sb.record_failure("app.pc", "pc.unknown_token:foo").is_none());
        let alert = sb.record_failure("app.pc", "pc.unknown_token:foo");
        assert!(alert.is_some());
        sb.record_success("app.pc");
        assert!(sb.record_failure("app.pc", "pc.unknown_token:foo").is_none());
    }

    #[test]
    fn committed_coding_schema_lockfile_matches_live_schema_byte_for_byte() {
        let committed = include_str!("../../../../docs/mcp-coding-schema.lock.json");
        let generated = render_schema_lockfile(ToolProfile::Coding);
        assert_eq!(
            committed, generated,
            "docs/mcp-coding-schema.lock.json drifted from dotwork-mcp-schema; regenerate via `dotwork mcp --dump-schema > docs/mcp-coding-schema.lock.json`"
        );
    }
}
