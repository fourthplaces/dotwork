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
    local_qwen_bin: Option<PathBuf>,
}

impl AutoVisionProvider {
    pub fn from_env() -> Arc<Self> {
        let env_non_empty = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        let vision_bin = detect_macos_vision_helper();
        let local_qwen_bin = detect_macos_local_qwen_bin();
        Arc::new(Self {
            http: reqwest::Client::new(),
            override_provider: env_non_empty("DOTWORK_VISION_PROVIDER"),
            fal_key: env_non_empty("FAL_KEY"),
            replicate_token: env_non_empty("REPLICATE_API_TOKEN"),
            custom_url: env_non_empty("DOTWORK_VISION_URL"),
            vision_bin,
            local_qwen_bin,
        })
    }

    fn local_qwen_ready(&self) -> bool {
        cfg!(target_os = "macos")
            && self
                .local_qwen_bin
                .as_ref()
                .is_some_and(|p| p.is_file())
    }

    fn cloud_qwen_ready(&self) -> bool {
        self.fal_key.is_some() || self.replicate_token.is_some() || self.custom_url.is_some()
    }

    fn qwen_ready(&self) -> bool {
        self.local_qwen_ready() || self.cloud_qwen_ready()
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
        if self.local_qwen_ready() {
            return "macos-mlx-qwen-image-layered".to_string();
        }
        if self.coreml_ready() {
            return "macos-coreml-vision".to_string();
        }
        if self.cloud_qwen_ready() {
            return self.qwen_label();
        }
        "none".to_string()
    }

    fn qwen_label(&self) -> String {
        if self.local_qwen_ready() {
            "macos-mlx-qwen-image-layered".to_string()
        } else if self.custom_url.is_some() {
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
            let forced = self
                .override_provider
                .as_deref()
                .map(|p| p.to_ascii_lowercase());
            let force_coreml = forced.as_deref().is_some_and(|p| p.contains("coreml"));
            let force_qwen = forced.as_deref().is_some_and(|p| p.contains("qwen"));

            if op == VisionOp::Decompose && !force_coreml {
                if self.local_qwen_ready() {
                    return self.run_local_macos_qwen(op, image_bytes).await;
                }
                if self.cloud_qwen_ready() {
                    return self.run_qwen(op, image_bytes).await;
                }
            }
            if force_qwen {
                if self.local_qwen_ready() {
                    return self.run_local_macos_qwen(op, image_bytes).await;
                }
                if self.cloud_qwen_ready() {
                    return self.run_qwen(op, image_bytes).await;
                }
            }
            if self.coreml_ready() {
                return self.run_macos_coreml(op, image_bytes).await;
            }
            if self.cloud_qwen_ready() {
                return self.run_qwen(op, image_bytes).await;
            }
            Err("No Vision provider is configured. On macOS, install QwenImageCLI (MLX) or CoreML Vision; on Linux/cloud servers, set FAL_KEY, REPLICATE_API_TOKEN, or DOTWORK_VISION_URL for Qwen.".to_string())
        })
    }
}

impl AutoVisionProvider {
    async fn run_local_macos_qwen(
        &self,
        op: VisionOp,
        image_bytes: &[u8],
    ) -> Result<VisionResult, String> {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (op, image_bytes);
            Err("Local macOS MLX Qwen-Image-Layered is only available on macOS.".to_string())
        }

