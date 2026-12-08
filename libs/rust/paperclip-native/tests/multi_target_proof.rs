use std::path::PathBuf;
use std::process::Command;

use paperclip::schema::TargetSchemaRegistry;
use paperclip::semantic::{MemoryFileLoader, PcGraph};
use paperclip::{validate_graph, DiagnosticSeverity};
use paperclip_html::css::{emit_react_tsx, lower_html_css};
use paperclip_native::{compile_compose, compile_swiftui, compose_schema, swiftui_schema};

#[test]
fn real_typed_showcase_compiles_cleanly_to_react_swiftui_and_compose_and_passes_swiftc() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let pc_file = manifest_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples/paperclip/typed-showcase.pc");

    let graph = PcGraph::load_fs(&pc_file)
        .expect("load real studio-ui.dotproj/pc/typed-showcase.pc");

    // 1. HTML / TypeScript / React target
    let lowered = lower_html_css(&graph).expect("lower to HTML/CSS");
    let tsx = emit_react_tsx(&lowered, "./typed-showcase.pc.css");
    assert!(tsx.contains("export type Layout = FlexLayout | GridLayout;"));
    assert!(tsx.contains("export type Border = {"));

    // 2. SwiftUI / Swift 6 target
    let swift_out = compile_swiftui(&graph).expect("compile SwiftUI");
    assert!(
        swift_out.swift.contains("public enum Layout: Equatable, Sendable"),
        "expected Swift enum for discriminated union:\n{}",
        swift_out.swift
    );
    assert!(
        swift_out.swift.contains("public var gap: CGFloat"),
        "expected shared-field computed accessor `gap` on Layout enum:\n{}",
        swift_out.swift
    );
    assert!(
        swift_out.swift.contains("public struct Border: Equatable, Sendable"),
        "expected Swift struct Border"
    );
    assert!(
        swift_out.swift.contains("public struct SmartCard<Content: View>: View"),
        "expected SwiftUI generic View SmartCard"
    );
    assert!(
        swift_out.swift.contains("ThemeTokens.space03"),
        "expected reactive ThemeTokens reference preserved"
    );

    // Append a real SwiftUI host consumer exercising exhaustive switch, optional Border, EdgeInsets,
    // Angle, CGPoint, and both trailing-closure and default-slot initializers!
    let full_swift = format!(
        "{}\n\n// Handwritten SwiftUI host consumer verifying type-safety & ergonomics:\nstruct HostAppPreview: View {{\n    var body: some View {{\n        VStack(spacing: ThemeTokens.space05) {{\n            TypedShowcaseArtboard()\n            SmartCard(\n                title: \"Native iOS Card\",\n                layout: .grid(GridLayout(columns: 3, gap: ThemeTokens.space04)),\n                border: Border(width: 2, style: .dashed, color: ThemeTokens.slotBlue),\n                badge: BadgeStyle(tone: .success, radius: ThemeTokens.radiusPill),\n                padding: EdgeInsets(top: 12, leading: 16, bottom: 12, trailing: 16),\n                offset: CGPoint(x: 4, y: -2),\n                tilt: .degrees(3),\n                elevation: 0.9,\n                cardWidth: 360,\n                cardHeight: 220\n            )\n            SmartCard(title: \"Custom Slot\") {{\n                Text(\"Injected native SwiftUI child\")\n            }}\n        }}\n    }}\n\n    func inspectLayout(_ l: Layout) -> CGFloat {{\n        let sharedGap: CGFloat = l.gap\n        switch l {{\n        case .flex(let f): return f.gap + sharedGap\n        case .grid(let g): return CGFloat(g.columns) * g.gap\n        }}\n    }}\n}}\n",
        swift_out.swift
    );

    // Run REAL Apple `swiftc -typecheck` on macOS when available!
    let sdk_out = Command::new("xcrun").args(["--show-sdk-path"]).output();
    if let Ok(sdk) = sdk_out {
        if sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
            let tmp_swift = std::env::temp_dir().join("paperclip_typed_showcase_check.swift");
            std::fs::write(&tmp_swift, &full_swift).expect("write temp swift file");
            let status = Command::new("swiftc")
                .args([
                    "-typecheck",
                    "-swift-version",
                    "6",
                    "-sdk",
                    &sdk_path,
                    tmp_swift.to_str().unwrap(),
                ])
                .output()
                .expect("run swiftc -typecheck");
            let _ = std::fs::remove_file(&tmp_swift);
            assert!(
                status.status.success(),
                "REAL Swift 6 + SwiftUI `swiftc -typecheck` FAILED!\n--- stderr ---\n{}\n--- generated swift ---\n{}",
                String::from_utf8_lossy(&status.stderr),
                full_swift
            );
        }
    }

    // 3. Jetpack Compose / Kotlin target
    let kt_out = compile_compose(&graph).expect("compile Jetpack Compose");
    assert!(
        kt_out.kotlin.contains("sealed interface Layout"),
        "expected Kotlin sealed interface Layout:\n{}",
        kt_out.kotlin
    );
    assert!(
        kt_out.kotlin.contains("val gap: Dp"),
        "expected shared abstract val gap: Dp on sealed interface Layout:\n{}",
        kt_out.kotlin
    );
    assert!(
        kt_out.kotlin.contains("data class FlexLayout(") && kt_out.kotlin.contains(") : Layout"),
        "expected FlexLayout implementing sealed interface Layout:\n{}",
        kt_out.kotlin
    );
    assert!(
        kt_out.kotlin.contains("data class GridLayout(") && kt_out.kotlin.contains(") : Layout"),
        "expected GridLayout implementing sealed interface Layout"
    );
    assert!(
        kt_out.kotlin.contains("data class Border("),
        "expected Kotlin data class Border"
    );
    assert!(
        kt_out.kotlin.contains("@Composable\nfun SmartCard("),
        "expected @Composable fun SmartCard"
    );
    assert!(
        kt_out.kotlin.contains("when (layout)"),
        "expected exhaustive Kotlin `when (layout)` narrowing"
    );
    assert!(
        kt_out.kotlin.contains("PaddingValues("),
        "expected Compose PaddingValues for insets"
    );
    assert!(
        kt_out.kotlin.contains("ThemeTokens.space03"),
        "expected reactive ThemeTokens reference in Kotlin"
    );
    // Ensure zero HTML/CSS leakage in Kotlin output
    assert!(!kt_out.kotlin.contains("div"), "HTML tag leaked into Kotlin!");
    assert!(!kt_out.kotlin.contains("px"), "CSS px unit leaked into Kotlin!");
}

