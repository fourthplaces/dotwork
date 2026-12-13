//! Server-side LLM Designer provider for `dotwork-server`.
//!
//! Keeps API keys (`GEMINI_API_KEY` / `GOOGLE_API_KEY` / `ANTHROPIC_API_KEY`) strictly on the
//! server side and supports vision-capable turns (base64 PNG canvas frames + current interface
//! params/roles/scenes) returning bounded, safe JSON patches applied to the active session.

use std::collections::BTreeMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignerModelOption {
    /// Canonical model spec accepted by `modelOverride` / `workerModels`, e.g. `"gemini:gemini-2.5-flash"`.
    pub id: String,
    pub provider: String,
    pub model: String,
    pub label: String,
    /// `"smart"` or `"fast"`.
    pub tier: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignerCapabilities {
    pub ready: bool,
    pub provider: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fast_model: String,
    pub has_gemini: bool,
    pub has_anthropic: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub available_models: Vec<DesignerModelOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DesignerPatch {
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub set_params: Map<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub set_roles: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_scene: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire_cue: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DesignerTurnInput {
    pub prompt: String,
    pub frames_base64: Vec<String>,
    pub design_name: String,
    pub interface: Value,
    pub current_params: Map<String, Value>,
    pub current_roles: BTreeMap<String, String>,
    pub current_scene: Option<String>,
    pub studio_focus: Option<Value>,
    pub awareness: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct DesignerTurnOutput {
    pub provider: String,
    pub model: String,
    pub reply: String,
    pub patch: DesignerPatch,
}

#[derive(Debug, Clone)]
pub struct VisionImageInput {
    pub mime_type: String,
    pub data_base64: String,
}

pub type DesignerFuture<'a> = Pin<Box<dyn Future<Output = Result<DesignerTurnOutput, String>> + Send + 'a>>;
pub type VisionJsonFuture<'a> = Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>>;
pub type VisionTextFuture<'a> = Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>>;
pub type GenerateImageFuture<'a> = Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + Send + 'a>>;
pub type TokenDeltaCallback = Arc<dyn Fn(&str) + Send + Sync>;

pub trait DesignerProvider: Send + Sync {
    fn capabilities(&self) -> DesignerCapabilities;
    fn turn<'a>(&'a self, input: &'a DesignerTurnInput) -> DesignerFuture<'a>;

    /// Generic multimodal Vision-LLM JSON helper available to any registered `EngineSynthesizer`.
    /// Keeps `dotwork-server` completely engine-agnostic while letting engines request structured
    /// visual art direction, scene decomposition, or layout interpretation.
    fn vision_json<'a>(
        &'a self,
        _system_prompt: &'a str,
        _user_prompt: &'a str,
        _images: &'a [VisionImageInput],
    ) -> VisionJsonFuture<'a> {
        Box::pin(async { Err("Vision JSON is not supported by this provider.".to_string()) })
    }

    /// Streaming variant of `vision_json`: invokes `on_delta` with incremental text chunks as the
    /// model generates them so Studio can live-patch `.pc` edits onto the canvas while streaming,
    /// then parses and returns the final JSON value. Defaults to `vision_json` for mock/batch providers.
    fn vision_json_stream<'a>(
        &'a self,
        system_prompt: &'a str,
        user_prompt: &'a str,
        images: &'a [VisionImageInput],
        _on_delta: TokenDeltaCallback,
    ) -> VisionJsonFuture<'a> {
        self.vision_json(system_prompt, user_prompt, images)
    }

    /// Raw-text streaming variant supporting hybrid Fast Lane (`@edit`/`@append` + raw ```pc) AND
    /// JSON tool calls on the exact same stream without forcing JSON-only MIME types.
    fn vision_text_stream<'a>(
        &'a self,
        system_prompt: &'a str,
        user_prompt: &'a str,
        images: &'a [VisionImageInput],
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        Box::pin(async move {
            let v = self
                .vision_json_stream(system_prompt, user_prompt, images, on_delta)
                .await?;
            serde_json::to_string(&v).map_err(|e| e.to_string())
        })
    }

    /// Low-latency fast-tier text stream for parallel worker fan-out (e.g. `gemini-2.5-flash-lite`
    /// or `claude-haiku-4-5`), falling back to `vision_text_stream` for mock/custom providers.
    fn fast_text_stream<'a>(
        &'a self,
        system_prompt: &'a str,
        user_prompt: &'a str,
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        self.vision_text_stream(system_prompt, user_prompt, &[], on_delta)
    }

    /// Name of the fast-tier model used by [`Self::fast_text_stream`] (for telemetry/receipts).
    fn fast_model(&self) -> String {
        self.capabilities().model
    }

    /// Model-parameterized streaming entry point for parallel multi-model swarm runs (`separate_versions`,
    /// `divide_and_conquer`, `explore_variations`). When `model_override` is `None` or empty, routes to
    /// [`Self::fast_text_stream`] (if `fast`) or [`Self::vision_text_stream`] (otherwise).
    fn text_stream_with_model<'a>(
        &'a self,
        system_prompt: &'a str,
        user_prompt: &'a str,
        _model_override: Option<&'a str>,
        fast: bool,
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        if fast {
            self.fast_text_stream(system_prompt, user_prompt, on_delta)
        } else {
            self.vision_text_stream(system_prompt, user_prompt, &[], on_delta)
        }
    }

    /// Opportunistically pre-warm up to `count` fast-tier worker slots (e.g. idle local
    /// `claude` CLI `--input-format stream-json` processes while the Shotgun Architect is still
    /// planning, eliminating ~2s Node.js cold-start latency when slices dispatch).
    fn prewarm_fast_workers(&self, _count: usize) {}

    /// Generic image-conditioned illustration generator (e.g. turning rough doodles/sketches into
    /// full-color painted illustrations while preserving silhouette and layout).
    fn generate_image<'a>(
        &'a self,
        _prompt: &'a str,
        _reference_images: &'a [VisionImageInput],
    ) -> GenerateImageFuture<'a> {
        Box::pin(async { Err("Image generation is not supported by this provider.".to_string()) })
    }

    /// Reference-conditioned RASTER edit: applies `prompt` to `reference_images[0]` with a real
    /// image model and returns encoded raster bytes (PNG/JPEG/WebP). Unlike [`Self::generate_image`]
    /// it must never fall back to vector/SVG illustration; providers without a raster editor fail.
    fn edit_image<'a>(
        &'a self,
        _prompt: &'a str,
        _reference_images: &'a [VisionImageInput],
    ) -> GenerateImageFuture<'a> {
        Box::pin(async {
            Err("Reference-conditioned raster image editing is not supported by this provider."
                .to_string())
        })
    }
}

/// Default Gemini raster image models tried in order when `DOTWORK_IMAGE_MODEL` is not pinned.
const GEMINI_IMAGE_FALLBACK_MODELS: [&str; 2] = [
    "gemini-2.0-flash-preview-image-generation",
    "gemini-2.0-flash-exp-image-generation",
];

/// Gemini image models to try: an explicitly pinned `DOTWORK_IMAGE_MODEL` is used alone (no
/// silent substitution); otherwise the configured default followed by the legacy fallbacks.
fn gemini_image_model_candidates(configured: &str, explicit: bool) -> Vec<String> {
    let configured = configured.trim();
    let mut out: Vec<String> = Vec::new();
    if !configured.is_empty() {
        out.push(configured.to_string());
    }
    if !explicit || out.is_empty() {
        for m in GEMINI_IMAGE_FALLBACK_MODELS {
            if !out.iter().any(|e| e == m) {
                out.push(m.to_string());
            }
        }
    }
    out
}

/// Sniff encoded raster bytes; `None` for SVG, text, or anything not a decodable raster format.
fn sniff_raster_mime(bytes: &[u8]) -> Option<&'static str> {
    match image::guess_format(bytes).ok()? {
        image::ImageFormat::Png => Some("image/png"),
        image::ImageFormat::Jpeg => Some("image/jpeg"),
        image::ImageFormat::WebP => Some("image/webp"),
        _ => None,
    }
}

/// First inline raster image in a Gemini `generateContent` response body.
fn extract_gemini_inline_raster(body: &Value) -> Option<Vec<u8>> {
    use base64::engine::general_purpose::STANDARD as B64;
    use base64::Engine as _;

    let parts = body.pointer("/candidates/0/content/parts")?.as_array()?;
    parts.iter().find_map(|part| {
        let inline = part.get("inlineData").or_else(|| part.get("inline_data"))?;
        let mime = inline
            .get("mimeType")
            .or_else(|| inline.get("mime_type"))
            .and_then(Value::as_str)
            .unwrap_or("image/png");
        if !mime.to_ascii_lowercase().starts_with("image/") {
            return None;
        }
        let bytes = B64.decode(inline.get("data")?.as_str()?).ok()?;
        sniff_raster_mime(&bytes).map(|_| bytes)
    })
}

#[derive(Debug, Clone)]
struct ResolvedLlmConfig {
    provider: String,
    model: String,
    fast_model: String,
    api_key: String,
    gemini_key: Option<String>,
    anthropic_key: Option<String>,
    claude_bin: Option<PathBuf>,
    codex_bin: Option<PathBuf>,
    apple_foundation_available: bool,
    image_model: String,
    has_gemini: bool,
    has_anthropic: bool,
}

fn local_agent_bridges_enabled() -> bool {
    if read_env_or_dotenv("DOTWORK_DISABLE_LOCAL_CLI")
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    {
        return false;
    }
    if read_env_or_dotenv("DOTWORK_ENABLE_LOCAL_CLI")
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        || std::env::var("DOTWORK_MAGIC_DROP_INPUT")
            .ok()
            .is_some_and(|v| !v.trim().is_empty())
    {
        return true;
    }
    // Keep fast deterministic `cargo test` binaries from spawning external agent CLIs by default.
    if let Ok(exe) = std::env::current_exe() {
        let s = exe.to_string_lossy();
        if s.contains("/target/debug/deps/") || s.contains("/target/release/deps/") {
            return false;
        }
    }
    true
}

