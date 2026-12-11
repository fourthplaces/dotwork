//! Target-owned [`TargetStyleModel`] implementations for Apple SwiftUI (`target swiftui`)
//! and Android Jetpack Compose (`target compose`).
//!
//! Supplies environment-aware offline Platform Baselines (iPhone/iPad/macOS HIG Dynamic Type +
//! semantic system colors + SwiftUI Environment propagation; Android Material 3 typography +
//! light/dark `colorScheme` + `CompositionLocal` propagation) that seamlessly upgrade to live
//! runtime truth when a Simulator / Emulator / Device surface is attached.

use std::collections::BTreeMap;

use paperclip::{
    Appearance, BaselineProp, ContrastLevel, EnvironmentContext, TargetStyleModel,
};
use serde_json::{json, Value};

// ── Apple SwiftUI (iOS / iPadOS / macOS HIG) ─────────────────────────────────

pub const SWIFTUI_INHERITABLE_PROPS: &[&str] = &[
    "color",
    "tint",
    "font",
    "font-family",
    "font-size",
    "font-weight",
    "text-style",
    "font-design",
    "text-align",
    "line-limit",
    "control-size",
    "disabled",
];

pub const NATIVE_SHORTHAND_MAP: &[(&str, &[&str])] = &[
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
        "font",
        &[
            "font-family",
            "font-size",
            "font-weight",
            "line-height",
            "letter-spacing",
        ],
    ),
    ("border", &["border-width", "border-style", "border-color"]),
    ("background", &["background-color", "background-image"]),
];

#[derive(Debug, Default, Clone)]
pub struct SwiftUiStyleModel;

fn fmt_pt(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if (r.fract()).abs() < 1e-6 {
        format!("{}pt", r as i64)
    } else {
        format!("{r}pt")
    }
}

fn swift_prop(platform_label: &str, tag: &str, name: &str, value: &str, raw: Option<&str>) -> BaselineProp {
    BaselineProp {
        name: name.to_string(),
        value: json!(value),
        platform: "swiftui".to_string(),
        label: format!("{platform_label} Default ({tag})"),
        raw_expr: raw.map(str::to_string),
    }
}

impl TargetStyleModel for SwiftUiStyleModel {
    fn target_id(&self) -> &str {
        "swiftui"
    }

