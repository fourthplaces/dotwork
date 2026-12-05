use paperclip::{validate_graph, MemoryFileLoader, PcGraph};
use paperclip_engine::EngineRegistry;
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
    assert!(tsx.contains("dismissBtn?: { as?: React.ElementType; className?: string } & React.ButtonHTMLAttributes<HTMLButtonElement>;"));
    assert!(tsx.contains("docsLink?: { as?: React.ElementType; className?: string } & React.AnchorHTMLAttributes<HTMLAnchorElement>;"));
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
        },
    );
    assert!(tsx_fallback.contains("{props.icon ?? ("));
    assert!(tsx_fallback.contains("Design-time placeholder"));

    // Standalone .d.ts declarations
    let dts = emit_react_dts(&out);
    assert!(dts.contains("export type BaseStatusToastProps = {"));
    assert!(dts.contains("export declare const StatusToast:"));
}
