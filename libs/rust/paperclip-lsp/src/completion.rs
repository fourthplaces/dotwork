//! Context-aware completions (`textDocument/completion`) for Paperclip v2 (`.pc`) files:
//! - Tokens via `var(alias.tok)`, `var(`, and bare `alias.tok` (including nested namespaces)
//! - `extends` style mixins (local + imported)
//! - Component props & variants inside `Component(...)` call arguments
//! - Variants inside `style variant ...` and `token variant ...`
//! - Triggers inside `trigger { ... }`
//! - CSS & Paperclip v2 style properties inside `style { ... }`
//! - Keywords, target schema elements, docco annotations, and relative `.pc` import paths.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use paperclip::serialize::format_expr;
use paperclip::{
    extract_discriminated_union, infer_component_interface, ComponentDecl, Document, NamespaceDecl,
    PackageFileLoader, PcGraph, TypeExpr, VariantKind,
};

use crate::colors::expr_to_color;
use crate::protocol::{completion_kind, CompletionItem, MarkupContent, Position};
use crate::text_index::{is_ident_char, normalize_path};
use crate::workspace::Workspace;

const TOP_LEVEL_KEYWORDS: &[(&str, &str)] = &[
    ("target", "Declare target renderer (html, any, dotwork/skin, dotwork/brushwork)"),
    ("import", "Import another `.pc` file as a namespace alias"),
    ("public", "Export a token, style, trigger, variant, namespace, or component"),
    ("component", "Declare a reusable Paperclip component"),
    ("token", "Declare a design token (`token ink = #fff` or `token { ... }`)"),
    ("type", "Declare a named portable record, enum, or discriminated union (`public type Border = { ... }`)"),
    ("style", "Declare a reusable style mixin"),
    ("trigger", "Declare a reusable interaction/media trigger"),
    ("variant", "Declare a document-level theme/density variant"),
    ("transition", "Declare a named reusable transition preset"),
    ("namespace", "Group related tokens, styles, or triggers into a namespace"),
];

const COMPONENT_BODY_KEYWORDS: &[(&str, &str)] = &[
    ("prop", "Declare a component property (`prop title = \"Hello\"`)"),
    ("namespace", "Group component props under a dotted namespace"),
    ("variant", "Declare a boolean or exclusive (`a | b`) component variant"),
    ("transition", "Declare a spring/curve transition between variants"),
    ("blend", "Drive variant blending from a continuous driver like `scroll`"),
    ("render", "Define the component's root rendered element"),
    ("script", "Attach a host script binding"),
];

const RENDER_BODY_KEYWORDS: &[(&str, &str)] = &[
    ("style", "Declare zero-cascade styles (`style { ... }`, `style extends ...`, `style variant ...`, `style global \"...\" { ... }`)"),
    ("global", "Explicitly style descendant targets (`style global \"...\" { ... }`) — audited by `style-global-escape`"),
    ("slot", "Declare a named child insertion slot (`slot children { style { ... } }`)"),
    ("insert", "Insert children into a component's named slot"),
    ("override", "Override styles/props on a nested named element"),
    ("text", "Render a text node (`text \"Hello\"` or `text propName`)"),
    ("extends", "Inherit declarations from a style mixin"),
    ("variant", "Scope a style block to a variant combination"),
];

const PORTABLE_TRIGGER_DOCS: &[(&str, &str)] = &[
    ("open", "Portable open-state trigger (`:open` / `[open]` on HTML, native disclosure/sheet open state)"),
    ("focusWithin", "Portable descendant-focus trigger (`:focus-within` on HTML)"),
    ("disabled", "Portable disabled-state trigger (`:disabled` on HTML, native disabled state)"),
    ("checked", "Portable checked/selected trigger (`:checked` on HTML, native toggle/check state)"),
];

const CSS_PROPERTIES: &[(&str, &str)] = &[
    ("display", "Layout display mode (flex, grid, block, inline-flex, none)"),
    ("flex-direction", "Main axis direction (row, column)"),
    ("flexDirection", "Main axis direction (row, column)"),
    ("align-items", "Cross-axis alignment (center, stretch, flex-start, flex-end)"),
    ("alignItems", "Cross-axis alignment (center, stretch, flex-start, flex-end)"),
    ("justify-content", "Main-axis alignment (flex-start, center, space-between)"),
    ("justifyContent", "Main-axis alignment (flex-start, center, space-between)"),
    ("gap", "Spacing between flex/grid children"),
    ("padding", "Inner spacing (length or `{ x: ..., y: ... }`)"),
    ("margin", "Outer spacing"),
    ("width", "Element width"),
    ("height", "Element height"),
    ("min-width", "Minimum width"),
    ("minWidth", "Minimum width"),
    ("max-width", "Maximum width"),
    ("maxWidth", "Maximum width"),
    ("min-height", "Minimum height"),
    ("minHeight", "Minimum height"),
    ("max-height", "Maximum height"),
    ("maxHeight", "Maximum height"),
    ("position", "Positioning scheme (relative, absolute, fixed, sticky)"),
    ("top", "Top inset offset"),
    ("right", "Right inset offset"),
    ("bottom", "Bottom inset offset"),
    ("left", "Left inset offset"),
    ("inset", "All-sides inset shorthand"),
    ("z-index", "Stacking order"),
    ("zIndex", "Stacking order"),
    ("background", "Background color, gradient, or token"),
    ("background-color", "Background fill color"),
    ("backgroundColor", "Background fill color"),
    ("color", "Foreground / text color"),
    ("border", "Border shorthand or `{ width, style, color }`"),
    ("border-color", "Border color"),
    ("borderColor", "Border color"),
    ("border-radius", "Corner radius"),
    ("borderRadius", "Corner radius"),
    ("cornerShape", "CSS Borders 4 corner curve (`squircle` | `round`)"),
    ("radius", "Paperclip corner radius shorthand"),
    ("box-shadow", "Box shadow"),
    ("boxShadow", "Box shadow"),
    ("shadow", "Paperclip structured shadow (`{ x, y, blur, color }`)"),
    ("font", "Paperclip structured font (`{ family, size, weight }`)"),
    ("font-family", "Font family list"),
    ("fontFamily", "Font family list"),
    ("font-size", "Font size"),
    ("fontSize", "Font size"),
    ("font-weight", "Font weight"),
    ("fontWeight", "Font weight"),
    ("line-height", "Line height"),
    ("lineHeight", "Line height"),
    ("letter-spacing", "Letter tracking"),
    ("letterSpacing", "Letter tracking"),
    ("text-align", "Text horizontal alignment"),
    ("textAlign", "Text horizontal alignment"),
    ("text-transform", "Text capitalization"),
    ("textTransform", "Text capitalization"),
    ("white-space", "Whitespace handling"),
    ("whiteSpace", "Whitespace handling"),
    ("text-overflow", "Text overflow clipping (ellipsis)"),
    ("textOverflow", "Text overflow clipping (ellipsis)"),
    ("opacity", "Element opacity (0..1)"),
    ("overflow", "Overflow behavior (hidden, auto, scroll, visible)"),
    ("overflow-x", "Horizontal overflow"),
    ("overflowX", "Horizontal overflow"),
    ("overflow-y", "Vertical overflow"),
    ("overflowY", "Vertical overflow"),
    ("cursor", "Mouse cursor style (pointer, default, grab)"),
    ("transition", "CSS transition shorthand"),
    ("transform", "2D/3D transform or `{ x, y, scale, rotate }`"),
    ("backdrop-filter", "Backdrop blur/filter effect"),
    ("backdropFilter", "Backdrop blur/filter effect"),
    ("grid-template-columns", "CSS grid column tracks"),
    ("gridTemplateColumns", "CSS grid column tracks"),
    ("grid-template-rows", "CSS grid row tracks"),
    ("gridTemplateRows", "CSS grid row tracks"),
    ("grid-column", "Grid column placement"),
    ("gridColumn", "Grid column placement"),
    ("grid-row", "Grid row placement"),
    ("gridRow", "Grid row placement"),
    ("flex", "Flex grow/shrink/basis shorthand"),
    ("flex-shrink", "Flex shrink factor"),
    ("flexShrink", "Flex shrink factor"),
    ("flex-grow", "Flex grow factor"),
    ("flexGrow", "Flex grow factor"),
];

