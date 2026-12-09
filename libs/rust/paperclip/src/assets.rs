//! Pluggable asset resolution & embedding for Paperclip targets (local fonts, images, CSS `url(...)`,
//! and `asset(...)` references).
//!
//! Separating asset discovery from delivery lets each consumer choose the right transport:
//! - Standalone HTML (`pc_preview`, `.dotwork` export): inline as `data:<mime>;base64,...` (`embed_max_bytes = -1`).
//! - Dotwork Studio live sessions (`dotwork-server`): serve once over HTTP (`/api/dotwork/sessions/:id/assets/...`)
//!   with zero base64 bloat on WebSocket diffs.
//! - React / Vite builds (`pc-react`): emit copied/hashed files to `asset_out_dir` or inline below a byte threshold.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::AssetPolicy;
use crate::semantic::{normalize_path, resolve_relative_path};

/// Result of resolving a local asset reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedAsset {
    /// Final href / URL / `data:` URI to emit in CSS or HTML.
    pub href: String,
    /// Original normalized source path (when local).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    /// Detected MIME type (e.g. `"font/woff2"`, `"image/png"`).
    pub mime: String,
    /// Optional output file `(relative_or_abs_path, bytes)` when the asset should be written to disk.
    #[serde(skip)]
    pub emitted: Option<(String, Vec<u8>)>,
}

/// Pluggable resolver turning authored asset paths (`./fonts/Manrope.woff2`, `assets/logo.png`)
/// into target-appropriate URLs or `data:` URIs.
pub trait AssetResolver {
    fn resolve_asset(&self, from_file: &str, raw_ref: &str) -> Option<ResolvedAsset>;
}

/// Leaves all asset references untouched.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopAssetResolver;

impl AssetResolver for NoopAssetResolver {
    fn resolve_asset(&self, _from_file: &str, _raw_ref: &str) -> Option<ResolvedAsset> {
        None
    }
}

/// True if `raw` is already an external/data URL that should not be resolved on local disk.
pub fn is_external_or_data_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("//")
        || trimmed.starts_with("data:")
        || trimmed.starts_with("blob:")
        || trimmed.starts_with('#')
}

/// Infer MIME type from file extension.
pub fn mime_for_path(path: &str) -> &'static str {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("eot") => "application/vnd.ms-fontobject",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("css") => "text/css",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

/// CSS `@font-face` `format("...")` hint for a font filename/extension.
pub fn css_font_format(path: &str) -> Option<&'static str> {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some("woff2") => Some("woff2"),
        Some("woff") => Some("woff"),
        Some("ttf") => Some("truetype"),
        Some("otf") => Some("opentype"),
        _ => None,
    }
}

/// Encode bytes to standard RFC 4648 base64 (zero external dependencies).
pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Deterministic 64-bit FNV-1a short hex hash (8 chars) for content-hashed asset filenames.
pub fn short_asset_hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:08x}", (h & 0xffff_ffff) as u32)
}

fn should_embed(policy: &AssetPolicy, byte_len: usize) -> bool {
    match policy.embed_max_bytes {
        Some(max) if max < 0 => true,
        Some(0) | None => false,
        Some(max) => (byte_len as u64) <= (max as u64),
    }
}

fn build_emitted_asset(
    policy: &AssetPolicy,
    logical_rel: &str,
    source_path: &str,
    bytes: Vec<u8>,
) -> ResolvedAsset {
    let mime = mime_for_path(source_path).to_string();
    if should_embed(policy, bytes.len()) {
        let href = format!("data:{mime};base64,{}", encode_base64(&bytes));
        return ResolvedAsset {
            href,
            source_path: Some(source_path.to_string()),
            mime,
            emitted: None,
        };
    }

    let clean_rel = logical_rel.trim_start_matches("./").trim_start_matches('/');
    let file_rel = if policy.hash_names {
        let p = Path::new(clean_rel);
        let hash = short_asset_hash(&bytes);
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("asset");
        let ext = p.extension().and_then(|s| s.to_str());
        let hashed_name = match ext {
            Some(e) => format!("{stem}-{hash}.{e}"),
            None => format!("{stem}-{hash}"),
        };
        match p.parent().filter(|par| !par.as_os_str().is_empty()) {
            Some(par) => format!("{}/{}", par.display(), hashed_name),
            None => hashed_name,
        }
    } else {
        clean_rel.to_string()
    };

    let out_path = match policy.out_dir.as_deref() {
        Some(dir) if !dir.is_empty() => format!("{}/{}", dir.trim_end_matches('/'), file_rel),
        _ => file_rel.clone(),
    };
    let href = match policy.prefix.as_deref() {
        Some(prefix) => format!(
            "{}/{}",
            prefix.trim_end_matches('/'),
            file_rel.trim_start_matches('/')
        ),
        None => file_rel,
    };

    ResolvedAsset {
        href,
        source_path: Some(source_path.to_string()),
        mime,
        emitted: Some((out_path, bytes)),
    }
}

