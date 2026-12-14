use std::collections::BTreeMap;

use paperclip::{
    parse_document, serialize_document, validate_graph, ContractTargetStatus, DiagnosticSeverity,
    DotworkProjectConfig, ElementSchema, MemoryFileLoader, PcGraph, PrimitiveType,
    TargetRuntimeKind, TargetSchema, TargetSchemaRegistry, TypeExpr,
};

fn test_registry() -> TargetSchemaRegistry {
    let mut reg = TargetSchemaRegistry::default();
    reg.register(TargetSchema {
        id: "html".to_string(),
        label: "HTML".to_string(),
        runtime: TargetRuntimeKind::NativeUi,
        allow_unknown_elements: true,
        supports_child_mounts: true,
        ..Default::default()
    });
    reg.register(TargetSchema {
        id: "swiftui".to_string(),
        label: "SwiftUI".to_string(),
        runtime: TargetRuntimeKind::NativeUi,
        allow_unknown_elements: false,
        supports_child_mounts: true,
        elements: vec![
            ElementSchema::new("Button", "SwiftUI Button", &[], false),
            ElementSchema::new("HStack", "SwiftUI HStack", &[], false),
            ElementSchema::new("Text", "SwiftUI Text", &[], false),
        ],
        ..Default::default()
    });
    reg
}

#[test]
fn props_type_with_slot_parses_roundtrips_and_stays_untargeted() {
    let src = r#"
public type FilterChipProps = {
  label: string,
  count?: int,
  selected?: bool,
  size?: "sm" | "md",
  trailing?: slot,
}
"#;
    let doc = parse_document(src, "props.pc").expect("parse props type");
    assert_eq!(doc.effective_target(), "any");
    assert_eq!(doc.types.len(), 1);
    assert_eq!(doc.types[0].name, "FilterChipProps");
    let TypeExpr::Record { fields } = &doc.types[0].ty else {
        panic!("expected record type");
    };
    assert_eq!(fields.len(), 5);
    assert_eq!(fields[4].name, "trailing");
    assert_eq!(
        fields[4].ty,
        TypeExpr::Primitive {
            primitive: PrimitiveType::Slot
        }
    );

    let formatted = serialize_document(&doc);
    let reparsed = parse_document(&formatted, "props.pc").expect("reparse formatted props type");
    assert_eq!(reparsed.types.len(), 1);
    assert_eq!(reparsed.types[0].name, "FilterChipProps");
    let TypeExpr::Record {
        fields: reparsed_fields,
    } = &reparsed.types[0].ty
    else {
        panic!("expected record type after roundtrip");
    };
    assert_eq!(
        reparsed_fields[4].ty,
        TypeExpr::Primitive {
            primitive: PrimitiveType::Slot
        }
    );
}