const DOC_ANNOTATIONS: &[(&str, &str)] = &[
    ("@frame", "Canvas artboard bounds: `@frame(x: 0, y: 0, width: 480, height: 320)`"),
    ("@id", "Stable identifier for exported bundles/components: `@id(\"my-id\")`"),
    ("@label", "Human-readable display label in Studio: `@label(\"My Component\")`"),
    ("@description", "Component or token description"),
    ("@hidden", "Hide prop or component from Studio inspector"),
    ("@control", "Designer Lego control override: `@control(\"slider\" | \"number\" | \"segmented\" | \"select\" | \"pills\" | \"toggle\" | \"color\" | \"vec2\" | \"quad\" | \"angle\" | \"text\")`"),
    ("@min", "Minimum numeric bound for Studio sliders & scrub boxes: `@min(0)`"),
    ("@max", "Maximum numeric bound for Studio sliders & scrub boxes: `@max(100)`"),
    ("@step", "Step increment for Studio sliders & scrub boxes: `@step(0.05)`"),
    ("@sweet", "Recommended Explore/Roll sweet-spot range: `@sweet(0.3..1)`"),
    ("@range", "Combined numeric range hint: `@range(0..100)`"),
    ("@unit", "Display & serialization unit hint: `@unit(\"px\")`"),
    ("@row", "Group sibling props onto a compact 2-up/3-up horizontal row: `@row(\"dims\")`"),
    ("@group", "Group props into a named Inspector section: `@group(\"Motion\")`"),
    ("@role", "Semantic token/color role hint: `@role(\"accent\")`"),
];

const PORTABLE_PRIMITIVE_TYPES: &[(&str, &str)] = &[
    ("string", "UTF-8 text string (`string` / `String` / `String`)"),
    ("int", "Whole integer (`number` / `Int` / `Int`)"),
    ("number", "Floating-point scalar (`number` / `Double` / `Float`)"),
    ("bool", "Boolean flag (`boolean` / `Bool` / `Boolean`)"),
    ("color", "Semantic color (`string` / `Color` / `Color`)"),
    ("length", "Dimension length (`PcLength` / `CGFloat` / `Dp`)"),
    ("percent", "Percentage value (`PcLength` / `Double` / `Float`)"),
    ("angle", "Angular value (`PcAngle` / `Angle` / `Float`)"),
    ("insets", "4-sided spacing quad (`PcInsets` / `EdgeInsets` / `PaddingValues`)"),
    ("vec2", "2D numeric pair (`[number, number]` / `CGPoint` / `Offset`)"),
    ("vec3", "3D numeric triple (`[number, number, number]` / `SIMD3<Double>` / `Triple`)"),
    ("seed", "Deterministic PRNG seed (`number | string` / `Int` / `Long`)"),
    ("asset", "Static media/font asset path (`string` / `String` / `String`)"),
];

