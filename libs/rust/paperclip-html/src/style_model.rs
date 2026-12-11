//! `target html` [`TargetStyleModel`]: full 38-property CSS inheritance table (from `legacy-paperclip`),
//! CSS `--*` custom property cascade, shorthand ↔ longhand decomposition, HTML User-Agent baselines,
//! meaningless UA-zero filtering, and pure layout no-op diagnostics.

use std::collections::BTreeMap;

use paperclip::{
    Appearance, BaselineProp, EnvironmentContext, IneffectiveHint, TargetStyleModel,
};
use serde_json::{json, Value};

/// Full 38 standard CSS inheritable properties (matching `legacy-paperclip`'s `inspect_node_styles.rs`).
pub const HTML_INHERITABLE_PROPS: &[&str] = &[
    "border-collapse",
    "border-spacing",
    "caption-side",
    "color",
    "cursor",
    "direction",
    "empty-cells",
    "font-family",
    "font-size",
    "font-style",
    "font-variant",
    "font-weight",
    "font-size-adjust",
    "font-stretch",
    "font",
    "letter-spacing",
    "line-height",
    "list-style-image",
    "list-style-position",
    "list-style-type",
    "list-style",
    "orphans",
    "quotes",
    "tab-size",
    "text-align",
    "text-align-last",
    "text-decoration-color",
    "text-indent",
    "text-justify",
    "text-shadow",
    "text-transform",
    "visibility",
    "white-space",
    "widows",
    "word-break",
    "word-spacing",
    "word-wrap",
    "overflow-wrap",
];

pub const HTML_SHORTHAND_MAP: &[(&str, &[&str])] = &[
    (
        "padding",
        &[
            "padding-top",
            "padding-right",
            "padding-bottom",
            "padding-left",
        ],
    ),
    (
        "margin",
        &["margin-top", "margin-right", "margin-bottom", "margin-left"],
    ),
    ("border", &["border-width", "border-style", "border-color"]),
    (
        "border-radius",
        &[
            "border-top-left-radius",
            "border-top-right-radius",
            "border-bottom-right-radius",
            "border-bottom-left-radius",
        ],
    ),
    (
        "font",
        &[
            "font-family",
            "font-size",
            "font-weight",
            "line-height",
            "letter-spacing",
        ],
    ),
    ("background", &["background-color", "background-image"]),
    ("gap", &["row-gap", "column-gap"]),
    ("inset", &["top", "right", "bottom", "left"]),
    ("overflow", &["overflow-x", "overflow-y"]),
];

#[derive(Debug, Default, Clone)]
pub struct HtmlStyleModel;

fn ua_prop(tag: &str, name: &str, value: &str) -> BaselineProp {
    BaselineProp {
        name: name.to_string(),
        value: json!(value),
        platform: "html".to_string(),
        label: format!("Browser Default (<{tag}>)"),
        raw_expr: None,
    }
}

fn format_px(v: f64) -> String {
    let rounded = (v * 100.0).round() / 100.0;
    if (rounded.fract()).abs() < 1e-6 {
        format!("{}px", rounded as i64)
    } else {
        format!("{rounded}px")
    }
}

impl TargetStyleModel for HtmlStyleModel {
    fn target_id(&self) -> &str {
        "html"
    }

