use paperclip::{validate_graph, DiagnosticSeverity, MemoryFileLoader, PcGraph, TargetSchemaRegistry};
use paperclip_native::{
    compile_compose, compile_swiftui, compose_schema, swiftui_schema,
};

const PROPS_PC: &str = r#"
public type CardProps = {
  title: string,
  padding?: number,
  children?: slot,
}
"#;

const SWIFT_PRISM_PC: &str = r#"
target swiftui
import "./props.pc" as api

public component Card implements api.CardProps {
  script(import: "PrismKit", target: "swiftui", name: "PrismCard")
  prop title: string
  prop padding?: number = 16
  prop children?: slot
}
"#;

const SWIFT_SCREEN_PC: &str = r#"
target swiftui
import "./prism_ios.pc" as prism

public component SignalsView {
  render VStack {
    prism.Card(padding: 20, title: "Daily Signals") {
      Text { text "42 claims" }
    }
  }
}
"#;

const COMPOSE_PRISM_PC: &str = r#"
target compose
import "./props.pc" as api

public component Card implements api.CardProps {
  script(import: "com.fourthplaces.prism.PrismCard", target: "compose", name: "PrismCard")
  prop title: string
  prop padding?: number = 16
  prop children?: slot
}
"#;

const COMPOSE_SCREEN_PC: &str = r#"
target compose
import "./prism_android.pc" as prism

public component SignalsScreen {
  render Column {
    prism.Card(padding: 20, title: "Daily Signals") {
      Text { text "42 claims" }
    }
  }
}
"#;

#[test]
fn external_script_components_lower_cleanly_on_swiftui_and_compose_in_declared_prop_order() {
    let mut reg = TargetSchemaRegistry::new();
    reg.register(swiftui_schema());
    reg.register(compose_schema());

    let loader = MemoryFileLoader::default()
        .with_file("props.pc", PROPS_PC)
        .with_file("prism_ios.pc", SWIFT_PRISM_PC)
        .with_file("ios_screen.pc", SWIFT_SCREEN_PC)
        .with_file("prism_android.pc", COMPOSE_PRISM_PC)
        .with_file("android_screen.pc", COMPOSE_SCREEN_PC);

    // 1. SwiftUI: imports PrismKit, emits PrismCard with args in declared `title, padding` order!
    let swift_graph = PcGraph::load("ios_screen.pc", &loader).expect("load swift graph");
    let swift_diags = validate_graph(&swift_graph, &reg);
    let swift_errs: Vec<_> = swift_diags
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error || d.code == "pc.empty_render")
        .collect();
    assert!(swift_errs.is_empty(), "swift errors: {swift_errs:#?}");

    let swift_out = compile_swiftui(&swift_graph).expect("compile swiftui");
    assert!(
        swift_out.swift.contains("import PrismKit"),
        "expected import PrismKit:\n{}",
        swift_out.swift
    );
    assert!(
        swift_out
            .swift
            .contains("PrismCard(title: \"Daily Signals\", padding: 20) {"),
        "expected SwiftUI call with declared prop order (title before padding):\n{}",
        swift_out.swift
    );

    // 2. Compose: imports com.fourthplaces.prism.PrismCard and emits PrismCard(...)
    let compose_graph = PcGraph::load("android_screen.pc", &loader).expect("load compose graph");
    let compose_diags = validate_graph(&compose_graph, &reg);
    let compose_errs: Vec<_> = compose_diags
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error || d.code == "pc.empty_render")
        .collect();
    assert!(compose_errs.is_empty(), "compose errors: {compose_errs:#?}");

    let compose_out = compile_compose(&compose_graph).expect("compile compose");
    assert!(
        compose_out
            .kotlin
            .contains("import com.fourthplaces.prism.PrismCard"),
        "expected Kotlin import:\n{}",
        compose_out.kotlin
    );
    assert!(
        compose_out
            .kotlin
            .contains("PrismCard(title = \"Daily Signals\", padding = 20f) {"),
        "expected Compose call in declared prop order:\n{}",
        compose_out.kotlin
    );
}
