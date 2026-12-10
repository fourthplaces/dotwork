//! `paperclip-html` strict CSS, Defensive CSS, parent↔child layout, and HTML/A11y lint suite.

use paperclip::{
    apply_safe_fixes, lint_graph, LintConfig, LinterRegistry, MemoryFileLoader, PcGraph,
};
use paperclip_html::HtmlLinter;

fn lint_html(files: &[(&str, &str)], entry: &str, config: &LintConfig) -> paperclip::LintReport {
    let mut loader = MemoryFileLoader::default();
    for (p, src) in files {
        loader = loader.with_file(*p, *src);
    }
    let graph = PcGraph::load(entry, &loader).expect("load");
    let mut reg = LinterRegistry::new();
    reg.register(HtmlLinter);
    lint_graph(&graph, &reg, config)
}

#[test]
fn catches_quoted_comma_font_stack_via_token_and_auto_fixes_it() {
    let tokens = r#"
public token fontSans = "Geist, -apple-system, sans-serif"
"#;
    let app = r#"
target html
import "./tokens.pc" as theme

public component Heading {
  render h1 root {
    style {
      fontFamily: theme.fontSans
    }
    text "Title"
  }
}
"#;
    let report = lint_html(
        &[("tokens.pc", tokens), ("app.pc", app)],
        "app.pc",
        &LintConfig::default(),
    );
    let f = report
        .findings
        .iter()
        .find(|f| f.rule_id == "css-quoted-comma-list")
        .expect("expected css-quoted-comma-list finding");
    assert_eq!(f.related.len(), 1);
    assert_eq!(f.related[0].file, "tokens.pc");

    // Safe auto-fix converts the token into a first-class comma list!
    let (fixed_tokens, n) = apply_safe_fixes("tokens.pc", tokens, &report.findings);
    assert_eq!(n, 1);
    assert!(
        fixed_tokens.contains(r#"public token fontSans = "Geist", -apple-system, sans-serif"#),
        "unexpected auto-fix:\n{fixed_tokens}"
    );

    // Re-linting the fixed token file must produce zero `css-quoted-comma-list` errors!
    let clean = lint_html(
        &[("tokens.pc", &fixed_tokens), ("app.pc", app)],
        "app.pc",
        &LintConfig::default(),
    );
    assert!(
        !clean
            .findings
            .iter()
            .any(|x| x.rule_id == "css-quoted-comma-list"),
        "expected clean re-lint: {:?}",
        clean.findings
    );
}

#[test]
fn catches_css_typos_invalid_values_shorthand_clobber_and_inert_self_and_child_props() {
    let src = r#"
target html

public component BrokenLayout {
  render div root {
    style {
      alignItem: center
      padding: 8
      display: vertical
      paddingTop: 12px
      padding: 4px
      gap: 8px
      overflow: hidden
      transform: translateX(4px)
      backdropFilter: blur(12px)
      background: #121216
      transition: all 200ms ease
      height: 100vh
    }
    div stickyChild {
      style {
        position: sticky
        flex: 1
        zIndex: 50
      }
      span trunc {
        style {
          width: 120px
          textOverflow: ellipsis
          objectFit: cover
        }
        text "Long text"
      }
    }
    div flexRow {
      style {
        display: flex
      }
      div truncFlexChild {
        style {
          overflow: hidden
          whiteSpace: nowrap
          textOverflow: ellipsis
        }
        text "Missing minWidth: 0!"
      }
    }
  }
}
"#;
    let report = lint_html(&[("broken.pc", src)], "broken.pc", &LintConfig::strict());
    let ids: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    for expected in [
        "css-unknown-property",
        "css-invalid-value",
        "css-shorthand-override",
        "css-inert-property",
        "css-inert-child-property",
        "css-sticky-trap",
        "css-stacking-context-trap",
        "css-no-transition-all",
        "css-defensive",
    ] {
        assert!(
            ids.contains(&expected),
            "missing expected rule `{expected}` in {ids:?}"
        );
    }
    // Check "Did you mean `alignItems`?" hint on typo!
    let typo = report
        .findings
        .iter()
        .find(|f| f.rule_id == "css-unknown-property")
        .unwrap();
    assert!(
        typo.diagnostic
            .hint
            .as_deref()
            .unwrap_or("")
            .contains("alignItems"),
        "expected alignItems suggestion: {:?}",
        typo.diagnostic.hint
    );
    // Check multi-span related info on `css-sticky-trap` and `css-stacking-context-trap`!
    assert!(report
        .findings
        .iter()
        .any(|f| f.rule_id == "css-sticky-trap" && !f.related.is_empty()));
    assert!(report
        .findings
        .iter()
        .any(|f| f.rule_id == "css-stacking-context-trap" && !f.related.is_empty()));
}

#[test]
fn catches_strict_html_semantics_cross_component_nested_interactive_and_primitive_ownership() {
    let primitives = r#"
target html

public component PrimaryButton {
  render button root(type: "button") {
    slot children { text "Click" }
  }
}
"#;
    let page = r#"
target html
import "./primitives.pc" as ui

public component BadPage {
  render div root {
    a badLink(target: "_blank") {
      ui.PrimaryButton {}
    }
    p badPara {
      div illegalBlock {
        style {
          cursor: pointer
        }
        text "Clickable div inside <p>!"
      }
    }
    button rawBtn {
      style {
        outline: none
      }
      style ":hover" {
        opacity: 0.8
      }
    }
    img photo(src: "./pic.png") {
      style {
        width: 200px
        height: 100px
      }
    }
  }
}
"#;
    let mut cfg = LintConfig::strict();
    cfg.primitives_only_in = vec!["primitives.pc".to_string()];

    let report = lint_html(
        &[("primitives.pc", primitives), ("page.pc", page)],
        "page.pc",
        &cfg,
    );
    let ids: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    for expected in [
        "html-nested-interactive",
        "html-invalid-nesting",
        "html-clickable-non-interactive",
        "html-button-type",
        "html-icon-button-label",
        "html-anchor-validity",
        "html-img-alt",
        "html-focus-visible",
        "html-primitive-ownership",
        "css-defensive",
    ] {
        assert!(
            ids.contains(&expected),
            "missing expected HTML/a11y rule `{expected}` in {ids:?}"
        );
    }

    // Primitive ownership hint should mention `PrimaryButton` from `primitives.pc`!
    let prim = report
        .findings
        .iter()
        .find(|f| f.rule_id == "html-primitive-ownership")
        .unwrap();
    assert!(
        prim.diagnostic
            .hint
            .as_deref()
            .unwrap_or("")
            .contains("PrimaryButton"),
        "expected PrimaryButton suggestion: {:?}",
        prim.diagnostic.hint
    );
}

#[test]
fn preserves_jsx_inline_whitespace_allows_list_style_and_auto_height_frames() {
    let src = r#"target html

/** @frame(x: 40, y: 40, width: 640) */
public component InlineParagraph {
  render p body {
    style {
      listStyle: none
    }
    span lead {
      text "Walking time alone."
    }
    text " "
    span tail {
      text "At Fifth and Example."
    }
    text " Leading space."
  }
}

/** @frame(x: 720, y: 40, width: 640, height: auto) */
public component StickyCheck {
  render div clipBox {
    style {
      overflow: hidden
    }
    div bar {
      style {
        position: sticky
        top: 0px
      }
      text "Sticky"
    }
  }
}
"#;
    let mut mem = MemoryFileLoader::default();
    mem.files.insert("inline.pc".to_string(), src.to_string());
    let graph = PcGraph::load("inline.pc", &mem).expect("load inline.pc");
    let lowered = paperclip_html::lower_html_css(&graph).expect("lower html");

    // Auto-height frames propagate `auto_height: true` to HtmlCssOutput
    assert_eq!(lowered.components.len(), 2);
    assert!(lowered.components[0].frame.as_ref().unwrap().auto_height);
    assert!(lowered.components[1].frame.as_ref().unwrap().auto_height);

    // `emit_react_tsx` preserves standalone space `" "` and leading/trailing spaces via JSX expressions
    let tsx = paperclip_html::emit_react_tsx(&lowered, "./inline.pc.css");
    assert!(tsx.contains("{\" \"}"), "expected preserved JSX space:\n{tsx}");
    assert!(
        tsx.contains("{\" Leading space.\"}"),
        "expected preserved leading space:\n{tsx}"
    );

    // `listStyle` is allowed (zero `css-unknown-property`)
    let rec = lint_html(&[("inline.pc", src)], "inline.pc", &LintConfig::default());
    assert!(
        !rec.findings.iter().any(|f| f.rule_id == "css-unknown-property"),
        "listStyle must be recognized: {:?}",
        rec.findings
    );
    // `css-sticky-trap` is a warning (not error) in recommended/default mode
    let sticky = rec
        .findings
        .iter()
        .find(|f| f.rule_id == "css-sticky-trap")
        .expect("expected css-sticky-trap warning");
    assert_eq!(
        sticky.diagnostic.severity,
        paperclip::DiagnosticSeverity::Warning
    );
}
