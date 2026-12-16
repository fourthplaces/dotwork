//! Out-of-process [`CreativeEngine`] adapter (`RemoteCreativeEngine`).
//!
//! Allows ANY external creative worker (e.g. a Python/CUDA Doodle-to-3D service, a cloud GPU
//! pipeline, or an external agentic service) to plug into Dotwork's universal 2-verb seam
//! over HTTP + streaming NDJSON (`POST <endpoint>/describe` & `POST <endpoint>/explore`)
//! with ZERO edits to Studio, `ExplorationService`, or the channel protocol.

use std::time::Duration;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::exploration::protocol::{
    ArtifactRole, Candidate, CandidateDocPatch, CreativeEngine, CreativeExploreFuture,
    DescribeContext, EngineAvailability, EngineEvent, EngineOffer, ExploreRequest,
    HostCapabilities,
};

/// Inline binary artifact emitted by a remote worker; ingested into Dotwork's scoped CAS store.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteInlineArtifact {
    pub filename: String,
    pub media_type: String,
    pub role: ArtifactRole,
    pub format: String,
    #[serde(default = "default_format_version")]
    pub format_version: u32,
    #[serde(default)]
    pub requires: Vec<String>,
    pub data_base64: String,
}

fn default_format_version() -> u32 {
    1
}

/// Wire event frame streamed line-by-line (NDJSON) by a remote creative engine worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum RemoteWorkerFrame {
    #[serde(rename_all = "camelCase")]
    Progress {
        #[serde(default)]
        slot: Option<usize>,
        label: String,
        #[serde(default)]
        detail: Option<String>,
        #[serde(default)]
        fraction: Option<f32>,
    },
    #[serde(rename_all = "camelCase")]
    Reflection {
        summary: String,
        #[serde(default)]
        interpretation: Option<String>,
        #[serde(default)]
        diff: Option<crate::exploration::protocol::ReflectionDiff>,
        #[serde(default)]
        editable_interpretation: bool,
    },
    #[serde(rename_all = "camelCase")]
    Clarifier {
        id: String,
        question: String,
        #[serde(default)]
        options: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    Candidate {
        slot: usize,
        candidate: Candidate,
        #[serde(default)]
        inline_artifacts: Vec<RemoteInlineArtifact>,
        #[serde(default)]
        doc_patch: Option<CandidateDocPatch>,
    },
    #[serde(rename_all = "camelCase")]
    TasteProposal {
        summary: String,
        delta: crate::exploration::protocol::TasteDelta,
    },
    #[serde(rename_all = "camelCase")]
    Failed {
        slot: usize,
        code: String,
        message: String,
        #[serde(default = "default_retryable")]
        retryable: bool,
    },
    Complete,
}

fn default_retryable() -> bool {
    true
}

/// Out-of-process HTTP/NDJSON [`CreativeEngine`] worker client.
pub struct RemoteCreativeEngine {
    target_id: String,
    endpoint_url: String,
    bearer_token: Option<String>,
    offer: EngineOffer,
    timeout: Duration,
    client: reqwest::Client,
}

fn is_blocked_ipv4(ip: std::net::Ipv4Addr) -> bool {
    let o = ip.octets();
    // Link-local / cloud IMDS (169.254.0.0/16), CGNAT / Alibaba IMDS (100.64.0.0/10),
    // unspecified/current network (0.0.0.0/8), multicast/reserved (>= 224.0.0.0).
    (o[0] == 169 && o[1] == 254)
        || (o[0] == 100 && (o[1] & 0xc0) == 64)
        || o[0] == 0
        || o[0] >= 224
}

fn is_blocked_ipv6(ip: std::net::Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_blocked_ipv4(v4);
    }
    let segs = ip.segments();
    let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
    let is_aws_imds = ip == std::net::Ipv6Addr::new(0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254);
    is_link_local || is_aws_imds || ip.is_unspecified() || ip.is_multicast()
}

