use std::process::Command;

use paperclip::schema::TargetSchemaRegistry;
use paperclip::semantic::{MemoryFileLoader, PcGraph};
use paperclip::{validate_graph, DiagnosticSeverity};
use paperclip_native::{compile_swiftui, swiftui_schema};

#[test]
fn ios_zero_webbyness_oklch_env_theming_and_controls_typecheck_on_macos_and_ios26_simulator() {
    let tokens = r#"
public variant dark
public variant sage
public variant cobalt
public variant block

public token ground = oklch(0.985 0.004 85)
public token blockBg = oklch(0.94 0.005 85)
public token well = oklch(0.93 0.005 85)
public token blockWell = oklch(0.88 0.005 85)
public token field = oklch(0.93 0.005 85)
public token blockField = oklch(0.996 0.002 85)
public token fill = oklch(0.93 0.005 85)
public token blockFill = oklch(0.88 0.005 85)
public token text = oklch(0.21 0.008 60)
public token textSecondary = oklch(0.42 0.008 60)
public token borderSubtle = oklch(0.87 0.006 85)
public token blockBorder = oklch(0.82 0.006 85)
public token borderStrong = oklch(0.71 0.006 85)
public token accent = oklch(0.56 0.14 48)
public token overlay = oklch(0.995 0.002 85)
public token radiusMd = continuous(14px)
public token radiusPill = 9999px
public token filterIcon = icon(sf: "line.3.horizontal.decrease", material: "tune")

token variant dark {
  ground: oklch(0.18 0.006 60)
  blockBg: oklch(0.24 0.006 60)
  well: oklch(0.14 0.006 60)
  blockWell: oklch(0.14 0.006 60)
  field: oklch(0.14 0.006 60)
  blockField: oklch(0.30 0.006 60)
  fill: oklch(0.28 0.006 60)
  blockFill: oklch(0.28 0.006 60)
  text: oklch(0.96 0.004 85)
  textSecondary: oklch(0.74 0.006 85)
  borderSubtle: oklch(0.30 0.006 60)
  blockBorder: oklch(0.30 0.006 60)
  borderStrong: oklch(0.51 0.006 60)
  accent: oklch(0.78 0.13 58)
  overlay: oklch(0.32 0.006 60)
}

token variant sage {
  ground: oklch(0.975 0.012 145)
  blockBg: oklch(0.935 0.014 145)
}

token variant cobalt {
  accent: oklch(0.55 0.18 255)
}

token variant block {
  well: blockWell
  fill: blockFill
  field: blockField
  borderSubtle: blockBorder
}
"#;

    let props = r#"
public type PrismChipProps = {
  label: string,
  count: int,
  selected?: bool,
}
"#;

    let ios = r##"
target swiftui

import "./tokens.pc" as t
import "./props.pc" as api

public component PrismChip implements api.PrismChipProps {
  prop label: string = "Filters"
  prop count: int = 3
  variant selected

  render Button(buttonStyle: "plain", controlSize: "small", tint: t.accent, sensoryFeedback: "selection", feedbackTrigger: selected) {
    style {
      hitTarget: 44px
    }
    HStack {
      style {
        gap: 6px
        padding: 8px 14px
        background: t.fill
        borderRadius: t.radiusPill
        contrastEdge: t.borderStrong
      }
      Image(systemName: t.filterIcon)
      Text {
        style {
          textStyle: footnote
          fontWeight: 600
          color: t.text
        }
        text label
      }
      Text {
        style {
          textStyle: caption
          fontVariantNumeric: tabular-nums
          contentTransition: numericText
          color: t.accent
        }
        text "3"
      }
    }
  }
}

public component PrismPhoneBench {
  prop query: string = ""
  prop onlySaved: bool = true
  prop threshold: number = 0.65
  prop sortBy: string = "Recent"

  render TabView {
    NavigationStack(navigationTitle: "Feed", navigationBarTitleDisplayMode: "large", tabTitle: "Feed", tabIcon: "newspaper") {
      List(listStyle: "insetGrouped", scrollDismissesKeyboard: "interactively") {
        Section(header: "Filters") {
          VStack(surface: "block") {
            style {
              padding: 16px
              gap: 12px
              background: t.blockBg
              borderRadius: t.radiusMd
              borderColor: t.borderSubtle
              borderWidth: hairline
              contrastEdge: t.borderStrong
            }
            TextField(placeholder: "Ask or filter stories...", text: query, submitLabel: "search") {
              style {
                padding: 10px 12px
                background: t.field
                borderRadius: concentric(28px, 16px)
              }
            }
            Toggle(label: "Saved only", isOn: onlySaved, tint: t.accent)
            Slider(value: threshold, min: 0, max: 1, tint: t.accent)
            Picker(label: "Sort", selection: sortBy, pickerStyle: "segmented")
            Menu(label: "More", systemImage: "ellipsis.circle") {
              Label(title: "Export", systemImage: "square.and.arrow.up")
            }
            PrismChip(label: "Active", count: 3, selected: true)
          }
        }
      }
    }

    VStack(tabTitle: "Ask", tabIcon: "sparkles") {
      style {
        padding: 16px
        gap: 12px
        background: glass(fallback: t.overlay)
        borderRadius: continuous(20px)
      }
      Text {
        style {
          textStyle: "title2"
          fontDesign: "serif"
          color: t.text
        }
        text "Ask Prism"
      }
      DotworkView(bundle: "agent-thinking", accentRole: "#b65a18", groundRole: "#fbfaf8") {
        style {
          height: 120px
          borderRadius: continuous(14px)
        }
      }
    }
  }
}
"##;

    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("props.pc", props)
        .with_file("ios.pc", ios);
    let graph = PcGraph::load("ios.pc", &loader).expect("load ios graph");

    let mut reg = TargetSchemaRegistry::default();
    reg.register(swiftui_schema());
    let diags = validate_graph(&graph, &reg);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .collect();
    assert!(errors.is_empty(), "expected zero schema/contract errors, got: {errors:#?}");

    let out = compile_swiftui(&graph).expect("compile SwiftUI");
    let swift = &out.swift;

    // Verify Layer 1 + Layer 2 + Zero-Webbyness assertions
    assert!(swift.contains("Color(.displayP3,"), "expected Display P3 OKLCH color:\n{swift}");
    assert!(!swift.contains("Color.clear.glassEffect") || swift.contains("#available(iOS 26.0, *)"), "expected iOS 26 availability guard");
    assert!(swift.contains("public struct ThemeValues: Equatable, Sendable"), "expected reactive @Environment ThemeValues:\n{swift}");
    assert!(swift.contains("func withSurface(_ surface: String)"), "expected contextual surface remapping:\n{swift}");
    assert!(swift.contains("t.well = t.blockWell") && swift.contains("t.field = t.blockField"), "expected surfaces.block token remapping:\n{swift}");
    assert!(swift.contains("style: .continuous"), "expected Apple continuous squircle:\n{swift}");
    assert!(swift.contains(".clipShape(Capsule())"), "expected Capsule() for pill radius:\n{swift}");
    assert!(swift.contains("1.0 / _pcDisplayScale"), "expected Retina hairline border:\n{swift}");
    assert!(swift.contains("_pcContrast == .increased"), "expected Increased Contrast edge:\n{swift}");
    assert!(swift.contains(".font(.footnote)") && swift.contains(".font(.title2)") && swift.contains(".fontDesign(.serif)"), "expected Dynamic Type + serif design:\n{swift}");
    assert!(swift.contains(".monospacedDigit()") && swift.contains(".contentTransition(.numericText())"), "expected tabular numeric transition:\n{swift}");
    assert!(swift.contains("NavigationStack") && swift.contains("TabView") && swift.contains("List") && swift.contains(".listStyle(.insetGrouped)"), "expected real SwiftUI 6 chrome:\n{swift}");
    assert!(swift.contains("Button(") && swift.contains("Toggle(") && swift.contains("Slider(") && swift.contains("Picker(") && swift.contains("Menu(") && swift.contains("TextField("), "expected real SwiftUI controls:\n{swift}");
    assert!(swift.contains(".sensoryFeedback(.selection"), "expected sensoryFeedback haptics:\n{swift}");
    assert!(swift.contains(".paperclipSurface(\"block\")"), "expected reactive surface modifier:\n{swift}");
    assert!(swift.contains("Image(systemName: _pcEnvTheme.filterIcon)"), "expected SF Symbol from semantic icon token:\n{swift}");
    assert!(swift.contains(".calm(_pcReduceMotion)"), "expected reduced-motion calm binding on DotworkView:\n{swift}");

    // Wrap with a minimal DotworkView stub so bare `swiftc -typecheck` checks EVERY generated Swift 6 line!
    let stub = r#"
public struct DotworkView: View {
    public init(_ name: String) {}
    public func role(_ name: String, _ hex: String) -> DotworkView { self }
    public func calm(_ enabled: Bool) -> DotworkView { self }
    public var body: some View { Color.clear }
}
"#;
    let check_src = format!("{swift}\n{stub}\n");

    // 1. Real macOS Swift 6 typecheck (validates Studio macOS live-stream compatibility!)
    if let Ok(sdk) = Command::new("xcrun").args(["--show-sdk-path"]).output() {
        if sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
            let tmp = std::env::temp_dir().join("paperclip_t53_macos_check.swift");
            std::fs::write(&tmp, &check_src).unwrap();
            let res = Command::new("swiftc")
                .args(["-typecheck", "-swift-version", "6", "-sdk", &sdk_path, tmp.to_str().unwrap()])
                .output()
                .expect("run macOS swiftc");
            let _ = std::fs::remove_file(&tmp);
            assert!(
                res.status.success(),
                "macOS Swift 6 typecheck FAILED:\n{}\n--- generated ---\n{}",
                String::from_utf8_lossy(&res.stderr),
                check_src
            );
        }
    }

    // 2. Real iOS Simulator Swift 6 typecheck (validates `#if os(iOS)` + iOS 26 `.glassEffect()` + `.insetGrouped`!)
    if let Ok(ios_sdk) = Command::new("xcrun")
        .env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
        .args(["--sdk", "iphonesimulator", "--show-sdk-path"])
        .output()
    {
        if ios_sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&ios_sdk.stdout).trim().to_string();
            let tmp = std::env::temp_dir().join("paperclip_t53_ios_sim_check.swift");
            std::fs::write(&tmp, &check_src).unwrap();
            let res = Command::new("xcrun")
                .env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
                .args([
                    "--sdk",
                    "iphonesimulator",
                    "swiftc",
                    "-typecheck",
                    "-swift-version",
                    "6",
                    "-target",
                    "arm64-apple-ios17.0-simulator",
                    "-sdk",
                    &sdk_path,
                    tmp.to_str().unwrap(),
                ])
                .output()
                .expect("run iOS simulator swiftc");
            let _ = std::fs::remove_file(&tmp);
            assert!(
                res.status.success(),
                "iOS Simulator Swift 6 typecheck FAILED:\n{}\n--- generated ---\n{}",
                String::from_utf8_lossy(&res.stderr),
                check_src
            );
        }
    }
}

