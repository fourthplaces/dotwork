//! First-party Native (SwiftUI + Jetpack Compose) codegen for Paperclip's Portable Core.
//!
//! Proves cross-platform triangulation of Paperclip's TypeScript-lite type system,
//! discriminated unions, optional records, semantic primitives (`insets`, `length`, `angle`,
//! `color`, `vec2`, `vec3`, `int`), design tokens, slots, and pure-`.pc` derived
//! `variant ... trigger { ... }` narrowing across Apple SwiftUI (Swift 6) and Android
//! Jetpack Compose (Kotlin).

#![forbid(unsafe_code)]

pub mod cli;
pub mod color;
pub mod compose;
pub mod engine;
pub mod lint;
pub mod schema;
pub mod style_model;
pub mod swift;
mod typography;

pub use compose::{
    compile_compose, compile_compose_with_options, compose_paperclip_provenance_runtime,
    compose_paperclip_runtime, ComposeOptions, ComposeOutput,
};
pub use engine::{
    compose_capabilities, swiftui_capabilities, ComposeTargetEngine, SwiftUiTargetEngine,
};
pub use lint::{ComposeLinter, SwiftUiLinter};
pub use schema::{compose_schema, swiftui_schema};
pub use style_model::{
    ComposeStyleModel, SwiftUiStyleModel, COMPOSE_INHERITABLE_PROPS, NATIVE_SHORTHAND_MAP,
    SWIFTUI_INHERITABLE_PROPS,
};
pub use swift::{
    compile_swiftui, compile_swiftui_app, compile_swiftui_app_with_options,
    compile_swiftui_with_options, swift_paperclip_provenance_runtime, swift_paperclip_runtime,
    SwiftUiAppFile, SwiftUiAppOutput, SwiftUiOptions, SwiftUiOutput,
};

/// Extract all `platform_bindings` entries for a given native platform key (`"swiftui"` or
/// `"compose"`) from a [`paperclip::TargetSchemaRegistry`], keyed by engine target ID.
pub fn collect_platform_bindings(
    registry: &paperclip::TargetSchemaRegistry,
    platform_key: &str,
) -> std::collections::BTreeMap<String, paperclip::PlatformAdapterBinding> {
    let mut out = std::collections::BTreeMap::new();
    for schema in registry.list() {
        if let Some(binding) = schema.platform_bindings.get(platform_key) {
            out.insert(schema.id.clone(), binding.clone());
        }
    }
    out
}

