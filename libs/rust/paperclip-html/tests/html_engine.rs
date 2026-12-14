use paperclip::{validate_graph, MemoryFileLoader, PcGraph};
use paperclip::engine::EngineRegistry;
use paperclip_html::{
    build_html_rendered_tree, diff_html, emit_react_dts, emit_react_tsx, emit_react_tsx_with,
    emit_react_tsx_with_options, lower_html_css, HtmlPatch, HtmlTargetEngine, MountCodegen,
    ReactCodegenOptions,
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
            ..MountCodegen::default()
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
        HtmlPatch::UpdateMount { virt_id, params, bindings, variants, .. }
            if !virt_id.is_empty()
            && params.get("flow.lines") == Some(&serde_json::json!(220))
            && bindings.contains_key("flow.lines")
            && variants.get("glow") == Some(&true)
    )));
    assert!(!patches.iter().any(|p| matches!(p, HtmlPatch::ReplaceNode { .. })));

    let tree = build_html_rendered_tree(&out2);
    assert_eq!(tree[0].children[0].mount_target.as_deref(), Some("acme/shader"));
}

#[test]
fn self_hosting_react_compiler_slots_attrs_dynamic_vars_and_hoc() {
    let pc = r##"
target html

public component Badge {
  prop label = "Info"
  variant active
  render span badgeRoot {
    style {
      padding: 2px 8px
    }
    text label
  }
}

public component StatusToast {
  script(src: "./StatusToast.controller.tsx", target: "react", name: "StatusToast")
  script("../code/toast-behavior.ts", target: "behavior")
  prop text = "Saved"
  prop docsUrl = "https://dotwork.app"
  prop progress = "50%"
  variant kind = info | error

  render div root {
    style {
      width: var(progress)
      display: flex
      gap: 8px
    }
    Badge statusBadge(label: "Live", active: true)
    slot icon {
      span {
        text "Design-time placeholder"
      }
    }
    a docsLink(href: docsUrl, target: "_blank") {
      text text
    }
    button dismissBtn(type: "button") {
      text "Dismiss"
    }
    slot children {
      span {
        text "Default canvas preview"
      }
    }
  }
}
"##;

    let mem = MemoryFileLoader::default().with_file("StatusToast.pc", pc);
    let graph = PcGraph::load("StatusToast.pc", &mem).unwrap();
    let out = lower_html_css(&graph).unwrap();

    // Dynamic `prop progress` referenced via `var(progress)` emits `--pc-progress`
    assert!(out.css.contains("var(--pc-progress, \"50%\")") || out.css.contains("var(--pc-progress,"));
    let toast = out
        .components
        .iter()
        .find(|c| c.name == "StatusToast")
        .expect("StatusToast component");
    assert_eq!(toast.scripts.len(), 2);
    assert_eq!(toast.scripts[0].target, "react");
    assert_eq!(toast.scripts[1].target, "behavior");
    assert_eq!(toast.scripts[1].src, "../code/toast-behavior.ts");
    assert!(toast
        .dynamic_css_vars
        .iter()
        .any(|(p, v)| p == "progress" && v == "--pc-progress"));

    // Default codegen: design-time slot previews omitted at runtime, named slots & elements threaded
    let tsx = emit_react_tsx(&out, "./StatusToast.css");
    assert!(tsx.contains("import * as _script_0 from \"./StatusToast.controller\";"));
    assert!(tsx.contains("export type BaseStatusToastProps = {"));
    assert!(tsx.contains("icon?: React.ReactNode;"));
    assert!(tsx.contains("dismissBtn?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement> & React.RefAttributes<HTMLButtonElement>;"));
    assert!(tsx.contains("docsLink?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.AnchorHTMLAttributes<HTMLAnchorElement> & React.RefAttributes<HTMLAnchorElement>;"));
    assert!(tsx.contains("statusBadge?: { as?: React.ElementType; className?: string } & Partial<React.ComponentProps<typeof Badge>>;"));
    assert!(tsx.contains("$$scopeClassName?: string;"));
    assert!(tsx.contains("href={props.docsUrl ?? \"https://dotwork.app\"}"));
    assert!(tsx.contains("\"--pc-progress\": props.progress"));
    assert!(tsx.contains("<Badge $$scopeClassName="));
    assert!(tsx.contains("{props.icon}"));
    assert!(!tsx.contains("Design-time placeholder"));
    assert!(tsx.contains("export const StatusToast = React.memo(_script_0.StatusToast(_StatusToast));"));
    assert!(tsx.contains("export type StatusToastProps = React.ComponentProps<typeof StatusToast>;"));

    // Opt-in runtime slot fallbacks
    let tsx_fallback = emit_react_tsx_with_options(
        &out,
        "./StatusToast.css",
        &ReactCodegenOptions {
            mount: MountCodegen::default(),
            slot_fallbacks_at_runtime: true,
            ..ReactCodegenOptions::default()
        },
    );
    assert!(tsx_fallback.contains("{props.icon ?? ("));
    assert!(tsx_fallback.contains("Design-time placeholder"));

    // Standalone .d.ts declarations
    let dts = emit_react_dts(&out);
    assert!(dts.contains("export type BaseStatusToastProps = {"));
    assert!(dts.contains("export declare const StatusToast:"));
}

#[test]
fn cross_file_pc_imports_bare_prop_calc_and_public_token_exports() {
    let tokens_pc = r#"
target any
public token ink = #f3f2ed
public token slotBlue = #6095ff
public token space1 = 4px
"#;
    let primitives_pc = r#"
target html
import "./tokens.pc" as theme
public component Pill {
  prop label = "Active"
  render span root {
    style {
      color: theme.ink
      padding: { x: theme.space1, y: 2px }
    }
    text label
  }
}
"#;
    let sidebar_pc = r#"
target html
import "./tokens.pc" as theme
import "./primitives.pc" as ui

public component LayerRow {
  prop depth = 0
  variant selected
  variant hovered trigger { hover }

  render div root {
    style {
      display: flex
      alignItems: center
      gap: theme.space1
      padding: { y: 2px, right: 5px, left: calc(4px + depth * 12px) }
      color: theme.ink
    }
    style variant selected {
      border: { width: 1px, style: solid, color: theme.slotBlue }
    }
    ui.Pill badge(label: "Slot")
    slot children {
      text "Preview Row"
    }
  }
}
"#;

    let mem = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens_pc)
        .with_file("primitives.pc", primitives_pc)
        .with_file("left-sidebar.pc", sidebar_pc);

    let tok_graph = PcGraph::load("tokens.pc", &mem).unwrap();
    let tok_out = lower_html_css(&tok_graph).unwrap();
    let tok_tsx = emit_react_tsx(&tok_out, "./tokens.pc.css");
    assert!(tok_tsx.contains("export const ink = \"var(--ink)\";"), "{tok_tsx}");
    assert!(tok_tsx.contains("export const slotBlue = \"var(--slotBlue)\";"), "{tok_tsx}");

    let side_graph = PcGraph::load("left-sidebar.pc", &mem).unwrap();
    let side_out = lower_html_css(&side_graph).unwrap();
    assert!(
        side_out.css.contains("calc(4px + var(--pc-depth, 0) * 12px)"),
        "expected bare prop `depth` lowered inside calc():\n{}",
        side_out.css
    );
    let side_tsx = emit_react_tsx(&side_out, "./left-sidebar.pc.css");
    assert!(
        side_tsx.contains("import * as ui from \"./primitives.pc.tsx\";"),
        "{side_tsx}"
    );
    assert!(side_tsx.contains("<ui.Pill $$scopeClassName="), "{side_tsx}");
    assert!(side_tsx.contains("\"--pc-depth\": props.depth"), "{side_tsx}");
    assert!(side_tsx.contains("...props.root?.style"), "{side_tsx}");
}