        #[cfg(target_os = "macos")]
        {
            let bin = self
                .local_qwen_bin
                .clone()
                .filter(|p| p.is_file())
                .ok_or_else(|| "Local macOS QwenImageCLI binary not found.".to_string())?;
            let bin_dir = bin
                .parent()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            let td = std::env::temp_dir().join(format!(
                "dotwork-qwen-mlx-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            let out_dir = td.join("layers");
            tokio::fs::create_dir_all(&out_dir)
                .await
                .map_err(|e| format!("create temp dir: {e}"))?;
            let in_path = td.join("input.png");
            tokio::fs::write(&in_path, image_bytes)
                .await
                .map_err(|e| format!("write input image: {e}"))?;

            let num_layers = if op == VisionOp::Cutout { "2" } else { "5" };
            let out_base = out_dir.join("layer.png");
            let output = tokio::process::Command::new(&bin)
                .current_dir(&bin_dir)
                .args([
                    "--model",
                    "Qwen/Qwen-Image-Layered",
                    "--layered",
                    "--layered-image",
                ])
                .arg(&in_path)
                .args([
                    "--layered-layers",
                    num_layers,
                    "--layered-resolution",
                    "640",
                    "--steps",
                    "20",
                    "--quant-bits",
                    "8",
                    "--gpu-cache-limit",
                    "24gb",
                    "--clear-cache-between-stages",
                    "--seed",
                    "42",
                    "-o",
                ])
                .arg(&out_base)
                .output()
                .await
                .map_err(|e| format!("run local macOS QwenImageCLI: {e}"))?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let stdout = String::from_utf8_lossy(&output.stdout);
                let _ = tokio::fs::remove_dir_all(&td).await;
                return Err(format!(
                    "Local macOS Qwen-Image-Layered failed: {} {}",
                    stderr.trim(),
                    stdout.trim()
                ));
            }

            let mut files: Vec<(String, PathBuf)> = Vec::new();
            if let Ok(mut rd) = tokio::fs::read_dir(&out_dir).await {
                while let Ok(Some(entry)) = rd.next_entry().await {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.to_ascii_lowercase().ends_with(".png") {
                        files.push((name, entry.path()));
                    }
                }
            }
            files.sort_by(|a, b| a.0.cmp(&b.0));

            let mut layers = Vec::new();
            for (idx, (_name, path)) in files.into_iter().enumerate() {
                if let Ok(bytes) = tokio::fs::read(&path).await {
                    if !bytes.is_empty() {
                        layers.push(VisionLayerOutput {
                            id: format!("layer-{}", idx + 1),
                            label: format!("Layer {}", idx + 1),
                            mime_type: "image/png".to_string(),
                            bytes,
                        });
                    }
                }
            }
            let _ = tokio::fs::remove_dir_all(&td).await;

            if layers.is_empty() {
                return Err("Local macOS Qwen-Image-Layered produced no PNG layers.".to_string());
            }
            let cutout_png = layers.last().map(|l| l.bytes.clone());
            Ok(VisionResult {
                provider: "macos-mlx-qwen-image-layered".to_string(),
                mask_png: None,
                cutout_png,
                layers,
            })
        }
    }

