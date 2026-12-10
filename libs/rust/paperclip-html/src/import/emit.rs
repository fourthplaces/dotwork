//! Paperclip HTML and Native (`swiftui` / `compose`) emitters.

use std::collections::BTreeMap;

use super::{
    ImportTarget, IrChild, IrNode, decode_html_entities, escape_pc_string,
};

// ---------------------------------------------------------------------------
// Paperclip Emitters (HTML + Native SwiftUI / Compose)
// ---------------------------------------------------------------------------

pub(super) fn emit_ir_html(
    node: &IrNode,
    is_root: bool,
    indent: usize,
    prop_renames: &BTreeMap<String, String>,
    out: &mut String,
) {
    let pad = "  ".repeat(indent);
    let prefix = if is_root { "render " } else { "" };
    let is_component = node.component_ref.is_some();
    let attrs_str = if node.attrs.is_empty() {
        String::new()
    } else {
        let joined: Vec<String> = node
            .attrs
            .iter()
            .map(|(k, v)| {
                if is_component && (v == "true" || v == "false" || v.parse::<f64>().is_ok()) {
                    format!("{k}: {v}")
                } else {
                    format!("{k}: \"{}\"", escape_pc_string(&decode_html_entities(v)))
                }
            })
            .collect();
        format!("({})", joined.join(", "))
    };
    if let Some((ref ns, ref comp_name)) = node.component_ref {
        if node.extends_styles.is_empty()
            && node.base_styles.is_empty()
            && node.variant_styles.is_empty()
            && node.children.is_empty()
        {
            out.push_str(&format!("{pad}{ns}.{comp_name} {}{attrs_str}\n", node.name));
            return;
        }
        out.push_str(&format!("{pad}{ns}.{comp_name} {}{attrs_str} {{\n", node.name));
        emit_style_blocks(
            &node.extends_styles,
            &node.base_styles,
            &node.variant_styles,
            indent + 1,
            out,
        );
        for child in &node.children {
            emit_ir_child_html(child, indent + 1, prop_renames, out);
        }
        out.push_str(&format!("{pad}}}\n"));
        return;
    }
    // SVG `<text>` must omit `node.name` so Paperclip's `peek_is_text_element()` sees `text(` or `text {`
    // rather than mistaking the node name for a Paperclip `ChildNode::Text` identifier!
    if node.tag == "text" {
        out.push_str(&format!("{pad}{prefix}text{attrs_str} {{\n"));
    } else {
        out.push_str(&format!("{pad}{prefix}{} {}{attrs_str} {{\n", node.tag, node.name));
    }
    emit_style_blocks(
        &node.extends_styles,
        &node.base_styles,
        &node.variant_styles,
        indent + 1,
        out,
    );

    for child in &node.children {
        emit_ir_child_html(child, indent + 1, prop_renames, out);
    }

    out.push_str(&format!("{pad}}}\n"));
}

fn emit_ir_child_html(
    child: &IrChild,
    indent: usize,
    prop_renames: &BTreeMap<String, String>,
    out: &mut String,
) {
    let pad = "  ".repeat(indent);
    match child {
        IrChild::Element(el) => emit_ir_html(el, false, indent, prop_renames, out),
        IrChild::TextLiteral(s) => {
            out.push_str(&format!("{pad}text \"{}\"\n", escape_pc_string(s)));
        }
        IrChild::TextProp(p) => {
            let name = prop_renames.get(p).unwrap_or(p);
            out.push_str(&format!("{pad}text {name}\n"));
        }
        IrChild::Slot { name, fallback } => {
            if fallback.is_empty() {
                out.push_str(&format!("{pad}slot {name}\n"));
            } else {
                out.push_str(&format!("{pad}slot {name} {{\n"));
                for fc in fallback {
                    emit_ir_child_html(fc, indent + 1, prop_renames, out);
                }
                out.push_str(&format!("{pad}}}\n"));
            }
        }
    }
}

