//! First-party native platform linters (`SwiftUiLinter` for `target swiftui` and
//! `ComposeLinter` for `target compose`) implementing [`paperclip::TargetLinter`].
//!
//! Brings iOS SwiftUI and Android Jetpack Compose accessibility and ergonomics guardrails
//! (`native-target-size`, `native-a11y-label`, `native-min-font-size`) to parity with
//! `paperclip-html::HtmlLinter`.

use paperclip::{
    ChildNode, ElementNode, Expr, LintContext, LintFix, RawLintFinding, RuleCategory, TargetLinter,
};
use serde_json::json;

/// First-party target linter for Apple SwiftUI (`target swiftui`).
#[derive(Debug, Default, Clone, Copy)]
pub struct SwiftUiLinter;

/// First-party target linter for Android Jetpack Compose (`target compose`).
#[derive(Debug, Default, Clone, Copy)]
pub struct ComposeLinter;

#[derive(Clone, Copy)]
struct NativePlatformRules {
    target_id: &'static str,
    platform_label: &'static str,
    min_touch_pt: f64,
    unit: &'static str,
    interactive_tags: &'static [&'static str],
    icon_control_tags: &'static [&'static str],
    label_args: &'static [&'static str],
    text_tags: &'static [&'static str],
}

const SWIFTUI_RULES: NativePlatformRules = NativePlatformRules {
    target_id: "swiftui",
    platform_label: "SwiftUI (iOS/macOS)",
    min_touch_pt: 44.0,
    unit: "pt",
    interactive_tags: &["Button", "Toggle", "Slider", "Picker", "Link"],
    icon_control_tags: &["Button"],
    label_args: &["label", "title", "accessibilityLabel", "accessibilityHint"],
    text_tags: &["Text", "Label"],
};

const COMPOSE_RULES: NativePlatformRules = NativePlatformRules {
    target_id: "compose",
    platform_label: "Jetpack Compose (Android)",
    min_touch_pt: 48.0,
    unit: "dp",
    interactive_tags: &["Button", "IconButton", "Switch", "Checkbox", "Slider"],
    icon_control_tags: &["Button", "IconButton"],
    label_args: &["contentDescription", "label", "title", "text"],
    text_tags: &["Text"],
};

impl TargetLinter for SwiftUiLinter {
    fn target_id(&self) -> &str {
        SWIFTUI_RULES.target_id
    }

    fn lint(&self, ctx: &LintContext<'_>, out: &mut Vec<RawLintFinding>) {
        lint_native_target(ctx, SWIFTUI_RULES, out);
    }
}

impl TargetLinter for ComposeLinter {
    fn target_id(&self) -> &str {
        COMPOSE_RULES.target_id
    }

    fn lint(&self, ctx: &LintContext<'_>, out: &mut Vec<RawLintFinding>) {
        lint_native_target(ctx, COMPOSE_RULES, out);
    }
}

fn lint_native_target(
    ctx: &LintContext<'_>,
    rules: NativePlatformRules,
    out: &mut Vec<RawLintFinding>,
) {
    for (file_id, doc) in &ctx.graph.documents {
        if doc.effective_target() != rules.target_id {
            continue;
        }
        for comp in &doc.components {
            if let Some(ref root) = comp.render {
                walk_element(file_id, root, rules, out);
            }
        }
        for frame in &doc.frames {
            walk_element(file_id, frame, rules, out);
        }
    }
}

