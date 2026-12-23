use super::*;

/// Handle an MCP JSON-RPC 2.0 request over local loopback (deriving a strictly-Agent
/// `CallContext`). Remote/authenticated transports call [`handle_rpc_with_context`] with their
/// verified `CallContext` so caller arguments never control identity or policy.
pub async fn handle_rpc(store: Arc<SessionStore>, body: Value) -> Value {
    handle_rpc_with_client(store, None, body).await
}

/// Handle an MCP JSON-RPC 2.0 request over local loopback with an optional transport-level
/// `clientInfo.name` captured during `initialize` (via `Mcp-Session-Id`).
pub async fn handle_rpc_with_client(
    store: Arc<SessionStore>,
    session_client_name: Option<&str>,
    body: Value,
) -> Value {
    handle_rpc_with_session(store, session_client_name, None, body).await
}

/// Handle an MCP JSON-RPC 2.0 request over local loopback with transport-level `clientInfo.name`
/// and `Mcp-Session-Id` so each MCP client binds a stable delegated `WorkspaceChannel` session.
pub async fn handle_rpc_with_session(
    store: Arc<SessionStore>,
    session_client_name: Option<&str>,
    mcp_session_id: Option<&str>,
    body: Value,
) -> Value {
    handle_rpc_with_proxy(store, session_client_name, mcp_session_id, None, body).await
}

pub async fn handle_rpc_with_proxy(
    store: Arc<SessionStore>,
    session_client_name: Option<&str>,
    mcp_session_id: Option<&str>,
    verified_proxy: Option<&collab_guard::ProxyPrincipal>,
    body: Value,
) -> Value {
    handle_rpc_with_proxy_and_window(
        store,
        session_client_name,
        mcp_session_id,
        verified_proxy,
        None,
        body,
    )
    .await
}

pub async fn handle_rpc_with_proxy_and_window(
    store: Arc<SessionStore>,
    session_client_name: Option<&str>,
    mcp_session_id: Option<&str>,
    verified_proxy: Option<&collab_guard::ProxyPrincipal>,
    explicit_window_id: Option<&str>,
    body: Value,
) -> Value {
    handle_rpc_with_proxy_window_profile(
        store,
        session_client_name,
        mcp_session_id,
        verified_proxy,
        explicit_window_id,
        dotwork_mcp_schema::ToolProfile::Coding,
        body,
    )
    .await
}