fn find_local_cli_binary(name: &str) -> Option<PathBuf> {
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let mut extras = vec![
        PathBuf::from("/opt/homebrew/bin").join(name),
        PathBuf::from("/usr/local/bin").join(name),
    ];
    if let Ok(home) = std::env::var("HOME") {
        let h = PathBuf::from(home);
        extras.insert(0, h.join(".local/bin").join(name));
        extras.push(h.join(".npm-global/bin").join(name));
        extras.push(h.join(".volta/bin").join(name));
    }
    extras.into_iter().find(|p| p.is_file())
}

fn detect_apple_foundation_available() -> bool {
    #[cfg(target_os = "macos")]
    {
        if !local_agent_bridges_enabled() {
            return false;
        }
        // Apple FoundationModels requires macOS 26+ (Tahoe). Check once via sw_vers.
        static IS_MACOS_26_PLUS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let supported_os = *IS_MACOS_26_PLUS.get_or_init(|| {
            std::process::Command::new("/usr/bin/sw_vers")
                .arg("-productVersion")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .and_then(|v| v.trim().split('.').next()?.parse::<u32>().ok())
                .is_some_and(|major| major >= 26)
        });
        if !supported_os {
            return false;
        }
        if let Ok(home) = std::env::var("HOME") {
            let cached = PathBuf::from(home).join("Library/Caches/Dotwork/apple-foundation-v1");
            if cached.is_file() {
                return true;
            }
        }
        std::path::Path::new("/usr/bin/swiftc").is_file()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

fn dotenv_candidate_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    paths.push(PathBuf::from(".env"));
    if let Ok(home) = std::env::var("HOME") {
        let home_dir = PathBuf::from(home);
        paths.push(
            home_dir
                .join("Library")
                .join("Application Support")
                .join("Dotwork Desktop")
                .join(".env"),
        );
        paths.push(home_dir.join(".dotwork").join(".env"));
        paths.push(home_dir.join(".env"));
    }
    paths
}

fn parse_dotenv_value(contents: &str, key: &str) -> Option<String> {
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").map(str::trim).unwrap_or(line);
        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        if lhs.trim() != key {
            continue;
        }
        let val = rhs.trim();
        let unquoted = if (val.starts_with('"') && val.ends_with('"') && val.len() >= 2)
            || (val.starts_with('\'') && val.ends_with('\'') && val.len() >= 2)
        {
            &val[1..val.len() - 1]
        } else {
            val.split(" #").next().unwrap_or(val).trim()
        };
        if !unquoted.trim().is_empty() {
            return Some(unquoted.trim().to_string());
        }
    }
    None
}

fn read_env_or_dotenv(key: &str) -> Option<String> {
    if let Ok(v) = std::env::var(key) {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    for path in dotenv_candidate_paths() {
        if let Ok(contents) = std::fs::read_to_string(&path) {
            if let Some(found) = parse_dotenv_value(&contents, key) {
                return Some(found);
            }
        }
    }
    None
}

impl ResolvedLlmConfig {
    fn load(allow_local_bridges: bool) -> Self {
        let pref = read_env_or_dotenv("DESIGNER_PROVIDER")
            .unwrap_or_else(|| "auto".to_string())
            .to_ascii_lowercase();
        let gemini_key =
            read_env_or_dotenv("GEMINI_API_KEY").or_else(|| read_env_or_dotenv("GOOGLE_API_KEY"));
        let anthropic_key = read_env_or_dotenv("ANTHROPIC_API_KEY");
        let allow_local = allow_local_bridges && local_agent_bridges_enabled();
        let claude_bin = if allow_local {
            find_local_cli_binary("claude")
        } else {
            None
        };
        let codex_bin = if allow_local {
            find_local_cli_binary("codex")
        } else {
            None
        };
        let apple_foundation_available = allow_local && detect_apple_foundation_available();
        let has_gemini = gemini_key.is_some();
        let has_anthropic = anthropic_key.is_some() || claude_bin.is_some();

        let (provider, api_key) = match pref.as_str() {
            "gemini" if gemini_key.is_some() => ("gemini".to_string(), gemini_key.clone().unwrap()),
            "anthropic" if anthropic_key.is_some() => {
                ("anthropic".to_string(), anthropic_key.clone().unwrap())
            }
            "claude-cli" | "claude" if claude_bin.is_some() => {
                ("claude-cli".to_string(), String::new())
            }
            "codex-cli" | "codex" if codex_bin.is_some() => {
                ("codex-cli".to_string(), String::new())
            }
            "apple" | "apple-foundation" if apple_foundation_available => {
                ("apple-foundation".to_string(), String::new())
            }
            _ => {
                if let Some(k) = gemini_key.clone() {
                    ("gemini".to_string(), k)
                } else if let Some(k) = anthropic_key.clone() {
                    ("anthropic".to_string(), k)
                } else if claude_bin.is_some() {
                    ("claude-cli".to_string(), String::new())
                } else if codex_bin.is_some() {
                    ("codex-cli".to_string(), String::new())
                } else if apple_foundation_available {
                    ("apple-foundation".to_string(), String::new())
                } else {
                    ("none".to_string(), String::new())
                }
            }
        };

        let model = read_env_or_dotenv("DESIGNER_MODEL").unwrap_or_else(|| match provider.as_str() {
            "gemini" => "gemini-2.5-flash".to_string(),
            "anthropic" => "claude-sonnet-4-20250514".to_string(),
            "claude-cli" => "haiku".to_string(),
            "codex-cli" => "default".to_string(),
            "apple-foundation" => "apple-on-device".to_string(),
            _ => String::new(),
        });
        let fast_model = read_env_or_dotenv("DOTWORK_FAST_MODEL").unwrap_or_else(|| match provider.as_str() {
            "gemini" => "gemini-2.5-flash-lite".to_string(),
            "anthropic" => "claude-haiku-4-5".to_string(),
            "claude-cli" => "haiku".to_string(),
            _ => model.clone(),
        });
        let image_model = read_env_or_dotenv("DOTWORK_IMAGE_MODEL")
            .unwrap_or_else(|| "gemini-2.5-flash-image".to_string());

        Self {
            provider,
            model,
            fast_model,
            api_key,
            gemini_key,
            anthropic_key,
            claude_bin,
            codex_bin,
            apple_foundation_available,
            image_model,
            has_gemini,
            has_anthropic,
        }
    }

    fn is_ready(&self) -> bool {
        match self.provider.as_str() {
            "gemini" | "anthropic" => !self.api_key.is_empty(),
            "claude-cli" => self.claude_bin.is_some(),
            "codex-cli" => self.codex_bin.is_some(),
            "apple-foundation" => self.apple_foundation_available,
            _ => false,
        }
    }

    /// Enumerate all configured, callable provider/model pairs for Studio's multi-model Run Settings.
    fn available_models(&self) -> Vec<DesignerModelOption> {
        let mut out: Vec<DesignerModelOption> = Vec::new();
        let mut push = |provider: &str, model: &str, label: &str, tier: &str| {
            let m = model.trim();
            if m.is_empty() {
                return;
            }
            let id = format!("{provider}:{m}");
            if out.iter().any(|existing| existing.id == id) {
                return;
            }
            out.push(DesignerModelOption {
                id,
                provider: provider.to_string(),
                model: m.to_string(),
                label: label.to_string(),
                tier: tier.to_string(),
            });
        };

        // Put the currently active default smart & fast models first so pickers highlight them.
        if self.is_ready() {
            let smart_label = format!("{} (default)", self.model);
            push(&self.provider, &self.model, &smart_label, "smart");
            if !self.fast_model.is_empty() && self.fast_model != self.model {
                let fast_label = format!("{} (fast)", self.fast_model);
                push(&self.provider, &self.fast_model, &fast_label, "fast");
            }
        }

        if self.gemini_key.is_some() {
            push("gemini", "gemini-2.5-flash", "Gemini 2.5 Flash", "smart");
            push("gemini", "gemini-2.5-flash-lite", "Gemini 2.5 Flash Lite", "fast");
            push("gemini", "gemini-2.5-pro", "Gemini 2.5 Pro", "smart");
        }
        if self.anthropic_key.is_some() {
            push("anthropic", "claude-sonnet-4-20250514", "Claude Sonnet 4", "smart");
            push("anthropic", "claude-haiku-4-5", "Claude Haiku 4.5", "fast");
        }
        if self.claude_bin.is_some() {
            push("claude-cli", "sonnet", "Claude CLI · Sonnet", "smart");
            push("claude-cli", "haiku", "Claude CLI · Haiku", "fast");
            push("claude-cli", "opus", "Claude CLI · Opus", "smart");
        }
        if self.codex_bin.is_some() {
            push("codex-cli", "default", "Codex CLI", "smart");
        }
        if self.apple_foundation_available {
            push("apple-foundation", "apple-on-device", "Apple On-Device", "fast");
        }
        out
    }

    /// Resolve a per-call `"provider:model"` or bare `"model"` override against currently configured
    /// credentials/binaries. Fails closed if the requested provider is unavailable.
    fn with_model_override(&self, spec: &str) -> Result<Self, String> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Ok(self.clone());
        }
        let (raw_provider, raw_model) = match trimmed.split_once(':') {
            Some((p, m)) => (Some(p.trim().to_ascii_lowercase()), m.trim()),
            None => (None, trimmed),
        };
        if raw_model.is_empty() {
            return Err(format!("Invalid model override \"{spec}\": missing model name."));
        }
        let target_provider = match raw_provider.as_deref() {
            Some("gemini") => "gemini".to_string(),
            Some("anthropic") => "anthropic".to_string(),
            Some("claude-cli") | Some("claude") => "claude-cli".to_string(),
            Some("codex-cli") | Some("codex") => "codex-cli".to_string(),
            Some("apple") | Some("apple-foundation") => "apple-foundation".to_string(),
            Some(other) => {
                return Err(format!("Unsupported provider \"{other}\" in model override \"{spec}\"."));
            }
            None => {
                let lower = raw_model.to_ascii_lowercase();
                if lower.starts_with("gemini-") {
                    "gemini".to_string()
                } else if lower.starts_with("claude-") {
                    if self.anthropic_key.is_some() {
                        "anthropic".to_string()
                    } else if self.claude_bin.is_some() {
                        "claude-cli".to_string()
                    } else {
                        "anthropic".to_string()
                    }
                } else if matches!(lower.as_str(), "haiku" | "sonnet" | "opus") {
                    "claude-cli".to_string()
                } else if lower.starts_with("apple-") {
                    "apple-foundation".to_string()
                } else {
                    self.provider.clone()
                }
            }
        };

        let mut next = self.clone();
        next.provider = target_provider.clone();
        next.model = raw_model.to_string();
        next.fast_model = raw_model.to_string();
        match target_provider.as_str() {
            "gemini" => {
                let Some(key) = self.gemini_key.clone() else {
                    return Err(format!(
                        "Model override \"{spec}\" requires GEMINI_API_KEY / GOOGLE_API_KEY."
                    ));
                };
                next.api_key = key;
            }
            "anthropic" => {
                let Some(key) = self.anthropic_key.clone() else {
                    return Err(format!(
                        "Model override \"{spec}\" requires ANTHROPIC_API_KEY."
                    ));
                };
                next.api_key = key;
            }
            "claude-cli" => {
                if self.claude_bin.is_none() {
                    return Err(format!(
                        "Model override \"{spec}\" requires a local `claude` CLI binary."
                    ));
                }
                next.api_key.clear();
            }
            "codex-cli" => {
                if self.codex_bin.is_none() {
                    return Err(format!(
                        "Model override \"{spec}\" requires a local `codex` CLI binary."
                    ));
                }
                next.api_key.clear();
            }
            "apple-foundation" => {
                if !self.apple_foundation_available {
                    return Err(format!(
                        "Model override \"{spec}\" requires Apple Intelligence on macOS 26+."
                    ));
                }
                next.api_key.clear();
            }
            other => {
                return Err(format!("Unsupported provider \"{other}\" in model override \"{spec}\"."));
            }
        }
        Ok(next)
    }
}