#[test]
fn real_prism_phone_example_passes_contracts_web_parity_and_ios26_simulator_typecheck() {
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use paperclip::ContractTargetStatus;
    use paperclip_html::css::lower_html_css;
    use paperclip_html::html_target_schema;

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let ios_pc = repo_root.join("examples/prism-phone/pc/ios/app.pc");
    let web_pc = repo_root.join("examples/prism-phone/pc/web/app.pc");
    let controller_swift = repo_root.join("examples/prism-phone/pc/ios/PrismPhoneController.swift");

    let mut reg = TargetSchemaRegistry::default();
    reg.register(swiftui_schema());
    reg.register(html_target_schema());

    // 1. Validate iOS specialization against shared contracts + SwiftUI 6 schema
    let ios_graph = PcGraph::load_fs(&ios_pc).expect("load prism-phone ios/app.pc");
    let ios_diags = validate_graph(&ios_graph, &reg);
    let ios_errors: Vec<_> = ios_diags
        .iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .collect();
    assert!(ios_errors.is_empty(), "prism-phone iOS errors: {ios_errors:#?}");

    // 2. Validate Web specialization against the EXACT SAME shared contracts + tokens
    let web_graph = PcGraph::load_fs(&web_pc).expect("load prism-phone web/app.pc");
    let web_diags = validate_graph(&web_graph, &reg);
    let web_errors: Vec<_> = web_diags
        .iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .collect();
    assert!(web_errors.is_empty(), "prism-phone Web errors: {web_errors:#?}");

    // 3. Verify Layer 2 coverage across ios / html / mobile-web
    let mut combined = ios_graph.clone();
    for (k, v) in web_graph.documents.clone() {
        combined.documents.entry(k).or_insert(v);
    }
    let mut fallbacks = BTreeMap::new();
    fallbacks.insert("swiftui".to_string(), vec![]);
    fallbacks.insert("html".to_string(), vec![]);
    fallbacks.insert("mobile-web".to_string(), vec!["html".to_string()]);
    let cov = combined.check_contract_coverage(&fallbacks);
    assert_eq!(cov.len(), 5, "expected 5 shared Prism Phone contracts");
    for entry in &cov {
        assert!(matches!(entry.targets.get("swiftui"), Some(ContractTargetStatus::Implemented { .. })));
        assert!(matches!(entry.targets.get("html"), Some(ContractTargetStatus::Implemented { .. })));
        assert!(matches!(
            entry.targets.get("mobile-web"),
            Some(ContractTargetStatus::InheritedFallback { from_target, .. }) if from_target == "html"
        ));
    }

    // 4. Verify Web Layer 1 fallback output (OKLCH, @property, squircle, glass + reduced transparency, contrast, universal viewport + container queries, mode: t.block)
    let web_out = lower_html_css(&web_graph).expect("lower prism-phone web");
    assert!(web_out.css.contains("oklch("), "expected OKLCH in Web CSS");
    assert!(web_out.css.contains("corner-shape: superellipse(1.3);"), "expected CSS Borders 4 squircle fallback in Web CSS");
    assert!(web_out.css.contains("@media (prefers-reduced-transparency: reduce)"), "expected reduced transparency fallback");
    assert!(web_out.css.contains("@media (prefers-contrast: more)"), "expected portable highContrast media rule");
    assert!(web_out.css.contains("@media (width < 640px)"), "expected universal viewport.width < 640px media rule from tokens.pc");
    assert!(web_out.css.contains("@container (width < 360px)"), "expected universal container.width < 360px rule on FeedStoryCard");
    assert!(web_out.css.contains("[data-pc-variant~=\"block\"]"), "expected surfaces.block CSS token remapping");
    assert!(
        web_out.property_rules.iter().any(|r| r.contains("syntax: \"<color>\""))
            && web_out.property_rules.iter().any(|r| r.contains("syntax: \"<length>\"")),
        "expected CSS @property rules for typed Prism color & length tokens"
    );
    let web_tsx = paperclip_html::css::emit_react_tsx(&web_out, "./app.pc.css");
    assert!(
        web_tsx.contains("data-pc-variant") && web_tsx.contains("block"),
        "expected typed `mode: t.block` to emit data-pc-variant=\"block\" in Web TSX:\n{web_tsx}"
    );
    assert!(
        !web_tsx.contains("mode=") && !web_tsx.contains("surface=\"block\""),
        "typed `mode` must lower to `data-pc-variant`, not leak as invalid HTML attr:\n{web_tsx}"
    );

    // 5. Compile iOS SwiftUI + interactive PrismPhoneController.swift + PrismMarkerView.swift against BOTH macOS & iOS 26.5 Simulator!
    let swift_out = compile_swiftui(&ios_graph).expect("compile prism-phone SwiftUI");
    let ctrl_src = std::fs::read_to_string(&controller_swift).expect("read PrismPhoneController.swift");
    let ctrl_body = ctrl_src.replace("import SwiftUI\n", "");
    let marker_swift = repo_root.join("examples/prism-phone/pc/ios/PrismMarkerView.swift");
    let marker_src = std::fs::read_to_string(&marker_swift).expect("read PrismMarkerView.swift");
    let marker_body = marker_src.replace("import SwiftUI\n", "");
    let dotwork_stub = r##"
#if !canImport(DotworkPlayer)
public struct DotworkView: View {
    public init(_ name: String) {}
    public func role(_ name: String, _ hex: String) -> DotworkView { self }
    public func calm(_ enabled: Bool) -> DotworkView { self }
    public var body: some View { Color.clear }
}
#endif
"##;
    let combined_swift = format!("{}\n{}\n{}\n{}\n", swift_out.swift, dotwork_stub, marker_body, ctrl_body);

    // macOS Swift 6 typecheck (Studio live stream host)
    if let Ok(sdk) = Command::new("xcrun").args(["--show-sdk-path"]).output() {
        if sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
            let tmp = std::env::temp_dir().join("prism_phone_macos_check.swift");
            std::fs::write(&tmp, &combined_swift).unwrap();
            let res = Command::new("swiftc")
                .args(["-typecheck", "-swift-version", "6", "-sdk", &sdk_path, tmp.to_str().unwrap()])
                .output()
                .expect("run macOS swiftc");
            let _ = std::fs::remove_file(&tmp);
            assert!(
                res.status.success(),
                "PrismPhone macOS Swift 6 typecheck FAILED:\n{}",
                String::from_utf8_lossy(&res.stderr)
            );
        }
    }

    // Real iOS Simulator Swift 6 typecheck (`iPhoneSimulator26.5.sdk`)
    if let Ok(ios_sdk) = Command::new("xcrun")
        .env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
        .args(["--sdk", "iphonesimulator", "--show-sdk-path"])
        .output()
    {
        if ios_sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&ios_sdk.stdout).trim().to_string();
            let tmp = std::env::temp_dir().join("prism_phone_ios_sim_check.swift");
            std::fs::write(&tmp, &combined_swift).unwrap();
            let res = Command::new("xcrun")
                .env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
                .args([
                    "--sdk",
                    "iphonesimulator",
                    "swiftc",
                    "-typecheck",
                    "-swift-version",
                    "6",
                    "-target",
                    "arm64-apple-ios17.0-simulator",
                    "-sdk",
                    &sdk_path,
                    tmp.to_str().unwrap(),
                ])
                .output()
                .expect("run iOS simulator swiftc");
            let _ = std::fs::remove_file(&tmp);
            assert!(
                res.status.success(),
                "PrismPhone iOS Simulator Swift 6 typecheck FAILED:\n{}",
                String::from_utf8_lossy(&res.stderr)
            );
        }
    }
}

