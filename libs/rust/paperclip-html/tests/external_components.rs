use paperclip::{validate_graph, DiagnosticSeverity, MemoryFileLoader, PcGraph, TargetSchemaRegistry};
use paperclip_html::{
    apply_html_lens_to_pc, emit_react_dts_with_import_ext, emit_react_tsx_with_options,
    html_target_schema, lower_html_css, project_pc_to_html_lens, ImportOptions,
    ReactCodegenOptions,
};

const PRISM_DECLS: &str = r#"
target html

public component Card {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Card", styleMode: "wrapper")
  prop elevation?: "block" | "flat" | "paper" = "block"
  prop padding?: "none" | "sm" | "md" | "lg" = "md"
  prop children?: slot
}

public component Button {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Button", styleMode: "wrapper")
  prop label: string
  prop variant?: "primary" | "secondary" | "ghost" = "secondary"
  prop icon?: asset
}

public component Select {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Select", styleMode: "wrapper")
  prop label: string
  prop children?: slot
}

public component SelectItem {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "SelectItem", styleMode: "wrapper", provenanceMode: "attr")
  prop id: string
  prop children?: slot
}

public component DialogTrigger {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "DialogTrigger", provenanceMode: "none")
  prop children?: slot
}

public component Dialog {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Dialog", styleMode: "wrapper")
  prop title?: string
  prop isOpen?: bool = false
  prop children?: slot
  prop footer?: slot
}

public component ChartCard {
  script(src: "@fourthplaces/prism-ui/charts", target: "react", name: "ChartCard", styleMode: "wrapper")
  prop label?: string
  prop children?: slot
}

public component UnusedHugeOrganism {
  script(src: "@fourthplaces/prism-ui/heavy", target: "react", name: "UnusedHugeOrganism")
  prop title?: string
}
"#;

const TOKENS_PC: &str = r#"
public token s4 = 16px
public token iconAdd = icon(react: "@fourthplaces/prism-ui#AddIcon", sf: "plus", material: "add")
"#;

const SCREEN_PC: &str = r#"
target html
import "./tokens.pc" as t
import "./prism.pc" as prism

public component SignalsScreen {
  prop screenTitle: string = "Daily Signals"

  render div root {
    style { display: flex; flexDirection: column; gap: t.s4 }

    prism.Card(elevation: "block", padding: "md") {
      h2 heading { text screenTitle }

      prism.Button exportBtn(label: "Export", variant: "primary", icon: t.iconAdd) {
        style { alignSelf: center }
      }

      prism.Select(label: "Status") {
        prism.SelectItem(id: "open") {
          span { text "Open" }
        }
      }

      prism.DialogTrigger {
        prism.Dialog(title: "Confirm") {
          insert children {
            p { text "Proceed?" }
          }
          insert footer {
            prism.Button(label: "Confirm", variant: "primary")
          }
        }
      }

      prism.ChartCard(label: "Claims / Day")
    }
  }
}
"#;

fn html_registry() -> TargetSchemaRegistry {
    let mut reg = TargetSchemaRegistry::new();
    reg.register(html_target_schema());
    reg
}