#[test]
fn slot_shadowed_element_names_and_unused_imports_stay_type_safe() {
    let helper_pc = r#"
target html
public component Unused {
  render span root { text "Unused" }
}
"#;
    let bar_pc = r#"
target html
import "./helper.pc" as unused

public component ActionBar {
  render div root {
    div actions {
      style { display: flex }
      slot actions
    }
    button primaryBtn(type: "button") {
      text "Go"
    }
  }
}
"#;
    let mem = MemoryFileLoader::default()
        .with_file("helper.pc", helper_pc)
        .with_file("bar.pc", bar_pc);
    let graph = PcGraph::load("bar.pc", &mem).unwrap();
    let out = lower_html_css(&graph).unwrap();
    let tsx = emit_react_tsx(&out, "./bar.pc.css");
    assert!(
        !tsx.contains("import * as unused"),
        "unused .pc namespace imports should be omitted:\n{tsx}"
    );
    assert!(
        !tsx.contains("props.actions?.as") && !tsx.contains("props.actions?.className"),
        "named element shadowed by a same-name slot must not emit element-override prop access:\n{tsx}"
    );
    assert!(tsx.contains("actions?: React.ReactNode;"), "{tsx}");
    assert!(tsx.contains("{props.actions}"), "{tsx}");
    // Default attrs precede `{..._omit(props.primaryBtn, ...)}` so caller overrides win
    let type_idx = tsx.find("type=\"button\"").expect("type attr");
    let spread_idx = tsx.find("_omit(props.primaryBtn").expect("primaryBtn spread");
    assert!(
        type_idx < spread_idx,
        "default HTML attrs should precede caller override spread:\n{tsx}"
    );
}

#[test]
fn html_node_and_patch_json_wire_contract_uses_camel_case_fields() {
    let v1 = r#"
target html
public component Card {
  render div root {
    style { padding: 8px }
    span title { text "Hello" }
  }
}
"#;
    let v2 = r#"
target html
public component Card {
  render div root {
    style { padding: 16px }
    span title { text "World" }
    span badge { text "New" }
  }
}
"#;
    let g1 = PcGraph::load("card.pc", &MemoryFileLoader::default().with_file("card.pc", v1)).unwrap();
    let g2 = PcGraph::load("card.pc", &MemoryFileLoader::default().with_file("card.pc", v2)).unwrap();
    let out1 = lower_html_css(&g1).unwrap();
    let out2 = lower_html_css(&g2).unwrap();

    // HtmlNode wire fields must be camelCase (`sourceId`, `className`) matching @dotwork/html-host
    let root_json = serde_json::to_value(&out1.components[0].root).unwrap();
    assert!(root_json.get("sourceId").is_some(), "missing sourceId: {root_json}");
    assert!(root_json.get("className").is_some(), "missing className: {root_json}");
    assert!(root_json.get("source_id").is_none(), "unexpected snake_case source_id: {root_json}");
    assert!(root_json.get("class_name").is_none(), "unexpected snake_case class_name: {root_json}");

    // HtmlPatch wire fields must be camelCase (`cssText`, `parentPath`, `className`)
    let patches = diff_html(&out1, &out2);
    let patches_json = serde_json::to_value(&patches).unwrap();
    let arr = patches_json.as_array().expect("patches array");
    let replace_rule = arr
        .iter()
        .find(|p| p["op"] == "replaceCssRule")
        .expect("replaceCssRule patch");
    assert!(replace_rule.get("cssText").is_some(), "missing cssText: {replace_rule}");
    assert!(replace_rule.get("css_text").is_none(), "unexpected css_text: {replace_rule}");

    let insert_child = arr
        .iter()
        .find(|p| p["op"] == "insertChild")
        .expect("insertChild patch");
    assert!(insert_child.get("parentPath").is_some(), "missing parentPath: {insert_child}");
    assert!(insert_child.get("parent_path").is_none(), "unexpected parent_path: {insert_child}");
    assert!(insert_child["node"].get("className").is_some(), "missing node.className: {insert_child}");
}

#[test]
fn imported_component_instances_emit_base_css_exclusive_variants_dynamic_vars_and_unquoted_font_stack() {
    let ui_pc = r#"
target html

public component Pill {
  prop depth = 0
  variant tone = default | active
  render span root {
    style {
      display: inline-flex
      paddingLeft: calc(4px + depth * 12px)
      color: #cccccc
    }
    style variant active {
      color: #6ee7b7
    }
    slot children
  }
}
"#;
    let page_pc = r#"
target html
import "./ui.pc" as ui

public component Page {
  render div stage {
    style {
      font: { family: "Inter, -apple-system, sans-serif", size: 12px }
    }
    ui.Pill(tone: "active", depth: 2) {
      text "Live"
    }
    ui.Pill(tone: "default", depth: 1) {
      text "Second"
    }
  }
}
"#;
    let mem = MemoryFileLoader::default()
        .with_file("ui.pc", ui_pc)
        .with_file("page.pc", page_pc);
    let graph = PcGraph::load("page.pc", &mem).unwrap();
    let out = lower_html_css(&graph).unwrap();

    // Imported component base CSS and variant rules must be emitted exactly once
    let pill_rule_count = out
        .rules
        .iter()
        .filter(|r| r.selector.contains("_pc_Pill_span_") && !r.selector.contains(".v-active"))
        .count();
    assert_eq!(pill_rule_count, 1, "imported Pill base CSS must be emitted once:\n{}", out.css);
    assert!(
        out.css.contains(".v-active") && out.css.contains("#6ee7b7"),
        "imported Pill exclusive variant CSS missing:\n{}",
        out.css
    );
    assert!(
        out.css.contains("font-family: Inter, -apple-system, sans-serif;"),
        "comma-separated font stack must be unquoted:\n{}",
        out.css
    );

    // Instance root node carries exclusive variant class `v-active` AND inline `--pc-depth: 2`
    let root_json = serde_json::to_value(&out.components[0].root).unwrap();
    let first_pill = &root_json["children"][0];
    let first_cls = first_pill["className"].as_str().unwrap_or("");
    assert!(first_cls.contains("v-active"), "expected v-active on first Pill: {first_cls}");
    assert_eq!(
        first_pill["attrs"]["style"].as_str().unwrap_or(""),
        "--pc-depth: 2",
        "expected inline dynamic CSS var on first Pill: {first_pill}"
    );
    let second_pill = &root_json["children"][1];
    assert_eq!(
        second_pill["attrs"]["style"].as_str().unwrap_or(""),
        "--pc-depth: 1",
        "expected inline dynamic CSS var on second Pill: {second_pill}"
    );
}

