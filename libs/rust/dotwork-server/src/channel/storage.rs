use std::collections::{HashMap, VecDeque};
use std::io::Cursor as IoCursor;

use parking_lot::RwLock;
use sha2::{Digest, Sha256};

use super::types::{
    sanitize_display_name, MAX_AVATAR_ENTRIES, MAX_AVATAR_INPUT_DIM, MAX_AVATAR_OUTPUT_DIM,
    MAX_AVATAR_UPLOAD_BYTES, MAX_BLOB_BYTES, MAX_BLOB_ENTRIES,
};

/// Safe content-addressed raster avatar store (PNG/JPEG/WebP only; SVG & bombs rejected; bounded LRU cap).
#[derive(Debug, Default)]
pub struct AvatarStore {
    blobs: RwLock<HashMap<String, Vec<u8>>>,
    order: RwLock<VecDeque<String>>,
}

impl AvatarStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Validate raw uploaded raster bytes, resize to ≤128×128, re-encode to clean PNG,
    /// store by SHA-256 hash, and return `avatarHash` (`sha256:<hex>`).
    pub fn ingest_raster(&self, raw: &[u8]) -> Result<String, String> {
        if raw.is_empty() {
            return Err("Avatar upload is empty.".to_string());
        }
        if raw.len() > MAX_AVATAR_UPLOAD_BYTES {
            return Err(format!(
                "Avatar upload exceeds {} byte limit.",
                MAX_AVATAR_UPLOAD_BYTES
            ));
        }
        // Reject SVG/XML/HTML payloads explicitly before sniffing.
        let prefix = raw
            .iter()
            .copied()
            .skip_while(|b| b.is_ascii_whitespace())
            .take(16)
            .collect::<Vec<_>>();
        if prefix.starts_with(b"<") {
            return Err("SVG and markup avatars are not permitted; upload PNG, JPEG, or WebP.".to_string());
        }
        let format = image::guess_format(raw)
            .map_err(|_| "Unsupported avatar image format; upload PNG, JPEG, or WebP.".to_string())?;
        if !matches!(
            format,
            image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP
        ) {
            return Err("Only PNG, JPEG, and WebP avatars are permitted.".to_string());
        }
        let reader = image::ImageReader::with_format(IoCursor::new(raw), format);
        let (w, h) = reader
            .into_dimensions()
            .map_err(|e| format!("Failed to read avatar dimensions: {e}"))?;
        if w == 0 || h == 0 || w > MAX_AVATAR_INPUT_DIM || h > MAX_AVATAR_INPUT_DIM {
            return Err(format!(
                "Avatar dimensions {w}x{h} exceed maximum allowed {}x{}.",
                MAX_AVATAR_INPUT_DIM, MAX_AVATAR_INPUT_DIM
            ));
        }
        let decoded = image::load_from_memory_with_format(raw, format)
            .map_err(|e| format!("Failed to decode raster avatar: {e}"))?;
        let resized = if w > MAX_AVATAR_OUTPUT_DIM || h > MAX_AVATAR_OUTPUT_DIM {
            decoded.thumbnail(MAX_AVATAR_OUTPUT_DIM, MAX_AVATAR_OUTPUT_DIM)
        } else {
            decoded
        };
        let mut encoded = Vec::new();
        resized
            .write_to(&mut IoCursor::new(&mut encoded), image::ImageFormat::Png)
            .map_err(|e| format!("Failed to encode PNG avatar: {e}"))?;

        let digest = Sha256::digest(&encoded);
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        let hash = format!("sha256:{hex}");
        let mut blobs = self.blobs.write();
        let mut order = self.order.write();
        if !blobs.contains_key(&hash) {
            while blobs.len() >= MAX_AVATAR_ENTRIES {
                if let Some(evict) = order.pop_front() {
                    blobs.remove(&evict);
                } else {
                    break;
                }
            }
            blobs.insert(hash.clone(), encoded);
            order.push_back(hash.clone());
        }
        Ok(hash)
    }

    pub fn len(&self) -> usize {
        self.blobs.read().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, avatar_hash: &str) -> Option<Vec<u8>> {
        self.blobs
            .read()
            .get(avatar_hash)
            .cloned()
    }

    pub fn contains(&self, avatar_hash: &str) -> bool {
        self.blobs
            .read()
            .contains_key(avatar_hash)
    }
}

/// Safe content-addressed binary/image/PDF/audio blob store for Room attachments (`BlobRef`).
/// Scoped strictly per `(workspace_id, sha256)` to prevent cross-workspace leakage, persisted
/// under `<dotproj>/blobs/<sha256>` when a workspace directory exists, and explicitly rejecting
/// SVG/HTML/JS active-content uploads to prevent stored XSS on localhost.
#[derive(Debug, Default)]
pub struct BlobStore {
    blobs: RwLock<HashMap<(String, String), (String, Vec<u8>)>>,
    order: RwLock<VecDeque<(String, String)>>,
}