#[test]
fn external_script_components_validate_and_emit_direct_zero_barrel_react() {
    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", TOKENS_PC)
        .with_file("prism.pc", PRISM_DECLS)
        .with_file("screen.pc", SCREEN_PC);

    let graph = PcGraph::load("screen.pc", &loader).expect("load graph");
    let diags = validate_graph(&graph, &html_registry());
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error || d.code == "pc.empty_render")
        .collect();
    assert!(
        errors.is_empty(),
        "expected zero errors and zero empty_render warnings, got: {errors:#?}"
    );

    let lowered = lower_html_css(&graph).expect("lower html css");
    let prod_tsx = emit_react_tsx_with_options(
        &lowered,
        "./screen.pc.css",
        &ReactCodegenOptions::default(),
    );

    // 1. Direct caller-site ES imports (zero barrel file, zero unused heavy package)
    assert!(
        prod_tsx.contains("import { AddIcon, Button, Card, Dialog, DialogTrigger, Select, SelectItem } from \"@fourthplaces/prism-ui\";"),
        "expected deduplicated direct imports from @fourthplaces/prism-ui:\n{prod_tsx}"
    );
    assert!(
        prod_tsx.contains("import { ChartCard } from \"@fourthplaces/prism-ui/charts\";"),
        "expected direct chart import:\n{prod_tsx}"
    );
    assert!(
        !prod_tsx.contains("./prism.pc"),
        "must NEVER emit barrel import of declaration-only prism.pc:\n{prod_tsx}"
    );
    assert!(
        !prod_tsx.contains("@fourthplaces/prism-ui/heavy"),
        "unused external components must never be imported:\n{prod_tsx}"
    );

    // 2. Zero $$scopeClassName= pollution passed to external components
    assert!(
        !prod_tsx.contains("$$scopeClassName="),
        "external components must not receive $$scopeClassName=:\n{prod_tsx}"
    );

    // 3. Icon symbol resolution (`icon={AddIcon}`)
    assert!(
        prod_tsx.contains("icon={AddIcon}"),
        "expected icon token to compile to imported symbol `icon={{AddIcon}}`:\n{prod_tsx}"
    );

    // 4. styleMode: "wrapper" wraps ONLY call sites with outer `style { ... }`
    assert!(
        prod_tsx.contains("<div className=\"_pc_inst_"),
        "Button with outer `style {{ alignSelf: center }}` should be wrapped:\n{prod_tsx}"
    );
    // Card has NO outer style -> must NOT be wrapped in an extra style div
    assert!(
        !prod_tsx.contains("<div className=\"_pc_inst_el_1\">\n        <Card"),
        "Card without outer style should not get an extra wrapper div:\n{prod_tsx}"
    );

    // 5. Production mode emits ZERO dev provenance wrappers or data-pc-inst
    assert!(
        !prod_tsx.contains("data-pc-inst") && !prod_tsx.contains("display: \"contents\""),
        "production TSX must contain zero dev provenance overhead:\n{prod_tsx}"
    );

    // 6. Named slots & named-instance native prop forwarding
    assert!(
        prod_tsx.contains("footer={<><Button label=\"Confirm\" variant=\"primary\" />"),
        "expected named footer slot as JSX prop:\n{prod_tsx}"
    );
    assert!(
        prod_tsx.contains("exportBtn?: { as?: React.ElementType; className?: string } & Partial<React.ComponentProps<typeof Button>>;"),
        "expected native Partial<ComponentProps<typeof Button>> on named instance:\n{prod_tsx}"
    );

    // 7. `.d.ts` emits `import type { Button }` only for named instances
    let dts = emit_react_dts_with_import_ext(&lowered, Some(".tsx"));
    assert!(
        dts.contains("import type { Button } from \"@fourthplaces/prism-ui\";"),
        "expected type-only import for named external instance in .d.ts:\n{dts}"
    );
    assert!(
        !dts.contains("./prism.pc"),
        "declaration-only prism.pc must not be imported in .d.ts:\n{dts}"
    );

    // 8. Dev mode respects provenanceMode: "wrapper" | "attr" | "none" (React Aria collection-safe!)
    let dev_tsx = emit_react_tsx_with_options(
        &lowered,
        "./screen.pc.css",
        &ReactCodegenOptions {
            dev_provenance_file: Some("screen.pc".to_string()),
            ..ReactCodegenOptions::default()
        },
    );
    assert!(
        dev_tsx.contains("data-pc-external=\"Card\" style={{ display: \"contents\" }}>"),
        "default provenanceMode should wrap Card in display: contents span:\n{dev_tsx}"
    );
    assert!(
        dev_tsx.contains("<SelectItem data-pc-inst=\"screen.pc#"),
        "provenanceMode: \"attr\" must stamp data-pc-inst directly on SelectItem (zero wrapper span!):\n{dev_tsx}"
    );
    assert!(
        !dev_tsx.contains("data-pc-external=\"SelectItem\""),
        "React Aria collection item SelectItem must never be wrapped in a span:\n{dev_tsx}"
    );
    assert!(
        !dev_tsx.contains("data-pc-external=\"DialogTrigger\"")
            && !dev_tsx.contains("<DialogTrigger data-pc-inst="),
        "provenanceMode: \"none\" must emit zero wrapper and zero attr on DialogTrigger:\n{dev_tsx}"
    );
}

