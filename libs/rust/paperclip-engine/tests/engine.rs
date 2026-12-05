use paperclip::{lower_html_css, validate_graph, MemoryFileLoader, PcGraph};
use paperclip_engine::{
    build_html_rendered_tree, diff_html, EngineRegistry, HtmlPatch,
};

#[test]
fn html_diff_emits_minimal_patches_and_preserves_mounted_child_targets() {
    let skin_pc = r#"
target dotwork/skin
public component Currents {
  namespace flow {
    prop lines = 128 { range: 24..320 }
  }
  variant cyanWake
  render Skin root {}
}
"#;

    let card_v1 = r##"
target html
import "./currents.pc" as currents
token ink = #ffffff
public component Card {
  prop title = "Before"
  render article root {
    style {
      padding: 16px
      color: var(ink)
    }
    currents.Currents preview(flow.lines: 148, cyanWake: false)
    h2 heading {
      text title
    }
  }
}
"##;

    let card_v2 = r##"
target html
import "./currents.pc" as currents
token ink = #52ffd8
public component Card {
  prop title = "After"
  render article root {
    style {
      padding: 24px
      color: var(ink)
    }
    currents.Currents preview(flow.lines: 220, cyanWake: true)
    h2 heading {
      text title
    }
  }
}
"##;

    let mem1 = MemoryFileLoader::default()
        .with_file("currents.pc", skin_pc)
        .with_file("card.pc", card_v1);
    let mem2 = MemoryFileLoader::default()
        .with_file("currents.pc", skin_pc)
        .with_file("card.pc", card_v2);

    let g1 = PcGraph::load("card.pc", &mem1).unwrap();
    let g2 = PcGraph::load("card.pc", &mem2).unwrap();
    let out1 = lower_html_css(&g1).unwrap();
    let out2 = lower_html_css(&g2).unwrap();

    let patches = diff_html(&out1, &out2);
    assert!(!patches.is_empty());

    // 1. Root token updated cleanly
    assert!(patches.iter().any(|p| matches!(
        p,
        HtmlPatch::SetRootTokens { tokens } if tokens.get("--ink").map(String::as_str) == Some("#52ffd8")
    )));
    // 2. CSS rule patched in place (padding: 24px)
    assert!(patches.iter().any(|p| matches!(
        p,
        HtmlPatch::ReplaceCssRule { css_text, .. } if css_text.contains("padding: 24px")
    )));
    // 3. Text updated in place
    assert!(patches.iter().any(|p| matches!(
        p,
        HtmlPatch::SetText { value, .. } if value == "After"
    )));
    // 4. Mounted child target updated via UpdateMount (NEVER ReplaceNode!)
    assert!(patches.iter().any(|p| matches!(
        p,
        HtmlPatch::UpdateMount { params, variants, .. }
            if params.get("lines") == Some(&serde_json::json!(220))
            && variants.get("cyanWake") == Some(&true)
    )));
    assert!(
        !patches.iter().any(|p| matches!(p, HtmlPatch::ReplaceNode { .. })),
        "expected zero ReplaceNode teardowns, got: {patches:?}"
    );

    // Provenance tree exposes mount_target
    let tree = build_html_rendered_tree(&out2);
    assert_eq!(tree.len(), 1);
    assert_eq!(tree[0].children[0].mount_target.as_deref(), Some("dotwork/skin"));
}

#[test]
fn zero_rust_custom_target_compiles_via_generic_json_registry() {
    let mut reg = EngineRegistry::builtin();
    reg.register_json_schema(
        r#"{
            "id": "three/scene",
            "label": "Three.js Scene",
            "description": "Custom JS-only 3D renderer",
            "allowUnknownElements": false,
            "elements": [
                { "tag": "Scene", "description": "Root 3D scene", "allowedArgs": ["bg"], "strictArgs": true },
                { "tag": "Mesh", "description": "3D mesh", "allowedArgs": ["geometry", "color"], "strictArgs": true }
            ],
            "triggers": []
        }"#,
    )
    .unwrap();

    let mem = MemoryFileLoader::default().with_file(
        "world.pc",
        r##"
target three/scene
token sky = #09101d
public component World {
  prop spins = 1.5
  render Scene main(bg: var(sky)) {
    Mesh orb(geometry: "icosahedron", color: #ff66aa)
  }
}
"##,
    );
    let graph = PcGraph::load("world.pc", &mem).unwrap();
    let diags = validate_graph(&graph, &reg.schema_registry());
    assert!(diags.is_empty(), "expected clean validation, got: {diags:?}");

    let compiled = reg.compile(&graph).unwrap();
    assert_eq!(compiled.target_id, "three/scene");
    assert_eq!(compiled.payload["tokens"]["sky"], "#09101d");
    assert_eq!(
        compiled.payload["components"][0]["root"]["args"]["bg"],
        "#09101d"
    );
    assert_eq!(compiled.nodes.len(), 1);
    assert_eq!(compiled.nodes[0].children[0].label, "Mesh orb");
}
