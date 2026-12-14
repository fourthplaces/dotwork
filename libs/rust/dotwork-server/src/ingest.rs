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
use serde_json::Value;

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_kind: Option<String>,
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
    pub quick_replies: Vec<crate::dotproj::QuickReplyOption>,
    /// Optional interactive variations staged directly into the Chat window once the agent
    /// has a clear understanding of the user's intended vibe/motion.
    pub staged_variations: Vec<crate::observe::VariationProposal>,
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
    encode_framed_thumbnail_on_bg(img, width, height, [11, 13, 19, 255])
}

pub fn encode_framed_thumbnail_on_bg(
    img: &DynamicImage,
    width: u32,
    height: u32,
    bg: [u8; 4],
) -> Result<Vec<u8>, String> {
    let mut canvas = RgbaImage::from_pixel(width, height, Rgba(bg));
    let resized = img
        .resize(
            width.saturating_sub(24).max(1),
            height.saturating_sub(24).max(1),
            FilterType::Lanczos3,
        )
        .to_rgba8();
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

/// Inspect attached media and propose concrete style directions by querying all registered
/// engine synthesizers (zero hardcoded engine logic in core ingestion).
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
            "Detected {image_count} images. Pick a style to synthesize across your registered engines:"
        )
    } else if video_count > 0 {
        format!(
            "Extracted motion contact sheet from {video_count} video clip(s). Choose a style to synthesize:"
        )
    } else if image_count == 1 {
        "Choose a style to bring your artwork to life:".to_string()
    } else {
        "Choose a style to start this project:".to_string()
    };

    let options = crate::synthesis::SynthesisRegistry::with_builtins().suggest_styles(sources);

    StyleSuggestionSet {
        prompt,
        palette,
        options,
    }
}

mod brushwork_samplers;
pub use brushwork_samplers::*;