#[test]
fn component_implements_props_type_validates_conformance_and_catches_drift() {
    let props = r#"
public type FilterChipProps = {
  label: string,
  count?: int,
  selected?: bool,
  size?: "sm" | "md",
  trailing?: slot,
}
"#;
    let good_swift = r#"
target swiftui
import "./props.pc" as api

public component FilterChip implements api.FilterChipProps {
  prop label: string = "All"
  prop count?: int
  variant selected
  variant size = sm | md

  render Button {
    HStack {
      Text { text label }
      slot trailing
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("props.pc", props)
        .with_file("ios.pc", good_swift);
    let graph = PcGraph::load("ios.pc", &loader).expect("load ios graph");
    let diags = validate_graph(&graph, &test_registry());
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .collect();
    assert!(errors.is_empty(), "expected zero errors, got: {errors:#?}");

    // Now test drift: missing `count` prop, missing `md` state, missing `trailing` slot
    let bad_html = r#"
target html
import "./props.pc" as api

public component FilterChip implements api.FilterChipProps {
  prop label: string = "All"
  variant selected
  variant size = sm

  render button {
    span { text label }
  }
}
"#;
    let bad_loader = MemoryFileLoader::default()
        .with_file("props.pc", props)
        .with_file("web.pc", bad_html);
    let bad_graph = PcGraph::load("web.pc", &bad_loader).expect("load bad web graph");
    let bad_diags = validate_graph(&bad_graph, &test_registry());
    assert!(
        bad_diags.iter().any(|d| d.code == "pc.contract_missing_prop"),
        "expected pc.contract_missing_prop, got: {bad_diags:#?}"
    );
    assert!(
        bad_diags
            .iter()
            .any(|d| d.code == "pc.contract_variant_mismatch"),
        "expected pc.contract_variant_mismatch, got: {bad_diags:#?}"
    );
    assert!(
        bad_diags.iter().any(|d| d.code == "pc.contract_missing_slot"),
        "expected pc.contract_missing_slot, got: {bad_diags:#?}"
    );
}

#[test]
fn contract_coverage_enforces_explicit_fallbacks_and_blocks_html_to_swiftui() {
    let props = r#"
public type FilterChipProps = {
  label: string,
}
public type DataTableProps = {
  title: string,
}
"#;
    let web = r#"
target html
import "./props.pc" as api

public component FilterChip implements api.FilterChipProps {
  prop label: string = "All"
  render button { text label }
}

public component DataTable implements api.DataTableProps {
  prop title: string = "Runs"
  render div { text title }
}
"#;
    let ios = r#"
target swiftui
import "./props.pc" as api

public component FilterChip implements api.FilterChipProps {
  prop label: string = "All"
  render Button { Text { text label } }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("props.pc", props)
        .with_file("web.pc", web)
        .with_file("ios.pc", ios);
    let mut graph = PcGraph::load("web.pc", &loader).unwrap();
    let ios_graph = PcGraph::load("ios.pc", &loader).unwrap();
    for (k, v) in ios_graph.documents {
        graph.documents.entry(k).or_insert(v);
    }

    let mut target_fallbacks = BTreeMap::new();
    target_fallbacks.insert("html".to_string(), vec![]);
    target_fallbacks.insert("mobile-web".to_string(), vec!["html".to_string()]);
    target_fallbacks.insert("swiftui".to_string(), vec![]);

    let coverage = graph.check_contract_coverage(&target_fallbacks);
    let chip = coverage
        .iter()
        .find(|e| e.contract_name == "FilterChipProps")
        .unwrap();
    assert!(matches!(
        chip.targets.get("swiftui"),
        Some(ContractTargetStatus::Implemented { .. })
    ));
    assert!(matches!(
        chip.targets.get("mobile-web"),
        Some(ContractTargetStatus::InheritedFallback { from_target, .. }) if from_target == "html"
    ));

    let table = coverage
        .iter()
        .find(|e| e.contract_name == "DataTableProps")
        .unwrap();
    assert_eq!(
        table.targets.get("swiftui"),
        Some(&ContractTargetStatus::Missing)
    );
    assert!(matches!(
        table.targets.get("mobile-web"),
        Some(ContractTargetStatus::InheritedFallback { from_target, .. }) if from_target == "html"
    ));

    // Explicit check: swiftui attempting fallback = ["html"] is ForbiddenFallback!
    let mut illegal = BTreeMap::new();
    illegal.insert("swiftui".to_string(), vec!["html".to_string()]);
    let illegal_cov = graph.check_contract_coverage(&illegal);
    let table_illegal = illegal_cov
        .iter()
        .find(|e| e.contract_name == "DataTableProps")
        .unwrap();
    assert_eq!(
        table_illegal.targets.get("swiftui"),
        Some(&ContractTargetStatus::ForbiddenFallback {
            attempted_fallback: "html".to_string()
        })
    );
}

#[test]
fn project_toml_parses_target_fallback_list() {
    let toml = r#"
[paperclip]
dirs = ["pc"]

[[paperclip.targets]]
name = "mobile-web"
emit = ["react.tsx", "css"]
fallback = ["html"]

[[paperclip.targets]]
name = "ios"
emit = ["swiftui"]
fallback = []
"#;
    let mut cfg = DotworkProjectConfig {
        config_path: None,
        root_dir: std::path::PathBuf::from("."),
        paperclip: paperclip::PaperclipProjectConfig::default(),
        export: paperclip::ExportProjectConfig::default(),
        mcp: paperclip::McpProjectConfig::default(),
        surface: paperclip::SurfaceProjectConfig::default(),
    };
    cfg.apply_toml(toml);
    assert_eq!(cfg.paperclip.targets.len(), 2);
    assert_eq!(cfg.paperclip.targets[0].fallback, vec!["html".to_string()]);
    assert!(cfg.paperclip.targets[1].fallback.is_empty());
}

#[test]
fn adversarial_contract_edge_cases_private_non_record_optionality_type_mismatch_and_cycles() {
    let props = r#"
type SecretProps = {
  x: string,
}

public type NotARecord = "a" | "b"

public type TypedProps = {
  count?: int,
  title: string,
}
"#;
    let bad_private = r#"
target swiftui
import "./props.pc" as api

public component LeakAttempt implements api.SecretProps {
  prop x: string = "a"
  render Text { text x }
}
"#;
    let loader1 = MemoryFileLoader::default()
        .with_file("props.pc", props)
        .with_file("ios.pc", bad_private);
    let g1 = PcGraph::load("ios.pc", &loader1).unwrap();
    let d1 = validate_graph(&g1, &test_registry());
    assert!(
        d1.iter().any(|d| d.code == "pc.contract_not_found"),
        "private type across files must fail pc.contract_not_found, got: {d1:#?}"
    );

    // Non-record type (`public type NotARecord = "a" | "b"`) must fail `pc.contract_not_record`
    let bad_non_record = r#"
target swiftui
import "./props.pc" as api

public component BadRecord implements api.NotARecord {
  render Text { text "nope" }
}
"#;
    let loader_nr = MemoryFileLoader::default()
        .with_file("props.pc", props)
        .with_file("ios.pc", bad_non_record);
    let g_nr = PcGraph::load("ios.pc", &loader_nr).unwrap();
    let d_nr = validate_graph(&g_nr, &test_registry());
    assert!(
        d_nr.iter().any(|d| d.code == "pc.contract_not_record"),
        "non-record type must fail pc.contract_not_record, got: {d_nr:#?}"
    );

    // Optionality mismatch (`prop count: int` required without default when interface says `count?: int`)
    // and type mismatch (`title: int` when interface says `title: string`)
    let bad_types = r#"
target swiftui
import "./props.pc" as api

public component BrokenImpl implements api.TypedProps {
  prop count: int
  prop title: int = 42
  render Text { text "oops" }
}
"#;
    let loader2 = MemoryFileLoader::default()
        .with_file("props.pc", props)
        .with_file("ios.pc", bad_types);
    let g2 = PcGraph::load("ios.pc", &loader2).unwrap();
    let d2 = validate_graph(&g2, &test_registry());
    let mismatch_count = d2
        .iter()
        .filter(|d| d.code == "pc.contract_prop_mismatch")
        .count();
    assert!(
        mismatch_count >= 2,
        "expected >= 2 prop mismatch errors (optionality + type), got: {d2:#?}"
    );

    // Cyclic fallback chains must never hang and still classify missing cleanly
    let mut cyclic = BTreeMap::new();
    cyclic.insert("desktop-web".to_string(), vec!["mobile-web".to_string()]);
    cyclic.insert("mobile-web".to_string(), vec!["desktop-web".to_string()]);
    let cov = g2.check_contract_coverage(&cyclic);
    let typed_cov = cov.iter().find(|c| c.contract_name == "TypedProps").unwrap();
    assert_eq!(
        typed_cov.targets.get("desktop-web"),
        Some(&ContractTargetStatus::Missing)
    );
    assert_eq!(
        typed_cov.targets.get("mobile-web"),
        Some(&ContractTargetStatus::Missing)
    );
}

#[test]
fn workspace_graph_reads_shared_imports_exactly_once_and_extracts_isolated_subgraphs() {
    use std::cell::RefCell;

    struct CountingLoader {
        inner: MemoryFileLoader,
        reads: RefCell<BTreeMap<String, usize>>,
    }
    impl paperclip::FileLoader for CountingLoader {
        fn load_source(&self, canonical_path: &str) -> Result<String, String> {
            *self
                .reads
                .borrow_mut()
                .entry(canonical_path.to_string())
                .or_insert(0) += 1;
            self.inner.load_source(canonical_path)
        }
    }

    let loader = CountingLoader {
        inner: MemoryFileLoader::default()
            .with_file("contracts.pc", "public type PillProps = { label: string }\n")
            .with_file("tokens.pc", "public token accent = #38bdf8\n")
            .with_file(
                "web.pc",
                "target html\nimport \"./contracts.pc\" as c\nimport \"./tokens.pc\" as t\npublic component Pill implements c.PillProps { prop label: string = \"Hi\"\n render span root { style { color: t.accent } text label } }\n",
            )
            .with_file(
                "ios.pc",
                "target swiftui\nimport \"./contracts.pc\" as c\nimport \"./tokens.pc\" as t\npublic component Pill implements c.PillProps { prop label: string = \"Hi\"\n render Text root { text label } }\n",
            )
            .with_file(
                "android.pc",
                "target compose\nimport \"./contracts.pc\" as c\nimport \"./tokens.pc\" as t\npublic component Pill implements c.PillProps { prop label: string = \"Hi\"\n render Text root { text label } }\n",
            ),
        reads: RefCell::new(BTreeMap::new()),
    };

    let entries = vec![
        "contracts.pc".to_string(),
        "tokens.pc".to_string(),
        "web.pc".to_string(),
        "ios.pc".to_string(),
        "android.pc".to_string(),
    ];
    let (graph, errors) = PcGraph::load_workspace_with(&entries, &loader);
    assert!(errors.is_empty(), "unexpected load errors: {errors:?}");
    assert_eq!(graph.documents.len(), 5);
    // O(N) guarantee: shared `contracts.pc` and `tokens.pc` are read from loader EXACTLY ONCE!
    for (file, count) in loader.reads.borrow().iter() {
        assert_eq!(
            *count, 1,
            "file `{file}` was read {count} times (expected exactly 1)"
        );
    }

    // Zero-I/O `subgraph_for` isolates only `android.pc` + its direct imports (no `web.pc`/`ios.pc`)!
    let android_sub = graph.subgraph_for("android.pc").expect("android subgraph");
    assert_eq!(android_sub.entry, "android.pc");
    assert!(android_sub.documents.contains_key("android.pc"));
    assert!(android_sub.documents.contains_key("contracts.pc"));
    assert!(android_sub.documents.contains_key("tokens.pc"));
    assert!(!android_sub.documents.contains_key("web.pc"));
    assert!(!android_sub.documents.contains_key("ios.pc"));
}