/// Filesystem-backed asset resolver for CLI builds, `pc-react`, and standalone `pc_preview`.
#[derive(Debug, Clone)]
pub struct FsAssetResolver {
    pub root_dir: PathBuf,
    pub policy: AssetPolicy,
}

impl FsAssetResolver {
    pub fn new(root_dir: impl Into<PathBuf>, policy: AssetPolicy) -> Self {
        Self {
            root_dir: root_dir.into(),
            policy,
        }
    }

    /// Always inline local assets as `data:` URIs (ideal for standalone single-file HTML previews).
    pub fn inline_all(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            root_dir: root_dir.into(),
            policy: AssetPolicy {
                embed_max_bytes: Some(-1),
                ..AssetPolicy::default()
            },
        }
    }

    fn locate(&self, from_file: &str, raw_ref: &str) -> Option<PathBuf> {
        let trimmed = raw_ref.trim();
        if trimmed.is_empty() || is_external_or_data_url(trimmed) {
            return None;
        }
        let raw_path = Path::new(trimmed);
        if raw_path.is_absolute() {
            return raw_path.is_file().then(|| raw_path.to_path_buf());
        }
        // 1. Relative to the referencing `.pc` file's parent directory
        if !from_file.is_empty() {
            let from_p = Path::new(from_file);
            let base = if from_p.is_absolute() {
                from_p.parent().map(Path::to_path_buf)
            } else {
                self.root_dir.join(from_p).parent().map(Path::to_path_buf)
            };
            if let Some(dir) = base {
                let candidate = dir.join(trimmed);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        // 2. Relative to project/config root
        let root_candidate = self.root_dir.join(trimmed);
        if root_candidate.is_file() {
            return Some(root_candidate);
        }
        // 3. Relative to `assets/` inside root
        let assets_candidate = self.root_dir.join("assets").join(trimmed);
        if assets_candidate.is_file() {
            return Some(assets_candidate);
        }
        None
    }
}

impl AssetResolver for FsAssetResolver {
    fn resolve_asset(&self, from_file: &str, raw_ref: &str) -> Option<ResolvedAsset> {
        let abs = self.locate(from_file, raw_ref)?;
        let bytes = fs::read(&abs).ok()?;
        let logical_rel = abs
            .strip_prefix(&self.root_dir)
            .ok()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| sanitize_fallback_asset_rel(raw_ref));
        let source_str = abs.to_string_lossy().into_owned();
        Some(build_emitted_asset(&self.policy, &logical_rel, &source_str, bytes))
    }
}

/// Strip leading `./` and `../` segments from a fallback relative asset reference so assets
/// living inside external packages never escape `out_dir` when emitted.
fn sanitize_fallback_asset_rel(raw_ref: &str) -> String {
    let norm = raw_ref.trim().replace('\\', "/");
    let parts: Vec<&str> = norm
        .split('/')
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .collect();
    if parts.is_empty() {
        "asset".to_string()
    } else {
        parts.join("/")
    }
}

/// In-memory asset resolver (for `.dotproj` archives and deterministic unit tests).
#[derive(Debug, Clone)]
pub struct MemoryAssetResolver {
    pub files: BTreeMap<String, Vec<u8>>,
    pub policy: AssetPolicy,
}

impl MemoryAssetResolver {
    pub fn inline_all(files: BTreeMap<String, Vec<u8>>) -> Self {
        Self {
            files,
            policy: AssetPolicy {
                embed_max_bytes: Some(-1),
                ..AssetPolicy::default()
            },
        }
    }
}

impl AssetResolver for MemoryAssetResolver {
    fn resolve_asset(&self, from_file: &str, raw_ref: &str) -> Option<ResolvedAsset> {
        let trimmed = raw_ref.trim();
        if trimmed.is_empty() || is_external_or_data_url(trimmed) {
            return None;
        }
        let candidates = [
            normalize_path(&resolve_relative_path(from_file, trimmed)),
            normalize_path(trimmed),
            normalize_path(&format!("assets/{}", trimmed.trim_start_matches("./"))),
        ];
        for key in candidates {
            let clean = key.trim_start_matches('/');
            if let Some(bytes) = self.files.get(clean).or_else(|| self.files.get(&key)) {
                return Some(build_emitted_asset(&self.policy, clean, clean, bytes.clone()));
            }
        }
        None
    }
}

/// HTTP-backed asset resolver for Dotwork Studio live sessions:
/// maps local assets to stable URLs (`<base_url>/<encoded_key>`) so fonts and images load once
/// over HTTP instead of being pushed as base64 on every live WebSocket edit.
#[derive(Debug, Clone)]
pub struct HttpUrlAssetResolver {
    /// Base URL prefix (e.g. `"http://127.0.0.1:8651/api/dotwork/sessions/sess-1/assets"`).
    pub base_url: String,
    /// Optional content-addressed blob base URL (e.g. `".../sessions/sess-1/history/blob"`).
    /// When a resolved key has an entry in `blob_hashes`, emits `{blob_base_url}/{sha256}?name={key}`
    /// for immutable browser caching, zero deleted-asset 404s, and exact diffing on overwrites.
    pub blob_base_url: Option<String>,
    /// Known relative asset keys available from the session (`.dotproj` `assets/` or disk root).
    pub root_dir: Option<PathBuf>,
    pub known_keys: BTreeMap<String, ()>,
    /// Optional normalized asset key -> content SHA-256 map from the active `TreeView`.
    pub blob_hashes: BTreeMap<String, String>,
}

