//! Pluggable Vision / ML provider abstraction for `dotwork-server`.
//!
//! - On **macOS** (embedded Tauri desktop app or local macOS server): uses native Apple Vision /
//!   CoreML (`VNGenerateForegroundInstanceMaskRequest`) for on-device foreground cutout + alpha mask
//!   with zero cloud latency.
//! - On **Linux / cloud web servers** (or when configured explicitly): uses the **Qwen** adapter
//!   (`fal-ai/qwen-image-layered` via `FAL_KEY`, Replicate `qwen/qwen-image-layered` via
//!   `REPLICATE_API_TOKEN`, or a custom HTTP endpoint via `DOTWORK_VISION_URL`).

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VisionOp {
    Cutout,
    Decompose,
}

impl VisionOp {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "decompose" | "layers" | "layered" => Self::Decompose,
            _ => Self::Cutout,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisionLayerOutput {
    pub id: String,
    pub label: String,
    pub mime_type: String,
    #[serde(skip_serializing)]
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct VisionResult {
    pub provider: String,
    pub mask_png: Option<Vec<u8>>,
    pub cutout_png: Option<Vec<u8>>,
    pub layers: Vec<VisionLayerOutput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisionCapabilities {
    pub ready: bool,
    pub provider: String,
    pub coreml_available: bool,
    pub qwen_available: bool,
    pub ops: Vec<String>,
}

pub type VisionFuture<'a> = Pin<Box<dyn Future<Output = Result<VisionResult, String>> + Send + 'a>>;

pub trait VisionProvider: Send + Sync {
    fn capabilities(&self) -> VisionCapabilities;
    fn run<'a>(&'a self, op: VisionOp, image_bytes: &'a [u8]) -> VisionFuture<'a>;
}

/// Auto-selecting Vision provider: uses native macOS CoreML/Vision when running on macOS
/// (unless `DOTWORK_VISION_PROVIDER=qwen` is forced), and Qwen cloud adapters on web servers.
pub struct AutoVisionProvider {
    http: reqwest::Client,
    override_provider: Option<String>,
    fal_key: Option<String>,
    replicate_token: Option<String>,
    custom_url: Option<String>,
    vision_bin: Option<PathBuf>,
}

impl AutoVisionProvider {
    pub fn from_env() -> Arc<Self> {
        let env_non_empty = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        let vision_bin = detect_macos_vision_helper();
        Arc::new(Self {
            http: reqwest::Client::new(),
            override_provider: env_non_empty("DOTWORK_VISION_PROVIDER"),
            fal_key: env_non_empty("FAL_KEY"),
            replicate_token: env_non_empty("REPLICATE_API_TOKEN"),
            custom_url: env_non_empty("DOTWORK_VISION_URL"),
            vision_bin,
        })
    }

    fn qwen_ready(&self) -> bool {
        self.fal_key.is_some() || self.replicate_token.is_some() || self.custom_url.is_some()
    }

    fn coreml_ready(&self) -> bool {
        cfg!(target_os = "macos") && (self.vision_bin.is_some() || which_swift())
    }

    fn active_provider_name(&self) -> String {
        if let Some(ref forced) = self.override_provider {
            let lower = forced.to_ascii_lowercase();
            if lower.contains("qwen") && self.qwen_ready() {
                return self.qwen_label();
            }
            if lower.contains("coreml") && self.coreml_ready() {
                return "macos-coreml-vision".to_string();
            }
        }
        if self.coreml_ready() {
            return "macos-coreml-vision".to_string();
        }
        if self.qwen_ready() {
            return self.qwen_label();
        }
        "none".to_string()
    }

    fn qwen_label(&self) -> String {
        if self.custom_url.is_some() {
            "qwen-remote-http".to_string()
        } else if self.fal_key.is_some() {
            "fal-qwen-image-layered".to_string()
        } else if self.replicate_token.is_some() {
            "replicate-qwen-image-layered".to_string()
        } else {
            "none".to_string()
        }
    }
}

impl VisionProvider for AutoVisionProvider {
    fn capabilities(&self) -> VisionCapabilities {
        let coreml_available = self.coreml_ready();
        let qwen_available = self.qwen_ready();
        let provider = self.active_provider_name();
        let mut ops = Vec::new();
        if coreml_available || qwen_available {
            ops.push("cutout".to_string());
        }
        if qwen_available || coreml_available {
            ops.push("decompose".to_string());
        }
        VisionCapabilities {
            ready: provider != "none",
            provider,
            coreml_available,
            qwen_available,
            ops,
        }
    }

    fn run<'a>(&'a self, op: VisionOp, image_bytes: &'a [u8]) -> VisionFuture<'a> {
        Box::pin(async move {
            let force_qwen = self
                .override_provider
                .as_deref()
                .is_some_and(|p| p.to_ascii_lowercase().contains("qwen"));

            if (op == VisionOp::Decompose || force_qwen) && self.qwen_ready() {
                return self.run_qwen(op, image_bytes).await;
            }
            if self.coreml_ready() {
                return self.run_macos_coreml(image_bytes).await;
            }
            if self.qwen_ready() {
                return self.run_qwen(op, image_bytes).await;
            }
            Err("No Vision provider is configured. On macOS, ensure Swift/CoreML Vision is available; on Linux/cloud servers, set FAL_KEY, REPLICATE_API_TOKEN, or DOTWORK_VISION_URL for Qwen.".to_string())
        })
    }
}

impl AutoVisionProvider {
    async fn run_macos_coreml(&self, image_bytes: &[u8]) -> Result<VisionResult, String> {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = image_bytes;
            Err("CoreML Vision is only available on macOS.".to_string())
        }

        #[cfg(target_os = "macos")]
        {
            let bin = match &self.vision_bin {
                Some(path) if path.is_file() => path.clone(),
                _ => ensure_compiled_macos_vision_helper().await?,
            };
            let td = std::env::temp_dir().join(format!(
                "dotwork-vision-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            tokio::fs::create_dir_all(&td)
                .await
                .map_err(|e| format!("create temp dir: {e}"))?;
            let in_path = td.join("input.png");
            let mask_path = td.join("mask.png");
            let cutout_path = td.join("cutout.png");
            tokio::fs::write(&in_path, image_bytes)
                .await
                .map_err(|e| format!("write input image: {e}"))?;

            let output = tokio::process::Command::new(&bin)
                .arg(&in_path)
                .arg(&mask_path)
                .arg(&cutout_path)
                .output()
                .await
                .map_err(|e| format!("run CoreML Vision helper: {e}"))?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let _ = tokio::fs::remove_dir_all(&td).await;
                return Err(format!("CoreML Vision cutout failed: {}", stderr.trim()));
            }

            let mask_png = tokio::fs::read(&mask_path).await.ok();
            let cutout_png = tokio::fs::read(&cutout_path).await.ok();
            let _ = tokio::fs::remove_dir_all(&td).await;

            if mask_png.is_none() && cutout_png.is_none() {
                return Err("CoreML Vision produced no mask or cutout output.".to_string());
            }
            let mut layers = Vec::new();
            if let Some(ref c) = cutout_png {
                layers.push(VisionLayerOutput {
                    id: "foreground".to_string(),
                    label: "Foreground Subject".to_string(),
                    mime_type: "image/png".to_string(),
                    bytes: c.clone(),
                });
            }
            Ok(VisionResult {
                provider: "macos-coreml-vision".to_string(),
                mask_png,
                cutout_png,
                layers,
            })
        }
    }

    async fn run_qwen(&self, op: VisionOp, image_bytes: &[u8]) -> Result<VisionResult, String> {
        let data_uri = format!("data:image/png;base64,{}", B64.encode(image_bytes));

        if let Some(ref url) = self.custom_url {
            let resp = self
                .http
                .post(url)
                .json(&json!({
                    "op": match op { VisionOp::Cutout => "cutout", VisionOp::Decompose => "decompose" },
                    "image": data_uri,
                }))
                .send()
                .await
                .map_err(|e| format!("Qwen remote vision request failed: {e}"))?;
            let body: Value = resp
                .json()
                .await
                .map_err(|e| format!("Qwen remote vision JSON decode failed: {e}"))?;
            let decode_b64 = |key: &str| {
                body.get(key)
                    .and_then(Value::as_str)
                    .map(|s| s.split(',').next_back().unwrap_or(s))
                    .and_then(|s| B64.decode(s).ok())
            };
            return Ok(VisionResult {
                provider: "qwen-remote-http".to_string(),
                mask_png: decode_b64("maskPng").or_else(|| decode_b64("maskDataUrl")),
                cutout_png: decode_b64("cutoutPng").or_else(|| decode_b64("cutoutDataUrl")),
                layers: Vec::new(),
            });
        }

        if let Some(ref fal_key) = self.fal_key {
            let resp = self
                .http
                .post("https://fal.run/fal-ai/qwen-image-layered")
                .header("Authorization", format!("Key {fal_key}"))
                .json(&json!({
                    "image_url": data_uri,
                    "num_layers": if op == VisionOp::Cutout { 2 } else { 5 },
                }))
                .send()
                .await
                .map_err(|e| format!("fal.ai Qwen-Image-Layered request failed: {e}"))?;
            if !resp.status().is_success() {
                let status = resp.status();
                let txt = resp.text().await.unwrap_or_default();
                return Err(format!("fal.ai Qwen-Image-Layered returned {status}: {txt}"));
            }
            let body: Value = resp.json().await.map_err(|e| e.to_string())?;
            let mut layers = Vec::new();
            if let Some(arr) = body.get("images").and_then(Value::as_array) {
                for (i, item) in arr.iter().enumerate() {
                    if let Some(url) = item.get("url").and_then(Value::as_str) {
                        if let Ok(r) = self.http.get(url).send().await {
                            if let Ok(bytes) = r.bytes().await {
                                layers.push(VisionLayerOutput {
                                    id: format!("layer-{}", i + 1),
                                    label: format!("Layer {}", i + 1),
                                    mime_type: "image/png".to_string(),
                                    bytes: bytes.to_vec(),
                                });
                            }
                        }
                    }
                }
            }
            let cutout_png = layers.last().map(|l| l.bytes.clone());
            return Ok(VisionResult {
                provider: "fal-qwen-image-layered".to_string(),
                mask_png: None,
                cutout_png,
                layers,
            });
        }

        if let Some(ref rep_token) = self.replicate_token {
            let resp = self
                .http
                .post("https://api.replicate.com/v1/models/qwen/qwen-image-layered/predictions")
                .header("Authorization", format!("Bearer {rep_token}"))
                .header("Prefer", "wait=60")
                .json(&json!({
                    "input": {
                        "image": data_uri,
                        "num_layers": if op == VisionOp::Cutout { 2 } else { 5 },
                    }
                }))
                .send()
                .await
                .map_err(|e| format!("Replicate Qwen-Image-Layered request failed: {e}"))?;
            if !resp.status().is_success() {
                let status = resp.status();
                let txt = resp.text().await.unwrap_or_default();
                return Err(format!("Replicate Qwen-Image-Layered returned {status}: {txt}"));
            }
            let body: Value = resp.json().await.map_err(|e| e.to_string())?;
            let mut layers = Vec::new();
            if let Some(arr) = body.get("output").and_then(Value::as_array) {
                for (i, item) in arr.iter().enumerate() {
                    if let Some(url) = item.as_str() {
                        if let Ok(r) = self.http.get(url).send().await {
                            if let Ok(bytes) = r.bytes().await {
                                layers.push(VisionLayerOutput {
                                    id: format!("layer-{}", i + 1),
                                    label: format!("Layer {}", i + 1),
                                    mime_type: "image/png".to_string(),
                                    bytes: bytes.to_vec(),
                                });
                            }
                        }
                    }
                }
            }
            let cutout_png = layers.last().map(|l| l.bytes.clone());
            return Ok(VisionResult {
                provider: "replicate-qwen-image-layered".to_string(),
                mask_png: None,
                cutout_png,
                layers,
            });
        }

        Err("No Qwen provider credentials found (set FAL_KEY, REPLICATE_API_TOKEN, or DOTWORK_VISION_URL).".to_string())
    }
}

fn detect_macos_vision_helper() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    if let Ok(path) = std::env::var("DOTWORK_VISION_BIN") {
        let p = PathBuf::from(path);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let cached = PathBuf::from(home).join("Library/Caches/Dotwork/vision-cutout-v2");
        if cached.is_file() {
            return Some(cached);
        }
    }
    None
}

fn which_swift() -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    std::path::Path::new("/usr/bin/swiftc").is_file()
}

#[cfg(target_os = "macos")]
async fn ensure_compiled_macos_vision_helper() -> Result<PathBuf, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::OnceLock;
    static COMPILE_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

