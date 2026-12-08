use std::path::Path;

use paperclip::{
    estimate_token_count, render_language_card, render_language_card_with_schemas, validate_graph,
    DiagnosticSeverity, ElementSchema, MemoryFileLoader, PcGraph, TargetSchema,
    TargetSchemaRegistry, TriggerSchema, LANGUAGE_CARD_MAX_BYTES, LANGUAGE_CARD_MAX_TOKENS,
};

fn html_test_registry() -> TargetSchemaRegistry {
    let mut reg = TargetSchemaRegistry::new();
    reg.register(TargetSchema {
        id: "html".to_string(),
        label: "HTML / CSS / React".to_string(),
        description: "Test HTML schema".to_string(),
        allow_unknown_elements: true,
        supports_child_mounts: true,
        elements: vec![
            ElementSchema::new("div", "Container", &[], false),
            ElementSchema::new("article", "Card", &[], false),
            ElementSchema::new("section", "Section", &[], false),
            ElementSchema::new("header", "Header", &[], false),
            ElementSchema::new("span", "Inline", &[], false),
            ElementSchema::new("h2", "Heading", &[], false),
            ElementSchema::new("p", "Paragraph", &[], false),
            ElementSchema::new("button", "Button", &["type", "disabled"], false),
        ],
        triggers: vec![TriggerSchema::new("css-pseudo", "\":hover\"", "Pseudo-class")],
        reserved_props: vec![],
        ..Default::default()
    });
    reg.register(TargetSchema {
        id: "acme/stage".to_string(),
        label: "Acme Stage".to_string(),
        description: "Strict test target".to_string(),
        allow_unknown_elements: false,
        supports_child_mounts: false,
        elements: vec![
            ElementSchema::new("Stage", "Root stage", &["fps", "width"], true),
            ElementSchema::new("Scene", "Beat scene", &["name"], true),
        ],
        triggers: vec![],
        reserved_props: vec![],
        ..Default::default()
    });
    reg
}

#[test]
fn suggests_closest_tokens_and_import_aliases_with_available_lists() {
    let reg = html_test_registry();
    let loader = MemoryFileLoader::default()
        .with_file(
            "tokens.pc",
            r##"
public token surface = #141820
public token ink = #f4f6fb
public token accent = #52ffd8
token secretInternal = #ff00ff
public variant light
public variant compact
"##,
        )
        .with_file(
            "card.pc",
            r#"
target html
import "./tokens.pc" as theme

token localBg = #111111

token variant lght {
  theme.accnt: #00ffaa
}

public component Card {
  render div root {
    style {
      color: var(theme.accnt)
      background: var(thme.surface)
      borderColor: theme.secretInternal
      outlineColor: var(loclBg)
    }
  }
}
"#,
        );

    let graph = PcGraph::load("card.pc", &loader).expect("load graph");
    let diags = validate_graph(&graph, &reg);

    // 1. Typo in imported token: `var(theme.accnt)` -> suggests `var(theme.accent)` + available in `theme`
    let tok_typo = diags
        .iter()
        .find(|d| d.code == "pc.unknown_token" && d.message.contains("var(theme.accnt)"))
        .unwrap_or_else(|| panic!("missing var(theme.accnt) diag: {diags:?}"));
    assert!(
        tok_typo.message.contains("Did you mean `var(theme.accent)`?"),
        "expected suggestion in message, got: {}",
        tok_typo.message
    );
    let tok_hint = tok_typo.hint.as_deref().unwrap_or("");
    assert!(tok_hint.contains("Available tokens in `theme`"), "{tok_hint}");
    assert!(tok_hint.contains("`theme.accent`"), "{tok_hint}");
    assert!(tok_hint.contains("`theme.ink`"), "{tok_hint}");

    // 2. Typo in import alias: `var(thme.surface)` -> suggests `var(theme.surface)` + imported aliases
    let alias_typo = diags
        .iter()
        .find(|d| d.code == "pc.unknown_token" && d.message.contains("var(thme.surface)"))
        .unwrap_or_else(|| panic!("missing var(thme.surface) diag: {diags:?}"));
    assert!(
        alias_typo.message.contains("unknown import alias `thme`"),
        "{}",
        alias_typo.message
    );
    assert!(
        alias_typo.message.contains("Did you mean `var(theme.surface)`?"),
        "{}",
        alias_typo.message
    );
    assert!(
        alias_typo
            .hint
            .as_deref()
            .unwrap_or("")
            .contains("Imported aliases: `theme`"),
        "{:?}",
        alias_typo.hint
    );

    // 3. Private imported token: clear non-public hint
    let priv_tok = diags
        .iter()
        .find(|d| d.code == "pc.unknown_token" && d.message.contains("theme.secretInternal"))
        .unwrap_or_else(|| panic!("missing private token diag: {diags:?}"));
    assert!(
        priv_tok.message.contains("not marked `public`"),
        "{}",
        priv_tok.message
    );

    // 4. Typo in local token: `var(loclBg)` -> suggests `var(localBg)`
    let local_typo = diags
        .iter()
        .find(|d| d.code == "pc.unknown_token" && d.message.contains("var(loclBg)"))
        .unwrap_or_else(|| panic!("missing local token diag: {diags:?}"));
    assert!(
        local_typo.message.contains("Did you mean `var(localBg)`?"),
        "{}",
        local_typo.message
    );

    // 5. Typo in `token variant lght` -> suggests `theme.light` + lists available document variants
    let var_typo = diags
        .iter()
        .find(|d| d.code == "pc.unknown_variant" && d.message.contains("lght"))
        .unwrap_or_else(|| panic!("missing token variant diag: {diags:?}"));
    assert!(
        var_typo.message.contains("Did you mean `theme.light`?"),
        "{}",
        var_typo.message
    );
    assert!(
        var_typo
            .hint
            .as_deref()
            .unwrap_or("")
            .contains("`theme.light`"),
        "{:?}",
        var_typo.hint
    );
}

