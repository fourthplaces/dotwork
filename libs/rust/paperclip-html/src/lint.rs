//! `paperclip-html` strict CSS, Defensive CSS, parent↔child layout, and HTML/A11y linter.
//!
//! Implements [`paperclip::TargetLinter`] for `target html` so `paperclip` core remains 100%
//! target-agnostic while every CLI/LSP/MCP/Studio consumer gets deep HTML/CSS static analysis.

use std::collections::{BTreeMap, BTreeSet};

use paperclip::lint::{
    canonical_prop_key, extract_px, matches_any_glob, parse_color_expr, DiagnosticSpan,
    LintContext, LintFix, RawLintFinding, ResolvedStyleView, RuleCategory, TargetLinter,
};
use paperclip::serialize::format_expr;
use paperclip::{
    damerau_levenshtein, ChildNode, ComponentDecl, Decl, ElementNode, Expr, PcGraph, Span,
    StyleBlock, VariantKind,
};
use serde_json::json;

/// Target-specific linter for `target html` Paperclip documents.
#[derive(Debug, Default, Clone, Copy)]
pub struct HtmlLinter;

impl TargetLinter for HtmlLinter {
    fn target_id(&self) -> &str {
        "html"
    }

    fn lint(&self, ctx: &LintContext<'_>, out: &mut Vec<RawLintFinding>) {
        // Pre-index canonical primitive components exported from `primitives_only_in` for helpful hints.
        let primitive_components = collect_primitive_components(ctx);

        for (file, doc) in &ctx.graph.documents {
            if doc.effective_target() != "html" {
                continue;
            }

            // 1. Check top-level style mixins.
            for st in &doc.styles {
                lint_style_block_css(ctx, file, st, None, out);
            }

            // 2. Check components with full parent↔child tree context.
            for comp in &doc.components {
                if let Some(ref render) = comp.render {
                    let mut seen_ids = BTreeSet::new();
                    let mut ancestors = AncestorCtx::default();
                    let is_frame = comp
                        .doc
                        .as_ref()
                        .and_then(|d| d.frame_bounds())
                        .is_some();
                    ancestors.in_artboard_frame = is_frame;
                    lint_element_tree(
                        ctx,
                        file,
                        Some(comp),
                        render,
                        &ancestors,
                        0,
                        &mut seen_ids,
                        &primitive_components,
                        out,
                    );
                }
            }

            // 3. Check top-level canvas frames.
            for frame in &doc.frames {
                let mut seen_ids = BTreeSet::new();
                let ancestors = AncestorCtx {
                    in_artboard_frame: true,
                    ..AncestorCtx::default()
                };
                lint_element_tree(
                    ctx,
                    file,
                    None,
                    frame,
                    &ancestors,
                    0,
                    &mut seen_ids,
                    &primitive_components,
                    out,
                );
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
struct AncestorCtx {
    parent_is_flex_or_grid: bool,
    parent_is_flex_row: bool,
    parent_is_grid: bool,
    has_positioned_ancestor: bool,
    overflow_hidden_ancestor: Option<(String, Span)>,
    stacking_ctx_ancestor: Option<(String, String, Span)>,
    interactive_ancestor: Option<(String, Span)>,
    inline_text_ancestor: Option<(String, Span)>,
    parent_tag: Option<String>,
    in_artboard_frame: bool,
    parent_radius_padding: Option<(f64, f64)>,
}

fn collect_primitive_components(ctx: &LintContext<'_>) -> Vec<String> {
    if ctx.config.primitives_only_in.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (file, doc) in &ctx.graph.documents {
        if matches_any_glob(&ctx.config.primitives_only_in, file) {
            for c in &doc.components {
                if c.is_public {
                    out.push(c.name.clone());
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

#[allow(clippy::too_many_arguments)]
fn lint_element_tree(
    ctx: &LintContext<'_>,
    file: &str,
    comp: Option<&ComponentDecl>,
    el: &ElementNode,
    ancestors: &AncestorCtx,
    depth: usize,
    seen_ids: &mut BTreeSet<String>,
    primitive_components: &[String],
    out: &mut Vec<RawLintFinding>,
) {
    let is_component_inst = ctx
        .graph
        .resolve_component(file, el.namespace.as_deref(), &el.tag)
        .is_some();
    let tag_lower = el.tag.to_ascii_lowercase();
    let base_view = ResolvedStyleView::from_element_base(ctx.graph, file, el);

    // Max nesting depth warning.
    if depth == ctx.config.max_depth + 1 {
        out.push(RawLintFinding {
            rule_id: "html-max-depth",
            category: RuleCategory::Reuse,
            file: file.to_string(),
            line: el.span.line,
            col: el.span.col,
            message: format!(
                "Element `<{}>` exceeds max DOM nesting depth of {}.",
                el.tag, ctx.config.max_depth
            ),
            hint: Some("Extract nested subtrees into smaller composable components.".to_string()),
            related: Vec::new(),
            fix: None,
            fix_context: None,
        });
    }

    // Check every style block on this element for CSS correctness, values, shorthands, defensive CSS.
    for st in &el.styles {
        lint_style_block_css(ctx, file, st, Some(&tag_lower), out);
    }
    for ov in &el.overrides {
        for st in &ov.styles {
            lint_style_block_css(ctx, file, st, None, out);
        }
    }

    // Only apply raw HTML element rules to native HTML tags (not component instances).
    if !is_component_inst && el.namespace.is_none() {
        lint_html_element_rules(
            ctx,
            file,
            comp,
            el,
            &tag_lower,
            &base_view,
            ancestors,
            depth,
            seen_ids,
            primitive_components,
            out,
        );
        lint_element_layout_rules(ctx, file, el, &tag_lower, &base_view, ancestors, depth, out);
    } else if is_component_inst {
        // Cross-component nested interactive check (`<a>` wrapping `<ActionButton>` whose root is `<button>`!).
        if let Some((ref anc_tag, anc_span)) = ancestors.interactive_ancestor {
            if let Some((owner_file, target_comp)) =
                ctx.graph
                    .resolve_component(file, el.namespace.as_deref(), &el.tag)
            {
                if let Some(ref target_root) = target_comp.render {
                    if is_interactive_html_tag(&target_root.tag.to_ascii_lowercase()) {
                        out.push(RawLintFinding {
                            rule_id: "html-nested-interactive",
                            category: RuleCategory::Html,
                            file: file.to_string(),
                            line: el.span.line,
                            col: el.span.col,
                            message: format!(
                                "Interactive component `{}` (renders `<{}>`) nested inside interactive `<{anc_tag}>`.",
                                target_comp.name, target_root.tag
                            ),
                            hint: Some(
                                "Never nest interactive controls inside `<button>` or `<a>`; make them siblings."
                                    .to_string(),
                            ),
                            related: vec![
                                DiagnosticSpan {
                                    file: file.to_string(),
                                    line: anc_span.line,
                                    col: anc_span.col,
                                    label: format!("enclosing interactive `<{anc_tag}>`"),
                                },
                                DiagnosticSpan {
                                    file: owner_file,
                                    line: target_root.span.line,
                                    col: target_root.span.col,
                                    label: format!("renders `<{}>`", target_root.tag),
                                },
                            ],
                            fix: None,
                            fix_context: None,
                        });
                    }
                }
            }
        }
    }

    // Check absolute-positioning spaghetti among direct children (3+ siblings with position: absolute + top/left).
    let mut abs_children: Vec<(usize, usize)> = Vec::new();
    for ch in &el.children {
        if let ChildNode::Element(cel) = ch {
            let cv = ResolvedStyleView::from_element_base(ctx.graph, file, cel);
            if cv.keyword_value(ctx.graph, "position").as_deref() == Some("absolute")
                && (cv.get("top").is_some() || cv.get("left").is_some())
            {
                abs_children.push((cel.span.line, cel.span.col));
            }
        }
    }
    if abs_children.len() >= 3 && !ancestors.in_artboard_frame {
        out.push(RawLintFinding {
            rule_id: "css-absolute-spaghetti",
            category: RuleCategory::Css,
            file: file.to_string(),
            line: el.span.line,
            col: el.span.col,
            message: format!(
                "Container `<{}>` has {} absolutely-positioned children with explicit coordinates.",
                el.tag,
                abs_children.len()
            ),
            hint: Some(
                "Use `display: flex` or `display: grid` with `gap` instead of absolute pixel coordinates."
                    .to_string(),
            ),
            related: Vec::new(),
            fix: None,
            fix_context: None,
        });
    }

    // Build child ancestor context.
    let mut next_anc = ancestors.clone();
    next_anc.parent_is_flex_or_grid = base_view.is_flex_or_grid(ctx.graph);
    next_anc.parent_is_flex_row = base_view.is_flex_row(ctx.graph);
    next_anc.parent_is_grid = base_view.is_grid(ctx.graph);
    next_anc.parent_tag = if !is_component_inst {
        Some(tag_lower.clone())
    } else {
        None
    };
    let own_radius = base_view
        .get("border-radius")
        .and_then(|(o, _, e, _, _)| extract_px(&ctx.graph.resolve_expr(o, e)));
    let own_padding = base_view
        .get("padding")
        .and_then(|(o, _, e, _, _)| extract_px(&ctx.graph.resolve_expr(o, e)));
    next_anc.parent_radius_padding = match (own_radius, own_padding) {
        (Some(r), Some(p)) if r >= 4.0 && p > 0.0 => Some((r, p)),
        _ => None,
    };

    if base_view.is_positioned(ctx.graph) {
        next_anc.has_positioned_ancestor = true;
    }
    if let Some((_, _, _, ov_span, _)) = base_view
        .get("overflow")
        .or_else(|| base_view.get("overflow-y"))
        .or_else(|| base_view.get("overflow-x"))
    {
        let ov_val = base_view
            .keyword_value(ctx.graph, "overflow")
            .or_else(|| base_view.keyword_value(ctx.graph, "overflow-y"))
            .unwrap_or_default();
        if ov_val == "hidden" || ov_val == "clip" {
            next_anc.overflow_hidden_ancestor = Some((ov_val, *ov_span));
        }
    }
    if let Some((prop_name, sp)) = creates_accidental_stacking_context(ctx.graph, &base_view) {
        next_anc.stacking_ctx_ancestor = Some((el.tag.clone(), prop_name, sp));
    }
    if !is_component_inst && is_interactive_html_tag(&tag_lower) {
        next_anc.interactive_ancestor = Some((tag_lower.clone(), el.span));
    }
    if !is_component_inst && matches!(tag_lower.as_str(), "p" | "span" | "a" | "label") {
        next_anc.inline_text_ancestor = Some((tag_lower.clone(), el.span));
    }

    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => lint_element_tree(
                ctx,
                file,
                comp,
                cel,
                &next_anc,
                depth + 1,
                seen_ids,
                primitive_components,
                out,
            ),
            ChildNode::Text {
                value,
                styles,
                span,
                ..
            } => {
                if let Expr::Str(s) = ctx.graph.resolve_expr(file, value) {
                    if let Some(emoji) = first_emoji_icon_char(&s) {
                        out.push(RawLintFinding {
                            rule_id: "taste-no-emoji-icons",
                            category: RuleCategory::Html,
                            file: file.to_string(),
                            line: span.line,
                            col: span.col,
                            message: format!(
                                "Raw emoji character `{emoji}` used in UI text; prefer a crisp vector icon."
                            ),
                            hint: Some(
                                "Replace raw emoji glyphs with an SVG/icon component from your icon kit."
                                    .to_string(),
                            ),
                            related: Vec::new(),
                            fix: None,
                            fix_context: None,
                        });
                    }
                }
                for st in styles {
                    lint_style_block_css(ctx, file, st, Some("span"), out);
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        lint_element_tree(
                            ctx,
                            file,
                            comp,
                            nel,
                            &next_anc,
                            depth + 1,
                            seen_ids,
                            primitive_components,
                            out,
                        );
                    }
                }
            }
        }
    }
}

// ── Strict HTML Semantics & Accessibility ─────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn lint_html_element_rules(
    ctx: &LintContext<'_>,
    file: &str,
    comp: Option<&ComponentDecl>,
    el: &ElementNode,
    tag: &str,
    base_view: &ResolvedStyleView,
    ancestors: &AncestorCtx,
    depth: usize,
    seen_ids: &mut BTreeSet<String>,
    primitive_components: &[String],
    out: &mut Vec<RawLintFinding>,
) {
    let has_arg = |k: &str| el.args.iter().any(|(ak, _)| ak.eq_ignore_ascii_case(k));
    let arg_str = |k: &str| -> Option<String> {
        el.args
            .iter()
            .find(|(ak, _)| ak.eq_ignore_ascii_case(k))
            .and_then(|(_, v)| v.as_str_like())
            .map(str::to_string)
    };

    // 1. Inline raw `style: "..."` escape hatch abuse.
    if let Some((_, val)) = el.args.iter().find(|(k, _)| k == "style") {
        if matches!(val, Expr::Str(_)) {
            out.push(RawLintFinding {
                rule_id: "html-inline-escape-hatch",
                category: RuleCategory::Css,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                message: format!("Inline `style` attribute on `<{tag}>` bypasses Paperclip typed `style {{ ... }}` blocks."),
                hint: Some("Move inline CSS declarations into a `style { ... }` block on this element.".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }

    // 2. Duplicate static `id` inside a component.
    if let Some(id_val) = arg_str("id") {
        if !id_val.is_empty() && !seen_ids.insert(id_val.clone()) {
            out.push(RawLintFinding {
                rule_id: "html-invalid-nesting",
                category: RuleCategory::Html,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                message: format!("Duplicate HTML `id: \"{id_val}\"` within the same component tree."),
                hint: Some("HTML `id` values must be unique across the rendered document.".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }

    // 3. `html-primitive-ownership`: restrict raw HTML primitives to configured primitive files.
    if !ctx.config.primitives_only_in.is_empty()
        && !matches_any_glob(&ctx.config.primitives_only_in, file)
    {
        let restricted = if ctx.config.primitive_tags.is_empty() {
            matches!(tag, "button" | "input" | "select" | "textarea" | "dialog")
        } else {
            ctx.config
                .primitive_tags
                .iter()
                .any(|t| t.eq_ignore_ascii_case(tag))
        };
        if restricted {
            let hint = if !primitive_components.is_empty() {
                format!(
                    "Use an exported primitive component ({}) from `{}` instead of raw `<{tag}>`.",
                    primitive_components.join(", "),
                    ctx.config.primitives_only_in.join(", ")
                )
            } else {
                format!(
                    "Raw `<{tag}>` elements are restricted to `{}`.",
                    ctx.config.primitives_only_in.join(", ")
                )
            };
            out.push(RawLintFinding {
                rule_id: "html-primitive-ownership",
                category: RuleCategory::Architecture,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                message: format!(
                    "Raw `<{tag}>` authored outside primitive files (`{}`).",
                    ctx.config.primitives_only_in.join(", ")
                ),
                hint: Some(hint),
                related: Vec::new(),
                fix: None,
                fix_context: Some(json!({
                    "tag": tag,
                    "primitiveFiles": ctx.config.primitives_only_in,
                    "availablePrimitives": primitive_components,
                })),
            });
        }
    }

    // 4. `html-nested-interactive`: interactive element inside `<button>` / `<a>`.
    if is_interactive_html_tag(tag) {
        if let Some((ref anc_tag, anc_span)) = ancestors.interactive_ancestor {
            out.push(RawLintFinding {
                rule_id: "html-nested-interactive",
                category: RuleCategory::Html,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                message: format!("Interactive `<{tag}>` nested inside interactive `<{anc_tag}>`."),
                hint: Some(
                    "HTML forbids interactive elements inside `<button>` or `<a>`; separate them into siblings."
                        .to_string(),
                ),
                related: vec![DiagnosticSpan {
                    file: file.to_string(),
                    line: anc_span.line,
                    col: anc_span.col,
                    label: format!("enclosing `<{anc_tag}>`"),
                }],
                fix: None,
                fix_context: None,
            });
        }
    }

    // 5. `html-invalid-nesting`: block inside `<p>`/`<span>` or `<li>` outside list.
    if is_block_html_tag(tag) {
        if let Some((ref anc_tag, anc_span)) = ancestors.inline_text_ancestor {
            if matches!(anc_tag.as_str(), "p" | "span") {
                out.push(RawLintFinding {
                    rule_id: "html-invalid-nesting",
                    category: RuleCategory::Html,
                    file: file.to_string(),
                    line: el.span.line,
                    col: el.span.col,
                    message: format!(
                        "Block element `<{tag}>` cannot be nested inside `<{anc_tag}>` (causes browser DOM repair & React hydration errors)."
                    ),
                    hint: Some(format!(
                        "Change the outer `<{anc_tag}>` to `<div>` or make `<{tag}>` an inline `<span>`."
                    )),
                    related: vec![DiagnosticSpan {
                        file: file.to_string(),
                        line: anc_span.line,
                        col: anc_span.col,
                        label: format!("invalid parent `<{anc_tag}>`"),
                    }],
                    fix: None,
                    fix_context: None,
                });
            }
        }
    }
    if tag == "li" {
        if let Some(ref ptag) = ancestors.parent_tag {
            if !matches!(ptag.as_str(), "ul" | "ol" | "menu") {
                out.push(RawLintFinding {
                    rule_id: "html-invalid-nesting",
                    category: RuleCategory::Html,
                    file: file.to_string(),
                    line: el.span.line,
                    col: el.span.col,
                    message: format!("`<li>` must be a direct child of `<ul>`, `<ol>`, or `<menu>` (found `<{ptag}>`)."),
                    hint: Some("Wrap `<li>` items inside `<ul>` or `<ol>`.".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
    }

    // 6. `html-button-type`: `<button>` without explicit `type`.
    if tag == "button" && !has_arg("type") {
        let target_snippet = if el.args.is_empty() {
            match &el.name {
                Some(n) => Some(format!("button {n}")),
                None => Some("button ".to_string()),
            }
        } else {
            None
        };
        let replacement = match (&el.name, el.args.is_empty()) {
            (Some(n), true) => format!("button {n}(type: \"button\")"),
            (None, true) => "button(type: \"button\") ".to_string(),
            _ => String::new(),
        };
        out.push(RawLintFinding {
            rule_id: "html-button-type",
            category: RuleCategory::Html,
            file: file.to_string(),
            line: el.span.line,
            col: el.span.col,
            message: "`<button>` is missing an explicit `type` attribute (defaults to `\"submit\"` in forms).".to_string(),
            hint: Some("Add `type: \"button\"` (or `\"submit\"`/`\"reset\"`) to `<button>`.".to_string()),
            related: Vec::new(),
            fix: target_snippet.map(|t| LintFix {
                title: "Add `type: \"button\"`".to_string(),
                file: file.to_string(),
                start: 0,
                end: 0,
                line: el.span.line,
                col: el.span.col,
                target_text: Some(t),
                replacement,
                safe: true,
            }),
            fix_context: None,
        });
    }

    // 7. `html-img-alt`: `<img>` without `alt`.
    if tag == "img" && !has_arg("alt") {
        out.push(RawLintFinding {
            rule_id: "html-img-alt",
            category: RuleCategory::Html,
            file: file.to_string(),
            line: el.span.line,
            col: el.span.col,
            message: "`<img>` is missing an `alt` attribute.".to_string(),
            hint: Some("Add descriptive `alt: \"...\"` (or `alt: \"\"` if purely decorative).".to_string()),
            related: Vec::new(),
            fix: None,
            fix_context: None,
        });
    }

    // 8. `html-anchor-validity`: `<a>` missing `href`, or `target="_blank"` missing `rel="noopener noreferrer"`.
    if tag == "a" {
        if !has_arg("href") {
            out.push(RawLintFinding {
                rule_id: "html-anchor-validity",
                category: RuleCategory::Html,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                message: "`<a>` element is missing an `href` attribute.".to_string(),
                hint: Some("Provide an `href` prop/URL, or use `<button type=\"button\">` for in-page actions.".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
        if arg_str("target").as_deref() == Some("_blank") {
            let rel = arg_str("rel").unwrap_or_default().to_ascii_lowercase();
            if !rel.contains("noopener") {
                out.push(RawLintFinding {
                    rule_id: "html-anchor-validity",
                    category: RuleCategory::Html,
                    file: file.to_string(),
                    line: el.span.line,
                    col: el.span.col,
                    message: "`<a target=\"_blank\">` is missing `rel: \"noopener noreferrer\"`.".to_string(),
                    hint: Some("Add `rel: \"noopener noreferrer\"` to prevent tabnabbing.".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
    }

    // 9. `html-icon-button-label`: icon-only `<button>`/`<a>` without text, slot, `aria-label`, or `title`.
    if matches!(tag, "button" | "a")
        && !has_arg("aria-label")
        && !has_arg("ariaLabel")
        && !has_arg("title")
        && !has_text_or_slot(el)
    {
        out.push(RawLintFinding {
            rule_id: "html-icon-button-label",
            category: RuleCategory::Html,
            file: file.to_string(),
            line: el.span.line,
            col: el.span.col,
            message: format!("Icon-only `<{tag}>` has no visible text, slot, `aria-label`, or `title`."),
            hint: Some(format!("Add `aria-label: \"...\"` to `<{tag}>` for screen-reader accessibility.")),
            related: Vec::new(),
            fix: None,
            fix_context: None,
        });
    }

    // 10. `html-clickable-non-interactive`: `div`/`span` with `cursor: pointer` or click handler.
    if matches!(tag, "div" | "span")
        && !has_arg("role")
        && (base_view.keyword_value(ctx.graph, "cursor").as_deref() == Some("pointer")
            || has_arg("onClick"))
    {
        out.push(RawLintFinding {
            rule_id: "html-clickable-non-interactive",
            category: RuleCategory::Html,
            file: file.to_string(),
            line: el.span.line,
            col: el.span.col,
            message: format!(
                "Non-semantic `<{tag}>` appears interactive (`cursor: pointer` / click handler) without button/link semantics."
            ),
            hint: Some("Use `<button type=\"button\">` for actions or `<a href=\"...\">` for navigation.".to_string()),
            related: Vec::new(),
            fix: None,
            fix_context: None,
        });
    }

    // 11. `html-focus-visible`: interactive control with `:hover` or `outline: none` missing `:focus-visible`.
    if is_interactive_html_tag(tag) {
        let has_hover = element_has_pseudo_or_variant(comp, el, ":hover", "hover");
        let has_focus = element_has_pseudo_or_variant(comp, el, ":focus-visible", "focus")
            || element_has_pseudo_or_variant(comp, el, ":focus", "focus");
        let removes_outline = matches!(
            base_view.keyword_value(ctx.graph, "outline").as_deref(),
            Some("none" | "0")
        );
        if removes_outline && !has_focus {
            out.push(RawLintFinding {
                rule_id: "html-focus-visible",
                category: RuleCategory::Html,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                message: format!(
                    "Interactive `<{tag}>` removes default `outline` without providing a `:focus-visible` indicator."
                ),
                hint: Some(
                    "Add a `style \":focus-visible\" { ... }` (or extend a focus-ring mixin) for keyboard users."
                        .to_string(),
                ),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        } else if has_hover && !has_focus {
            out.push(RawLintFinding {
                rule_id: "html-focus-visible",
                category: RuleCategory::Html,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                message: format!(
                    "Interactive `<{tag}>` styles `:hover` state without a `:focus-visible` keyboard state."
                ),
                hint: Some("Add `style \":focus-visible\" { ... }` or a focus-visible variant.".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }

    // 12. `html-disabled-state`: component declares `disabled` prop/variant on interactive control without styling it.
    if depth == 0 && is_interactive_html_tag(tag) {
        if let Some(c) = comp {
            let declares_disabled = c.props.iter().any(|p| p.name == "disabled")
                || c.variants.iter().any(|v| match &v.kind {
                    VariantKind::Boolean { name, .. } => name == "disabled",
                    VariantKind::Exclusive { states, .. } => states.iter().any(|s| s == "disabled"),
                });
            if declares_disabled
                && !element_has_pseudo_or_variant(comp, el, ":disabled", "disabled")
            {
                out.push(RawLintFinding {
                    rule_id: "html-disabled-state",
                    category: RuleCategory::Html,
                    file: file.to_string(),
                    line: el.span.line,
                    col: el.span.col,
                    message: format!(
                        "`{}` exposes `disabled` but `<{tag}>` defines no `:disabled` / `style variant disabled` visual state.",
                        c.name
                    ),
                    hint: Some("Add `style variant disabled` or `style \":disabled\"` with visual feedback (`opacity`, `cursor: not-allowed`).".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
    }

    // 13. `html-target-size`: interactive control with tiny explicit fixed width/height.
    if is_interactive_html_tag(tag) {
        let min_px = ctx.config.min_target_px as f64;
        for dim in ["width", "height"] {
            if let Some((owner, _, expr, sp, _)) = base_view.get(dim) {
                if let Some(px) = extract_px(&ctx.graph.resolve_expr(owner, expr)) {
                    if px > 0.0 && px < min_px {
                        out.push(RawLintFinding {
                            rule_id: "html-target-size",
                            category: RuleCategory::Html,
                            file: file.to_string(),
                            line: sp.line,
                            col: sp.col,
                            message: format!(
                                "Interactive `<{tag}>` has `{dim}: {px}px` below minimum target size ({min_px}px)."
                            ),
                            hint: Some(format!("Increase `{dim}` to at least `{min_px}px` (or adjust `min_target_px` in config).")),
                            related: Vec::new(),
                            fix: None,
                            fix_context: None,
                        });
                    }
                }
            }
        }
    }

    // 14. `html-min-font-size`: illegible font size.
    let min_font = ctx.config.min_font_px as f64;
    let font_size_opt = base_view
        .get("font-size")
        .and_then(|(o, _, e, sp, _)| extract_px(&ctx.graph.resolve_expr(o, e)).map(|px| (px, *sp)))
        .or_else(|| {
            base_view.get("font").and_then(|(o, _, e, sp, _)| {
                if let Expr::Map(entries) = e {
                    entries
                        .iter()
                        .find(|(k, _)| k == "size")
                        .and_then(|(_, v)| extract_px(&ctx.graph.resolve_expr(o, v)))
                        .map(|px| (px, *sp))
                } else {
                    None
                }
            })
        });
    if let Some((px, sp)) = font_size_opt {
        if px > 0.0 && px < min_font {
            out.push(RawLintFinding {
                rule_id: "html-min-font-size",
                category: RuleCategory::Html,
                file: file.to_string(),
                line: sp.line,
                col: sp.col,
                message: format!("Font size `{px}px` is below readable minimum `{min_font}px`."),
                hint: Some(format!("Use at least `{min_font}px` for legible UI text.")),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }

    // 15. `html-no-user-select-prose`: `userSelect: none` on readable prose tags.
    if matches!(tag, "p" | "article" | "code" | "pre" | "blockquote")
        && base_view.keyword_value(ctx.graph, "user-select").as_deref() == Some("none")
    {
        if let Some((_, _, _, sp, _)) = base_view.get("user-select") {
            out.push(RawLintFinding {
                rule_id: "html-no-user-select-prose",
                category: RuleCategory::Html,
                file: file.to_string(),
                line: sp.line,
                col: sp.col,
                message: format!("`userSelect: none` on `<{tag}>` prevents users from copying readable prose."),
                hint: Some("Remove `userSelect: none` on content elements (reserve it for buttons/drag handles).".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }

    // 16. `html-wrapper-div-soup`: unstyled, unnamed, single-child wrapper `<div>`.
    if tag == "div"
        && depth > 0
        && el.name.is_none()
        && el.args.is_empty()
        && el.styles.is_empty()
        && el.overrides.is_empty()
        && el.children.len() == 1
        && matches!(el.children[0], ChildNode::Element(_))
    {
        out.push(RawLintFinding {
            rule_id: "html-wrapper-div-soup",
            category: RuleCategory::Reuse,
            file: file.to_string(),
            line: el.span.line,
            col: el.span.col,
            message: "Redundant unstyled, unnamed single-child wrapper `<div>`.".to_string(),
            hint: Some("Unwrap the unnecessary `<div>` directly to its child element.".to_string()),
            related: Vec::new(),
            fix: None,
            fix_context: None,
        });
    }

    // 17. `optical-concentric-radius`: nested element matches or exceeds its padded parent's radius.
    if let Some((outer_r, pad)) = ancestors.parent_radius_padding {
        if outer_r > pad {
            if let Some((o, _, e, sp, _)) = base_view.get("border-radius") {
                if let Some(inner_r) = extract_px(&ctx.graph.resolve_expr(o, e)) {
                    if inner_r >= outer_r && inner_r < 900.0 {
                        let expected = (outer_r - pad).max(0.0);
                        out.push(RawLintFinding {
                            rule_id: "optical-concentric-radius",
                            category: RuleCategory::Css,
                            file: file.to_string(),
                            line: sp.line,
                            col: sp.col,
                            message: format!(
                                "Nested `borderRadius: {inner_r}px` inside padded container (`borderRadius: {outer_r}px`, `padding: {pad}px`) is not optically concentric."
                            ),
                            hint: Some(format!(
                                "Set inner `borderRadius` near `{expected}px` (`outerRadius - padding`)."
                            )),
                            related: Vec::new(),
                            fix: None,
                            fix_context: None,
                        });
                    }
                }
            }
        }
    }

    // 18. `a11y-reduced-motion`: CSS `animation` without a `reduced_motion` / `prefers-reduced-motion` guard.
    let anim_entry = base_view
        .get("animation")
        .or_else(|| base_view.get("animation-name"));
    if let Some((o, _, e, sp, _)) = anim_entry {
        let anim_val = format_expr(&ctx.graph.resolve_expr(o, e))
            .trim()
            .trim_matches('"')
            .to_ascii_lowercase();
        if !anim_val.is_empty() && anim_val != "none" {
            let has_reduced_motion_guard =
                element_has_pseudo_or_variant(comp, el, "", "reduced_motion")
                    || element_has_pseudo_or_variant(comp, el, "", "reduced-motion")
                    || ctx.graph.documents.get(file).is_some_and(|doc| {
                        doc.triggers.iter().any(|t| {
                            let lt = t.name.to_ascii_lowercase();
                            let body = format!("{:?}", t.combos).to_ascii_lowercase();
                            lt.contains("reduced_motion")
                                || lt.contains("reduced-motion")
                                || body.contains("prefers-reduced-motion")
                        })
                    });
            if !has_reduced_motion_guard {
                out.push(RawLintFinding {
                    rule_id: "a11y-reduced-motion",
                    category: RuleCategory::State,
                    file: file.to_string(),
                    line: sp.line,
                    col: sp.col,
                    message: format!(
                        "`<{tag}>` declares CSS `animation` without a `prefers-reduced-motion` / `reduced_motion` override."
                    ),
                    hint: Some(
                        "Add a `prefers-reduced-motion` trigger or variant that sets `animation: none`."
                            .to_string(),
                    ),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
    }
}

fn first_emoji_icon_char(text: &str) -> Option<char> {
    text.chars().find(|&c| {
        matches!(
            c as u32,
            0x1F300..=0x1FAFF
                | 0x2600..=0x26FF
                | 0x2702..=0x27B0
        ) && !matches!(c, '✓' | '✔' | '✕' | '✖' | '✗' | '✘' | '✦' | '✧' | '★' | '☆')
    })
}

// ── Self & Parent↔Child Layout Context Checks ─────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn lint_element_layout_rules(
    ctx: &LintContext<'_>,
    file: &str,
    el: &ElementNode,
    tag: &str,
    view: &ResolvedStyleView,
    ancestors: &AncestorCtx,
    depth: usize,
    out: &mut Vec<RawLintFinding>,
) {
    let graph = ctx.graph;
    let display = view.keyword_value(graph, "display");
    let position = view.keyword_value(graph, "position");
    let is_flex_or_grid = view.is_flex_or_grid(graph);

    // 1. Self inert properties: flex/grid container props without `display: flex|grid`.
    if !is_flex_or_grid {
        for prop in [
            "gap",
            "row-gap",
            "column-gap",
            "align-items",
            "justify-content",
            "flex-direction",
            "flex-wrap",
            "grid-template-columns",
            "grid-template-rows",
        ] {
            if let Some((_, raw_name, _, sp, from_mixin)) = view.get(prop) {
                if !from_mixin {
                    out.push(RawLintFinding {
                        rule_id: "css-inert-property",
                        category: RuleCategory::Css,
                        file: file.to_string(),
                        line: sp.line,
                        col: sp.col,
                        message: format!(
                            "`{raw_name}` has no effect without `display: flex`, `inline-flex`, `grid`, or `inline-grid`."
                        ),
                        hint: Some(format!("Add `display: flex` (or `grid`) to `<{tag}>` or remove `{raw_name}`.")),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }
    }

    // 2. Self inert positioning: `top`/`right`/`bottom`/`left`/`inset` on static element.
    let is_positioned = view.is_positioned(graph);
    if !is_positioned {
        for prop in ["top", "right", "bottom", "left", "inset"] {
            if let Some((_, raw_name, _, sp, from_mixin)) = view.get(prop) {
                if !from_mixin {
                    out.push(RawLintFinding {
                        rule_id: "css-inert-property",
                        category: RuleCategory::Css,
                        file: file.to_string(),
                        line: sp.line,
                        col: sp.col,
                        message: format!(
                            "`{raw_name}` is inert on `position: static` (default) elements."
                        ),
                        hint: Some(format!("Add `position: relative` (or `absolute`/`sticky`) or remove `{raw_name}`.")),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }
        if !ancestors.parent_is_flex_or_grid && depth > 0 {
            if let Some((_, raw_name, _, sp, from_mixin)) = view.get("z-index") {
                if !from_mixin {
                    out.push(RawLintFinding {
                        rule_id: "css-inert-property",
                        category: RuleCategory::Css,
                        file: file.to_string(),
                        line: sp.line,
                        col: sp.col,
                        message: format!(
                            "`{raw_name}` has no effect on a non-positioned element outside a flex/grid container."
                        ),
                        hint: Some("Add `position: relative` (or remove `zIndex`).".to_string()),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }
    }

    // 3. Inert sizing on default-inline tags (`span`, `a`, `strong`, `em`, `small`, `label`).
    // CSS blockifies direct children of flex/grid containers and absolutely/fixed positioned elements.
    if matches!(tag, "span" | "a" | "strong" | "em" | "small" | "label")
        && matches!(display.as_deref(), None | Some("inline"))
        && !ancestors.parent_is_flex_or_grid
        && !is_positioned
    {
        for prop in ["width", "height", "margin-top", "margin-bottom"] {
            if let Some((_, raw_name, _, sp, from_mixin)) = view.get(prop) {
                if !from_mixin {
                    out.push(RawLintFinding {
                        rule_id: "css-inert-property",
                        category: RuleCategory::Css,
                        file: file.to_string(),
                        line: sp.line,
                        col: sp.col,
                        message: format!(
                            "`{raw_name}` is ignored on inline `<{tag}>` (default `display: inline`)."
                        ),
                        hint: Some(format!("Add `display: inline-block` or `inline-flex` to `<{tag}>`.")),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }
    }

    // 4. Inert `objectFit` on non-replaced elements (`div`, `span`, etc.).
    if !matches!(tag, "img" | "video" | "picture" | "canvas" | "iframe" | "svg") {
        if let Some((_, raw_name, _, sp, from_mixin)) = view.get("object-fit") {
            if !from_mixin {
                out.push(RawLintFinding {
                    rule_id: "css-inert-property",
                    category: RuleCategory::Css,
                    file: file.to_string(),
                    line: sp.line,
                    col: sp.col,
                    message: format!("`{raw_name}` only applies to replaced elements (`<img>`, `<video>`), not `<{tag}>`."),
                    hint: Some("Move `objectFit` onto the `<img>`/`<video>` element or use `backgroundSize`.".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
    }

    // 5. Broken `textOverflow: ellipsis` missing `overflow: hidden` or `whiteSpace: nowrap`.
    if view.keyword_value(graph, "text-overflow").as_deref() == Some("ellipsis") {
        let has_overflow_clip = matches!(
            view.keyword_value(graph, "overflow").as_deref(),
            Some("hidden" | "clip")
        ) || matches!(
            view.keyword_value(graph, "overflow-x").as_deref(),
            Some("hidden" | "clip")
        );
        let has_nowrap = view.keyword_value(graph, "white-space").as_deref() == Some("nowrap")
            || view.get("-webkit-line-clamp").is_some()
            || view.get("line-clamp").is_some();
        if !has_overflow_clip || !has_nowrap {
            if let Some((_, _, _, sp, _)) = view.get("text-overflow") {
                out.push(RawLintFinding {
                    rule_id: "css-inert-property",
                    category: RuleCategory::Css,
                    file: file.to_string(),
                    line: sp.line,
                    col: sp.col,
                    message: "`textOverflow: ellipsis` requires both `overflow: hidden` and `whiteSpace: nowrap` to take effect.".to_string(),
                    hint: Some("Add `overflow: hidden` and `whiteSpace: nowrap` alongside `textOverflow: ellipsis`.".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
        // Classic flex-row ellipsis trap: flex item needs `minWidth: 0`!
        if ancestors.parent_is_flex_row && view.get("min-width").is_none() {
            if let Some((_, _, _, sp, _)) = view.get("text-overflow") {
                out.push(RawLintFinding {
                    rule_id: "css-inert-child-property",
                    category: RuleCategory::Css,
                    file: file.to_string(),
                    line: sp.line,
                    col: sp.col,
                    message: "Flex item with `textOverflow: ellipsis` is missing `minWidth: 0` (flex items default to `min-width: auto` and won't shrink/truncate).".to_string(),
                    hint: Some("Add `minWidth: 0` on this flex child so ellipsis truncation works.".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
    }

    // 6. Inert `backdropFilter` on an opaque background.
    if let Some((_, _, _, bf_sp, false)) = view.get("backdrop-filter") {
        if let Some((bg_owner, _, bg_expr, bg_sp, _)) =
            view.get("background").or_else(|| view.get("background-color"))
        {
            let resolved_bg = graph.resolve_expr(bg_owner, bg_expr);
            if let Some(rgba) = parse_color_expr(&resolved_bg) {
                if rgba.is_opaque() {
                    out.push(RawLintFinding {
                        rule_id: "css-inert-property",
                        category: RuleCategory::Css,
                        file: file.to_string(),
                        line: bf_sp.line,
                        col: bf_sp.col,
                        message: format!(
                            "`backdropFilter` is invisible behind opaque background `{}` ({}).",
                            format_expr(bg_expr),
                            rgba.canonical_key()
                        ),
                        hint: Some(
                            "Use a semi-transparent surface token (alpha < 1) or remove `backdropFilter`."
                                .to_string(),
                        ),
                        related: vec![DiagnosticSpan {
                            file: file.to_string(),
                            line: bg_sp.line,
                            col: bg_sp.col,
                            label: "opaque background".to_string(),
                        }],
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }
    }

    // 7. Parent↔child inert flex/grid item properties (skip depth 0 roots since caller owns parent).
    if depth > 0 {
        if !ancestors.parent_is_flex_or_grid {
            for prop in ["flex", "flex-grow", "flex-shrink", "flex-basis", "align-self", "order"] {
                if let Some((_, raw_name, _, sp, false)) = view.get(prop) {
                    out.push(RawLintFinding {
                        rule_id: "css-inert-child-property",
                        category: RuleCategory::Css,
                        file: file.to_string(),
                        line: sp.line,
                        col: sp.col,
                        message: format!(
                            "`{raw_name}` has no effect because its parent element is not `display: flex` or `grid`."
                        ),
                        hint: Some(format!("Add `display: flex` on the parent container or remove `{raw_name}`.")),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }
        if !ancestors.parent_is_grid {
            for prop in ["grid-column", "grid-row", "grid-area"] {
                if let Some((_, raw_name, _, sp, false)) = view.get(prop) {
                    out.push(RawLintFinding {
                        rule_id: "css-inert-child-property",
                        category: RuleCategory::Css,
                        file: file.to_string(),
                        line: sp.line,
                        col: sp.col,
                        message: format!(
                            "`{raw_name}` has no effect because its parent element is not `display: grid`."
                        ),
                        hint: Some(format!("Add `display: grid` on the parent container or remove `{raw_name}`.")),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }
    }

    // 8. `css-sticky-trap`: `position: sticky` missing inset OR inside `overflow: hidden` ancestor.
    if position.as_deref() == Some("sticky") {
        if let Some((_, _, _, pos_sp, _)) = view.get("position") {
            let has_inset = view.get("top").is_some()
                || view.get("bottom").is_some()
                || view.get("left").is_some()
                || view.get("right").is_some()
                || view.get("inset").is_some();
            if !has_inset {
                out.push(RawLintFinding {
                    rule_id: "css-sticky-trap",
                    category: RuleCategory::Css,
                    file: file.to_string(),
                    line: pos_sp.line,
                    col: pos_sp.col,
                    message: "`position: sticky` will never stick without a threshold (`top`, `bottom`, `left`, or `right`).".to_string(),
                    hint: Some("Add `top: 0` (or desired sticky offset).".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
            if let Some((ref ov_val, ov_sp)) = ancestors.overflow_hidden_ancestor {
                out.push(RawLintFinding {
                    rule_id: "css-sticky-trap",
                    category: RuleCategory::Css,
                    file: file.to_string(),
                    line: pos_sp.line,
                    col: pos_sp.col,
                    message: format!(
                        "`position: sticky` is broken by ancestor `overflow: {ov_val}` on line {}.",
                        ov_sp.line
                    ),
                    hint: Some("Change the ancestor's `overflow: hidden` to `overflow: clip` or remove it so sticky positioning works.".to_string()),
                    related: vec![DiagnosticSpan {
                        file: file.to_string(),
                        line: ov_sp.line,
                        col: ov_sp.col,
                        label: format!("blocking `overflow: {ov_val}` ancestor"),
                    }],
                    fix: None,
                    fix_context: None,
                });
            }
        }
    }

    // 9. `css-stacking-context-trap`: child `zIndex` trapped inside ancestor transform/filter/backdropFilter.
    if let Some((_, _, expr, z_sp, false)) = view.get("z-index") {
        if expr.as_f64().is_some_and(|z| z >= 10.0) {
            if let Some((ref anc_tag, ref anc_prop, anc_sp)) = ancestors.stacking_ctx_ancestor {
                out.push(RawLintFinding {
                    rule_id: "css-stacking-context-trap",
                    category: RuleCategory::Css,
                    file: file.to_string(),
                    line: z_sp.line,
                    col: z_sp.col,
                    message: format!(
                        "`zIndex` here is trapped inside stacking context created by `{anc_prop}` on ancestor `<{anc_tag}>`."
                    ),
                    hint: Some(format!(
                        "Remove `{anc_prop}` from `<{anc_tag}>` or render this overlay outside the transformed container."
                    )),
                    related: vec![DiagnosticSpan {
                        file: file.to_string(),
                        line: anc_sp.line,
                        col: anc_sp.col,
                        label: format!("creates stacking context via `{anc_prop}`"),
                    }],
                    fix: None,
                    fix_context: None,
                });
            }
        }
    }

    // 10. `css-unanchored-absolute`: `position: absolute` child with no positioned ancestor inside component.
    if depth > 0 && position.as_deref() == Some("absolute") && !ancestors.has_positioned_ancestor {
        if let Some((_, _, _, pos_sp, false)) = view.get("position") {
            out.push(RawLintFinding {
                rule_id: "css-unanchored-absolute",
                category: RuleCategory::Css,
                file: file.to_string(),
                line: pos_sp.line,
                col: pos_sp.col,
                message: "`position: absolute` element has no positioned ancestor (`position: relative`) inside this component.".to_string(),
                hint: Some("Add `position: relative` to the containing parent element so this element doesn't escape to the viewport.".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }

    // 11. `css-no-fixed-in-component`: `position: fixed` inside reusable component.
    if position.as_deref() == Some("fixed") {
        if let Some((_, _, _, pos_sp, false)) = view.get("position") {
            out.push(RawLintFinding {
                rule_id: "css-no-fixed-in-component",
                category: RuleCategory::Css,
                file: file.to_string(),
                line: pos_sp.line,
                col: pos_sp.col,
                message: "`position: fixed` inside a reusable component breaks inside Shadow DOM, transformed ancestors, and canvas previews.".to_string(),
                hint: Some("Prefer `position: absolute` / `sticky` or move fixed positioning to a top-level overlay wrapper.".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }

    // 12. Defensive CSS: stretched `<img>` without `objectFit`.
    if tag == "img"
        && view.get("width").is_some()
        && view.get("height").is_some()
        && view.get("object-fit").is_none()
        && view.get("aspect-ratio").is_none()
    {
        out.push(RawLintFinding {
            rule_id: "css-defensive",
            category: RuleCategory::Css,
            file: file.to_string(),
            line: el.span.line,
            col: el.span.col,
            message: "`<img>` sets both explicit `width` and `height` without `objectFit` (risks image distortion).".to_string(),
            hint: Some("Add `objectFit: cover` (or `contain`) so the image preserves its aspect ratio.".to_string()),
            related: Vec::new(),
            fix: None,
            fix_context: None,
        });
    }

    // 13. Defensive CSS: scrollable positioned popover/modal missing `overscrollBehavior: contain`.
    if matches!(position.as_deref(), Some("absolute" | "fixed"))
        && matches!(
            view.keyword_value(graph, "overflow-y")
                .or_else(|| view.keyword_value(graph, "overflow"))
                .as_deref(),
            Some("auto" | "scroll")
        )
        && view.get("overscroll-behavior").is_none()
        && view.get("overscroll-behavior-y").is_none()
    {
        out.push(RawLintFinding {
            rule_id: "css-defensive",
            category: RuleCategory::Css,
            file: file.to_string(),
            line: el.span.line,
            col: el.span.col,
            message: "Scrollable overlay (`position: absolute/fixed` + `overflow: auto`) is missing `overscrollBehavior: contain`.".to_string(),
            hint: Some("Add `overscrollBehavior: contain` to prevent scroll-chaining to the page behind it.".to_string()),
            related: Vec::new(),
            fix: None,
            fix_context: None,
        });
    }

    // 14. Defensive CSS: `backgroundImage` without `backgroundRepeat`.
    if view.get("background-image").is_some() && view.get("background-repeat").is_none() {
        if let Some((_, _, expr, sp, false)) = view.get("background-image") {
            let txt = format_expr(expr);
            if txt.contains("url(") {
                out.push(RawLintFinding {
                    rule_id: "css-defensive",
                    category: RuleCategory::Css,
                    file: file.to_string(),
                    line: sp.line,
                    col: sp.col,
                    message: "`backgroundImage` with `url(...)` is missing `backgroundRepeat: no-repeat`.".to_string(),
                    hint: Some("Add `backgroundRepeat: no-repeat` (and `backgroundSize: cover/contain`) to avoid accidental tiling.".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
    }

    // 15. Defensive CSS: `width: 100%` + padding/border without `boxSizing: border-box` (when global reset disabled).
    if !ctx.config.box_sizing_border_box_global
        && view.keyword_value(graph, "box-sizing").as_deref() != Some("border-box")
    {
        let is_full_width = view
            .get("width")
            .is_some_and(|(o, _, e, _, _)| format_expr(&graph.resolve_expr(o, e)) == "100%");
        let has_pad_or_border = view.get("padding").is_some()
            || view.get("padding-left").is_some()
            || view.get("padding-right").is_some()
            || view.get("border").is_some();
        if is_full_width && has_pad_or_border {
            out.push(RawLintFinding {
                rule_id: "css-defensive",
                category: RuleCategory::Css,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                message: "`width: 100%` combined with padding/border without `boxSizing: border-box` causes horizontal overflow.".to_string(),
                hint: Some("Add `boxSizing: border-box`.".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }
}

// ── Per-Declaration Strict CSS Rules ──────────────────────────────────────────

fn lint_style_block_css(
    ctx: &LintContext<'_>,
    file: &str,
    style: &StyleBlock,
    _tag: Option<&str>,
    out: &mut Vec<RawLintFinding>,
) {
    let graph = ctx.graph;
    let mut seen_longhands: BTreeMap<&'static str, (String, Span)> = BTreeMap::new();

    for decl in &style.declarations {
        let canon = canonical_prop_key(&decl.name);
        let raw_val = format_expr(&decl.value);

        // 1. `css-forbidden-property`: project-configured denylist.
        if ctx
            .config
            .forbidden_css_props
            .iter()
            .any(|p| canonical_prop_key(p) == canon)
        {
            out.push(RawLintFinding {
                rule_id: "css-forbidden-property",
                category: RuleCategory::Css,
                file: file.to_string(),
                line: decl.span.line,
                col: decl.span.col,
                message: format!("CSS property `{}` is forbidden by project configuration.", decl.name),
                hint: Some(format!("Remove `{}` or update `forbidden_css_props` in `dotwork.toml`.", decl.name)),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }

        // 2. `css-unknown-property`: typo & unknown CSS property detection.
        if !is_known_css_property(&canon) {
            let suggestion = suggest_css_property(&canon);
            let hint = match suggestion {
                Some(best) => format!("Did you mean `{best}`?"),
                None => "Use a valid standard CSS property or Paperclip shorthand (`radius`, `shadow`, `padding`, `font`, `border`).".to_string(),
            };
            out.push(RawLintFinding {
                rule_id: "css-unknown-property",
                category: RuleCategory::Css,
                file: file.to_string(),
                line: decl.span.line,
                col: decl.span.col,
                message: format!("Unknown CSS property `{}`.", decl.name),
                hint: Some(hint),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }

        // 3. `css-no-important`: ban `!important`.
        if raw_val.to_ascii_lowercase().contains("!important") {
            out.push(RawLintFinding {
                rule_id: "css-no-important",
                category: RuleCategory::Css,
                file: file.to_string(),
                line: decl.span.line,
                col: decl.span.col,
                message: format!("`!important` is disallowed on `{}` (Paperclip styles are zero-cascade).", decl.name),
                hint: Some("Remove `!important` and use explicit `style variant` or `override` rules.".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }

        // 4. `css-quoted-comma-list`: catches `"Geist, -apple-system, sans-serif"` (both inline and via token!).
        check_quoted_comma_list(graph, file, &canon, decl, out);

        // 5. `css-invalid-value`: missing length units & bogus keywords.
        check_css_value_validity(graph, file, &canon, decl, out);

        // 6. `css-shorthand-override`: shorthand clobbering an earlier longhand in the same block.
        if let Some(group) = longhand_group(&canon) {
            seen_longhands.insert(group, (decl.name.clone(), decl.span));
        } else if let Some(group) = shorthand_group(&canon) {
            if let Some((prev_name, prev_span)) = seen_longhands.get(group) {
                out.push(RawLintFinding {
                    rule_id: "css-shorthand-override",
                    category: RuleCategory::Css,
                    file: file.to_string(),
                    line: decl.span.line,
                    col: decl.span.col,
                    message: format!(
                        "Shorthand `{}` silently overrides earlier longhand `{}` on line {}.",
                        decl.name, prev_name, prev_span.line
                    ),
                    hint: Some(format!(
                        "Place `{}` before `{}` or combine them into a structured map.",
                        decl.name, prev_name
                    )),
                    related: vec![DiagnosticSpan {
                        file: file.to_string(),
                        line: prev_span.line,
                        col: prev_span.col,
                        label: format!("clobbered `{prev_name}`"),
                    }],
                    fix: None,
                    fix_context: None,
                });
            }
        }

        // 7. `css-no-transition-all` & `css-layout-animation`.
        if canon == "transition" || canon == "transition-property" {
            let lower = raw_val.to_ascii_lowercase();
            if lower.split(|c: char| !c.is_ascii_alphanumeric() && c != '-').any(|w| w == "all") {
                out.push(RawLintFinding {
                    rule_id: "css-no-transition-all",
                    category: RuleCategory::Css,
                    file: file.to_string(),
                    line: decl.span.line,
                    col: decl.span.col,
                    message: "Avoid `transition: all` — it triggers unintended animations and layout thrashing.".to_string(),
                    hint: Some("List only the explicit properties being transitioned (e.g. `background`, `color`, `transform`, `opacity`).".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            } else {
                for bad_prop in ["width", "height", "top", "left", "right", "bottom", "margin", "padding"] {
                    if lower
                        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                        .any(|w| w == bad_prop)
                    {
                        out.push(RawLintFinding {
                            rule_id: "css-layout-animation",
                            category: RuleCategory::Css,
                            file: file.to_string(),
                            line: decl.span.line,
                            col: decl.span.col,
                            message: format!(
                                "Transitioning layout property `{bad_prop}` triggers expensive layout reflow on every frame."
                            ),
                            hint: Some("Prefer GPU-composited `transform` and `opacity` transitions.".to_string()),
                            related: Vec::new(),
                            fix: None,
                            fix_context: None,
                        });
                        break;
                    }
                }
            }
        }

        // 8. Defensive CSS: `100vh` -> `100dvh`, deprecated `float`/`zoom`/obsolete vendor prefixes.
        if matches!(canon.as_str(), "height" | "min-height" | "max-height") {
            if let Expr::Measurement { value, unit } = &decl.value {
                if unit.eq_ignore_ascii_case("vh") && (*value - 100.0).abs() < 0.01 {
                    out.push(RawLintFinding {
                        rule_id: "css-defensive",
                        category: RuleCategory::Css,
                        file: file.to_string(),
                        line: decl.span.line,
                        col: decl.span.col,
                        message: format!("`{}: 100vh` clips behind mobile browser toolbars.", decl.name),
                        hint: Some("Use `100dvh` instead of `100vh` for resilient viewport height.".to_string()),
                        related: Vec::new(),
                        fix: Some(LintFix {
                            title: "Replace `100vh` with `100dvh`".to_string(),
                            file: file.to_string(),
                            start: 0,
                            end: 0,
                            line: decl.span.line,
                            col: decl.span.col,
                            target_text: Some("100vh".to_string()),
                            replacement: "100dvh".to_string(),
                            safe: true,
                        }),
                        fix_context: None,
                    });
                }
            }
        }
        if matches!(canon.as_str(), "float" | "clear" | "zoom" | "clip")
            || matches!(
                canon.as_str(),
                "-webkit-border-radius"
                    | "-moz-border-radius"
                    | "-webkit-box-shadow"
                    | "-moz-box-shadow"
                    | "-webkit-transition"
                    | "-moz-transition"
            )
        {
            out.push(RawLintFinding {
                rule_id: "css-defensive",
                category: RuleCategory::Css,
                file: file.to_string(),
                line: decl.span.line,
                col: decl.span.col,
                message: format!("Legacy/deprecated CSS property `{}`.", decl.name),
                hint: Some(match canon.as_str() {
                    "float" | "clear" => "Use `display: flex` or `display: grid` instead of CSS floats.".to_string(),
                    "clip" => "Use `clipPath` instead of deprecated `clip`.".to_string(),
                    _ => "Use the standard unprefixed CSS property.".to_string(),
                }),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }

        // 9. `css-negative-magic-margin`: negative margin beyond -1px hairline.
        if matches!(
            canon.as_str(),
            "margin" | "margin-top" | "margin-right" | "margin-bottom" | "margin-left"
        ) {
            if let Some(px) = extract_px(&decl.value) {
                if px < -1.0 {
                    out.push(RawLintFinding {
                        rule_id: "css-negative-magic-margin",
                        category: RuleCategory::Css,
                        file: file.to_string(),
                        line: decl.span.line,
                        col: decl.span.col,
                        message: format!("Negative margin `{}: {}` used as layout hack.", decl.name, raw_val),
                        hint: Some("Use flex/grid `gap`, `padding`, or alignment instead of negative margins.".to_string()),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }

        // 10. Opt-in RTL `css-logical-properties`.
        if ctx.config.require_logical_properties
            || ctx.config.effective_level("css-logical-properties", file)
                != paperclip::LintLevel::Off
        {
            if let Some(logical) = physical_to_logical(&canon) {
                out.push(RawLintFinding {
                    rule_id: "css-logical-properties",
                    category: RuleCategory::Css,
                    file: file.to_string(),
                    line: decl.span.line,
                    col: decl.span.col,
                    message: format!("Prefer logical property `{logical}` over physical `{}` for RTL support.", decl.name),
                    hint: Some(format!("Replace `{}` with `{logical}`.", decl.name)),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }

        // 11. `css-property-casing`: consistent camelCase inside `.pc` (ignoring `--vars` and `-webkit-*`).
        if !decl.name.starts_with('-') && decl.name.contains('-') {
            let camel = kebab_to_camel(&decl.name);
            out.push(RawLintFinding {
                rule_id: "css-property-casing",
                category: RuleCategory::Css,
                file: file.to_string(),
                line: decl.span.line,
                col: decl.span.col,
                message: format!("Use camelCase `{camel}` instead of kebab-case `{}` for consistency.", decl.name),
                hint: Some(format!("Rename `{}` to `{camel}`.", decl.name)),
                related: Vec::new(),
                fix: Some(LintFix {
                    title: format!("Rename `{}` to `{camel}`", decl.name),
                    file: file.to_string(),
                    start: 0,
                    end: 0,
                    line: decl.span.line,
                    col: decl.span.col,
                    target_text: Some(format!("{}:", decl.name)),
                    replacement: format!("{camel}:"),
                    safe: true,
                }),
                fix_context: None,
            });
        }
    }
}

/// Catch the real-world quoted comma-list trap:
/// `public token fontSans = "Geist, -apple-system, sans-serif"` (single `Expr::Str` containing commas)
/// used in `fontFamily` / `font.family`, instead of first-class `Expr::Comma` `"Geist", -apple-system, sans-serif`!
fn check_quoted_comma_list(
    graph: &PcGraph,
    file: &str,
    canon_prop: &str,
    decl: &Decl,
    out: &mut Vec<RawLintFinding>,
) {
    let target_expr: Option<(&str, &Expr)> = match (canon_prop, &decl.value) {
        ("font-family", e) => Some(("font-family", e)),
        ("font", Expr::Map(entries)) => entries
            .iter()
            .find(|(k, _)| k == "family")
            .map(|(_, v)| ("font.family", v)),
        ("transition", e) => Some(("transition", e)),
        _ => None,
    };
    let Some((label, expr)) = target_expr else {
        return;
    };

    // Check direct literal OR resolved token definition!
    let (resolved_file, resolved_span, resolved_expr, via_token) = match expr {
        Expr::Reference(path) | Expr::Var(path) => {
            if let Some((owner_file, tok)) = graph.resolve_token(file, path) {
                (owner_file, tok.span, &tok.value, Some(path.display()))
            } else {
                return;
            }
        }
        other => (file.to_string(), decl.span, other, None),
    };

    if let Expr::Str(s) = resolved_expr {
        if has_top_level_comma(s) {
            let suggested = format_unquoted_font_list(s);
            let msg = if let Some(ref tok_ref) = via_token {
                format!(
                    "`{label}` references token `{tok_ref}` whose value `\"{s}\"` is a single quoted string containing commas instead of a comma-separated list."
                )
            } else {
                format!(
                    "`{label}` value `\"{s}\"` is a single quoted string containing commas instead of a first-class comma-separated list."
                )
            };
            let mut related = Vec::new();
            if via_token.is_some() {
                related.push(DiagnosticSpan {
                    file: resolved_file.clone(),
                    line: resolved_span.line,
                    col: resolved_span.col,
                    label: "token defined as single quoted string here".to_string(),
                });
            }
            out.push(RawLintFinding {
                rule_id: "css-quoted-comma-list",
                category: RuleCategory::Css,
                file: file.to_string(),
                line: decl.span.line,
                col: decl.span.col,
                message: msg,
                hint: Some(format!(
                    "Write a first-class comma list without wrapping the whole list in quotes: `{suggested}`."
                )),
                related,
                fix: Some(LintFix {
                    title: format!("Convert to comma-separated list `{suggested}`"),
                    file: resolved_file,
                    start: 0,
                    end: 0,
                    line: resolved_span.line,
                    col: resolved_span.col,
                    target_text: Some(format!("\"{s}\"")),
                    replacement: suggested,
                    safe: true,
                }),
                fix_context: None,
            });
        }
    }
}

fn has_top_level_comma(s: &str) -> bool {
    let mut depth = 0usize;
    for ch in s.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

fn format_unquoted_font_list(raw: &str) -> String {
    raw.split(',')
        .map(|part| {
            let clean = part.trim().trim_matches('"').trim_matches('\'').trim();
            let is_generic = matches!(
                clean.to_ascii_lowercase().as_str(),
                "sans-serif"
                    | "serif"
                    | "monospace"
                    | "system-ui"
                    | "ui-sans-serif"
                    | "ui-serif"
                    | "ui-monospace"
                    | "-apple-system"
                    | "blinkmacsystemfont"
                    | "sfmono-regular"
                    | "cursive"
                    | "fantasy"
                    | "inherit"
            );
            if is_generic {
                clean.to_string()
            } else if clean.contains(' ')
                || clean.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                || !clean
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                format!("\"{clean}\"")
            } else {
                clean.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn check_css_value_validity(
    graph: &PcGraph,
    file: &str,
    canon_prop: &str,
    decl: &Decl,
    out: &mut Vec<RawLintFinding>,
) {
    let resolved = graph.resolve_expr(file, &decl.value);

    // 1. Unitless nonzero numbers on length-only properties (`padding: 8`, `width: 200`, `gap: 12`).
    if is_strict_length_property(canon_prop) {
        if let Expr::Number(n) = resolved {
            if n != 0.0 {
                out.push(RawLintFinding {
                    rule_id: "css-invalid-value",
                    category: RuleCategory::Css,
                    file: file.to_string(),
                    line: decl.span.line,
                    col: decl.span.col,
                    message: format!(
                        "`{}: {}` is missing a CSS length unit (browsers ignore unitless nonzero lengths).",
                        decl.name, n
                    ),
                    hint: Some(format!("Add a unit (e.g. `{}px`) or use a spacing token.", n)),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
    }

    // 2. Common bogus keyword mistakes (`display: vertical`, `alignItems: middle`, `fontWeight: semibold`, `position: center`).
    if let Some(kw) = resolved.as_str_like() {
        let lower = kw.trim().to_ascii_lowercase();
        let bad_hint: Option<&str> = match (canon_prop, lower.as_str()) {
            ("display", "vertical" | "horizontal" | "row" | "column" | "hidden") => {
                Some("Use `flex` + `flexDirection: column/row` (or `none` to hide).")
            }
            ("align-items" | "align-self", "middle" | "top" | "bottom" | "left" | "right") => {
                Some("Use `center`, `flex-start`, `flex-end`, `stretch`, or `baseline`.")
            }
            ("justify-content", "middle" | "top" | "bottom") => {
                Some("Use `center`, `flex-start`, `flex-end`, `space-between`, or `space-around`.")
            }
            ("position", "center" | "top" | "bottom" | "inline") => {
                Some("Valid `position` values are `static`, `relative`, `absolute`, `fixed`, `sticky`.")
            }
            ("font-weight", "semibold" | "medium" | "light" | "extrabold" | "thin" | "regular") => {
                Some("CSS `font-weight` expects numeric weights (`300`, `400`, `500`, `600`, `700`) or `normal`/`bold`.")
            }
            _ => None,
        };
        if let Some(hint) = bad_hint {
            out.push(RawLintFinding {
                rule_id: "css-invalid-value",
                category: RuleCategory::Css,
                file: file.to_string(),
                line: decl.span.line,
                col: decl.span.col,
                message: format!("Invalid CSS keyword `{kw}` for `{}`.", decl.name),
                hint: Some(hint.to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }
}

// ── Helpers & Compact CSS/HTML Domain Tables ──────────────────────────────────

fn is_interactive_html_tag(tag: &str) -> bool {
    matches!(tag, "button" | "a" | "input" | "select" | "textarea" | "summary")
}

fn is_block_html_tag(tag: &str) -> bool {
    matches!(
        tag,
        "div" | "section" | "article" | "header" | "footer" | "main" | "nav" | "aside" | "p"
            | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "table" | "form" | "pre"
            | "blockquote"
    )
}

fn has_text_or_slot(el: &ElementNode) -> bool {
    for ch in &el.children {
        match ch {
            ChildNode::Text { .. } | ChildNode::Slot { .. } | ChildNode::Insert { .. } => {
                return true;
            }
            ChildNode::Element(cel) => {
                if has_text_or_slot(cel) {
                    return true;
                }
            }
        }
    }
    false
}

fn element_has_pseudo_or_variant(
    comp: Option<&ComponentDecl>,
    el: &ElementNode,
    pseudo: &str,
    variant_substr: &str,
) -> bool {
    for st in &el.styles {
        if st.pseudo.as_deref() == Some(pseudo) {
            return true;
        }
        for combo in &st.variant_combos {
            for v in combo {
                if v.to_ascii_lowercase().contains(variant_substr) {
                    return true;
                }
            }
        }
    }
    if let Some(c) = comp {
        for v in &c.variants {
            let triggers = match &v.kind {
                VariantKind::Boolean { triggers, .. }
                | VariantKind::Exclusive { triggers, .. } => triggers,
            };
            for combo in triggers {
                for atom in combo {
                    if let paperclip::TriggerAtom::Str(s) = atom {
                        if s.contains(pseudo) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

fn creates_accidental_stacking_context(
    graph: &PcGraph,
    view: &ResolvedStyleView,
) -> Option<(String, Span)> {
    for prop in ["transform", "filter", "backdrop-filter", "perspective"] {
        if let Some((_, raw_name, _, sp, _)) = view.get(prop) {
            if view.keyword_value(graph, prop).as_deref() != Some("none") {
                return Some((raw_name.clone(), *sp));
            }
        }
    }
    if let Some((owner, raw_name, expr, sp, _)) = view.get("opacity") {
        if graph.resolve_expr(owner, expr).as_f64().is_some_and(|a| a < 1.0) {
            return Some((raw_name.clone(), *sp));
        }
    }
    None
}

fn longhand_group(canon: &str) -> Option<&'static str> {
    if canon.starts_with("padding-") {
        Some("padding")
    } else if canon.starts_with("margin-") {
        Some("margin")
    } else if canon.starts_with("background-") {
        Some("background")
    } else if canon.starts_with("border-top")
        || canon.starts_with("border-right")
        || canon.starts_with("border-bottom")
        || canon.starts_with("border-left")
        || canon == "border-color"
        || canon == "border-width"
        || canon == "border-style"
    {
        Some("border")
    } else if canon.starts_with("font-") {
        Some("font")
    } else {
        None
    }
}

fn shorthand_group(canon: &str) -> Option<&'static str> {
    match canon {
        "padding" => Some("padding"),
        "margin" => Some("margin"),
        "background" => Some("background"),
        "border" => Some("border"),
        "font" => Some("font"),
        _ => None,
    }
}

fn is_strict_length_property(canon: &str) -> bool {
    matches!(
        canon,
        "width"
            | "height"
            | "min-width"
            | "max-width"
            | "min-height"
            | "max-height"
            | "padding"
            | "padding-top"
            | "padding-right"
            | "padding-bottom"
            | "padding-left"
            | "margin"
            | "margin-top"
            | "margin-right"
            | "margin-bottom"
            | "margin-left"
            | "gap"
            | "row-gap"
            | "column-gap"
            | "border-radius"
            | "font-size"
            | "letter-spacing"
            | "top"
            | "right"
            | "bottom"
            | "left"
            | "inset"
    )
}

fn physical_to_logical(canon: &str) -> Option<&'static str> {
    match canon {
        "margin-left" => Some("marginInlineStart"),
        "margin-right" => Some("marginInlineEnd"),
        "padding-left" => Some("paddingInlineStart"),
        "padding-right" => Some("paddingInlineEnd"),
        "border-left" => Some("borderInlineStart"),
        "border-right" => Some("borderInlineEnd"),
        "left" => Some("insetInlineStart"),
        "right" => Some("insetInlineEnd"),
        _ => None,
    }
}

fn kebab_to_camel(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut upper_next = false;
    for ch in s.chars() {
        if ch == '-' {
            upper_next = true;
        } else if upper_next {
            out.push(ch.to_ascii_uppercase());
            upper_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// Exact finite-suffix CSS property recognizer (catches typos like `alignItem`, `fontWieght`,
/// `paddingToop`, `borderRaduis`, `flexDirecton` cleanly while allowing custom `--*` vars).
fn is_known_css_property(canon: &str) -> bool {
    if canon.starts_with("--") || canon.starts_with("-webkit-") || canon.starts_with("-moz-") {
        return true;
    }
    if let Some(rest) = canon.strip_prefix("margin-").or_else(|| canon.strip_prefix("padding-")) {
        return matches!(
            rest,
            "top" | "right" | "bottom" | "left" | "inline" | "inline-start" | "inline-end"
                | "block" | "block-start" | "block-end"
        );
    }
    if let Some(rest) = canon.strip_prefix("align-") {
        return matches!(rest, "items" | "self" | "content" | "tracks");
    }
    if let Some(rest) = canon.strip_prefix("justify-") {
        return matches!(rest, "items" | "self" | "content" | "tracks");
    }
    if let Some(rest) = canon.strip_prefix("place-") {
        return matches!(rest, "items" | "self" | "content");
    }
    if let Some(rest) = canon.strip_prefix("flex-") {
        return matches!(rest, "direction" | "wrap" | "flow" | "grow" | "shrink" | "basis");
    }
    if let Some(rest) = canon.strip_prefix("font-") {
        return matches!(
            rest,
            "family" | "size" | "weight" | "style" | "variant" | "variant-numeric"
                | "variant-caps" | "variant-ligatures" | "stretch" | "display"
                | "feature-settings" | "variation-settings" | "optical-sizing" | "kerning"
                | "synthesis" | "palette" | "size-adjust"
        );
    }
    if let Some(rest) = canon.strip_prefix("text-") {
        return matches!(
            rest,
            "align" | "align-last" | "decoration" | "decoration-color" | "decoration-line"
                | "decoration-style" | "decoration-thickness" | "underline-offset" | "transform"
                | "overflow" | "indent" | "shadow" | "wrap" | "rendering" | "emphasis"
                | "orientation" | "combine-upright" | "size-adjust" | "justify"
        );
    }
    if let Some(rest) = canon.strip_prefix("overflow-") {
        return matches!(rest, "x" | "y" | "wrap" | "anchor" | "clip-margin" | "inline" | "block");
    }
    if let Some(rest) = canon.strip_prefix("overscroll-") {
        return matches!(
            rest,
            "behavior" | "behavior-x" | "behavior-y" | "behavior-inline" | "behavior-block"
        );
    }
    if let Some(rest) = canon.strip_prefix("border-") {
        return matches!(
            rest,
            "width" | "style" | "color" | "radius" | "collapse" | "spacing" | "image"
                | "image-source" | "image-slice" | "image-width" | "image-outset"
                | "image-repeat" | "top" | "right" | "bottom" | "left" | "top-width"
                | "right-width" | "bottom-width" | "left-width" | "top-style" | "right-style"
                | "bottom-style" | "left-style" | "top-color" | "right-color" | "bottom-color"
                | "left-color" | "top-left-radius" | "top-right-radius" | "bottom-left-radius"
                | "bottom-right-radius" | "inline" | "inline-start" | "inline-end" | "block"
                | "block-start" | "block-end" | "start-start-radius" | "start-end-radius"
                | "end-start-radius" | "end-end-radius"
        );
    }
    if let Some(rest) = canon.strip_prefix("background-") {
        return matches!(
            rest,
            "color" | "image" | "position" | "position-x" | "position-y" | "size" | "repeat"
                | "origin" | "clip" | "attachment" | "blend-mode"
        );
    }
    if let Some(rest) = canon.strip_prefix("grid-") {
        return matches!(
            rest,
            "template" | "template-columns" | "template-rows" | "template-areas" | "auto-flow"
                | "auto-columns" | "auto-rows" | "column" | "column-start" | "column-end" | "row"
                | "row-start" | "row-end" | "area" | "gap" | "row-gap" | "column-gap"
        );
    }
    const OPEN_PREFIXES: &[&str] = &[
        "outline-",
        "scroll-",
        "scrollbar-",
        "transition-",
        "animation-",
        "transform-",
        "inset-",
        "column-",
        "list-style-",
        "container-",
        "mask-",
        "stroke-",
        "fill-",
        "word-",
        "line-",
        "box-",
        "clip-",
        "object-",
        "mix-",
        "touch-",
        "user-",
        "pointer-",
        "aspect-",
        "backdrop-",
        "caret-",
        "accent-",
        "appearance",
        "counter-",
        "table-",
        "caption-",
        "empty-",
        "page-",
        "break-",
        "shape-",
        "offset-",
        "timeline-",
        "view-",
        "anchor-",
    ];
    if OPEN_PREFIXES.iter().any(|p| canon.starts_with(p)) {
        return true;
    }
    CORE_CSS_PROPS.contains(&canon)
}

const CORE_CSS_PROPS: &[&str] = &[
    "display",
    "position",
    "top",
    "right",
    "bottom",
    "left",
    "inset",
    "width",
    "height",
    "min-width",
    "max-width",
    "min-height",
    "max-height",
    "padding",
    "margin",
    "gap",
    "row-gap",
    "column-gap",
    "flex",
    "grid",
    "order",
    "color",
    "background",
    "border",
    "corner-shape",
    "outline",
    "font",
    "opacity",
    "visibility",
    "overflow",
    "cursor",
    "z-index",
    "transform",
    "transition",
    "animation",
    "filter",
    "content",
    "resize",
    "isolation",
    "contain",
    "will-change",
    "white-space",
    "letter-spacing",
    "vertical-align",
    "direction",
    "unicode-bidi",
    "hyphens",
    "columns",
    "float",
    "clear",
    "zoom",
    "clip",
    "scale",
    "rotate",
    "translate",
    "perspective",
    "backface-visibility",
    "quotes",
    "orphans",
    "widows",
    "tab-size",
    "fill",
    "stroke",
    "src",
    "d",
    "x",
    "y",
    "r",
    "cx",
    "cy",
    "rx",
    "ry",
    "all",
];

fn suggest_css_property(unknown: &str) -> Option<&'static str> {
    const SUGGESTION_POOL: &[&str] = &[
        "display",
        "position",
        "width",
        "height",
        "minWidth",
        "maxWidth",
        "minHeight",
        "maxHeight",
        "padding",
        "margin",
        "gap",
        "rowGap",
        "columnGap",
        "flex",
        "flexDirection",
        "flexWrap",
        "flexShrink",
        "flexGrow",
        "alignItems",
        "alignSelf",
        "justifyContent",
        "gridTemplateColumns",
        "gridTemplateRows",
        "color",
        "background",
        "backgroundColor",
        "border",
        "borderColor",
        "borderWidth",
        "radius",
        "borderRadius",
        "shadow",
        "boxShadow",
        "font",
        "fontSize",
        "fontWeight",
        "fontFamily",
        "lineHeight",
        "letterSpacing",
        "textAlign",
        "textDecoration",
        "textOverflow",
        "whiteSpace",
        "opacity",
        "overflow",
        "overflowX",
        "overflowY",
        "cursor",
        "zIndex",
        "transform",
        "transition",
        "filter",
        "backdropFilter",
        "pointerEvents",
        "userSelect",
        "boxSizing",
        "objectFit",
        "aspectRatio",
        "overscrollBehavior",
    ];
    let mut best: Option<(&'static str, usize)> = None;
    for &cand in SUGGESTION_POOL {
        let cand_kebab = canonical_prop_key(cand);
        let dist = damerau_levenshtein(unknown, &cand_kebab);
        if dist <= 2 {
            if best.is_none_or(|(_, d)| dist < d) {
                best = Some((cand, dist));
            }
        }
    }
    best.map(|(c, _)| c)
}