    fn inheritable_properties(&self) -> (&'static str, &'static [&'static str]) {
        ("SwiftUI Environment", SWIFTUI_INHERITABLE_PROPS)
    }

    fn shorthand_map(&self) -> &'static [(&'static str, &'static [&'static str])] {
        NATIVE_SHORTHAND_MAP
    }

    fn is_stacked_wrapper_prop(&self, prop: &str) -> bool {
        matches!(prop, "background" | "background-color" | "padding" | "border")
    }

    fn resolve_baseline_defaults(
        &self,
        tag: &str,
        args: &BTreeMap<String, Value>,
        env: &EnvironmentContext,
    ) -> Vec<BaselineProp> {
        let is_mac = env
            .device_class
            .as_deref()
            .is_some_and(|d| d.eq_ignore_ascii_case("macos") || d.eq_ignore_ascii_case("mac"));
        let platform_label = if is_mac { "macOS" } else { "iOS" };
        let is_dark = env.appearance == Appearance::Dark;
        let high_contrast = env.contrast == ContrastLevel::Increased;
        let scale = env.text_scale.multiplier();

        // Apple HIG Dynamic Type Body base size (17pt on iPhone/iPad, 13pt on macOS)
        let body_pt = (if is_mac { 13.0 } else { 17.0 }) * scale;
        let primary_color = if is_dark { "#ffffff" } else { "#000000" };
        let secondary_color = if is_dark {
            if high_contrast { "#ebebf5b3" } else { "#ebebf599" }
        } else if high_contrast {
            "#3c3c43b3"
        } else {
            "#3c3c4399"
        };
        let system_bg = if is_dark { "#000000" } else { "#ffffff" };
        let grouped_bg = if is_dark { "#1c1c1e" } else { "#f2f2f7" };
        let accent_tint = env.theme_seed.as_deref().unwrap_or(match (is_dark, high_contrast) {
            (false, false) => "#007aff",
            (false, true) => "#0040dd",
            (true, false) => "#0a84ff",
            (true, true) => "#409cff",
        });

        let mut out = Vec::new();
        match tag {
            "Text" | "text" | "Label" => {
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "font-family",
                    "SF Pro",
                    Some(".system(.body)"),
                ));
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "font-size",
                    &fmt_pt(body_pt),
                    Some(".body"),
                ));
                out.push(swift_prop(platform_label, tag, "font-weight", "400", Some(".regular")));
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "color",
                    primary_color,
                    Some(".primary"),
                ));
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "text-align",
                    "leading",
                    Some(".leading"),
                ));
            }
            "Button" => {
                let button_style = args
                    .get("buttonStyle")
                    .and_then(Value::as_str)
                    .unwrap_or("automatic");
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "font-family",
                    "SF Pro",
                    Some(".system(.body)"),
                ));
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "font-size",
                    &fmt_pt(body_pt),
                    Some(".body"),
                ));
                if button_style == "borderedProminent" {
                    out.push(swift_prop(
                        platform_label,
                        tag,
                        "background-color",
                        accent_tint,
                        Some(".tint"),
                    ));
                    out.push(swift_prop(
                        platform_label,
                        tag,
                        "color",
                        "#ffffff",
                        Some(".white"),
                    ));
                    out.push(swift_prop(
                        platform_label,
                        tag,
                        "border-radius",
                        if is_mac { "6pt" } else { "12pt" },
                        Some(".borderedProminent"),
                    ));
                } else {
                    out.push(swift_prop(
                        platform_label,
                        tag,
                        "color",
                        accent_tint,
                        Some(".tint"),
                    ));
                }
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "min-height",
                    if is_mac { "22pt" } else { "44pt" },
                    Some("HIG min tap target"),
                ));
            }
            "VStack" | "LazyVStack" => {
                out.push(swift_prop(platform_label, tag, "gap", "8pt", Some("default spacing")));
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "align-items",
                    "center",
                    Some(".center"),
                ));
            }
            "HStack" | "LazyHStack" => {
                out.push(swift_prop(platform_label, tag, "gap", "8pt", Some("default spacing")));
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "align-items",
                    "center",
                    Some(".center"),
                ));
            }
            "ZStack" => {
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "align-items",
                    "center",
                    Some(".center"),
                ));
            }
            "TextField" | "SecureField" | "TextEditor" => {
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "font-size",
                    &fmt_pt(body_pt),
                    Some(".body"),
                ));
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "color",
                    primary_color,
                    Some(".primary"),
                ));
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "min-height",
                    if is_mac { "24pt" } else { "34pt" },
                    None,
                ));
            }
            "List" | "Form" => {
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "background-color",
                    grouped_bg,
                    Some(".systemGroupedBackground"),
                ));
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "color",
                    primary_color,
                    Some(".primary"),
                ));
            }
            "NavigationStack" | "TabView" | "ScrollView" => {
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "background-color",
                    system_bg,
                    Some(".systemBackground"),
                ));
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "tint",
                    accent_tint,
                    Some(".accentColor"),
                ));
            }
            "Divider" => {
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "background-color",
                    secondary_color,
                    Some(".separator"),
                ));
                out.push(swift_prop(platform_label, tag, "height", "0.5pt", None));
            }
            "Toggle" | "Slider" | "ProgressView" => {
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "tint",
                    accent_tint,
                    Some(".tint"),
                ));
            }
            _ => {
                out.push(swift_prop(
                    platform_label,
                    tag,
                    "color",
                    primary_color,
                    Some(".primary"),
                ));
            }
        }
        out
    }
}

// ── Android Jetpack Compose (Material 3) ─────────────────────────────────────

pub const COMPOSE_INHERITABLE_PROPS: &[&str] = &[
    "color",
    "font",
    "font-family",
    "font-size",
    "font-weight",
    "line-height",
    "letter-spacing",
    "text-align",
    "layout-direction",
];

#[derive(Debug, Default, Clone)]
pub struct ComposeStyleModel;

fn fmt_sp(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if (r.fract()).abs() < 1e-6 {
        format!("{}sp", r as i64)
    } else {
        format!("{r}sp")
    }
}

fn compose_prop(tag: &str, name: &str, value: &str, raw: Option<&str>) -> BaselineProp {
    BaselineProp {
        name: name.to_string(),
        value: json!(value),
        platform: "compose".to_string(),
        label: format!("Material 3 Default ({tag})"),
        raw_expr: raw.map(str::to_string),
    }
}

impl TargetStyleModel for ComposeStyleModel {
    fn target_id(&self) -> &str {
        "compose"
    }