#[test]
fn suggests_closest_style_mixins_and_components() {
    let reg = html_test_registry();
    let loader = MemoryFileLoader::default()
        .with_file(
            "styles.pc",
            r##"
target html
public style panelSurface { background: #181c24 }
public style pillBadge { borderRadius: 999px }
style hiddenMixin { color: #fff }
"##,
        )
        .with_file(
            "ui.pc",
            r#"
target html
public component Button { render button root { text "Go" } }
public component Badge { render span root { text "New" } }
component InternalChip { render span root {} }
"#,
        )
        .with_file(
            "page.pc",
            r#"
target html
import "./styles.pc" as st
import "./ui.pc" as ui

style localCard { padding: 12px }

public component LocalHero {
  render section root { text "Hero" }
}

public component Page {
  render div root {
    style extends st.panelSurfce, str.pillBadge, loclCard, st.hiddenMixin {}
    ui.Buton {}
    u.Badge {}
    ui.InternalChip {}
    LocalHer {}
  }
}
"#,
        );

    let graph = PcGraph::load("page.pc", &loader).expect("load graph");
    let diags = validate_graph(&graph, &reg);

    // Imported mixin typo
    let mixin_typo = diags
        .iter()
        .find(|d| d.code == "pc.unknown_style_mixin" && d.message.contains("st.panelSurfce"))
        .unwrap_or_else(|| panic!("missing st.panelSurfce diag: {diags:?}"));
    assert!(
        mixin_typo.message.contains("Did you mean `st.panelSurface`?"),
        "{}",
        mixin_typo.message
    );
    assert!(
        mixin_typo
            .hint
            .as_deref()
            .unwrap_or("")
            .contains("`st.panelSurface`"),
        "{:?}",
        mixin_typo.hint
    );

    // Mixin bad alias typo (`str` -> `st`)
    let mixin_alias = diags
        .iter()
        .find(|d| d.code == "pc.unknown_style_mixin" && d.message.contains("str.pillBadge"))
        .unwrap_or_else(|| panic!("missing str.pillBadge diag: {diags:?}"));
    assert!(
        mixin_alias.message.contains("Did you mean `st.pillBadge`?"),
        "{}",
        mixin_alias.message
    );

    // Local mixin typo
    let local_mixin = diags
        .iter()
        .find(|d| d.code == "pc.unknown_style_mixin" && d.message.contains("loclCard"))
        .unwrap_or_else(|| panic!("missing loclCard diag: {diags:?}"));
    assert!(
        local_mixin.message.contains("Did you mean `localCard`?"),
        "{}",
        local_mixin.message
    );

    // Private mixin message
    let priv_mixin = diags
        .iter()
        .find(|d| d.code == "pc.unknown_style_mixin" && d.message.contains("st.hiddenMixin"))
        .unwrap_or_else(|| panic!("missing hiddenMixin diag: {diags:?}"));
    assert!(
        priv_mixin.message.contains("not marked `public`"),
        "{}",
        priv_mixin.message
    );

    // Imported component typo (`ui.Buton` -> `ui.Button`)
    let comp_typo = diags
        .iter()
        .find(|d| d.code == "pc.unknown_component" && d.message.contains("ui.Buton"))
        .unwrap_or_else(|| panic!("missing ui.Buton diag: {diags:?}"));
    assert!(
        comp_typo.message.contains("Did you mean `ui.Button`?"),
        "{}",
        comp_typo.message
    );
    assert!(
        comp_typo
            .hint
            .as_deref()
            .unwrap_or("")
            .contains("Available components in `ui`"),
        "{:?}",
        comp_typo.hint
    );

    // Component bad import alias (`u.Badge` -> import alias `ui`)
    let comp_alias = diags
        .iter()
        .find(|d| d.code == "pc.unknown_component" && d.message.contains("u.Badge"))
        .unwrap_or_else(|| panic!("missing u.Badge diag: {diags:?}"));
    assert!(
        comp_alias.message.contains("Did you mean import alias `ui`?"),
        "{}",
        comp_alias.message
    );

    // Private imported component
    let priv_comp = diags
        .iter()
        .find(|d| d.code == "pc.unknown_component" && d.message.contains("ui.InternalChip"))
        .unwrap_or_else(|| panic!("missing ui.InternalChip diag: {diags:?}"));
    assert!(
        priv_comp.message.contains("not marked `public`"),
        "{}",
        priv_comp.message
    );

    // Local PascalCase component typo (`LocalHer` -> `LocalHero`)
    let local_comp = diags
        .iter()
        .find(|d| d.code == "pc.unknown_component" && d.message.contains("LocalHer"))
        .unwrap_or_else(|| panic!("missing LocalHer diag: {diags:?}"));
    assert!(
        local_comp.message.contains("Did you mean `LocalHero`?"),
        "{}",
        local_comp.message
    );
}

#[test]
fn suggests_closest_props_variants_slots_and_override_paths() {
    let reg = html_test_registry();
    let loader = MemoryFileLoader::default().with_file(
        "app.pc",
        r#"
target html

public component Pill {
  render span root {
    span dot {}
    span label { text "ok" }
  }
}

public component Card {
  prop heading: string = "Hello"
  prop count: number = 1
  variant hovered trigger { ":hover" }
  variant tone = neutral | active | danger

  render article root {
    style variant hvoer {
      opacity: 0.9
    }
    div header {
      h2 title { text heading }
      span badge { text "New" }
    }
    div body {
      Pill pill {}
      slot footer {}
    }
  }
}

public component Page {
  render div frame {
    Card(headng: "Hi", tone: "actve") {
      override header.title {
        style { color: #ffffff }
      }
      override body.pill.label {
        style { color: #52ffd8 }
      }
      override header.titl {
        style { color: #ff0000 }
      }
      override badg {
        style { color: #00ff00 }
      }
      override body.pill.labl {
        style { color: #0000ff }
      }
      insert footr {
        span { text "Bottom" }
      }
    }
  }
}
"#,
    );

    let graph = PcGraph::load("app.pc", &loader).expect("load graph");
    let diags = validate_graph(&graph, &reg);

    // 1. Style variant typo (`hvoer` -> `hovered`)
    let style_var = diags
        .iter()
        .find(|d| d.code == "pc.unknown_variant" && d.message.contains("hvoer"))
        .unwrap_or_else(|| panic!("missing style variant diag: {diags:?}"));
    assert!(
        style_var.message.contains("Did you mean `hovered`?"),
        "{}",
        style_var.message
    );

    // 2. Component prop typo (`headng` -> `heading`)
    let prop_typo = diags
        .iter()
        .find(|d| d.code == "pc.unknown_prop" && d.message.contains("headng"))
        .unwrap_or_else(|| panic!("missing prop typo diag: {diags:?}"));
    assert!(
        prop_typo.message.contains("Did you mean `heading`?"),
        "{}",
        prop_typo.message
    );
    assert!(
        prop_typo
            .hint
            .as_deref()
            .unwrap_or("")
            .contains("Available props/variants on `Card`"),
        "{:?}",
        prop_typo.hint
    );

    // 3. Exclusive variant value typo (`actve` -> `active`)
    let val_typo = diags
        .iter()
        .find(|d| d.code == "pc.invalid_variant_value" && d.message.contains("actve"))
        .unwrap_or_else(|| panic!("missing variant value diag: {diags:?}"));
    assert!(
        val_typo.message.contains("Did you mean `active`?"),
        "{}",
        val_typo.message
    );

    // 4. Slot typo (`footr` -> `footer`)
    let slot_typo = diags
        .iter()
        .find(|d| d.code == "pc.unknown_slot" && d.message.contains("footr"))
        .unwrap_or_else(|| panic!("missing slot typo diag: {diags:?}"));
    assert!(
        slot_typo.message.contains("Did you mean `footer`?"),
        "{}",
        slot_typo.message
    );

    // 5. Valid overrides (`header.title` and `body.pill.label`) must NOT produce errors
    let ov_diags: Vec<_> = diags
        .iter()
        .filter(|d| d.code == "pc.unknown_override_target")
        .collect();
    assert_eq!(
        ov_diags.len(),
        3,
        "expected exactly 3 invalid override diagnostics (valid ones must pass): {ov_diags:?}"
    );
    assert!(
        ov_diags
            .iter()
            .all(|d| d.severity == DiagnosticSeverity::Error),
        "{ov_diags:?}"
    );

    let ov_header = ov_diags
        .iter()
        .find(|d| d.message.contains("override header.titl"))
        .expect("header.titl diag");
    assert!(
        ov_header.message.contains("Did you mean `header.title`?"),
        "{}",
        ov_header.message
    );
    assert!(
        ov_header
            .hint
            .as_deref()
            .unwrap_or("")
            .contains("Available override targets on `Card`"),
        "{:?}",
        ov_header.hint
    );

    let ov_leaf = ov_diags
        .iter()
        .find(|d| d.message.contains("override badg"))
        .expect("badg diag");
    assert!(
        ov_leaf.message.contains("Did you mean `header.badge`?"),
        "{}",
        ov_leaf.message
    );

    let ov_nested = ov_diags
        .iter()
        .find(|d| d.message.contains("override body.pill.labl"))
        .expect("body.pill.labl diag");
    assert!(
        ov_nested
            .message
            .contains("Did you mean `body.pill.label`?"),
        "{}",
        ov_nested.message
    );
}

#[test]
fn suggests_strict_target_elements_and_args() {
    let reg = html_test_registry();
    let loader = MemoryFileLoader::default().with_file(
        "scene.pc",
        r#"
target acme/stage
public component Root {
  render Stage main(fps: 60, wdth: 800) {
    Sceen intro {}
  }
}
"#,
    );
    let graph = PcGraph::load("scene.pc", &loader).expect("load graph");
    let diags = validate_graph(&graph, &reg);

    let arg_diag = diags
        .iter()
        .find(|d| d.code == "pc.invalid_arg")
        .unwrap_or_else(|| panic!("missing invalid_arg diag: {diags:?}"));
    assert!(
        arg_diag.message.contains("Did you mean `width`?"),
        "{}",
        arg_diag.message
    );

    let elem_diag = diags
        .iter()
        .find(|d| d.code == "pc.unknown_element")
        .unwrap_or_else(|| panic!("missing unknown_element diag: {diags:?}"));
    assert!(
        elem_diag.message.contains("Did you mean `Scene`?"),
        "{}",
        elem_diag.message
    );
}

#[test]
fn docs_paperclip_llms_txt_stays_fresh_and_within_budget() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let doc_path = manifest_dir
        .join("..")
        .join("..")
        .join("..")
        .join("docs")
        .join("paperclip-llms.txt");

    let on_disk = std::fs::read_to_string(&doc_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", doc_path.display()));
    let generated = render_language_card();

    assert_eq!(
        on_disk, generated,
        "docs/paperclip-llms.txt drifted from paperclip::render_language_card(); regenerate with `pc-spec --out docs/paperclip-llms.txt`"
    );
    assert!(
        on_disk.len() <= LANGUAGE_CARD_MAX_BYTES,
        "docs/paperclip-llms.txt is {} bytes (budget <= {LANGUAGE_CARD_MAX_BYTES})",
        on_disk.len()
    );
    let est_tokens = estimate_token_count(&on_disk);
    assert!(
        est_tokens < LANGUAGE_CARD_MAX_TOKENS,
        "docs/paperclip-llms.txt is ~{est_tokens} tokens (budget < {LANGUAGE_CARD_MAX_TOKENS})"
    );

    // Schema-enriched rendering includes registered target info
    let reg = html_test_registry();
    let enriched = render_language_card_with_schemas(&reg);
    assert!(enriched.starts_with(&generated));
    assert!(enriched.contains("target html"));
    assert!(enriched.contains("target acme/stage"));
}