#[test]
fn adversarial_leaks_strict_native_mixins_reactive_glass_oklch_and_288_theme_runtime_execution() {
    use std::path::PathBuf;
    use paperclip_native::{compile_compose, compile_swiftui_with_options, SwiftUiOptions};

    // 1. Strict zero-fake-native: raw HTML `<div>` inside `target swiftui` MUST error, never silently emit VStack!
    let fake_native = r#"
target swiftui
public component AccidentalWeb {
  render div {
    span { text "leaked html" }
  }
}
"#;
    let g_bad = PcGraph::load(
        "bad.pc",
        &MemoryFileLoader::default().with_file("bad.pc", fake_native),
    )
    .unwrap();
    let err = compile_swiftui(&g_bad).expect_err("target swiftui with raw <div> must fail");
    assert!(
        err.contains("zero fake-native fallback policy") && err.contains("<div>"),
        "unexpected strict error: {err}"
    );

    // Also strict_native: true rejects raw HTML even on untargeted/html files
    let g_html = PcGraph::load(
        "web.pc",
        &MemoryFileLoader::default().with_file("web.pc", "public component C { render div { text \"hi\" } }"),
    )
    .unwrap();
    assert!(
        compile_swiftui_with_options(
            &g_html,
            &SwiftUiOptions {
                strict_native: true,
                ..Default::default()
            }
        )
        .is_err(),
        "strict_native: true must reject raw HTML tags"
    );

    // 2. Mixin env-needs leak + Reactive glass + Direct token-to-Metal role hex + Extreme OKLCH edge cases
    let tokens = r#"
public variant dark
public token overlay = oklch(0.99 0.002 85)
public token borderStrong = oklch(0.71 0.006 85)
public token neon = oklch(0.70 0.45 145)
public token negHue = oklch(0.60 0.15 -30deg)
public token turnHue = oklch(0.60 0.15 0.5turn)
public token noneHue = oklch(0.60 0.0 none)
public token accent = oklch(0.56 0.145 48)
public token ground = oklch(0.985 0.004 85)
token variant dark {
  overlay: oklch(0.32 0.006 60)
  accent: oklch(0.785 0.135 58)
  ground: oklch(0.185 0.006 60)
}
"#;
    let ios_mixins = r#"
target swiftui
import "./tokens.pc" as t

public style glassSurface {
  background: glass(fallback: t.overlay)
  borderColor: t.borderStrong
  borderWidth: hairline
  contrastEdge: t.borderStrong
  borderRadius: continuous(16px)
}

public component MixinGlassMetalCard {
  render VStack {
    style extends glassSurface {
      padding: 16px
      gap: 10px
    }
    DotworkView(bundle: "agent-thinking", accentRole: t.accent, groundRole: t.ground) {
      style {
        height: 64px
        borderRadius: continuous(12px)
      }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("ios.pc", ios_mixins);
    let g_mix = PcGraph::load("ios.pc", &loader).unwrap();
    let sw = compile_swiftui(&g_mix).expect("compile mixin glass metal card");

    // Verify zero static-light-literal leak in glass(fallback: t.overlay)!
    assert!(
        sw.swift.contains("_pcGlassBackground(_pcEnvTheme.overlay,"),
        "expected reactive @_pcEnvTheme.overlay inside _pcGlassBackground (not static Light color!):\n{}",
        sw.swift
    );
    // Verify mixin env vars were injected from `style extends glassSurface`!
    assert!(sw.swift.contains("@Environment(\\.displayScale) private var _pcDisplayScale"));
    assert!(sw.swift.contains("@Environment(\\.accessibilityReduceTransparency) private var _pcReduceTransparency"));
    assert!(sw.swift.contains("@Environment(\\.colorSchemeContrast) private var _pcContrast"));
    // Verify direct token-to-Metal hex role binding + conditional `import DotworkPlayer`!
    assert!(sw.swift.contains("#if canImport(DotworkPlayer)\nimport DotworkPlayer\n#endif"));
    assert!(
        sw.swift.contains(".role(\"accent\", _pcEnvTheme.hex(\"accent\"))")
            && sw.swift.contains(".role(\"ground\", _pcEnvTheme.hex(\"ground\"))"),
        "expected reactive hex role binding on DotworkView:\n{}",
        sw.swift
    );
    // Verify extreme OKLCH values never produce NaN or Color.clear on Swift OR Compose!
    assert!(!sw.swift.contains("NaN") && !sw.swift.contains("inf"));
    let kt = compile_compose(&g_mix).expect("compile compose with extreme OKLCH");
    assert!(
        !kt.kotlin.contains("Color.Transparent") && !kt.kotlin.contains("NaN"),
        "Compose must convert OKLCH tokens to concrete sRGB Color(0x...), got:\n{}",
        kt.kotlin
    );

    // Real Swift 6 typecheck of mixin glass + direct token-to-Metal card!
    if let Ok(sdk) = Command::new("xcrun").args(["--show-sdk-path"]).output() {
        if sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
            let tmp = std::env::temp_dir().join("paperclip_t53_mixin_check.swift");
            let stub = r#"
public struct DotworkView: View {
    public init(_ name: String) {}
    public func role(_ name: String, _ hex: String) -> DotworkView { self }
    public func calm(_ enabled: Bool) -> DotworkView { self }
    public var body: some View { Color.clear }
}
"#;
            std::fs::write(&tmp, format!("{}\n{stub}\n", sw.swift)).unwrap();
            let res = Command::new("swiftc")
                .args(["-typecheck", "-swift-version", "6", "-sdk", &sdk_path, tmp.to_str().unwrap()])
                .output()
                .unwrap();
            let _ = std::fs::remove_file(&tmp);
            assert!(
                res.status.success(),
                "Mixin glass/hairline/DotworkView Swift 6 typecheck FAILED:\n{}\n{}",
                String::from_utf8_lossy(&res.stderr),
                sw.swift
            );
        }
    }

    // 3. REAL RUNTIME EXECUTION of generated Prism Phone `ThemeValues`:
    //    Exhaustively test ALL 288 combinations (12 Page Colors × 12 Accents × Light/Dark)
    //    + `surfaces.block` isolation (proving ZERO Light-into-Dark leakage!).
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let ios_pc = repo_root.join("examples/prism-phone/pc/ios/app.pc");
    let prism_graph = PcGraph::load_fs(&ios_pc).unwrap();
    let prism_swift = compile_swiftui(&prism_graph).unwrap().swift;

    if let Ok(sdk) = Command::new("xcrun").args(["--show-sdk-path"]).output() {
        if sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
            let tmp_src = std::env::temp_dir().join("prism_288_runtime_test.swift");
            let tmp_bin = std::env::temp_dir().join("prism_288_runtime_bin");
            let runner_main = r##"
import Foundation

#if !canImport(DotworkPlayer)
public struct DotworkView: View {
    public init(_ name: String) {}
    public func role(_ name: String, _ hex: String) -> DotworkView { self }
    public func calm(_ enabled: Bool) -> DotworkView { self }
    public var body: some View { Color.clear }
}
#endif

func srgbToLin(_ c: Double) -> Double {
    c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4)
}

func hexLuminance(_ hex: String) -> Double {
    let s = hex.trimmingCharacters(in: CharacterSet(charactersIn: "#"))
    guard s.count == 6, let n = UInt64(s, radix: 16) else { fatalError("Invalid hex: \(hex)") }
    let r = srgbToLin(Double((n >> 16) & 0xFF) / 255.0)
    let g = srgbToLin(Double((n >> 8) & 0xFF) / 255.0)
    let b = srgbToLin(Double(n & 0xFF) / 255.0)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

func wcagContrast(_ a: String, _ b: String) -> Double {
    let la = hexLuminance(a)
    let lb = hexLuminance(b)
    return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)
}

@main
struct Prism288RuntimeCheck {
    static func main() {
        let pages = [
            "pageCoconut", "pageWhite", "pagePear", "pagePeach", "pageApricot", "pageAlmond",
            "pageLemon", "pageHoneydew", "pageLime", "pageBlueberry", "pagePlum", "pageSystem"
        ]
        let accents = [
            "accentCoconut", "accentWhite", "accentPear", "accentPeach", "accentApricot", "accentAlmond",
            "accentLemon", "accentHoneydew", "accentLime", "accentBlueberry", "accentPlum", "accentSystem"
        ]
        var checked = 0
        var seenGroundLight = Set<String>()
        var seenGroundDark = Set<String>()
        var seenAccents = Set<String>()

        for page in pages {
            for accent in accents {
                for isDark in [false, true] {
                    let scheme: ColorScheme = isDark ? .dark : .light
                    let vars: Set<String> = isDark ? [page, accent, "dark"] : [page, accent]
                    let theme = ThemeValues.resolve(colorScheme: scheme, variants: vars)
                    let blockTheme = theme.withSurface("block")

                    let groundHex = theme.hex("ground")
                    let textHex = theme.hex("text")
                    let wellHex = theme.hex("well")
                    let blockWellHex = theme.hex("blockWell")
                    let borderHex = theme.hex("borderSubtle")
                    let blockBorderHex = theme.hex("blockBorder")
                    let accentHex = theme.hex("accent")
                    let accentInkHex = theme.hex("accentInk")

                    let gLum = hexLuminance(groundHex)
                    let wLum = hexLuminance(wellHex)
                    let bwLum = hexLuminance(blockWellHex)
                    let bLum = hexLuminance(borderHex)
                    let bbLum = hexLuminance(blockBorderHex)

                    // Proved Prism UI v0.178.0 contrast guarantees across all 288 pairs:
                    let bodyRatio = wcagContrast(textHex, groundHex)
                    assert(bodyRatio >= 6.95, "Body contrast failed on \(page)+\(accent) dark=\(isDark): \(bodyRatio)")
                    let accentRatio = wcagContrast(accentHex, groundHex)
                    assert(accentRatio >= 2.95, "Accent contrast failed on \(page)+\(accent) dark=\(isDark): \(accentRatio)")
                    let inkRatio = wcagContrast(accentInkHex, groundHex)
                    assert(inkRatio >= 4.45, "AccentInk contrast failed on \(page)+\(accent) dark=\(isDark): \(inkRatio)")

                    if isDark {
                        // Zero Light-mode leakage into Dark mode across ALL 12 Page Colors!
                        assert(gLum < 0.12, "Dark \(page) ground leaked light: \(groundHex) (\(gLum))")
                        assert(wLum < 0.10, "Dark \(page) well leaked light: \(wellHex) (\(wLum))")
                        assert(bwLum < 0.10, "Dark \(page) blockWell leaked light: \(blockWellHex) (\(bwLum))")
                        assert(bLum < 0.25, "Dark \(page) borderSubtle leaked light: \(borderHex) (\(bLum))")
                        assert(bbLum < 0.25, "Dark \(page) blockBorder leaked light: \(blockBorderHex) (\(bbLum))")
                        seenGroundDark.insert(groundHex)
                    } else {
                        assert(gLum > 0.55, "Light \(page) ground too dark: \(groundHex) (\(gLum))")
                        assert(wLum > 0.45, "Light \(page) well too dark: \(wellHex) (\(wLum))")
                        // Light mode blockField lifts brighter than ground field!
                        assert(hexLuminance(blockTheme.hex("field")) > hexLuminance(theme.hex("field")),
                               "Light surfaces.block field must lift brighter than ground field on \(page)")
                        seenGroundLight.insert(groundHex)
                    }
                    seenAccents.insert("\(isDark):\(accentHex)")

                    // Verify `surfaces.block` contextual remapping preserves ground + accent and remaps all 4 tokens!
                    assert(blockTheme.ground == theme.ground, "withSurface(block) must not mutate ground")
                    assert(blockTheme.accent == theme.accent, "withSurface(block) must not mutate accent")
                    assert(blockTheme.well == theme.blockWell, "block must remap well -> blockWell")
                    assert(blockTheme.fill == theme.blockFill, "block must remap fill -> blockFill")
                    assert(blockTheme.field == theme.blockField, "block must remap field -> blockField")
                    assert(blockTheme.borderSubtle == theme.blockBorder, "block must remap borderSubtle -> blockBorder")
                    assert(blockTheme.hex("field") == theme.hex("blockField"), "block hex mirror must stay in sync")

                    checked += 1
                }
            }
        }
        // Verify exact authentic Prism UI v0.178.0 root values (zero invented/approximated colors!)
        let coconutLight = ThemeValues.resolve(colorScheme: .light, variants: ["pageCoconut", "accentCoconut"])
        assert(coconutLight.hex("ground") == "#fbfaf8", "Coconut light ground must be #fbfaf8, got \(coconutLight.hex("ground"))")
        let systemLight = ThemeValues.resolve(colorScheme: .light, variants: ["pageSystem", "accentSystem"])
        assert(systemLight.hex("ground") == "#ffffff", "System light ground must be #ffffff, got \(systemLight.hex("ground"))")
        assert(systemLight.hex("blockBg") == "#f2f2f7", "System light blockBg must be Apple systemGray6 #f2f2f7, got \(systemLight.hex("blockBg"))")
        assert(systemLight.hex("accentSolid") == "#1e6ef4", "System light accentSolid must be Apple #1e6ef4, got \(systemLight.hex("accentSolid"))")
        let systemDark = ThemeValues.resolve(colorScheme: .dark, variants: ["dark", "pageSystem", "accentSystem"])
        assert(systemDark.hex("ground") == "#000000", "System dark ground must be pure #000000, got \(systemDark.hex("ground"))")
        assert(systemDark.hex("blockBg") == "#1c1c1e", "System dark blockBg must be Apple #1c1c1e, got \(systemDark.hex("blockBg"))")

        // Verify nested `mode: [t.dark, t.block]` on a Light `pageBlueberry` + `accentPlum` page preserves
        // `pageBlueberry` + `accentPlum` and resolves to Dark Blueberry + Dark Plum + Block (zero snap-back to Coconut)!
        let lightBlueberryPlum = ThemeValues.resolve(colorScheme: .light, variants: ["pageBlueberry", "accentPlum"], viewport: CGSize(width: 1024, height: 768))
        let expectedDarkBlueberryPlumBlock = ThemeValues.resolve(colorScheme: .dark, variants: ["pageBlueberry", "accentPlum", "block"], viewport: CGSize(width: 1024, height: 768))
        let nestedDarkBlock = lightBlueberryPlum.withModes(["dark", "block"])
        assert(nestedDarkBlock.ground == expectedDarkBlueberryPlumBlock.ground, "nested mode: [t.dark, t.block] must preserve pageBlueberry in dark mode!")
        assert(nestedDarkBlock.accent == expectedDarkBlueberryPlumBlock.accent, "nested mode: [t.dark, t.block] must preserve accentPlum in dark mode!")
        assert(nestedDarkBlock.field == expectedDarkBlueberryPlumBlock.field, "nested mode: [t.dark, t.block] must remap block field!")

        // Verify viewport-aware `ThemeValues.resolve(..., viewport:)` triggers `mobile` (`viewport.width < 640px`)!
        let phoneTheme = ThemeValues.resolve(colorScheme: .light, viewport: CGSize(width: 390, height: 844))
        let tabletTheme = ThemeValues.resolve(colorScheme: .light, viewport: CGSize(width: 1024, height: 768))
        assert(phoneTheme.bodySize == 17, "expected 390pt viewport to trigger mobile bodySize == 17, got \(phoneTheme.bodySize)")
        assert(tabletTheme.bodySize == 14, "expected 1024pt viewport to keep desktop bodySize == 14, got \(tabletTheme.bodySize)")

        assert(checked == 288, "Expected 288 themes, got \(checked)")
        assert(seenGroundLight.count >= 10, "Expected distinct light page grounds, got \(seenGroundLight.count)")
        assert(seenGroundDark.count >= 10, "Expected distinct dark page grounds, got \(seenGroundDark.count)")
        assert(seenAccents.count >= 18, "Expected distinct light+dark accents, got \(seenAccents.count)")
        print("OK: Verified all \(checked) authentic Prism UI v0.178.0 OKLCH themes + WCAG contrast + surfaces.block isolation with zero leaks!")
    }
}
"##;
            std::fs::write(&tmp_src, format!("{prism_swift}\n{runner_main}\n")).unwrap();
            let build = Command::new("swiftc")
                .args([
                    "-parse-as-library",
                    "-swift-version",
                    "6",
                    "-sdk",
                    &sdk_path,
                    tmp_src.to_str().unwrap(),
                    "-o",
                    tmp_bin.to_str().unwrap(),
                ])
                .output()
                .expect("compile runtime swift test");
            assert!(
                build.status.success(),
                "Swift 6 runtime test compilation FAILED:\n{}",
                String::from_utf8_lossy(&build.stderr)
            );
            let run = Command::new(&tmp_bin).output().expect("execute runtime swift test");
            let _ = std::fs::remove_file(&tmp_src);
            let _ = std::fs::remove_file(&tmp_bin);
            assert!(
                run.status.success(),
                "Swift 6 288-theme runtime test FAILED:\nstdout: {}\nstderr: {}",
                String::from_utf8_lossy(&run.stdout),
                String::from_utf8_lossy(&run.stderr)
            );
        }
    }
}