    fn inheritable_properties(&self) -> (&'static str, &'static [&'static str]) {
        ("CompositionLocal", COMPOSE_INHERITABLE_PROPS)
    }

    fn shorthand_map(&self) -> &'static [(&'static str, &'static [&'static str])] {
        NATIVE_SHORTHAND_MAP
    }

    fn is_stacked_wrapper_prop(&self, prop: &str) -> bool {
        matches!(prop, "background" | "background-color" | "padding" | "border")
    }

    fn resolve_baseline_defaults(
        &self,
        tag: &str,
        _args: &BTreeMap<String, Value>,
        env: &EnvironmentContext,
    ) -> Vec<BaselineProp> {
        let is_dark = env.appearance == Appearance::Dark;
        let scale = env.text_scale.multiplier();

        let primary = env
            .theme_seed
            .as_deref()
            .unwrap_or(if is_dark { "#d0bcff" } else { "#6750a4" });
        let on_primary = if is_dark { "#381e72" } else { "#ffffff" };
        let surface = if is_dark { "#141218" } else { "#fef7ff" };
        let surface_container = if is_dark { "#211f26" } else { "#f3edf7" };
        let on_surface = if is_dark { "#e6e0e9" } else { "#1d1b20" };
        let outline = if is_dark { "#938f99" } else { "#79747e" };

        let mut out = Vec::new();
        match tag {
            "Text" | "text" => {
                out.push(compose_prop(
                    tag,
                    "font-family",
                    "Roboto",
                    Some("MaterialTheme.typography.bodyLarge"),
                ));
                out.push(compose_prop(
                    tag,
                    "font-size",
                    &fmt_sp(16.0 * scale),
                    Some("bodyLarge"),
                ));
                out.push(compose_prop(
                    tag,
                    "line-height",
                    &fmt_sp(24.0 * scale),
                    Some("bodyLarge"),
                ));
                out.push(compose_prop(
                    tag,
                    "color",
                    on_surface,
                    Some("LocalContentColor"),
                ));
            }
            "Button" => {
                out.push(compose_prop(
                    tag,
                    "background-color",
                    primary,
                    Some("colorScheme.primary"),
                ));
                out.push(compose_prop(
                    tag,
                    "color",
                    on_primary,
                    Some("colorScheme.onPrimary"),
                ));
                out.push(compose_prop(
                    tag,
                    "font-size",
                    &fmt_sp(14.0 * scale),
                    Some("labelLarge"),
                ));
                out.push(compose_prop(tag, "font-weight", "500", Some("FontWeight.Medium")));
                out.push(compose_prop(tag, "min-height", "40dp", Some("ButtonDefaults.MinHeight")));
                out.push(compose_prop(tag, "border-radius", "20dp", Some("CircleShape")));
                out.push(compose_prop(tag, "padding", "8dp 24dp", Some("ButtonDefaults.ContentPadding")));
            }
            "Card" => {
                out.push(compose_prop(
                    tag,
                    "background-color",
                    surface_container,
                    Some("colorScheme.surfaceContainerHighest"),
                ));
                out.push(compose_prop(tag, "color", on_surface, Some("colorScheme.onSurface")));
                out.push(compose_prop(tag, "border-radius", "12dp", Some("shapes.medium")));
            }
            "Surface" | "Scaffold" => {
                out.push(compose_prop(tag, "background-color", surface, Some("colorScheme.surface")));
                out.push(compose_prop(tag, "color", on_surface, Some("colorScheme.onSurface")));
            }
            "Column" | "Row" | "LazyColumn" | "LazyRow" => {
                out.push(compose_prop(tag, "gap", "0dp", Some("Arrangement.Start")));
                out.push(compose_prop(tag, "align-items", "start", Some("Alignment.Start")));
            }
            "TextField" => {
                out.push(compose_prop(
                    tag,
                    "background-color",
                    surface_container,
                    Some("colorScheme.surfaceContainerHighest"),
                ));
                out.push(compose_prop(tag, "color", on_surface, Some("colorScheme.onSurface")));
                out.push(compose_prop(tag, "min-height", "56dp", Some("TextFieldDefaults.MinHeight")));
            }
            "HorizontalDivider" => {
                out.push(compose_prop(tag, "background-color", outline, Some("colorScheme.outlineVariant")));
                out.push(compose_prop(tag, "height", "1dp", Some("DividerDefaults.Thickness")));
            }
            _ => {
                out.push(compose_prop(tag, "color", on_surface, Some("LocalContentColor")));
            }
        }
        out
    }
}