const MAX_CLAUDE_STANDBY_POOL: usize = 6;

struct StandbyClaudeWorker {
    bin: PathBuf,
    model: String,
    /// `Some(hash)` when spawned with `--system-prompt`, or `None` for a model-only generic
    /// warm worker (pre-warmed for Shotgun parallel fan-out so any worker hits the pool at 0ms).
    system_hash: Option<u64>,
    child: tokio::process::Child,
    spawned_at: std::time::Instant,
}

fn hash_system_prompt(system: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in system.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub struct LlmDesignerProvider {
    http: reqwest::Client,
    allow_local_bridges: bool,
    claude_standby: Arc<parking_lot::Mutex<Vec<StandbyClaudeWorker>>>,
}

impl LlmDesignerProvider {
    pub fn from_env() -> Arc<Self> {
        Arc::new(Self {
            http: reqwest::Client::new(),
            allow_local_bridges: true,
            claude_standby: Arc::new(parking_lot::Mutex::new(Vec::new())),
        })
    }

    /// Cloud-only provider for remote/hosted `dotwork-server` deployments:
    /// never spawns local CLI subprocesses (`claude`/`codex`) or macOS Apple Foundation helpers,
    /// using only server-configured cloud API keys (`GEMINI_API_KEY`, `ANTHROPIC_API_KEY`).
    pub fn from_env_remote() -> Arc<Self> {
        Arc::new(Self {
            http: reqwest::Client::new(),
            allow_local_bridges: false,
            claude_standby: Arc::new(parking_lot::Mutex::new(Vec::new())),
        })
    }

    fn resolve(&self) -> ResolvedLlmConfig {
        ResolvedLlmConfig::load(self.allow_local_bridges)
    }

    /// Returns `(child, needs_inline_system)`:
    /// - Exact `(bin, model, Some(sys_hash))` match -> `(child, false)` (system prompt already set)
    /// - Generic model-only `(bin, model, None)` match -> `(child, true)` (caller prepends system
    ///   prompt in the stdin user message for 0ms warm-pool hit across parallel Shotgun workers!)
    /// - Cold miss -> spawns a fresh worker with `--system-prompt`.
    fn take_or_spawn_claude_worker(
        &self,
        bin: &PathBuf,
        model: &str,
        system: &str,
    ) -> Result<(tokio::process::Child, bool), String> {
        let sys_hash = hash_system_prompt(system);
        let warm = {
            let mut pool = self.claude_standby.lock();
            // Evict expired or exited workers first.
            pool.retain_mut(|w| {
                w.spawned_at.elapsed() < std::time::Duration::from_secs(180)
                    && matches!(w.child.try_wait(), Ok(None))
            });
            // Prefer exact system-prompt match, then generic model-only warm worker.
            let idx = pool
                .iter()
                .position(|w| {
                    w.bin == *bin && w.model == model && w.system_hash == Some(sys_hash)
                })
                .or_else(|| {
                    pool.iter()
                        .position(|w| w.bin == *bin && w.model == model && w.system_hash.is_none())
                });
            idx.map(|i| {
                let w = pool.remove(i);
                (w.child, w.system_hash.is_none())
            })
        };
        let (child, needs_inline_system) = match warm {
            Some(pair) => pair,
            None => (spawn_claude_stream_worker(bin, model, system)?, false),
        };
        // Eagerly replenish one standby worker in the background if the pool is empty so the next
        // turn skips CLI cold-start completely with zero stale history.
        if self.claude_standby.lock().is_empty() {
            let standby_arc = Arc::clone(&self.claude_standby);
            let next_bin = bin.clone();
            let next_model = model.to_string();
            let next_system = system.to_string();
            tokio::spawn(async move {
                if let Ok(next_child) =
                    spawn_claude_stream_worker(&next_bin, &next_model, &next_system)
                {
                    let mut pool = standby_arc.lock();
                    if pool.len() < MAX_CLAUDE_STANDBY_POOL {
                        pool.push(StandbyClaudeWorker {
                            bin: next_bin,
                            model: next_model,
                            system_hash: Some(sys_hash),
                            child: next_child,
                            spawned_at: std::time::Instant::now(),
                        });
                    }
                }
            });
        }
        Ok((child, needs_inline_system))
    }
}

impl DesignerProvider for LlmDesignerProvider {
    fn capabilities(&self) -> DesignerCapabilities {
        let cfg = self.resolve();
        let available_models = cfg.available_models();
        DesignerCapabilities {
            ready: cfg.is_ready(),
            provider: cfg.provider,
            model: cfg.model,
            fast_model: cfg.fast_model,
            has_gemini: cfg.has_gemini,
            has_anthropic: cfg.has_anthropic,
            available_models,
        }
    }

    fn turn<'a>(&'a self, input: &'a DesignerTurnInput) -> DesignerFuture<'a> {
        Box::pin(async move {
            let cfg = self.resolve();
            if !cfg.is_ready() {
                return Err("No AI agent or API key available (sign in to Claude/Codex CLI, enable Apple Intelligence on macOS 26+, or add a key to ~/.dotwork/.env).".to_string());
            }
            let system = build_system_prompt(input);
            let images: Vec<VisionImageInput> = input
                .frames_base64
                .iter()
                .take(3)
                .map(|f| VisionImageInput {
                    mime_type: "image/png".to_string(),
                    data_base64: f.clone(),
                })
                .collect();
            let raw_text = self
                .call_text_provider(&cfg, &system, &input.prompt, &images)
                .await?;
            let (reply, patch) = parse_designer_response(&raw_text);
            Ok(DesignerTurnOutput {
                provider: cfg.provider,
                model: cfg.model,
                reply,
                patch,
            })
        })
    }

    fn vision_json<'a>(
        &'a self,
        system_prompt: &'a str,
        user_prompt: &'a str,
        images: &'a [VisionImageInput],
    ) -> VisionJsonFuture<'a> {
        Box::pin(async move {
            let cfg = self.resolve();
            if !cfg.is_ready() {
                return Err("No AI agent or API key available.".to_string());
            }
            let raw_text = self
                .call_text_provider(&cfg, system_prompt, user_prompt, images)
                .await?;
            extract_json_value(&raw_text)
        })
    }

    fn vision_json_stream<'a>(
        &'a self,
        system_prompt: &'a str,
        user_prompt: &'a str,
        images: &'a [VisionImageInput],
        on_delta: TokenDeltaCallback,
    ) -> VisionJsonFuture<'a> {
        Box::pin(async move {
            let cfg = self.resolve();
            if !cfg.is_ready() {
                return Err("No AI agent or API key available.".to_string());
            }
            let raw_text = self
                .call_text_provider_stream(
                    &cfg,
                    system_prompt,
                    user_prompt,
                    images,
                    on_delta,
                    true,
                    false,
                )
                .await?;
            extract_json_value(&raw_text)
        })
    }

    fn vision_text_stream<'a>(
        &'a self,
        system_prompt: &'a str,
        user_prompt: &'a str,
        images: &'a [VisionImageInput],
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        Box::pin(async move {
            let cfg = self.resolve();
            if !cfg.is_ready() {
                return Err("No AI agent or API key available.".to_string());
            }
            self.call_text_provider_stream(
                &cfg,
                system_prompt,
                user_prompt,
                images,
                on_delta,
                false,
                false,
            )
            .await
        })
    }

    fn fast_text_stream<'a>(
        &'a self,
        system_prompt: &'a str,
        user_prompt: &'a str,
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        Box::pin(async move {
            let mut cfg = self.resolve();
            if !cfg.is_ready() {
                return Err("No AI agent or API key available.".to_string());
            }
            if !cfg.fast_model.is_empty() {
                cfg.model = cfg.fast_model.clone();
            }
            self.call_text_provider_stream(
                &cfg,
                system_prompt,
                user_prompt,
                &[],
                on_delta,
                false,
                true,
            )
            .await
        })
    }

    fn fast_model(&self) -> String {
        self.resolve().fast_model
    }

    fn text_stream_with_model<'a>(
        &'a self,
        system_prompt: &'a str,
        user_prompt: &'a str,
        model_override: Option<&'a str>,
        fast: bool,
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        Box::pin(async move {
            let base = self.resolve();
            let mut cfg = match model_override.map(str::trim).filter(|s| !s.is_empty()) {
                Some(spec) => base.with_model_override(spec)?,
                None => {
                    if !base.is_ready() {
                        return Err("No AI agent or API key available.".to_string());
                    }
                    let mut c = base;
                    if fast && !c.fast_model.is_empty() {
                        c.model = c.fast_model.clone();
                    }
                    c
                }
            };
            if !cfg.is_ready() {
                return Err("No AI agent or API key available.".to_string());
            }
            // Keep fast_model synced when an explicit override was supplied.
            if model_override.is_some_and(|s| !s.trim().is_empty()) {
                cfg.fast_model = cfg.model.clone();
            }
            self.call_text_provider_stream(
                &cfg,
                system_prompt,
                user_prompt,
                &[],
                on_delta,
                false,
                fast,
            )
            .await
        })
    }

    fn prewarm_fast_workers(&self, count: usize) {
        let cfg = self.resolve();
        if cfg.provider != "claude-cli" {
            return;
        }
        let Some(bin) = cfg.claude_bin else {
            return;
        };
        let model = if cfg.fast_model.is_empty() {
            cfg.model
        } else {
            cfg.fast_model
        };
        let target = count.clamp(1, MAX_CLAUDE_STANDBY_POOL);
        let existing_generic = {
            let mut pool = self.claude_standby.lock();
            pool.retain_mut(|w| {
                w.spawned_at.elapsed() < std::time::Duration::from_secs(180)
                    && matches!(w.child.try_wait(), Ok(None))
            });
            pool.iter()
                .filter(|w| w.bin == bin && w.model == model && w.system_hash.is_none())
                .count()
        };
        let needed = target.saturating_sub(existing_generic);
        for _ in 0..needed {
            let standby_arc = Arc::clone(&self.claude_standby);
            let next_bin = bin.clone();
            let next_model = model.clone();
            tokio::spawn(async move {
                if let Ok(next_child) = spawn_claude_stream_worker(&next_bin, &next_model, "") {
                    let mut pool = standby_arc.lock();
                    if pool.len() < MAX_CLAUDE_STANDBY_POOL {
                        pool.push(StandbyClaudeWorker {
                            bin: next_bin,
                            model: next_model,
                            system_hash: None,
                            child: next_child,
                            spawned_at: std::time::Instant::now(),
                        });
                    }
                }
            });
        }
    }

    fn generate_image<'a>(
        &'a self,
        prompt: &'a str,
        reference_images: &'a [VisionImageInput],
    ) -> GenerateImageFuture<'a> {
        Box::pin(async move {
            let cfg = self.resolve();
            // 1. Native image-to-image raster painting when GEMINI_API_KEY is explicitly configured.
            if let Some(ref key) = cfg.gemini_key {
                if let Ok(bytes) = self
                    .call_gemini_image(&cfg, key, prompt, reference_images)
                    .await
                {
                    return Ok(bytes);
                }
            }
            // 2. User's already-authenticated local agent CLI (Claude Code or Codex) or Anthropic API:
            //    inspects the sketch and authors a rich full-color storybook SVG, rasterized to
            //    a crisp transparent PNG on-device with zero extra API keys!
            if let Some(ref claude_bin) = cfg.claude_bin {
                if let Ok(bytes) =
                    call_claude_svg_illustration(claude_bin, prompt, reference_images).await
                {
                    return Ok(bytes);
                }
            }
            if let Some(ref key) = cfg.anthropic_key {
                let mut anthropic_cfg = cfg.clone();
                anthropic_cfg.api_key = key.clone();
                anthropic_cfg.model = read_env_or_dotenv("DESIGNER_MODEL")
                    .unwrap_or_else(|| "claude-sonnet-4-20250514".to_string());
                if let Ok(bytes) = self
                    .call_anthropic_svg_illustration(&anthropic_cfg, prompt, reference_images)
                    .await
                {
                    return Ok(bytes);
                }
            }
            if let Some(ref codex_bin) = cfg.codex_bin {
                if let Ok(bytes) =
                    call_codex_svg_illustration(codex_bin, prompt, reference_images).await
                {
                    return Ok(bytes);
                }
            }
            Err("No image-capable agent or API key available for sketch illustration.".to_string())
        })
    }

    fn edit_image<'a>(
        &'a self,
        prompt: &'a str,
        reference_images: &'a [VisionImageInput],
    ) -> GenerateImageFuture<'a> {
        Box::pin(async move {
            if reference_images.is_empty() {
                return Err("Raster image editing requires a reference image.".to_string());
            }
            let cfg = self.resolve();
            let Some(ref key) = cfg.gemini_key else {
                return Err("Reference-conditioned raster editing requires GEMINI_API_KEY / GOOGLE_API_KEY (no SVG fallback).".to_string());
            };
            let explicit = read_env_or_dotenv("DOTWORK_IMAGE_MODEL").is_some();
            let models = gemini_image_model_candidates(&cfg.image_model, explicit);
            // Low temperature: edits must stay faithful to the reference's framing and style.
            self.call_gemini_image_models(key, &models, prompt, &reference_images[..1], 0.4)
                .await
        })
    }
}

