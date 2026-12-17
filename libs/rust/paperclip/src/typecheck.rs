//! Static type checking, Portable Core union validation, `docco` control-kind validation,
//! and sound `variant ... trigger { ... }` type narrowing for Paperclip's TypeScript-lite
//! type system.

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::*;
use crate::schema::{Diagnostic, DiagnosticAltitude, DiagnosticSeverity, TargetSchema};
use crate::semantic::PcGraph;
use crate::suggest::{did_you_mean_suffix, format_available_list};

const MAX_SUGGESTIONS: usize = 8;

/// Designer control kinds registered by Dotwork Studio's Lego Inspector (`InspectorView`).
pub const REGISTERED_DESIGNER_CONTROLS: &[&str] = &[
    "slider",
    "number",
    "segmented",
    "select",
    "toggle",
    "text",
    "color",
    "swatch",
    "vec2",
    "quad",
    "angle",
    "seed",
    "asset",
    "icon",
    "optionalSection",
];

/// Parsed structure of a valid discriminated record union in Paperclip's Portable Core.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscriminatedUnionInfo {
    /// Shared discriminator field name (e.g. `"display"` or `"kind"`).
    pub discriminator: String,
    /// Ordered branches: `(tag_value, record_owner_file, record_fields)`.
    pub branches: Vec<(String, String, Vec<TypeField>)>,
}

/// Check whether a string literal tag is identifier-safe across Swift, Kotlin, Rust, and TypeScript.
pub fn is_identifier_safe_tag(tag: &str) -> bool {
    let mut chars = tag.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// Inspect a `TypeExpr::Union` and extract its [`DiscriminatedUnionInfo`] if every arm resolves
/// to a `Record` sharing a required literal-string discriminator field with unique,
/// identifier-safe tag values.
pub fn extract_discriminated_union(
    graph: &PcGraph,
    from_file: &str,
    variants: &[TypeExpr],
) -> Option<DiscriminatedUnionInfo> {
    if variants.len() < 2 {
        return None;
    }
    let mut resolved_records: Vec<(String, Vec<TypeField>)> = Vec::with_capacity(variants.len());
    for v in variants {
        let (owner, resolved) = graph.resolve_type_expr(from_file, v)?;
        match resolved {
            TypeExpr::Record { fields } => resolved_records.push((owner, fields)),
            _ => return None,
        }
    }

    // Candidate discriminator field names from the first record (required string-literal fields).
    let candidates: Vec<&str> = resolved_records[0]
        .1
        .iter()
        .filter(|f| {
            !f.optional
                && matches!(
                    f.ty,
                    TypeExpr::Literal {
                        value: TypeLiteral::Str(ref s)
                    } if is_identifier_safe_tag(s)
                )
        })
        .map(|f| f.name.as_str())
        .collect();

    for cand in candidates {
        let mut seen_tags = BTreeSet::new();
        let mut branches = Vec::with_capacity(resolved_records.len());
        let mut valid = true;
        for (owner, fields) in &resolved_records {
            let Some(field) = fields.iter().find(|f| f.name == cand && !f.optional) else {
                valid = false;
                break;
            };
            let TypeExpr::Literal {
                value: TypeLiteral::Str(ref tag),
            } = field.ty
            else {
                valid = false;
                break;
            };
            if !is_identifier_safe_tag(tag) || !seen_tags.insert(tag.clone()) {
                valid = false;
                break;
            }
            branches.push((tag.clone(), owner.clone(), fields.clone()));
        }
        if valid {
            return Some(DiscriminatedUnionInfo {
                discriminator: cand.to_string(),
                branches,
            });
        }
    }

    None
}

/// True when a `TypeExpr::Union` consists solely of literal values (e.g. `"row" | "column"`).
pub fn is_literal_union(variants: &[TypeExpr]) -> bool {
    !variants.is_empty()
        && variants
            .iter()
            .all(|v| matches!(v, TypeExpr::Literal { .. }))
}

/// True when a trigger-free boolean `variant` is referenced as a keyframe/waypoint stop
/// inside `comp.blends` or `comp.transitions[..].stops` (making it an internal animation pose
/// rather than a caller-facing component prop).
pub fn is_blend_driven_variant(comp: &ComponentDecl, variant: &VariantDecl) -> bool {
    let VariantKind::Boolean { name, triggers } = &variant.kind else {
        return false;
    };
    if !triggers.is_empty() {
        return false;
    }
    let used_in_blend = comp
        .blends
        .iter()
        .any(|b| b.stops.iter().any(|s| s.state == *name));
    let used_in_transition_stop = comp
        .transitions
        .iter()
        .any(|t| t.stops.iter().any(|s| s.state == *name));
    used_in_blend || used_in_transition_stop
}

/// True when a component `VariantDecl` has triggers that reference one or more component `prop`s,
/// making it a derived variant (computed from props rather than an independent manual boolean prop).
pub fn is_prop_derived_variant(comp: &ComponentDecl, variant: &VariantDecl) -> bool {
    let prop_names: BTreeSet<&str> = comp.all_props().into_iter().map(|(_, p)| p.name.as_str()).collect();
    if prop_names.is_empty() {
        return false;
    }
    let triggers = match &variant.kind {
        VariantKind::Boolean { triggers, .. } | VariantKind::Exclusive { triggers, .. } => triggers,
    };
    triggers.iter().any(|combo| {
        combo.iter().any(|atom| match atom {
            TriggerAtom::Compare { left, .. } => left
                .segments
                .first()
                .is_some_and(|s| prop_names.contains(s.as_str())),
            TriggerAtom::Reference(path) => path
                .segments
                .first()
                .is_some_and(|s| prop_names.contains(s.as_str())),
            _ => false,
        })
    })
}

/// Validate all top-level and namespaced `type` declarations in a document (works on BOTH
/// `target any` files and engine-targeted files!).
pub fn validate_document_types(
    graph: &PcGraph,
    file: &str,
    doc: &Document,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    validate_type_list(graph, file, &doc.types, "", used_imports, diags);
    validate_namespace_types(graph, file, &doc.namespaces, "", used_imports, diags);

    // Also validate typed tokens (`public token gap: length = 8px`)
    for tok in &doc.tokens {
        if let Some(ref ty) = tok.type_expr {
            validate_type_expr(graph, file, ty, tok.span, true, used_imports, diags);
            validate_expr_assignable(
                graph,
                file,
                &tok.value,
                file,
                ty,
                tok.span,
                &format!("token `{}`", tok.name),
                None,
                diags,
            );
        }
    }
    validate_namespace_typed_tokens(graph, file, &doc.namespaces, used_imports, diags);
}

fn validate_namespace_types(
    graph: &PcGraph,
    file: &str,
    namespaces: &[NamespaceDecl],
    prefix: &str,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for ns in namespaces {
        let next = if prefix.is_empty() {
            ns.name.clone()
        } else {
            format!("{prefix}.{}", ns.name)
        };
        validate_type_list(graph, file, &ns.types, &next, used_imports, diags);
        validate_namespace_types(graph, file, &ns.namespaces, &next, used_imports, diags);
    }
}

fn validate_namespace_typed_tokens(
    graph: &PcGraph,
    file: &str,
    namespaces: &[NamespaceDecl],
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for ns in namespaces {
        for tok in &ns.tokens {
            if let Some(ref ty) = tok.type_expr {
                validate_type_expr(graph, file, ty, tok.span, true, used_imports, diags);
                validate_expr_assignable(
                    graph,
                    file,
                    &tok.value,
                    file,
                    ty,
                    tok.span,
                    &format!("token `{}.{}`", ns.name, tok.name),
                    None,
                    diags,
                );
            }
        }
        validate_namespace_typed_tokens(graph, file, &ns.namespaces, used_imports, diags);
    }
}

fn validate_type_list(
    graph: &PcGraph,
    file: &str,
    types: &[TypeDecl],
    ns_prefix: &str,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    let mut seen = BTreeSet::new();
    for td in types {
        if !seen.insert(td.name.clone()) {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Graph,
                file: file.to_string(),
                line: td.span.line,
                col: td.span.col,
                code: "pc.duplicate_type".to_string(),
                message: format!("Duplicate type declaration `{}`.", td.name),
                hint: Some("Rename or merge one of the duplicate `type` declarations.".to_string()),
                fix: None,
            });
        }
        if let Some(ref doc) = td.doc {
            validate_doc_control_annotations(file, doc, td.span, diags);
        }

        // Direct alias cycle check (`type X = Y; type Y = X`)
        let qname = if ns_prefix.is_empty() {
            td.name.clone()
        } else {
            format!("{ns_prefix}.{}", td.name)
        };
        if has_direct_type_alias_cycle(graph, file, &qname, &td.ty) {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Graph,
                file: file.to_string(),
                line: td.span.line,
                col: td.span.col,
                code: "pc.cyclic_type".to_string(),
                message: format!("Cyclic type alias involving `{qname}`."),
                hint: Some(
                    "Break the alias cycle or wrap recursive references inside a record field (`next?: Node`)."
                        .to_string(),
                ),
                fix: None,
            });
        }

        validate_type_expr(graph, file, &td.ty, td.span, true, used_imports, diags);
    }
}