pub(super) fn emit_ir_native(
    node: &IrNode,
    is_root: bool,
    indent: usize,
    target: ImportTarget,
    prop_renames: &BTreeMap<String, String>,
    out: &mut String,
) {
    let pad = "  ".repeat(indent);
    let prefix = if is_root { "render " } else { "" };
    if let Some((ref ns, ref comp_name)) = node.component_ref {
        let attrs_str = if node.attrs.is_empty() {
            String::new()
        } else {
            let joined: Vec<String> = node
                .attrs
                .iter()
                .map(|(k, v)| {
                    if v == "true" || v == "false" || v.parse::<f64>().is_ok() {
                        format!("{k}: {v}")
                    } else {
                        format!("{k}: \"{}\"", escape_pc_string(&decode_html_entities(v)))
                    }
                })
                .collect();
            format!("({})", joined.join(", "))
        };
        if node.children.is_empty() {
            out.push_str(&format!("{pad}{ns}.{comp_name} {}{attrs_str}\n", node.name));
        } else {
            out.push_str(&format!("{pad}{ns}.{comp_name} {}{attrs_str} {{\n", node.name));
            for child in &node.children {
                emit_ir_child_native(child, indent + 1, target, prop_renames, out);
            }
            out.push_str(&format!("{pad}}}\n"));
        }
        return;
    }

    // Collapse raw `<svg>` subtrees into a clean SF Symbol `Image` in SwiftUI rather than 50 `EmptyView()` VStacks!
    if target == ImportTarget::SwiftUi && node.tag == "svg" {
        let sf_icon = infer_sf_symbol_for_svg(node);
        let (_, text_s) = split_native_styles(&node.base_styles, "Image", target);
        let (mut img_s, _) = split_native_styles(&node.base_styles, "Image", target);
        for (k, v) in text_s {
            img_s.entry(k).or_insert(v);
        }
        out.push_str(&format!("{pad}{prefix}Image(systemName: \"{sf_icon}\") {{\n"));
        emit_style_blocks(&[], &img_s, &BTreeMap::new(), indent + 1, out);
        out.push_str(&format!("{pad}}}\n"));
        return;
    }

    let is_text_only = !node.children.is_empty()
        && node
            .children
            .iter()
            .all(|c| matches!(c, IrChild::TextLiteral(_) | IrChild::TextProp(_)));
    let is_grid = matches!(
        node.base_styles.get("display").map(String::as_str),
        Some("grid" | "inline-grid")
    );
    let is_horizontal = (matches!(
        node.base_styles.get("display").map(String::as_str),
        Some("flex" | "inline-flex")
    ) && node.base_styles.get("flexDirection").map(String::as_str) != Some("column"))
        || is_grid;

    let native_tag = match (target, node.tag.as_str()) {
        (ImportTarget::SwiftUi, "button") => "Button",
        (ImportTarget::Compose, "button") => "Button",
        (_, "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "span" | "label") if is_text_only => {
            "Text"
        }
        (ImportTarget::SwiftUi, _) if is_horizontal => "HStack",
        (ImportTarget::SwiftUi, _) => "VStack",
        (ImportTarget::Compose, _) if is_horizontal => "Row",
        (ImportTarget::Compose, _) => "Column",
        (ImportTarget::Html, _) => "div",
    };

    let is_button = native_tag == "Button";
    let (mut container_base, text_base) = split_native_styles(&node.base_styles, native_tag, target);
    // Lower CSS `backdropFilter: blur(...)` to Paperclip's native SwiftUI Liquid Glass (`glass(fallback: ...)`)!
    if target == ImportTarget::SwiftUi && node.base_styles.contains_key("backdropFilter") {
        let fb = container_base
            .get("background")
            .filter(|bg| !bg.contains("gradient(") && !bg.contains("glass("))
            .cloned()
            .unwrap_or_else(|| "rgba(255, 255, 255, 0.08)".into());
        container_base.insert("background".into(), format!("glass(fallback: {fb})"));
    }
    let mut container_variants: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut text_variants: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (v, map) in &node.variant_styles {
        // Skip web-only pseudo states like `hover`/`focus` on native if empty after filtering.
        if matches!(v.as_str(), "hover" | "focus" | "focusWithin") {
            continue;
        }
        let (cb, tb) = split_native_styles(map, native_tag, target);
        if !cb.is_empty() {
            container_variants.insert(v.clone(), cb);
        }
        if !tb.is_empty() {
            text_variants.insert(v.clone(), tb);
        }
    }

    out.push_str(&format!("{pad}{prefix}{native_tag} {} {{\n", node.name));
    emit_style_blocks(&[], &container_base, &container_variants, indent + 1, out);

    if is_button && is_text_only {
        // Native `Button` wraps text in an explicit `Text` child so typography styles apply cleanly.
        let inner_pad = "  ".repeat(indent + 1);
        out.push_str(&format!("{inner_pad}Text {}Label {{\n", node.name));
        emit_style_blocks(&[], &text_base, &text_variants, indent + 2, out);
        for child in &node.children {
            emit_ir_child_native(child, indent + 2, target, prop_renames, out);
        }
        out.push_str(&format!("{inner_pad}}}\n"));
    } else if native_tag == "Text" {
        for child in &node.children {
            emit_ir_child_native(child, indent + 1, target, prop_renames, out);
        }
    } else {
        for child in &node.children {
            match child {
                IrChild::TextLiteral(_) | IrChild::TextProp(_) => {
                    let inner_pad = "  ".repeat(indent + 1);
                    out.push_str(&format!("{inner_pad}Text textNode {{\n"));
                    if !text_base.is_empty() || !text_variants.is_empty() {
                        emit_style_blocks(&[], &text_base, &text_variants, indent + 2, out);
                    }
                    emit_ir_child_native(child, indent + 2, target, prop_renames, out);
                    out.push_str(&format!("{inner_pad}}}\n"));
                }
                _ => emit_ir_child_native(child, indent + 1, target, prop_renames, out),
            }
        }
    }

    out.push_str(&format!("{pad}}}\n"));
}

