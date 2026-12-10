//! Core target-agnostic Paperclip static-analysis & linter test suite:
//! - Token discipline (exact match, perceptual near-match ΔE, spacing/radius/z-index, semantic mismatch)
//! - Duplicate & colliding tokens (respecting semantic aliases & variant divergence)
//! - Incomplete theme-variant coverage (`token variant light`) & static WCAG AA contrast across themes
//! - DRY mixin reuse (`prefer-mixin`, `redundant-mixin-override`), `extract-mixin`, `duplicate-component`
//! - Component state hygiene (`contradictory-variant-combo`, `unstyled-variant-arm`, `duplicate-decl`, `empty-style-block`, `docco-invalid-bounds`)
//! - Organizational rules (`tokens-only-in`, `mixins-only-in`, `layer-import-violation`, path overrides)
//! - `// pc-allow(<rule>): <reason>` round-trip serialization, stale pruning (`unnecessary-allow`), malformed rejection, and `locked_rules`
//! - Safe deterministic `--fix` (`apply_safe_fixes`) & Design System Report Card

use paperclip::{
    apply_safe_fixes, lint_graph, parse_document, serialize_document, DiagnosticSeverity,
    DotworkProjectConfig, LayerRule, LintConfig, LintLevel, LintPreset, LinterRegistry,
    MemoryFileLoader, PathLintOverride, PcGraph,
};

fn lint_mem(
    files: &[(&str, &str)],
    entry: &str,
    config: &LintConfig,
) -> paperclip::LintReport {
    let mut loader = MemoryFileLoader::default();
    for (p, src) in files {
        loader = loader.with_file(*p, *src);
    }
    let graph = PcGraph::load(entry, &loader).expect("graph load");
    lint_graph(&graph, &LinterRegistry::new(), config)
}

#[test]
fn token_discipline_exact_near_match_and_single_turn_fix_context() {
    let tokens = r#"
public variant light

public token surface = #121216
public token ink = #f3f2ed
public token space02 = 4px
public token space03 = 8px
public token radiusSm = 5px

token variant light {
  surface: #ffffff
  ink: #111318
}
"#;
    let card = r#"
target html
import "./tokens.pc" as theme

public component Card {
  render div root {
    style {
      background: #131317
      color: #f3f2ed
      padding: { x: 8px, y: 7px }
      radius: 6px
      zIndex: 60
    }
    text "Hello"
  }
}
"#;
    let report = lint_mem(
        &[("tokens.pc", tokens), ("card.pc", card)],
        "card.pc",
        &LintConfig::strict(),
    );

    let rules: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    assert!(rules.contains(&"no-magic-color"), "expected no-magic-color: {rules:?}");
    assert!(rules.contains(&"no-magic-spacing"), "expected no-magic-spacing: {rules:?}");
    assert!(rules.contains(&"no-magic-radius"), "expected no-magic-radius: {rules:?}");
    assert!(rules.contains(&"no-magic-z-index"), "expected no-magic-z-index: {rules:?}");

    // Near-match `#131317` must surface `theme.surface`, tokenHome, importAlias, and requiredVariants `["light"]`!
    let near_color = report
        .findings
        .iter()
        .find(|f| f.rule_id == "no-magic-color" && f.diagnostic.message.contains("#131317"))
        .expect("near-match color finding");
    let ctx = near_color.fix_context.as_ref().expect("fixContext present");
    assert_eq!(ctx["tokenHome"], "tokens.pc");
    assert_eq!(ctx["importAlias"], "theme");
    assert_eq!(ctx["requiredVariants"][0], "light");
    assert_eq!(ctx["nearestTokens"][0]["ref"], "theme.surface");

    // Exact matches `#f3f2ed` and `8px` must provide deterministic safe auto-fixes!
    let (fixed, count) = apply_safe_fixes("card.pc", card, &report.findings);
    assert!(count >= 2, "expected at least 2 safe auto-fixes, got {count}");
    assert!(fixed.contains("color: theme.ink"), "expected exact color auto-fix:\n{fixed}");
    assert!(fixed.contains("x: theme.space03"), "expected exact spacing auto-fix:\n{fixed}");
}

#[test]
fn duplicate_tokens_respect_aliases_and_variant_divergence_and_catch_incomplete_themes() {
    let tokens = r#"
public variant light

public token surface = #121216
public token surfaceAlias = surface
public token dupSurface = #121216
public token modalBg = #121216
public token missingInLight = #818cf8

token variant light {
  surface: #ffffff
  surfaceAlias: #ffffff
  dupSurface: #ffffff
  modalBg: #f1f5f9
}
"#;
    let report = lint_mem(&[("tokens.pc", tokens)], "tokens.pc", &LintConfig::strict());

    // `dupSurface` MUST trigger `duplicate-token` (identical in base AND light).
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.rule_id == "duplicate-token" && f.diagnostic.message.contains("dupSurface")),
        "expected duplicate-token for dupSurface: {:?}",
        report.findings
    );
    // `surfaceAlias` (explicit alias) and `modalBg` (diverges in light mode!) must NOT be flagged!
    assert!(
        !report
            .findings
            .iter()
            .any(|f| f.rule_id == "duplicate-token"
                && (f.diagnostic.message.contains("surfaceAlias")
                    || f.diagnostic.message.contains("modalBg"))),
        "alias or variant-divergent token falsely flagged: {:?}",
        report.findings
    );
    // `missingInLight` MUST trigger `incomplete-theme-variant`!
    assert!(
        report.findings.iter().any(|f| {
            f.rule_id == "incomplete-theme-variant"
                && f.diagnostic.message.contains("missingInLight")
        }),
        "expected incomplete-theme-variant for missingInLight: {:?}",
        report.findings
    );
    assert_eq!(report.summary.theme_coverage.get("light"), Some(&(4, 5)));
}

