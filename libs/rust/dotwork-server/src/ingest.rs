//! Multi-media attachment ingestion, palette & video contact-sheet extraction,
//! image-to-Brushwork dot-cloud painting conversion, and Paperclip `.pc` synthesis.
//!
//! Shared identically by Dotwork Desktop drag-and-drop, HTTP session routes, and MCP tools.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;

use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, ImageFormat, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::dotproj::{
    sha256_hex, DerivedArtifact, PcEntrypoint, ProjectSourceItem, SourceRole, SourceStorage,
};
use crate::observe::now_epoch_ms;

/// Attachments up to 10 MiB embed directly into `.dotproj/sources/`; heavier media (e.g. 4K `.mov`)
/// links externally while always embedding lightweight derived contact sheets & thumbnails.
pub const EMBED_LIMIT_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct AttachmentInput {
    pub filename: String,
    pub bytes: Option<Vec<u8>>,
    pub disk_path: Option<PathBuf>,
    pub media_type: Option<String>,
    pub role: Option<SourceRole>,
    pub note: Option<String>,
}

#[derive(Debug, Clone)]
pub struct IngestedAttachment {
    pub item: ProjectSourceItem,
    /// Relative path under `sources/` -> bytes to store inside `.dotproj/sources/`.
    pub files: BTreeMap<String, Vec<u8>>,
    /// Optional 560x350 preview thumbnail PNG for the project card.
    pub preview_png: Option<Vec<u8>>,
    /// If the dropped attachment was itself a `.pc` source file.
    pub pc_file: Option<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleOption {
    pub id: String,
    pub label: String,
    pub target: String,
    pub badge: String,
    pub description: String,
    pub recommended: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleSuggestionSet {
    pub prompt: String,
    pub palette: Vec<String>,
    pub options: Vec<StyleOption>,
}

#[derive(Debug, Clone)]
pub struct SynthesizedOutput {
    pub style_id: String,
    pub engine: String,
    pub render_module_id: Option<String>,
    pub pc_files: BTreeMap<String, String>,
    pub pc_entries: Vec<PcEntrypoint>,
    pub book_json: Option<Vec<u8>>,
    pub preview_png: Option<Vec<u8>>,
    pub summary: String,
}

pub fn infer_media_type(filename: &str, explicit: Option<&str>) -> String {
    if let Some(m) = explicit.filter(|s| !s.trim().is_empty()) {
        return m.trim().to_ascii_lowercase();
    }
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "mov" => "video/quicktime",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "ogg" => "audio/ogg",
        "pc" => "text/x-paperclip",
        "md" => "text/markdown",
        "txt" => "text/plain",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
    .to_string()
}

pub fn infer_default_role(media_type: &str) -> SourceRole {
    if media_type.starts_with("video/") || media_type == "image/gif" {
        SourceRole::MotionRef
    } else if media_type.starts_with("image/") || media_type == "application/pdf" {
        SourceRole::Subject
    } else if media_type.starts_with("audio/") {
        SourceRole::Audio
    } else if media_type.starts_with("text/") {
        SourceRole::Note
    } else {
        SourceRole::Unknown
    }
}

fn safe_filename(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("attachment");
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = clean.trim_matches('-');
    if trimmed.is_empty() {
        "attachment.bin".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Ingest any attachment (image, video, GIF, SVG, audio, note, `.pc`) into normalized
/// `ProjectSourceItem` metadata + embedded/derived files + palette + preview PNG.
pub fn ingest_attachment(input: AttachmentInput) -> Result<IngestedAttachment, String> {
    let safe_name = safe_filename(&input.filename);
    let media_type = infer_media_type(&safe_name, input.media_type.as_deref());
    let role = input.role.unwrap_or_else(|| infer_default_role(&media_type));

    let (bytes_len, sha, raw_bytes_opt) = match (&input.bytes, &input.disk_path) {
        (Some(b), _) => (b.len() as u64, sha256_hex(b), Some(b.clone())),
        (None, Some(path)) => {
            let meta = std::fs::metadata(path)
                .map_err(|e| format!("read metadata {}: {e}", path.display()))?;
            let len = meta.len();
            if len <= EMBED_LIMIT_BYTES {
                let b = std::fs::read(path)
                    .map_err(|e| format!("read {}: {e}", path.display()))?;
                (len, sha256_hex(&b), Some(b))
            } else {
                // Hash first + last 256 KB + length for instant deterministic identity on huge videos
                let b = read_sampled_hash_bytes(path, len)?;
                (len, sha256_hex(&b), None)
            }
        }
        (None, None) => return Err("Attachment requires either bytes or disk_path".to_string()),
    };

    let short_hash = &sha[..8];
    let id = format!("src-{short_hash}");
    let mut files = BTreeMap::new();
    let mut derived = Vec::new();
    let mut width = None;
    let mut height = None;
    let mut duration_secs = None;
    let mut palette = Vec::new();
    let mut preview_png = None;
    let mut pc_file = None;

    let (storage, embedded_path, external_path) = if bytes_len <= EMBED_LIMIT_BYTES {
        if let Some(ref raw) = raw_bytes_opt {
            let rel = format!("{id}-{safe_name}");
            files.insert(rel.clone(), raw.clone());
            (
                SourceStorage::Embedded,
                Some(rel),
                input.disk_path.as_ref().map(|p| p.display().to_string()),
            )
        } else {
            (
                SourceStorage::Linked,
                None,
                input.disk_path.as_ref().map(|p| p.display().to_string()),
            )
        }
    } else {
        (
            SourceStorage::Linked,
            None,
            input.disk_path.as_ref().map(|p| p.display().to_string()),
        )
    };

    // Inspect content by media type
    if media_type == "text/x-paperclip" {
        if let Some(ref raw) = raw_bytes_opt {
            if let Ok(text) = String::from_utf8(raw.clone()) {
                pc_file = Some((safe_name.clone(), text));
            }
        }
    } else if media_type.starts_with("image/") && media_type != "image/svg+xml" {
        if let Some(ref raw) = raw_bytes_opt {
            if let Ok(img) = image::load_from_memory(raw) {
                let (w, h) = img.dimensions();
                width = Some(w);
                height = Some(h);
                palette = extract_palette_from_image(&img, 6);
                if let Ok(thumb) = encode_framed_thumbnail(&img, 560, 350) {
                    let thumb_path = format!("derived/{id}-thumb.png");
                    files.insert(thumb_path.clone(), thumb.clone());
                    derived.push(DerivedArtifact {
                        kind: "thumbnail".to_string(),
                        path: thumb_path,
                        media_type: "image/png".to_string(),
                        width: Some(560),
                        height: Some(350),
                    });
                    preview_png = Some(thumb);
                }
            }
        }
    } else if media_type == "application/pdf" {
        let temp_guard;
        let pdf_path: Option<&Path> = if let Some(ref p) = input.disk_path {
            Some(p.as_path())
        } else if let Some(ref raw) = raw_bytes_opt {
            if let Ok(tmp) = tempfile::Builder::new().suffix(".pdf").tempfile() {
                if std::fs::write(tmp.path(), raw).is_ok() {
                    temp_guard = Some(tmp);
                    temp_guard.as_ref().map(|t| t.path())
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        if let Some(pp) = pdf_path {
            if let Some(page_png) = rasterize_pdf_first_page(pp) {
                if let Ok(img) = image::load_from_memory(&page_png) {
                    let (pw, ph) = img.dimensions();
                    width = Some(pw);
                    height = Some(ph);
                    palette = extract_palette_from_image(&img, 6);
                    let page_path = format!("derived/{id}-page1.png");
                    files.insert(page_path.clone(), page_png);
                    derived.push(DerivedArtifact {
                        kind: "pdf-page".to_string(),
                        path: page_path,
                        media_type: "image/png".to_string(),
                        width: Some(pw),
                        height: Some(ph),
                    });
                    if let Ok(thumb) = encode_framed_thumbnail(&img, 560, 350) {
                        let thumb_path = format!("derived/{id}-thumb.png");
                        files.insert(thumb_path.clone(), thumb.clone());
                        derived.push(DerivedArtifact {
                            kind: "thumbnail".to_string(),
                            path: thumb_path,
                            media_type: "image/png".to_string(),
                            width: Some(560),
                            height: Some(350),
                        });
                        preview_png = Some(thumb);
                    }
                }
            }
        }
    } else if media_type.starts_with("video/") {
        // Extract contact sheet + metadata via ffmpeg/ffprobe if available
        let temp_guard;
        let video_path: Option<&Path> = if let Some(ref p) = input.disk_path {
            Some(p.as_path())
        } else if let Some(ref raw) = raw_bytes_opt {
            if let Ok(tmp) = tempfile::Builder::new()
                .suffix(&format!("-{safe_name}"))
                .tempfile()
            {
                if std::fs::write(tmp.path(), raw).is_ok() {
                    temp_guard = Some(tmp);
                    temp_guard.as_ref().map(|t| t.path())
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        if let Some(vp) = video_path {
            if let Some((vw, vh, dur)) = probe_video_metadata(vp) {
                width = vw;
                height = vh;
                duration_secs = dur;
            }
            if let Some(sheet_png) = extract_video_contact_sheet(vp, duration_secs) {
                if let Ok(sheet_img) = image::load_from_memory(&sheet_png) {
                    let (sw, sh) = sheet_img.dimensions();
                    palette = extract_palette_from_image(&sheet_img, 6);
                    let sheet_path = format!("derived/{id}-sheet.png");
                    files.insert(sheet_path.clone(), sheet_png.clone());
                    derived.push(DerivedArtifact {
                        kind: "contact-sheet".to_string(),
                        path: sheet_path,
                        media_type: "image/png".to_string(),
                        width: Some(sw),
                        height: Some(sh),
                    });
                    if let Ok(thumb) = encode_framed_thumbnail(&sheet_img, 560, 350) {
                        preview_png = Some(thumb);
                    }
                }
            }
        }
    }

    let item = ProjectSourceItem {
        id,
        filename: safe_name,
        media_type,
        sha256: sha,
        bytes_len,
        role,
        storage,
        embedded_path,
        external_path,
        width,
        height,
        duration_secs,
        palette,
        derived,
        note: input.note,
        added_at_ms: now_epoch_ms(),
    };

    Ok(IngestedAttachment {
        item,
        files,
        preview_png,
        pc_file,
    })
}

fn read_sampled_hash_bytes(path: &Path, len: u64) -> Result<Vec<u8>, String> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let mut f = std::fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut buf = Vec::with_capacity(512 * 1024 + 16);
    buf.extend_from_slice(&len.to_le_bytes());
    let mut head = vec![0u8; (256 * 1024).min(len as usize)];
    let n = f.read(&mut head).map_err(|e| e.to_string())?;
    buf.extend_from_slice(&head[..n]);
    if len > 256 * 1024 {
        let tail_len = (256 * 1024).min((len - 256 * 1024) as usize);
        f.seek(SeekFrom::End(-(tail_len as i64)))
            .map_err(|e| e.to_string())?;
        let mut tail = vec![0u8; tail_len];
        let m = f.read(&mut tail).map_err(|e| e.to_string())?;
        buf.extend_from_slice(&tail[..m]);
    }
    Ok(buf)
}

fn probe_video_metadata(path: &Path) -> Option<(Option<u32>, Option<u32>, Option<f64>)> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height:format=duration",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val: Value = serde_json::from_slice(&out.stdout).ok()?;
    let stream = val.get("streams").and_then(Value::as_array).and_then(|a| a.first());
    let w = stream
        .and_then(|s| s.get("width"))
        .and_then(Value::as_u64)
        .map(|n| n as u32);
    let h = stream
        .and_then(|s| s.get("height"))
        .and_then(Value::as_u64)
        .map(|n| n as u32);
    let dur = val
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<f64>().ok());
    Some((w, h, dur))
}

/// Rasterize the first page of a dropped PDF to a crisp PNG using macOS built-in `sips`
/// (CoreGraphics/PDFKit), falling back to `qlmanage` or `pdftoppm`.
fn rasterize_pdf_first_page(path: &Path) -> Option<Vec<u8>> {
    let dir = tempfile::tempdir().ok()?;
    let out_png = dir.path().join("page1.png");

    // 1. macOS `sips` (native CoreGraphics PDF rasterizer, always available on macOS)
    if let Ok(status) = Command::new("sips")
        .args(["-s", "format", "png", "-Z", "1600"])
        .arg(path)
        .arg("--out")
        .arg(&out_png)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
    {
        if status.success() {
            if let Ok(bytes) = std::fs::read(&out_png) {
                if !bytes.is_empty() {
                    return Some(bytes);
                }
            }
        }
    }

    // 2. macOS `qlmanage` QuickLook PDF thumbnail fallback
    if let Ok(status) = Command::new("qlmanage")
        .args(["-t", "-s", "1600", "-o"])
        .arg(dir.path())
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
    {
        if status.success() {
            if let Ok(rd) = std::fs::read_dir(dir.path()) {
                for entry in rd.flatten() {
                    if entry.path().extension().and_then(|e| e.to_str()) == Some("png") {
                        if let Ok(bytes) = std::fs::read(entry.path()) {
                            if !bytes.is_empty() {
                                return Some(bytes);
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Cross-platform Poppler `pdftoppm` fallback
    let prefix = dir.path().join("poppler-page");
    if let Ok(status) = Command::new("pdftoppm")
        .args(["-png", "-r", "150", "-f", "1", "-l", "1", "-singlefile"])
        .arg(path)
        .arg(&prefix)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
    {
        if status.success() {
            let candidate = dir.path().join("poppler-page.png");
            if let Ok(bytes) = std::fs::read(candidate) {
                if !bytes.is_empty() {
                    return Some(bytes);
                }
            }
        }
    }

    None
}

fn extract_video_contact_sheet(path: &Path, duration: Option<f64>) -> Option<Vec<u8>> {
    let tmp = tempfile::Builder::new().suffix(".png").tempfile().ok()?;
    let dur = duration.unwrap_or(4.0).max(0.5);
    let fps = (6.0 / dur).clamp(0.1, 12.0);
    let vf = format!("fps={fps:.4},scale=240:-1:flags=lanczos,tile=3x2:padding=4:margin=4:color=0x0b0d13");
    let status = Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-vf", &vf])
        .arg(tmp.path())
        .status()
        .ok()?;
    if !status.success() {
        return None;
    }
    std::fs::read(tmp.path()).ok().filter(|b| !b.is_empty())
}

/// Extract `count` distinct representative hex colors ordered from darkest to brightest.
pub fn extract_palette_from_image(img: &DynamicImage, count: usize) -> Vec<String> {
    let small = img.resize(96, 96, FilterType::Triangle).to_rgba8();
    type PaletteBucketKey = (u8, u8, u8);
    type PaletteBucketSum = (u64, u64, u64, u64);
    let mut buckets: BTreeMap<PaletteBucketKey, PaletteBucketSum> = BTreeMap::new();
    for p in small.pixels() {
        if p[3] < 48 {
            continue;
        }
        let key = (p[0] >> 4, p[1] >> 4, p[2] >> 4);
        let entry = buckets.entry(key).or_insert((0, 0, 0, 0));
        entry.0 += 1;
        entry.1 += p[0] as u64;
        entry.2 += p[1] as u64;
        entry.3 += p[2] as u64;
    }
    let mut ranked: Vec<(u64, [u8; 3])> = buckets
        .into_values()
        .map(|(n, r, g, b)| (n, [(r / n) as u8, (g / n) as u8, (b / n) as u8]))
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0));

    let mut picked: Vec<[u8; 3]> = Vec::new();
    for (_, rgb) in &ranked {
        if picked.len() >= count {
            break;
        }
        let too_close = picked.iter().any(|existing| {
            let dr = existing[0] as i32 - rgb[0] as i32;
            let dg = existing[1] as i32 - rgb[1] as i32;
            let db = existing[2] as i32 - rgb[2] as i32;
            dr * dr + dg * dg + db * db < 1600
        });
        if !too_close {
            picked.push(*rgb);
        }
    }
    // Fill up if image is monochrome
    for (_, rgb) in &ranked {
        if picked.len() >= count {
            break;
        }
        if !picked.contains(rgb) {
            picked.push(*rgb);
        }
    }
    // Sort by perceptual luminance (darkest -> brightest)
    picked.sort_by_key(|c| (c[0] as u32) * 299 + (c[1] as u32) * 587 + (c[2] as u32) * 114);
    picked
        .into_iter()
        .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
        .collect()
}

pub fn encode_framed_thumbnail(img: &DynamicImage, width: u32, height: u32) -> Result<Vec<u8>, String> {
    let mut canvas = RgbaImage::from_pixel(width, height, Rgba([11, 13, 19, 255]));
    let resized = img.resize(width - 24, height - 24, FilterType::Lanczos3).to_rgba8();
    let ox = (width - resized.width()) / 2;
    let oy = (height - resized.height()) / 2;
    image::imageops::overlay(&mut canvas, &resized, ox as i64, oy as i64);
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(canvas)
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|e| format!("encode thumbnail PNG: {e}"))?;
    Ok(out.into_inner())
}

/// Merge palettes across all ingested project sources (falling back to midnight defaults).
pub fn merged_project_palette(sources: &[ProjectSourceItem]) -> Vec<String> {
    let mut out = Vec::new();
    for src in sources {
        for hex in &src.palette {
            if !out.contains(hex) {
                out.push(hex.clone());
            }
        }
    }
    let defaults = [
        "#0a0410", "#2c2140", "#5a2c96", "#c9a3ea", "#ff5a93", "#ffab1f",
    ];
    for d in defaults {
        if out.len() >= 6 {
            break;
        }
        if !out.iter().any(|c| c.eq_ignore_ascii_case(d)) {
            out.push(d.to_string());
        }
    }
    out
}

/// Generate a shared untargeted `pc/theme.pc` file from the project's extracted palette.
pub fn build_theme_pc(title: &str, sources: &[ProjectSourceItem]) -> String {
    let pal = merged_project_palette(sources);
    let gap = pal.first().cloned().unwrap_or_else(|| "#0a0410".to_string());
    let deep = pal.get(1).cloned().unwrap_or_else(|| "#2c2140".to_string());
    let far = pal.get(2).cloned().unwrap_or_else(|| "#5a2c96".to_string());
    let ink = pal.get(3).cloned().unwrap_or_else(|| "#c9a3ea".to_string());
    let hot1 = pal.get(4).cloned().unwrap_or_else(|| "#e3202b".to_string());
    let hot2 = pal.get(5).cloned().unwrap_or_else(|| "#ff5a93".to_string());
    let hot3 = pal.last().cloned().unwrap_or_else(|| "#ffab1f".to_string());

    format!(
        "// Pure Token File extracted from \"{title}\" ({count} source attachment(s)).\n\
// Universal across EVERY rendering engine (Brushwork, GPU Skin, HTML/CSS, custom).\n\n\
public token gap     = {gap}\n\
public token deep    = {deep}\n\
public token far     = {far}\n\
public token ink     = {ink}\n\
public token hot1    = {hot1}\n\
public token hot2    = {hot2}\n\
public token hot3    = {hot3}\n\
public token chrome  = #d4d4d8\n\
public token surface = #121216\n\
public token border  = #27272e\n\
public token radius  = 14px\n",
        count = sources.len()
    )
}

/// Inspect attached media and propose concrete style directions for Studio UI & MCP agents.
pub fn suggest_styles_for_sources(sources: &[ProjectSourceItem]) -> StyleSuggestionSet {
    let image_count = sources
        .iter()
        .filter(|s| {
            (s.media_type.starts_with("image/") && s.media_type != "image/svg+xml")
                || s.media_type == "application/pdf"
        })
        .count();
    let video_count = sources
        .iter()
        .filter(|s| s.media_type.starts_with("video/"))
        .count();
    let palette = merged_project_palette(sources);

    let prompt = if image_count > 1 {
        format!(
            "Detected {image_count} images. Should these become a multi-scene Brushwork storyboard, a single painterly piece, or a palette-driven shader study?"
        )
    } else if video_count > 0 {
        format!(
            "Extracted motion contact sheet from {video_count} video clip(s). Pick a live visual direction to synthesize into Paperclip `.pc`:"
        )
    } else if image_count == 1 {
        "Extracted palette & geometry from your image. How would you like to bring it to life?".to_string()
    } else {
        "Choose a live Paperclip target to start this project:".to_string()
    };

    let mut options = Vec::new();
    if image_count > 1 {
        options.push(StyleOption {
            id: "brushwork-storyboard".to_string(),
            label: format!("Brushwork Storyboard ({image_count} Scenes)"),
            target: "dotwork/brushwork".to_string(),
            badge: "Brushwork".to_string(),
            description: "Convert each dropped image into a painterly particle scene with wind transitions between them.".to_string(),
            recommended: true,
        });
    }
    if image_count >= 1 || video_count >= 1 {
        options.push(StyleOption {
            id: "brushwork-painting".to_string(),
            label: "Painterly Brushwork".to_string(),
            target: "dotwork/brushwork".to_string(),
            badge: "Brushwork".to_string(),
            description: "Sample your visual attachment into live painterly particle strokes with drift, glows, and oil/ink/chalk looks.".to_string(),
            recommended: image_count == 1,
        });
    }
    options.push(StyleOption {
        id: "skin-currents".to_string(),
        label: "Currents Flow Shader".to_string(),
        target: "dotwork/skin".to_string(),
        badge: "WGSL".to_string(),
        description: "Generate a `pc/skin.pc` WGSL shader study driven by your extracted `pc/theme.pc` color tokens.".to_string(),
        recommended: image_count == 0 && video_count > 0,
    });
    options.push(StyleOption {
        id: "brushwork-abstract".to_string(),
        label: "3D Particle Sculpture".to_string(),
        target: "dotwork/brushwork".to_string(),
        badge: "3D Brushwork".to_string(),
        description: "Generate a procedural 3D galaxy/whirlwind/earth particle study colored by your inspiration palette.".to_string(),
        recommended: image_count == 0 && video_count == 0,
    });
    options.push(StyleOption {
        id: "html-card".to_string(),
        label: "HTML / React Card".to_string(),
        target: "html".to_string(),
        badge: "HTML/CSS".to_string(),
        description: "Generate an explicit zero-cascade `pc/card.pc` web component themed with your extracted tokens.".to_string(),
        recommended: false,
    });

    StyleSuggestionSet {
        prompt,
        palette,
        options,
    }
}

/// Convert an image (PNG/JPG/WebP/GIF) directly into a canonical Brushwork dot-cloud painting JSON
/// (`{ picture, width, height, painted, palette, x, y, c }`) playable natively by `@dotwork/particle-shapes`.
pub fn image_to_brushwork_painting(
    img_bytes: &[u8],
    picture_name: &str,
    max_dots: usize,
) -> Result<Value, String> {
    let img = image::load_from_memory(img_bytes)
        .map_err(|e| format!("decode image for Brushwork painting: {e}"))?;
    let palette_hex = extract_palette_from_image(&img, 12);
    if palette_hex.is_empty() {
        return Err("image contains no visible opaque pixels".to_string());
    }
    let palette_rgb: Vec<[u8; 3]> = palette_hex
        .iter()
        .map(|h| parse_hex_rgb(h).unwrap_or([220, 220, 230]))
        .collect();

    let target_w = 640u32;
    let aspect = (img.height() as f32 / img.width().max(1) as f32).clamp(0.35, 1.8);
    let target_h = ((target_w as f32) * aspect).round().max(180.0) as u32;
    let sample_grid = img.resize_exact(160, (160.0 * aspect).round().max(64.0) as u32, FilterType::Triangle).to_rgba8();
    let (gw, gh) = sample_grid.dimensions();

    // Deterministic stratified sampling weighted by luminance/contrast so details pop
    let mut candidates: Vec<(u32, u32, usize, u32)> = Vec::new();
    for gy in 0..gh {
        for gx in 0..gw {
            let px = sample_grid.get_pixel(gx, gy);
            if px[3] < 40 {
                continue;
            }
            let lum = (px[0] as u32 * 299 + px[1] as u32 * 587 + px[2] as u32 * 114) / 1000;
            // Skip near-black pure background only if very dark; keep rich shadows
            if lum < 10 && px[3] < 245 {
                continue;
            }
            let ci = nearest_palette_index([px[0], px[1], px[2]], &palette_rgb);
            // Simple edge/highlight boost so contours & highlights get slightly denser dabs
            let right = sample_grid.get_pixel((gx + 1).min(gw - 1), gy);
            let diff = (px[0] as i32 - right[0] as i32).abs()
                + (px[1] as i32 - right[1] as i32).abs()
                + (px[2] as i32 - right[2] as i32).abs();
            let weight = 10 + (diff as u32 / 8) + (lum / 25);
            candidates.push((gx, gy, ci, weight));
        }
    }

    if candidates.is_empty() {
        return Err("no sampleable pixels found in image".to_string());
    }

    // Deterministic hash-seeded selection up to `max_dots`
    let limit = max_dots.min(candidates.len()).max(200.min(candidates.len()));
    let stride = (candidates.len() as f64 / limit as f64).max(1.0);
    let mut xs = Vec::with_capacity(limit);
    let mut ys = Vec::with_capacity(limit);
    let mut cs = Vec::with_capacity(limit);

    let mut hash_state: u32 = 0x811c_9dc5;
    let mut next_jitter = || -> f32 {
        hash_state = hash_state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((hash_state >> 16) as f32 / 65535.0) - 0.5
    };

    let sx = target_w as f32 / gw as f32;
    let sy = target_h as f32 / gh as f32;

    for i in 0..limit {
        let idx = ((i as f64) * stride).floor() as usize;
        if let Some(&(gx, gy, ci, _)) = candidates.get(idx) {
            let x = ((gx as f32 + 0.5 + next_jitter() * 0.9) * sx)
                .round()
                .clamp(2.0, (target_w - 2) as f32) as u32;
            let y = ((gy as f32 + 0.5 + next_jitter() * 0.9) * sy)
                .round()
                .clamp(2.0, (target_h - 2) as f32) as u32;
            xs.push(x);
            ys.push(y);
            cs.push(ci);
        }
    }

    Ok(json!({
        "picture": picture_name,
        "width": target_w,
        "height": target_h,
        "painted": 0.42,
        "palette": palette_hex,
        "x": xs,
        "y": ys,
        "c": cs,
    }))
}

/// Decompose an image into two distinct painterly Brushwork layers (`env` background/atmosphere
/// and `subject` foreground focal strokes) using border-color distance, local edge gradient,
/// chroma saturation, and gentle center-focus saliency.
pub fn image_to_brushwork_layers(
    img_bytes: &[u8],
    stem: &str,
    max_total_dots: usize,
) -> Result<(Value, Value), String> {
    let img = image::load_from_memory(img_bytes)
        .map_err(|e| format!("decode image for Brushwork layer decomposition: {e}"))?;
    let palette_hex = extract_palette_from_image(&img, 12);
    if palette_hex.is_empty() {
        return Err("image contains no visible opaque pixels".to_string());
    }
    let palette_rgb: Vec<[u8; 3]> = palette_hex
        .iter()
        .map(|h| parse_hex_rgb(h).unwrap_or([220, 220, 230]))
        .collect();

    let target_w = 640u32;
    let aspect = (img.height() as f32 / img.width().max(1) as f32).clamp(0.35, 1.8);
    let target_h = ((target_w as f32) * aspect).round().max(180.0) as u32;
    let grid = img
        .resize_exact(160, (160.0 * aspect).round().max(64.0) as u32, FilterType::Triangle)
        .to_rgba8();
    let (gw, gh) = grid.dimensions();

    // Estimate mean border color to separate backdrop/environment from salient foreground subject
    let mut br = 0u64;
    let mut bg = 0u64;
    let mut bb = 0u64;
    let mut bcount = 0u64;
    for gx in 0..gw {
        for gy in [0, gh.saturating_sub(1)] {
            let p = grid.get_pixel(gx, gy);
            if p[3] >= 40 {
                br += p[0] as u64;
                bg += p[1] as u64;
                bb += p[2] as u64;
                bcount += 1;
            }
        }
    }
    for gy in 0..gh {
        for gx in [0, gw.saturating_sub(1)] {
            let p = grid.get_pixel(gx, gy);
            if p[3] >= 40 {
                br += p[0] as u64;
                bg += p[1] as u64;
                bb += p[2] as u64;
                bcount += 1;
            }
        }
    }
    let border_rgb = if bcount > 0 {
        [(br / bcount) as i32, (bg / bcount) as i32, (bb / bcount) as i32]
    } else {
        [16, 16, 20]
    };

    let mut scored: Vec<(u32, u32, usize, f32)> = Vec::new();
    for gy in 0..gh {
        for gx in 0..gw {
            let px = grid.get_pixel(gx, gy);
            if px[3] < 40 {
                continue;
            }
            let ci = nearest_palette_index([px[0], px[1], px[2]], &palette_rgb);
            let dist_border = ((px[0] as i32 - border_rgb[0]).abs()
                + (px[1] as i32 - border_rgb[1]).abs()
                + (px[2] as i32 - border_rgb[2]).abs()) as f32
                / 765.0;
            let right = grid.get_pixel((gx + 1).min(gw - 1), gy);
            let down = grid.get_pixel(gx, (gy + 1).min(gh - 1));
            let edge = ((px[0] as i32 - right[0] as i32).abs()
                + (px[1] as i32 - right[1] as i32).abs()
                + (px[2] as i32 - right[2] as i32).abs()
                + (px[0] as i32 - down[0] as i32).abs()
                + (px[1] as i32 - down[1] as i32).abs()
                + (px[2] as i32 - down[2] as i32).abs()) as f32
                / 1530.0;
            let max_c = px[0].max(px[1]).max(px[2]) as f32;
            let min_c = px[0].min(px[1]).min(px[2]) as f32;
            let chroma = (max_c - min_c) / 255.0;
            let nx = (gx as f32 / gw.max(1) as f32) - 0.5;
            let ny = (gy as f32 / gh.max(1) as f32) - 0.5;
            let center_bias = (1.0 - (nx * nx + ny * ny).sqrt() * 1.4).clamp(0.0, 1.0);
            let saliency = dist_border * 0.45 + edge * 0.25 + chroma * 0.15 + center_bias * 0.15;
            scored.push((gx, gy, ci, saliency));
        }
    }

    if scored.is_empty() {
        return Err("no sampleable pixels found in image".to_string());
    }

    // Dynamic threshold splits top ~52% salient pixels into foreground `subject`, rest into `env`
    let mut scores_only: Vec<f32> = scored.iter().map(|s| s.3).collect();
    scores_only.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = scores_only[scores_only.len() / 2];

    let mut env_pts = Vec::new();
    let mut subj_pts = Vec::new();
    for (gx, gy, ci, s) in scored {
        if s >= median {
            subj_pts.push((gx, gy, ci));
        } else {
            env_pts.push((gx, gy, ci));
        }
    }

    let build_layer = |pts: &[(u32, u32, usize)], name: &str, max_d: usize, seed: u32| -> Value {
        let limit = max_d.min(pts.len()).max(120.min(pts.len()));
        let stride = (pts.len() as f64 / limit.max(1) as f64).max(1.0);
        let mut xs = Vec::with_capacity(limit);
        let mut ys = Vec::with_capacity(limit);
        let mut cs = Vec::with_capacity(limit);
        let mut hash_state: u32 = seed;
        let mut next_jitter = || -> f32 {
            hash_state = hash_state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((hash_state >> 16) as f32 / 65535.0) - 0.5
        };
        let sx = target_w as f32 / gw as f32;
        let sy = target_h as f32 / gh as f32;
        for i in 0..limit {
            let idx = ((i as f64) * stride).floor() as usize;
            if let Some(&(gx, gy, ci)) = pts.get(idx) {
                let x = ((gx as f32 + 0.5 + next_jitter() * 0.9) * sx)
                    .round()
                    .clamp(2.0, (target_w - 2) as f32) as u32;
                let y = ((gy as f32 + 0.5 + next_jitter() * 0.9) * sy)
                    .round()
                    .clamp(2.0, (target_h - 2) as f32) as u32;
                xs.push(x);
                ys.push(y);
                cs.push(ci);
            }
        }
        json!({
            "picture": name,
            "width": target_w,
            "height": target_h,
            "painted": 0.42,
            "palette": palette_hex,
            "x": xs,
            "y": ys,
            "c": cs,
        })
    };

    let env_dots = (max_total_dots * 42) / 100;
    let subj_dots = max_total_dots.saturating_sub(env_dots);
    let env_val = build_layer(&env_pts, &format!("{stem}.env"), env_dots, 0x811c_9dc5);
    let subj_val = build_layer(&subj_pts, &format!("{stem}.subject"), subj_dots, 0x9e37_79b9);
    Ok((env_val, subj_val))
}

fn parse_hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let clean = hex.trim().strip_prefix('#')?;
    if clean.len() < 6 {
        return None;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
    Some([r, g, b])
}

fn nearest_palette_index(rgb: [u8; 3], palette: &[[u8; 3]]) -> usize {
    let mut best_i = 0;
    let mut best_d = i32::MAX;
    for (i, p) in palette.iter().enumerate() {
        let dr = rgb[0] as i32 - p[0] as i32;
        let dg = rgb[1] as i32 - p[1] as i32;
        let db = rgb[2] as i32 - p[2] as i32;
        let d = dr * dr + dg * dg + db * db;
        if d < best_d {
            best_d = d;
            best_i = i;
        }
    }
    best_i
}

/// Synthesize a complete, playable output + `.pc` files from the project's ingested sources.
pub fn synthesize_project_style(
    style_id: &str,
    title: &str,
    sources: &[ProjectSourceItem],
    sources_files: &BTreeMap<String, Vec<u8>>,
) -> Result<SynthesizedOutput, String> {
    let theme_pc = build_theme_pc(title, sources);
    let palette = merged_project_palette(sources);
    let mut pc_files = BTreeMap::new();
    pc_files.insert("theme.pc".to_string(), theme_pc);

    let mut pc_entries = vec![PcEntrypoint {
        id: "theme".to_string(),
        path: "theme.pc".to_string(),
        target: "any".to_string(),
        label: "Theme Tokens".to_string(),
        active: false,
    }];

    // Collect visual source bytes (original images, rasterized PDF pages, OR video contact sheets)
    let visual_sources: Vec<(&ProjectSourceItem, Vec<u8>)> = sources
        .iter()
        .filter_map(|s| {
            if s.media_type.starts_with("image/") && s.media_type != "image/svg+xml" {
                let path = s.embedded_path.as_deref()?;
                let bytes = sources_files.get(path)?.clone();
                Some((s, bytes))
            } else if let Some(derived) = s
                .derived
                .iter()
                .find(|d| d.kind == "pdf-page" || d.kind == "contact-sheet")
            {
                let bytes = sources_files.get(&derived.path)?.clone();
                Some((s, bytes))
            } else {
                None
            }
        })
        .collect();

    match style_id {
        "brushwork-painting" | "brushwork-storyboard" => {
            let mut paintings = Map::new();
            let mut entities = Map::new();
            let mut scenes = Vec::new();
            let mut pc_scene_blocks = String::new();

            // Ambient sky field behind the sampled artwork
            entities.insert(
                "sky".to_string(),
                json!({
                    "label": "Atmosphere",
                    "dots": 1400,
                    "forms": {
                        "main": {
                            "painting": {
                                "shape": "field",
                                "dots": 1400,
                                "colours": palette.iter().take(4).cloned().collect::<Vec<_>>(),
                            },
                            "flows": [{ "kind": "wander", "far": 0.012, "duration": 10 }]
                        }
                    }
                }),
            );

            let multi = style_id == "brushwork-storyboard" && visual_sources.len() > 1;
            let chosen_visuals: Vec<&(&ProjectSourceItem, Vec<u8>)> = if multi {
                visual_sources.iter().collect()
            } else {
                visual_sources.iter().take(1).collect()
            };

            if chosen_visuals.is_empty() {
                return synthesize_project_style("brushwork-abstract", title, sources, sources_files);
            }

            let mut pc_component_defs = String::new();
            for (idx, (src, bytes)) in chosen_visuals.iter().enumerate() {
                let raw_stem = Path::new(&src.filename)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("artwork");
                let clean_stem: String = raw_stem
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect();
                let clean_stem = if clean_stem.is_empty() {
                    format!("frame_{}", idx + 1)
                } else {
                    clean_stem
                };
                let env_id = if multi {
                    format!("{clean_stem}_env_{}", idx + 1)
                } else {
                    format!("{clean_stem}_env")
                };
                let subj_id = if multi {
                    format!("{clean_stem}_subject_{}", idx + 1)
                } else {
                    format!("{clean_stem}_subject")
                };
                let env_key = format!("src.{raw_stem}.env");
                let subj_key = format!("src.{raw_stem}.subject");
                let (env_painting, subj_painting) =
                    image_to_brushwork_layers(bytes, raw_stem, 4800)?;
                paintings.insert(env_key.clone(), env_painting);
                paintings.insert(subj_key.clone(), subj_painting);

                entities.insert(
                    env_id.clone(),
                    json!({
                        "label": format!("{raw_stem} (Environment)"),
                        "dots": 2000,
                        "forms": {
                            "main": {
                                "painting": env_key,
                                "flows": [
                                    { "kind": "wave", "far": 0.011, "duration": 10.5 }
                                ]
                            }
                        }
                    }),
                );
                entities.insert(
                    subj_id.clone(),
                    json!({
                        "label": format!("{raw_stem} (Subject)"),
                        "dots": 2800,
                        "forms": {
                            "main": {
                                "painting": subj_key,
                                "flows": [
                                    { "kind": "wander", "far": 0.004, "duration": 7.0 }
                                ]
                            }
                        }
                    }),
                );

                let mut holds = Map::new();
                holds.insert(
                    "sky".to_string(),
                    json!({ "as": "main", "at": [0, 0], "size": 1.0 }),
                );
                holds.insert(
                    env_id.clone(),
                    json!({ "as": "main", "at": [0, 0], "size": 0.94 }),
                );
                holds.insert(
                    subj_id.clone(),
                    json!({ "as": "main", "at": [0, 0], "size": 0.94 }),
                );
                scenes.push(json!({
                    "name": raw_stem,
                    "holds": holds,
                }));

                let comp_env = format!("EnvLayer{}", idx + 1);
                let comp_subj = format!("SubjectLayer{}", idx + 1);
                let safe_src = src.filename.replace('"', "'");
                pc_component_defs.push_str(&format!(
                    "public component {comp_env} {{\n\
  render Entity(kind: \"painting\", painting: asset(\"sources/{safe_src}\", layer: \"env\")) {{\n\
    Flow(kind: \"wave\", duration: 10.5, far: 0.011)\n\
  }}\n\
}}\n\n\
public component {comp_subj} {{\n\
  render Entity(kind: \"painting\", painting: asset(\"sources/{safe_src}\", layer: \"subject\")) {{\n\
    Flow(kind: \"wander\", duration: 7, far: 0.004)\n\
  }}\n\
}}\n\n"
                ));

                pc_scene_blocks.push_str(&format!(
                    "    Scene scene_{}(name: \"{}\") {{\n      Atmosphere sky(at: [0, 0], size: 1)\n      {comp_env} {env_id}(at: [0, 0], size: 0.94)\n      {comp_subj} {subj_id}(at: [0, 0], size: 0.94)\n    }}\n",
                    idx + 1,
                    raw_stem.replace('"', "'"),
                ));
            }

            let book = json!({
                "title": title,
                "changes": {
                    "wind": {
                        "duration": 3.4,
                        "river": "chance",
                        "keeps": 1,
                        "shows": 0.14,
                        "drift": 0.3,
                        "paces": { "least": 0.35, "most": 0.75, "far": 2.0, "uneven": 0.3, "gusts": 0.4 }
                    }
                },
                "entities": entities,
                "scenes": scenes,
                "paintings": paintings,
            });

            let brushwork_pc = format!(
                "target dotwork/brushwork\n\n\
import \"./theme.pc\" as theme\n\n\
public component Atmosphere {{\n\
  render Entity(kind: \"field\") {{\n\
    style {{\n\
      color: var(theme.deep)\n\
      ink: var(theme.ink)\n\
    }}\n\
  }}\n\
}}\n\n\
{pc_component_defs}public component ProjectBook {{\n\
  render Book(name: \"{}\") {{\n\
{pc_scene_blocks}  }}\n\
}}\n",
                title.replace('"', "'")
            );

            pc_files.insert("brushwork.pc".to_string(), brushwork_pc);
            pc_entries.push(PcEntrypoint {
                id: "brushwork".to_string(),
                path: "brushwork.pc".to_string(),
                target: "dotwork/brushwork".to_string(),
                label: if multi {
                    "Brushwork Storyboard".to_string()
                } else {
                    "Painterly Brushwork".to_string()
                },
                active: true,
            });

            let book_bytes = serde_json::to_vec(&book).map_err(|e| e.to_string())?;
            let preview_png = chosen_visuals
                .first()
                .and_then(|(_, b)| image::load_from_memory(b).ok())
                .and_then(|img| encode_framed_thumbnail(&img, 560, 350).ok());

            Ok(SynthesizedOutput {
                style_id: style_id.to_string(),
                engine: "particle".to_string(),
                render_module_id: None,
                pc_files,
                pc_entries,
                book_json: Some(book_bytes),
                preview_png,
                summary: format!(
                    "Synthesized {} Brushwork scene(s) into `pc/brushwork.pc` + `pc/theme.pc`.",
                    chosen_visuals.len()
                ),
            })
        }
        "brushwork-abstract" => {
            let book = json!({
                "title": title,
                "entities": {
                    "sky": {
                        "label": "Atmosphere",
                        "dots": 2400,
                        "forms": {
                            "main": {
                                "painting": { "shape": "field", "dots": 2400, "colours": palette.iter().take(4).cloned().collect::<Vec<_>>() },
                                "flows": [{ "kind": "wander", "far": 0.015, "duration": 12 }]
                            }
                        }
                    },
                    "galaxy": {
                        "label": "Spiral Sculpture",
                        "dots": 4800,
                        "forms": {
                            "main": {
                                "painting": { "shape": "galaxy", "dots": 4800, "colours": palette },
                                "spin": { "duration": 26, "reverse": false },
                                "flows": [{ "kind": "orbit", "duration": 22, "far": 0.06 }]
                            }
                        }
                    },
                    "vortex": {
                        "label": "Wind Vortex",
                        "dots": 4200,
                        "forms": {
                            "main": {
                                "painting": { "shape": "whirlwind", "dots": 4200, "colours": palette },
                                "spin": { "duration": 16, "reverse": false }
                            }
                        }
                    }
                },
                "scenes": [
                    {
                        "name": "Spiral Sculpture",
                        "holds": {
                            "sky": { "as": "main", "at": [0, 0], "size": 1.0 },
                            "galaxy": { "as": "main", "at": [0, 0], "size": 0.84 }
                        }
                    },
                    {
                        "name": "Wind Vortex",
                        "holds": {
                            "sky": { "as": "main", "at": [0, 0], "size": 1.0 },
                            "vortex": { "as": "main", "at": [0, 0], "size": 0.82 }
                        }
                    }
                ]
            });

            let pc_src = format!(
                "target dotwork/brushwork\n\n\
import \"./theme.pc\" as theme\n\n\
public component SpiralSculpture {{\n\
  render Entity(kind: \"galaxy\") {{\n\
    style {{\n\
      ink: var(theme.ink)\n\
      core: var(theme.hot2)\n\
      spin: {{ duration: 26 }}\n\
    }}\n\
  }}\n\
}}\n\n\
public component ProjectBook {{\n\
  render Book(name: \"{}\") {{\n\
    Scene(name: \"Spiral Sculpture\") {{\n\
      SpiralSculpture(id: \"galaxy\", at: [0, 0], size: 0.84)\n\
    }}\n\
  }}\n\
}}\n",
                title.replace('"', "'")
            );
            pc_files.insert("brushwork.pc".to_string(), pc_src);
            pc_entries.push(PcEntrypoint {
                id: "brushwork".to_string(),
                path: "brushwork.pc".to_string(),
                target: "dotwork/brushwork".to_string(),
                label: "3D Particle Sculpture".to_string(),
                active: true,
            });
            let book_bytes = serde_json::to_vec(&book).map_err(|e| e.to_string())?;
            Ok(SynthesizedOutput {
                style_id: style_id.to_string(),
                engine: "particle".to_string(),
                render_module_id: None,
                pc_files,
                pc_entries,
                book_json: Some(book_bytes),
                preview_png: None,
                summary: "Synthesized a 2-scene 3D Brushwork sculpture themed from your sources into `pc/brushwork.pc`.".to_string(),
            })
        }
        "skin-currents" => {
            let safe_id = title
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>()
                .trim_matches('-')
                .to_string();
            let id = if safe_id.is_empty() {
                "currents-study".to_string()
            } else {
                safe_id
            };
            let skin_pc = format!(
                "target dotwork/skin\n\n\
import \"./theme.pc\" as theme\n\n\
/**\n\
 * Currents WGSL flow study generated from project sources.\n\
 * @id(\"{id}\")\n\
 * @label(\"{}\")\n\
 */\n\
public component InspiredCurrents {{\n\
  namespace ink {{\n\
    prop lines = var(theme.ink)  {{ bind: \"ink\", label: \"Lines\", role: ink }}\n\
    prop deep  = var(theme.deep) {{ label: \"Line shade\" }}\n\
    prop far   = var(theme.far)  {{ label: \"Far tint\" }}\n\
    prop gap   = var(theme.gap)  {{ label: \"Gaps\", role: paper }}\n\
  }}\n\n\
  namespace stream {{\n\
    prop far  = var(theme.hot1) {{ bind: \"hot1\", label: \"Stream far\", role: accent }}\n\
    prop ball = var(theme.hot2) {{ bind: \"hot2\", label: \"Stream at ball\" }}\n\
    prop near = var(theme.hot3) {{ bind: \"hot3\", label: \"Stream near\" }}\n\
  }}\n\n\
  namespace flow {{\n\
    prop lines = 124  {{ label: \"Lines\", range: 20..260, step: 1 }}\n\
    prop wake  = 0.18 {{ label: \"Wake\", range: 0..0.3, step: 0.005 }}\n\
  }}\n\n\
  variant calm trigger {{ tap }}\n\n\
  render Skin(temporal: continuous, mixSpace: oklab) {{\n\
    style variant calm {{ flow.wake: 0.08 }}\n\
    Pass main(kind: wgsl, entry: \"shaders/currents.wgsl\", uses: [\"lt::hash\", \"lt::noise\"])\n\
  }}\n\
}}\n",
                title.replace('"', "'")
            );
            pc_files.insert("skin.pc".to_string(), skin_pc);
            pc_entries.push(PcEntrypoint {
                id: "skin".to_string(),
                path: "skin.pc".to_string(),
                target: "dotwork/skin".to_string(),
                label: "Currents Shader Study".to_string(),
                active: true,
            });
            Ok(SynthesizedOutput {
                style_id: style_id.to_string(),
                engine: "render-module".to_string(),
                render_module_id: Some("currents-wgsl".to_string()),
                pc_files,
                pc_entries,
                book_json: None,
                preview_png: None,
                summary: "Generated `pc/skin.pc` + `pc/theme.pc` and bound extracted palette tokens to the Currents WGSL shader.".to_string(),
            })
        }
        "html-card" => {
            let card_pc = format!(
                "target html\n\n\
import \"./theme.pc\" as theme\n\n\
public style panelSurface {{\n\
  background: var(theme.surface)\n\
  color: var(theme.ink)\n\
  border: 1px solid var(theme.border)\n\
  border-radius: var(theme.radius)\n\
}}\n\n\
/** @frame(x: 40, y: 40, width: 480, height: 260) */\n\
public component InspirationCard {{\n\
  prop title = \"{}\"\n\
  variant hovered trigger {{ \":hover\", \":focus-visible\" }}\n\
  render article root {{\n\
    style extends panelSurface {{\n\
      padding: 24px\n\
      display: flex\n\
      flex-direction: column\n\
      gap: 12px\n\
    }}\n\
    style variant hovered {{\n\
      border-color: var(theme.hot2)\n\
    }}\n\
    h2 heading {{\n\
      style {{ margin: 0; color: var(theme.ink) }}\n\
      text title\n\
    }}\n\
    slot children\n\
  }}\n\
}}\n",
                title.replace('"', "'")
            );
            pc_files.insert("card.pc".to_string(), card_pc);
            pc_entries.push(PcEntrypoint {
                id: "card".to_string(),
                path: "card.pc".to_string(),
                target: "html".to_string(),
                label: "HTML / React Card".to_string(),
                active: true,
            });
            Ok(SynthesizedOutput {
                style_id: style_id.to_string(),
                engine: "particle".to_string(),
                render_module_id: None,
                pc_files,
                pc_entries,
                book_json: None,
                preview_png: None,
                summary: "Generated `pc/card.pc` + `pc/theme.pc` for explicit zero-cascade HTML/React output.".to_string(),
            })
        }
        other => Err(format!("Unknown synthesis style \"{other}\"")),
    }
}