pub fn complete(ws: &mut Workspace, doc_path: &str, pos: Position) -> Vec<CompletionItem> {
    let norm = normalize_path(doc_path);
    let Some(open) = ws.open_docs.get(&norm).cloned() else {
        return Vec::new();
    };
    let offset = open.index.offset_at(&open.text, pos);
    let line_start = open.index.line_start(pos.line as usize);
    let line_prefix = &open.text[line_start..offset];
    let text_before = &open.text[..offset];

    // 1. Inside `import "..."` string -> complete relative `.pc` paths
    if let Some(prefix) = import_string_prefix(line_prefix) {
        return complete_import_paths(&norm, prefix);
    }

    // 2. Inside doc comment `@...` -> complete docco annotations
    if is_inside_doc_comment(text_before) && line_prefix.trim_end().contains('@') {
        return DOC_ANNOTATIONS
            .iter()
            .map(|(name, desc)| CompletionItem {
                label: (*name).to_string(),
                kind: completion_kind::KEYWORD,
                detail: Some("Paperclip doc annotation".to_string()),
                documentation: Some(MarkupContent::markdown(*desc)),
                insert_text: None,
                sort_text: None,
            })
            .collect();
    }

    let graph = ws.load_graph_tolerant_at(&norm, Some(offset));
    let doc = graph
        .as_ref()
        .and_then(|g| g.documents.get(&norm).map(|d| (**d).clone()))
        .or_else(|| ws.parse_tolerant_at(&norm, &open.text, Some(offset)));

    // 3. Inside `var(...)` -> token completions
    if let Some(inner) = unclosed_var_prefix(line_prefix) {
        if let (Some(ref g), Some(ref d)) = (&graph, &doc) {
            return complete_tokens(g, &norm, d, inner);
        }
        return Vec::new();
    }

    // 4. After `extends ` -> style mixin completions (only in style contexts)
    if let Some(ext_prefix) = extends_prefix(line_prefix) {
        let before_extends = line_prefix
            .rfind("extends")
            .map(|i| line_prefix[..i].trim_start())
            .unwrap_or("");
        let is_style_extends = before_extends.starts_with("style")
            || before_extends.starts_with("public style")
            || is_inside_style_block(text_before);
        if is_style_extends {
            if let (Some(ref g), Some(ref d)) = (&graph, &doc) {
                return complete_style_mixins(g, &norm, d, ext_prefix);
            }
            return Vec::new();
        }
        // Non-style element `extends` (e.g. `Scene act2 extends act1`) -> suggest sibling named elements of same tag.
        if let Some(ref d) = doc {
            let tag_word = before_extends.split_whitespace().next().unwrap_or("");
            let mut items = Vec::new();
            for comp in &d.components {
                if let Some(ref root) = comp.render {
                    collect_named_elements_by_tag(root, tag_word, &mut items);
                }
            }
            if !items.is_empty() {
                return dedup_completions(items);
            }
        }
        return Vec::new();
    }

    // 4b. Inside `style global "..."` -> target-specific global style target completions
    if is_in_style_global_string(line_prefix) {
        if let Some(ref d) = doc {
            return complete_global_style_targets(ws, d);
        }
        return Vec::new();
    }

    // 5. Inside `trigger { ... }` -> trigger completions
    if is_in_trigger_block(line_prefix, text_before) {
        if let (Some(ref g), Some(ref d)) = (&graph, &doc) {
            let dotted = trailing_dotted_prefix(line_prefix);
            return complete_triggers(g, &norm, d, dotted);
        }
    }

    // 6. Inside `style variant ...` or `token variant ...` -> variant completions
    if is_in_variant_selector(line_prefix) {
        if let (Some(ref g), Some(ref d)) = (&graph, &doc) {
            let enclosing = enclosing_component(d, offset);
            let dotted = trailing_dotted_prefix(line_prefix);
            return complete_variants(g, &norm, d, enclosing, dotted);
        }
    }

    // 7. Inside `ComponentName(...)` or `TargetElement(...)` call argument position
    if let Some((comp_ns, comp_name, arg_prefix)) = enclosing_component_call_arg(line_prefix) {
        if let (Some(ref g), Some(ref d)) = (&graph, &doc) {
            // If after `:` in an arg value, complete tokens/props instead of arg names.
            if let Some(after_colon) = arg_value_after_colon(arg_prefix) {
                let mut items = complete_tokens(g, &norm, d, after_colon.trim());
                if let Some(comp) = enclosing_component(d, offset) {
                    add_component_prop_refs(comp, &mut items);
                }
                return dedup_completions(items);
            }
            let schema = ws.registry.get(d.effective_target());
            if let Some((target_file, comp)) =
                g.resolve_component(&norm, comp_ns.as_deref(), &comp_name)
            {
                return complete_component_call_args(g, &target_file, comp, schema);
            }
            if comp_ns.is_none() {
                if let Some(schema) = schema {
                    if let Some(el_schema) = schema.elements.iter().find(|e| e.tag == comp_name) {
                        return complete_target_element_args(schema, el_schema);
                    }
                }
            }
        }
    }

    // 7b. Type annotation position (`prop x: `, `prop x?: `, `type Foo = `)
    if is_in_type_annotation_position(line_prefix, text_before) {
        if let Some(ref g) = graph {
            return complete_type_annotations(g, &norm);
        }
    }

    let in_style = is_inside_style_block(text_before);

    // 8. Dotted member access (`alias.prefix` or typed component prop member `layout.` / `border.`)
    let dotted = trailing_dotted_prefix(line_prefix);
    if dotted.contains('.') {
        if let (Some(ref g), Some(ref d)) = (&graph, &doc) {
            let mut items = Vec::new();
            // Typed component prop member fields (`layout.direction`, `border.width`, `badge.tone`)
            if let Some(comp) = enclosing_component(d, offset) {
                items.extend(complete_prop_member_fields(g, &norm, comp, dotted));
            }
            // Tokens & namespaces always valid in value contexts
            items.extend(complete_tokens(g, &norm, d, dotted));
            if !in_style {
                // Also offer imported public components (`alias.Comp`) and doc variants
                items.extend(complete_dotted_components(g, &norm, d, dotted));
                items.extend(complete_triggers(g, &norm, d, dotted));
            }
            if !items.is_empty() {
                return dedup_completions(items);
            }
        }
    }

    // 9. Inside `style { ... }` block
    if in_style {
        if line_prefix.contains(':') {
            // Value side of a style property -> tokens + `var(...)` + enclosing component props
            let after_colon = line_prefix
                .rsplit_once(':')
                .map(|(_, r)| r.trim())
                .unwrap_or("");
            let mut items = Vec::new();
            if let (Some(ref g), Some(ref d)) = (&graph, &doc) {
                items.extend(complete_tokens(g, &norm, d, after_colon));
                if let Some(comp) = enclosing_component(d, offset) {
                    add_component_prop_refs(comp, &mut items);
                }
            }
            items.push(CompletionItem {
                label: "var()".to_string(),
                kind: completion_kind::FUNCTION,
                detail: Some("Reference a design token".to_string()),
                documentation: None,
                insert_text: Some("var(".to_string()),
                sort_text: Some("0_var".to_string()),
            });
            items.push(CompletionItem {
                label: "prefer()".to_string(),
                kind: completion_kind::FUNCTION,
                detail: Some("Progressive value with fallback (`prefer(100dvh, fallback: 100vh)`)".to_string()),
                documentation: Some(MarkupContent::markdown(
                    "Preferred-first progressive value matching `glass(fallback: ...)`. On HTML, emits `fallback:` first and the preferred value last; on SwiftUI/Compose, resolves cleanly to a native scalar.",
                )),
                insert_text: Some("prefer(".to_string()),
                sort_text: Some("0_prefer".to_string()),
            });
            items.push(CompletionItem {
                label: "select()".to_string(),
                kind: completion_kind::FUNCTION,
                detail: Some("Target-keyed value selection (`select(swiftui: ..., html: ..., fallback: ...)`)".to_string()),
                documentation: Some(MarkupContent::markdown(
                    "Target-agnostic token/value selector walking the target fallback chain (`swiftui`, `compose`, `html`, `fallback`).",
                )),
                insert_text: Some("select(".to_string()),
                sort_text: Some("0_select".to_string()),
            });
            items.push(CompletionItem {
                label: "glass()".to_string(),
                kind: completion_kind::FUNCTION,
                detail: Some("Translucent glass material (`glass(blur: 20px, fallback: t.overlay)`)".to_string()),
                documentation: Some(MarkupContent::markdown(
                    "Lowers to `backdrop-filter` + `@media (prefers-reduced-transparency: reduce)` on Web and iOS 26 `.glassEffect()` / `.ultraThinMaterial` on SwiftUI.",
                )),
                insert_text: Some("glass(fallback: ".to_string()),
                sort_text: Some("0_glass".to_string()),
            });
            items.push(CompletionItem {
                label: "hairline".to_string(),
                kind: completion_kind::VALUE,
                detail: Some("Physical 1px Retina hairline (`borderWidth: hairline`)".to_string()),
                documentation: Some(MarkupContent::markdown(
                    "Lowers to `1 / displayScale` on SwiftUI, `Dp.Hairline` on Compose, and `0.5px` at `2dppx` on Web.",
                )),
                insert_text: Some("hairline".to_string()),
                sort_text: Some("1_hairline".to_string()),
            });
            return dedup_completions(items);
        }

        // Property name side of a style block -> gate CSS properties on HTML target;
        // for non-HTML targets, offer target schema allowed_styles + component prop refs.
        let target_id = doc
            .as_ref()
            .map(|d| d.effective_target())
            .unwrap_or("html");
        let mut items: Vec<CompletionItem> = if target_id == "html" || target_id == "any" {
            CSS_PROPERTIES
                .iter()
                .map(|(prop, desc)| CompletionItem {
                    label: (*prop).to_string(),
                    kind: completion_kind::PROPERTY,
                    detail: Some("CSS / Paperclip property".to_string()),
                    documentation: Some(MarkupContent::markdown(*desc)),
                    insert_text: Some(format!("{prop}: ")),
                    sort_text: None,
                })
                .collect()
        } else if let Some(schema) = ws.registry.get(target_id) {
            let mut style_items = Vec::new();
            for el in &schema.elements {
                for prop in &el.allowed_styles {
                    style_items.push(CompletionItem {
                        label: prop.clone(),
                        kind: completion_kind::PROPERTY,
                        detail: Some(format!("{} style property", schema.id)),
                        documentation: None,
                        insert_text: Some(format!("{prop}: ")),
                        sort_text: None,
                    });
                }
            }
            style_items
        } else {
            Vec::new()
        };
        // Also suggest component prop paths (`flow.stir`, etc.)
        if let Some(ref d) = doc {
            if let Some(comp) = enclosing_component(d, offset) {
                add_component_prop_refs(comp, &mut items);
            }
        }
        return dedup_completions(items);
    }

    // 10. General structural context (top-level vs component body vs render body)
    let mut items = Vec::new();
    let enclosing = doc.as_ref().and_then(|d| enclosing_component(d, offset));
    let in_render = enclosing
        .and_then(|c| c.render.as_ref())
        .is_some_and(|r| offset >= r.span.start && offset <= r.span.end.max(r.span.start + 1));

    if in_render {
        add_keywords(RENDER_BODY_KEYWORDS, &mut items);
        // Add target schema elements
        if let Some(ref d) = doc {
            if let Some(schema) = ws.registry.get(d.effective_target()) {
                for el in &schema.elements {
                    items.push(CompletionItem {
                        label: el.tag.clone(),
                        kind: completion_kind::CLASS,
                        detail: Some(format!("{} element", schema.id)),
                        documentation: if el.description.is_empty() {
                            None
                        } else {
                            Some(MarkupContent::markdown(el.description.clone()))
                        },
                        insert_text: None,
                        sort_text: None,
                    });
                }
            }
            // Add local and imported components
            for c in &d.components {
                items.push(CompletionItem {
                    label: c.name.clone(),
                    kind: completion_kind::CLASS,
                    detail: Some("local component".to_string()),
                    documentation: None,
                    insert_text: None,
                    sort_text: None,
                });
            }
            if let Some(ref g) = graph {
                for imp in &d.imports {
                    if let Some((_, imp_doc)) = g.resolve_import_doc(&norm, &imp.namespace) {
                        for c in &imp_doc.components {
                            if c.is_public {
                                items.push(CompletionItem {
                                    label: format!("{}.{}", imp.namespace, c.name),
                                    kind: completion_kind::CLASS,
                                    detail: Some(format!("component from {}", imp.path)),
                                    documentation: None,
                                    insert_text: None,
                                    sort_text: None,
                                });
                            }
                        }
                    }
                }
            }
        }
    } else if enclosing.is_some() {
        add_keywords(COMPONENT_BODY_KEYWORDS, &mut items);
    } else {
        add_keywords(TOP_LEVEL_KEYWORDS, &mut items);
        if let Some(ref d) = doc {
            for c in &d.components {
                items.push(CompletionItem {
                    label: c.name.clone(),
                    kind: completion_kind::CLASS,
                    detail: Some("component".to_string()),
                    documentation: None,
                    insert_text: None,
                    sort_text: None,
                });
            }
        }
    }

    dedup_completions(items)
}

