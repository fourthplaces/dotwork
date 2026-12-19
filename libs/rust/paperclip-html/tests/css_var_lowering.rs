use paperclip::graph_mutate::{apply_graph_op, GraphMutationOp};
use paperclip::schema::{validate_graph, TargetSchemaRegistry};
use paperclip::semantic::{MemoryFileLoader, PcGraph};
use paperclip_html::{
    html_target_schema, lower_html_css, lower_html_css_with_options, validate_emitted_css_vars,
    HtmlLowerOptions,
};

#[test]
fn imported_tokens_in_calc_clamp_min_max_custom_props_and_shorthands_lower_cleanly() {
    let tokens = r#"
target html

public token spacing02 = 6px
public token spacing04 = 12px
public token spacing05 = 16px
public token spacing10 = 64px
public token chatMeasure = 540px
public token chatInset = 16px
public token titlebarInset = 0px
public token derivedInset = calc(var(spacing10) + var(spacing05))

public variant compact

token variant compact {
  spacing05: 12px
  derivedInset: calc(var(spacing10) + var(spacing04))
}
"#;

    let shell = r#"
target html
import "./tokens.pc" as t

public component Shell {
  prop depth: number = 0
  variant nativeTitlebar

  render div root {
    style {
      --titlebarInset: calc(var(t.spacing10) + var(t.spacing05))
      width: calc(100% - 2 * var(t.spacing05))
      maxWidth: calc(var(t.chatMeasure) + 2 * var(t.chatInset))
      minWidth: min(100%, var(t.chatMeasure))
      paddingTop: clamp(24px, calc(25cqw - 96px), var(t.spacing10))
      paddingRight: var(--spacing04)
      paddingLeft: calc(var(t.titlebarInset) + var(t.spacing05))
      marginRight: calc(0px - var(t.spacing04))
      gap: 0 clamp(var(t.spacing02), calc(3vw - 7px), var(t.spacing04))
      left: calc(0px - var(--titlebarInset))
    }
    style variant nativeTitlebar {
      width: calc(100% - 2 * clamp(16px, calc(50% - 168px), var(t.chatInset)))
      padding: 0 var(t.chatInset) 0 max(var(t.chatInset), var(t.titlebarInset))
      margin: {
        right: calc(0px - var(t.spacing04)),
        left: calc(var(t.spacing04) + depth * 12px)
      }
      --explicitFb: calc(var(t.spacing10, var(t.spacing05)) + 4px)
      --customFb: calc(var(--custom-local, var(t.spacing04)) + 0px)
      --derived: var(t.derivedInset)
    }
  }
}
"#;

    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("shell.pc", shell);
    let graph = PcGraph::load("shell.pc", &loader).expect("load shell graph");
    let out = lower_html_css(&graph).expect("lower shell css");
    let css = &out.css;

    // 1. Custom property & math expressions resolve imported `var(t.*)` to canonical `var(--*, fallback)`
    assert!(
        css.contains("--titlebarInset: calc(var(--spacing10, 64px) + var(--spacing05, 16px));"),
        "expected lowered custom property calc:\n{css}"
    );
    assert!(
        css.contains("width: calc(100% - 2 * var(--spacing05, 16px));"),
        "expected lowered width calc:\n{css}"
    );
    assert!(
        css.contains("max-width: calc(var(--chatMeasure, 540px) + 2 * var(--chatInset, 16px));"),
        "expected lowered max-width calc:\n{css}"
    );
    assert!(
        css.contains("min-width: min(100%, var(--chatMeasure, 540px));"),
        "expected lowered min() with imported token:\n{css}"
    );
    assert!(
        css.contains("padding-top: clamp(24px, calc(25cqw - 96px), var(--spacing10, 64px));"),
        "expected lowered clamp() with nested calc and imported token:\n{css}"
    );
    assert!(
        css.contains("padding-left: calc(var(--titlebarInset, 0px) + var(--spacing05, 16px));"),
        "expected lowered padding-left calc:\n{css}"
    );
    assert!(
        css.contains("margin-right: calc(0px - var(--spacing04, 12px));"),
        "expected lowered margin-right calc:\n{css}"
    );
    assert!(
        css.contains("gap: 0 clamp(var(--spacing02, 6px), calc(3vw - 7px), var(--spacing04, 12px));"),
        "expected lowered shorthand gap with clamp():\n{css}"
    );
    assert!(
        css.contains(
            "width: calc(100% - 2 * clamp(16px, calc(50% - 168px), var(--chatInset, 16px)));"
        ),
        "expected lowered nested calc(clamp(calc(), var(t.*))):\n{css}"
    );
    assert!(
        css.contains(
            "padding: 0 var(--chatInset, 16px) 0 max(var(--chatInset, 16px), var(--titlebarInset, 0px));"
        ),
        "expected lowered 4-value shorthand with max(var(t.*), var(t.*)):\n{css}"
    );
    assert!(
        css.contains("margin-left: calc(var(--spacing04, 12px) + var(--pc-depth, 0) * 12px);"),
        "expected mixed imported token + component prop inside structured map calc:\n{css}"
    );

    // 2. Explicit fallbacks & chained token expressions lower recursively
    assert!(
        css.contains("--explicitFb: calc(var(--spacing10, var(--spacing05, 16px)) + 4px);"),
        "expected nested token inside explicit var() fallback to lower:\n{css}"
    );
    assert!(
        css.contains("--customFb: calc(var(--custom-local, var(--spacing04, 12px)) + 0px);"),
        "expected token inside custom-property fallback to lower:\n{css}"
    );
    assert!(
        css.contains("--derivedInset: calc(var(--spacing10, 64px) + var(--spacing05, 16px));"),
        "expected :root token calc(var(...)) to lower:\n{css}"
    );
    assert!(
        css.contains("--derivedInset: calc(var(--spacing10, 64px) + var(--spacing04, 12px));"),
        "expected token variant calc(var(...)) override to lower:\n{css}"
    );

    // 3. Standalone and embedded `var(--foo)` NEVER double-prefix to `var(----foo)`
    assert!(
        css.contains("padding-right: var(--spacing04);"),
        "expected standalone var(--spacing04) without double prefix:\n{css}"
    );
    assert!(
        css.contains("left: calc(0px - var(--titlebarInset));"),
        "expected embedded var(--titlebarInset) without double prefix:\n{css}"
    );
    assert!(
        !css.contains("var(----"),
        "must never emit quad-dash var(----...):\n{css}"
    );
    assert!(
        !css.contains("var(t."),
        "must never emit unlowered var(t.*):\n{css}"
    );
    assert!(
        !css.contains("var(--t-"),
        "must never leak import alias into CSS custom property var(--t-*):\n{css}"
    );

    // 4. Token prefix is honored inside raw calc() expressions too
    let prefixed = lower_html_css_with_options(
        &graph,
        &HtmlLowerOptions {
            token_prefix: Some("dw"),
            ..Default::default()
        },
    )
    .expect("lower prefixed css");
    assert!(
        prefixed
            .css
            .contains("--titlebarInset: calc(var(--dw-spacing10, 64px) + var(--dw-spacing05, 16px));"),
        "expected token_prefix applied inside calc():\n{}",
        prefixed.css
    );
}