fn has_direct_type_alias_cycle(
    graph: &PcGraph,
    start_file: &str,
    start_qname: &str,
    ty: &TypeExpr,
) -> bool {
    let mut visited = BTreeSet::new();
    visited.insert((start_file.to_string(), start_qname.to_string()));
    let mut cur_file = start_file.to_string();
    let mut cur_ty = ty.clone();
    for _ in 0..32 {
        match cur_ty {
            TypeExpr::Named { ref path } => {
                let Some((owner, qname, decl)) = graph.resolve_type_canonical(&cur_file, path)
                else {
                    return false;
                };
                if !visited.insert((owner.clone(), qname)) {
                    return true;
                }
                cur_file = owner;
                cur_ty = decl.ty.clone();
            }
            TypeExpr::Optional { inner } => {
                cur_ty = *inner;
            }
            _ => return false,
        }
    }
    true
}

/// Validate a [`TypeExpr`] recursively: unknown named references, Portable Core union rules,
/// duplicate record field names, and `docco` `@control` hints on fields.
pub fn validate_type_expr(
    graph: &PcGraph,
    file: &str,
    ty: &TypeExpr,
    span: Span,
    allow_inline_structured: bool,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    match ty {
        TypeExpr::Primitive { .. } | TypeExpr::Literal { .. } => {}
        TypeExpr::Named { path } => {
            if path.segments.len() == 1 && path.segments[0] == "null" {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Graph,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    code: "pc.invalid_null_type".to_string(),
                    message: "Standalone `null` type is not valid.".to_string(),
                    hint: Some("Use optional syntax (`prop border?: Border` or `Border?`) instead.".to_string()),
                    fix: None,
                });
                return;
            }
            if path.segments.len() == 1 && path.segments[0] == "choice" {
                // Legacy choice-parameter syntax (`prop x: choice = "a" where { options: [...] }`).
                return;
            }
            if path.segments.len() >= 2
                && graph.resolve_import_doc(file, &path.segments[0]).is_some()
            {
                used_imports.insert(path.segments[0].clone());
            }
            if graph.resolve_type(file, path).is_none() {
                if path.segments.len() == 1 {
                    let pseudo_hint = match path.segments[0].as_str() {
                        "str" | "text" => Some("Use canonical primitive `string` instead."),
                        "f32" | "f64" => Some("Use canonical primitive `number` instead."),
                        "colour" | "hex" => Some("Use canonical primitive `color` instead."),
                        "deg" | "rad" => Some("Use canonical primitive `angle` instead."),
                        "size" => Some("Use canonical primitive `length` (or `vec2` for width/height) instead."),
                        "list" | "array" => Some("Use typed array syntax `T[]` (e.g. `string[]`) instead."),
                        "enum" => Some(
                            "Use a string-literal union (e.g. `\"sm\" | \"md\" | \"lg\"`) or a component `variant group = a | b` instead.",
                        ),
                        "object" | "map" => Some(
                            "Declare a named record `public type MyRecord = { ... }` instead.",
                        ),
                        _ => None,
                    };
                    if let Some(hint) = pseudo_hint {
                        diags.push(Diagnostic {
                            severity: DiagnosticSeverity::Error,
                            altitude: DiagnosticAltitude::Graph,
                            file: file.to_string(),
                            line: span.line,
                            col: span.col,
                            code: "pc.unknown_type".to_string(),
                            message: format!(
                                "Unknown type `{}` (not a canonical Paperclip primitive).",
                                path.segments[0]
                            ),
                            hint: Some(hint.to_string()),
                            fix: None,
                        });
                        return;
                    }
                }
                let candidates = graph.list_visible_types(file);
                let dym = did_you_mean_suffix(&path.display(), &candidates);
                let hint = if candidates.is_empty() {
                    format!(
                        "Declare `type {} = ...` in this file or import a `public type` via `import \"./types.pc\" as t`.",
                        path.display()
                    )
                } else {
                    format!(
                        "Available types: {}.",
                        format_available_list(&candidates, MAX_SUGGESTIONS)
                    )
                };
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Graph,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    code: "pc.unknown_type".to_string(),
                    message: format!("Unknown type `{}`.{dym}", path.display()),
                    hint: Some(hint),
                    fix: None,
                });
            }
        }
        TypeExpr::Record { fields } => {
            if !allow_inline_structured {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Component,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    code: "pc.inline_record_type".to_string(),
                    message: "Anonymous inline record types are not allowed directly on `prop` declarations.".to_string(),
                    hint: Some("Declare a named `type` (e.g. `type MyConfig = { ... }`) so this prop stays portable across nominal targets like Swift and Kotlin.".to_string()),
                    fix: None,
                });
            }
            let mut seen = BTreeSet::new();
            for field in fields {
                if !seen.insert(field.name.clone()) {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Graph,
                        file: file.to_string(),
                        line: field.span.line,
                        col: field.span.col,
                        code: "pc.duplicate_type_field".to_string(),
                        message: format!("Duplicate field `{}` in record type.", field.name),
                        hint: Some("Each field in a record type must have a unique name.".to_string()),
                        fix: None,
                    });
                }
                if let Some(ref doc) = field.doc {
                    validate_doc_control_annotations(file, doc, field.span, diags);
                }
                validate_type_expr(graph, file, &field.ty, field.span, true, used_imports, diags);
            }
        }
        TypeExpr::Array { element } => {
            validate_type_expr(
                graph,
                file,
                element,
                span,
                allow_inline_structured,
                used_imports,
                diags,
            );
        }
        TypeExpr::Tuple { elements } => {
            for el in elements {
                validate_type_expr(graph, file, el, span, allow_inline_structured, used_imports, diags);
            }
        }
        TypeExpr::Optional { inner } => {
            validate_type_expr(
                graph,
                file,
                inner,
                span,
                allow_inline_structured,
                used_imports,
                diags,
            );
        }
        TypeExpr::Union { variants } => {
            for v in variants {
                validate_type_expr(graph, file, v, span, true, used_imports, diags);
            }
            if is_literal_union(variants) {
                return;
            }
            if extract_discriminated_union(graph, file, variants).is_some() {
                if !allow_inline_structured {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Component,
                        file: file.to_string(),
                        line: span.line,
                        col: span.col,
                        code: "pc.inline_record_type".to_string(),
                        message: "Anonymous inline discriminated union types are not allowed directly on `prop` declarations.".to_string(),
                        hint: Some("Declare a named `type` (e.g. `type Layout = ...`) so this union stays portable across TypeScript, Swift, Kotlin, and Rust.".to_string()),
                        fix: None,
                    });
                }
                return;
            }
            // Reject non-portable untagged unions!
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Graph,
                file: file.to_string(),
                line: span.line,
                col: span.col,
                code: "pc.non_portable_union".to_string(),
                message: format!(
                    "Non-portable union type `{}`: unions must be literal enums (`\"a\" | \"b\"`), discriminated record unions with a shared literal tag field, or nullable (`T?`).",
                    ty.format_inline()
                ),
                hint: Some(
                    "Add a shared required string-literal discriminator field (like `kind: \"...\"` or `display: \"...\"`) to every record branch so it compiles cleanly to TypeScript, Swift, Kotlin, and Rust."
                        .to_string(),
                ),
                fix: None,
            });
        }
    }
}