impl BlobStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn put(
        &self,
        raw: &[u8],
        name: &str,
        declared_media_type: Option<&str>,
    ) -> Result<crate::room::BlobRef, String> {
        self.put_in_dir("_default", raw, name, declared_media_type, None)
    }

    /// Store a safe content-addressed blob scoped to `workspace_id` in RAM and optionally persist
    /// under `<dotproj_dir>/blobs/<sha256>`.
    pub fn put_in_dir(
        &self,
        workspace_id: &str,
        raw: &[u8],
        name: &str,
        declared_media_type: Option<&str>,
        persist_dir: Option<&std::path::Path>,
    ) -> Result<crate::room::BlobRef, String> {
        if raw.is_empty() {
            return Err("Attachment blob is empty.".to_string());
        }
        if raw.len() > MAX_BLOB_BYTES {
            return Err(format!(
                "Attachment blob exceeds {} byte limit.",
                MAX_BLOB_BYTES
            ));
        }
        let media_type = Self::validate_safe_media_type(raw, declared_media_type)?;
        let clean_name = sanitize_display_name(name, "attachment");
        let digest = Sha256::digest(raw);
        let sha256: String = digest.iter().map(|b| format!("{b:02x}")).collect();

        if let Some(dir) = persist_dir.filter(|p| p.is_dir()) {
            let blobs_dir = dir.join("blobs");
            let data_path = blobs_dir.join(&sha256);
            let mime_path = blobs_dir.join(format!("{sha256}.mime"));
            let mut to_write = Vec::new();
            if !data_path.exists() {
                to_write.push((data_path, raw.to_vec()));
            }
            if !mime_path.exists() {
                to_write.push((mime_path, media_type.as_bytes().to_vec()));
            }
            if !to_write.is_empty() {
                // P1-7: Persist channel blobs under host-global leaf locks and propagate errors!
                crate::mutation::write_artifact_files_locked(&to_write)?;
            }
        }

        let key = (workspace_id.to_string(), sha256.clone());
        let mut map = self.blobs.write();
        let mut order = self.order.write();
        if !map.contains_key(&key) {
            while map.len() >= MAX_BLOB_ENTRIES {
                if let Some(evict) = order.pop_front() {
                    map.remove(&evict);
                } else {
                    break;
                }
            }
            map.insert(key.clone(), (media_type.clone(), raw.to_vec()));
            order.push_back(key);
        }
        Ok(crate::room::BlobRef {
            sha256,
            media_type,
            name: clean_name,
            size: raw.len() as u64,
        })
    }

    fn is_valid_sha256_hex(s: &str) -> bool {
        s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }

    pub fn get(&self, sha256: &str) -> Option<(String, Vec<u8>)> {
        self.get_with_dir("_default", sha256, None)
    }

    /// Retrieve a blob scoped to `workspace_id` from RAM, falling back to
    /// `<dotproj_dir>/blobs/<sha256>` on disk (with SHA-256 verification).
    pub fn get_with_dir(
        &self,
        workspace_id: &str,
        sha256: &str,
        persist_dir: Option<&std::path::Path>,
    ) -> Option<(String, Vec<u8>)> {
        let key = (workspace_id.to_string(), sha256.to_string());
        if let Some(found) = self
            .blobs
            .read()
            .get(&key)
            .cloned()
        {
            return Some(found);
        }
        if !Self::is_valid_sha256_hex(sha256) {
            return None;
        }
        let dir = persist_dir.filter(|p| p.is_dir())?;
        let data_path = dir.join("blobs").join(sha256);
        let raw = std::fs::read(&data_path).ok()?;
        if raw.is_empty() || raw.len() > MAX_BLOB_BYTES {
            return None;
        }
        let digest = Sha256::digest(&raw);
        let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        if actual != sha256 {
            return None;
        }
        let mime_path = dir.join("blobs").join(format!("{sha256}.mime"));
        let declared = std::fs::read_to_string(&mime_path).ok();
        let media_type = Self::validate_safe_media_type(&raw, declared.as_deref()).ok()?;

        let mut map = self.blobs.write();
        let mut order = self.order.write();
        if !map.contains_key(&key) {
            while map.len() >= MAX_BLOB_ENTRIES {
                if let Some(evict) = order.pop_front() {
                    map.remove(&evict);
                } else {
                    break;
                }
            }
            map.insert(key.clone(), (media_type.clone(), raw.clone()));
            order.push_back(key);
        }
        Some((media_type, raw))
    }

    fn validate_safe_media_type(raw: &[u8], declared: Option<&str>) -> Result<String, String> {
        let trimmed_prefix: Vec<u8> = raw
            .iter()
            .copied()
            .skip_while(|b| b.is_ascii_whitespace())
            .take(32)
            .collect();
        let lower_prefix = String::from_utf8_lossy(&trimmed_prefix).to_ascii_lowercase();
        if lower_prefix.starts_with("<svg")
            || lower_prefix.starts_with("<?xml")
            || lower_prefix.starts_with("<!doctype html")
            || lower_prefix.starts_with("<html")
            || lower_prefix.starts_with("<script")
        {
            return Err(
                "Active markup/SVG/HTML attachments are not permitted; upload PNG/JPEG/WebP/PDF/JSON/text."
                    .to_string(),
            );
        }
        if let Some(decl) = declared.map(|s| s.trim().to_ascii_lowercase()) {
            if decl.contains("svg") || decl.contains("html") || decl.contains("javascript") {
                return Err(format!(
                    "Disallowed active content MIME type \"{decl}\"."
                ));
            }
        }
        if let Ok(fmt) = image::guess_format(raw) {
            return match fmt {
                image::ImageFormat::Png => Ok("image/png".to_string()),
                image::ImageFormat::Jpeg => Ok("image/jpeg".to_string()),
                image::ImageFormat::WebP => Ok("image/webp".to_string()),
                image::ImageFormat::Gif => Ok("image/gif".to_string()),
                _ => Err("Unsupported image attachment format.".to_string()),
            };
        }
        if raw.starts_with(b"%PDF-") {
            return Ok("application/pdf".to_string());
        }
        let mt = declared
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("application/octet-stream")
            .to_ascii_lowercase();
        if matches!(
            mt.as_str(),
            "text/plain"
                | "text/markdown"
                | "application/json"
                | "audio/mpeg"
                | "audio/wav"
                | "audio/ogg"
                | "audio/webm"
                | "video/mp4"
                | "video/webm"
                | "application/octet-stream"
        ) {
            Ok(mt)
        } else {
            Ok("application/octet-stream".to_string())
        }
    }
}
