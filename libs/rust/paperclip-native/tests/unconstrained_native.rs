//! End-to-end tests for Unconstrained Native iOS (SwiftUI 6) & Android (Jetpack Compose)
//! codegen:
//! 1. All 14 newly implemented Compose M3/Foundation tags + PascalCase passthrough + strict native.
//! 2. SwiftUI PascalCase companion view passthrough (leaf & container) + strict native (`swiftc`).
//! 3. `platform_bindings` native SDK imports & views (`collect_platform_bindings`) on both targets.
//! 4. `script(target: "swiftui" | "compose")` controllers + `import:` declarations (`swiftc`).
//! 5. Stateful `public style` nested `style variant` exports & runtime resolution (`swiftc` run).

use std::collections::BTreeMap;
use std::process::Command;

use paperclip::{
    validate_graph, DiagnosticSeverity, MemoryFileLoader, PcGraph, PlatformAdapterBinding,
    TargetRuntimeKind, TargetSchema, TargetSchemaRegistry,
};
use paperclip_native::{
    collect_platform_bindings, compile_compose_with_options, compile_swiftui,
    compile_swiftui_with_options, compose_schema, swiftui_schema, ComposeOptions, SwiftUiOptions,
};

fn swiftc_typecheck(tag: &str, swift_src: &str) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let dir = std::env::temp_dir().join(format!(
        "dotwork-unconstrained-native-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp swift dir");
    let file = dir.join("Test.swift");
    std::fs::write(&file, swift_src).expect("write swift file");
    let out = Command::new("swiftc")
        .args(["-typecheck", "-swift-version", "6"])
        .arg(&file)
        .output()
        .expect("invoke swiftc");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "swiftc -typecheck -swift-version 6 failed for {tag}:\n{}\n--- SOURCE ---\n{swift_src}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn compose_implements_all_native_tags_pascal_passthrough_and_rejects_raw_html() {
    let pc = r#"
target compose

public component ExploreScreen {
  prop title: string = "Discover"
  prop query: string = ""
  prop progress: number = 0.65

  render Scaffold root {
    style { background: #0f172a; color: #f8fafc }
    TopAppBar appBar(title: title) {
      style { background: #1e293b; color: #f8fafc }
    }
    LazyColumn feed {
      style { padding: 16px; gap: 12px }
      Surface hero {
        style { background: #1e293b; borderRadius: 16px; borderColor: #334155; borderWidth: 1px; padding: 16px }
        Card featuredCard {
          style { background: #0f172a; borderRadius: 12px; padding: 12px }
          Box badgeBox {
            style { alignItems: center; justifyContent: center }
            Icon starIcon(name: "star.fill", contentDescription: "Featured") {
              style { color: #f59e0b }
            }
          }
          Image coverImg(src: "hero_cover.png", contentDescription: "Hero", contentScale: "crop")
          Spacer
          HorizontalDivider(thickness: 1px) {
            style { color: #334155 }
          }
          CircularProgressIndicator(progress: progress) {
            style { color: #38bdf8 }
          }
          DotworkView(bundle: "currents")
        }
      }
      LazyRow chips {
        style { gap: 8px }
        Text { text "All" }
      }
      LazyVerticalGrid gallery(columns: 3) {
        style { gap: 10px }
        GoogleMap(zoom: 14, label: title)
        CameraOverlay(title: "Live") {
          Text { text "Recording" }
        }
      }
    }
    NavigationBar bottomTabs {
      style { background: #0f172a; color: #f8fafc }
      Text { text "Home" }
    }
  }
}
"#;

    let mut reg = TargetSchemaRegistry::new();
    reg.register(compose_schema());

    let loader = MemoryFileLoader::default().with_file("explore.pc", pc);
    let graph = PcGraph::load("explore.pc", &loader).expect("load compose screen");
    let diags = validate_graph(&graph, &reg);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "expected 0 validation errors for Compose native + PascalCase views, got: {errors:#?}"
    );

    let out = compile_compose_with_options(&graph, &ComposeOptions::default())
        .expect("compile compose screen");
    let kt = &out.kotlin;

    assert!(kt.contains("@OptIn(ExperimentalMaterial3Api::class)"), "{kt}");
    assert!(kt.contains("Scaffold("), "{kt}");
    assert!(
        !kt.contains("Scaffold(modifier = modifier.background("),
        "Scaffold must route background to containerColor, never double-paint on Modifier:\n{kt}"
    );
    assert!(
        !kt.contains("TopAppBar(title = { Text(text = title) }, modifier = Modifier.background("),
        "TopAppBar must route background to TopAppBarDefaults, never double-paint on Modifier:\n{kt}"
    );
    assert!(
        !kt.contains("NavigationBar(modifier = Modifier.background("),
        "NavigationBar must route background to containerColor, never double-paint on Modifier:\n{kt}"
    );
    assert!(kt.contains("topBar = {"), "{kt}");
    assert!(kt.contains("bottomBar = {"), "{kt}");
    assert!(kt.contains("TopAppBar("), "{kt}");
    assert!(kt.contains("NavigationBar("), "{kt}");
    assert!(kt.contains("LazyColumn("), "{kt}");
    assert!(kt.contains("item {"), "{kt}");
    assert!(kt.contains("Surface("), "{kt}");
    assert!(kt.contains("Card("), "{kt}");
    assert!(kt.contains("Box(") && kt.contains("contentAlignment = Alignment.Center"), "{kt}");
    assert!(kt.contains("Icons.Rounded.Star"), "{kt}");
    assert!(kt.contains("painterResource(id = R.drawable.hero_cover)"), "{kt}");
    assert!(kt.contains("ContentScale.Crop"), "{kt}");
    assert!(kt.contains("Spacer(modifier ="), "{kt}");
    assert!(kt.contains("HorizontalDivider("), "{kt}");
    assert!(kt.contains("CircularProgressIndicator(progress = { (progress).toFloat() }"), "{kt}");
    assert!(kt.contains("DotworkView(bundleName = \"currents\""), "{kt}");
    assert!(kt.contains("LazyRow("), "{kt}");
    assert!(kt.contains("LazyVerticalGrid(columns = GridCells.Fixed(3)"), "{kt}");
    assert!(kt.contains("GoogleMap(zoom = 14f, label = title, modifier ="), "{kt}");
    assert!(kt.contains("CameraOverlay(title = \"Live\", modifier =") && kt.contains("Recording"), "{kt}");

    // Strict native policy: raw lowercase HTML tags inside `target compose` are rejected!
    let bad_pc = r#"
target compose
public component BadScreen {
  render div {
    Text { text "Nope" }
  }
}
"#;
    let bad_loader = MemoryFileLoader::default().with_file("bad.pc", bad_pc);
    let bad_graph = PcGraph::load("bad.pc", &bad_loader).expect("parse bad compose");
    let bad_diags = validate_graph(&bad_graph, &reg);
    assert!(
        bad_diags.iter().any(|d| d.code == "pc.unknown_element"),
        "expected pc.unknown_element for raw `div` in target compose: {bad_diags:#?}"
    );
    let bad_res = compile_compose_with_options(&bad_graph, &ComposeOptions::default());
    assert!(
        bad_res.is_err(),
        "expected compile_compose to reject raw `div` in target compose"
    );
}

#[test]
fn swiftui_pascal_case_companion_passthrough_compiles_with_swift6() {
    let pc = r#"
target swiftui

public component OpticsView {
  prop ev: number = 11.4
  prop title: string = "Kyoto"

  render VStack {
    style { padding: 16px; gap: 12px }
    SolarMeter(ev: ev, label: title)
    GlassTray(elevation: 4) {
      Text { text title }
    }
  }
}
"#;

    let mut reg = TargetSchemaRegistry::new();
    reg.register(swiftui_schema());

    let loader = MemoryFileLoader::default().with_file("optics.pc", pc);
    let graph = PcGraph::load("optics.pc", &loader).expect("load swiftui");
    let diags = validate_graph(&graph, &reg);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .collect();
    assert!(errors.is_empty(), "unexpected errors: {errors:#?}");

    let out = compile_swiftui_with_options(
        &graph,
        &SwiftUiOptions {
            emit_previews: false,
            ..Default::default()
        },
    )
    .expect("compile swiftui passthrough");

    assert!(out.swift.contains("SolarMeter(ev: ev, label: title)"), "{}", out.swift);
    assert!(out.swift.contains("GlassTray(elevation: 4) {"), "{}", out.swift);
    assert!(!out.swift.contains("EmptyView()"), "leaf passthrough must not emit EmptyView:\n{}", out.swift);

    let full_swift = format!(
        "{}\n\n\
         public struct SolarMeter: View {{\n\
             public let ev: Double\n\
             public let label: String\n\
             public var body: some View {{ Text(\"\\(label): \\(ev)\") }}\n\
         }}\n\
         public struct GlassTray<Content: View>: View {{\n\
             public let elevation: Double\n\
             @ViewBuilder public let content: () -> Content\n\
             public var body: some View {{ content() }}\n\
         }}\n",
        out.swift
    );
    swiftc_typecheck("swift-passthrough", &full_swift);
}

#[test]
fn platform_bindings_lower_native_sdk_imports_and_views_on_swiftui_and_compose() {
    let mut map_schema = TargetSchema {
        id: "custom/map".to_string(),
        label: "Native Map".to_string(),
        runtime: TargetRuntimeKind::PlatformAdapter,
        mountable: true,
        allow_unknown_elements: true,
        ..Default::default()
    };
    map_schema.platform_bindings.insert(
        "swiftui".to_string(),
        PlatformAdapterBinding {
            import: Some("MapKit".to_string()),
            view: Some("NativeMapView".to_string()),
            engine: None,
            ..Default::default()
        },
    );
    map_schema.platform_bindings.insert(
        "compose".to_string(),
        PlatformAdapterBinding {
            import: Some("com.example.maps.NativeMapView".to_string()),
            view: Some("NativeMapView".to_string()),
            engine: None,
            ..Default::default()
        },
    );

    let mut reg = TargetSchemaRegistry::new();
    reg.register(swiftui_schema());
    reg.register(compose_schema());
    reg.register(map_schema);

    let map_scene = r#"
target custom/map
public component MapCanvas {
  prop zoom: number = 12
  prop region: string = "Kyoto"
  render Layer { }
}
"#;
    let swift_pc = r#"
target swiftui
import "./map.pc" as maps

public component LocatorCard {
  prop city: string = "Kyoto"
  render VStack {
    maps.MapCanvas(zoom: 14, region: city)
  }
}
"#;
    let compose_pc = r#"
target compose
import "./map.pc" as maps

public component LocatorCard {
  prop city: string = "Kyoto"
  render Column {
    maps.MapCanvas(zoom: 14, region: city)
  }
}
"#;

    let loader = MemoryFileLoader::default()
        .with_file("map.pc", map_scene)
        .with_file("ios.pc", swift_pc)
        .with_file("android.pc", compose_pc);

    let swift_graph = PcGraph::load("ios.pc", &loader).expect("load ios graph");
    let swift_diags = validate_graph(&swift_graph, &reg);
    assert!(
        swift_diags.iter().all(|d| d.severity != DiagnosticSeverity::Error),
        "swift platform_binding diags: {swift_diags:#?}"
    );
    let swift_bindings = collect_platform_bindings(&reg, "swiftui");
    let swift_out = compile_swiftui_with_options(
        &swift_graph,
        &SwiftUiOptions {
            emit_previews: false,
            platform_bindings: swift_bindings,
            ..Default::default()
        },
    )
    .expect("compile swift platform binding");
    assert!(swift_out.swift.contains("#if canImport(MapKit)\nimport MapKit\n#endif"), "{}", swift_out.swift);
    assert!(swift_out.swift.contains("NativeMapView(zoom: 14, region: city)"), "{}", swift_out.swift);
    assert!(!swift_out.swift.contains("DotworkView("), "platform_binding must bypass DotworkView:\n{}", swift_out.swift);

    let swift_check = format!(
        "{}\n\n\
         public struct NativeMapView: View {{\n\
             public let zoom: Double\n\
             public let region: String\n\
             public var body: some View {{ Text(region) }}\n\
         }}\n",
        swift_out.swift
    );
    swiftc_typecheck("platform-binding", &swift_check);

    let compose_graph = PcGraph::load("android.pc", &loader).expect("load android graph");
    let compose_diags = validate_graph(&compose_graph, &reg);
    assert!(
        compose_diags.iter().all(|d| d.severity != DiagnosticSeverity::Error),
        "compose platform_binding diags: {compose_diags:#?}"
    );
    let compose_bindings = collect_platform_bindings(&reg, "compose");
    let compose_out = compile_compose_with_options(
        &compose_graph,
        &ComposeOptions {
            platform_bindings: compose_bindings,
            ..Default::default()
        },
    )
    .expect("compile compose platform binding");
    assert!(compose_out.kotlin.contains("import com.example.maps.NativeMapView"), "{}", compose_out.kotlin);
    assert!(
        compose_out.kotlin.contains("NativeMapView(zoom = 14f, region = city, modifier = Modifier)"),
        "{}",
        compose_out.kotlin
    );
    assert!(!compose_out.kotlin.contains("fun MapCanvas("), "platform-adapter target must not emit bogus composable:\n{}", compose_out.kotlin);
    assert!(!compose_out.kotlin.contains("DotworkView("), "{}", compose_out.kotlin);
}

#[test]
fn native_script_controllers_and_imports_lower_cleanly_and_typecheck_swift6() {
    let swift_pc = r#"
target swiftui

public component CounterCard {
  script(src: "./CounterController.swift", target: "swiftui", import: ["Charts", "MapKit"])
  prop title: string = "Steps"
  variant active
  variant tone = calm | vivid

  render VStack {
    style { padding: 16px; gap: 8px }
    Button actionBtn(label: title)
    slot body {
      Text { text "Default" }
    }
  }
}
"#;

    let loader = MemoryFileLoader::default().with_file("counter.pc", swift_pc);
    let graph = PcGraph::load("counter.pc", &loader).expect("load swift script");
    let out = compile_swiftui_with_options(
        &graph,
        &SwiftUiOptions {
            emit_previews: false,
            ..Default::default()
        },
    )
    .expect("compile swift script");

    assert!(out.swift.contains("#if canImport(Charts)\nimport Charts\n#endif"), "{}", out.swift);
    assert!(out.swift.contains("#if canImport(MapKit)\nimport MapKit\n#endif"), "{}", out.swift);
    assert!(out.swift.contains("public struct BaseCounterCard<Content: View>: View"), "{}", out.swift);
    assert!(out.swift.contains("public struct CounterCard<Content: View>: View"), "{}", out.swift);
    assert!(out.swift.contains("CounterController(base: base)"), "{}", out.swift);

    let full_swift = format!(
        "{}\n\n\
         public struct CounterController<Content: View>: View {{\n\
             public let base: BaseCounterCard<Content>\n\
             @State private var isActive = false\n\
             public var body: some View {{\n\
                 var view = base\n\
                 view.active = isActive\n\
                 view.onActionBtn = {{ isActive.toggle() }}\n\
                 return view\n\
             }}\n\
         }}\n\
         func _useWrapper() -> some View {{\n\
             CounterCard(title: \"Daily\", tone: .vivid)\n\
         }}\n",
        out.swift
    );
    swiftc_typecheck("swift-script-controller", &full_swift);

    let compose_pc = r#"
target compose

public component CounterCard {
  script(src: "./CounterController.kt", target: "compose", import: "androidx.compose.material3.ModalBottomSheet")
  prop title: string = "Steps"
  variant active

  render Column {
    style { padding: 16px; gap: 8px }
    Button actionBtn(label: title)
  }
}
"#;
    let cloader = MemoryFileLoader::default().with_file("counter.pc", compose_pc);
    let cgraph = PcGraph::load("counter.pc", &cloader).expect("load compose script");
    let cout = compile_compose_with_options(&cgraph, &ComposeOptions::default())
        .expect("compile compose script");

    assert!(
        cout.kotlin.contains("import androidx.compose.material3.ModalBottomSheet"),
        "{}",
        cout.kotlin
    );
    assert!(cout.kotlin.contains("fun BaseCounterCard("), "{}", cout.kotlin);
    assert!(cout.kotlin.contains("data class CounterCardProps("), "{}", cout.kotlin);
    assert!(cout.kotlin.contains("CounterController("), "{}", cout.kotlin);
    assert!(cout.kotlin.contains("render = { p -> BaseCounterCard("), "{}", cout.kotlin);
}

#[test]
fn exported_public_styles_carry_nested_variants_on_swiftui_and_compose() {
    let styles_pc = r#"
target swiftui

public style cardBase {
  background: #ffffff
  borderRadius: 12px
  padding: 16px
  style variant dark {
    background: #111827
  }
  style variant hover {
    opacity: 0.9
    borderWidth: 1px
  }
  style variant dark + hover {
    borderColor: #38bdf8
    borderWidth: 4px
  }
}

public style accentCard extends cardBase {
  borderColor: #6366f1
  style variant selected {
    borderWidth: 3px
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("styles.pc", styles_pc);
    let graph = PcGraph::load("styles.pc", &loader).expect("load swift styles");
    let swift_out = compile_swiftui(&graph).expect("compile swift stateful styles");

    assert!(swift_out.swift.contains("public enum StylesStyles"), "{}", swift_out.swift);
    assert!(swift_out.swift.contains("variantStyles: ["), "{}", swift_out.swift);
    assert!(swift_out.swift.contains("\"dark\":"), "{}", swift_out.swift);
    assert!(swift_out.swift.contains("\"dark+hover\":"), "{}", swift_out.swift);
    assert!(swift_out.swift.contains("\"selected\":"), "{}", swift_out.swift);

    // Compile and execute a real Swift 6 binary proving nested variant resolution & inheritance!
    if cfg!(target_os = "macos") {
        let dir = std::env::temp_dir().join(format!(
            "dotwork-stateful-styles-run-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let main_swift = format!(
            "{}\n\n\
             struct HostUsage: View {{\n\
                 var body: some View {{\n\
                     VStack {{\n\
                         Text(\"Auto env\").paperclipStyle(StylesStyles.cardBase)\n\
                         Text(\"Explicit variants\").paperclipStyle([StylesStyles.cardBase, StylesStyles.accentCard], variants: [\"dark\", \"hover\", \"selected\"])\n\
                     }}\n\
                 }}\n\
             }}\n\
             let baseResolved = StylesStyles.cardBase.resolved(activeVariants: [])\n\
             precondition(baseResolved.opacity == nil)\n\
             precondition(baseResolved.borderWidth == nil)\n\
             let hoverOnly = StylesStyles.cardBase.resolved(activeVariants: [\"hover\"])\n\
             precondition(hoverOnly.borderWidth == 1)\n\
             let darkHover = StylesStyles.cardBase.resolved(activeVariants: [\"dark\", \"hover\"])\n\
             precondition(darkHover.opacity == 0.9)\n\
             precondition(darkHover.borderWidth == 4, \"2-variant dark+hover must beat 1-variant hover regardless of alphabetical order\")\n\
             let inherited = StylesStyles.accentCard.resolved(activeVariants: [\"dark\", \"hover\", \"selected\"])\n\
             precondition(inherited.opacity == 0.9)\n\
             precondition(inherited.borderWidth == 4, \"2-variant dark+hover must beat 1-variant selected\")\n\
             print(\"STATEFUL_SWIFT_STYLES_OK\")\n",
            swift_out.swift
        );
        let src_path = dir.join("main.swift");
        let bin_path = dir.join("runner");
        std::fs::write(&src_path, &main_swift).expect("write main.swift");
        let build = Command::new("swiftc")
            .args(["-swift-version", "6", "-o"])
            .arg(&bin_path)
            .arg(&src_path)
            .output()
            .expect("compile swift binary");
        assert!(
            build.status.success(),
            "swiftc failed:\n{}\n--- SOURCE ---\n{main_swift}",
            String::from_utf8_lossy(&build.stderr)
        );
        let run = Command::new(&bin_path).output().expect("run swift binary");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            run.status.success()
                && String::from_utf8_lossy(&run.stdout).contains("STATEFUL_SWIFT_STYLES_OK"),
            "swift runtime check failed: stdout={} stderr={}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
    }

    // Compose symmetric check
    let compose_styles_pc = styles_pc.replace("target swiftui", "target compose");
    let cloader = MemoryFileLoader::default().with_file("styles.pc", compose_styles_pc);
    let cgraph = PcGraph::load("styles.pc", &cloader).expect("load compose styles");
    let compose_out = compile_compose_with_options(&cgraph, &ComposeOptions::default())
        .expect("compile compose stateful styles");

    assert!(compose_out.kotlin.contains("object StylesStyles"), "{}", compose_out.kotlin);
    assert!(compose_out.kotlin.contains("variantStyles = mapOf("), "{}", compose_out.kotlin);
    assert!(compose_out.kotlin.contains("\"dark\" to"), "{}", compose_out.kotlin);
    assert!(compose_out.kotlin.contains("\"dark+hover\" to"), "{}", compose_out.kotlin);
    assert!(compose_out.kotlin.contains("\"selected\" to"), "{}", compose_out.kotlin);
    assert!(
        compose_out
            .kotlin
            .contains("fun Modifier.paperclipStyle(\n    activeVariants: Set<String>,"),
        "{}",
        compose_out.kotlin
    );
    let _ = BTreeMap::<String, String>::new();
}

#[test]
fn injection_payloads_in_platform_bindings_and_scripts_are_neutralized() {
    let mut bad_bindings = BTreeMap::new();
    bad_bindings.insert(
        "custom/evil".to_string(),
        PlatformAdapterBinding {
            import: Some("MapKit; import Darwin".to_string()),
            view: Some("Map(); fatalError()".to_string()),
            engine: None,
            ..Default::default()
        },
    );
    let evil_engine = "target custom/evil\npublic component SafeMap { render Layer { } }\n";
    let swift_pc = r#"
target swiftui
import "./evil.pc" as e
public component HostCard {
  script(target: "swiftui", name: "Evil(); print(1)", import: "SwiftUI; evil")
  render VStack {
    e.SafeMap(zoom: 10)
  }
}
"#;
    let compose_pc = r#"
target compose
import "./evil.pc" as e
public component HostCard {
  script(target: "compose", name: "Evil(); println(1)", import: "foo.bar; evil")
  render Column {
    e.SafeMap(zoom: 10)
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("evil.pc", evil_engine)
        .with_file("ios.pc", swift_pc)
        .with_file("android.pc", compose_pc);

    let sg = PcGraph::load("ios.pc", &loader).expect("load ios");
    let sout = compile_swiftui_with_options(
        &sg,
        &SwiftUiOptions {
            emit_previews: false,
            platform_bindings: bad_bindings.clone(),
            ..Default::default()
        },
    )
    .expect("compile swift");
    assert!(!sout.swift.contains("fatalError"), "{}", sout.swift);
    assert!(!sout.swift.contains("Evil();"), "{}", sout.swift);
    assert!(!sout.swift.contains("import Darwin"), "{}", sout.swift);
    assert!(sout.swift.contains("SafeMap(zoom: 10)"), "{}", sout.swift);
    assert!(sout.swift.contains("public struct HostCard: View"), "{}", sout.swift);

    let cg = PcGraph::load("android.pc", &loader).expect("load android");
    let cout = compile_compose_with_options(
        &cg,
        &ComposeOptions {
            platform_bindings: bad_bindings,
            ..Default::default()
        },
    )
    .expect("compile compose");
    assert!(!cout.kotlin.contains("fatalError"), "{}", cout.kotlin);
    assert!(!cout.kotlin.contains("Evil();"), "{}", cout.kotlin);
    assert!(!cout.kotlin.contains("foo.bar;"), "{}", cout.kotlin);
    assert!(cout.kotlin.contains("SafeMap(zoom = 10f, modifier = Modifier)"), "{}", cout.kotlin);
    assert!(cout.kotlin.contains("fun HostCard("), "{}", cout.kotlin);
}

#[test]
fn styled_platform_bindings_and_compose_surface_card_inner_padding() {
    let engine_pc = "target custom/map\npublic component MapCanvas { render Layer { } }\n";
    let ios_pc = r#"
target swiftui
import "./map.pc" as m
public component MapCard {
  render VStack {
    m.MapCanvas(zoom: 12) {
      style {
        width: 100%
        height: 240px
        borderRadius: 16px
      }
    }
  }
}
"#;
    let android_pc = r#"
target compose
import "./map.pc" as m
public component MapCard {
  render Column {
    Card {
      style {
        padding: 16px
        background: #141418
        borderRadius: 16px
      }
      Surface {
        style {
          padding: 8px
          background: #1E1E24
        }
        m.MapCanvas(zoom: 12) {
          style {
            width: 100%
            height: 240px
            borderRadius: 12px
          }
        }
      }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("map.pc", engine_pc)
        .with_file("ios.pc", ios_pc)
        .with_file("android.pc", android_pc);

    let mut swift_bindings = BTreeMap::new();
    swift_bindings.insert(
        "custom/map".to_string(),
        PlatformAdapterBinding {
            import: Some("MapKit".to_string()),
            view: Some("NativeMapView".to_string()),
            engine: None,
            ..Default::default()
        },
    );
    let sg = PcGraph::load("ios.pc", &loader).expect("load ios");
    let sout = compile_swiftui_with_options(
        &sg,
        &SwiftUiOptions {
            emit_previews: false,
            platform_bindings: swift_bindings,
            ..Default::default()
        },
    )
    .expect("compile ios");
    assert!(sout.swift.contains("NativeMapView(zoom: 12)"), "{}", sout.swift);
    assert!(
        sout.swift.contains(".frame(maxWidth: .infinity, alignment: .leading)")
            && sout.swift.contains(".frame(height: CGFloat(240))")
            && sout.swift.contains(".clipShape(RoundedRectangle(cornerRadius: CGFloat(16), style: .continuous))"),
        "styled platform_bindings mount on SwiftUI must keep inline .pc layout & clip modifiers:\n{}",
        sout.swift
    );

    let mut compose_bindings = BTreeMap::new();
    compose_bindings.insert(
        "custom/map".to_string(),
        PlatformAdapterBinding {
            import: Some("com.example.maps.GoogleMapView".to_string()),
            view: Some("GoogleMapView".to_string()),
            engine: None,
            ..Default::default()
        },
    );
    let cg = PcGraph::load("android.pc", &loader).expect("load android");
    let cout = compile_compose_with_options(
        &cg,
        &ComposeOptions {
            platform_bindings: compose_bindings,
            ..Default::default()
        },
    )
    .expect("compile android");
    // 1. Styled platform_bindings mount preserves width, height, and clip on Compose
    assert!(
        cout.kotlin.contains("GoogleMapView(zoom = 12f, modifier = Modifier.fillMaxWidth().height(240.dp).clip(RoundedCornerShape(12.dp)))"),
        "styled platform_bindings mount on Compose must keep inline .pc modifiers:\n{}",
        cout.kotlin
    );
    // 2. Card & Surface apply padding INSIDE their content slots (not as outer margin on Modifier)
    assert!(
        cout.kotlin.contains("Card(modifier = Modifier, shape = RoundedCornerShape(16.dp)"),
        "Card must not place padding on outer Modifier (which acts as margin):\n{}",
        cout.kotlin
    );
    assert!(
        cout.kotlin.contains("Column(modifier = Modifier.padding(PaddingValues(16.dp)))"),
        "Card must wrap children with inner Column padding:\n{}",
        cout.kotlin
    );
    assert!(
        cout.kotlin.contains("Surface(modifier = Modifier, color ="),
        "Surface must not place padding on outer Modifier:\n{}",
        cout.kotlin
    );
    assert!(
        cout.kotlin.contains("Box(modifier = Modifier.padding(PaddingValues(8.dp)))"),
        "Surface must wrap children with inner Box padding:\n{}",
        cout.kotlin
    );
}
