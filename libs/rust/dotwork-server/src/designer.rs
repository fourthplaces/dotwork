//! Server-side LLM Designer provider for `dotwork-server`.
//!
//! Keeps API keys (`GEMINI_API_KEY` / `GOOGLE_API_KEY` / `ANTHROPIC_API_KEY`) strictly on the
//! server side and supports vision-capable turns (base64 PNG canvas frames + current interface
//! params/roles/scenes) returning bounded, safe JSON patches applied to the active session.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignerCapabilities {
    pub ready: bool,
    pub provider: String,
    pub model: String,
    pub has_gemini: bool,
    pub has_anthropic: bool,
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
pub type GenerateImageFuture<'a> = Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + Send + 'a>>;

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

    /// Generic image-conditioned illustration generator (e.g. turning rough doodles/sketches into
    /// full-color painted illustrations while preserving silhouette and layout).
    fn generate_image<'a>(
        &'a self,
        _prompt: &'a str,
        _reference_images: &'a [VisionImageInput],
    ) -> GenerateImageFuture<'a> {
        Box::pin(async { Err("Image generation is not supported by this provider.".to_string()) })
    }
}

pub struct LlmDesignerProvider {
    http: reqwest::Client,
    provider: String,
    model: String,
    api_key: String,
    gemini_key: Option<String>,
    image_model: String,
    has_gemini: bool,
    has_anthropic: bool,
}

impl LlmDesignerProvider {
    pub fn from_env() -> Arc<Self> {
        let env_non_empty = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        let pref = env_non_empty("DESIGNER_PROVIDER")
            .unwrap_or_else(|| "auto".to_string())
            .to_ascii_lowercase();
        let gemini_key = env_non_empty("GEMINI_API_KEY").or_else(|| env_non_empty("GOOGLE_API_KEY"));
        let anthropic_key = env_non_empty("ANTHROPIC_API_KEY");
        let has_gemini = gemini_key.is_some();
        let has_anthropic = anthropic_key.is_some();

        let (provider, api_key) = match (pref.as_str(), gemini_key.clone(), anthropic_key) {
            ("gemini", Some(k), _) => ("gemini".to_string(), k),
            ("anthropic", _, Some(k)) => ("anthropic".to_string(), k),
            (_, Some(k), _) => ("gemini".to_string(), k),
            (_, None, Some(k)) => ("anthropic".to_string(), k),
            (_, None, None) => ("none".to_string(), String::new()),
        };

        let model = env_non_empty("DESIGNER_MODEL").unwrap_or_else(|| {
            if provider == "gemini" {
                "gemini-2.5-flash".to_string()
            } else if provider == "anthropic" {
                "claude-sonnet-4-20250514".to_string()
            } else {
                String::new()
            }
        });
        let image_model = env_non_empty("DOTWORK_IMAGE_MODEL")
            .unwrap_or_else(|| "gemini-2.5-flash-image".to_string());

        Arc::new(Self {
            http: reqwest::Client::new(),
            provider,
            model,
            api_key,
            gemini_key,
            image_model,
            has_gemini,
            has_anthropic,
        })
    }
}

impl DesignerProvider for LlmDesignerProvider {
    fn capabilities(&self) -> DesignerCapabilities {
        DesignerCapabilities {
            ready: self.provider != "none" && !self.api_key.is_empty(),
            provider: self.provider.clone(),
            model: self.model.clone(),
            has_gemini: self.has_gemini,
            has_anthropic: self.has_anthropic,
        }
    }