#[test]
fn universal_queries_typed_modes_select_and_reactive_public_styles_pass_swift6_and_ios26_sim() {
    let tokens = r#"
public variant dark
public variant block
public variant compact trigger { viewport.width < 640px }

public token bg: color = oklch(0.985 0.004 85)
public token blockBg: color = oklch(0.942 0.005 85)
public token borderSubtle: color = oklch(0.872 0.006 85)
public token borderStrong: color = oklch(0.712 0.006 85)
public token radiusMd: length = 14px
public token navIcon = select(swiftui: "sidebar.left", compose: "menu", html: "lucide:menu", fallback: "menu")

token variant dark {
  bg: oklch(0.140 0.004 85)
  blockBg: oklch(0.197 0.004 85)
}
token variant block {
  borderSubtle: borderStrong
}
"#;
    let ios = r#"
target swiftui
import "./tokens.pc" as t

public style cardChrome {
  background: t.blockBg
  borderRadius: t.radiusMd
  cornerShape: squircle
  borderWidth: hairline
  borderColor: t.borderSubtle

  style variant highContrast {
    borderColor: t.borderStrong
  }
}

public component AdaptiveIpadCard {
  prop title: string = "Prism"
  variant tablet trigger { viewport.width >= 640px + viewport.width < 1024px }
  variant narrow trigger { container.width < 360px }

  render VStack root(mode: [t.dark, t.block]) {
    style extends cardChrome {
      padding: 16px
    }
    style variant tablet {
      padding: 20px
    }
    style variant narrow {
      padding: 10px
    }
    style variant rtl {
      padding: 18px
    }
    Image icon(systemName: t.navIcon)
    Text heading { text title }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("ios.pc", ios);
    let graph = PcGraph::load("ios.pc", &loader).expect("load adaptive ios graph");
    let mut reg = TargetSchemaRegistry::default();
    reg.register(swiftui_schema());
    let diags = validate_graph(&graph, &reg);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .collect();
    assert!(errors.is_empty(), "expected zero errors, got: {errors:#?}");

    let out = compile_swiftui(&graph).expect("compile adaptive SwiftUI");
    let swift = &out.swift;
    assert!(
        swift.contains("public static func cardChrome(_ _pcEnvTheme: ThemeValues) -> PaperclipStylePatch"),
        "expected reactive theme-aware public style overload:\n{swift}"
    );
    assert!(
        swift.contains("_pcContrast == .increased"),
        "expected inherited `style variant highContrast` from `public style cardChrome`:\n{swift}"
    );
    assert!(
        swift.contains("@Environment(\\.paperclipViewport) private var _pcViewport")
            && swift.contains("_pcViewport.width >= 640")
            && swift.contains("_pcContainerSize.width < 360"),
        "expected universal viewport + container queries on SwiftUI:\n{swift}"
    );
    assert!(
        swift.contains("@Environment(\\.layoutDirection) private var _pcLayoutDir")
            && swift.contains("_pcLayoutDir == .rightToLeft"),
        "expected portable `rtl` trigger on SwiftUI:\n{swift}"
    );
    assert!(
        swift.contains(".paperclipSurface([\"dark\", \"block\"])"),
        "expected combined multi-mode `mode: [t.dark, t.block]` modifier:\n{swift}"
    );
    assert!(
        swift.contains("\"sidebar.left\""),
        "expected `select(...)` to resolve `swiftui:` branch:\n{swift}"
    );

    // Real macOS Swift 6 typecheck
    if let Ok(sdk) = Command::new("xcrun").args(["--show-sdk-path"]).output() {
        if sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
            let tmp = std::env::temp_dir().join("paperclip_universal_macos_check.swift");
            std::fs::write(&tmp, swift).unwrap();
            let res = Command::new("swiftc")
                .args(["-typecheck", "-swift-version", "6", "-sdk", &sdk_path, tmp.to_str().unwrap()])
                .output()
                .expect("run macOS swiftc");
            let _ = std::fs::remove_file(&tmp);
            assert!(
                res.status.success(),
                "Adaptive macOS Swift 6 typecheck FAILED:\n{}\n--- swift ---\n{swift}",
                String::from_utf8_lossy(&res.stderr)
            );
        }
    }

    // Real iOS Simulator Swift 6 typecheck (`iPhoneSimulator26.5.sdk`)
    if let Ok(ios_sdk) = Command::new("xcrun")
        .env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
        .args(["--sdk", "iphonesimulator", "--show-sdk-path"])
        .output()
    {
        if ios_sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&ios_sdk.stdout).trim().to_string();
            let tmp = std::env::temp_dir().join("paperclip_universal_ios_sim_check.swift");
            std::fs::write(&tmp, swift).unwrap();
            let res = Command::new("xcrun")
                .env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
                .args([
                    "--sdk",
                    "iphonesimulator",
                    "swiftc",
                    "-typecheck",
                    "-swift-version",
                    "6",
                    "-target",
                    "arm64-apple-ios17.0-simulator",
                    "-sdk",
                    &sdk_path,
                    tmp.to_str().unwrap(),
                ])
                .output()
                .expect("run iOS simulator swiftc");
            let _ = std::fs::remove_file(&tmp);
            assert!(
                res.status.success(),
                "Adaptive iOS Simulator Swift 6 typecheck FAILED:\n{}\n--- swift ---\n{swift}",
                String::from_utf8_lossy(&res.stderr)
            );
        }
    }

    // 3-way parity: Jetpack Compose lowers `container.width < 360px` to `BoxWithConstraints`,
    // `mode: [t.dark, t.block]` to `CompositionLocalProvider(LocalThemeValues provides ...withModes(...))`,
    // and `target_chain` on `select(...)`!
    let compose_src = r#"
