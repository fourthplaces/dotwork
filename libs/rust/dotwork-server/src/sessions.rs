//! Session-centric runtime for `dotwork-server`.
//!
//! `SessionStore` knows nothing about user galleries, authentication, or host databases.
//! A host application (Tauri desktop app, remote web host, or MCP client) opens a session
//! with a `.dotproj` archive, `.dotwork` bundle, or local `skin.json`/`module.json` folder,
//! receives a `session_id`, and hands `{ sessionId, endpoint }` to the portable `@dotwork/studio`.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use dotwork_export::{
    bundle_from_module_dir, bundle_from_skin_source_with_remix, compile, parse_platforms, BuildOptions, Container,
    ExportError, PackedBundle, ReadLimits, Remix, Runners, SlotFill,
};
use dotwork_schema::module::{ParamSpec, PressKind};
use dotwork_schema::skin::{Skin, RECIPE_KEY, SKIN_FILE};
use dotwork_schema::Platform;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio::sync::broadcast;

use crate::designer::{DesignerCapabilities, DesignerPatch, DesignerProvider, DesignerTurnInput, DesignerTurnOutput};
use crate::dotproj::{
    sha256_hex, ConversationMessage, DotprojArchive, PcEntrypoint, ProjectSourceItem, SourceRole,
};
use crate::ingest::{self, AttachmentInput, StyleSuggestionSet, SynthesizedOutput};
use crate::media_export::{
    build_timeline_plan, encode_gif, encode_portable_html, encode_sprite_sheet, encode_svg_glyph,
    encode_video, finalize_loop_frames, ExportArtifact, ExportFormat, ExportProgress,
    ExportRequest, LoopMode,
};
use crate::observe::{
    enforce_locks, now_epoch_ms, shared_live_bridge, ActivityStatus, AwarenessState, CaptureOutput,
    CapturePlan, FrameRenderer, LiveStudioBridge, ParticipantActivity, ParticipantKind,
    ParticipantPresence, SessionObservation, StagingSet, StudioFocus, VariationProposal,
};
use crate::vision::{VisionCapabilities, VisionOp, VisionProvider, VisionResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerInfo {
    pub id: String,
    pub label: String,
    pub kind: String, // "scene" | "cue"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionEvent {
    pub seq: u64,
    pub session_id: String,
    pub event_type: String,
    pub rev: u64,
    pub payload: Value,
}

#[derive(Debug, Clone)]
pub struct SessionDesign {
    pub id: String,
    pub name: String,
    pub skin_hash: Option<String>,
    pub packed: PackedBundle,
    /// Inline JSON representation of the `.dotwork` bundle for instant `@dotwork/player` playback.
    pub bundle_json: String,
    pub interface: Value,
    pub default_roles: BTreeMap<String, String>,
    pub params: Map<String, Value>,
    pub roles: BTreeMap<String, String>,
    pub scene: Option<String>,
    pub drivers: BTreeMap<String, f64>,
    pub slot_assets: BTreeMap<String, (String, Vec<u8>)>,
    pub triggers: Vec<TriggerInfo>,
    pub active_trigger: Option<String>,
}

#[derive(Debug, Clone)]
struct DesignCheckpointState {
    params: Map<String, Value>,
    roles: BTreeMap<String, String>,
    scene: Option<String>,
    active_trigger: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ProjectCheckpoint {
    pub id: String,
    pub rev: u64,
    pub at_ms: u64,
    pub label: String,
    pub by: String,
    pub author: String,
    pub style_id: Option<String>,
    pub engine: Option<String>,
    pub render_module_id: Option<String>,
    pub active_design_id: String,
    design_states: BTreeMap<String, DesignCheckpointState>,
    pc_entries: Vec<PcEntrypoint>,
    pc_files: BTreeMap<String, String>,
    assets: BTreeMap<String, Vec<u8>>,
    preview_png: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCheckpointSummary {
    pub id: String,
    pub rev: u64,
    pub at_ms: u64,
    pub label: String,
    pub by: String,
    pub author: String,
    pub style_id: Option<String>,
    pub engine: Option<String>,
    pub render_module_id: Option<String>,
}

impl ProjectCheckpoint {
    fn summary(&self) -> ProjectCheckpointSummary {
        ProjectCheckpointSummary {
            id: self.id.clone(),
            rev: self.rev,
            at_ms: self.at_ms,
            label: self.label.clone(),
            by: self.by.clone(),
            author: self.author.clone(),
            style_id: self.style_id.clone(),
            engine: self.engine.clone(),
            render_module_id: self.render_module_id.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChatTurnOutcome {
    pub provider: String,
    pub model: String,
    pub reply: String,
    pub patch: DesignerPatch,
    pub resynthesized: bool,
    pub style_id: Option<String>,
    pub engine: Option<String>,
    pub render_module_id: Option<String>,
    pub checkpoint_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub engine: Option<String>,
    pub render_module_id: Option<String>,
    pub rev: u64,
    pub active_design_id: String,
    pub designs: Vec<SessionDesign>,
    pub assets: BTreeMap<String, Vec<u8>>,
    pub preview_png: Option<Vec<u8>>,
    pub sources: Vec<ProjectSourceItem>,
    pub sources_files: BTreeMap<String, Vec<u8>>,
    pub pc_entries: Vec<PcEntrypoint>,
    pub pc_files: BTreeMap<String, String>,
    pub code_files: BTreeMap<String, String>,
    pub engine_files: BTreeMap<String, String>,
    pub html_cache: BTreeMap<String, paperclip_html::HtmlCssOutput>,
    pub conversations: BTreeMap<String, Vec<ConversationMessage>>,
    pub focus: StudioFocus,
    pub awareness: AwarenessState,
    pub staging: StagingSet,
    history: Vec<ProjectCheckpoint>,
    history_cursor: usize,
    next_checkpoint_seq: u64,
    last_style_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummaryInfo {
    pub session_id: String,
    pub title: String,
    pub rev: u64,
    pub active_design_id: String,
    pub design_count: usize,
}

#[derive(Debug, Clone, Default)]
pub struct OpenSessionInput {
    pub title: Option<String>,
    pub engine: Option<String>,
    pub render_module_id: Option<String>,
    pub dotwork_bytes: Option<Vec<u8>>,
    pub filename: Option<String>,
    pub dotproj_bytes: Option<Vec<u8>>,
    pub source_path: Option<PathBuf>,
}

/// Snapshot of all ingested media sources, computed style suggestions, and embedded/derived bytes.
pub struct ProjectSourcesListing {
    pub sources: Vec<ProjectSourceItem>,
    pub suggestions: StyleSuggestionSet,
    pub files: BTreeMap<String, Vec<u8>>,
}

/// Outcome of writing & validating a `.pc` source file inside a session.
pub struct WritePcOutcome {
    pub snapshot: Value,
    pub diagnostics: Vec<paperclip::Diagnostic>,
    pub hot_reloaded: bool,
    pub html_output: Option<paperclip_html::HtmlCssOutput>,
    pub html_patches: Option<Vec<paperclip_html::HtmlPatch>>,
    pub html_patches_by_canvas: BTreeMap<String, Vec<paperclip_html::HtmlPatch>>,
    pub nodes: Option<Vec<paperclip_engine::RenderedNode>>,
}

#[derive(Debug, Clone)]
pub struct ExportedDotwork {
    pub filename: String,
    pub skin_hash: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerCapabilities {
    pub server: String,
    pub version: String,
    pub grpc: bool,
    pub mcp: bool,
    pub designer: DesignerCapabilities,
    pub vision: VisionCapabilities,
}

pub struct SessionStore {
    sessions: RwLock<HashMap<String, Session>>,
    next_id: AtomicU64,
    next_seq: AtomicU64,
    events: broadcast::Sender<SessionEvent>,
    designer: Arc<dyn DesignerProvider>,
    vision: Arc<dyn VisionProvider>,
    synthesizers: Arc<crate::synthesis::SynthesisRegistry>,
    live_bridge: Arc<LiveStudioBridge>,
    fallback_renderer: Option<Arc<dyn FrameRenderer>>,
    active_exports: std::sync::Mutex<HashMap<String, (String, ExportFormat)>>,
    grpc_enabled: bool,
}

impl SessionStore {
    pub fn new(
        designer: Arc<dyn DesignerProvider>,
        vision: Arc<dyn VisionProvider>,
        grpc_enabled: bool,
    ) -> Arc<Self> {
        Self::with_renderer(designer, vision, None, grpc_enabled)
    }

    /// Creates a [`SessionStore`] with an optional pluggable fallback [`FrameRenderer`]
    /// (for headless/remote server environments when no browser Studio WebSocket is attached).
    pub fn with_renderer(
        designer: Arc<dyn DesignerProvider>,
        vision: Arc<dyn VisionProvider>,
        fallback_renderer: Option<Arc<dyn FrameRenderer>>,
        grpc_enabled: bool,
    ) -> Arc<Self> {
        let (events, _) = broadcast::channel(256);
        Arc::new(Self {
            sessions: RwLock::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            next_seq: AtomicU64::new(1),
            events,
            designer,
            vision,
            synthesizers: Arc::new(crate::synthesis::SynthesisRegistry::with_builtins()),
            live_bridge: shared_live_bridge(),
            fallback_renderer,
            active_exports: std::sync::Mutex::new(HashMap::new()),
            grpc_enabled,
        })
    }

    pub fn live_bridge(&self) -> &Arc<LiveStudioBridge> {
        &self.live_bridge
    }

    /// Observe live Studio focus/selection, collaborator awareness, staged variations, and latest canvas preview PNG.
    pub fn observe(&self, session_id: &str) -> Result<SessionObservation, String> {
        let now = now_epoch_ms();
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(SessionObservation {
            snapshot: s.snapshot_json(),
            focus: s.focus.clone(),
            awareness: s.awareness.active_list(now),
            staging: s.staging.clone(),
            preview_png: s.preview_png.clone(),
            live_studio_attached: self.live_bridge.has_live_client(session_id),
        })
    }

    /// Upsert one participant's ephemeral presence on a session (never bumps `rev` or undo).
    /// Also syncs `Session.focus` when a `Human` participant publishes focus state, and optionally
    /// updates the cached `preview_png`.
    pub fn update_presence(
        &self,
        session_id: &str,
        presence: ParticipantPresence,
        preview_png: Option<Vec<u8>>,
    ) -> Result<Vec<ParticipantPresence>, String> {
        let now = now_epoch_ms();
        let (rev, list) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            if presence.kind == ParticipantKind::Human {
                if let Some(ref focus) = presence.focus {
                    s.focus = focus.clone();
                }
            }
            if let Some(png) = preview_png {
                s.preview_png = Some(png);
            }
            s.awareness.upsert(presence, now);
            (s.rev, s.awareness.active_list(now))
        };
        self.emit(
            session_id,
            "presence_changed",
            rev,
            json!({ "participants": list }),
        );
        Ok(list)
    }

    /// Remove a participant from a session's ephemeral awareness table (e.g. on WS disconnect).
    pub fn remove_presence(&self, session_id: &str, participant_id: &str) {
        let now = now_epoch_ms();
        let changed = {
            let mut guard = self.sessions.write().expect("session lock");
            if let Some(s) = guard.get_mut(session_id) {
                let removed = s.awareness.remove(participant_id);
                let pruned = s.awareness.prune_expired(now);
                if removed || pruned {
                    if let Some(human_focus) = s.awareness.primary_human_focus(now).cloned() {
                        s.focus = human_focus;
                    }
                    Some((s.rev, s.awareness.active_list(now)))
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some((rev, list)) = changed {
            self.emit(
                session_id,
                "presence_changed",
                rev,
                json!({ "participants": list }),
            );
        }
    }

    /// Convenience helper for AI agents (built-in Chat, MCP callers, CLI tools) to publish live
    /// co-presence activity without bumping document revision.
    pub fn set_agent_activity(
        &self,
        session_id: &str,
        agent_id: &str,
        name: &str,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
    ) {
        let presence = ParticipantPresence {
            id: agent_id.to_string(),
            kind: ParticipantKind::Agent,
            name: name.to_string(),
            focus: None,
            activity: Some(activity),
            updated_at_ms: now_epoch_ms(),
            ttl_ms,
        };
        let _ = self.update_presence(session_id, presence, None);
    }

    /// Return the current active collaborator & agent presence list for a session.
    pub fn awareness(&self, session_id: &str) -> Result<Vec<ParticipantPresence>, String> {
        let now = now_epoch_ms();
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.awareness.active_list(now))
    }

    /// Capture live single frame, animation filmstrip, or driver sweep via attached Studio (with
    /// graceful single-frame fallback to cached `preview_png` when no live Studio is connected).
    pub async fn capture_visual(
        &self,
        session_id: &str,
        plan: &CapturePlan,
    ) -> Result<CaptureOutput, String> {
        if self.live_bridge.has_live_client(session_id) {
            if let Ok(out) = self.live_bridge.capture(session_id, plan).await {
                if let Some(first) = out.frames.first() {
                    if matches!(plan, CapturePlan::Single { preview_patch: None, .. }) {
                        if let Ok(mut guard) = self.sessions.write() {
                            if let Some(s) = guard.get_mut(session_id) {
                                s.preview_png = Some(first.png_bytes.clone());
                            }
                        }
                    }
                }
                return Ok(out);
            }
        }
        // Pluggable remote/headless renderer fallback (e.g. offscreen wgpu or remote render worker).
        if let Some(ref renderer) = self.fallback_renderer {
            if let Ok(out) = renderer.capture(session_id, plan).await {
                return Ok(out);
            }
        }
        // Final fallback: return cached preview_png when available so offline/headless MCP calls still have eyes.
        let cached = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.preview_png.clone()
        };
        if let Some(png) = cached {
            Ok(CaptureOutput {
                frames: vec![crate::filmstrip::CapturedFrame {
                    label: "cached".to_string(),
                    png_bytes: png.clone(),
                }],
                contact_sheet_png: Some(png),
                metrics: None,
                source: "cached-preview".to_string(),
            })
        } else {
            Err("No live Studio canvas attached and no cached preview available yet. Open this project in Dotwork Studio first.".to_string())
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SessionEvent> {
        self.events.subscribe()
    }

    pub fn capabilities(&self) -> ServerCapabilities {
        ServerCapabilities {
            server: "dotwork-server".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            grpc: self.grpc_enabled,
            mcp: true,
            designer: self.designer.capabilities(),
            vision: self.vision.capabilities(),
        }
    }

    fn emit(&self, session_id: &str, event_type: &str, rev: u64, payload: Value) {
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let _ = self.events.send(SessionEvent {
            seq,
            session_id: session_id.to_string(),
            event_type: event_type.to_string(),
            rev,
            payload,
        });
    }

    pub fn list_sessions(&self) -> Vec<SessionSummaryInfo> {
        let guard = self.sessions.read().expect("session lock");
        let mut out: Vec<_> = guard
            .values()
            .map(|s| SessionSummaryInfo {
                session_id: s.id.clone(),
                title: s.title.clone(),
                rev: s.rev,
                active_design_id: s.active_design_id.clone(),
                design_count: s.designs.len(),
            })
            .collect();
        out.sort_by(|a, b| a.session_id.cmp(&b.session_id));
        out
    }

    pub fn open_session(&self, input: OpenSessionInput) -> Result<(String, u64, Value), String> {
        let num = self.next_id.fetch_add(1, Ordering::Relaxed);
        let id = format!("sess-{num}");

        let mut designs = Vec::new();
        let mut title = input.title.clone().unwrap_or_else(|| "Untitled Project".to_string());
        let mut engine = input.engine.clone();
        let mut render_module_id = input.render_module_id.clone();
        let mut active_design_id = String::new();
        let mut assets = BTreeMap::new();
        let mut preview_png = None;
        let mut sources = Vec::new();
        let mut sources_files = BTreeMap::new();
        let mut pc_entries = Vec::new();
        let mut pc_files = BTreeMap::new();
        let mut code_files = BTreeMap::new();
        let mut engine_files = BTreeMap::new();
        let mut conversations = BTreeMap::new();

        let loaded_proj: Option<DotprojArchive> = if let Some(proj_bytes) =
            input.dotproj_bytes.filter(|b| !b.is_empty())
        {
            Some(DotprojArchive::from_bytes(&proj_bytes)?)
        } else if let Some(ref src_path) = input.source_path {
            if src_path.is_dir() && src_path.join("project.json").is_file() {
                Some(DotprojArchive::from_dir(src_path)?)
            } else {
                None
            }
        } else {
            None
        };

        if let Some(proj) = loaded_proj {
            if input.title.is_none() {
                title = proj.manifest.title.clone();
            }
            if engine.is_none() {
                engine = proj.manifest.engine.clone();
            }
            if render_module_id.is_none() {
                render_module_id = proj.manifest.render_module_id.clone();
            }
            preview_png = proj.preview_png;
            assets = proj.assets;
            sources = proj.manifest.sources;
            sources_files = proj.sources_files;
            pc_entries = proj.manifest.pc_entries;
            pc_files = proj.pc_files;
            code_files = proj.code_files;
            engine_files = proj.engine_files;
            conversations = proj.conversation_logs;
            for entry in &proj.manifest.designs {
                if let Some(raw) = proj.design_bundles.get(&entry.id) {
                    let design = design_from_dotwork_bytes(raw, Some(&entry.id), Some(&entry.name))?;
                    designs.push(design);
                }
            }
            if let Some(active) = proj.manifest.active_design_id {
                if designs.iter().any(|d| d.id == active) {
                    active_design_id = active;
                }
            }
        } else if let Some(dw_bytes) = input.dotwork_bytes.filter(|b| !b.is_empty()) {
            let stem = input
                .filename
                .as_deref()
                .and_then(|f| Path::new(f).file_stem().and_then(OsStr::to_str))
                .map(str::to_string);
            let design = design_from_dotwork_bytes(&dw_bytes, stem.as_deref(), stem.as_deref())?;
            if input.title.is_none() {
                title = design.name.clone();
            }
            active_design_id = design.id.clone();
            designs.push(design);
        } else if let Some(ref src_path) = input.source_path {
            if src_path.is_file() && src_path.extension().and_then(OsStr::to_str) == Some("dotproj") {
                let bytes = std::fs::read(src_path).map_err(|e| format!("read {}: {e}", src_path.display()))?;
                return self.open_session(OpenSessionInput {
                    title: input.title,
                    dotproj_bytes: Some(bytes),
                    ..Default::default()
                });
            }
            if src_path.is_file() && src_path.extension().and_then(OsStr::to_str) == Some("pc") {
                let graph = paperclip::PcGraph::load_fs(src_path)?;
                let target_str = graph.entry_doc()?.effective_target().to_string();
                if let Ok(raw_pc) = std::fs::read_to_string(src_path) {
                    let fname = src_path
                        .file_name()
                        .and_then(OsStr::to_str)
                        .unwrap_or("main.pc")
                        .to_string();
                    let stem_id = src_path
                        .file_stem()
                        .and_then(OsStr::to_str)
                        .unwrap_or("main")
                        .to_string();
                    pc_files.insert(fname.clone(), raw_pc);
                    pc_entries.push(PcEntrypoint {
                        id: stem_id.clone(),
                        path: fname,
                        target: target_str.clone(),
                        label: stem_id,
                        active: true,
                    });
                }
                if target_str == "dotwork/brushwork" {
                    let book = dotwork_paperclip::lower_book(&graph, None)?;
                    if input.title.is_none() {
                        if let Some(ref bname) = book.name {
                            title = bname.clone();
                        }
                    }
                    engine = Some("particle".to_string());
                    assets.insert("book.json".to_string(), book.to_json().into_bytes());
                } else {
                    let packed = load_or_compile_source(src_path)?;
                    let stem = src_path
                        .file_stem()
                        .and_then(OsStr::to_str)
                        .unwrap_or("design");
                    let design = design_from_packed(packed, Some(stem), None)?;
                    if input.title.is_none() {
                        title = design.name.clone();
                    }
                    if engine.is_none() {
                        engine = Some("render-module".to_string());
                    }
                    active_design_id = design.id.clone();
                    designs.push(design);
                }
            } else {
                let packed = load_or_compile_source(src_path)?;
                let stem = src_path
                    .file_stem()
                    .and_then(OsStr::to_str)
                    .unwrap_or("design");
                let design = design_from_packed(packed, Some(stem), None)?;
                if input.title.is_none() {
                    title = design.name.clone();
                }
                active_design_id = design.id.clone();
                designs.push(design);
            }
        }

        if active_design_id.is_empty() {
            if let Some(first) = designs.first() {
                active_design_id = first.id.clone();
            }
        }

        let mut session = Session {
            id: id.clone(),
            title,
            engine,
            render_module_id,
            rev: 1,
            active_design_id,
            designs,
            assets,
            preview_png,
            sources,
            sources_files,
            pc_entries,
            pc_files,
            code_files,
            engine_files,
            html_cache: BTreeMap::new(),
            conversations,
            focus: StudioFocus::default(),
            awareness: AwarenessState::default(),
            staging: StagingSet::default(),
            history: Vec::new(),
            history_cursor: 0,
            next_checkpoint_seq: 0,
            last_style_id: None,
        };
        session.record_checkpoint("Original", "user", "system", None);
        let snap = session.snapshot_json();
        self.sessions.write().expect("session lock").insert(id.clone(), session);
        self.emit(&id, "session_opened", 1, json!({ "sessionId": id }));
        Ok((id, 1, snap))
    }

    pub fn close_session(&self, session_id: &str) -> Result<(), String> {
        let removed = self.sessions.write().expect("session lock").remove(session_id);
        if removed.is_none() {
            return Err(format!("Session \"{session_id}\" not found."));
        }
        self.emit(session_id, "session_closed", 0, json!({ "sessionId": session_id }));
        Ok(())
    }

    pub fn snapshot(&self, session_id: &str) -> Result<(u64, Value), String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok((s.rev, s.snapshot_json()))
    }

    pub fn get_asset(&self, session_id: &str, key: &str) -> Result<Option<Vec<u8>>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let clean = key.trim_start_matches('/');
        Ok(s.assets.get(clean).cloned())
    }

    pub fn import_dotwork(
        &self,
        session_id: &str,
        bytes: &[u8],
        filename: Option<&str>,
        activate: bool,
    ) -> Result<(u64, Value), String> {
        let stem = filename
            .and_then(|f| Path::new(f).file_stem().and_then(OsStr::to_str))
            .unwrap_or("imported");
        let mut design = design_from_dotwork_bytes(bytes, Some(stem), None)?;

        let (rev, snap, design_id) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            // Ensure unique id inside this session if importing another copy.
            if s.designs.iter().any(|d| d.id == design.id) {
                let mut idx = 2usize;
                let base = design.id.clone();
                while s.designs.iter().any(|d| d.id == format!("{base}-{idx}")) {
                    idx += 1;
                }
                design.id = format!("{base}-{idx}");
            }
            let design_id = design.id.clone();
            s.designs.push(design);
            if activate || s.active_design_id.is_empty() {
                s.active_design_id = design_id.clone();
            }
            s.rev += 1;
            (s.rev, s.snapshot_json(), design_id)
        };

        self.emit(
            session_id,
            "dotwork_imported",
            rev,
            json!({ "designId": design_id, "rev": rev }),
        );
        Ok((rev, snap))
    }

    pub fn export_dotwork(
        &self,
        session_id: &str,
        design_id: Option<&str>,
        targets: Option<Vec<String>>,
    ) -> Result<ExportedDotwork, String> {
        let design = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let target_id = design_id
                .filter(|id| !id.is_empty())
                .unwrap_or(s.active_design_id.as_str());
            s.designs
                .iter()
                .find(|d| d.id == target_id)
                .cloned()
                .ok_or_else(|| format!("Design \"{target_id}\" not found in session \"{session_id}\"."))?
        };

        let platforms = match targets {
            Some(list) if !list.is_empty() => Some(parse_platforms(&list.join(",")).map_err(|e| e.to_string())?),
            _ => None,
        };
        let mut remix = Remix {
            platforms,
            scene: design.scene.clone(),
            ..Remix::default()
        };
        for (k, v) in &design.params {
            remix.params.insert(k.clone(), v.clone());
        }
        for (k, hex) in &design.roles {
            remix.roles.insert(k.clone(), hex.clone());
        }
        for (slot_id, (mime, bytes)) in &design.slot_assets {
            remix.slots.insert(
                slot_id.clone(),
                SlotFill::Asset { mime_type: mime.clone(), bytes: bytes.clone() },
            );
        }

        let needs_remix = !remix.params.is_empty()
            || !remix.roles.is_empty()
            || !remix.slots.is_empty()
            || remix.scene.is_some()
            || remix.platforms.is_some();

        let mut final_packed = if needs_remix {
            match compile(&design.packed, &remix, &Runners::new()) {
                Ok((remixed, _)) => remixed,
                // If shader stage requires an external runner not attached, fall back to updating config directly.
                Err(_) => {
                    let mut fallback = design.packed.clone();
                    let targets: HashMap<String, (String, String)> = fallback
                        .bundle
                        .skin
                        .document
                        .interface
                        .params
                        .iter()
                        .map(|p| (p.id.clone(), (p.target.node.clone(), p.target.param.clone())))
                        .collect();
                    for (k, v) in &design.params {
                        if let Some((node_id, param_id)) = targets.get(k) {
                            fallback
                                .bundle
                                .config
                                .params
                                .entry(node_id.clone())
                                .or_default()
                                .insert(param_id.clone(), v.clone());
                        }
                    }
                    for (k, hex) in &design.roles {
                        fallback.bundle.config.roles.insert(k.clone(), hex.clone());
                    }
                    if let Some(ref sc) = design.scene {
                        fallback.bundle.config.scene = Some(sc.clone());
                    }
                    fallback
                }
            }
        } else {
            design.packed.clone()
        };

        if let Some(behavior_js) = self.bundle_session_behavior_js(session_id)? {
            final_packed.behavior_js = Some(behavior_js);
        }

        let bytes = final_packed
            .to_bytes(Container::Auto)
            .map_err(|e| format!("pack .dotwork: {e}"))?;
        let filename = format!("{}.dotwork", design.id);
        let skin_hash = final_packed.bundle.skin_hash.clone();
        Ok(ExportedDotwork { filename, skin_hash, bytes })
    }

    /// Export the active design's canonical `dotwork.skin/v1` recipe (with live session param
    /// overrides baked in as defaults) into clean formatted Paperclip `.pc` source.
    pub fn export_paperclip_source(
        &self,
        session_id: &str,
        design_id: Option<&str>,
    ) -> Result<String, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let d = match design_id.filter(|id| !id.is_empty()) {
            Some(id) => s
                .designs
                .iter()
                .find(|d| d.id == id)
                .ok_or_else(|| format!("Design \"{id}\" not found."))?,
            None => s
                .active_design()
                .ok_or_else(|| "No design loaded in this session.".to_string())?,
        };
        let schema_skin = d
            .packed
            .bundle
            .skin
            .unknown
            .get(RECIPE_KEY)
            .and_then(|v| Skin::from_value(v.clone()).ok())
            .ok_or_else(|| "Active design does not contain a canonical dotwork.skin/v1 recipe.".to_string())?;
        let mut skin = schema_skin
            .to_core()
            .map_err(|e| format!("convert skin to core IR: {e}"))?;
        // Apply live session param overrides onto param defaults so exported `.pc` matches current Studio state
        for param in &mut skin.params {
            if let Some(val) = d.params.get(&param.id) {
                param.default = val.clone();
            } else if let Some(ref role) = param.role {
                if let Some(hex) = d.roles.get(role) {
                    param.default = Value::String(hex.clone());
                }
            }
        }
        let pc_doc = dotwork_paperclip::skin_to_pc(&skin);
        Ok(paperclip::serialize_document(&pc_doc))
    }

    /// Compute the default export filename for a session + format without rendering anything yet.
    pub fn suggested_export_filename(
        &self,
        session_id: &str,
        format: ExportFormat,
    ) -> Result<String, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let stem = s
            .active_design()
            .map(|d| d.id.clone())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| slug_stem(&s.title));
        let ext = format.extension();
        Ok(match format {
            ExportFormat::SpriteSheet => format!("{stem}-sprite.png"),
            ExportFormat::SvgGlyph => format!("{stem}-glyph.svg"),
            _ => format!("{stem}.{ext}"),
        })
    }

    /// Emit live frame-capture progress from an attached Studio WebSocket into `export_progress`.
    pub fn emit_capture_progress(&self, session_id: &str, completed: usize, total: usize) {
        let active = {
            self.active_exports
                .lock()
                .expect("active_exports lock")
                .get(session_id)
                .cloned()
        };
        if let Some((export_id, format)) = active {
            let frac = if total > 0 {
                (completed as f32 / total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let progress = 0.08 + frac * 0.60;
            self.emit_export_progress(ExportProgress {
                export_id,
                session_id: session_id.to_string(),
                format,
                phase: "capturing".to_string(),
                progress,
                completed_frames: Some(completed),
                total_frames: Some(total),
                filename: None,
                path: None,
                bytes: None,
                message: format!("Capturing frame {completed} / {total}…"),
            });
        }
    }

    /// Broadcast an [`ExportProgress`] update over the session event stream (WS + SSE).
    pub fn emit_export_progress(&self, prog: ExportProgress) {
        let rev = self
            .sessions
            .read()
            .ok()
            .and_then(|g| g.get(&prog.session_id).map(|s| s.rev))
            .unwrap_or(0);
        let payload = serde_json::to_value(&prog).unwrap_or_else(|_| json!({}));
        self.emit(&prog.session_id, "export_progress", rev, payload);
    }

    /// Unified multi-format export pipeline (`.dotwork`, Portable `.html`, `.png`, `.svg` Glyph,
    /// looping `.gif`, `.mov`, `.mp4`, and Sprite Sheet) built over `dotwork-export` + `FrameRenderer`.
    pub async fn export_media(
        &self,
        session_id: &str,
        req: ExportRequest,
    ) -> Result<ExportArtifact, String> {
        self.export_media_with_id(session_id, req, None).await
    }

    /// Unified export pipeline with an explicit `export_id` so UI hosts receive live non-blocking
    /// `export_progress` events through `<DotworkStudio onExportProgress={...} />`.
    pub async fn export_media_with_id(
        &self,
        session_id: &str,
        req: ExportRequest,
        export_id: Option<&str>,
    ) -> Result<ExportArtifact, String> {
        let (title, stem, bundle_json, cached_preview) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let design = req
                .design_id
                .as_deref()
                .filter(|id| !id.is_empty())
                .and_then(|id| s.designs.iter().find(|d| d.id == id))
                .or_else(|| s.active_design());
            let stem = design
                .map(|d| d.id.clone())
                .filter(|id| !id.is_empty())
                .unwrap_or_else(|| slug_stem(&s.title));
            let bundle_json = design.map(|d| d.bundle_json.clone()).unwrap_or_default();
            (s.title.clone(), stem, bundle_json, s.preview_png.clone())
        };

        let ext = req.format.extension();
        let filename = match req.format {
            ExportFormat::SpriteSheet => format!("{stem}-sprite.png"),
            ExportFormat::SvgGlyph => format!("{stem}-glyph.svg"),
            _ => format!("{stem}.{ext}"),
        };

        let eid = export_id
            .map(str::to_string)
            .unwrap_or_else(|| format!("exp-{}", self.next_seq.fetch_add(1, Ordering::Relaxed)));
        {
            self.active_exports
                .lock()
                .expect("active_exports lock")
                .insert(session_id.to_string(), (eid.clone(), req.format));
        }
        self.emit_export_progress(ExportProgress {
            export_id: eid.clone(),
            session_id: session_id.to_string(),
            format: req.format,
            phase: "preparing".to_string(),
            progress: 0.04,
            completed_frames: None,
            total_frames: None,
            filename: Some(filename.clone()),
            path: None,
            bytes: None,
            message: format!("Preparing {} export…", ext.to_uppercase()),
        });

        let result: Result<ExportArtifact, String> = match req.format {
            ExportFormat::Dotwork => {
                let exp = self.export_dotwork(session_id, req.design_id.as_deref(), None)?;
                Ok(ExportArtifact {
                    filename: exp.filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes: exp.bytes,
                    frame_count: 1,
                    width: None,
                    height: None,
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::Paperclip => {
                let pc_source = self.export_paperclip_source(session_id, req.design_id.as_deref())?;
                Ok(ExportArtifact {
                    filename: filename.clone(),
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes: pc_source.into_bytes(),
                    frame_count: 1,
                    width: None,
                    height: None,
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::PortableHtml => {
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "capturing".to_string(),
                    progress: 0.35,
                    completed_frames: None,
                    total_frames: None,
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Capturing preview frame…".to_string(),
                });
                let latest_png = match self
                    .capture_visual(
                        session_id,
                        &CapturePlan::Single {
                            at_secs: None,
                            preview_patch: None,
                        },
                    )
                    .await
                {
                    Ok(cap) => cap.contact_sheet_png.or(cached_preview),
                    Err(_) => cached_preview,
                };
                let effective_bundle = if !bundle_json.is_empty() {
                    bundle_json
                } else {
                    self.export_dotwork(session_id, req.design_id.as_deref(), None)
                        .ok()
                        .and_then(|e| String::from_utf8(e.bytes).ok())
                        .unwrap_or_else(|| "{}".to_string())
                };
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "encoding".to_string(),
                    progress: 0.78,
                    completed_frames: None,
                    total_frames: None,
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Packing offline Portable HTML…".to_string(),
                });
                let include_controls = req.include_controls;
                let title_owned = title.clone();
                let bytes = tokio::task::spawn_blocking(move || {
                    encode_portable_html(
                        &title_owned,
                        &effective_bundle,
                        latest_png.as_deref(),
                        include_controls,
                    )
                })
                .await
                .map_err(|e| e.to_string())??;
                Ok(ExportArtifact {
                    filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes,
                    frame_count: 1,
                    width: None,
                    height: None,
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::Png => {
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "capturing".to_string(),
                    progress: 0.45,
                    completed_frames: Some(0),
                    total_frames: Some(1),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Capturing canvas PNG…".to_string(),
                });
                let cap = self
                    .capture_visual(
                        session_id,
                        &CapturePlan::Single {
                            at_secs: None,
                            preview_patch: None,
                        },
                    )
                    .await?;
                let bytes = cap
                    .contact_sheet_png
                    .ok_or_else(|| "No PNG frame captured.".to_string())?;
                let (w, h) = image::load_from_memory(&bytes)
                    .map(|img| (Some(img.width()), Some(img.height())))
                    .unwrap_or((None, None));
                Ok(ExportArtifact {
                    filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes,
                    frame_count: 1,
                    width: w,
                    height: h,
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::SvgGlyph => {
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "capturing".to_string(),
                    progress: 0.35,
                    completed_frames: Some(0),
                    total_frames: Some(1),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Capturing silhouette…".to_string(),
                });
                let cap = self
                    .capture_visual(
                        session_id,
                        &CapturePlan::Single {
                            at_secs: None,
                            preview_patch: None,
                        },
                    )
                    .await?;
                let png = cap
                    .contact_sheet_png
                    .ok_or_else(|| "No frame captured for SVG glyph.".to_string())?;
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "encoding".to_string(),
                    progress: 0.72,
                    completed_frames: Some(1),
                    total_frames: Some(1),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Tracing SVG glyph…".to_string(),
                });
                let threshold = req.glyph_threshold.unwrap_or(0.45);
                let (bytes, w, h) =
                    tokio::task::spawn_blocking(move || encode_svg_glyph(&png, threshold))
                        .await
                        .map_err(|e| e.to_string())??;
                Ok(ExportArtifact {
                    filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes,
                    frame_count: 1,
                    width: Some(w),
                    height: Some(h),
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::Gif | ExportFormat::Mov | ExportFormat::Mp4 | ExportFormat::SpriteSheet => {
                let sampled = build_timeline_plan(&req.timeline);
                let total_samples = match &sampled.plan {
                    CapturePlan::Filmstrip { times, .. } => times.len(),
                    _ => 1,
                };
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "capturing".to_string(),
                    progress: 0.08,
                    completed_frames: Some(0),
                    total_frames: Some(total_samples),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: format!("Capturing 0 / {total_samples} frames…"),
                });
                let cap = self.capture_visual(session_id, &sampled.plan).await?;
                let default_cap_w = match req.format {
                    ExportFormat::Gif => Some(640),
                    ExportFormat::SpriteSheet => Some(280),
                    _ => None,
                };
                let max_w = req.max_width.or(default_cap_w);
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "encoding".to_string(),
                    progress: 0.74,
                    completed_frames: Some(total_samples),
                    total_frames: Some(total_samples),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: format!("Encoding {}…", ext.to_uppercase()),
                });
                let format = req.format;
                let fps = sampled.fps;
                let loop_mode = sampled.loop_mode;
                let (bytes, out_w, out_h, frame_count) = tokio::task::spawn_blocking(move || {
                    let frames = finalize_loop_frames(&cap.frames, &sampled, max_w)?;
                    let count = frames.len();
                    let w = frames.first().map(|f| f.width());
                    let h = frames.first().map(|f| f.height());
                    let (b, ow, oh) = match format {
                        ExportFormat::Gif => encode_gif(&frames, fps).map(|b| (b, w, h))?,
                        ExportFormat::Mov | ExportFormat::Mp4 => {
                            encode_video(&frames, fps, format).map(|b| (b, w, h))?
                        }
                        ExportFormat::SpriteSheet => {
                            encode_sprite_sheet(&frames, max_w.unwrap_or(280))
                                .map(|(b, sw, sh)| (b, Some(sw), Some(sh)))?
                        }
                        _ => unreachable!(),
                    };
                    Ok::<_, String>((b, ow, oh, count))
                })
                .await
                .map_err(|e| e.to_string())??;

                Ok(ExportArtifact {
                    filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes,
                    frame_count,
                    width: out_w,
                    height: out_h,
                    loop_mode,
                })
            }
        };

        {
            self.active_exports
                .lock()
                .expect("active_exports lock")
                .remove(session_id);
        }

        if let Err(ref err) = result {
            self.emit_export_progress(ExportProgress {
                export_id: eid,
                session_id: session_id.to_string(),
                format: req.format,
                phase: "error".to_string(),
                progress: 1.0,
                completed_frames: None,
                total_frames: None,
                filename: None,
                path: None,
                bytes: None,
                message: err.clone(),
            });
        }
        result
    }

    /// Pack the entire session into a `.dotproj` ZIP archive (ready to write to disk by Desktop host).
    pub fn export_dotproj(&self, session_id: &str, preview_png: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
        let session = {
            let guard = self.sessions.read().expect("session lock");
            guard
                .get(session_id)
                .cloned()
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?
        };
        let mut archive = DotprojArchive::new(&session.id, &session.title);
        archive.manifest.engine = session.engine.clone();
        archive.manifest.render_module_id = session.render_module_id.clone();
        archive.preview_png = preview_png.or(session.preview_png);
        archive.assets = session.assets.clone();
        archive.manifest.sources = session.sources.clone();
        archive.sources_files = session.sources_files.clone();
        archive.manifest.pc_entries = session.pc_entries.clone();
        archive.pc_files = session.pc_files.clone();
        archive.code_files = session.code_files.clone();
        archive.engine_files = session.engine_files.clone();
        archive.manifest.conversations = session.conversations.keys().cloned().collect();
        archive.conversation_logs = session.conversations.clone();
        archive.manifest.active_design_id = if session.active_design_id.is_empty() {
            None
        } else {
            Some(session.active_design_id.clone())
        };
        for design in &session.designs {
            let exported = self.export_dotwork(session_id, Some(&design.id), None)?;
            archive.add_design(
                &design.id,
                &design.name,
                exported.bytes,
                Some(exported.skin_hash),
            );
        }
        archive.to_bytes()
    }

    /// Ingest 1 or more raw attachments (images, videos, SVGs, `.pc`, audio, notes) into the
    /// session's immutable `sources/`, regenerate `pc/theme.pc`, and return style suggestions.
    pub fn ingest_attachments(
        &self,
        session_id: &str,
        inputs: Vec<AttachmentInput>,
        author: &str,
    ) -> Result<(Vec<ProjectSourceItem>, StyleSuggestionSet, Value), String> {
        let mut ingested = Vec::with_capacity(inputs.len());
        for inp in inputs {
            ingested.push(ingest::ingest_attachment(inp)?);
        }

        let (added_items, suggestions, rev, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let mut added = Vec::new();
            for item in ingested {
                if let Some(existing) = s.sources.iter().find(|e| e.sha256 == item.item.sha256) {
                    added.push(existing.clone());
                    continue;
                }
                for (k, v) in item.files {
                    s.sources_files.insert(k, v);
                }
                if s.preview_png.is_none() {
                    if let Some(prev) = item.preview_png {
                        s.preview_png = Some(prev);
                    }
                }
                if let Some((pc_name, pc_text)) = item.pc_file {
                    let target = paperclip::parse_document(&pc_text, &pc_name)
                        .map(|d| d.effective_target().to_string())
                        .unwrap_or_else(|_| "any".to_string());
                    let id = Path::new(&pc_name)
                        .file_stem()
                        .and_then(OsStr::to_str)
                        .unwrap_or("imported")
                        .to_string();
                    s.pc_files.insert(pc_name.clone(), pc_text);
                    if !s.pc_entries.iter().any(|e| e.path == pc_name) {
                        s.pc_entries.push(PcEntrypoint {
                            id: id.clone(),
                            path: pc_name,
                            target,
                            label: id,
                            active: false,
                        });
                    }
                }
                added.push(item.item.clone());
                s.sources.push(item.item);
            }

            // Refresh shared pc/theme.pc from all attached media palettes
            let theme_pc = ingest::build_theme_pc(&s.title, &s.sources);
            s.pc_files.insert("theme.pc".to_string(), theme_pc);
            if !s.pc_entries.iter().any(|e| e.path == "theme.pc") {
                s.pc_entries.insert(
                    0,
                    PcEntrypoint {
                        id: "theme".to_string(),
                        path: "theme.pc".to_string(),
                        target: "any".to_string(),
                        label: "Theme Tokens".to_string(),
                        active: false,
                    },
                );
            }

            let suggestions = ingest::suggest_styles_for_sources(&s.sources);
            s.rev += 1;

            if !added.is_empty() {
                let names: Vec<String> = added.iter().map(|a| a.filename.clone()).collect();
                let source_ids: Vec<String> = added.iter().map(|a| a.id.clone()).collect();
                let msg = ConversationMessage {
                    id: format!("msg-{}", now_epoch_ms()),
                    at_ms: now_epoch_ms(),
                    role: "user".to_string(),
                    author: author.to_string(),
                    text: format!(
                        "Attached {} source(s): {}",
                        added.len(),
                        names.join(", ")
                    ),
                    source_ids,
                    pc_files_touched: vec!["theme.pc".to_string()],
                    rev: Some(s.rev),
                    style_id: None,
                };
                s.conversations
                    .entry("main".to_string())
                    .or_default()
                    .push(msg);
            }

            (added, suggestions, s.rev, s.snapshot_json())
        };

        self.emit(
            session_id,
            "sources_updated",
            rev,
            json!({
                "addedCount": added_items.len(),
                "styleSuggestions": suggestions,
                "rev": rev,
            }),
        );
        Ok((added_items, suggestions, snap))
    }

    /// Update the artistic role (`subject`, `style-ref`, `motion-ref`, `palette-ref`, `audio`, `note`)
    /// of an ingested source attachment.
    pub fn set_source_role(
        &self,
        session_id: &str,
        source_id: &str,
        role: SourceRole,
    ) -> Result<Value, String> {
        let (rev, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let item = s
                .sources
                .iter_mut()
                .find(|src| src.id == source_id)
                .ok_or_else(|| format!("Source \"{source_id}\" not found."))?;
            item.role = role;
            s.rev += 1;
            (s.rev, s.snapshot_json())
        };
        self.emit(
            session_id,
            "sources_updated",
            rev,
            json!({ "sourceId": source_id, "role": role, "rev": rev }),
        );
        Ok(snap)
    }

    /// Read a raw or derived file under `sources/` (e.g. `derived/src-1234-thumb.png`).
    pub fn get_source_file(
        &self,
        session_id: &str,
        rel_path: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let clean = rel_path.trim_start_matches('/');
        Ok(s.sources_files.get(clean).cloned())
    }

    /// Return all ingested sources, style suggestions, and embedded/derived file bytes.
    pub fn list_sources(&self, session_id: &str) -> Result<ProjectSourcesListing, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let suggestions = ingest::suggest_styles_for_sources(&s.sources);
        Ok(ProjectSourcesListing {
            sources: s.sources.clone(),
            suggestions,
            files: s.sources_files.clone(),
        })
    }

    /// Engine-agnostic async synthesis: dispatches to whichever registered [`EngineSynthesizer`]
    /// owns `style_id`, gives it a generic [`SynthesisHost`] (Vision, AI Vision JSON, and live
    /// `"synthesis_progress"` event broadcasting), persists any derived artifacts it produced,
    /// and applies its `.pc` / stage outputs cleanly onto the session.
    pub async fn synthesize_style_with_options(
        &self,
        session_id: &str,
        style_id: &str,
        author: &str,
        art_direction: Option<String>,
    ) -> Result<(SynthesizedOutput, Value), String> {
        let (synth, snap, _cp_id) = self
            .synthesize_style_with_options_and_label(
                session_id,
                style_id,
                author,
                art_direction,
                None,
            )
            .await?;
        Ok((synth, snap))
    }

    pub async fn synthesize_style_with_options_and_label(
        &self,
        session_id: &str,
        style_id: &str,
        author: &str,
        art_direction: Option<String>,
        checkpoint_label: Option<String>,
    ) -> Result<(SynthesizedOutput, Value, String), String> {
        let (title, sources, sources_files, rev_now) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            (s.title.clone(), s.sources.clone(), s.sources_files.clone(), s.rev)
        };

        struct StoreSynthesisHost<'a> {
            store: &'a SessionStore,
            session_id: String,
            rev: u64,
        }

        impl crate::synthesis::SynthesisHost for StoreSynthesisHost<'_> {
            fn vision_capabilities(&self) -> crate::vision::VisionCapabilities {
                self.store.vision.capabilities()
            }

            fn ai_capabilities(&self) -> crate::designer::DesignerCapabilities {
                self.store.designer.capabilities()
            }

            fn vision<'a>(
                &'a self,
                op: VisionOp,
                image_bytes: &'a [u8],
            ) -> crate::synthesis::HostVisionFuture<'a> {
                self.store.vision.run(op, image_bytes)
            }

            fn ai_vision_json<'a>(
                &'a self,
                system_prompt: &'a str,
                user_prompt: &'a str,
                images: &'a [crate::designer::VisionImageInput],
            ) -> crate::synthesis::HostAiJsonFuture<'a> {
                self.store
                    .designer
                    .vision_json(system_prompt, user_prompt, images)
            }

            fn report_progress(&self, progress: crate::synthesis::SynthesisProgress) {
                if let Ok(payload) = serde_json::to_value(&progress) {
                    self.store
                        .emit(&self.session_id, "synthesis_progress", self.rev, payload);
                }
            }
        }

        let req = crate::synthesis::SynthesisRequest {
            run_id: format!("synth-{}", now_epoch_ms()),
            style_id: style_id.to_string(),
            title,
            art_direction,
            sources,
            sources_files,
        };
        let host = StoreSynthesisHost {
            store: self,
            session_id: session_id.to_string(),
            rev: rev_now,
        };

        let result = self.synthesizers.synthesize(&req, &host).await?;
        self.apply_synthesized_output_with_label(
            session_id,
            result.output,
            result.derived_updates,
            author,
            checkpoint_label,
        )
    }

    /// Convenience async wrapper calling `synthesize_style_with_options(..., None)`.
    pub async fn synthesize_style_with_vision(
        &self,
        session_id: &str,
        style_id: &str,
        author: &str,
    ) -> Result<(SynthesizedOutput, Value), String> {
        self.synthesize_style_with_options(session_id, style_id, author, None)
            .await
    }

    /// Synchronous fallback synthesis (delegates to `ingest::synthesize_project_style`).
    pub fn synthesize_style(
        &self,
        session_id: &str,
        style_id: &str,
        author: &str,
    ) -> Result<(SynthesizedOutput, Value), String> {
        let (title, sources, sources_files) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            (s.title.clone(), s.sources.clone(), s.sources_files.clone())
        };

        let synth = ingest::synthesize_project_style(style_id, &title, &sources, &sources_files)?;
        let (out, snap, _cp_id) =
            self.apply_synthesized_output_with_label(session_id, synth, vec![], author, None)?;
        Ok((out, snap))
    }

    fn apply_synthesized_output_with_label(
        &self,
        session_id: &str,
        synth: SynthesizedOutput,
        derived_updates: Vec<crate::synthesis::DerivedFileUpdate>,
        author: &str,
        checkpoint_label: Option<String>,
    ) -> Result<(SynthesizedOutput, Value, String), String> {
        let (rev, snap, checkpoint_id) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;

            for upd in derived_updates {
                s.sources_files.insert(upd.artifact.path.clone(), upd.bytes);
                if let Some(src) = s.sources.iter_mut().find(|item| item.id == upd.source_id) {
                    if let Some(pal) = upd.refined_palette {
                        if !pal.is_empty() {
                            src.palette = pal;
                        }
                    }
                    src.derived.retain(|d| d.path != upd.artifact.path);
                    src.derived.push(upd.artifact);
                }
            }

            let palette = ingest::merged_project_palette(&s.sources);

            let mut touched = Vec::new();
            for (path, content) in &synth.pc_files {
                touched.push(path.clone());
                s.pc_files.insert(path.clone(), content.clone());
            }
            for entry in &mut s.pc_entries {
                entry.active = false;
            }
            for new_entry in &synth.pc_entries {
                if let Some(existing) = s.pc_entries.iter_mut().find(|e| e.path == new_entry.path) {
                    existing.target = new_entry.target.clone();
                    existing.label = new_entry.label.clone();
                    existing.active = new_entry.active;
                } else {
                    s.pc_entries.push(new_entry.clone());
                }
            }

            s.engine = Some(synth.engine.clone());
            s.render_module_id = synth.render_module_id.clone();
            s.last_style_id = Some(synth.style_id.clone());

            if let Some(ref book_bytes) = synth.book_json {
                s.assets.insert("book.json".to_string(), book_bytes.clone());
            }
            if let Some(ref prev) = synth.preview_png {
                s.preview_png = Some(prev.clone());
            }

            // If targeting a render-module skin and a design is loaded, bind the extracted palette tokens.
            if synth.render_module_id.is_some() {
                if let Ok(d) = s.active_design_mut() {
                    let keys = ["gap", "deep", "far", "ink", "hot1", "hot2", "hot3"];
                    for (idx, k) in keys.iter().enumerate() {
                        if let Some(hex) = palette.get(idx) {
                            d.params.insert((*k).to_string(), Value::String(hex.clone()));
                        }
                    }
                }
            }

            s.rev += 1;
            let label = checkpoint_label.unwrap_or_else(|| friendly_style_label(&synth.style_id));
            let by = if author.eq_ignore_ascii_case("ai")
                || author.eq_ignore_ascii_case("assistant")
                || author.eq_ignore_ascii_case("mcp")
            {
                "ai"
            } else {
                "user"
            };
            let cp_id = s.record_checkpoint(label, by, author, Some(synth.style_id.clone()));

            let source_ids: Vec<String> = s.sources.iter().map(|src| src.id.clone()).collect();
            let msg = ConversationMessage {
                id: format!("msg-{}", now_epoch_ms()),
                at_ms: now_epoch_ms(),
                role: "assistant".to_string(),
                author: author.to_string(),
                text: synth.summary.clone(),
                source_ids,
                pc_files_touched: touched,
                rev: Some(s.rev),
                style_id: Some(synth.style_id.clone()),
            };
            s.conversations
                .entry("main".to_string())
                .or_default()
                .push(msg);

            (s.rev, s.snapshot_json(), cp_id)
        };

        self.emit(
            session_id,
            "style_synthesized",
            rev,
            json!({
                "styleId": synth.style_id,
                "engine": synth.engine,
                "renderModuleId": synth.render_module_id,
                "summary": synth.summary,
                "checkpointId": checkpoint_id,
                "rev": rev,
            }),
        );
        Ok((synth, snap, checkpoint_id))
    }

    /// Write or update a `.pc` source file inside the session's `pc/` directory, validate against
    /// `TargetSchemaRegistry`, and hot-reload Brushwork `assets/book.json` (preserving sampled
    /// paintings via `asset(..., layer: ...)`!) or live Skin palette tokens.
    pub fn write_pc_file(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
        author: &str,
    ) -> Result<WritePcOutcome, String> {
        let clean = rel_path.trim_start_matches('/').trim_start_matches("pc/");
        if clean.is_empty() || clean.contains("..") {
            return Err(format!("Invalid .pc path \"{rel_path}\"."));
        }
        let parsed = paperclip::parse_document(content, clean).map_err(|e| e.to_string())?;
        let target = parsed.effective_target().to_string();

        let outcome_tuple = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.pc_files.insert(clean.to_string(), content.to_string());
            let stem = Path::new(clean)
                .file_stem()
                .and_then(OsStr::to_str)
                .unwrap_or("main")
                .to_string();
            if let Some(existing) = s.pc_entries.iter_mut().find(|e| e.path == clean) {
                existing.target = target.clone();
            } else {
                s.pc_entries.push(PcEntrypoint {
                    id: stem.clone(),
                    path: clean.to_string(),
                    target: target.clone(),
                    label: stem,
                    active: false,
                });
            }

            // Load full in-memory PcGraph and run TargetSchema validation
            let mut mem = paperclip::MemoryFileLoader::default();
            for (k, v) in &s.pc_files {
                mem = mem.with_file(k.clone(), v.clone());
            }
            let registry = dotwork_paperclip::dotwork_schema_registry();
            let mut diagnostics = Vec::new();
            let mut hot_reloaded = false;

            if let Ok(graph) = paperclip::PcGraph::load(clean, &mem) {
                diagnostics = paperclip::validate_graph(&graph, &registry);
            }

            // Live hot-reload Brushwork (`book.json`) when editing brushwork.pc or ANY Token File
            let brushwork_entries: Vec<String> = if target == "dotwork/brushwork" {
                vec![clean.to_string()]
            } else if target == "any" {
                s.pc_entries
                    .iter()
                    .filter(|e| e.target == "dotwork/brushwork")
                    .map(|e| e.path.clone())
                    .collect()
            } else {
                Vec::new()
            };
            for bw_path in brushwork_entries {
                if let Ok(graph) = paperclip::PcGraph::load(&bw_path, &mem) {
                    // Extract any previously sampled/decomposed paintings so live .pc edits NEVER clobber them!
                    let existing_paintings = s
                        .assets
                        .get("book.json")
                        .and_then(|b| serde_json::from_slice::<Value>(b).ok())
                        .and_then(|v| v.get("paintings").and_then(Value::as_object).cloned())
                        .unwrap_or_default();
                    if let Ok(book) = dotwork_paperclip::lower_book_with_paintings(
                        &graph,
                        None,
                        &existing_paintings,
                    ) {
                        if !book.scenes.is_empty() {
                            s.assets
                                .insert("book.json".to_string(), book.to_json().into_bytes());
                            s.engine = Some("particle".to_string());
                            hot_reloaded = true;
                        }
                    }
                }
            }

            // Live hot-reload Skin palette params when editing ANY Token File on a WGSL skin session
            if target == "any" && s.engine.as_deref() == Some("render-module") {
                if let Ok(graph) = paperclip::PcGraph::load(clean, &mem) {
                    let tokens = graph.collect_visible_tokens(clean);
                    if let Ok(d) = s.active_design_mut() {
                        for (k, expr) in tokens {
                            if matches!(
                                k.as_str(),
                                "gap" | "deep" | "far" | "ink" | "hot1" | "hot2" | "hot3"
                            ) {
                                if let Some(hex) = expr.as_str_like() {
                                    d.params.insert(k, Value::String(hex.to_string()));
                                    hot_reloaded = true;
                                }
                            }
                        }
                    }
                }
            }

            // Live hot-reload & incremental VDOM/CSSOM diffing across ALL dependent `target html` canvases
            let html_entries: Vec<String> = if target == "html" {
                vec![clean.to_string()]
            } else if target == "any" {
                s.pc_entries
                    .iter()
                    .filter(|e| e.target == "html")
                    .map(|e| e.path.clone())
                    .collect()
            } else {
                Vec::new()
            };
            let mut html_output: Option<paperclip_html::HtmlCssOutput> = None;
            let mut html_patches: Option<Vec<paperclip_html::HtmlPatch>> = None;
            let mut html_patches_by_canvas: BTreeMap<String, Vec<paperclip_html::HtmlPatch>> =
                BTreeMap::new();
            let mut nodes: Option<Vec<paperclip_engine::RenderedNode>> = None;
            for html_path in html_entries {
                if let Ok(graph) = paperclip::PcGraph::load(&html_path, &mem) {
                    if let Ok(next_out) = paperclip_html::lower_html_css(&graph) {
                        if let Some(prev_out) = s.html_cache.get(&html_path) {
                            let patches = paperclip_html::diff_html(prev_out, &next_out);
                            if html_patches.is_none() {
                                html_patches = Some(patches.clone());
                            }
                            html_patches_by_canvas.insert(html_path.clone(), patches);
                        }
                        if nodes.is_none() {
                            nodes = Some(paperclip_html::build_html_rendered_tree(&next_out));
                        }
                        s.html_cache.insert(html_path, next_out.clone());
                        if html_output.is_none() {
                            html_output = Some(next_out);
                        }
                        hot_reloaded = true;
                    }
                }
            }

            s.rev += 1;
            let by = if author.eq_ignore_ascii_case("ai")
                || author.eq_ignore_ascii_case("assistant")
                || author.eq_ignore_ascii_case("mcp")
            {
                "ai"
            } else {
                "user"
            };
            s.record_checkpoint(format!("Edited pc/{clean}"), by, author, s.last_style_id.clone());
            s.conversations
                .entry("main".to_string())
                .or_default()
                .push(ConversationMessage {
                    id: format!("msg-{}", now_epoch_ms()),
                    at_ms: now_epoch_ms(),
                    role: "assistant".to_string(),
                    author: author.to_string(),
                    text: format!(
                        "Updated `pc/{clean}` (target: `{target}`{}).",
                        if hot_reloaded { ", hot-reloaded canvas" } else { "" }
                    ),
                    source_ids: Vec::new(),
                    pc_files_touched: vec![clean.to_string()],
                    rev: Some(s.rev),
                    style_id: None,
                });
            (
                s.rev,
                s.snapshot_json(),
                diagnostics,
                hot_reloaded,
                html_output,
                html_patches,
                html_patches_by_canvas,
                nodes,
            )
        };

        let (
            rev,
            snap,
            diagnostics,
            hot_reloaded,
            html_output,
            html_patches,
            html_patches_by_canvas,
            nodes,
        ) = outcome_tuple;

        self.emit(
            session_id,
            "pc_updated",
            rev,
            json!({
                "path": clean,
                "target": target,
                "hotReloaded": hot_reloaded,
                "diagnostics": diagnostics,
                "htmlPatches": html_patches,
                "htmlPatchesByCanvas": html_patches_by_canvas,
                "rev": rev
            }),
        );
        Ok(WritePcOutcome {
            snapshot: snap,
            diagnostics,
            hot_reloaded,
            html_output,
            html_patches,
            html_patches_by_canvas,
            nodes,
        })
    }

    /// Build the Project Graph Index classifying every `pc/*.pc` file cleanly into:
    /// - `tokenFiles` (pure untargeted tokens shared across EVERY engine)
    /// - `styleLibraries` (engine-scoped reusable styles & triggers)
    /// - `canvases` (engine-scoped renderable canvases with declarative `EngineCapabilities`)
    /// - `embeddableWidgets` (public components mountable inside engines with `supportsChildMounts`)
    /// - `allTokens` (merged map of universal token values across all Token Files)
    pub fn project_pc_index(&self, session_id: &str) -> Result<Value, String> {
        let sessions = self.sessions.read().expect("session lock");
        let s = sessions
            .get(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;

        let reg = session_engine_registry(&s.engine_files);
        let caps_by_target: BTreeMap<String, paperclip_engine::EngineCapabilities> = reg
            .capabilities_list()
            .into_iter()
            .map(|c| (c.target_id.clone(), c))
            .collect();

        let mut token_files = Vec::new();
        let mut style_libraries = Vec::new();
        let mut canvases = Vec::new();
        let mut embeddable_widgets = Vec::new();
        let mut all_tokens = Map::new();

        for (path, src) in &s.pc_files {
            let Ok(doc) = paperclip::parse_document(src, path) else {
                continue;
            };
            match doc.classify_kind() {
                paperclip::PcFileKind::TokenFile => {
                    let mut file_tokens = Map::new();
                    for tok in &doc.tokens {
                        if tok.is_public {
                            let val = paperclip::expr_to_json_value(&tok.value);
                            file_tokens.insert(tok.name.clone(), val.clone());
                            all_tokens.insert(tok.name.clone(), val);
                        }
                    }
                    collect_ns_tokens("", &doc.namespaces, &mut file_tokens, &mut all_tokens);
                    token_files.push(json!({
                        "path": path,
                        "tokens": file_tokens,
                    }));
                }
                paperclip::PcFileKind::StyleLibrary { target } => {
                    let styles: Vec<String> = doc
                        .styles
                        .iter()
                        .filter(|st| st.is_public)
                        .filter_map(|st| st.name.clone())
                        .collect();
                    let triggers: Vec<String> = doc
                        .triggers
                        .iter()
                        .filter(|tr| tr.is_public)
                        .map(|tr| tr.name.clone())
                        .collect();
                    style_libraries.push(json!({
                        "path": path,
                        "target": target,
                        "styles": styles,
                        "triggers": triggers,
                    }));
                }
                paperclip::PcFileKind::Canvas { target } => {
                    let components: Vec<String> =
                        doc.components.iter().map(|c| c.name.clone()).collect();
                    for comp in &doc.components {
                        if comp.is_public {
                            embeddable_widgets.push(json!({
                                "path": path,
                                "target": target,
                                "component": comp.name,
                            }));
                        }
                    }
                    let label = s
                        .pc_entries
                        .iter()
                        .find(|e| e.path == *path)
                        .map(|e| e.label.clone())
                        .unwrap_or_else(|| path.trim_end_matches(".pc").to_string());
                    let capabilities = caps_by_target.get(&target).cloned();
                    canvases.push(json!({
                        "path": path,
                        "target": target,
                        "label": label,
                        "components": components,
                        "capabilities": capabilities,
                    }));
                }
            }
        }

        Ok(json!({
            "tokenFiles": token_files,
            "styleLibraries": style_libraries,
            "canvases": canvases,
            "embeddableWidgets": embeddable_widgets,
            "allTokens": all_tokens,
        }))
    }

    /// Create a new sibling `.pc` Canvas targeting a specific rendering engine (`html`,
    /// `dotwork/skin`, or `dotwork/brushwork`), automatically ensuring a pure `pc/theme.pc`
    /// Token File exists in the project.
    pub fn create_canvas_pc(
        &self,
        session_id: &str,
        target: &str,
        name: Option<&str>,
        author: &str,
    ) -> Result<(String, WritePcOutcome), String> {
        let (title, sources, existing_files) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            (
                s.title.clone(),
                s.sources.clone(),
                s.pc_files.keys().cloned().collect::<Vec<_>>(),
            )
        };

        // Ensure pure `theme.pc` Token File exists first
        if !existing_files.iter().any(|k| k == "theme.pc") {
            let theme_pc = crate::ingest::build_theme_pc(&title, &sources);
            let _ = self.write_pc_file(session_id, "theme.pc", &theme_pc, author)?;
        }

        let base_stem = name
            .map(|n| {
                n.trim()
                    .trim_end_matches(".pc")
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| match target {
                "html" => "card".to_string(),
                "dotwork/skin" => "skin".to_string(),
                "dotwork/brushwork" => "brushwork".to_string(),
                other => other.replace('/', "-"),
            });

        let mut candidate = format!("{base_stem}.pc");
        let mut idx = 2usize;
        while existing_files.contains(&candidate) {
            candidate = format!("{base_stem}-{idx}.pc");
            idx += 1;
        }

        let comp_name = base_stem
            .split(['-', '_'])
            .filter(|s| !s.is_empty())
            .map(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<String>();
        let comp_name = if comp_name.is_empty() {
            "Canvas".to_string()
        } else {
            comp_name
        };

        let content = match target {
            "html" => format!(
                "target html\n\n\
import \"./theme.pc\" as theme\n\n\
public style cardSurface {{\n\
  background: var(theme.surface)\n\
  color: var(theme.ink)\n\
  border: 1px solid var(theme.border)\n\
  border-radius: var(theme.radius)\n\
}}\n\n\
/** @frame(x: 40, y: 40, width: 480, height: 260) */\n\
public component {comp_name} {{\n\
  prop title = \"{}\"\n\
  variant hovered trigger {{ \":hover\", \":focus-visible\" }}\n\
  render article root {{\n\
    style extends cardSurface {{\n\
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
            ),
            "dotwork/skin" => format!(
                "target dotwork/skin\n\n\
import \"./theme.pc\" as theme\n\n\
public component {comp_name} {{\n\
  namespace ink {{\n\
    prop lines = var(theme.ink) {{ bind: \"ink\", label: \"Lines\", role: ink }}\n\
    prop deep  = var(theme.deep) {{ label: \"Deep\" }}\n\
    prop far   = var(theme.far) {{ label: \"Far\" }}\n\
    prop gap   = var(theme.gap) {{ label: \"Gap\", role: paper }}\n\
  }}\n\
  namespace stream {{\n\
    prop hot1 = var(theme.hot1) {{ label: \"Accent 1\", role: accent }}\n\
    prop hot2 = var(theme.hot2) {{ label: \"Accent 2\" }}\n\
    prop hot3 = var(theme.hot3) {{ label: \"Accent 3\" }}\n\
  }}\n\
  variant calm trigger {{ tap }}\n\
  render Skin(temporal: continuous, mixSpace: oklab) {{\n\
    Pass main(kind: wgsl, entry: \"shaders/main.wgsl\")\n\
  }}\n\
}}\n"
            ),
            "dotwork/brushwork" => format!(
                "target dotwork/brushwork\n\n\
import \"./theme.pc\" as theme\n\n\
public component {comp_name} {{\n\
  render Book(title: \"{}\") {{\n\
    Scene opening(bg: var(theme.gap)) {{\n\
      Entity subject(dots: 6000) {{\n\
        style {{\n\
          color: var(theme.ink)\n\
        }}\n\
        Flow drift(kind: \"wander\", far: 0.03, duration: 9s)\n\
      }}\n\
    }}\n\
  }}\n\
}}\n",
                title.replace('"', "'")
            ),
            other => format!(
                "target {other}\n\n\
import \"./theme.pc\" as theme\n\n\
public component {comp_name} {{\n\
  prop accent = var(theme.ink)\n\
  render Stage root {{\n\
    style {{ color: var(theme.ink) }}\n\
  }}\n\
}}\n"
            ),
        };

        let outcome = self.write_pc_file(session_id, &candidate, &content, author)?;
        Ok((candidate, outcome))
    }

    /// Compile any `.pc` file in the session through [`dotwork_paperclip::dotwork_engine_registry`]
    /// (returning `targetId`, `capabilities`, `nodes`, `payload`, and `diagnostics`).
    /// For `target html`, also seeds `html_cache` so subsequent edits stream minimal [`HtmlPatch`]es!
    pub fn compile_pc_engine(&self, session_id: &str, pc_path: &str) -> Result<Value, String> {
        let clean = pc_path.trim_start_matches('/').trim_start_matches("pc/");
        let mut sessions = self.sessions.write().expect("session lock");
        let s = sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        if !s.pc_files.contains_key(clean) {
            return Err(format!("Paperclip file \"{clean}\" not found."));
        }
        let mut mem = paperclip::MemoryFileLoader::default();
        for (k, v) in &s.pc_files {
            mem = mem.with_file(k.clone(), v.clone());
        }
        let graph = paperclip::PcGraph::load(clean, &mem)?;
        let reg = session_engine_registry(&s.engine_files);
        let diagnostics = paperclip::validate_graph(&graph, &reg.schema_registry());
        let compiled = reg.compile(&graph)?;
        if compiled.target_id == "html" {
            if let Ok(out) = paperclip_html::lower_html_css(&graph) {
                s.html_cache.insert(clean.to_string(), out);
            }
        }
        Ok(json!({
            "targetId": compiled.target_id,
            "capabilities": compiled.capabilities,
            "nodes": compiled.nodes,
            "payload": compiled.payload,
            "diagnostics": diagnostics,
        }))
    }

    pub fn read_pc_file(&self, session_id: &str, rel_path: &str) -> Result<Option<String>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let clean = rel_path.trim_start_matches('/').trim_start_matches("pc/");
        Ok(s.pc_files.get(clean).cloned())
    }

    pub fn list_pc_files(
        &self,
        session_id: &str,
    ) -> Result<(Vec<PcEntrypoint>, BTreeMap<String, String>), String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok((s.pc_entries.clone(), s.pc_files.clone()))
    }

    pub fn list_code_files(&self, session_id: &str) -> Result<BTreeMap<String, String>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.code_files.clone())
    }

    pub fn read_code_file(&self, session_id: &str, rel_path: &str) -> Result<Option<String>, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.code_files.get(&clean).cloned())
    }

    pub fn write_code_file(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
    ) -> Result<Value, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let (rev, all_code) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.code_files.insert(clean.clone(), content.to_string());
            s.rev += 1;
            (s.rev, s.code_files.clone())
        };

        let bundle = crate::code_bundler::bundle_code_entry(
            &all_code,
            &clean,
            crate::code_bundler::BundleTarget::WebEsm,
        );
        self.emit(
            session_id,
            "code_updated",
            rev,
            json!({
                "path": clean,
                "bundleOk": bundle.ok,
                "diagnostics": bundle.diagnostics,
            }),
        );
        Ok(json!({
            "path": clean,
            "rev": rev,
            "bundleOk": bundle.ok,
            "bundler": bundle.bundler,
            "diagnostics": bundle.diagnostics,
        }))
    }

    pub fn bundle_code_file(
        &self,
        session_id: &str,
        rel_path: &str,
        target: crate::code_bundler::BundleTarget,
    ) -> Result<crate::code_bundler::BundleOutput, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let code_files = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.code_files.clone()
        };
        Ok(crate::code_bundler::bundle_code_entry(&code_files, &clean, target))
    }

    /// Collect and bundle any `script(..., target: "behavior")` referenced by `.pc` files (or
    /// fallback `code/behavior.ts` / `code/behavior.js`) into a portable ES2020 `behavior.js`.
    pub fn bundle_session_behavior_js(&self, session_id: &str) -> Result<Option<String>, String> {
        let (pc_files, code_files) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            (s.pc_files.clone(), s.code_files.clone())
        };
        if code_files.is_empty() {
            return Ok(None);
        }

        // 1. Look for explicit `script(..., target: "behavior")` in any `.pc` file
        let mut behavior_entry: Option<String> = None;
        for (path, src) in &pc_files {
            if let Ok(doc) = paperclip::parse_document(src, path) {
                for comp in &doc.components {
                    for sdecl in &comp.scripts {
                        let mut src_val = None;
                        let mut target_val = None;
                        for (k, v) in &sdecl.args {
                            if let Some(text) = v.as_str_like() {
                                if k == "src" {
                                    src_val = Some(text.to_string());
                                } else if k == "target" {
                                    target_val = Some(text.to_string());
                                }
                            }
                        }
                        if target_val.as_deref() == Some("behavior") {
                            if let Some(raw_src) = src_val {
                                let normalized = raw_src
                                    .trim_start_matches("../")
                                    .trim_start_matches("./")
                                    .trim_start_matches("code/");
                                if code_files.contains_key(normalized) {
                                    behavior_entry = Some(normalized.to_string());
                                    break;
                                }
                            }
                        }
                    }
                    if behavior_entry.is_some() {
                        break;
                    }
                }
            }
            if behavior_entry.is_some() {
                break;
            }
        }

        // 2. Fallback to conventional `code/behavior.ts` or `code/behavior.js`
        if behavior_entry.is_none() {
            for candidate in ["behavior.ts", "behavior.js"] {
                if code_files.contains_key(candidate) {
                    behavior_entry = Some(candidate.to_string());
                    break;
                }
            }
        }

        let Some(entry) = behavior_entry else {
            return Ok(None);
        };
        let out = crate::code_bundler::bundle_code_entry(
            &code_files,
            &entry,
            crate::code_bundler::BundleTarget::PortableBehavior,
        );
        if !out.ok {
            let summary = out
                .diagnostics
                .iter()
                .map(|d| d.message.as_str())
                .collect::<Vec<_>>()
                .join("; ");
            return Err(format!("failed to bundle behavior.js from code/{entry}: {summary}"));
        }
        Ok(Some(out.js))
    }

    /// Single-call AI validation endpoint: validates every `.pc` file against the active
    /// `TargetSchemaRegistry`, optionally checks `code/` bundling, and returns structured
    /// diagnostics + schemas so an AI can self-correct in one turn.
    pub fn validate_pc_workspace(
        &self,
        session_id: &str,
        check_code: bool,
    ) -> Result<Value, String> {
        let (pc_files, code_files, engine_files) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            (s.pc_files.clone(), s.code_files.clone(), s.engine_files.clone())
        };

        let reg = session_engine_registry(&engine_files);
        let schemas = reg.schema_registry();

        let mut loader = paperclip::MemoryFileLoader::default();
        for (k, v) in &pc_files {
            loader = loader.with_file(k.clone(), v.clone());
        }

        let mut pc_diagnostics = Vec::new();
        let mut all_ok = true;
        for path in pc_files.keys() {
            match paperclip::PcGraph::load(path, &loader) {
                Ok(graph) => {
                    let diags = paperclip::validate_graph(&graph, &schemas);
                    for d in diags {
                        if matches!(d.severity, paperclip::DiagnosticSeverity::Error) {
                            all_ok = false;
                        }
                        pc_diagnostics.push(json!({
                            "file": d.file,
                            "severity": d.severity,
                            "code": d.code,
                            "message": d.message,
                            "line": d.line,
                            "col": d.col,
                        }));
                    }
                }
                Err(err) => {
                    all_ok = false;
                    pc_diagnostics.push(json!({
                        "file": path,
                        "severity": "error",
                        "code": "pc.parse",
                        "message": err,
                    }));
                }
            }
        }

        let mut code_diagnostics = Vec::new();
        if check_code {
            for path in code_files.keys() {
                let res = crate::code_bundler::bundle_code_entry(
                    &code_files,
                    path,
                    crate::code_bundler::BundleTarget::WebEsm,
                );
                if !res.ok {
                    all_ok = false;
                }
                for d in res.diagnostics {
                    code_diagnostics.push(d);
                }
            }
        }

        Ok(json!({
            "ok": all_ok,
            "pcFiles": pc_files.keys().cloned().collect::<Vec<_>>(),
            "codeFiles": code_files.keys().cloned().collect::<Vec<_>>(),
            "pcDiagnostics": pc_diagnostics,
            "codeDiagnostics": code_diagnostics,
            "schemas": schemas.list(),
        }))
    }

    pub fn list_engine_files(&self, session_id: &str) -> Result<Value, String> {
        let engine_files = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.engine_files.clone()
        };
        let reg = session_engine_registry(&engine_files);
        // Group custom engines by folder (`<name>/schema.json`, `<name>/engine.ts`)
        let mut custom = Vec::new();
        let mut folders: BTreeMap<String, (Option<String>, Option<String>)> = BTreeMap::new();
        for path in engine_files.keys() {
            if let Some((folder, file)) = path.split_once('/') {
                let entry = folders.entry(folder.to_string()).or_insert((None, None));
                if file == "schema.json" {
                    entry.0 = Some(path.clone());
                } else if file == "engine.ts" || file == "engine.tsx" || file == "engine.js" {
                    entry.1 = Some(path.clone());
                }
            }
        }
        for (folder, (schema_path, entry_path)) in folders {
            let target_id = schema_path
                .as_ref()
                .and_then(|p| engine_files.get(p))
                .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
                .and_then(|v| v.get("id").and_then(Value::as_str).map(str::to_string))
                .unwrap_or_else(|| format!("custom/{folder}"));
            let label = schema_path
                .as_ref()
                .and_then(|p| engine_files.get(p))
                .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
                .and_then(|v| v.get("label").and_then(Value::as_str).map(str::to_string))
                .unwrap_or_else(|| folder.clone());
            custom.push(json!({
                "folder": folder,
                "targetId": target_id,
                "label": label,
                "schemaPath": schema_path,
                "entryPath": entry_path,
            }));
        }
        Ok(json!({
            "files": engine_files,
            "customEngines": custom,
            "capabilities": reg.capabilities_list(),
        }))
    }

    pub fn read_engine_file(&self, session_id: &str, rel_path: &str) -> Result<Option<String>, String> {
        let clean = normalize_engine_path(rel_path)?;
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.engine_files.get(&clean).cloned())
    }

    pub fn write_engine_file(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
    ) -> Result<Value, String> {
        let clean = normalize_engine_path(rel_path)?;
        if clean.ends_with("schema.json") {
            let _: paperclip::TargetSchema = serde_json::from_str(content)
                .map_err(|e| format!("invalid TargetSchema JSON in engines/{clean}: {e}"))?;
        }
        let (rev, all_engines) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.engine_files.insert(clean.clone(), content.to_string());
            s.rev += 1;
            (s.rev, s.engine_files.clone())
        };

        let bundle = if clean.ends_with(".ts") || clean.ends_with(".tsx") || clean.ends_with(".js") {
            Some(crate::code_bundler::bundle_code_entry(
                &all_engines,
                &clean,
                crate::code_bundler::BundleTarget::WebEsm,
            ))
        } else {
            None
        };
        let bundle_ok = bundle.as_ref().map(|b| b.ok).unwrap_or(true);
        let diagnostics = bundle.map(|b| b.diagnostics).unwrap_or_default();

        self.emit(
            session_id,
            "engine_updated",
            rev,
            json!({
                "path": clean,
                "bundleOk": bundle_ok,
                "diagnostics": diagnostics,
            }),
        );
        Ok(json!({
            "path": clean,
            "rev": rev,
            "bundleOk": bundle_ok,
            "diagnostics": diagnostics,
        }))
    }

    pub fn bundle_engine_file(
        &self,
        session_id: &str,
        rel_path: &str,
    ) -> Result<crate::code_bundler::BundleOutput, String> {
        let clean = normalize_engine_path(rel_path)?;
        let engine_files = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.engine_files.clone()
        };
        Ok(crate::code_bundler::bundle_code_entry(
            &engine_files,
            &clean,
            crate::code_bundler::BundleTarget::WebEsm,
        ))
    }

    pub fn append_conversation(
        &self,
        session_id: &str,
        thread: &str,
        mut msg: ConversationMessage,
    ) -> Result<ConversationMessage, String> {
        let thread_name = if thread.trim().is_empty() { "main" } else { thread.trim() };
        if msg.id.trim().is_empty() {
            msg.id = format!("msg-{}", now_epoch_ms());
        }
        if msg.at_ms == 0 {
            msg.at_ms = now_epoch_ms();
        }
        let rev = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            if msg.rev.is_none() {
                msg.rev = Some(s.rev);
            }
            s.conversations
                .entry(thread_name.to_string())
                .or_default()
                .push(msg.clone());
            s.rev
        };
        self.emit(
            session_id,
            "conversation_appended",
            rev,
            json!({ "thread": thread_name, "message": msg }),
        );
        Ok(msg)
    }

    pub fn read_conversation(
        &self,
        session_id: &str,
        thread: &str,
    ) -> Result<Vec<ConversationMessage>, String> {
        let thread_name = if thread.trim().is_empty() { "main" } else { thread.trim() };
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.conversations.get(thread_name).cloned().unwrap_or_default())
    }

    pub fn dispatch_command(
        &self,
        session_id: &str,
        command: &str,
        params: &Value,
        origin: &str,
        expected_rev: Option<u64>,
    ) -> Result<(u64, Value), String> {
        let (rev, snap, restored_payload) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            if let Some(exp) = expected_rev.filter(|&r| r > 0) {
                if s.rev != exp {
                    return Err(format!("Revision conflict: expected {exp}, session is at {}.", s.rev));
                }
            }

            let mut restored_cp: Option<ProjectCheckpointSummary> = None;
            let mut post_checkpoint: Option<(String, &str)> = None;

            match command {
                "title.set" => {
                    if let Some(t) = params.get("title").and_then(Value::as_str) {
                        s.title = t.to_string();
                    }
                }
                "design.select" => {
                    let id = params
                        .get("designId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "design.select requires designId".to_string())?;
                    if !s.designs.iter().any(|d| d.id == id) {
                        return Err(format!("Unknown designId \"{id}\""));
                    }
                    s.active_design_id = id.to_string();
                }
                "design.remove" => {
                    let id = params
                        .get("designId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "design.remove requires designId".to_string())?;
                    s.designs.retain(|d| d.id != id);
                    if s.active_design_id == id {
                        s.active_design_id = s.designs.first().map(|d| d.id.clone()).unwrap_or_default();
                    }
                }
                "params.set" => {
                    let locked = if origin != "designer" {
                        s.focus.locked_params.clone()
                    } else {
                        Vec::new()
                    };
                    let values = params
                        .get("values")
                        .and_then(Value::as_object)
                        .or_else(|| params.as_object())
                        .ok_or_else(|| "params.set requires an object of values".to_string())?;
                    let d = s.active_design_mut()?;
                    let mut keys_changed = Vec::new();
                    for (k, v) in values {
                        if k == "values" {
                            continue;
                        }
                        let bare = k.strip_prefix("param.").unwrap_or(k);
                        if locked.iter().any(|l| l == k || l.strip_prefix("param.").unwrap_or(l) == bare) {
                            continue;
                        }
                        d.params.insert(k.clone(), v.clone());
                        keys_changed.push(bare.to_string());
                    }
                    let label = if keys_changed.len() == 1 {
                        format!("Adjusted {}", keys_changed[0])
                    } else {
                        "Adjusted parameters".to_string()
                    };
                    let by = if origin == "designer" { "user" } else { "ai" };
                    post_checkpoint = Some((label, by));
                }
                "roles.set" => {
                    let d = s.active_design_mut()?;
                    let values = params
                        .get("roles")
                        .and_then(Value::as_object)
                        .or_else(|| params.as_object())
                        .ok_or_else(|| "roles.set requires role hex colors".to_string())?;
                    for (k, v) in values {
                        if let Some(hex) = v.as_str() {
                            d.roles.insert(k.clone(), hex.to_string());
                        }
                    }
                    let by = if origin == "designer" { "user" } else { "ai" };
                    post_checkpoint = Some(("Updated palette roles".to_string(), by));
                }
                "scene.set" | "trigger.select" => {
                    let d = s.active_design_mut()?;
                    let mut chosen = None;
                    if let Some(id) = params
                        .get("scene")
                        .or_else(|| params.get("trigger"))
                        .or_else(|| params.get("id"))
                        .and_then(Value::as_str)
                    {
                        chosen = Some(id.to_string());
                        d.active_trigger = Some(id.to_string());
                        if d.triggers.iter().any(|t| t.id == id && t.kind == "scene") {
                            d.scene = Some(id.to_string());
                        }
                    }
                    let label = chosen
                        .map(|id| format!("State: {id}"))
                        .unwrap_or_else(|| "Changed state".to_string());
                    let by = if origin == "designer" { "user" } else { "ai" };
                    post_checkpoint = Some((label, by));
                }
                "driver.set" => {
                    let d = s.active_design_mut()?;
                    if let (Some(id), Some(val)) = (
                        params.get("id").and_then(Value::as_str),
                        params.get("value").and_then(Value::as_f64),
                    ) {
                        d.drivers.insert(id.to_string(), val);
                    }
                }
                "cue.fire" => {
                    let d = s.active_design_mut()?;
                    if let Some(id) = params.get("id").and_then(Value::as_str) {
                        d.active_trigger = Some(id.to_string());
                    }
                }
                "params.reset" => {
                    let d = s.active_design_mut()?;
                    d.params.clear();
                    d.roles.clear();
                    d.scene = None;
                    let by = if origin == "designer" { "user" } else { "ai" };
                    post_checkpoint = Some(("Reset parameters".to_string(), by));
                }
                "undo" => {
                    restored_cp = s.apply_undo();
                }
                "redo" => {
                    restored_cp = s.apply_redo();
                }
                "history.restore" => {
                    let cp_id = params.get("checkpointId").and_then(Value::as_str);
                    let cursor = params
                        .get("cursor")
                        .and_then(Value::as_u64)
                        .map(|n| n as usize);
                    restored_cp = s.restore_checkpoint(cp_id, cursor);
                }
                "preview.set" => {
                    if let Some(b64) = params.get("pngBase64").and_then(Value::as_str) {
                        let clean = b64.split(',').next_back().unwrap_or(b64);
                        if let Ok(bytes) = B64.decode(clean) {
                            s.preview_png = Some(bytes);
                        }
                    }
                }
                "context.sync" => {
                    let parsed_focus = params
                        .get("focus")
                        .and_then(|v| serde_json::from_value::<StudioFocus>(v.clone()).ok());
                    if let Some(ref focus) = parsed_focus {
                        s.focus = focus.clone();
                        let pid = params
                            .get("participantId")
                            .and_then(Value::as_str)
                            .unwrap_or("human:local")
                            .to_string();
                        let pname = params
                            .get("participantName")
                            .and_then(Value::as_str)
                            .unwrap_or("Designer")
                            .to_string();
                        s.awareness.upsert(
                            ParticipantPresence {
                                id: pid,
                                kind: ParticipantKind::Human,
                                name: pname,
                                focus: Some(focus.clone()),
                                activity: None,
                                updated_at_ms: now_epoch_ms(),
                                ttl_ms: Some(120_000),
                            },
                            now_epoch_ms(),
                        );
                    }
                    if let Some(b64) = params.get("previewPngBase64").and_then(Value::as_str) {
                        let clean = b64.split(',').next_back().unwrap_or(b64);
                        if let Ok(bytes) = B64.decode(clean) {
                            s.preview_png = Some(bytes);
                        }
                    }
                    // Context heartbeats stay silent on rev/broadcast to avoid feedback loops.
                    return Ok((s.rev, s.snapshot_json()));
                }
                "presence.update" => {
                    let presence: ParticipantPresence = serde_json::from_value(params.clone())
                        .map_err(|e| format!("Invalid presence payload: {e}"))?;
                    let now = now_epoch_ms();
                    if presence.kind == ParticipantKind::Human {
                        if let Some(ref focus) = presence.focus {
                            s.focus = focus.clone();
                        }
                    }
                    s.awareness.upsert(presence, now);
                    let list = s.awareness.active_list(now);
                    let rev = s.rev;
                    let snap = s.snapshot_json();
                    drop(guard);
                    self.emit(
                        session_id,
                        "presence_changed",
                        rev,
                        json!({ "participants": list }),
                    );
                    return Ok((rev, snap));
                }
                "variations.propose" => {
                    let raw = params
                        .get("variations")
                        .and_then(Value::as_array)
                        .ok_or_else(|| "variations.propose requires a \"variations\" array".to_string())?;
                    let locked = s.focus.locked_params.clone();
                    let mut proposals = Vec::with_capacity(raw.len());
                    for (idx, item) in raw.iter().enumerate() {
                        let mut p: VariationProposal = serde_json::from_value(item.clone())
                            .map_err(|e| format!("invalid variation[{idx}]: {e}"))?;
                        if p.id.trim().is_empty() {
                            p.id = format!("var-{}", idx + 1);
                        }
                        p.origin = origin.to_string();
                        p.status = "pending".to_string();
                        let (filtered, _) = enforce_locks(&p.patch, &locked);
                        p.patch = filtered;
                        proposals.push(p);
                    }
                    s.staging = StagingSet {
                        proposals,
                        previewing_id: None,
                    };
                }
                "variations.preview" => {
                    let vid = params
                        .get("variationId")
                        .and_then(Value::as_str)
                        .filter(|id| !id.is_empty())
                        .map(str::to_string);
                    if let Some(ref id) = vid {
                        if s.staging.find(id).is_none() {
                            return Err(format!("Unknown staged variation \"{id}\"."));
                        }
                    }
                    s.staging.previewing_id = vid;
                }
                "variations.apply" => {
                    let vid = params
                        .get("variationId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "variations.apply requires \"variationId\"".to_string())?;
                    let proposal = s
                        .staging
                        .find(vid)
                        .cloned()
                        .ok_or_else(|| format!("Unknown staged variation \"{vid}\"."))?;
                    let (patch, _) = enforce_locks(&proposal.patch, &s.focus.locked_params);
                    if let Ok(d) = s.active_design_mut() {
                        for (k, v) in &patch.set_params {
                            d.params.insert(k.clone(), v.clone());
                        }
                        for (k, hex) in &patch.set_roles {
                            d.roles.insert(k.clone(), hex.clone());
                        }
                        if let Some(ref sc) = patch.set_scene {
                            d.scene = Some(sc.clone());
                            d.active_trigger = Some(sc.clone());
                        }
                        if let Some(ref cue) = patch.fire_cue {
                            d.active_trigger = Some(cue.clone());
                        }
                    }
                    s.staging.proposals.clear();
                    s.staging.previewing_id = None;
                    let lbl = if proposal.label.trim().is_empty() {
                        "Applied variation".to_string()
                    } else {
                        format!("Variation: {}", proposal.label.trim())
                    };
                    post_checkpoint = Some((lbl, "ai"));
                }
                "variations.discard" => {
                    s.staging.proposals.clear();
                    s.staging.previewing_id = None;
                }
                other => {
                    return Err(format!("Unknown session command \"{other}\"."));
                }
            }
            s.rev += 1;
            if let Some((label, by)) = post_checkpoint {
                s.record_checkpoint(label, by, origin, s.last_style_id.clone());
            }
            let restored_payload = restored_cp.as_ref().map(|cp| {
                json!({
                    "rev": s.rev,
                    "cursor": s.history_cursor,
                    "canUndo": s.can_undo(),
                    "canRedo": s.can_redo(),
                    "checkpoint": cp,
                    "engine": s.engine,
                    "renderModuleId": s.render_module_id,
                    "history": s.history_summaries(),
                })
            });
            (s.rev, s.snapshot_json(), restored_payload)
        };

        self.emit(
            session_id,
            "command_applied",
            rev,
            json!({ "command": command, "origin": origin, "rev": rev, "params": params }),
        );
        if let Some(payload) = restored_payload {
            self.emit(session_id, "project_restored", rev, payload);
        }
        Ok((rev, snap))
    }

    pub fn history(&self, session_id: &str) -> Result<Value, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(json!({
            "rev": s.rev,
            "cursor": s.history_cursor,
            "canUndo": s.can_undo(),
            "canRedo": s.can_redo(),
            "entries": s.history_summaries(),
        }))
    }

    pub fn undo(&self, session_id: &str) -> Result<(Option<ProjectCheckpointSummary>, Value), String> {
        let (rev, cp, payload, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let cp = s.apply_undo();
            if cp.is_some() {
                s.rev += 1;
            }
            let payload = cp.as_ref().map(|c| {
                json!({
                    "rev": s.rev,
                    "cursor": s.history_cursor,
                    "canUndo": s.can_undo(),
                    "canRedo": s.can_redo(),
                    "checkpoint": c,
                    "engine": s.engine,
                    "renderModuleId": s.render_module_id,
                    "history": s.history_summaries(),
                })
            });
            (s.rev, cp, payload, s.snapshot_json())
        };
        if let Some(p) = payload {
            self.emit(session_id, "project_restored", rev, p);
        }
        Ok((cp, snap))
    }

    pub fn redo(&self, session_id: &str) -> Result<(Option<ProjectCheckpointSummary>, Value), String> {
        let (rev, cp, payload, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let cp = s.apply_redo();
            if cp.is_some() {
                s.rev += 1;
            }
            let payload = cp.as_ref().map(|c| {
                json!({
                    "rev": s.rev,
                    "cursor": s.history_cursor,
                    "canUndo": s.can_undo(),
                    "canRedo": s.can_redo(),
                    "checkpoint": c,
                    "engine": s.engine,
                    "renderModuleId": s.render_module_id,
                    "history": s.history_summaries(),
                })
            });
            (s.rev, cp, payload, s.snapshot_json())
        };
        if let Some(p) = payload {
            self.emit(session_id, "project_restored", rev, p);
        }
        Ok((cp, snap))
    }

    pub fn restore_history(
        &self,
        session_id: &str,
        checkpoint_id: Option<&str>,
        cursor: Option<usize>,
    ) -> Result<(ProjectCheckpointSummary, Value), String> {
        let (rev, cp, payload, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let cp = s
                .restore_checkpoint(checkpoint_id, cursor)
                .ok_or_else(|| "Requested history checkpoint not found.".to_string())?;
            s.rev += 1;
            let payload = json!({
                "rev": s.rev,
                "cursor": s.history_cursor,
                "canUndo": s.can_undo(),
                "canRedo": s.can_redo(),
                "checkpoint": cp,
                "engine": s.engine,
                "renderModuleId": s.render_module_id,
                "history": s.history_summaries(),
            });
            (s.rev, cp, payload, s.snapshot_json())
        };
        self.emit(session_id, "project_restored", rev, payload);
        Ok((cp, snap))
    }

    pub async fn designer_turn(
        &self,
        session_id: &str,
        prompt: String,
        frames_base64: Vec<String>,
    ) -> Result<(DesignerTurnOutput, Value), String> {
        let (outcome, snap) = self
            .designer_turn_with_options(session_id, prompt, frames_base64, None, None)
            .await?;
        Ok((
            DesignerTurnOutput {
                provider: outcome.provider,
                model: outcome.model,
                reply: outcome.reply,
                patch: outcome.patch,
            },
            snap,
        ))
    }

    /// Unified Chat turn supporting BOTH:
    /// 1. Full re-render / direction change from the project's immutable `sources/` (across ANY
    ///    engine — Brushwork, HTML/React, WGSL Skin — with real engine-streamed progress & full
    ///    undoable checkpointing).
    /// 2. Conversational parameter/role/scene refinements on active GPU Skin designs.
    pub async fn designer_turn_with_options(
        &self,
        session_id: &str,
        prompt: String,
        frames_base64: Vec<String>,
        mode: Option<&str>,
        explicit_style_id: Option<&str>,
    ) -> Result<(ChatTurnOutcome, Value), String> {
        let now = now_epoch_ms();
        let (has_design, has_sources, current_engine, last_style, source_names, target_scope) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let scope = s
                .focus
                .selected_layer_name
                .clone()
                .or_else(|| s.focus.active_state_label.clone())
                .or_else(|| s.active_design().map(|d| d.name.clone()))
                .or_else(|| Some(s.title.clone()));
            let names: Vec<String> = s.sources.iter().map(|src| src.filename.clone()).collect();
            (
                s.active_design().is_some(),
                !s.sources.is_empty(),
                s.engine.clone(),
                s.last_style_id.clone(),
                names,
                scope,
            )
        };

        let explicit_resynth = mode == Some("resynthesize") || explicit_style_id.is_some();
        let wants_resynth = explicit_resynth
            || (has_sources && prompt_requests_resynthesis(&prompt))
            || (!has_design && (has_sources || prompt_mentions_target_style(&prompt).is_some()));

        let short_label = truncate_label(&prompt, 42);

        if wants_resynth {
            let resolved_style = explicit_style_id
                .map(str::to_string)
                .or_else(|| prompt_mentions_target_style(&prompt))
                .or(last_style)
                .unwrap_or_else(|| match current_engine.as_deref() {
                    Some("html") => "html-card".to_string(),
                    Some("render-module") => "skin-currents".to_string(),
                    _ if !has_sources => "brushwork-abstract".to_string(),
                    _ => "brushwork-painting".to_string(),
                });

            self.set_agent_activity(
                session_id,
                "agent:chat",
                "Chat Designer",
                ParticipantActivity {
                    status: ActivityStatus::Thinking,
                    label: Some(format!("Re-rendering: {short_label}")),
                    target_scope,
                },
                Some(90_000),
            );

            // Persist user's prompt first so conversation order is always User -> AI
            let user_msg_rev = self
                .sessions
                .read()
                .ok()
                .and_then(|g| g.get(session_id).map(|s| s.rev));
            let _ = self.append_conversation(
                session_id,
                "main",
                ConversationMessage {
                    id: format!("msg-u-{}", now_epoch_ms()),
                    at_ms: now_epoch_ms(),
                    role: "user".to_string(),
                    author: "designer".to_string(),
                    text: prompt.clone(),
                    source_ids: Vec::new(),
                    pc_files_touched: Vec::new(),
                    rev: user_msg_rev,
                    style_id: Some(resolved_style.clone()),
                },
            );

            let cp_label = if prompt.trim().is_empty() {
                format!("Re-rendered {}", friendly_style_label(&resolved_style))
            } else {
                format!("Chat: {}", truncate_label(&prompt, 36))
            };
            let res = self
                .synthesize_style_with_options_and_label(
                    session_id,
                    &resolved_style,
                    "ai",
                    Some(prompt.clone()),
                    Some(cp_label),
                )
                .await;
            self.remove_presence(session_id, "agent:chat");

            let (synth, snap, cp_id) = res?;
            let src_note = if source_names.is_empty() {
                String::new()
            } else {
                format!(" from {}", source_names.join(", "))
            };
            let reply = format!(
                "{} (re-rendered{} — undo anytime in History).",
                synth.summary, src_note
            );
            let rev = snap.get("rev").and_then(Value::as_u64).unwrap_or(0);
            self.emit(
                session_id,
                "designer_turn",
                rev,
                json!({
                    "provider": "engine-synthesizer",
                    "model": resolved_style,
                    "reply": reply,
                    "patch": {},
                    "resynthesized": true,
                    "styleId": synth.style_id,
                    "engine": synth.engine,
                    "renderModuleId": synth.render_module_id,
                    "checkpointId": cp_id,
                }),
            );
            return Ok((
                ChatTurnOutcome {
                    provider: "engine-synthesizer".to_string(),
                    model: synth.style_id.clone(),
                    reply,
                    patch: DesignerPatch::default(),
                    resynthesized: true,
                    style_id: Some(synth.style_id),
                    engine: Some(synth.engine),
                    render_module_id: synth.render_module_id,
                    checkpoint_id: Some(cp_id),
                },
                snap,
            ));
        }

        let input = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let d = s.active_design().ok_or_else(|| {
                "Drop media onto the canvas or attach a source file first so I can synthesize or re-render from it."
                    .to_string()
            })?;
            let awareness = s.awareness.active_list(now);
            DesignerTurnInput {
                prompt: prompt.clone(),
                frames_base64,
                design_name: d.name.clone(),
                interface: d.interface.clone(),
                current_params: d.params.clone(),
                current_roles: d.roles.clone(),
                current_scene: d.scene.clone(),
                studio_focus: serde_json::to_value(&s.focus).ok(),
                awareness: serde_json::to_value(&awareness).ok(),
            }
        };

        self.set_agent_activity(
            session_id,
            "agent:chat",
            "Chat Designer",
            ParticipantActivity {
                status: ActivityStatus::Thinking,
                label: Some(short_label),
                target_scope,
            },
            Some(60_000),
        );

        let res = self.designer.turn(&input).await;
        self.remove_presence(session_id, "agent:chat");

        let output = res?;
        let cp_label = format!("Chat: {}", truncate_label(&prompt, 36));
        let (rev, snap, cp_id) = self.apply_designer_patch_with_label(
            session_id,
            &output.patch,
            &cp_label,
            &format!("{}:{}", output.provider, output.model),
        )?;
        // Persist both user prompt and designer reply inside the project's conversation log
        let _ = self.append_conversation(
            session_id,
            "main",
            ConversationMessage {
                id: format!("msg-u-{}", now_epoch_ms()),
                at_ms: now_epoch_ms(),
                role: "user".to_string(),
                author: "designer".to_string(),
                text: prompt,
                source_ids: Vec::new(),
                pc_files_touched: Vec::new(),
                rev: Some(rev),
                style_id: None,
            },
        );
        let _ = self.append_conversation(
            session_id,
            "main",
            ConversationMessage {
                id: format!("msg-a-{}", now_epoch_ms()),
                at_ms: now_epoch_ms(),
                role: "assistant".to_string(),
                author: format!("{}:{}", output.provider, output.model),
                text: output.reply.clone(),
                source_ids: Vec::new(),
                pc_files_touched: Vec::new(),
                rev: Some(rev),
                style_id: None,
            },
        );
        self.emit(
            session_id,
            "designer_turn",
            rev,
            json!({
                "provider": output.provider,
                "model": output.model,
                "reply": output.reply,
                "patch": output.patch,
                "resynthesized": false,
                "checkpointId": cp_id,
            }),
        );
        Ok((
            ChatTurnOutcome {
                provider: output.provider,
                model: output.model,
                reply: output.reply,
                patch: output.patch,
                resynthesized: false,
                style_id: None,
                engine: current_engine,
                render_module_id: snap
                    .get("renderModuleId")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                checkpoint_id: cp_id,
            },
            snap,
        ))
    }

    fn apply_designer_patch_with_label(
        &self,
        session_id: &str,
        patch: &DesignerPatch,
        label: &str,
        author: &str,
    ) -> Result<(u64, Value, Option<String>), String> {
        let mut guard = self.sessions.write().expect("session lock");
        let s = guard
            .get_mut(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let mutated = !patch.set_params.is_empty()
            || !patch.set_roles.is_empty()
            || patch.set_scene.is_some()
            || patch.fire_cue.is_some();
        let mut cp_id = None;
        if mutated {
            if let Ok(d) = s.active_design_mut() {
                for (k, v) in &patch.set_params {
                    d.params.insert(k.clone(), v.clone());
                }
                for (k, hex) in &patch.set_roles {
                    d.roles.insert(k.clone(), hex.clone());
                }
                if let Some(ref sc) = patch.set_scene {
                    d.scene = Some(sc.clone());
                    d.active_trigger = Some(sc.clone());
                }
                if let Some(ref cue) = patch.fire_cue {
                    d.active_trigger = Some(cue.clone());
                }
            }
            s.rev += 1;
            cp_id = Some(s.record_checkpoint(label, "ai", author, s.last_style_id.clone()));
        }
        Ok((s.rev, s.snapshot_json(), cp_id))
    }

    pub async fn run_vision(
        &self,
        session_id: &str,
        op: VisionOp,
        image_bytes: &[u8],
        slot_id: Option<&str>,
    ) -> Result<VisionResult, String> {
        let result = self.vision.run(op, image_bytes).await?;

        let rev = {
            let mut guard = self.sessions.write().expect("session lock");
            if let Some(s) = guard.get_mut(session_id) {
                if let Some(ref cutout) = result.cutout_png {
                    let hash = sha256_hex(cutout);
                    s.assets.insert(format!("cutout-{}.png", &hash[..12]), cutout.clone());
                    if let Ok(d) = s.active_design_mut() {
                        let target_slot = slot_id.filter(|id| !id.is_empty()).unwrap_or("source");
                        d.slot_assets
                            .insert(target_slot.to_string(), ("image/png".to_string(), cutout.clone()));
                    }
                }
                if let Some(ref mask) = result.mask_png {
                    let hash = sha256_hex(mask);
                    s.assets.insert(format!("mask-{}.png", &hash[..12]), mask.clone());
                    if let Ok(d) = s.active_design_mut() {
                        d.slot_assets
                            .insert("mask".to_string(), ("image/png".to_string(), mask.clone()));
                    }
                }
                s.rev += 1;
                Some(s.rev)
            } else {
                None
            }
        };

        if let Some(rev) = rev {
            self.emit(
                session_id,
                "vision_completed",
                rev,
                json!({ "provider": result.provider, "slotId": slot_id, "layers": result.layers.len() }),
            );
        }
        Ok(result)
    }
}