impl LlmDesignerProvider {
    async fn call_text_provider(
        &self,
        cfg: &ResolvedLlmConfig,
        system: &str,
        prompt: &str,
        images: &[VisionImageInput],
    ) -> Result<String, String> {
        match cfg.provider.as_str() {
            "gemini" => self.call_gemini_raw(cfg, system, prompt, images).await,
            "anthropic" => self.call_anthropic_raw(cfg, system, prompt, images).await,
            "claude-cli" => {
                let bin = cfg
                    .claude_bin
                    .as_ref()
                    .ok_or_else(|| "Claude CLI binary not found.".to_string())?;
                match call_claude_cli_raw(bin, &cfg.model, system, prompt, images).await {
                    Ok(txt) => Ok(txt),
                    Err(e) if cfg.apple_foundation_available => {
                        call_apple_foundation_raw(system, prompt).await.map_err(|_| e)
                    }
                    Err(e) => Err(e),
                }
            }
            "codex-cli" => {
                let bin = cfg
                    .codex_bin
                    .as_ref()
                    .ok_or_else(|| "Codex CLI binary not found.".to_string())?;
                match call_codex_cli_raw(bin, system, prompt, images).await {
                    Ok(txt) => Ok(txt),
                    Err(e) if cfg.apple_foundation_available => {
                        call_apple_foundation_raw(system, prompt).await.map_err(|_| e)
                    }
                    Err(e) => Err(e),
                }
            }
            "apple-foundation" => call_apple_foundation_raw(system, prompt).await,
            other => Err(format!("Unsupported LLM provider \"{other}\".")),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn call_text_provider_stream(
        &self,
        cfg: &ResolvedLlmConfig,
        system: &str,
        prompt: &str,
        images: &[VisionImageInput],
        on_delta: TokenDeltaCallback,
        json_only: bool,
        disable_thinking: bool,
    ) -> Result<String, String> {
        match cfg.provider.as_str() {
            "gemini" => {
                self.call_gemini_stream(
                    cfg,
                    system,
                    prompt,
                    images,
                    on_delta,
                    json_only,
                    disable_thinking,
                )
                .await
            }
            "anthropic" => {
                self.call_anthropic_stream(cfg, system, prompt, images, on_delta)
                    .await
            }
            "claude-cli" => {
                let bin = cfg
                    .claude_bin
                    .as_ref()
                    .ok_or_else(|| "Claude CLI binary not found.".to_string())?;
                match self
                    .call_claude_cli_stream(bin, &cfg.model, system, prompt, images, on_delta)
                    .await
                {
                    Ok(txt) => Ok(txt),
                    Err(e) => {
                        // Graceful fallback to non-streaming CLI if an older claude binary lacks
                        // `--include-partial-messages` / `--setting-sources`.
                        match call_claude_cli_raw(bin, &cfg.model, system, prompt, images).await {
                            Ok(txt) => Ok(txt),
                            Err(_) if cfg.apple_foundation_available => {
                                call_apple_foundation_raw(system, prompt).await.map_err(|_| e)
                            }
                            Err(_) => Err(e),
                        }
                    }
                }
            }
            _ => self.call_text_provider(cfg, system, prompt, images).await,
        }
    }

    async fn call_claude_cli_stream(
        &self,
        bin: &PathBuf,
        model: &str,
        system: &str,
        prompt: &str,
        images: &[VisionImageInput],
        on_delta: TokenDeltaCallback,
    ) -> Result<String, String> {
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _};

        let (mut child, needs_inline_system) =
            self.take_or_spawn_claude_worker(bin, model, system)?;

        let mut content = Vec::new();
        for img in images.iter().take(3) {
            if let Some((mime, b64)) = shrink_image_for_cli(img) {
                content.push(json!({
                    "type": "image",
                    "source": { "type": "base64", "media_type": mime, "data": b64 }
                }));
            }
        }
        let effective_prompt = if needs_inline_system && !system.trim().is_empty() {
            format!("<system_instructions>\n{system}\n</system_instructions>\n\n{prompt}")
        } else {
            prompt.to_string()
        };
        content.push(json!({ "type": "text", "text": effective_prompt }));

        let payload = json!({
            "type": "user",
            "message": {
                "role": "user",
                "content": content
            }
        });
        let mut stdin_bytes = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
        stdin_bytes.push(b'\n');

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(&stdin_bytes)
                .await
                .map_err(|e| format!("Write stdin to warm claude CLI: {e}"))?;
            let _ = stdin.flush().await;
            drop(stdin);
        }

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Claude CLI stdout unavailable.".to_string())?;
        let mut lines = tokio::io::BufReader::new(stdout).lines();

        let mut result_text: Option<String> = None;
        let mut accumulated = String::new();
        let mut assistant_chunks = Vec::new();

        let read_fut = async {
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(ev) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                match ev.get("type").and_then(Value::as_str) {
                    Some("stream_event") => {
                        if ev.pointer("/event/type").and_then(Value::as_str)
                            == Some("content_block_delta")
                        {
                            if let Some(delta) =
                                ev.pointer("/event/delta/text").and_then(Value::as_str)
                            {
                                if !delta.is_empty() {
                                    accumulated.push_str(delta);
                                    on_delta(delta);
                                }
                            }
                        }
                    }
                    Some("result") => {
                        if let Some(r) = ev.get("result").and_then(Value::as_str) {
                            if !r.trim().is_empty() {
                                result_text = Some(r.to_string());
                            }
                        }
                        break;
                    }
                    Some("assistant") => {
                        if let Some(arr) = ev.pointer("/message/content").and_then(Value::as_array) {
                            for item in arr {
                                if let Some(t) = item.get("text").and_then(Value::as_str) {
                                    assistant_chunks.push(t.to_string());
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        };

        tokio::time::timeout(std::time::Duration::from_secs(60), read_fut)
            .await
            .map_err(|_| "Local claude CLI stream timed out.".to_string())?;

        // Reap the worker cleanly in the background (it already received EOF on stdin).
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), child.wait()).await;

        if let Some(txt) = result_text {
            return Ok(txt);
        }
        if !accumulated.is_empty() {
            return Ok(accumulated);
        }
        if !assistant_chunks.is_empty() {
            return Ok(assistant_chunks.join("\n"));
        }
        Err("Local claude CLI stream returned no text output.".to_string())
    }

    #[allow(clippy::too_many_arguments)]
    async fn call_gemini_stream(
        &self,
        cfg: &ResolvedLlmConfig,
        system: &str,
        prompt: &str,
        images: &[VisionImageInput],
        on_delta: TokenDeltaCallback,
        json_only: bool,
        disable_thinking: bool,
    ) -> Result<String, String> {
        let mut parts = vec![json!({ "text": prompt })];
        for img in images.iter().take(4) {
            let clean = img.data_base64.split(',').next_back().unwrap_or(&img.data_base64);
            if !clean.is_empty() {
                parts.push(json!({
                    "inline_data": { "mime_type": img.mime_type, "data": clean }
                }));
            }
        }
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:streamGenerateContent?alt=sse",
            cfg.model
        );
        let gen_cfg = build_gemini_generation_config(&cfg.model, json_only, disable_thinking);
        let mut resp = self
            .http
            .post(&url)
            .header("x-goog-api-key", &cfg.api_key)
            .json(&json!({
                "system_instruction": { "parts": [{ "text": system }] },
                "contents": [{ "role": "user", "parts": parts }],
                "generationConfig": gen_cfg
            }))
            .send()
            .await
            .map_err(|e| format!("Gemini stream request failed: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Gemini returned {status}: {txt}"));
        }
        let mut buf = String::new();
        let mut accumulated = String::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| format!("Gemini stream chunk: {e}"))? {
            buf.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(pos) = buf.find('\n') {
                let line = buf[..pos].trim().to_string();
                buf.drain(..=pos);
                let Some(data) = line.strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data.is_empty() || data == "[DONE]" {
                    continue;
                }
                if let Ok(ev) = serde_json::from_str::<Value>(data) {
                    if let Some(txt) = ev
                        .pointer("/candidates/0/content/parts/0/text")
                        .and_then(Value::as_str)
                    {
                        if !txt.is_empty() {
                            accumulated.push_str(txt);
                            on_delta(txt);
                        }
                    }
                }
            }
        }
        if accumulated.is_empty() {
            return Err("Gemini stream returned no text content.".to_string());
        }
        Ok(accumulated)
    }