target compose
import "./tokens.pc" as t

public component AdaptiveComposeCard {
  prop title: string = "Prism"
  variant narrow trigger { container.width < 360px }

  render Column root(mode: [t.dark, t.block]) {
    style {
      background: t.blockBg
      padding: 16px
    }
    Text heading { text title }
  }
}
"#;
    let c_loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("android.pc", compose_src);
    let c_graph = PcGraph::load("android.pc", &c_loader).expect("load adaptive compose graph");
    let c_out = paperclip_native::compile_compose_with_options(
        &c_graph,
        &paperclip_native::ComposeOptions {
            target_chain: vec!["android".to_string(), "compose".to_string()],
            ..Default::default()
        },
    )
    .expect("compile adaptive compose");
    assert!(
        c_out.kotlin.contains("BoxWithConstraints(modifier = modifier)")
            && c_out.kotlin.contains("maxWidth < 360.dp"),
        "expected Compose BoxWithConstraints for container.width:\n{}",
        c_out.kotlin
    );
    assert!(
        c_out.kotlin.contains("LocalThemeValues = staticCompositionLocalOf")
            && c_out.kotlin.contains("CompositionLocalProvider(LocalThemeValues provides LocalThemeValues.current.withModes(listOf(\"dark\", \"block\")))")
            && c_out.kotlin.contains("LocalThemeValues.current.blockBg"),
        "expected Compose reactive CompositionLocal ThemeValues + withModes:\n{}",
        c_out.kotlin
    );
    assert!(
        c_out.kotlin.contains("\"menu\""),
        "expected Compose select() resolution via target_chain:\n{}",
        c_out.kotlin
    );
}