impl Session {
    fn active_design(&self) -> Option<&SessionDesign> {
        self.designs
            .iter()
            .find(|d| d.id == self.active_design_id)
            .or_else(|| self.designs.first())
    }

    fn active_design_mut(&mut self) -> Result<&mut SessionDesign, String> {
        let active = self.active_design_id.clone();
        if let Some(idx) = self.designs.iter().position(|d| d.id == active) {
            return Ok(&mut self.designs[idx]);
        }
        self.designs
            .first_mut()
            .ok_or_else(|| "No design loaded in this session.".to_string())
    }

    fn can_undo(&self) -> bool {
        self.history_cursor > 0 && !self.history.is_empty()
    }

    fn can_redo(&self) -> bool {
        !self.history.is_empty() && self.history_cursor + 1 < self.history.len()
    }

    fn history_summaries(&self) -> Vec<ProjectCheckpointSummary> {
        self.history.iter().map(ProjectCheckpoint::summary).collect()
    }

    fn record_checkpoint(
        &mut self,
        label: impl Into<String>,
        by: &str,
        author: &str,
        style_id: Option<String>,
    ) -> String {
        if !self.history.is_empty() && self.history_cursor + 1 < self.history.len() {
            self.history.truncate(self.history_cursor + 1);
        }
        self.next_checkpoint_seq += 1;
        let id = format!("cp-{}", self.next_checkpoint_seq);
        let design_states: BTreeMap<String, DesignCheckpointState> = self
            .designs
            .iter()
            .map(|d| {
                (
                    d.id.clone(),
                    DesignCheckpointState {
                        params: d.params.clone(),
                        roles: d.roles.clone(),
                        scene: d.scene.clone(),
                        active_trigger: d.active_trigger.clone(),
                    },
                )
            })
            .collect();
        self.history.push(ProjectCheckpoint {
            id: id.clone(),
            rev: self.rev,
            at_ms: now_epoch_ms(),
            label: label.into(),
            by: by.to_string(),
            author: author.to_string(),
            style_id,
            engine: self.engine.clone(),
            render_module_id: self.render_module_id.clone(),
            active_design_id: self.active_design_id.clone(),
            design_states,
            pc_entries: self.pc_entries.clone(),
            pc_files: self.pc_files.clone(),
            assets: self.assets.clone(),
            preview_png: self.preview_png.clone(),
        });
        // Keep Original (index 0) and cap total history at 50 checkpoints
        if self.history.len() > 50 {
            self.history.remove(1);
        }
        self.history_cursor = self.history.len().saturating_sub(1);
        id
    }