#[test]
fn post_emit_css_var_invariant_rejects_broken_vars_and_ignores_strings_and_comments() {
    // Valid CSS (including comments, strings, data URLs, and nested fallbacks) passes
    let valid = r#"
/* var(t.ignoredInComment) var(----ignored) */
.a {
  content: "var(t.ignoredInString) var(----ignored)";
  background-image: url("data:image/svg+xml,var(ignored)");
  width: calc(var(--spacing10, var(--spacing05, 16px)) + 4px);
  padding-right: var(--titlebarInset);
}
"#;
    assert!(
        validate_emitted_css_vars(valid).is_ok(),
        "valid CSS should pass invariant"
    );

    // Unlowered alias var(t.spacing04) fails
    let bad_alias = ".a { width: calc(100% - var(t.spacing04)); }";
    let err = validate_emitted_css_vars(bad_alias).expect_err("must reject var(t.spacing04)");
    assert!(err.contains("t.spacing04"), "{err}");

    // Bare var(foo) fails
    let bad_bare = ".a { color: var(foo); }";
    assert!(validate_emitted_css_vars(bad_bare).is_err());

    // Quad-dash var(----spacing04) fails
    let bad_quad = ".a { padding-right: var(----spacing04); }";
    let err = validate_emitted_css_vars(bad_quad).expect_err("must reject var(----spacing04)");
    assert!(err.contains("----spacing04"), "{err}");

    // Invalid var nested inside a valid var's fallback fails
    let bad_nested = ".a { color: var(--ok, var(t.bad)); }";
    assert!(validate_emitted_css_vars(bad_nested).is_err());
}