#[test]
fn swiftui_and_compose_target_schemas_enforce_reserved_props() {
    let mut reg = TargetSchemaRegistry::default();
    reg.register(swiftui_schema());
    reg.register(compose_schema());

    let bad_swift = r#"
target swiftui
public component Card {
  prop body: string = "oops"
  render VStack root {
    Text { text body }
  }
}
"#;
    let swift_graph = PcGraph::load(
        "card.pc",
        &MemoryFileLoader::default().with_file("card.pc", bad_swift),
    )
    .unwrap();
    let swift_diags = validate_graph(&swift_graph, &reg);
    assert!(
        swift_diags.iter().any(|d| d.code == "pc.reserved_target_prop"
            && matches!(d.severity, DiagnosticSeverity::Error)),
        "expected pc.reserved_target_prop for `body` on target swiftui, got: {swift_diags:#?}"
    );

    let bad_compose = r#"
target compose
public component Card {
  prop modifier: string = "oops"
  render Column root {
    Text { text modifier }
  }
}
"#;
    let compose_graph = PcGraph::load(
        "card.pc",
        &MemoryFileLoader::default().with_file("card.pc", bad_compose),
    )
    .unwrap();
    let compose_diags = validate_graph(&compose_graph, &reg);
    assert!(
        compose_diags.iter().any(|d| d.code == "pc.reserved_target_prop"
            && matches!(d.severity, DiagnosticSeverity::Error)),
        "expected pc.reserved_target_prop for `modifier` on target compose, got: {compose_diags:#?}"
    );
}