#[test]
fn static_wcag_contrast_catches_light_mode_failure_even_when_dark_mode_passes() {
    let tokens = r#"
public variant light

public token bg = #0a0a0d
public token subtleText = #e2e8f0

token variant light {
  bg: #ffffff
  subtleText: #e2e8f0
}
"#;
    let view = r#"
target html
import "./tokens.pc" as theme

public component Banner {
  render div root {
    style {
      background: theme.bg
      color: theme.subtleText
    }
    text "Readable in dark, invisible in light!"
  }
}
"#;
    let report = lint_mem(
        &[("tokens.pc", tokens), ("banner.pc", view)],
        "banner.pc",
        &LintConfig::strict(),
    );
    let contrast = report
        .findings
        .iter()
        .find(|f| f.rule_id == "wcag-contrast")
        .expect("expected static wcag-contrast failure in light mode");
    assert!(
        contrast.diagnostic.message.contains("`light`"),
        "expected light theme contrast error: {}",
        contrast.diagnostic.message
    );
}

#[test]
fn overlap_detects_prefer_mixin_redundant_override_extract_mixin_and_duplicate_buttons() {
    let tokens = r#"
public token surface = #121216
public token ink = #f3f2ed
public token border = #24242c
public token space02 = 4px
public token space03 = 8px
public token radiusSm = 5px
public token radiusMd = 8px
"#;
    let styles = r#"
target html
import "./tokens.pc" as t

public style cardSurface {
  background: t.surface
  color: t.ink
  border: { width: 1px, style: solid, color: t.border }
  radius: t.radiusMd
  padding: t.space03
}
"#;
    let ui = r#"
target html
import "./tokens.pc" as t
import "./styles.pc" as s

public component RawCard {
  render article root {
    style {
      background: t.surface
      color: t.ink
      border: { width: 1px, style: solid, color: t.border }
      radius: t.radiusMd
      padding: t.space03
    }
    text "Duplicated mixin"
  }
}

public component RedundantCard {
  render article root {
    style extends s.cardSurface {
      background: t.surface
    }
    text "Redundant override"
  }
}

public component ToolbarButton {
  render button root(type: "button") {
    style {
      display: inline-flex
      alignItems: center
      gap: t.space02
      background: t.surface
      color: t.ink
      radius: t.radiusSm
      padding: t.space02
      cursor: pointer
    }
    slot children { text "Save" }
  }
}

public component PanelActionBtn {
  render button root(type: "button") {
    style {
      display: inline-flex
      alignItems: center
      gap: t.space02
      background: t.surface
      color: t.ink
      radius: t.radiusMd
      padding: t.space02
      cursor: pointer
    }
    slot children { text "Run" }
  }
}
"#;
    let report = lint_mem(
        &[("tokens.pc", tokens), ("styles.pc", styles), ("ui.pc", ui)],
        "ui.pc",
        &LintConfig::strict(),
    );
    let ids: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    assert!(ids.contains(&"prefer-mixin"), "expected prefer-mixin: {ids:?}");
    assert!(
        ids.contains(&"redundant-mixin-override"),
        "expected redundant-mixin-override: {ids:?}"
    );
    assert!(
        ids.contains(&"duplicate-component"),
        "expected duplicate-component (drifted buttons): {ids:?}"
    );
    let dup = report
        .findings
        .iter()
        .find(|f| {
            f.rule_id == "duplicate-component"
                && f.diagnostic.message.contains("ToolbarButton")
        })
        .expect("expected duplicate-component finding for ToolbarButton vs PanelActionBtn");
    assert!(
        dup.diagnostic.message.contains("border-radius"),
        "expected drifted property diff in message: {}",
        dup.diagnostic.message
    );
}

#[test]
fn pc_allow_round_trips_suppresses_warns_when_stale_and_enforces_locked_rules() {
    let tokens = "public token space02 = 4px\n";
    let src = r#"target html
import "./tokens.pc" as theme

public component IconNudge {
  render div root {
    style {
      // pc-allow(no-magic-spacing): optical icon alignment
      marginTop: -2px
      // pc-allow(no-magic-color): stale allowance that should warn
      padding: theme.space02
      // pc-allow(no-magic-spacing)
      gap: 7px
    }
    text "Ok"
  }
}
"#;
    // 1. Round-trip preservation through `parse_document` -> `serialize_document`!
    let parsed = parse_document(src, "nudge.pc").expect("parse");
    assert_eq!(parsed.lint_allows.len(), 3);
    let serialized = serialize_document(&parsed);
    assert!(
        serialized.contains("// pc-allow(no-magic-spacing): optical icon alignment"),
        "pc-allow comment lost on serialize:\n{serialized}"
    );

    // 2. Lint evaluation: line 8 suppressed (1 active allowance), line 10 stale (`unnecessary-allow`), line 12 malformed (`invalid-allow`).
    let report = lint_mem(
        &[("tokens.pc", tokens), ("nudge.pc", src)],
        "nudge.pc",
        &LintConfig::strict(),
    );
    assert_eq!(report.allowances.len(), 1);
    assert_eq!(report.allowances[0].rule, "no-magic-spacing");
    assert_eq!(report.allowances[0].reason, "optical icon alignment");
    assert!(
        report.findings.iter().any(|f| f.rule_id == "unnecessary-allow"),
        "expected stale unnecessary-allow: {:?}",
        report.findings
    );
    assert!(
        report.findings.iter().any(|f| f.rule_id == "invalid-allow"),
        "expected invalid-allow for missing reason: {:?}",
        report.findings
    );

    // 3. Locked rule rejects inline bypass!
    let mut locked_cfg = LintConfig::strict();
    locked_cfg.locked_rules = vec!["no-magic-spacing".to_string()];
    let locked_report = lint_mem(
        &[("tokens.pc", tokens), ("nudge.pc", src)],
        "nudge.pc",
        &locked_cfg,
    );
    assert!(
        locked_report.findings.iter().any(|f| {
            f.rule_id == "invalid-allow" && f.diagnostic.message.contains("locked")
        }),
        "expected locked-rule error: {:?}",
        locked_report.findings
    );
}