fn add_keywords(kws: &[(&str, &str)], out: &mut Vec<CompletionItem>) {
    for (kw, desc) in kws {
        out.push(CompletionItem {
            label: (*kw).to_string(),
            kind: completion_kind::KEYWORD,
            detail: Some("keyword".to_string()),
            documentation: Some(MarkupContent::markdown(*desc)),
            insert_text: None,
            sort_text: None,
        });
    }
}

fn add_component_prop_refs(comp: &ComponentDecl, out: &mut Vec<CompletionItem>) {
    for (ns, prop) in comp.all_props() {
        let label = match ns {
            Some(n) => format!("{n}.{}", prop.name),
            None => prop.name.clone(),
        };
        let detail = prop
            .default
            .as_ref()
            .map(format_expr)
            .or_else(|| prop.prop_type.clone());
        out.push(CompletionItem {
            label,
            kind: completion_kind::FIELD,
            detail: Some(format!(
                "prop{}",
                detail.map(|d| format!(" = {d}")).unwrap_or_default()
            )),
            documentation: None,
            insert_text: None,
            sort_text: None,
        });
    }
}

fn complete_component_call_args(
    graph: &PcGraph,
    target_file: &str,
    comp: &ComponentDecl,
    schema: Option<&paperclip::TargetSchema>,
) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    let mut deps = std::collections::BTreeMap::new();
    let iface = infer_component_interface(graph, target_file, comp, None, &mut deps, 0);

    for p in &iface.props {
        let mut doc = format!("**Prop `{}`**: `{}`", p.id, p.type_name);
        if let Some(ref dv) = p.default_value {
            doc.push_str(&format!("\n\nDefault: `{dv}`"));
        }
        if let (Some(lo), Some(hi)) = (p.constraints.min, p.constraints.max) {
            doc.push_str(&format!("\n\nRange: `{lo}..{hi}`"));
        }
        items.push(CompletionItem {
            label: p.id.clone(),
            kind: completion_kind::FIELD,
            detail: Some(p.type_name.clone()),
            documentation: Some(MarkupContent::markdown(doc)),
            insert_text: Some(format!("{}: ", p.id)),
            sort_text: Some(format!("0_{}", p.id)),
        });
    }

    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                items.push(CompletionItem {
                    label: name.clone(),
                    kind: completion_kind::ENUM_MEMBER,
                    detail: Some("boolean variant".to_string()),
                    documentation: Some(MarkupContent::markdown(format!(
                        "Boolean variant `{name}` on `{}`",
                        comp.name
                    ))),
                    insert_text: Some(format!("{name}: true")),
                    sort_text: Some(format!("1_{name}")),
                });
            }
            VariantKind::Exclusive {
                group,
                states,
                initial,
                ..
            } => {
                items.push(CompletionItem {
                    label: group.clone(),
                    kind: completion_kind::ENUM,
                    detail: Some(states.join(" | ")),
                    documentation: Some(MarkupContent::markdown(format!(
                        "Exclusive variant group `{group}` (initial: `{initial}`): {}",
                        states.join(" | ")
                    ))),
                    insert_text: Some(format!("{group}: \"{initial}\"")),
                    sort_text: Some(format!("1_{group}")),
                });
            }
        }
    }

    for common in paperclip::schema::COMMON_INSTANCE_ARGS {
        items.push(CompletionItem {
            label: (*common).to_string(),
            kind: completion_kind::PROPERTY,
            detail: Some("instance arg".to_string()),
            documentation: None,
            insert_text: Some(format!("{common}: ")),
            sort_text: Some(format!("2_{common}")),
        });
    }
    if let Some(schema) = schema {
        for arg in &schema.instance_args {
            items.push(CompletionItem {
                label: arg.clone(),
                kind: completion_kind::PROPERTY,
                detail: Some(format!("{} instance arg", schema.id)),
                documentation: None,
                insert_text: Some(format!("{arg}: ")),
                sort_text: Some(format!("2_{arg}")),
            });
        }
    }

    dedup_completions(items)
}

fn complete_target_element_args(
    schema: &paperclip::TargetSchema,
    el: &paperclip::ElementSchema,
) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    for spec in &el.args {
        items.push(CompletionItem {
            label: spec.name.clone(),
            kind: completion_kind::PROPERTY,
            detail: Some(format!("{} ({})", spec.arg_type, schema.id)),
            documentation: spec
                .description
                .as_ref()
                .map(|d| MarkupContent::markdown(d.clone())),
            insert_text: Some(format!("{}: ", spec.name)),
            sort_text: Some(format!("0_{}", spec.name)),
        });
    }
    for name in &el.allowed_args {
        items.push(CompletionItem {
            label: name.clone(),
            kind: completion_kind::PROPERTY,
            detail: Some(format!("{} {} arg", schema.id, el.tag)),
            documentation: None,
            insert_text: Some(format!("{name}: ")),
            sort_text: Some(format!("1_{name}")),
        });
    }
    dedup_completions(items)
}

fn collect_named_elements_by_tag(
    el: &paperclip::ElementNode,
    tag: &str,
    out: &mut Vec<CompletionItem>,
) {
    if !tag.is_empty() && el.tag == tag {
        if let Some(ref name) = el.name {
            out.push(CompletionItem {
                label: name.clone(),
                kind: completion_kind::CLASS,
                detail: Some(format!("{tag} in document")),
                documentation: None,
                insert_text: None,
                sort_text: None,
            });
        }
    }
    for child in &el.children {
        if let paperclip::ChildNode::Element(sub) = child {
            collect_named_elements_by_tag(sub, tag, out);
        }
    }
}