#[test]
fn pc_swift_and_pc_compose_cli_binaries_work_end_to_end() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let pc_file = manifest_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples/paperclip/typed-showcase.pc");

    let tmp_dir = std::env::temp_dir().join("paperclip_native_cli_test");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    // 1. pc-swift: --out + --check
    let swift_out = tmp_dir.join("TypedShowcase.swift");
    let run_swift = Command::new(env!("CARGO_BIN_EXE_pc-swift"))
        .args(["--out", swift_out.to_str().unwrap(), pc_file.to_str().unwrap()])
        .output()
        .expect("run pc-swift");
    assert!(
        run_swift.status.success(),
        "pc-swift failed: {}",
        String::from_utf8_lossy(&run_swift.stderr)
    );
    let swift_src = std::fs::read_to_string(&swift_out).unwrap();
    assert!(swift_src.contains("public enum Layout: Equatable, Sendable"));
    assert!(swift_src.contains("public struct SmartCard<Content: View>: View"));

    let check_swift_ok = Command::new(env!("CARGO_BIN_EXE_pc-swift"))
        .args([
            "--check",
            swift_out.to_str().unwrap(),
            pc_file.to_str().unwrap(),
        ])
        .output()
        .expect("run pc-swift --check");
    assert!(
        check_swift_ok.status.success(),
        "pc-swift --check should succeed on freshly generated file: {}",
        String::from_utf8_lossy(&check_swift_ok.stderr)
    );

    // 2. pc-compose: --package + --out + --check + stale detection
    let kt_out = tmp_dir.join("TypedShowcase.kt");
    let run_compose = Command::new(env!("CARGO_BIN_EXE_pc-compose"))
        .args([
            "--package",
            "com.dotwork.showcase",
            "--out",
            kt_out.to_str().unwrap(),
            pc_file.to_str().unwrap(),
        ])
        .output()
        .expect("run pc-compose");
    assert!(
        run_compose.status.success(),
        "pc-compose failed: {}",
        String::from_utf8_lossy(&run_compose.stderr)
    );
    let kt_src = std::fs::read_to_string(&kt_out).unwrap();
    assert!(kt_src.contains("package com.dotwork.showcase\n"));
    assert!(kt_src.contains("sealed interface Layout"));

    // Mutate file and verify --check catches drift cleanly
    std::fs::write(&kt_out, "// stale\n").unwrap();
    let check_compose_stale = Command::new(env!("CARGO_BIN_EXE_pc-compose"))
        .args([
            "--package",
            "com.dotwork.showcase",
            "--check",
            kt_out.to_str().unwrap(),
            pc_file.to_str().unwrap(),
        ])
        .output()
        .expect("run pc-compose --check on stale file");
    assert!(!check_compose_stale.status.success());
    assert!(String::from_utf8_lossy(&check_compose_stale.stderr).contains("out of date"));

    // 3. Validation gate catches reserved target prop errors cleanly
    let bad_pc = tmp_dir.join("bad_swift.pc");
    std::fs::write(
        &bad_pc,
        "target swiftui\npublic component BadCard {\n  prop body: string = \"oops\"\n  render VStack root { Text { text body } }\n}\n",
    )
    .unwrap();
    let run_bad = Command::new(env!("CARGO_BIN_EXE_pc-swift"))
        .arg(bad_pc.to_str().unwrap())
        .output()
        .expect("run pc-swift on invalid file");
    assert!(!run_bad.status.success());
    assert!(String::from_utf8_lossy(&run_bad.stderr).contains("pc.reserved_target_prop"));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn style_variants_exclusive_enums_and_dnf_combos_lower_cleanly_and_pass_swiftc() {
    let loader = MemoryFileLoader::default()
        .with_file(
            "tokens.pc",
            "public token surface = #141820\npublic token accent = #52ffd8\npublic token danger = #ff5c7c\npublic token ink = #f4f6fb\n",
        )
        .with_file(
            "pill.pc",
            r#"
target html
import "./tokens.pc" as theme

public component VariantPill {
  prop label: string = "Ready"
  variant tone = neutral | accent | danger
  variant compact
  variant disabled

  render div root {
    style {
      background: theme.surface
      color: theme.ink
      borderRadius: 12px
      opacity: 1
    }
    style variant accent {
      background: theme.accent
      borderRadius: 999px
    }
    style variant danger {
      background: theme.danger
    }
    style variant accent + compact, disabled {
      opacity: 0.65
    }
    span textNode { text label }
  }
}

public component PillShowcase {
  render div frame {
    VariantPill(label: "Live", tone: "accent", compact: true)
    VariantPill(label: "Alert", tone: "danger")
  }
}
"#,
        );

    let graph = PcGraph::load("pill.pc", &loader).expect("load variant pill graph");

    // 1. SwiftUI output + real Swift 6 typecheck!
    let swift_out = compile_swiftui(&graph).expect("compile SwiftUI variants");
    assert!(
        swift_out.swift.contains("public enum Tone: String, CaseIterable, Equatable, Sendable"),
        "expected nested Tone enum:\n{}",
        swift_out.swift
    );
    assert!(
        swift_out.swift.contains("tone == .accent"),
        "expected exclusive enum comparison in SwiftUI:\n{}",
        swift_out.swift
    );
    assert!(
        swift_out.swift.contains("((tone == .accent && compact) || disabled)"),
        "expected DNF compound variant condition in SwiftUI:\n{}",
        swift_out.swift
    );
    assert!(
        swift_out.swift.contains("VariantPill(label: \"Live\", tone: .accent, compact: true)"),
        "expected exclusive + boolean variant call-site forwarding in SwiftUI:\n{}",
        swift_out.swift
    );

    let sdk_out = Command::new("xcrun").args(["--show-sdk-path"]).output();
    if let Ok(sdk) = sdk_out {
        if sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
            let tmp_swift = std::env::temp_dir().join("paperclip_variant_pill_check.swift");
            std::fs::write(&tmp_swift, &swift_out.swift).expect("write temp swift file");
            let status = Command::new("swiftc")
                .args([
                    "-typecheck",
                    "-swift-version",
                    "6",
                    "-sdk",
                    &sdk_path,
                    tmp_swift.to_str().unwrap(),
                ])
                .output()
                .expect("run swiftc -typecheck");
            let _ = std::fs::remove_file(&tmp_swift);
            assert!(
                status.status.success(),
                "Swift 6 typecheck FAILED on style variants!\n--- stderr ---\n{}\n--- swift ---\n{}",
                String::from_utf8_lossy(&status.stderr),
                swift_out.swift
            );
        }
    }

    // 2. Jetpack Compose output
    let kt_out = compile_compose(&graph).expect("compile Compose variants");
    assert!(
        kt_out.kotlin.contains("enum class VariantPillTone { NEUTRAL, ACCENT, DANGER }"),
        "expected Kotlin exclusive variant enum:\n{}",
        kt_out.kotlin
    );
    assert!(
        kt_out.kotlin.contains("tone: VariantPillTone = VariantPillTone.NEUTRAL"),
        "expected typed Kotlin variant param:\n{}",
        kt_out.kotlin
    );
    assert!(
        kt_out.kotlin.contains("((tone == VariantPillTone.ACCENT && compact) || disabled)"),
        "expected DNF compound variant condition in Kotlin:\n{}",
        kt_out.kotlin
    );
    assert!(
        kt_out.kotlin.contains("VariantPill(label = \"Live\", tone = VariantPillTone.ACCENT, compact = true)"),
        "expected Kotlin call-site forwarding:\n{}",
        kt_out.kotlin
    );
}