    let home = std::env::var("HOME").map_err(|_| "HOME env not set".to_string())?;
    let cache_dir = PathBuf::from(home).join("Library/Caches/Dotwork");
    tokio::fs::create_dir_all(&cache_dir)
        .await
        .map_err(|e| format!("create cache dir: {e}"))?;
    let bin_path = cache_dir.join("vision-cutout-v2");
    if bin_path.is_file() {
        return Ok(bin_path);
    }

    let _guard = COMPILE_LOCK
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await;
    if bin_path.is_file() {
        return Ok(bin_path);
    }

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let swift_src = cache_dir.join(format!("vision-cutout-v2.{pid}.{seq}.swift"));
    let tmp_bin = cache_dir.join(format!("vision-cutout-v2.{pid}.{seq}.tmp"));
    let code = r#"
import Foundation
import Vision
import CoreImage

guard CommandLine.arguments.count >= 4 else {
    fputs("Usage: vision-cutout <input> <mask.png> <cutout.png>\n", stderr)
    exit(2)
}
let inURL = URL(fileURLWithPath: CommandLine.arguments[1])
let maskURL = URL(fileURLWithPath: CommandLine.arguments[2])
let cutoutURL = URL(fileURLWithPath: CommandLine.arguments[3])

guard let orig = CIImage(contentsOf: inURL) else {
    fputs("Could not open input image\n", stderr)
    exit(1)
}
let handler = VNImageRequestHandler(ciImage: orig, options: [:])
let req = VNGenerateForegroundInstanceMaskRequest()
do {
    try handler.perform([req])
    guard let obs = req.results?.first else {
        fputs("No foreground subject detected\n", stderr)
        exit(1)
    }
    let maskBuf = try obs.generateScaledMaskForImage(forInstances: obs.allInstances, from: handler)
    let maskImg = CIImage(cvPixelBuffer: maskBuf).cropped(to: orig.extent)
    let ctx = CIContext()
    let cs = CGColorSpaceCreateDeviceRGB()
    try ctx.writePNGRepresentation(of: maskImg, to: maskURL, format: .RGBA8, colorSpace: cs)
    let cutout = orig.applyingFilter("CIBlendWithMask", parameters: [
        kCIInputBackgroundImageKey: CIImage.empty(),
        kCIInputMaskImageKey: maskImg,
    ]).cropped(to: orig.extent)
    try ctx.writePNGRepresentation(of: cutout, to: cutoutURL, format: .RGBA8, colorSpace: cs)
} catch {
    fputs("Vision error: \(error)\n", stderr)
    exit(1)
}
"#;
    tokio::fs::write(&swift_src, code)
        .await
        .map_err(|e| format!("write Swift Vision helper: {e}"))?;
    let mut cmd = tokio::process::Command::new("/usr/bin/swiftc");
    if std::env::var_os("DEVELOPER_DIR").is_none()
        && std::path::Path::new("/Applications/Xcode.app/Contents/Developer").is_dir()
    {
        cmd.env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer");
    }
    let output = cmd
        .arg("-O")
        .arg(&swift_src)
        .arg("-o")
        .arg(&tmp_bin)
        .output()
        .await
        .map_err(|e| format!("compile CoreML Vision helper: {e}"))?;
    let _ = tokio::fs::remove_file(&swift_src).await;
    if !output.status.success() {
        let _ = tokio::fs::remove_file(&tmp_bin).await;
        return Err(format!(
            "swiftc failed compiling Vision helper: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    tokio::fs::rename(&tmp_bin, &bin_path)
        .await
        .map_err(|e| format!("install CoreML Vision helper: {e}"))?;
    Ok(bin_path)
}