#[test]
fn named_layer_native_interaction_hooks_parity_swiftui_and_compose_pass_swift6_and_ios_sim() {
    use paperclip_native::{compile_compose, compose_schema};

    let ios_src = r#"
target swiftui

public component InteractiveChip {
  prop label: string = "All"
  variant selected

  render Button root(buttonStyle: "plain") {
    Text chipLabel { text label }
  }
}

public component FiltersAndComposer {
  prop prompt: string = ""
  prop savedOnly: bool = false
  prop sortMode: string = "Recent"
  prop minClaims: number = 2

  render VStack root {
    TextField promptInput(placeholder: "Ask about this feed...", text: prompt, submitLabel: "send")
    TextField noteInput(placeholder: "Field note...", text: "", submitLabel: "done")
    Toggle savedToggle(label: "Saved only", isOn: savedOnly)
    Slider claimsSlider(value: minClaims, min: 1, max: 10, step: 1)
    Picker sortPicker(label: "Sort", selection: sortMode, pickerStyle: "segmented") {
      Text optRecent(tag: "Recent") { text "Recent" }
      Text optClaims(tag: "Most Claims") { text "Most Claims" }
    }
    Menu actionMenu(label: "Actions", systemImage: "ellipsis.circle") {
      Button bookmarkAction(label: "Bookmark")
      Button hideAction(label: "Hide", role: "destructive")
    }
    Button sendButton(label: "Send", buttonStyle: "borderedProminent")
  }
}
"#;

    let mut reg = TargetSchemaRegistry::default();
    reg.register(swiftui_schema());
    reg.register(compose_schema());

    let ios_graph = PcGraph::load(
        "interactive.pc",
        &MemoryFileLoader::default().with_file("interactive.pc", ios_src),
    )
    .expect("load interactive swiftui graph");
    let ios_errors: Vec<_> = validate_graph(&ios_graph, &reg)
        .into_iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .collect();
    assert!(ios_errors.is_empty(), "SwiftUI schema errors: {ios_errors:#?}");

    let sw = compile_swiftui(&ios_graph).expect("compile interactive SwiftUI");
    let swift = &sw.swift;

    // Root named Button exposes `onTap`; nested Buttons expose `on<Name>`
    assert!(swift.contains("public var onTap: (@MainActor () -> Void)?"), "expected root onTap:\n{swift}");
    assert!(swift.contains("Button(action: { onTap?() })"), "expected wired root Button:\n{swift}");
    assert!(swift.contains("public var promptInput: Binding<String>?"), "expected promptInput Binding:\n{swift}");
    assert!(swift.contains("public var onPromptInputSubmit: (@MainActor () -> Void)?"), "expected onPromptInputSubmit:\n{swift}");
    assert!(swift.contains("public var noteInput: Binding<String>?"), "expected noteInput Binding:\n{swift}");
    assert!(swift.contains("public var onNoteInputSubmit: (@MainActor () -> Void)?"), "expected onNoteInputSubmit:\n{swift}");
    assert!(swift.contains("public var savedToggle: Binding<Bool>?"), "expected savedToggle Binding:\n{swift}");
    assert!(swift.contains("public var claimsSlider: Binding<Double>?"), "expected claimsSlider Binding:\n{swift}");
    assert!(swift.contains("step: 1.0"), "expected Slider step arg:\n{swift}");
    assert!(swift.contains("public var sortPicker: Binding<String>?"), "expected sortPicker Binding:\n{swift}");
    assert!(swift.contains("Text(\"Recent\")\n") && swift.contains(".tag(\"Recent\")"), "expected direct Picker option Text().tag():\n{swift}");
    assert!(swift.contains("public var onBookmarkAction: (@MainActor () -> Void)?"), "expected Menu child Button hook:\n{swift}");
    assert!(swift.contains("public var onHideAction: (@MainActor () -> Void)?"), "expected destructive Menu child Button hook:\n{swift}");
    assert!(swift.contains("public var onSendButton: (@MainActor () -> Void)?"), "expected onSendButton hook:\n{swift}");

    // Verify real Swift 6 host consumer compiles on BOTH macOS and iOS Simulator with zero-arg previews + live @State bindings!
    let host_check = format!(
        r#"{swift}

struct InteractiveHostVerification: View {{
    @State private var prompt: String = ""
    @State private var note: String = ""
    @State private var savedOnly: Bool = false
    @State private var sortMode: String = "Recent"
    @State private var minClaims: Double = 3
    @State private var tapCount: Int = 0

    var body: some View {{
        VStack {{
            // Zero-arg preview compatibility preserved
            InteractiveChip()
            FiltersAndComposer()

            // Live interactive bindings & Swift 6 @MainActor closures
            InteractiveChip(label: "Energy", selected: tapCount > 0, onTap: {{ tapCount += 1 }})
            FiltersAndComposer(
                prompt: prompt,
                savedOnly: savedOnly,
                sortMode: sortMode,
                minClaims: minClaims,
                promptInput: $prompt,
                onPromptInputSubmit: {{ tapCount += 1 }},
                noteInput: $note,
                onNoteInputSubmit: {{ tapCount += 1 }},
                savedToggle: $savedOnly,
                claimsSlider: $minClaims,
                sortPicker: $sortMode,
                onBookmarkAction: {{ savedOnly.toggle() }},
                onHideAction: {{ tapCount = 0 }},
                onSendButton: {{ prompt = "" }}
            )
        }}
    }}
}}
"#
    );

    if let Ok(sdk) = Command::new("xcrun").args(["--show-sdk-path"]).output() {
        if sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
            let tmp = std::env::temp_dir().join("paperclip_named_hooks_macos_check.swift");
            std::fs::write(&tmp, &host_check).unwrap();
            let res = Command::new("swiftc")
                .args(["-typecheck", "-swift-version", "6", "-sdk", &sdk_path, tmp.to_str().unwrap()])
                .output()
                .expect("run macOS swiftc");
            let _ = std::fs::remove_file(&tmp);
            assert!(
                res.status.success(),
                "Named-layer hooks macOS Swift 6 typecheck FAILED:\n{}\n--- swift ---\n{host_check}",
                String::from_utf8_lossy(&res.stderr)
            );
        }
    }

    if let Ok(ios_sdk) = Command::new("xcrun")
        .env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
        .args(["--sdk", "iphonesimulator", "--show-sdk-path"])
        .output()
    {
        if ios_sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&ios_sdk.stdout).trim().to_string();
            let tmp = std::env::temp_dir().join("paperclip_named_hooks_ios_sim_check.swift");
            std::fs::write(&tmp, &host_check).unwrap();
            let res = Command::new("xcrun")
                .env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
                .args([
                    "--sdk",
                    "iphonesimulator",
                    "swiftc",
                    "-typecheck",
                    "-swift-version",
                    "6",
                    "-target",
                    "arm64-apple-ios17.0-simulator",
                    "-sdk",
                    &sdk_path,
                    tmp.to_str().unwrap(),
                ])
                .output()
                .expect("run iOS simulator swiftc");
            let _ = std::fs::remove_file(&tmp);
            assert!(
                res.status.success(),
                "Named-layer hooks iOS Simulator Swift 6 typecheck FAILED:\n{}\n--- swift ---\n{host_check}",
                String::from_utf8_lossy(&res.stderr)
            );
        }
    }

    // Jetpack Compose parity: same named-layer mental model -> Material 3 controls + nullable lambdas
    let compose_src = r#"
target compose

public component ComposeFilterChip {
  prop label: string = "All"

  render Button root {
    Text chipLabel { text label }
  }
}

public component ComposeComposerPanel {
  prop prompt: string = ""
  prop savedOnly: bool = false
  prop minClaims: number = 2

  render Column root {
    TextField promptInput(placeholder: "Ask about this feed...", text: prompt, submitLabel: "send")
    Switch savedToggle(checked: savedOnly)
    Slider claimsSlider(value: minClaims, min: 1, max: 10, step: 1)
    Button sendButton(label: "Send")
  }
}
"#;
    let c_graph = PcGraph::load(
        "compose_interactive.pc",
        &MemoryFileLoader::default().with_file("compose_interactive.pc", compose_src),
    )
    .expect("load interactive compose graph");
    let c_errors: Vec<_> = validate_graph(&c_graph, &reg)
        .into_iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .collect();
    assert!(c_errors.is_empty(), "Compose schema errors: {c_errors:#?}");

    let kt = compile_compose(&c_graph).expect("compile interactive Compose");
    let kotlin = &kt.kotlin;

    assert!(kotlin.contains("import androidx.compose.material3.Button"), "expected Material3 Button import:\n{kotlin}");
    assert!(kotlin.contains("import androidx.compose.material3.OutlinedTextField"), "expected OutlinedTextField import:\n{kotlin}");
    assert!(kotlin.contains("import androidx.compose.material3.Switch"), "expected Switch import:\n{kotlin}");
    assert!(kotlin.contains("import androidx.compose.material3.Slider"), "expected Slider import:\n{kotlin}");
    assert!(kotlin.contains("import androidx.compose.foundation.text.KeyboardActions"), "expected KeyboardActions import:\n{kotlin}");
    assert!(kotlin.contains("import androidx.compose.foundation.text.KeyboardOptions"), "expected KeyboardOptions import:\n{kotlin}");
    assert!(kotlin.contains("import androidx.compose.ui.text.input.ImeAction"), "expected ImeAction import:\n{kotlin}");

    assert!(kotlin.contains("onClick: (() -> Unit)? = null"), "expected root Button onClick:\n{kotlin}");
    assert!(kotlin.contains("onPromptInputChange: ((String) -> Unit)? = null"), "expected TextField onPromptInputChange:\n{kotlin}");
    assert!(kotlin.contains("onPromptInputSubmit: (() -> Unit)? = null"), "expected TextField onPromptInputSubmit:\n{kotlin}");
    assert!(kotlin.contains("onSavedToggleChange: ((Boolean) -> Unit)? = null"), "expected Switch onSavedToggleChange:\n{kotlin}");
    assert!(kotlin.contains("onClaimsSliderChange: ((Float) -> Unit)? = null"), "expected Slider onClaimsSliderChange:\n{kotlin}");
    assert!(kotlin.contains("onSendButtonClick: (() -> Unit)? = null"), "expected Button onSendButtonClick:\n{kotlin}");

    assert!(kotlin.contains("OutlinedTextField(value = prompt, onValueChange = { onPromptInputChange?.invoke(it) }"), "expected wired OutlinedTextField:\n{kotlin}");
    assert!(kotlin.contains("ImeAction.Send") && kotlin.contains("KeyboardActions(onAny = { onPromptInputSubmit?.invoke() })"), "expected keyboard submit wiring:\n{kotlin}");
    assert!(kotlin.contains("Switch(checked = savedOnly, onCheckedChange = { onSavedToggleChange?.invoke(it) }"), "expected wired Switch:\n{kotlin}");
    assert!(kotlin.contains("Slider(value = (minClaims).toFloat(), onValueChange = { onClaimsSliderChange?.invoke(it) }, valueRange = 1f..10f") && kotlin.contains("steps = 8"), "expected wired Slider with steps:\n{kotlin}");
    assert!(kotlin.contains("Button(onClick = { onSendButtonClick?.invoke() }"), "expected wired Button:\n{kotlin}");
    assert!(kotlin.contains("private fun ComposeComposerPanelPreview()"), "expected zero-arg @Preview preserved:\n{kotlin}");
}