    async fn call_anthropic_stream(
        &self,
        cfg: &ResolvedLlmConfig,
        system: &str,
        prompt: &str,
        images: &[VisionImageInput],
        on_delta: TokenDeltaCallback,
    ) -> Result<String, String> {
        let mut content = Vec::new();
        for img in images.iter().take(4) {
            let clean = img.data_base64.split(',').next_back().unwrap_or(&img.data_base64);
            if !clean.is_empty() {
                content.push(json!({
                    "type": "image",
                    "source": { "type": "base64", "media_type": img.mime_type, "data": clean }
                }));
            }
        }
        content.push(json!({ "type": "text", "text": prompt }));

        let system_blocks = if system.trim().is_empty() {
            Value::Null
        } else {
            json!([{
                "type": "text",
                "text": system,
                "cache_control": { "type": "ephemeral" }
            }])
        };

        let mut body = json!({
            "model": cfg.model,
            "max_tokens": 4096,
            "stream": true,
            "messages": [{ "role": "user", "content": content }]
        });
        if !system_blocks.is_null() {
            body["system"] = system_blocks;
        }

        let mut resp = self
            .http
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", &cfg.api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Anthropic stream request failed: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Anthropic returned {status}: {txt}"));
        }
        let mut buf = String::new();
        let mut accumulated = String::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("Anthropic stream chunk: {e}"))?
        {
            buf.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(pos) = buf.find('\n') {
                let line = buf[..pos].trim().to_string();
                buf.drain(..=pos);
                let Some(data) = line.strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data.is_empty() || data == "[DONE]" {
                    continue;
                }
                if let Ok(ev) = serde_json::from_str::<Value>(data) {
                    if ev.get("type").and_then(Value::as_str) == Some("content_block_delta") {
                        if let Some(txt) = ev.pointer("/delta/text").and_then(Value::as_str) {
                            if !txt.is_empty() {
                                accumulated.push_str(txt);
                                on_delta(txt);
                            }
                        }
                    }
                }
            }
        }
        if accumulated.is_empty() {
            return Err("Anthropic stream returned no text content.".to_string());
        }
        Ok(accumulated)
    }

    async fn call_anthropic_svg_illustration(
        &self,
        cfg: &ResolvedLlmConfig,
        prompt: &str,
        reference_images: &[VisionImageInput],
    ) -> Result<Vec<u8>, String> {
        let svg_prompt = build_svg_illustration_prompt(prompt);
        let raw = self
            .call_anthropic_raw(
                cfg,
                "You are a master storybook illustrator. Output ONLY a clean self-contained SVG.",
                &svg_prompt,
                reference_images,
            )
            .await?;
        let svg = extract_svg_markup(&raw)?;
        rasterize_svg_to_transparent_png(&svg).await
    }
    async fn call_gemini_image(
        &self,
        cfg: &ResolvedLlmConfig,
        key: &str,
        prompt: &str,
        reference_images: &[VisionImageInput],
    ) -> Result<Vec<u8>, String> {
        let models = gemini_image_model_candidates(&cfg.image_model, false);
        self.call_gemini_image_models(key, &models, prompt, reference_images, 0.65)
            .await
    }

    /// Shared Gemini raster path (generation + reference-conditioned edits): tries `models` in
    /// order and returns the first inline raster image (never text/SVG).
    async fn call_gemini_image_models(
        &self,
        key: &str,
        models: &[String],
        prompt: &str,
        reference_images: &[VisionImageInput],
        temperature: f32,
    ) -> Result<Vec<u8>, String> {
        let mut parts = vec![json!({ "text": prompt })];
        for img in reference_images.iter().take(2) {
            let clean = img.data_base64.split(',').next_back().unwrap_or(&img.data_base64);
            if !clean.is_empty() {
                parts.push(json!({
                    "inline_data": { "mime_type": img.mime_type, "data": clean }
                }));
            }
        }

        let mut last_err = "No Gemini image model configured.".to_string();
        for model in models {
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            );
            let resp = match self
                .http
                .post(&url)
                .header("x-goog-api-key", key)
                .json(&json!({
                    "contents": [{ "role": "user", "parts": parts }],
                    "generationConfig": {
                        "responseModalities": ["IMAGE", "TEXT"],
                        "temperature": temperature
                    }
                }))
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    last_err = format!("Gemini image request ({model}) failed: {e}");
                    continue;
                }
            };
            if !resp.status().is_success() {
                let status = resp.status();
                let txt = resp.text().await.unwrap_or_default();
                last_err = format!("Gemini image ({model}) returned {status}: {txt}");
                continue;
            }
            let body: Value = match resp.json().await {
                Ok(b) => b,
                Err(e) => {
                    last_err = format!("Gemini image ({model}) JSON decode failed: {e}");
                    continue;
                }
            };
            if let Some(bytes) = extract_gemini_inline_raster(&body) {
                return Ok(bytes);
            }
            last_err = format!("Gemini image ({model}) returned no raster image bytes.");
        }
        Err(last_err)
    }
    async fn call_gemini_raw(
        &self,
        cfg: &ResolvedLlmConfig,
        system: &str,
        prompt: &str,
        images: &[VisionImageInput],
    ) -> Result<String, String> {
        let mut parts = vec![json!({ "text": prompt })];
        for img in images.iter().take(4) {
            let clean = img.data_base64.split(',').next_back().unwrap_or(&img.data_base64);
            if !clean.is_empty() {
                parts.push(json!({
                    "inline_data": { "mime_type": img.mime_type, "data": clean }
                }));
            }
        }
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
            cfg.model
        );
        let resp = self
            .http
            .post(&url)
            .header("x-goog-api-key", &cfg.api_key)
            .json(&json!({
                "system_instruction": { "parts": [{ "text": system }] },
                "contents": [{ "role": "user", "parts": parts }],
                "generationConfig": { "responseMimeType": "application/json", "temperature": 0.35 }
            }))
            .send()
            .await
            .map_err(|e| format!("Gemini request failed: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Gemini returned {status}: {txt}"));
        }
        let body: Value = resp.json().await.map_err(|e| e.to_string())?;
        body.pointer("/candidates/0/content/parts/0/text")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "Gemini returned no text content.".to_string())
    }

    async fn call_anthropic_raw(
        &self,
        cfg: &ResolvedLlmConfig,
        system: &str,
        prompt: &str,
        images: &[VisionImageInput],
    ) -> Result<String, String> {
        let mut content = Vec::new();
        for img in images.iter().take(4) {
            let clean = img.data_base64.split(',').next_back().unwrap_or(&img.data_base64);
            if !clean.is_empty() {
                content.push(json!({
                    "type": "image",
                    "source": { "type": "base64", "media_type": img.mime_type, "data": clean }
                }));
            }
        }
        content.push(json!({ "type": "text", "text": prompt }));

        let resp = self
            .http
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", &cfg.api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&json!({
                "model": cfg.model,
                "max_tokens": 3072,
                "system": system,
                "messages": [{ "role": "user", "content": content }]
            }))
            .send()
            .await
            .map_err(|e| format!("Anthropic request failed: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Anthropic returned {status}: {txt}"));
        }
        let body: Value = resp.json().await.map_err(|e| e.to_string())?;
        body.pointer("/content/0/text")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "Anthropic returned no text content.".to_string())
    }
}

