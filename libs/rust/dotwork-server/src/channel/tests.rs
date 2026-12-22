use std::collections::BTreeMap;
use std::io::Cursor as IoCursor;

use crate::observe::ParticipantKind;

use super::*;

#[test]
fn sanitize_strips_bidi_and_disambiguates_duplicate_names_and_colors() {
    let mut roster = SessionRoster::new();
    let h1 = HelloRequest {
        protocol_version: 1,
        workspace_id: "ws-1".into(),
        resume_token: None,
        profile: HelloProfile {
            name: "Craig\u{202E}evil".into(),
            avatar_hash: None,
            capabilities: vec!["ui".into()],
            features: ParticipantFeatures::default(),
            ..Default::default()
        },
        topics: vec![FeedTopic::Docs, FeedTopic::Threads],
        cursors: BTreeMap::new(),
        stateless: false,
    };
    let j1 = roster.join_or_resume(Principal::local_owner("p:craig"), &h1, 1_000);
    assert_eq!(j1.session.name, "Craigevil");

    let h2 = HelloRequest {
        profile: HelloProfile {
            name: "Craigevil".into(),
            ..Default::default()
        },
        ..h1.clone()
    };
    let j2 = roster.join_or_resume(
        Principal::delegated("p:mcp-1", "p:craig", ChannelPolicy::Editor),
        &h2,
        1_010,
    );
    assert_eq!(j2.session.name, "Craigevil (2)");
    assert_ne!(j1.session.color, j2.session.color);

    // Bulk revoke delegated sessions for p:craig leaves owner intact!
    let revoked = roster.revoke_delegated_for("p:craig");
    assert_eq!(revoked.len(), 1);
    assert_eq!(revoked[0].session_id, j2.session.session_id);
    assert_eq!(roster.list().len(), 1);
}

#[test]
fn session_suspends_resumes_within_grace_and_evicts_after_grace() {
    let mut roster = SessionRoster::new();
    let hello = HelloRequest {
        protocol_version: 1,
        workspace_id: "ws-1".into(),
        resume_token: None,
        profile: HelloProfile {
            name: "Alice".into(),
            ..Default::default()
        },
        topics: default_topics(),
        cursors: BTreeMap::new(),
        stateless: false,
    };
    let j1 = roster.join_or_resume(Principal::local_owner("p:alice"), &hello, 1_000);
    let susp = roster
        .suspend_channel(&j1.channel_id, DEFAULT_SUSPEND_GRACE_MS, 2_000)
        .expect("suspend");
    assert_eq!(susp.state, SessionLifecycleState::Suspended);

    // Reconnect within 15s grace using resume_token -> same session_id, new channel_id!
    let resume_hello = HelloRequest {
        resume_token: Some(j1.resume_token.clone()),
        ..hello.clone()
    };
    let j2 = roster.join_or_resume(Principal::local_owner("p:alice"), &resume_hello, 10_000);
    assert!(j2.resumed);
    assert_eq!(j2.session.session_id, j1.session.session_id);
    assert_ne!(j2.channel_id, j1.channel_id);

    // Suspend again and let grace expire -> evicted cleanly
    roster.suspend_channel(&j2.channel_id, DEFAULT_SUSPEND_GRACE_MS, 11_000);
    assert!(roster.prune_expired(20_000).is_empty());
    let evicted = roster.prune_expired(26_001);
    assert_eq!(evicted.len(), 1);
    assert_eq!(evicted[0].session_id, j1.session.session_id);
    assert!(roster.list().is_empty());
}