#[test]
fn exclusive_axes_color_mix_swiftui_containers_passthrough_and_modifier_slots_typecheck() {
    let tokens_pc = r#"public variant scheme = light | dark trigger { system.colorScheme == "dark" }
public variant page = coconut | sand

public token ground: color = #ffffff
public token ink: color = #141210
public token surfaceTint: color = color-mix(in oklab, ground 85%, ink)

token variant scheme.dark {
  ground: #141312
  ink: #f5f2ed
}

token variant page.sand {
  ground: #ede6da
}
"#;

    let screen_pc = r#"target swiftui
import "./tokens.pc" as t

public component AxisNativeScreen {
  prop showDetails: bool = false

  render NavigationSplitView root {
    VStack sidebar {
      style {
        background: t.surfaceTint
        padding: 16px
      }
      Text heading { text "Contents" }
      DisclosureGroup(label: "More") {
        Text extra { text "Inside disclosure" }
      }
    }
    VStack detail(mode: t.page.sand) {
      style {
        background: t.ground
        padding: 20px
      }
      Grid metrics {
        GridRow row1 {
          Text k { text "Shade" }
          Text v { text "85%" }
        }
      }
      ViewThatFits adaptive {
        HStack { Text wide { text "Wide" } }
        VStack { Text narrow { text "Narrow" } }
      }
      CustomSparkline(caption: "Trend")
      toolbar {
        Button shareBtn(label: "Share")
      }
      sheet(isPresented: showDetails) {
        Text sheetBody { text "Inspector" }
      }
      contextMenu {
        Button copyBtn(label: "Copy")
      }
    }
  }
}
"#;

    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens_pc)
        .with_file("screen.pc", screen_pc);
    let graph = PcGraph::load("screen.pc", &loader).expect("load screen.pc");
    let mut reg = TargetSchemaRegistry::new();
    reg.register(swiftui_schema());
    let errs: Vec<_> = validate_graph(&graph, &reg)
        .into_iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .collect();
    assert!(errs.is_empty(), "SwiftUI schema errors: {errs:#?}");

    let out = compile_swiftui(&graph).expect("compile SwiftUI");
    let swift = &out.swift;

    assert!(swift.contains("NavigationSplitView {"), "expected NavigationSplitView:\n{swift}");
    assert!(swift.contains("} detail: {"), "expected NavigationSplitView detail closure:\n{swift}");
    assert!(swift.contains("DisclosureGroup(\"More\")"), "expected DisclosureGroup:\n{swift}");
    assert!(swift.contains("Grid {"), "expected Grid:\n{swift}");
    assert!(swift.contains("GridRow {"), "expected GridRow:\n{swift}");
    assert!(swift.contains("ViewThatFits {"), "expected ViewThatFits:\n{swift}");
    assert!(swift.contains("CustomSparkline(caption: \"Trend\")"), "expected PascalCase passthrough:\n{swift}");
    assert!(swift.contains(".toolbar {"), "expected .toolbar modifier slot:\n{swift}");
    assert!(swift.contains(".sheet(isPresented: .constant(showDetails))"), "expected .sheet modifier slot:\n{swift}");
    assert!(swift.contains(".contextMenu {"), "expected .contextMenu modifier slot:\n{swift}");
    assert!(swift.contains("page--sand"), "expected canonical exclusive mode on withModes:\n{swift}");

    // Typecheck the generated Swift 6 output with a mock companion `CustomSparkline` view!
    if let Ok(sdk_out) = Command::new("xcrun")
        .args(["--sdk", "macosx", "--show-sdk-path"])
        .output()
    {
        if sdk_out.status.success() {
            let sdk = String::from_utf8_lossy(&sdk_out.stdout).trim().to_string();
            let full_swift = format!(
                "{swift}\npublic struct CustomSparkline: View {{\n    public var caption: String\n    public init(caption: String) {{ self.caption = caption }}\n    public var body: some View {{ Text(caption) }}\n}}\n"
            );
            let tmp = std::env::temp_dir().join("paperclip_wave3_axes_macos_check.swift");
            std::fs::write(&tmp, &full_swift).expect("write temp swift");
            let status = Command::new("swiftc")
                .args([
                    "-typecheck",
                    "-swift-version",
                    "6",
                    "-sdk",
                    &sdk,
                    tmp.to_str().unwrap(),
                ])
                .output()
                .expect("invoke swiftc");
            assert!(
                status.status.success(),
                "Wave 3 SwiftUI code failed `swiftc -typecheck`:\n{}\n--- Swift ---\n{full_swift}",
                String::from_utf8_lossy(&status.stderr)
            );
        }
    }
}

#[test]
fn composed_forwarding_m3_control_styling_hig_forms_and_swift6_runtime_hook_execution() {
    use paperclip_native::{compile_compose, compose_schema};

    let mut reg = TargetSchemaRegistry::default();
    reg.register(swiftui_schema());
    reg.register(compose_schema());

    // 1. SwiftUI: SecureField + TextEditor + Stepper + Composed Component Forwarding
    let ios_src = r#"
target swiftui

public component ChipButton {
  prop label: string = "All"

  render Button root(buttonStyle: "plain") {
    Text chipLabel { text label }
  }
}

public component AccountForm {
  prop password: string = ""
  prop bio: string = ""
  prop retryLimit: int = 3

  render VStack root {
    SecureField passwordInput(placeholder: "API Secret", text: password, submitLabel: "done")
    TextEditor bioEditor(text: bio)
    Stepper retryStepper(label: "Retries", value: retryLimit, min: 1, max: 10, step: 1)
    Button submitButton(label: "Save", buttonStyle: "borderedProminent")
  }
}

public component ComposedSettingsScreen {
  render VStack root {
    ChipButton resetChip(label: "Reset")
    AccountForm accountForm
  }
}
"#;
    let ios_graph = PcGraph::load(
        "composed_ios.pc",
        &MemoryFileLoader::default().with_file("composed_ios.pc", ios_src),
    )
    .expect("load composed ios graph");
    let ios_errors: Vec<_> = validate_graph(&ios_graph, &reg)
        .into_iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .collect();
    assert!(ios_errors.is_empty(), "composed SwiftUI schema errors: {ios_errors:#?}");

    let sw = compile_swiftui(&ios_graph).expect("compile composed SwiftUI");
    let swift = &sw.swift;

    // Verify SecureField, TextEditor, Stepper, and composed child hook forwarding!
    assert!(swift.contains("SecureField(\"API Secret\", text: passwordInput ?? .constant(password))"), "expected SecureField binding:\n{swift}");
    assert!(swift.contains("TextEditor(text: bioEditor ?? .constant(bio))"), "expected TextEditor binding:\n{swift}");
    assert!(swift.contains("Stepper(\"Retries\", value: retryStepper ?? .constant(Int(retryLimit)), in: 1...10, step: 1)"), "expected Stepper Int binding + range + step:\n{swift}");
    assert!(swift.contains("public var onResetChipTap: (@MainActor () -> Void)?"), "expected forwarded onResetChipTap on parent:\n{swift}");
    assert!(swift.contains("public var accountFormPasswordInput: Binding<String>?"), "expected forwarded accountFormPasswordInput:\n{swift}");
    assert!(swift.contains("public var onAccountFormPasswordInputSubmit: (@MainActor () -> Void)?"), "expected forwarded onAccountFormPasswordInputSubmit:\n{swift}");
    assert!(swift.contains("public var accountFormBioEditor: Binding<String>?"), "expected forwarded accountFormBioEditor:\n{swift}");
    assert!(swift.contains("public var accountFormRetryStepper: Binding<Int>?"), "expected forwarded accountFormRetryStepper:\n{swift}");
    assert!(swift.contains("public var onAccountFormSubmitButton: (@MainActor () -> Void)?"), "expected forwarded onAccountFormSubmitButton:\n{swift}");
    assert!(swift.contains("ChipButton(label: \"Reset\", onTap: onResetChipTap"), "expected forwarded ChipButton call:\n{swift}");
    assert!(
        swift.contains("AccountForm(passwordInput: accountFormPasswordInput, onPasswordInputSubmit: onAccountFormPasswordInputSubmit, bioEditor: accountFormBioEditor, retryStepper: accountFormRetryStepper, onSubmitButton: onAccountFormSubmitButton"),
        "expected forwarded AccountForm call:\n{swift}"
    );

    // Real Swift 6 runtime binary execution: compile & RUN a @MainActor test verifying
    // bindings write through and closures fire end-to-end (not just -typecheck)!
    if let Ok(sdk) = Command::new("xcrun").args(["--show-sdk-path"]).output() {
        if sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
            let tmp_src = std::env::temp_dir().join("paperclip_hooks_runtime_exec.swift");
            let tmp_bin = std::env::temp_dir().join("paperclip_hooks_runtime_exec_bin");
            let runner = format!(
                r#"{swift}

@MainActor
final class HookHarness {{
    var secret: String = ""
    var bio: String = ""
    var retries: Int = 2
    var resetCount: Int = 0
    var submitCount: Int = 0
    var savedCount: Int = 0
}}

@main
struct NamedHookRuntimeProof {{
    @MainActor
    static func main() {{
        let h = HookHarness()
        let screen = ComposedSettingsScreen(
            onResetChipTap: {{ h.resetCount += 1 }},
            accountFormPasswordInput: Binding(get: {{ h.secret }}, set: {{ h.secret = $0 }}),
            onAccountFormPasswordInputSubmit: {{ h.submitCount += 1 }},
            accountFormBioEditor: Binding(get: {{ h.bio }}, set: {{ h.bio = $0 }}),
            accountFormRetryStepper: Binding(get: {{ h.retries }}, set: {{ h.retries = $0 }}),
            onAccountFormSubmitButton: {{ h.savedCount += 1 }}
        )

        // Zero-arg preview also constructs cleanly at runtime
        _ = ComposedSettingsScreen()

        // Invoke forwarded closures & two-way Bindings directly and verify mutated state!
        screen.onResetChipTap?()
        screen.accountFormPasswordInput?.wrappedValue = "sk-prism-11-10"
        screen.onAccountFormPasswordInputSubmit?()
        screen.accountFormBioEditor?.wrappedValue = "Native SwiftUI + Metal"
        screen.accountFormRetryStepper?.wrappedValue = 7
        screen.onAccountFormSubmitButton?()

        assert(h.resetCount == 1, "expected onResetChipTap to fire")
        assert(h.secret == "sk-prism-11-10", "expected SecureField Binding write-through")
        assert(h.submitCount == 1, "expected onAccountFormPasswordInputSubmit to fire")
        assert(h.bio == "Native SwiftUI + Metal", "expected TextEditor Binding write-through")
        assert(h.retries == 7, "expected Stepper Binding<Int> write-through")
        assert(h.savedCount == 1, "expected onAccountFormSubmitButton to fire")
        print("OK: Verified live Swift 6 @MainActor hook execution & Binding write-through!")
    }}
}}
"#
            );
            std::fs::write(&tmp_src, &runner).unwrap();
            let build = Command::new("swiftc")
                .args([
                    "-parse-as-library",
                    "-swift-version",
                    "6",
                    "-sdk",
                    &sdk_path,
                    tmp_src.to_str().unwrap(),
                    "-o",
                    tmp_bin.to_str().unwrap(),
                ])
                .output()
                .expect("compile Swift 6 hook runtime binary");
            assert!(
                build.status.success(),
                "Swift 6 hook runtime binary compile FAILED:\n{}",
                String::from_utf8_lossy(&build.stderr)
            );
            let run = Command::new(&tmp_bin)
                .output()
                .expect("run Swift 6 hook runtime binary");
            let _ = std::fs::remove_file(&tmp_src);
            let _ = std::fs::remove_file(&tmp_bin);
            assert!(
                run.status.success(),
                "Swift 6 hook runtime binary execution FAILED:\nstdout: {}\nstderr: {}",
                String::from_utf8_lossy(&run.stdout),
                String::from_utf8_lossy(&run.stderr)
            );
        }
    }

    // Real iOS Simulator Swift 6 typecheck for SecureField + TextEditor + Stepper + Composed forwarding
    if let Ok(ios_sdk) = Command::new("xcrun")
        .env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
        .args(["--sdk", "iphonesimulator", "--show-sdk-path"])
        .output()
    {
        if ios_sdk.status.success() {
            let sdk_path = String::from_utf8_lossy(&ios_sdk.stdout).trim().to_string();
            let tmp = std::env::temp_dir().join("paperclip_composed_ios_sim_check.swift");
            std::fs::write(&tmp, swift).unwrap();
            let res = Command::new("xcrun")
                .env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
                .args([
                    "--sdk",
                    "iphonesimulator",
                    "swiftc",
                    "-typecheck",
                    "-swift-version",
                    "6",
                    "-target",
                    "arm64-apple-ios17.0-simulator",
                    "-sdk",
                    &sdk_path,
                    tmp.to_str().unwrap(),
                ])
                .output()
                .expect("run iOS simulator swiftc");
            let _ = std::fs::remove_file(&tmp);
            assert!(
                res.status.success(),
                "Composed iOS Simulator Swift 6 typecheck FAILED:\n{}\n--- swift ---\n{swift}",
                String::from_utf8_lossy(&res.stderr)
            );
        }
    }

    // 2. Jetpack Compose: Material 3 native control styling (ButtonDefaults/SwitchDefaults/SliderDefaults/OutlinedTextFieldDefaults)
    //    + Composed Component Forwarding!
    let compose_src = r#"