    fn restore_checkpoint_at(&mut self, idx: usize) -> Option<ProjectCheckpointSummary> {
        let cp = self.history.get(idx)?.clone();
        self.engine = cp.engine.clone();
        self.render_module_id = cp.render_module_id.clone();
        self.active_design_id = cp.active_design_id.clone();
        self.last_style_id = cp.style_id.clone();
        self.pc_entries = cp.pc_entries.clone();
        self.pc_files = cp.pc_files.clone();
        self.assets = cp.assets.clone();
        self.preview_png = cp.preview_png.clone();
        self.html_cache.clear();
        for d in &mut self.designs {
            if let Some(st) = cp.design_states.get(&d.id) {
                d.params = st.params.clone();
                d.roles = st.roles.clone();
                d.scene = st.scene.clone();
                d.active_trigger = st.active_trigger.clone();
            }
        }
        self.history_cursor = idx;
        Some(cp.summary())
    }

    fn restore_checkpoint(
        &mut self,
        checkpoint_id: Option<&str>,
        cursor: Option<usize>,
    ) -> Option<ProjectCheckpointSummary> {
        let idx = if let Some(id) = checkpoint_id.filter(|s| !s.is_empty()) {
            self.history.iter().position(|c| c.id == id)?
        } else if let Some(c) = cursor {
            if c >= self.history.len() {
                return None;
            }
            c
        } else {
            return None;
        };
        self.restore_checkpoint_at(idx)
    }