fn complete_tokens(
    graph: &PcGraph,
    file: &str,
    doc: &Document,
    prefix: &str,
) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    let trimmed = prefix.trim();

    if let Some((head, rest)) = trimmed.split_once('.') {
        // Check imported namespace first
        if let Some((imp_file, imp_doc)) = graph.resolve_import_doc(file, head) {
            let sub_segs: Vec<&str> = rest.split('.').collect();
            let ns_segs = &sub_segs[..sub_segs.len().saturating_sub(1)];
            collect_doc_token_members(graph, &imp_file, imp_doc, ns_segs, true, &mut items);
        }
        // Check local namespace
        if let Some(ns) = doc.namespaces.iter().find(|n| n.name == head) {
            let sub_segs: Vec<&str> = rest.split('.').collect();
            let ns_segs = &sub_segs[..sub_segs.len().saturating_sub(1)];
            collect_ns_token_members(graph, file, ns, ns_segs, false, &mut items);
        }
        return dedup_completions(items);
    }

    // No dot yet -> suggest local tokens, local namespaces, import aliases, and `alias.token`
    for tok in &doc.tokens {
        items.push(token_completion_item(
            graph,
            file,
            &tok.name,
            &tok.value,
            tok.doc.as_ref().map(|d| d.text.as_str()),
            None,
        ));
    }
    for ns in &doc.namespaces {
        items.push(CompletionItem {
            label: ns.name.clone(),
            kind: completion_kind::MODULE,
            detail: Some("namespace".to_string()),
            documentation: None,
            insert_text: None,
            sort_text: Some(format!("1_{}", ns.name)),
        });
    }
    for imp in &doc.imports {
        if let Some((imp_file, imp_doc)) = graph.resolve_import_doc(file, &imp.namespace) {
            let has_tokens = imp_doc.tokens.iter().any(|t| t.is_public)
                || imp_doc.namespaces.iter().any(|n| n.is_public);
            if has_tokens {
                items.push(CompletionItem {
                    label: imp.namespace.clone(),
                    kind: completion_kind::MODULE,
                    detail: Some(format!("import \"{}\"", imp.path)),
                    documentation: None,
                    insert_text: None,
                    sort_text: Some(format!("0_{}", imp.namespace)),
                });
                for tok in &imp_doc.tokens {
                    if tok.is_public {
                        let qualified = format!("{}.{}", imp.namespace, tok.name);
                        items.push(token_completion_item(
                            graph,
                            &imp_file,
                            &qualified,
                            &tok.value,
                            tok.doc.as_ref().map(|d| d.text.as_str()),
                            Some(&imp.path),
                        ));
                    }
                }
            }
        }
    }

    dedup_completions(items)
}

fn collect_doc_token_members(
    graph: &PcGraph,
    file: &str,
    doc: &Document,
    ns_segs: &[&str],
    require_public: bool,
    out: &mut Vec<CompletionItem>,
) {
    if ns_segs.is_empty() {
        for tok in &doc.tokens {
            if !require_public || tok.is_public {
                out.push(token_completion_item(
                    graph,
                    file,
                    &tok.name,
                    &tok.value,
                    tok.doc.as_ref().map(|d| d.text.as_str()),
                    None,
                ));
            }
        }
        for ns in &doc.namespaces {
            if !require_public || ns.is_public {
                out.push(CompletionItem {
                    label: ns.name.clone(),
                    kind: completion_kind::MODULE,
                    detail: Some(format!("namespace ({} tokens)", ns.tokens.len())),
                    documentation: None,
                    insert_text: None,
                    sort_text: None,
                });
            }
        }
    } else if let Some(ns) = doc
        .namespaces
        .iter()
        .find(|n| n.name == ns_segs[0] && (!require_public || n.is_public))
    {
        collect_ns_token_members(graph, file, ns, &ns_segs[1..], false, out);
    }
}

fn collect_ns_token_members(
    graph: &PcGraph,
    file: &str,
    ns: &NamespaceDecl,
    rest_segs: &[&str],
    require_public: bool,
    out: &mut Vec<CompletionItem>,
) {
    if rest_segs.is_empty() {
        for tok in &ns.tokens {
            if !require_public || tok.is_public {
                out.push(token_completion_item(
                    graph,
                    file,
                    &tok.name,
                    &tok.value,
                    tok.doc.as_ref().map(|d| d.text.as_str()),
                    None,
                ));
            }
        }
        for child in &ns.namespaces {
            if !require_public || child.is_public {
                out.push(CompletionItem {
                    label: child.name.clone(),
                    kind: completion_kind::MODULE,
                    detail: Some("namespace".to_string()),
                    documentation: None,
                    insert_text: None,
                    sort_text: None,
                });
            }
        }
    } else if let Some(child) = ns
        .namespaces
        .iter()
        .find(|n| n.name == rest_segs[0] && (!require_public || n.is_public))
    {
        collect_ns_token_members(graph, file, child, &rest_segs[1..], require_public, out);
    }
}

fn token_completion_item(
    graph: &PcGraph,
    owner_file: &str,
    label: &str,
    raw_value: &paperclip::Expr,
    doc_text: Option<&str>,
    source_hint: Option<&str>,
) -> CompletionItem {
    let resolved = graph.resolve_expr(owner_file, raw_value);
    let formatted = format_expr(&resolved);
    let kind = if expr_to_color(&resolved).is_some() {
        completion_kind::COLOR
    } else {
        completion_kind::CONSTANT
    };
    let mut md = format!("`{label}` = `{formatted}`");
    if let Some(src) = source_hint {
        md.push_str(&format!("\n\nFrom `{src}`"));
    }
    if let Some(d) = doc_text.filter(|s| !s.trim().is_empty()) {
        md.push_str(&format!("\n\n{}", d.trim()));
    }
    CompletionItem {
        label: label.to_string(),
        kind,
        detail: Some(formatted),
        documentation: Some(MarkupContent::markdown(md)),
        insert_text: None,
        sort_text: None,
    }
}

fn complete_style_mixins(
    graph: &PcGraph,
    file: &str,
    doc: &Document,
    prefix: &str,
) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    let trimmed = prefix.trim();

    if let Some((head, rest)) = trimmed.split_once('.') {
        if let Some((_, imp_doc)) = graph.resolve_import_doc(file, head) {
            let segs: Vec<&str> = rest.split('.').collect();
            let ns_segs = &segs[..segs.len().saturating_sub(1)];
            collect_style_members(imp_doc, ns_segs, true, &mut items);
        }
        if let Some(ns) = doc.namespaces.iter().find(|n| n.name == head) {
            let segs: Vec<&str> = rest.split('.').collect();
            let ns_segs = &segs[..segs.len().saturating_sub(1)];
            collect_ns_style_members(ns, ns_segs, false, &mut items);
        }
        return dedup_completions(items);
    }

    for st in &doc.styles {
        if let Some(ref name) = st.name {
            items.push(CompletionItem {
                label: name.clone(),
                kind: completion_kind::CLASS,
                detail: Some(format!("style mixin ({} decls)", st.declarations.len())),
                documentation: None,
                insert_text: None,
                sort_text: None,
            });
        }
    }
    for imp in &doc.imports {
        if let Some((_, imp_doc)) = graph.resolve_import_doc(file, &imp.namespace) {
            let mut imp_mixins = Vec::new();
            collect_style_members(imp_doc, &[], true, &mut imp_mixins);
            if !imp_mixins.is_empty() {
                items.push(CompletionItem {
                    label: imp.namespace.clone(),
                    kind: completion_kind::MODULE,
                    detail: Some(format!("styles from \"{}\"", imp.path)),
                    documentation: None,
                    insert_text: None,
                    sort_text: None,
                });
                for m in imp_mixins {
                    items.push(CompletionItem {
                        label: format!("{}.{}", imp.namespace, m.label),
                        ..m
                    });
                }
            }
        }
    }
    dedup_completions(items)
}

fn collect_style_members(
    doc: &Document,
    ns_segs: &[&str],
    require_public: bool,
    out: &mut Vec<CompletionItem>,
) {
    if ns_segs.is_empty() {
        for st in &doc.styles {
            if (!require_public || st.is_public) && st.name.is_some() {
                let name = st.name.clone().unwrap_or_default();
                let preview = st
                    .declarations
                    .iter()
                    .take(4)
                    .map(|d| format!("{}: {}", d.name, format_expr(&d.value)))
                    .collect::<Vec<_>>()
                    .join("; ");
                out.push(CompletionItem {
                    label: name,
                    kind: completion_kind::CLASS,
                    detail: Some(format!("style ({} decls)", st.declarations.len())),
                    documentation: if preview.is_empty() {
                        None
                    } else {
                        Some(MarkupContent::markdown(format!("```paperclip\n{preview}\n```")))
                    },
                    insert_text: None,
                    sort_text: None,
                });
            }
        }
        for ns in &doc.namespaces {
            if (!require_public || ns.is_public) && ns_has_styles(ns) {
                out.push(CompletionItem {
                    label: ns.name.clone(),
                    kind: completion_kind::MODULE,
                    detail: Some("style namespace".to_string()),
                    documentation: None,
                    insert_text: None,
                    sort_text: None,
                });
            }
        }
    } else if let Some(ns) = doc
        .namespaces
        .iter()
        .find(|n| n.name == ns_segs[0] && (!require_public || n.is_public))
    {
        collect_ns_style_members(ns, &ns_segs[1..], false, out);
    }
}