fn validate_doc_control_annotations(
    file: &str,
    doc: &DocComment,
    span: Span,
    diags: &mut Vec<Diagnostic>,
) {
    if let Some(ctrl) = doc.string_annotation("control") {
        if !REGISTERED_DESIGNER_CONTROLS.contains(&ctrl.as_str()) {
            let dym = did_you_mean_suffix(
                &ctrl,
                &REGISTERED_DESIGNER_CONTROLS
                    .iter()
                    .map(|s| (*s).to_string())
                    .collect::<Vec<_>>(),
            );
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Warning,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: span.line,
                col: span.col,
                code: "pc.unknown_designer_control".to_string(),
                message: format!("Unknown Designer `@control(\"{ctrl}\")`.{dym}"),
                hint: Some(format!(
                    "Registered Designer controls: {}.",
                    REGISTERED_DESIGNER_CONTROLS.join(", ")
                )),
                fix: None,
            });
        }
    }
}

/// Validate a component's typed props, member collisions, target-reserved props, prop default
/// assignability, and narrowed prop member-path references inside `style` / `style variant` blocks.
pub fn validate_component_types(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    schema: &TargetSchema,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    let mut seen_qualified_props: BTreeSet<(Option<String>, String)> = BTreeSet::new();
    let mut top_level_prop_names = BTreeSet::new();
    let mut prop_types: BTreeMap<String, (String, TypeExpr, bool)> = BTreeMap::new();

    // Validate declared component signals (unique names + valid param types) & element `on <ev> -> <sig>` forwards
    let mut declared_signals = BTreeSet::new();
    for sig in &comp.signals {
        if !declared_signals.insert(sig.name.clone()) {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: sig.span.line,
                col: sig.span.col,
                code: "pc.duplicate_component_member".to_string(),
                message: format!(
                    "Duplicate signal `{}` on component `{}`.",
                    sig.name, comp.name
                ),
                hint: Some("Each signal on a component must have a unique name.".to_string()),
                fix: None,
            });
        }
        for param in &sig.params {
            if let Some(ref ty) = param.type_expr {
                validate_type_expr(graph, file, ty, param.span, false, used_imports, diags);
            }
        }
    }
    if let Some(ref root) = comp.render {
        fn check_signal_forwards(
            el: &ElementNode,
            comp_name: &str,
            file: &str,
            declared: &BTreeSet<String>,
            diags: &mut Vec<Diagnostic>,
        ) {
            for fwd in &el.signals {
                if !declared.contains(&fwd.target) {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Component,
                        file: file.to_string(),
                        line: fwd.span.line,
                        col: fwd.span.col,
                        code: "pc.unknown_signal".to_string(),
                        message: format!(
                            "Signal forward `on {} -> {}` references undeclared signal `{}` on component `{}`.",
                            fwd.event, fwd.target, fwd.target, comp_name
                        ),
                        hint: Some(format!(
                            "Declare `signal {}` at the top of component `{}`.",
                            fwd.target, comp_name
                        )),
                        fix: None,
                    });
                }
            }
            for child in &el.children {
                match child {
                    ChildNode::Element(sub) => {
                        check_signal_forwards(sub, comp_name, file, declared, diags);
                    }
                    ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                        for sub in children {
                            if let ChildNode::Element(e) = sub {
                                check_signal_forwards(e, comp_name, file, declared, diags);
                            }
                        }
                    }
                    ChildNode::Text { .. } => {}
                }
            }
        }
        check_signal_forwards(root, &comp.name, file, &declared_signals, diags);
    }

    for (ns, prop) in comp.all_props() {
        let qkey = (ns.map(str::to_string), prop.name.clone());
        if !seen_qualified_props.insert(qkey) {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: prop.span.line,
                col: prop.span.col,
                code: "pc.duplicate_component_member".to_string(),
                message: format!(
                    "Duplicate prop `{}` on component `{}`.",
                    prop.name, comp.name
                ),
                hint: Some("Each prop in the same scope on a component must have a unique name.".to_string()),
                fix: None,
            });
        }
        if ns.is_none() {
            top_level_prop_names.insert(prop.name.clone());
        }

        let is_children_slot_prop = prop.name == "children"
            && match prop.type_expr.as_ref() {
                Some(TypeExpr::Primitive {
                    primitive: PrimitiveType::Slot,
                }) => true,
                Some(TypeExpr::Optional { inner }) => matches!(
                    inner.as_ref(),
                    TypeExpr::Primitive {
                        primitive: PrimitiveType::Slot
                    }
                ),
                _ => false,
            };
        let is_external_children_prop =
            prop.name == "children" && comp.render.is_none() && !comp.scripts.is_empty();
        if ns.is_none()
            && !is_children_slot_prop
            && !is_external_children_prop
            && schema.reserved_props.iter().any(|r| r == &prop.name)
        {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: prop.span.line,
                col: prop.span.col,
                code: "pc.reserved_target_prop".to_string(),
                message: format!(
                    "Prop `{}` on `{}` collides with a reserved prop name for target `{}`.",
                    prop.name, comp.name, schema.id
                ),
                hint: Some(format!(
                    "Rename `{}` (reserved by target `{}`: {}).",
                    prop.name,
                    schema.id,
                    schema.reserved_props.join(", ")
                )),
                fix: None,
            });
        }

        if let Some(ref doc) = prop.doc {
            validate_doc_control_annotations(file, doc, prop.span, diags);
        }

        if let Some(ref ty) = prop.type_expr {
            validate_type_expr(graph, file, ty, prop.span, false, used_imports, diags);
            prop_types.insert(
                prop.name.clone(),
                (file.to_string(), ty.clone(), prop.optional),
            );
            if let Some(ref def) = prop.default {
                validate_expr_assignable(
                    graph,
                    file,
                    def,
                    file,
                    ty,
                    prop.span,
                    &format!("default value of prop `{}`", prop.name),
                    Some(&prop_types),
                    diags,
                );
            }
        }
    }

    // Check collisions between top-level `prop`s and `variant`s / `slot`s / named `render` elements
    for v in &comp.variants {
        let vname = match &v.kind {
            VariantKind::Boolean { name, .. } => name.as_str(),
            VariantKind::Exclusive { group, .. } => group.as_str(),
        };
        if top_level_prop_names.contains(vname) {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: v.span.line,
                col: v.span.col,
                code: "pc.duplicate_component_member".to_string(),
                message: format!(
                    "Variant `{vname}` on `{}` collides with a `prop` of the same name.",
                    comp.name
                ),
                hint: Some("Rename either the `prop` or the `variant` so compiled host props stay unambiguous.".to_string()),
                fix: None,
            });
        }
    }

    if let Some(ref render) = comp.render {
        let mut named_els: Vec<(String, Span)> = Vec::new();
        let mut slots: Vec<(String, Span)> = Vec::new();
        collect_named_elements_and_slots(render, &mut named_els, &mut slots);

        for (sname, span) in &slots {
            if top_level_prop_names.contains(sname) {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Component,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    code: "pc.duplicate_component_member".to_string(),
                    message: format!(
                        "Slot `{sname}` on `{}` collides with a `prop` of the same name.",
                        comp.name
                    ),
                    hint: Some("Rename either the `prop` or the `slot` so compiled host props stay unambiguous.".to_string()),
                    fix: None,
                });
            }
        }
        for (ename, span) in &named_els {
            if top_level_prop_names.contains(ename) {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Component,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    code: "pc.duplicate_component_member".to_string(),
                    message: format!(
                        "Named element `{ename}` on `{}` collides with a `prop` of the same name.",
                        comp.name
                    ),
                    hint: Some("Rename either the element or the `prop` so compiled element override props don't shadow the prop.".to_string()),
                    fix: None,
                });
            }
        }

        // Validate member-path prop accesses inside `style` and `style variant` blocks using
        // sound variant-trigger narrowing!
        if !prop_types.is_empty() {
            validate_element_prop_member_paths(graph, file, comp, render, &prop_types, diags);
        }
    }
}

