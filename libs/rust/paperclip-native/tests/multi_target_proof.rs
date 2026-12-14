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
        swift_out.swift.contains(r#"DotworkView("watercolor")"#)
            && swift_out.swift.contains(r#".param("wetness", 0.8)"#),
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
            ..Default::default()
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
    render VStack {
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
            ..Default::default()
        },
    );
    assert!(bad_pkg.is_err(), "expected invalid Kotlin package to fail");
}

#[test]
fn universal_overrides_compile_across_eval_html_react_swiftui_and_compose_and_pass_real_compilers() {
    let pc = r##"
target html

public component Badge {
  prop label = "0"
  variant active
  variant size = sm | md | lg

  render span pill {
    style {
      padding: 4px 8px
      borderRadius: 999px
      background: #1e293b
      color: #f8fafc
    }
    style variant active {
      background: #0ea5e9
    }
    style variant lg {
      fontSize: 16px
    }
    text label
  }
}

public component Header {
  prop title = "Header"

  render div bar {
    style {
      display: flex
      flexDirection: row
      gap: 8px
    }
    h2 heading {
      style {
        fontSize: 18px
        color: #f8fafc
      }
      text title
    }
    Badge badge()
  }
}

public component Card {
  prop title = "Card"
  variant hovered

  render article root {
    style {
      display: flex
      flexDirection: column
      gap: 12px
      padding: 16px
      borderRadius: 12px
      background: #0f172a
    }
    Header top(title: title)
    div body {
      slot children {
        p fallbackCopy {
          text "Default body"
        }
      }
    }
  }
}

public component Dashboard {
  render div stage {
    style {
      display: flex
      flexDirection: column
      gap: 16px
    }
    Card featured(title: "Quarterly Report") {
      override top.heading {
        text "Override Title"
        aria-label: "Featured heading"
        style {
          color: #ff4488
        }
        style variant hovered {
          opacity: 0.85
        }
      }
      override top.badge {
        variant active
        variant lg
      }
      override top.badge.pill {
        text "99+"
        style {
          background: #334155
        }
      }
    }
  }
}
"##;
    let loader = MemoryFileLoader::default().with_file("universal_overrides.pc", pc);
    let graph = PcGraph::load("universal_overrides.pc", &loader).expect("load universal overrides");

    // 1. Target-agnostic `paperclip::eval` resolves 3-hop nested overrides accurately
    let eval_dash = paperclip::evaluate_component(
        &graph,
        Some("universal_overrides.pc"),
        "Dashboard",
        &paperclip::EvalContext::default(),
    )
    .expect("eval Dashboard");
    fn find_by_name<'a>(
        n: &'a paperclip::EvaluatedNode,
        target: &str,
    ) -> Option<&'a paperclip::EvaluatedNode> {
        if n.name.as_deref() == Some(target) {
            return Some(n);
        }
        for c in &n.children {
            if let Some(found) = find_by_name(c, target) {
                return Some(found);
            }
        }
        None
    }
    let eval_heading = find_by_name(&eval_dash, "heading").expect("heading in eval tree");
    assert_eq!(
        eval_heading.text.as_ref().map(|t| &t.value),
        Some(&serde_json::json!("Override Title")),
        "3-hop text override must evaluate in paperclip core"
    );
    assert_eq!(
        eval_heading.styles.get("color").map(|s| &s.value),
        Some(&serde_json::json!("#ff4488")),
        "3-hop style override must evaluate in paperclip core"
    );
    let eval_pill = find_by_name(&eval_dash, "pill").expect("pill in eval tree");
    assert_eq!(
        eval_pill.text.as_ref().map(|t| &t.value),
        Some(&serde_json::json!("99+")),
        "3-hop deeply nested text override must evaluate in paperclip core"
    );

    // 2. HTML/CSS + React TSX codegen preserves ALL overrides (styles, variant styles, text, attrs, boolean + exclusive variants)
    let html_out = lower_html_css(&graph).expect("compile html/css");
    let tsx = emit_react_tsx(&html_out, "./universal_overrides.pc.css");
    assert!(
        html_out.css.contains("#ff4488") && html_out.css.contains("opacity: 0.85"),
        "expected base + variant override CSS:\n{}",
        html_out.css
    );
    assert!(
        tsx.contains("children: \"Override Title\"")
            && tsx.contains("\"aria-label\": \"Featured heading\""),
        "expected React TSX attr + text overrides on nested heading:\n{tsx}"
    );
    assert!(
        tsx.contains("active: true")
            && tsx.contains("size: \"lg\"")
            && tsx.contains("children: \"99+\""),
        "expected React TSX 3-hop nested boolean/exclusive variant + text overrides:\n{tsx}"
    );
    assert!(
        tsx.contains("props.heading?.children !== undefined ? props.heading.children"),
        "expected named element children override guard in React TSX:\n{tsx}"
    );

    // 2b. Prove REAL strict `tsc --noEmit` compilation on the emitted React TSX + 3-hop runtime override consumer!
    let ws = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let tsc_bin = ws.join("node_modules/.bin/tsc");
    let react_types = ws.join("libs/ui/node_modules/@types/react");
    if tsc_bin.exists() && react_types.exists() {
        let tmp_dir = ws.join("libs/rust/target/tmp-universal-overrides-tsc");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).expect("create tmp tsc dir");
        std::fs::write(tmp_dir.join("universal_overrides.pc.css"), &html_out.css).unwrap();
        std::fs::write(tmp_dir.join("universal_overrides.pc.tsx"), &tsx).unwrap();
        std::fs::write(tmp_dir.join("css.d.ts"), "declare module \"*.css\";\n").unwrap();
        let consumer_tsx = r#"import { Card, Dashboard } from "./universal_overrides.pc.tsx";