fn collect_ns_style_members(
    ns: &NamespaceDecl,
    rest: &[&str],
    require_public: bool,
    out: &mut Vec<CompletionItem>,
) {
    if rest.is_empty() {
        for st in &ns.styles {
            if (!require_public || st.is_public) && st.name.is_some() {
                out.push(CompletionItem {
                    label: st.name.clone().unwrap_or_default(),
                    kind: completion_kind::CLASS,
                    detail: Some(format!("style ({} decls)", st.declarations.len())),
                    documentation: None,
                    insert_text: None,
                    sort_text: None,
                });
            }
        }
        for child in &ns.namespaces {
            if (!require_public || child.is_public) && ns_has_styles(child) {
                out.push(CompletionItem {
                    label: child.name.clone(),
                    kind: completion_kind::MODULE,
                    detail: Some("style namespace".to_string()),
                    documentation: None,
                    insert_text: None,
                    sort_text: None,
                });
            }
        }
    } else if let Some(child) = ns
        .namespaces
        .iter()
        .find(|n| n.name == rest[0] && (!require_public || n.is_public))
    {
        collect_ns_style_members(child, &rest[1..], require_public, out);
    }
}

fn ns_has_styles(ns: &NamespaceDecl) -> bool {
    !ns.styles.is_empty() || ns.namespaces.iter().any(ns_has_styles)
}

fn complete_triggers(
    graph: &PcGraph,
    file: &str,
    doc: &Document,
    dotted: &str,
) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    if let Some((head, _)) = dotted.split_once('.') {
        if let Some((_, imp_doc)) = graph.resolve_import_doc(file, head) {
            for tr in &imp_doc.triggers {
                if tr.is_public {
                    items.push(CompletionItem {
                        label: tr.name.clone(),
                        kind: completion_kind::EVENT,
                        detail: Some("public trigger".to_string()),
                        documentation: None,
                        insert_text: None,
                        sort_text: None,
                    });
                }
            }
        }
        return dedup_completions(items);
    }

    for tr in &doc.triggers {
        items.push(CompletionItem {
            label: tr.name.clone(),
            kind: completion_kind::EVENT,
            detail: Some("local trigger".to_string()),
            documentation: None,
            insert_text: None,
            sort_text: None,
        });
    }
    for imp in &doc.imports {
        if let Some((_, imp_doc)) = graph.resolve_import_doc(file, &imp.namespace) {
            for tr in &imp_doc.triggers {
                if tr.is_public {
                    items.push(CompletionItem {
                        label: format!("{}.{}", imp.namespace, tr.name),
                        kind: completion_kind::EVENT,
                        detail: Some(format!("trigger from \"{}\"", imp.path)),
                        documentation: None,
                        insert_text: None,
                        sort_text: None,
                    });
                }
            }
        }
    }
    for (name, desc) in PORTABLE_TRIGGER_DOCS {
        items.push(CompletionItem {
            label: (*name).to_string(),
            kind: completion_kind::EVENT,
            detail: Some("built-in portable trigger".to_string()),
            documentation: Some(MarkupContent::markdown(*desc)),
            insert_text: None,
            sort_text: Some(format!("1_{name}")),
        });
    }
    dedup_completions(items)
}

fn is_in_style_global_string(line_prefix: &str) -> bool {
    let trimmed = line_prefix.trim_start();
    if let Some(after) = trimmed.strip_prefix("style") {
        let after = after.trim_start();
        if let Some(idx) = after.find("global") {
            let rest = after[idx + "global".len()..].trim_start();
            if let Some(inner) = rest.strip_prefix('"') {
                return !inner.contains('"');
            }
        }
    }
    false
}

fn complete_global_style_targets(ws: &Workspace, doc: &Document) -> Vec<CompletionItem> {
    let target = doc.effective_target();
    let mut items = Vec::new();
    if let Some(schema) = ws.registry.get(target) {
        if !schema.global_style_targets.is_empty() {
            for gt in &schema.global_style_targets {
                items.push(CompletionItem {
                    label: gt.clone(),
                    kind: completion_kind::CLASS,
                    detail: Some(format!("`style global` target on `{target}`")),
                    documentation: Some(MarkupContent::markdown(format!(
                        "Supported descendant target for `style global \"{gt}\"` on `target {target}`."
                    ))),
                    insert_text: None,
                    sort_text: None,
                });
            }
            return items;
        }
        if schema.allow_arbitrary_global_style_targets {
            for (sel, desc) in [
                ("a", "Descendant anchor links (`@layer pc.inner { :where(a) }`)"),
                ("h2, h3", "Descendant prose headings (`@layer pc.inner { :where(h2, h3) }`)"),
                ("code", "Descendant inline/block code elements"),
                ("p", "Descendant prose paragraphs"),
                ("button", "Descendant native buttons inside slotted/third-party subtrees"),
            ] {
                items.push(CompletionItem {
                    label: sel.to_string(),
                    kind: completion_kind::SNIPPET,
                    detail: Some(format!("CSS selector (`@layer pc.inner`) on `{target}`")),
                    documentation: Some(MarkupContent::markdown(desc)),
                    insert_text: None,
                    sort_text: None,
                });
            }
        }
    }
    items
}

fn complete_variants(
    graph: &PcGraph,
    file: &str,
    doc: &Document,
    enclosing: Option<&ComponentDecl>,
    dotted: &str,
) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    if let Some((head, _)) = dotted.split_once('.') {
        if let Some((_, imp_doc)) = graph.resolve_import_doc(file, head) {
            for dv in &imp_doc.variants {
                if dv.is_public {
                    items.push(CompletionItem {
                        label: dv.name.clone(),
                        kind: completion_kind::ENUM_MEMBER,
                        detail: Some("document variant".to_string()),
                        documentation: dv
                            .doc
                            .as_ref()
                            .map(|d| MarkupContent::markdown(d.text.clone())),
                        insert_text: None,
                        sort_text: None,
                    });
                }
            }
        }
        return dedup_completions(items);
    }

    if let Some(comp) = enclosing {
        for v in &comp.variants {
            match &v.kind {
                VariantKind::Boolean { name, .. } => {
                    items.push(CompletionItem {
                        label: name.clone(),
                        kind: completion_kind::ENUM_MEMBER,
                        detail: Some(format!("variant of {}", comp.name)),
                        documentation: None,
                        insert_text: None,
                        sort_text: None,
                    });
                }
                VariantKind::Exclusive { group, states, .. } => {
                    for s in states {
                        items.push(CompletionItem {
                            label: s.clone(),
                            kind: completion_kind::ENUM_MEMBER,
                            detail: Some(format!("variant `{group}` of {}", comp.name)),
                            documentation: None,
                            insert_text: None,
                            sort_text: None,
                        });
                    }
                }
            }
        }
    }

    for (qname, _, dv) in graph.collect_visible_doc_variants(file) {
        items.push(CompletionItem {
            label: qname,
            kind: completion_kind::ENUM_MEMBER,
            detail: Some("document variant".to_string()),
            documentation: dv
                .doc
                .as_ref()
                .map(|d| MarkupContent::markdown(d.text.clone())),
            insert_text: None,
            sort_text: None,
        });
    }

    for (name, desc) in PORTABLE_TRIGGER_DOCS {
        items.push(CompletionItem {
            label: (*name).to_string(),
            kind: completion_kind::EVENT,
            detail: Some("portable trigger variant".to_string()),
            documentation: Some(MarkupContent::markdown(*desc)),
            insert_text: None,
            sort_text: Some(format!("2_{name}")),
        });
    }
    items.push(CompletionItem {
        label: "enter".to_string(),
        kind: completion_kind::EVENT,
        detail: Some("lifecycle entry pose (`@starting-style`)".to_string()),
        documentation: Some(MarkupContent::markdown(
            "Entry pose lowered to CSS `@starting-style` (and `transition-behavior: allow-discrete` when paired with `transition enter -> <state>`).",
        )),
        insert_text: None,
        sort_text: Some("2_enter".to_string()),
    });

    let _ = doc;
    dedup_completions(items)
}