#[test]
fn global_theming_token_blocks_variants_triggers_and_component_overrides() {
    let tokens_pc = r#"
target any

/** Light color mode */
public variant light
public variant compact

public token {
  bg: #0a0a0d
  surface: #121216
  ink: #f3f2ed
  space05: 16px
}

token variant light {
  bg: #f8f9fb
  surface: #ffffff
  ink: #111114
}

token variant light + compact {
  space05: 12px
}
"#;

    let web_theme_pc = r#"
target html
import "./tokens.pc" as t

public variant mobile trigger { "@media (max-width: 640px)" }

token variant mobile {
  t.space05: 8px
}
"#;

    let card_pc = r#"
target html
import "./tokens.pc" as tok
import "./web-theme.pc" as web

public component ThemeCard {
  variant hovered trigger { hover }

  render article root {
    style {
      background: tok.surface
      color: tok.ink
      padding: tok.space05
    }
    style variant tok.light {
      borderColor: #d1d5db
    }
    style variant tok.light + hovered {
      borderColor: #111114
    }
    style variant web.mobile {
      display: block
    }
    text "Hello Theme"
  }
}
"#;

    let mem = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens_pc)
        .with_file("web-theme.pc", web_theme_pc)
        .with_file("card.pc", card_pc);

    // 1. Pure token file passes validation cleanly and exposes doc_variants
    let tok_graph = PcGraph::load("tokens.pc", &mem).unwrap();
    let tok_diags = paperclip::validate_graph(&tok_graph, &paperclip::TargetSchemaRegistry::default());
    assert!(
        tok_diags.iter().all(|d| d.severity != paperclip::DiagnosticSeverity::Error),
        "pure token file should have 0 errors: {tok_diags:?}"
    );
    let tok_iface = paperclip::infer_graph_interface(&tok_graph).unwrap();
    assert_eq!(tok_iface.doc_variants.len(), 2);
    assert_eq!(tok_iface.doc_variants[0].name, "light");
    assert_eq!(tok_iface.doc_variants[0].override_count, 4);

    // 2. Pure token file MUST reject triggered global variant
    let bad_tokens_pc = r#"
target any
public variant mobile trigger { "@media (max-width: 640px)" }
public token { space05: 16px }
"#;
    let bad_mem = MemoryFileLoader::default().with_file("bad.pc", bad_tokens_pc);
    let bad_graph = PcGraph::load("bad.pc", &bad_mem).unwrap();
    let bad_diags = paperclip::validate_graph(&bad_graph, &paperclip::TargetSchemaRegistry::default());
    assert!(
        bad_diags.iter().any(|d| d.code == "pc.token_file_forbids_engine_decl"),
        "expected pc.token_file_forbids_engine_decl for triggered variant in target any: {bad_diags:?}"
    );

    // 3. Card lowers with canonical `--surface` / `--ink` / `--space05` (independent of `tok` alias!),
    //    emits `:root[data-pc-variant~="light"]`, combo `[data-pc-variant~="light"][data-pc-variant~="compact"]`,
    //    `@media (max-width: 640px)` token override, and component `style variant tok.light + hovered`!
    let card_graph = PcGraph::load("card.pc", &mem).unwrap();
    let card_diags = paperclip::validate_graph(&card_graph, &paperclip::TargetSchemaRegistry::default());
    assert!(
        card_diags.iter().all(|d| d.severity != paperclip::DiagnosticSeverity::Error),
        "card should have 0 errors: {card_diags:?}"
    );
    let out = lower_html_css(&card_graph).unwrap();
    let css = &out.css;

    // Canonical base tokens & consumer var() refs (NOT `--tok-surface`!)
    assert!(css.contains("--surface: #121216;"), "{css}");
    assert!(css.contains("background: var(--surface, #121216);"), "{css}");
    assert!(!css.contains("--tok-surface"), "must not use consumer alias: {css}");

    // Token variant light override selector (Shadow DOM `:host(...)`, `:root...`, subtree)
    assert!(
        css.contains(":root[data-pc-variant~=\"light\"], :host([data-pc-variant~=\"light\"]), [data-pc-variant~=\"light\"]"),
        "missing light token variant selector:\n{css}"
    );
    assert!(css.contains("--surface: #ffffff;"), "{css}");

    // Multi-variant combo (`light + compact`)
    assert!(
        css.contains("[data-pc-variant~=\"light\"][data-pc-variant~=\"compact\"]"),
        "missing light+compact combo selector:\n{css}"
    );
    assert!(css.contains("--space05: 12px;"), "{css}");

    // Triggered media query token variant (`mobile`)
    assert!(
        css.contains("@media (max-width: 640px)") && css.contains("--space05: 8px;"),
        "missing @media mobile token variant:\n{css}"
    );

    // Component `style variant tok.light` & `tok.light + hovered`
    assert!(
        css.contains(":host([data-pc-variant~=\"light\"]) ._pc_ThemeCard_article_"),
        "missing component light variant rule:\n{css}"
    );
    assert!(
        css.contains(".v-hovered") && css.contains("border-color: #111114;"),
        "missing component light+hovered combo rule:\n{css}"
    );

    // 4. Serializer round-trip idempotency
    let reparsed = paperclip::parse_document(tokens_pc, "tokens.pc").unwrap();
    let serialized1 = paperclip::serialize_document(&reparsed);
    let reparsed2 = paperclip::parse_document(&serialized1, "tokens.pc").unwrap();
    let serialized2 = paperclip::serialize_document(&reparsed2);
    assert_eq!(serialized1, serialized2, "serializer must be idempotent");
}