fn walk_element(
    file: &str,
    el: &ElementNode,
    rules: NativePlatformRules,
    out: &mut Vec<RawLintFinding>,
) {
    let is_interactive = rules.interactive_tags.contains(&el.tag.as_str());

    // 1. `native-target-size`: explicit small width/height on interactive native controls.
    if is_interactive {
        for style in &el.styles {
            for decl in &style.declarations {
                let key = decl.name.as_str();
                if matches!(key, "width" | "height" | "minWidth" | "minHeight") {
                    if let Some(val) = numeric_dimension(&decl.value) {
                        if val > 0.0 && val < rules.min_touch_pt {
                            let target_val = format_dimension_expr(&decl.value);
                            let min_px = format!("{:.0}px", rules.min_touch_pt);
                            out.push(RawLintFinding {
                                rule_id: "native-target-size",
                                category: RuleCategory::Architecture,
                                file: file.to_string(),
                                line: decl.span.line,
                                col: decl.span.col,
                                message: format!(
                                    "`{}` sets `{key}: {val:.0}{}` which is below the {} minimum touch target ({:.0}{}).",
                                    el.tag, rules.unit, rules.platform_label, rules.min_touch_pt, rules.unit
                                ),
                                hint: Some(format!(
                                    "Increase `{key}` (or `minWidth`/`minHeight`) to at least {:.0}px for comfortable touch ergonomics.",
                                    rules.min_touch_pt
                                )),
                                related: Vec::new(),
                                fix: target_val.map(|tv| LintFix {
                                    title: format!("Raise `{key}` to `{min_px}`"),
                                    file: file.to_string(),
                                    start: 0,
                                    end: 0,
                                    line: decl.span.line,
                                    col: decl.span.col,
                                    target_text: Some(format!("{key}: {tv}")),
                                    replacement: format!("{key}: {min_px}"),
                                    safe: true,
                                }),
                                fix_context: Some(json!({
                                    "tag": el.tag,
                                    "property": key,
                                    "value": val,
                                    "minimum": rules.min_touch_pt,
                                    "unit": rules.unit,
                                })),
                            });
                        }
                    }
                }
            }
        }
    }

    // 2. `native-a11y-label`: icon-only interactive controls without accessible label.
    if rules.icon_control_tags.contains(&el.tag.as_str()) {
        let has_label_arg = el
            .args
            .iter()
            .any(|(name, _)| rules.label_args.contains(&name.as_str()));
        let has_text_descendant = subtree_has_text_or_slot(&el.children, rules.text_tags);
        if !has_label_arg && !has_text_descendant {
            let preferred_attr = rules.label_args[0];
            out.push(RawLintFinding {
                rule_id: "native-a11y-label",
                category: RuleCategory::Architecture,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                message: format!(
                    "Interactive `{}` has no visible `Text` child and no `{preferred_attr}` accessibility label.",
                    el.tag
                ),
                hint: Some(format!(
                    "Add `{preferred_attr}: \"...\"` on `{}` or include a `Text` / `slot` label for screen readers.",
                    el.tag
                )),
                related: Vec::new(),
                fix: None,
                fix_context: Some(json!({
                    "tag": el.tag,
                    "suggestedArg": preferred_attr,
                })),
            });
        }
    }

    // 3. `native-min-font-size`: explicit fontSize < 11pt/11sp impairs legibility.
    for style in &el.styles {
        for decl in &style.declarations {
            if matches!(decl.name.as_str(), "fontSize" | "font-size") {
                if let Some(val) = numeric_dimension(&decl.value) {
                    if val > 0.0 && val < 11.0 {
                        let prop_name = decl.name.as_str();
                        let target_val = format_dimension_expr(&decl.value);
                        out.push(RawLintFinding {
                            rule_id: "native-min-font-size",
                            category: RuleCategory::Architecture,
                            file: file.to_string(),
                            line: decl.span.line,
                            col: decl.span.col,
                            message: format!(
                                "`{}` uses `fontSize: {val:.0}{}`, which is below the 11{} legibility floor on {}.",
                                el.tag, rules.unit, rules.unit, rules.platform_label
                            ),
                            hint: Some(
                                "Use at least `11px` (or a semantic `textStyle` token like `caption` / `footnote`)."
                                    .to_string(),
                            ),
                            related: Vec::new(),
                            fix: target_val.map(|tv| LintFix {
                                title: format!("Raise `{prop_name}` to `11px`"),
                                file: file.to_string(),
                                start: 0,
                                end: 0,
                                line: decl.span.line,
                                col: decl.span.col,
                                target_text: Some(format!("{prop_name}: {tv}")),
                                replacement: format!("{prop_name}: 11px"),
                                safe: true,
                            }),
                            fix_context: Some(json!({
                                "tag": el.tag,
                                "fontSize": val,
                                "minimum": 11.0,
                            })),
                        });
                    }
                }
            }
        }
    }

    // Recurse into child elements and slot fallbacks.
    for child in &el.children {
        match child {
            ChildNode::Element(sub) => walk_element(file, sub, rules, out),
            ChildNode::Slot { children: fallback, .. }
            | ChildNode::Insert { children: fallback, .. } => {
                for f in fallback {
                    if let ChildNode::Element(sub) = f {
                        walk_element(file, sub, rules, out);
                    }
                }
            }
            _ => {}
        }
    }
}