    fn apply_undo(&mut self) -> Option<ProjectCheckpointSummary> {
        if !self.can_undo() {
            return None;
        }
        let target = self.history_cursor - 1;
        self.restore_checkpoint_at(target)
    }

    fn apply_redo(&mut self) -> Option<ProjectCheckpointSummary> {
        if !self.can_redo() {
            return None;
        }
        let target = self.history_cursor + 1;
        self.restore_checkpoint_at(target)
    }

    pub fn snapshot_json(&self) -> Value {
        let designs: Vec<Value> = self
            .designs
            .iter()
            .map(|d| {
                json!({
                    "id": d.id,
                    "name": d.name,
                    "skinHash": d.skin_hash,
                    "triggers": d.triggers,
                })
            })
            .collect();

        let active = self.active_design().map(|d| {
            let slot_data_urls: Map<String, Value> = d
                .slot_assets
                .iter()
                .map(|(k, (mime, bytes))| {
                    (k.clone(), Value::String(format!("data:{mime};base64,{}", B64.encode(bytes))))
                })
                .collect();
            json!({
                "id": d.id,
                "name": d.name,
                "skinHash": d.skin_hash,
                "interface": d.interface,
                "defaultRoles": d.default_roles,
                "params": d.params,
                "roles": d.roles,
                "scene": d.scene,
                "drivers": d.drivers,
                "triggers": d.triggers,
                "activeTrigger": d.active_trigger,
                "slotDataUrls": slot_data_urls,
                "bundleJson": d.bundle_json,
            })
        });

        let style_suggestions = if self.sources.is_empty() {
            None
        } else {
            Some(ingest::suggest_styles_for_sources(&self.sources))
        };
        let conversation_summary: Vec<Value> = self
            .conversations
            .iter()
            .map(|(thread, msgs)| {
                json!({
                    "thread": thread,
                    "count": msgs.len(),
                    "lastAtMs": msgs.last().map(|m| m.at_ms),
                })
            })
            .collect();

        json!({
            "sessionId": self.id,
            "title": self.title,
            "engine": self.engine,
            "renderModuleId": self.render_module_id,
            "rev": self.rev,
            "activeDesignId": self.active_design_id,
            "canUndo": self.can_undo(),
            "canRedo": self.can_redo(),
            "historyCursor": self.history_cursor,
            "history": self.history_summaries(),
            "focus": self.focus,
            "awareness": self.awareness.active_list(now_epoch_ms()),
            "staging": self.staging,
            "sources": self.sources,
            "pcEntries": self.pc_entries,
            "pcPaths": self.pc_files.keys().cloned().collect::<Vec<_>>(),
            "codePaths": self.code_files.keys().cloned().collect::<Vec<_>>(),
            "enginePaths": self.engine_files.keys().cloned().collect::<Vec<_>>(),
            "conversations": conversation_summary,
            "styleSuggestions": style_suggestions,
            "designs": designs,
            "activeDesign": active,
        })
    }
}