fn emit_ir_child_native(
    child: &IrChild,
    indent: usize,
    target: ImportTarget,
    prop_renames: &BTreeMap<String, String>,
    out: &mut String,
) {
    let pad = "  ".repeat(indent);
    match child {
        IrChild::Element(el) => emit_ir_native(el, false, indent, target, prop_renames, out),
        IrChild::TextLiteral(s) => {
            out.push_str(&format!("{pad}text \"{}\"\n", escape_pc_string(s)));
        }
        IrChild::TextProp(p) => {
            let name = prop_renames.get(p).unwrap_or(p);
            out.push_str(&format!("{pad}text {name}\n"));
        }
        IrChild::Slot { name, fallback } => {
            if fallback.is_empty() {
                out.push_str(&format!("{pad}slot {name}\n"));
            } else {
                out.push_str(&format!("{pad}slot {name} {{\n"));
                for fc in fallback {
                    emit_ir_child_native(fc, indent + 1, target, prop_renames, out);
                }
                out.push_str(&format!("{pad}}}\n"));
            }
        }
    }
}

fn infer_sf_symbol_for_svg(node: &IrNode) -> &'static str {
    let hint = node
        .attrs
        .get("aria-label")
        .or_else(|| node.attrs.get("id"))
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| node.name.to_ascii_lowercase());
    if hint.contains("sun") || hint.contains("solar") || hint.contains("uv") {
        "sun.max.fill"
    } else if hint.contains("moon") || hint.contains("night") || hint.contains("twilight") {
        "moon.stars.fill"
    } else if hint.contains("wind") {
        "wind"
    } else if hint.contains("rain") || hint.contains("cloud") {
        "cloud.rain.fill"
    } else if hint.contains("wave") || hint.contains("audio") || hint.contains("sound") {
        "waveform"
    } else if hint.contains("radar") || hint.contains("map") || hint.contains("compass") {
        "location.north.circle.fill"
    } else if hint.contains("search") {
        "magnifyingglass"
    } else if hint.contains("play") {
        "play.fill"
    } else {
        "sparkles"
    }
}

fn split_native_styles(
    styles: &BTreeMap<String, String>,
    native_tag: &str,
    target: ImportTarget,
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let mut container = BTreeMap::new();
    let mut text = BTreeMap::new();

    for (k, v) in styles {
        let is_text_prop = matches!(
            k.as_str(),
            "color" | "fontSize" | "fontWeight" | "lineHeight" | "letterSpacing"
        );
        let is_container_prop = matches!(
            k.as_str(),
            "background"
                | "padding"
                | "paddingTop"
                | "paddingRight"
                | "paddingBottom"
                | "paddingLeft"
                | "paddingBlock"
                | "paddingInline"
                | "gap"
                | "borderRadius"
                | "borderWidth"
                | "borderColor"
                | "width"
                | "height"
                | "minWidth"
                | "minHeight"
                | "maxWidth"
                | "opacity"
                | "alignItems"
                | "justifyContent"
        );
        if native_tag == "Text" {
            if is_text_prop || is_container_prop {
                container.insert(k.clone(), v.clone());
            }
        } else if is_text_prop {
            text.insert(k.clone(), v.clone());
        } else if is_container_prop {
            // Compose 48dp touch target hygiene on Button.
            if target == ImportTarget::Compose
                && native_tag == "Button"
                && (k == "minHeight" || k == "minWidth")
                && v == "44px"
            {
                container.insert(k.clone(), "48px".into());
            } else {
                container.insert(k.clone(), v.clone());
            }
        }
    }
    if target == ImportTarget::SwiftUi
        && container.contains_key("borderRadius")
        && matches!(native_tag, "VStack" | "HStack" | "Button")
    {
        container.insert("cornerShape".into(), "squircle".into());
    }
    (container, text)
}

pub(super) fn emit_style_blocks(
    extends_styles: &[String],
    base: &BTreeMap<String, String>,
    variants: &BTreeMap<String, BTreeMap<String, String>>,
    indent: usize,
    out: &mut String,
) {
    let pad = "  ".repeat(indent);
    if !extends_styles.is_empty() || !base.is_empty() {
        if !extends_styles.is_empty() {
            let ext = extends_styles.join(", ");
            if base.is_empty() {
                out.push_str(&format!("{pad}style extends {ext}\n"));
            } else {
                out.push_str(&format!("{pad}style extends {ext} {{\n"));
                for (k, v) in base {
                    out.push_str(&format!("{pad}  {k}: {v}\n"));
                }
                out.push_str(&format!("{pad}}}\n"));
            }
        } else {
            out.push_str(&format!("{pad}style {{\n"));
            for (k, v) in base {
                out.push_str(&format!("{pad}  {k}: {v}\n"));
            }
            out.push_str(&format!("{pad}}}\n"));
        }
    }
    for (var_name, decls) in variants {
        if decls.is_empty() {
            continue;
        }
        out.push_str(&format!("{pad}style variant {var_name} {{\n"));
        for (k, v) in decls {
            out.push_str(&format!("{pad}  {k}: {v}\n"));
        }
        out.push_str(&format!("{pad}}}\n"));
    }
}