#[test]
fn security_gate_blocks_cross_origin_ws_dns_rebinding_and_bad_bearer() {
    let sec = ChannelSecurityConfig {
        bearer_token: Some("secret-launch-tok".into()),
        ..Default::default()
    };
    assert!(sec.validate_host(Some("127.0.0.1:18651")).is_ok());
    assert!(sec.validate_host(Some("localhost:18651")).is_ok());
    assert!(sec.validate_host(Some("evil.attacker.com:18651")).is_err());

    assert!(sec.validate_ws_origin(Some("http://127.0.0.1:18651")).is_ok());
    assert!(sec.validate_ws_origin(Some("tauri://localhost")).is_ok());
    assert!(sec.validate_ws_origin(Some("https://evil.example")).is_err());

    assert!(sec.verify_bearer(Some("Bearer secret-launch-tok"), None).is_ok());
    assert!(sec.verify_bearer(None, Some("secret-launch-tok")).is_ok());
    assert!(sec.verify_bearer(Some("Bearer wrong"), None).is_err());
    assert!(sec.verify_bearer(None, None).is_err());

    // Server-minted entry kinds can never be posted by any client policy.
    assert!(authorize_command(ChannelPolicy::Owner, WorkspaceCommandKind::ThreadPostServerEntry).is_err());
    assert!(authorize_command(ChannelPolicy::Commenter, WorkspaceCommandKind::DocMutate).is_err());
    assert!(authorize_command(ChannelPolicy::Viewer, WorkspaceCommandKind::ThreadCreate).is_err());
}

