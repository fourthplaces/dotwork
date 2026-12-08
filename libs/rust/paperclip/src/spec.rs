//! Programmatically generated compact Paperclip v2 (`.pc`) language & idiom card (`llms.txt`).
//!
//! Derived directly from `paperclip`'s real AST, semantic graph, validator, evaluator, and
//! [`TargetSchemaRegistry`] definitions so the reference card cannot drift from the compiler.

use std::fmt::Write as _;

use crate::eval::BUILTIN_EVAL_FUNCTIONS;
use crate::schema::{DiagnosticAltitude, TargetSchemaRegistry, COMMON_INSTANCE_ARGS};

/// Conservative upper budget for the base language card (~1,500 tokens / 6 KiB).
pub const LANGUAGE_CARD_MAX_BYTES: usize = 6_144;
pub const LANGUAGE_CARD_MAX_TOKENS: usize = 1_500;

/// Top-level declaration forms recognized by `paperclip::parser`.
const TOP_LEVEL_DECLS: &[(&str, &str)] = &[
    ("target <id>", "Engine target (omit in token files -> `any`; defaults to `html` with components/frames)"),
    ("import \"./file.pc\" as alias", "Import `public` types, tokens, variants, styles, triggers, transitions, or components"),
    ("[public] type Name = <TypeExpr>", "Portable TS-lite record, literal/discriminated union, optional, or alias"),
    ("[public] token name[: type] = <expr>", "Design token (color, measurement, string, number, list, map, or ref)"),
    ("[public] font Name { src|url, weight?, display? }", "Target-agnostic font declaration (valid in TokenFiles)"),
    ("[public] namespace ns { ... }", "Nested scope for types, tokens, fonts, variants, styles, triggers, transitions"),
    ("[public] variant mode [trigger { ... }]", "Document-level theme/responsive mode flag"),
    ("token variant mode { tok: <expr> }", "Override base token values when document variant(s) are active"),
    ("[public] style name [extends a, b] { k: v }", "Reusable explicit style mixin (zero implicit cascade)"),
    ("[public] trigger name { ... }", "Reusable named trigger predicate(s)"),
    ("[public] transition name { ... }", "Reusable transition preset (duration, easing, spring)"),
    ("[public] component Name { ... }", "Component with scripts, props, variants, transitions, blends, `render`"),
    ("<Tag> [name](args) { ... }", "Top-level artboard frame on the canvas"),
];

/// Component-body directives recognized by `paperclip::parser`.
const COMPONENT_DIRECTIVES: &[(&str, &str)] = &[
    ("script(src: \"./mod.ts\", target: \"react\")", "Attach host code module"),
    ("prop name[?][: TypeExpr] [= default] [{ ... }]", "Typed prop (`string|int|number|bool|color|length|angle|percent|insets|vec2|vec3|seed|asset`, record, union)"),
    ("prop namespace ns { prop ... }", "Grouped prop namespace (`ns.prop`)"),
    ("variant name [trigger { ... }]", "Boolean state flag with CSS/media or prop-narrowing trigger (`layout.display == \"grid\"`, `border`)"),
    ("variant group = a | b | c [trigger { ... }]", "Exclusive variant group (first state is default)"),
    ("transition a <-> b [on trig] { duration: 0.3s }", "State transition (`->` one-way, `<->` bidirectional)"),
    ("blend driver { 0: idle, 1: active }", "Continuous driver-scrubbed state blend"),
    ("render <Tag> [name](args) { ... }", "Render tree (`text`, `slot`, `insert`, `style [\"::pseudo\"]`, `override`)"),
];

/// Compiler diagnostic altitudes in `paperclip::schema::validate_graph`.
const DIAGNOSTIC_ALTITUDES: &[(DiagnosticAltitude, &str)] = &[
    (DiagnosticAltitude::Syntax, "Parse/grammar errors"),
    (DiagnosticAltitude::Target, "Token-file purity, unknown targets, cross-target mismatches"),
    (DiagnosticAltitude::Graph, "Unresolved imports/types/tokens/mixins/components, cycles"),
    (DiagnosticAltitude::Component, "Duplicate decls, type/prop/slot/variant/override errors"),
    (DiagnosticAltitude::Style, "Undeclared variant names in `style variant ...`"),
    (DiagnosticAltitude::Lint, "Unused imports/tokens/components, hardcoded literals matching tokens"),
];

/// Minimal valid tokens + component example compiled in `spec::tests` to guarantee zero drift.
pub const CANONICAL_TOKENS_EXAMPLE: &str = "\
public token surface = #141820
public token ink = #f4f6fb
public token accent = #52ffd8
public token space04 = 16px
public variant light
token variant light {
  surface: #ffffff
  ink: #111318
}
";

