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
use serde_json::{json, Value};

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

/// Convert an image (PNG/JPG/WebP/GIF) directly into a canonical Brushwork dot-cloud painting JSON
/// (`{ picture, width, height, painted, palette, x, y, c }`) playable natively by `@dotwork/particle-shapes`.
pub fn image_to_brushwork_painting(
    img_bytes: &[u8],
    picture_name: &str,
    max_dots: usize,
) -> Result<Value, String> {
    let img = image::load_from_memory(img_bytes)
        .map_err(|e| format!("decode image for Brushwork painting: {e}"))?;
    let palette_hex = extract_palette_from_image(&img, 24);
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
    let sample_grid = img
        .resize_exact(192, (192.0 * aspect).round().max(72.0) as u32, FilterType::Triangle)
        .to_rgba8();
    let (gw, gh) = sample_grid.dimensions();

    // Deterministic gradient-aware painterly sampling (zero Moiré diagonal striping!):
    // computes local Sobel tangent angle for natural stroke flow + edge-adaptive brush widths.
    let mut candidates: Vec<(u32, u32, usize, u32, i32, u32)> = Vec::new();
    // Alpha gate: ignore semi-transparent cutout fringes (straight-alpha Triangle downsampling blends
    // transparent [0,0,0,0] edges toward dark grey/black; requiring alpha >= 185 eliminates dark seams!)
    let lum_at = |x: u32, y: u32, fallback_lum: f32| -> f32 {
        let p = sample_grid.get_pixel(x.min(gw - 1), y.min(gh - 1));
        if p[3] < 185 {
            fallback_lum
        } else {
            0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
        }
    };

    for gy in 0..gh {
        for gx in 0..gw {
            let px = sample_grid.get_pixel(gx, gy);
            if px[3] < 185 {
                continue;
            }
            let lum_f = 0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32;
            let lum = lum_f as u32;
            if lum < 8 && px[3] < 245 {
                continue;
            }
            let ci = nearest_palette_index([px[0], px[1], px[2]], &palette_rgb);
            let grad_x = lum_at(gx + 1, gy, lum_f) - lum_at(gx.saturating_sub(1), gy, lum_f);
            let grad_y = lum_at(gx, gy + 1, lum_f) - lum_at(gx, gy.saturating_sub(1), lum_f);
            let grad_mag = (grad_x * grad_x + grad_y * grad_y).sqrt();
            // Stroke tangent is perpendicular to luminance gradient so strokes hug contours!
            let tangent_deg = if grad_mag > 12.0 {
                (grad_y.atan2(grad_x).to_degrees() + 90.0).rem_euclid(180.0) as i32
            } else {
                // Soft horizontal painterly wash in calm sky/sea
                ((gx.wrapping_mul(17) ^ gy.wrapping_mul(31)) % 18) as i32 - 9
            };
            // Fine strokes on high-contrast detail (lighthouse/gull/boat), lush washes in calm areas
            let stroke_w = if grad_mag > 45.0 {
                11
            } else if grad_mag > 18.0 {
                16
            } else {
                24
            };
            let priority = 10 + (grad_mag as u32 / 3);
            candidates.push((gx, gy, ci, priority, tangent_deg, stroke_w));
        }
    }

    if candidates.is_empty() {
        return Err("no sampleable pixels found in image".to_string());
    }

    // Deterministic hash-shuffled stratified selection (zero aliasing stripes!)
    // Sort by deterministic hash mixed with edge priority so contours & smooth fills both look organic.
    let mut scored: Vec<(u64, usize)> = candidates
        .iter()
        .enumerate()
        .map(|(i, &(gx, gy, _, priority, _, _))| {
            let mut h = (gx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ (gy as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
                ^ (i as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
            h ^= h >> 30;
            h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
            h ^= h >> 27;
            // Edge pixels get a gentle priority boost so fine subjects (lighthouse, gull, boat) stay crisp
            let boosted = (h & 0xFFFF_FFFF) / (1 + (priority as u64).min(24) / 6);
            (boosted, i)
        })
        .collect();
    scored.sort_unstable_by_key(|&(score, _)| score);

    let limit = max_dots.min(candidates.len()).max(200.min(candidates.len()));
    let mut xs = Vec::with_capacity(limit);
    let mut ys = Vec::with_capacity(limit);
    let mut cs = Vec::with_capacity(limit);
    let mut angles = Vec::with_capacity(limit);
    let mut widths = Vec::with_capacity(limit);
    let mut lengths = Vec::with_capacity(limit);

    let mut hash_state: u32 = 0x811c_9dc5;
    let mut next_jitter = || -> f32 {
        hash_state = hash_state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((hash_state >> 16) as f32 / 65535.0) - 0.5
    };

    let sx = target_w as f32 / gw as f32;
    let sy = target_h as f32 / gh as f32;

    // Draw broader washes first, finer contour strokes on top for authentic painterly layering!
    let mut chosen: Vec<usize> = scored.into_iter().take(limit).map(|(_, idx)| idx).collect();
    chosen.sort_unstable_by(|&a, &b| candidates[b].5.cmp(&candidates[a].5));

    for idx in chosen {
        let (gx, gy, ci, _, angle_deg, stroke_w) = candidates[idx];
        let x = ((gx as f32 + 0.5 + next_jitter() * 0.85) * sx)
            .round()
            .clamp(2.0, (target_w - 2) as f32) as u32;
        let y = ((gy as f32 + 0.5 + next_jitter() * 0.85) * sy)
            .round()
            .clamp(2.0, (target_h - 2) as f32) as u32;
        xs.push(x);
        ys.push(y);
        cs.push(ci);
        angles.push(angle_deg.rem_euclid(180));
        widths.push(stroke_w);
        lengths.push((stroke_w * 3 / 4).max(8));
    }

    Ok(json!({
        "picture": picture_name,
        "width": target_w,
        "height": target_h,
        "painted": 0.48,
        "palette": palette_hex,
        "x": xs,
        "y": ys,
        "c": cs,
        "a": angles,
        "w": widths,
        "rl": lengths,
    }))
}

/// Result of decomposing an image (optionally with a CoreML / Qwen foreground alpha cutout)
/// into Brushwork painterly layers + optional anatomical wing bone rigging.
#[derive(Debug, Clone)]
pub struct BrushworkLayerDecomposition {
    pub env_painting: Option<Value>,
    pub subject_painting: Value,
    pub used_coreml_cutout: bool,
    pub has_wing_rig: bool,
    pub subject_dots: usize,
    pub env_dots: usize,
}

/// Decompose an image into two distinct painterly Brushwork layers (`env` background/atmosphere
/// and `subject` foreground focal strokes). When `cutout_png` is supplied (e.g. lifted via
/// macOS CoreML `VNGenerateForegroundInstanceMaskRequest` or Qwen layered decomposition),
/// the foreground subject is sampled cleanly from the lifted alpha cutout, tight-cropped,
/// enhanced with per-dot Sobel brushstroke orientation (`a`), and tagged with anatomical
/// `parts` (`["body", "left_wing", "right_wing"]`) when bilateral winged geometry is detected.
pub fn image_to_brushwork_layers_with_cutout(
    img_bytes: &[u8],
    cutout_png: Option<&[u8]>,
    stem: &str,
    max_total_dots: usize,
) -> Result<BrushworkLayerDecomposition, String> {
    let img = image::load_from_memory(img_bytes)
        .map_err(|e| format!("decode image for Brushwork layer decomposition: {e}"))?;

    if let Some(cut_bytes) = cutout_png {
        if let Ok(cut_img) = image::load_from_memory(cut_bytes) {
            return decompose_from_coreml_cutout(&img, &cut_img, stem, max_total_dots);
        }
    }

    let (env_val, subj_val) = decompose_heuristic(&img, stem, max_total_dots)?;
    let subject_dots = subj_val
        .get("x")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let env_dots = env_val
        .get("x")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    Ok(BrushworkLayerDecomposition {
        env_painting: Some(env_val),
        subject_painting: subj_val,
        used_coreml_cutout: false,
        has_wing_rig: false,
        subject_dots,
        env_dots,
    })
}

/// Backward-compatible heuristic decomposition helper returning `(env, subject)`.
pub fn image_to_brushwork_layers(
    img_bytes: &[u8],
    stem: &str,
    max_total_dots: usize,
) -> Result<(Value, Value), String> {
    let img = image::load_from_memory(img_bytes)
        .map_err(|e| format!("decode image for Brushwork layer decomposition: {e}"))?;
    decompose_heuristic(&img, stem, max_total_dots)
}

fn decompose_from_coreml_cutout(
    orig_img: &image::DynamicImage,
    cut_img: &image::DynamicImage,
    stem: &str,
    max_total_dots: usize,
) -> Result<BrushworkLayerDecomposition, String> {
    let rgba = cut_img.to_rgba8();
    let (cw, ch) = rgba.dimensions();
    if cw == 0 || ch == 0 {
        return Err("CoreML cutout image is empty".to_string());
    }

    // 1. Find tight bounding box of CoreML-lifted foreground pixels (alpha >= 48)
    let mut min_x = cw;
    let mut min_y = ch;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut fg_count = 0u64;
    for y in 0..ch {
        for x in 0..cw {
            let p = rgba.get_pixel(x, y);
            if p[3] >= 48 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                fg_count += 1;
            }
        }
    }
    if fg_count < 64 || max_x <= min_x || max_y <= min_y {
        let (env_val, subj_val) = decompose_heuristic(orig_img, stem, max_total_dots)?;
        let subject_dots = subj_val.get("x").and_then(Value::as_array).map_or(0, Vec::len);
        let env_dots = env_val.get("x").and_then(Value::as_array).map_or(0, Vec::len);
        return Ok(BrushworkLayerDecomposition {
            env_painting: Some(env_val),
            subject_painting: subj_val,
            used_coreml_cutout: false,
            has_wing_rig: false,
            subject_dots,
            env_dots,
        });
    }

    let fg_w = (max_x - min_x + 1) as f32;
    let fg_h = (max_y - min_y + 1) as f32;
    let pad_x = ((fg_w * 0.04).round() as u32).max(2);
    let pad_y = ((fg_h * 0.04).round() as u32).max(2);
    let crop_x = min_x.saturating_sub(pad_x);
    let crop_y = min_y.saturating_sub(pad_y);
    let crop_w = ((max_x + 1 + pad_x).min(cw)).saturating_sub(crop_x).max(1);
    let crop_h = ((max_y + 1 + pad_y).min(ch)).saturating_sub(crop_y).max(1);

    let cropped = cut_img.crop_imm(crop_x, crop_y, crop_w, crop_h);
    let fg_aspect = (crop_h as f32 / crop_w.max(1) as f32).clamp(0.35, 1.8);
    let target_w = 640u32;
    let target_h = ((target_w as f32) * fg_aspect).round().max(180.0) as u32;

    // High-resolution sampling grid strictly over the lifted foreground subject
    let grid_w = 340u32;
    let grid_h = ((grid_w as f32) * fg_aspect).round().max(112.0) as u32;
    let grid = cropped
        .resize_exact(grid_w, grid_h, FilterType::Triangle)
        .to_rgba8();

    // Extract a crisp 16-color palette strictly from high-alpha lifted foreground pixels
    // (preserving dark outlines, vibrant cyan/violet wing hues, and crimson accent spots!)
    let mut fg_palette_hex = extract_foreground_palette(&grid, 16);
    if fg_palette_hex.is_empty() {
        fg_palette_hex = extract_palette_from_image(&cropped, 12);
    }
    if fg_palette_hex.is_empty() {
        return Err("lifted foreground subject contains no sampleable colors".to_string());
    }
    let palette_rgb: Vec<[u8; 3]> = fg_palette_hex
        .iter()
        .map(|h| parse_hex_rgb(h).unwrap_or([220, 220, 230]))
        .collect();

    // Check bilateral symmetry to detect winged subjects (butterflies, moths, birds)
    let mut sym_both = 0u64;
    let mut sym_either = 0u64;
    let mut left_wing_px = 0u64;
    let mut right_wing_px = 0u64;
    let mut center_px = 0u64;
    for gy in 0..grid_h {
        for gx in 0..(grid_w / 2) {
            let mx = grid_w - 1 - gx;
            let la = grid.get_pixel(gx, gy)[3] >= 64;
            let ra = grid.get_pixel(mx, gy)[3] >= 64;
            if la && ra {
                sym_both += 1;
            }
            if la || ra {
                sym_either += 1;
            }
        }
        for gx in 0..grid_w {
            if grid.get_pixel(gx, gy)[3] >= 64 {
                let nx = (gx as f32 / grid_w as f32) - 0.5;
                if nx.abs() <= 0.068 {
                    center_px += 1;
                } else if nx < -0.068 {
                    left_wing_px += 1;
                } else {
                    right_wing_px += 1;
                }
            }
        }
    }
    let symmetry_ratio = sym_both as f32 / sym_either.max(1) as f32;
    let width_over_height = fg_w / fg_h.max(1.0);
    let has_wing_rig = width_over_height >= 0.92
        && symmetry_ratio >= 0.52
        && center_px >= 60
        && left_wing_px >= 180
        && right_wing_px >= 180;

    // Collect foreground pixels with Sobel stroke orientation (`a` in 0..179, 255 = flat)
    // and anatomical part index (`0 = body`, `1 = left_wing`, `2 = right_wing`)
    let lum = |gx: i32, gy: i32| -> f32 {
        let x = gx.clamp(0, grid_w as i32 - 1) as u32;
        let y = gy.clamp(0, grid_h as i32 - 1) as u32;
        let p = grid.get_pixel(x, y);
        if p[3] < 40 {
            255.0
        } else {
            0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
        }
    };

    struct FgDot {
        gx: u32,
        gy: u32,
        ci: usize,
        angle: u32,
        part: usize,
        is_contour: bool,
    }
    let mut fg_dots: Vec<FgDot> = Vec::new();
    for gy in 0..grid_h {
        for gx in 0..grid_w {
            let p = grid.get_pixel(gx, gy);
            // Skip transparent exterior and semi-transparent near-white CoreML fringe halos
            if p[3] < 56 {
                continue;
            }
            if p[3] < 190 && p[0] > 235 && p[1] > 235 && p[2] > 235 {
                continue;
            }
            let ci = nearest_palette_index([p[0], p[1], p[2]], &palette_rgb);
            // Compute local gradient; brush stroke runs perpendicular to the gradient
            let ix = gx as i32;
            let iy = gy as i32;
            let gx_sobel = -lum(ix - 1, iy - 1) - 2.0 * lum(ix - 1, iy) - lum(ix - 1, iy + 1)
                + lum(ix + 1, iy - 1)
                + 2.0 * lum(ix + 1, iy)
                + lum(ix + 1, iy + 1);
            let gy_sobel = -lum(ix - 1, iy - 1) - 2.0 * lum(ix, iy - 1) - lum(ix + 1, iy - 1)
                + lum(ix - 1, iy + 1)
                + 2.0 * lum(ix, iy + 1)
                + lum(ix + 1, iy + 1);
            let mag = (gx_sobel * gx_sobel + gy_sobel * gy_sobel).sqrt();
            let angle = if mag > 18.0 {
                // Tangent perpendicular to gradient, mapped to [0, 180)
                let deg = ((-gx_sobel).atan2(gy_sobel).to_degrees()).rem_euclid(180.0);
                (deg.round() as u32).min(179)
            } else {
                255
            };
            let px_lum = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
            let is_contour = mag > 85.0 || (px_lum < 72.0 && p[3] >= 150);

            let nx = (gx as f32 / grid_w as f32) - 0.5;
            let ny = (gy as f32 / grid_h as f32) - 0.5;
            let part = if !has_wing_rig {
                0
            } else if (ny < -0.28 && nx.abs() <= 0.14) || (nx.abs() <= 0.040 && ny <= 0.16) {
                // Head, thorax, abdomen, and twin antennae stay anchored on `body`;
                // full forewings + hindwings articulate cleanly on `left_wing` / `right_wing`.
                0
            } else if nx < 0.0 {
                1
            } else {
                2
            };

            fg_dots.push(FgDot {
                gx,
                gy,
                ci,
                angle,
                part,
                is_contour,
            });
        }
    }

    if fg_dots.is_empty() {
        return Err("no foreground dots remained after CoreML cutout".to_string());
    }

    // Check whether the original background outside the CoreML mask is clean white paper
    let orig_grid = orig_img.resize_exact(160, (160.0 * (orig_img.height() as f32 / orig_img.width().max(1) as f32).clamp(0.35, 1.8)).round().max(64.0) as u32, FilterType::Triangle).to_rgba8();
    let (ogw, ogh) = orig_grid.dimensions();
    let mask_grid = cut_img.resize_exact(ogw, ogh, FilterType::Triangle).to_rgba8();
    let mut bg_total = 0u64;
    let mut bg_white = 0u64;
    let mut bg_pts: Vec<(u32, u32, [u8; 3])> = Vec::new();
    for gy in 0..ogh {
        for gx in 0..ogw {
            let ma = mask_grid.get_pixel(gx, gy)[3];
            if ma < 36 {
                let p = orig_grid.get_pixel(gx, gy);
                bg_total += 1;
                if p[3] < 40 || (p[0] > 235 && p[1] > 235 && p[2] > 235) {
                    bg_white += 1;
                } else {
                    bg_pts.push((gx, gy, [p[0], p[1], p[2]]));
                }
            }
        }
    }
    let background_is_blank_paper = bg_total == 0 || (bg_white as f32 / bg_total as f32) >= 0.78 || bg_pts.len() < 120;

    // Allocate dot budget: if background is clean paper, give ALL dots to the lifted subject!
    let subj_budget = if background_is_blank_paper {
        max_total_dots.max(12000)
    } else {
        (max_total_dots * 72) / 100
    };
    let limit = subj_budget.min(fg_dots.len()).max(200.min(fg_dots.len()));
    let sx = target_w as f32 / grid_w as f32;
    let sy = target_h as f32 / grid_h as f32;

    // 2D blue-noise (Interleaved Gradient Noise + spatial micro-cell stratification) selection.
    // Eliminates the scanline vertical/diagonal moiré striping caused by 1D row-major striding,
    // packing interior shape fills organically like real stipple/dotwork while keeping contours crisp!
    let blue_noise_select = |indices: &[usize], take: usize| -> Vec<usize> {
        if indices.len() <= take {
            return indices.to_vec();
        }
        let ign = |gx: u32, gy: u32| -> f64 {
            let x = gx as f64;
            let y = gy as f64;
            let a = (0.06711056 * x + 0.00583715 * y).fract();
            (52.9829189 * a).fract()
        };
        let cell = ((indices.len() as f64 / take.max(1) as f64).sqrt()).max(1.0);
        let mut bins: BTreeMap<(u32, u32), Vec<(f64, usize)>> = BTreeMap::new();
        for &idx in indices {
            let d = &fg_dots[idx];
            let bx = ((d.gx as f64) / cell).floor() as u32;
            let by = ((d.gy as f64) / cell).floor() as u32;
            bins.entry((bx, by))
                .or_default()
                .push((ign(d.gx, d.gy), idx));
        }
        let mut rounds: Vec<(usize, f64, usize)> = Vec::with_capacity(indices.len());
        for (_, mut list) in bins {
            list.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            for (rank, (score, idx)) in list.into_iter().enumerate() {
                rounds.push((rank, score, idx));
            }
        }
        rounds.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
        });
        rounds.into_iter().take(take).map(|(_, _, idx)| idx).collect()
    };

    // Stratified selection: reserve up to 34% for crisp ink contours/features and 66%+ for lush
    // interior shape fills so faces, hats, and garments read as solid filled shapes rather than
    // sparse outlines.
    let mut contour_indices: Vec<usize> = Vec::new();
    let mut fill_indices: Vec<usize> = Vec::new();
    for (idx, dot) in fg_dots.iter().enumerate() {
        if dot.is_contour {
            contour_indices.push(idx);
        } else {
            fill_indices.push(idx);
        }
    }
    let mut chosen_indices: Vec<usize> = Vec::with_capacity(limit);
    if fg_dots.len() <= limit {
        chosen_indices.extend(0..fg_dots.len());
    } else if contour_indices.is_empty() || fill_indices.is_empty() {
        let all: Vec<usize> = (0..fg_dots.len()).collect();
        chosen_indices = blue_noise_select(&all, limit);
    } else {
        let max_contour = ((limit * 34) / 100).max(1);
        let contour_take = contour_indices.len().min(max_contour);
        let fill_take = (limit - contour_take).min(fill_indices.len());
        let extra_contour = (limit - contour_take - fill_take)
            .min(contour_indices.len().saturating_sub(contour_take));
        chosen_indices.extend(blue_noise_select(&fill_indices, fill_take));
        chosen_indices.extend(blue_noise_select(&contour_indices, contour_take + extra_contour));
        // Paint shape fills first and crisp ink contours on top!
        chosen_indices.sort_by_key(|&idx| (fg_dots[idx].is_contour, idx));
    }

    let mut xs = Vec::with_capacity(chosen_indices.len());
    let mut ys = Vec::with_capacity(chosen_indices.len());
    let mut cs = Vec::with_capacity(chosen_indices.len());
    let mut as_vec = Vec::with_capacity(chosen_indices.len());
    let mut ss_vec = Vec::with_capacity(chosen_indices.len());
    let mut ps = Vec::with_capacity(chosen_indices.len());
    let mut hash_state: u32 = 0x9e37_79b9;
    let mut next_jitter = || -> f32 {
        hash_state = hash_state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((hash_state >> 16) as f32 / 65535.0) - 0.5
    };
    for &idx in &chosen_indices {
        if let Some(dot) = fg_dots.get(idx) {
            let jitter = if dot.is_contour { 0.24 } else { 0.85 };
            let x = ((dot.gx as f32 + 0.5 + next_jitter() * jitter) * sx)
                .round()
                .clamp(2.0, (target_w - 2) as f32) as u32;
            let y = ((dot.gy as f32 + 0.5 + next_jitter() * jitter) * sy)
                .round()
                .clamp(2.0, (target_h - 2) as f32) as u32;
            xs.push(x);
            ys.push(y);
            cs.push(dot.ci);
            as_vec.push(dot.angle);
            // Fuller dabs for interior shape washes, crisp finer marks for dark ink outlines
            ss_vec.push(if dot.is_contour { 0.84 } else { 1.24 });
            ps.push(dot.part);
        }
    }

    let subject_dots = xs.len();
    let mut subj_obj = json!({
        "picture": format!("{stem}.subject"),
        "width": target_w,
        "height": target_h,
        "painted": 0.56,
        "palette": fg_palette_hex,
        "x": xs,
        "y": ys,
        "c": cs,
        "a": as_vec,
        "s": ss_vec,
    });
    if has_wing_rig {
        if let Some(m) = subj_obj.as_object_mut() {
            m.insert("parts".to_string(), json!(["body", "left_wing", "right_wing"]));
            m.insert("p".to_string(), json!(ps));
        }
    }

    let (env_painting, env_dots) = if background_is_blank_paper {
        (None, 0)
    } else {
        let bg_pal_hex = extract_palette_from_image(orig_img, 10);
        let bg_pal_rgb: Vec<[u8; 3]> = bg_pal_hex
            .iter()
            .map(|h| parse_hex_rgb(h).unwrap_or([30, 36, 52]))
            .collect();
        let env_budget = max_total_dots.saturating_sub(subj_budget).max(800);
        let e_limit = env_budget.min(bg_pts.len());
        let e_stride = (bg_pts.len() as f64 / e_limit.max(1) as f64).max(1.0);
        let orig_aspect = (orig_img.height() as f32 / orig_img.width().max(1) as f32).clamp(0.35, 1.8);
        let env_h = ((target_w as f32) * orig_aspect).round().max(180.0) as u32;
        let esx = target_w as f32 / ogw as f32;
        let esy = env_h as f32 / ogh as f32;
        let mut exs = Vec::with_capacity(e_limit);
        let mut eys = Vec::with_capacity(e_limit);
        let mut ecs = Vec::with_capacity(e_limit);
        for i in 0..e_limit {
            let idx = ((i as f64) * e_stride).floor() as usize;
            if let Some(&(gx, gy, rgb)) = bg_pts.get(idx) {
                let ci = nearest_palette_index(rgb, &bg_pal_rgb);
                let x = ((gx as f32 + 0.5 + next_jitter() * 0.9) * esx)
                    .round()
                    .clamp(2.0, (target_w - 2) as f32) as u32;
                let y = ((gy as f32 + 0.5 + next_jitter() * 0.9) * esy)
                    .round()
                    .clamp(2.0, (env_h - 2) as f32) as u32;
                exs.push(x);
                eys.push(y);
                ecs.push(ci);
            }
        }
        let n = exs.len();
        (
            Some(json!({
                "picture": format!("{stem}.env"),
                "width": target_w,
                "height": env_h,
                "painted": 0.42,
                "palette": bg_pal_hex,
                "x": exs,
                "y": eys,
                "c": ecs,
            })),
            n,
        )
    };

    Ok(BrushworkLayerDecomposition {
        env_painting,
        subject_painting: subj_obj,
        used_coreml_cutout: true,
        has_wing_rig,
        subject_dots,
        env_dots,
    })
}

