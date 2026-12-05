use paperclip::{
    emit_react_tsx, lower_html_css, parse_document, serialize_document, validate_graph,
    DiagnosticSeverity, MemoryFileLoader, PcGraph, TargetSchemaRegistry,
};

#[test]
fn standalone_paperclip_dnf_triggers_and_custom_json_schema() {
    let mem = MemoryFileLoader::default().with_file(
        "button.pc",
        r##"
target html

token accent = #52ffd8

public component Pill {
  prop label = "Go"
  variant primary
  variant hovered trigger {
    ":hover"
    ":focus-visible"
  }
  transition * <-> hovered {
    motion: spring(duration: 0.35s, bounce: 0.15)
  }

  render button root {
    style {
      background: #111
      color: var(accent)
    }
    style variant primary + hovered {
      background: var(accent)
      color: #000
    }
    text label
  }
}
"##,
    );

    let graph = PcGraph::load("button.pc", &mem).expect("load button.pc");
    let reg = TargetSchemaRegistry::builtin();
    let diags = validate_graph(&graph, &reg);
    assert!(diags.is_empty(), "expected zero diagnostics, got: {diags:?}");

    let out = lower_html_css(&graph).expect("lower html");
    assert!(out.css.contains("--accent: #52ffd8;"));
    assert!(out.css.contains("linear("));
    assert!(out.css.contains(".v-primary:hover"));
    assert!(out.css.contains(".v-primary:focus-visible"));

    let tsx = emit_react_tsx(&out, "./button.css");
    assert!(tsx.contains("props.label ?? \"Go\""));

    // Round-trip serialize -> parse
    let doc = parse_document(mem.files.get("button.pc").unwrap(), "button.pc").unwrap();
    let serialized = serialize_document(&doc);
    let reparsed = parse_document(&serialized, "button.pc").unwrap();
    assert_eq!(reparsed.components[0].name, "Pill");

    // Register a third-party renderer TargetSchema purely via JSON
    let mut custom_reg = TargetSchemaRegistry::builtin();
    custom_reg
        .register_json(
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

    let custom_mem = MemoryFileLoader::default().with_file(
        "scene.pc",
        r#"
target acme/canvas
public component Demo {
  render Stage main(fps: 60, bogus: 1) {}
}
"#,
    );
    let custom_graph = PcGraph::load("scene.pc", &custom_mem).unwrap();
    let custom_diags = validate_graph(&custom_graph, &custom_reg);
    assert!(custom_diags.iter().any(|d| {
        d.severity == DiagnosticSeverity::Error
            && d.code == "pc.invalid_arg"
            && d.message.contains("bogus")
    }));
}
