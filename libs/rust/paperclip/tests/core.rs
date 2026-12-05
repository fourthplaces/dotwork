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