fn complete_dotted_components(
    graph: &PcGraph,
    file: &str,
    _doc: &Document,
    dotted: &str,
) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    let Some((head, _)) = dotted.split_once('.') else {
        return items;
    };
    if let Some((_, imp_doc)) = graph.resolve_import_doc(file, head) {
        for c in &imp_doc.components {
            if c.is_public {
                items.push(CompletionItem {
                    label: c.name.clone(),
                    kind: completion_kind::CLASS,
                    detail: Some(format!(
                        "public component ({} props)",
                        c.all_props().len()
                    )),
                    documentation: c
                        .doc
                        .as_ref()
                        .map(|d| MarkupContent::markdown(d.text.clone())),
                    insert_text: None,
                    sort_text: None,
                });
            }
        }
    }
    items
}

fn complete_import_paths(current_file: &str, typed_prefix: &str) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    let wants_relative = typed_prefix.is_empty() || typed_prefix.starts_with('.');
    let wants_packages = typed_prefix.is_empty() || !typed_prefix.starts_with('.');

    if wants_relative {
        let base_dir = Path::new(current_file)
            .parent()
            .unwrap_or_else(|| Path::new("."));
        let (search_dir, rel_dir_prefix) =
            if let Some((dir_part, _)) = typed_prefix.rsplit_once('/') {
                (base_dir.join(dir_part), format!("{dir_part}/"))
            } else {
                (base_dir.to_path_buf(), "./".to_string())
            };
        if let Ok(entries) = fs::read_dir(&search_dir) {
            for entry in entries.filter_map(Result::ok) {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                if p.is_dir() {
                    items.push(CompletionItem {
                        label: format!("{rel_dir_prefix}{name}/"),
                        kind: completion_kind::FOLDER,
                        detail: Some("directory".to_string()),
                        documentation: None,
                        insert_text: None,
                        sort_text: Some(format!("1_{name}")),
                    });
                } else if p.extension().and_then(|e| e.to_str()) == Some("pc")
                    && normalize_path(&p.to_string_lossy()) != current_file
                {
                    items.push(CompletionItem {
                        label: format!("{rel_dir_prefix}{name}"),
                        kind: completion_kind::FILE,
                        detail: Some("Paperclip file".to_string()),
                        documentation: None,
                        insert_text: None,
                        sort_text: Some(format!("0_{name}")),
                    });
                }
            }
        }
    }

    if wants_packages {
        let loader = PackageFileLoader::for_path(Path::new(current_file));
        for pkg in loader.discover_direct_packages() {
            let access_tag = if pkg.is_read_only() {
                "read-only"
            } else {
                "workspace"
            };
            for (_, spec) in PackageFileLoader::list_package_pc_files(&pkg) {
                if typed_prefix.is_empty() || spec.starts_with(typed_prefix) {
                    items.push(CompletionItem {
                        label: spec.clone(),
                        kind: completion_kind::MODULE,
                        detail: Some(format!("{} ({access_tag})", pkg.name)),
                        documentation: None,
                        insert_text: None,
                        sort_text: Some(format!("2_{spec}")),
                    });
                }
            }
        }
    }

    dedup_completions(items)
}

// ---------------------------------------------------------------------------
// Cursor Context Detection Helpers
// ---------------------------------------------------------------------------

fn import_string_prefix(line_prefix: &str) -> Option<&str> {
    let trimmed = line_prefix.trim_start();
    let rest = trimmed.strip_prefix("import")?;
    let rest = rest.trim_start();
    let after_quote = rest.strip_prefix('"')?;
    if after_quote.contains('"') {
        return None;
    }
    Some(after_quote)
}

fn is_inside_doc_comment(text_before: &str) -> bool {
    let Some(open) = text_before.rfind("/**") else {
        return false;
    };
    !text_before[open + 3..].contains("*/")
}

fn unclosed_var_prefix(line_prefix: &str) -> Option<&str> {
    let idx = line_prefix.rfind("var(")?;
    let after = &line_prefix[idx + 4..];
    if after.contains(')') {
        return None;
    }
    Some(after)
}

fn extends_prefix(line_prefix: &str) -> Option<&str> {
    let idx = line_prefix.rfind("extends")?;
    let before_ok = idx == 0 || !is_ident_char(line_prefix.as_bytes()[idx - 1] as char);
    let after = &line_prefix[idx + "extends".len()..];
    if !before_ok || (!after.starts_with(' ') && !after.starts_with('\t')) {
        return None;
    }
    let rest = after.trim_start();
    if rest.contains('{') {
        return None;
    }
    // Support comma-separated `extends a.b, c.`
    Some(rest.rsplit(',').next().unwrap_or(rest).trim_start())
}

fn is_in_trigger_block(line_prefix: &str, text_before: &str) -> bool {
    if let Some(idx) = line_prefix.rfind("trigger") {
        let rest = &line_prefix[idx + 7..];
        if rest.contains('{') && !rest.contains('}') {
            return true;
        }
    }
    if let Some(brace) = text_before.rfind('{') {
        if !text_before[brace..].contains('}') {
            let header = text_before[..brace].trim_end();
            if header.ends_with("trigger")
                || header
                    .rsplit('\n')
                    .next()
                    .unwrap_or("")
                    .trim_start()
                    .starts_with("trigger ")
                || header
                    .rsplit('\n')
                    .next()
                    .unwrap_or("")
                    .trim_start()
                    .starts_with("public trigger ")
            {
                return true;
            }
        }
    }
    false
}

fn is_in_variant_selector(line_prefix: &str) -> bool {
    let trimmed = line_prefix.trim_start();
    (trimmed.starts_with("style variant ") || trimmed.starts_with("token variant "))
        && !trimmed.contains('{')
        && !trimmed.contains("extends")
}

fn enclosing_component_call_arg(line_prefix: &str) -> Option<(Option<String>, String, &str)> {
    let open = line_prefix.rfind('(')?;
    let inside = &line_prefix[open + 1..];
    if inside.contains(')') {
        return None;
    }
    let before = line_prefix[..open].trim_end();
    // Skip `var(`, `rgba(`, `calc(`, `spring(`, `curve(`, `@frame(`
    let mut path_start = before.len();
    let bytes = before.as_bytes();
    while path_start > 0
        && (is_ident_char(bytes[path_start - 1] as char) || bytes[path_start - 1] == b'.')
    {
        path_start -= 1;
    }
    let callee = &before[path_start..];
    if callee.is_empty() {
        return None;
    }
    // Check if there is an alias between tag and `(` like `currents.Currents preview(`
    let tag_token = if callee.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        || callee.contains('.')
    {
        callee
    } else {
        // Check token immediately before the element instance name (`currents.Currents preview(`)
        let prior = before[..path_start].trim_end();
        let mut p_start = prior.len();
        let pb = prior.as_bytes();
        while p_start > 0 && (is_ident_char(pb[p_start - 1] as char) || pb[p_start - 1] == b'.') {
            p_start -= 1;
        }
        let prev_tok = &prior[p_start..];
        if prev_tok.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            || prev_tok.contains('.')
        {
            prev_tok
        } else {
            return None;
        }
    };

    if let Some((ns, name)) = tag_token.split_once('.') {
        if name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
            return Some((Some(ns.to_string()), name.to_string(), inside));
        }
    } else if tag_token
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_uppercase())
    {
        return Some((None, tag_token.to_string(), inside));
    }
    None
}