#[test]
fn html_preview_keeps_whitespace_and_writes_void_elements_once() {
    let src = r#"
target html

public component Note {
  render p root {
    span { text "+44" }
    text " "
    span { text "-18" }
    br
    textarea { text "line one\n\nline two" }
  }
}
"#;
    let mut loader = MemoryFileLoader::default();
    loader.files.insert("note.pc".into(), src.into());
    let graph = PcGraph::load("note.pc", &loader).expect("load");
    let out = lower_html_css(&graph).expect("lower");
    let html = paperclip_html::emit_html_preview(&out, "Note");
    assert!(html.contains("</span> <span"), "space between inline spans kept:\n{html}");
    assert!(html.contains("<br class=") && !html.contains("</br>"), "br has no end tag:\n{html}");
    assert!(html.contains(">line one\n\nline two</textarea>"), "textarea value verbatim:\n{html}");
}

#[test]
fn pseudo_element_styles_and_trigger_pseudo_elements_target_child_elements() {
    let tokens_pc = r#"
public token muted = #7a8094
public token accent = #52ffd8
public variant light
"#;
    let search_pc = r#"
target html
import "./tokens.pc" as t

public component SearchBar {
  variant ph trigger { "::placeholder" }

  render div root {
    input field(placeholder: "Ask Sage…") {
      style {
        color: #ffffff
      }
      style "::placeholder" {
        color: t.muted
        opacity: 1
      }
      style variant t.light "::placeholder" {
        color: #555555
      }
      style ":focus-visible" {
        outlineColor: t.accent
      }
      style variant ph {
        fontStyle: italic
      }
    }
  }
}
"#;
    let mem = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens_pc)
        .with_file("search.pc", search_pc);
    let graph = PcGraph::load("search.pc", &mem).expect("load");

    // Must validate cleanly with zero errors
    let mut reg = paperclip::TargetSchemaRegistry::default();
    reg.register(paperclip_html::html_target_schema());
    let diags = paperclip::validate_graph(&graph, &reg);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d.severity == paperclip::DiagnosticSeverity::Error)
        .collect();
    assert!(errors.is_empty(), "expected zero validation errors: {errors:?}");

    let out = lower_html_css(&graph).expect("lower");
    assert!(
        out.css.contains("::placeholder {\n  color: var(--muted, #7a8094);"),
        "child input ::placeholder rule missing:\n{}",
        out.css
    );
    assert!(
        out.css.contains(":focus-visible {\n  outline-color: var(--accent, #52ffd8);"),
        "child input :focus-visible rule missing:\n{}",
        out.css
    );
    assert!(
        out.css.contains("[data-pc-variant~=\"light\"] ._pc_SearchBar_")
            && out.css.contains("::placeholder {\n  color: #555555;"),
        "variant + ::placeholder combo missing:\n{}",
        out.css
    );
    // Pure pseudo-element trigger must attach to the child input, NEVER `.pc-root::placeholder .pc-child`, and emit no `.v-ph`
    assert!(
        !out.css.contains(".v-ph"),
        "pure pseudo-element trigger should not emit manual .v-ph:\n{}",
        out.css
    );
    assert!(
        out.css.contains("::placeholder {\n  font-style: italic;"),
        "trigger ::placeholder should attach to child element:\n{}",
        out.css
    );

    // Format round-trip idempotency
    let formatted1 = paperclip::format_source(search_pc, "search.pc").expect("fmt1");
    let formatted2 = paperclip::format_source(&formatted1, "search.pc").expect("fmt2");
    assert_eq!(formatted1, formatted2);
    assert!(formatted1.contains("style \"::placeholder\""), "{formatted1}");
}