// =============================================================================
// Zero-Key Local Agent CLI Bridge (Claude Code / Codex) + Apple FoundationModels
// =============================================================================

fn build_svg_illustration_prompt(direction_prompt: &str) -> String {
    format!(
        "{direction_prompt}\n\n\
         Output ONLY a single self-contained SVG (`xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 512 512\" width=\"512\" height=\"512\"`), \
         starting directly with `<svg` and ending with `</svg>` (NO markdown fences, NO commentary).\n\
         CRITICAL VISUAL RULES:\n\
         - Draw on a TRANSPARENT background (do NOT add a full-canvas background `<rect>`), unless the art direction explicitly asks for a sky/backdrop scene.\n\
         - Follow the art direction above closely:\n\
           * If the art direction treats the sketch as SHORTHAND STAGING (stick figures, stick trees, stick rivers, stick mountains), BREAK FREE of the stick lines and draw real proportional illustrated characters (hair, clothing, natural limbs/hands), real organic branching trees with layered leaves, shimmering flowing rivers, and atmospheric layered mountains arranged in the sketch's layout.\n\
           * If the art direction treats the sketch as a SPECIFIC CHARACTER/OBJECT DESIGN, dress up and color only what the artist drew — preserve quirky proportions and intentional open negative space without inventing extra outlines (e.g. do NOT draw a round head circle around floating eyes/mouth if none was drawn).\n\
         - Omit any stray handwritten title text or margin notes from the illustration itself.\n\
         - Use rich warm `<linearGradient>` / `<radialGradient>` fills, soft painterly shading, sunlit highlights, texture accents, and expressive organic ink outlines (`stroke-linecap=\"round\" stroke-linejoin=\"round\"`)."
    )
}

fn extract_svg_markup(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if let Some(start) = trimmed.find("<svg") {
        if let Some(end) = trimmed.rfind("</svg>") {
            if end > start {
                return Ok(trimmed[start..end + 6].to_string());
            }
        }
    }
    Err("Agent did not return valid SVG markup.".to_string())
}

fn shrink_image_for_cli(img: &VisionImageInput) -> Option<(String, String)> {
    use base64::engine::general_purpose::STANDARD as B64;
    use base64::Engine as _;
    use image::imageops::FilterType;

    let clean = img.data_base64.split(',').next_back().unwrap_or(&img.data_base64);
    if clean.is_empty() {
        return None;
    }
    if let Ok(raw) = B64.decode(clean) {
        if let Ok(decoded) = image::load_from_memory(&raw) {
            let resized = if decoded.width() > 512 || decoded.height() > 512 {
                decoded.resize(512, 512, FilterType::Triangle)
            } else {
                decoded
            };
            let mut out = std::io::Cursor::new(Vec::new());
            if resized.write_to(&mut out, image::ImageFormat::Png).is_ok() {
                return Some(("image/png".to_string(), B64.encode(out.into_inner())));
            }
        }
    }
    Some((img.mime_type.clone(), clean.to_string()))
}

fn spawn_claude_stream_worker(
    bin: &PathBuf,
    model: &str,
    system: &str,
) -> Result<tokio::process::Child, String> {
    use std::process::Stdio;

    let mut cmd = tokio::process::Command::new(bin);
    cmd.kill_on_drop(true)
        .arg("-p")
        .arg("--tools")
        .arg("")
        .arg("--strict-mcp-config")
        .arg("--no-session-persistence")
        .arg("--setting-sources")
        .arg("")
        .arg("--input-format")
        .arg("stream-json")
        .arg("--output-format")
        .arg("stream-json")
        .arg("--include-partial-messages")
        .arg("--verbose")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if !system.trim().is_empty() {
        cmd.arg("--system-prompt").arg(system);
    }
    if !model.trim().is_empty() && model != "default" {
        cmd.arg("--model").arg(model);
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to launch warm claude CLI worker: {e}"))
}

async fn call_claude_cli_raw(
    bin: &PathBuf,
    model: &str,
    system: &str,
    prompt: &str,
    images: &[VisionImageInput],
) -> Result<String, String> {
    use std::process::Stdio;
    use tokio::io::AsyncWriteExt as _;

    let mut content = Vec::new();
    for img in images.iter().take(3) {
        if let Some((mime, b64)) = shrink_image_for_cli(img) {
            content.push(json!({
                "type": "image",
                "source": { "type": "base64", "media_type": mime, "data": b64 }
            }));
        }
    }
    let full_text = if system.trim().is_empty() {
        prompt.to_string()
    } else {
        format!("SYSTEM INSTRUCTIONS:\n{system}\n\nUSER REQUEST:\n{prompt}")
    };
    content.push(json!({ "type": "text", "text": full_text }));

    let payload = json!({
        "type": "user",
        "message": {
            "role": "user",
            "content": content
        }
    });
    let mut stdin_bytes = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    stdin_bytes.push(b'\n');

    let mut cmd = tokio::process::Command::new(bin);
    cmd.kill_on_drop(true)
        .arg("-p")
        .arg("--tools")
        .arg("")
        .arg("--strict-mcp-config")
        .arg("--input-format")
        .arg("stream-json")
        .arg("--output-format")
        .arg("stream-json")
        .arg("--verbose")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if !model.trim().is_empty() && model != "default" {
        cmd.arg("--model").arg(model);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to launch local claude CLI: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(&stdin_bytes)
            .await
            .map_err(|e| format!("Write stdin to claude CLI: {e}"))?;
        drop(stdin);
    }

    let output = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        child.wait_with_output(),
    )
    .await
    .map_err(|_| "Local claude CLI timed out.".to_string())?
    .map_err(|e| format!("Wait for claude CLI: {e}"))?;

    let stdout_str = String::from_utf8_lossy(&output.stdout);
    let mut result_text: Option<String> = None;
    let mut assistant_chunks = Vec::new();
    for line in stdout_str.lines() {
        let Ok(ev) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if ev.get("type").and_then(Value::as_str) == Some("result") {
            if let Some(r) = ev.get("result").and_then(Value::as_str) {
                if !r.trim().is_empty() {
                    result_text = Some(r.to_string());
                }
            }
        } else if ev.get("type").and_then(Value::as_str) == Some("assistant") {
            if let Some(arr) = ev.pointer("/message/content").and_then(Value::as_array) {
                for item in arr {
                    if let Some(t) = item.get("text").and_then(Value::as_str) {
                        assistant_chunks.push(t.to_string());
                    }
                }
            }
        }
    }

    if let Some(txt) = result_text {
        return Ok(txt);
    }
    if !assistant_chunks.is_empty() {
        return Ok(assistant_chunks.join("\n"));
    }
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Local claude CLI failed: {}", stderr.trim()));
    }
    Err("Local claude CLI returned no text output.".to_string())
}

async fn call_claude_svg_illustration(
    bin: &PathBuf,
    prompt: &str,
    reference_images: &[VisionImageInput],
) -> Result<Vec<u8>, String> {
    let svg_prompt = build_svg_illustration_prompt(prompt);
    let model = read_env_or_dotenv("DOTWORK_CLAUDE_ILLUSTRATOR_MODEL")
        .unwrap_or_else(|| "sonnet".to_string());
    let raw = call_claude_cli_raw(bin, &model, "", &svg_prompt, reference_images).await?;
    let svg = extract_svg_markup(&raw)?;
    rasterize_svg_to_transparent_png(&svg).await
}

async fn call_codex_cli_raw(
    bin: &PathBuf,
    system: &str,
    prompt: &str,
    images: &[VisionImageInput],
) -> Result<String, String> {
    use base64::engine::general_purpose::STANDARD as B64;
    use base64::Engine as _;
    use std::process::Stdio;
    use tokio::io::AsyncWriteExt as _;

    let tmp = tempfile::tempdir().map_err(|e| format!("tempdir for codex CLI: {e}"))?;
    let out_file = tmp.path().join("codex-reply.txt");
    let mut cmd = tokio::process::Command::new(bin);
    cmd.kill_on_drop(true)
        .arg("exec")
        .arg("--skip-git-repo-check")
        .arg("-o")
        .arg(&out_file);

    for (idx, img) in images.iter().take(3).enumerate() {
        if let Some((_, b64)) = shrink_image_for_cli(img) {
            if let Ok(bytes) = B64.decode(&b64) {
                let p = tmp.path().join(format!("ref-{idx}.png"));
                if tokio::fs::write(&p, bytes).await.is_ok() {
                    cmd.arg("-i").arg(p);
                }
            }
        }
    }

    let full_prompt = if system.trim().is_empty() {
        prompt.to_string()
    } else {
        format!("SYSTEM INSTRUCTIONS:\n{system}\n\nUSER REQUEST:\n{prompt}")
    };
    // Pipe prompt via stdin (`-`) so prompts never hit ARG_MAX, flag parsing, or `ps` exposure.
    cmd.arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Launch codex CLI: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(full_prompt.as_bytes())
            .await
            .map_err(|e| format!("Write stdin to codex CLI: {e}"))?;
        drop(stdin);
    }

    let output = tokio::time::timeout(std::time::Duration::from_secs(60), child.wait_with_output())
        .await
        .map_err(|_| "Local codex CLI timed out.".to_string())?
        .map_err(|e| format!("Wait for codex CLI: {e}"))?;

    if let Ok(txt) = tokio::fs::read_to_string(&out_file).await {
        if !txt.trim().is_empty() {
            return Ok(txt);
        }
    }
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Local codex CLI failed: {}", stderr.trim()));
    }
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if stdout.is_empty() {
        Err("Local codex CLI returned empty output.".to_string())
    } else {
        Ok(stdout)
    }
}

async fn call_codex_svg_illustration(
    bin: &PathBuf,
    prompt: &str,
    reference_images: &[VisionImageInput],
) -> Result<Vec<u8>, String> {
    let svg_prompt = build_svg_illustration_prompt(prompt);
    let raw = call_codex_cli_raw(bin, "", &svg_prompt, reference_images).await?;
    let svg = extract_svg_markup(&raw)?;
    rasterize_svg_to_transparent_png(&svg).await
}