export function Consumer() {
  return (
    <div>
      <Dashboard />
      <Card
        title="Runtime"
        hovered
        top={{
          heading: { children: "Runtime Heading", "aria-label": "Runtime label" },
          badge: { active: true, size: "lg", pill: { children: "42" } },
        }}
      />
    </div>
  );
}
"#;
        std::fs::write(tmp_dir.join("consumer.tsx"), consumer_tsx).unwrap();
        let rt = react_types.to_string_lossy();
        let tsconfig = format!(
            r#"{{
  "compilerOptions": {{
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "Bundler",
    "jsx": "react-jsx",
    "strict": true,
    "allowImportingTsExtensions": true,
    "noEmit": true,
    "skipLibCheck": true,
    "paths": {{
      "react": ["{rt}/index.d.ts"],
      "react/jsx-runtime": ["{rt}/jsx-runtime.d.ts"]
    }}
  }},
  "include": ["universal_overrides.pc.tsx", "consumer.tsx", "css.d.ts"]
}}"#
        );
        std::fs::write(tmp_dir.join("tsconfig.json"), tsconfig).unwrap();
        let tsc_out = std::process::Command::new(&tsc_bin)
            .args(["-p", tmp_dir.join("tsconfig.json").to_str().unwrap()])
            .output()
            .expect("run tsc");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        if !tsc_out.status.success() {
            panic!(
                "REAL strict `tsc --noEmit` FAILED on universal override React TSX!\n--- stdout ---\n{}\n--- stderr ---\n{}\n--- generated tsx ---\n{}",
                String::from_utf8_lossy(&tsc_out.stdout),
                String::from_utf8_lossy(&tsc_out.stderr),
                tsx
            );
        }
    }

    // 3. SwiftUI (Swift 6) codegen emits typed `*Overrides` + `PaperclipPartOverride` + real `swiftc -typecheck`
    let swift_out = compile_swiftui(&graph).expect("compile swiftui");
    assert!(
        swift_out.swift.contains("public struct PaperclipStylePatch: Sendable")
            && swift_out.swift.contains("public struct PaperclipPartOverride: Sendable")
            && swift_out.swift.contains("public struct CardOverrides: Sendable")
            && swift_out.swift.contains("public struct HeaderOverrides: Sendable")
            && swift_out.swift.contains("public struct BadgeOverrides: Sendable"),
        "expected typed SwiftUI override structs:\n{}",
        swift_out.swift
    );
    assert!(
        swift_out.swift.contains("text: \"Override Title\"")
            && swift_out.swift.contains("variantStyles: [\"hovered\": PaperclipStylePatch(opacity: 0.85)]")
            && swift_out.swift.contains("active: true")
            && swift_out.swift.contains("size: .lg")
            && swift_out.swift.contains("text: \"99+\"")
            && swift_out.swift.contains(".foregroundStyle(PaperclipStylePatch.resolve(overrides.heading, activeVariants: _pcActiveVariants).color ??")
            && swift_out.swift.contains(".paperclipOverride(overrides.heading, activeVariants: _pcActiveVariants, skip: [.color, .fontSize])"),
        "expected inline replacement + skip-mask SwiftUI 3-hop overrides in generated code:\n{}",
        swift_out.swift
    );

    #[cfg(target_os = "macos")]
    {
        let swift_with_host = format!(
            "{}\nstruct UniversalOverrideHost: View {{\n    var body: some View {{\n        VStack {{\n            Dashboard()\n            Card(\n                title: \"Runtime\",\n                hovered: true,\n                overrides: CardOverrides(\n                    top: HeaderOverrides(\n                        heading: PaperclipPartOverride(text: \"Runtime Override\", style: PaperclipStylePatch(color: .red)),\n                        badge: BadgeOverrides(pill: PaperclipPartOverride(text: \"7\"), active: true, size: .lg)\n                    )\n                )\n            )\n        }}\n    }}\n}}\n",
            swift_out.swift
        );
        let tmp = std::env::temp_dir().join("paperclip_universal_overrides_check.swift");
        std::fs::write(&tmp, &swift_with_host).expect("write temp swift");
        let output = std::process::Command::new("swiftc")
            .args(["-typecheck", "-parse-as-library", tmp.to_str().unwrap()])
            .output()
            .expect("invoke swiftc");
        let _ = std::fs::remove_file(&tmp);
        if !output.status.success() {
            panic!(
                "REAL Swift 6 + SwiftUI `swiftc -typecheck` FAILED on universal overrides!\n--- stderr ---\n{}\n--- generated swift ---\n{}",
                String::from_utf8_lossy(&output.stderr),
                swift_with_host
            );
        }
    }

    // 4. Jetpack Compose (Kotlin) codegen emits typed `*Overrides` + `PaperclipPartOverride` + `Modifier.paperclipOverride`
    let kt_out = compile_compose(&graph).expect("compile compose");
    assert!(
        kt_out.kotlin.contains("data class PaperclipStylePatch(")
            && kt_out.kotlin.contains("data class PaperclipPartOverride(")
            && kt_out.kotlin.contains("data class CardOverrides(")
            && kt_out.kotlin.contains("data class HeaderOverrides(")
            && kt_out.kotlin.contains("data class BadgeOverrides("),
        "expected typed Compose override data classes:\n{}",
        kt_out.kotlin
    );
    assert!(
        kt_out.kotlin.contains("text = \"Override Title\"")
            && kt_out.kotlin.contains("variantStyles = mapOf(\"hovered\" to PaperclipStylePatch(opacity = 0.85f))")
            && kt_out.kotlin.contains("active = true")
            && kt_out.kotlin.contains("size = BadgeSize.LG")
            && kt_out.kotlin.contains("text = \"99+\"")
            && kt_out.kotlin.contains("val active = overrides.active ?: active")
            && kt_out.kotlin.contains("val size = overrides.size ?: size")
            && kt_out.kotlin.contains(".background(PaperclipStylePatch.resolve(overrides.pill, _pcActiveVariants).background ?:")
            && kt_out.kotlin.contains("skipBackground = true"),
        "expected inline replacement + effective variant Compose 3-hop overrides in generated code:\n{}",
        kt_out.kotlin
    );
}