#[test]
fn pseudo_validation_forbids_cascade_and_guides_single_colon_placeholder() {
    let bad_pc = r#"
target html
public component Bad {
  render div root {
    input a {
      style ":placeholder" { color: #888 }
      style ".foo > span" { color: #999 }
    }
  }
}
"#;
    let mem = MemoryFileLoader::default().with_file("bad.pc", bad_pc);
    let graph = PcGraph::load("bad.pc", &mem).expect("load");
    let mut reg = paperclip::TargetSchemaRegistry::default();
    reg.register(paperclip_html::html_target_schema());
    let diags = paperclip::validate_graph(&graph, &reg);
    assert!(
        diags.iter().any(|d| d.code == "pc.invalid_style_pseudo" && d.message.contains("::placeholder")),
        "expected double-colon hint for :placeholder: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| d.code == "pc.invalid_style_pseudo" && d.message.contains("cascade")),
        "expected cascade rejection for `.foo > span`: {diags:?}"
    );
}

#[test]
fn fonts_and_assets_compile_from_pc_tokens_and_project_config() {
    let tokens_pc = r#"
public font Manrope {
  src: asset("./fonts/Manrope.woff2")
  weight: "200 800"
  display: "swap"
}

public font "JetBrains Mono" {
  url: "https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@400;500&display=swap"
}

public token fontSans = "Manrope", sans-serif
"#;
    let screen_pc = r#"
target html
import "./tokens.pc" as t

public component Screen {
  render div root {
    style {
      fontFamily: t.fontSans
      backgroundImage: asset("./img/bg.png")
    }
    img logo(src: "./img/logo.svg", alt: "Logo")
  }
}
"#;
    let mem = MemoryFileLoader::default()
        .with_file("pc/tokens.pc", tokens_pc)
        .with_file("pc/screen.pc", screen_pc);
    let graph = PcGraph::load("pc/screen.pc", &mem).expect("load");

    let mut asset_files = std::collections::BTreeMap::new();
    asset_files.insert("pc/fonts/Manrope.woff2".to_string(), b"wOF2fakefont".to_vec());
    asset_files.insert("pc/img/bg.png".to_string(), b"\x89PNGbg".to_vec());
    asset_files.insert("pc/img/logo.svg".to_string(), b"<svg/>".to_vec());
    let resolver = paperclip::MemoryAssetResolver::inline_all(asset_files);

    let extra_fonts = vec![paperclip::FontConfig {
        stylesheet: Some("https://fonts.googleapis.com/css2?family=Inter:wght@400..700&display=swap".to_string()),
        ..Default::default()
    }];
    let opts = paperclip_html::HtmlLowerOptions {
        asset_resolver: &resolver,
        extra_fonts: &extra_fonts,
        global_styles: &["* { box-sizing: border-box; }".to_string()],
        ..paperclip_html::HtmlLowerOptions::default()
    };

    let out = paperclip_html::lower_html_css_with_options(&graph, &opts).expect("lower");
    assert_eq!(out.fonts.len(), 3, "expected Inter + Manrope + JetBrains Mono: {:?}", out.fonts);
    // Screen .pc.css itself should NOT duplicate tokens.pc's @font-face (tokens.pc.css owns it)
    assert!(!out.css.contains("@font-face"), "screen css should not duplicate imported fonts:\n{}", out.css);
    // Background image asset() resolved to data:image/png;base64,...
    assert!(
        out.css.contains("data:image/png;base64,"),
        "asset() background-image should inline:\n{}",
        out.css
    );

    // Standalone HTML preview includes ALL fonts (<link> + @font-face), global_styles, and inlined <img>
    let html = paperclip_html::emit_html_preview(&out, "Screen");
    assert!(html.contains("rel=\"preconnect\" href=\"https://fonts.googleapis.com\""), "{html}");
    assert!(html.contains("family=Inter:wght@400..700"), "{html}");
    assert!(html.contains("family=JetBrains+Mono:wght@400;500"), "{html}");
    assert!(html.contains("font-family: \"Manrope\";"), "{html}");
    assert!(html.contains("data:font/woff2;base64,"), "{html}");
    assert!(html.contains("data:image/svg+xml;base64,"), "{html}");
    assert!(html.contains("* { box-sizing: border-box; }"), "{html}");

    // Entry tokens.pc DOES emit its own @font-face / @import into tokens.pc.css once
    let tok_graph = PcGraph::load("pc/tokens.pc", &mem).expect("load tokens");
    let tok_out = paperclip_html::lower_html_css_with_options(&tok_graph, &opts).expect("lower tokens");
    assert!(tok_out.css.contains("@font-face"), "tokens.pc.css should own its @font-face:\n{}", tok_out.css);
    assert!(tok_out.css.contains("@import url(\"https://fonts.googleapis.com/css2?family=JetBrains+Mono"), "{:?}", tok_out.css);

    // Format round-trip idempotency for font declarations
    let f1 = paperclip::format_source(tokens_pc, "tokens.pc").expect("fmt1");
    let f2 = paperclip::format_source(&f1, "tokens.pc").expect("fmt2");
    assert_eq!(f1, f2);
    assert!(f1.contains("public font \"JetBrains Mono\""), "{f1}");
}

#[test]
fn mount_virt_ids_disambiguate_duplicates_and_preserve_host_prop_and_token_bindings() {
    let theme_pc = r##"
public token ink = #f3f2ed
public token surface = #0c0e14
public variant light
token variant light {
  ink: #14161c
  surface: #f7f5f0
}
"##;
    let density_pc = r##"
public token gap = 16px
public variant light
token variant light {
  gap: 8px
}
"##;
    let art_pc = r##"
target acme/canvas
import "./theme.pc" as theme
public component ArtSurface {
  prop flow = 0.25
  prop ink = theme.ink { role: ink }
  variant calm
  render Layer root {}
}
"##;
    let page_pc = r##"
target html
import "./theme.pc" as theme
import "./density.pc" as density
import "./art.pc" as art

public component DualStage {
  prop flow = 0.42
  variant focused
  render section root {
    style {
      background: theme.surface
      gap: density.gap
    }
    style variant theme.light {
      color: theme.ink
    }
    style variant density.light {
      padding: 4px
    }
    art.ArtSurface left(flow: flow, ink: theme.ink, calm: true)
    art.ArtSurface right(flow: 0.9, ink: theme.ink, calm: false)
  }
}
"##;
    let loader = MemoryFileLoader::default()
        .with_file("theme.pc", theme_pc)
        .with_file("density.pc", density_pc)
        .with_file("art.pc", art_pc)
        .with_file("page.pc", page_pc);

    let graph = PcGraph::load("page.pc", &loader).expect("load graph");
    let out = lower_html_css(&graph).expect("lower html");

    // 1. Two mounts of the same component receive distinct instance virt_ids
    let paperclip_html::HtmlNode::Element { children, .. } = &out.components[0].root else {
        panic!("expected root element");
    };
    let (left_virt, right_virt) = match (&children[0], &children[1]) {
        (
            paperclip_html::HtmlNode::MountedTarget {
                virt_id: lv,
                bindings: lb,
                pins: lp,
                ..
            },
            paperclip_html::HtmlNode::MountedTarget {
                virt_id: rv,
                bindings: rb,
                pins: rp,
                ..
            },
        ) => {
            assert!(!lv.is_empty() && !rv.is_empty());
            assert_ne!(lv, rv, "duplicate mounts must have distinct virt_ids");
            // HostProp is never stringified into literal "flow"
            assert_eq!(
                lb.get("flow"),
                Some(&paperclip::engine::BindingSource::HostProp {
                    prop: "flow".to_string(),
                    fallback: serde_json::json!(0.42),
                })
            );
            // Token binding carries canonical token id (zero CSS var syntax)
            assert_eq!(
                lb.get("ink"),
                Some(&paperclip::engine::BindingSource::Token {
                    id: "ink".to_string(),
                    fallback: serde_json::json!("#f3f2ed"),
                })
            );
            assert_eq!(
                rb.get("flow"),
                Some(&paperclip::engine::BindingSource::Literal {
                    value: serde_json::json!(0.9),
                })
            );
            assert_eq!(lp.get("calm"), Some(&paperclip::engine::VariantPin::On { active: true }));
            assert_eq!(rp.get("calm"), Some(&paperclip::engine::VariantPin::On { active: false }));
            (lv.clone(), rv.clone())
        }
        other => panic!("expected two MountedTarget children, got {other:?}"),
    };

    // 2. RenderedNode IDs use distinct instance virt_ids
    let tree = build_html_rendered_tree(&out);
    assert_eq!(tree[0].children[0].id, left_virt);
    assert_eq!(tree[0].children[1].id, right_virt);

    // 3. Colliding document variants (`theme.light` vs `density.light`) emit distinct selectors!
    assert!(
        out.css.contains("[data-pc-variant~=\"theme_light\"]"),
        "expected collision-free theme_light selector:\n{}",
        out.css
    );
    assert!(
        out.css.contains("[data-pc-variant~=\"density_light\"]"),
        "expected collision-free density_light selector:\n{}",
        out.css
    );

    // 4. Passing a parent local variant identifier to a child boolean variant emits a hard diagnostic
    let bad_page = page_pc.replace("calm: true", "calm: focused");
    let bad_loader = MemoryFileLoader::default()
        .with_file("theme.pc", theme_pc)
        .with_file("density.pc", density_pc)
        .with_file("art.pc", art_pc)
        .with_file("page.pc", &bad_page);
    let bad_graph = PcGraph::load("page.pc", &bad_loader).expect("load bad graph");
    let mut reg = paperclip::TargetSchemaRegistry::default();
    reg.register(paperclip_html::html_target_schema());
    reg.register(paperclip::TargetSchema {
        id: "acme/canvas".to_string(),
        label: "Acme".to_string(),
        description: String::new(),
        allow_unknown_elements: true,
        supports_child_mounts: false,
        elements: Vec::new(),
        triggers: Vec::new(),
        reserved_props: Vec::new(),
        ..Default::default()
    });
    let diags = paperclip::validate_graph(&bad_graph, &reg);
    assert!(
        diags.iter().any(|d| d.code == "pc.invalid_variant_value" && d.severity == paperclip::DiagnosticSeverity::Error),
        "expected pc.invalid_variant_value error for `calm: focused`, got: {diags:?}"
    );
}

#[test]
fn svg_text_element_and_css_slash_and_leading_dot_decimals_round_trip() {
    let tokens_pc = r#"
public token sans = "Manrope", sans-serif
public token label = "Token Label"
"#;
    let chart_pc = r#"
target html
import "./tokens.pc" as t

public component ChartCard {
  render div root {
    style {
      font: 600 12.5px/1.4 t.sans
      aspect-ratio: 860 / 230
      grid-area: 1 / 3
      grid-column: 1 / -1
      letter-spacing: .06em
      opacity: .85
      margin-top: -.5rem
      background-color: rgba(0, 0, 0, .25)
      color: rgb(255 255 255 / .9)
    }
    p {
      text "Plain text"
      text var(t.label)
    }
    svg(viewBox: "0 0 100 40") {
      text(x: "4", y: "14") {
        text "Direct SVG"
      }
      `text` axisLabel(x: "4", y: "28") {
        style {
          font: 500 10px/1.2 Manrope
        }
        text "Escaped SVG"
      }
      `text` {
        text "Bare SVG"
      }
    }
  }
}
"#;
    let mem = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens_pc)
        .with_file("chart.pc", chart_pc);
    let graph = PcGraph::load("chart.pc", &mem).expect("load chart graph");

    // Must validate cleanly with zero errors
    let mut reg = paperclip::TargetSchemaRegistry::default();
    reg.register(paperclip_html::html_target_schema());
    let diags = paperclip::validate_graph(&graph, &reg);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d.severity == paperclip::DiagnosticSeverity::Error)
        .collect();
    assert!(errors.is_empty(), "expected zero validation errors: {errors:?}");

    let out = lower_html_css(&graph).expect("lower html");
    assert!(out.css.contains("aspect-ratio: 860 / 230;"), "{}", out.css);
    assert!(out.css.contains("grid-area: 1 / 3;"), "{}", out.css);
    assert!(out.css.contains("grid-column: 1 / -1;"), "{}", out.css);
    assert!(out.css.contains("letter-spacing: 0.06em;"), "{}", out.css);
    assert!(out.css.contains("opacity: 0.85;"), "{}", out.css);
    assert!(out.css.contains("margin-top: -0.5rem;"), "{}", out.css);
    assert!(
        out.css.contains("background-color: rgba(0, 0, 0, 0.25);"),
        "{}",
        out.css
    );
    assert!(
        out.css.contains("color: rgb(255 255 255 / 0.9);"),
        "{}",
        out.css
    );
    assert!(
        out.css.contains("font: 600 12.5px / 1.4 var(--sans,"),
        "{}",
        out.css
    );
    assert!(
        out.css.contains("font: 500 10px / 1.2 Manrope;"),
        "{}",
        out.css
    );

    let html = paperclip_html::emit_html_preview(&out, "ChartCard");
    assert!(
        html.contains("<text class=\"_pc_ChartCard_text_") && html.contains("x=\"4\" y=\"14\">Direct SVG</text>"),
        "{html}"
    );
    assert!(html.contains("x=\"4\" y=\"28\">Escaped SVG</text>"), "{html}");
    assert!(html.contains(">Bare SVG</text>"), "{html}");
    assert!(html.contains("Plain textToken Label"), "{html}");

    // Format round-trip idempotency
    let f1 = paperclip::format_source(chart_pc, "chart.pc").expect("fmt1");
    let f2 = paperclip::format_source(&f1, "chart.pc").expect("fmt2");
    assert_eq!(f1, f2, "formatter round-trip must be idempotent");
    assert!(f1.contains("`text`(x: \"4\", y: \"14\")"), "{f1}");
    assert!(f1.contains("`text` axisLabel(x: \"4\", y: \"28\")"), "{f1}");
}