pub async fn handle_rpc_with_proxy_window_profile(
    store: Arc<SessionStore>,
    session_client_name: Option<&str>,
    mcp_session_id: Option<&str>,
    verified_proxy: Option<&collab_guard::ProxyPrincipal>,
    explicit_window_id: Option<&str>,
    profile: dotwork_mcp_schema::ToolProfile,
    body: Value,
) -> Value {
    let arg_hint = body
        .get("params")
        .and_then(|p| p.get("arguments"))
        .and_then(|a| a.get("clientName"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty());
    let init_hint = body
        .get("params")
        .and_then(|p| p.get("clientInfo"))
        .and_then(|c| c.get("name"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty());
    let client_hint = arg_hint
        .or(session_client_name.filter(|s| !s.trim().is_empty()))
        .or(init_hint)
        .unwrap_or("MCP Agent");
    let clean_mcp_sid = mcp_session_id.map(str::trim).filter(|s| !s.is_empty());
    let conn = clean_mcp_sid.unwrap_or("mcp-http");
    let derived_window_id = explicit_window_id
        .and_then(crate::channel::sanitize_window_id)
        .or_else(|| {
            clean_mcp_sid
                .filter(|sid| *sid != "mcp-http" && !sid.starts_with("mcp-anon-"))
                .map(crate::channel::derive_mcp_window_id)
        });
    // P0.7: Derive `actor.id` strictly from server-issued transport/connection identity (and
    // override with verified proxy principal below when present) — NEVER let caller-supplied
    // `arguments.clientName` spoof another participant's `actor.id` for FieldLock ownership!
    let mut ctx = CallContext::mcp_agent(conn, client_hint, conn, ToolPolicy::Owner)
        .with_window_id(derived_window_id)
        .with_profile(profile);
    if let Some(proxy) = verified_proxy {
        ctx = ctx.with_proxy_principal(proxy);
    }
    handle_rpc_with_context(store, ctx, body).await
}

pub async fn handle_rpc_with_context(store: Arc<SessionStore>, ctx: CallContext, body: Value) -> Value {
    let id = body.get("id").cloned().unwrap_or(Value::Null);
    let method = body.get("method").and_then(Value::as_str).unwrap_or("");
    let params = body.get("params").cloned().unwrap_or_else(|| json!({}));

    match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2024-11-05",
                "serverInfo": { "name": "dotwork-server", "version": env!("CARGO_PKG_VERSION") },
                "capabilities": {
                    "tools": {},
                    "resources": {},
                    "prompts": {}
                }
            }
        }),
        "notifications/initialized" | "ping" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": tools_list_for_profile(ctx.profile)
        }),
        "resources/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": resources_list(&store)
        }),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            match read_resource(&store, uri) {
                Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
                Err(msg) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32002, "message": msg }
                }),
            }
        }
        "prompts/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": prompts_list()
        }),
        "prompts/get" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let sid = args.get("sessionId").and_then(Value::as_str).unwrap_or("sess-1");
            let text = match name {
                "explore_variations" => {
                    let dir = args.get("direction").and_then(Value::as_str).unwrap_or("creative visual exploration");
                    format!(
                        "First call `session_observe` on session `{sid}` to see the user's current selection, locked parameters, and live canvas. \
                         Then stage 3-4 distinct, tasteful variations toward \"{dir}\" using `session_propose_variations` (with `renderPreviews: true` if helpful). \
                         NEVER overwrite lockedParams and do NOT call `session_apply_variation` until the user picks one."
                    )
                }
                "critique_motion" => format!(
                    "Call `session_observe` and `session_watch_motion` (times: [0, 0.45, 0.9, 1.35]) on session `{sid}`. \
                     Critique pacing, silhouette clarity, and visual balance from the contact sheet and motion metrics. \
                     Test a candidate improvement using `session_watch_motion` with `previewPatch`, then stage the winning 2-3 variations via `session_propose_variations`."
                ),
                "match_mood_keep_locks" => {
                    let mood = args.get("mood").and_then(Value::as_str).unwrap_or("refined atmospheric mood");
                    format!(
                        "Call `session_observe` on session `{sid}`. Keep every parameter in `focus.lockedParams` strictly unchanged, \
                         and propose 3 variations matching the mood \"{mood}\" using `session_propose_variations`."
                    )
                }
                "create_from_inspiration" => format!(
                    "Call `project_list_sources` (with `includeImages: true`) and `project_conversation_read` on session `{sid}`. \
                     Look closely at the attached thumbnails/contact sheets and extracted palette, present the recommended `styleSuggestions` to the user, \
                     and once the user chooses a direction, call `project_apply_style` (and optionally refine `pc/theme.pc` or `pc/brushwork.pc` via `project_write_pc`)."
                ),
                "paperclip_authoring_guide" => {
                    let reg = dotwork_paperclip::dotwork_schema_registry();
                    let card = paperclip::render_language_card_with_schemas(&reg);
                    let target_note = args
                        .get("target")
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(|t| format!(" Focus on `target {t}`."))
                        .unwrap_or_default();
                    let session_note = args
                        .get("sessionId")
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| format!(" Active session: `{s}` — inspect it first with `session_brief` / `session_pc_outline`."))
                        .unwrap_or_default();
                    format!(
                        "Author clean, idiomatic Paperclip v2 (`.pc`) following the compiler-generated language card below.{target_note}{session_note}\n\
                         Workflow:\n\
                         1. Reuse imported tokens (`t.accent`, `t.space04`) and explicit `style extends` mixins (zero implicit CSS cascade).\n\
                         2. Validate every candidate edit with `paperclip_verify` (passing `stage: true` with `sessionId` to stage non-destructively into Studio's StagingSet for user preview & 1-click approval).\n\
                         3. If `paperclip_verify` returns diagnostics, apply its \"Did you mean?\" suggestions and re-verify until `valid: true`.\n\n\
                         {card}"
                    )
                }
                other => {
                    return json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32602, "message": format!("Unknown prompt \"{other}\"") }
                    });
                }
            };
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "messages": [{
                        "role": "user",
                        "content": { "type": "text", "text": text }
                    }]
                }
            })
        }
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let outcome = dispatch_session_tool(&store, &ctx, name, args.clone()).await;
            if outcome.is_ok()
                && matches!(name, "session_point" | "session_select" | "dotwork_point")
            {
                if let Some(ws_id) = args.get("sessionId").and_then(Value::as_str) {
                    let ttl = args
                        .get("ttlMs")
                        .and_then(Value::as_u64)
                        .unwrap_or(crate::channel::DEFAULT_POINTER_TTL_MS)
                        .clamp(1_500, crate::channel::MAX_POINTER_TTL_MS);
                    crate::channel_routes::schedule_volatile_expiry(
                        store.clone(),
                        ws_id.to_string(),
                        ttl,
                    );
                }
            }
            let inbox_meta = args
                .get("sessionId")
                .and_then(Value::as_str)
                .and_then(|sid| store.unread_room_inbox_summary(sid));
            match outcome {
                Ok(reply) => {
                    let mut result_obj = json!({
                        "content": reply.content,
                        "isError": false
                    });
                    if let Some(inbox) = inbox_meta {
                        result_obj["_meta"] = json!({ "inbox": inbox });
                    }
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": result_obj
                    })
                }
                Err(msg) => {
                    let mut result_obj = json!({
                        "content": [{ "type": "text", "text": msg }],
                        "isError": true
                    });
                    if let Some(inbox) = inbox_meta {
                        result_obj["_meta"] = json!({ "inbox": inbox });
                    }
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": result_obj
                    })
                }
            }
        }
        other => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Unknown MCP method \"{other}\"") }
        }),
    }
}

pub(super) fn run_blocking_store_op<T>(f: impl FnOnce() -> T) -> T {
    if tokio::runtime::Handle::try_current()
        .is_ok_and(|h| h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread)
    {
        tokio::task::block_in_place(f)
    } else {
        f()
    }
}