#[test]
fn cross_platform_typography_and_text_style_mixins_emit_to_swift6_and_compose() {
    let typo_pc = r#"target html

public style HeadingH2 {
    font-family: "Inter, system-ui, sans-serif"
    font-size: 24px
    font-weight: 700
    line-height: 1.25
    letter-spacing: -0.5px
    text-align: center
}

public component PromoBanner {
    prop title: string = "Hello Portable Type"

    render div {
        text title {
            style extends HeadingH2 {
                color: #f8fafc
                font-style: italic
                text-decoration: underline
                text-transform: uppercase
                line-clamp: 2
            }
        }
        text subtitle "Monospace note" {
            style {
                font-family: "monospace"
                font-size: 13px
                font-weight: 500
                text-decoration: line-through
                line-clamp: 1
            }
        }
    }
}
"#;

    let loader = MemoryFileLoader::default().with_file("promo.pc", typo_pc);
    let graph = PcGraph::load("promo.pc", &loader).expect("load typography graph");

    // 1. SwiftUI emission + real Swift 6 typecheck on macOS
    let swift_out = compile_swiftui(&graph).expect("compile SwiftUI typography");
    for expected in [
        ".font(.custom(\"Inter\", size: 24))",
        ".fontWeight(.bold)",
        ".foregroundStyle(Color(red:",
        ".italic()",
        ".underline()",
        ".kerning(-0.5)",
        ".lineSpacing(6)",
        ".multilineTextAlignment(.center)",
        ".textCase(.uppercase)",
        ".lineLimit(2)",
        ".font(.system(size: 13, weight: .medium, design: .monospaced))",
        ".strikethrough()",
        ".lineLimit(1)",
    ] {
        assert!(
            swift_out.swift.contains(expected),
            "expected SwiftUI typography modifier `{expected}`:\n{}",
            swift_out.swift
        );
    }

    if cfg!(target_os = "macos") {
        let sdk = Command::new("xcrun")
            .args(["--show-sdk-path"])
            .output()
            .expect("xcrun --show-sdk-path");
        if sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
            let tmp_swift = std::env::temp_dir().join("paperclip_typography_check.swift");
            std::fs::write(&tmp_swift, &swift_out.swift).expect("write temp swift file");
            let status = Command::new("swiftc")
                .args([
                    "-typecheck",
                    "-swift-version",
                    "6",
                    "-sdk",
                    &sdk_path,
                    tmp_swift.to_str().unwrap(),
                ])
                .output()
                .expect("run swiftc -typecheck");
            let _ = std::fs::remove_file(&tmp_swift);
            assert!(
                status.status.success(),
                "Swift 6 typecheck FAILED on typography!\n--- stderr ---\n{}\n--- swift ---\n{}",
                String::from_utf8_lossy(&status.stderr),
                swift_out.swift
            );
        }
    }

    // 2. Jetpack Compose emission
    let kt_out = compile_compose(&graph).expect("compile Compose typography");
    for expected in [
        "import androidx.compose.ui.text.TextStyle",
        "import androidx.compose.ui.text.font.FontFamily",
        "import androidx.compose.ui.text.font.FontStyle",
        "import androidx.compose.ui.text.font.FontWeight",
        "import androidx.compose.ui.text.style.TextAlign",
        "import androidx.compose.ui.text.style.TextDecoration",
        "import androidx.compose.ui.text.style.TextOverflow",
        "import androidx.compose.ui.unit.sp",
        "text = (title).uppercase()",
        "fontSize = 24.sp",
        "fontWeight = FontWeight.Bold",
        "fontStyle = FontStyle.Italic",
        "fontFamily = FontFamily.SansSerif",
        "letterSpacing = -0.5.sp",
        "lineHeight = 30.sp",
        "textAlign = TextAlign.Center",
        "textDecoration = TextDecoration.Underline",
        "maxLines = 2",
        "overflow = TextOverflow.Ellipsis",
        "fontFamily = FontFamily.Monospace",
        "textDecoration = TextDecoration.LineThrough",
        "maxLines = 1",
    ] {
        assert!(
            kt_out.kotlin.contains(expected),
            "expected Compose typography output `{expected}`:\n{}",
            kt_out.kotlin
        );
    }
}

