use std::collections::BTreeMap;

use paperclip::source_map::build_workspace_source_map;
use paperclip::{parse_document, MemoryFileLoader, PcGraph};
use paperclip_native::{
    compile_compose, compile_compose_with_options, compile_swiftui, compile_swiftui_with_options,
    compose_paperclip_provenance_runtime, swift_paperclip_provenance_runtime, ComposeOptions,
    SwiftUiOptions,
};

#[test]
fn swiftui_and_compose_dev_provenance_match_universal_pc_source_map_and_strip_in_prod() {
    let badge_src = r##"
target any

public component StatusBadge {
  prop label: string = "Live"
  render div badgeRoot {
    style {
      padding: 6px 10px
      border-radius: 999px
      background: #0f766e
    }
    text label
  }
}
"##;

    let card_src = r##"
target any

import "./badge.pc" as b

public component HeroCard {
  prop title: string = "Mothership"
  render div cardShell {
    style {
      display: flex
      flex-direction: column
      padding: 16px
      background: #111827
    }
    b.StatusBadge(label: "Ready")
    div headingWrap {
      text title
    }
  }
}
"##;

    let loader = MemoryFileLoader::default()
        .with_file("kit/badge.pc", badge_src)
        .with_file("kit/card.pc", card_src);
    let graph = PcGraph::load("kit/card.pc", &loader).expect("load kit/card.pc");

    // Build canonical universal PcSourceMap using the exact same repo-relative keys.
    let mut parsed = BTreeMap::new();
    parsed.insert(
        "kit/badge.pc".to_string(),
        (
            parse_document(badge_src, "kit/badge.pc").expect("parse kit/badge.pc"),
            badge_src.to_string(),
        ),
    );
    parsed.insert(
        "kit/card.pc".to_string(),
        (
            parse_document(card_src, "kit/card.pc").expect("parse kit/card.pc"),
            card_src.to_string(),
        ),
    );
    let source_map = build_workspace_source_map(&parsed);

    // 1. Production builds emit ZERO provenance bytes in both SwiftUI & Compose.
    let prod_swift = compile_swiftui(&graph).expect("prod swiftui");
    assert!(!prod_swift.swift.contains(".pcNode("));
    assert!(!prod_swift.swift.contains(".pcInst("));
    assert!(!prod_swift.swift.contains("PaperclipNodeBoundsKey"));

    let prod_kt = compile_compose(&graph).expect("prod compose");
    assert!(!prod_kt.kotlin.contains(".pcNode("));
    assert!(!prod_kt.kotlin.contains(".pcInst("));
    assert!(!prod_kt.kotlin.contains("PaperclipNodeBoundsEntry"));
    assert!(!prod_kt.kotlin.contains("onGloballyPositioned"));

    // 2. Dev SwiftUI emits `#if DEBUG .pcNode("<file>#<id>")` & `.pcInst(...)` matching PcSourceMap.
    let dev_swift = compile_swiftui_with_options(
        &graph,
        &SwiftUiOptions {
            emit_previews: false,
            dev_provenance_file: Some("kit/card.pc".to_string()),
            ..Default::default()
        },
    )
    .expect("dev swiftui");

    assert!(dev_swift.swift.contains("public struct PaperclipNodeBoundsKey: PreferenceKey"));
    assert!(dev_swift.swift.contains("#if DEBUG\n"));

    // 3. Dev Compose emits `.pcNode("<file>#<id>")` & `.pcInst(...)` matching the SAME PcSourceMap.
    let dev_kt = compile_compose_with_options(
        &graph,
        &ComposeOptions {
            package: "com.acme.ui".to_string(),
            dev_provenance_file: Some("kit/card.pc".to_string()),
            ..Default::default()
        },
    )
    .expect("dev compose");

    assert!(dev_kt.kotlin.contains("val LocalPaperclipNodeBoundsSink"));
    assert!(dev_kt.kotlin.contains("import androidx.compose.ui.layout.onGloballyPositioned"));

    // Every emitted `pcNode` and `pcInst` ID across BOTH SwiftUI & Compose must exist in `PcSourceMap`!
    let mut found_swift_nodes = 0usize;
    let mut found_swift_insts = 0usize;
    for line in dev_swift.swift.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix(".pcNode(\"").and_then(|s| s.strip_suffix("\")")) {
            assert!(
                source_map.nodes.contains_key(rest),
                "SwiftUI .pcNode(\"{rest}\") missing from PcSourceMap keys: {:?}",
                source_map.nodes.keys().collect::<Vec<_>>()
            );
            found_swift_nodes += 1;
        }
        if let Some(rest) = t.strip_prefix(".pcInst(\"").and_then(|s| s.strip_suffix("\")")) {
            let entry = source_map.nodes.get(rest).unwrap_or_else(|| {
                panic!("SwiftUI .pcInst(\"{rest}\") missing from PcSourceMap")
            });
            assert!(
                entry.instance_of.is_some(),
                "expected instance_of metadata for .pcInst(\"{rest}\")"
            );
            found_swift_insts += 1;
        }
    }
    assert!(found_swift_nodes >= 3, "expected >= 3 SwiftUI .pcNode annotations, got {found_swift_nodes}");
    assert_eq!(found_swift_insts, 1, "expected 1 SwiftUI .pcInst annotation");

    // Verify Compose emits matching keys for `cardShell`, `headingWrap`, `badgeRoot`, and the `StatusBadge` call site!
    let card_shell_id = source_map
        .nodes
        .values()
        .find(|e| e.file == "kit/card.pc" && e.raw_name.as_deref() == Some("cardShell"))
        .expect("cardShell entry")
        .id
        .clone();
    let badge_inst_id = source_map
        .nodes
        .values()
        .find(|e| e.file == "kit/card.pc" && e.instance_of.is_some())
        .expect("StatusBadge instance entry")
        .id
        .clone();
    let badge_root_id = source_map
        .nodes
        .values()
        .find(|e| e.file == "kit/badge.pc" && e.raw_name.as_deref() == Some("badgeRoot"))
        .expect("badgeRoot entry")
        .id
        .clone();

    assert!(
        dev_kt.kotlin.contains(&format!(".pcNode(\"{card_shell_id}\")")),
        "missing Compose .pcNode for cardShell ({card_shell_id}):\n{}",
        dev_kt.kotlin
    );
    assert!(
        dev_kt.kotlin.contains(&format!(".pcInst(\"{badge_inst_id}\")")),
        "missing Compose .pcInst for StatusBadge ({badge_inst_id}):\n{}",
        dev_kt.kotlin
    );
    assert!(
        dev_kt.kotlin.contains(&format!(".pcNode(\"{badge_root_id}\")")),
        "missing Compose .pcNode for imported badgeRoot ({badge_root_id}):\n{}",
        dev_kt.kotlin
    );

    // 4. Shared multi-file provenance runtime helpers omit duplicates cleanly.
    let shared_swift = compile_swiftui_with_options(
        &graph,
        &SwiftUiOptions {
            emit_previews: false,
            emit_runtime_shim: false,
            dev_provenance_file: Some("kit/card.pc".to_string()),
            ..Default::default()
        },
    )
    .expect("shared swiftui");
    assert!(!shared_swift.swift.contains("struct PaperclipNodeBoundsKey"));
    assert!(shared_swift.swift.contains(&format!(".pcNode(\"{card_shell_id}\")")));
    let swift_prov_rt = swift_paperclip_provenance_runtime();
    assert!(swift_prov_rt.contains("public struct PaperclipNodeBoundsKey: PreferenceKey"));

    let shared_kt = compile_compose_with_options(
        &graph,
        &ComposeOptions {
            package: "com.acme.ui".to_string(),
            emit_runtime_shim: false,
            dev_provenance_file: Some("kit/card.pc".to_string()),
            ..Default::default()
        },
    )
    .expect("shared compose");
    assert!(!shared_kt.kotlin.contains("val LocalPaperclipNodeBoundsSink"));
    assert!(shared_kt.kotlin.contains(&format!(".pcNode(\"{card_shell_id}\")")));
    let kt_prov_rt = compose_paperclip_provenance_runtime("com.acme.ui");
    assert!(kt_prov_rt.contains("package com.acme.ui"));
    assert!(kt_prov_rt.contains("fun Modifier.pcNode(id: String)"));

    // 5. Real Apple Swift 6 compiler verification in BOTH Debug (-DDEBUG) and Release modes!
    #[cfg(target_os = "macos")]
    {
        let tmp_dir = std::env::temp_dir().join("paperclip_swift_dev_provenance_check");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let f_single = tmp_dir.join("DevCard.swift");
        std::fs::write(&f_single, &dev_swift.swift).unwrap();

        for (label, extra_args) in [("DEBUG", vec!["-DDEBUG"]), ("RELEASE", vec![])] {
            let mut cmd = std::process::Command::new("swiftc");
            cmd.args(["-typecheck", "-parse-as-library", "-swift-version", "6"]);
            cmd.args(&extra_args);
            cmd.arg(&f_single);
            let output = cmd.output().expect("invoke swiftc");
            if !output.status.success() {
                let _ = std::fs::remove_dir_all(&tmp_dir);
                panic!(
                    "Swift 6 typecheck ({label}) FAILED for dev_provenance_file!\n{}\n--- SOURCE ---\n{}",
                    String::from_utf8_lossy(&output.stderr),
                    dev_swift.swift
                );
            }
        }

        // Also verify multi-file shared override + provenance runtime modules under Swift 6 -DDEBUG!
        let f_ov_rt = tmp_dir.join("PaperclipRuntime.swift");
        let f_rt = tmp_dir.join("PaperclipProvenanceRuntime.swift");
        let f_views = tmp_dir.join("SharedCard.swift");
        std::fs::write(&f_ov_rt, paperclip_native::swift_paperclip_runtime()).unwrap();
        std::fs::write(&f_rt, &swift_prov_rt).unwrap();
        std::fs::write(&f_views, &shared_swift.swift).unwrap();
        let output = std::process::Command::new("swiftc")
            .args([
                "-typecheck",
                "-parse-as-library",
                "-swift-version",
                "6",
                "-DDEBUG",
                f_ov_rt.to_str().unwrap(),
                f_rt.to_str().unwrap(),
                f_views.to_str().unwrap(),
            ])
            .output()
            .expect("invoke multi-file swiftc");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        if !output.status.success() {
            panic!(
                "Multi-file Swift 6 provenance runtime typecheck FAILED!\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}