pub const CANONICAL_COMPONENT_EXAMPLE: &str = "\
target html
import \"./tokens.pc\" as t

public type Border = { width: length, color: color }

public style cardBase {
  background: t.surface
  color: t.ink
  padding: t.space04
  borderRadius: 12px
}

/** Primary card. @frame(x: 0, y: 0, width: 320, height: 180) */
public component ActionCard {
  prop title: string = \"Ready\"
  /** @group(\"Stroke\") */
  prop border?: Border
  variant hovered trigger { \":hover\" }
  variant hasBorder trigger { border }
  variant tone = neutral | accent

  render article root {
    style extends cardBase { display: flex; flexDirection: column; gap: 8px }
    style variant hasBorder { borderWidth: border.width; borderColor: border.color }
    style variant hovered { borderColor: t.accent }
    style variant accent + hovered { background: tint(t.accent, 0.12) }
    h2 heading { text title }
    slot children { p { text \"Default body\" } }
  }
}

public component Demo {
  render div frame {
    ActionCard(title: \"Launch\", tone: \"accent\", border: { width: 1px, color: t.accent }) {
      override heading { style { color: t.accent } }
      insert children { span { text \"All systems nominal\" } }
    }
  }
}
";

/// Estimate LLM token count conservatively (`max(bytes / 4, whitespace_words * 4 / 3)`).
pub fn estimate_token_count(text: &str) -> usize {
    let by_bytes = text.len().div_ceil(4);
    let words = text.split_whitespace().count();
    let by_words = (words * 4).div_ceil(3);
    by_bytes.max(by_words)
}

/// Generate the canonical, target-agnostic Paperclip v2 (`.pc`) language & idiom card.
///
/// Designed to stay compact (< 1,500 tokens / ~6 KiB) while giving AI agents and humans the
/// exact grammar, semantics, built-in helpers, and idioms checked by the compiler.
pub fn render_language_card() -> String {
    let mut out = String::with_capacity(4_800);

    out.push_str("# Paperclip v2 (`.pc`) Language Card\n\n");
    out.push_str(
        "> Auto-generated from `paperclip` compiler definitions (`pc-spec`). Zero implicit CSS cascade; target-agnostic AST with pluggable `TargetSchema` validation.\n\n",
    );

    out.push_str("## 1. File Roles (`Document::classify_kind`)\n");
    out.push_str("- **TokenFile** (no `target`, no components/frames): pure `type`, `token`, `font`, `namespace`, trigger-free `variant`, `token variant` — shareable across ALL targets.\n");
    out.push_str("- **StyleLibrary** (`target <id>`, no components/frames): `public style` mixins & `public trigger`s for one target.\n");
    out.push_str("- **Canvas** (`target <id>`, components/frames): renderable UI/scene definitions.\n\n");

    out.push_str("## 2. Top-Level Declarations\n");
    for (syntax, desc) in TOP_LEVEL_DECLS {
        let _ = writeln!(out, "- `{syntax}` — {desc}.");
    }
    out.push('\n');

    out.push_str("## 3. Component Anatomy & Inspector Docco\n");
    for (syntax, desc) in COMPONENT_DIRECTIVES {
        let _ = writeln!(out, "- `{syntax}` — {desc}.");
    }
    out.push_str("- **DNF variants**: `style variant a + b, c [extends m] { ... }` (`+` = AND, `,` = OR).\n");
    out.push_str("- **Slots & overrides**: `slot name { fallback }`, `insert name { ... }`, `override a.b { style { ... } text \"...\" }`.\n");
    out.push_str("- **Inspector docco (`/** ... */`)**: `@control`, `@min`, `@max`, `@step`, `@sweet`, `@range`, `@unit`, `@row(\"id\")`, `@group(\"Name\")`, `@role`, `@hidden`.\n");
    let _ = writeln!(
        out,
        "- **Common instance args**: `{}`.\n",
        COMMON_INSTANCE_ARGS.join("`, `")
    );

    out.push_str("## 4. Expressions, Tokens & Built-ins\n");
    out.push_str("- **Token refs**: bare qualified refs `t.accent` (legacy `var(t.accent)` also accepted).\n");
    out.push_str("- **Literals**: `#rgb`/`#rrggbb`/`#rrggbbaa`, units (`12px`, `0.4s`, `45deg`, `100%`), ranges `25..80`, strings, bools, lists `[a, b]`, maps `{ k: v }`.\n");
    let fn_sigs: Vec<&str> = BUILTIN_EVAL_FUNCTIONS.iter().map(|(sig, _)| *sig).collect();
    let _ = writeln!(out, "- **Built-ins**: `{}`.\n", fn_sigs.join("`, `"));

    out.push_str("## 5. Canonical Example\n");
    out.push_str("```pc\n// tokens.pc (TokenFile — no target)\n");
    out.push_str(CANONICAL_TOKENS_EXAMPLE);
    out.push_str("```\n\n```pc\n// card.pc (Canvas)\n");
    out.push_str(CANONICAL_COMPONENT_EXAMPLE);
    out.push_str("```\n\n");

    out.push_str("## 6. Validation Altitudes & Pitfalls\n");
    for (alt, desc) in DIAGNOSTIC_ALTITUDES {
        let _ = writeln!(out, "- **{alt:?}**: {desc}.");
    }
    out.push_str("- Mark cross-file types/tokens/styles/triggers/components `public`.\n");
    out.push_str("- No `style`/`trigger` in untargeted TokenFiles; no cross-target `extends`.\n");
    out.push_str("- Quote CSS triggers (`\":hover\"`, `\"@media ...\"`); `override` requires named descendants (`h2 heading`).\n");

    out
}

/// Render [`render_language_card`] plus a concise summary of every registered [`TargetSchema`].
pub fn render_language_card_with_schemas(registry: &TargetSchemaRegistry) -> String {
    let mut out = render_language_card();
    let schemas = registry.list();
    if schemas.is_empty() {
        return out;
    }
    out.push_str("\n## 7. Registered Targets\n");
    for s in schemas {
        let elems: Vec<&str> = s.elements.iter().take(12).map(|e| e.tag.as_str()).collect();
        let trigs: Vec<&str> = s.triggers.iter().take(6).map(|t| t.example.as_str()).collect();
        let _ = writeln!(out, "- **`target {}`** ({}): {}", s.id, s.label, s.description);
        if !elems.is_empty() {
            let suffix = if s.elements.len() > 12 { ", ..." } else { "" };
            let _ = writeln!(out, "  - Elements: `{}`{suffix}", elems.join("`, `"));
        }
        if !trigs.is_empty() {
            let _ = writeln!(out, "  - Triggers: `{}`", trigs.join("`, `"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_document;
    use crate::schema::{validate_graph, DiagnosticSeverity, ElementSchema, TargetSchema};
    use crate::semantic::{MemoryFileLoader, PcGraph};

    #[test]
    fn language_card_fits_budget_and_canonical_examples_validate_cleanly() {
        let card = render_language_card();
        assert!(
            card.len() <= LANGUAGE_CARD_MAX_BYTES,
            "language card too large: {} bytes (max {})",
            card.len(),
            LANGUAGE_CARD_MAX_BYTES
        );
        let tokens = estimate_token_count(&card);
        assert!(
            tokens < LANGUAGE_CARD_MAX_TOKENS,
            "language card exceeds token budget: ~{tokens} tokens (max {LANGUAGE_CARD_MAX_TOKENS})"
        );

        // Both embedded canonical examples must parse and validate with zero errors!
        let _ = parse_document(CANONICAL_TOKENS_EXAMPLE, "tokens.pc").expect("parse tokens example");
        let _ = parse_document(CANONICAL_COMPONENT_EXAMPLE, "card.pc").expect("parse card example");

        let mem = MemoryFileLoader::default()
            .with_file("tokens.pc", CANONICAL_TOKENS_EXAMPLE)
            .with_file("card.pc", CANONICAL_COMPONENT_EXAMPLE);
        let graph = PcGraph::load("card.pc", &mem).expect("load canonical example graph");
        let mut reg = TargetSchemaRegistry::new();
        reg.register(TargetSchema {
            id: "html".to_string(),
            label: "HTML".to_string(),
            description: "HTML test target".to_string(),
            allow_unknown_elements: true,
            supports_child_mounts: true,
            elements: vec![
                ElementSchema::new("div", "Container", &[], false),
                ElementSchema::new("article", "Card", &[], false),
                ElementSchema::new("h2", "Heading", &[], false),
                ElementSchema::new("p", "Paragraph", &[], false),
                ElementSchema::new("span", "Inline", &[], false),
            ],
            triggers: vec![],
            reserved_props: vec![],
            ..Default::default()
        });
        let diags = validate_graph(&graph, &reg);
        let errors: Vec<_> = diags
            .iter()
            .filter(|d| d.severity == DiagnosticSeverity::Error)
            .collect();
        assert!(errors.is_empty(), "canonical example had validation errors: {errors:?}");
    }
}