fn arg_value_after_colon(args_inside: &str) -> Option<&str> {
    let current_arg = args_inside.rsplit(',').next().unwrap_or(args_inside);
    current_arg.split_once(':').map(|(_, val)| val)
}

fn trailing_dotted_prefix(line_prefix: &str) -> &str {
    let bytes = line_prefix.as_bytes();
    let mut start = bytes.len();
    while start > 0 && (is_ident_char(bytes[start - 1] as char) || bytes[start - 1] == b'.') {
        start -= 1;
    }
    &line_prefix[start..]
}

fn is_inside_style_block(text_before: &str) -> bool {
    let mut stack: Vec<bool> = Vec::new();
    let mut line_start = 0usize;
    let bytes = text_before.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                line_start = i + 1;
            }
            b'{' => {
                let header = text_before[line_start..i].trim();
                let is_style = header == "style"
                    || header.starts_with("style ")
                    || header.starts_with("public style ");
                stack.push(is_style);
            }
            b'}' => {
                stack.pop();
            }
            _ => {}
        }
        i += 1;
    }
    stack.last().copied().unwrap_or(false)
}

fn enclosing_component(doc: &Document, offset: usize) -> Option<&ComponentDecl> {
    doc.components
        .iter()
        .find(|c| offset >= c.span.start && offset <= c.span.end.max(c.span.start + 1))
        .or_else(|| {
            // During streaming partial edits, the last component starting before `offset` is likely enclosing.
            doc.components.iter().rev().find(|c| offset >= c.span.start)
        })
}

fn is_in_type_annotation_position(line_prefix: &str, text_before: &str) -> bool {
    let trimmed = line_prefix.trim_start();
    // `prop name: ...` or `prop name?: ...` (before any `=` default value)
    if trimmed.starts_with("prop ") {
        if let Some((_, after_colon)) = trimmed.split_once(':') {
            return !after_colon.contains('=');
        }
        return false;
    }
    // `type Foo = ...` or `public type Foo = ...` (after `=` or `|`, outside `{ ... }`)
    if trimmed.starts_with("type ") || trimmed.starts_with("public type ") {
        if let Some((_, after_eq)) = trimmed.split_once('=') {
            return !after_eq.contains('{');
        }
        return false;
    }
    // Inside a `type Name = { ... }` record body after `fieldName:` — find the innermost unclosed `{`
    if trimmed.contains(':') && !trimmed.contains('=') {
        let mut depth: i32 = 0;
        let mut enclosing_open: Option<usize> = None;
        for (idx, ch) in text_before.char_indices().rev() {
            match ch {
                '}' => depth += 1,
                '{' => {
                    if depth == 0 {
                        enclosing_open = Some(idx);
                        break;
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
        if let Some(open_idx) = enclosing_open {
            let open_line_start = text_before[..open_idx].rfind('\n').map(|i| i + 1).unwrap_or(0);
            let open_line = text_before[open_line_start..open_idx].trim();
            if (open_line.starts_with("type ") || open_line.starts_with("public type "))
                && open_line.contains('=')
            {
                return true;
            }
        }
    }
    false
}

fn complete_type_annotations(graph: &PcGraph, from_file: &str) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    for (name, desc) in PORTABLE_PRIMITIVE_TYPES {
        items.push(CompletionItem {
            label: (*name).to_string(),
            kind: completion_kind::KEYWORD,
            detail: Some("Portable primitive type".to_string()),
            documentation: Some(MarkupContent::markdown(*desc)),
            insert_text: None,
            sort_text: Some(format!("0_{name}")),
        });
    }
    for qualified in graph.list_visible_types(from_file) {
        let ref_path = paperclip::RefPath {
            segments: qualified.split('.').map(str::to_string).collect(),
        };
        let Some((owner, td)) = graph.resolve_type(from_file, &ref_path) else {
            continue;
        };
        let kind = match &td.ty {
            TypeExpr::Record { .. } => completion_kind::STRUCT,
            TypeExpr::Union { .. } => completion_kind::ENUM,
            _ => completion_kind::INTERFACE,
        };
        items.push(CompletionItem {
            label: qualified.clone(),
            kind,
            detail: Some(td.ty.format_inline()),
            documentation: Some(MarkupContent::markdown(format!(
                "```paperclip\n{}type {} = {}\n```\nDeclared in `{owner}`",
                if td.is_public { "public " } else { "" },
                td.name,
                td.ty.format_inline()
            ))),
            insert_text: None,
            sort_text: Some(format!("1_{qualified}")),
        });
    }
    dedup_completions(items)
}

fn complete_prop_member_fields(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    dotted: &str,
) -> Vec<CompletionItem> {
    let parts: Vec<&str> = dotted.split('.').collect();
    if parts.len() < 2 {
        return Vec::new();
    }
    let head = parts[0];
    let Some((_, prop)) = comp.all_props().into_iter().find(|(_, p)| p.name == head) else {
        return Vec::new();
    };
    let Some(mut cur_ty) = prop.type_expr.clone() else {
        return Vec::new();
    };
    let mut cur_file = file.to_string();

    // Traverse intermediate segments (all segments between `head` and the final incomplete segment)
    for seg in &parts[1..parts.len() - 1] {
        let Some((owner, resolved)) = graph.resolve_type_expr(&cur_file, &cur_ty) else {
            return Vec::new();
        };
        let unwrapped = match resolved {
            TypeExpr::Optional { inner } => {
                let Some((o2, r2)) = graph.resolve_type_expr(&owner, &inner) else {
                    return Vec::new();
                };
                cur_file = o2;
                r2
            }
            other => {
                cur_file = owner;
                other
            }
        };
        match unwrapped {
            TypeExpr::Record { fields } => {
                let Some(f) = fields.iter().find(|f| f.name == *seg) else {
                    return Vec::new();
                };
                cur_ty = f.ty.clone();
            }
            _ => return Vec::new(),
        }
    }

    let Some((owner, resolved)) = graph.resolve_type_expr(&cur_file, &cur_ty) else {
        return Vec::new();
    };
    let unwrapped = match resolved {
        TypeExpr::Optional { inner } => match graph.resolve_type_expr(&owner, &inner) {
            Some((o2, r2)) => {
                cur_file = o2;
                r2
            }
            None => return Vec::new(),
        },
        other => {
            cur_file = owner;
            other
        }
    };

    let mut out = Vec::new();
    match unwrapped {
        TypeExpr::Record { fields } => {
            for f in fields {
                out.push(CompletionItem {
                    label: f.name.clone(),
                    kind: completion_kind::FIELD,
                    detail: Some(f.ty.format_inline()),
                    documentation: f.doc.as_ref().map(|d| MarkupContent::markdown(&d.text)),
                    insert_text: None,
                    sort_text: Some(format!("0_{}", f.name)),
                });
            }
        }
        TypeExpr::Union { variants } => {
            if let Some(du) = extract_discriminated_union(graph, &cur_file, &variants) {
                let mut seen = BTreeSet::new();
                for (tag, _, fields) in &du.branches {
                    for f in fields {
                        if seen.insert(f.name.clone()) {
                            let note = if f.name == du.discriminator {
                                format!("Discriminator (`{}`)", f.ty.format_inline())
                            } else {
                                format!("{} (branch `{tag}`)", f.ty.format_inline())
                            };
                            out.push(CompletionItem {
                                label: f.name.clone(),
                                kind: completion_kind::FIELD,
                                detail: Some(note),
                                documentation: None,
                                insert_text: None,
                                sort_text: Some(format!("0_{}", f.name)),
                            });
                        }
                    }
                }
            }
        }
        _ => {}
    }
    out
}

fn dedup_completions(items: Vec<CompletionItem>) -> Vec<CompletionItem> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if seen.insert(item.label.clone()) {
            out.push(item);
        }
    }
    out
}
