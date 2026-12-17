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
fn enforces_optical_concentric_radius_no_emoji_icons_and_reduced_motion() {
    let pc = r#"
target html

public component CraftCard {
  render div {
    style {
      borderRadius: 16px
      padding: 12px
      animation: "pulse 2s infinite"
    }
    div {
      style {
        borderRadius: 16px
      }
      button(type: "button") {
        text "🚀 Launch"
      }
    }
  }
}
"#;
    let cfg = LintConfig::strict();
    let report = lint_html(&[("craft.pc", pc)], "craft.pc", &cfg);
    let ids: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    for expected in [
        "optical-concentric-radius",
        "taste-no-emoji-icons",
        "a11y-reduced-motion",
    ] {
        assert!(
            ids.contains(&expected),
            "expected `{expected}` finding in {ids:?}"
        );
    }

    // Concentric radius + no emoji + reduced_motion guard should stay clean on these 3 rules.
    let clean_pc = r#"
target html

trigger reduced_motion {
  "@media (prefers-reduced-motion: reduce)"
}

public component CleanCraftCard {
  variant reduced_motion trigger { reduced_motion }
  render div {
    style {
      borderRadius: 16px
      padding: 12px
      animation: "pulse 2s infinite"
    }
    style variant reduced_motion {
      animation: none
    }
    div {
      style {
        borderRadius: 4px
      }
      button(type: "button") {
        text "Launch"
      }
    }
  }
}
"#;
    let clean_report = lint_html(&[("clean.pc", clean_pc)], "clean.pc", &cfg);
    let clean_ids: Vec<&str> = clean_report
        .findings
        .iter()
        .map(|f| f.rule_id.as_str())
        .collect();
    for rule in [
        "optical-concentric-radius",
        "taste-no-emoji-icons",
        "a11y-reduced-motion",
    ] {
        assert!(
            !clean_ids.contains(&rule),
            "unexpected `{rule}` on clean component: {clean_ids:?}"
        );
    }
}
