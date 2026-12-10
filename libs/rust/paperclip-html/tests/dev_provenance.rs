use paperclip::{parse_document, source_map::build_workspace_source_map, MemoryFileLoader, PcGraph};
use paperclip_html::{emit_react_tsx_with_options, lower_html_css, ReactCodegenOptions};
use std::collections::BTreeMap;

#[test]
fn react_codegen_emits_zero_provenance_by_default_and_exact_pc_id_mapping_to_source_map() {
    let btn_src = r#"target html

public component Button {
  render button root {
    span label {
      text "Click"
    }
  }
}
"#;
    let page_src = r#"target html
import "../kit/button.pc" as k

public component PricingCard {
  render div card {
    k.Button cta
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("kit/button.pc", btn_src)
        .with_file("pages/pricing.pc", page_src);

    let btn_graph = PcGraph::load("kit/button.pc", &loader).expect("load button graph");
    let btn_out = lower_html_css(&btn_graph).expect("lower button");

    let prod_tsx = emit_react_tsx_with_options(
        &btn_out,
        "./button.pc.css",
        &ReactCodegenOptions::default(),
    );
    assert!(!prod_tsx.contains("data-pc-id"), "prod build must not emit data-pc-id");
    assert!(!prod_tsx.contains("data-pc-inst"), "prod build must not emit data-pc-inst");

    let dev_tsx = emit_react_tsx_with_options(
        &btn_out,
        "./button.pc.css",
        &ReactCodegenOptions {
            dev_provenance_file: Some("kit/button.pc".to_string()),
            ..ReactCodegenOptions::default()
        },
    );
    assert!(
        dev_tsx.contains("data-pc-id=\"kit/button.pc#"),
        "dev build must emit data-pc-id: {dev_tsx}"
    );
    assert!(
        !dev_tsx.contains("data-pc-comp="),
        "dev build must stay compact (single data-pc-id indexing into source map)"
    );

    let page_graph = PcGraph::load("pages/pricing.pc", &loader).expect("load pricing graph");
    let page_out = lower_html_css(&page_graph).expect("lower pricing");
    let page_dev_tsx = emit_react_tsx_with_options(
        &page_out,
        "./pricing.pc.css",
        &ReactCodegenOptions {
            dev_provenance_file: Some("pages/pricing.pc".to_string()),
            ..ReactCodegenOptions::default()
        },
    );
    assert!(
        page_dev_tsx.contains("data-pc-inst=\"pages/pricing.pc#"),
        "dev build must emit caller data-pc-inst: {page_dev_tsx}"
    );

    // Verify PcSourceMap resolves every emitted data-pc-id back to semantic layer names & exact lines!
    let mut docs = BTreeMap::new();
    docs.insert(
        "kit/button.pc".to_string(),
        (parse_document(btn_src, "kit/button.pc").unwrap(), btn_src.to_string()),
    );
    docs.insert(
        "pages/pricing.pc".to_string(),
        (parse_document(page_src, "pages/pricing.pc").unwrap(), page_src.to_string()),
    );
    let sm = build_workspace_source_map(&docs);
    assert_eq!(sm.reuse_count("kit/button.pc", "Button"), 1);

    let btn_root = sm
        .nodes
        .values()
        .find(|n| n.file == "kit/button.pc" && n.parent_id.is_none())
        .expect("button root in source map");
    assert_eq!(btn_root.layer_name, "Button", "root should display component name, not generic 'root'");
    assert_eq!(btn_root.span.start_line, 4);
    assert!(btn_root.expression.contains("button root"));
    assert!(dev_tsx.contains(&format!("data-pc-id=\"{}\"", btn_root.id)));
}