async fn rasterize_svg_to_transparent_png(svg: &str) -> Result<Vec<u8>, String> {
    let lower = svg.to_ascii_lowercase();
    if lower.contains("<!entity")
        || lower.contains("<script")
        || lower.contains("javascript:")
        || lower.contains("file://")
        || lower.contains("<foreignobject")
    {
        return Err("Refusing unsafe SVG markup before rasterization.".to_string());
    }

    let tmp = tempfile::tempdir().map_err(|e| format!("tempdir for SVG rasterize: {e}"))?;
    let svg_path = tmp.path().join("illustration.svg");
    tokio::fs::write(&svg_path, svg.as_bytes())
        .await
        .map_err(|e| format!("write SVG: {e}"))?;

    // 1. Prefer `rsvg-convert` if available (native transparent alpha)
    if let Some(rsvg) = find_local_cli_binary("rsvg-convert") {
        let png_path = tmp.path().join("out.png");
        let mut cmd = tokio::process::Command::new(rsvg);
        cmd.kill_on_drop(true)
            .args(["-w", "512", "-h", "512", "-o"])
            .arg(&png_path)
            .arg(&svg_path);
        if let Ok(Ok(out)) =
            tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output()).await
        {
            if out.status.success() {
                if let Ok(bytes) = tokio::fs::read(&png_path).await {
                    if !bytes.is_empty() {
                        return Ok(bytes);
                    }
                }
            }
        }
    }

    // 2. Built-in macOS Quick Look rasterizer (`qlmanage -t -s 512`) — zero extra dependencies!
    #[cfg(target_os = "macos")]
    {
        let mut cmd = tokio::process::Command::new("/usr/bin/qlmanage");
        cmd.kill_on_drop(true)
            .args(["-t", "-s", "512", "-o"])
            .arg(tmp.path())
            .arg(&svg_path);
        let out = tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output())
            .await
            .map_err(|_| "qlmanage SVG rasterize timed out.".to_string())?
            .map_err(|e| format!("qlmanage SVG rasterize failed: {e}"))?;
        let rendered_path = tmp.path().join("illustration.svg.png");
        if out.status.success() && rendered_path.is_file() {
            let bytes = tokio::fs::read(&rendered_path)
                .await
                .map_err(|e| format!("read rasterized SVG PNG: {e}"))?;
            return Ok(lift_pure_white_exterior_to_alpha(&bytes).unwrap_or(bytes));
        }
    }

    Err("No SVG rasterizer available on this platform.".to_string())
}

/// Lifts pure-white exterior background pixels (e.g. from macOS `qlmanage` SVG rasterization)
/// to clean transparent alpha via border flood-fill while preserving all enclosed highlights.
fn lift_pure_white_exterior_to_alpha(png_bytes: &[u8]) -> Option<Vec<u8>> {
    let mut rgba = image::load_from_memory(png_bytes).ok()?.to_rgba8();
    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
    if w < 4 || h < 4 {
        return None;
    }

    // If corners are already transparent, keep original alpha untouched.
    let corners = [
        rgba.get_pixel(0, 0).0,
        rgba.get_pixel((w - 1) as u32, 0).0,
        rgba.get_pixel(0, (h - 1) as u32).0,
        rgba.get_pixel((w - 1) as u32, (h - 1) as u32).0,
    ];
    let already_clear = corners.iter().filter(|c| c[3] < 24).count() >= 2;
    if already_clear {
        return None;
    }
    let white_bg = corners
        .iter()
        .filter(|c| c[0] >= 248 && c[1] >= 248 && c[2] >= 248)
        .count()
        >= 2;
    if !white_bg {
        return None;
    }

    let n = w * h;
    let is_bg_white = |x: usize, y: usize, img: &image::RgbaImage| -> bool {
        let [r, g, b, a] = img.get_pixel(x as u32, y as u32).0;
        a < 24 || (r >= 248 && g >= 248 && b >= 248)
    };

    let mut exterior = vec![false; n];
    let mut queue = std::collections::VecDeque::new();
    for x in 0..w {
        for &y in &[0usize, h - 1] {
            let idx = y * w + x;
            if !exterior[idx] && is_bg_white(x, y, &rgba) {
                exterior[idx] = true;
                queue.push_back((x, y));
            }
        }
    }
    for y in 0..h {
        for &x in &[0usize, w - 1] {
            let idx = y * w + x;
            if !exterior[idx] && is_bg_white(x, y, &rgba) {
                exterior[idx] = true;
                queue.push_back((x, y));
            }
        }
    }
    while let Some((cx, cy)) = queue.pop_front() {
        for (nx, ny) in [
            (cx.wrapping_sub(1), cy),
            (cx + 1, cy),
            (cx, cy.wrapping_sub(1)),
            (cx, cy + 1),
        ] {
            if nx < w && ny < h {
                let nidx = ny * w + nx;
                if !exterior[nidx] && is_bg_white(nx, ny, &rgba) {
                    exterior[nidx] = true;
                    queue.push_back((nx, ny));
                }
            }
        }
    }

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if exterior[idx] {
                rgba.put_pixel(x as u32, y as u32, image::Rgba([0, 0, 0, 0]));
            } else {
                // Soften 1px white anti-aliased fringe immediately bordering exterior transparency
                let touches_ext = (x > 0 && exterior[idx - 1])
                    || (x + 1 < w && exterior[idx + 1])
                    || (y > 0 && exterior[idx - w])
                    || (y + 1 < h && exterior[idx + w]);
                if touches_ext {
                    let [r, g, b, _] = rgba.get_pixel(x as u32, y as u32).0;
                    let min_c = r.min(g).min(b);
                    if min_c > 215 {
                        let a = ((255 - min_c) as f32 / 40.0 * 255.0).clamp(0.0, 255.0) as u8;
                        rgba.put_pixel(x as u32, y as u32, image::Rgba([r, g, b, a]));
                    }
                }
            }
        }
    }

    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some(out.into_inner())
}

#[cfg(target_os = "macos")]
async fn ensure_compiled_apple_foundation_helper() -> Result<PathBuf, String> {
    const CODE: &str = r#"
import Foundation
#if canImport(FoundationModels)
import FoundationModels
#endif

@main
struct DotworkAppleFoundation {
    static func main() async {
        let inputData = FileHandle.standardInput.readDataToEndOfFile()
        let prompt = String(data: inputData, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        guard !prompt.isEmpty else {
            fputs("Empty prompt\n", stderr)
            exit(2)
        }
        #if canImport(FoundationModels)
        if #available(macOS 26.0, *) {
            let model = SystemLanguageModel.default
            guard case .available = model.availability else {
                fputs("Apple FoundationModels unavailable on this Mac\n", stderr)
                exit(3)
            }
            do {
                let session = LanguageModelSession()
                let resp = try await session.respond(to: prompt)
                print(resp.content)
                exit(0)
            } catch {
                fputs("Apple FoundationModels error: \(error)\n", stderr)
                exit(1)
            }
        }
        #endif
        fputs("Apple FoundationModels requires macOS 26+\n", stderr)
        exit(3)
    }
}
"#;
    crate::native_preview::compile_cached_swift_helper(
        "apple-foundation-v1",
        CODE,
        &["-parse-as-library"],
    )
    .await
}

async fn call_apple_foundation_raw(system: &str, prompt: &str) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        use std::process::Stdio;
        use tokio::io::AsyncWriteExt as _;

        let bin = ensure_compiled_apple_foundation_helper().await?;
        let combined = if system.trim().is_empty() {
            prompt.to_string()
        } else {
            format!("SYSTEM:\n{system}\n\nUSER:\n{prompt}")
        };
        let mut child = tokio::process::Command::new(bin)
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Launch Apple Foundation helper: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(combined.as_bytes())
                .await
                .map_err(|e| format!("Write Apple Foundation prompt: {e}"))?;
            drop(stdin);
        }
        let out = tokio::time::timeout(std::time::Duration::from_secs(25), child.wait_with_output())
            .await
            .map_err(|_| "Apple FoundationModels timed out.".to_string())?
            .map_err(|e| format!("Wait for Apple Foundation helper: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "Apple FoundationModels unavailable: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() {
            Err("Apple FoundationModels returned empty text.".to_string())
        } else {
            Ok(text)
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (system, prompt);
        Err("Apple FoundationModels is only available on macOS 26+.".to_string())
    }
}

pub(crate) fn extract_json_value(raw: &str) -> Result<Value, String> {
    let trimmed = raw.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Ok(v);
    }
    if let Some(start) = trimmed.find('{') {
        if let Some(end) = trimmed.rfind('}') {
            if end > start {
                if let Ok(v) = serde_json::from_str::<Value>(&trimmed[start..=end]) {
                    return Ok(v);
                }
            }
        }
    }
    Err("Vision LLM did not return valid JSON.".to_string())
}

fn build_system_prompt(input: &DesignerTurnInput) -> String {
    let focus_block = input
        .studio_focus
        .as_ref()
        .map(|f| {
            format!(
                "\nLive Studio selection & locked params (NEVER modify lockedParams):\n{}\n",
                serde_json::to_string(f).unwrap_or_default()
            )
        })
        .unwrap_or_default();
    let awareness_block = input
        .awareness
        .as_ref()
        .and_then(|v| v.as_array())
        .filter(|arr| !arr.is_empty())
        .map(|arr| {
            format!(
                "\nActive session collaborators & agents (awareness):\n{}\n",
                serde_json::to_string(arr).unwrap_or_default()
            )
        })
        .unwrap_or_default();
    format!(
        "You are Dotwork Studio's interactive creative director and parameter designer.\n\
         You are editing the live design \"{}\".\n\
         Available public interface (params, roles, scenes, cues, drivers):\n{}\n\
         Current param overrides: {}\n\
         Current role colors: {}\n\
         Current scene: {}{}{}\n\
         Reply ONLY with a JSON object of shape:\n\
         {{\n  \"reply\": \"1-2 short plain-English sentences telling the artist what you actually changed visually (e.g. 'Warmed up the palette and slowed the drift so it feels calmer.'). Never mention file names, JSON keys, parameter IDs, shaders, or engine internals.\",\n  \
         \"setParams\": {{ \"<paramId>\": <value> }},\n  \
         \"setRoles\": {{ \"<roleName>\": \"#rrggbb\" }},\n  \
         \"setScene\": \"<sceneId>\" | null,\n  \
         \"fireCue\": \"<cueId>\" | null\n}}\n\
         Only reference param IDs, role names, scene IDs, and cue IDs present in the interface.",
        input.design_name,
        serde_json::to_string(&input.interface).unwrap_or_default(),
        serde_json::to_string(&input.current_params).unwrap_or_default(),
        serde_json::to_string(&input.current_roles).unwrap_or_default(),
        input.current_scene.as_deref().unwrap_or("default"),
        focus_block,
        awareness_block,
    )
}