fn collect_named_elements_and_slots(
    el: &ElementNode,
    named_els: &mut Vec<(String, Span)>,
    slots: &mut Vec<(String, Span)>,
) {
    if let Some(ref n) = el.name {
        named_els.push((n.clone(), el.span));
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => collect_named_elements_and_slots(cel, named_els, slots),
            ChildNode::Slot {
                name,
                children,
                span,
                ..
            } => {
                slots.push((name.clone(), *span));
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_named_elements_and_slots(nel, named_els, slots);
                    }
                }
            }
            ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_named_elements_and_slots(nel, named_els, slots);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

/// Validate component instance call-site arguments against the target component's typed `prop`s.
pub fn validate_instance_arg_types(
    graph: &PcGraph,
    caller_file: &str,
    el: &ElementNode,
    target_file: &str,
    target_comp: &ComponentDecl,
    diags: &mut Vec<Diagnostic>,
) {
    for (arg_name, arg_expr) in &el.args {
        let Some((_, target_prop)) = target_comp
            .all_props()
            .into_iter()
            .find(|(_, p)| p.name == *arg_name)
        else {
            continue;
        };
        let Some(ref ty) = target_prop.type_expr else {
            continue;
        };
        // Skip bare single-segment references or identifiers forwarding an enclosing component's
        // prop (unless they resolve as a token in `caller_file`).
        if let Expr::Reference(ref path) = arg_expr {
            if graph.resolve_token(caller_file, path).is_none() {
                continue;
            }
        }
        if let Expr::Keyword(ref kw) = arg_expr {
            let matches_caller_prop = graph.documents.get(caller_file).is_some_and(|caller_doc| {
                caller_doc.components.iter().any(|c| {
                    c.all_props().into_iter().any(|(_, p)| p.name == *kw)
                })
            });
            if matches_caller_prop {
                continue;
            }
        }
        validate_expr_assignable(
            graph,
            caller_file,
            arg_expr,
            target_file,
            ty,
            el.span,
            &format!("argument `{arg_name}` on `{}`", target_comp.name),
            None,
            diags,
        );
    }
}

/// Validate that an [`Expr`] in `expr_file` is assignable to `expected_ty` (defined in `ty_file`).
#[allow(clippy::too_many_arguments)]
pub fn validate_expr_assignable(
    graph: &PcGraph,
    expr_file: &str,
    expr: &Expr,
    ty_file: &str,
    expected_ty: &TypeExpr,
    span: Span,
    context: &str,
    _prop_env: Option<&BTreeMap<String, (String, TypeExpr, bool)>>,
    diags: &mut Vec<Diagnostic>,
) {
    // Resolve `var(theme.surface)` or bare token reference first!
    let (resolved_expr, token_label) = match expr {
        Expr::Var(path) => {
            if let Some((tok_file, tok)) = graph.resolve_token(expr_file, path) {
                if let Some(ref tok_ty) = tok.type_expr {
                    if !types_compatible(graph, &tok_file, tok_ty, ty_file, expected_ty) {
                        diags.push(Diagnostic {
                            severity: DiagnosticSeverity::Error,
                            altitude: DiagnosticAltitude::Component,
                            file: expr_file.to_string(),
                            line: span.line,
                            col: span.col,
                            code: "pc.type_mismatch".to_string(),
                            message: format!(
                                "Type mismatch for {context}: token `{}` has type `{}`, expected `{}`.",
                                path.display(),
                                tok_ty.format_inline(),
                                expected_ty.format_inline()
                            ),
                            hint: Some(format!(
                                "Use a token or literal assignable to `{}`.",
                                expected_ty.format_inline()
                            )),
                            fix: None,
                        });
                    }
                    return;
                }
                (
                    graph.resolve_expr(&tok_file, &tok.value),
                    Some(format!("token `{}`", path.display())),
                )
            } else {
                return; // unresolved token is already reported by `validate_expr_refs`
            }
        }
        Expr::Reference(path) => {
            if let Some((tok_file, tok)) = graph.resolve_token(expr_file, path) {
                (
                    graph.resolve_expr(&tok_file, &tok.value),
                    Some(format!("token `{}`", path.display())),
                )
            } else {
                return;
            }
        }
        other => (other.clone(), None),
    };

    let Some((owner_file, resolved_ty)) = graph.resolve_type_expr(ty_file, expected_ty) else {
        return; // unknown or cyclic type already reported
    };

    if let Err(reason) = check_expr_matches_type(
        graph,
        expr_file,
        &resolved_expr,
        &owner_file,
        &resolved_ty,
    ) {
        let src_desc = token_label
            .map(|t| format!("{t} ({})", describe_expr_kind(&resolved_expr)))
            .unwrap_or_else(|| describe_expr_kind(&resolved_expr));
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Component,
            file: expr_file.to_string(),
            line: span.line,
            col: span.col,
            code: "pc.type_mismatch".to_string(),
            message: format!(
                "Type mismatch for {context}: got {src_desc}, expected `{}` ({reason}).",
                expected_ty.format_inline()
            ),
            hint: Some(format!(
                "Provide a value matching `{}`.",
                expected_ty.format_inline()
            )),
            fix: None,
        });
    }
}

fn types_compatible(
    graph: &PcGraph,
    a_file: &str,
    a: &TypeExpr,
    b_file: &str,
    b: &TypeExpr,
) -> bool {
    let Some((_, ra)) = graph.resolve_type_expr(a_file, a) else {
        return true;
    };
    let Some((_, rb)) = graph.resolve_type_expr(b_file, b) else {
        return true;
    };
    if ra == rb {
        return true;
    }
    match (&ra, &rb) {
        (
            TypeExpr::Primitive {
                primitive: PrimitiveType::Int,
            },
            TypeExpr::Primitive {
                primitive: PrimitiveType::Number,
            },
        ) => true,
        (
            TypeExpr::Primitive {
                primitive: PrimitiveType::Length,
            },
            TypeExpr::Primitive {
                primitive: PrimitiveType::Insets,
            },
        ) => true,
        (_, TypeExpr::Optional { inner }) => types_compatible(graph, a_file, &ra, b_file, inner),
        _ => false,
    }
}