    async fn run_macos_coreml(
        &self,
        op: VisionOp,
        image_bytes: &[u8],
    ) -> Result<VisionResult, String> {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (op, image_bytes);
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
            let layers_dir = td.join("layers");
            tokio::fs::write(&in_path, image_bytes)
                .await
                .map_err(|e| format!("write input image: {e}"))?;

            let mut cmd = tokio::process::Command::new(&bin);
            cmd.arg(&in_path).arg(&mask_path).arg(&cutout_path);
            if op == VisionOp::Decompose {
                tokio::fs::create_dir_all(&layers_dir)
                    .await
                    .map_err(|e| format!("create layers dir: {e}"))?;
                cmd.arg(&layers_dir);
            }

            let output = cmd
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

            let mut layers = Vec::new();
            if op == VisionOp::Decompose {
                if let Ok(bg_bytes) = tokio::fs::read(layers_dir.join("background.png")).await {
                    if !bg_bytes.is_empty() {
                        layers.push(VisionLayerOutput {
                            id: "layer-backdrop".to_string(),
                            label: "Atmosphere Backdrop".to_string(),
                            mime_type: "image/png".to_string(),
                            bytes: bg_bytes,
                        });
                    }
                }
                let mut instance_files: Vec<(String, PathBuf)> = Vec::new();
                if let Ok(mut rd) = tokio::fs::read_dir(&layers_dir).await {
                    while let Ok(Some(entry)) = rd.next_entry().await {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with("instance-") && name.ends_with(".png") {
                            instance_files.push((name, entry.path()));
                        }
                    }
                }
                instance_files.sort_by(|a, b| a.0.cmp(&b.0));
                for (i, (_name, path)) in instance_files.into_iter().enumerate() {
                    if let Ok(bytes) = tokio::fs::read(&path).await {
                        if !bytes.is_empty() {
                            layers.push(VisionLayerOutput {
                                id: format!("layer-instance-{}", i + 1),
                                label: format!("Foreground Subject {}", i + 1),
                                mime_type: "image/png".to_string(),
                                bytes,
                            });
                        }
                    }
                }
            }

            let _ = tokio::fs::remove_dir_all(&td).await;

            if mask_png.is_none() && cutout_png.is_none() && layers.is_empty() {
                return Err("CoreML Vision produced no mask or cutout output.".to_string());
            }
            if layers.is_empty() {
                if let Some(ref c) = cutout_png {
                    layers.push(VisionLayerOutput {
                        id: "foreground".to_string(),
                        label: "Foreground Subject".to_string(),
                        mime_type: "image/png".to_string(),
                        bytes: c.clone(),
                    });
                }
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

fn detect_macos_local_qwen_bin() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    if let Ok(path) = std::env::var("DOTWORK_QWEN_LOCAL_BIN") {
        let p = PathBuf::from(path);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let cached = PathBuf::from(home).join("Library/Caches/Dotwork/qwen-image-cli/QwenImageCLI");
        if cached.is_file() {
            return Some(cached);
        }
    }
    None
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
        let cached = PathBuf::from(home).join("Library/Caches/Dotwork/vision-decompose-v4");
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
    const CODE: &str = r#"
import Foundation
import Vision
import CoreImage
import CoreVideo

guard CommandLine.arguments.count >= 4 else {
    fputs("Usage: vision-decompose <input> <mask.png> <cutout.png> [layers_dir]\n", stderr)
    exit(2)
}
let inURL = URL(fileURLWithPath: CommandLine.arguments[1])
let maskURL = URL(fileURLWithPath: CommandLine.arguments[2])
let cutoutURL = URL(fileURLWithPath: CommandLine.arguments[3])
let layersDirURL: URL? = CommandLine.arguments.count >= 5
    ? URL(fileURLWithPath: CommandLine.arguments[4], isDirectory: true)
    : nil

guard let orig = CIImage(contentsOf: inURL) else {
    fputs("Could not open input image\n", stderr)
    exit(1)
}

func measureMask(_ buf: CVPixelBuffer) -> (area: Int, bottomY: Double) {
    CVPixelBufferLockBaseAddress(buf, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(buf, .readOnly) }
    let w = CVPixelBufferGetWidth(buf)
    let h = CVPixelBufferGetHeight(buf)
    let bpr = CVPixelBufferGetBytesPerRow(buf)
    guard let base = CVPixelBufferGetBaseAddress(buf), w > 0, h > 0 else {
        return (0, 0.5)
    }
    let fmt = CVPixelBufferGetPixelFormatType(buf)
    var count = 0
    var maxY = 0
    let step = max(1, min(w, h) / 160)
    if fmt == kCVPixelFormatType_OneComponent32Float {
        for y in stride(from: 0, to: h, by: step) {
            let row = base.advanced(by: y * bpr).assumingMemoryBound(to: Float32.self)
            for x in stride(from: 0, to: w, by: step) {
                if row[x] > 0.35 {
                    count += 1
                    if y > maxY { maxY = y }
                }
            }
        }
    } else if fmt == kCVPixelFormatType_OneComponent8 {
        for y in stride(from: 0, to: h, by: step) {
            let row = base.advanced(by: y * bpr).assumingMemoryBound(to: UInt8.self)
            for x in stride(from: 0, to: w, by: step) {
                if row[x] > 90 {
                    count += 1
                    if y > maxY { maxY = y }
                }
            }
        }
    } else {
        return (100, 0.5)
    }
    return (count, Double(maxY) / Double(max(1, h)))
}

func writeBackgroundPlate(_ orig: CIImage, combinedMask: CIImage, to url: URL, ctx: CIContext, cs: CGColorSpace) throws {
    // Slightly dilate foreground mask by 3px so dark subject outlines don't ring the inpainted backdrop
    let dilatedMask = combinedMask
        .applyingFilter("CIMorphologyMaximum", parameters: [kCIInputRadiusKey: 3.0])
        .cropped(to: orig.extent)
    let invMask = dilatedMask.applyingFilter("CIColorInvert").cropped(to: orig.extent)
    let bgClean = orig.applyingFilter("CIBlendWithMask", parameters: [
        kCIInputBackgroundImageKey: CIImage.empty(),
        kCIInputMaskImageKey: invMask,
    ]).cropped(to: orig.extent)
    let diag = max(orig.extent.width, orig.extent.height)
    let softAmbient = orig
        .clampedToExtent()
        .applyingGaussianBlur(sigma: max(18.0, diag * 0.06))
        .cropped(to: orig.extent)
    let bgSpreadXL = bgClean
        .applyingGaussianBlur(sigma: max(16.0, diag * 0.042))
        .cropped(to: orig.extent)
    let bgSpreadLarge = bgClean
        .applyingGaussianBlur(sigma: max(8.0, diag * 0.020))
        .cropped(to: orig.extent)
    let bgSpreadMid = bgClean
        .applyingGaussianBlur(sigma: max(3.5, diag * 0.008))
        .cropped(to: orig.extent)
    let bgPlate = bgClean
        .composited(over: bgSpreadMid
            .composited(over: bgSpreadLarge
                .composited(over: bgSpreadXL
                    .composited(over: softAmbient))))
        .cropped(to: orig.extent)
    try ctx.writePNGRepresentation(of: bgPlate, to: url, format: .RGBA8, colorSpace: cs)
}

let ctx = CIContext()
let cs = CGColorSpaceCreateDeviceRGB()
let handler = VNImageRequestHandler(ciImage: orig, options: [:])
let instReq = VNGenerateForegroundInstanceMaskRequest()

do {
    try handler.perform([instReq])
    if let obs = instReq.results?.first, !obs.allInstances.isEmpty {
        let maskBuf = try obs.generateScaledMaskForImage(forInstances: obs.allInstances, from: handler)
        let maskImg = CIImage(cvPixelBuffer: maskBuf).cropped(to: orig.extent)
        try ctx.writePNGRepresentation(of: maskImg, to: maskURL, format: .RGBA8, colorSpace: cs)
        let cutout = orig.applyingFilter("CIBlendWithMask", parameters: [
            kCIInputBackgroundImageKey: CIImage.empty(),
            kCIInputMaskImageKey: maskImg,
        ]).cropped(to: orig.extent)
        try ctx.writePNGRepresentation(of: cutout, to: cutoutURL, format: .RGBA8, colorSpace: cs)

        if let dir = layersDirURL {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            try writeBackgroundPlate(orig, combinedMask: maskImg, to: dir.appendingPathComponent("background.png"), ctx: ctx, cs: cs)

            var instances: [(id: Int, area: Int, bottomY: Double, image: CIImage)] = []
            for inst in obs.allInstances {
                if let instBuf = try? obs.generateScaledMaskForImage(
                    forInstances: IndexSet(integer: inst),
                    from: handler
                ) {
                    let stats = measureMask(instBuf)
                    if stats.area < 12 { continue }
                    let instMask = CIImage(cvPixelBuffer: instBuf).cropped(to: orig.extent)
                    let instCutout = orig.applyingFilter("CIBlendWithMask", parameters: [
                        kCIInputBackgroundImageKey: CIImage.empty(),
                        kCIInputMaskImageKey: instMask,
                    ]).cropped(to: orig.extent)
                    instances.append((id: inst, area: stats.area, bottomY: stats.bottomY, image: instCutout))
                }
            }
            let topInstances = instances
                .sorted { $0.area > $1.area }
                .prefix(6)
                .sorted { $0.bottomY < $1.bottomY }
            for (i, item) in topInstances.enumerated() {
                let fname = String(format: "instance-%02d.png", i + 1)
                try ctx.writePNGRepresentation(
                    of: item.image,
                    to: dir.appendingPathComponent(fname),
                    format: .RGBA8,
                    colorSpace: cs
                )
            }
        }
        exit(0)
    }

    // Fallback for soft painterly full-bleed landscapes where foreground-instance detection returns
    // zero hard instances: use Apple Vision's neural objectness saliency heatmap!
    let salReq = VNGenerateObjectnessBasedSaliencyImageRequest()
    try handler.perform([salReq])
    guard let salObs = salReq.results?.first else {
        fputs("No foreground subject or salient region detected\n", stderr)
        exit(1)
    }
    let rawSal = CIImage(cvPixelBuffer: salObs.pixelBuffer)
    let sx = orig.extent.width / max(1.0, rawSal.extent.width)
    let sy = orig.extent.height / max(1.0, rawSal.extent.height)
    let scaledSal = rawSal
        .transformed(by: CGAffineTransform(scaleX: sx, y: sy))
        .cropped(to: orig.extent)
    // Crisp soft-edged neural mask from objectness saliency (contrast boost around 0.42)
    let maskImg = scaledSal
        .applyingFilter("CIColorMatrix", parameters: [
            "inputRVector": CIVector(x: 4.5, y: 0, z: 0, w: 0),
            "inputGVector": CIVector(x: 4.5, y: 0, z: 0, w: 0),
            "inputBVector": CIVector(x: 4.5, y: 0, z: 0, w: 0),
            "inputBiasVector": CIVector(x: -1.6, y: -1.6, z: -1.6, w: 0),
        ])
        .applyingFilter("CIColorClamp")
        .cropped(to: orig.extent)
    try ctx.writePNGRepresentation(of: maskImg, to: maskURL, format: .RGBA8, colorSpace: cs)
    let cutout = orig.applyingFilter("CIBlendWithMask", parameters: [
        kCIInputBackgroundImageKey: CIImage.empty(),
        kCIInputMaskImageKey: maskImg,
    ]).cropped(to: orig.extent)
    try ctx.writePNGRepresentation(of: cutout, to: cutoutURL, format: .RGBA8, colorSpace: cs)
    if let dir = layersDirURL {
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        try writeBackgroundPlate(orig, combinedMask: maskImg, to: dir.appendingPathComponent("background.png"), ctx: ctx, cs: cs)
        try ctx.writePNGRepresentation(
            of: cutout,
            to: dir.appendingPathComponent("instance-01.png"),
            format: .RGBA8,
            colorSpace: cs
        )
    }
} catch {
    fputs("Vision error: \(error)\n", stderr)
    exit(1)
}
"#;
    crate::native_preview::compile_cached_swift_helper("vision-decompose-v4", CODE, &[]).await
}