fn friendly_style_label(style_id: &str) -> String {
    match style_id {
        "brushwork-painting" => "Painterly Brushwork".to_string(),
        "brushwork-storyboard" => "Brushwork Storyboard".to_string(),
        "brushwork-abstract" => "3D Particle Sculpture".to_string(),
        "html-card" => "HTML / React Card".to_string(),
        "skin-currents" => "Currents Shader Study".to_string(),
        other => other.to_string(),
    }
}

fn truncate_label(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "Designing…".to_string();
    }
    if trimmed.chars().count() > max_chars {
        let prefix: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{prefix}…")
    } else {
        trimmed.to_string()
    }
}

fn prompt_mentions_target_style(prompt: &str) -> Option<String> {
    let lower = prompt.to_ascii_lowercase();
    if lower.contains("html")
        || lower.contains("react")
        || lower.contains("story card")
        || lower.contains("web card")
        || lower.contains("ui card")
    {
        return Some("html-card".to_string());
    }
    if lower.contains("currents")
        || lower.contains("wgsl")
        || lower.contains("shader")
        || lower.contains("gpu skin")
    {
        return Some("skin-currents".to_string());
    }
    if lower.contains("particle sculpture")
        || lower.contains("3d sculpture")
        || lower.contains("abstract sculpture")
        || lower.contains("galaxy")
        || lower.contains("nebula")
    {
        return Some("brushwork-abstract".to_string());
    }
    if lower.contains("storyboard") || lower.contains("multi-scene") {
        return Some("brushwork-storyboard".to_string());
    }
    if lower.contains("brushwork")
        || lower.contains("painterly")
        || lower.contains("watercolor")
        || lower.contains("3d buildings")
        || lower.contains("3d diorama")
    {
        return Some("brushwork-painting".to_string());
    }
    None
}