fn check_expr_matches_type(
    graph: &PcGraph,
    expr_file: &str,
    expr: &Expr,
    ty_file: &str,
    ty: &TypeExpr,
) -> Result<(), String> {
    // Resolve nested token references inside maps/lists!
    let expr = match expr {
        Expr::Var(path) | Expr::Reference(path) => {
            if let Some((tok_file, tok)) = graph.resolve_token(expr_file, path) {
                graph.resolve_expr(&tok_file, &tok.value)
            } else {
                return Ok(());
            }
        }
        other => other.clone(),
    };

    let Some((owner_file, resolved_ty)) = graph.resolve_type_expr(ty_file, ty) else {
        return Ok(());
    };

    match resolved_ty {
        TypeExpr::Optional { inner } => {
            if matches!(&expr, Expr::Keyword(k) if k == "null" || k == "none") {
                return Ok(());
            }
            check_expr_matches_type(graph, expr_file, &expr, &owner_file, &inner)
        }
        TypeExpr::Primitive { primitive } => {
            if matches!(primitive, PrimitiveType::String | PrimitiveType::Seed) {
                check_expr_matches_primitive(graph, expr_file, &expr, primitive)
            } else if let Some(resolved) = resolve_token_if_var(graph, expr_file, &expr) {
                check_expr_matches_primitive(graph, expr_file, &resolved, primitive)
            } else {
                check_expr_matches_primitive(graph, expr_file, &expr, primitive)
            }
        }
        TypeExpr::Literal { value } => match (&expr, &value) {
            (Expr::Str(s), TypeLiteral::Str(exp)) if s == exp => Ok(()),
            (Expr::Keyword(s), TypeLiteral::Str(exp)) if s == exp => Ok(()),
            (Expr::Number(n), TypeLiteral::Int(i)) if n.fract() == 0.0 && (*n as i64) == *i => {
                Ok(())
            }
            (Expr::Number(n), TypeLiteral::Number(exp)) if (n - exp).abs() < 1e-9 => Ok(()),
            (Expr::Bool(b), TypeLiteral::Bool(exp)) if b == exp => Ok(()),
            _ => Err(format!("expected literal {}", value.format_inline())),
        },
        TypeExpr::Record { ref fields } => {
            let Expr::Map(entries) = &expr else {
                return Err("expected a record map `{ ... }`".to_string());
            };
            let entry_map: BTreeMap<&str, &Expr> =
                entries.iter().map(|(k, v)| (k.as_str(), v)).collect();
            let field_names: Vec<String> = fields.iter().map(|f| f.name.clone()).collect();
            for (k, _) in entries {
                if !fields.iter().any(|f| f.name == *k) {
                    let dym = did_you_mean_suffix(k, &field_names);
                    return Err(format!("unknown field `{k}`{dym}"));
                }
            }
            for field in fields {
                if let Some(val) = entry_map.get(field.name.as_str()) {
                    check_expr_matches_type(graph, expr_file, val, &owner_file, &field.ty)
                        .map_err(|e| format!("field `{}`: {e}", field.name))?;
                } else if !field.optional {
                    return Err(format!("missing required field `{}`", field.name));
                }
            }
            Ok(())
        }
        TypeExpr::Array { element } => {
            let Expr::List(items) = &expr else {
                return Err("expected a list `[ ... ]`".to_string());
            };
            for (idx, item) in items.iter().enumerate() {
                check_expr_matches_type(graph, expr_file, item, &owner_file, &element)
                    .map_err(|e| format!("item [{idx}]: {e}"))?;
            }
            Ok(())
        }
        TypeExpr::Tuple { elements } => {
            let Expr::List(items) = &expr else {
                return Err(format!("expected a {}-element tuple `[ ... ]`", elements.len()));
            };
            if items.len() != elements.len() {
                return Err(format!(
                    "expected {} tuple elements, got {}",
                    elements.len(),
                    items.len()
                ));
            }
            for (idx, (item, el_ty)) in items.iter().zip(elements.iter()).enumerate() {
                check_expr_matches_type(graph, expr_file, item, &owner_file, el_ty)
                    .map_err(|e| format!("tuple element [{idx}]: {e}"))?;
            }
            Ok(())
        }
        TypeExpr::Union { ref variants } => {
            // If discriminated union + map, match by discriminator tag for crystal-clear errors!
            if let (Some(du), Expr::Map(entries)) = (
                extract_discriminated_union(graph, &owner_file, variants),
                &expr,
            ) {
                let Some((_, tag_expr)) = entries.iter().find(|(k, _)| k == &du.discriminator)
                else {
                    return Err(format!(
                        "missing discriminator field `{}`",
                        du.discriminator
                    ));
                };
                let tag_str = match tag_expr {
                    Expr::Str(s) | Expr::Keyword(s) => s.as_str(),
                    _ => {
                        return Err(format!(
                            "discriminator `{}` must be a string literal",
                            du.discriminator
                        ))
                    }
                };
                let Some((_, branch_owner, branch_fields)) =
                    du.branches.iter().find(|(t, _, _)| t == tag_str)
                else {
                    let valid_tags: Vec<String> =
                        du.branches.iter().map(|(t, _, _)| format!("\"{t}\"")).collect();
                    return Err(format!(
                        "unknown `{}` tag `\"{tag_str}\"` (expected one of: {})",
                        du.discriminator,
                        valid_tags.join(", ")
                    ));
                };
                return check_expr_matches_type(
                    graph,
                    expr_file,
                    &expr,
                    branch_owner,
                    &TypeExpr::Record {
                        fields: branch_fields.clone(),
                    },
                );
            }
            for v in variants {
                if check_expr_matches_type(graph, expr_file, &expr, &owner_file, v).is_ok() {
                    return Ok(());
                }
            }
            Err("does not match any union variant".to_string())
        }
        TypeExpr::Named { .. } => Ok(()),
    }
}

fn resolve_token_if_var(graph: &PcGraph, expr_file: &str, expr: &Expr) -> Option<Expr> {
    match expr {
        Expr::Var(path) | Expr::Reference(path) => graph
            .resolve_token(expr_file, path)
            .map(|(tok_file, tok)| graph.resolve_expr(&tok_file, &tok.value)),
        Expr::Keyword(name) => {
            let local_ref = RefPath {
                segments: vec![name.clone()],
            };
            if let Some((tok_file, tok)) = graph.resolve_token(expr_file, &local_ref) {
                Some(graph.resolve_expr(&tok_file, &tok.value))
            } else {
                Some(expr.clone())
            }
        }
        other => Some(other.clone()),
    }
}