/// Fail-closed SSRF validation for remote creative engine endpoints.
/// Rejects userinfo (`@`), non-HTTP(S) schemes, control characters, decimal/hex/octal
/// link-local/IMDS IPv4 literals, IPv4-mapped IPv6, IPv6 link-local (`fe80::/10`),
/// AWS IPv6 IMDS (`fd00:ec2::254`), and cloud metadata domains.
pub(crate) fn validate_remote_engine_url(endpoint_url: &str) -> Result<String, String> {
    let base = endpoint_url.trim().trim_end_matches('/').to_string();
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err("Remote engine endpoint must start with http:// or https://".to_string());
    }
    // Fail closed via strict authority parser (rejects userinfo `@`, CRLF, malformed authorities).
    let parsed_host = crate::config::parse_origin_host(&base)
        .map_err(|e| format!("Refusing malformed remote engine endpoint: {e}"))?;
    let url = reqwest::Url::parse(&base)
        .map_err(|e| format!("Refusing invalid remote engine URL: {e}"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Refusing remote engine endpoint with embedded credentials.".to_string());
    }
    let host_str = url
        .host_str()
        .ok_or_else(|| "Refusing remote engine endpoint without host.".to_string())?;
    let bare_host = host_str
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host_str);
    if let Ok(ip) = bare_host.parse::<std::net::IpAddr>() {
        match ip {
            std::net::IpAddr::V4(v4) if is_blocked_ipv4(v4) => {
                return Err(format!(
                    "Refusing remote engine endpoint targeting link-local or metadata host \"{v4}\"."
                ));
            }
            std::net::IpAddr::V6(v6) if is_blocked_ipv6(v6) => {
                return Err(format!(
                    "Refusing remote engine endpoint targeting link-local or metadata host \"[{v6}]\"."
                ));
            }
            _ => {}
        }
    } else {
        let host_lc = bare_host.to_ascii_lowercase();
        let is_metadata = host_lc == "metadata.google.internal"
            || host_lc == "metadata.goog"
            || host_lc == "metadata"
            || host_lc.ends_with(".metadata.google.internal");
        if is_metadata {
            return Err(format!(
                "Refusing remote engine endpoint targeting metadata host \"{parsed_host}\"."
            ));
        }
    }
    Ok(base)
}

impl RemoteCreativeEngine {
    /// Connect to a remote worker's `POST <endpoint>/describe` endpoint to discover its
    /// [`EngineOffer`] (knobs, accepted inputs, output profiles, N bounds).
    pub async fn connect(
        endpoint_url: &str,
        bearer_token: Option<String>,
        ctx: &DescribeContext,
    ) -> Result<Self, String> {
        let base = validate_remote_engine_url(endpoint_url)?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| format!("build HTTP client: {e}"))?;