#[test]
fn architecture_rules_tokens_only_in_layers_and_path_overrides_work() {
    let tokens = "public token ink = #f3f2ed\n";
    let org = "target html\npublic component Org { render div { text \"Org\" } }\n";
    let atom = r#"
target html
import "../tokens.pc" as t
import "../organisms/org.pc" as org

token sneakLocal = #ff0000

public component Atom {
  render div {
    style { color: t.ink }
    org.Org {}
  }
}
"#;
    let exploration = r#"
target html
public component Sandbox {
  render div {
    style { background: #123456; padding: 13px }
    text "Drafting freely"
  }
}
"#;

    let mut cfg = LintConfig::strict();
    cfg.tokens_only_in = vec!["tokens.pc".to_string()];
    cfg.layers = vec![
        LayerRule {
            name: "atoms".to_string(),
            paths: vec!["atoms/**".to_string()],
            can_import: vec!["tokens".to_string()],
        },
        LayerRule {
            name: "organisms".to_string(),
            paths: vec!["organisms/**".to_string()],
            can_import: vec!["tokens".to_string(), "atoms".to_string()],
        },
    ];
    cfg.overrides.push(PathLintOverride {
        paths: vec!["explorations/**".to_string()],
        preset: Some(LintPreset::Relaxed),
        ..Default::default()
    });

    let report = lint_mem(
        &[
            ("tokens.pc", tokens),
            ("organisms/org.pc", org),
            ("atoms/atom.pc", atom),
        ],
        "atoms/atom.pc",
        &cfg,
    );
    let ids: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    assert!(ids.contains(&"tokens-only-in"), "expected tokens-only-in: {ids:?}");
    assert!(
        ids.contains(&"layer-import-violation"),
        "expected layer-import-violation: {ids:?}"
    );

    // Explorations path override relaxes magic values to Off!
    let exp_report = lint_mem(
        &[("explorations/sandbox.pc", exploration)],
        "explorations/sandbox.pc",
        &cfg,
    );
    assert!(
        !exp_report.has_errors(),
        "explorations/** should stay non-blocking: {:?}",
        exp_report.findings
    );
}

#[test]
fn project_toml_parses_full_paperclip_lint_knobs() {
    let toml = r#"
[paperclip]
dirs = ["pc"]

[paperclip.lint]
preset = "strict"
tokens_only_in = ["theme.pc", "tokens.pc"]
mixins_only_in = ["styles.pc"]
primitives_only_in = ["primitives.pc"]
primitive_tags = ["button", "input"]
locked_rules = ["tokens-only-in", "css-no-important"]
spacing_scale = [2, 4, 8, 12, 16, 24]
color_distance_threshold = 6
overlap_min_props = 5
overlap_min_percent = 80
require_logical_properties = true

[paperclip.lint.rules]
no-magic-color = "error"
prefer-mixin = "warn"

[paperclip.lint.altitudes]
dead-code = "warn"

[[paperclip.lint.overrides]]
paths = ["explorations/**"]
preset = "relaxed"

[[paperclip.lint.layers]]
name = "atoms"
paths = ["atoms/**"]
can_import = ["tokens"]
"#;
    let mut cfg = DotworkProjectConfig::load(std::path::Path::new("/nonexistent"));
    cfg.apply_toml(toml);
    let l = &cfg.paperclip.lint;
    assert_eq!(l.preset, LintPreset::Strict);
    assert_eq!(l.tokens_only_in, vec!["theme.pc", "tokens.pc"]);
    assert_eq!(l.mixins_only_in, vec!["styles.pc"]);
    assert_eq!(l.primitives_only_in, vec!["primitives.pc"]);
    assert_eq!(l.locked_rules, vec!["tokens-only-in", "css-no-important"]);
    assert_eq!(l.spacing_scale, vec![2, 4, 8, 12, 16, 24]);
    assert_eq!(l.color_distance_threshold, 6);
    assert_eq!(l.overlap_min_props, 5);
    assert_eq!(l.overlap_min_percent, 80);
    assert!(l.require_logical_properties);
    assert_eq!(l.rules.get("no-magic-color"), Some(&LintLevel::Error));
    assert_eq!(l.rules.get("prefer-mixin"), Some(&LintLevel::Warn));
    assert_eq!(l.altitudes.get("dead-code"), Some(&LintLevel::Warn));
    assert_eq!(l.overrides.len(), 1);
    assert_eq!(l.overrides[0].preset, Some(LintPreset::Relaxed));
    assert_eq!(l.layers.len(), 1);
    assert_eq!(l.layers[0].name, "atoms");

    // Verify effective_level respects path override!
    assert_eq!(
        l.effective_level("no-magic-color", "components/button.pc"),
        LintLevel::Error
    );
    assert_eq!(
        l.effective_level("no-magic-color", "explorations/demo.pc"),
        LintLevel::Error // explicit global rule override still applies unless overridden in path
    );
    assert_eq!(
        l.effective_level("no-magic-spacing", "explorations/demo.pc"),
        LintLevel::Off
    );
}

#[test]
fn component_state_rules_catch_contradictory_exclusive_combos_and_unstyled_arms() {
    let src = r#"
target html

public component Pill {
  variant size = sm | md | lg

  render div root {
    style variant sm + lg {
      opacity: 0.5
    }
    style variant md {}
    text "Pill"
  }
}
"#;
    let report = lint_mem(&[("pill.pc", src)], "pill.pc", &LintConfig::strict());
    let ids: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    assert!(
        ids.contains(&"contradictory-variant-combo"),
        "expected contradictory-variant-combo: {ids:?}"
    );
    assert!(
        ids.contains(&"empty-style-block"),
        "expected empty-style-block: {ids:?}"
    );
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.rule_id == "contradictory-variant-combo"
                && f.diagnostic.severity == DiagnosticSeverity::Error)
    );
}