target compose

public component StyledChip {
  prop label: string = "All"

  render Button root {
    style {
      background: #b65a18
      color: #ffffff
      borderRadius: 999px
      padding: 8px 14px
    }
    Text chipLabel { text label }
  }
}

public component StyledFilters {
  prop query: string = ""
  prop savedOnly: bool = false
  prop threshold: number = 3

  render Column root {
    TextField searchInput(placeholder: "Filter...", text: query, submitLabel: "search", tint: #b65a18) {
      style {
        background: #f5f2ec
        color: #1c1917
        borderRadius: 12px
      }
    }
    Switch savedToggle(checked: savedOnly, tint: #b65a18)
    Slider claimsSlider(value: threshold, min: 1, max: 10, step: 1, tint: #b65a18)
  }
}

public component ComposedAndroidScreen {
  render Column root {
    StyledChip allChip(label: "All")
    StyledFilters filters
  }
}
"#;
    let c_graph = PcGraph::load(
        "composed_compose.pc",
        &MemoryFileLoader::default().with_file("composed_compose.pc", compose_src),
    )
    .expect("load composed compose graph");
    let c_errors: Vec<_> = validate_graph(&c_graph, &reg)
        .into_iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .collect();
    assert!(c_errors.is_empty(), "composed Compose schema errors: {c_errors:#?}");

    let kt = compile_compose(&c_graph).expect("compile composed Compose");
    let kotlin = &kt.kotlin;

    // Native Material 3 control styling (never painting background behind Button via Modifier.background!)
    assert!(kotlin.contains("import androidx.compose.material3.ButtonDefaults"), "expected ButtonDefaults import:\n{kotlin}");
    assert!(kotlin.contains("import androidx.compose.material3.OutlinedTextFieldDefaults"), "expected OutlinedTextFieldDefaults import:\n{kotlin}");
    assert!(kotlin.contains("import androidx.compose.material3.SwitchDefaults"), "expected SwitchDefaults import:\n{kotlin}");
    assert!(kotlin.contains("import androidx.compose.material3.SliderDefaults"), "expected SliderDefaults import:\n{kotlin}");
    assert!(
        kotlin.contains("shape = RoundedCornerShape(")
            && kotlin.contains("999.dp")
            && kotlin.contains("colors = ButtonDefaults.buttonColors(containerColor = ")
            && kotlin.contains("Color(0xFFB65A18)")
            && kotlin.contains("contentColor = Color(0xFFFFFFFF))")
            && kotlin.contains("contentPadding = ")
            && kotlin.contains("PaddingValues(horizontal = 14.dp, vertical = 8.dp)"),
        "expected native Material 3 Button shape/colors/contentPadding:\n{kotlin}"
    );
    assert!(
        !kotlin.contains("Button(onClick = { onClick?.invoke() }, modifier = modifier.clip(")
            && !kotlin.contains("Button(onClick = { onClick?.invoke() }, modifier = modifier.background("),
        "Button must NOT paint background/clip on outer Modifier instead of M3 ButtonDefaults/shape:\n{kotlin}"
    );
    assert!(
        kotlin.contains("OutlinedTextFieldDefaults.colors(focusedContainerColor = ")
            && kotlin.contains("Color(0xFFF5F2EC)")
            && kotlin.contains("focusedTextColor = Color(0xFF1C1917), unfocusedTextColor = Color(0xFF1C1917), focusedBorderColor = Color(0xFFB65A18), cursorColor = Color(0xFFB65A18))"),
        "expected native Material 3 OutlinedTextFieldDefaults.colors:\n{kotlin}"
    );
    assert!(
        kotlin.contains("SwitchDefaults.colors(checkedTrackColor = Color(0xFFB65A18))"),
        "expected native Material 3 SwitchDefaults.colors:\n{kotlin}"
    );
    assert!(
        kotlin.contains("SliderDefaults.colors(thumbColor = Color(0xFFB65A18), activeTrackColor = Color(0xFFB65A18))"),
        "expected native Material 3 SliderDefaults.colors:\n{kotlin}"
    );

    // Composed component callback forwarding in Compose
    assert!(kotlin.contains("onAllChipClick: (() -> Unit)? = null"), "expected forwarded onAllChipClick:\n{kotlin}");
    assert!(kotlin.contains("onFiltersSearchInputChange: ((String) -> Unit)? = null"), "expected forwarded onFiltersSearchInputChange:\n{kotlin}");
    assert!(kotlin.contains("onFiltersSearchInputSubmit: (() -> Unit)? = null"), "expected forwarded onFiltersSearchInputSubmit:\n{kotlin}");
    assert!(kotlin.contains("onFiltersSavedToggleChange: ((Boolean) -> Unit)? = null"), "expected forwarded onFiltersSavedToggleChange:\n{kotlin}");
    assert!(kotlin.contains("onFiltersClaimsSliderChange: ((Float) -> Unit)? = null"), "expected forwarded onFiltersClaimsSliderChange:\n{kotlin}");
    assert!(kotlin.contains("StyledChip(label = \"All\", onClick = onAllChipClick"), "expected forwarded StyledChip call:\n{kotlin}");
    assert!(
        kotlin.contains("StyledFilters(onSearchInputChange = onFiltersSearchInputChange, onSearchInputSubmit = onFiltersSearchInputSubmit, onSavedToggleChange = onFiltersSavedToggleChange, onClaimsSliderChange = onFiltersClaimsSliderChange"),
        "expected forwarded StyledFilters call:\n{kotlin}"
    );
}