        let mut req = client.post(format!("{base}/describe")).json(ctx);
        if let Some(ref tok) = bearer_token {
            req = req.bearer_auth(tok);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("remote engine describe failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "remote engine describe returned HTTP {}",
                resp.status()
            ));
        }
        let offer: EngineOffer = resp
            .json()
            .await
            .map_err(|e| format!("invalid remote EngineOffer JSON: {e}"))?;
        if offer.target_id.trim().is_empty() {
            return Err("remote EngineOffer missing targetId".to_string());
        }
        Ok(Self {
            target_id: offer.target_id.clone(),
            endpoint_url: base,
            bearer_token,
            offer,
            timeout: Duration::from_secs(120),
            client,
        })
    }

    pub fn from_offer(
        endpoint_url: impl Into<String>,
        bearer_token: Option<String>,
        offer: EngineOffer,
    ) -> Result<Self, String> {
        let raw = endpoint_url.into();
        let base = validate_remote_engine_url(&raw)?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| format!("build HTTP client: {e}"))?;
        Ok(Self {
            target_id: offer.target_id.clone(),
            endpoint_url: base,
            bearer_token,
            offer,
            timeout: Duration::from_secs(120),
            client,
        })
    }

    fn ingest_frame(frame: RemoteWorkerFrame, host: &dyn HostCapabilities) -> Result<(), String> {
        match frame {
            RemoteWorkerFrame::Progress {
                slot,
                label,
                detail,
                fraction,
            } => host.emit(EngineEvent::Progress {
                slot,
                label,
                detail,
                fraction,
            }),
            RemoteWorkerFrame::Reflection {
                summary,
                interpretation,
                diff,
                editable_interpretation,
            } => host.emit(EngineEvent::Reflection {
                summary,
                interpretation,
                diff,
                editable_interpretation,
            }),
            RemoteWorkerFrame::Clarifier {
                id,
                question,
                options,
            } => host.emit(EngineEvent::Clarifier {
                id,
                question,
                options,
            }),
            RemoteWorkerFrame::Candidate {
                slot,
                mut candidate,
                inline_artifacts,
                doc_patch,
            } => {
                // Ingest remote inline binaries strictly into Dotwork's scoped CAS artifact store.
                for inline in inline_artifacts {
                    let bytes = B64
                        .decode(inline.data_base64.trim())
                        .map_err(|e| format!("decode remote inline artifact: {e}"))?;
                    let art_ref = host.write_artifact(
                        &bytes,
                        &inline.filename,
                        &inline.media_type,
                        inline.role,
                        &inline.format,
                        inline.format_version,
                        inline.requires,
                    )?;
                    candidate.artifacts.push(art_ref);
                }
                if candidate.target_id.trim().is_empty() {
                    candidate.target_id = "remote/unknown".to_string();
                }
                host.emit(EngineEvent::Candidate {
                    slot,
                    candidate,
                    doc_patch,
                });
            }
            RemoteWorkerFrame::TasteProposal { summary, delta } => {
                host.emit(EngineEvent::TasteProposal { summary, delta });
            }
            RemoteWorkerFrame::Failed {
                slot,
                code,
                message,
                retryable,
            } => host.emit(EngineEvent::Failed {
                slot,
                code,
                message,
                retryable,
            }),
            RemoteWorkerFrame::Complete => {}
        }
        Ok(())
    }
}

impl CreativeEngine for RemoteCreativeEngine {
    fn target_id(&self) -> &str {
        &self.target_id
    }

    fn describe(&self, _ctx: &DescribeContext) -> EngineOffer {
        let mut offer = self.offer.clone();
        if offer.availability == EngineAvailability::Unavailable {
            return offer;
        }
        offer.availability = EngineAvailability::Available;
        offer
    }