fn subtree_has_text_or_slot(children: &[ChildNode], text_tags: &[&str]) -> bool {
    for child in children {
        match child {
            ChildNode::Text { .. } | ChildNode::Slot { .. } => return true,
            ChildNode::Element(sub) => {
                if text_tags.contains(&sub.tag.as_str())
                    || subtree_has_text_or_slot(&sub.children, text_tags)
                {
                    return true;
                }
            }
            ChildNode::Insert { children: nested, .. } => {
                if subtree_has_text_or_slot(nested, text_tags) {
                    return true;
                }
            }
        }
    }
    false
}

fn numeric_dimension(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::Measurement { value, unit } if matches!(unit.as_str(), "px" | "pt" | "dp" | "sp") => {
            Some(*value)
        }
        Expr::Number(n) => Some(*n),
        _ => None,
    }
}

fn format_dimension_expr(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Measurement { value, unit } => {
            if value.fract() == 0.0 {
                Some(format!("{:.0}{unit}", value))
            } else {
                Some(format!("{value}{unit}"))
            }
        }
        Expr::Number(n) => {
            if n.fract() == 0.0 {
                Some(format!("{:.0}", n))
            } else {
                Some(format!("{n}"))
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compose_schema, swiftui_schema};
    use paperclip::{
        validate_graph_with_lint, LintConfig, LintPreset, LinterRegistry, MemoryFileLoader,
        PcGraph, TargetSchemaRegistry,
    };

    #[test]
    fn swiftui_linter_flags_small_touch_target_and_unlabeled_icon_button() {
        let src = "\
target swiftui

public component TinyIconBtn {
  render Button root {
    style {
      width: 28px
      height: 28px
    }
    Image(systemName: \"xmark\") {
      style { fontSize: 9px }
    }
  }
}
";
        let loader = MemoryFileLoader::default().with_file("btn.pc", src);
        let graph = PcGraph::load("btn.pc", &loader).expect("load");
        let mut schemas = TargetSchemaRegistry::new();
        schemas.register(swiftui_schema());
        let mut linters = LinterRegistry::new();
        linters.register(SwiftUiLinter);
        let mut cfg = LintConfig::default();
        cfg.preset = LintPreset::Strict;

        let report = validate_graph_with_lint(&graph, &schemas, &linters, &cfg);
        let ids: Vec<&str> = report.lint.findings.iter().map(|f| f.rule_id.as_str()).collect();
        assert!(ids.contains(&"native-target-size"), "got: {ids:?}");
        assert!(ids.contains(&"native-a11y-label"), "got: {ids:?}");
        assert!(ids.contains(&"native-min-font-size"), "got: {ids:?}");
    }

    #[test]
    fn compose_linter_passes_accessible_button_cleanly() {
        let src = "\
target compose

public component GoodBtn {
  prop label: string = \"Save\"
  render Button root {
    style {
      minHeight: 48px
    }
    Text {
      style { fontSize: 14px }
      text label
    }
  }
}
";
        let loader = MemoryFileLoader::default().with_file("btn.pc", src);
        let graph = PcGraph::load("btn.pc", &loader).expect("load");
        let mut schemas = TargetSchemaRegistry::new();
        schemas.register(compose_schema());
        let mut linters = LinterRegistry::new();
        linters.register(ComposeLinter);

        let report = validate_graph_with_lint(&graph, &schemas, &linters, &LintConfig::default());
        let native_issues: Vec<_> = report
            .lint
            .findings
            .iter()
            .filter(|f| f.rule_id.starts_with("native-"))
            .collect();
        assert!(native_issues.is_empty(), "unexpected native issues: {native_issues:?}");
    }
}