pub fn parse_designer_response(raw: &str) -> (String, DesignerPatch) {
    let trimmed = raw.trim();
    let candidate = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|s| s.strip_suffix("```"))
        .map(str::trim)
        .unwrap_or(trimmed);

    if let Ok(val) = serde_json::from_str::<Value>(candidate).or_else(|_| extract_json_value(candidate)) {
        let reply = val
            .get("reply")
            .and_then(Value::as_str)
            .unwrap_or("Updated design parameters.")
            .to_string();
        let set_params = val
            .get("setParams")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut set_roles = BTreeMap::new();
        if let Some(obj) = val.get("setRoles").and_then(Value::as_object) {
            for (k, v) in obj {
                if let Some(hex) = v.as_str() {
                    set_roles.insert(k.clone(), hex.to_string());
                }
            }
        }
        let set_scene = val.get("setScene").and_then(Value::as_str).map(str::to_string);
        let fire_cue = val.get("fireCue").and_then(Value::as_str).map(str::to_string);
        return (
            reply,
            DesignerPatch { set_params, set_roles, set_scene, fire_cue },
        );
    }
    (trimmed.to_string(), DesignerPatch::default())
}

fn build_gemini_generation_config(model: &str, json_only: bool, disable_thinking: bool) -> Value {
    let mut cfg = serde_json::Map::new();
    cfg.insert("temperature".into(), json!(0.35));
    if json_only {
        cfg.insert("responseMimeType".into(), json!("application/json"));
    }
    // Gemini 2.5 Flash / Flash-Lite burn 2-5s of hidden thinking tokens before token #1 unless
    // thinkingBudget is explicitly zeroed on fast-tier / low-latency streaming calls.
    if disable_thinking && model.to_ascii_lowercase().contains("gemini-2.5") {
        cfg.insert("thinkingConfig".into(), json!({ "thinkingBudget": 0 }));
    }
    Value::Object(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_structured_fenced_designer_patch() {
        let raw = "```json\n{\"reply\":\"Warmed the palette\",\"setParams\":{\"wake\":0.21},\"setRoles\":{\"ink\":\"#eac7a3\"},\"setScene\":\"amber-dusk\"}\n```";
        let (reply, patch) = parse_designer_response(raw);
        assert_eq!(reply, "Warmed the palette");
        assert_eq!(patch.set_params.get("wake"), Some(&json!(0.21)));
        assert_eq!(patch.set_roles.get("ink").map(String::as_str), Some("#eac7a3"));
        assert_eq!(patch.set_scene.as_deref(), Some("amber-dusk"));
    }

    #[test]
    fn parses_dotenv_key_formats() {
        let env_txt = "\
# Dotwork AI keys
export GEMINI_API_KEY=\"AIza-test-key-123\"
ANTHROPIC_API_KEY='sk-ant-456'
DOTWORK_IMAGE_MODEL=gemini-2.5-flash-image # inline comment
EMPTY_KEY=
";
        assert_eq!(
            parse_dotenv_value(env_txt, "GEMINI_API_KEY").as_deref(),
            Some("AIza-test-key-123")
        );
        assert_eq!(
            parse_dotenv_value(env_txt, "ANTHROPIC_API_KEY").as_deref(),
            Some("sk-ant-456")
        );
        assert_eq!(
            parse_dotenv_value(env_txt, "DOTWORK_IMAGE_MODEL").as_deref(),
            Some("gemini-2.5-flash-image")
        );
        assert_eq!(parse_dotenv_value(env_txt, "EMPTY_KEY"), None);
    }

    #[test]
    fn gemini_fast_tier_disables_thinking_budget_only_on_gemini_2_5() {
        let fast_25 = build_gemini_generation_config("gemini-2.5-flash-lite", false, true);
        assert_eq!(fast_25["thinkingConfig"]["thinkingBudget"], json!(0));
        assert!(fast_25.get("responseMimeType").is_none());

        let smart_25 = build_gemini_generation_config("gemini-2.5-flash", true, false);
        assert!(smart_25.get("thinkingConfig").is_none());
        assert_eq!(smart_25["responseMimeType"], json!("application/json"));

        let legacy_20 = build_gemini_generation_config("gemini-2.0-flash", false, true);
        assert!(legacy_20.get("thinkingConfig").is_none());
    }

    #[test]
    fn model_override_resolves_multi_provider_specs_and_fails_closed() {
        let cfg = ResolvedLlmConfig {
            provider: "gemini".to_string(),
            model: "gemini-2.5-flash".to_string(),
            fast_model: "gemini-2.5-flash-lite".to_string(),
            api_key: "gem-key".to_string(),
            gemini_key: Some("gem-key".to_string()),
            anthropic_key: Some("ant-key".to_string()),
            claude_bin: None,
            codex_bin: None,
            apple_foundation_available: false,
            image_model: "gemini-2.5-flash-image".to_string(),
            has_gemini: true,
            has_anthropic: true,
        };

        let models = cfg.available_models();
        assert!(models.iter().any(|m| m.id == "gemini:gemini-2.5-flash"));
        assert!(models.iter().any(|m| m.id == "anthropic:claude-haiku-4-5"));
        assert_eq!(models[0].id, "gemini:gemini-2.5-flash");

        let ant = cfg.with_model_override("anthropic:claude-haiku-4-5").unwrap();
        assert_eq!(ant.provider, "anthropic");
        assert_eq!(ant.model, "claude-haiku-4-5");
        assert_eq!(ant.api_key, "ant-key");

        let bare_claude = cfg.with_model_override("claude-sonnet-4-20250514").unwrap();
        assert_eq!(bare_claude.provider, "anthropic");
        assert_eq!(bare_claude.model, "claude-sonnet-4-20250514");

        let err = cfg.with_model_override("claude-cli:sonnet").unwrap_err();
        assert!(err.contains("claude"), "{err}");

        let err_bad = cfg.with_model_override("unknown:foo").unwrap_err();
        assert!(err_bad.contains("Unsupported provider"), "{err_bad}");
    }

    struct TextOnlyProvider;

    impl DesignerProvider for TextOnlyProvider {
        fn capabilities(&self) -> DesignerCapabilities {
            DesignerCapabilities::default()
        }
        fn turn<'a>(&'a self, _input: &'a DesignerTurnInput) -> DesignerFuture<'a> {
            Box::pin(async { Err("unused".to_string()) })
        }
        fn generate_image<'a>(
            &'a self,
            _prompt: &'a str,
            _reference_images: &'a [VisionImageInput],
        ) -> GenerateImageFuture<'a> {
            // Simulates the SVG-illustration fallback that edits must never route through.
            Box::pin(async { Ok(b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec()) })
        }
    }

    #[tokio::test]
    async fn hero_edit_image_defaults_to_unsupported_without_svg_fallback() {
        let refs = [VisionImageInput {
            mime_type: "image/png".to_string(),
            data_base64: "AAAA".to_string(),
        }];
        let err = TextOnlyProvider.edit_image("isolate the oak", &refs).await.unwrap_err();
        assert!(err.contains("raster image editing is not supported"), "{err}");
    }

    #[test]
    fn hero_gemini_image_models_respect_explicit_pin() {
        assert_eq!(
            gemini_image_model_candidates("gemini-2.5-flash-image", true),
            vec!["gemini-2.5-flash-image".to_string()]
        );
        let auto = gemini_image_model_candidates("gemini-2.5-flash-image", false);
        assert_eq!(auto[0], "gemini-2.5-flash-image");
        assert_eq!(auto.len(), 1 + GEMINI_IMAGE_FALLBACK_MODELS.len());
        let dedup = gemini_image_model_candidates(GEMINI_IMAGE_FALLBACK_MODELS[0], false);
        assert_eq!(dedup.len(), GEMINI_IMAGE_FALLBACK_MODELS.len());
    }

    #[test]
    fn hero_gemini_inline_extraction_accepts_only_raster_images() {
        use base64::engine::general_purpose::STANDARD as B64;
        use base64::Engine as _;

        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(2, 2))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let body = |parts: Value| json!({ "candidates": [{ "content": { "parts": parts } }] });

        let ok = body(json!([
            { "text": "here you go" },
            { "inlineData": { "mimeType": "image/png", "data": B64.encode(&png) } }
        ]));
        assert_eq!(extract_gemini_inline_raster(&ok), Some(png.clone()));
        let snake = body(json!([{ "inline_data": { "mime_type": "image/png", "data": B64.encode(&png) } }]));
        assert_eq!(extract_gemini_inline_raster(&snake), Some(png.clone()));

        let svg = B64.encode(b"<svg xmlns='http://www.w3.org/2000/svg'/>");
        assert!(extract_gemini_inline_raster(&body(json!([
            { "inlineData": { "mimeType": "image/svg+xml", "data": svg } }
        ])))
        .is_none());
        assert!(extract_gemini_inline_raster(&body(json!([
            { "inlineData": { "mimeType": "image/png", "data": svg } }
        ])))
        .is_none());
        assert!(extract_gemini_inline_raster(&body(json!([
            { "inlineData": { "mimeType": "text/plain", "data": B64.encode(&png) } }
        ])))
        .is_none());
        assert!(extract_gemini_inline_raster(&body(json!([{ "text": "sorry" }]))).is_none());
        assert_eq!(sniff_raster_mime(&png), Some("image/png"));
    }
}