/// Extract a vivid, detail-preserving palette from opaque pixels of a CoreML-lifted cutout
/// (giving extra weight to saturated accent colors like crimson wing spots and dark charcoal ink
/// so subtle hand-drawn details aren't averaged away).
pub fn extract_foreground_palette_from_bytes(cutout_png: &[u8], count: usize) -> Vec<String> {
    let Ok(img) = image::load_from_memory(cutout_png) else {
        return Vec::new();
    };
    let grid = img.resize(220, 220, FilterType::Triangle).to_rgba8();
    extract_foreground_palette(&grid, count)
}

fn extract_foreground_palette(grid: &image::RgbaImage, count: usize) -> Vec<String> {
    #[derive(Default)]
    struct ColorBin {
        r: u64,
        g: u64,
        b: u64,
        n: u64,
        w: f32,
    }
    let mut bins: BTreeMap<(u8, u8, u8), ColorBin> = BTreeMap::new();
    for px in grid.pixels() {
        if px[3] < 80 {
            continue;
        }
        if px[3] < 200 && px[0] > 235 && px[1] > 235 && px[2] > 235 {
            continue;
        }
        let r = px[0];
        let g = px[1];
        let b = px[2];
        let qr = r / 20;
        let qg = g / 20;
        let qb = b / 20;
        let max_c = r.max(g).max(b) as f32;
        let min_c = r.min(g).min(b) as f32;
        let sat = (max_c - min_c) / 255.0;
        let weight = 1.0 + sat * 2.2;
        let e = bins.entry((qr, qg, qb)).or_default();
        e.r += r as u64;
        e.g += g as u64;
        e.b += b as u64;
        e.n += 1;
        e.w += weight;
    }

    let mut ranked: Vec<([u8; 3], f32, f32, u64)> = bins
        .into_values()
        .filter(|e| e.n > 0)
        .map(|e| {
            let rgb = [(e.r / e.n) as u8, (e.g / e.n) as u8, (e.b / e.n) as u8];
            let max_c = rgb[0].max(rgb[1]).max(rgb[2]) as f32;
            let min_c = rgb[0].min(rgb[1]).min(rgb[2]) as f32;
            let sat = (max_c - min_c) / 255.0;
            (rgb, e.w, sat, e.n)
        })
        .collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    // Reserve up to 3 slots for rare high-chroma focal accents (e.g. crimson hindwing spots,
    // golden thorax stripes) and dark ink outlines so small hand-drawn details never wash out.
    let accent_slots = if count >= 12 { 3 } else { 0 };
    let base_target = count.saturating_sub(accent_slots);

    let mut chosen: Vec<[u8; 3]> = Vec::new();
    let is_far = |rgb: [u8; 3], list: &[[u8; 3]], min_dist_sq: i32| -> bool {
        !list.iter().any(|c| {
            let dr = rgb[0] as i32 - c[0] as i32;
            let dg = rgb[1] as i32 - c[1] as i32;
            let db = rgb[2] as i32 - c[2] as i32;
            dr * dr + dg * dg + db * db < min_dist_sq
        })
    };

    for (rgb, _, _, _) in &ranked {
        if is_far(*rgb, &chosen, 34 * 34) {
            chosen.push(*rgb);
            if chosen.len() >= base_target {
                break;
            }
        }
    }

    // Add high-chroma distinct accents (minimum 12 pixels so single-pixel JPEG noise is ignored)
    let mut accents: Vec<([u8; 3], f32)> = ranked
        .iter()
        .filter(|(_, _, sat, n)| *sat >= 0.42 && *n >= 12)
        .map(|(rgb, _, sat, n)| (*rgb, *sat * (*n as f32).sqrt()))
        .collect();
    accents.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    for (rgb, _) in &accents {
        if chosen.len() >= count {
            break;
        }
        if is_far(*rgb, &chosen, 55 * 55) {
            chosen.push(*rgb);
        }
    }

    // Ensure a crisp dark ink color is present if the sketch has dark linework
    if chosen.len() < count {
        if let Some((dark_rgb, _, _, _)) = ranked
            .iter()
            .filter(|(rgb, _, _, n)| *n >= 20 && rgb[0] < 75 && rgb[1] < 75 && rgb[2] < 75)
            .min_by_key(|(rgb, _, _, _)| rgb[0] as u32 + rgb[1] as u32 + rgb[2] as u32)
        {
            if is_far(*dark_rgb, &chosen, 30 * 30) {
                chosen.push(*dark_rgb);
            }
        }
    }

    if chosen.len() < count {
        for (rgb, _, _, _) in &ranked {
            if !chosen.contains(rgb) {
                chosen.push(*rgb);
                if chosen.len() >= count {
                    break;
                }
            }
        }
    }
    chosen
        .into_iter()
        .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
        .collect()
}