#[test]
fn multi_file_shared_runtime_duplicate_leaf_names_and_cross_target_mount_overrides() {
    // 1. Multi-file Swift module + Compose package with `emit_runtime_shim: false` + shared runtime file
    let kit_pc = r##"
target any

public component KitPill {
  prop label = "OK"
  variant active
  render span pill {
    style {
      padding: 6px
      background: #1e293b
      color: #f8fafc
    }
    style variant active {
      background: #0ea5e9
    }
    text label
  }
}
"##;
    let app_pc = r##"
target any

import "./kit.pc" as kit

public component AppBanner {
  render div root {
    style {
      padding: 12px
      background: #0f172a
    }
    kit.KitPill status(label: "Live") {
      override pill {
        variant active
        text "Online"
        style {
          background: #10b981
        }
      }
    }
  }
}
"##;
    let loader1 = MemoryFileLoader::default().with_file("kit.pc", kit_pc);
    let g_kit = PcGraph::load("kit.pc", &loader1).expect("load kit");
    let loader2 = MemoryFileLoader::default()
        .with_file("kit.pc", kit_pc)
        .with_file("app.pc", app_pc);
    let mut g_app = PcGraph::load("app.pc", &loader2).expect("load app");
    // Mark `kit.pc` as already emitted in the same module so `app.pc` references `KitPill` without duplicating it.
    let swift_opts = paperclip_native::SwiftUiOptions {
        emit_previews: false,
        emit_runtime_shim: false,
        ..Default::default()
    };
    let runtime_swift = paperclip_native::swift_paperclip_runtime();
    let kit_swift = paperclip_native::compile_swiftui_with_options(&g_kit, &swift_opts).expect("kit swift");
    assert!(
        !kit_swift.swift.contains("struct PaperclipStylePatch"),
        "emit_runtime_shim: false must omit inline PaperclipStylePatch"
    );
    // Simulate a second file in the same Swift module (`kit.pc` + `standalone_card.pc` + `PaperclipRuntime.swift`)
    let card_pc = r##"
target any
public component InfoCard {
  render div box {
    style { padding: 10px; background: #111827; color: #ffffff }
    text "Hello"
  }
}
"##;
    let loader3 = MemoryFileLoader::default().with_file("card.pc", card_pc);
    let g_card = PcGraph::load("card.pc", &loader3).expect("load card");
    let card_swift = paperclip_native::compile_swiftui_with_options(&g_card, &swift_opts).expect("card swift");
    assert!(!card_swift.swift.contains("struct PaperclipStylePatch"));

    #[cfg(target_os = "macos")]
    {
        let tmp_dir = std::env::temp_dir().join("paperclip_multifile_swift_module_check");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let f_rt = tmp_dir.join("PaperclipRuntime.swift");
        let f_kit = tmp_dir.join("Kit.swift");
        let f_card = tmp_dir.join("Card.swift");
        std::fs::write(&f_rt, &runtime_swift).unwrap();
        std::fs::write(&f_kit, &kit_swift.swift).unwrap();
        std::fs::write(&f_card, &card_swift.swift).unwrap();
        let output = std::process::Command::new("swiftc")
            .args([
                "-typecheck",
                "-parse-as-library",
                f_rt.to_str().unwrap(),
                f_kit.to_str().unwrap(),
                f_card.to_str().unwrap(),
            ])
            .output()
            .expect("invoke multi-file swiftc");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        if !output.status.success() {
            panic!(
                "Multi-file Swift 6 module typecheck FAILED!\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    // Shared Compose runtime omits duplicates cleanly when `emit_runtime_shim: false`
    let kt_opts = paperclip_native::ComposeOptions {
        package: "com.acme.ui".to_string(),
        emit_runtime_shim: false,
        ..Default::default()
    };
    let kt_runtime = paperclip_native::compose_paperclip_runtime("com.acme.ui");
    let kt_kit = paperclip_native::compile_compose_with_options(&g_kit, &kt_opts).expect("kit kt");
    let kt_card = paperclip_native::compile_compose_with_options(&g_card, &kt_opts).expect("card kt");
    assert!(kt_runtime.contains("data class PaperclipStylePatch("));
    assert!(!kt_kit.kotlin.contains("data class PaperclipStylePatch("));
    assert!(!kt_card.kotlin.contains("data class PaperclipStylePatch("));
    let _ = &mut g_app;

    // 2. Duplicate leaf names (`header.title` + `footer.title`) align 1:1 in React TSX + pass strict `tsc`
    let dup_pc = r#"
target html

public component SplitCard {
  render div root {
    div header {
      h3 title { text "Top" }
    }
    div footer {
      span title { text "Bottom" }
    }
  }
}

public component SplitPage {
  render div page {
    SplitCard card() {
      override header.title { text "Overridden Top" }
      override footer.title { text "Overridden Bottom" }
    }
  }
}
"#;
    let dup_loader = MemoryFileLoader::default().with_file("split.pc", dup_pc);
    let dup_graph = PcGraph::load("split.pc", &dup_loader).expect("load split");
    let dup_html = lower_html_css(&dup_graph).expect("lower split");
    let dup_tsx = emit_react_tsx(&dup_html, "./split.pc.css");
    assert!(
        dup_tsx.contains("header_title?:")
            && dup_tsx.contains("footer_title?:")
            && dup_tsx.contains("header_title={{ ...{ children: \"Overridden Top\" }")
            && dup_tsx.contains("footer_title={{ ...{ children: \"Overridden Bottom\" }"),
        "expected disambiguated duplicate leaf props in React TSX:\n{dup_tsx}"
    );
    let ws = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let tsc_bin = ws.join("node_modules/.bin/tsc");
    let react_types = ws.join("libs/ui/node_modules/@types/react");
    if tsc_bin.exists() && react_types.exists() {
        let tmp_dir = ws.join("libs/rust/target/tmp-dup-leaf-tsc");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        std::fs::write(tmp_dir.join("split.pc.css"), &dup_html.css).unwrap();
        std::fs::write(tmp_dir.join("split.pc.tsx"), &dup_tsx).unwrap();
        std::fs::write(tmp_dir.join("css.d.ts"), "declare module \"*.css\";\n").unwrap();
        let rt = react_types.to_string_lossy();
        let tsconfig = format!(
            r#"{{
  "compilerOptions": {{
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "Bundler",
    "jsx": "react-jsx",
    "strict": true,
    "allowImportingTsExtensions": true,
    "noEmit": true,
    "skipLibCheck": true,
    "paths": {{
      "react": ["{rt}/index.d.ts"],
      "react/jsx-runtime": ["{rt}/jsx-runtime.d.ts"]
    }}
  }},
  "include": ["split.pc.tsx", "css.d.ts"]
}}"#
        );
        std::fs::write(tmp_dir.join("tsconfig.json"), tsconfig).unwrap();
        let tsc_out = std::process::Command::new(&tsc_bin)
            .args(["-p", tmp_dir.join("tsconfig.json").to_str().unwrap()])
            .output()
            .expect("run tsc on duplicate leaf props");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        if !tsc_out.status.success() {
            panic!(
                "Strict `tsc` FAILED on disambiguated duplicate leaf props!\n{}\n{}",
                String::from_utf8_lossy(&tsc_out.stdout),
                dup_tsx
            );
        }
    }

    // 3. Cross-target `<Mount>` forwards `override root { variant storm; lines: 200 }` into `MountedTarget`
    let skin_pc = r#"
target dotwork/skin
public component Currents {
  prop lines = 64
  variant mood = calm | storm
  render Skin root(temporal: "continuous") {
    Pass mainPass(kind: "wgsl", entry: "currents.wgsl")
  }
}
"#;
    let host_pc = r#"
target html
import "./currents.pc" as currents
public component HostPage {
  render div stage {
    currents.Currents backdrop(lines: 80) {
      override root {
        variant storm
        lines: 200
      }
    }
  }
}
"#;
    let mount_loader = MemoryFileLoader::default()
        .with_file("currents.pc", skin_pc)
        .with_file("host.pc", host_pc);
    let mount_graph = PcGraph::load("host.pc", &mount_loader).expect("load mount override graph");
    let mount_html = lower_html_css(&mount_graph).expect("lower mount override html");
    let mounted = match &mount_html.components[0].root {
        paperclip_html::HtmlNode::Element { children, .. } => &children[0],
        other => panic!("expected element root, got {other:?}"),
    };
    match mounted {
        paperclip_html::HtmlNode::MountedTarget { params, variants, .. } => {
            assert_eq!(params.get("lines"), Some(&serde_json::json!(200)));
            assert_eq!(params.get("mood"), Some(&serde_json::json!("storm")));
            assert_eq!(variants.get("storm"), Some(&true));
        }
        other => panic!("expected MountedTarget, got {other:?}"),
    }
}

#[test]
fn compile_swiftui_app_emits_buildable_swiftpm_ios_app_package() {
    let pc = r#"
target swiftui

/** @frame(x: 0, y: 0, width: 393, height: 852) */
public component HomeScreen {
  render VStack {
    style { width: 100%; height: 100%; padding: 20px; gap: 12px; background: #0b0e14 }
    Text {
      style { color: #f8fafc; fontSize: 26px; fontWeight: 700 }
      text "My Fitness App"
    }
  }
}

/** @frame(x: 440, y: 0, width: 393, height: 852) */
public component ActivityScreen {
  render VStack {
    style { width: 100%; height: 100%; padding: 20px; background: #0b0e14 }
    Text {
      style { color: #52ffd8; fontSize: 18px; fontWeight: 600 }
      text "Activity"
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("fitness-app/app.pc", pc);
    let graph = PcGraph::load("fitness-app/app.pc", &loader).expect("load swiftui app pc");
    let app = paperclip_native::compile_swiftui_app(&graph, "fitness-app/app.pc")
        .expect("compile_swiftui_app");
    assert_eq!(app.app_name, "FitnessApp");
    assert_eq!(app.files.len(), 4);
    assert_eq!(app.files[0].filename, "Package.swift");
    assert_eq!(app.files[1].filename, "Sources/FitnessApp/FitnessApp.swift");
    assert_eq!(app.files[2].filename, "Sources/FitnessApp/Views.swift");
    assert_eq!(app.files[3].filename, "README.md");
    assert!(app.files[1].code.contains("TabView {"));
    assert!(app.files[1].code.contains("HomeScreen()"));
    assert!(app.files[1].code.contains("ActivityScreen()"));

    #[cfg(target_os = "macos")]
    {
        let dir = std::env::temp_dir().join(format!(
            "dotwork-swiftpm-app-proof-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        for f in &app.files {
            let dest = dir.join(&f.filename);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(&dest, &f.code).unwrap();
        }
        let mut cmd = std::process::Command::new("swift");
        cmd.arg("build").current_dir(&dir);
        if std::env::var_os("DEVELOPER_DIR").is_none()
            && std::path::Path::new("/Applications/Xcode.app/Contents/Developer").is_dir()
        {
            cmd.env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer");
        }
        let out = cmd.output().expect("run swift build on exported SwiftUI app");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "exported SwiftUI App Package.swift failed `swift build`:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn comma_separated_font_stack_token_extracts_primary_family_on_native_targets() {
    let tokens = r#"
public token fontSans = "Geist", -apple-system, sans-serif
"#;
    let swift_view = r#"
target swiftui
import "./tokens.pc" as theme

public component Label {
  render Text root {
    style {
      fontFamily: theme.fontSans
      fontSize: 16px
    }
    text "Hello Geist"
  }
}
"#;
    let compose_view = r#"
target compose
import "./tokens.pc" as theme

public component Label {
  render Text root {
    style {
      font: { family: theme.fontSans, size: 16px }
    }
    text "Hello Geist"
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("label.pc", swift_view)
        .with_file("label_compose.pc", compose_view);
    let graph = PcGraph::load("label.pc", &loader).expect("load");
    let out = compile_swiftui(&graph).expect("compile swiftui");
    assert!(
        out.swift.contains(r#".custom("Geist""#),
        "expected primary font family `Geist` extracted from Expr::Comma in SwiftUI:\n{}",
        out.swift
    );
    let compose_graph = PcGraph::load("label_compose.pc", &loader).expect("load compose");
    let compose_out = compile_compose(&compose_graph).expect("compile compose");
    assert!(
        compose_out.kotlin.contains("Geist"),
        "expected primary font family `Geist` extracted from Expr::Comma in Compose:\n{}",
        compose_out.kotlin
    );
}

#[test]
fn t63_compose_native_m3_chrome_semantic_icons_and_reduced_motion_query_parity() {
    let tokens = r#"
public token surface = oklch(0.18 0.02 260)
public token accent = oklch(0.66 0.21 265)
public token ink = #f8fafc
public token starIcon = icon(sf: "star.fill", material: "star")
public token radius = continuous(16px)
"#;
    let screen = r#"
target compose
import "./tokens.pc" as t

public component ExploreScreen {
  prop sheetOpen: boolean = false
  variant calm trigger { system.reducedMotion == true }

  render Column root {
    style {
      background: t.surface
    }
    TopAppBar header(title: "Explore") {
      style {
        background: t.surface
        color: t.ink
      }
    }
    LazyColumn feed {
      style {
        gap: 12px
      }
      Row itemRow {
        style {
          gap: 8px
        }
        Icon star(name: t.starIcon, contentDescription: "Featured") {
          style {
            color: t.accent
          }
        }
        Text {
          text "Featured"
        }
      }
    }
    NavigationBar tabs {
      NavigationBarItem homeTab(selected: true, icon: icon(sf: "house.fill", material: "home"), label: "Home")
    }
    ModalBottomSheet details {
      style {
        background: t.surface
        borderRadius: t.radius
      }
      Text {
        text "Details"
      }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("screen.pc", screen);
    let graph = PcGraph::load("screen.pc", &loader).expect("load compose screen");
    let mut reg = TargetSchemaRegistry::default();
    reg.register(compose_schema());
    let diags = validate_graph(&graph, &reg);
    assert!(
        diags.iter().all(|d| d.severity != DiagnosticSeverity::Error),
        "unexpected compose diagnostics: {diags:#?}"
    );
    let out = compile_compose(&graph).expect("compile compose");
    let kt = &out.kotlin;
    assert!(kt.contains("@OptIn(ExperimentalMaterial3Api::class)"), "{kt}");
    assert!(
        kt.contains("TopAppBar(")
            && kt.contains("TopAppBarDefaults.topAppBarColors(containerColor =")
            && kt.contains("titleContentColor ="),
        "expected TopAppBar with containerColor and titleContentColor:\n{kt}"
    );
    // M3 chrome that owns `containerColor` must NOT also emit outer `.background(...)` on modifier
    for line in kt.lines() {
        if line.contains("TopAppBar(") || line.contains("ModalBottomSheet(") {
            assert!(
                !line.contains(".background("),
                "M3 surface element must not emit redundant outer .background(): {line}"
            );
        }
    }
    assert!(
        kt.contains("LazyColumn(")
            && kt.contains("verticalArrangement = Arrangement.spacedBy(12.dp)")
            && kt.contains("item {"),
        "expected LazyColumn with Arrangement.spacedBy(12.dp):\n{kt}"
    );
    assert!(
        kt.contains("Row(")
            && kt.contains("horizontalArrangement = Arrangement.spacedBy(8.dp)"),
        "expected native Row with horizontalArrangement = Arrangement.spacedBy(8.dp):\n{kt}"
    );
    assert!(
        !kt.contains("Column(modifier = Modifier) {\n"),
        "expected direct Text(...) emission without redundant wrapper Column:\n{kt}"
    );
    assert!(
        kt.contains("Icons.Rounded.Star")
            && kt.contains("androidx.compose.material.icons.rounded.Star")
            && kt.contains("tint = ThemeTokens.accent"),
        "expected Icon with Icons.Rounded.Star and tint:\n{kt}"
    );
    assert!(
        kt.contains("onHomeTabClick: (() -> Unit)? = null")
            && kt.contains("NavigationBar(")
            && kt.contains("NavigationBarItem(")
            && kt.contains("onClick = { onHomeTabClick?.invoke() }")
            && kt.contains("Icons.Rounded.Home"),
        "expected NavigationBarItem wired to onHomeTabClick:\n{kt}"
    );
    assert!(
        kt.contains("onDetailsDismiss: (() -> Unit)? = null")
            && kt.contains("ModalBottomSheet(onDismissRequest = { onDetailsDismiss?.invoke() }")
            && kt.contains("shape = RoundedCornerShape(")
            && kt.contains("ThemeTokens.radius")
            && kt.contains("containerColor =")
            && kt.contains("ThemeTokens.surface"),
        "expected ModalBottomSheet wired to onDetailsDismiss, shape, and containerColor:\n{kt}"
    );
    assert!(kt.contains("Settings.Global.ANIMATOR_DURATION_SCALE") && kt.contains("val calm = _pcReduceMotion"), "{kt}");
}

#[test]
fn multi_named_slots_compile_and_pass_real_swift6_typecheck() {
    let pc_src = r#"
target swiftui

public component DialogShell {
  prop title: string = "Confirm"
  render VStack root {
    slot header {
      Text { text title }
    }
    slot body {
      Text { text "Default body" }
    }
    slot footer {
      Text { text "Cancel" }
    }
    slot children {
      Text { text "Extra" }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("dialog.pc", pc_src);
    let graph = PcGraph::load("dialog.pc", &loader).expect("load multi-slot pc");
    let swift = compile_swiftui(&graph).expect("compile SwiftUI").swift;

    let full_swift = format!(
        "{swift}\n\nstruct MultiSlotHostConsumer: View {{\n    var body: some View {{\n        VStack {{\n            DialogShell()\n            DialogShell(\n                title: \"Delete Item\",\n                header: {{ Text(\"Custom Header\") }},\n                bodyContent: {{ Text(\"Custom Body\") }},\n                footer: {{ Text(\"Delete\") }}\n            ) {{\n                Text(\"Trailing children slot\")\n            }}\n        }}\n    }}\n}}\n"
    );

    let sdk_out = Command::new("xcrun").args(["--show-sdk-path"]).output();
    if let Ok(sdk) = sdk_out {
        if sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
            let tmp_swift = std::env::temp_dir().join("paperclip_multi_slot_swift6_check.swift");
            std::fs::write(&tmp_swift, &full_swift).expect("write temp swift file");
            let output = Command::new("swiftc")
                .args([
                    "-typecheck",
                    "-swift-version",
                    "6",
                    "-sdk",
                    &sdk_path,
                    tmp_swift.to_str().unwrap(),
                ])
                .output()
                .expect("run swiftc");
            assert!(
                output.status.success(),
                "real Swift 6 swiftc -typecheck failed on multi-slot component:\n{}\n--- GENERATED ---\n{}",
                String::from_utf8_lossy(&output.stderr),
                full_swift
            );
        }
    }
}

#[test]
fn swift_and_compose_forward_parent_props_and_boolean_variants_not_identifier_strings() {
    let pc_src = r#"
target any

public component TypeLabel {
  prop value: string = ""
  variant strongInk
  render span root {
    style { fontSize: 13px }
    style variant strongInk { fontWeight: 600 }
    text value
  }
}

public component TopChrome {
  prop chatName: string = "Folder moves"
  variant emphasized
  render div root {
    TypeLabel(value: chatName, strongInk: emphasized)
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("chrome.pc", pc_src);
    let graph = PcGraph::load("chrome.pc", &loader).expect("load chrome.pc");

    let swift = compile_swiftui(&graph).expect("compile SwiftUI").swift;
    assert!(
        swift.contains("TypeLabel(value: chatName, strongInk: emphasized)"),
        "SwiftUI must forward parent prop & variant identifiers, not string literals:\n{swift}"
    );
    assert!(
        !swift.contains("value: \"chatName\""),
        "SwiftUI leaked identifier string literal:\n{swift}"
    );

    let kt = compile_compose(&graph).expect("compile Compose").kotlin;
    assert!(
        kt.contains("TypeLabel(value = chatName, strongInk = emphasized)"),
        "Compose must forward parent prop & variant identifiers, not string literals:\n{kt}"
    );
    assert!(
        !kt.contains("value = \"chatName\""),
        "Compose leaked identifier string literal:\n{kt}"
    );
}