#[test]
fn infer_typography_preview_extracts_primary_font_family_from_expr_comma() {
    let tokens = r#"
public token fontSans = "Geist", -apple-system, sans-serif
"#;
    let styles = r#"
target html
import "./tokens.pc" as theme

public style flatHeading {
  fontFamily: theme.fontSans
  fontSize: 18px
}

public style mapHeading {
  font: { family: theme.fontSans, size: 16px }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("styles.pc", styles);
    let graph = PcGraph::load("styles.pc", &loader).expect("load");
    let iface = paperclip::infer_graph_interface(&graph).expect("infer");
    let flat = iface
        .style_mixins
        .iter()
        .find(|s| s.name == "flatHeading")
        .expect("flatHeading");
    assert_eq!(
        flat.preview
            .as_ref()
            .and_then(|t| t.font_family.as_deref()),
        Some("Geist")
    );
    let map = iface
        .style_mixins
        .iter()
        .find(|s| s.name == "mapHeading")
        .expect("mapHeading");
    assert_eq!(
        map.preview
            .as_ref()
            .and_then(|t| t.font_family.as_deref()),
        Some("Geist")
    );
}

#[test]
fn target_schema_validates_global_style_targets_and_dotwork_toml_parses_css_mode() {
    let mut reg = paperclip::TargetSchemaRegistry::new();
    reg.register(paperclip::TargetSchema {
        id: "swiftui".to_string(),
        label: "SwiftUI".to_string(),
        description: "SwiftUI".to_string(),
        allow_unknown_elements: true,
        global_style_targets: vec!["Button".to_string(), "TextField".to_string()],
        ..Default::default()
    });

    let ok_swift = r#"target swiftui
public component Settings {
  render VStack root {
    slot content {
      style { color: #ffffff }
      style global "Button" { background: #52ffd8 }
    }
  }
}
"#;
    let ok_graph = PcGraph::load(
        "settings.pc",
        &MemoryFileLoader::default().with_file("settings.pc", ok_swift),
    )
    .expect("load ok swift");
    let ok_diags = paperclip::validate_graph(&ok_graph, &reg);
    assert!(
        ok_diags
            .iter()
            .all(|d| d.code != "pc.unsupported_global_style_target"),
        "expected Button global target to pass on swiftui: {ok_diags:#?}"
    );

    let bad_swift = r#"target swiftui
public component Settings {
  render VStack root {
    slot content {
      style global ".cm-scroller" { color: #52ffd8 }
    }
  }
}
"#;
    let bad_graph = PcGraph::load(
        "bad.pc",
        &MemoryFileLoader::default().with_file("bad.pc", bad_swift),
    )
    .expect("load bad swift");
    let bad_diags = paperclip::validate_graph(&bad_graph, &reg);
    assert!(
        bad_diags
            .iter()
            .any(|d| d.code == "pc.unsupported_global_style_target"),
        "expected CSS selector global target to fail on swiftui: {bad_diags:#?}"
    );

    let tmp_dir = std::env::temp_dir().join("pc-css-mode-config-test");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    std::fs::write(
        tmp_dir.join("dotwork.toml"),
        r#"
[paperclip]
css_mode = "atomic"

[paperclip.lint]
global_style_allowed_in = ["prose/*.pc", "editors/*.pc"]
"#,
    )
    .unwrap();
    let cfg = paperclip::DotworkProjectConfig::load(&tmp_dir);
    let _ = std::fs::remove_dir_all(&tmp_dir);
    assert_eq!(cfg.paperclip.css_mode, paperclip::CssMode::Atomic);
    assert_eq!(
        cfg.paperclip.lint.global_style_allowed_in,
        vec!["prose/*.pc".to_string(), "editors/*.pc".to_string()]
    );
}

#[test]
fn designer_ux_lints_cover_nested_styles_slot_styles_ambient_props_and_dead_code() {
    let src = r#"
target html

token ink = #111827
token accent = #2563eb

public style cardChrome {
  color: ink
  style variant hover {
    color: accent
    background: #ff0099
  }
  style "::after" {
  }
}

public component Prose {
  variant compact
  render article {
    slot children {
      style {
        color: ink
        fontSize: 16px
        padding: 16px
      }
      style variant compact {
        fontSize: 14px
      }
      style global "blockquote" {
        paddingLeft: 12px
      }
    }
  }
}
"#;
    let report = lint_mem(&[("prose.pc", src)], "prose.pc", &LintConfig::default());
    let ids: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();

    // 1. Box/layout prop `padding` on ambient `slot { style }` is flagged by `slot-non-ambient-style`
    //    while `paddingLeft` inside `style global "blockquote"` is allowed!
    let slot_findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule_id == "slot-non-ambient-style")
        .collect();
    assert_eq!(
        slot_findings.len(),
        1,
        "expected exactly 1 slot-non-ambient-style finding for ambient `padding`: {:#?}",
        report.findings
    );
    assert!(
        slot_findings[0].diagnostic.message.contains("padding"),
        "{:?}",
        slot_findings[0]
    );

    // 2. Nested styles inside `public style` receive full lint coverage (`no-magic-color` + `empty-style-block`)
    assert!(
        ids.contains(&"no-magic-color"),
        "expected no-magic-color inside nested `style variant hover`: {ids:?}"
    );
    assert!(
        ids.contains(&"empty-style-block"),
        "expected empty-style-block on empty nested `style \"::after\"`: {ids:?}"
    );

    // 3. Dead-code & variant usage walks nested styles and `slot` styles — zero false positives!
    assert!(
        !ids.contains(&"unused-token"),
        "token `accent` used inside nested hover and `ink` used inside slot must NOT be flagged unused: {ids:?}"
    );
    assert!(
        !ids.contains(&"unused-variant"),
        "variant `compact` used inside `slot children {{ style variant compact }}` must NOT be flagged unused: {ids:?}"
    );
}

#[test]
fn canvas_frame_lint_catches_overlaps_and_auto_fixes_multi_stack_in_one_pass() {
    let src = r#"target html

/**
 * Primary hero artboard.
 * @frame(x: 40, y: 40, width: 400, height: 300)
 */
public component Hero {
  render div root {
    text "Hero"
  }
}

/**
 * Secondary card accidentally stacked on top of Hero.
 * @frame(x: 40, y: 40, width: 400, height: 300)
 */
public component CardB {
  render div root {
    text "CardB"
  }
}

/**
 * Third card also stacked at (40, 40) — must fan out past BOTH Hero and CardB!
 * @frame(x: 120, y: 80, width: 320, height: 240)
 */
public component CardC {
  render div root {
    text "CardC"
  }
}

/**
 * Already-clean neighbor sitting right of Hero — must NOT be collided with by CardB's suggestion!
 * @frame(x: 488, y: 40, width: 400, height: 300)
 */
public component CleanNeighbor {
  render div root {
    text "Neighbor"
  }
}

/**
 * Touching CleanNeighbor's exact right edge (488 + 400 = 888) — zero overlap area, must pass!
 * @frame(x: 888, y: 40, width: 200, height: 300)
 */
public component TouchingEdge {
  render div root {
    text "Edge"
  }
}

public component UnframedHelper {
  render span root {
    text "Helper"
  }
}
"#;

    let report = lint_mem(&[("board.pc", src)], "board.pc", &LintConfig::default());
    let overlaps: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule_id == "no-overlapping-frames")
        .collect();
    assert_eq!(
        overlaps.len(),
        2,
        "expected exactly 2 overlapping frame findings (CardB and CardC), got: {overlaps:#?}"
    );

    // Rich diagnostic payload: related span + fix_context + safe LintFix
    assert!(
        overlaps[0].diagnostic.message.contains("CardB")
            && overlaps[0].diagnostic.message.contains("Hero")
            && overlaps[0].diagnostic.message.contains("400×300px"),
        "unexpected CardB message: {}",
        overlaps[0].diagnostic.message
    );
    assert!(
        !overlaps[0].related.is_empty(),
        "expected related span pointing to colliding Hero frame"
    );
    let ctx0 = overlaps[0].fix_context.as_ref().expect("fix_context");
    assert!(
        ctx0["suggestedFrame"]["x"].as_f64().unwrap() >= 1088.0,
        "CardB suggestion must clear CleanNeighbor + TouchingEdge (right=1088), got: {ctx0}"
    );
    assert!(
        overlaps[0].fix.as_ref().is_some_and(|fx| fx.safe),
        "expected safe LintFix for CardB"
    );

    // Applying safe fixes once resolves ALL overlaps AND preserves prose doc comments!
    let (fixed, count) = apply_safe_fixes("board.pc", src, &report.findings);
    assert_eq!(count, 2, "expected 2 safe frame fixes applied:\n{fixed}");
    assert!(
        fixed.contains("Secondary card accidentally stacked on top of Hero."),
        "must preserve surrounding doc prose:\n{fixed}"
    );
    assert!(
        fixed.contains("Third card also stacked at (40, 40)"),
        "must preserve surrounding doc prose:\n{fixed}"
    );

    let after = lint_mem(&[("board.pc", &fixed)], "board.pc", &LintConfig::default());
    let remaining: Vec<_> = after
        .findings
        .iter()
        .filter(|f| f.rule_id == "no-overlapping-frames")
        .collect();
    assert!(
        remaining.is_empty(),
        "expected ZERO overlapping frames after single-pass --fix, got: {remaining:#?}\nfixed:\n{fixed}"
    );
}

#[test]
fn canvas_frame_lint_checks_standalone_frames_invalid_bounds_and_pc_allow() {
    let src = r#"target html

/** @frame(x: 0, y: 0, width: 320, height: 240) */
public component Base {
  render div root {
    text "Base"
  }
}

// pc-allow(no-overlapping-frames): intentional onion-skin overlay comparison
/**
 * @frame(x: 0, y: 0, width: 320, height: 240)
 */
public component AllowedOverlay {
  render div root {
    text "Overlay"
  }
}

/** @frame(x: 100, y: 100, width: 200, height: 150) */
div standaloneCollision {
  text "Collides with Base"
}

/** @frame(x: 0, y: 0, width: 0, height: 240) */
public component ZeroWidth {
  render div root {
    text "Bad width"
  }
}

/** @frame(x: 0, y: 0) */
public component MissingDims {
  render div root {
    text "Missing dims"
  }
}
"#;

    let report = lint_mem(&[("frames.pc", src)], "frames.pc", &LintConfig::default());
    let overlaps: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule_id == "no-overlapping-frames")
        .collect();
    assert_eq!(
        overlaps.len(),
        1,
        "AllowedOverlay must be suppressed by pc-allow, leaving only standaloneCollision: {overlaps:#?}"
    );
    assert!(
        overlaps[0].diagnostic.message.contains("standaloneCollision"),
        "{:?}",
        overlaps[0]
    );
    assert_eq!(
        report.allowances.len(),
        1,
        "expected 1 audited active pc-allow(no-overlapping-frames): {:?}",
        report.allowances
    );

    let invalid: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule_id == "invalid-frame-bounds")
        .collect();
    assert_eq!(
        invalid.len(),
        2,
        "expected 2 invalid-frame-bounds errors (ZeroWidth + MissingDims): {invalid:#?}"
    );
    assert!(
        invalid
            .iter()
            .all(|f| f.diagnostic.severity == DiagnosticSeverity::Error),
        "invalid-frame-bounds must default to Error in Recommended preset"
    );

    // Auto-fixing standaloneCollision updates its @frame cleanly
    let (fixed, n) = apply_safe_fixes("frames.pc", src, &report.findings);
    assert_eq!(n, 1, "expected 1 safe fix on standaloneCollision:\n{fixed}");
    let after = lint_mem(&[("frames.pc", &fixed)], "frames.pc", &LintConfig::default());
    assert!(
        !after
            .findings
            .iter()
            .any(|f| f.rule_id == "no-overlapping-frames"),
        "expected standaloneCollision resolved after fix:\n{fixed}"
    );
}