fn prompt_requests_resynthesis(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    let explicit = [
        "re-render",
        "rerender",
        "re render",
        "re-synthesize",
        "resynthesize",
        "from scratch",
        "start over",
        "from source",
        "from the source",
        "from my source",
        "from the original",
        "rebuild",
        "regenerate",
        "change direction",
        "new direction",
        "different direction",
        "try a different",
        "switch to",
        "turn this into",
        "convert to",
        "convert this",
    ];
    explicit.iter().any(|kw| lower.contains(kw)) || prompt_mentions_target_style(&lower).is_some()
}

fn normalize_engine_path(raw: &str) -> Result<String, String> {
    let trimmed = raw
        .trim()
        .trim_start_matches('/')
        .trim_start_matches("./")
        .trim_start_matches("engines/");
    if trimmed.is_empty() || trimmed.contains("..") || trimmed.contains('\\') {
        return Err(format!("invalid engine path \"{raw}\""));
    }
    Ok(trimmed.to_string())
}

fn session_engine_registry(
    engine_files: &BTreeMap<String, String>,
) -> paperclip_engine::EngineRegistry {
    let mut reg = dotwork_paperclip::dotwork_engine_registry();
    for (path, content) in engine_files {
        if path.ends_with("schema.json") {
            let _ = reg.register_json_schema(content);
        }
    }
    reg
}