fn check_expr_matches_primitive(
    graph: &PcGraph,
    expr_file: &str,
    expr: &Expr,
    p: PrimitiveType,
) -> Result<(), String> {
    match p {
        PrimitiveType::String | PrimitiveType::Seed => match expr {
            Expr::Str(_) | Expr::Keyword(_) | Expr::Number(_) if p == PrimitiveType::Seed => Ok(()),
            Expr::Str(_) | Expr::Keyword(_) => Ok(()),
            Expr::FunctionCall { name, .. } if name.eq_ignore_ascii_case("icon") => Ok(()),
            _ => Err(format!("expected `{}`", p.as_str())),
        },
        PrimitiveType::Int => match expr {
            Expr::Number(n) if n.fract() == 0.0 => Ok(()),
            Expr::Number(_) => Err("expected an integer (no fractional part)".to_string()),
            _ => Err("expected `int`".to_string()),
        },
        PrimitiveType::Number => match expr {
            Expr::Number(_) => Ok(()),
            _ => Err("expected `number`".to_string()),
        },
        PrimitiveType::Bool => match expr {
            Expr::Bool(_) => Ok(()),
            _ => Err("expected `bool`".to_string()),
        },
        PrimitiveType::Color => match expr {
            Expr::HexColor(_) => Ok(()),
            Expr::FunctionCall { name, .. }
                if matches!(
                    name.as_str(),
                    "rgb" | "rgba" | "hsl" | "hsla" | "oklch" | "oklab" | "color-mix"
                ) =>
            {
                Ok(())
            }
            Expr::Keyword(k) if matches!(k.as_str(), "transparent" | "currentColor") => Ok(()),
            Expr::Str(s) if s.starts_with('#') => Ok(()),
            _ => Err("expected `color` (e.g. `#ff0000` or `rgba(...)`)".to_string()),
        },
        PrimitiveType::Length => match expr {
            Expr::Number(n) if *n == 0.0 => Ok(()),
            Expr::Number(_) => Ok(()),
            Expr::Measurement { unit, .. } if !matches!(unit.as_str(), "deg" | "rad" | "turn" | "s" | "ms") => {
                Ok(())
            }
            _ => Err("expected `length` (e.g. `12px`, `1rem`, `0`)".to_string()),
        },
        PrimitiveType::Percent => match expr {
            Expr::Measurement { unit, .. } if unit == "%" => Ok(()),
            Expr::Number(_) => Ok(()),
            _ => Err("expected `percent` (e.g. `50%`)".to_string()),
        },
        PrimitiveType::Angle => match expr {
            Expr::Measurement { unit, .. } if matches!(unit.as_str(), "deg" | "rad" | "turn") => {
                Ok(())
            }
            Expr::Number(_) => Ok(()),
            _ => Err("expected `angle` (e.g. `45deg`)".to_string()),
        },
        PrimitiveType::Insets => match expr {
            Expr::Number(_) => Ok(()),
            Expr::Measurement { unit, .. }
                if !matches!(unit.as_str(), "deg" | "rad" | "turn" | "s" | "ms") =>
            {
                Ok(())
            }
            Expr::Spaced(items) if (1..=4).contains(&items.len()) => {
                for item in items {
                    if let Some(resolved) = resolve_token_if_var(graph, expr_file, item) {
                        check_expr_matches_primitive(
                            graph,
                            expr_file,
                            &resolved,
                            PrimitiveType::Length,
                        )?;
                    }
                }
                Ok(())
            }
            Expr::Map(entries) => {
                for (k, v) in entries {
                    if !matches!(
                        k.as_str(),
                        "top"
                            | "right"
                            | "bottom"
                            | "left"
                            | "leading"
                            | "trailing"
                            | "x"
                            | "y"
                            | "horizontal"
                            | "vertical"
                    ) {
                        return Err(format!(
                            "unknown insets side `{k}` (expected top/right/bottom/left/leading/trailing/x/y)"
                        ));
                    }
                    if let Some(resolved) = resolve_token_if_var(graph, expr_file, v) {
                        check_expr_matches_primitive(
                            graph,
                            expr_file,
                            &resolved,
                            PrimitiveType::Length,
                        )?;
                    }
                }
                Ok(())
            }
            _ => Err(
                "expected `insets` (e.g. `12px`, `8px 12px`, or `{ leading: 8px, top: 4px }`)".to_string(),
            ),
        },
        PrimitiveType::Vec2 => match expr {
            Expr::List(items) if items.len() == 2 => {
                for item in items {
                    if let Some(resolved) = resolve_token_if_var(graph, expr_file, item) {
                        if resolved.as_f64().is_none() {
                            return Err("expected `vec2` (`[x, y]`)".to_string());
                        }
                    }
                }
                Ok(())
            }
            _ => Err("expected `vec2` (`[x, y]`)".to_string()),
        },
        PrimitiveType::Vec3 => match expr {
            Expr::List(items) if items.len() == 3 => {
                for item in items {
                    if let Some(resolved) = resolve_token_if_var(graph, expr_file, item) {
                        if resolved.as_f64().is_none() {
                            return Err("expected `vec3` (`[x, y, z]`)".to_string());
                        }
                    }
                }
                Ok(())
            }
            _ => Err("expected `vec3` (`[x, y, z]`)".to_string()),
        },
        PrimitiveType::Asset => match expr {
            Expr::Str(_) => Ok(()),
            Expr::FunctionCall { name, .. }
                if matches!(name.as_str(), "asset" | "url" | "icon") =>
            {
                Ok(())
            }
            _ => Err("expected `asset` (`asset(\"./...\")`, `icon(...)`, or URL string)".to_string()),
        },
        PrimitiveType::Slot => Ok(()),
    }
}

