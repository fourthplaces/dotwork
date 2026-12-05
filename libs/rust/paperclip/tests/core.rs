use paperclip::{
    parse_document, serialize_document, validate_graph, DiagnosticSeverity, MemoryFileLoader,
    PcGraph, TargetSchemaRegistry,
};

#[test]
fn pure_paperclip_language_and_custom_json_target_schema() {
    let mut reg = TargetSchemaRegistry::new();
    reg.register_json(
        r#"{
            "id": "acme/canvas",
            "label": "Acme Canvas",
            "description": "Custom third-party renderer",
            "allowUnknownElements": false,
            "elements": [
                { "tag": "Stage", "description": "Root stage", "allowedArgs": ["fps"], "strictArgs": true }
            ],
            "triggers": []
        }"#,
    )
    .expect("register JSON schema");

    let good_src = r##"
target acme/canvas
token accent = #52ffd8
public component Demo {
  prop fps = 60 { range: 24..120 }
  variant active
  render Stage main(fps: 60) {
    style variant active {
      tint: var(accent)
    }
  }
}
"##;

    let mem = MemoryFileLoader::default().with_file("demo.pc", good_src);
    let graph = PcGraph::load("demo.pc", &mem).expect("load demo.pc");
    let diags = validate_graph(&graph, &reg);
    assert!(diags.is_empty(), "expected zero diagnostics, got: {diags:?}");

    // Round-trip serialize -> parse
    let doc = parse_document(good_src, "demo.pc").unwrap();
    let serialized = serialize_document(&doc);
    let reparsed = parse_document(&serialized, "demo.pc").unwrap();
    assert_eq!(reparsed.components[0].name, "Demo");

    // Catch invalid argument against registered JSON schema
    let bad_mem = MemoryFileLoader::default().with_file(
        "bad.pc",
        r#"
target acme/canvas
public component Bad {
  render Stage main(fps: 60, bogus: 1) {}
}
"#,
    );
    let bad_graph = PcGraph::load("bad.pc", &bad_mem).unwrap();
    let bad_diags = validate_graph(&bad_graph, &reg);
    assert!(bad_diags.iter().any(|d| {
        d.severity == DiagnosticSeverity::Error
            && d.code == "pc.invalid_arg"
            && d.message.contains("bogus")
    }));
}

#[test]
fn enforces_pure_token_files_and_forbids_cross_target_style_or_trigger_imports() {
    let mut reg = TargetSchemaRegistry::new();
    reg.register_json(
        r#"{ "id": "engine/a", "label": "A", "description": "", "allowUnknownElements": true, "elements": [], "triggers": [] }"#,
    )
    .unwrap();
    reg.register_json(
        r#"{ "id": "engine/b", "label": "B", "description": "", "allowUnknownElements": true, "elements": [], "triggers": [] }"#,
    )
    .unwrap();

    // 1. Untargeted token file declaring a `style` or `trigger` must error
    let impure_tokens = MemoryFileLoader::default()
        .with_file(
            "tokens.pc",
            r##"
public token accent = #52ffd8
public style badMixin { color: var(accent) }
public trigger badTrig { ":hover" }
"##,
        )
        .with_file(
            "app.pc",
            r#"
target engine/a
import "./tokens.pc" as t
public component App { render Box root {} }
"#,
        );
    let g1 = PcGraph::load("app.pc", &impure_tokens).unwrap();
    let d1 = validate_graph(&g1, &reg);
    assert_eq!(
        d1.iter()
            .filter(|d| d.code == "pc.token_file_forbids_engine_decl")
            .count(),
        2,
        "expected 2 token-file purity errors, got: {d1:?}"
    );

    // 2. Cross-target style & trigger imports must error
    let cross_target = MemoryFileLoader::default()
        .with_file(
            "a_styles.pc",
            r##"
target engine/a
public style aBox { color: #fff }
public trigger aHover { ":hover" }
"##,
        )
        .with_file(
            "b_canvas.pc",
            r#"
target engine/b
import "./a_styles.pc" as a
public component View {
  variant hi trigger { a.aHover }
  render Frame root {
    style extends a.aBox {}
  }
}
"#,
        );
    let g2 = PcGraph::load("b_canvas.pc", &cross_target).unwrap();
    let d2 = validate_graph(&g2, &reg);
    assert!(
        d2.iter().any(|d| d.code == "pc.cross_target_style"),
        "expected pc.cross_target_style, got: {d2:?}"
    );
    assert!(
        d2.iter().any(|d| d.code == "pc.cross_target_trigger"),
        "expected pc.cross_target_trigger, got: {d2:?}"
    );
}