#[test]
fn text_node_typography_mixin_and_line_clamp_expansion() {
    let pc = r#"target html

public style HeadingH2 {
    font-family: "Inter"
    font-size: 24px
    font-weight: 700
    line-height: 1.25
    letter-spacing: -0.4px
}

public style Surface {
    background: #111827
    border-radius: 8px
}

public component ArticleCard {
    render div {
        text title "A long headline that truncates cleanly" {
            style extends HeadingH2 {
                color: #f8fafc
                line-clamp: 2
            }
        }
    }
}
"#;
    let mem = MemoryFileLoader::default().with_file("article.pc", pc);
    let graph = PcGraph::load("article.pc", &mem).expect("load article");

    // Inference exposes typography vs non-typography style mixins
    let iface = paperclip::infer::infer_graph_interface(&graph).expect("infer graph");
    let heading = iface
        .style_mixins
        .iter()
        .find(|m| m.qualified_name == "HeadingH2")
        .expect("HeadingH2 style mixin inferred");
    assert!(heading.is_typography);
    assert!(
        heading.summary.as_deref().unwrap_or("").contains("24px"),
        "expected summary with size: {:?}",
        heading.summary
    );
    let surface = iface
        .style_mixins
        .iter()
        .find(|m| m.qualified_name == "Surface")
        .expect("Surface style mixin inferred");
    assert!(!surface.is_typography);

    // HTML/CSS lowering expands line-clamp on styled text node into -webkit-box truncation
    let out = lower_html_css(&graph).expect("lower html");
    assert!(out.css.contains("display: -webkit-box;"), "{}", out.css);
    assert!(
        out.css.contains("-webkit-box-orient: vertical;"),
        "{}",
        out.css
    );
    assert!(out.css.contains("-webkit-line-clamp: 2;"), "{}", out.css);
    assert!(out.css.contains("overflow: hidden;"), "{}", out.css);
    assert!(out.css.contains("font-size: 24px;"), "{}", out.css);
}

