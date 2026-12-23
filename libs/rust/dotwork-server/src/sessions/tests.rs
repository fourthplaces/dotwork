#[cfg(test)]
mod brushwork_bundle_tests {
    use super::super::*;
    use dotwork_runtime::schema::RuntimeClass;

    fn solid_png(rgba: [u8; 4]) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(4, 4, image::Rgba(rgba))
            .write_to(&mut out, image::ImageFormat::Png)
            .expect("encode png");
        out.into_inner()
    }

    #[test]
    fn packs_canonical_brushwork_dotwork_roundtrip_with_assets_behavior_and_book() {
        let sky = solid_png([40, 60, 120, 255]);
        let poster = solid_png([250, 240, 220, 255]);
        let book = json!({
            "title": "Finding Light",
            "interface": { "cues": [{ "id": "bloom", "label": "Bloom" }] },
            "entities": {
                "butterfly": { "label": "Butterfly", "forms": { "main": {}, "lifting": {} } }
            },
            "scenes": [
                { "name": "Zero", "holds": { "butterfly": { "as": "main", "at": [0.4, 0.5], "size": 0.2 } } },
                { "name": "Take Care" }
            ],
            "backplates": [
                { "id": "sky", "imageUrl": "backplates/sky.png", "depth": 0.9, "size": 1.12 },
                { "id": "far", "imageUrl": "https://example.com/far.png", "depth": 0.5, "size": 1.0 }
            ],
            "paintings": { "butterfly.main": { "dots": [[0.1, 0.2, 0.01]] } }
        });
        let images = BTreeMap::from([("backplates/sky.png".to_string(), sky.clone())]);
        let pack = || {
            export::pack_brushwork_book(
                "Fallback",
                book.clone(),
                &images,
                Some(&poster),
                Some("export default {};"),
                None,
            )
            .expect("pack brushwork .dotwork")
        };
        let exported = pack();
        assert_eq!(exported.filename, "finding-light.dotwork");
        assert_eq!(exported.bytes, pack().bytes, "same Book makes the same bytes");

        let packed = PackedBundle::from_bytes(&exported.bytes, None, ReadLimits::default())
            .expect("canonical reader accepts the export");
        assert_eq!(packed.bundle.runtime_class, RuntimeClass::Brushwork);
        assert_eq!(packed.bundle.skin_hash, exported.skin_hash);
        assert!(packed.bundle.portable_gpu.is_some(), "GPU payload travels");
        let caps = packed.bundle.required_capabilities().expect("capabilities");
        assert!(
            caps.capabilities.iter().any(|c| c.as_str() == "brushwork-js"),
            "books with visible image-only backplates honestly declare brushwork-js capability: {:?}",
            caps.capabilities
        );
        assert_eq!(packed.behavior_js.as_deref(), Some("export default {};"));
        assert_eq!(packed.bundle.skin.document.interface.cues[0].id, "bloom");
        assert_eq!(packed.bundle.skin.document.scenes.len(), 2);

        let out = packed.bundle.skin.book.as_ref().expect("skin.book");
        assert_eq!(out["title"], "Finding Light");
        assert_eq!(out["scenes"][0]["holds"]["butterfly"]["size"], json!(0.2));
        assert_eq!(out["paintings"]["butterfly.main"]["dots"][0][1], json!(0.2));
        let sky_key = out["backplates"][0]["asset"].as_str().expect("baked backplate key");
        assert_eq!(out["backplates"][0]["imageUrl"], sky_key);
        assert_eq!(packed.assets.get(sky_key), Some(&sky));
        assert_eq!(packed.bundle.baked.assets[sky_key].mime_type, "image/png");
        assert_eq!(out["backplates"][1]["imageUrl"], "https://example.com/far.png");
        assert!(out["backplates"][1].get("asset").is_none(), "remote refs stay as written");
        let (mime, bytes) = packed.poster().expect("poster");
        assert_eq!((mime, bytes), ("image/png", poster.as_slice()));

        // The public wrapper keeps its signature and filename for a Book without images,
        // and pure-painted books without image-only backplates declare `brushwork-gpu`.
        let legacy = pack_brushwork_dotwork(
            "Fallback",
            br#"{"entities":{"orb":{"forms":{"main":{"painting":{"shape":"ball","dots":32}}}}},"scenes":[{"name":"Only","holds":{"orb":{"at":[0.0,0.0],"size":0.4}}}]}"#,
            None,
            None,
        )
            .expect("pack untitled book");
        assert_eq!(legacy.filename, "fallback.dotwork");
        let pure_packed = PackedBundle::from_bytes(&legacy.bytes, None, ReadLimits::default()).expect("reads back");
        let pure_caps = pure_packed.bundle.required_capabilities().expect("pure capabilities");
        assert!(
            pure_caps.capabilities.iter().any(|c| c.as_str() == "brushwork-gpu"),
            "pure procedural/painted book must declare brushwork-gpu: {:?}",
            pure_caps.capabilities
        );
    }

    fn test_session_store() -> Arc<SessionStore> {
        SessionStore::new(
            crate::designer::LlmDesignerProvider::from_env(),
            crate::vision::AutoVisionProvider::from_env(),
            false,
        )
    }

    #[test]
    fn stream_abort_leaves_committed_html_cache_untouched() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Stream Purity Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let initial_pc = "target html\npublic component Hero {\n  render div {\n    text \"Original\"\n  }\n}\n";
        let _ = store
            .write_pc_file(&sid, "hero.pc", initial_pc, "designer")
            .expect("seed hero.pc");

        let committed_before = {
            store.read_session(&sid).unwrap().html_cache.clone()
        };
        assert!(!committed_before.is_empty(), "html_cache must be seeded");

        // Stream several incomplete / partial chunks
        let _ = store
            .stream_pc_chunk(
                &sid,
                "hero.pc",
                "replace",
                "target html\npublic component Hero {\n  render div {\n    text \"Streaming...",
                "agent:claude",
            )
            .expect("stream partial chunk");

        {
            let guard = store.read_session(&sid).unwrap();
            let s = &*guard;
            // Committed html_cache MUST remain untouched during ephemeral streaming!
            assert_eq!(s.html_cache, committed_before);
            assert!(s.live_html_cache.is_some());
        }

        // Abort stream -> drops live_html_cache cleanly and leaves committed state identical
        let _ = store
            .stream_pc_chunk(&sid, "hero.pc", "abort", "", "agent:claude")
            .expect("abort stream");

        {
            let guard = store.read_session(&sid).unwrap();
            let s = &*guard;
            assert!(s.live_html_cache.is_none());
            assert!(s.streaming_pc_buffers.is_empty());
            assert_eq!(s.html_cache, committed_before);
        }
    }

    #[test]
    fn per_slice_concurrent_live_streaming_zero_overwrite_zero_blink_and_clean_bridge() {
        use dotwork_paperclip::slice::{UiSliceSource, UiSliceSpec};
        use paperclip::{Expr, MutationOp};

        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Per-Slice Live Streaming Invariant Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let tokens_pc = "target any\npublic token surface = #f6f2ea\n";
        let app_pc = "target html\nimport \"./tokens.pc\" as t\npublic component Hero {\n  render section root {\n    style { padding: 16px }\n    h1 { text \"Atelier\" }\n  }\n}\n";
        let _ = store.write_pc_file(&sid, "tokens.pc", tokens_pc, "designer").unwrap();
        let _ = store.write_pc_file(&sid, "app.pc", app_pc, "designer").unwrap();

        let committed_before = {
            store.read_session(&sid).unwrap().html_cache.clone()
        };

        let actor_a = Actor::new("agent:w1", ParticipantKind::Agent, "Worker 1");
        let actor_b = Actor::new("agent:w2", ParticipantKind::Agent, "Worker 2");
        let actor_c = Actor::new("agent:w3", ParticipantKind::Agent, "Worker 3");

        // 1. Stream 3 concurrent partial slices (2 HTML + 1 native .pc) into the SAME `app.pc`!
        assert!(store
            .stream_ui_slice_preview(
                &sid,
                "app.pc",
                Some("tokens.pc"),
                &UiSliceSpec {
                    name: "MetricStrip".into(),
                    target: "html".into(),
                    source: UiSliceSource::Html(
                        "<section class=\"p-6 bg-[#f6f2ea]\"><h2>$48.2K</h2><span class=\"text-xs".into(),
                    ),
                    frame: Some([40.0, 400.0, 420.0, 140.0]),
                    implements: None,
                    props: BTreeMap::new(),
                    variants: BTreeMap::new(),
                    imports: vec![],
                },
                actor_a.clone(),
                "shotgun:r1:app.pc:MetricStrip",
            )
            .expect("stream MetricStrip"));

        assert!(store
            .stream_ui_slice_preview(
                &sid,
                "app.pc",
                Some("tokens.pc"),
                &UiSliceSpec {
                    name: "ActivityFeed".into(),
                    target: "html".into(),
                    source: UiSliceSource::Html(
                        "<div class=\"p-5 bg-[#f6f2ea]\"><h3>Live Activity</h3>".into(),
                    ),
                    frame: Some([500.0, 400.0, 420.0, 260.0]),
                    implements: None,
                    props: BTreeMap::new(),
                    variants: BTreeMap::new(),
                    imports: vec![],
                },
                actor_b.clone(),
                "shotgun:r1:app.pc:ActivityFeed",
            )
            .expect("stream ActivityFeed"));

        assert!(store
            .stream_ui_slice_preview(
                &sid,
                "app.pc",
                Some("tokens.pc"),
                &UiSliceSpec {
                    name: "QuickActions".into(),
                    target: "html".into(),
                    source: UiSliceSource::Pc(
                        "public component QuickActions {\n  render div root {\n    button cta { text \"Publish Now".into(),
                    ),
                    frame: Some([960.0, 400.0, 320.0, 140.0]),
                    implements: None,
                    props: BTreeMap::new(),
                    variants: BTreeMap::new(),
                    imports: vec![],
                },
                actor_c.clone(),
                "shotgun:r1:app.pc:QuickActions",
            )
            .expect("stream QuickActions"));

        // Verify ZERO overwrites AND 100% pure committed `html_cache`!
        {
            let guard = store.read_session(&sid).unwrap();
            let s = &*guard;
            assert_eq!(s.html_cache, committed_before);
            let live_json = serde_json::to_string(
                s.live_html_cache.as_ref().unwrap().get("app.pc").unwrap(),
            )
            .unwrap();
            assert!(live_json.contains("Atelier"), "{live_json}");
            assert!(live_json.contains("$48.2K"), "{live_json}");
            assert!(live_json.contains("Live Activity"), "{live_json}");
            assert!(live_json.contains("Publish Now"), "{live_json}");
        }

        // 2. Concurrent human Designer edit to `Hero` while all 3 workers are mid-stream!
        let base_doc = paperclip::parse_document(app_pc, "app.pc").unwrap();
        let hero_root_id = base_doc.components[0].render.as_ref().unwrap().id.clone();
        let human = Actor::new("human:craig", ParticipantKind::Human, "Craig");
        let _ = store
            .reconcile_batch(
                &sid,
                human,
                "Edit Hero padding",
                None,
                vec![StateOp::Pc {
                    path: "app.pc".into(),
                    op: MutationOp::SetElementStyleDecl {
                        element_id: hero_root_id,
                        variant_combo: Vec::new(),
                        property: "padding".into(),
                        value: Expr::Measurement {
                            value: 32.0,
                            unit: "px".into(),
                        },
                    },
                }],
                ConflictPolicy::LastWriteWins,
            )
            .expect("human edit succeeds");
        {
            let guard = store.read_session(&sid).unwrap();
            let s = &*guard;
            let live_out = s.live_html_cache.as_ref().unwrap().get("app.pc").unwrap();
            let live_json = serde_json::to_string(live_out).unwrap();
            let live_css = paperclip_html::render_output_css(live_out);
            assert!(live_css.contains("32px"), "human edit immediately reflected in live cache");
            assert!(live_json.contains("$48.2K"), "Worker 1 did NOT blink out");
            assert!(live_json.contains("Live Activity"), "Worker 2 did NOT blink out");
            assert!(live_json.contains("Publish Now"), "Worker 3 did NOT blink out");
        }

        // 3. Worker 1 commits final `MetricStrip` ($99.9K) while Workers 2 & 3 are STILL streaming!
        store.clear_streaming_preview(&sid, &actor_a.id, "shotgun:r1:app.pc:MetricStrip");
        let _ = store
            .upsert_ui_slices(
                &sid,
                UpsertUiSlicesRequest {
                    target: Some("html".into()),
                    file: Some("app.pc".into()),
                    tokens_file: Some("tokens.pc".into()),
                    foundation: None,
                    slices: vec![UiSliceSpec {
                        name: "MetricStrip".into(),
                        target: "html".into(),
                        source: UiSliceSource::Html(
                            "<section class=\"p-6 bg-[#f6f2ea]\"><h2>$99.9K</h2></section>".into(),
                        ),
                        frame: Some([40.0, 400.0, 420.0, 140.0]),
                        implements: None,
                        props: BTreeMap::new(),
                        variants: BTreeMap::new(),
                        imports: vec![],
                    }],
                    base_rev: None,
                },
                actor_a,
            )
            .expect("commit MetricStrip");
        {
            let guard = store.read_session(&sid).unwrap();
            let s = &*guard;
            let live_json = serde_json::to_string(
                s.live_html_cache.as_ref().unwrap().get("app.pc").unwrap(),
            )
            .unwrap();
            assert!(live_json.contains("$99.9K"), "Worker 1 snapped to final committed state");
            assert!(live_json.contains("Live Activity"), "Worker 2 stayed live (zero blink!)");
            assert!(live_json.contains("Publish Now"), "Worker 3 stayed live (zero blink!)");
        }

        // 4. Worker 3 ABORTS -> ONLY Worker 3 disappears; Worker 2 stays live!
        store.abort_ui_slice_preview(&sid, "app.pc", actor_c, "shotgun:r1:app.pc:QuickActions");
        {
            let guard = store.read_session(&sid).unwrap();
            let s = &*guard;
            let live_json = serde_json::to_string(
                s.live_html_cache.as_ref().unwrap().get("app.pc").unwrap(),
            )
            .unwrap();
            assert!(!live_json.contains("Publish Now"), "aborted Worker 3 must vanish cleanly");
            assert!(live_json.contains("$99.9K"), "committed Worker 1 stays");
            assert!(live_json.contains("Live Activity"), "sibling Worker 2 stays live!");
        }

        // 5. Worker 2 (LAST active stream) commits -> bridges `live_html_cache -> committed` and drops it!
        store.clear_streaming_preview(&sid, &actor_b.id, "shotgun:r1:app.pc:ActivityFeed");
        let _ = store
            .upsert_ui_slices(
                &sid,
                UpsertUiSlicesRequest {
                    target: Some("html".into()),
                    file: Some("app.pc".into()),
                    tokens_file: Some("tokens.pc".into()),
                    foundation: None,
                    slices: vec![UiSliceSpec {
                        name: "ActivityFeed".into(),
                        target: "html".into(),
                        source: UiSliceSource::Html(
                            "<div class=\"p-5 bg-[#f6f2ea]\"><h3>Final Activity</h3></div>".into(),
                        ),
                        frame: Some([500.0, 400.0, 420.0, 260.0]),
                        implements: None,
                        props: BTreeMap::new(),
                        variants: BTreeMap::new(),
                        imports: vec![],
                    }],
                    base_rev: None,
                },
                actor_b,
            )
            .expect("commit ActivityFeed");
        {
            let guard = store.read_session(&sid).unwrap();
            let s = &*guard;
            assert!(s.live_html_cache.is_none(), "live_html_cache must drop after last stream commits");
            assert!(s.streaming_pc_buffers.is_empty());
            let final_json = serde_json::to_string(s.html_cache.get("app.pc").unwrap()).unwrap();
            assert!(final_json.contains("Atelier"));
            assert!(final_json.contains("$99.9K"));
            assert!(final_json.contains("Final Activity"));
            assert!(!final_json.contains("Publish Now"));
        }
    }

    #[test]
    fn studio_chat_three_tier_router_classifies_shotgun_fast_edit_and_full_agent() {
        use super::super::designer::{classify_studio_chat_route, StudioChatRoute};

        // Tier 2: Multi-component / greenfield builds -> Parallel Shotgun
        assert_eq!(
            classify_studio_chat_route("Build a 4-card editorial dashboard", "html", false, false, false),
            StudioChatRoute::Shotgun
        );
        assert_eq!(
            classify_studio_chat_route("Create a pricing page with 3 tiers", "swiftui", false, false, false),
            StudioChatRoute::Shotgun
        );
        assert_eq!(
            classify_studio_chat_route("Add 2 telemetry cards", "compose", false, false, false),
            StudioChatRoute::Shotgun
        );

        // Tier 1: Quick direct UI tweaks & deictic / selected-element edits -> FastEdit (NEVER Shotgun!)
        assert_eq!(
            classify_studio_chat_route("Make the hero button darker", "html", false, false, false),
            StudioChatRoute::FastEdit
        );
        assert_eq!(
            classify_studio_chat_route("Change title to Lumen Pro and bump padding", "swiftui", false, false, false),
            StudioChatRoute::FastEdit
        );
        assert_eq!(
            classify_studio_chat_route("Add 2 bullet points to this card", "html", false, false, false),
            StudioChatRoute::FastEdit
        );
        assert_eq!(
            classify_studio_chat_route("Add a button inside this checkout panel", "html", false, false, true),
            StudioChatRoute::FastEdit
        );
        assert_eq!(
            classify_studio_chat_route("Add 2 metric tiles", "html", false, false, true),
            StudioChatRoute::FastEdit
        );

        // Tier 3: Doodles, attached screenshots, visual inspection, or complex scripts -> FullAgent
        assert_eq!(
            classify_studio_chat_route("Build a 4-card dashboard", "html", true, false, false),
            StudioChatRoute::FullAgent
        );
        assert_eq!(
            classify_studio_chat_route("Build a 4-card dashboard", "html", false, true, false),
            StudioChatRoute::FullAgent
        );
        assert_eq!(
            classify_studio_chat_route("Why is the card overlapping?", "html", false, false, false),
            StudioChatRoute::FullAgent
        );
        assert_eq!(
            classify_studio_chat_route("Refactor behavior.js state machine", "html", false, false, false),
            StudioChatRoute::FullAgent
        );
    }

    #[test]
    fn mixed_engine_compile_with_mounts_and_atomic_child_updates() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Mixed Engine Mount Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let theme_pc = r#"