fn slug_stem(title: &str) -> String {
    let s: String = title
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = s.trim_matches('-');
    if trimmed.is_empty() {
        "artwork".to_string()
    } else {
        trimmed.to_string()
    }
}

fn load_or_compile_source(path: &Path) -> Result<PackedBundle, String> {
    if path.is_file() && path.extension().and_then(OsStr::to_str) == Some("dotwork") {
        return PackedBundle::read_file(path).map_err(|e| e.to_string());
    }
    if path.is_file() && path.extension().and_then(OsStr::to_str) == Some("pc") {
        let graph = paperclip::PcGraph::load_fs(path)?;
        let skin = dotwork_paperclip::lower_skin(&graph, None)?;
        let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
        let (virtual_skin, remapped) =
            dotwork_paperclip::prepare_virtual_skin_entries(&dir, &skin);
        let skin_json = serde_json::to_vec_pretty(&virtual_skin)
            .map_err(|e| format!("serialize lowered .pc skin: {e}"))?;
        let virtual_skin_path = dir.join(SKIN_FILE);
        let spices = discover_spices(&dir);
        let options = BuildOptions {
            platforms: vec![Platform::Web, Platform::Ios],
            ..BuildOptions::default()
        };
        let read = |p: &Path| {
            if p == virtual_skin_path {
                Ok(skin_json.clone())
            } else {
                let target = remapped.get(p).map(PathBuf::as_path).unwrap_or(p);
                std::fs::read(target).map_err(|e| ExportError::Io {
                    path: target.to_path_buf(),
                    message: e.to_string(),
                })
            }
        };
        let (packed, _) = bundle_from_skin_source_with_remix(
            &dir,
            &read,
            spices.as_deref(),
            &options,
            &Remix::default(),
            Runners::new(),
        )
        .map_err(|e| e.to_string())?;
        return Ok(packed);
    }
    let dir = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent().unwrap_or(Path::new(".")).to_path_buf()
    };
    let spices = discover_spices(&dir);
    let options = BuildOptions {
        platforms: vec![Platform::Web, Platform::Ios],
        ..BuildOptions::default()
    };
    if dir.join(SKIN_FILE).is_file() {
        let read = |p: &Path| {
            std::fs::read(p).map_err(|e| ExportError::Io { path: p.to_path_buf(), message: e.to_string() })
        };
        let (packed, _) = bundle_from_skin_source_with_remix(
            &dir,
            &read,
            spices.as_deref(),
            &options,
            &Remix::default(),
            Runners::new(),
        )
        .map_err(|e| e.to_string())?;
        Ok(packed)
    } else {
        let (packed, _) = bundle_from_module_dir(&dir, spices.as_deref(), &options, Runners::new())
            .map_err(|e| e.to_string())?;
        Ok(packed)
    }
}