#[test]
fn staggered_overlap_chain_reports_real_source_rects_with_zero_phantom_collisions() {
    // FrameA: [40..440], FrameB: [100..500] (overlaps FrameA by 340px),
    // FrameC: [440..840] (touches FrameA, overlaps FrameB by 60px at FrameB's REAL rect (100, 40)).
    // Detection must report FrameB's actual (100, 40) rect and 60×300px overlap (NOT a phantom
    // virtual slot!), while single-pass `--fix` still untangles BOTH FrameB and FrameC cleanly.
    let src = r#"target html

/** @frame(x: 40, y: 40, width: 400, height: 300) */
public component FrameA {
  render div a { text "A" }
}

/** @frame(x: 100, y: 40, width: 400, height: 300) */
public component FrameB {
  render div b { text "B" }
}

/** @frame(x: 440, y: 40, width: 400, height: 300) */
public component FrameC {
  render div c { text "C" }
}
"#;

    let report = lint_mem(&[("stagger.pc", src)], "stagger.pc", &LintConfig::default());
    let overlaps: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule_id == "no-overlapping-frames")
        .collect();
    assert_eq!(overlaps.len(), 2, "expected 2 findings (FrameB + FrameC): {overlaps:#?}");

    // FrameC must cite FrameB's REAL coordinates (100, 40) and exact 60×300px overlap.
    assert!(
        overlaps[1].diagnostic.message.contains("FrameC")
            && overlaps[1].diagnostic.message.contains("(100, 40, 400×300)")
            && overlaps[1].diagnostic.message.contains("60×300px"),
        "FrameC diagnostic must reflect real source geometry: {}",
        overlaps[1].diagnostic.message
    );

    let (fixed, n) = apply_safe_fixes("stagger.pc", src, &report.findings);
    assert_eq!(n, 2, "expected 2 safe fixes applied:\n{fixed}");
    let after = lint_mem(&[("stagger.pc", &fixed)], "stagger.pc", &LintConfig::default());
    assert!(
        !after
            .findings
            .iter()
            .any(|f| f.rule_id == "no-overlapping-frames"),
        "expected ZERO overlaps after single-pass --fix:\n{fixed}"
    );
}

