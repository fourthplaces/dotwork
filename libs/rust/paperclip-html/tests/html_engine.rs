use paperclip::{validate_graph, MemoryFileLoader, PcGraph};
use paperclip_engine::EngineRegistry;
use paperclip_html::{
    build_html_rendered_tree, diff_html, emit_react_tsx, emit_react_tsx_with, lower_html_css,
    HtmlPatch, HtmlTargetEngine, MountCodegen,
};

#[test]
fn html_target_dnf_triggers_diff_and_configurable_mount_codegen() {
    let custom_target_pc = r#"
target acme/shader
public component Plasma {
  namespace flow {
    prop lines = 128 { range: 24..320 }
  }
  variant glow
  render Stage root {}
}
"#;

    let card_v1 = r##"
target html
import "./plasma.pc" as plasma
token ink = #ffffff
public component Card {
  prop title = "Before"
  variant primary
  variant hovered trigger {
    ":hover"
    ":focus-visible"
  }
  transition * <-> hovered {
    motion: spring(duration: 0.35s, bounce: 0.15)
  }
  render article root {
    style {
      padding: 16px
      color: var(ink)
    }
    style variant primary + hovered {
      color: #000000
    }
    plasma.Plasma preview(flow.lines: 148, glow: false)
    h2 heading {
      text title
    }
  }
}
"##;

    let card_v2 = r##"
target html
import "./plasma.pc" as plasma
token ink = #52ffd8
public component Card {
  prop title = "After"
  variant primary
  variant hovered trigger {
    ":hover"
    ":focus-visible"
  }
  transition * <-> hovered {
    motion: spring(duration: 0.35s, bounce: 0.15)
  }
  render article root {
    style {
      padding: 24px
      color: var(ink)
    }
    style variant primary + hovered {
      color: #000000
    }
    plasma.Plasma preview(flow.lines: 220, glow: true)
    h2 heading {
      text title
    }
  }
}
"##;

    let mem1 = MemoryFileLoader::default()
        .with_file("plasma.pc", custom_target_pc)
        .with_file("card.pc", card_v1);
    let mem2 = MemoryFileLoader::default()
        .with_file("plasma.pc", custom_target_pc)
        .with_file("card.pc", card_v2);

    let g1 = PcGraph::load("card.pc", &mem1).unwrap();
    let g2 = PcGraph::load("card.pc", &mem2).unwrap();

    let mut reg = EngineRegistry::new();
    reg.register(Box::new(HtmlTargetEngine));
    let diags = validate_graph(&g1, &reg.schema_registry());
    // Only warning expected is unregistered custom target `acme/shader`
    assert!(diags.iter().all(|d| d.code == "pc.unknown_target"));

    let out1 = lower_html_css(&g1).unwrap();
    let out2 = lower_html_css(&g2).unwrap();

    assert!(out1.css.contains("--ink: #ffffff;"));
    assert!(out1.css.contains("linear("));
    assert!(out1.css.contains(".v-primary:hover"));
    assert!(out1.css.contains(".v-primary:focus-visible"));

    // Default TSX mount codegen is renderer-neutral (<PaperclipMount />)
    let default_tsx = emit_react_tsx(&out1, "./card.css");
    assert!(default_tsx.contains("import { PaperclipMount } from \"@paperclip/mount\";"));
    assert!(default_tsx.contains("<PaperclipMount "));
    assert!(default_tsx.contains("props.title ?? \"Before\""));

    // Custom host mount codegen overrides cleanly
    let custom_tsx = emit_react_tsx_with(
        &out1,
        "./card.css",
        &MountCodegen {
            react_import: "@acme/player".to_string(),
            react_component: "AcmeCanvas".to_string(),
            html_tag: "acme-canvas".to_string(),
        },
    );
    assert!(custom_tsx.contains("import { AcmeCanvas } from \"@acme/player\";"));
    assert!(custom_tsx.contains("<AcmeCanvas "));

    // Minimal diff preserves live child mount via UpdateMount (zero ReplaceNode!)
    let patches = diff_html(&out1, &out2);
    assert!(patches.iter().any(|p| matches!(
        p,
        HtmlPatch::SetRootTokens { tokens } if tokens.get("--ink").map(String::as_str) == Some("#52ffd8")
    )));
    assert!(patches.iter().any(|p| matches!(
        p,
        HtmlPatch::ReplaceCssRule { css_text, .. } if css_text.contains("padding: 24px")
    )));
    assert!(patches.iter().any(|p| matches!(
        p,
        HtmlPatch::SetText { value, .. } if value == "After"
    )));
    assert!(patches.iter().any(|p| matches!(
        p,
        HtmlPatch::UpdateMount { params, variants, .. }
            if params.get("lines") == Some(&serde_json::json!(220))
            && variants.get("glow") == Some(&true)
    )));
    assert!(!patches.iter().any(|p| matches!(p, HtmlPatch::ReplaceNode { .. })));

    let tree = build_html_rendered_tree(&out2);
    assert_eq!(tree[0].children[0].mount_target.as_deref(), Some("acme/shader"));
}