fn discover_spices(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        let candidate = dir.join("libs/spices");
        if candidate.is_dir() {
            return Some(candidate);
        }
        let sibling = dir.join("spices");
        if sibling.is_dir() {
            return Some(sibling);
        }
        cur = dir.parent();
    }
    None
}

fn design_from_dotwork_bytes(
    bytes: &[u8],
    fallback_id: Option<&str>,
    fallback_name: Option<&str>,
) -> Result<SessionDesign, String> {
    let packed = PackedBundle::from_bytes(bytes, None, ReadLimits::default())
        .map_err(|e| format!("invalid .dotwork bundle: {e}"))?;
    design_from_packed(packed, fallback_id, fallback_name)
}

fn sweet_from_param(spec: &ParamSpec) -> Option<Vec<Value>> {
    let press = spec.press.as_ref()?;
    match press.policy {
        PressKind::SweetRange => match (press.min, press.max) {
            (Some(lo), Some(hi)) => Some(vec![json!(lo), json!(hi)]),
            _ => None,
        },
        PressKind::SweetPalette => press
            .colors
            .as_ref()
            .map(|c| c.iter().cloned().map(Value::String).collect()),
        PressKind::SweetOptions => press
            .options
            .as_ref()
            .map(|o| o.iter().cloned().map(Value::String).collect()),
        _ => None,
    }
}

fn design_from_packed(
    packed: PackedBundle,
    fallback_id: Option<&str>,
    fallback_name: Option<&str>,
) -> Result<SessionDesign, String> {
    let bundle = &packed.bundle;
    let recipe = bundle
        .skin
        .unknown
        .get(RECIPE_KEY)
        .and_then(|v| Skin::from_value(v.clone()).ok());
    let name = fallback_name
        .map(str::to_string)
        .or_else(|| recipe.as_ref().map(|s| s.name.clone()))
        .or_else(|| bundle.skin.modules.values().next().map(|m| m.name.clone()))
        .unwrap_or_else(|| "Dotwork Design".to_string());
    let id = fallback_id
        .map(str::to_string)
        .or_else(|| recipe.as_ref().map(|s| s.id.clone()))
        .or_else(|| bundle.skin.modules.keys().next().cloned())
        .unwrap_or_else(|| "design".to_string());

    let doc = &bundle.skin.document;
    let public = &doc.interface;
    let find_param = |node_id: &str, param_id: &str| -> Option<&ParamSpec> {
        let node = doc.nodes.iter().find(|n| n.id == node_id)?;
        let module = bundle.skin.modules.get(&node.module)?;
        module.params.iter().find(|p| p.id == param_id)
    };

    let params_meta: Vec<Value> = public
        .params
        .iter()
        .filter_map(|p| {
            let spec = find_param(&p.target.node, &p.target.param)?;
            Some(json!({
                "id": p.id,
                "label": p.label.as_deref().or(spec.label.as_deref()),
                "group": spec.group,
                "kind": spec.kind.as_str(),
                "default": spec.default,
                "min": spec.min,
                "max": spec.max,
                "step": spec.step,
                "sweet": sweet_from_param(spec),
                "options": spec.options,
                "hidden": spec.hidden,
            }))
        })
        .collect();

    let mut default_roles = BTreeMap::new();
    let roles_meta: Vec<Value> = public
        .roles
        .iter()
        .map(|r| {
            if let Some(hex) = bundle.config.roles.get(&r.role) {
                default_roles.insert(r.role.clone(), hex.clone());
            } else if let Some(first) = r.targets.first() {
                if let Some(hex) = find_param(&first.node, &first.param).and_then(|s| s.default.as_str()) {
                    default_roles.insert(r.role.clone(), hex.to_string());
                }
            }
            json!({ "role": r.role })
        })
        .collect();

    let slots_meta: Vec<Value> = public
        .slots
        .iter()
        .map(|s| json!({ "id": s.id, "label": s.label, "kind": s.kind.as_str() }))
        .collect();
    let cues_meta: Vec<Value> = public
        .cues
        .iter()
        .map(|c| json!({ "id": c.id, "label": c.label }))
        .collect();
    let drivers_meta: Vec<Value> = public
        .drivers
        .iter()
        .map(|d| json!({ "id": d.id, "label": d.label, "kind": d.kind }))
        .collect();
    let scenes_meta: Vec<Value> = doc
        .scenes
        .iter()
        .map(|s| json!({ "id": s.id, "label": s.label }))
        .collect();

    let mut triggers = Vec::new();
    for s in &doc.scenes {
        triggers.push(TriggerInfo {
            id: s.id.clone(),
            label: s.label.clone().unwrap_or_else(|| s.id.clone()),
            kind: "scene".to_string(),
        });
    }
    for c in &public.cues {
        triggers.push(TriggerInfo {
            id: c.id.clone(),
            label: c.label.clone().unwrap_or_else(|| c.id.clone()),
            kind: "cue".to_string(),
        });
    }

    let interface = json!({
        "runtimeClass": bundle.runtime_class.as_str(),
        "skinHash": bundle.skin_hash,
        "params": params_meta,
        "roles": roles_meta,
        "slots": slots_meta,
        "scenes": scenes_meta,
        "drivers": drivers_meta,
        "cues": cues_meta,
    });

    let bundle_json = packed
        .to_json()
        .map_err(|e| format!("serialize playable bundle JSON: {e}"))?;
    let active_trigger = bundle
        .config
        .scene
        .clone()
        .or_else(|| doc.scenes.first().map(|s| s.id.clone()));

    let mut initial_params = Map::new();
    for p in &public.params {
        if let Some(val) = bundle
            .config
            .params
            .get(&p.target.node)
            .and_then(|m| m.get(&p.target.param))
        {
            initial_params.insert(p.id.clone(), val.clone());
        }
    }

    Ok(SessionDesign {
        id,
        name,
        skin_hash: Some(bundle.skin_hash.clone()),
        params: initial_params,
        roles: bundle.config.roles.clone(),
        scene: bundle.config.scene.clone(),
        drivers: BTreeMap::new(),
        slot_assets: BTreeMap::new(),
        triggers,
        active_trigger,
        packed,
        bundle_json,
        interface,
        default_roles,
    })
}

fn collect_ns_tokens(
    prefix: &str,
    namespaces: &[paperclip::NamespaceDecl],
    file_tokens: &mut Map<String, Value>,
    all_tokens: &mut Map<String, Value>,
) {
    for ns in namespaces {
        let next_prefix = if prefix.is_empty() {
            ns.name.clone()
        } else {
            format!("{prefix}.{}", ns.name)
        };
        for tok in &ns.tokens {
            let key = format!("{next_prefix}.{}", tok.name);
            let val = paperclip::expr_to_json_value(&tok.value);
            file_tokens.insert(key.clone(), val.clone());
            all_tokens.insert(key, val);
        }
        collect_ns_tokens(&next_prefix, &ns.namespaces, file_tokens, all_tokens);
    }
}