    fn turn<'a>(&'a self, input: &'a DesignerTurnInput) -> DesignerFuture<'a> {
        Box::pin(async move {
            if self.provider == "none" || self.api_key.is_empty() {
                return Err("No LLM provider key configured on dotwork-server (set GEMINI_API_KEY or ANTHROPIC_API_KEY).".to_string());
            }
            let system = build_system_prompt(input);
            let raw_text = match self.provider.as_str() {
                "gemini" => self.call_gemini(&system, input).await?,
                "anthropic" => self.call_anthropic(&system, input).await?,
                other => return Err(format!("Unsupported LLM provider \"{other}\".")),
            };
            let (reply, patch) = parse_designer_response(&raw_text);
            Ok(DesignerTurnOutput {
                provider: self.provider.clone(),
                model: self.model.clone(),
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
            if self.provider == "none" || self.api_key.is_empty() {
                return Err("No LLM provider key configured on dotwork-server (set GEMINI_API_KEY or ANTHROPIC_API_KEY).".to_string());
            }
            let raw_text = match self.provider.as_str() {
                "gemini" => self.call_gemini_raw(system_prompt, user_prompt, images).await?,
                "anthropic" => self.call_anthropic_raw(system_prompt, user_prompt, images).await?,
                other => return Err(format!("Unsupported LLM provider \"{other}\".")),
            };
            extract_json_value(&raw_text)
        })
    }

    fn generate_image<'a>(
        &'a self,
        prompt: &'a str,
        reference_images: &'a [VisionImageInput],
    ) -> GenerateImageFuture<'a> {
        Box::pin(async move {
            let Some(ref key) = self.gemini_key else {
                return Err(
                    "Image generation requires GEMINI_API_KEY or GOOGLE_API_KEY on dotwork-server."
                        .to_string(),
                );
            };
            self.call_gemini_image(key, prompt, reference_images).await
        })
    }
}

impl LlmDesignerProvider {
    async fn call_gemini_image(
        &self,
        key: &str,
        prompt: &str,
        reference_images: &[VisionImageInput],
    ) -> Result<Vec<u8>, String> {
        use base64::engine::general_purpose::STANDARD as B64;
        use base64::Engine as _;

        let mut parts = vec![json!({ "text": prompt })];
        for img in reference_images.iter().take(2) {
            let clean = img.data_base64.split(',').next_back().unwrap_or(&img.data_base64);
            if !clean.is_empty() {
                parts.push(json!({
                    "inline_data": { "mime_type": img.mime_type, "data": clean }
                }));
            }
        }

        let candidates = [
            self.image_model.as_str(),
            "gemini-2.0-flash-preview-image-generation",
            "gemini-2.0-flash-exp-image-generation",
        ];
        let mut last_err = String::new();
        for model in candidates {
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={key}"
            );
            let resp = match self
                .http
                .post(&url)
                .json(&json!({
                    "contents": [{ "role": "user", "parts": parts }],
                    "generationConfig": {
                        "responseModalities": ["IMAGE", "TEXT"],
                        "temperature": 0.65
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
            let body: Value = resp.json().await.map_err(|e| e.to_string())?;
            if let Some(parts_arr) = body
                .pointer("/candidates/0/content/parts")
                .and_then(Value::as_array)
            {
                for part in parts_arr {
                    let b64 = part
                        .pointer("/inlineData/data")
                        .or_else(|| part.pointer("/inline_data/data"))
                        .and_then(Value::as_str);
                    if let Some(data_str) = b64 {
                        if let Ok(bytes) = B64.decode(data_str) {
                            if !bytes.is_empty() {
                                return Ok(bytes);
                            }
                        }
                    }
                }
            }
            last_err = format!("Gemini image ({model}) returned no image bytes.");
        }
        Err(last_err)
    }
    async fn call_gemini_raw(
        &self,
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
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
            self.model, self.api_key
        );
        let resp = self
            .http
            .post(&url)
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
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&json!({
                "model": self.model,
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

    async fn call_gemini(&self, system: &str, input: &DesignerTurnInput) -> Result<String, String> {
        let images: Vec<VisionImageInput> = input
            .frames_base64
            .iter()
            .take(3)
            .map(|f| VisionImageInput {
                mime_type: "image/png".to_string(),
                data_base64: f.clone(),
            })
            .collect();
        self.call_gemini_raw(system, &input.prompt, &images).await
    }

    async fn call_anthropic(&self, system: &str, input: &DesignerTurnInput) -> Result<String, String> {
        let images: Vec<VisionImageInput> = input
            .frames_base64
            .iter()
            .take(3)
            .map(|f| VisionImageInput {
                mime_type: "image/png".to_string(),
                data_base64: f.clone(),
            })
            .collect();
        self.call_anthropic_raw(system, &input.prompt, &images).await
    }
}

fn extract_json_value(raw: &str) -> Result<Value, String> {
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

    if let Ok(val) = serde_json::from_str::<Value>(candidate) {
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
}