fn describe_expr_kind(expr: &Expr) -> String {
    match expr {
        Expr::HexColor(c) => format!("color `{c}`"),
        Expr::Number(n) => format!("number `{n}`"),
        Expr::Measurement { value, unit } => format!("measurement `{value}{unit}`"),
        Expr::Bool(b) => format!("bool `{b}`"),
        Expr::Str(s) => format!("string `\"{s}\"`"),
        Expr::Keyword(k) => format!("keyword `{k}`"),
        Expr::List(_) => "list".to_string(),
        Expr::Map(_) => "record map".to_string(),
        Expr::Spaced(_) => "spaced expression".to_string(),
        Expr::Comma(_) => "comma list".to_string(),
        Expr::FunctionCall { name, .. } => format!("`{name}(...)`"),
        Expr::Reference(p) => format!("reference `{}`", p.display()),
        Expr::Var(p) => format!("`var({})`", p.display()),
        Expr::Raw(r) => format!("`{r}`"),
        Expr::Range { .. } => "range".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Sound `variant ... trigger { ... }` type narrowing for member-path accesses
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum NarrowedProp {
    /// Narrowed to a concrete record branch (from discriminated union or non-null optional record).
    Record {
        fields: Vec<TypeField>,
    },
    /// Narrowed to a non-null inner type (e.g. `trigger { border }`).
    NonNull {
        ty: TypeExpr,
    },
}

fn compute_style_block_narrowing(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    style: &StyleBlock,
    prop_types: &BTreeMap<String, (String, TypeExpr, bool)>,
) -> BTreeMap<String, NarrowedProp> {
    if style.variant_combos.is_empty() {
        return BTreeMap::new();
    }
    // Style block uses DNF: outer = OR across combos, inner = AND of variant names.
    // A narrowing holds inside `style variant ...` iff EVERY OR-combo establishes that narrowing.
    let mut combo_envs: Vec<BTreeMap<String, NarrowedProp>> = Vec::new();
    for combo in &style.variant_combos {
        let mut env = BTreeMap::new();
        for vname in combo {
            if let Some(vdecl) = comp.variants.iter().find(|v| match &v.kind {
                VariantKind::Boolean { name, .. } => name == vname,
                VariantKind::Exclusive { group, states, .. } => {
                    group == vname || states.iter().any(|s| s == vname)
                }
            }) {
                let v_env = compute_variant_narrowing(graph, file, vdecl, prop_types);
                for (k, v) in v_env {
                    env.insert(k, v);
                }
            }
        }
        combo_envs.push(env);
    }
    if combo_envs.len() == 1 {
        return combo_envs.pop().unwrap();
    }
    // Intersect: only keep narrowings identical across all OR-combos
    let first = combo_envs.remove(0);
    let mut result = BTreeMap::new();
    for (k, v) in first {
        let matches_all = combo_envs.iter().all(|other| match (other.get(&k), &v) {
            (
                Some(NarrowedProp::Record { fields: f2, .. }),
                NarrowedProp::Record { fields: f1, .. },
            ) => f1 == f2,
            (
                Some(NarrowedProp::NonNull { ty: t2, .. }),
                NarrowedProp::NonNull { ty: t1, .. },
            ) => t1 == t2,
            _ => false,
        });
        if matches_all {
            result.insert(k, v);
        }
    }
    result
}

fn compute_variant_narrowing(
    graph: &PcGraph,
    file: &str,
    variant: &VariantDecl,
    prop_types: &BTreeMap<String, (String, TypeExpr, bool)>,
) -> BTreeMap<String, NarrowedProp> {
    let triggers = match &variant.kind {
        VariantKind::Boolean { triggers, .. } | VariantKind::Exclusive { triggers, .. } => triggers,
    };
    if triggers.is_empty() {
        return BTreeMap::new();
    }
    // Every OR-branch of the variant's triggers must establish the narrowing (so mixing `:hover`
    // with `layout.display == "flex"` does NOT unsafely narrow `layout`).
    let mut branch_envs = Vec::with_capacity(triggers.len());
    for combo in triggers {
        let mut env = BTreeMap::new();
        for atom in combo {
            match atom {
                TriggerAtom::Compare { left, op, right } if op == "==" && left.segments.len() == 2 => {
                    let prop_name = &left.segments[0];
                    let disc_field = &left.segments[1];
                    let Some((p_file, p_ty, _)) = prop_types.get(prop_name) else {
                        continue;
                    };
                    let Some(tag_val) = (match right {
                        Expr::Str(s) | Expr::Keyword(s) => Some(s.as_str()),
                        _ => None,
                    }) else {
                        continue;
                    };
                    let unwrapped = unwrap_optional(p_ty);
                    let Some((owner, TypeExpr::Union { variants })) =
                        graph.resolve_type_expr(p_file, unwrapped)
                    else {
                        continue;
                    };
                    if let Some(du) = extract_discriminated_union(graph, &owner, &variants) {
                        if du.discriminator == *disc_field {
                            if let Some((_, _, branch_fields)) =
                                du.branches.into_iter().find(|(t, _, _)| t == tag_val)
                            {
                                env.insert(
                                    prop_name.clone(),
                                    NarrowedProp::Record {
                                        fields: branch_fields,
                                    },
                                );
                            }
                        }
                    }
                }
                TriggerAtom::Reference(path) if path.segments.len() == 1 => {
                    let prop_name = &path.segments[0];
                    let Some((p_file, p_ty, is_opt)) = prop_types.get(prop_name) else {
                        continue;
                    };
                    if *is_opt || matches!(p_ty, TypeExpr::Optional { .. }) {
                        let inner = unwrap_optional(p_ty);
                        if let Some((_, resolved)) = graph.resolve_type_expr(p_file, inner) {
                            match resolved {
                                TypeExpr::Record { fields } => {
                                    env.insert(
                                        prop_name.clone(),
                                        NarrowedProp::Record { fields },
                                    );
                                }
                                other => {
                                    env.insert(
                                        prop_name.clone(),
                                        NarrowedProp::NonNull { ty: other },
                                    );
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        branch_envs.push(env);
    }

    if branch_envs.len() == 1 {
        return branch_envs.pop().unwrap();
    }
    let first = branch_envs.remove(0);
    let mut out = BTreeMap::new();
    for (k, v) in first {
        let matches_all = branch_envs.iter().all(|other| match (other.get(&k), &v) {
            (
                Some(NarrowedProp::Record { fields: f2, .. }),
                NarrowedProp::Record { fields: f1, .. },
            ) => f1 == f2,
            (
                Some(NarrowedProp::NonNull { ty: t2, .. }),
                NarrowedProp::NonNull { ty: t1, .. },
            ) => t1 == t2,
            _ => false,
        });
        if matches_all {
            out.insert(k, v);
        }
    }
    let _ = file;
    out
}

fn unwrap_optional(ty: &TypeExpr) -> &TypeExpr {
    match ty {
        TypeExpr::Optional { inner } => unwrap_optional(inner),
        other => other,
    }
}

fn validate_element_prop_member_paths(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    el: &ElementNode,
    prop_types: &BTreeMap<String, (String, TypeExpr, bool)>,
    diags: &mut Vec<Diagnostic>,
) {
    for st in &el.styles {
        let narrowed = compute_style_block_narrowing(graph, file, comp, st, prop_types);
        for decl in &st.declarations {
            validate_expr_prop_paths(
                graph,
                file,
                &decl.value,
                decl.span,
                prop_types,
                &narrowed,
                diags,
            );
        }
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => {
                validate_element_prop_member_paths(graph, file, comp, cel, prop_types, diags);
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        validate_element_prop_member_paths(
                            graph, file, comp, nel, prop_types, diags,
                        );
                    }
                }
            }
            ChildNode::Text { styles, .. } => {
                for st in styles {
                    let narrowed = compute_style_block_narrowing(graph, file, comp, st, prop_types);
                    for decl in &st.declarations {
                        validate_expr_prop_paths(
                            graph,
                            file,
                            &decl.value,
                            decl.span,
                            prop_types,
                            &narrowed,
                            diags,
                        );
                    }
                }
            }
        }
    }
}

fn validate_expr_prop_paths(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    span: Span,
    prop_types: &BTreeMap<String, (String, TypeExpr, bool)>,
    narrowed: &BTreeMap<String, NarrowedProp>,
    diags: &mut Vec<Diagnostic>,
) {
    match expr {
        Expr::Reference(path) if path.segments.len() >= 2 => {
            let prop_name = &path.segments[0];
            let rest = &path.segments[1..];
            let Some((p_file, p_ty, is_opt)) = prop_types.get(prop_name) else {
                return;
            };
            // Check narrowed environment first!
            if let Some(n) = narrowed.get(prop_name) {
                match n {
                    NarrowedProp::Record { fields } => {
                        validate_record_field_chain(
                            graph, file, span, prop_name, p_file, fields, rest, diags,
                        );
                        return;
                    }
                    NarrowedProp::NonNull { .. } => return,
                }
            }

            // Not narrowed: if optional (`border?: Border`), require narrowing via `variant ... trigger { border }`!
            if *is_opt || matches!(p_ty, TypeExpr::Optional { .. }) {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Component,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    code: "pc.unnarrowed_member_access".to_string(),
                    message: format!(
                        "Cannot read `{}` because prop `{prop_name}` is optional.",
                        path.display()
                    ),
                    hint: Some(format!(
                        "Guard this access inside a `style variant` backed by `variant has{cap} trigger {{ {prop_name} }}`.",
                        cap = capitalize_first(prop_name)
                    )),
                    fix: None,
                });
                return;
            }

            let Some((owner, resolved)) = graph.resolve_type_expr(p_file, p_ty) else {
                return;
            };
            match resolved {
                TypeExpr::Record { fields } => {
                    validate_record_field_chain(
                        graph, file, span, prop_name, &owner, &fields, rest, diags,
                    );
                }
                TypeExpr::Union { variants } => {
                    let field_name = &rest[0];
                    if let Some(du) = extract_discriminated_union(graph, &owner, &variants) {
                        // Common field across ALL branches? Allowed without narrowing!
                        let in_all = du
                            .branches
                            .iter()
                            .all(|(_, _, fields)| fields.iter().any(|f| f.name == *field_name));
                        if in_all {
                            if rest.len() > 1 {
                                if let Some((_, branch_owner, branch_fields)) = du.branches.first() {
                                    validate_record_field_chain(
                                        graph,
                                        file,
                                        span,
                                        prop_name,
                                        branch_owner,
                                        branch_fields,
                                        rest,
                                        diags,
                                    );
                                }
                            }
                            return;
                        }
                        // Present in SOME branch(es)? Give an exact narrowing hint!
                        let matching_tags: Vec<String> = du
                            .branches
                            .iter()
                            .filter(|(_, _, fields)| fields.iter().any(|f| f.name == *field_name))
                            .map(|(tag, _, _)| format!("{prop_name}.{} == \"{tag}\"", du.discriminator))
                            .collect();
                        if !matching_tags.is_empty() {
                            diags.push(Diagnostic {
                                severity: DiagnosticSeverity::Error,
                                altitude: DiagnosticAltitude::Component,
                                file: file.to_string(),
                                line: span.line,
                                col: span.col,
                                code: "pc.unnarrowed_member_access".to_string(),
                                message: format!(
                                    "Field `{field_name}` on `{prop_name}` is only present when {}.",
                                    matching_tags.join(" or ")
                                ),
                                hint: Some(format!(
                                    "Guard it inside a `style variant` with `trigger {{ {} }}`.",
                                    matching_tags[0]
                                )),
                                fix: None,
                            });
                        } else {
                            let all_fields: BTreeSet<String> = du
                                .branches
                                .iter()
                                .flat_map(|(_, _, fs)| fs.iter().map(|f| f.name.clone()))
                                .collect();
                            let names: Vec<String> = all_fields.into_iter().collect();
                            let dym = did_you_mean_suffix(field_name, &names);
                            diags.push(Diagnostic {
                                severity: DiagnosticSeverity::Error,
                                altitude: DiagnosticAltitude::Component,
                                file: file.to_string(),
                                line: span.line,
                                col: span.col,
                                code: "pc.unknown_type_field".to_string(),
                                message: format!(
                                    "Field `{field_name}` does not exist on any branch of `{prop_name}` (`{}`).{dym}",
                                    p_ty.format_inline()
                                ),
                                hint: Some(format!(
                                    "Fields across `{}`: {}.",
                                    p_ty.format_inline(),
                                    format_available_list(&names, MAX_SUGGESTIONS)
                                )),
                                fix: None,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        Expr::FunctionCall { args, .. } => {
            for a in args {
                validate_expr_prop_paths(graph, file, &a.value, span, prop_types, narrowed, diags);
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => {
            for item in items {
                validate_expr_prop_paths(graph, file, item, span, prop_types, narrowed, diags);
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                validate_expr_prop_paths(graph, file, v, span, prop_types, narrowed, diags);
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_record_field_chain(
    graph: &PcGraph,
    file: &str,
    span: Span,
    prefix: &str,
    owner_file: &str,
    fields: &[TypeField],
    segments: &[String],
    diags: &mut Vec<Diagnostic>,
) {
    let Some((head, tail)) = segments.split_first() else {
        return;
    };
    let Some(field) = fields.iter().find(|f| f.name == *head) else {
        let names: Vec<String> = fields.iter().map(|f| f.name.clone()).collect();
        let dym = did_you_mean_suffix(head, &names);
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Component,
            file: file.to_string(),
            line: span.line,
            col: span.col,
            code: "pc.unknown_type_field".to_string(),
            message: format!("Field `{head}` does not exist on `{prefix}`.{dym}"),
            hint: Some(format!(
                "Available fields: {}.",
                format_available_list(&names, MAX_SUGGESTIONS)
            )),
            fix: None,
        });
        return;
    };
    if tail.is_empty() {
        return;
    }
    let next_prefix = format!("{prefix}.{head}");
    if field.optional || matches!(field.ty, TypeExpr::Optional { .. }) {
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Component,
            file: file.to_string(),
            line: span.line,
            col: span.col,
            code: "pc.unnarrowed_member_access".to_string(),
            message: format!(
                "Cannot read `{}.{}` because `{next_prefix}` is optional.",
                next_prefix,
                tail.join(".")
            ),
            hint: Some(format!(
                "Guard it inside a `style variant` with `trigger {{ {next_prefix} }}`."
            )),
            fix: None,
        });
        return;
    }
    let Some((next_owner, resolved)) = graph.resolve_type_expr(owner_file, &field.ty) else {
        return;
    };
    match resolved {
        TypeExpr::Record { fields: next_fields } => {
            validate_record_field_chain(
                graph,
                file,
                span,
                &next_prefix,
                &next_owner,
                &next_fields,
                tail,
                diags,
            );
        }
        other => {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: span.line,
                col: span.col,
                code: "pc.unknown_type_field".to_string(),
                message: format!(
                    "Cannot read field `{}` on `{next_prefix}` of non-record type `{}`.",
                    tail[0],
                    other.format_inline()
                ),
                hint: Some("Only record types have nested fields.".to_string()),
                fix: None,
            });
        }
    }
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

#[cfg(test)]
mod pseudo_type_tests {
    use crate::schema::{
        validate_graph, DiagnosticSeverity, ElementSchema, TargetSchema, TargetSchemaRegistry,
    };
    use crate::semantic::{MemoryFileLoader, PcGraph};

    fn test_html_registry() -> TargetSchemaRegistry {
        let mut reg = TargetSchemaRegistry::new();
        reg.register(TargetSchema {
            id: "html".to_string(),
            label: "HTML".to_string(),
            description: "HTML test target".to_string(),
            allow_unknown_elements: true,
            supports_child_mounts: true,
            elements: vec![ElementSchema::new("div", "Container", &[], false)],
            triggers: vec![],
            reserved_props: vec![],
            ..Default::default()
        });
        reg
    }

    #[test]
    fn rejects_14_unvalidated_pseudo_types_with_canonical_hints() {
        let reg = test_html_registry();
        let cases = [
            ("str", "string"),
            ("text", "string"),
            ("f32", "number"),
            ("f64", "number"),
            ("colour", "color"),
            ("hex", "color"),
            ("deg", "angle"),
            ("rad", "angle"),
            ("size", "length"),
            ("list", "T[]"),
            ("array", "T[]"),
            ("enum", "union"),
            ("object", "record"),
            ("map", "record"),
        ];
        for (pseudo, expected_hint_substr) in cases {
            let src = format!(
                "target html\npublic component Box {{\n  prop v: {pseudo}\n  render div root {{}}\n}}\n"
            );
            let mem = MemoryFileLoader::default().with_file("box.pc", &src);
            let graph = PcGraph::load("box.pc", &mem).expect("load");
            let diags = validate_graph(&graph, &reg);
            let err = diags
                .iter()
                .find(|d| d.severity == DiagnosticSeverity::Error && d.code == "pc.unknown_type")
                .unwrap_or_else(|| {
                    panic!("expected pc.unknown_type error for pseudo-type `{pseudo}`, got: {diags:?}")
                });
            let hint = err.hint.as_deref().unwrap_or("");
            assert!(
                hint.contains(expected_hint_substr),
                "pseudo-type `{pseudo}` hint `{hint}` did not mention `{expected_hint_substr}`"
            );
        }

        // User-declared types with those names still resolve cleanly.
        let custom = "target html\npublic type size = { w: length, h: length }\npublic component Box {\n  prop dims?: size\n  render div root {}\n}\n";
        let mem = MemoryFileLoader::default().with_file("custom.pc", custom);
        let graph = PcGraph::load("custom.pc", &mem).expect("load custom");
        let diags = validate_graph(&graph, &reg);
        let unknown_errors: Vec<_> = diags
            .iter()
            .filter(|d| d.severity == DiagnosticSeverity::Error && d.code == "pc.unknown_type")
            .collect();
        assert!(unknown_errors.is_empty(), "user-declared `type size` should be accepted: {unknown_errors:?}");
    }
}