target any
public variant light
public token accent #22d3ee
token variant light {
  accent: #0ea5e9
}
"#;
        let bg_pc = r#"
target dotwork/brushwork
import "./theme.pc" as theme

public component BgArtwork {
  prop ink = theme.accent { role: "ink" }
  prop density = 1.0 { range: [0.2, 2.0] }
  render Book(name: "BgArtwork", transparent: true) {
    Entity(id: "orb", kind: "disc", color: ink)
    Scene(name: "Base") {
      Hold orb(at: [0.5, 0.5], size: 0.2)
    }
  }
}
"#;
        let stage_pc = r#"
target html
import "./theme.pc" as theme
import "./bg.pc" as bg

public component Stage {
  render div {
    bg.BgArtwork(ink: theme.accent, density: 1.4)
  }
}
"#;
        store
            .write_pc_file(&sid, "theme.pc", theme_pc, "designer")
            .expect("write theme.pc");
        store
            .write_pc_file(&sid, "bg.pc", bg_pc, "designer")
            .expect("write bg.pc");
        store
            .write_pc_file(&sid, "stage.pc", stage_pc, "designer")
            .expect("write stage.pc");

        // 1. `compile_pc_engine` compiles stage.pc + precompiled child artifact atomically.
        let compiled = store
            .compile_pc_engine(&sid, "stage.pc")
            .expect("compile_pc_engine stage.pc");
        assert_eq!(compiled["targetId"], json!("html"));
        let mounted = compiled["mountedArtifacts"]
            .as_object()
            .expect("mountedArtifacts object");
        let artifact = mounted
            .get("bg.pc::BgArtwork")
            .expect("expected bg.pc::BgArtwork artifact");
        assert_eq!(artifact["targetId"], json!("dotwork/brushwork"));
        assert_eq!(artifact["readOnly"], json!(false));
        assert_eq!(artifact["payload"]["transparent"], json!(true));
        let token_matrix = artifact["tokenMatrix"]
            .as_object()
            .expect("tokenMatrix present");
        assert!(token_matrix.contains_key(""), "base tokens present");
        assert!(
            token_matrix.keys().any(|k| k.ends_with("light")),
            "canonical doc variant key present: {:?}",
            token_matrix.keys().collect::<Vec<_>>()
        );

        // 2. Editing the mounted child `.pc` file refreshes `mounted_artifacts_updated` atomically.
        let bg_pc_v2 = bg_pc.replace("size: 0.2", "size: 0.35");
        let outcome = store
            .write_pc_file(&sid, "bg.pc", &bg_pc_v2, "designer")
            .expect("edit bg.pc");
        assert!(outcome.hot_reloaded);
        assert!(
            outcome.mounted_artifacts_updated.contains_key("bg.pc::BgArtwork"),
            "child edit must emit mounted_artifacts_updated atomically"
        );

        // 3. Streaming a drilled-in child `.pc` edit leaves committed mount_index untouched.
        let committed_hash = {
            let g = store.read_session(&sid).unwrap();
            g.mount_index
                .artifacts
                .get("bg.pc::BgArtwork")
                .unwrap()
                .artifact_key
                .content_hash
                .clone()
        };
        let bg_stream = bg_pc_v2.replace("r: 0.35", "r: 0.5");
        let stream_res = store
            .stream_pc_chunk(&sid, "bg.pc", "replace", &bg_stream, "designer")
            .expect("stream bg.pc");
        assert_eq!(stream_res["applied"], json!(true));
        {
            let g = store.read_session(&sid).unwrap();
            let after_hash = &g
                .mount_index
                .artifacts
                .get("bg.pc::BgArtwork")
                .unwrap()
                .artifact_key
                .content_hash;
            assert_eq!(after_hash, &committed_hash);
        }
        let _ = store
            .stream_pc_chunk(&sid, "bg.pc", "abort", "", "designer")
            .expect("abort bg.pc stream");

        // 4. `pc_interface` surfaces cross-target mountable components separately from inline components,
        //    and `brief_session` exposes `registeredEngines` + `mountableComponents` for AI discovery!
        let iface = store
            .pc_interface(&sid, Some("stage.pc"))
            .expect("pc_interface stage.pc");
        assert!(
            iface.mountable_components.iter().any(|c| c.name == "BgArtwork"),
            "expected BgArtwork in mountable_components: {:?}",
            iface.mountable_components.iter().map(|c| &c.name).collect::<Vec<_>>()
        );
        {
            let mut s = store.write_session(&sid).unwrap();
            for ep in &mut s.pc_entries {
                ep.active = ep.path == "stage.pc";
            }
        }
        let (brief, _) = store
            .brief_session(&sid, None, None)
            .expect("brief_session");
        let engines = brief["registeredEngines"]
            .as_array()
            .expect("registeredEngines array");
        assert!(engines.iter().any(|e| e["targetId"] == "html" && e["supportsChildMounts"] == true));
        assert!(engines.iter().any(|e| e["targetId"] == "dotwork/brushwork" && e["mountable"] == true));
        let brief_mounts = brief["mountableComponents"]
            .as_array()
            .expect("mountableComponents array");
        assert!(brief_mounts.iter().any(|c| c["name"] == "BgArtwork"));
    }

    #[test]
    fn graph_refactor_updates_multiple_files_and_supports_atomic_per_actor_undo() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Graph Refactor Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let tok_pc = "public token accent = #38bdf8\n";
        let ui_pc = "target html\nimport \"./tokens.pc\" as t\npublic component Card {\n  render article {\n    style {\n      color: var(t.accent)\n    }\n    slot body\n  }\n}\n";
        let page_pc = "target html\nimport \"./ui.pc\" as ui\npublic component Page {\n  render main {\n    ui.Card {\n      insert body {\n        span {\n          text \"Hi\"\n        }\n      }\n    }\n  }\n}\n";

        store.write_pc_file(&sid, "tokens.pc", tok_pc, "designer").unwrap();
        store.write_pc_file(&sid, "ui.pc", ui_pc, "designer").unwrap();
        store.write_pc_file(&sid, "page.pc", page_pc, "designer").unwrap();

        // Rename Card -> PanelCard atomically across ui.pc and page.pc via SessionReconciler
        let actor = Actor::from_origin("human:craig");
        let res = store
            .apply_pc_graph_op(
                &sid,
                paperclip::GraphMutationOp::RenameComponent {
                    file: "ui.pc".into(),
                    old_name: "Card".into(),
                    new_name: "PanelCard".into(),
                },
                actor.clone(),
                None,
                ConflictPolicy::LastWriteWins,
            )
            .expect("apply graph refactor");
        assert_eq!(res["ok"], json!(true));
        let page_after = store.read_pc_file(&sid, "page.pc").unwrap().unwrap();
        assert!(page_after.contains("ui.PanelCard"), "page.pc updated:\n{page_after}");

        // Single per-actor Undo reverts BOTH ui.pc AND page.pc atomically!
        store.undo_actor(&sid, actor).expect("atomic multi-file undo");
        let page_undone = store.read_pc_file(&sid, "page.pc").unwrap().unwrap();
        let ui_undone = store.read_pc_file(&sid, "ui.pc").unwrap().unwrap();
        assert!(page_undone.contains("ui.Card"), "page.pc undone:\n{page_undone}");
        assert!(ui_undone.contains("component Card"), "ui.pc undone:\n{ui_undone}");
    }

    #[test]
    fn raw_pc_write_emits_refactor_suggestions_and_suppresses_external_self_echo() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Raw Diff Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let ui_v1 = "target html\npublic component Card {\n  render article {\n    text \"V1\"\n  }\n}\n";
        let ui_v2 = "target html\npublic component PanelCard {\n  render article {\n    text \"V1\"\n  }\n}\n";
        let page_pc = "target html\nimport \"./ui.pc\" as ui\npublic component Page {\n  render main {\n    ui.Card\n  }\n}\n";

        store.write_pc_file(&sid, "ui.pc", ui_v1, "designer").unwrap();
        store.write_pc_file(&sid, "page.pc", page_pc, "designer").unwrap();

        // Self-echo ingest returns Ok(None) (zero churn!)
        let echo = store.ingest_external_pc_change(&sid, "ui.pc", ui_v1).unwrap();
        assert!(echo.is_none(), "identical disk bytes must be suppressed as self-echo");

        // External raw rename emits non-empty refactor_suggestions without silently mutating page.pc!
        let ingested = store
            .ingest_external_pc_change(&sid, "ui.pc", ui_v2)
            .unwrap()
            .expect("changed disk bytes should ingest");
        assert!(
            !ingested.refactor_suggestions.is_empty(),
            "expected refactor suggestions for Card -> PanelCard"
        );
        // page.pc was NOT silently mutated mid-typing
        let page_still = store.read_pc_file(&sid, "page.pc").unwrap().unwrap();
        assert!(page_still.contains("ui.Card"));
    }

    #[test]
    fn pc_inspect_and_override_slot_with_fallback_remaps_and_resets_cleanly() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Inspect CoW Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let tok_pc = "target html\npublic token accent #4f46e5\n";
        let ui_pc = "target html\nimport \"./tokens.pc\" as t\npublic component Card {\n  prop label = \"Fallback\"\n  render div cardRoot {\n    style {\n      color: var(t.accent)\n    }\n    slot body {\n      span fallbackSpan {\n        style { color: var(t.accent) }\n        text label\n      }\n    }\n  }\n}\n";
        let page_pc = "target html\nimport \"./tokens.pc\" as theme\nimport \"./ui.pc\" as ui\npublic component Page {\n  render main host {\n    ui.Card hero(label: \"Live Title\") {\n      style { padding: 8px }\n    }\n  }\n}\n";

        store.write_pc_file(&sid, "tokens.pc", tok_pc, "designer").unwrap();
        store.write_pc_file(&sid, "ui.pc", ui_pc, "designer").unwrap();
        store.write_pc_file(&sid, "page.pc", page_pc, "designer").unwrap();

        let tree = store.pc_layer_tree(&sid, Some("page.pc")).expect("layer tree");
        let page_node = &tree.nodes[0];
        let hero_inst = &page_node.children[0];
        let body_slot = &hero_inst.children[0];
        let fb_span = &body_slot.children[0];
        let fb_text = &fb_span.children[0];

        // 1. Inspect instance: inherited root style is tagged InheritedComponentStyle; local style is BaseStyle
        let inst_insp = store
            .pc_inspect_node(&sid, Some("page.pc"), &hero_inst.virt_id, &[])
            .expect("inspect instance");
        assert!(matches!(
            inst_insp.styles["color"].origin,
            paperclip::PropertyOrigin::InheritedComponentStyle { ref component, .. } if component == "Card"
        ));
        assert!(matches!(
            inst_insp.styles["padding"].origin,
            paperclip::PropertyOrigin::BaseStyle { .. }
        ));

        // 2. Inspect fallback text: read-only, fallback preview, prop substituted to "Live Title"
        let fb_insp = store
            .pc_inspect_node(&sid, Some("page.pc"), &fb_text.virt_id, &[])
            .expect("inspect fallback text");
        assert!(fb_insp.is_read_only);
        assert!(fb_insp.is_fallback_preview);
        assert_eq!(fb_insp.text.as_ref().unwrap().value, json!("Live Title"));
        let sinfo = fb_insp.slot_info.as_ref().unwrap();
        assert!(sinfo.can_override_in_instance);

        // 3. Copy-on-Write materialize fallback into caller file + check id_remap follows the selected fallback text!
        let (_rev, _outcome, id_remap) = store
            .pc_override_slot_with_fallback(
                &sid,
                Some("page.pc"),
                &sinfo.owner_instance_source_id,
                &sinfo.slot_name,
                "designer",
            )
            .expect("override slot with fallback");
        let page_after = store.read_pc_file(&sid, "page.pc").unwrap().unwrap();
        assert!(page_after.contains("insert body"), "page.pc:\n{page_after}");
        assert!(page_after.contains("\"Live Title\""), "prop substituted:\n{page_after}");
        assert!(page_after.contains("var(theme.accent)"), "token alias rewritten:\n{page_after}");

        let new_text_virt = id_remap
            .get(&fb_text.virt_id)
            .expect("fallback text virt_id remapped to editable caller text");
        let edited_insp = store
            .pc_inspect_node(&sid, Some("page.pc"), new_text_virt, &[])
            .expect("inspect remapped text");
        assert!(!edited_insp.is_read_only);
        assert!(!edited_insp.is_fallback_preview);
        assert_eq!(edited_insp.text.as_ref().unwrap().value, json!("Live Title"));

        // 4. Reset slot (delete explicit insert): verify id_remap sends the removed child back to the InstanceSlot!
        let tree_filled = store.pc_layer_tree(&sid, Some("page.pc")).unwrap();
        let filled_slot = &tree_filled.nodes[0].children[0].children[0];
        let insert_id = filled_slot.source_id.clone().expect("explicit insert id");
        store
            .mutate_pc_file(
                &sid,
                "page.pc",
                &[paperclip::MutationOp::DeleteNode { node_id: insert_id }],
                "designer",
                Some("Reset body slot"),
            )
            .expect("reset slot");
        let tree_reset = store.pc_layer_tree(&sid, Some("page.pc")).unwrap();
        let reset_remap = compute_layer_tree_id_remap(&tree_filled, &tree_reset);
        assert_eq!(
            reset_remap.get(new_text_virt).map(String::as_str),
            Some(filled_slot.virt_id.as_str()),
            "resetting slot must remap deleted child back to owning InstanceSlot"
        );
    }

    #[test]
    fn pc_interface_scans_all_workspace_components_filtered_by_target_and_auto_imports() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Global Component Catalog Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let page_pc = "target html\npublic component Page {\n  render main host {\n    text \"Hi\"\n  }\n}\n";
        let kit_pc = "target html\npublic component Pill {\n  render span pillRoot {\n    text \"Pill\"\n  }\n}\n";
        let bw_pc = "target dotwork/brushwork\npublic component Spark {\n  render Entity sparkRoot\n}\n";

        store.write_pc_file(&sid, "page.pc", page_pc, "designer").unwrap();
        store.write_pc_file(&sid, "kit.pc", kit_pc, "designer").unwrap();
        store.write_pc_file(&sid, "spark.pc", bw_pc, "designer").unwrap();

        let iface = store.pc_interface(&sid, Some("page.pc")).expect("pc_interface");
        let names: Vec<&str> = iface.components.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"Page"), "local component present: {names:?}");
        assert!(names.contains(&"Pill"), "unimported compatible HTML component present: {names:?}");
        assert!(!names.contains(&"Spark"), "incompatible brushwork component filtered out: {names:?}");

        let pill = iface.components.iter().find(|c| c.name == "Pill").unwrap();
        assert_eq!(pill.import_alias, None);
        assert_eq!(pill.suggested_import_path.as_deref(), Some("./kit.pc"));
        assert_eq!(pill.suggested_import_alias.as_deref(), Some("kit"));

        let page_root_id = iface
            .components
            .iter()
            .find(|c| c.name == "Page")
            .and_then(|c| c.root_source_id.clone())
            .expect("Page root id");

        store
            .mutate_pc_file(
                &sid,
                "page.pc",
                &[
                    paperclip::MutationOp::EnsureImport {
                        path: pill.suggested_import_path.clone().unwrap(),
                        namespace: pill.suggested_import_alias.clone().unwrap(),
                    },
                    paperclip::MutationOp::InsertChildElement {
                        parent_id: page_root_id,
                        index: None,
                        element: Box::new(paperclip::ElementNode {
                            id: "drop-pill".to_string(),
                            namespace: pill.suggested_import_alias.clone(),
                            tag: "Pill".to_string(),
                            name: None,
                            extends: None,
                            args: Vec::new(),
                            styles: Vec::new(),
                            signals: Vec::new(),
                            overrides: Vec::new(),
                            children: Vec::new(),
                            doc: None,
                            span: paperclip::Span::default(),
                        }),
                    },
                ],
                "designer",
                Some("Insert Pill"),
            )
            .expect("atomic auto-import insert");

        let updated = store.read_pc_file(&sid, "page.pc").unwrap().unwrap();
        assert!(updated.contains("import \"./kit.pc\" as kit"), "{updated}");
        assert!(updated.contains("kit.Pill"), "{updated}");

        // After insertion, pc_interface reports `import_alias: Some("kit")` (no duplicate import!)
        let refreshed = store.pc_interface(&sid, Some("page.pc")).expect("refreshed interface");
        let refreshed_pill = refreshed.components.iter().find(|c| c.name == "Pill").unwrap();
        assert_eq!(refreshed_pill.import_alias.as_deref(), Some("kit"));
    }

    #[test]
    fn compile_pc_target_emits_react_swiftui_compose_and_tokens_from_live_session() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Compile Target Test".to_string()),
                engine: Some("html".to_string()),
                ..OpenSessionInput::default()
            })
            .expect("open html session");

        store
            .write_pc_file(
                &sid,
                "tokens.pc",
                "public token accent = #52ffd8\npublic token space04 = 16px\n",
                "test",
            )
            .unwrap();
        store
            .write_pc_file(
                &sid,
                "badge.pc",
                r#"
target html
import "./tokens.pc" as theme

public type Border = { width: length, color: color }

public component StatusBadge {
  prop label: string = "Live"
  prop border?: Border
  variant hasBorder trigger { border }
  render div root {
    style { padding: theme.space04; color: theme.accent }
    style variant hasBorder { borderWidth: border.width; borderColor: border.color }
    span textNode { text label }
  }
}
"#,
                "test",
            )
            .unwrap();

        let react = store
            .compile_pc_target(&sid, Some("badge.pc"), "react", None)
            .expect("compile react");
        assert_eq!(react["target"], json!("react"));
        assert_eq!(react["files"].as_array().unwrap().len(), 3);
        assert!(react["files"][0]["code"]
            .as_str()
            .unwrap()
            .contains("export type Border"));

        let swift = store
            .compile_pc_target(&sid, Some("badge.pc"), "swiftui", None)
            .expect("compile swiftui");
        assert_eq!(swift["target"], json!("swiftui"));
        assert_eq!(swift["files"][0]["filename"], json!("Badge.swift"));
        assert!(swift["files"][0]["code"]
            .as_str()
            .unwrap()
            .contains("public struct StatusBadge: View"));

        let ios_app = store
            .compile_pc_target(&sid, Some("badge.pc"), "swiftui-app", None)
            .expect("compile swiftui-app");
        assert_eq!(ios_app["target"], json!("swiftui-app"));
        let app_files = ios_app["files"].as_array().unwrap();
        assert_eq!(app_files.len(), 4);
        assert_eq!(app_files[0]["filename"], json!("Package.swift"));
        assert!(app_files[0]["code"]
            .as_str()
            .unwrap()
            .contains("swift-tools-version: 6.0"));
        assert_eq!(app_files[1]["filename"], json!("Sources/Badge/BadgeApp.swift"));
        assert!(app_files[1]["code"]
            .as_str()
            .unwrap()
            .contains("@main\nstruct BadgeApp: App"));
        assert_eq!(app_files[2]["filename"], json!("Sources/Badge/Views.swift"));
        assert!(app_files[2]["code"]
            .as_str()
            .unwrap()
            .contains("public struct StatusBadge: View"));
        assert_eq!(app_files[3]["filename"], json!("README.md"));

        let compose = store
            .compile_pc_target(&sid, Some("badge.pc"), "compose", Some("com.dotwork.live"))
            .expect("compile compose");
        assert_eq!(compose["target"], json!("compose"));
        assert_eq!(compose["files"][0]["filename"], json!("Badge.kt"));
        assert!(compose["files"][0]["code"]
            .as_str()
            .unwrap()
            .contains("package com.dotwork.live\n"));

        let toks = store
            .compile_pc_target(&sid, Some("tokens.pc"), "tokens:swift", None)
            .expect("compile tokens:swift");
        assert_eq!(toks["target"], json!("tokens:swift"));
        assert!(toks["files"][0]["code"]
            .as_str()
            .unwrap()
            .contains("accent"));
    }

    #[test]
    fn lottie_custom_engine_and_studio_spa_work_end_to_end() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .canonicalize()
            .expect("canonical repo root");
        let lottie_scene = repo_root.join("examples/paperclip/engines/lottie/scene.pc");
        let lottie_spa = repo_root.join("examples/paperclip/lottie-studio/app.pc");
        assert!(lottie_scene.is_file(), "missing {}", lottie_scene.display());
        assert!(lottie_spa.is_file(), "missing {}", lottie_spa.display());

        let store = test_session_store();

        // 1. Open standalone `target custom/lottie` scene
        let (sid, _rev, snap) = store
            .open_session(OpenSessionInput {
                source_path: Some(lottie_scene.clone()),
                session_id: Some("lottie-scene-e2e".to_string()),
                title: None,
                engine: None,
                render_module_id: None,
                dotwork_bytes: None,
                filename: None,
                dotproj_bytes: None,
            })
            .expect("open lottie scene session");

        // Verify custom engine auto-discovery & in-process oxc bundling (TS + JSON animations)
        let eng_list = store.list_engine_files(&sid).expect("list engines");
        let custom = eng_list["customEngines"].as_array().expect("customEngines array");
        assert!(
            custom.iter().any(|e| e["targetId"] == "custom/lottie" && e["entryPath"] == "lottie/engine.ts"),
            "custom/lottie must be auto-discovered: {custom:?}"
        );

        let bundled = store
            .bundle_engine_file(&sid, "lottie/engine.ts")
            .expect("bundle lottie/engine.ts");
        assert!(
            bundled.ok,
            "oxc bundle of engines/lottie/engine.ts failed: {:?}",
            bundled.diagnostics
        );
        assert!(bundled.js.contains("defineWebEngine"));

        // Verify pipeline registration for AI Designer vibe-coding
        let pipelines = store
            .describe_session_pipelines(&sid)
            .expect("describe pipelines");
        let pipe_list = pipelines["pipelines"].as_array().expect("pipelines array");
        assert!(
            pipe_list.iter().any(|p| p["targetId"] == "custom/lottie"),
            "custom/lottie pipeline must be exposed to AI Designer"
        );

        // Verify scene.pc compiles cleanly against custom/lottie TargetSchema
        let scene_pc_path = snap["activePcPath"]
            .as_str()
            .unwrap_or("scene.pc");
        let compiled_scene = store
            .compile_pc_engine(&sid, scene_pc_path)
            .expect("compile lottie scene.pc");
        assert_eq!(compiled_scene["targetId"], json!("custom/lottie"));
        let scene_errors: Vec<_> = compiled_scene["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| d["severity"] == "error")
            .collect();
        assert!(scene_errors.is_empty(), "lottie scene.pc errors: {scene_errors:?}");

        // Also verify vibe-badge.pc compiles cleanly using distinct semantic Lottie tags (Ring, Star, Bolt, Text)
        let vibe_badge_path = repo_root.join("examples/paperclip/engines/lottie/vibe-badge.pc");
        let (badge_sid, _badge_rev, badge_snap) = store
            .open_session(OpenSessionInput {
                source_path: Some(vibe_badge_path),
                session_id: Some("lottie-badge-e2e".to_string()),
                title: None,
                engine: None,
                render_module_id: None,
                dotwork_bytes: None,
                filename: None,
                dotproj_bytes: None,
            })
            .expect("open lottie vibe-badge.pc session");
        let badge_pc_path = badge_snap["activePcPath"]
            .as_str()
            .unwrap_or("vibe-badge.pc");
        let compiled_badge = store
            .compile_pc_engine(&badge_sid, badge_pc_path)
            .expect("compile lottie vibe-badge.pc");
        assert_eq!(compiled_badge["targetId"], json!("custom/lottie"));
        let badge_errors: Vec<_> = compiled_badge["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| d["severity"] == "error")
            .collect();
        assert!(badge_errors.is_empty(), "lottie vibe-badge.pc errors: {badge_errors:?}");

        // Verify multi-file HMR reactor resolves folder entry when editing a bundled animation JSON
        let rocket_json = store
            .read_engine_file(&sid, "lottie/animations/rocket-launch.json")
            .expect("read rocket-launch.json")
            .expect("rocket-launch.json exists");
        let write_res = store
            .write_engine_file(&sid, "lottie/animations/rocket-launch.json", &rocket_json)
            .expect("write rocket-launch.json");
        assert_eq!(write_res["bundleOk"], json!(true));

        // 2. Open full HTML Designer SPA mounting `custom/lottie` + `./code/lottie-studio.ts`
        let (spa_sid, _spa_rev, spa_snap) = store
            .open_session(OpenSessionInput {
                source_path: Some(lottie_spa.clone()),
                session_id: Some("lottie-spa-e2e".to_string()),
                title: None,
                engine: None,
                render_module_id: None,
                dotwork_bytes: None,
                filename: None,
                dotproj_bytes: None,
            })
            .expect("open lottie-studio SPA session");

        let spa_pc_path = spa_snap["activePcPath"]
            .as_str()
            .unwrap_or("app.pc");
        let spa_compiled = store
            .compile_pc_engine(&spa_sid, spa_pc_path)
            .expect("compile lottie-studio app.pc");
        assert_eq!(spa_compiled["targetId"], json!("html"));
        let spa_errors: Vec<_> = spa_compiled["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| d["severity"] == "error")
            .collect();
        assert!(spa_errors.is_empty(), "lottie-studio app.pc errors: {spa_errors:?}");
        let mounted = spa_compiled["mountedArtifacts"]
            .as_object()
            .expect("mountedArtifacts map");
        assert!(
            mounted.values().any(|v| v["targetId"] == "custom/lottie"),
            "lottie-studio/app.pc must mount custom/lottie child artifact: {mounted:?}"
        );

        let spa_code = store
            .bundle_code_file(&spa_sid, "lottie-studio.ts", crate::code_bundler::BundleTarget::WebEsm)
            .expect("bundle lottie-studio.ts");
        assert!(
            spa_code.ok,
            "oxc bundle of lottie-studio.ts failed: {:?}",
            spa_code.diagnostics
        );

        // Verify warm Surface::Web HTML generation for the SPA includes custom/lottie engine entry
        let surface_html = store
            .render_session_surface_html(
                &spa_sid,
                spa_pc_path,
                &crate::surface_html::SurfaceRenderOptions::default(),
            )
            .expect("render lottie-studio Surface::Web HTML");
        assert!(surface_html.contains("custom/lottie"));
        assert!(surface_html.contains("lottie/engine.ts"));
    }

    #[test]
    fn anti_fragile_security_and_path_traversal_guards() {
        let store = test_session_store();
        let allowed_dir = std::env::temp_dir().join(format!("dw-allowed-root-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&allowed_dir);
        store.set_allowed_roots(vec![allowed_dir.clone()]);

        // Non-existent path containing `..` traversal MUST be rejected!
        let traversal = allowed_dir.join("..").join("..").join("outside-secret-nonexistent.pc");
        assert!(
            store.check_path_allowed(&traversal).is_err(),
            "check_path_allowed must reject non-existent .. traversal: {}",
            traversal.display()
        );

        // Trailing-dot FQDN must still be detected as a surface subdomain host
        assert!(crate::session_routes::is_surface_subdomain_host("dw-surface-abc.localhost.:8651"));
        // IPv6 loopback origin must be accepted
        assert!(crate::session_routes::is_loopback_origin("http://[::1]:8651"));

        let _ = std::fs::remove_dir_all(&allowed_dir);
    }

    #[test]
    fn mixed_media_routing_and_lean_brief_exposes_installed_engine_schemas() {
        use super::super::designer::{
            build_lean_chat_brief, classify_studio_chat_route, StudioChatRoute,
        };

        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Mixed Media Brief & Routing Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        // Install REAL Lottie engine schema (`options` enum values) + a mountable component + HTML app
        let lottie_schema = include_str!("../../../../../examples/paperclip/engines/lottie/schema.json");
        store
            .write_engine_file(&sid, "lottie/schema.json", lottie_schema)
            .expect("install lottie schema");
        // Write HTML entry first so the active document is `app.pc` (`target html`),
        // then add a sibling mountable `custom/lottie` file `fx.pc`.
        store
            .write_pc_file(
                &sid,
                "app.pc",
                "target html\npublic component HeroCard {\n  render div card {\n    span icon {\n      text \"★\"\n    }\n  }\n}\n",
                "designer",
            )
            .expect("seed app.pc");
        store
            .write_pc_file(
                &sid,
                "fx.pc",
                "target custom/lottie\npublic component PulseOrb {\n  render Lottie stage(src: \"pulse-orb\", playing: true)\n}\n",
                "designer",
            )
            .expect("seed mountable fx.pc");

        // 1. Verify brief_session includes custom/lottie WITH mountable=true, typed elements & enum options!
        let (brief, _) = store.brief_session(&sid, None, None).expect("brief_session");
        let reg_engines = brief["registeredEngines"].as_array().expect("registeredEngines");
        let lottie_entry = reg_engines
            .iter()
            .find(|e| e["targetId"] == "custom/lottie")
            .expect("custom/lottie must appear in brief registeredEngines");
        assert_eq!(
            lottie_entry["mountable"],
            json!(true),
            "custom/lottie schema.json declares mountable=true and capabilities_list must expose it"
        );
        let elements = lottie_entry["elements"].as_array().expect("lottie elements");
        let lottie_root_sig = elements
            .iter()
            .filter_map(Value::as_str)
            .find(|s| s.starts_with("Lottie("))
            .expect("Lottie(...) signature must be exposed");
        assert!(
            lottie_root_sig.contains("pulse-orb"),
            "ArgSpec alias=\"options\" must populate Lottie src enum options: {lottie_root_sig}"
        );

        // 2. Verify build_lean_chat_brief preserves BOTH registeredEngines & mountableComponents
        //    even on an HTML session with a neutral prompt ("Animate this icon")!
        let lean = build_lean_chat_brief(&brief, "Animate this icon", false);
        assert!(
            lean.get("mountableComponents")
                .and_then(Value::as_array)
                .is_some_and(|arr| arr.iter().any(|m| m["name"] == "PulseOrb")),
            "lean brief must keep mountableComponents on HTML session: {lean}"
        );
        assert!(
            lean.get("registeredEngines")
                .and_then(Value::as_array)
                .is_some_and(|arr| arr.iter().any(|e| e["targetId"] == "custom/lottie")),
            "lean brief must keep custom/lottie in registeredEngines on HTML session: {lean}"
        );

        // 3. Verify Studio Chat router:
        //    - Pure UI icon animation -> FastEdit (~350ms TTFT)
        //    - Mixed-media icon transform (3D / Lottie / Liquid Glass) -> FullAgent (smart tier)
        //    - Multi-card mixed-media build -> Shotgun
        assert_eq!(
            classify_studio_chat_route("Animate this icon with a gentle bounce", "html", false, false, true),
            StudioChatRoute::FastEdit
        );
        assert_eq!(
            classify_studio_chat_route("Make this icon a Lottie animation", "html", false, false, true),
            StudioChatRoute::FullAgent
        );
        assert_eq!(
            classify_studio_chat_route("Turn this icon into 3D liquid glass", "html", false, false, true),
            StudioChatRoute::FullAgent
        );
        assert_eq!(
            classify_studio_chat_route(
                "Build a 3-card showcase dashboard with a marker callout",
                "html",
                false,
                false,
                false
            ),
            StudioChatRoute::Shotgun
        );
    }

    #[tokio::test]
    async fn engine_catalog_and_provision_engine_enforce_policy_and_install_3d_atomically() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Catalog Provision Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");
        store
            .write_pc_file(
                &sid,
                "app.pc",
                "target html\npublic component App {\n  render div root {\n    text \"Hello\"\n  }\n}\n",
                "designer",
            )
            .expect("seed app.pc");

        // 1. brief_session exposes engineCatalog including Brushwork craft card + off-the-shelf custom/scene-3d!
        let (brief, _) = store.brief_session(&sid, None, None).expect("brief");
        let catalog = brief["engineCatalog"].as_array().expect("engineCatalog array");
        let brushwork = catalog
            .iter()
            .find(|e| e["targetId"] == "dotwork/brushwork")
            .expect("brushwork in catalog");
        assert!(
            brushwork["clarifiers"]
                .as_array()
                .is_some_and(|a| !a.is_empty()),
            "brushwork craft card must expose clarifiers"
        );
        let scene3d_before = catalog
            .iter()
            .find(|e| e["targetId"] == "custom/scene-3d")
            .expect("custom/scene-3d in catalog");
        assert_eq!(scene3d_before["installed"], json!(false));

        // 2. Commenter policy is strictly denied dotwork_provision_engine & dotwork_craft_medium!
        let commenter_ctx = crate::room::CallContext::mcp_agent(
            "reviewer",
            "Reviewer",
            "conn-reviewer",
            crate::room::ToolPolicy::Commenter,
        );
        let denied = crate::mcp::dispatch_session_tool(
            &store,
            &commenter_ctx,
            "dotwork_provision_engine",
            json!({ "sessionId": sid, "catalogId": "custom/scene-3d" }),
        )
        .await;
        assert!(denied.is_err(), "Commenter must be denied dotwork_provision_engine");
        let denied_craft = crate::mcp::dispatch_session_tool(
            &store,
            &commenter_ctx,
            "dotwork_craft_medium",
            json!({ "sessionId": sid, "targetId": "dotwork/brushwork" }),
        )
        .await;
        assert!(denied_craft.is_err(), "Commenter must be denied dotwork_craft_medium");

        // 3. Editor policy installs custom/scene-3d atomically in 1 transaction with bundleOk=true!
        let editor_ctx = crate::room::CallContext::mcp_agent(
            "designer",
            "Designer",
            "conn-designer",
            crate::room::ToolPolicy::Editor,
        );
        let installed = crate::mcp::dispatch_session_tool(
            &store,
            &editor_ctx,
            "dotwork_provision_engine",
            json!({ "sessionId": sid, "catalogId": "custom/scene-3d" }),
        )
        .await
        .expect("provision custom/scene-3d");
        let payload = installed.first_json();
        assert_eq!(payload["ok"], json!(true));
        assert_eq!(payload["targetId"], json!("custom/scene-3d"));
        assert_eq!(payload["bundleOk"], json!(true));

        // 4. Subsequent brief_session flips custom/scene-3d to installed: true!
        let (brief_after, _) = store.brief_session(&sid, None, None).expect("brief after");
        let scene3d_after = brief_after["engineCatalog"]
            .as_array()
            .expect("catalog after")
            .iter()
            .find(|e| e["targetId"] == "custom/scene-3d")
            .expect("custom/scene-3d after");
        assert_eq!(scene3d_after["installed"], json!(true));
        assert_eq!(scene3d_after["source"], json!("installed"));

        // 5. Broken custom TypeScript is rejected by oxc BEFORE touching workspace!
        let bad_ts = crate::mcp::dispatch_session_tool(
            &store,
            &editor_ctx,
            "dotwork_provision_engine",
            json!({
                "sessionId": sid,
                "name": "broken-fx",
                "schemaJson": r#"{"id":"custom/broken-fx","label":"Broken","elements":[{"tag":"Stage"}]}"#,
                "engineTs": "export default {{{ not valid ts"
            }),
        )
        .await;
        assert!(bad_ts.is_err(), "invalid custom engineTs must be rejected");
    }

    #[test]
    fn snapshot_json_is_lean_and_compile_cache_tracks_rev() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Lean Snapshot Perf Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        // Write a sizable `.pc` file twice so reconciler records a full-file `PcReplace` tx.
        let big_comment = "x".repeat(40_000);
        let pc_v1 = format!(
            "target html\n// {big_comment}\npublic component Card {{\n  render div root {{\n    text \"v1\"\n  }}\n}}\n"
        );
        let pc_v2 = format!(
            "target html\n// {big_comment}\npublic component Card {{\n  render div root {{\n    text \"v2\"\n  }}\n}}\n"
        );
        store
            .write_pc_file(&sid, "card.pc", &pc_v1, "designer")
            .expect("write v1");
        store
            .write_pc_file(&sid, "card.pc", &pc_v2, "designer")
            .expect("write v2");

        // Publish a heavy StudioFocus with hundreds of rects + layers into presence.
        let mut rects = std::collections::BTreeMap::new();
        for i in 0..200 {
            rects.insert(
                format!("node-{i}"),
                json!({ "x": i, "y": i, "width": 100, "height": 40 }),
            );
        }
        let mut focus = crate::observe::StudioFocus::default();
        focus.active_pc_path = Some("card.pc".to_string());
        focus.selected_layer_name = Some("Card".to_string());
        focus.rects = rects;
        focus.layers = vec![json!({ "id": "l1", "name": "Card" })];
        store
            .update_presence(
                &sid,
                crate::observe::ParticipantPresence {
                    id: "human:designer".to_string(),
                    connection_id: Some("tab-1".to_string()),
                    kind: crate::observe::ParticipantKind::Human,
                    name: "Designer".to_string(),
                    focus: Some(focus),
                    activity: None,
                    updated_at_ms: crate::observe::now_epoch_ms(),
                    ttl_ms: None,
                },
                None,
            )
            .expect("update presence");

        let (_, snap) = store.snapshot(&sid).expect("snapshot");
        let snap_str = serde_json::to_string(&snap).expect("serialize snap");
        // Snapshot must NOT embed 40 KB PcReplace file bodies or 200 focus rects!
        assert!(
            snap_str.len() < 12_000,
            "snapshot_json should stay lean (<12 KB), got {} bytes",
            snap_str.len()
        );
        assert_eq!(snap["focus"]["selectedLayerName"], json!("Card"));
        assert!(snap["focus"].get("rects").is_none());
        assert_eq!(snap["awareness"][0]["focus"]["selectedLayerName"], json!("Card"));
        assert!(snap["awareness"][0]["focus"].get("rects").is_none());
        assert_eq!(snap["customEngines"], json!([]));
        for tx in snap["reconciler"]["recentTx"].as_array().into_iter().flatten() {
            assert!(tx.get("forwardOps").is_none(), "recentTx must omit forwardOps");
            assert!(tx.get("inverseOps").is_none(), "recentTx must omit inverseOps");
        }

        // Verify compile_pc_engine caches by (entry, rev) and invalidates cleanly on edit.
        let c1 = store.compile_pc_engine(&sid, "card.pc").expect("compile v2 #1");
        let c2 = store.compile_pc_engine(&sid, "card.pc").expect("compile v2 #2 (cached)");
        assert_eq!(c1, c2);

        let pc_v3 = "target html\npublic component Card {\n  render div root {\n    text \"v3\"\n  }\n}\n";
        store
            .write_pc_file(&sid, "card.pc", pc_v3, "designer")
            .expect("write v3");
        let c3 = store.compile_pc_engine(&sid, "card.pc").expect("compile v3");
        assert!(serde_json::to_string(&c3).unwrap().contains("v3"));
    }

    #[test]
    fn wave1_text_stays_resident_seed_batch_is_single_snapshot_and_preview_is_lean() {
        let mut ws = crate::workspace_store::WorkspaceDocumentStore::new(
            crate::workspace_store::ProjectMetaState::default(),
        );
        // 80 KB text source (exceeds BLOB_DISK_SPILL_THRESHOLD = 64 KB) must remain resident in RAM!
        let big_pc = format!(
            "target html\n// {}\npublic component Big {{\n  render div root {{ text \"ok\" }}\n}}\n",
            "x".repeat(80 * 1024)
        );
        ws.seed_batch(|b| {
            for i in 0..15 {
                let _ = b.seed_text(
                    &format!("pc/page_{i}.pc"),
                    "target html\npublic component P { render div r { text \"p\" } }\n",
                    Some(crate::workspace_store::RetentionPolicy::Versioned),
                );
            }
            let _ = b.seed_text(
                "pc/big.pc",
                &big_pc,
                Some(crate::workspace_store::RetentionPolicy::Versioned),
            );
        });
        assert_eq!(
            ws.history().spilled_blob_count(),
            0,
            "active >=64KB text docs must stay resident in RAM, not spill to disk CAS"
        );
        assert_eq!(
            ws.history().tree_count(),
            1,
            "seed_batch must create exactly 1 root TreeSnapshot, not N orphan snapshots"
        );

        // Large binary blob (>= 64 KB) still spills cleanly to disk CAS.
        let big_bin = vec![0xABu8; 80 * 1024];
        ws.seed_blob(
            "assets/photo.bin",
            &big_bin,
            Some("application/octet-stream"),
            Some(crate::workspace_store::RetentionPolicy::Versioned),
        )
        .expect("seed binary blob");
        assert_eq!(
            ws.history().spilled_blob_count(),
            1,
            "large binary blobs should still spill to disk CAS"
        );

        // Verify compile_pc_engine seeds html_cache directly (via EngineTypedPayload) and emits lean preview JSON.
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Wave 1 Preview".to_string()),
                engine: Some("html".to_string()),
                ..OpenSessionInput::default()
            })
            .expect("open session");
        store
            .write_pc_file(
                &sid,
                "nested.pc",
                r#"
target html
component Wrap {
  render div box { slot children {} }
}
public component Page {
  render div root {
    Wrap { span hi { text "hello" } }
  }
}
"#,
                "designer",
            )
            .expect("write nested.pc");
        let compiled = store
            .compile_pc_engine(&sid, "nested.pc")
            .expect("compile nested.pc");
        let payload_str = serde_json::to_string(&compiled["payload"]).unwrap();
        assert!(
            !payload_str.contains("reactInstance"),
            "live preview payload must not emit reactInstance"
        );
        assert!(
            compiled["payload"].get("css").is_none(),
            "live preview payload must omit redundant formatted css string"
        );
        let has_cached_html = store.try_read_session(&sid)
            .unwrap()
            .html_cache
            .contains_key("nested.pc");
        assert!(has_cached_html, "compile_pc_engine must seed html_cache via typed_payload");
    }

    #[test]
    fn wave2_owned_view_decoupled_locks_unified_rev_and_slim_ws_events() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Wave 2".to_string()),
                engine: Some("html".to_string()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let mut rx = store.subscribe();
        let pc_v1 = "target html\npublic component Hero {\n  render div root { text \"v1\" }\n}\n";
        let pc_v2 = "target html\npublic component Hero {\n  render div root { text \"v2\" }\n}\n";

        // 1. Unified tx_commit keeps s.rev == workspace.rev() across channel batch + undo + write_pc_file.
        store.write_pc_file(&sid, "hero.pc", pc_v1, "designer").unwrap();
        let hello = crate::channel::HelloRequest {
            protocol_version: crate::channel::CHANNEL_PROTOCOL_VERSION,
            workspace_id: sid.clone(),
            resume_token: None,
            profile: crate::channel::HelloProfile::default(),
            topics: vec![
                crate::channel::FeedTopic::Docs,
                crate::channel::FeedTopic::Threads,
                crate::channel::FeedTopic::Presence,
            ],
            cursors: std::collections::BTreeMap::new(),
            stateless: false,
        };
        let principal = crate::channel::Principal::local_owner("p:wave2-owner");
        let welcome = store
            .join_channel(&sid, principal, &hello)
            .expect("join channel");
        let ch_sid = welcome.session_id.clone();

        let batch = store
            .reconcile_channel_batch(
                &sid,
                &ch_sid,
                "Update hero",
                None,
                vec![crate::reconciler::StateOp::PcReplace {
                    path: "hero.pc".into(),
                    content: pc_v2.into(),
                }],
                Some("grp-1".into()),
                None,
            )
            .expect("channel batch");
        assert!(matches!(batch, crate::sessions::ChannelBatchOutcome::Committed { .. }));
        {
            let guard = store.read_session(&sid).unwrap();
            let s = &*guard;
            assert_eq!(s.rev, s.workspace.rev(), "s.rev must equal workspace.rev() after channel batch");
        }

        // 2. OwnedTreeView detaches cleanly with zero lock retention and reads coherent .pc content.
        let owned = {
            store.read_session(&sid).unwrap().workspace.live_owned_view()
        };
        // Session read lock is dropped; OwnedTreeView still loads PcGraph cleanly.
        let graph = paperclip::PcGraph::load("hero.pc", &owned).expect("load from OwnedTreeView");
        assert!(graph.documents.contains_key("hero.pc"));
        assert_eq!(owned.read_text("pc/hero.pc").as_deref(), Some(pc_v2));

        // 3. Decoupled durable_log & roster locks allow emit + publish_volatile_presence while
        //    another caller holds `sessions.read()` (would deadlock if either took sessions.write()).
        {
            let _read_guard = store.read_session(&sid).unwrap();
            let frame = crate::channel::VolatilePresenceFrame {
                active_document: Some("hero.pc".into()),
                ..Default::default()
            };
            store
                .publish_volatile_presence(&sid, &ch_sid, frame)
                .expect("publish_volatile_presence must not require sessions.write()");
            store.emit(&sid, "wave2_probe", 1, json!({ "ok": true }));
        }

        // 4. Verify tx_committed emits slim summary (no forwardOps/inverseOps).
        let mut saw_tx_committed = false;
        while let Ok(ev) = rx.try_recv() {
            if ev.event_type == "tx_committed" {
                saw_tx_committed = true;
                let tx_obj = ev.payload.get("tx").expect("tx payload");
                assert!(tx_obj.get("forwardOps").is_none(), "tx_committed must emit summary without forwardOps");
                assert!(tx_obj.get("inverseOps").is_none(), "tx_committed must emit summary without inverseOps");
            }
        }
        assert!(saw_tx_committed, "expected tx_committed event");

        // 5. Verify presence_changed emits lean_snapshot (strips DOM rects).
        let mut rects = std::collections::BTreeMap::new();
        rects.insert(
            "root".to_string(),
            json!({ "x": 0.0, "y": 0.0, "width": 100.0, "height": 40.0 }),
        );
        let focus = crate::observe::StudioFocus {
            active_pc_path: Some("hero.pc".into()),
            rects,
            ..Default::default()
        };
        store
            .update_presence(
                &sid,
                crate::observe::ParticipantPresence {
                    id: "human:w2".into(),
                    connection_id: None,
                    kind: crate::observe::ParticipantKind::Human,
                    name: "W2".into(),
                    focus: Some(focus),
                    activity: None,
                    updated_at_ms: 1,
                    ttl_ms: Some(60_000),
                },
                None,
            )
            .expect("update_presence");
        let mut saw_presence = false;
        while let Ok(ev) = rx.try_recv() {
            if ev.event_type == "presence_changed" {
                saw_presence = true;
                let s = serde_json::to_string(&ev.payload).unwrap();
                assert!(
                    !s.contains("\"rects\""),
                    "presence_changed broadcast must emit lean_snapshot without rects: {s}"
                );
            }
        }
        assert!(saw_presence, "expected presence_changed event");
    }

    #[test]
    fn wave3_read_lock_compile_hit_inspect_cached_diagnostics_and_arc_graph_sharing() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Wave 3".to_string()),
                engine: Some("html".to_string()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let tokens_pc = "target html\npublic token accent #2563eb\n";
        let page_pc = "target html\nimport \"./tokens.pc\" as t\npublic component Page {\n  render div root {\n    style { color: var(t.accent) }\n    span title { text \"Hello\" }\n  }\n}\n";
        store.write_pc_file(&sid, "tokens.pc", tokens_pc, "designer").unwrap();
        store.write_pc_file(&sid, "page.pc", page_pc, "designer").unwrap();

        // Warm compile cache and diagnostics cache
        let c1 = store.compile_pc_engine_arc(&sid, "page.pc").expect("compile");
        let tree = store.pc_layer_tree(&sid, Some("page.pc")).expect("layer tree");
        let title_virt = tree.nodes[0].children[0].virt_id.clone();

        // While holding `sessions.read()` on this thread, cache-hit compile, pc_layer_tree,
        // pc_inspect_node, pc_interface, and pc_outline must ALL succeed without deadlocking
        // (proving none of them acquire `sessions.write()`).
        {
            let _read_guard = store.read_session(&sid).unwrap();
            let c2 = store
                .compile_pc_engine_arc(&sid, "page.pc")
                .expect("cache-hit compile under read lock");
            assert!(std::sync::Arc::ptr_eq(&c1, &c2), "compile_cache hit must return shared Arc");

            let insp = store
                .pc_inspect_node(&sid, Some("page.pc"), &title_virt, &[])
                .expect("pc_inspect_node under read lock");
            assert_eq!(insp.virt_id, title_virt);

            let _tree2 = store
                .pc_layer_tree(&sid, Some("page.pc"))
                .expect("pc_layer_tree under read lock");
            let _iface = store
                .pc_interface(&sid, Some("page.pc"))
                .expect("pc_interface under read lock");
            let _outline = store
                .pc_outline(&sid, Some("page.pc"), &paperclip::OutlineOptions::default())
                .expect("pc_outline under read lock");
        }

        // Verify diagnostics_cache was populated at current rev
        {
            let guard = store.read_session(&sid).unwrap();
            let s = &*guard;
            let diags = s.diagnostics_cache.lock();
            assert!(
                diags.get("page.pc").is_some_and(|(r, _)| *r == s.rev),
                "diagnostics_cache must hold entry for current rev"
            );
        }

        // Verify Arc<Document> sharing across PcGraph::with_entry + token index invalidation on doc_mut
        let mut cache = paperclip::ParsedDocCache::new();
        let loader = paperclip::MemoryFileLoader::default()
            .with_file("tokens.pc", tokens_pc)
            .with_file("page.pc", page_pc);
        let g1 = paperclip::PcGraph::load_cached("page.pc", &loader, &mut cache).unwrap();
        let g2 = paperclip::PcGraph::load_cached("page.pc", &loader, &mut cache).unwrap();
        assert!(
            std::sync::Arc::ptr_eq(&g1.documents["tokens.pc"], &g2.documents["tokens.pc"]),
            "ParsedDocCache hits must share Arc<Document> without deep-cloning ASTs"
        );
        let g3 = g1.with_entry("tokens.pc");
        assert!(std::sync::Arc::ptr_eq(
            &g1.documents["tokens.pc"],
            &g3.documents["tokens.pc"]
        ));
    }

    #[test]
    fn immutable_source_rejects_overwrite_and_unrecorded_tx_converges_main() {
        use crate::history_engine::{BeatKind, GraphHistoryStore};
        use crate::workspace_store::{
            DocOp, ProjectMetaState, RetentionPolicy, WorkspaceReader, WorkspaceTransaction,
        };

        let mut store = GraphHistoryStore::new(ProjectMetaState::default());

        // 1. Seed an ImmutableSource blob and text doc.
        let mut seed = WorkspaceTransaction::new("user", "user", "Seed immutable sources");
        seed.ops.push(DocOp::PutBlob {
            path: "sources/ref.bin".to_string(),
            bytes: vec![1, 2, 3, 4],
            media_type: Some("application/octet-stream".to_string()),
            retention: Some(RetentionPolicy::ImmutableSource),
        });
        seed.ops.push(DocOp::PutText {
            path: "sources/notes.txt".to_string(),
            content: "original immutable note".to_string(),
            media_type: Some("text/plain".to_string()),
            retention: Some(RetentionPolicy::ImmutableSource),
        });
        store
            .commit_tx(seed, BeatKind::Edit, true, None)
            .expect("seed immutable sources");

        // 2. Identical PutBlob / PutText must be idempotent.
        let mut idem = WorkspaceTransaction::new("user", "user", "Idempotent rewrite");
        idem.ops.push(DocOp::PutBlob {
            path: "sources/ref.bin".to_string(),
            bytes: vec![1, 2, 3, 4],
            media_type: Some("application/octet-stream".to_string()),
            retention: Some(RetentionPolicy::ImmutableSource),
        });
        idem.ops.push(DocOp::PutText {
            path: "sources/notes.txt".to_string(),
            content: "original immutable note".to_string(),
            media_type: Some("text/plain".to_string()),
            retention: Some(RetentionPolicy::ImmutableSource),
        });
        store
            .commit_tx(idem, BeatKind::Edit, true, None)
            .expect("identical overwrite must succeed idempotently");

        // 3. Different content on ImmutableSource must fail closed.
        let mut tamper_blob = WorkspaceTransaction::new("user", "user", "Tamper blob");
        tamper_blob.ops.push(DocOp::PutBlob {
            path: "sources/ref.bin".to_string(),
            bytes: vec![9, 9, 9],
            media_type: None,
            retention: None,
        });
        assert!(
            store.commit_tx(tamper_blob, BeatKind::Edit, true, None).is_err(),
            "ImmutableSource blob must reject overwrite with different bytes"
        );

        let mut tamper_text = WorkspaceTransaction::new("user", "user", "Tamper text");
        tamper_text.ops.push(DocOp::PutText {
            path: "sources/notes.txt".to_string(),
            content: "mutated!".to_string(),
            media_type: None,
            retention: None,
        });
        assert!(
            store.commit_tx(tamper_text, BeatKind::Edit, true, None).is_err(),
            "ImmutableSource text must reject overwrite with different content"
        );
        assert_eq!(
            store.live_view().read_text("sources/notes.txt").as_deref(),
            Some("original immutable note")
        );

        // 4. Unrecorded transaction (`record_history = false`) MUST still converge `refs["main"]`
        //    with `live_docs` so `project_ref("main")` never drifts behind `live_view()`.
        let mut unrecorded = WorkspaceTransaction::new("sys", "system", "System sync");
        unrecorded.record_history = false;
        unrecorded.ops.push(DocOp::PutText {
            path: "pc/theme.pc".to_string(),
            content: "target html\ntoken accent #ff5500\n".to_string(),
            media_type: None,
            retention: Some(RetentionPolicy::Versioned),
        });
        store
            .commit_tx(unrecorded, BeatKind::Edit, true, None)
            .expect("unrecorded commit");

        let main_view = store.project_ref("main").expect("project main ref");
        assert_eq!(
            main_view.read_text("pc/theme.pc").as_deref(),
            Some("target html\ntoken accent #ff5500\n"),
            "project_ref(\"main\") must stay strictly converged with live_view even when record_history=false"
        );
        assert_eq!(
            store.live_view().tree_snapshot().docs,
            main_view.tree_snapshot().docs,
            "live tree docs and main ref tree docs must match"
        );
    }

    #[test]
    fn graph_history_auto_compacts_above_threshold_preserving_live_and_refs() {
        use crate::history_engine::{BeatKind, GraphHistoryStore};
        use crate::workspace_store::{
            DocOp, ProjectMetaState, RetentionPolicy, WorkspaceReader, WorkspaceTransaction,
        };

        let mut store = GraphHistoryStore::new(ProjectMetaState::default());
        for i in 0..650usize {
            let mut tx = WorkspaceTransaction::new("user", "user", format!("Edit {i}"));
            tx.ops.push(DocOp::PutText {
                path: "pc/page.pc".to_string(),
                content: format!(
                    "target html\npublic component Page {{\n  render div {{ text \"v{i}\" }}\n}}\n"
                ),
                media_type: None,
                retention: Some(RetentionPolicy::Versioned),
            });
            store
                .commit_tx(tx, BeatKind::Edit, true, None)
                .expect("commit beat");
        }

        assert!(
            store.beats().len() <= 500,
            "automatic compaction must bound beats below trigger (got {})",
            store.beats().len()
        );
        let live_text = store
            .live_view()
            .read_text("pc/page.pc")
            .expect("live pc/page.pc");
        assert!(live_text.contains("v649"), "live content must stay intact");
        let main_view = store.project_ref("main").expect("project main");
        assert_eq!(
            main_view.read_text("pc/page.pc").as_deref(),
            Some(live_text.as_str()),
            "main ref must remain intact after auto-compaction"
        );
    }

    #[test]
    fn ingest_attachments_records_history_and_flushes_theme_pc_to_disk() {
        use crate::workspace_store::WorkspaceReader;

        let tmp = tempfile::tempdir().expect("tempdir");
        let proj_dir = tmp.path().join("source-sync.dotproj");
        let mut archive = crate::dotproj::DotprojArchive::new("source-sync", "SourceSync");
        archive.manifest.engine = Some("html".to_string());
        archive.pc_files.insert(
            "app.pc".to_string(),
            "target html\npublic component App { render div { text \"Hi\" } }\n".to_string(),
        );
        archive.write_dir(&proj_dir).expect("seed .dotproj dir");

        let store = test_session_store();
        store.set_allowed_roots(vec![tmp.path().to_path_buf()]);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("SourceSync".into()),
                engine: Some("html".into()),
                source_path: Some(proj_dir.clone()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let imported_pc =
            "target html\npublic component ImportedBadge {\n  render div { text \"OK\" }\n}\n";
        let (items, _, _) = store
            .ingest_attachments(
                &sid,
                vec![crate::ingest::AttachmentInput {
                    filename: "imported.pc".to_string(),
                    media_type: None,
                    bytes: Some(imported_pc.as_bytes().to_vec()),
                    disk_path: None,
                    role: None,
                    note: None,
                }],
                "designer",
            )
            .expect("ingest .pc attachment");
        assert_eq!(items.len(), 1);

        // History main ref must match live view (no history bypass).
        {
            let s = store.read_session(&sid).unwrap();
            let live_docs = s.workspace.history().live_view().tree_snapshot().docs.clone();
            let main_docs = s
                .workspace
                .history()
                .project_ref("main")
                .expect("project main")
                .tree_snapshot()
                .docs
                .clone();
            assert_eq!(
                live_docs, main_docs,
                "ingest must keep live_view and main ref converged"
            );
            assert!(s
                .workspace
                .history()
                .live_view()
                .read_text("pc/theme.pc")
                .is_some());
        }

        // Disk mirror must contain both pc/theme.pc and pc/imported.pc.
        let pc_dir = proj_dir.join("pc");
        let disk_theme = std::fs::read_to_string(pc_dir.join("theme.pc"))
            .expect("pc/theme.pc must be flushed to disk");
        assert!(disk_theme.contains("SourceSync") || disk_theme.contains("token"));
        let disk_imported = std::fs::read_to_string(pc_dir.join("imported.pc"))
            .expect("pc/imported.pc must be flushed to disk");
        assert_eq!(disk_imported, imported_pc);
    }

    #[test]
    fn global_undo_invalidates_stale_reconciler_inverse_ops() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("UndoReconciler".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");
        let initial_pc =
            "target html\npublic component Card {\n  render div root {\n    text \"One\"\n  }\n}\n";
        let edited_pc =
            "target html\npublic component Card {\n  render div root {\n    text \"Two\"\n  }\n}\n";
        store
            .write_pc_file(&sid, "card.pc", initial_pc, "designer")
            .expect("seed card.pc");

        let hello = crate::channel::HelloRequest {
            protocol_version: crate::channel::CHANNEL_PROTOCOL_VERSION,
            workspace_id: sid.clone(),
            resume_token: None,
            profile: crate::channel::HelloProfile::default(),
            topics: vec![crate::channel::FeedTopic::Docs],
            cursors: std::collections::BTreeMap::new(),
            stateless: false,
        };
        let principal = crate::channel::Principal::local_owner("p:undo-owner");
        let welcome = store
            .join_channel(&sid, principal, &hello)
            .expect("join channel");
        let ch_sid = welcome.session_id.clone();

        let outcome = store
            .reconcile_channel_batch(
                &sid,
                &ch_sid,
                "edit card",
                None,
                vec![crate::reconciler::StateOp::PcReplace {
                    path: "card.pc".to_string(),
                    content: edited_pc.to_string(),
                }],
                Some("grp-undo-1".to_string()),
                None,
            )
            .expect("channel batch");
        assert!(matches!(
            outcome,
            crate::sessions::ChannelBatchOutcome::Committed { .. }
        ));
        assert!(
            store
                .read_session(&sid)
                .unwrap()
                .reconciler
                .latest_undoable_for_actor("p:undo-owner")
                .is_some(),
            "reconciler must record undo entry after channel batch"
        );

        // Global undo rewinds workspace history; reconciler undo entries must be invalidated so
        // stale inverse_ops can never clobber the restored timeline.
        store.undo(&sid).expect("global undo");
        assert!(
            store
                .read_session(&sid)
                .unwrap()
                .reconciler
                .latest_undoable_for_actor("p:undo-owner")
                .is_none(),
            "global undo must invalidate stale per-actor reconciler undo entries"
        );
    }

    #[test]
    fn dotproj_and_room_persistence_are_atomic_and_recover_cleanly() {
        use crate::room::{RoomEntryKind, RoomMessage, RoomState, ThreadAnchor};

        let tmp = tempfile::tempdir().expect("tempdir");
        let proj_dir = tmp.path().join("atomic.dotproj");

        let mut archive = crate::dotproj::DotprojArchive::new("atomic-test", "AtomicTest");
        archive.pc_files.insert(
            "app.pc".to_string(),
            "target html\npublic component App { render div { text \"Atomic\" } }\n".to_string(),
        );
        archive
            .write_dir(&proj_dir)
            .expect("write dotproj dir atomically");
        assert!(proj_dir.join("project.json").is_file());
        assert!(proj_dir.join("pc/app.pc").is_file());

        // Persist RoomState atomically and verify O(M) thread projection + reload roundtrip.
        let mut room = RoomState::new();
        let actor = Actor::new("human-1", ParticipantKind::Human, "Craig");
        room.create_thread(
            Some("t-1".to_string()),
            Some(ThreadAnchor::Html {
                file: "app.pc".to_string(),
                source_file: None,
                component: "App".to_string(),
                source_id_hint: None,
                instance_path: None,
                element_label: None,
                local_uv: [0.5, 0.5],
                world_fallback: [120.0, 80.0],
                orphaned: false,
            }),
            actor.clone(),
            1000,
        );
        room.append_message(
            RoomMessage {
                id: "m-1".to_string(),
                thread_id: "t-1".to_string(),
                actor,
                kind: RoomEntryKind::Message,
                text: "Tighten spacing".to_string(),
                at_ms: 1001,
                client_msg_id: None,
                reply_to: None,
                to: Vec::new(),
                tx_id: None,
                tx_group_id: None,
                rev: Some(1),
                step: None,
                streaming: false,
                refs: Vec::new(),
                mentions: Vec::new(),
                delegated_origin: false,
                source_ids: Vec::new(),
                pc_files_touched: Vec::new(),
                quick_replies: Vec::new(),
                attachments: Vec::new(),
                blocks: Vec::new(),
                author_session_id: None,
                reactions: BTreeMap::new(),
            },
            1001,
        );
        room.persist_to_dotproj_dir(&proj_dir)
            .expect("atomic room persist");

        // Ensure zero leftover temp files in project dir or room dir.
        for dir in [&proj_dir, &proj_dir.join("room")] {
            for entry in std::fs::read_dir(dir).expect("read dir") {
                let name = entry.unwrap().file_name().to_string_lossy().to_string();
                assert!(
                    !name.ends_with(".tmp"),
                    "leftover temp file found in {}: {}",
                    dir.display(),
                    name
                );
            }
        }

        let mut reloaded = RoomState::new();
        reloaded.load_from_dotproj_dir(&proj_dir);
        let projected = reloaded.project_threads_with_roster(None, &[], None, 2000);
        let t1 = projected
            .iter()
            .find(|t| t.id == "t-1")
            .expect("reloaded t-1 thread");
        assert_eq!(t1.entry_count, 1);
        assert_eq!(
            t1.last_entry_preview.as_ref().map(|p| p.text.as_str()),
            Some("Tighten spacing")
        );
    }

    #[test]
    fn per_session_lock_isolation_allows_concurrent_writes_across_sessions() {
        let store = test_session_store();
        let (sid_a, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("SessionA".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session A");
        let (sid_b, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("SessionB".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session B");

        let (locked_tx, locked_rx) = std::sync::mpsc::channel::<()>();
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();

        let store_a = store.clone();
        let sid_a_clone = sid_a.clone();
        let holder = std::thread::spawn(move || {
            // Hold exclusive write lock on Session A while Thread 2 mutates Session B.
            let _guard_a = store_a.write_session(&sid_a_clone).expect("write lock A");
            locked_tx.send(()).unwrap();
            done_rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("Session B must finish while Session A write lock is held");
        });

        locked_rx.recv().unwrap();

        // Mutate & snapshot Session B while Session A's write lock is actively held!
        let outcome = store
            .write_pc_file(
                &sid_b,
                "b.pc",
                "target html\npublic component B { render div { text \"Concurrent\" } }\n",
                "designer",
            )
            .expect("write Session B while Session A is write-locked");
        assert!(outcome.hot_reloaded);
        let (rev_b, snap_b) = store
            .snapshot(&sid_b)
            .expect("snapshot Session B while Session A is write-locked");
        assert!(rev_b > 0);
        assert_eq!(snap_b["title"], json!("SessionB"));

        done_tx.send(()).unwrap();
        holder.join().expect("holder thread panicked");
    }
}
