use std::fs;
use std::path::PathBuf;
use std::process::Command;

use paperclip::{
    format_source, lint_graph, validate_graph, CssMode, LintConfig, LinterRegistry,
    MemoryFileLoader, PcGraph, TargetSchemaRegistry,
};
use paperclip_html::css::{
    emit_react_dts, emit_react_tsx, lower_html_css, lower_html_css_with_options, HtmlLowerOptions,
};
use paperclip_html::schema::html_target_schema;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn exported_public_styles_with_nested_states_property_rules_and_dts_parity() {
    let tokens_src = r#"target any

public variant light
public token accent: color = #52ffd8
public token ink: color = #f4f6fb
public token glowAngle: angle = 0deg
public token space04: length = 16px

token variant light {
  ink: #111318
}
"#;

    let styles_src = r#"target html
import "./tokens.pc" as t

public style menuItem {
  padding: 16px
  color: t.ink
  borderRadius: 6px

  style variant hover {
    background: t.accent
  }
  style variant t.light {
    color: #111318
  }
}

public style menuItemCompact {
  paddingTop: 4px
}

public style codeEditor {
  borderRadius: 8px
  style global ".cm-scroller" {
    fontFamily: monospace
  }
}
"#;

    let consumer_src = r#"target html
import "./tokens.pc" as t
import "./styles.pc" as s

public component MenuRow {
  render div root {
    style extends s.menuItem {
      display: flex
    }
  }
}
"#;

    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens_src)
        .with_file("styles.pc", styles_src)
        .with_file("consumer.pc", consumer_src);

    // 1. Typed tokens emit `@property` rules + `.d.ts` exports
    let tok_graph = PcGraph::load("tokens.pc", &loader).expect("load tokens.pc");
    let tok_out = lower_html_css(&tok_graph).expect("lower tokens.pc");
    assert!(
        tok_out.css.contains("@property --glowAngle")
            || tok_out.css.contains("@property --glow-angle")
            || tok_out.property_rules.iter().any(|r| r.contains("syntax: \"<angle>\"")),
        "expected @property for typed angle token:\n{}",
        tok_out.css
    );
    assert!(
        tok_out
            .property_rules
            .iter()
            .any(|r| r.contains("syntax: \"<color>\"")),
        "expected @property for typed color token:\n{:?}",
        tok_out.property_rules
    );
    let tok_dts = emit_react_dts(&tok_out);
    assert!(
        tok_dts.contains("export declare const accent: string;"),
        "expected public token in tokens.pc.d.ts:\n{tok_dts}"
    );

    // 2. Public styles export atomic `PcStyle` handles + `pcStyle` helper in TSX & .d.ts
    let styles_graph = PcGraph::load("styles.pc", &loader).expect("load styles.pc");
    let styles_out = lower_html_css(&styles_graph).expect("lower styles.pc");
    assert_eq!(styles_out.public_styles.len(), 3);

    let menu_item = styles_out
        .public_styles
        .iter()
        .find(|s| s.name == "menuItem")
        .expect("menuItem exported");
    assert!(
        menu_item.entries.contains_key("padding-top")
            && menu_item.entries.contains_key("padding-right")
            && menu_item.entries.contains_key("padding-bottom")
            && menu_item.entries.contains_key("padding-left"),
        "expected 4-side shorthand expansion for deterministic pcStyle merging: {:?}",
        menu_item.entries
    );
    assert!(
        menu_item
            .entries
            .keys()
            .any(|k| k.contains("v(hover)") && k.ends_with("background")),
        "expected nested hover state in menuItem entries: {:?}",
        menu_item.entries
    );
    assert!(
        styles_out.css.contains("@layer pc.inner")
            && styles_out.css.contains(":where(.cm-scroller)"),
        "expected scoped @layer pc.inner :where(.cm-scroller) rule:\n{}",
        styles_out.css
    );

    let styles_tsx = emit_react_tsx(&styles_out, "./styles.pc.css");
    assert!(
        styles_tsx.contains("import \"./styles.pc.css\";"),
        "expected styles.pc.css import:\n{styles_tsx}"
    );
    assert!(
        styles_tsx.contains("export function pcStyle(")
            && styles_tsx.contains("export const menuItem: PcStyle =")
            && styles_tsx.contains("export const menuItemCompact: PcStyle ="),
        "expected exported PcStyle handles and pcStyle helper:\n{styles_tsx}"
    );

    let styles_dts = emit_react_dts(&styles_out);
    assert!(
        styles_dts.contains("export declare function pcStyle(")
            && styles_dts.contains("export declare const menuItem: PcStyle;"),
        "expected PcStyle declarations in styles.pc.d.ts:\n{styles_dts}"
    );

    // 3. `style extends s.menuItem` inside a component inherits nested hover/light styles too!
    let consumer_graph = PcGraph::load("consumer.pc", &loader).expect("load consumer.pc");
    let consumer_out = lower_html_css(&consumer_graph).expect("lower consumer.pc");
    assert!(
        consumer_out.css.contains(":hover"),
        "expected consumer extending s.menuItem to inherit nested hover state:\n{}",
        consumer_out.css
    );
    assert!(
        consumer_out.css.contains("[data-pc-variant~=\"light\"]"),
        "expected consumer extending s.menuItem to inherit nested t.light state:\n{}",
        consumer_out.css
    );
}