    fn explore<'a>(
        &'a self,
        req: &'a ExploreRequest,
        host: &'a dyn HostCapabilities,
    ) -> CreativeExploreFuture<'a> {
        Box::pin(async move {
            let cancel = host.cancellation();
            if cancel.is_cancelled() {
                return Ok(());
            }

            // Materialize referenced immutable input blobs for the remote worker (zero local paths!)
            let mut resolved_inputs = Vec::new();
            for inp in &req.inputs {
                if let Some(ref digest) = inp.digest {
                    if let Ok((mime, bytes)) = host.read_artifact(digest) {
                        resolved_inputs.push(json!({
                            "digest": digest,
                            "mediaType": mime,
                            "dataBase64": B64.encode(bytes),
                        }));
                    }
                }
            }

            let body = json!({
                "request": req,
                "resolvedInputs": resolved_inputs,
                "budget": host.budget(),
            });

            let mut http_req = self
                .client
                .post(format!("{}/explore", self.endpoint_url))
                .timeout(self.timeout)
                .json(&body);
            if let Some(ref tok) = self.bearer_token {
                http_req = http_req.bearer_auth(tok);
            }

            let mut resp = tokio::select! {
                _ = cancel.cancelled() => return Ok(()),
                r = http_req.send() => r.map_err(|e| format!("remote engine explore failed: {e}"))?,
            };
            if !resp.status().is_success() {
                return Err(format!(
                    "remote engine `{}` returned HTTP {}",
                    self.target_id,
                    resp.status()
                ));
            }

            let content_type = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_ascii_lowercase();

            if content_type.contains("application/x-ndjson")
                || content_type.contains("application/jsonl")
                || content_type.contains("text/plain")
            {
                let mut buf = String::new();
                loop {
                    let next_chunk = tokio::select! {
                        _ = cancel.cancelled() => return Ok(()),
                        chunk = resp.chunk() => chunk,
                    };
                    let bytes = match next_chunk {
                        Ok(Some(b)) => b,
                        Ok(None) => break,
                        Err(e) => return Err(format!("read remote stream: {e}")),
                    };
                    buf.push_str(&String::from_utf8_lossy(&bytes));
                    while let Some(nl) = buf.find('\n') {
                        let line = buf[..nl].trim().to_string();
                        buf.drain(..=nl);
                        if line.is_empty() {
                            continue;
                        }
                        if let Ok(frame) = serde_json::from_str::<RemoteWorkerFrame>(&line) {
                            Self::ingest_frame(frame, host)?;
                        }
                    }
                }
                let rem = buf.trim();
                if !rem.is_empty() {
                    if let Ok(frame) = serde_json::from_str::<RemoteWorkerFrame>(rem) {
                        Self::ingest_frame(frame, host)?;
                    }
                }
            } else {
                let text = tokio::select! {
                    _ = cancel.cancelled() => return Ok(()),
                    t = resp.text() => t.map_err(|e| format!("read remote response: {e}"))?,
                };
                if let Ok(frames) = serde_json::from_str::<Vec<RemoteWorkerFrame>>(&text) {
                    for frame in frames {
                        if cancel.is_cancelled() {
                            break;
                        }
                        Self::ingest_frame(frame, host)?;
                    }
                } else if let Ok(val) = serde_json::from_str::<Value>(&text) {
                    if let Some(arr) = val.get("events").and_then(Value::as_array) {
                        for item in arr {
                            if cancel.is_cancelled() {
                                break;
                            }
                            if let Ok(frame) = serde_json::from_value::<RemoteWorkerFrame>(item.clone()) {
                                Self::ingest_frame(frame, host)?;
                            }
                        }
                    }
                }
            }

            Ok(())
        })
    }
}

#[cfg(test)]
mod ssrf_tests {
    use super::*;

    #[test]
    fn remote_engine_url_fails_closed_against_ssrf_bypasses() {
        for blocked in [
            "http://x@169.254.169.254",
            "http://user:pass@127.0.0.1:9100",
            "http://169.254.169.254/latest/meta-data",
            "http://[::ffff:169.254.169.254]/latest/meta-data",
            "http://[::ffff:a9fe:a9fe]/latest/meta-data",
            "http://[fd00:ec2::254]/latest/meta-data",
            "http://[fe80::1]:8080",
            "http://[febf::1]:8080",
            "http://2852039166/latest/meta-data",
            "http://0xa9fea9fe/latest/meta-data",
            "http://100.100.100.200/latest/meta-data",
            "http://metadata.google.internal/computeMetadata/v1",
            "http://metadata.goog/computeMetadata/v1",
            "http://0.0.0.0:9100",
            "file:///etc/passwd",
        ] {
            assert!(
                validate_remote_engine_url(blocked).is_err(),
                "expected SSRF URL to be refused: {blocked}"
            );
        }
        assert_eq!(
            validate_remote_engine_url("http://127.0.0.1:9100/").unwrap(),
            "http://127.0.0.1:9100"
        );
        assert_eq!(
            validate_remote_engine_url("https://worker.example.com/v1/").unwrap(),
            "https://worker.example.com/v1"
        );
    }
}