impl HttpUrlAssetResolver {
    pub fn new(base_url: impl Into<String>, root_dir: Option<PathBuf>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            blob_base_url: None,
            root_dir,
            known_keys: BTreeMap::new(),
            blob_hashes: BTreeMap::new(),
        }
    }

    pub fn with_keys<I, S>(mut self, keys: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for k in keys {
            let norm = normalize_path(&k.into());
            self.known_keys.insert(norm.trim_start_matches('/').to_string(), ());
        }
        self
    }

    /// Attach immutable content-addressed blob hashes from a `TreeView` so every resolved asset
    /// URL is pinned to its exact historical/live SHA-256 (`{blob_base_url}/{sha256}?name={key}`).
    pub fn with_blob_hashes<I, K, V>(mut self, blob_base_url: impl Into<String>, entries: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.blob_base_url = Some(blob_base_url.into().trim_end_matches('/').to_string());
        for (k, sha) in entries {
            let norm = normalize_path(&k.into());
            let clean = norm.trim_start_matches('/').to_string();
            let sha_s = sha.into();
            if !clean.is_empty() && !sha_s.is_empty() {
                self.known_keys.insert(clean.clone(), ());
                self.blob_hashes.insert(clean, sha_s);
            }
        }
        self
    }

    fn resolve_key(&self, from_file: &str, raw_ref: &str) -> Option<String> {
        let trimmed = raw_ref.trim();
        if trimmed.is_empty() || is_external_or_data_url(trimmed) {
            return None;
        }
        let candidates = [
            normalize_path(&resolve_relative_path(from_file, trimmed)),
            normalize_path(trimmed),
            normalize_path(&format!("assets/{}", trimmed.trim_start_matches("./"))),
        ];
        for cand in &candidates {
            let clean = cand.trim_start_matches('/');
            if self.known_keys.contains_key(clean) {
                return Some(clean.to_string());
            }
            if let Some(stripped) = clean.strip_prefix("assets/") {
                if self.known_keys.contains_key(stripped) {
                    return Some(stripped.to_string());
                }
            }
        }
        if let Some(ref root) = self.root_dir {
            let fs_res = FsAssetResolver::new(root.clone(), AssetPolicy::default());
            if let Some(abs) = fs_res.locate(from_file, trimmed) {
                if let Ok(rel) = abs.strip_prefix(root) {
                    return Some(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        None
    }
}

impl AssetResolver for HttpUrlAssetResolver {
    fn resolve_asset(&self, from_file: &str, raw_ref: &str) -> Option<ResolvedAsset> {
        let key = self.resolve_key(from_file, raw_ref)?;
        let clean = key.trim_start_matches('/');
        let mime = mime_for_path(clean).to_string();
        let href = if let (Some(ref blob_base), Some(sha)) = (
            &self.blob_base_url,
            self.blob_hashes
                .get(clean)
                .or_else(|| clean.strip_prefix("assets/").and_then(|s| self.blob_hashes.get(s))),
        ) {
            format!("{blob_base}/{sha}?name={clean}")
        } else {
            format!("{}/{clean}", self.base_url)
        };
        Some(ResolvedAsset {
            href,
            source_path: Some(key),
            mime,
            emitted: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_resolver_inlines_font_as_base64_data_uri() {
        let mut files = BTreeMap::new();
        files.insert("fonts/Manrope.woff2".to_string(), b"wOF2test".to_vec());
        let resolver = MemoryAssetResolver::inline_all(files);
        let res = resolver
            .resolve_asset("pc/tokens.pc", "../fonts/Manrope.woff2")
            .expect("resolved font");
        assert_eq!(res.mime, "font/woff2");
        assert!(res.href.starts_with("data:font/woff2;base64,"));
        assert_eq!(res.href, format!("data:font/woff2;base64,{}", encode_base64(b"wOF2test")));
    }

    #[test]
    fn http_resolver_maps_assets_without_base64() {
        let resolver = HttpUrlAssetResolver::new(
            "http://127.0.0.1:8651/api/dotwork/sessions/s1/assets",
            None,
        )
        .with_keys(["fonts/Inter.woff2"]);
        let res = resolver
            .resolve_asset("tokens.pc", "./fonts/Inter.woff2")
            .expect("resolved http font");
        assert_eq!(
            res.href,
            "http://127.0.0.1:8651/api/dotwork/sessions/s1/assets/fonts/Inter.woff2"
        );
        assert_eq!(res.mime, "font/woff2");
    }
}