#[test]
fn wave2_readable_token_prefix_single_root_and_collision_error() {
    let loader = MemoryFileLoader::default()
        .with_file(
            "tokens.pc",
            r#"
target any
public variant light
public token accent = #818cf8
token variant light {
  accent: #4f46e5
}
"#,
        )
        .with_file(
            "card.pc",
            r#"
target html
import "./tokens.pc" as theme
public component Card {
  render div root {
    style { color: theme.accent }
  }
}
"#,
        );
    let tok_graph = PcGraph::load("tokens.pc", &loader).expect("load tokens");
    let card_graph = PcGraph::load("card.pc", &loader).expect("load card");

    let build_opts = paperclip_html::HtmlLowerOptions {
        token_prefix: Some("dw"),
        emit_imported_tokens: false,
        ..paperclip_html::HtmlLowerOptions::default()
    };

    // 1. Token file emits `:root` + variant rules with `--dw-` prefix and exports `var(--dw-accent)`
    let tok_out =
        paperclip_html::lower_html_css_with_options(&tok_graph, &build_opts).expect("lower tokens");
    assert!(tok_out.css.contains("--dw-accent: #818cf8;"), "{}", tok_out.css);
    assert!(tok_out.css.contains("--dw-accent: #4f46e5;"), "{}", tok_out.css);
    let tok_tsx = emit_react_tsx(&tok_out, "./tokens.pc.css");
    assert!(
        tok_tsx.contains("export const accent = \"var(--dw-accent)\";"),
        "{tok_tsx}"
    );

    // 2. Consumer file omits duplicate `:root`, references `var(--dw-accent, #818cf8)`,
    //    and emits `import "./tokens.pc.css";` in TSX!
    let card_out =
        paperclip_html::lower_html_css_with_options(&card_graph, &build_opts).expect("lower card");
    assert!(
        !card_out.css.contains(":root {"),
        "consumer should not duplicate :root:\n{}",
        card_out.css
    );
    assert!(
        card_out.css.contains("color: var(--dw-accent, #818cf8);"),
        "{}",
        card_out.css
    );
    let card_tsx = emit_react_tsx(&card_out, "./card.pc.css");
    assert!(
        card_tsx.contains("import \"./tokens.pc.css\";"),
        "expected token CSS import:\n{card_tsx}"
    );

    // 3. Cross-file CSS token collision (`dir1/tokens.pc` vs `dir2/tokens.pc`) is a hard build error
    let collision_loader = MemoryFileLoader::default()
        .with_file("dir1/tokens.pc", "public token accent = #111111\n")
        .with_file("dir2/tokens.pc", "public token accent = #222222\n")
        .with_file(
            "c.pc",
            "target html\nimport \"./dir1/tokens.pc\" as a\nimport \"./dir2/tokens.pc\" as b\npublic component X { render div { style { color: a.accent } } }\n",
        );
    let col_graph = PcGraph::load("c.pc", &collision_loader).expect("load col");
    let err = paperclip_html::lower_html_css_with_options(&col_graph, &build_opts)
        .expect_err("expected cross-file CSS token collision error");
    assert!(
        err.contains("CSS token variable collision `--dw-tokens-accent`"),
        "unexpected error: {err}"
    );
}