#[test]
fn modern_css_portable_triggers_enter_starting_style_and_ordered_fallbacks() {
    let pc = r#"target html

public trigger everyOther { ":nth-child(2n)" }

public component Popover {
  variant open trigger { open }
  variant focusInside trigger { focusWithin }
  variant striped trigger { everyOther }
  transition enter -> open { duration: 0.18s; easing: easeOut }

  render div root(popover: "auto") {
    style {
      maxHeight: prefer(100dvh, fallback: 100vh)
    }
    style "::details-content" {
      padding: 8px
    }
    style variant enter {
      opacity: 0
      transform: translateY(6px)
    }
    style variant open {
      opacity: 1
      transform: translateY(0)
    }
    style variant focusInside {
      outline: 2px solid #52ffd8
    }
    style variant striped {
      background: #1a202c
    }
    slot children
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("popover.pc", pc);
    let graph = PcGraph::load("popover.pc", &loader).expect("load popover.pc");
    let mut reg = TargetSchemaRegistry::new();
    reg.register(html_target_schema());
    let diags = validate_graph(&graph, &reg);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| matches!(d.severity, paperclip::DiagnosticSeverity::Error))
        .collect();
    assert!(errors.is_empty(), "expected zero validation errors, got: {errors:#?}");

    let out = lower_html_css(&graph).expect("lower popover.pc");
    let vh_pos = out
        .css
        .find("max-height: 100vh;")
        .expect("expected 100vh fallback");
    let dvh_pos = out
        .css
        .find("max-height: 100dvh;")
        .expect("expected 100dvh primary");
    assert!(vh_pos < dvh_pos, "100vh fallback must precede 100dvh:\n{}", out.css);

    assert!(out.css.contains(":popover-open"), "{}", out.css);
    assert!(out.css.contains(":has(:focus-visible)"), "{}", out.css);
    assert!(out.css.contains(":nth-child(2n)"), "{}", out.css);
    assert!(out.css.contains("::details-content"), "{}", out.css);
    assert!(out.css.contains("transition-behavior: allow-discrete;"), "{}", out.css);
    assert!(
        out.css.contains("@media (prefers-reduced-motion: reduce)")
            && out.css.contains("transition-duration: 0.01ms;"),
        "expected automatic prefers-reduced-motion guard on transition:\n{}",
        out.css
    );

    // Zero false `pc.unknown_motion_variant` warning on `enter` / `open`!
    assert!(
        !diags.iter().any(|d| d.code == "pc.unknown_motion_variant"),
        "enter/open must not emit pc.unknown_motion_variant: {diags:#?}"
    );

    // `@starting-style` MUST appear strictly after the active `open` rule!
    let open_pos = out
        .css
        .find("opacity: 1;")
        .expect("expected open rule opacity: 1");
    let starting_pos = out
        .css
        .find("@starting-style")
        .expect("expected @starting-style block");
    assert!(
        starting_pos > open_pos,
        "@starting-style must emit strictly after active open rule:\n{}",
        out.css
    );

    // Lifecycle `enter` pose must NOT be exposed as a manual boolean prop on BasePopoverProps
    let tsx = emit_react_tsx(&out, "./popover.pc.css");
    assert!(
        !tsx.contains("enter?: boolean;"),
        "lifecycle `enter` pose must not be exposed as a public React prop:\n{tsx}"
    );
}

#[test]
fn slot_styles_style_global_validation_formatter_and_lint_audit() {
    let prose_src = r#"target html

public component ArticleBody {
  render article root {
    slot content {
      style {
        color: #f4f6fb
        fontSize: 16px
      }
      style global "h1, h2" {
        fontWeight: 700
      }
      style global "blockquote" {
        paddingLeft: 16px
      }
    }
  }
}
"#;

    // 1. Formatter round-trip is idempotent
    let fmt1 = format_source(prose_src, "prose/article.pc").expect("fmt1");
    let fmt2 = format_source(&fmt1, "prose/article.pc").expect("fmt2");
    assert_eq!(fmt1, fmt2, "formatter round-trip must be idempotent");
    assert!(fmt1.contains("style global \"h1, h2\""), "{fmt1}");

    // 2. HTML lowering emits host ambient style + `@layer pc.inner` `:where(...)` rules
    let loader = MemoryFileLoader::default().with_file("prose/article.pc", prose_src);
    let graph = PcGraph::load("prose/article.pc", &loader).expect("load prose/article.pc");
    let out = lower_html_css(&graph).expect("lower prose/article.pc");
    assert!(out.css.contains("font-size: 16px;"), "{}", out.css);
    assert!(out.css.contains("@layer pc.inner"), "{}", out.css);
    assert!(out.css.contains(":where(h1, h2)"), "{}", out.css);
    assert!(out.css.contains(":where(blockquote)"), "{}", out.css);

    // 3. Bare top-level `style global` is a hard schema error
    let bad_root = r#"target html
style global "div" {
  color: red
}
"#;
    let bad_graph = PcGraph::load(
        "bad.pc",
        &MemoryFileLoader::default().with_file("bad.pc", bad_root),
    )
    .expect("parse bad.pc");
    let mut reg = TargetSchemaRegistry::new();
    reg.register(html_target_schema());
    let diags = validate_graph(&bad_graph, &reg);
    assert!(
        diags.iter().any(|d| d.code == "pc.top_level_global_style"),
        "expected pc.top_level_global_style error, got: {diags:#?}"
    );

    // 4. Linter audits `style global` on regular elements and respects `global_style_allowed_in`
    let el_global = r#"target html
public component BadCard {
  render div root {
    style global "a" {
      color: #52ffd8
    }
  }
}
"#;
    let el_graph = PcGraph::load(
        "ui/card.pc",
        &MemoryFileLoader::default().with_file("ui/card.pc", el_global),
    )
    .expect("load card.pc");
    let lint_rep = lint_graph(&el_graph, &LinterRegistry::new(), &LintConfig::default());
    assert!(
        lint_rep
            .findings
            .iter()
            .any(|f| f.rule_id == "style-global-escape"),
        "expected style-global-escape finding on regular element: {:#?}",
        lint_rep.findings
    );

    // Allowlisted folder passes cleanly on `slot` `style global`
    let mut allow_cfg = LintConfig::default();
    allow_cfg.global_style_allowed_in = vec!["prose/*.pc".to_string()];
    let prose_rep = lint_graph(&graph, &LinterRegistry::new(), &allow_cfg);
    assert!(
        !prose_rep
            .findings
            .iter()
            .any(|f| f.rule_id == "style-global-escape"),
        "prose/article.pc should satisfy global_style_allowed_in: {:#?}",
        prose_rep.findings
    );
}

#[test]
fn atomic_css_mode_deduplicates_declarations_and_preserves_marker_classes() {
    let pc = r#"target html

public component CardA {
  render div root {
    style {
      display: flex
      alignItems: center
      gap: 8px
      color: #ffffff
    }
  }
}

public component CardB {
  render div root {
    style {
      display: flex
      alignItems: center
      gap: 8px
      color: #52ffd8
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("cards.pc", pc);
    let graph = PcGraph::load("cards.pc", &loader).expect("load cards.pc");

    let std_out = lower_html_css(&graph).expect("standard lower");
    assert_eq!(std_out.css.matches("display: flex;").count(), 2);

    let atomic_out = lower_html_css_with_options(
        &graph,
        &HtmlLowerOptions {
            css_mode: CssMode::Atomic,
            ..HtmlLowerOptions::default()
        },
    )
    .expect("atomic lower");
    assert_eq!(
        atomic_out.css.matches("display: flex;").count(),
        1,
        "expected atomic CSS deduplication for display: flex:\n{}",
        atomic_out.css
    );
    assert_eq!(
        atomic_out.css.matches("align-items: center;").count(),
        1,
        "expected atomic CSS deduplication for align-items: center:\n{}",
        atomic_out.css
    );
    assert_eq!(
        atomic_out.css.matches("row-gap: 8px;").count(),
        1,
        "expected atomic CSS deduplication for row-gap: 8px:\n{}",
        atomic_out.css
    );
    assert_eq!(
        atomic_out.css.matches("column-gap: 8px;").count(),
        1,
        "expected atomic CSS deduplication for column-gap: 8px:\n{}",
        atomic_out.css
    );
    // Readable marker classes remain attached alongside atomic classes
    assert!(
        atomic_out.components[0].root_class.contains("_pc_CardA_div_")
            && atomic_out.components[0].root_class.contains("p-"),
        "expected readable marker + atomic classes: {}",
        atomic_out.components[0].root_class
    );
}

#[test]
fn react_ergonomics_exact_refs_direct_root_props_pc_style_and_strict_tsc() {
    let styles_pc = r#"target html

public style mt4 {
  marginTop: 16px
}

public style padLg {
  padding: 24px
}

public style padTopSm {
  paddingTop: 4px
}
"#;

    let primitives_pc = r#"target html

public component PrimaryButton {
  variant primary
  render button root {
    style { padding: 8px 16px }
    style variant primary { background: #52ffd8 }
    slot children
  }
}

public component TextInput {
  prop size: "sm" | "md" | "lg" = "md"
  render input root {
    style { padding: 8px }
  }
}

public component ModalDialog {
  render dialog root {
    style { padding: 24px }
    slot children
  }
}
"#;

    let loader = MemoryFileLoader::default()
        .with_file("styles.pc", styles_pc)
        .with_file("primitives.pc", primitives_pc);

    let styles_out = lower_html_css(&PcGraph::load("styles.pc", &loader).unwrap()).unwrap();
    let prim_out = lower_html_css(&PcGraph::load("primitives.pc", &loader).unwrap()).unwrap();

    let styles_tsx = emit_react_tsx(&styles_out, "./styles.pc.css");
    let prim_tsx = emit_react_tsx(&prim_out, "./primitives.pc.css");
    let styles_dts = emit_react_dts(&styles_out);
    let prim_dts = emit_react_dts(&prim_out);

    assert!(prim_tsx.contains("React.forwardRef<HTMLButtonElement, BasePrimaryButtonProps>"));
    assert!(prim_tsx.contains("React.forwardRef<HTMLInputElement, BaseTextInputProps>"));
    assert!(prim_tsx.contains("React.forwardRef<HTMLDialogElement, BaseModalDialogProps>"));
    assert!(prim_dts.contains("React.RefAttributes<HTMLButtonElement>"));
    assert!(prim_dts.contains("React.RefAttributes<HTMLInputElement>"));
    assert!(prim_dts.contains("React.RefAttributes<HTMLDialogElement>"));

    // Run real `tsc --noEmit` when workspace `tsc` is installed
    let root = workspace_root();
    let tsc_bin = root.join("node_modules/.bin/tsc");
    if !tsc_bin.exists() {
        return;
    }

    let tmp_dir = root.join("libs/rust/target/tmp-dev-unblocking-tsc");
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).unwrap();

    fs::write(tmp_dir.join("styles.pc.css"), &styles_out.css).unwrap();
    fs::write(tmp_dir.join("primitives.pc.css"), &prim_out.css).unwrap();
    fs::write(tmp_dir.join("styles.pc.tsx"), &styles_tsx).unwrap();
    fs::write(tmp_dir.join("primitives.pc.tsx"), &prim_tsx).unwrap();
    fs::write(tmp_dir.join("styles.pc.d.ts"), &styles_dts).unwrap();
    fs::write(tmp_dir.join("primitives.pc.d.ts"), &prim_dts).unwrap();
    fs::write(tmp_dir.join("css.d.ts"), "declare module \"*.css\";\n").unwrap();

    let app_tsx = r#"import { useRef } from "react";
import { mt4, padLg, padTopSm, pcStyle } from "./styles.pc.tsx";
import { PrimaryButton, TextInput, ModalDialog } from "./primitives.pc.tsx";

export function App({ compact }: { compact: boolean }) {
  const btnRef = useRef<HTMLButtonElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const dialogRef = useRef<HTMLDialogElement>(null);

  return (
    <div className={pcStyle(padLg, compact && padTopSm)}>
      <PrimaryButton
        ref={btnRef}
        primary
        type="submit"
        disabled={false}
        aria-busy={false}
        data-testid="save-btn"
        onClick={() => dialogRef.current?.showModal()}
        pcStyle={[mt4, compact && padTopSm]}
      >
        Save
      </PrimaryButton>
      <TextInput
        ref={inputRef}
        size="lg"
        placeholder="Email"
        onChange={(e) => console.log(e.currentTarget.value)}
      />
      <ModalDialog ref={dialogRef} open={false}>
        Hello
      </ModalDialog>
    </div>
  );
}
"#;
    fs::write(tmp_dir.join("app.tsx"), app_tsx).unwrap();

    let react_types = root.join("libs/ui/node_modules/@types/react");
    let tsconfig = format!(
        r#"{{
  "compilerOptions": {{
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "Bundler",
    "jsx": "react-jsx",
    "strict": true,
    "noUnusedLocals": true,
    "noEmit": true,
    "skipLibCheck": true,
    "allowImportingTsExtensions": true,
    "paths": {{
      "react": ["{rt}/index.d.ts"],
      "react/jsx-runtime": ["{rt}/jsx-runtime.d.ts"]
    }}
  }},
  "include": ["css.d.ts", "styles.pc.tsx", "primitives.pc.tsx", "app.tsx"]
}}"#,
        rt = react_types.display()
    );
    fs::write(tmp_dir.join("tsconfig.json"), tsconfig).unwrap();

    let output = Command::new(&tsc_bin)
        .arg("-p")
        .arg(tmp_dir.join("tsconfig.json"))
        .output()
        .expect("run tsc");
    let _ = fs::remove_dir_all(&tmp_dir);

    assert!(
        output.status.success(),
        "strict tsc --noEmit failed!\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

#[test]
fn atomic_css_orders_shorthands_before_longhands_and_public_styles_after_components() {
    let pc = r#"target html

public token r = 12px

public style inlinePad {
  paddingInline: 16px
  gap: 8px
  overflow: hidden
  borderRadius: var(r)
}

public style overrideLeft {
  paddingLeft: 4px
  rowGap: 20px
  overflowY: auto
  borderTopLeftRadius: 0px
  background: #ff00aa
}

public component CompFirstLonghand {
  variant active
  render button {
    style {
      paddingTop: 4px
      borderTopWidth: 3px
      background: #111111
    }
    style variant active {
      background: #222222
    }
    text "A"
  }
}

public component CompThenShorthand {
  render div {
    style {
      padding: 16px
      paddingTop: 4px
      border: 1px solid #cccccc
      borderTopWidth: 3px
    }
    text "B"
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("order.pc", pc);
    let graph = PcGraph::load("order.pc", &loader).expect("load order.pc");
    let mut opts = HtmlLowerOptions::default();
    opts.css_mode = CssMode::Atomic;
    let out = lower_html_css_with_options(&graph, &opts).expect("lower atomic order.pc");

    // 1. Broad shorthand (`border: 1px solid #cccccc`) MUST precede longhand (`border-top-width: 3px`)
    // even though `CompFirstLonghand` encountered `border-top-width: 3px` first!
    let border_pos = out
        .css
        .find("border: 1px solid #cccccc;")
        .expect("border shorthand rule");
    let border_top_w_pos = out
        .css
        .find("border-top-width: 3px;")
        .expect("border-top-width longhand rule");
    assert!(
        border_pos < border_top_w_pos,
        "broad shorthand `border` must precede `border-top-width` in atomic CSS:\n{}",
        out.css
    );

    // 2. `padding: 16px` + `paddingTop: 4px` expanded to longhands with no stale `padding-top: 16px`
    // class on `CompThenShorthand`!
    assert!(
        !out.css.contains("padding: 16px;"),
        "4-side padding shorthand should expand to longhands in atomic mode:\n{}",
        out.css
    );
    let comp_b = out
        .components
        .iter()
        .find(|c| c.name == "CompThenShorthand")
        .unwrap();
    let pad_top_4_cls = out
        .rules
        .iter()
        .find(|r| r.declarations == vec![("padding-top".to_string(), "4px".to_string())])
        .expect("padding-top: 4px atomic rule")
        .selector
        .trim_start_matches('.');
    let pad_top_16_cls = out
        .rules
        .iter()
        .find(|r| r.declarations == vec![("padding-top".to_string(), "16px".to_string())]);
    assert!(
        comp_b.root_class.contains(pad_top_4_cls),
        "CompThenShorthand root must carry padding-top: 4px class ({pad_top_4_cls}): {}",
        comp_b.root_class
    );
    if let Some(stale) = pad_top_16_cls {
        let stale_cls = stale.selector.trim_start_matches('.');
        assert!(
            !comp_b.root_class.contains(stale_cls),
            "CompThenShorthand must NOT keep overwritten padding-top: 16px class ({stale_cls}): {}",
            comp_b.root_class
        );
    }

    // 3. `public style` rules (`.pc-s-...`) MUST emit AFTER component variant rules so caller `pcStyle` wins ties
    let comp_variant_pos = out
        .css
        .find("background: #222222;")
        .expect("component variant rule");
    let public_style_pos = out
        .css
        .find("background: #ff00aa;")
        .expect("exported public style rule");
    assert!(
        comp_variant_pos < public_style_pos,
        "exported public styles must appear AFTER component variant rules:\n{}",
        out.css
    );

    // 4. Shorthand expansion in `public style` handles `paddingInline`, `gap`, `overflow`, and `var(r)` `borderRadius`
    let inline_pad = out
        .public_styles
        .iter()
        .find(|s| s.name == "inlinePad")
        .expect("inlinePad");
    assert!(inline_pad.entries.contains_key("padding-left"));
    assert!(inline_pad.entries.contains_key("padding-right"));
    assert!(inline_pad.entries.contains_key("row-gap"));
    assert!(inline_pad.entries.contains_key("column-gap"));
    assert!(inline_pad.entries.contains_key("overflow-x"));
    assert!(inline_pad.entries.contains_key("overflow-y"));
    assert!(inline_pad.entries.contains_key("border-top-left-radius"));

    // 5. Generated React `<button>` uses clean `ref={ref}` without `as React.Ref<never>`
    let tsx = emit_react_tsx(&out, "./order.pc.css");
    assert!(
        tsx.contains("<button ref={ref} "),
        "intrinsic button should emit clean `ref={{ref}}`:\n{tsx}"
    );

    // 6. Strict 1-level nesting invariant: rejects nested `style` inside anonymous element style
    //    AND rejects >1 level nesting inside named styles (preserving flat Studio Inspector mapping).
    let bad_anon_nested = r#"target html
public component BadAnon {
  render div {
    style {
      padding: 8px
      style variant hover { color: red }
    }
  }
}
"#;
    let bad_deep_nested = r#"target html
public style badDeep {
  padding: 8px
  style variant hover {
    style "::before" { content: "" }
  }
}
"#;
    let mut reg = TargetSchemaRegistry::new();
    reg.register(html_target_schema());
    let g1 = PcGraph::load(
        "bad1.pc",
        &MemoryFileLoader::default().with_file("bad1.pc", bad_anon_nested),
    )
    .unwrap();
    let d1 = validate_graph(&g1, &reg);
    assert!(
        d1.iter()
            .any(|d| d.code == "pc.nested_style_only_in_named_style"),
        "expected pc.nested_style_only_in_named_style, got: {d1:#?}"
    );
    let g2 = PcGraph::load(
        "bad2.pc",
        &MemoryFileLoader::default().with_file("bad2.pc", bad_deep_nested),
    )
    .unwrap();
    let d2 = validate_graph(&g2, &reg);
    assert!(
        d2.iter().any(|d| d.code == "pc.nested_style_max_depth"),
        "expected pc.nested_style_max_depth, got: {d2:#?}"
    );
}