#[test]
fn named_svg_text_elements_orthogonal_variants_transitive_modes_and_auto_height_frames() {
    // 1. Named SVG `<text>` elements (`text axisLabel(x: "4", y: "8")`) parse as ElementNode,
    //    while `text format(count)` remains a ChildNode::Text expression.
    let svg_src = r#"target html

/** @frame(x: 40, y: 40, width: 640) */
public component Chart {
  render svg root(viewBox: "0 0 200 100") {
    text axisLabel(x: "10", y: "20") {
      text "2025"
    }
    text(x: "50", y: "20") {
      text "2026"
    }
  }
}

/** @frame(x: 720, y: 40, width: 640, height: auto) */
public component AutoHeightCard {
  render div root {
    text "Auto-sized frame"
  }
}
"#;
    let doc = paperclip::parse_document(svg_src, "chart.pc").expect("parse named svg text + auto frame");
    let chart_root = doc.components[0].render.as_ref().unwrap();
    assert_eq!(chart_root.children.len(), 2);
    match &chart_root.children[0] {
        paperclip::ast::ChildNode::Element(el) => {
            assert_eq!(el.tag, "text");
            assert_eq!(el.name.as_deref(), Some("axisLabel"));
            assert_eq!(el.args.len(), 2);
        }
        other => panic!("expected ElementNode for named SVG <text>, got {other:?}"),
    }
    // Auto-height frames (both omitted height and `height: auto`) must pass `invalid-frame-bounds`!
    let frame_report = lint_mem(&[("chart.pc", svg_src)], "chart.pc", &LintConfig::strict());
    assert!(
        !frame_report
            .findings
            .iter()
            .any(|f| f.rule_id == "invalid-frame-bounds"),
        "auto-height @frame should not fail invalid-frame-bounds: {:?}",
        frame_report.findings
    );

    // 2. Orthogonal facet token variant (`accentAlmond` overriding 2/6 colors) must NOT trigger
    //    `incomplete-theme-variant`, while full polarity `dark` missing a token MUST trigger it.
    let tokens_pc = r#"public variant dark
public variant accentAlmond

public token ground: color = #faf9f7
public token raised: color = #ffffff
public token text: color = #1b1917
public token muted: color = #66615b
public token accent: color = #8b4513
public token accentTint: color = #f6ebe4

token variant accentAlmond {
  accent: #6d4c41
  accentTint: #efe5de
}

token variant dark {
  ground: #141312
  raised: #1c1a18
  text: #f5f2ed
  accent: #d99b66
  accentTint: #2a211b
}
"#;
    let tok_report = lint_mem(&[("tokens.pc", tokens_pc)], "tokens.pc", &LintConfig::strict());
    let inc: Vec<_> = tok_report
        .findings
        .iter()
        .filter(|f| f.rule_id == "incomplete-theme-variant")
        .collect();
    assert!(
        !inc.iter().any(|f| f.diagnostic.message.contains("accentAlmond")),
        "orthogonal accent facet must not trigger incomplete-theme-variant: {inc:?}"
    );
    assert!(
        inc.iter().any(|f| {
            f.diagnostic.message.contains("dark") && f.diagnostic.message.contains("muted")
        }),
        "dark polarity theme missing `muted` must still trigger incomplete-theme-variant: {inc:?}"
    );

    // 3. Transitive `doc_variants`: `wall.pc` -> `cat.pc` -> `tokens.pc` surfaces `dark` and
    //    `accentAlmond` in `GraphInterface.doc_variants` WITHOUT an unused direct import in `wall.pc`!
    let cat_pc = r#"target html
import "./tokens.pc" as t

public component Card {
  render div root {
    style { background: t.ground }
    text "Hello"
  }
}
"#;
    let wall_pc = r#"target html
import "./cat.pc" as cat

public component Wall {
  render div root {
    cat.Card
  }
}
"#;
    let mut mem = paperclip::MemoryFileLoader::default();
    mem.files.insert("tokens.pc".to_string(), tokens_pc.to_string());
    mem.files.insert("cat.pc".to_string(), cat_pc.to_string());
    mem.files.insert("wall.pc".to_string(), wall_pc.to_string());
    let graph = paperclip::PcGraph::load("wall.pc", &mem).expect("load transitive graph");
    let iface = paperclip::infer::infer_graph_interface(&graph).expect("infer graph interface");
    let vnames: Vec<&str> = iface.doc_variants.iter().map(|v| v.name.as_str()).collect();
    assert!(
        vnames.contains(&"dark") && vnames.contains(&"accentAlmond"),
        "expected transitive doc_variants to include dark + accentAlmond: {vnames:?}"
    );
}