#[test]
fn t42_html_preview_tsx_and_live_css_neutralize_xss_and_exfiltration() {
    let pc = r#"target html

public component Hardened {
    render div {
        style {
            content: "</STYLE><script>alert(1)</script>"
            background-image: url("https://evil.example/leak.png")
        }
        script {
            text "alert('xss')"
        }
        a(href: "javascript:alert(1)", onclick: "alert(2)") {
            text "Literal {braces} & <tag>"
        }
        iframe(src: "https://evil.example", srcdoc: "<script>alert(3)</script>") {}
    }
}
"#;
    let loader = MemoryFileLoader::default().with_file("hardened.pc", pc);
    let graph = PcGraph::load("hardened.pc", &loader).expect("load hardened");
    let out = lower_html_css(&graph).expect("lower html");

    // 1. HTML preview must block <script>/<iframe>, strip onclick/srcdoc/javascript: href,
    //    and break any case-insensitive </style> inside <style>
    let html = paperclip_html::emit_html_preview(&out, "Hardened");
    let body = html.split("<body>").nth(1).expect("<body> present");
    assert!(!body.contains("<script"), "must not emit <script> in body:\n{body}");
    assert!(!body.contains("<iframe"), "must not emit <iframe> in body:\n{body}");
    assert!(!body.contains("onclick="), "must strip onclick attribute:\n{body}");
    assert!(!body.contains("srcdoc="), "must strip srcdoc attribute:\n{body}");
    assert!(!body.contains("javascript:"), "must strip javascript: URL:\n{body}");
    assert!(
        !html.to_ascii_lowercase().contains("</style><script>"),
        "must escape </style inside <style>:\n{html}"
    );
    assert!(
        html.contains(r#"<\/style>"#),
        "expected escaped </style> token in <style>:\n{html}"
    );

    // 2. React TSX codegen must escape `{` and `}` in static JSX text so arbitrary JS cannot execute
    let tsx = emit_react_tsx(&out, "./hardened.pc.css");
    assert!(
        tsx.contains("Literal &#123;braces&#125; &amp; &lt;tag&gt;"),
        "expected escaped JSX braces:\n{tsx}"
    );

    // 3. Live CSS sanitizer must neutralize backslash escapes, CSS comments inside url(),
    //    and mixed-case / whitespace image-set() while preserving safe data:image/png URIs
    let sanitized = paperclip_html::sanitize_live_css(
        r#"
        .a { background: \75 rl("https://evil.example/a.png"); }
        .b { background: image-set("https://evil.example/b.png" 1x); }
        .c { background: -webkit-image-set(Url( "https://evil.example/c.png" ) 1x); }
        .d { background: url(/*comment*/"https://evil.example/d.png"); }
        .e { background: image-set("data:image/png;base64,AAAA" 1x); }
        .f { background: url("data:image/png;base64,BBBB"); }
        "#,
    );
    assert!(!sanitized.contains("evil.example"), "must neutralize external URLs:\n{sanitized}");
    assert!(
        sanitized.contains("data:image/png;base64,AAAA"),
        "must preserve safe data:image/png inside image-set:\n{sanitized}"
    );
    assert!(
        sanitized.contains("data:image/png;base64,BBBB"),
        "must preserve safe data:image/png URLs:\n{sanitized}"
    );
}

#[test]
fn forwarded_prop_defaults_optional_attrs_and_boolean_variants() {
    let child_pc = r#"
target html

public component ImportedLabel {
  prop value = "Child default"
  prop count: number = 42
  prop enabled: boolean = true
  variant active

  render span root {
    style { display: inline-flex; gap: 4px }
    style variant active { fontWeight: 700 }
    span v { text value }
    span c { text count }
    span e { text enabled }
  }
}
"#;
    let parent_pc = r#"
target html

import "./child.pc" as child

public component LocalLabel {
  prop value = "Local default"
  render span root { text value }
}

public component MidForward {
  prop midText = "Mid default"
  render div root {
    child.ImportedLabel(value: midText)
  }
}

public component PropForwardMatrix {
  prop chatName = "Folder moves"
  prop numVal: number = 7
  prop boolVal: boolean = false
  prop emptyVal = ""
  prop optWithoutDefault?: string
  prop ariaHint?: string
  variant isSelected

  render div root(aria-label: ariaHint) {
    span direct { text chatName }
    LocalLabel(value: chatName)
    child.ImportedLabel(value: chatName, count: numVal, enabled: boolVal, active: boolVal)
    child.ImportedLabel(value: emptyVal, active: isSelected)
    child.ImportedLabel(value: optWithoutDefault)
    MidForward(midText: chatName)
    input staticField(type: "text", value: "hello") {}
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("child.pc", child_pc)
        .with_file("parent.pc", parent_pc);
    let graph = PcGraph::load("parent.pc", &loader).expect("load parent.pc");
    let out = lower_html_css(&graph).expect("lower html");

    // 1. Designer HTML preview must never leak unresolved optional prop names
    let html = paperclip_html::emit_html_preview(&out, "PropForwardMatrix");
    assert!(
        !html.contains("aria-label=\"ariaHint\""),
        "optional attr without default leaked identifier into Designer HTML:\n{html}"
    );
    assert!(
        !html.contains(">optWithoutDefault<"),
        "optional prop without default leaked identifier into Designer HTML:\n{html}"
    );
    assert!(
        html.contains(">Child default<"),
        "child default should survive when parent optional prop has no default:\n{html}"
    );

    // 2. React TSX must resolve parent prop defaults, preserve types, omit `??` for defaultless optional props,
    //    forward boolean props/variants dynamically, and emit defaultValue for static input values
    let tsx = emit_react_tsx(&out, "./parent.pc.css");
    assert!(tsx.contains("aria-label={props.ariaHint}"), "expected optional attr passthrough:\n{tsx}");
    assert!(tsx.contains("value={props.chatName ?? \"Folder moves\"}"), "expected parent default:\n{tsx}");
    assert!(tsx.contains("count={props.numVal ?? 7}"), "expected typed number default:\n{tsx}");
    assert!(tsx.contains("enabled={props.boolVal ?? false}"), "expected typed boolean default:\n{tsx}");
    assert!(tsx.contains("active={props.boolVal ?? false}"), "expected forwarded boolean prop to variant:\n{tsx}");
    assert!(tsx.contains("active={props.isSelected}"), "expected forwarded parent boolean variant:\n{tsx}");
    assert!(tsx.contains("value={props.emptyVal ?? \"\"}"), "expected empty string default:\n{tsx}");
    assert!(tsx.contains("value={props.optWithoutDefault}"), "expected defaultless optional prop without ??:\n{tsx}");
    assert!(tsx.contains("midText={props.chatName ?? \"Folder moves\"}"), "expected nested forwarding default:\n{tsx}");
    assert!(tsx.contains("value={props.midText ?? \"Mid default\"}"), "expected MidForward default:\n{tsx}");
    assert!(tsx.contains("defaultValue=\"hello\""), "expected defaultValue for static input value:\n{tsx}");

    for leaked in [
        "?? \"chatName\"",
        "?? \"numVal\"",
        "?? \"boolVal\"",
        "?? \"emptyVal\"",
        "?? \"optWithoutDefault\"",
        "?? \"ariaHint\"",
        "?? \"midText\"",
    ] {
        assert!(!tsx.contains(leaked), "must never leak identifier fallback `{leaked}`:\n{tsx}");
    }
}

#[test]
fn stripped_slot_bodies_do_not_leak_phantom_named_node_props_or_unused_imports() {
    let preview_only_pc = r#"
target html
public component PreviewBtn {
  render button root(type: "button") { text "Preview" }
}
"#;
    let card_pc = r#"
target html
import "./preview_only.pc" as previewOnly

public component SurfaceCard {
  render div root {
    div header {
      slot actions {
        previewOnly.PreviewBtn reloadBtn {}
        slot nestedPreviewSlot
      }
    }
    div body {
      slot children
    }
  }
}

public component EmptySlotCaller {
  render SurfaceCard {
    insert actions {}
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("preview_only.pc", preview_only_pc)
        .with_file("card.pc", card_pc);
    let graph = PcGraph::load("card.pc", &loader).expect("load card.pc");
    let out = lower_html_css(&graph).expect("lower html");

    // Default codegen (slot_fallbacks_at_runtime = false): must NOT leak reloadBtn, nestedPreviewSlot, or unused import
    let tsx = emit_react_tsx(&out, "./card.pc.css");
    assert!(tsx.contains("actions?: React.ReactNode;"), "actions slot prop missing:\n{tsx}");
    assert!(!tsx.contains("reloadBtn?:"), "phantom named-node prop inside stripped slot leaked:\n{tsx}");
    assert!(!tsx.contains("nestedPreviewSlot?:"), "phantom nested slot prop inside stripped slot leaked:\n{tsx}");
    assert!(!tsx.contains("import * as previewOnly"), "unused preview-only slot import leaked:\n{tsx}");
    assert!(tsx.contains("actions={null}"), "explicit empty insert should emit null:\n{tsx}");

    // Opt-in runtime slot fallbacks: reloadBtn, nestedPreviewSlot, and previewOnly import ARE present
    let tsx_fallback = emit_react_tsx_with_options(
        &out,
        "./card.pc.css",
        &ReactCodegenOptions {
            slot_fallbacks_at_runtime: true,
            ..ReactCodegenOptions::default()
        },
    );
    assert!(tsx_fallback.contains("reloadBtn?:"), "expected reloadBtn prop when fallbacks enabled:\n{tsx_fallback}");
    assert!(tsx_fallback.contains("nestedPreviewSlot?:"), "expected nested slot prop when fallbacks enabled:\n{tsx_fallback}");
    assert!(tsx_fallback.contains("import * as previewOnly"), "expected import when fallbacks enabled:\n{tsx_fallback}");
}
