use paperclip::semantic::{MemoryFileLoader, PcGraph};
use paperclip_html::css::lower_html_css;

#[test]
fn web_layer1_capability_fallbacks_emit_glass_squircle_contrast_and_icons() {
    let tokens = r#"
public token overlay = oklch(0.98 0.004 85)
public token borderStrong = oklch(0.71 0.006 85)
public token radiusCard = continuous(14px)
public token filterIcon = icon(sf: "line.3.horizontal.decrease", material: "tune")
"#;
    let web = r#"
target html
import "./tokens.pc" as t

public component GlassCard {
  render article {
    style {
      background: glass(blur: 18px, fallback: t.overlay)
      borderRadius: continuous(14px)
      borderWidth: hairline
      contrastEdge: t.borderStrong
    }
    span {
      style {
        textStyle: "headline"
      }
      text t.filterIcon
    }
    button {
      style {
        borderRadius: concentric(28px, 16px)
      }
      text "Apply"
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("web.pc", web);
    let graph = PcGraph::load("web.pc", &loader).expect("load web graph");
    let lowered = lower_html_css(&graph).expect("lower html css");

    // Glass + reduced transparency fallback MUST preserve reactive CSS custom property `var(--overlay, ...)`
    assert!(
        lowered.css.contains("color-mix(in oklch, var(--overlay,"),
        "expected reactive CSS var(--overlay, ...) inside glass color-mix:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("backdrop-filter: blur(18px) saturate(1.4);"),
        "expected backdrop-filter in CSS:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("-webkit-backdrop-filter: blur(18px) saturate(1.4);"),
        "expected -webkit-backdrop-filter in CSS:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("@media (prefers-reduced-transparency: reduce)")
            && lowered.css.contains("background: var(--overlay,"),
        "expected reactive var(--overlay, ...) in reduced-transparency fallback media rule:\n{}",
        lowered.css
    );
    // Continuous squircle & concentric fallback
    assert!(
        lowered.css.contains("border-radius: 14px;")
            && lowered.css.contains("corner-shape: superellipse(1.3);"),
        "expected continuous squircle fallback:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("border-radius: max(4px, calc(28px - 16px));"),
        "expected concentric radius calc:\n{}",
        lowered.css
    );
    // Hairline + prefers-contrast: more
    assert!(
        lowered.css.contains("border-width: 1px;"),
        "expected hairline border-width:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("@media (prefers-contrast: more)")
            && lowered.css.contains("outline: 1px solid"),
        "expected prefers-contrast fallback:\n{}",
        lowered.css
    );
    // Semantic icon resolved to Material name on Web
    let html_json = serde_json::to_string(&lowered.components).unwrap();
    assert!(
        html_json.contains("\"tune\""),
        "expected Material icon name `tune` on Web:\n{html_json}"
    );
}

#[test]
fn universal_queries_typed_modes_select_corner_shape_and_studio_inspector_parity() {
    use std::collections::BTreeSet;
    use paperclip::inspect::inspect_node_with_registry;
    use paperclip::{resolve_select_expr, validate_graph, DiagnosticSeverity, TargetSchemaRegistry};
    use paperclip_html::css::emit_react_tsx;
    use paperclip_html::html_target_schema;

    let tokens = r#"
public variant dark
public variant block
public variant compact trigger { viewport.width < 640px }
public variant tablet trigger { viewport.width >= 640px + viewport.width < 1024px }
public variant landscape trigger { viewport.orientation == "landscape" }
public variant touch trigger { input.pointer == "coarse" }

public token bg: color = oklch(0.985 0.004 85)
public token field: color = #efefef
public token blockField: color = #ffffff
public token borderSubtle: color = #d8d5cf
public token borderStrong: color = #66635e
public token radiusMd: length = 14px
public token bodySize: length = 14px
public token iconBookmark = select(swiftui: "bookmark.fill", compose: "bookmark", html: "lucide:bookmark", fallback: "bookmark")

token variant dark {
  bg: oklch(0.14 0.005 85)
}
token variant block {
  field: blockField
}
token variant compact {
  bodySize: 17px
}
"#;

    let web = r#"
target html
import "./tokens.pc" as t

public component ResponsiveCard {
  variant narrow trigger { container.width < 360px }

  render article root(mode: [t.dark, t.block]) {
    style {
      padding: 16px
      background: t.bg
      borderRadius: t.radiusMd
      cornerShape: squircle
      borderStyle: solid
      borderWidth: hairline
      borderColor: t.borderSubtle
    }
    style variant narrow {
      padding: 10px
    }
    style variant highContrast {
      borderColor: t.borderStrong
    }
    style variant rtl {
      paddingInlineStart: 20px
    }
    input fieldInput {
      style {
        background: t.field
        fontSize: t.bodySize
      }
    }
    span iconLabel {
      text t.iconBookmark
    }
  }
}
"#;

    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("web.pc", web);
    let graph = PcGraph::load("web.pc", &loader).expect("load universal web graph");

    let mut reg = TargetSchemaRegistry::default();
    reg.register(html_target_schema());
    let diags = validate_graph(&graph, &reg);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .collect();
    assert!(
        errors.is_empty(),
        "expected zero validation errors for universal queries + typed mode + select(): {errors:#?}"
    );

    // 1. HTML/CSS lowering: @property, @media (width < 640px), @container (width < 360px),
    //    @media (prefers-contrast: more), :dir(rtl), corner-shape: superellipse(1.3), select() -> lucide:bookmark
    let lowered = lower_html_css(&graph).expect("lower universal web");
    assert!(
        lowered.css.contains("@property --radiusMd") || lowered.property_rules.iter().any(|r| r.contains("--radiusMd")),
        "expected CSS @property for pure length radius token:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("@media (width < 640px)"),
        "expected universal `viewport.width < 640px` media query from tokens.pc:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("@container (width < 360px)"),
        "expected universal `container.width < 360px` container query:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("@media (prefers-contrast: more)"),
        "expected portable `highContrast` media query:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains(":dir(rtl)"),
        "expected portable `rtl` pseudo-class:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("corner-shape: superellipse(1.3);"),
        "expected CSS Borders 4 `cornerShape: squircle` lowering:\n{}",
        lowered.css
    );

    // 2. React TSX lowering: `mode: [t.dark, t.block]` emits `data-pc-variant="dark block"` and never leaks `mode=`
    let tsx = emit_react_tsx(&lowered, "./web.pc.css");
    assert!(
        tsx.contains("data-pc-variant=\"dark block\"") || tsx.contains("data-pc-variant={'dark block'}"),
        "expected multi-mode `mode: [t.dark, t.block]` to emit `data-pc-variant=\"dark block\"`:\n{tsx}"
    );
    assert!(
        !tsx.contains("mode="),
        "typed `mode:` arg must never leak as a raw HTML attribute:\n{tsx}"
    );
    let html_json = serde_json::to_string(&lowered.components).unwrap();
    assert!(
        html_json.contains("\"lucide:bookmark\""),
        "expected `select(...)` to resolve `html:` branch on Web:\n{html_json}"
    );

    // 3. Target fallback-chain walking on `select(...)` (e.g. `macos` -> `swiftui`, `tui` -> `fallback`)
    let tok_doc = graph.documents.get("tokens.pc").unwrap();
    let icon_tok = tok_doc.tokens.iter().find(|t| t.name == "iconBookmark").unwrap();
    assert_eq!(
        resolve_select_expr(&icon_tok.value, &["macos", "swiftui"]).as_str_like(),
        Some("bookmark.fill")
    );
    assert_eq!(
        resolve_select_expr(&icon_tok.value, &["mobile-web", "html"]).as_str_like(),
        Some("lucide:bookmark")
    );
    assert_eq!(
        resolve_select_expr(&icon_tok.value, &["tui"]).as_str_like(),
        Some("bookmark")
    );

    // 4. Studio Inspector parity: inspecting `fieldInput` inside `mode: [t.dark, t.block]` MUST
    //    evaluate `t.field` under active `block` mode (`#ffffff`, NOT base `#efefef`)!
    let web_doc = graph.documents.get("web.pc").unwrap();
    let root = web_doc.components[0].render.as_ref().unwrap();
    let field_el = root
        .children
        .iter()
        .find_map(|c| match c {
            paperclip::ChildNode::Element(e) if e.name.as_deref() == Some("fieldInput") => Some(e),
            _ => None,
        })
        .expect("find fieldInput");
    let inspected = inspect_node_with_registry(&graph, &field_el.id, &BTreeSet::new(), Some(&reg))
        .expect("inspect fieldInput");
    assert!(
        inspected.active_variants.iter().any(|v| v == "block")
            && inspected.active_variants.iter().any(|v| v == "dark"),
        "Studio Inspector must inherit active `mode: [t.dark, t.block]` variants: {:?}",
        inspected.active_variants
    );
    let bg_val = inspected.styles.get("background").expect("background style");
    assert_eq!(
        bg_val.value,
        serde_json::Value::String("#ffffff".to_string()),
        "Studio Inspector must evaluate `t.field` as remapped `blockField` (`#ffffff`) inside `mode: t.block`"
    );

    // 5. Compile-time typo check: `mode: t.blok` MUST fail `pc.unknown_mode`!
    let typo_web = r#"
target html
import "./tokens.pc" as t

public component BrokenMode {
  render div root(mode: t.blok) {
    text "typo"
  }
}
"#;
    let typo_loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("bad.pc", typo_web);
    let typo_graph = PcGraph::load("bad.pc", &typo_loader).expect("load bad mode graph");
    let typo_diags = validate_graph(&typo_graph, &reg);
    assert!(
        typo_diags.iter().any(|d| d.code == "pc.unknown_mode"),
        "typo `mode: t.blok` must fail pc.unknown_mode, got: {typo_diags:#?}"
    );

    // 6. Auto `container-type: inline-size` on parent of container-querying component + `@frame` viewport eval + `HtmlLowerOptions.target_chain`!
    let shell_web = r#"
target html
import "./tokens.pc" as t
import "./web.pc" as w

/** @frame(x: 0, y: 0, width: 390, height: 844) */
public component PhoneArtboard {
  render main shell {
    style {
      padding: 12px
    }
    p mobileCopy {
      style {
        fontSize: t.bodySize
      }
      text "Hello"
    }
    w.ResponsiveCard
  }
}
"#;
    let shell_loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("web.pc", web)
        .with_file("shell.pc", shell_web);
    let shell_graph = PcGraph::load("shell.pc", &shell_loader).expect("load shell graph");
    let mobile_chain = vec!["mobile-web".to_string(), "html".to_string()];
    let shell_lowered = paperclip_html::css::lower_html_css_with_options(
        &shell_graph,
        &paperclip_html::HtmlLowerOptions {
            target_chain: &mobile_chain,
            ..paperclip_html::HtmlLowerOptions::default()
        },
    )
    .expect("lower shell");
    assert!(
        shell_lowered.css.contains("container-type: inline-size;"),
        "parent of container-querying component must auto-emit `container-type: inline-size;`:\n{}",
        shell_lowered.css
    );

    // Inspecting `mobileCopy` inside `@frame(width: 390)` must auto-activate `compact` (`viewport.width < 640px`) -> `bodySize: 17px`!
    let shell_doc = shell_graph.documents.get("shell.pc").unwrap();
    let shell_root = shell_doc.components[0].render.as_ref().unwrap();
    let copy_el = shell_root
        .children
        .iter()
        .find_map(|c| match c {
            paperclip::ChildNode::Element(e) if e.name.as_deref() == Some("mobileCopy") => Some(e),
            _ => None,
        })
        .expect("find mobileCopy");
    let copy_inspected =
        inspect_node_with_registry(&shell_graph, &copy_el.id, &BTreeSet::new(), Some(&reg))
            .expect("inspect mobileCopy");
    assert!(
        copy_inspected.active_variants.iter().any(|v| v == "compact"),
        "390px @frame must auto-activate `compact` (`viewport.width < 640px`): {:?}",
        copy_inspected.active_variants
    );
    assert_eq!(
        copy_inspected.styles.get("fontSize").and_then(|v| v.value.as_f64()),
        Some(17.0),
        "390px @frame must resolve `t.bodySize` to `17` via `token variant compact`"
    );
}