    fn inheritable_properties(&self) -> (&'static str, &'static [&'static str]) {
        ("CSS Cascade", HTML_INHERITABLE_PROPS)
    }

    fn cascades_custom_vars(&self) -> bool {
        true
    }

    fn shorthand_map(&self) -> &'static [(&'static str, &'static [&'static str])] {
        HTML_SHORTHAND_MAP
    }

    fn resolve_baseline_defaults(
        &self,
        tag: &str,
        _args: &BTreeMap<String, Value>,
        env: &EnvironmentContext,
    ) -> Vec<BaselineProp> {
        let scale = env.text_scale.multiplier();
        let base_px = 16.0 * scale;
        let is_dark = env.appearance == Appearance::Dark;
        let ink = if is_dark { "#ffffff" } else { "#000000" };
        let link = if is_dark { "#60a5fa" } else { "#0000ee" };
        let btn_bg = if is_dark { "#3b3b3b" } else { "#efefef" };
        let btn_border = if is_dark { "#858585" } else { "#767676" };
        let input_bg = if is_dark { "#1e1e1e" } else { "#ffffff" };

        let mut out = Vec::new();
        let lower = tag.to_ascii_lowercase();
        match lower.as_str() {
            "div" | "section" | "article" | "header" | "footer" | "main" | "nav" | "aside" => {
                out.push(ua_prop(&lower, "display", "block"));
                out.push(ua_prop(&lower, "position", "static"));
                out.push(ua_prop(&lower, "color", ink));
                out.push(ua_prop(&lower, "font-size", &format_px(base_px)));
            }
            "span" | "text" | "label" => {
                out.push(ua_prop(&lower, "display", "inline"));
                out.push(ua_prop(&lower, "color", ink));
                out.push(ua_prop(&lower, "font-size", &format_px(base_px)));
            }
            "p" => {
                out.push(ua_prop("p", "display", "block"));
                out.push(ua_prop("p", "color", ink));
                out.push(ua_prop("p", "font-size", &format_px(base_px)));
                out.push(ua_prop("p", "margin", "1em 0"));
            }
            "h1" => {
                out.push(ua_prop("h1", "display", "block"));
                out.push(ua_prop("h1", "color", ink));
                out.push(ua_prop("h1", "font-size", &format_px(base_px * 2.0)));
                out.push(ua_prop("h1", "font-weight", "700"));
                out.push(ua_prop("h1", "margin", "0.67em 0"));
            }
            "h2" => {
                out.push(ua_prop("h2", "display", "block"));
                out.push(ua_prop("h2", "color", ink));
                out.push(ua_prop("h2", "font-size", &format_px(base_px * 1.5)));
                out.push(ua_prop("h2", "font-weight", "700"));
                out.push(ua_prop("h2", "margin", "0.83em 0"));
            }
            "h3" => {
                out.push(ua_prop("h3", "display", "block"));
                out.push(ua_prop("h3", "color", ink));
                out.push(ua_prop("h3", "font-size", &format_px(base_px * 1.17)));
                out.push(ua_prop("h3", "font-weight", "700"));
                out.push(ua_prop("h3", "margin", "1em 0"));
            }
            "h4" | "h5" | "h6" => {
                let mult = match lower.as_str() {
                    "h4" => 1.0,
                    "h5" => 0.83,
                    _ => 0.67,
                };
                out.push(ua_prop(&lower, "display", "block"));
                out.push(ua_prop(&lower, "color", ink));
                out.push(ua_prop(&lower, "font-size", &format_px(base_px * mult)));
                out.push(ua_prop(&lower, "font-weight", "700"));
            }
            "button" => {
                out.push(ua_prop("button", "display", "inline-block"));
                out.push(ua_prop("button", "background-color", btn_bg));
                out.push(ua_prop("button", "color", ink));
                out.push(ua_prop(
                    "button",
                    "border",
                    &format!("1px solid {btn_border}"),
                ));
                out.push(ua_prop("button", "padding", "1px 6px"));
                out.push(ua_prop("button", "font-size", &format_px(13.33 * scale)));
                out.push(ua_prop("button", "text-align", "center"));
                out.push(ua_prop("button", "cursor", "default"));
            }
            "a" => {
                out.push(ua_prop("a", "display", "inline"));
                out.push(ua_prop("a", "color", link));
                out.push(ua_prop("a", "text-decoration", "underline"));
                out.push(ua_prop("a", "cursor", "pointer"));
            }
            "input" | "textarea" | "select" => {
                out.push(ua_prop(&lower, "display", "inline-block"));
                out.push(ua_prop(&lower, "background-color", input_bg));
                out.push(ua_prop(&lower, "color", ink));
                out.push(ua_prop(
                    &lower,
                    "border",
                    &format!("1px solid {btn_border}"),
                ));
                out.push(ua_prop(&lower, "padding", "1px 2px"));
                out.push(ua_prop(&lower, "font-size", &format_px(13.33 * scale)));
            }
            "ul" | "ol" => {
                out.push(ua_prop(&lower, "display", "block"));
                out.push(ua_prop(&lower, "padding-left", "40px"));
                out.push(ua_prop(&lower, "margin", "1em 0"));
            }
            "strong" | "b" => {
                out.push(ua_prop(&lower, "font-weight", "700"));
            }
            "em" | "i" => {
                out.push(ua_prop(&lower, "font-style", "italic"));
            }
            "code" | "pre" => {
                out.push(ua_prop(&lower, "font-family", "monospace"));
            }
            _ => {
                out.push(ua_prop(&lower, "color", ink));
                out.push(ua_prop(&lower, "font-size", &format_px(base_px)));
            }
        }
        out
    }

    fn is_noop_runtime_default(&self, tag: &str, prop: &str, value: &str) -> bool {
        let lower_tag = tag.to_ascii_lowercase();
        let lower_val = value.trim().to_ascii_lowercase();
        match prop {
            "background-color" | "background" => {
                let is_transparent = lower_val == "transparent"
                    || lower_val == "rgba(0, 0, 0, 0)"
                    || lower_val == "rgba(0,0,0,0)";
                is_transparent && !matches!(lower_tag.as_str(), "button" | "input" | "select" | "textarea")
            }
            "border-width" | "border-radius" | "margin" | "padding" => {
                lower_val == "0px" || lower_val == "0"
            }
            "opacity" => lower_val == "1",
            "box-shadow" | "background-image" | "transform" | "filter" => lower_val == "none",
            _ => false,
        }
    }

    fn check_ineffective(
        &self,
        prop: &str,
        node_props: &BTreeMap<String, Value>,
        parent_props: &BTreeMap<String, Value>,
    ) -> Option<IneffectiveHint> {
        let display = node_props
            .get("display")
            .and_then(Value::as_str)
            .unwrap_or("block")
            .trim()
            .to_ascii_lowercase();
        let position = node_props
            .get("position")
            .and_then(Value::as_str)
            .unwrap_or("static")
            .trim()
            .to_ascii_lowercase();
        let parent_display = parent_props
            .get("display")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();

        let is_flex_or_grid = matches!(
            display.as_str(),
            "flex" | "inline-flex" | "grid" | "inline-grid"
        );
        let is_flex = matches!(display.as_str(), "flex" | "inline-flex");
        let is_grid = matches!(display.as_str(), "grid" | "inline-grid");

        match prop {
            "gap" | "row-gap" | "column-gap" | "align-items" | "justify-content" => {
                if !is_flex_or_grid {
                    return Some(IneffectiveHint {
                        code: "html.layout.requiresFlexOrGrid".to_string(),
                        message: format!(
                            "`{prop}` has no effect while `display` is `{display}`."
                        ),
                        suggested_fix: Some("Switch display to `flex` or `grid`.".to_string()),
                    });
                }
            }
            "flex-direction" | "flex-wrap" => {
                if !is_flex {
                    return Some(IneffectiveHint {
                        code: "html.layout.requiresFlex".to_string(),
                        message: format!(
                            "`{prop}` has no effect while `display` is `{display}`."
                        ),
                        suggested_fix: Some("Switch display to `flex`.".to_string()),
                    });
                }
            }
            "grid-template-columns" | "grid-template-rows" | "grid-auto-flow" => {
                if !is_grid {
                    return Some(IneffectiveHint {
                        code: "html.layout.requiresGrid".to_string(),
                        message: format!(
                            "`{prop}` has no effect while `display` is `{display}`."
                        ),
                        suggested_fix: Some("Switch display to `grid`.".to_string()),
                    });
                }
            }
            "top" | "right" | "bottom" | "left" | "inset" => {
                if position == "static" {
                    return Some(IneffectiveHint {
                        code: "html.layout.requiresPositioned".to_string(),
                        message: format!(
                            "`{prop}` has no effect while `position` is `static`."
                        ),
                        suggested_fix: Some("Switch position to `relative` or `absolute`.".to_string()),
                    });
                }
            }
            "z-index" => {
                let parent_flex_or_grid = matches!(
                    parent_display.as_str(),
                    "flex" | "inline-flex" | "grid" | "inline-grid"
                );
                if position == "static" && !parent_flex_or_grid {
                    return Some(IneffectiveHint {
                        code: "html.layout.zIndexRequiresPositioned".to_string(),
                        message: "`z-index` has no effect on a `position: static` non-flex/grid item.".to_string(),
                        suggested_fix: Some("Set `position: relative`.".to_string()),
                    });
                }
            }
            "width" | "height" => {
                if display == "inline" {
                    return Some(IneffectiveHint {
                        code: "html.layout.inlineIgnoresSize".to_string(),
                        message: format!(
                            "`{prop}` has no effect on a `display: inline` element."
                        ),
                        suggested_fix: Some("Switch display to `inline-block` or `block`.".to_string()),
                    });
                }
            }
            "flex-grow" | "flex-shrink" | "flex-basis" | "flex" => {
                if !parent_display.is_empty()
                    && !matches!(parent_display.as_str(), "flex" | "inline-flex")
                {
                    return Some(IneffectiveHint {
                        code: "html.layout.flexChildRequiresFlexParent".to_string(),
                        message: format!(
                            "`{prop}` has no effect because the parent container has `display: {parent_display}`."
                        ),
                        suggested_fix: Some("Switch parent container to `display: flex`.".to_string()),
                    });
                }
            }
            _ => {}
        }
        None
    }
}