fn decompose_heuristic(
    img: &image::DynamicImage,
    stem: &str,
    max_total_dots: usize,
) -> Result<(Value, Value), String> {
    let palette_hex = extract_palette_from_image(img, 12);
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
        // 2D blue-noise cell selection (zero scanline striping)
        let ign = |gx: u32, gy: u32| -> f64 {
            let a = (0.06711056 * gx as f64 + 0.00583715 * gy as f64).fract();
            (52.9829189 * a).fract()
        };
        let cell = ((pts.len() as f64 / limit.max(1) as f64).sqrt()).max(1.0);
        let mut bins: BTreeMap<(u32, u32), Vec<(f64, usize)>> = BTreeMap::new();
        for (i, &(gx, gy, _)) in pts.iter().enumerate() {
            let bx = ((gx as f64) / cell).floor() as u32;
            let by = ((gy as f64) / cell).floor() as u32;
            bins.entry((bx, by)).or_default().push((ign(gx, gy), i));
        }
        let mut rounds: Vec<(usize, f64, usize)> = Vec::with_capacity(pts.len());
        for (_, mut list) in bins {
            list.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            for (rank, (score, idx)) in list.into_iter().enumerate() {
                rounds.push((rank, score, idx));
            }
        }
        rounds.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
        });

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
        for (_, _, idx) in rounds.into_iter().take(limit) {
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
            "painted": 0.52,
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
    if !clean.is_ascii() || clean.len() < 6 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blue_noise_brushwork_fill_is_dense_and_isotropic() {
        // Synthesize a clean rounded-blob illustration on warm paper if no external proof image is passed
        let proof_in = std::env::var("DOTWORK_PROOF_INPUT").ok();
        let bytes = if let Some(ref p) = proof_in {
            std::fs::read(p).expect("read DOTWORK_PROOF_INPUT")
        } else {
            let mut img = image::RgbaImage::from_pixel(320, 320, image::Rgba([248, 244, 232, 255]));
            for y in 0..320u32 {
                for x in 0..320u32 {
                    let dx = x as f32 - 160.0;
                    let dy = y as f32 - 160.0;
                    let r = (dx * dx + dy * dy).sqrt();
                    if r < 95.0 {
                        let shade = if r > 86.0 {
                            [54, 42, 36, 255]
                        } else {
                            [236, 178, 92, 255]
                        };
                        img.put_pixel(x, y, image::Rgba(shade));
                    }
                }
            }
            let mut out = Vec::new();
            image::DynamicImage::ImageRgba8(img)
                .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
                .unwrap();
            out
        };

        let (env_val, subj_val) =
            image_to_brushwork_layers(&bytes, "proof", 18_000).expect("decompose");
        let subj_x = subj_val["x"].as_array().expect("subject x");
        let subj_y = subj_val["y"].as_array().expect("subject y");
        let subj_c = subj_val["c"].as_array().expect("subject c");
        assert!(
            subj_x.len() >= 1_500,
            "expected lush subject fill, got only {} dots",
            subj_x.len()
        );
        assert_eq!(subj_x.len(), subj_y.len());
        assert_eq!(subj_x.len(), subj_c.len());

        // Optional visual proof dump (never written during normal CI runs)
        if let Ok(proof_out) = std::env::var("DOTWORK_PROOF_OUTPUT") {
            let w = subj_val["width"].as_u64().unwrap_or(640) as u32;
            let h = subj_val["height"].as_u64().unwrap_or(640) as u32;
            let mut canvas = image::RgbaImage::from_pixel(w, h, image::Rgba([247, 242, 231, 255]));
            let draw_layer = |canvas: &mut image::RgbaImage, layer: &Value, radius: i32| {
                let pal: Vec<[u8; 3]> = layer["palette"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().and_then(parse_hex_rgb))
                    .collect();
                let xs = layer["x"].as_array().map(Vec::as_slice).unwrap_or(&[]);
                let ys = layer["y"].as_array().map(Vec::as_slice).unwrap_or(&[]);
                let cs = layer["c"].as_array().map(Vec::as_slice).unwrap_or(&[]);
                let ss = layer["s"].as_array();
                for i in 0..xs.len() {
                    let cx = xs[i].as_u64().unwrap_or(0) as i32;
                    let cy = ys[i].as_u64().unwrap_or(0) as i32;
                    let ci = cs[i].as_u64().unwrap_or(0) as usize;
                    let rgb = pal.get(ci).copied().unwrap_or([80, 60, 40]);
                    let scale = ss
                        .and_then(|arr| arr.get(i))
                        .and_then(Value::as_f64)
                        .unwrap_or(1.0);
                    let r = ((radius as f64) * scale).round().max(1.0) as i32;
                    for dy in -r..=r {
                        for dx in -r..=r {
                            if dx * dx + dy * dy <= r * r {
                                let px = cx + dx;
                                let py = cy + dy;
                                if px >= 0 && py >= 0 && (px as u32) < w && (py as u32) < h {
                                    canvas.put_pixel(
                                        px as u32,
                                        py as u32,
                                        image::Rgba([rgb[0], rgb[1], rgb[2], 255]),
                                    );
                                }
                            }
                        }
                    }
                }
            };
            draw_layer(&mut canvas, &env_val, 3);
            draw_layer(&mut canvas, &subj_val, 3);
            image::DynamicImage::ImageRgba8(canvas)
                .save(&proof_out)
                .expect("save DOTWORK_PROOF_OUTPUT");
        }
    }
}