#[test]
fn avatar_store_rejects_svg_and_reencodes_valid_png_to_128px_max() {
    let store = AvatarStore::new();
    assert!(store.ingest_raster(b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>").is_err());

    // Create a valid 256x256 PNG and ensure it is downscaled & content-addressed.
    let img = image::RgbaImage::from_pixel(256, 256, image::Rgba([40, 180, 240, 255]));
    let mut raw = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut IoCursor::new(&mut raw), image::ImageFormat::Png)
        .expect("encode png");

    let hash = store.ingest_raster(&raw).expect("ingest raster");
    assert!(hash.starts_with("sha256:"));
    let stored = store.get(&hash).expect("stored bytes");
    let decoded = image::load_from_memory(&stored).expect("decode stored");
    assert!(decoded.width() <= MAX_AVATAR_OUTPUT_DIM);
    assert!(decoded.height() <= MAX_AVATAR_OUTPUT_DIM);
}

#[test]
fn pf1_pf2_pf3_pf4_pf5_pointer_scoping_fanout_and_uri_codec() {
    let mut roster = SessionRoster::new();
    let ui_hello = |name: &str| HelloRequest {
        protocol_version: 1,
        workspace_id: "ws-pf".into(),
        resume_token: None,
        profile: HelloProfile {
            name: name.into(),
            avatar_hash: None,
            capabilities: vec!["ui".into(), "followable".into()],
            features: ParticipantFeatures::default(),
            ..Default::default()
        },
        topics: default_topics(),
        cursors: BTreeMap::new(),
        stateless: false,
    };
    let agent_hello = |name: &str| HelloRequest {
        protocol_version: 1,
        workspace_id: "ws-pf".into(),
        resume_token: None,
        profile: HelloProfile {
            name: name.into(),
            avatar_hash: None,
            capabilities: vec!["headless".into()],
            features: ParticipantFeatures::default(),
            ..Default::default()
        },
        topics: default_topics(),
        cursors: BTreeMap::new(),
        stateless: true,
    };

    let claude = roster.join_or_resume(
        Principal::delegated("mcp:claude", "p:craig", ChannelPolicy::Owner),
        &agent_hello("Claude"),
        1_000,
    );
    let sample_stop = || AttentionStop {
        target: TargetRef::Node {
            file: Some("header.pc".into()),
            id: "NotificationBadge".into(),
            instance: Some(1),
        },
        caption: Some("Clips at 320px".into()),
        preview: Some(PreviewFrame {
            scene: Some("Dusk".into()),
            variant: None,
            cue: None,
            t: Some(1.4),
        }),
        select: Some(true),
    };

    // PF5: No live UI window open -> live_target_windows == 0, valid focusUrl & deepLink.
    let r0 = roster
        .set_pointer(
            &claude.session.session_id,
            vec![sample_stop()],
            PointerIntent::Show,
            None,
            None,
            None,
            false,
            1,
            1,
            1_100,
        )
        .expect("set_pointer with 0 windows");
    assert_eq!(r0.live_target_windows, 0);
    assert_eq!(r0.pointer.target_session_id, None);
    let (focus_url, deep_link) =
        build_focus_urls("http://127.0.0.1:8651/studio/?session=ws-pf", "ws-pf", &sample_stop());
    assert!(focus_url.contains("#file=header.pc&node=NotificationBadge&instance=1"));
    assert!(focus_url.contains("scene=Dusk&t=1.4&select=1&caption=Clips+at+320px"));
    assert!(deep_link.starts_with("dotwork://session/ws-pf?file=header.pc&node=NotificationBadge"));

    // Connect Craig on Mac (active at t=2000), Craig on iPad (active at t=1500), and Alex on iPad (t=2500).
    let craig_ipad = roster.join_or_resume(
        Principal::local_owner("p:craig"),
        &ui_hello("Craig iPad"),
        1_500,
    );
    let craig_mac = roster.join_or_resume(
        Principal::local_owner("p:craig"),
        &ui_hello("Craig Mac"),
        2_000,
    );
    let alex_ipad = roster.join_or_resume(
        Principal {
            id: "p:alex".into(),
            policy: ChannelPolicy::Editor,
            on_behalf_of: None,
            badge: PrincipalBadge::Guest,
        },
        &ui_hello("Alex"),
        2_500,
    );

    // PF1 + PF3: Claude (on_behalf_of: p:craig) steers Craig's most-recently-active Mac, NEVER Alex.
    let r1 = roster
        .set_pointer(
            &claude.session.session_id,
            vec![sample_stop()],
            PointerIntent::Show,
            None,
            None,
            None,
            false,
            1,
            2,
            3_000,
        )
        .expect("PF1/PF3");
    assert_eq!(r1.live_target_windows, 2);
    assert_eq!(r1.pointer.intent, PointerIntent::Show);
    assert_eq!(r1.pointer.target_principal_id.as_deref(), Some("p:craig"));
    assert_eq!(
        r1.pointer.target_session_id.as_deref(),
        Some(craig_mac.session.session_id.as_str())
    );

    // Fan-out privacy hygiene: Craig Mac sees Show; Alex sees Ambient with target_* stripped.
    let raw_payload = serde_json::json!({ "frame": r1.frame });
    let for_craig_mac = sanitize_volatile_payload_for_subscriber(
        &raw_payload,
        "p:craig",
        &craig_mac.session.session_id,
    );
    assert_eq!(for_craig_mac.pointer("/frame/pointer/intent").and_then(|v| v.as_str()), Some("show"));
    let for_alex = sanitize_volatile_payload_for_subscriber(
        &raw_payload,
        "p:alex",
        &alex_ipad.session.session_id,
    );
    assert_eq!(for_alex.pointer("/frame/pointer/intent").and_then(|v| v.as_str()), Some("ambient"));
    assert!(for_alex.pointer("/frame/pointer/targetSessionId").is_none());

    // PF3 part 2: Craig touches iPad -> next Show targets Craig's iPad!
    roster.touch(&craig_ipad.session.session_id, 3_500);
    let r3 = roster
        .set_pointer(
            &claude.session.session_id,
            vec![sample_stop()],
            PointerIntent::Show,
            None,
            None,
            None,
            false,
            1,
            2,
            3_600,
        )
        .expect("PF3 iPad switch");
    assert_eq!(
        r3.pointer.target_session_id.as_deref(),
        Some(craig_ipad.session.session_id.as_str())
    );

    // PF1 cross-peer rejection: Claude explicitly requesting Alex's session is downgraded to Ambient.
    let r_denied = roster
        .set_pointer(
            &claude.session.session_id,
            vec![sample_stop()],
            PointerIntent::Show,
            Some(&alex_ipad.session.session_id),
            None,
            None,
            false,
            1,
            2,
            3_700,
        )
        .expect("PF1 cross-peer downgrade");
    assert_eq!(r_denied.pointer.intent, PointerIntent::Ambient);
    assert_eq!(r_denied.downgraded_reason, Some("target_not_owned_by_delegator"));

    // PF2: Thread-scoped shared room agent replying to Alex targets strictly Alex.
    let shared_agent = roster.join_or_resume(
        Principal {
            id: "agent:shared".into(),
            policy: ChannelPolicy::Editor,
            on_behalf_of: None,
            badge: PrincipalBadge::Delegated,
        },
        &agent_hello("Shared Designer"),
        3_800,
    );
    let r2 = roster
        .set_pointer(
            &shared_agent.session.session_id,
            vec![sample_stop()],
            PointerIntent::Show,
            None,
            Some(("p:alex".into(), Some(alex_ipad.session.session_id.clone()))),
            None,
            false,
            1,
            2,
            3_900,
        )
        .expect("PF2 thread-scoped");
    assert_eq!(r2.pointer.intent, PointerIntent::Show);
    assert_eq!(
        r2.pointer.target_session_id.as_deref(),
        Some(alex_ipad.session.session_id.as_str())
    );

    // PF4: Self cross-device handoff (Craig Mac -> Craig iPad) succeeds; Craig Mac -> Alex downgrades.
    let r_self = roster
        .set_pointer(
            &craig_mac.session.session_id,
            vec![sample_stop()],
            PointerIntent::Show,
            Some(&craig_ipad.session.session_id),
            None,
            None,
            false,
            1,
            2,
            4_000,
        )
        .expect("PF4 self handoff");
    assert_eq!(r_self.pointer.intent, PointerIntent::Show);
    assert_eq!(
        r_self.pointer.target_session_id.as_deref(),
        Some(craig_ipad.session.session_id.as_str())
    );
    let r_other = roster
        .set_pointer(
            &craig_mac.session.session_id,
            vec![sample_stop()],
            PointerIntent::Show,
            Some(&alex_ipad.session.session_id),
            None,
            None,
            false,
            1,
            2,
            4_100,
        )
        .expect("PF4 peer rejection");
    assert_eq!(r_other.pointer.intent, PointerIntent::Ambient);
    assert_eq!(r_other.downgraded_reason, Some("consent_required"));
}

#[test]
fn window_id_isolation_fail_closed_ladder_prevents_cross_stream_hijacking() {
    let mut roster = SessionRoster::default();
    let make_ui = |name: &str, wid: Option<&str>, bound: bool| HelloRequest {
        protocol_version: 1,
        workspace_id: "ws-win".into(),
        resume_token: None,
        profile: HelloProfile {
            name: name.into(),
            capabilities: vec!["ui".into(), "stage".into()],
            window_id: wid.map(str::to_string),
            window_bound: bound,
            ..Default::default()
        },
        topics: vec![FeedTopic::Presence],
        cursors: BTreeMap::new(),
        stateless: false,
    };
    let make_agent = |name: &str, wid: &str| HelloRequest {
        protocol_version: 1,
        workspace_id: "ws-win".into(),
        resume_token: None,
        profile: HelloProfile {
            name: name.into(),
            capabilities: vec!["headless".into()],
            window_id: Some(wid.into()),
            window_bound: true,
            ..Default::default()
        },
        topics: vec![FeedTopic::Presence],
        cursors: BTreeMap::new(),
        stateless: true,
    };
    let stop = || AttentionStop {
        target: TargetRef::Node {
            file: Some("spacing-variations.pc".into()),
            id: "Density01_Current".into(),
            instance: None,
        },
        caption: Some("Density card".into()),
        preview: None,
        select: Some(true),
    };

    let win_a_key = derive_mcp_window_id("mcp-chat-a");
    let win_b_key = derive_mcp_window_id("mcp-chat-b");
    assert_ne!(win_a_key, win_b_key);
    assert!(win_a_key.starts_with("win_"));
    assert!(!win_a_key.contains("mcp-chat-a"), "opaque windowId must not leak raw Mcp-Session-Id");
    assert_eq!(
        append_window_param("http://127.0.0.1:8651/studio/?session=s1&layout=slim#node=Hero", Some(&win_a_key)),
        format!("http://127.0.0.1:8651/studio/?session=s1&layout=slim&window={win_a_key}#node=Hero"),
    );

    let chat_a = roster.join_or_resume(
        Principal::delegated("mcp:chat-a", "p:local-owner", ChannelPolicy::Owner),
        &make_agent("Antigravity A", &win_a_key),
        1_000,
    );
    let chat_b = roster.join_or_resume(
        Principal::delegated("mcp:chat-b", "p:local-owner", ChannelPolicy::Owner),
        &make_agent("Antigravity B", &win_b_key),
        1_050,
    );

    // 1. Two URL-bound windows: even when Window B is touched MORE RECENTLY, Chat A steers ONLY Window A.
    let win_a = roster.join_or_resume(
        Principal::local_owner("p:local-owner"),
        &make_ui("Designer A", Some(&win_a_key), true),
        1_100,
    );
    let win_b = roster.join_or_resume(
        Principal::local_owner("p:local-owner"),
        &make_ui("Designer B", Some(&win_b_key), true),
        2_500,
    );
    roster.touch(&win_b.session.session_id, 3_000);

    let r_a = roster
        .set_pointer(&chat_a.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 1, 3_100)
        .expect("Chat A show");
    assert_eq!(r_a.pointer.intent, PointerIntent::Show);
    assert_eq!(r_a.pointer.target_session_id.as_deref(), Some(win_a.session.session_id.as_str()));

    let r_b = roster
        .set_pointer(&chat_b.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 2, 3_200)
        .expect("Chat B show");
    assert_eq!(r_b.pointer.intent, PointerIntent::Show);
    assert_eq!(r_b.pointer.target_session_id.as_deref(), Some(win_b.session.session_id.as_str()));

    // 2. Hard isolation: if Window A closes while Window B (bound to Chat B) stays open,
    //    Chat A MUST NOT hijack Window B — fails closed to Ambient (`no_matching_window`).
    roster.evict_session(&win_a.session.session_id);
    let r_closed = roster
        .set_pointer(&chat_a.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 3, 3_300)
        .expect("Chat A with closed window");
    assert_eq!(r_closed.pointer.intent, PointerIntent::Ambient);
    assert_eq!(r_closed.pointer.target_session_id, None);
    assert_eq!(r_closed.downgraded_reason, Some("no_matching_window"));

    // 3. Reopening Window A with the same `?window=` key immediately re-pairs to Chat A.
    let win_a_reopened = roster.join_or_resume(
        Principal::local_owner("p:local-owner"),
        &make_ui("Designer A2", Some(&win_a_key), true),
        3_400,
    );
    let r_reopened = roster
        .set_pointer(&chat_a.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 4, 3_500)
        .expect("Chat A after reopen");
    assert_eq!(r_reopened.pointer.intent, PointerIntent::Show);
    assert_eq!(
        r_reopened.pointer.target_session_id.as_deref(),
        Some(win_a_reopened.session.session_id.as_str()),
    );

    // 4. Close both bound windows -> test manual tabs (unclaimed `window_bound: false`).
    roster.evict_session(&win_a_reopened.session.session_id);
    roster.evict_session(&win_b.session.session_id);

    // 4a. Single manual tab -> zero-friction steering works!
    let tab1 = roster.join_or_resume(
        Principal::local_owner("p:local-owner"),
        &make_ui("Tab 1", Some("tab_111"), false),
        4_000,
    );
    let r_single = roster
        .set_pointer(&chat_a.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 5, 4_100)
        .expect("single unclaimed tab");
    assert_eq!(r_single.pointer.intent, PointerIntent::Show);
    assert_eq!(r_single.pointer.target_session_id.as_deref(), Some(tab1.session.session_id.as_str()));

    // 4b. Open a second manual tab -> 2 unclaimed tabs is AMBIGUOUS -> fail closed instead of hijacking!
    let tab2 = roster.join_or_resume(
        Principal::local_owner("p:local-owner"),
        &make_ui("Tab 2", Some("tab_222"), false),
        4_200,
    );
    let r_ambig = roster
        .set_pointer(&chat_a.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 6, 4_300)
        .expect("ambiguous unclaimed tabs");
    assert_eq!(r_ambig.pointer.intent, PointerIntent::Ambient);
    assert_eq!(r_ambig.pointer.target_session_id, None);
    assert_eq!(r_ambig.downgraded_reason, Some("ambiguous_target_window"));

    // 4c. User follows Chat A in Tab 1 while designing in Tab 2 (Tab 2 touched more recently):
    //     Chat A steers ONLY Tab 1, and Chat B steers ONLY Tab 2 (the sole tab not following Chat A)!
    roster
        .set_following(&tab1.session.session_id, Some(chat_a.session.session_id.clone()), 1, 6, 4_350)
        .expect("tab1 follows chat_a");
    roster.touch(&tab2.session.session_id, 4_400);

    let r_follow_a = roster
        .set_pointer(&chat_a.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 7, 4_500)
        .expect("Chat A steers follower Tab 1");
    assert_eq!(r_follow_a.pointer.intent, PointerIntent::Show);
    assert_eq!(r_follow_a.pointer.target_session_id.as_deref(), Some(tab1.session.session_id.as_str()));

    let r_chat_b_tab2 = roster
        .set_pointer(&chat_b.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 8, 4_600)
        .expect("Chat B does not steal Tab 1 (following Chat A), steers unclaimed Tab 2");
    assert_eq!(r_chat_b_tab2.pointer.intent, PointerIntent::Show);
    assert_eq!(r_chat_b_tab2.pointer.target_session_id.as_deref(), Some(tab2.session.session_id.as_str()));
}

#[test]
fn rejoining_same_window_id_evicts_prior_ghost_session() {
    let mut roster = SessionRoster::default();
    let make_hello = |window_id: &str| HelloRequest {
        protocol_version: 1,
        workspace_id: "ws-1".to_string(),
        resume_token: None,
        profile: HelloProfile {
            name: "Designer".to_string(),
            kind: Some(ParticipantKind::Human),
            capabilities: vec!["ui".to_string(), "presence".to_string()],
            window_id: Some(window_id.to_string()),
            window_bound: false,
            ..Default::default()
        },
        topics: vec![FeedTopic::Presence],
        cursors: BTreeMap::new(),
        stateless: false,
    };

    let first = roster.join_or_resume(
        Principal::local_owner("p:local-owner"),
        &make_hello("tab_reload_1"),
        1_000,
    );
    let second_tab = roster.join_or_resume(
        Principal::local_owner("p:local-owner"),
        &make_hello("tab_other_2"),
        1_100,
    );
    assert_eq!(roster.list().len(), 2);

    // Reloading tab_reload_1 without a clean bye replaces first in-place without touching tab_other_2.
    let reloaded = roster.join_or_resume(
        Principal::local_owner("p:local-owner"),
        &make_hello("tab_reload_1"),
        1_200,
    );
    let ids: Vec<String> = roster.list().into_iter().map(|s| s.session_id).collect();
    assert!(!ids.contains(&first.session.session_id), "old session for same window must be evicted");
    assert!(ids.contains(&reloaded.session.session_id));
    assert!(ids.contains(&second_tab.session.session_id));
    assert_eq!(ids.len(), 2);
}