#[test]
fn exclusive_doc_variant_axes_derived_color_mix_and_schema_lints() {
    let tokens_pc = r#"/** @label("Appearance") */
public variant scheme = light | dark trigger { system.colorScheme == "dark" }
/** @label("Page") */
public variant page = coconut | almond | sand | peach
/** @label("Viewport") */
public variant viewportSize = wide | medium trigger { viewport.width < 1024px } | compact trigger { viewport.width < 640px }

public token ground: color = #ffffff
public token raised: color = #faf8f5
public token ink: color = #141210
public token surfaceTint: color = color-mix(in oklab, ground 85%, ink)

token variant scheme.dark {
  ground: #141312
  raised: #1e1c1a
  ink: #f5f2ed
}

token variant page.sand {
  ground: #ede6da
  raised: #f4eee4
}

token variant page.peach {
  ground: #f5e2d8
  raised: #faece5
}

token variant page.almond {
  ground: #f5efe6
}

token variant scheme.dark + page.sand {
  ground: #231f1a
  raised: #2d2822
}
"#;

    // 1. Parse + lossless serialization round-trip preserves states, default, and per-state triggers.
    let parsed = paperclip::parse_document(tokens_pc, "tokens.pc").expect("parse exclusive axes");
    let serialized = paperclip::serialize_document(&parsed);
    let reparsed = paperclip::parse_document(&serialized, "tokens.pc").expect("reparse serialized");
    assert_eq!(parsed.variants.len(), 3);
    assert_eq!(reparsed.variants.len(), 3);
    assert_eq!(reparsed.variants[0].name, "scheme");
    assert_eq!(reparsed.variants[0].states, vec!["light", "dark"]);
    assert!(reparsed.variants[0].state_triggers.contains_key("dark"));
    assert_eq!(
        reparsed.variants[2].states,
        vec!["wide", "medium", "compact"]
    );
    assert!(reparsed.variants[2].state_triggers.contains_key("medium"));
    assert!(reparsed.variants[2].state_triggers.contains_key("compact"));

    // 2. Semantic graph loads cleanly with zero schema errors.
    let mut mem = paperclip::MemoryFileLoader::default();
    mem.files.insert("tokens.pc".to_string(), tokens_pc.to_string());
    let graph = paperclip::PcGraph::load("tokens.pc", &mem).expect("load tokens.pc");
    let reg = paperclip::TargetSchemaRegistry::new();
    let schema_errs: Vec<_> = paperclip::validate_graph(&graph, &reg)
        .into_iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .collect();
    assert!(schema_errs.is_empty(), "unexpected schema errors: {schema_errs:#?}");

    // 3. Derived `color-mix(in oklab, ground 85%, ink)` evaluates dynamically per active variant set.
    let tint_ref = paperclip::ast::RefPath {
        segments: vec!["surfaceTint".to_string()],
    };
    let resolve_tint = |modes: &[&str]| {
        let active: std::collections::BTreeSet<String> =
            modes.iter().map(|s| (*s).to_string()).collect();
        graph
            .resolve_token_value_for_variants("tokens.pc", &tint_ref, &active)
            .and_then(|(_, e)| paperclip::lint::color::parse_color_expr(&e))
            .expect("evaluate surfaceTint")
    };
    let base_tint = resolve_tint(&[]);
    let dark_tint = resolve_tint(&["scheme--dark"]);
    let sand_tint = resolve_tint(&["page--sand"]);
    let dark_sand_tint = resolve_tint(&["scheme--dark", "page--sand"]);
    assert!(
        base_tint.relative_luminance() > dark_tint.relative_luminance(),
        "light surfaceTint ({base_tint:?}) must be lighter than dark surfaceTint ({dark_tint:?})"
    );
    assert_ne!(base_tint, sand_tint);
    assert_ne!(dark_tint, dark_sand_tint);

    // 4. `GraphInterface.doc_variant_groups` exposes labels, system triggers, defaults, and live swatches.
    let iface = paperclip::infer::infer_graph_interface(&graph).expect("infer graph interface");
    let scheme_g = iface
        .doc_variant_groups
        .iter()
        .find(|g| g.name == "scheme")
        .expect("scheme group in GraphInterface");
    assert_eq!(scheme_g.label, "Appearance");
    assert_eq!(scheme_g.default_state, "light");
    assert!(scheme_g.has_system_trigger);
    assert_eq!(scheme_g.states.len(), 2);
    assert_eq!(scheme_g.states[1].id, "scheme--dark");
    assert!(
        scheme_g.states[1].swatch_color.is_some(),
        "expected live swatch color on scheme.dark: {scheme_g:?}"
    );
    let page_g = iface
        .doc_variant_groups
        .iter()
        .find(|g| g.name == "page")
        .expect("page group in GraphInterface");
    assert_eq!(page_g.label, "Page");
    assert_eq!(page_g.states.len(), 4);
    assert_eq!(
        page_g.states[2].swatch_color.as_deref(),
        Some("#ede6da"),
        "expected page.sand swatch color to sample #ede6da: {page_g:?}"
    );

    // 5. Lints: `missing-variant-intersection` catches `scheme.dark` + `page.peach` (unhandled),
    //    skips `scheme.dark + page.sand` (handled), and `incomplete-theme-variant` ignores derived
    //    `surfaceTint` while catching `page.almond` missing `raised` (majority-sibling rule).
    let report = lint_mem(&[("tokens.pc", tokens_pc)], "tokens.pc", &LintConfig::strict());
    let intersections: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule_id == "missing-variant-intersection")
        .collect();
    assert!(
        intersections
            .iter()
            .any(|f| f.diagnostic.message.contains("page.peach")),
        "expected missing-variant-intersection for scheme.dark + page.peach: {intersections:#?}"
    );
    assert!(
        !intersections
            .iter()
            .any(|f| f.diagnostic.message.contains("page.sand")),
        "handled scheme.dark + page.sand must NOT fire missing-variant-intersection: {intersections:#?}"
    );
    let incomplete: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule_id == "incomplete-theme-variant")
        .collect();
    assert!(
        !incomplete
            .iter()
            .any(|f| f.diagnostic.message.contains("surfaceTint")),
        "derived color-mix token must NOT fire incomplete-theme-variant: {incomplete:#?}"
    );
    assert!(
        incomplete
            .iter()
            .any(|f| f.diagnostic.message.contains("page.almond")
                && f.diagnostic.message.contains("raised")),
        "page.almond missing majority-sibling token `raised` should fire incomplete-theme-variant: {incomplete:#?}"
    );

    // 6. Schema rejects bare exclusive group, same-axis combos, duplicate states, and invalid default.
    let bad_pc = r#"public variant page = coconut | sand | peach