#[test]
fn lower_html_css_errors_on_unresolved_imported_token_var_in_normal_and_preview_modes() {
    let tokens = "target html\npublic token spacing04 = 12px\n";
    let bad_calc = r#"
target html
import "./tokens.pc" as t
public component Broken {
  render div {
    style {
      width: calc(100% - var(t.doesNotExist))
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("broken.pc", bad_calc);
    let graph = PcGraph::load("broken.pc", &loader).expect("load");
    let err = lower_html_css(&graph).expect_err("must fail on unlowered var(t.doesNotExist)");
    assert!(err.contains("t.doesNotExist"), "{err}");

    let preview_err = lower_html_css_with_options(
        &graph,
        &HtmlLowerOptions {
            preview_mode: true,
            ..Default::default()
        },
    )
    .expect_err("preview mode must also enforce post-emit var() invariant");
    assert!(preview_err.contains("t.doesNotExist"), "{preview_err}");

    // Standalone unresolved dotted alias also fails rather than leaking `var(--t-doesNotExist)`
    let bad_standalone = r#"
target html
import "./tokens.pc" as t
public component BrokenStandalone {
  render div {
    style {
      paddingRight: var(t.doesNotExist)
    }
  }
}
"#;
    let loader2 = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("broken2.pc", bad_standalone);
    let graph2 = PcGraph::load("broken2.pc", &loader2).expect("load");
    let err2 = lower_html_css(&graph2).expect_err("must reject standalone unresolved var(t.doesNotExist)");
    assert!(err2.contains("t.doesNotExist"), "{err2}");
}

#[test]
fn raw_calc_integrates_with_graph_validation_unused_imports_token_rename_and_bare_refs() {
    let tokens = "target html\npublic token spacing05 = 16px\npublic token spacing10 = 64px\n";
    let only_calc = r#"
target html
import "./tokens.pc" as t

public component CalcOnly {
  render div {
    style {
      --localInset: 8px
      width: calc(100% - var(t.spacing05) - var(--localInset))
      maxWidth: calc(100% - t.spacing10)
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("calc_only.pc", only_calc);
    let mut graph = PcGraph::load("calc_only.pc", &loader).expect("load");

    // 1. Bare dotted token ref `t.spacing10` inside calc() lowers identically to `var(t.spacing10)`
    let lowered = lower_html_css(&graph).expect("lower calc_only");
    assert!(
        lowered
            .css
            .contains("width: calc(100% - var(--spacing05, 16px) - var(--localInset));"),
        "{}",
        lowered.css
    );
    assert!(
        lowered
            .css
            .contains("max-width: calc(100% - var(--spacing10, 64px));"),
        "{}",
        lowered.css
    );

    // 2. validate_graph tracks `t` as used inside Expr::Raw (no false unused-import warning)
    //    and accepts genuine local `var(--localInset)` without false pc.unknown_token error.
    let mut reg = TargetSchemaRegistry::new();
    reg.register(html_target_schema());
    let diags = validate_graph(&graph, &reg);
    let errors_or_unused: Vec<_> = diags
        .iter()
        .filter(|d| d.code == "pc.unknown_token" || d.code == "pc.unused_import")
        .collect();
    assert!(
        errors_or_unused.is_empty(),
        "expected zero unknown_token/unused_import diagnostics, got: {errors_or_unused:#?}"
    );

    // 3. Typo inside calc(var(t.spcing05)) surfaces actionable `pc.unknown_token` at validate stage
    let typo_src = r#"
target html
import "./tokens.pc" as t
public component Typo {
  render div {
    style {
      width: calc(100% - var(t.spcing05))
    }
  }
}
"#;
    let typo_loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("typo.pc", typo_src);
    let typo_graph = PcGraph::load("typo.pc", &typo_loader).expect("load typo");
    let typo_diags = validate_graph(&typo_graph, &reg);
    assert!(
        typo_diags
            .iter()
            .any(|d| d.code == "pc.unknown_token" && d.message.contains("var(t.spacing05)")),
        "expected actionable pc.unknown_token suggestion inside calc(), got: {typo_diags:#?}"
    );

    // 4. Token rename refactor updates `var(t.spacing05)` inside `calc(...)` and keeps import `t`
    let outcome = apply_graph_op(
        &mut graph,
        &GraphMutationOp::RenameToken {
            file: "tokens.pc".to_string(),
            namespace_path: Vec::new(),
            old_name: "spacing05".to_string(),
            new_name: "gutter".to_string(),
        },
    )
    .expect("rename token");
    assert!(
        outcome.changed_files.iter().any(|f| f == "calc_only.pc"),
        "calc_only.pc should be in changed_files: {:?}",
        outcome.changed_files
    );
    let updated_calc = paperclip::serialize_document(
        graph
            .documents
            .get("calc_only.pc")
            .expect("calc_only.pc doc"),
    );
    assert!(
        updated_calc.contains("var(t.gutter)") && updated_calc.contains("import \"./tokens.pc\" as t"),
        "expected RenameToken to rewrite calc(var(t.spacing05)) -> calc(var(t.gutter)) and keep import:\n{updated_calc}"
    );
}

