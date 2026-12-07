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
        .join("libs/ui/src/studio-ui.dotproj/pc/typed-showcase.pc");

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