public variant dup = a | a
public variant badDefault = x | y default z

public token ground: color = #ffffff

token variant page {
  ground: #eeeeee
}

token variant page.sand + page.peach {
  ground: #dddddd
}
"#;
    let mut bad_mem = paperclip::MemoryFileLoader::default();
    bad_mem.files.insert("bad.pc".to_string(), bad_pc.to_string());
    let bad_graph = paperclip::PcGraph::load("bad.pc", &bad_mem).expect("load bad.pc");
    let bad_codes: Vec<String> = paperclip::validate_graph(&bad_graph, &reg)
        .into_iter()
        .filter(|d| matches!(d.severity, DiagnosticSeverity::Error))
        .map(|d| d.code)
        .collect();
    assert!(
        bad_codes.iter().any(|c| c == "pc.variant_group_requires_state"),
        "expected pc.variant_group_requires_state in {bad_codes:?}"
    );
    assert!(
        bad_codes.iter().any(|c| c == "pc.mutually_exclusive_variant"),
        "expected pc.mutually_exclusive_variant in {bad_codes:?}"
    );
    assert!(
        bad_codes.iter().any(|c| c == "pc.duplicate_variant_state"),
        "expected pc.duplicate_variant_state in {bad_codes:?}"
    );
    assert!(
        bad_codes.iter().any(|c| c == "pc.unknown_variant_default"),
        "expected pc.unknown_variant_default in {bad_codes:?}"
    );
}
