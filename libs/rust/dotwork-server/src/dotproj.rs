//! `.dotproj` — deterministic ZIP project archive for Dotwork Desktop & Studio hosts.
//!
//! Layout inside a `.dotproj` ZIP file:
//! - `project.json` — project manifest (`format: "dotwork.project"`, `version: 1`, designs list, active design)
//! - `preview.png` — optional thumbnail stored uncompressed (`Stored`) for instant Gallery previews
//! - `designs/<id>.dotwork` — embedded portable `.dotwork` artwork bundles (JSON or ZIP)
//! - `assets/<key>` — optional embedded project assets (images, cutouts, sketches)

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

pub const DOTPROJ_FORMAT: &str = "dotwork.project";
pub const DOTPROJ_VERSION: u32 = 1;
pub const DOTPROJ_EXTENSION: &str = "dotproj";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DotprojDesignEntry {
    pub id: String,
    pub name: String,
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DotprojManifest {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// Optional explicit Studio engine (`"render-module"` or `"particle"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// Optional starter render module ID (e.g. `"currents-wgsl"`, `"tide-wgsl"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_module_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_design_id: Option<String>,
    #[serde(default)]
    pub designs: Vec<DotprojDesignEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// Fast gallery summary read from `project.json` + `preview.png` without unpacking embedded `.dotwork`s.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotprojSummary {
    pub manifest: DotprojManifest,
    #[serde(skip_serializing)]
    pub preview_png: Option<Vec<u8>>,
}

/// Full in-memory `.dotproj` archive.
#[derive(Debug, Clone)]
pub struct DotprojArchive {
    pub manifest: DotprojManifest,
    pub preview_png: Option<Vec<u8>>,
    /// Map of design id -> raw `.dotwork` bundle bytes (JSON or ZIP).
    pub design_bundles: BTreeMap<String, Vec<u8>>,
    /// Map of relative path under `assets/` -> raw asset bytes.
    pub assets: BTreeMap<String, Vec<u8>>,
}

fn fixed_time() -> DateTime {
    DateTime::from_date_and_time(1980, 1, 1, 0, 0, 0).expect("valid ZIP epoch")
}

fn sanitize_entry_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let trimmed = clean.trim_matches('-');
    if trimmed.is_empty() {
        "design".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

impl DotprojArchive {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            manifest: DotprojManifest {
                format: DOTPROJ_FORMAT.to_string(),
                version: DOTPROJ_VERSION,
                id: id.into(),
                title: title.into(),
                about: None,
                engine: None,
                render_module_id: None,
                active_design_id: None,
                designs: Vec::new(),
                created_at: None,
                updated_at: None,
            },
            preview_png: None,
            design_bundles: BTreeMap::new(),
            assets: BTreeMap::new(),
        }
    }

    pub fn add_design(
        &mut self,
        id: impl Into<String>,
        name: impl Into<String>,
        dotwork_bytes: Vec<u8>,
        skin_hash: Option<String>,
    ) {
        let id = sanitize_entry_name(&id.into());
        let file = format!("designs/{id}.dotwork");
        self.manifest.designs.retain(|d| d.id != id);
        self.manifest.designs.push(DotprojDesignEntry {
            id: id.clone(),
            name: name.into(),
            file,
            skin_hash,
            updated_at: None,
        });
        if self.manifest.active_design_id.is_none() {
            self.manifest.active_design_id = Some(id.clone());
        }
        self.design_bundles.insert(id, dotwork_bytes);
    }

    /// Encode this archive as deterministic ZIP bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let stored = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Stored)
                .last_modified_time(fixed_time())
                .unix_permissions(0o644);
            let deflated = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .last_modified_time(fixed_time())
                .unix_permissions(0o644);

            // 1. Store preview.png uncompressed first for fast Gallery reads.
            if let Some(ref png) = self.preview_png {
                zip.start_file("preview.png", stored).map_err(|e| e.to_string())?;
                zip.write_all(png).map_err(|e| e.to_string())?;
            }

            // 2. Manifest
            let manifest_json = serde_json::to_vec_pretty(&self.manifest).map_err(|e| e.to_string())?;
            zip.start_file("project.json", deflated).map_err(|e| e.to_string())?;
            zip.write_all(&manifest_json).map_err(|e| e.to_string())?;

            // 3. Embedded .dotwork bundles (deterministic sorted order)
            for (id, bytes) in &self.design_bundles {
                let entry_path = self
                    .manifest
                    .designs
                    .iter()
                    .find(|d| &d.id == id)
                    .map(|d| d.file.clone())
                    .unwrap_or_else(|| format!("designs/{id}.dotwork"));
                let opts = if bytes.starts_with(b"PK\x03\x04") { stored } else { deflated };
                zip.start_file(entry_path, opts).map_err(|e| e.to_string())?;
                zip.write_all(bytes).map_err(|e| e.to_string())?;
            }

            // 4. Embedded project assets
            for (rel, bytes) in &self.assets {
                let clean = rel.trim_start_matches('/');
                if clean.contains("..") || clean.is_empty() {
                    continue;
                }
                let path = if clean.starts_with("assets/") {
                    clean.to_string()
                } else {
                    format!("assets/{clean}")
                };
                zip.start_file(path, stored).map_err(|e| e.to_string())?;
                zip.write_all(bytes).map_err(|e| e.to_string())?;
            }

            zip.finish().map_err(|e| e.to_string())?;
        }
        Ok(cursor.into_inner())
    }

    pub fn write_file(&self, path: &Path) -> Result<(), String> {
        let bytes = self.to_bytes()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
        }
        let tmp = path.with_extension("dotproj.tmp");
        std::fs::write(&tmp, &bytes).map_err(|e| format!("write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("rename to {}: {e}", path.display()))?;
        Ok(())
    }

    pub fn read_file(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        Self::from_bytes(&bytes)
    }

    pub fn read_summary(path: &Path) -> Result<DotprojSummary, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("invalid .dotproj ZIP: {e}"))?;
        let manifest: DotprojManifest = {
            let mut file = archive
                .by_name("project.json")
                .map_err(|_| "missing project.json inside .dotproj".to_string())?;
            let mut text = String::new();
            file.read_to_string(&mut text).map_err(|e| e.to_string())?;
            serde_json::from_str(&text).map_err(|e| format!("invalid project.json: {e}"))?
        };
        if manifest.format != DOTPROJ_FORMAT {
            return Err(format!("unexpected project format \"{}\"", manifest.format));
        }
        let preview_png = archive.by_name("preview.png").ok().and_then(|mut f| {
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).ok().map(|_| buf)
        });
        Ok(DotprojSummary { manifest, preview_png })
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("invalid .dotproj ZIP: {e}"))?;
        let manifest: DotprojManifest = {
            let mut file = archive
                .by_name("project.json")
                .map_err(|_| "missing project.json inside .dotproj".to_string())?;
            let mut text = String::new();
            file.read_to_string(&mut text).map_err(|e| e.to_string())?;
            serde_json::from_str(&text).map_err(|e| format!("invalid project.json: {e}"))?
        };
        if manifest.format != DOTPROJ_FORMAT {
            return Err(format!("unexpected project format \"{}\"", manifest.format));
        }

        let preview_png = archive.by_name("preview.png").ok().and_then(|mut f| {
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).ok().map(|_| buf)
        });

        let mut design_bundles = BTreeMap::new();
        for entry in &manifest.designs {
            if entry.file.contains("..") {
                return Err(format!("invalid design path \"{}\"", entry.file));
            }
            let mut file = archive
                .by_name(&entry.file)
                .map_err(|_| format!("missing design bundle \"{}\" in .dotproj", entry.file))?;
            let mut buf = Vec::new();
            file.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            design_bundles.insert(entry.id.clone(), buf);
        }

        let mut assets = BTreeMap::new();
        for i in 0..archive.len() {
            let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
            let name = file.name().to_string();
            if let Some(rel) = name.strip_prefix("assets/") {
                if !rel.is_empty() && !rel.contains("..") && !file.is_dir() {
                    let mut buf = Vec::new();
                    file.read_to_end(&mut buf).map_err(|e| e.to_string())?;
                    assets.insert(rel.to_string(), buf);
                }
            }
        }

        Ok(Self { manifest, preview_png, design_bundles, assets })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotproj_zip_round_trips_deterministically() {
        let mut proj = DotprojArchive::new("proj-1", "Currents Exploration");
        proj.preview_png = Some(vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        proj.add_design("currents", "Currents", br#"{"format":"dotwork.bundle"}"#.to_vec(), Some("sha256:abc".into()));
        proj.assets.insert("photo.png".to_string(), vec![1, 2, 3, 4]);

        let bytes_a = proj.to_bytes().unwrap();
        let bytes_b = proj.to_bytes().unwrap();
        assert_eq!(bytes_a, bytes_b, ".dotproj ZIP encoding must be byte-deterministic");

        let restored = DotprojArchive::from_bytes(&bytes_a).unwrap();
        assert_eq!(restored.manifest.title, "Currents Exploration");
        assert_eq!(restored.manifest.designs.len(), 1);
        assert_eq!(restored.design_bundles["currents"], br#"{"format":"dotwork.bundle"}"#);
        assert_eq!(restored.assets["photo.png"], vec![1, 2, 3, 4]);
        assert!(restored.preview_png.is_some());
    }
}