/// Strictly validate a native Swift/Kotlin type or composable identifier (optionally dot-qualified,
/// e.g. `NativeMapView` or `MapKit.Map`) to prevent codegen injection from untrusted schemas/scripts.
pub(crate) fn is_valid_native_type_ident(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    trimmed.split('.').all(|seg| {
        !seg.is_empty()
            && seg
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// Shared parsed `script(...)` metadata for a native target (`swiftui` or `compose`).
#[derive(Debug, Clone)]
pub(crate) struct NativeScriptSpec {
    pub imports: Vec<String>,
    pub controller: Option<String>,
}

/// Extract target-matched `script(...)` directives on a component (`swiftui` or `compose`),
/// deduplicating AST/argument resolution across both native backends.
pub(crate) fn extract_native_script(
    graph: &paperclip::PcGraph,
    file: &str,
    comp: &paperclip::ComponentDecl,
    default_target: &str,
    target_aliases: &[&str],
    sanitize_stem: impl Fn(&str) -> String,
) -> Option<NativeScriptSpec> {
    let mut imports = Vec::new();
    let mut controller = None;
    let doc_target = graph
        .documents
        .get(file)
        .map(|d| d.effective_target())
        .unwrap_or(default_target);
    for sc in &comp.scripts {
        let mut target_val: Option<String> = None;
        let mut src_val: Option<String> = None;
        let mut name_val: Option<String> = None;
        let mut sc_imports: Vec<String> = Vec::new();
        for (k, v) in &sc.args {
            let resolved = graph.resolve_expr(file, v);
            match k.as_str() {
                "target" => target_val = resolved.as_str_like().map(str::to_string),
                "src" => src_val = resolved.as_str_like().map(str::to_string),
                "name" => name_val = resolved.as_str_like().map(str::to_string),
                "import" | "imports" => match &resolved {
                    paperclip::Expr::List(items) => {
                        for item in items {
                            if let Some(s) = item.as_str_like() {
                                sc_imports.push(s.trim().to_string());
                            }
                        }
                    }
                    other => {
                        if let Some(s) = other.as_str_like() {
                            sc_imports.push(s.trim().to_string());
                        }
                    }
                },
                _ => {}
            }
        }
        let matches_target = match target_val.as_deref() {
            Some(t) => target_aliases
                .iter()
                .any(|alias| t.eq_ignore_ascii_case(alias)),
            None => doc_target == default_target,
        };
        if !matches_target {
            continue;
        }
        imports.extend(sc_imports);
        if controller.is_none() {
            controller = name_val
                .filter(|n| is_valid_native_type_ident(n))
                .map(|n| n.trim().to_string())
                .or_else(|| {
                    src_val.as_deref().and_then(|s| {
                        let stem = std::path::Path::new(s)
                            .file_stem()
                            .and_then(|st| st.to_str())
                            .unwrap_or("");
                        let p = sanitize_stem(stem);
                        if p.is_empty() || !is_valid_native_type_ident(&p) {
                            None
                        } else {
                            Some(p)
                        }
                    })
                });
        }
    }
    if imports.is_empty() && controller.is_none() {
        None
    } else {
        Some(NativeScriptSpec {
            imports,
            controller,
        })
    }
}

/// Collect nested `style variant ... { ... }` declarations from a `StyleBlock` (and any
/// transitively extended mixins), keyed by canonical `+`-joined variant combo string.
/// When `keep_raw_tokens` is `true`, token references are preserved unflattened so reactive
/// environment themes can bind them dynamically.
pub(crate) fn collect_nested_style_variant_decls(
    graph: &paperclip::PcGraph,
    file: &str,
    st: &paperclip::StyleBlock,
    keep_raw_tokens: bool,
) -> std::collections::BTreeMap<String, std::collections::BTreeMap<String, paperclip::Expr>> {
    use std::collections::{BTreeMap, BTreeSet};

    fn collect_raw_extends(
        graph: &paperclip::PcGraph,
        from_file: &str,
        sb: &paperclip::StyleBlock,
        out: &mut BTreeMap<String, paperclip::Expr>,
        visited: &mut BTreeSet<String>,
    ) {
        for ext in &sb.extends {
            let key = format!("{from_file}::{}", ext.display());
            if !visited.insert(key) {
                continue;
            }
            if let Some((tf, mixin)) = graph.resolve_style_mixin(from_file, ext) {
                collect_raw_extends(graph, &tf, mixin, out, visited);
            }
        }
        for decl in &sb.declarations {
            out.insert(decl.name.clone(), decl.value.clone());
        }
    }

    fn walk_nested(
        graph: &paperclip::PcGraph,
        from_file: &str,
        sb: &paperclip::StyleBlock,
        by_combo: &mut BTreeMap<String, BTreeMap<String, paperclip::Expr>>,
        visited: &mut BTreeSet<String>,
        keep_raw_tokens: bool,
    ) {
        for ext in &sb.extends {
            let key = format!("{from_file}::{}", ext.display());
            if !visited.insert(key) {
                continue;
            }
            if let Some((tf, mixin)) = graph.resolve_style_mixin(from_file, ext) {
                walk_nested(graph, &tf, mixin, by_combo, visited, keep_raw_tokens);
            }
        }
        for nested in &sb.nested_styles {
            if nested.variant_combos.is_empty()
                || nested.pseudo.is_some()
                || nested.global_target.is_some()
            {
                continue;
            }
            let flat = if keep_raw_tokens {
                let mut raw = BTreeMap::new();
                collect_raw_extends(graph, from_file, nested, &mut raw, &mut BTreeSet::new());
                raw
            } else {
                graph.flatten_style_block(from_file, nested)
            };
            for combo in &nested.variant_combos {
                if combo.is_empty() {
                    continue;
                }
                let combo_key = combo
                    .iter()
                    .map(|s| s.rsplit('.').next().unwrap_or(s))
                    .collect::<Vec<_>>()
                    .join("+");
                let entry = by_combo.entry(combo_key).or_default();
                for (k, v) in &flat {
                    entry.insert(k.clone(), v.clone());
                }
            }
        }
    }

    let mut by_combo = BTreeMap::new();
    walk_nested(graph, file, st, &mut by_combo, &mut BTreeSet::new(), keep_raw_tokens);
    by_combo
}

pub(crate) fn type_expr_contains_slot(ty: &paperclip::TypeExpr) -> bool {
    match ty {
        paperclip::TypeExpr::Primitive {
            primitive: paperclip::PrimitiveType::Slot,
        } => true,
        paperclip::TypeExpr::Optional { inner } | paperclip::TypeExpr::Array { element: inner } => {
            type_expr_contains_slot(inner)
        }
        paperclip::TypeExpr::Union { variants } => variants.iter().any(type_expr_contains_slot),
        paperclip::TypeExpr::Record { fields } => {
            fields.iter().any(|f| type_expr_contains_slot(&f.ty))
        }
        _ => false,
    }
}