#[test]
fn override_into_external_component_and_unknown_slot_are_rejected() {
    let bad_screen = r#"
target html
import "./prism.pc" as prism

public component BadScreen {
  render div root {
    prism.Card(elevation: "block") {
      override inner { style { padding: 8px } }
      insert nonexistent { span { text "nope" } }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("prism.pc", PRISM_DECLS)
        .with_file("bad.pc", bad_screen);
    let graph = PcGraph::load("bad.pc", &loader).expect("load graph");
    let diags = validate_graph(&graph, &html_registry());
    assert!(
        diags.iter().any(|d| d.code == "pc.override_external_component"),
        "expected pc.override_external_component diagnostic, got: {diags:#?}"
    );
    assert!(
        diags.iter().any(|d| d.code == "pc.unknown_slot"),
        "expected pc.unknown_slot diagnostic, got: {diags:#?}"
    );
}

#[test]
fn external_component_satisfies_shared_implements_contract() {
    let props_pc = r#"
public type CardProps = {
  elevation?: "block" | "flat" | "paper",
  padding?: "none" | "sm" | "md" | "lg",
  children?: slot,
}
"#;
    let web_prism = r#"
target html
import "./props.pc" as api

public component Card implements api.CardProps {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Card", styleMode: "wrapper")
  prop elevation?: "block" | "flat" | "paper" = "block"
  prop padding?: "none" | "sm" | "md" | "lg" = "md"
  prop children?: slot
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("props.pc", props_pc)
        .with_file("web.pc", web_prism);
    let graph = PcGraph::load("web.pc", &loader).expect("load graph");
    let diags = validate_graph(&graph, &html_registry());
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "external component implementing shared CardProps should pass cleanly, got: {errors:#?}"
    );
}

#[test]
fn html_lens_round_trip_preserves_external_component_calls_intact() {
    let proj = project_pc_to_html_lens(SCREEN_PC, Some("SignalsScreen"))
        .expect("project screen containing external components to HTML lens");
    assert!(
        !proj.opaque_anchors.is_empty(),
        "expected external component calls to be projected as opaque <pc-node> anchors:\n{}",
        proj.html
    );
    assert!(
        proj.html.contains("<pc-node") && proj.html.contains("prism.Card"),
        "expected opaque <pc-node> anchor referencing prism.Card:\n{}",
        proj.html
    );

    // Edit surrounding pure-HTML root wrapper classes while leaving <pc-node> anchors untouched
    let edited_html = proj.html.replace("gap-4", "gap-6");
    let applied = apply_html_lens_to_pc(
        SCREEN_PC,
        &edited_html,
        Some("SignalsScreen"),
        &ImportOptions::default(),
    )
    .expect("apply HTML lens back to .pc");

    assert!(
        !applied.has_errors,
        "expected zero lens errors, got: {:#?}",
        applied.diagnostics
    );
    assert!(
        applied.diff.opaque_nodes_preserved > 0,
        "expected external <pc-node> anchors to be preserved: {:#?}",
        applied.diff
    );
    assert!(
        applied.pc_source.contains("prism.Card(elevation: \"block\", padding: \"md\")")
            && applied.pc_source.contains("prism.Button exportBtn(label: \"Export\", variant: \"primary\", icon: t.iconAdd)")
            && applied.pc_source.contains("prism.DialogTrigger"),
        "expected all external component calls and slots to survive HTML lens round-trip verbatim:\n{}",
        applied.pc_source
    );
}

#[test]
fn dotwork_toml_parses_surface_web_stage_url() {
    let mut cfg = paperclip::DotworkProjectConfig::load(std::path::Path::new("."));
    cfg.apply_toml(
        r#"
[surface.web]
stage_url = "http://localhost:5173/__dotwork/stage"
sandbox = "allow-scripts allow-same-origin"
"#,
    );
    assert_eq!(
        cfg.surface.web.stage_url.as_deref(),
        Some("http://localhost:5173/__dotwork/stage")
    );
    assert_eq!(
        cfg.surface.web.sandbox.as_deref(),
        Some("allow-scripts allow-same-origin")
    );
    let json = cfg.to_json();
    assert_eq!(
        json["surface"]["web"]["stageUrl"].as_str(),
        Some("http://localhost:5173/__dotwork/stage")
    );
}

#[test]
fn dev_mode_emits_traps_focus_reveal_live_overrides_and_render_prop_slots_with_zero_prod_bytes() {
    let decls = r#"
target html

/** @trapsFocus */
public component Button {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Button", styleMode: "wrapper")
  prop label: string
}

public component Dialog {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Dialog", styleMode: "wrapper", slotRenderParams: { footer: ["close"] })
  prop title?: string
  prop isOpen?: bool = false
  /** @reveal(ancestor: Dialog, prop: isOpen, value: true) */
  prop children?: slot
  /** @accepts(Button) @reveal(ancestor: Dialog, prop: isOpen, value: true) */
  prop footer?: slot
}

/** @parent(Select) */
public component SelectItem {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "SelectItem", styleMode: "wrapper", provenanceMode: "attr")
  prop id: string
}

public component Select {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Select", styleMode: "wrapper")
  prop children?: slot
}
"#;
    let screen = r#"
target html
import "./decls.pc" as ui

public component ModalScreen {
  render div root {
    ui.Dialog(title: "Confirm") {
      insert children {
        p { text "Are you sure?" }
      }
      insert footer {
        ui.Button(label: "Confirm")
      }
    }
    ui.Select {
      ui.SelectItem(id: "ok")
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("decls.pc", decls)
        .with_file("modal.pc", screen);
    let graph = PcGraph::load("modal.pc", &loader).expect("load graph");
    let diags = validate_graph(&graph, &html_registry());
    assert!(
        diags.is_empty(),
        "valid placement should have 0 errors and 0 warnings, got: {diags:#?}"
    );

    let lowered = lower_html_css(&graph).expect("lower");
    let prod_tsx = emit_react_tsx_with_options(
        &lowered,
        "./modal.pc.css",
        &ReactCodegenOptions::default(),
    );
    // Render-prop slot works in production AND zero dev attributes/overrides leak into production
    assert!(
        prod_tsx.contains("footer={({ close }: any) => (<>"),
        "expected render-prop slot emitter in prod:\n{prod_tsx}"
    );
    assert!(
        !prod_tsx.contains("data-pc-traps-focus")
            && !prod_tsx.contains("data-pc-reveal")
            && !prod_tsx.contains("__dwStageOverrides"),
        "production TSX must contain zero dev stage hints:\n{prod_tsx}"
    );

    let dev_tsx = emit_react_tsx_with_options(
        &lowered,
        "./modal.pc.css",
        &ReactCodegenOptions {
            dev_provenance_file: Some("modal.pc".to_string()),
            ..ReactCodegenOptions::default()
        },
    );
    assert!(
        dev_tsx.contains("data-pc-traps-focus=\"true\""),
        "expected @trapsFocus stamped in dev mode:\n{dev_tsx}"
    );
    assert!(
        dev_tsx.contains("data-pc-reveal=\"isOpen=true\""),
        "expected @reveal stamped in dev mode:\n{dev_tsx}"
    );
    assert!(
        dev_tsx.contains("__dwStageOverrides?.[\"modal.pc#"),
        "expected dev live override spread in dev mode:\n{dev_tsx}"
    );

    // Invalid placement: SelectItem directly inside div + Select inside Dialog.footer (@accepts(Button))
    let bad_placement = r#"
target html
import "./decls.pc" as ui

public component BadPlacementScreen {
  render div root {
    ui.SelectItem(id: "orphan")
    ui.Dialog(title: "Oops") {
      insert footer {
        ui.Select
      }
    }
  }
}
"#;
    let bad_loader = MemoryFileLoader::default()
        .with_file("decls.pc", decls)
        .with_file("bad_place.pc", bad_placement);
    let bad_graph = PcGraph::load("bad_place.pc", &bad_loader).expect("load bad graph");
    let bad_diags = validate_graph(&bad_graph, &html_registry());
    assert!(
        bad_diags
            .iter()
            .any(|d| d.severity == DiagnosticSeverity::Warning && d.code == "pc.invalid_parent_placement"),
        "expected pc.invalid_parent_placement warning, got: {bad_diags:#?}"
    );
    assert!(
        bad_diags
            .iter()
            .any(|d| d.severity == DiagnosticSeverity::Warning && d.code == "pc.invalid_slot_child"),
        "expected pc.invalid_slot_child warning, got: {bad_diags:#?}"
    );
}

#[test]
fn inline_single_line_docco_annotations_and_closed_dialog_reveal_descendants() {
    let decls = r#"
target html

/** A labeled action @group("general") @trapsFocus @treeLabel(label) */
public component Button {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Button")
  /** Visible text @inline */
  prop label: string
}

/** Modal dialog @reveal(isOpen: true) */
public component Dialog {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Dialog", slotRenderParams: { footer: ["close"] })
  prop isOpen?: boolean = false
  prop children?: slot
  prop footer?: slot
}
"#;
    let screen = r#"
target html
import "./decls.pc" as ui

public component ModalScreen {
  render div root {
    ui.Button primaryBtn(label: "Save")
    ui.Dialog confirmDialog(isOpen: false) {
      span bodyCopy { text "Confirm?" }
      insert footer {
        ui.Button confirmBtn(label: "Confirm")
      }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("decls.pc", decls)
        .with_file("screen.pc", screen);
    let graph = PcGraph::load("screen.pc", &loader).expect("load graph");
    let bundle = lower_html_css(&graph).expect("compile");

    let dev_tsx = emit_react_tsx_with_options(
        &bundle,
        "./screen.pc.css",
        &ReactCodegenOptions {
            dev_provenance_file: Some("screen.pc".to_string()),
            ..ReactCodegenOptions::default()
        },
    );
    assert!(
        dev_tsx.contains("data-pc-traps-focus=\"true\""),
        "inline single-line @trapsFocus must stamp data-pc-traps-focus=\"true\":\n{dev_tsx}"
    );
    assert!(
        dev_tsx.contains("data-pc-reveal=\"isOpen=true\"")
            && dev_tsx.contains("data-pc-reveal-descendants=\""),
        "dev @reveal wrapper must stamp data-pc-reveal-descendants for closed Dialog children:\n{dev_tsx}"
    );

    let prod_tsx = emit_react_tsx_with_options(&bundle, "./screen.pc.css", &ReactCodegenOptions::default());
    assert!(
        !prod_tsx.contains("data-pc-reveal-descendants") && !prod_tsx.contains("data-pc-traps-focus"),
        "production TSX must contain zero dev provenance/reveal-descendants attributes:\n{prod_tsx}"
    );
}

#[test]
fn external_react_and_internal_components_forward_signals_and_auto_disable() {
    let decls = r#"
target html

public component Button {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Button", styleMode: "wrapper")
  prop label: string
  prop isDisabled?: bool
  signal press
}

public component TextField {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "TextField", styleMode: "wrapper")
  prop label: string
  prop value?: string
  prop isDisabled?: bool
  signal change(value: string)
  signal commit(value: string)
}

public component Select {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Select", styleMode: "wrapper")
  prop label: string
  prop isDisabled?: bool
  signal selectionChange(key: string)
}
"#;
    let screen = r#"
target html
import "./decls.pc" as prism

public component ActionBar {
  signal saveClicked
  render prism.Button(label: "Save") {
    on press -> saveClicked
  }
}

public component SettingsForm {
  prop name: string = ""
  signal nameChanged(value: string)
  signal nameCommitted(value: string)
  signal accessChanged(key: string)
  signal submitted

  render div root {
    prism.TextField(label: "Name", value: name) {
      on change -> nameChanged
      on commit -> nameCommitted
    }
    prism.Select(label: "Access") {
      on selectionChange -> accessChanged
    }
    ActionBar {
      on saveClicked -> submitted
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("decls.pc", decls)
        .with_file("screen.pc", screen);
    let graph = PcGraph::load("screen.pc", &loader).expect("load graph");
    let reg = html_registry();
    let diags = validate_graph(&graph, &reg);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .collect();
    assert!(errors.is_empty(), "expected 0 diagnostics errors, got: {errors:#?}");

    let bundle = lower_html_css(&graph).expect("compile");
    let tsx = emit_react_tsx_with_options(&bundle, "./screen.pc.css", &ReactCodegenOptions::default());

    assert!(
        tsx.contains("onPress={() => { if (!props.saveClickedDisabled) props.onSaveClicked?.(); }}"),
        "external Prism Button must emit per-target disabled-guarded zero-arg onPress forwarding:\n{tsx}"
    );
    assert!(
        tsx.contains("isDisabled={Boolean(props.saveClickedDisabled)}"),
        "external Prism Button with declared isDisabled must auto-wire signal disabled prop:\n{tsx}"
    );
    assert!(
        tsx.contains("onChange={(_a0) => { if (!props.nameChangedDisabled && _a0 != null) props.onNameChanged?.(String(_a0)); }}")
            && tsx.contains("onCommit={(_a0) => { if (!props.nameCommittedDisabled && _a0 != null) props.onNameCommitted?.(String(_a0)); }}")
            && tsx.contains("isDisabled={Boolean(props.nameChangedDisabled && props.nameCommittedDisabled)}"),
        "external Prism TextField with multiple signals must independently guard callbacks and AND disabled flags so one disabled action neither locks the field nor fires:\n{tsx}"
    );
    assert!(
        tsx.contains("onSelectionChange={(_a0) => { if (!props.accessChangedDisabled && _a0 != null) props.onAccessChanged?.(String(_a0)); }}"),
        "external Prism Select must safely coerce Key | null -> string and guard onSelectionChange:\n{tsx}"
    );
    assert!(
        tsx.contains("onSaveClicked={() => { if (!props.submittedDisabled) props.onSubmitted?.(); }}")
            && tsx.contains("saveClickedDisabled={Boolean(props.submittedDisabled)}"),
        "internal Paperclip child component must forward both guarded callback and disabled signal prop:\n{tsx}"
    );
}

#[test]
fn or_merges_explicit_disabled_guards_banner_action_and_emits_plain_string_text_slots() {
    let decls = r#"
target html

public component Button {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Button", styleMode: "wrapper")
  prop label: string
  prop isDisabled?: bool
  signal press
}

public component Banner {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Banner", styleMode: "wrapper")
  prop title: string
  prop actionLabel?: string
  signal action
  signal dismiss
}

public component Item {
  script(src: "@fourthplaces/prism-ui", target: "react", name: "Item", styleMode: "wrapper")
  prop label?: slot
  prop description?: slot
  prop startContent?: slot
  prop endContent?: slot
}
"#;
    let screen = r#"
target html
import "./decls.pc" as prism

public component ChildBar {
  prop saveDisabled?: bool
  signal save
  render prism.Button(label: "Inner", isDisabled: saveDisabled) {
    on press -> save
  }
}

public component WorkbenchCard {
  prop isLocked: bool = false
  prop itemTitle: string = ""
  prop leadSlot?: slot
  signal approve
  signal retry
  signal closeBanner
  signal submitted
  signal nativeClick

  render div root {
    prism.Button(label: "Approve", isDisabled: isLocked) {
      on press -> approve
    }
    prism.Banner(title: "Sync failed", actionLabel: "Retry") {
      on action -> retry
      on dismiss -> closeBanner
    }
    prism.Item {
      insert label { text itemTitle }
      insert description { text "Static subtitle" }
      insert startContent { slot leadSlot }
      insert endContent {
        prism.Button(label: "Edit")
      }
    }
    ChildBar(saveDisabled: isLocked) {
      on save -> submitted
    }
    button(disabled: isLocked) {
      on click -> nativeClick
      text "Native"
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("decls.pc", decls)
        .with_file("screen.pc", screen);
    let graph = PcGraph::load("screen.pc", &loader).expect("load graph");
    let bundle = lower_html_css(&graph).expect("compile");
    let tsx = emit_react_tsx_with_options(&bundle, "./screen.pc.css", &ReactCodegenOptions::default());

    // 1. External component with explicit `isDisabled` OR-merges signal `*Disabled` (no duplicate prop).
    assert!(
        tsx.contains("isDisabled={Boolean(props.isLocked ?? false) || Boolean(props.approveDisabled)}"),
        "external Button must OR-merge explicit isDisabled with signal approveDisabled:\n{tsx}"
    );
    assert!(
        !tsx.contains("isDisabled={Boolean(props.approveDisabled)}"),
        "must not emit duplicate unmerged isDisabled:\n{tsx}"
    );

    // 2. External component WITHOUT `isDisabled` (`Banner`) guards callbacks with `!props.<sig>Disabled`.
    assert!(
        tsx.contains("onAction={() => { if (!props.retryDisabled) props.onRetry?.(); }}")
            && tsx.contains("onDismiss={() => { if (!props.closeBannerDisabled) props.onCloseBanner?.(); }}"),
        "Banner without isDisabled must guard onAction/onDismiss with retryDisabled/closeBannerDisabled:\n{tsx}"
    );

    // 3. Text-only & single-slot named slots emit plain expressions (preserving typeof === "string").
    assert!(
        tsx.contains("label={props.itemTitle ?? \"\"}")
            && tsx.contains("description={\"Static subtitle\"}")
            && tsx.contains("startContent={props.leadSlot}"),
        "text-only and forwarded single named slots must emit direct expressions without Fragment wrappers:\n{tsx}"
    );
    assert!(
        tsx.contains("endContent={<><Button"),
        "element-containing named slots must retain JSX Fragment wrapper:\n{tsx}"
    );

    // 4. Internal child component OR-merges explicit `<event>Disabled` with forwarded signal disabled.
    assert!(
        tsx.contains("saveDisabled={Boolean(props.isLocked ?? false) || Boolean(props.submittedDisabled)}"),
        "internal ChildBar must OR-merge explicit saveDisabled with forwarded submittedDisabled:\n{tsx}"
    );

    // 5. Native interactive element OR-merges explicit `disabled` with forwarded signal disabled.
    assert!(
        tsx.contains("disabled={Boolean(props.isLocked ?? false) || Boolean(props.nativeClickDisabled)}"),
        "native <button> must OR-merge explicit disabled with forwarded nativeClickDisabled:\n{tsx}"
    );
}

#[test]
fn validate_external_pc_catalog_from_env_if_provided() {
    let Ok(paths_raw) = std::env::var("DOTWORK_VALIDATE_EXTERNAL_PC") else {
        return;
    };
    let loader = paperclip::FsFileLoader;
    let reg = html_registry();
    for raw in paths_raw.split(':').filter(|s| !s.trim().is_empty()) {
        let graph = PcGraph::load(raw, &loader)
            .unwrap_or_else(|e| panic!("failed to load {raw}: {e}"));
        let diags = validate_graph(&graph, &reg);
        let errors: Vec<_> = diags
            .iter()
            .filter(|d| d.severity == DiagnosticSeverity::Error || d.code == "pc.empty_render")
            .collect();
        let warnings: Vec<_> = diags
            .iter()
            .filter(|d| d.severity == DiagnosticSeverity::Warning && d.code != "pc.empty_render")
            .collect();
        let comp_count: usize = graph
            .documents
            .values()
            .map(|doc| doc.components.len())
            .sum();
        eprintln!(
            "[validate_external_pc] {raw}: {} files, {} components, {} errors, {} warnings",
            graph.documents.len(),
            comp_count,
            errors.len(),
            warnings.len()
        );
        for w in warnings.iter().take(20) {
            eprintln!("  WARN [{}] {} — {}", w.code, w.file, w.message);
        }
        assert!(
            errors.is_empty(),
            "expected 0 errors for {raw}, got {} errors (first 20): {:#?}",
            errors.len(),
            &errors[..errors.len().min(20)]
        );
    }
}