#[test]
fn wave2_compose_fixes_and_cross_target_gpu_mounts() {
    let mut reg = TargetSchemaRegistry::new();
    reg.register(paperclip_native::swiftui_schema());
    reg.register(paperclip_native::compose_schema());
    reg.register(paperclip::TargetSchema {
        id: "custom/watercolor".to_string(),
        label: "Watercolor".to_string(),
        description: "Portable GPU watercolor engine".to_string(),
        runtime: paperclip::TargetRuntimeKind::PortableGpu,
        mountable: true,
        embed_modes: vec![paperclip::EmbedMode::Layer, paperclip::EmbedMode::Texture],
        elements: vec![paperclip::ElementSchema::new("Canvas", "Watercolor canvas", &["wetness"], false)],
        ..Default::default()
    });
    reg.register(paperclip::TargetSchema {
        id: "custom/dom-widget".to_string(),
        label: "DOM Widget".to_string(),
        description: "Browser-only DOM widget".to_string(),
        runtime: paperclip::TargetRuntimeKind::WebDom,
        mountable: true,
        elements: vec![paperclip::ElementSchema::new("Root", "DOM root", &[], false)],
        ..Default::default()
    });

    // 1. Cross-target mount matrix: portable-gpu allowed in swiftui/compose; web-dom rejected!
    assert!(reg.check_mount_compatibility("swiftui", "custom/watercolor").is_ok());
    assert!(reg.check_mount_compatibility("compose", "custom/watercolor").is_ok());
    let web_err = reg
        .check_mount_compatibility("swiftui", "custom/dom-widget")
        .expect_err("web-dom must be rejected inside swiftui");
    assert!(web_err.contains("web-dom"), "expected clear web-dom error: {web_err}");

    // 2. Real graph mounting `custom/watercolor` inside `swiftui` and `compose` emits DotworkView!
    let mut loader = MemoryFileLoader::default();
    loader.files.insert(
        "watercolor.pc".to_string(),
        r#"target custom/watercolor
public component Scene {
    prop wetness: number = 0.7
    render Canvas(wetness: 0.7)
}
"#
        .to_string(),
    );
    loader.files.insert(
        "hero_swift.pc".to_string(),
        r#"target swiftui
import "./watercolor.pc" as Watercolor

public component HeroCard {
    render ZStack {
        Watercolor.Scene(wetness: 0.8)
        Text { text "Hello" }
    }
}
"#
        .to_string(),
    );
    loader.files.insert(
        "hero_compose.pc".to_string(),
        r#"target compose
import "./watercolor.pc" as Watercolor

public token animMs 400ms

public component HeroCard {
    render Box {
        style {
            border-radius: 12px
            background: #112233
            padding: 16px
        }
        Watercolor.Scene(wetness: 0.8)
        Text { text "Hello" }
    }
}
"#
        .to_string(),
    );

    let swift_graph = PcGraph::load("hero_swift.pc", &loader).expect("load swift graph");
    let swift_diags = validate_graph(&swift_graph, &reg);
    assert!(
        swift_diags.iter().all(|d| d.severity != DiagnosticSeverity::Error),
        "unexpected swift diagnostics: {swift_diags:#?}"
    );
    let swift_out = compile_swiftui(&swift_graph).expect("compile swift mount");
    assert!(
        swift_out.swift.contains(r#"DotworkView(bundle: .module("watercolor"), params: ["wetness": 0.8])"#),
        "expected pure Metal DotworkView in SwiftUI:\n{}",
        swift_out.swift
    );

    let compose_graph = PcGraph::load("hero_compose.pc", &loader).expect("load compose graph");
    let compose_out = compile_compose(&compose_graph).expect("compile compose mount");
    assert!(
        compose_out.kotlin.contains(r#"DotworkView(bundleName = "watercolor", params = mapOf("wetness" to 0.8f))"#),
        "expected DotworkView in Compose:\n{}",
        compose_out.kotlin
    );
    // Modifier order: .clip() + .background() MUST appear BEFORE .padding() in Jetpack Compose!
    let bg_idx = compose_out.kotlin.find(".background(").expect("background modifier");
    let pad_idx = compose_out.kotlin.find(".padding(").expect("padding modifier");
    assert!(
        bg_idx < pad_idx,
        "Compose .background() must precede .padding() for inner padding:\n{}",
        compose_out.kotlin
    );
    // Duration token 400ms must emit Int `400`, NOT `400.dp`!
    assert!(
        !compose_out.kotlin.contains("400.dp"),
        "400ms duration must NEVER emit 400.dp:\n{}",
        compose_out.kotlin
    );
}

#[test]
fn cross_package_swift_module_and_kotlin_package_imports() {
    let tmp = std::env::temp_dir().join(format!(
        "pc_native_pkg_imports_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp);

    let kit_dir = tmp.join("packages/mothership-kit");
    let kit_pc = kit_dir.join("pc");
    std::fs::create_dir_all(&kit_pc).unwrap();
    std::fs::write(
        kit_dir.join("dotwork.toml"),
        r#"[paperclip.package]
name = "@mothership/kit"
dir = "pc"
swift_module = "MothershipKit"
kotlin_package = "com.mothership.kit"
"#,
    )
    .unwrap();
    std::fs::write(
        kit_pc.join("theme.pc"),
        r#"target any
public token accent #2563eb
public token pad 12px
"#,
    )
    .unwrap();
    std::fs::write(
        kit_pc.join("buttons.pc"),
        r#"target any
import "./theme.pc" as theme

public component KitButton {
  prop label: string = "Send"
  render div {
    style {
      background: theme.accent
      padding: theme.pad
    }
    text {label}
  }
}
"#,
    )
    .unwrap();

    let app_dir = tmp.join("apps/mobile");
    let app_pc = app_dir.join("pc");
    std::fs::create_dir_all(&app_pc).unwrap();
    std::fs::write(
        app_dir.join("dotwork.toml"),
        r#"[paperclip.packages]
"@mothership/kit" = "../../packages/mothership-kit"
"#,
    )
    .unwrap();
    let screen_pc = app_pc.join("screen.pc");
    std::fs::write(
        &screen_pc,
        r#"target any
import "@mothership/kit/theme" as theme
import "@mothership/kit/buttons" as buttons

public component AppScreen {
  render div {
    style {
      background: theme.accent
      padding: 16px
    }
    buttons.KitButton(label: "Go")
  }
}
"#,
    )
    .unwrap();

    let cfg = paperclip::DotworkProjectConfig::load(&app_dir);
    let loader = paperclip::PackageFileLoader::from_config(&cfg);
    let graph = PcGraph::load(&screen_pc.to_string_lossy(), &loader).expect("load package graph");

    // 1. SwiftUI emits `import MothershipKit`, qualifies tokens as `MothershipKit.ThemeTokens.accent`,
    //    and does NOT duplicate `struct KitButton` or `enum ThemeTokens`!
    let swift_out = compile_swiftui(&graph).expect("compile swiftui with external module");
    assert!(
        swift_out.swift.contains("import MothershipKit"),
        "expected `import MothershipKit`:\n{}",
        swift_out.swift
    );
    assert!(
        swift_out.swift.contains("MothershipKit.ThemeTokens.accent"),
        "expected module-qualified external token reference:\n{}",
        swift_out.swift
    );
    assert!(
        !swift_out.swift.contains("struct KitButton"),
        "external package component must NOT be duplicated into consumer Swift:\n{}",
        swift_out.swift
    );
    assert!(
        !swift_out.swift.contains("enum ThemeTokens"),
        "external package token enum must NOT be duplicated into consumer Swift:\n{}",
        swift_out.swift
    );

    // 2. Jetpack Compose emits `import com.mothership.kit.*` and does NOT duplicate external kit decls!
    let compose_out = paperclip_native::compile_compose_with_options(
        &graph,
        &paperclip_native::ComposeOptions {
            package: "com.mothership.app".to_string(),
        },
    )
    .expect("compile compose with external kotlin package");
    assert!(
        compose_out.kotlin.contains("import com.mothership.kit.*"),
        "expected `import com.mothership.kit.*`:\n{}",
        compose_out.kotlin
    );
    assert!(
        !compose_out.kotlin.contains("fun KitButton("),
        "external package component must NOT be duplicated into consumer Kotlin:\n{}",
        compose_out.kotlin
    );
    assert!(
        !compose_out.kotlin.contains("object ThemeTokens"),
        "external package token object must NOT be duplicated into consumer Kotlin:\n{}",
        compose_out.kotlin
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn t42_native_codegen_escapes_strings_and_rejects_invalid_kotlin_package() {
    let pc = r#"target swiftui

public component InjectionCard {
    prop label: string = "Hello\n\"world\" $evil"
    render div {
        text "Price: $100 \"quoted\"\nline2"
    }
}
"#;
    let loader = MemoryFileLoader::default().with_file("card.pc", pc);
    let graph = PcGraph::load("card.pc", &loader).expect("load card");

    // Swift escapes quotes and newlines inside string literals (no unescaped line break)
    let swift_out = compile_swiftui(&graph).expect("compile swiftui");
    assert!(
        swift_out.swift.contains(r#"Text("Price: $100 \"quoted\"\nline2")"#),
        "expected escaped Swift string:\n{}",
        swift_out.swift
    );

    // Kotlin/Compose escapes `$`, `"`, and `\n` so template injection (`$evil` / `$100`) cannot execute
    let compose_out = compile_compose(&graph).expect("compile compose");
    assert!(
        compose_out.kotlin.contains(r#"Text(text = "Price: \$100 \"quoted\"\nline2")"#),
        "expected escaped Kotlin string:\n{}",
        compose_out.kotlin
    );
    assert!(
        compose_out.kotlin.contains(r#"label: String = "Hello\n\"world\" \$evil""#),
        "expected escaped Kotlin default string:\n{}",
        compose_out.kotlin
    );

    // Invalid Kotlin package names (newline / code injection) must be rejected with Err
    let bad_pkg = paperclip_native::compile_compose_with_options(
        &graph,
        &paperclip_native::ComposeOptions {
            package: "com.example\nimport java.lang.Runtime".to_string(),
        },
    );
    assert!(bad_pkg.is_err(), "expected invalid Kotlin package to fail");
}
