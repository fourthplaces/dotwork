use paperclip::{MemoryFileLoader, PcGraph, TargetSchemaRegistry, validate_graph};
use paperclip_native::{compile_compose, compile_swiftui, compose_schema, swiftui_schema};
use std::process::Command;

#[test]
fn swiftui_emits_exported_public_styles_and_slot_ambient_and_global_styles() {
    let src = r#"
target swiftui

public style cardChrome {
  background: #ffffff
  borderRadius: 12px
  padding: 16px
  height: prefer(100dvh, fallback: 640px)
  borderWidth: hairline
}

public style glassChrome {
  background: glass(fallback: #ffffff)
  borderRadius: 14px
}

public component Surface {
  variant open trigger { open }
  transition enter -> open { duration: 0.18s; easing: easeOut }
  render VStack {
    style variant enter {
      opacity: 0
      offsetY: 6px
      scale: 0.96
    }
    slot children {
      style {
        color: #111827
        fontSize: 15px
        fontWeight: 600
      }
      style global "Button" {
        background: #2563eb
        buttonStyle: borderedProminent
      }
      style global "TextField" {
        textFieldStyle: roundedBorder
      }
      style global "Toggle" {
        color: #10b981
        toggleStyle: switch
      }
      style global "Label" {
        labelStyle: titleAndIcon
      }
      style global "Picker" {
        pickerStyle: segmented
      }
      style global "List" {
        listStyle: plain
        background: transparent
      }
      style global "ProgressView" {
        color: #6366f1
        progressViewStyle: linear
      }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("surface.pc", src);
    let graph = PcGraph::load("surface.pc", &loader).expect("load swiftui graph");
    let mut reg = TargetSchemaRegistry::new();
    reg.register(swiftui_schema());
    let diags = validate_graph(&graph, &reg);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d.severity == paperclip::DiagnosticSeverity::Error)
        .collect();
    assert!(errors.is_empty(), "expected zero errors: {errors:#?}");

    let out = compile_swiftui(&graph).expect("compile swiftui");
    assert!(
        out.swift.contains("public enum SurfaceStyles")
            && out.swift.contains("public static let cardChrome = PaperclipStylePatch(")
            && out.swift.contains("height: CGFloat(640)"),
        "expected exported SurfaceStyles.cardChrome with prefer(..., fallback: 640px) -> CGFloat(640):\n{}",
        out.swift
    );
    let styles_enum = out
        .swift
        .split("public enum SurfaceStyles")
        .nth(1)
        .unwrap_or("")
        .split('}')
        .next()
        .unwrap_or("");
    assert!(
        !styles_enum.contains("_pcDisplayScale") && !styles_enum.contains("Color.clear"),
        "static PaperclipStylePatch must not reference _pcDisplayScale or bogus Color.clear for glass:\n{styles_enum}"
    );
    assert!(
        out.swift.contains("func paperclipStyle(_ styles: PaperclipStylePatch?...) -> some View"),
        "expected View.paperclipStyle helper:\n{}",
        out.swift
    );
    for expected in [
        ".foregroundStyle(",
        ".font(.system(size: 15, weight: .semibold))",
        ".tint(",
        ".buttonStyle(.borderedProminent)",
        ".textFieldStyle(.roundedBorder)",
        ".toggleStyle(.switch)",
        ".labelStyle(.titleAndIcon)",
        ".pickerStyle(.segmented)",
        ".listStyle(.plain)",
        ".scrollContentBackground(.hidden)",
        ".progressViewStyle(.linear)",
        "@Environment(\\.accessibilityReduceMotion) private var _pcReduceMotion",
        ".transition(_pcReduceMotion ? AnyTransition.opacity : AnyTransition.opacity.combined(with: AnyTransition.scale(scale: CGFloat(0.96))).combined(with: AnyTransition.offset(x: CGFloat(0.0), y: CGFloat(6.0))))",
    ] {
        assert!(
            out.swift.contains(expected),
            "expected SwiftUI modifier `{expected}`:\n{}",
            out.swift
        );
    }

    // Real macOS `swiftc -typecheck` verification when Xcode / swiftc is installed!
    #[cfg(target_os = "macos")]
    {
        let swiftc_ok = Command::new("xcrun")
            .env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
            .args(["--find", "swiftc"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if swiftc_ok {
            let tmp = std::env::temp_dir().join(format!(
                "pc_swift_dev_unblock_{}.swift",
                std::process::id()
            ));
            let caller = format!(
                "{}\n\nstruct CallerCheckView: View {{\n    var body: some View {{\n        Surface {{\n            Text(\"Hi\")\n        }}\n        .paperclipStyle(SurfaceStyles.cardChrome, SurfaceStyles.glassChrome)\n    }}\n}}\n",
                out.swift
            );
            std::fs::write(&tmp, caller).expect("write temp swift file");
            let sdk = Command::new("xcrun")
                .env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
                .args(["--show-sdk-path"])
                .output()
                .expect("xcrun --show-sdk-path");
            let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
            let tc = Command::new("xcrun")
                .env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
                .args([
                    "swiftc",
                    "-typecheck",
                    "-sdk",
                    &sdk_path,
                    "-target",
                    "arm64-apple-macos15.0",
                    tmp.to_str().unwrap(),
                ])
                .output()
                .expect("run swiftc -typecheck");
            let _ = std::fs::remove_file(&tmp);
            assert!(
                tc.status.success(),
                "swiftc -typecheck failed on generated SwiftUI output!\nstderr:\n{}",
                String::from_utf8_lossy(&tc.stderr)
            );
        }
    }
}

#[test]
fn compose_emits_exported_public_styles_and_slot_composition_locals() {
    let src = r#"
target compose

public style pillBadge {
  background: #eff6ff
  borderRadius: 999px
  padding: 8px
  height: prefer(100dvh, fallback: 48px)
}

public component CardHost {
  render Column {
    slot children {
      style {
        color: #0f172a
        fontSize: 14px
        lineHeight: 20px
      }
      style global "Text" {
        color: #1d4ed8
      }
      style global "Link" {
        color: #7c3aed
        textDecoration: underline
      }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("card.pc", src);
    let graph = PcGraph::load("card.pc", &loader).expect("load compose graph");
    let mut reg = TargetSchemaRegistry::new();
    reg.register(compose_schema());
    let diags = validate_graph(&graph, &reg);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d.severity == paperclip::DiagnosticSeverity::Error)
        .collect();
    assert!(errors.is_empty(), "expected zero errors: {errors:#?}");

    let out = compile_compose(&graph).expect("compile compose");
    assert!(
        out.kotlin.contains("object CardStyles")
            && out.kotlin.contains("val pillBadge: PaperclipStylePatch = PaperclipStylePatch(")
            && out.kotlin.contains("height = 48.dp"),
        "expected exported CardStyles.pillBadge with prefer(..., fallback: 48px) -> 48.dp:\n{}",
        out.kotlin
    );
    assert!(
        out.kotlin.contains("fun Modifier.paperclipStyle(vararg styles: PaperclipStylePatch?): Modifier"),
        "expected Modifier.paperclipStyle helper:\n{}",
        out.kotlin
    );
    assert!(
        out.kotlin.contains("CompositionLocalProvider(")
            && out.kotlin.contains("LocalContentColor provides")
            && out.kotlin.contains("LocalTextStyle provides")
            && out.kotlin.contains("lineHeight = 20.sp")
            && out.kotlin.contains("TextDecoration.Underline")
            && out.kotlin.contains("MaterialTheme(colorScheme = MaterialTheme.colorScheme.copy(primary ="),
        "expected slot ambient/Text/Link Compose providers:\n{}",
        out.kotlin
    );
}

#[test]
fn native_target_schemas_reject_raw_css_selectors_in_style_global() {
    let bad_swift = r#"
target swiftui
public component Bad {
  render VStack {
    slot children {
      style global "a, h2" { color: #ff0000 }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("bad.pc", bad_swift);
    let graph = PcGraph::load("bad.pc", &loader).unwrap();
    let mut reg = TargetSchemaRegistry::new();
    reg.register(swiftui_schema());
    let diags = validate_graph(&graph, &reg);
    assert!(
        diags
            .iter()
            .any(|d| d.code == "pc.unsupported_global_style_target"),
        "expected SwiftUI global target validation error, got: {diags:#?}"
    );
}
